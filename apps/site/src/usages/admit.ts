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
