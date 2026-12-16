// Compare native, wasm, and JavaScript hashes, verify results, and scanner snapshots.

import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { resolve } from "node:path";

import fc from "fast-check";

import { createStreamParser as createJavascriptParser, sha256Hex, verifyWithJavaScript } from "../packages/accel/build/index.es.js";
import {
  createStreamParser as createWasmParser,
  hashPayload as hashWasmPayload,
  verifyPayload as verifyWasmPayload,
} from "../packages/wasm/build/index.es.js";
import { readPlatformId, repositoryRoot } from "./accel-tarball.mjs";

const platformId = readPlatformId();
const binaryPath = resolve(repositoryRoot, "packages", `native-${platformId}`, "adaptate-accel.node");
const require = createRequire(import.meta.url);
const addon = require(binaryPath);
const textEncoder = new TextEncoder();
const snowBytes = textEncoder.encode('{"snow":"雪","title":"Pâté"}');
const snowSplit = snowBytes.indexOf(0xe9) + 1;

const inputArb = fc.oneof(
  fc.constant({ bytes: new Uint8Array(), splits: [] }),
  fc.constant({ bytes: snowBytes, splits: [snowSplit] }),
  fc.constant({ bytes: textEncoder.encode("{"), splits: [1] }),
  fc.constant({ bytes: textEncoder.encode('{"a":'), splits: [2, 4] }),
  fc.constant({ bytes: textEncoder.encode("[1,]"), splits: [0] }),
  fc.constant({ bytes: Uint8Array.of(0xff, 0xfe), splits: [1] }),
  fc.uint8Array({ minLength: 0, maxLength: 64 }).chain((bytes) => splitsFor(bytes)),
  fc.uint8Array({ minLength: 65, maxLength: 3072 }).chain((bytes) => splitsFor(bytes)),
  fc.string({ maxLength: 48 }).chain((value) => splitsFor(textEncoder.encode(JSON.stringify(value)))),
  fc.array(fc.integer({ min: -20, max: 20 }), { maxLength: 6 }).chain((values) => splitsFor(textEncoder.encode(JSON.stringify(values)))),
);

await fc.assert(
  fc.asyncProperty(inputArb, async (input) => {
    await agree(input.bytes, input.splits);
  }),
  { numRuns: 40 },
);
console.log(`native, wasm, and JavaScript agreed on ${platformId}`);

function splitsFor(bytes) {
  const upper = bytes.length;
  return fc
    .array(fc.integer({ min: 0, max: upper }), { minLength: 0, maxLength: 3 })
    .map((splits) => ({ bytes, splits }));
}

async function agree(bytes, splits) {
  const payload = Buffer.from(bytes);
  const digest = createHash("sha256").update(payload).digest("hex");
  const javascriptDigest = sha256Hex(payload);
  const nativeDigest = await addon.hashLargeBuffer(payload);
  const wasmDigest = await hashWasmPayload(payload);
  if (javascriptDigest !== digest || nativeDigest !== digest || wasmDigest !== digest) {
    throw new Error(`hash js=${javascriptDigest} native=${nativeDigest} wasm=${String(wasmDigest)} crypto=${digest}`);
  }

  const manifest = { sha256: digest };
  const wrongManifest = { sha256: "ab".repeat(32) };
  const javascriptMatch = await verifyWithJavaScript(payload, manifest, {}, "node");
  const javascriptMismatch = await verifyWithJavaScript(payload, wrongManifest, {}, "node");
  const nativeMatch = JSON.parse(await addon.verifyPayload(payload, JSON.stringify(manifest), "{}"));
  const nativeMismatch = JSON.parse(await addon.verifyPayload(payload, JSON.stringify(wrongManifest), "{}"));
  const wasmMatch = await verifyWasmPayload(payload, manifest, {});
  const wasmMismatch = await verifyWasmPayload(payload, wrongManifest, {});
  assertSame("verify match", javascriptMatch, nativeMatch, wasmMatch);
  assertSame("verify mismatch", javascriptMismatch, nativeMismatch, wasmMismatch);

  const javascriptParser = createJavascriptParser();
  const nativeScanner = new addon.NativeScanner();
  const wasmParser = await createWasmParser();
  if (!wasmParser.available) {
    throw new Error(`wasm scanner unavailable ${JSON.stringify(wasmParser)}`);
  }
  const cuts = [...new Set(splits.filter((index) => index >= 0 && index <= bytes.length))].sort((left, right) => left - right);
  let offset = 0;
  for (const cut of cuts) {
    compareChunk(payload.subarray(offset, cut), javascriptParser, nativeScanner, wasmParser);
    offset = cut;
  }
  compareChunk(payload.subarray(offset), javascriptParser, nativeScanner, wasmParser);
  assertSame(
    "scanner finish",
    normalizeSnapshot(javascriptParser.finish()),
    normalizeSnapshot(JSON.parse(nativeScanner.finish())),
    normalizeSnapshot(wasmParser.finish()),
  );
  wasmParser.close();
}

function compareChunk(chunk, javascriptParser, nativeScanner, wasmParser) {
  assertSame(
    "scanner push",
    normalizeSnapshot(javascriptParser.push(chunk)),
    normalizeSnapshot(JSON.parse(nativeScanner.push(chunk))),
    normalizeSnapshot(wasmParser.push(chunk)),
  );
}

function assertSame(label, javascriptValue, nativeValue, wasmValue) {
  const javascriptText = JSON.stringify(normalizeSnapshot(javascriptValue));
  const nativeText = JSON.stringify(normalizeSnapshot(nativeValue));
  const wasmText = JSON.stringify(normalizeSnapshot(wasmValue));
  if (javascriptText !== nativeText || javascriptText !== wasmText) {
    throw new Error(`${label}\njs ${javascriptText}\nnative ${nativeText}\nwasm ${wasmText}`);
  }
}

function normalizeSnapshot(value) {
  if (!value || typeof value !== "object") return value;
  if ("status" in value && "values" in value) {
    return { status: value.status, values: value.values, reason: value.reason ?? null };
  }
  return value;
}
