//! Manifest checks run on the caller's buffer. This module does not open or write files.

use crate::sha256::{constant_time_eq, decode_hex_32, encode_hex_32, sha256_bytes};

/// Inputs smaller than this stay on the single-threaded path.
pub const SMALL_THRESHOLD_BYTES: usize = 32 * 1024;

/// Parallel GPU hashing is considered only at or above this size.
pub const GPU_THRESHOLD_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VerifyManifest {
    pub sha256: String,
    pub min_bytes: Option<u64>,
    pub max_bytes: Option<u64>,
    pub exact_bytes: Option<u64>,
    pub mime: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PayloadObservation {
    pub mime: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifySuccess {
    pub sha256: String,
    pub byte_length: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyFailure {
    MissingDigest,
    InvalidDigest,
    InvalidManifest,
    HashMismatch {
        expected: String,
        actual: String,
    },
    SizeMismatch {
        actual: u64,
        expected: u64,
    },
    SizeBelowMin {
        actual: u64,
        min: u64,
    },
    SizeAboveMax {
        actual: u64,
        max: u64,
    },
    MimeMismatch {
        expected: String,
        actual: Option<String>,
    },
    FilenameMismatch {
        expected: String,
        actual: Option<String>,
    },
}

pub struct BatchItem<'a> {
    pub payload: &'a [u8],
    pub manifest: &'a VerifyManifest,
    pub observed: &'a PayloadObservation,
}

pub fn verify_in_memory(
    payload: &[u8],
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
) -> Result<VerifySuccess, VerifyFailure> {
    let expected_digest = check_manifest_shape(manifest)?;
    check_metadata(payload.len() as u64, manifest, observed)?;
    let actual_digest = sha256_bytes(payload);
    compare_digest_bytes(&actual_digest, &expected_digest, payload.len() as u64)
}

pub fn verify_in_memory_bytes(
    payload: &[u8],
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
) -> Result<[u8; 32], VerifyFailure> {
    let expected_digest = check_manifest_shape(manifest)?;
    check_metadata(payload.len() as u64, manifest, observed)?;
    let actual_digest = sha256_bytes(payload);
    if !constant_time_eq(&actual_digest, &expected_digest) {
        return Err(VerifyFailure::HashMismatch {
            expected: encode_hex_32(&expected_digest),
            actual: encode_hex_32(&actual_digest),
        });
    }
    Ok(actual_digest)
}

pub fn verify_with_digest(
    payload: &[u8],
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
    digest: [u8; 32],
) -> Result<VerifySuccess, VerifyFailure> {
    let expected_digest = check_manifest_shape(manifest)?;
    check_metadata(payload.len() as u64, manifest, observed)?;
    compare_digest_bytes(&digest, &expected_digest, payload.len() as u64)
}

/// CPU batch verification using scoped worker threads above [`SMALL_THRESHOLD_BYTES`].
pub fn verify_batch_cpu(items: &[BatchItem<'_>]) -> Vec<Result<VerifySuccess, VerifyFailure>> {
    if items.is_empty() {
        return Vec::new();
    }
    let total_bytes = items.iter().map(|item| item.payload.len()).sum::<usize>();
    if items.len() >= 2 && total_bytes >= SMALL_THRESHOLD_BYTES {
        return verify_batch_on_workers(items);
    }
    items
        .iter()
        .map(|item| verify_in_memory(item.payload, item.manifest, item.observed))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn verify_batch_on_workers(items: &[BatchItem<'_>]) -> Vec<Result<VerifySuccess, VerifyFailure>> {
    let mut results = Vec::with_capacity(items.len());
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(items.len());
        for item in items {
            handles
                .push(scope.spawn(|| verify_in_memory(item.payload, item.manifest, item.observed)));
        }
        for handle in handles {
            results.push(match handle.join() {
                Ok(result) => result,
                Err(_panic_payload) => Err(VerifyFailure::InvalidManifest),
            });
        }
    });
    results
}

#[cfg(target_arch = "wasm32")]
fn verify_batch_on_workers(items: &[BatchItem<'_>]) -> Vec<Result<VerifySuccess, VerifyFailure>> {
    items
        .iter()
        .map(|item| verify_in_memory(item.payload, item.manifest, item.observed))
        .collect()
}

fn check_manifest_shape(manifest: &VerifyManifest) -> Result<[u8; 32], VerifyFailure> {
    let digest = manifest.sha256.trim();
    if digest.is_empty() {
        return Err(VerifyFailure::MissingDigest);
    }
    let Some(expected_bytes) = decode_hex_32(digest) else {
        return Err(VerifyFailure::InvalidDigest);
    };
    if let (Some(min_bytes), Some(max_bytes)) = (manifest.min_bytes, manifest.max_bytes) {
        if min_bytes > max_bytes {
            return Err(VerifyFailure::InvalidManifest);
        }
    }
    if let Some(exact_bytes) = manifest.exact_bytes {
        if let Some(min_bytes) = manifest.min_bytes {
            if exact_bytes < min_bytes {
                return Err(VerifyFailure::InvalidManifest);
            }
        }
        if let Some(max_bytes) = manifest.max_bytes {
            if exact_bytes > max_bytes {
                return Err(VerifyFailure::InvalidManifest);
            }
        }
    }
    Ok(expected_bytes)
}

fn check_metadata(
    actual_length: u64,
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
) -> Result<(), VerifyFailure> {
    if let Some(exact_bytes) = manifest.exact_bytes {
        if actual_length != exact_bytes {
            return Err(VerifyFailure::SizeMismatch {
                actual: actual_length,
                expected: exact_bytes,
            });
        }
    }
    if let Some(min_bytes) = manifest.min_bytes {
        if actual_length < min_bytes {
            return Err(VerifyFailure::SizeBelowMin {
                actual: actual_length,
                min: min_bytes,
            });
        }
    }
    if let Some(max_bytes) = manifest.max_bytes {
        if actual_length > max_bytes {
            return Err(VerifyFailure::SizeAboveMax {
                actual: actual_length,
                max: max_bytes,
            });
        }
    }
    if let Some(expected_mime) = &manifest.mime {
        match &observed.mime {
            Some(actual_mime) if mime_matches(expected_mime, actual_mime) => {}
            actual_mime => {
                return Err(VerifyFailure::MimeMismatch {
                    expected: expected_mime.clone(),
                    actual: actual_mime.clone(),
                });
            }
        }
    }
    if let Some(expected_filename) = &manifest.filename {
        match &observed.filename {
            Some(actual_filename) if actual_filename == expected_filename => {}
            actual_filename => {
                return Err(VerifyFailure::FilenameMismatch {
                    expected: expected_filename.clone(),
                    actual: actual_filename.clone(),
                });
            }
        }
    }
    Ok(())
}

fn compare_digest_bytes(
    actual: &[u8; 32],
    expected: &[u8; 32],
    byte_length: u64,
) -> Result<VerifySuccess, VerifyFailure> {
    if !constant_time_eq(actual, expected) {
        return Err(VerifyFailure::HashMismatch {
            expected: encode_hex_32(expected),
            actual: encode_hex_32(actual),
        });
    }
    Ok(VerifySuccess {
        sha256: encode_hex_32(actual),
        byte_length,
    })
}

fn mime_matches(expected: &str, actual: &str) -> bool {
    expected.trim().eq_ignore_ascii_case(actual.trim())
}

#[cfg(test)]
mod tests {
    use super::{
        verify_batch_cpu, verify_in_memory, BatchItem, PayloadObservation, VerifyFailure,
        VerifyManifest,
    };
    use crate::sha256::sha256_hex;

    fn manifest_for(payload: &[u8]) -> VerifyManifest {
        VerifyManifest {
            sha256: sha256_hex(payload),
            ..VerifyManifest::default()
        }
    }

    #[test]
    fn matching_payload_passes_with_metadata() {
        let payload = b"synthetic-payload";
        let manifest = VerifyManifest {
            sha256: sha256_hex(payload).to_ascii_uppercase(),
            min_bytes: Some(1),
            max_bytes: Some(64),
            exact_bytes: Some(payload.len() as u64),
            mime: Some("application/json".to_string()),
            filename: Some("note.txt".to_string()),
        };
        let observed = PayloadObservation {
            mime: Some(" Application/JSON ".to_string()),
            filename: Some("note.txt".to_string()),
        };
        let success = verify_in_memory(payload, &manifest, &observed).expect("pass");
        assert_eq!(success.byte_length, payload.len() as u64);
        assert_eq!(success.sha256, sha256_hex(payload));
    }

    #[test]
    fn fail_closed_reasons_are_distinct() {
        let payload = b"synthetic-payload";
        let observed = PayloadObservation::default();

        let mut tampered = payload.to_vec();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        let mismatch =
            verify_in_memory(&tampered, &manifest_for(payload), &observed).expect_err("tamper");
        assert!(matches!(mismatch, VerifyFailure::HashMismatch { .. }));

        let mut wrong_size = manifest_for(payload);
        wrong_size.exact_bytes = Some(3);
        assert!(matches!(
            verify_in_memory(payload, &wrong_size, &observed),
            Err(VerifyFailure::SizeMismatch { .. })
        ));

        let mut too_small = manifest_for(payload);
        too_small.min_bytes = Some(100);
        assert!(matches!(
            verify_in_memory(payload, &too_small, &observed),
            Err(VerifyFailure::SizeBelowMin { .. })
        ));

        let mut too_large = manifest_for(payload);
        too_large.max_bytes = Some(2);
        assert!(matches!(
            verify_in_memory(payload, &too_large, &observed),
            Err(VerifyFailure::SizeAboveMax { .. })
        ));

        let mut mime = manifest_for(payload);
        mime.mime = Some("text/plain".to_string());
        let observed_mime = PayloadObservation {
            mime: Some("application/json".to_string()),
            filename: None,
        };
        assert!(matches!(
            verify_in_memory(payload, &mime, &observed_mime),
            Err(VerifyFailure::MimeMismatch { .. })
        ));
        assert!(matches!(
            verify_in_memory(payload, &mime, &observed),
            Err(VerifyFailure::MimeMismatch { actual: None, .. })
        ));

        let mut filename = manifest_for(payload);
        filename.filename = Some("note.txt".to_string());
        let observed_name = PayloadObservation {
            mime: None,
            filename: Some("Note.txt".to_string()),
        };
        assert!(matches!(
            verify_in_memory(payload, &filename, &observed_name),
            Err(VerifyFailure::FilenameMismatch { .. })
        ));

        assert_eq!(
            verify_in_memory(payload, &VerifyManifest::default(), &observed).unwrap_err(),
            VerifyFailure::MissingDigest
        );
        let mut bad_digest = manifest_for(payload);
        bad_digest.sha256 = "abcd".to_string();
        assert_eq!(
            verify_in_memory(payload, &bad_digest, &observed).unwrap_err(),
            VerifyFailure::InvalidDigest
        );
        let mut inconsistent = manifest_for(payload);
        inconsistent.min_bytes = Some(8);
        inconsistent.max_bytes = Some(4);
        assert_eq!(
            verify_in_memory(payload, &inconsistent, &observed).unwrap_err(),
            VerifyFailure::InvalidManifest
        );
    }

    #[test]
    fn batch_preserves_order_and_uses_workers_for_large_inputs() {
        assert!(verify_batch_cpu(&[]).is_empty());
        let first = vec![1u8; 16 * 1024];
        let second = vec![2u8; 16 * 1024];
        let first_manifest = manifest_for(&first);
        let mut second_manifest = manifest_for(&second);
        second_manifest.sha256 = "ab".repeat(32);
        let observed = PayloadObservation::default();
        let items = [
            BatchItem {
                payload: &first,
                manifest: &first_manifest,
                observed: &observed,
            },
            BatchItem {
                payload: &second,
                manifest: &second_manifest,
                observed: &observed,
            },
        ];
        let results = verify_batch_cpu(&items);
        assert!(results[0].is_ok());
        assert!(matches!(
            results[1],
            Err(VerifyFailure::HashMismatch { .. })
        ));
    }
}
