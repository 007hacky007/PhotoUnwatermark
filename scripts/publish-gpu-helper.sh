#!/usr/bin/env bash
# Publish the Windows GPU helper (DirectML 1.15.4) as the gpu-helper-v1 prerelease.
# Takes bin/x64-win/DirectML.dll and LICENSE.txt from the NuGet package, prints the size
# and SHA-256 of each (the app's download list needs the DLL's), then creates the release.
# Run from the repository with an authenticated `gh`. Set DRY_RUN=1 to skip the release.
set -euo pipefail

VERSION="1.15.4"
TAG="gpu-helper-v1"
PACKAGE_URL="https://www.nuget.org/api/v2/package/Microsoft.AI.DirectML/$VERSION"

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi
size() { wc -c < "$1" | tr -d ' '; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl -fsSL --retry 3 -o "$work/directml.nupkg" "$PACKAGE_URL"
mkdir "$work/pkg" "$work/out"
unzip -q "$work/directml.nupkg" -d "$work/pkg"

cp "$work/pkg/bin/x64-win/DirectML.dll" "$work/out/DirectML.dll"
cp "$work/pkg/LICENSE.txt" "$work/out/LICENSE-DirectML.txt"

for f in DirectML.dll LICENSE-DirectML.txt; do
  echo "$f: $(size "$work/out/$f") bytes, sha256 $(sha256 "$work/out/$f")"
done

if [ "${DRY_RUN:-0}" = "1" ]; then
  echo "DRY_RUN=1: release not created"
  exit 0
fi

gh release create "$TAG" --prerelease --title "GPU helper v1" \
  --notes "DirectML $VERSION redistributable for the Windows app (Microsoft licence in LICENSE-DirectML.txt)." \
  "$work/out/DirectML.dll" "$work/out/LICENSE-DirectML.txt"
