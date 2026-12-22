#!/usr/bin/env bash
# Fail when a publishable package has no non-empty README.md, or when a declared
# files array omits README.md. Publishable means the repository root package and
# every non-private package under packages/.

set -euo pipefail

script_path=${BASH_SOURCE[0]}
repository_root=$(cd "$(dirname "$script_path")/.." && pwd)
cd "$repository_root"

failures=0

check_publishable_package() {
  local package_directory="$1"
  local package_json="$package_directory/package.json"
  local readme_path="$package_directory/README.md"
  local package_name
  local files_status

  if [ ! -f "$package_json" ]; then
    echo "Missing package.json in $package_directory" >&2
    failures=$((failures + 1))
    return 0
  fi

  package_name=$(node -e "const pkg = require('./${package_directory}/package.json'); process.stdout.write(pkg.name || '')")
  if [ -z "$package_name" ]; then
    echo "Package in $package_directory has no name" >&2
    failures=$((failures + 1))
    return 0
  fi

  if [ ! -f "$readme_path" ]; then
    echo "$package_name is missing README.md" >&2
    failures=$((failures + 1))
  elif [ ! -s "$readme_path" ] || ! grep -q '[^[:space:]]' "$readme_path"; then
    echo "$package_name has an empty README.md" >&2
    failures=$((failures + 1))
  fi

  files_status=$(node -e "
    const pkg = require('./${package_directory}/package.json');
    if (!Object.prototype.hasOwnProperty.call(pkg, 'files')) {
      process.stdout.write('undeclared');
      process.exit(0);
    }
    if (!Array.isArray(pkg.files)) {
      process.stdout.write('invalid');
      process.exit(0);
    }
    const listed = pkg.files.some((entry) => entry === 'README.md' || entry === './README.md');
    process.stdout.write(listed ? 'listed' : 'omitted');
  ")

  case "$files_status" in
    undeclared|listed)
      ;;
    omitted)
      echo "$package_name declares files without README.md" >&2
      failures=$((failures + 1))
      ;;
    invalid)
      echo "$package_name has a files field that is not an array" >&2
      failures=$((failures + 1))
      ;;
    *)
      echo "$package_name files check returned an unexpected result" >&2
      failures=$((failures + 1))
      ;;
  esac
}

is_private_package() {
  local package_directory="$1"
  node -e "const pkg = require('./${package_directory}/package.json'); process.stdout.write(pkg.private === true ? 'private' : 'public')"
}

check_publishable_package "."

for package_json in packages/*/package.json; do
  package_directory=$(dirname "$package_json")
  if [ "$(is_private_package "$package_directory")" = "private" ]; then
    continue
  fi
  check_publishable_package "$package_directory"
done

if [ "$failures" -ne 0 ]; then
  echo "README check failed for $failures issue(s)." >&2
  exit 1
fi

echo "Every publishable package has a non-empty README.md listed for pack."
