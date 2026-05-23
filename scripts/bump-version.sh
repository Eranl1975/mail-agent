#!/usr/bin/env bash
# bump-version.sh — keep version in sync across all three manifests.
#
# Usage:
#   ./scripts/bump-version.sh 0.2.0
#
# What it updates:
#   - package.json          (root)
#   - src-tauri/Cargo.toml  (Rust crate)
#   - src-tauri/tauri.conf.json
#
# Requires: jq, sed (GNU or BSD both work), git

set -euo pipefail

NEW_VERSION="${1:-}"

if [[ -z "$NEW_VERSION" ]]; then
  echo "Usage: $0 <new-version>   (e.g. 0.2.0)" >&2
  exit 1
fi

# Validate semver shape (digits only — no pre-release suffix for now)
if ! [[ "$NEW_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Error: version must be in X.Y.Z form, got: $NEW_VERSION" >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# ── 1. package.json ──────────────────────────────────────────────────────────
PACKAGE_JSON="$REPO_ROOT/package.json"
OLD_NPM=$(jq -r '.version' "$PACKAGE_JSON")
# Use jq to do an in-place update (jq doesn't support -i, so we use tmp)
TMP=$(mktemp)
jq --arg v "$NEW_VERSION" '.version = $v' "$PACKAGE_JSON" > "$TMP" && mv "$TMP" "$PACKAGE_JSON"
echo "package.json:          $OLD_NPM  →  $NEW_VERSION"

# ── 2. src-tauri/Cargo.toml ──────────────────────────────────────────────────
CARGO_TOML="$REPO_ROOT/src-tauri/Cargo.toml"
OLD_CARGO=$(grep '^version = ' "$CARGO_TOML" | head -1 | sed 's/version = "\(.*\)"/\1/')
# Only update the first occurrence (the [package] version, not dep version pins)
sed -i.bak "0,/^version = \"[^\"]*\"/{s/^version = \"[^\"]*\"/version = \"$NEW_VERSION\"/}" "$CARGO_TOML"
rm -f "$CARGO_TOML.bak"
echo "src-tauri/Cargo.toml:  $OLD_CARGO  →  $NEW_VERSION"

# ── 3. tauri.conf.json ───────────────────────────────────────────────────────
TAURI_CONF="$REPO_ROOT/src-tauri/tauri.conf.json"
OLD_TAURI=$(jq -r '.version' "$TAURI_CONF")
TMP=$(mktemp)
jq --arg v "$NEW_VERSION" '.version = $v' "$TAURI_CONF" > "$TMP" && mv "$TMP" "$TAURI_CONF"
echo "src-tauri/tauri.conf.json: $OLD_TAURI  →  $NEW_VERSION"

echo ""
echo "Done. Next steps:"
echo "  1. Update CHANGELOG.md — move entries from [Unreleased] to [$NEW_VERSION]"
echo "  2. git add -p && git commit -m \"chore: bump version to $NEW_VERSION\""
echo "  3. git tag v$NEW_VERSION -s -m \"v$NEW_VERSION\""
echo "  4. git push && git push --tags"
