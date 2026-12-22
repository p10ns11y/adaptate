# @adaptate/native

Optional Node-API wrapper for hashing, batch manifest checks, and streaming UTF-8 JSON.

```sh
pnpm add @adaptate/native
```

The matching platform package is an optional dependency of `@adaptate/native` and installs automatically:

| Package | Host |
| --- | --- |
| `@adaptate/native-linux-x64-gnu` | linux x64 glibc |
| `@adaptate/native-linux-arm64-gnu` | linux arm64 glibc |
| `@adaptate/native-darwin-x64` | macOS x64 |
| `@adaptate/native-darwin-arm64` | macOS arm64 |
| `@adaptate/native-win32-x64-msvc` | Windows x64 |

`isAvailable()` is `false` when that package is missing. GPU hashing runs only at or above 4 MiB, and only when a hardware GPU is present.

```ts
import { hashPayload, isAvailable } from "@adaptate/native";

if (isAvailable()) {
  const digest = await hashPayload(bytes);
}
```

Node `>=24`.

| Doc | |
| --- | --- |
| [Acceleration](../../docs/accel.md) | Native, WASM, and GPU routing |
| [Subpaths](../../docs/subpaths.md) | Optional packages sit outside core |
| [Development](../../docs/development.md) | pnpm at the repo root |

Repository: [p10ns11y/adaptate](https://github.com/p10ns11y/adaptate)

MIT
