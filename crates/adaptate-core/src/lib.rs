//! Core Adaptate primitives for Rust and FFI hosts.
//!
//! - [`admit`] / [`admit_owned`] return zero-cost [`Admitted`] / [`AdmittedBytes`] handles
//!   required by [`Sink`], failing closed on any manifest mismatch.
//! - [`StreamScanner`] parses complete strict RFC 8259 JSON values iteratively.
//! - [`PartialFeed`] scans streaming JSON once with an explicit stack and reports the
//!   settling frontier (`open_path`, `tail_open`, and [`PartialStep::is_settled`]).
//! - [`Utf8Carry`] buffers incomplete multi-byte UTF-8 sequences across chunk boundaries.

pub mod admit;
pub mod json_codec;
pub mod json_scan;
pub mod partial_stream;
pub mod sha256;
pub mod simd;
pub mod utf8;
pub mod verify;

pub use admit::{admit, admit_owned, Admitted, AdmittedBytes, Sink};
pub use json_codec::{encode_json_value, push_json_string, push_json_value};
pub use json_scan::{JsonValue, ScanError, ScanSnapshot, ScanStatus, StreamScanner, MAX_DEPTH};
pub use partial_stream::{PartialFeed, PartialStep, PathSegment, DEFAULT_PARTIAL_MAX_DEPTH};
pub use sha256::{constant_time_eq, decode_hex_32, encode_hex_32, sha256_bytes, sha256_hex, sha256_padded_blocks};
pub use simd::{ascii_run_length, ascii_run_length_scalar};
pub use utf8::{decode_complete_prefix, Utf8Carry, Utf8DecodeError};
pub use verify::{
    verify_batch_cpu, verify_in_memory, verify_in_memory_bytes, verify_with_digest, BatchItem,
    PayloadObservation, VerifyFailure, VerifyManifest, VerifySuccess, GPU_THRESHOLD_BYTES,
    SMALL_THRESHOLD_BYTES,
};
