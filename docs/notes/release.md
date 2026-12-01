# Release

## macOS DMG

Built on an Apple silicon Mac with `scripts/build-dmg.sh <version>`. Output:
`dist-release/PhotoUnwatermark-<version>-macos-arm64.dmg` and its `.sha256`. The `.app` is arm64
only, ad-hoc signed (`codesign -s -`), not notarized, `LSMinimumSystemVersion` 12.0. The script
sets `--remap-path-prefix` for the home folder, the Cargo home and the repo, so the crates'
source paths in panic messages do not carry the build machine's user name.

The window background is `tools/dmg/background.html`, rendered by `tools/dmg/render.py`; the
layout is `tools/dmg/settings.py` (see `tools/README.md`).

## Windows exe

Built by the `windows` job of `.github/workflows/release.yml`: `pnpm -C app tauri build
--no-bundle` against the self-built ONNX Runtime (`ort-windows.yml`, cache key
`ort-1.31.0-win-x64-mt-dml-v1`, `ORT_LIB_PATH=<workspace>/ort-build/Release`,
`ORT_LIB_PROFILE=Release`) with `-C target-feature=+crt-static` and `--remap-path-prefix` for the
runner's home, Cargo home and workspace. `scripts/check-imports.ps1 -Standalone` gates the exe:
DependentLoadFlags 0x800, DirectML.dll only as a delay load import, no `VCRUNTIME`, `MSVCP` or
`onnxruntime.dll` import. The job also prints how often the runner's home and workspace paths
still occur in the exe; those left are the upstream build paths inside the ORT library, not
from the app's crates. Output: `PhotoUnwatermark-<version>-windows-x64.exe` and its `.sha256`.

## How to release

`.github/workflows/release.yml` runs on a pushed `v*` tag and on request:

- `version`: `scripts/check-version.sh v<version>` fails unless the tag without `v` equals
  `[workspace.package] version` in `Cargo.toml` and `version` in `app/package.json`
  (`bash scripts/test-check-version.sh` tests it, in the macOS `check` job of `ci.yml`).
- `ort` (the `ort-windows.yml` workflow) and `windows`: the Windows exe, see above.
- `macos`: `scripts/build-dmg.sh <version>` on `macos-latest`.
- `release`: only on a pushed tag. Checks the four files with `sha256sum -c`, fills
  `docs/release-notes.md` (`{{version}}`, `{{dmg}}`, `{{exe}}`) and runs `gh release create
  v<version> --draft` with the DMG, the exe and both `.sha256` files.

A manual run (`gh workflow run release.yml -f dry_run=true`, optionally `-f tag=v<version>`)
builds both files and uploads them as the workflow artifacts `macos-dmg` and `windows-exe`; it
never drafts a release, whatever `dry_run` says.

Steps:

1. Bump the version in `Cargo.toml` (`[workspace.package]`) and `app/package.json`, commit and
   push to `master`.
2. The commit is green on `ci.yml`. If GitHub never started a job ("not acquired by Runner"),
   rerun it with `gh run rerun <id> --failed`.
3. Optional: a dry run as above; download the artifacts (`gh run download <id>`) and check them
   with `shasum -a 256 -c *.sha256`.
4. Owner: `git tag v<version>` and `git push origin v<version>`.
5. Wait for the release workflow; the draft appears under Releases.
6. Owner: edit the "What is new" paragraph of the draft (and drop its HTML comment), then
   publish.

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

### Release workflow dry run (2026-12-01)

`gh workflow run release.yml -f dry_run=true` on 8851bd6:
https://github.com/007hacky007/PhotoUnwatermark/actions/runs/46596272945

- `version`: green, `version 0.1.0 (tag v0.1.0)`.
- `macos`: green. Artifact `macos-dmg` holds `PhotoUnwatermark-0.1.0-macos-arm64.dmg` and its
  `.sha256` (`c39885c6...16b8544`); after `gh run download`, `shasum -a 256 -c` says OK and
  `hdiutil verify` says VALID. The app binary is `arm64`; `strings` finds 616 lines with
  `/Users/runner/`, all of them `/Users/runner/work/ort-artifacts/...` (the prebuilt ORT), none
  from the app's crates or the Cargo registry.
- `ort`: red at the ORT clone (`git clone` of github.com/microsoft/onnxruntime, which returns
  404 since 2026-11-30), so `windows` was skipped. Pending upstream: once the ORT source is back,
  rerun the dry run and check that `windows` passes `check-imports.ps1 -Standalone` and the
  `windows-exe` artifact's `.sha256` matches the exe.
- `release`: skipped (manual run), no release created.
