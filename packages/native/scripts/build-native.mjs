#!/usr/bin/env node
// Compile the native release and copy the host cdylib into the matching
// @adaptate/native-<os>-<arch>[-<abi>] package. The package "build" script stays
// on Vite and tsc, so a Node install does not need Rust.

import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, readFileSync, statSync } from 'node:fs';
import { arch, platform } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const packageDirectory = resolve(scriptDirectory, '..');
const manifestArgument = '../../crates/adaptate-accel/Cargo.toml';
const manifestPath = resolve(packageDirectory, manifestArgument);

const scriptArguments = process.argv.slice(2).filter((argument) => argument !== '--');
const parsedArguments = parseScriptArguments(scriptArguments);
const useGpu = parsedArguments.useGpu;
const platformId = parsedArguments.platformId ?? detectHostPlatformId();
const destinationPath = platformBinaryPath(platformId);

assertCargoAvailable('build:native');
assertManifestExists();

const featureList = useGpu ? 'native,gpu' : 'native';
const cargoArguments = [
  'build',
  '--manifest-path',
  manifestArgument,
  '--release',
  '--features',
  featureList,
];
runCargo(cargoArguments, 'build:native');

const libraryName = nativeLibraryName(platform());
const artifactPath = join(targetRoot(), 'release', libraryName);
copyReleaseArtifact(artifactPath, destinationPath, 'build:native');

function parseScriptArguments(argv) {
  let useGpu = false;
  let platformId = '';
  const unknownArguments = [];
  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index];
    if (argument === '--gpu') {
      useGpu = true;
      continue;
    }
    if (argument === '--platform') {
      const value = argv[index + 1];
      if (typeof value !== 'string' || value.length === 0 || value.startsWith('--')) {
        fail('--platform requires a platform id such as linux-x64-gnu.');
      }
      platformId = value;
      index += 1;
      continue;
    }
    if (argument.startsWith('--platform=')) {
      platformId = argument.slice('--platform='.length);
      if (platformId.length === 0) fail('--platform requires a platform id such as linux-x64-gnu.');
      continue;
    }
    unknownArguments.push(argument);
  }
  if (unknownArguments.length > 0) {
    fail(`Unknown argument: ${unknownArguments.join(' ')}. Supported flags: --gpu, --platform <id>`);
  }
  return { useGpu, platformId: platformId.length > 0 ? platformId : null };
}

function detectHostPlatformId() {
  const hostPlatform = platform();
  const hostArch = arch();
  if (hostPlatform === 'linux') return `linux-${hostArch}-${detectLinuxAbi()}`;
  if (hostPlatform === 'win32') return `win32-${hostArch}-msvc`;
  return `${hostPlatform}-${hostArch}`;
}

function detectLinuxAbi() {
  let loaderText = '';
  try {
    loaderText = readFileSync('/usr/bin/ldd', 'utf8');
  } catch {
    loaderText = '';
  }
  if (loaderText.includes('musl')) return 'musl';
  return 'gnu';
}

function platformBinaryPath(hostId) {
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(hostId)) {
    fail(`Invalid platform id "${hostId}".`);
  }
  const destinationDirectory = resolve(packageDirectory, '..', `native-${hostId}`);
  if (!existsSync(join(destinationDirectory, 'package.json'))) {
    fail(
      `No platform package for ${hostId}.\nExpected ${destinationDirectory}/package.json`,
    );
  }
  return join(destinationDirectory, 'adaptate-accel.node');
}

function nativeLibraryName(hostPlatform) {
  switch (hostPlatform) {
    case 'darwin':
      return 'libadaptate_accel.dylib';
    case 'linux':
      return 'libadaptate_accel.so';
    case 'win32':
      return 'adaptate_accel.dll';
    case 'aix':
    case 'android':
    case 'freebsd':
    case 'haiku':
    case 'openbsd':
    case 'sunos':
    case 'cygwin':
    case 'netbsd':
      fail(`No native addon filename is defined for platform "${hostPlatform}".`);
      break;
    default: {
      const unexpectedPlatform = hostPlatform;
      fail(`No native addon filename is defined for platform "${String(unexpectedPlatform)}".`);
    }
  }
}

function assertCargoAvailable(scriptName) {
  const probe = spawnSync('cargo', ['--version'], { encoding: 'utf8' });
  if (probe.error && probe.error.code === 'ENOENT') {
    fail(
      `cargo was not found on PATH.\nInstall Rust (https://rustup.rs) so ${scriptName} can compile adaptate-accel.`,
    );
  }
  if (probe.error) {
    fail(`cargo --version could not start: ${probe.error.message}`);
  }
  if (probe.status !== 0) {
    const detail = `${probe.stderr ?? ''}${probe.stdout ?? ''}`.trim();
    fail(
      detail.length > 0
        ? `cargo --version failed: ${detail}`
        : 'cargo --version failed. Install Rust (https://rustup.rs) and retry.',
    );
  }
}

function assertManifestExists() {
  if (!existsSync(manifestPath)) {
    fail(`Cargo manifest not found: ${manifestPath}`);
  }
}

function targetRoot() {
  const configuredTargetDirectory = process.env.CARGO_TARGET_DIR;
  if (configuredTargetDirectory && configuredTargetDirectory.length > 0) {
    return resolve(packageDirectory, configuredTargetDirectory);
  }
  return join(dirname(manifestPath), 'target');
}

function runCargo(cargoArguments, scriptName) {
  const build = spawnSync('cargo', cargoArguments, {
    cwd: packageDirectory,
    stdio: 'inherit',
  });
  if (build.error && build.error.code === 'ENOENT') {
    fail(
      `cargo was not found on PATH.\nInstall Rust (https://rustup.rs) so ${scriptName} can compile adaptate-accel.`,
    );
  }
  if (build.error) {
    fail(`cargo build could not start: ${build.error.message}`);
  }
  if (build.status !== 0) {
    process.exit(build.status === null ? 1 : build.status);
  }
}

function copyReleaseArtifact(artifactPath, destinationPath, scriptName) {
  if (!existsSync(artifactPath)) {
    fail(
      `${scriptName}: cargo finished, but the release artifact is missing.\nExpected ${artifactPath}`,
    );
  }
  copyFileSync(artifactPath, destinationPath);
  const copied = statSync(destinationPath);
  if (!copied.isFile() || copied.size === 0) {
    fail(`${scriptName}: copied artifact is empty: ${destinationPath}`);
  }
  console.log(`${scriptName} wrote ${destinationPath} (${copied.size} bytes)`);
}

function fail(message) {
  console.error(message);
  process.exit(1);
}
