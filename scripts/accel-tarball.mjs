// Pack workspace packages with concrete versions and install those tarballs.

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
export const repositoryRoot = resolve(scriptDirectory, "..");
function runNpm(args, cwd) {
  return spawnSync("npm", args, {
    cwd,
    encoding: "utf8",
    shell: process.platform === "win32",
  });
}

const dependencyFields = ["dependencies", "optionalDependencies", "peerDependencies"];

export function readPlatformId(argv = process.argv) {
  const flagIndex = argv.indexOf("--platform");
  const platformId = flagIndex === -1 ? "" : argv[flagIndex + 1] ?? "";
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(platformId)) {
    throw new Error("Pass --platform <id>.");
  }
  return platformId;
}

export function platformPackageName(platformId) {
  return `@adaptate/native-${platformId}`;
}

export function packageDirectory(packageName) {
  const folder = packageName.replace("@adaptate/", "");
  return join(repositoryRoot, "packages", folder);
}

export function packWorkspacePackage(packageName, destinationDirectory) {
  const sourceDirectory = packageDirectory(packageName);
  const manifestPath = join(sourceDirectory, "package.json");
  const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  const stagingDirectory = mkdtempSync(join(tmpdir(), "adaptate-pack-"));
  const listedFiles = Array.isArray(manifest.files) ? manifest.files : [];
  for (const relativePath of listedFiles) {
    const sourcePath = join(sourceDirectory, relativePath);
    if (!existsSync(sourcePath)) {
      throw new Error(`missing ${packageName} file ${relativePath}`);
    }
    cpSync(sourcePath, join(stagingDirectory, relativePath), { recursive: true });
  }
  rewriteWorkspaceVersions(manifest);
  writeFileSync(join(stagingDirectory, "package.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  const packed = runNpm(["pack", "--pack-destination", destinationDirectory], stagingDirectory);
  rmSync(stagingDirectory, { recursive: true, force: true });
  if (packed.status !== 0) {
    throw new Error(
      `npm pack failed for ${packageName}: ${packed.error?.message ?? `status ${packed.status}`}\n${packed.stdout ?? ""}\n${packed.stderr ?? ""}`,
    );
  }
  const filename = (packed.stdout ?? "")
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.endsWith(".tgz"))
    .at(-1);
  if (!filename) {
    throw new Error(`npm pack did not name a tarball for ${packageName}\n${packed.stdout ?? ""}`);
  }
  return join(destinationDirectory, filename);
}

export function installTarballs(projectDirectory, packages, installOptions = {}) {
  const dependencies = {};
  for (const entry of packages) {
    const specifier = entry.tarball.split("\\").join("/");
    dependencies[entry.name] = `file:${specifier}`;
  }
  writeFileSync(
    join(projectDirectory, "package.json"),
    `${JSON.stringify({ name: "adaptate-proof-consumer", private: true, type: "module", dependencies }, null, 2)}\n`,
  );
  const npmInstallArgs = ["install", "--ignore-scripts", "--no-audit", "--no-fund"];
  if (installOptions.omitOptional === true) {
    npmInstallArgs.push("--omit=optional");
  }
  const installed = runNpm(npmInstallArgs, projectDirectory);
  if (installed.status !== 0) {
    throw new Error(
      `npm install failed: ${installed.error?.message ?? `status ${installed.status}`}\n${installed.stdout ?? ""}\n${installed.stderr ?? ""}`,
    );
  }
}

function rewriteWorkspaceVersions(manifest) {
  for (const field of dependencyFields) {
    const block = manifest[field];
    if (!block || typeof block !== "object") continue;
    for (const packageName of Object.keys(block)) {
      const version = block[packageName];
      if (typeof version !== "string" || !version.startsWith("workspace:")) continue;
      const dependencyManifest = join(packageDirectory(packageName), "package.json");
      const dependency = JSON.parse(readFileSync(dependencyManifest, "utf8"));
      block[packageName] = dependency.version;
    }
  }
}
