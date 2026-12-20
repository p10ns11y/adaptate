//! Typed C11 ABI for `adaptate-core`.
//!
//! All `extern "C"` entry points catch panics so Rust unwinding never crosses the FFI boundary.
//! Manifests and observations are passed as typed structs (no JSON serialization overhead), and
//! admitted payloads are returned as opaque handles so raw byte pointers cannot reach a sink.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::slice;
use std::str;

use adaptate_core::{
    admit_owned, encode_json_value, sha256_bytes, encode_hex_32, AdmittedBytes, PartialFeed,
    PartialStep, PathSegment, PayloadObservation, ScanError, VerifyFailure, VerifyManifest,
};

/// Largest serialized JSON value emitted by `adaptate_partial_feed_value_json`.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdaptateStatus {
    Ok = 0,
    ErrNullPtr = 1,
    ErrInvalidUtf8 = 2,
    ErrTruncatedUtf8 = 3,
    ErrInvalidJson = 4,
    ErrTruncatedJson = 5,
    ErrBufferTooSmall = 6,
    ErrOutputTooLarge = 7,
    ErrMissingDigest = 8,
    ErrInvalidDigest = 9,
    ErrInvalidManifest = 10,
    ErrHashMismatch = 11,
    ErrSizeMismatch = 12,
    ErrSizeBelowMin = 13,
    ErrSizeAboveMax = 14,
    ErrMimeMismatch = 15,
    ErrFilenameMismatch = 16,
    ErrOutOfRange = 17,
    ErrPanic = 18,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AdaptateManifest {
    pub sha256_hex: *const u8,
    pub sha256_hex_len: usize,
    pub has_min_bytes: bool,
    pub min_bytes: u64,
    pub has_max_bytes: bool,
    pub max_bytes: u64,
    pub has_exact_bytes: bool,
    pub exact_bytes: u64,
    pub mime: *const u8,
    pub mime_len: usize,
    pub filename: *const u8,
    pub filename_len: usize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AdaptateObserved {
    pub mime: *const u8,
    pub mime_len: usize,
    pub filename: *const u8,
    pub filename_len: usize,
}

/// Opaque handle owning bytes that passed every check in [`adaptate_admit`].
pub struct AdaptateAdmitted {
    inner: AdmittedBytes,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdaptatePathKind {
    Key = 0,
    Index = 1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AdaptatePathSegment {
    pub kind: AdaptatePathKind,
    pub key_ptr: *const u8,
    pub key_len: usize,
    pub index: usize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdaptateStepInfo {
    pub has_value: bool,
    pub complete: bool,
    pub tail_open: bool,
    pub error: AdaptateStatus,
    pub open_path_len: usize,
}

/// Opaque incremental partial JSON feed handle caching the latest step and serialized JSON.
pub struct AdaptatePartialFeed {
    inner: PartialFeed,
    last_step: PartialStep,
    last_value_json: Option<String>,
}

fn guard(f: impl FnOnce() -> AdaptateStatus) -> AdaptateStatus {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(status) => status,
        Err(_) => AdaptateStatus::ErrPanic,
    }
}

fn read_bytes<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8], AdaptateStatus> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(AdaptateStatus::ErrNullPtr);
    }
    // SAFETY: caller guarantees `ptr` is valid for `len` bytes during this call.
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

fn read_optional_utf8(ptr: *const u8, len: usize) -> Result<Option<String>, AdaptateStatus> {
    if ptr.is_null() {
        if len == 0 {
            return Ok(None);
        }
        return Err(AdaptateStatus::ErrNullPtr);
    }
    let bytes = read_bytes(ptr, len)?;
    let text = str::from_utf8(bytes).map_err(|_| AdaptateStatus::ErrInvalidUtf8)?;
    Ok(Some(text.to_string()))
}

fn read_manifest(raw: &AdaptateManifest) -> Result<VerifyManifest, AdaptateStatus> {
    let sha256 = read_optional_utf8(raw.sha256_hex, raw.sha256_hex_len)?.unwrap_or_default();
    let mime = read_optional_utf8(raw.mime, raw.mime_len)?;
    let filename = read_optional_utf8(raw.filename, raw.filename_len)?;
    Ok(VerifyManifest {
        sha256,
        min_bytes: raw.has_min_bytes.then_some(raw.min_bytes),
        max_bytes: raw.has_max_bytes.then_some(raw.max_bytes),
        exact_bytes: raw.has_exact_bytes.then_some(raw.exact_bytes),
        mime,
        filename,
    })
}

fn read_observed(ptr: *const AdaptateObserved) -> Result<PayloadObservation, AdaptateStatus> {
    if ptr.is_null() {
        return Ok(PayloadObservation::default());
    }
    // SAFETY: `ptr` is non-null and points to a valid `AdaptateObserved`.
    let raw = unsafe { &*ptr };
    Ok(PayloadObservation {
        mime: read_optional_utf8(raw.mime, raw.mime_len)?,
        filename: read_optional_utf8(raw.filename, raw.filename_len)?,
    })
}

fn status_from_verify_failure(failure: VerifyFailure) -> AdaptateStatus {
    match failure {
        VerifyFailure::MissingDigest => AdaptateStatus::ErrMissingDigest,
        VerifyFailure::InvalidDigest => AdaptateStatus::ErrInvalidDigest,
        VerifyFailure::InvalidManifest => AdaptateStatus::ErrInvalidManifest,
        VerifyFailure::HashMismatch { .. } => AdaptateStatus::ErrHashMismatch,
        VerifyFailure::SizeMismatch { .. } => AdaptateStatus::ErrSizeMismatch,
        VerifyFailure::SizeBelowMin { .. } => AdaptateStatus::ErrSizeBelowMin,
        VerifyFailure::SizeAboveMax { .. } => AdaptateStatus::ErrSizeAboveMax,
        VerifyFailure::MimeMismatch { .. } => AdaptateStatus::ErrMimeMismatch,
        VerifyFailure::FilenameMismatch { .. } => AdaptateStatus::ErrFilenameMismatch,
    }
}

fn status_from_scan_error(error: Option<ScanError>) -> AdaptateStatus {
    match error {
        None => AdaptateStatus::Ok,
        Some(ScanError::InvalidUtf8) => AdaptateStatus::ErrInvalidUtf8,
        Some(ScanError::TruncatedUtf8) => AdaptateStatus::ErrTruncatedUtf8,
        Some(ScanError::InvalidJson) => AdaptateStatus::ErrInvalidJson,
        Some(ScanError::TruncatedJson) => AdaptateStatus::ErrTruncatedJson,
    }
}

fn step_info(step: &PartialStep) -> AdaptateStepInfo {
    AdaptateStepInfo {
        has_value: step.value.is_some(),
        complete: step.complete,
        tail_open: step.tail_open,
        error: status_from_scan_error(step.error),
        open_path_len: step.open_path.len(),
    }
}

fn decode_path(
    path_ptr: *const AdaptatePathSegment,
    path_len: usize,
) -> Result<Vec<PathSegment>, AdaptateStatus> {
    if path_len == 0 {
        return Ok(Vec::new());
    }
    if path_ptr.is_null() {
        return Err(AdaptateStatus::ErrNullPtr);
    }
    // SAFETY: caller guarantees `path_ptr` covers `path_len` initialized segments.
    let raw_segments = unsafe { slice::from_raw_parts(path_ptr, path_len) };
    let mut path = Vec::with_capacity(path_len);
    for segment in raw_segments {
        match segment.kind {
            AdaptatePathKind::Key => {
                let bytes = read_bytes(segment.key_ptr, segment.key_len)?;
                let key = str::from_utf8(bytes).map_err(|_| AdaptateStatus::ErrInvalidUtf8)?;
                path.push(PathSegment::Key(key.to_string()));
            }
            AdaptatePathKind::Index => path.push(PathSegment::Index(segment.index)),
        }
    }
    Ok(path)
}

/// # Safety
/// - `payload_ptr` must be valid for `payload_len` readable bytes (or null when `payload_len == 0`).
/// - `out_hex64` must be valid for `out_cap` writable bytes (at least 64 bytes).
#[no_mangle]
pub unsafe extern "C" fn adaptate_sha256_hex(
    payload_ptr: *const u8,
    payload_len: usize,
    out_hex64: *mut u8,
    out_cap: usize,
) -> AdaptateStatus {
    guard(|| {
        if out_hex64.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        if out_cap < 64 {
            return AdaptateStatus::ErrBufferTooSmall;
        }
        let payload = match read_bytes(payload_ptr, payload_len) {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let digest = sha256_bytes(payload);
        let hex = encode_hex_32(&digest);
        // SAFETY: `out_hex64` is non-null with capacity >= 64 bytes.
        unsafe {
            ptr::copy_nonoverlapping(hex.as_ptr(), out_hex64, 64);
        }
        AdaptateStatus::Ok
    })
}

/// # Safety
/// - `payload_ptr` must be valid for `payload_len` readable bytes (or null when `payload_len == 0`).
/// - `manifest` must point to a valid [`AdaptateManifest`]; `observed` may be null.
/// - `out_admitted` must point to writable storage for one `*mut AdaptateAdmitted`.
#[no_mangle]
pub unsafe extern "C" fn adaptate_admit(
    payload_ptr: *const u8,
    payload_len: usize,
    manifest: *const AdaptateManifest,
    observed: *const AdaptateObserved,
    out_admitted: *mut *mut AdaptateAdmitted,
) -> AdaptateStatus {
    guard(|| {
        if out_admitted.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        // Fail closed: always clear the output pointer before validation.
        // SAFETY: `out_admitted` was checked non-null.
        unsafe {
            *out_admitted = ptr::null_mut();
        }
        if manifest.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        let payload = match read_bytes(payload_ptr, payload_len) {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        // SAFETY: `manifest` was checked non-null.
        let manifest_parsed = match read_manifest(unsafe { &*manifest }) {
            Ok(m) => m,
            Err(status) => return status,
        };
        let observed_parsed = match read_observed(observed) {
            Ok(o) => o,
            Err(status) => return status,
        };
        match admit_owned(payload.to_vec(), &manifest_parsed, &observed_parsed) {
            Ok(admitted) => {
                let handle = Box::into_raw(Box::new(AdaptateAdmitted { inner: admitted }));
                // SAFETY: `out_admitted` was checked non-null.
                unsafe {
                    *out_admitted = handle;
                }
                AdaptateStatus::Ok
            }
            Err(failure) => status_from_verify_failure(failure),
        }
    })
}

/// # Safety
/// `admitted` must be null or a live handle returned by [`adaptate_admit`].
#[no_mangle]
pub unsafe extern "C" fn adaptate_admitted_data(admitted: *const AdaptateAdmitted) -> *const u8 {
    if admitted.is_null() {
        return ptr::null();
    }
    // SAFETY: `admitted` is a live handle returned by `adaptate_admit`.
    unsafe { (*admitted).inner.as_bytes().as_ptr() }
}

/// # Safety
/// `admitted` must be null or a live handle returned by [`adaptate_admit`].
#[no_mangle]
pub unsafe extern "C" fn adaptate_admitted_len(admitted: *const AdaptateAdmitted) -> usize {
    if admitted.is_null() {
        return 0;
    }
    // SAFETY: `admitted` is a live handle returned by `adaptate_admit`.
    unsafe { (*admitted).inner.len() }
}

/// # Safety
/// - `admitted` must be a live handle returned by [`adaptate_admit`] (or null).
/// - `out_hex64` must be valid for `out_cap` writable bytes (at least 64 bytes).
#[no_mangle]
pub unsafe extern "C" fn adaptate_admitted_sha256_hex(
    admitted: *const AdaptateAdmitted,
    out_hex64: *mut u8,
    out_cap: usize,
) -> AdaptateStatus {
    guard(|| {
        if admitted.is_null() || out_hex64.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        if out_cap < 64 {
            return AdaptateStatus::ErrBufferTooSmall;
        }
        // SAFETY: `admitted` is a live handle returned by `adaptate_admit`.
        let hex = unsafe { (*admitted).inner.sha256_hex() };
        // SAFETY: `out_hex64` is non-null with capacity >= 64 bytes.
        unsafe {
            ptr::copy_nonoverlapping(hex.as_ptr(), out_hex64, 64);
        }
        AdaptateStatus::Ok
    })
}

/// # Safety
/// `admitted` must be null or a live handle returned by [`adaptate_admit`] freed at most once.
#[no_mangle]
pub unsafe extern "C" fn adaptate_admitted_free(admitted: *mut AdaptateAdmitted) {
    if admitted.is_null() {
        return;
    }
    // SAFETY: `admitted` came from `adaptate_admit` and is freed once.
    unsafe {
        drop(Box::from_raw(admitted));
    }
}

#[no_mangle]
pub extern "C" fn adaptate_partial_feed_new(max_depth: usize) -> *mut AdaptatePartialFeed {
    let inner = if max_depth == 0 {
        PartialFeed::new()
    } else {
        PartialFeed::with_max_depth(max_depth)
    };
    let initial = PartialStep {
        value: None,
        complete: false,
        open_path: Vec::new(),
        tail_open: false,
        error: None,
    };
    Box::into_raw(Box::new(AdaptatePartialFeed {
        inner,
        last_step: initial,
        last_value_json: None,
    }))
}

/// # Safety
/// `feed` must be null or a live handle returned by [`adaptate_partial_feed_new`] freed at most once.
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_free(feed: *mut AdaptatePartialFeed) {
    if feed.is_null() {
        return;
    }
    // SAFETY: `feed` came from `adaptate_partial_feed_new` and is freed once.
    unsafe {
        drop(Box::from_raw(feed));
    }
}

/// # Safety
/// - `feed` must be a live handle returned by [`adaptate_partial_feed_new`].
/// - `chunk_ptr` must be valid for `chunk_len` readable bytes (or null when `chunk_len == 0`).
/// - `out_info` must be valid for one writable [`AdaptateStepInfo`].
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_push(
    feed: *mut AdaptatePartialFeed,
    chunk_ptr: *const u8,
    chunk_len: usize,
    out_info: *mut AdaptateStepInfo,
) -> AdaptateStatus {
    guard(|| {
        if feed.is_null() || out_info.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        let chunk = match read_bytes(chunk_ptr, chunk_len) {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        // SAFETY: `feed` is a live handle returned by `adaptate_partial_feed_new`.
        let feed = unsafe { &mut *feed };
        let step = feed.inner.push(chunk);
        let info = step_info(&step);
        feed.last_step = step;
        feed.last_value_json = None;
        // SAFETY: `out_info` was checked non-null.
        unsafe {
            *out_info = info;
        }
        info.error
    })
}

/// # Safety
/// - `feed` must be a live handle returned by [`adaptate_partial_feed_new`].
/// - `out_info` must be valid for one writable [`AdaptateStepInfo`].
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_finish(
    feed: *mut AdaptatePartialFeed,
    out_info: *mut AdaptateStepInfo,
) -> AdaptateStatus {
    guard(|| {
        if feed.is_null() || out_info.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        // SAFETY: `feed` is a live handle returned by `adaptate_partial_feed_new`.
        let feed = unsafe { &mut *feed };
        let step = feed.inner.finish();
        let info = step_info(&step);
        feed.last_step = step;
        feed.last_value_json = None;
        // SAFETY: `out_info` was checked non-null.
        unsafe {
            *out_info = info;
        }
        info.error
    })
}

/// # Safety
/// - `feed` must be a live handle returned by [`adaptate_partial_feed_new`].
/// - `out_segment` must be valid for one writable [`AdaptatePathSegment`].
/// - Any borrowed `key_ptr` written to `out_segment` is valid until the next push/finish/free on `feed`.
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_open_path_at(
    feed: *const AdaptatePartialFeed,
    index: usize,
    out_segment: *mut AdaptatePathSegment,
) -> AdaptateStatus {
    guard(|| {
        if feed.is_null() || out_segment.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        // SAFETY: `feed` is a live handle.
        let feed = unsafe { &*feed };
        let Some(segment) = feed.last_step.open_path.get(index) else {
            return AdaptateStatus::ErrOutOfRange;
        };
        let out = match segment {
            PathSegment::Key(key) => AdaptatePathSegment {
                kind: AdaptatePathKind::Key,
                key_ptr: key.as_ptr(),
                key_len: key.len(),
                index: 0,
            },
            PathSegment::Index(idx) => AdaptatePathSegment {
                kind: AdaptatePathKind::Index,
                key_ptr: ptr::null(),
                key_len: 0,
                index: *idx,
            },
        };
        // SAFETY: `out_segment` was checked non-null.
        unsafe {
            *out_segment = out;
        }
        AdaptateStatus::Ok
    })
}

/// # Safety
/// - `feed` must be a live handle returned by [`adaptate_partial_feed_new`].
/// - `path_ptr` must be valid for `path_len` readable [`AdaptatePathSegment`] items (or null when `path_len == 0`).
/// - `out_settled` must be valid for one writable `bool`.
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_is_settled(
    feed: *const AdaptatePartialFeed,
    path_ptr: *const AdaptatePathSegment,
    path_len: usize,
    out_settled: *mut bool,
) -> AdaptateStatus {
    guard(|| {
        if feed.is_null() || out_settled.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        let path = match decode_path(path_ptr, path_len) {
            Ok(p) => p,
            Err(status) => return status,
        };
        // SAFETY: `feed` is a live handle and `out_settled` is non-null.
        unsafe {
            *out_settled = (*feed).last_step.is_settled(&path);
        }
        AdaptateStatus::Ok
    })
}

/// # Safety
/// - `feed` must be a live handle returned by [`adaptate_partial_feed_new`].
/// - `out_len` must be valid for one writable `usize`.
/// - When `out_ptr` is non-null, it must be valid for `out_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn adaptate_partial_feed_value_json(
    feed: *mut AdaptatePartialFeed,
    out_ptr: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> AdaptateStatus {
    guard(|| {
        if feed.is_null() || out_len.is_null() {
            return AdaptateStatus::ErrNullPtr;
        }
        // SAFETY: `feed` is a live handle.
        let feed = unsafe { &mut *feed };
        if feed.last_value_json.is_none() {
            let Some(value) = &feed.last_step.value else {
                return AdaptateStatus::ErrInvalidJson;
            };
            feed.last_value_json = Some(encode_json_value(value));
        }
        let json = feed.last_value_json.as_deref().unwrap_or_default();
        let bytes = json.as_bytes();
        if bytes.len() > MAX_OUTPUT_BYTES {
            return AdaptateStatus::ErrOutputTooLarge;
        }
        // SAFETY: `out_len` was checked non-null.
        unsafe {
            *out_len = bytes.len();
        }
        if out_ptr.is_null() || out_cap < bytes.len() {
            return AdaptateStatus::ErrBufferTooSmall;
        }
        // SAFETY: `out_ptr` is non-null and `out_cap >= bytes.len()`.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr, bytes.len());
        }
        AdaptateStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use adaptate_core::sha256_hex;

    fn make_manifest(digest: &str) -> AdaptateManifest {
        AdaptateManifest {
            sha256_hex: digest.as_ptr(),
            sha256_hex_len: digest.len(),
            has_min_bytes: false,
            min_bytes: 0,
            has_max_bytes: false,
            max_bytes: 0,
            has_exact_bytes: false,
            exact_bytes: 0,
            mime: ptr::null(),
            mime_len: 0,
            filename: ptr::null(),
            filename_len: 0,
        }
    }

    #[test]
    fn admit_and_sha256_round_trip_and_fail_closed() {
        unsafe {
            let payload = b"synthetic-payload";
            let expected = sha256_hex(payload);

            let mut hex_buf = [0u8; 64];
            assert_eq!(
                adaptate_sha256_hex(payload.as_ptr(), payload.len(), hex_buf.as_mut_ptr(), 64),
                AdaptateStatus::Ok
            );
            assert_eq!(str::from_utf8(&hex_buf).unwrap(), expected);
            assert_eq!(
                adaptate_sha256_hex(payload.as_ptr(), payload.len(), hex_buf.as_mut_ptr(), 32),
                AdaptateStatus::ErrBufferTooSmall
            );

            let mut manifest = make_manifest(&expected);
            manifest.has_exact_bytes = true;
            manifest.exact_bytes = payload.len() as u64;
            let mime = b"application/json";
            manifest.mime = mime.as_ptr();
            manifest.mime_len = mime.len();
            let observed = AdaptateObserved {
                mime: b" Application/JSON ".as_ptr(),
                mime_len: 18,
                filename: ptr::null(),
                filename_len: 0,
            };

            let mut handle: *mut AdaptateAdmitted = ptr::null_mut();
            assert_eq!(
                adaptate_admit(
                    payload.as_ptr(),
                    payload.len(),
                    &manifest,
                    &observed,
                    &mut handle
                ),
                AdaptateStatus::Ok
            );
            assert!(!handle.is_null());
            assert_eq!(adaptate_admitted_len(handle), payload.len());
            let data =
                slice::from_raw_parts(adaptate_admitted_data(handle), adaptate_admitted_len(handle));
            assert_eq!(data, payload);
            let mut admitted_hex = [0u8; 64];
            assert_eq!(
                adaptate_admitted_sha256_hex(handle, admitted_hex.as_mut_ptr(), 64),
                AdaptateStatus::Ok
            );
            assert_eq!(str::from_utf8(&admitted_hex).unwrap(), expected);
            adaptate_admitted_free(handle);
            adaptate_admitted_free(ptr::null_mut());

            // Failure leaves out_admitted null.
            let mut bad_handle: *mut AdaptateAdmitted = ptr::dangling_mut::<AdaptateAdmitted>();
            assert_eq!(
                adaptate_admit(b"bad".as_ptr(), 3, &manifest, &observed, &mut bad_handle),
                AdaptateStatus::ErrSizeMismatch
            );
            assert!(bad_handle.is_null());

            let empty_manifest = make_manifest("");
            assert_eq!(
                adaptate_admit(
                    payload.as_ptr(),
                    payload.len(),
                    &empty_manifest,
                    ptr::null(),
                    &mut bad_handle
                ),
                AdaptateStatus::ErrMissingDigest
            );
            assert!(bad_handle.is_null());
        }
    }

    #[test]
    fn partial_feed_tracks_frontier_settled_and_two_call_json() {
        unsafe {
            let feed = adaptate_partial_feed_new(0);
            assert!(!feed.is_null());

            let mut info = AdaptateStepInfo {
                has_value: false,
                complete: false,
                tail_open: false,
                error: AdaptateStatus::Ok,
                open_path_len: 0,
            };
            let chunk1 = br#"{"comments":["c1","c"#;
            assert_eq!(
                adaptate_partial_feed_push(feed, chunk1.as_ptr(), chunk1.len(), &mut info),
                AdaptateStatus::Ok
            );
            assert!(info.has_value);
            assert!(!info.complete);
            assert!(info.tail_open);
            assert_eq!(info.open_path_len, 2);

            let mut seg0 = AdaptatePathSegment {
                kind: AdaptatePathKind::Index,
                key_ptr: ptr::null(),
                key_len: 0,
                index: 0,
            };
            assert_eq!(
                adaptate_partial_feed_open_path_at(feed, 0, &mut seg0),
                AdaptateStatus::Ok
            );
            assert_eq!(seg0.kind, AdaptatePathKind::Key);
            let key0 = slice::from_raw_parts(seg0.key_ptr, seg0.key_len);
            assert_eq!(key0, b"comments");

            let mut seg1 = seg0;
            assert_eq!(
                adaptate_partial_feed_open_path_at(feed, 1, &mut seg1),
                AdaptateStatus::Ok
            );
            assert_eq!(seg1.kind, AdaptatePathKind::Index);
            assert_eq!(seg1.index, 1);
            assert_eq!(
                adaptate_partial_feed_open_path_at(feed, 2, &mut seg1),
                AdaptateStatus::ErrOutOfRange
            );

            let settled_path = [
                AdaptatePathSegment {
                    kind: AdaptatePathKind::Key,
                    key_ptr: b"comments".as_ptr(),
                    key_len: 8,
                    index: 0,
                },
                AdaptatePathSegment {
                    kind: AdaptatePathKind::Index,
                    key_ptr: ptr::null(),
                    key_len: 0,
                    index: 0,
                },
            ];
            let mut settled = false;
            assert_eq!(
                adaptate_partial_feed_is_settled(feed, settled_path.as_ptr(), 2, &mut settled),
                AdaptateStatus::Ok
            );
            assert!(settled);

            let mut needed = 0usize;
            assert_eq!(
                adaptate_partial_feed_value_json(feed, ptr::null_mut(), 0, &mut needed),
                AdaptateStatus::ErrBufferTooSmall
            );
            let mut buf = vec![0u8; needed];
            assert_eq!(
                adaptate_partial_feed_value_json(feed, buf.as_mut_ptr(), buf.len(), &mut needed),
                AdaptateStatus::Ok
            );
            assert_eq!(
                str::from_utf8(&buf[..needed]).unwrap(),
                r#"{"comments":["c1","c"]}"#
            );

            let chunk2 = br#"2"]}"#;
            assert_eq!(
                adaptate_partial_feed_push(feed, chunk2.as_ptr(), chunk2.len(), &mut info),
                AdaptateStatus::Ok
            );
            assert!(info.complete);
            assert!(!info.tail_open);
            assert_eq!(info.open_path_len, 0);

            adaptate_partial_feed_free(feed);
            adaptate_partial_feed_free(ptr::null_mut());
        }
    }
}
