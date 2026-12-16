#!/usr/bin/env node
// Copy CI artifacts into the package directories that npm pack publishes.

import { copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repositoryRoot = resolve(scriptDirectory, "..");
const catalog = JSON.parse(readFileSync(join(scriptDirectory, "accel-packages.json"), "utf8"));

const artifactRoot = resolve(repositoryRoot, process.argv[2] ?? "");
if (process.argv[2] === undefined || process.argv[2].length === 0) {
  console.error("Usage: node scripts/place-accel-binaries.mjs <artifact-directory>");
  process.exit(1);
}

let missing = 0;
for (const entry of catalog.packages) {
  const sourcePath = join(artifactRoot, entry.artifact, entry.binary);
  const destinationPath = join(repositoryRoot, entry.directory, entry.binary);
  if (!existsSync(sourcePath)) {
    console.error(`missing artifact ${entry.artifact}/${entry.binary}`);
    missing += 1;
    continue;
  }
  mkdirSync(dirname(destinationPath), { recursive: true });
  copyFileSync(sourcePath, destinationPath);
  console.log(`placed ${entry.directory}/${entry.binary}`);
}

if (missing > 0) process.exit(1);
