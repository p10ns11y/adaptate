# adaptate-core

Pure-Rust core for Adaptate's choke-point admission, fail-closed manifest verification, and iterative incremental strict-JSON streaming.

## Modules

- `admit`: zero-cost typestate `Admitted<'a>` / `AdmittedBytes` handles (private fields, no public constructor) and `trait Sink`.
- `verify`: fail-closed in-memory manifest verification (`SHA-256` via constant-time comparison, `exact_bytes` / `min_bytes` / `max_bytes`, `mime`, `filename`) plus scoped-thread batch verification above 32 KiB.
- `partial_stream`: single-pass iterative `PartialFeed` emitting `PartialStep` with `open_path`, `tail_open`, and `is_settled`.
- `json_scan`: iterative RFC 8259 `StreamScanner` with configurable `max_depth`.
- `json_codec`: iterative (stack-safe) JSON serializer for `JsonValue`.
- `utf8` / `simd`: streaming `Utf8Carry` decoder with SSE2 / WASM SIMD128 ASCII fast path.

## Test

```sh
cargo test --manifest-path crates/adaptate-core/Cargo.toml
cargo clippy --manifest-path crates/adaptate-core/Cargo.toml --all-targets -- -D warnings
```
