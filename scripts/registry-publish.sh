#!/usr/bin/env bash
# Publish each package in the release set only when that version is not on npm yet.
# Delete this script, and the workflow steps that call it, to return to "publish the
# whole set whenever the monorepo version moved".
#
# Platform packages publish before @adaptate/native, and @adaptate/wasm plus
# @adaptate/native publish before @adaptate/accel. Accel's manifest keeps an
# optional dependency only when that exact version is already on the registry.
# The binaries are not in git. CI uploads them and the publish job downloads
# them into these directories before pack.
#
# plan:     exit 0 if any version is missing, exit 10 if every version is present,
#           exit 1 if npm view fails for any other reason.
# publish:  publish the missing versions. Requires a dist-tag argument.
# dry-run:  pack every package in the set, including versions already published.

set -euo pipefail

script_path=${BASH_SOURCE[0]}
repository_root=$(cd "$(dirname "$script_path")/.." && pwd)
cd "$repository_root"

publish_directories=(
  packages/core
  packages/utils
  packages/native-linux-x64-gnu
  packages/native-linux-arm64-gnu
  packages/native-darwin-x64
  packages/native-darwin-arm64
  packages/native-win32-x64-msvc
  packages/wasm
  packages/native
  packages/accel
  .
)

usage() {
  echo "Usage: scripts/registry-publish.sh plan | publish <dist-tag> | dry-run" >&2
}

package_spec_of() {
  local package_directory="$1"
  node -e "const pkg = require('./${package_directory}/package.json'); process.stdout.write(pkg.name + '@' + pkg.version)"
}

registry_view_status() {
  local package_spec="$1"
  local view_output
  local view_status
  set +e
  view_output=$(npm view "$package_spec" version 2>&1)
  view_status=$?
  set -e
  if [ "$view_status" -eq 0 ]; then
    printf 'present\n'
    return 0
  fi
  if printf '%s\n' "$view_output" | grep -q 'E404'; then
    printf 'missing\n'
    return 0
  fi
  echo "npm view failed for $package_spec" >&2
  printf '%s\n' "$view_output" >&2
  return 1
}

