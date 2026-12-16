import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { arch, platform } from "node:os";
import { dirname, join } from "node:path";

import {
  hostPlatformId,
  libcForPlatform,
  missingPlatformPackageMessage,
  nativeBinaryFileName,
  platformForHost,
  unsupportedHostMessage,
} from "./platforms.js";

export type NativeStatus =
  | "available"
  | "native-binary-missing"
  | "native-load-failed"
  | "native-abi-mismatch"
  | "native-runtime-failed";

export interface NativeUnavailable {
  available: false;
  status: NativeStatus;
}

export interface NativeScanner {
  push: (chunk: Uint8Array) => string;
  finish: () => string;
}

export interface NativeAddon {
  gpuAvailable: () => boolean;
  hashLargeBuffer: (payload: Uint8Array) => Promise<string>;
  verifyPayload: (payload: Uint8Array, manifestJson: string, observedJson: string) => Promise<string>;
  verifyBatch: (payloads: Uint8Array[], manifestJson: string[], observedJson: string[]) => Promise<string>;
  NativeScanner: new () => NativeScanner;
}

export type NativeLoader = (binaryPath: string) => unknown;

export interface HostSnapshot {
  platform: string;
  arch: string;
  libc: "gnu" | "musl" | "unknown" | null;
}

export type PackageLocator = (packageName: string) => string | null;

export interface ProcessReportApi {
  getReport?: () => unknown;
}

export function glibcVersionFrom(report: unknown): string | null {
  if (!isRecord(report)) return null;
  const header = report.header;
  if (!isRecord(header)) return null;
  const version = header.glibcVersionRuntime;
  if (typeof version !== "string" || version.length === 0) return null;
  return version;
}

export function readProcessReport(reportApi?: ProcessReportApi | null): unknown {
  const resolved = reportApi === undefined ? process.report : reportApi;
  if (!resolved || typeof resolved.getReport !== "function") return null;
  return resolved.getReport();
}

export function readLoaderText(readFile: (filePath: string) => string = readUtf8File): string | null {
  try {
    return readFile("/usr/bin/ldd");
  } catch {
    return null;
  }
}

export function currentHost(): HostSnapshot {
  const hostPlatform = platform();
  const hostArch = arch();
  return {
    platform: hostPlatform,
    arch: hostArch,
    libc: libcForPlatform(hostPlatform, glibcVersionFrom(readProcessReport()), readLoaderText()),
  };
}

export function locateInstalledPackage(packageName: string): string | null {
  try {
    const requireFromPackage = createRequire(import.meta.url);
    return dirname(requireFromPackage.resolve(`${packageName}/package.json`));
  } catch {
    return null;
  }
}

export function resolveHostBinary(
  host: HostSnapshot = currentHost(),
  locatePackage: PackageLocator = locateInstalledPackage,
): string {
  const hostId = hostPlatformId(host.platform, host.arch, host.libc);
  const match = platformForHost(hostId);
  if (!match) throw new Error(unsupportedHostMessage(hostId));
  const packageDirectory = locatePackage(match.packageName);
  if (!packageDirectory) throw new Error(missingPlatformPackageMessage(hostId, match.packageName));
  return join(packageDirectory, nativeBinaryFileName);
}

export function hostBinaryPath(
  host: HostSnapshot = currentHost(),
  locatePackage: PackageLocator = locateInstalledPackage,
): string | null {
  try {
    return resolveHostBinary(host, locatePackage);
  } catch {
    return null;
  }
}

export function nativeBinaryPath(): string {
  return resolveHostBinary();
}

export function isAvailable(binaryPath?: string | null): boolean {
  const resolvedPath = binaryPath === undefined ? hostBinaryPath() : binaryPath;
  if (resolvedPath === null) return false;
  return existsSync(resolvedPath);
}

export function isAvailableForHost(
  hostPlatform: string,
  hostArch: string,
  libc: "gnu" | "musl" | "unknown" | null,
): boolean {
  return isAvailable(hostBinaryPath({ platform: hostPlatform, arch: hostArch, libc }));
}

export function loadNativeAddon(
  binaryPath = nativeBinaryPath(),
  loader: NativeLoader = defaultNativeLoader,
): { status: NativeStatus; addon: NativeAddon | null } {
  if (!existsSync(binaryPath)) return { status: "native-binary-missing", addon: null };
  try {
    const loaded = loader(binaryPath);
    if (!isNativeAddon(loaded)) return { status: "native-abi-mismatch", addon: null };
    return { status: "available", addon: loaded };
  } catch {
    return { status: "native-load-failed", addon: null };
  }
}

export function isGpuAvailable(binaryPath = nativeBinaryPath(), loader: NativeLoader = defaultNativeLoader): boolean {
  const loaded = loadNativeAddon(binaryPath, loader);
  if (!loaded.addon) return false;
  try {
    return loaded.addon.gpuAvailable() === true;
  } catch {
    return false;
  }
}

export function isNativeAddon(value: unknown): value is NativeAddon {
  if (!isRecord(value)) return false;
  if (typeof value.gpuAvailable !== "function") return false;
  if (typeof value.hashLargeBuffer !== "function") return false;
  if (typeof value.verifyPayload !== "function") return false;
  if (typeof value.verifyBatch !== "function") return false;
  if (typeof value.NativeScanner !== "function") return false;
  return true;
}

function defaultNativeLoader(binaryPath: string): unknown {
  const requireFromPackage = createRequire(import.meta.url);
  return requireFromPackage(binaryPath);
}

function readUtf8File(filePath: string): string {
  return readFileSync(filePath, "utf8");
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
