# PhotoUnwatermark Plan 3: Packaging and Release

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pushing a `v*` tag builds a macOS Apple silicon DMG and a single portable Windows exe, with `.sha256` files, and creates a draft GitHub release whose notes carry the opening steps for both systems.

**Architecture:** Windows links a self-built ONNX Runtime (ORT) 1.31.0 compiled with the static MSVC runtime, so the exe can use `+crt-static` and needs no Visual C++ DLLs. `DirectML.dll` is delay-loaded and comes only from a "GPU helper" folder that the app downloads with the models, and the DLL search path is locked down at start (the DLL-planting fix). macOS keeps the pyke prebuilt ORT (`aarch64-apple-darwin+coreml`); the `.app` is arm64 only, ad-hoc signed and packed with `dmgbuild` over a rendered pencil-style background. One release workflow builds both, checks the binaries and drafts the release; the owner publishes it.

**Tech Stack:** GitHub Actions (`windows-latest`, `macos-latest` arm64); ONNX Runtime 1.31.0 source build (`build.bat`, CMake, Visual Studio 2022); `ort` 2.0.0-rc.15 / `ort-sys` with `ORT_LIB_PATH`; Tauri 2 bundler (`--bundles app`), `codesign -s -`; Python 3.12 via uv: `dmgbuild`, `playwright` (Chromium, renders the background HTML); `tiffutil`; `dumpbin`; `gh`.

**Spec:** `docs/superpowers/specs/2026-11-23-photounwatermark-design.md` (Constraints, Release). Background: `docs/notes/ort-linking.md` (the spike this plan builds on), `docs/notes/coreml.md`. Earlier plans: Plan 1 (engine), Plan 2, 2b, 2c (app).

**Owner decisions (2026-11-30):** (1) macOS v1 is **Apple silicon only** (pyke ships no `x86_64-apple-darwin` ORT; Intel Macs are not supported in v1, said in README and release notes). This amends the spec's "universal binary" constraint; Task 1 records it in the spec. (2) Windows builds **ORT from source with the static CRT** in CI, so the app stays one exe.

## Global Constraints

