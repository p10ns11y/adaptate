# Skill: Release

## Overview
Prepare a version bump and ensure the package is ready for publishing to npm.

Develop and install in this repo with **pnpm** only (`pnpm install`, `pnpm build`). Do **not** run **`npm install`** at the repository root — that bypasses the repo’s **supply-chain controls** (`.npmrc`, `pnpm-workspace.yaml`); see `package.json` `packageManager`.

## When to use
- New features or fixes are ready for consumers
- Breaking changes require a major version bump
- The CI release workflow needs to be triggered

## Steps

1. **Verify everything passes**:
   ```
   npx turbo run check-types
   npx vitest run --coverage
   pnpm build
   ```
   All gates must pass before any version change.

2. **Determine version bump** (semver):
   - **Patch** (`x.y.Z`): Bug fixes, documentation, non-breaking improvements
   - **Minor** (`x.Y.0`): New features, backward-compatible additions
   - **Major** (`X.0.0`): Breaking API changes, removed features, changed behavior

3. **Update version** in relevant `package.json` files:
   - Root `package.json` (the meta-package that points to core)
   - `packages/core/package.json` if core changed
   - `packages/utils/package.json` if utils changed
   - Keep versions in sync across the monorepo

4. **Update CHANGELOG** (if one exists) or add release notes to the commit message.

5. **Commit the version bump**:
   ```
   git add package.json packages/*/package.json
   git commit -m "chore: release vX.Y.Z"
   ```

6. **Dispatch Release** (`.github/workflows/release.yml`). The workflow is manual. It does not run on push. `scripts/registry-publish.sh` asks npm whether each package version is already published and uploads only the missing ones, then creates `vX.Y.Z` when that tag is absent. The set is `adaptate`, `@adaptate/core`, `@adaptate/utils`, `@adaptate/wasm`, `@adaptate/native`, the `@adaptate/native-<os>-<arch>[-<abi>]` packages, and `@adaptate/accel`. Publish downloads the wasm and native artifacts from the successful CI run for that commit and packs them.

   A package name that has never been on npm cannot be created by this workflow. Trusted publishing is configured on an existing package. Publish a placeholder version other than the version CI should ship, add the GitHub Actions publisher on that package, and let CI publish the real version.

7. **After publish (supply chain hygiene)**:
   - Open [Socket.dev](https://socket.dev/) for each published artifact and version: [`adaptate`](https://socket.dev/npm/package/adaptate/overview), [`@adaptate/core`](https://socket.dev/npm/package/@adaptate/core/overview), [`@adaptate/utils`](https://socket.dev/npm/package/@adaptate/utils/overview), [`@adaptate/accel`](https://socket.dev/npm/package/@adaptate/accel/overview).
   - Confirm **Package Alerts** and **Dependency Alerts** are still clean (new transitive deps or advisories are what move scores sharply down; see [Package Scores](https://docs.socket.dev/docs/package-scores) for how the headline score relates to categories).

## Validation
- [ ] All quality gates pass
- [ ] Version follows semver correctly
- [ ] All affected package.json files are updated
- [ ] Commit message follows convention
- [ ] Release is dispatched manually after the version bump is on the default branch
- [ ] Post-publish: Socket.dev alerts checked for `adaptate`, `@adaptate/core`, `@adaptate/utils`, and `@adaptate/accel` at the new version

## Rules
- Never publish a release version manually. The CI workflow publishes it. The exception is the first version of a new package name: npm cannot attach a trusted publisher until the package exists, so a placeholder version is published by a logged-in maintainer, and CI publishes the real version after that.
- Version bump commits should contain only version changes (no code changes)
- Breaking changes must be documented in README
- Coordinate version bumps across packages when they depend on each other
- The `packageManager` field in root `package.json` should remain pinned to `pnpm@11.1.1` 
