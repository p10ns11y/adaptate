#include "adaptate.h"

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int sink_write(const adaptate_admitted_t *admitted, const uint8_t *expected, size_t expected_len) {
    assert(admitted != NULL);
    assert(adaptate_admitted_len(admitted) == expected_len);
    assert(memcmp(adaptate_admitted_data(admitted), expected, expected_len) == 0);
    return 0;
}

static void test_admit_and_fail_closed(void) {
    const uint8_t payload[] = "synthetic-payload";
    const size_t payload_len = sizeof(payload) - 1;

    uint8_t digest_hex[64];
    assert(adaptate_sha256_hex(payload, payload_len, digest_hex, sizeof(digest_hex)) == ADAPTATE_OK);
    assert(adaptate_sha256_hex(payload, payload_len, digest_hex, 32) == ADAPTATE_ERR_BUFFER_TOO_SMALL);

    const char *mime = "application/json";
    const char *obs_mime = " Application/JSON ";
    const char *filename = "note.txt";

    adaptate_manifest_t manifest = {0};
    manifest.sha256_hex = (const char *)digest_hex;
    manifest.sha256_hex_len = sizeof(digest_hex);
    manifest.has_exact_bytes = true;
    manifest.exact_bytes = payload_len;
    manifest.mime = mime;
    manifest.mime_len = strlen(mime);
    manifest.filename = filename;
    manifest.filename_len = strlen(filename);

    adaptate_observed_t observed = {0};
    observed.mime = obs_mime;
    observed.mime_len = strlen(obs_mime);
    observed.filename = filename;
    observed.filename_len = strlen(filename);

    adaptate_admitted_t *admitted = NULL;
    assert(adaptate_admit(payload, payload_len, &manifest, &observed, &admitted) == ADAPTATE_OK);
    assert(admitted != NULL);
    assert(sink_write(admitted, payload, payload_len) == 0);

    uint8_t admitted_hex[64];
    assert(adaptate_admitted_sha256_hex(admitted, admitted_hex, sizeof(admitted_hex)) == ADAPTATE_OK);
    assert(memcmp(admitted_hex, digest_hex, 64) == 0);
    adaptate_admitted_free(admitted);

    /* Fail-closed checks */
    adaptate_admitted_t *bad = NULL;
    adaptate_manifest_t empty = {0};
    assert(adaptate_admit(payload, payload_len, &empty, NULL, &bad) == ADAPTATE_ERR_MISSING_DIGEST);
    assert(bad == NULL);

    adaptate_manifest_t bad_digest = {0};
    bad_digest.sha256_hex = "abcd";
    bad_digest.sha256_hex_len = 4;
    assert(adaptate_admit(payload, payload_len, &bad_digest, NULL, &bad) == ADAPTATE_ERR_INVALID_DIGEST);
    assert(bad == NULL);

    adaptate_manifest_t bad_bounds = manifest;
    bad_bounds.has_min_bytes = true;
    bad_bounds.min_bytes = 100;
    bad_bounds.has_max_bytes = true;
    bad_bounds.max_bytes = 10;
    assert(adaptate_admit(payload, payload_len, &bad_bounds, &observed, &bad) == ADAPTATE_ERR_INVALID_MANIFEST);
    assert(bad == NULL);

    const uint8_t tampered[] = "synthetic-payloae";
    assert(adaptate_admit(tampered, sizeof(tampered) - 1, &manifest, &observed, &bad) == ADAPTATE_ERR_HASH_MISMATCH);
    assert(bad == NULL);

    adaptate_observed_t wrong_mime = observed;
    wrong_mime.mime = "text/plain";
    wrong_mime.mime_len = strlen("text/plain");
    assert(adaptate_admit(payload, payload_len, &manifest, &wrong_mime, &bad) == ADAPTATE_ERR_MIME_MISMATCH);
    assert(bad == NULL);

    adaptate_observed_t wrong_name = observed;
    wrong_name.filename = "Note.txt";
    wrong_name.filename_len = strlen("Note.txt");
    assert(adaptate_admit(payload, payload_len, &manifest, &wrong_name, &bad) == ADAPTATE_ERR_FILENAME_MISMATCH);
    assert(bad == NULL);
}

