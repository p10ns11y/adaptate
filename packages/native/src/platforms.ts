export interface NativePlatform {
  id: string;
  packageName: string;
  os: "darwin" | "linux" | "win32";
  cpu: "arm64" | "x64";
  libc?: "glibc";
}

export const nativePlatforms: readonly NativePlatform[] = [
  {
    id: "linux-x64-gnu",
    packageName: "@adaptate/native-linux-x64-gnu",
    os: "linux",
    cpu: "x64",
    libc: "glibc",
  },
  {
    id: "linux-arm64-gnu",
    packageName: "@adaptate/native-linux-arm64-gnu",
    os: "linux",
    cpu: "arm64",
    libc: "glibc",
  },
  {
    id: "darwin-x64",
    packageName: "@adaptate/native-darwin-x64",
    os: "darwin",
    cpu: "x64",
  },
  {
    id: "darwin-arm64",
    packageName: "@adaptate/native-darwin-arm64",
    os: "darwin",
    cpu: "arm64",
  },
  {
    id: "win32-x64-msvc",
    packageName: "@adaptate/native-win32-x64-msvc",
    os: "win32",
    cpu: "x64",
  },
];

export const nativeBinaryFileName = "adaptate-accel.node";

export function linuxLibc(glibcVersion: string | null, loaderText: string | null): "gnu" | "musl" | "unknown" {
  if (glibcVersion !== null && glibcVersion.length > 0) return "gnu";
  if (loaderText !== null && loaderText.includes("musl")) return "musl";
  return "unknown";
}

export function libcForPlatform(
  hostPlatform: string,
  glibcVersion: string | null,
  loaderText: string | null,
): "gnu" | "musl" | "unknown" | null {
  if (hostPlatform !== "linux") return null;
  return linuxLibc(glibcVersion, loaderText);
}

export function hostPlatformId(
  hostPlatform: string,
  hostArch: string,
  libc: "gnu" | "musl" | "unknown" | null,
): string {
  if (hostPlatform === "linux") {
    const linuxAbi = libc ?? "unknown";
    return `linux-${hostArch}-${linuxAbi}`;
  }
  if (hostPlatform === "win32") return `win32-${hostArch}-msvc`;
  return `${hostPlatform}-${hostArch}`;
}

export function platformForHost(hostId: string): NativePlatform | null {
  for (const entry of nativePlatforms) {
    if (entry.id === hostId) return entry;
  }
  return null;
}

export function supportedHostIds(): string {
  return nativePlatforms.map((entry) => entry.id).join(", ");
}

export function unsupportedHostMessage(hostId: string): string {
  return `@adaptate/native has no prebuilt binary for ${hostId}. Supported platforms: ${supportedHostIds()}.`;
}

export function missingPlatformPackageMessage(hostId: string, packageName: string): string {
  return `@adaptate/native could not load the prebuilt binary for ${hostId}. The optional package ${packageName} is not installed.`;
}
