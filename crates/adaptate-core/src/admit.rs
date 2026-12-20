//! Zero-cost typestate admission for untrusted bytes.
//!
//! [`Admitted`] and [`AdmittedBytes`] have private fields with no public constructors.
//! The only way to obtain one is through [`admit`] or [`admit_owned`], which fail closed
//! if any manifest check fails.
//!
//! ```compile_fail
//! use adaptate_core::Admitted;
//!
//! let forged = Admitted {
//!     bytes: b"raw",
//!     digest: [0u8; 32],
//! };
//! let _ = forged;
//! ```

use crate::sha256::encode_hex_32;
use crate::verify::{verify_in_memory_bytes, PayloadObservation, VerifyFailure, VerifyManifest};

/// Borrowed bytes that passed every check in [`admit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admitted<'a> {
    bytes: &'a [u8],
    digest: [u8; 32],
}

impl<'a> Admitted<'a> {
    #[inline]
    pub fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[inline]
    pub fn sha256_bytes(&self) -> &[u8; 32] {
        &self.digest
    }

    pub fn sha256_hex(&self) -> String {
        encode_hex_32(&self.digest)
    }
}

impl AsRef<[u8]> for Admitted<'_> {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.bytes
    }
}

/// Owned bytes that passed every check in [`admit_owned`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedBytes {
    bytes: Vec<u8>,
    digest: [u8; 32],
}

impl AdmittedBytes {
    #[inline]
    pub fn as_admitted(&self) -> Admitted<'_> {
        Admitted {
            bytes: &self.bytes,
            digest: self.digest,
        }
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[inline]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    #[inline]
    pub fn sha256_bytes(&self) -> &[u8; 32] {
        &self.digest
    }

    pub fn sha256_hex(&self) -> String {
        encode_hex_32(&self.digest)
    }
}

impl AsRef<[u8]> for AdmittedBytes {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

/// A destination that accepts only admitted bytes.
pub trait Sink {
    type Error;

    fn write_admitted(&mut self, bytes: Admitted<'_>) -> Result<(), Self::Error>;
}

/// Verify `payload` in memory and return an [`Admitted`] proof handle on success.
pub fn admit<'a>(
    payload: &'a [u8],
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
) -> Result<Admitted<'a>, VerifyFailure> {
    let digest = verify_in_memory_bytes(payload, manifest, observed)?;
    Ok(Admitted {
        bytes: payload,
        digest,
    })
}

/// Verify owned `payload` in memory and return an [`AdmittedBytes`] proof handle on success.
pub fn admit_owned(
    payload: Vec<u8>,
    manifest: &VerifyManifest,
    observed: &PayloadObservation,
) -> Result<AdmittedBytes, VerifyFailure> {
    let digest = verify_in_memory_bytes(&payload, manifest, observed)?;
    Ok(AdmittedBytes {
        bytes: payload,
        digest,
    })
}

#[cfg(test)]
mod tests {
    use super::{admit, admit_owned, Admitted, Sink};
    use crate::sha256::sha256_hex;
    use crate::verify::{PayloadObservation, VerifyFailure, VerifyManifest};

    struct MemorySink {
        stored: Vec<u8>,
    }

    impl Sink for MemorySink {
        type Error = ();

        fn write_admitted(&mut self, bytes: Admitted<'_>) -> Result<(), Self::Error> {
            self.stored.extend_from_slice(bytes.as_bytes());
            Ok(())
        }
    }

    #[test]
    fn admit_passes_verified_bytes_to_sink_and_rejects_bad_payload() {
        let payload = b"synthetic-payload";
        let manifest = VerifyManifest {
            sha256: sha256_hex(payload),
            exact_bytes: Some(payload.len() as u64),
            ..VerifyManifest::default()
        };
        let observed = PayloadObservation::default();
        let mut sink = MemorySink { stored: Vec::new() };

        let admitted = admit(payload, &manifest, &observed).expect("admitted");
        assert_eq!(admitted.len(), payload.len());
        assert!(!admitted.is_empty());
        assert_eq!(admitted.as_ref(), payload);
        assert_eq!(admitted.sha256_hex(), manifest.sha256);
        sink.write_admitted(admitted).expect("sink write");
        assert_eq!(sink.stored, payload);

        let owned = admit_owned(payload.to_vec(), &manifest, &observed).expect("owned admitted");
        assert_eq!(owned.as_admitted().sha256_bytes(), admitted.sha256_bytes());
        assert_eq!(owned.sha256_hex(), manifest.sha256);
        assert_eq!(owned.as_ref(), payload);
        assert_eq!(owned.into_bytes(), payload);

        let bad = admit(b"tampered", &manifest, &observed).expect_err("reject");
        assert!(matches!(bad, VerifyFailure::SizeMismatch { .. }));
    }
}