static void test_partial_feed(void) {
    adaptate_partial_feed_t *feed = adaptate_partial_feed_new(0);
    assert(feed != NULL);

    const char *chunk1 = "{\"comments\":[\"c1\",\"c";
    adaptate_step_info_t info = {0};
    assert(adaptate_partial_feed_push(feed, (const uint8_t *)chunk1, strlen(chunk1), &info) == ADAPTATE_OK);
    assert(info.has_value);
    assert(!info.complete);
    assert(info.tail_open);
    assert(info.open_path_len == 2);

    adaptate_path_segment_t seg0 = {0};
    assert(adaptate_partial_feed_open_path_at(feed, 0, &seg0) == ADAPTATE_OK);
    assert(seg0.kind == ADAPTATE_PATH_KEY);
    assert(seg0.key_len == strlen("comments"));
    assert(memcmp(seg0.key_ptr, "comments", seg0.key_len) == 0);

    adaptate_path_segment_t seg1 = {0};
    assert(adaptate_partial_feed_open_path_at(feed, 1, &seg1) == ADAPTATE_OK);
    assert(seg1.kind == ADAPTATE_PATH_INDEX);
    assert(seg1.index == 1);

    adaptate_path_segment_t settled_path[2] = {
        { ADAPTATE_PATH_KEY, "comments", strlen("comments"), 0 },
        { ADAPTATE_PATH_INDEX, NULL, 0, 0 }
    };
    bool settled = false;
    assert(adaptate_partial_feed_is_settled(feed, settled_path, 2, &settled) == ADAPTATE_OK);
    assert(settled);

    adaptate_path_segment_t open_path[2] = {
        { ADAPTATE_PATH_KEY, "comments", strlen("comments"), 0 },
        { ADAPTATE_PATH_INDEX, NULL, 0, 1 }
    };
    assert(adaptate_partial_feed_is_settled(feed, open_path, 2, &settled) == ADAPTATE_OK);
    assert(!settled);

    /* Two-call JSON serialization */
    size_t needed = 0;
    assert(adaptate_partial_feed_value_json(feed, NULL, 0, &needed) == ADAPTATE_ERR_BUFFER_TOO_SMALL);
    uint8_t *buf = (uint8_t *)malloc(needed);
    assert(buf != NULL);
    assert(adaptate_partial_feed_value_json(feed, buf, needed, &needed) == ADAPTATE_OK);
    const char *expected1 = "{\"comments\":[\"c1\",\"c\"]}";
    assert(needed == strlen(expected1));
    assert(memcmp(buf, expected1, needed) == 0);
    free(buf);

    const char *chunk2 = "2\"]}";
    assert(adaptate_partial_feed_push(feed, (const uint8_t *)chunk2, strlen(chunk2), &info) == ADAPTATE_OK);
    assert(info.complete);
    assert(!info.tail_open);
    assert(info.open_path_len == 0);

    assert(adaptate_partial_feed_is_settled(feed, open_path, 2, &settled) == ADAPTATE_OK);
    assert(settled);

    adaptate_partial_feed_free(feed);

    /* Malformed / glued token must not settle */
    adaptate_partial_feed_t *bad_feed = adaptate_partial_feed_new(0);
    const char *glued = "{\"a\":truex}";
    assert(adaptate_partial_feed_push(bad_feed, (const uint8_t *)glued, strlen(glued), &info) == ADAPTATE_OK);
    assert(!info.complete);
    assert(info.tail_open);
    adaptate_path_segment_t path_a = { ADAPTATE_PATH_KEY, "a", 1, 0 };
    assert(adaptate_partial_feed_is_settled(bad_feed, &path_a, 1, &settled) == ADAPTATE_OK);
    assert(!settled);
    adaptate_partial_feed_free(bad_feed);
}

int main(void) {
    test_admit_and_fail_closed();
    test_partial_feed();
    puts("adaptate C11 smoke tests passed");
    return 0;
}
