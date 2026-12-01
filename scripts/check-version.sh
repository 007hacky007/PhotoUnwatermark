#!/usr/bin/env bash
# Checks that a release tag matches the app version:
#   scripts/check-version.sh v<version> [repo root]
# Exits 1 unless the tag without its leading v equals both [workspace.package] version in
# Cargo.toml and version in app/package.json. Prints the version on success.
set -euo pipefail

tag="${1:?usage: scripts/check-version.sh v<version> [repo root]}"
root="${2:-$(cd "$(dirname "$0")/.." && pwd)}"

case "$tag" in
  v*) version="${tag#v}" ;;
  *) echo "tag $tag does not start with v" >&2; exit 1 ;;
esac

cargo="$(awk '
  /^\[/ { in_pkg = ($0 == "[workspace.package]"); next }
  in_pkg && /^version[ \t]*=/ { sub(/^[^"]*"/, ""); sub(/".*/, ""); print; exit }
' "$root/Cargo.toml")"
package="$(sed -n 's/^  "version": *"\([^"]*\)".*/\1/p' "$root/app/package.json" | head -n 1)"

if [ "$version" != "$cargo" ]; then
  echo "tag $tag does not match Cargo.toml ${cargo:-(none)}" >&2
  exit 1
fi
if [ "$version" != "$package" ]; then
  echo "tag $tag does not match app/package.json ${package:-(none)}" >&2
  exit 1
fi
echo "$version"
