#!/usr/bin/env node
// Fail unless `npm pack --dry-run` lists each acceleration binary.

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repositoryRoot = resolve(scriptDirectory, "..");
const catalog = JSON.parse(readFileSync(join(scriptDirectory, "accel-packages.json"), "utf8"));

let failed = false;
for (const entry of catalog.packages) {
  const packageDirectory = join(repositoryRoot, entry.directory);
  const binaryPath = join(packageDirectory, entry.binary);
  if (!existsSync(binaryPath)) {
    console.error(`missing ${entry.directory}/${entry.binary}`);
    failed = true;
    continue;
  }
  const packed = spawnSync("npm", ["pack", "--dry-run"], {
    cwd: packageDirectory,
    encoding: "utf8",
  });
  const listing = `${packed.stdout ?? ""}\n${packed.stderr ?? ""}`;
  if (packed.status !== 0) {
    console.error(`npm pack --dry-run failed for ${entry.directory}`);
    console.error(listing);
    failed = true;
    continue;
  }
  if (!listing.includes(entry.binary)) {
    console.error(`npm pack --dry-run did not list ${entry.binary} for ${entry.directory}`);
    console.error(listing);
    failed = true;
    continue;
  }
  console.log(`--- ${entry.directory} ---`);
  console.log(listing.trim());
}

if (failed) process.exit(1);
