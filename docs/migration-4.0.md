---
title: "Migration 4.0"
description: "v4 brands bytes that passed admit. A Sink accepts Admitted bytes and rejects a raw Uint8Array."
answer: "v4 adds admit and admitStream on the existing Result track. The breaking change: sinks now require Admitted bytes. parse, parseStream, and verifyBuffer keep their current signatures. JavaScript stays the default accel path."
faq:
  - question: "Do I have to change parse or parseStream?"
    answer: "No. They still return a Result. Adopt admit only at the write that should require a passed check."
  - question: "What happens to verifyBuffer?"
    answer: "It still returns its own verdict and the same bytes. To make a write reject unchecked bytes, pass those bytes to admit and give the ok value to a Sink."
---

# Migration 3.0 → 4.0

## Sinks now require Admitted bytes

This is the breaking change. A `Sink` from `@adaptate/core/admit` accepts `Admitted` bytes and rejects a raw `Uint8Array` in the type checker. `admit` and `admitStream` are the functions that produce that brand, and only after every check passes. The brand adds no runtime field and no copy.

```ts
import { admit, type Sink } from "@adaptate/core/admit";

let sink: Sink = async (bytes) => {
  await writeFile(path, bytes);
};

let checked = await admit(bytes, { hash: { value: expectedSha256 } });
if (checked.ok) await sink(checked.value);
```

A failed hash or an empty manifest is `err`. That branch has no `Admitted` value, so the sink is not called and nothing is written.

What does not change:

- `parse` and `parseStream` stay the choke point for untrusted JSON. `admit` returns the same `Result` type; it does not add a second success type.
- `verifyBuffer` and `verifyStream` keep their signatures. The JS verifier is unchanged.
- `@adaptate/accel` still routes small buffers and missing optional backends to JavaScript. Its `admit` returns the same `Admitted` type after that router runs.
- Organs, circulation, timescales, and demand-driven wake stay a layout guide. See [App layout](layout.md). They are not a new API.
