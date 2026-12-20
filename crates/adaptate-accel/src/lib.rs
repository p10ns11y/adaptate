//! In-memory acceleration core for streaming UTF-8 JSON and manifest checks.
//!
//! The library never opens or writes payload files. Callers pass bytes and receive a result.

mod ffi;
mod gpu;
mod native;
mod verify;
mod wasm_api;

pub use adaptate_core::{
    admit, admit_owned, ascii_run_length, ascii_run_length_scalar, constant_time_eq, decode_hex_32,
    encode_hex_32, encode_json_value, json_codec, json_scan, partial_stream, sha256, sha256_bytes,
    sha256_hex, sha256_padded_blocks, simd, utf8, verify_batch_cpu, verify_in_memory,
    verify_in_memory_bytes, verify_with_digest, Admitted, AdmittedBytes, BatchItem, JsonValue,
    PartialFeed, PartialStep, PathSegment, PayloadObservation, ScanError, ScanSnapshot, ScanStatus,
    Sink, StreamScanner, Utf8Carry, Utf8DecodeError, VerifyFailure, VerifyManifest, VerifySuccess,
    DEFAULT_PARTIAL_MAX_DEPTH, GPU_THRESHOLD_BYTES, MAX_DEPTH, SMALL_THRESHOLD_BYTES,
};
pub use verify::verify_batch;

/// Compile-time view of optional acceleration features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledCapabilities {
    pub gpu: bool,
    pub native: bool,
    pub wasm_bindgen: bool,
}

pub fn compiled_capabilities() -> CompiledCapabilities {
    CompiledCapabilities {
        gpu: cfg!(feature = "gpu"),
        native: cfg!(feature = "native"),
        wasm_bindgen: cfg!(feature = "wasm"),
    }
}
