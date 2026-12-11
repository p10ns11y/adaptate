---
title: "App layout"
description: "Organs, circulation, timescales, and demand-driven wake stay recipes. admit and parseStream stay the API."
answer: "Lay an app out as organs joined by streams. Untrusted JSON becomes a Result only through parse or parseStream. admit brands bytes that passed every check, and a Sink accepts only those bytes. Heavier backends wake when a buffer is large; JavaScript stays the default."
faq:
  - question: "Which of these ideas are functions?"
    answer: "None. Organs, circulation, timescales, and demand-driven wake are names for how you lay an app out. The functions are parse, parseStream, admit, and the accel router that already exists."
  - question: "Where does a write sit?"
    answer: "After admit returns ok. Pass that Admitted value to a Sink. The error branch has no Admitted value, so a failing hash never reaches the sink."
---

# App layout

These names describe layout. They are not types, and this library does not ship a framework around them.

| Name | What it asks you to do | What you call |
| --- | --- | --- |
| Organ | Give one module one job: transform a schema, read a stream, or check bytes. | `transformSchema`, `parseStream`, `admit` |
| Circulation | Move values as streams, and leave an organ only as a `Result`. | `parseStream`, async iterables |
| Timescale | Keep a small chunk on the JS parser. Reach for a heavier backend only when the buffer is large. | `@adaptate/accel` size router, JS under ~32 KiB |
| Demand-driven wake | Run a backend when a caller asks for a check, not on a timer. If the optional backend is missing, stay on JavaScript. | `admit` from `@adaptate/accel` |

```mermaid
flowchart LR
  Input["untrusted input"] --> Parse["parse or parseStream"]
  Parse --> Result["Result"]
  Bytes["bytes"] --> Admit["admit"]
  Admit --> Result
  Result -->|"ok Admitted"| Sink["Sink"]
  Result -->|"err"| Drop["nothing written"]
```

## parseStream

A tool call that is still arriving stays on the Result track. The last step is the full value, or an error when the stream ends without one complete JSON value.

```ts
import { z } from "zod";
import { parseStream } from "@adaptate/core/result";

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
```

## admit, then the sink

The router version some sketches pass a `store` callback and return a stored/not-stored object. That object would sit beside `Result`. `admit` returns `Result<Admitted>` instead, and the sink stays in your code. `@adaptate/accel` `admit` uses the router that is already there. It does not add a second router. JavaScript is the default path.

```ts
import { admit } from "@adaptate/accel";
import type { Sink } from "@adaptate/core/admit";

export async function storeIfAdmitted(bytes: Uint8Array, sha256: string, write: Sink) {
  let checked = await admit(bytes, { sha256 });
  if (!checked.ok) return { stored: false as const, reason: checked.error.reason };
  await write(checked.value);
  return { stored: true as const };
}
```

Without the optional accel package, call `admit` from `@adaptate/core/admit` with the core manifest (`hash`, `size`, `mime`, `name`). The `Admitted` type is the same, so the sink does not care which function produced it. The checked file is [Runtime verification](verification.md). The JSON track is [Find your choke points](choke-points.md).
