---
title: "Runtime verification"
description: "Fail-closed in-memory hooks that verify a buffer before any bytes are written to disk."
answer: "admit runs the in-memory checks and returns a Result. The ok value is the same bytes, branded as Admitted, and a Sink accepts only those bytes. A failed check or an empty manifest stays on the error track, so nothing is written."
faq:
  - question: "What happens when a check fails?"
    answer: "The hook fails closed. Nothing is stored. You get a typed error for the check that failed, and the buffer is discarded."
  - question: "Can I add my own check?"
    answer: "Yes. Built-in hooks cover hash and metadata. Pass formal or custom verifiers for a spec or an extra property. Antivirus engines are out of scope."
---

# Runtime verification

A download or a stream should not touch the disk until it has been checked. [Issue 84](https://github.com/p10ns11y/adaptate/issues/84) is covered by `@adaptate/core/verify`.

```mermaid
flowchart LR
  Bytes["buffer"] --> VerifyBuf["verifyBuffer"]
  Chunks["chunks"] --> VerifyStream["verifyStream"]
  VerifyBuf -->|"ok"| Keep["checked bytes"]
  VerifyBuf -->|"fail"| Drop["discard, typed error"]
  VerifyStream -->|"ok"| Keep
  VerifyStream -->|"fail"| Drop
```

| Check | When it runs | On failure |
| --- | --- | --- |
| SHA-256 (or SHA-384 / SHA-512) | Over the in-memory bytes | Typed hash error, bytes discarded |
| Size, media type, name | Against an expected manifest | Typed metadata error, bytes discarded |
| Formal spec or custom verifier | After the built-in checks, still in memory | Typed verifier error, bytes discarded |

```ts
import { verifyBuffer, verifyStream } from "@adaptate/core/verify";

const checked = await verifyBuffer(bytes, {
  hash: { value: expectedSha256 },
  size: bytes.byteLength,
});

if (!checked.ok) {
  checked.failures;
}

const streamed = await verifyStream(chunks, {
  hash: { algorithm: "SHA-256", value: expectedSha256 },
});
```

`@adaptate/core/verify` is part of zero-dependency `@adaptate/core`. For a large or batched buffer, `@adaptate/accel` can size-route the same kind of check; see [Acceleration](accel.md). Pair this with [`makeFeed`](v3.md) when the bytes arrive as a stream.

## Admitted bytes

`verifyBuffer` tells you the checks passed. It does not stop a later line from writing the original `Uint8Array`. `admit` and `admitStream` run those same checks and, only on success, return the existing [`Result`](choke-points.md) ok track with the bytes branded as `Admitted`. The brand is type-only, with no runtime cost and no runtime check. The ok value is the same `Uint8Array` the verifier returned, with no wrapper and no copy.

`admitStream` buffers the whole stream in memory before it checks. There is no size cap. A source that throws is an `err` on that same `Result`, shaped as `{ check: "custom", message }`. The sink is not called.

A `Sink` is a function that accepts `Admitted` and rejects a raw `Uint8Array`. The sink stays in your code. Adaptate does not open files.

```ts
import { admit, type Sink } from "@adaptate/core/admit";

let sink: Sink = async (bytes) => {
  await writeFile(path, bytes);
};

let checked = await admit(bytes, { hash: { value: expectedSha256 } });
if (checked.ok) await sink(checked.value);
```

A wrong hash or an empty manifest is `err`. That branch has no `Admitted` value, so the sink is not called. `@adaptate/accel` exports its own `admit` for the same `Admitted` type. It uses the existing size router, and JavaScript stays the default under ~32 KiB and whenever an optional backend is missing.

```ts
import { admit } from "@adaptate/accel";
import type { Sink } from "@adaptate/core/admit";

let checked = await admit(bytes, { sha256: expectedDigest });
if (checked.ok) await sink(checked.value);
```

The file below is typechecked and run by the site tests. It is the choke-point pattern: `parseStream` returns a `Result`, and `admit` puts verified bytes on that same track.

<!-- snippet: usages/admit.ts -->
```ts
import { admit, type Sink } from "@adaptate/core/admit";
import { parseStream } from "@adaptate/core/result";
import { z } from "zod";

let toolCall = z.object({
  tool: z.string().min(1),
  args: z.record(z.string(), z.unknown()),
});

export async function readToolCall(chunks: AsyncIterable<string>) {
  for await (let step of parseStream(chunks, toolCall)) {
    if (step.done) return step.result;
  }
  return undefined;
}

export async function writeIfAdmitted(
  bytes: Uint8Array,
  digest: string,
  write: Sink,
): Promise<"stored" | "rejected"> {
  let checked = await admit(bytes, {
    hash: { value: digest },
    size: bytes.byteLength,
  });
  if (!checked.ok) return "rejected";
  await write(checked.value);
  return "stored";
}
```
<!-- /snippet -->

This page is under Advanced because the hooks check untrusted buffers in memory, not ordinary fields on a small tool-call chunk. If a hook cannot decide, it does not write.
