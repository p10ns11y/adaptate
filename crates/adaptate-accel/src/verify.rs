//! GPU-accelerated batch wrapper around `adaptate_core::verify`.

use crate::gpu::sha256_batch_accelerated;
pub use adaptate_core::{
    sha256_bytes, verify_batch_cpu, verify_in_memory, verify_with_digest, BatchItem,
    PayloadObservation, VerifyFailure, VerifyManifest, VerifySuccess, GPU_THRESHOLD_BYTES,
};

pub fn verify_batch(items: &[BatchItem<'_>]) -> Vec<Result<VerifySuccess, VerifyFailure>> {
    if items.is_empty() {
        return Vec::new();
    }
    let total_bytes = items.iter().map(|item| item.payload.len()).sum::<usize>();
    if total_bytes >= GPU_THRESHOLD_BYTES {
        let payloads: Vec<&[u8]> = items.iter().map(|item| item.payload).collect();
        if let Some(digests) = sha256_batch_accelerated(&payloads) {
            if digests.len() == items.len() {
                let canary = sha256_bytes(items[0].payload);
                if digests[0] == canary {
                    return items
                        .iter()
                        .zip(digests)
                        .map(|(item, digest)| {
                            verify_with_digest(item.payload, item.manifest, item.observed, digest)
                        })
                        .collect();
                }
            }
        }
    }
    verify_batch_cpu(items)
}

#[cfg(test)]
mod tests {
    use super::{
        verify_batch, verify_in_memory, BatchItem, PayloadObservation, VerifyFailure,
        VerifyManifest, GPU_THRESHOLD_BYTES,
    };
    use adaptate_core::sha256_hex;

    fn manifest_for(payload: &[u8]) -> VerifyManifest {
        VerifyManifest {
            sha256: sha256_hex(payload),
            ..VerifyManifest::default()
        }
    }

    #[test]
    fn batch_preserves_order_and_uses_workers_for_large_inputs() {
        assert!(verify_batch(&[]).is_empty());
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
        let results = verify_batch(&items);
        assert!(results[0].is_ok());
        assert!(matches!(
            results[1],
            Err(VerifyFailure::HashMismatch { .. })
        ));
    }

    #[test]
    fn multi_megabyte_batch_falls_back_when_gpu_is_absent() {
        let payload = vec![9u8; GPU_THRESHOLD_BYTES];
        let manifest = manifest_for(&payload);
        let observed = PayloadObservation::default();
        let items = [BatchItem {
            payload: &payload,
            manifest: &manifest,
            observed: &observed,
        }];
        let results = verify_batch(&items);
        assert_eq!(results.len(), 1);
        assert!(results[0].is_ok());
        assert!(verify_in_memory(&payload, &manifest, &observed).is_ok());
    }
}
