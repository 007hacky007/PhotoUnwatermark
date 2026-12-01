# Release

## macOS DMG

Built on an Apple silicon Mac with `scripts/build-dmg.sh <version>`. Output:
`dist-release/PhotoUnwatermark-<version>-macos-arm64.dmg` and its `.sha256`. The `.app` is arm64
only, ad-hoc signed (`codesign -s -`), not notarized, `LSMinimumSystemVersion` 12.0. The script
sets `--remap-path-prefix` for the home folder, the Cargo home and the repo, so the crates'
source paths in panic messages do not carry the build machine's user name.

The window background is `tools/dmg/background.html`, rendered by `tools/dmg/render.py`; the
layout is `tools/dmg/settings.py` (see `tools/README.md`).

## Release checks

### 0.1.0 local build (2026-12-01, macOS 27.2 on Apple silicon)

Done by the builder:

- `codesign -dv`: `Signature=adhoc`, `TeamIdentifier=not set`; `codesign --verify --deep --strict`
  passes.
- `lipo -archs` on `Contents/MacOS/photounwatermark`: `arm64`.
- `plutil -extract LSMinimumSystemVersion raw Contents/Info.plist`: `12.0`.
- `strings` on the binary: no path with the local user name. 616 lines still start with
  `/Users/runner/work/ort-artifacts/...`: the C++ source paths of the prebuilt ONNX Runtime
  (built by the `ort` crate's CI, user `runner`), not from this machine.
- `hdiutil verify`: VALID; `shasum -a 256 -c` on the `.sha256`: OK.
- Mounted in the Finder: the app icon sits at (165, 200) and Applications at (495, 200), on the
  slots of the background. The window frame is 660x448 points (420 for the background plus 28
  for the title bar).
- Quarantined copy (`xattr -w com.apple.quarantine "0081;<now>;Safari;" <dmg>`):
  `spctl -a -vv -t open --context context:primary-signature <dmg>` says
  `rejected, source=no usable signature`, and `spctl -a -vv -t exec` on the app says `rejected`.
  That is the expected state for an ad-hoc signed, not notarized app: the first open is blocked
  and needs steps 2-4 of the picture. `xattr -d com.apple.quarantine <dmg>` removes the
  attribute.
- A screenshot of the mounted window could not be taken here (`screencapture` has no screen
  recording permission in the builder's session).

Pending, by the owner:

- [ ] Download or quarantine a copy of the DMG, double-click it and follow only the picture on
  macOS 15: "1. Run me", "2. Click Done", "3. Open System Settings > Privacy & Security (scroll
  down)", "4. Open Anyway". Expected: the app opens. Note any copy change here.
- [ ] Look at the mounted window on a Retina screen: background sharp, nothing cut off at the
  bottom, icons on their slots, icon labels readable (also in dark mode).
