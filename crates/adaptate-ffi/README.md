# adaptate-ffi

Typed C11 ABI (`include/adaptate.h`) and header-only C++20/23 wrapper (`include/adaptate.hpp`) over `adaptate-core`.

## Highlights

- **Typed manifest/observation structs** (`adaptate_manifest_t`, `adaptate_observed_t`) and `[[nodiscard]] adaptate_status_t` enum codes — no JSON serialization across FFI.
- **Opaque admission handle** (`adaptate_admitted_t` in C; move-only RAII `adaptate::Admitted` with private constructor in C++).
- **Caller-buffer streaming partial JSON feed** (`adaptate_partial_feed_*` / `adaptate::PartialFeed`) exposing `open_path`, `tail_open`, `is_settled`, and two-call `value_json` sizing.
- **Panic-safe C boundary** via `std::panic::catch_unwind`.

## Build & smoke tests

```sh
cargo build --manifest-path crates/adaptate-ffi/Cargo.toml --release
cargo test --manifest-path crates/adaptate-ffi/Cargo.toml
cc -std=c11 -Wall -Wextra -Werror -I crates/adaptate-ffi/include crates/adaptate-ffi/tests/c_smoke.c crates/adaptate-ffi/target/release/libadaptate_ffi.a -lpthread -ldl -lm -o adaptate_c_smoke && ./adaptate_c_smoke
c++ -std=c++20 -Wall -Wextra -Werror -I crates/adaptate-ffi/include crates/adaptate-ffi/tests/cpp_smoke.cpp crates/adaptate-ffi/target/release/libadaptate_ffi.a -lpthread -ldl -lm -o adaptate_cpp_smoke && ./adaptate_cpp_smoke
```
