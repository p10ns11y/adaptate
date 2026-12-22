// Pack accel, native, wasm, and the host package, install them, and run both paths.

import { createHash } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { installTarballs, packWorkspacePackage, platformPackageName, readPlatformId } from "./accel-tarball.mjs";

const platformId = readPlatformId();
const packageName = platformPackageName(platformId);
const destinationDirectory = mkdtempSync(join(tmpdir(), "adaptate-tarball-pack-"));
const tarballs = {
  "@adaptate/core": packWorkspacePackage("@adaptate/core", destinationDirectory),
  "@adaptate/accel": packWorkspacePackage("@adaptate/accel", destinationDirectory),
  "@adaptate/wasm": packWorkspacePackage("@adaptate/wasm", destinationDirectory),
  "@adaptate/native": packWorkspacePackage("@adaptate/native", destinationDirectory),
  [packageName]: packWorkspacePackage(packageName, destinationDirectory),
};

const payload = Buffer.alloc(32 * 1024, 9);
const expectedDigest = createHash("sha256").update(payload).digest("hex");
await assertInstall(true, [packageName]);
await assertInstall(false, []);
console.log(`packed tarballs selected native on ${platformId} and returned ${expectedDigest} without it`);

async function assertInstall(expectNative, extraNames) {
  const projectDirectory = mkdtempSync(join(tmpdir(), "adaptate-tarball-"));
  const names = ["@adaptate/core", "@adaptate/accel", "@adaptate/wasm", "@adaptate/native", ...extraNames];
  installTarballs(
    projectDirectory,
    names.map((name) => ({ name, tarball: tarballs[name] })),
    expectNative ? {} : { omitOptional: true },
  );
  const native = await import(pathToFileURL(join(projectDirectory, "node_modules/@adaptate/native/build/index.es.js")).href);
  const accel = await import(pathToFileURL(join(projectDirectory, "node_modules/@adaptate/accel/build/index.es.js")).href);
  if (native.isAvailable() !== expectNative) {
    throw new Error(`isAvailable() was ${native.isAvailable()} with native expected ${expectNative}`);
  }
  const capabilities = await accel.probeCapabilities();
  const selected = accel.routePayload(payload, { capabilities, workload: "verify" });
  const expectedBackend = expectNative ? "native" : capabilities.wasm ? "wasm" : "js";
  if (selected !== expectedBackend) {
    throw new Error(`selected ${selected}, expected ${expectedBackend}`);
  }
  if (expectNative && native.nativeBinaryPath().includes(packageName.replace("@adaptate/", "")) !== true) {
    throw new Error(`native binary ${native.nativeBinaryPath()} is not ${packageName}`);
  }
  const verified = await accel.verifyInMemory(payload, { sha256: expectedDigest });
  if (verified.ok !== true || verified.sha256 !== expectedDigest) {
    throw new Error(`verifyInMemory ${JSON.stringify(verified)}`);
  }
  const digest = await accel.sha256HexAuto(payload);
  if (digest !== expectedDigest) {
    throw new Error(`sha256HexAuto ${digest} !== ${expectedDigest}`);
  }
}