- Commits as `007hacky007 <007hacky007@users.noreply.github.com>`, `commit.gpgsign false`; one short imperative subject line, no body, no trailers, no AI attribution. Work on `master`. Pushing, creating releases, uploading assets and pushing tags need the owner's OK each time.
- Nothing in the repo, binaries, release assets, release notes or metadata identifies the author beyond the `007hacky007` handle: no real names, emails, Apple team IDs or local paths (check `strings` on both binaries for `/Users/`, `C:\Users\` and the build machine's user name in Task 7). No signing with a personal certificate: macOS ad-hoc only (`codesign -s -`), Windows unsigned.
- Hyphen-minus only in docs, release notes and UI strings: no Unicode dashes.
- Platforms: macOS 12+ on Apple silicon (`LSMinimumSystemVersion` 12.0, arm64 only); Windows 10/11 x64.
- Windows exe: one file, no installer, no DLLs beside it, nothing extracted to temp folders. Imports only system DLLs; `DirectML.dll` only as a delay-load dependency; no `VCRUNTIME*`, `MSVCP*`, `onnxruntime.dll`.
- Network: only the model download and the GPU helper download (both from this repo's releases, SHA-256 verified), plus user-clicked links opened in the system browser. Nothing at app start.
- Model assets stay on `models-v2`; the GPU helper goes on its own rarely changing tag `gpu-helper-v1`. App releases are `vX.Y.Z` tags and their version equals `[workspace.package] version` in `Cargo.toml` and `version` in `app/package.json`.
- Release asset names: `PhotoUnwatermark-<version>-macos-arm64.dmg`, `PhotoUnwatermark-<version>-windows-x64.exe`, each with `<asset>.sha256` holding `<lower-hex sha256>  <asset name>\n` (the `shasum -a 256` format).
- The release workflow creates a **draft**; publishing is the owner's click.
- Exact copy from the spec for the DMG background: "1. Run me", "2. Click Done", "3. Open System Settings > Privacy & Security (scroll down)", "4. Open Anyway", the macOS 14-and-older tip "On macOS 14 or older: right-click the app and choose Open", and the one-liner `xattr -d com.apple.quarantine <dmg>`. Release notes and README repeat the steps.
- UI words: no "mask", "mark", "unmark", "inpaint", "segment", "threshold", "dilat", "ONNX", "tensor", "DLL", "DirectML" in shown text (the "Show details" raw text is exempt, as in Plan 2). The helper is "GPU helper" / "graphics card helper".

## Review Focus

1. A `DirectML.dll` (or `version.dll`, `dbghelp.dll`) sitting in the Downloads folder next to the exe must never be loaded: static imports resolve from System32 only (`/DEPENDENTLOADFLAG:0x800`), later loads skip the exe folder and the current folder. Test: Task 2 `planted_dll_is_ignored` (CI, Windows).
2. A Windows PC with no GPU helper (download skipped, failed, or deleted) and "graphics card" chosen: the app starts, runs on the processor, and the chip says why with a "Download GPU helper (N MB)" button. It never tries DirectML without the helper, so the delay-load stub can never fault. Tests: Task 3 `helper_missing_runs_on_processor`, `helper_missing_offers_download`.
3. A PC without WebView2: a native message box with the download link instead of a silent exit or a crash. Test: Task 4 `missing_webview2_is_detected` plus the VM check in Task 7.
4. A downloaded DMG on macOS 15 opened by a person who follows only the background picture: steps 1-4 open the app. Checked by hand in Task 7 on a quarantined copy (`xattr -w com.apple.quarantine`).
5. A tag that does not match the versions in `Cargo.toml` / `app/package.json`, or a red build on one platform: no release is drafted at all (never a half release with one platform). Tests: Task 6 `check-version` fails on mismatch; the `release` job `needs` both build jobs.

---

### Task 1: ORT source build for Windows (static CRT)

**Files:**
- Create: `.github/workflows/ort-windows.yml` (reusable: `on: workflow_call` and `workflow_dispatch`), `scripts/build-ort.ps1`
- Modify: `docs/notes/ort-linking.md` (new section "Self-built ORT with the static CRT"), `docs/superpowers/specs/2026-11-23-photounwatermark-design.md` (Constraints, Platforms: "macOS 12+ on Apple silicon (Intel Macs are not supported in v1, owner's decision 2026-11-30)"; Release: "macOS arm64 `.app`")

**Interfaces:**
- Produces: `scripts/build-ort.ps1 -OutDir <dir>` builds ORT `v1.31.0` (git tag, shallow clone of `microsoft/onnxruntime` with submodules) with `build.bat --config Release --parallel --skip_tests --use_dml --enable_msvc_static_runtime --cmake_generator "Visual Studio 17 2022" --build_dir <OutDir>` (no `--build_shared_lib`). The result is laid out so that `ORT_LIB_PATH=<OutDir>` and `ORT_LIB_PROFILE=Release` make `ort-sys` link it statically.
- Produces: the workflow uploads nothing; it fills the cache `ort-1.31.0-win-x64-mt-dml-v1` (path `ort-build`) and exposes output `lib-path`. Callers restore the same key with `actions/cache/restore@v4`. Bump the `-v1` suffix whenever a build flag changes.

- [ ] **Step 1: Write the script and workflow.** The workflow restores the cache first and skips the build on a hit. Before the build, the step prints the ORT tag and the flags. Trim the cache to what `ort-sys` reads (the `Release` folder's `*.lib` files and the headers it needs), so the entry stays under a few GB.
- [ ] **Step 2: Add a link check to the workflow** (runs after a hit or a build): with `ORT_LIB_PATH`, `ORT_LIB_PROFILE=Release` and `RUSTFLAGS="-C target-feature=+crt-static -C link-arg=/DELAYLOAD:DirectML.dll -C link-arg=delayimp.lib"`, run `cargo build --release -p puw-core --example device_report`, then `dumpbin /dependents`. Fail the job if the output contains `VCRUNTIME`, `MSVCP` or `onnxruntime.dll`, or if `DirectML.dll` appears outside "delay load dependencies". Then copy the exe alone into an empty folder and run it with `--cpu` on the models (cache `models-v2-Windows`, as in `ci.yml`).
- [ ] **Step 3: Run it** with `gh workflow run ort-windows.yml` (after the owner OKs the push). Expected: build green (first run about 1 h), link check green, `device_report --cpu` prints CPU for all three models. A second run hits the cache and finishes in minutes. If `ort-sys` does not link the build-dir layout, use the layout its `static_link/mod.rs` expects (read it in `~/.cargo/registry/src/*/ort-sys-2.0.0-rc.15/build/static_link/mod.rs`) and write down the fix in the notes.
- [ ] **Step 4: Record** the run URLs, the exe size, the import list and the build time in `docs/notes/ort-linking.md`. Amend the spec as listed under Files.
- [ ] **Step 5: Commit** `git commit -m "Build ONNX Runtime with the static CRT for Windows"`

### Task 2: Delay-loaded DirectML and the DLL-planting fix

**Files:**
- Create: `crates/puw-core/build.rs`
- Modify: `app/src-tauri/build.rs`, `app/src-tauri/src/main.rs` (first line of `main`), `crates/puw-core/src/engine.rs` (Windows platform module: `harden_dll_search`), `crates/puw-core/src/lib.rs` (re-export), `crates/puw-core/examples/device_report.rs` (calls it first, adds `--expect-dml <dir|none>`), `.github/workflows/ort-windows.yml` (planting test)

**Interfaces:**
- Produces: `pub fn harden_dll_search()` in `puw-core` (no-op off Windows). It calls `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)` (`0x800 | 0x400`) and `SetDllDirectoryW("")` (this removes the current folder from the search). The app and `device_report` call it before anything else. `use_helper_dir` keeps loading `DirectML.dll` by absolute path from the helper folder.
- Produces: link args for `x86_64-pc-windows-msvc` only: `/DELAYLOAD:DirectML.dll`, `delayimp.lib`, `/DEPENDENTLOADFLAG:0x800`. The app emits them from `app/src-tauri/build.rs` (`cargo:rustc-link-arg-bins=`), and `puw-core/build.rs` emits them for its examples (`cargo:rustc-link-arg-examples=`). They work with both the pyke prebuilt (normal CI) and the self-built ORT.
- Consumes: Task 1's cache and link check.

- [ ] **Step 1: Write the failing CI test** `planted_dll_is_ignored` as a step in `ort-windows.yml`. Put the release-built `device_report.exe` in an empty folder together with a planted `DirectML.dll` (any non-DirectML DLL renamed, e.g. a copy of `C:\Windows\System32\version.dll`). Run it twice: with `--cpu --expect-dml none`, where it must exit 0 with "DirectML.dll: not loaded"; and with `--helper <helper dir holding the real redistributable DirectML.dll 1.15.4> --expect-dml <helper dir>`, where the loaded path must be the helper one. `--expect-dml` makes `device_report` exit 1 on any other result. Also check `dumpbin /loadconfig` shows `DependentLoadFlags` `0x800`.
- [ ] **Step 2: Run** the workflow. Expected: FAIL (no flags, no hardening yet: `DependentLoadFlags` missing).
- [ ] **Step 3: Implement** `harden_dll_search`, the two build scripts and the `--expect-dml` option. The engine's Windows `use_helper_dir` already uses `SetDllDirectoryW(dir)`, so its folder is searched under `LOAD_LIBRARY_SEARCH_USER_DIRS`; keep it.
- [ ] **Step 4: Run** the workflow and the normal `ci.yml` checks (`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --release` on both OSes). Expected: PASS.
- [ ] **Step 5: Commit** `git commit -m "Delay-load DirectML and lock down the DLL search"`

### Task 3: The GPU helper download

**Files:**
- Create: `scripts/publish-gpu-helper.sh`
- Modify: `crates/puw-app/src/download.rs`, `crates/puw-app/src/paths.rs` (`gpu` folder), `crates/puw-app/src/device.rs`, `crates/puw-app/src/core.rs` (engine options, `device_fix`), `app/src-tauri/src/commands.rs`, `app/src/lib/api.ts`, `app/src/lib/copy.ts`, `app/src/lib/components/WhyDialog.svelte`, the welcome screen component (size text)
- Test: `crates/puw-app/tests/download.rs`, `crates/puw-app/src/device.rs` (unit tests), `crates/puw-app/tests/core.rs` (or the file that holds the `device_fix` tests), `app/src/test/welcome.test.ts`, `app/src/test/why.test.ts` (or the existing WhyDialog test file)

**Interfaces:**
- Produces: `DataDirs.gpu = root.join("gpu")` (created by `ensure`, removed by `remove_downloaded_data`).
- Produces: `pub fn helper_assets() -> Vec<Asset>`: on Windows one asset, `DirectML.dll` from `https://github.com/007hacky007/PhotoUnwatermark/releases/download/gpu-helper-v1/` with the size and SHA-256 that `publish-gpu-helper.sh` printed; empty on other platforms. `helper_assets_at(base_url)` for tests. `pub fn first_launch_assets() -> Vec<(PathBuf, Asset)>` pairs each asset with its folder (models -> `dirs.models`, helper -> `dirs.gpu`), and the first-launch download goes through it, so on Windows the helper comes with the models, as the spec says.
- Produces: `pub fn download_megabytes(assets) -> u64` (sum of sizes, rounded to the nearest 10 MB). The welcome text and the "Remove downloaded data" text use it through a new command `download_size() -> u64` instead of the fixed `DOWNLOAD_MEGABYTES = 690` (macOS stays "about 690 MB").
- Produces: `device_status(report, prefer_gpu, platform, helper_present: bool)`. On Windows with `prefer_gpu` and no helper, it returns `Cpu` with reason "The graphics card helper is not downloaded." and fixes `[DownloadHelper { bytes }, UseProcessor]`. `AppCore::engine()` passes `gpu_helper_dir: Some(dirs.gpu)` and creates the engine with `prefer_gpu = settings.prefer_gpu && helper_present` (DirectML is never tried without the helper; Review Focus 2).
- Produces: `AppCore::download_helper(&self, on: impl Fn(DownloadProgress), cancel: &AtomicBool) -> Result<()>`, a job that downloads into `dirs.gpu` and then drops the engine. `device_fix(DownloadHelper)` stays a no-op, and the UI calls the new command `download_helper` (with a progress channel) when that fix is clicked, then refreshes the chip.

- [ ] **Step 1: Publish the helper asset (owner's OK first).** `scripts/publish-gpu-helper.sh` downloads `https://www.nuget.org/api/v2/package/Microsoft.AI.DirectML/1.15.4`, takes `bin/x64-win/DirectML.dll` and the package `LICENSE.txt`, prints the size and SHA-256 of each, and runs `gh release create gpu-helper-v1 --prerelease --title "GPU helper v1" --notes "DirectML 1.15.4 redistributable for the Windows app (Microsoft licence in LICENSE-DirectML.txt)."` with `DirectML.dll` and `LICENSE-DirectML.txt`. Record the size and hash for Step 4.
- [ ] **Step 2: Write failing tests.** `download.rs`: `helper_goes_to_gpu_folder` (served by `tiny_http` like the existing tests; after the download `dirs.gpu/DirectML.dll` exists with its `.sha256` note), `first_launch_includes_helper_on_windows` (`#[cfg(windows)]`: the helper is in `first_launch_assets`; `#[cfg(not(windows))]`: it is not), `remove_downloaded_data_removes_helper`. `device.rs`: `helper_missing_offers_download` (Windows, prefer_gpu, `helper_present` false -> `Cpu`, the exact reason, fixes `[DownloadHelper { bytes: N }, UseProcessor]`), `helper_present_changes_nothing` (Plan 2 results unchanged), `mac_never_needs_helper`. Core test `helper_missing_runs_on_processor` (`#[cfg(windows)]`, models present, helper absent, prefer_gpu: `ensure_models(Face)` loads, `report().face` is `Cpu`). Vitest: `welcomeShowsServerSize` (the mocked `downloadSize` 710 renders "about 710 MB"), `downloadHelperButtonShowsProgress` (clicking it calls `downloadHelper`, shows the bar, then refreshes the chip), `noBannedWordsRendered` with "DLL" and "DirectML" added to the banned list for shown text.
- [ ] **Step 3: Run** `cargo test -p puw-app --release` and `pnpm -C app test`. Expected: FAIL.
- [ ] **Step 4: Implement** the interfaces above with the hash and size from Step 1.
- [ ] **Step 5: Run** both test commands plus `pnpm -C app check` and clippy. Expected: PASS.
- [ ] **Step 6: Commit** `git commit -m "Download the GPU helper with the models on Windows"`

### Task 4: WebView2-missing message box

**Files:**
- Create: `app/src-tauri/src/webview2.rs`
- Modify: `app/src-tauri/src/main.rs`, `app/src-tauri/Cargo.toml` (Windows-only `webview2-com` and `windows` features already in `Cargo.lock`, same versions as wry uses)

**Interfaces:**
- Produces: `pub fn webview2_missing(version: Result<String, ()>) -> bool` (pure: missing when the call fails or the version string is empty). `pub const MISSING_TEXT: &str = "PhotoUnwatermark needs the Microsoft Edge WebView2 Runtime, which is not installed on this PC.\n\nClick OK to open the download page. Install the Evergreen runtime, then start PhotoUnwatermark again."`, title "PhotoUnwatermark". URL `https://developer.microsoft.com/microsoft-edge/webview2/`.
- Produces: `#[cfg(windows)] pub fn check_or_explain() -> bool`. It calls `GetAvailableCoreWebView2BrowserVersionString(None)`. When the runtime is missing it shows `MessageBoxW` (`MB_OKCANCEL | MB_ICONWARNING`), opens the URL with `ShellExecuteW` on OK, and returns false. `main` returns early on false, right after `harden_dll_search()` and before the Tauri builder.

- [ ] **Step 1: Write failing unit tests** in `webview2.rs`: `missing_webview2_is_detected` (`Err(())` -> true, `Ok("")` -> true, `Ok("131.0.2903.70")` -> false), `text_is_plain` (no Unicode dashes, mentions "WebView2" and "start PhotoUnwatermark again").
- [ ] **Step 2: Run** `cargo test -p photounwatermark --release webview2`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same tests and clippy on Windows CI (the `check` job). Expected: PASS.
- [ ] **Step 5: Commit** `git commit -m "Explain a missing WebView2 in a message box"`

### Task 5: Final icon and the macOS DMG

**Files:**
- Modify: `app/src-tauri/icons/source.svg` and the generated icons (`pnpm -C app tauri icon icons/source.svg`), `app/src-tauri/tauri.conf.json` (`bundle.macOS`: `"minimumSystemVersion": "12.0"`, `"signingIdentity": "-"`)
- Create: `tools/dmg/background.html`, `tools/dmg/render.py` (Playwright: renders the page at 660x420 CSS px, 1x and 2x, then `tiffutil -cathidpicheck` -> `background.tiff`), `tools/dmg/settings.py` (dmgbuild settings: app icon at (165, 200), `/Applications` link at (495, 200), window 660x420, icon size 128, background `background.tiff`), `tools/dmg/fonts/` (an OFL handwriting font with its `OFL.txt`), `scripts/build-dmg.sh <version>`; add `dmgbuild` and `playwright` to `tools/pyproject.toml` (dependency group `dmg`)

**Interfaces:**
- Produces: `scripts/build-dmg.sh <version>` runs on an arm64 Mac. It runs `pnpm -C app tauri build --bundles app --target aarch64-apple-darwin`, then `codesign --force --deep -s - <app>` and `codesign --verify --deep --strict <app>`, renders the background, runs `uv run --group dmg dmgbuild -s tools/dmg/settings.py -D app=<app> "PhotoUnwatermark" dist-release/PhotoUnwatermark-<version>-macos-arm64.dmg`, then `hdiutil verify` and writes the `.sha256`.

- [ ] **Step 1: Draw the final icon.** The builder decides the design. Keep it generic (a photo with a brush stroke lifting a stamp, or similar), with no brand imitation, readable at 32 px. Regenerate all icon files.
- [ ] **Step 2: Write the background page.** The app icon slot and the arrow to Applications, then the four red pencil steps with the exact copy from Global Constraints, the macOS 14 tip and the `xattr` one-liner in a small monospace line. The red strokes are hand-drawn SVG paths, and the text uses the bundled OFL font. No external URLs in the page (render offline).
- [ ] **Step 3: Build** with `scripts/build-dmg.sh 0.1.0` locally. Expected: the DMG mounts and shows the background sharp on a Retina screen with the icons on their slots; `codesign -dv` says `Signature=adhoc`; `lipo -archs` on the binary says `arm64`; `plutil -extract LSMinimumSystemVersion raw` says `12.0`; `strings` on the binary has no `/Users/`.
- [ ] **Step 4: Check the opening steps by hand** on a quarantined copy (`xattr -w com.apple.quarantine "0081;$(date +%s);Safari;" <dmg>` run in a terminal by the owner, or a copy downloaded through a browser): follow only the picture on macOS 15. Record the result and any copy change in `docs/notes/release.md`.
- [ ] **Step 5: Commit** `git commit -m "Add the final icon and the DMG build"`

### Task 6: Release workflow

**Files:**
- Create: `.github/workflows/release.yml`, `scripts/check-version.sh`, `docs/release-notes.md` (template), `docs/notes/release.md` (how to release, checklist)

**Interfaces:**
- Consumes: Task 1 cache key and `lib-path`, Task 2 link args (already in build scripts), Task 5 `scripts/build-dmg.sh`.
- Produces: `release.yml` runs `on: push: tags: ['v*']` and `workflow_dispatch` (input `dry_run`, default true: build and upload workflow artifacts, no release). Jobs:
  - `version`: `scripts/check-version.sh "$GITHUB_REF_NAME"` (or the dispatch input). It exits 1 unless the tag without `v` equals both `Cargo.toml [workspace.package] version` and `app/package.json` version. Output `version`.
  - `ort`: `uses: ./.github/workflows/ort-windows.yml`.
  - `windows` (`needs: [version, ort]`, `windows-latest`): restore the ORT cache, then `pnpm -C app tauri build --no-bundle` with `ORT_LIB_PATH`, `ORT_LIB_PROFILE=Release`, `RUSTFLAGS=-C target-feature=+crt-static`. Gate it with the same `dumpbin` checks as Task 1 Step 2 plus `DependentLoadFlags 0x800`. Rename the exe to the asset name and write the `.sha256`.
  - `macos` (`needs: version`, `macos-latest`, `timeout-minutes: 90`): `scripts/build-dmg.sh <version>`.
  - `release` (`needs: [version, windows, macos]`, skipped on `dry_run`): fill `docs/release-notes.md` (`{{version}}`, the asset names), then `gh release create v<version> --draft --title "PhotoUnwatermark <version>" --notes-file <filled> <4 files>`.
- Produces: `docs/release-notes.md` holds what is new (one paragraph the owner edits), downloads, the macOS opening steps 1-4 plus the tip and the `xattr` line, the Windows SmartScreen steps ("More info" > "Run anyway") and the WebView2 note, "Apple silicon Macs only (M1 or newer); Intel Macs are not supported yet", "Windows 10 or 11, 64-bit", the checksum line `shasum -a 256 -c <file>.sha256` / `Get-FileHash`, and the responsible-use sentence.

- [ ] **Step 1: Write the failing test** for `check-version.sh`: a tiny shell test in `scripts/test-check-version.sh` that runs the script against a temporary copy of the two files: `v0.1.0` with both at 0.1.0 exits 0; `v0.1.1` exits 1 with "tag v0.1.1 does not match Cargo.toml 0.1.0"; mismatching `package.json` exits 1.
- [ ] **Step 2: Run** `sh scripts/test-check-version.sh`. Expected: FAIL (no script).
- [ ] **Step 3: Implement** the script, the workflow and the notes template. Add `bash scripts/test-check-version.sh` to the `check` job of `ci.yml` (macOS only).
- [ ] **Step 4: Dry run** (owner OKs the push): `gh workflow run release.yml -f dry_run=true`. Expected: all jobs green; artifacts hold the DMG, the exe and two `.sha256` files whose hashes match the files; no release created.
- [ ] **Step 5: Commit** `git commit -m "Add the release workflow"`

### Task 7: README, SmartScreen picture and the first release check

**Files:**
- Modify: `README.md` (Download section above the build-from-source part: links to the latest release, the macOS steps, Apple silicon only, the Windows SmartScreen steps with the picture, WebView2, checksums), `docs/notes/release.md` (results)
- Create: `docs/images/smartscreen.png` (a real SmartScreen dialog captured on the winbench VM, with red pencil arrows in the DMG style, drawn by a `tools/dmg/smartscreen.html` overlay rendered with the same `render.py`)

**Interfaces:**
- Consumes: the dry-run artifacts from Task 6.

- [ ] **Step 1: Windows check on the winbench VM** (clean snapshot, no GPU). Upload the dry-run exe, mark it as downloaded (`Set-Content -Path <exe> -Stream Zone.Identifier -Value "[ZoneTransfer]`nZoneId=3"`), and start it from Explorer. Expected: SmartScreen shows "Windows protected your PC" (capture it for the README picture), "More info" > "Run anyway" opens the app, the first-launch download fetches the models and the GPU helper, the chip and the "why?" text are correct for a PC without a graphics card, and a photo is cleaned on the processor. In a fresh folder, also confirm that `tasklist /m` for the process lists no `DirectML.dll`, `VCRUNTIME*` or `MSVCP*` from the exe folder. If the VM can have WebView2 removed (`vm_snapshot` first, then roll back), check the message box. Otherwise say in `release.md` that only the unit test covers it.
- [ ] **Step 2: macOS check.** Install the dry-run DMG on this Mac from a quarantined copy and follow the picture (Task 5 Step 4). Clean one synthetic set on Core ML.
- [ ] **Step 3: Privacy check** on both binaries and the DMG: `strings` finds no `/Users/`, `C:\Users\`, the local user name, or any name or email other than `007hacky007`. Check that the release notes template is clean too.
- [ ] **Step 4: Release checklist** in `docs/notes/release.md`: the commit is green on `ci.yml` (rerun a job that GitHub never started, "not acquired by Runner"); the thresholds were checked on synthetic and real sets (spec Quality bar); the usability check with a person who has not seen the app has been done (spec), or the owner waives it for 0.1.0; versions bumped; `git tag v<version>` and push (owner); edit the draft's "what is new" paragraph; publish (owner).
- [ ] **Step 5: Write the README Download section** with the picture.
- [ ] **Step 6: Commit** `git commit -m "Explain downloading and opening the app"`
- [ ] **Step 7: Hand over to the owner** with the checklist: they tag `v0.1.0` and push, the workflow drafts the release, and they review and publish it.
