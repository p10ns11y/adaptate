#ifndef ADAPTATE_H
#define ADAPTATE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if defined(__cplusplus)
  #if __cplusplus >= 201703L
    #define ADAPTATE_NODISCARD [[nodiscard]]
  #else
    #define ADAPTATE_NODISCARD
  #endif
#elif defined(__STDC_VERSION__) && __STDC_VERSION__ >= 202311L
  #define ADAPTATE_NODISCARD [[nodiscard]]
#elif defined(__GNUC__) || defined(__clang__)
  #define ADAPTATE_NODISCARD __attribute__((warn_unused_result))
#else
  #define ADAPTATE_NODISCARD
#endif

#ifdef __cplusplus
extern "C" {
#endif

/** Status codes returned by all Adaptate C ABI functions. */
typedef enum adaptate_status {
    ADAPTATE_OK = 0,
    ADAPTATE_ERR_NULL_PTR = 1,
    ADAPTATE_ERR_INVALID_UTF8 = 2,
    ADAPTATE_ERR_TRUNCATED_UTF8 = 3,
    ADAPTATE_ERR_INVALID_JSON = 4,
    ADAPTATE_ERR_TRUNCATED_JSON = 5,
    ADAPTATE_ERR_BUFFER_TOO_SMALL = 6,
    ADAPTATE_ERR_OUTPUT_TOO_LARGE = 7,
    ADAPTATE_ERR_MISSING_DIGEST = 8,
    ADAPTATE_ERR_INVALID_DIGEST = 9,
    ADAPTATE_ERR_INVALID_MANIFEST = 10,
    ADAPTATE_ERR_HASH_MISMATCH = 11,
    ADAPTATE_ERR_SIZE_MISMATCH = 12,
    ADAPTATE_ERR_SIZE_BELOW_MIN = 13,
    ADAPTATE_ERR_SIZE_ABOVE_MAX = 14,
    ADAPTATE_ERR_MIME_MISMATCH = 15,
    ADAPTATE_ERR_FILENAME_MISMATCH = 16,
    ADAPTATE_ERR_OUT_OF_RANGE = 17,
    ADAPTATE_ERR_PANIC = 18
} adaptate_status_t;

/** Typed in-memory verification manifest (no JSON serialization across FFI). */
typedef struct adaptate_manifest {
    const char *sha256_hex;
    size_t sha256_hex_len;
    bool has_min_bytes;
    uint64_t min_bytes;
    bool has_max_bytes;
    uint64_t max_bytes;
    bool has_exact_bytes;
    uint64_t exact_bytes;
    const char *mime;
    size_t mime_len;
    const char *filename;
    size_t filename_len;
} adaptate_manifest_t;

/** Observed metadata accompanying an untrusted payload. */
typedef struct adaptate_observed {
    const char *mime;
    size_t mime_len;
    const char *filename;
    size_t filename_len;
} adaptate_observed_t;

/** Opaque handle representing bytes that passed every check in adaptate_admit. */
typedef struct adaptate_admitted adaptate_admitted_t;

/** Kind of segment inside a JSON path. */
typedef enum adaptate_path_kind {
    ADAPTATE_PATH_KEY = 0,
    ADAPTATE_PATH_INDEX = 1
} adaptate_path_kind_t;

/** Borrowed JSON path segment (for ADAPTATE_PATH_KEY, key_ptr is valid until next feed mutation). */
typedef struct adaptate_path_segment {
    adaptate_path_kind_t kind;
    const char *key_ptr;
    size_t key_len;
    size_t index;
} adaptate_path_segment_t;

/** Summary metadata for the current step of an incremental partial JSON feed. */
typedef struct adaptate_step_info {
    bool has_value;
    bool complete;
    bool tail_open;
    adaptate_status_t error;
    size_t open_path_len;
} adaptate_step_info_t;

/** Opaque incremental partial JSON feed handle. */
typedef struct adaptate_partial_feed adaptate_partial_feed_t;

/**
 * Compute lowercase ASCII SHA-256 hex digest into out_hex64 (at least 64 bytes).
 */
ADAPTATE_NODISCARD adaptate_status_t adaptate_sha256_hex(
    const uint8_t *payload_ptr,
    size_t payload_len,
    uint8_t *out_hex64,
    size_t out_cap
);

/**
 * Verify payload in memory and, on ADAPTATE_OK, produce an opaque adaptate_admitted_t handle
 * that copies the verified bytes and must be freed with adaptate_admitted_free.
 * Passing raw uint8_t* to a sink accepting const adaptate_admitted_t* is a C type error.
 */
ADAPTATE_NODISCARD adaptate_status_t adaptate_admit(
    const uint8_t *payload_ptr,
    size_t payload_len,
    const adaptate_manifest_t *manifest,
    const adaptate_observed_t *observed,
    adaptate_admitted_t **out_admitted
);

const uint8_t *adaptate_admitted_data(const adaptate_admitted_t *admitted);
size_t adaptate_admitted_len(const adaptate_admitted_t *admitted);

ADAPTATE_NODISCARD adaptate_status_t adaptate_admitted_sha256_hex(
    const adaptate_admitted_t *admitted,
    uint8_t *out_hex64,
    size_t out_cap
);

void adaptate_admitted_free(adaptate_admitted_t *admitted);

/** Allocate a new incremental partial JSON feed (max_depth == 0 uses default 1024). */
ADAPTATE_NODISCARD adaptate_partial_feed_t *adaptate_partial_feed_new(size_t max_depth);

/** Free a feed returned by adaptate_partial_feed_new (safe on NULL). */
void adaptate_partial_feed_free(adaptate_partial_feed_t *feed);

/** Push a UTF-8 byte chunk into the feed and write summary metadata to out_info. */
ADAPTATE_NODISCARD adaptate_status_t adaptate_partial_feed_push(
    adaptate_partial_feed_t *feed,
    const uint8_t *chunk_ptr,
    size_t chunk_len,
    adaptate_step_info_t *out_info
);

/** Finish the stream (flushes trailing UTF-8 / root scalar checks) and write summary metadata. */
ADAPTATE_NODISCARD adaptate_status_t adaptate_partial_feed_finish(
    adaptate_partial_feed_t *feed,
    adaptate_step_info_t *out_info
);

/** Borrow open_path[index] from the latest step. Valid until the next push/finish/free. */
ADAPTATE_NODISCARD adaptate_status_t adaptate_partial_feed_open_path_at(
    const adaptate_partial_feed_t *feed,
    size_t index,
    adaptate_path_segment_t *out_segment
);

/** Check whether path[0..path_len] is settled at the latest step. */
ADAPTATE_NODISCARD adaptate_status_t adaptate_partial_feed_is_settled(
    const adaptate_partial_feed_t *feed,
    const adaptate_path_segment_t *path_ptr,
    size_t path_len,
    bool *out_settled
);

/**
 * Serialize the latest partial value as JSON into caller buffer out_ptr (length out_cap).
 * Two-call sizing: if out_ptr is NULL or out_cap < *out_len, sets *out_len to the required
 * byte length and returns ADAPTATE_ERR_BUFFER_TOO_SMALL without modifying out_ptr.
 * Returns ADAPTATE_ERR_INVALID_JSON if no value has been observed yet.
 */
ADAPTATE_NODISCARD adaptate_status_t adaptate_partial_feed_value_json(
    adaptate_partial_feed_t *feed,
    uint8_t *out_ptr,
    size_t out_cap,
    size_t *out_len
);

#ifdef __cplusplus
}
#endif

#endif /* ADAPTATE_H */
