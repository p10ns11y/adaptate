// Install the host package, then show selection, an unsupported host, and fallback.

import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, renameSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { installTarballs, packWorkspacePackage, platformPackageName, readPlatformId } from "./accel-tarball.mjs";

const platformId = readPlatformId();
const packageName = platformPackageName(platformId);
const destinationDirectory = mkdtempSync(join(tmpdir(), "adaptate-install-pack-"));
const projectDirectory = mkdtempSync(join(tmpdir(), "adaptate-install-"));
const packed = [
  ["@adaptate/core", packWorkspacePackage("@adaptate/core", destinationDirectory)],
  ["@adaptate/accel", packWorkspacePackage("@adaptate/accel", destinationDirectory)],
  ["@adaptate/wasm", packWorkspacePackage("@adaptate/wasm", destinationDirectory)],
  ["@adaptate/native", packWorkspacePackage("@adaptate/native", destinationDirectory)],
  [packageName, packWorkspacePackage(packageName, destinationDirectory)],
];
installTarballs(
  projectDirectory,
  packed.map(([name, tarball]) => ({ name, tarball })),
);

const native = await importInstalled(projectDirectory, "@adaptate/native");
const accel = await importInstalled(projectDirectory, "@adaptate/accel");
if (native.isAvailable() !== true) {
  throw new Error(`@adaptate/native stayed unavailable for ${platformId}`);
}
const binaryPath = native.nativeBinaryPath();
const installedName = JSON.parse(readFileSync(join(binaryPath, "..", "package.json"), "utf8")).name;
if (installedName !== packageName) {
  throw new Error(`resolved ${installedName}, expected ${packageName}`);
}
if (native.isAvailableForHost("freebsd", "x64", null) !== false) {
  throw new Error("freebsd resolved to an installed binary");
}

const payload = Buffer.alloc(32 * 1024, 7);
const expectedDigest = createHash("sha256").update(payload).digest("hex");
renameSync(binaryPath, `${binaryPath}.held`);
if (native.isAvailable() !== false) {
  throw new Error("native stayed available after the host binary was removed");
}
const fallbackDigest = await accel.sha256HexAuto(payload);
if (fallbackDigest !== expectedDigest) {
  throw new Error(`sha256HexAuto ${fallbackDigest} !== ${expectedDigest}`);
}
const fallbackVerify = await accel.verifyInMemory(payload, { sha256: expectedDigest });
if (fallbackVerify.ok !== true || fallbackVerify.sha256 !== expectedDigest) {
  throw new Error(`verifyInMemory fallback failed ${JSON.stringify(fallbackVerify)}`);
}
console.log(`host package ${packageName} selected, then fallback returned ${expectedDigest}`);

async function importInstalled(projectDirectory, packageName) {
  const modulePath = join(projectDirectory, "node_modules", packageName, "build", "index.es.js");
  return import(pathToFileURL(modulePath).href);
}