prepare_manifest_for_registry() {
  node --input-type=module << 'NODE'
import { execFileSync } from "node:child_process";
import { readFileSync, realpathSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const packageJson = JSON.parse(readFileSync("package.json", "utf8"));
const fields = ["dependencies", "optionalDependencies", "peerDependencies"];

function hasWorkspaceProtocol(block) {
  if (!block) return false;
  return Object.values(block).some(
    (range) => typeof range === "string" && range.startsWith("workspace:"),
  );
}

if (!fields.some((field) => hasWorkspaceProtocol(packageJson[field]))) {
  process.exit(0);
}

function readWorkspaceVersion(packageName) {
  // The package exports map does not expose package.json, so follow the
  // workspace link pnpm created and read the file directly.
  const linkedPackage = join(process.cwd(), "node_modules", packageName);
  let packageRoot;
  try {
    packageRoot = realpathSync(linkedPackage);
  } catch {
    console.error(`Could not resolve ${packageName}. Install workspace dependencies before publishing.`);
    process.exit(1);
  }
  const dependencyPackage = JSON.parse(readFileSync(join(packageRoot, "package.json"), "utf8"));
  if (typeof dependencyPackage.version !== "string" || dependencyPackage.version.length === 0) {
    console.error(`${packageName} has no version.`);
    process.exit(1);
  }
  return dependencyPackage.version;
}

function rewriteWorkspaceRange(packageName, range) {
  if (typeof range !== "string" || !range.startsWith("workspace:")) return range;
  const protocol = range.slice("workspace:".length);
  const version = readWorkspaceVersion(packageName);
  if (protocol === "*" || protocol === "") return version;
  if (protocol === "^" || protocol === "~") return `${protocol}${version}`;
  console.error(
    `Unsupported workspace range ${range} on ${packageName}. This release script rewrites workspace:*, workspace:^, and workspace:~.`,
  );
  process.exit(1);
}

function registryHas(packageSpec) {
  try {
    execFileSync("npm", ["view", packageSpec, "version"], {
      stdio: ["ignore", "pipe", "pipe"],
    });
    return true;
  } catch (error) {
    const detail = `${error.stderr ?? ""}\n${error.stdout ?? ""}`;
    if (detail.includes("E404")) return false;
    console.error(`npm view failed for ${packageSpec}`);
    console.error(detail.trim());
    process.exit(1);
  }
}

for (const field of ["dependencies", "peerDependencies"]) {
  const block = packageJson[field];
  if (!block) continue;
  for (const [packageName, range] of Object.entries(block)) {
    const rewritten = rewriteWorkspaceRange(packageName, range);
    if (rewritten === range) continue;
    console.log(`rewrote ${field} ${packageName}: ${range} -> ${rewritten}`);
    block[packageName] = rewritten;
  }
}

if (packageJson.optionalDependencies) {
  for (const [packageName, range] of Object.entries(packageJson.optionalDependencies)) {
    const rewritten = rewriteWorkspaceRange(packageName, range);
    const packageSpec = `${packageName}@${rewritten}`;
    if (!registryHas(packageSpec)) {
      console.log(`omitting optional dependency ${packageSpec}: that version is not on the registry`);
      delete packageJson.optionalDependencies[packageName];
      continue;
    }
    if (rewritten !== range) {
      console.log(`rewrote optionalDependencies ${packageName}: ${range} -> ${rewritten}`);
    }
    packageJson.optionalDependencies[packageName] = rewritten;
  }
  if (Object.keys(packageJson.optionalDependencies).length === 0) {
    delete packageJson.optionalDependencies;
  }
}

writeFileSync("package.json", `${JSON.stringify(packageJson, null, 2)}\n`);
NODE
}

publish_directory() {
  local package_directory="$1"
  local publish_mode="$2"
  local dist_tag="$3"
  local package_root package_json package_spec manifest_backup view_status publish_status

  package_root=$(cd "$package_directory" && pwd)
  package_json="$package_root/package.json"
  package_spec=$(package_spec_of "$package_directory")
  view_status=$(registry_view_status "$package_spec")

  if [ "$publish_mode" = "publish" ] && [ "$view_status" = "present" ]; then
    echo ">>> $package_spec is already on the registry. Skipping."
    return 0
  fi

  if [ "$publish_mode" = "publish" ]; then
    echo ">>> $package_spec is not on the registry. Publishing."
  else
    echo ">>> Dry run for $package_spec ($view_status on the registry)."
  fi

  manifest_backup=$(mktemp)
  cp "$package_json" "$manifest_backup"
  set +e
  (
    set -euo pipefail
    cd "$package_root"
    prepare_manifest_for_registry
    if [ "$publish_mode" = "dry-run" ]; then
      npx --yes npm@latest publish --dry-run --provenance --access public
    else
      npx --yes npm@latest publish --tag "$dist_tag" --provenance --access public
    fi
  )
  publish_status=$?
  set -e
  cp "$manifest_backup" "$package_json"
  rm -f "$manifest_backup"
  if [ "$publish_status" -ne 0 ]; then
    return "$publish_status"
  fi
}

plan_release_set() {
  local package_directory package_spec view_status missing_count
  missing_count=0
  for package_directory in "${publish_directories[@]}"; do
    package_spec=$(package_spec_of "$package_directory")
    view_status=$(registry_view_status "$package_spec")
    echo "$view_status $package_spec"
    if [ "$view_status" = "missing" ]; then
      missing_count=$((missing_count + 1))
    fi
  done
  if [ "$missing_count" -eq 0 ]; then
    exit 10
  fi
}

run_registry_publish() {
  local command_name=${1:-}
  local dist_tag package_directory
  case "$command_name" in
    plan)
      plan_release_set
      ;;
    publish)
      dist_tag=${2:-}
      if [ -z "$dist_tag" ]; then
        usage
        exit 1
      fi
      "$repository_root/scripts/check-package-readmes.sh"
      for package_directory in "${publish_directories[@]}"; do
        publish_directory "$package_directory" publish "$dist_tag"
      done
      ;;
    dry-run)
      "$repository_root/scripts/check-package-readmes.sh"
      for package_directory in "${publish_directories[@]}"; do
        publish_directory "$package_directory" dry-run latest
      done
      ;;
    *)
      usage
      exit 1
      ;;
  esac
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  run_registry_publish "$@"
fi
