# @adaptate/wasm

Optional `wasm32-simd128` wrapper for in-memory manifest checks and streaming UTF-8 JSON.

```sh
pnpm add @adaptate/wasm
```

Node loads `adaptate_accel.wasm` from this package. Browsers should import `@adaptate/wasm/runtime` so `node:fs` does not enter the bundle.

```ts
import { hashPayload, isAvailable } from "@adaptate/wasm";

if (isAvailable()) {
  const digest = await hashPayload(bytes);
}
```

Exports: `.` and `./runtime`. Node `>=24`.

| Doc | |
| --- | --- |
| [Acceleration](../../docs/accel.md) | Native, WASM, and GPU routing |
| [Subpaths](../../docs/subpaths.md) | Browser import of `./runtime` |
| [Development](../../docs/development.md) | pnpm at the repo root |

Repository: [p10ns11y/adaptate](https://github.com/p10ns11y/adaptate)

MIT
