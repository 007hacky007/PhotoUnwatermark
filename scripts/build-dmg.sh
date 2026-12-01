#!/usr/bin/env bash
# Build the macOS release DMG on an Apple silicon Mac:
#   scripts/build-dmg.sh <version>
# Writes dist-release/PhotoUnwatermark-<version>-macos-arm64.dmg and its .sha256.
set -euo pipefail

version="${1:?usage: scripts/build-dmg.sh <version>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
  echo "build-dmg.sh needs an Apple silicon Mac" >&2
  exit 1
fi

target=aarch64-apple-darwin
app="$root/target/$target/release/bundle/macos/PhotoUnwatermark.app"
out="$root/dist-release"
asset="PhotoUnwatermark-$version-macos-arm64.dmg"

# Keep the build machine's home folder out of the binary (panic messages carry source paths
# of the crates under the Cargo registry). Later prefixes win when several match.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/home --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$root=/src"

echo "== tauri build ($target)"
pnpm -C app install --frozen-lockfile
rm -rf "$app"
pnpm -C app tauri build --bundles app --target "$target"

echo "== ad-hoc signature"
codesign --force --deep -s - "$app"
codesign --verify --deep --strict "$app"

echo "== background"
mkdir -p "$out"
uv run --project tools --only-group dmg playwright install chromium
uv run --project tools --only-group dmg python tools/dmg/render.py --out "$out/dmg-background"

echo "== dmg"
rm -f "$out/$asset" "$out/$asset.sha256"
uv run --project tools --only-group dmg dmgbuild -s tools/dmg/settings.py \
  -D app="$app" -D background="$out/dmg-background/background.tiff" \
  "PhotoUnwatermark" "$out/$asset"
hdiutil verify "$out/$asset"

(cd "$out" && shasum -a 256 "$asset" > "$asset.sha256")
cat "$out/$asset.sha256"
