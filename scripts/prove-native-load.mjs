// Load the built addon and check hash, verify, and scanner results.

import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { resolve } from "node:path";

import { createStreamParser } from "../packages/accel/build/index.es.js";

const binaryPath = process.argv[2];
if (!binaryPath) {
  throw new Error("usage: node scripts/prove-native-load.mjs <adaptate-accel.node>");
}

const require = createRequire(import.meta.url);
const addon = require(resolve(binaryPath));
const payload = Buffer.from("adaptate-proof-payload");
const expectedDigest = createHash("sha256").update(payload).digest("hex");
const nativeDigest = await addon.hashLargeBuffer(payload);
assertEqual(nativeDigest, expectedDigest, "hashLargeBuffer");

const matchingManifest = JSON.stringify({ sha256: expectedDigest });
const matched = JSON.parse(await addon.verifyPayload(payload, matchingManifest, "{}"));
if (matched.ok !== true || matched.sha256 !== expectedDigest || matched.byteLength !== payload.length) {
  throw new Error(`verifyPayload accepted a bad match ${JSON.stringify(matched)}`);
}

const wrongDigest = "ab".repeat(32);
const mismatched = JSON.parse(await addon.verifyPayload(payload, JSON.stringify({ sha256: wrongDigest }), "{}"));
if (mismatched.ok !== false || mismatched.reason !== "hash-mismatch" || mismatched.actual !== expectedDigest) {
  throw new Error(`verifyPayload missed a wrong hash ${JSON.stringify(mismatched)}`);
}

const batched = JSON.parse(
  await addon.verifyBatch(
    [payload, payload],
    [matchingManifest, JSON.stringify({ sha256: wrongDigest })],
    ["{}", "{}"],
  ),
);
if (batched.length !== 2 || batched[0].ok !== true || batched[0].sha256 !== expectedDigest) {
  throw new Error(`verifyBatch match failed ${JSON.stringify(batched)}`);
}
if (batched[1].ok !== false || batched[1].reason !== "hash-mismatch" || batched[1].actual !== expectedDigest) {
  throw new Error(`verifyBatch mismatch failed ${JSON.stringify(batched)}`);
}

const text = Buffer.from('{"title":"Pâté","snow":"雪"}{"ok":true}');
const splitAt = text.indexOf(0xe9) + 1;
const nativeScanner = new addon.NativeScanner();
const javascriptParser = createStreamParser();
assertSnapshots(
  "push",
  JSON.parse(nativeScanner.push(text.subarray(0, splitAt))),
  javascriptParser.push(text.subarray(0, splitAt)),
);
assertSnapshots(
  "push rest",
  JSON.parse(nativeScanner.push(text.subarray(splitAt))),
  javascriptParser.push(text.subarray(splitAt)),
);
assertSnapshots("finish", JSON.parse(nativeScanner.finish()), javascriptParser.finish());
console.log(`native addon calls matched node:crypto and the JavaScript parser (${binaryPath})`);

function assertSnapshots(label, nativeSnapshot, javascriptSnapshot) {
  const nativeView = normalizeSnapshot(nativeSnapshot);
  const javascriptView = normalizeSnapshot(javascriptSnapshot);
  if (JSON.stringify(nativeView) !== JSON.stringify(javascriptView)) {
    throw new Error(`${label} scanner mismatch\nnative ${JSON.stringify(nativeView)}\njs ${JSON.stringify(javascriptView)}`);
  }
}

function normalizeSnapshot(snapshot) {
  return {
    status: snapshot.status,
    values: snapshot.values,
    reason: snapshot.reason ?? null,
  };
}

function assertEqual(actual, expected, label) {
  if (actual !== expected) {
    throw new Error(`${label} ${actual} !== ${expected}`);
  }
}
