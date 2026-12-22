# @adaptate/accel

Optional acceleration router. JavaScript scans and verifies by default. `@adaptate/native` and `@adaptate/wasm` load only when they are installed.

```sh
pnpm add @adaptate/accel
```

Depends on `@adaptate/core`. Optional: `@adaptate/native`, `@adaptate/wasm`. Node `>=24`. Skip this package for ordinary objects, buffers under ~32 KiB, and small streaming chunks.

```ts
import { verifyInMemory } from "@adaptate/accel";

const checked = await verifyInMemory(bytes, { sha256: expectedDigest });
```

`admit` runs that same router and returns the `Admitted` brand from `@adaptate/core/admit`.

| Doc | |
| --- | --- |
| [Acceleration](../../docs/accel.md) | When native, WASM, or GPU is considered |
| [Subpaths](../../docs/subpaths.md) | Optional packages sit outside core |
| [Development](../../docs/development.md) | pnpm at the repo root |

Repository: [p10ns11y/adaptate](https://github.com/p10ns11y/adaptate)

MIT
