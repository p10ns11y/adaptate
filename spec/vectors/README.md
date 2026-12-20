# Adaptate Conformance Vectors

Language-neutral golden fixtures shared across Adaptate implementations (`@adaptate/core`, `adaptate-core`, `adaptate-ffi`, and future Go/Python/C11 implementations).

## Files

- `utf8-carry.json`: valid multi-byte strings (tested across every byte split and byte-by-byte), invalid/overlong/surrogate byte sequences that must fail closed, and truncated trailing sequences reported on finish.
- `stream-frontier.json`: chunked strict JSON streams with expected step values, `complete`, `openPath`, `tailOpen`, `settled` / `unsettled` path assertions, malformed strings, glued tokens, duplicate keys, and split UTF-16 surrogate pairs.
- `verify-manifest.json`: in-memory payload verification cases covering success (lowercase/uppercase SHA-256, exact/min/max bytes, case-insensitive trimmed MIME, exact filename) and every fail-closed reason code.

## Running

- Rust: `cargo test --manifest-path crates/adaptate-core/Cargo.toml --test conformance`
