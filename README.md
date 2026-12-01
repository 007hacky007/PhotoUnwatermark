<p align="center">
  <img src="app/src-tauri/icons/source.svg" width="96" alt="PhotoUnwatermark logo">
</p>

<h1 align="center">PhotoUnwatermark</h1>

<p align="center">
  <b>A whole set of photos with the same watermark on them? PhotoUnwatermark gives you clean copies.</b><br>
  Free, open source, for macOS and Windows 10 and 11 (64-bit). Your photos never leave your computer.
</p>

<p align="center">
  <a href="#download"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="#getting-started">Getting started</a>
  &nbsp;·&nbsp;
  <a href="#features">Features</a>
  &nbsp;·&nbsp;
  <a href="#how-it-works">How it works</a>
  &nbsp;·&nbsp;
  <a href="#how-fast-is-it">How fast is it?</a>
  &nbsp;·&nbsp;
  <a href="#good-to-know">Good to know</a>
</p>

<p align="center">
  <img src="docs/images/board.png" width="760" alt="Twelve photos sorted into two groups, one per watermark, with the watermark of the first group painted in red">
</p>

> [!IMPORTANT]
> Use PhotoUnwatermark only on photos you own or have permission to edit, for example the proofs
> of your own event that you have paid for.

## What it does

You add every photo that carries the watermark. PhotoUnwatermark compares them, works out where
the watermark is and shows it to you painted in red. After you have checked it, it paints the
watermark out of every photo you pick. The originals are never changed: the results are saved as
new files in a folder next to them.

- **It learns from the whole set.** A watermark stamped on many photos is the one thing that
  stays the same while the pictures change. The more photos you add, the better it finds even a
  faint or thin watermark.
- **One drawing per watermark.** Photos with the same watermark form a group. You check one
  drawing per group, and the app finds the watermark in every photo of that group, also where it
  sits at a different spot or size.
- **You always see it first.** Nothing is removed before you have seen the red area. Eyes and
  faces are kept out of the automatic guess.
- **Full resolution.** Photos are cleaned at their full size (tested up to 36 megapixels) by LaMa,
  an AI model made for filling in missing parts of an image.
- **Offline.** After a one-time download of the AI models (about 690 MB on a Mac, about 710 MB on Windows, which also downloads a graphics card helper) the app works without
  the internet. No account, no telemetry.

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/add-photos.png" alt="Adding photos"><br>
      <b>Add photos or a whole folder.</b> Drag them in or choose them. The app tells you whether
      there are enough photos of each size to compare.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/preview.jpg" alt="Before and after on one photo"><br>
      <b>Try it on one photo.</b> Check the red drawing, fix it with a brush, an eraser or a
      rectangle, and preview the result before cleaning the whole set.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/remove.png" alt="Cleaning the photos"><br>
      <b>Clean them all.</b> Pick the photos to clean and follow the progress with the time
      left. Stop at any time; finished photos are kept.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/done.png" alt="The results with before and after"><br>
      <b>Compare and keep.</b> Drag the divider to compare before and after. Save the watermark
      so the next set with it starts from your drawing.
    </td>
  </tr>
</table>

More things it does:

- **Several watermarks at once.** Add photos with different watermarks together and they are
  sorted into groups. If the sorting is wrong, drag a photo into another group or onto a new row.
- **Watermarks that move.** Where the watermark sits elsewhere on some photos, the app finds it
  there too. You can move, resize or turn the drawing on one photo or on all of them.
- **Photos it is not sure about** are marked: a yellow check means "probably right, worth a
  glance", a question mark means "please look before cleaning".
- **Saved watermarks.** Save the drawing when a set is done; a later set with the same watermark
  can copy it instead of starting from scratch.
- **Detail or speed.** Settings > Detail vs speed: Best detail, Balanced or Faster.
- **Uses your hardware.** The Neural Engine on Apple silicon Macs, the graphics card on Windows,
  and the processor otherwise. The app shows which one it uses, and why when it falls back to the
  processor.

## How it works

1. **Find.** Photos of the same size are compared pixel by pixel. The scene changes from photo
   to photo, so its edges cancel out; the edges of the watermark stay. An AI watermark finder adds
   its own guess on one photo, and the two make the first drawing. A face finder keeps eyes and
   faces out of it.
2. **Match.** The drawing is matched against every other photo: at the same spot first, then
   anywhere, also at another size or slightly turned. The photos where it fits form the group.
3. **Check.** You see the drawing in red on any photo of the group and can paint, erase, move or
   resize it. A change applies to the whole group.
4. **Clean.** LaMa fills in the red area of every picked photo from what is around it, at full
   resolution. The result is saved as a new file with the same name.

## How fast is it?

Measured on an Apple silicon Mac (Neural Engine) with 24-megapixel photos:

| What | Time |
|---|---|
| Finding the watermark in a set of 8 photos | about 6 seconds |
| Trying the removal on one photo | about 13 seconds |
| Cleaning one photo, Faster | about 23 seconds |
| Cleaning one photo, Best detail | 75 to 105 seconds |

Smaller photos and smaller watermarks are quicker. Without a supported graphics card everything
runs on the processor: in a Windows 11 virtual machine without one, the 6-megapixel sample photos
in the screenshots took about 25 seconds each at Best detail. All measurements and how they were
made: [docs/notes/thresholds.md](docs/notes/thresholds.md).

## Download

Get the latest version from the
[Releases page](https://github.com/007hacky007/PhotoUnwatermark/releases/latest):

- **macOS:** `PhotoUnwatermark-<version>-macos-arm64.dmg`. Apple silicon Macs only (M1 or newer);
  Intel Macs are not supported yet. macOS 12 or newer.
- **Windows:** `PhotoUnwatermark-<version>-windows-x64.exe`. Windows 10 or 11, 64-bit. A single
  portable exe, no installer.

On first launch the app downloads the models it needs (about 690 MB on a Mac, about 710 MB on Windows, which also downloads a graphics card helper) and then works offline.

### Opening on macOS

The app is not notarized by Apple, so macOS blocks the first open. The DMG window shows the same
steps:

1. Open the DMG and double-click PhotoUnwatermark ("Run me"). macOS says it cannot check the app.
2. Click **Done**.
3. Open System Settings > Privacy & Security (scroll down).
4. Click **Open Anyway** and confirm.

Tip: on macOS 14 or older, right-click the app and choose Open instead.

If macOS still refuses, remove the download mark from the DMG in Terminal and open it again:

```sh
xattr -d com.apple.quarantine PhotoUnwatermark-<version>-macos-arm64.dmg
```

### Opening on Windows

The exe is not signed, so Microsoft Defender SmartScreen may show "Windows protected your PC" on
the first start:

1. Click **More info**.
2. Click **Run anyway**.

<p align="center">
  <img src="docs/images/smartscreen.png" width="760" alt="The Windows protected your PC dialog twice: first with More info circled, then with the Run anyway button circled">
</p>

The app needs the Microsoft Edge WebView2 Runtime, which Windows 10 and 11 usually have. If it is
missing, the app says so and opens the download page: install the Evergreen runtime, then start
PhotoUnwatermark again.

### Checksums

Each download has a `.sha256` file. Put both in one folder and check:

- macOS: `shasum -a 256 -c PhotoUnwatermark-<version>-macos-arm64.dmg.sha256`
- Windows (PowerShell): `Get-FileHash PhotoUnwatermark-<version>-windows-x64.exe`, then compare
  the hash with the first word of the `.sha256` file (case does not matter).

## Getting started

Once the models are downloaded:

1. **Add every photo with the watermark**, also the ones you do not want cleaned, and click
   **Find watermarks**.
2. **Check the groups.** Look at the red drawing of each group and fix it where needed. Photos
   with a question mark need a look.
3. **Choose the photos to clean** and click the **Clean** button.
4. The results are in a folder called `Without watermark` next to the originals. The name and the
   place can be changed in Settings.

## Good to know

- **More photos, better results.** The app needs at least 3 photos of the same size to compare
  them; with 8 or more it finds faint and thin watermarks much more reliably.
- **Check the drawing.** The automatic drawing is a first guess. It can miss a small line of text
  next to a large one, or take in a bit of the scene around the watermark. A rectangle over a
  missed part, or the eraser on an extra one, fixes that for the whole group.
- **Thin outline lettering** is drawn as thin lines only, so the picture inside the letters is
  kept.
- **What it cannot do:** invisible watermarks (such as SynthID), video, and watermarks that cover
  most of the photo. A large, dense watermark leaves the cleaner little to work from, and the
  result can look smudged.
- **Where data is stored:**

  | System | Folder |
  |---|---|
  | macOS | `~/Library/Application Support/PhotoUnwatermark` |
  | Windows | `%LOCALAPPDATA%\PhotoUnwatermark` |

  Inside: `models/` (downloaded models), `watermarks/` (saved watermarks), `gpu/` (Windows only, the graphics card helper), `cache/` (compiled-model
  cache) and `settings.json`. Removing the folder resets the app (or use Settings > Advanced >
  Remove downloaded data). Your photos are never stored there.
- **Network use:** only the one-time download of the models (and, on Windows, the graphics card helper) from this project's GitHub releases. Photos are never uploaded.

## Building from source

Prerequisites: Rust stable (via [rustup](https://rustup.rs)), Node LTS and
[pnpm](https://pnpm.io). On Windows also the Microsoft C++ build tools and WebView2 (part of
Windows 11).

```sh
git clone https://github.com/007hacky007/PhotoUnwatermark.git
cd PhotoUnwatermark
pnpm -C app install
pnpm -C app tauri dev
```

On first start the app downloads its AI models (about 690 MB) and then works offline. For
development you can fetch them yourself and point the app at them:

```sh
PUW_MODELS_DIR=/path/to/models scripts/fetch-models.sh
PUW_MODELS_DIR=/path/to/models pnpm -C app tauri dev
```

(On Windows use `scripts/fetch-models.ps1`.) A release binary without an installer:
`pnpm -C app tauri build --no-bundle`, then run `target/release/photounwatermark`.

## For developers

| Folder | What is in it |
|---|---|
| `crates/puw-core` | The engine: finding, matching, the face guard and removal (ONNX Runtime) |
| `crates/puw-app` | The logic behind the screens: photo sets, groups, jobs, settings |
| `crates/puw-dev` | A developer command line for benchmarks and checks on photo sets |
| `app/` | The desktop app (Tauri 2, Svelte 5) |
| `tools/` | Python tools: synthetic test sets and the model export ([tools/README.md](tools/README.md)) |
| `docs/` | The design, the plans and the measurements |

Tests: `cargo test --workspace --release` and `pnpm -C app test`. The tests that run the real
models need `PUW_MODELS_DIR`. Before pushing, `scripts/ci-local.sh` runs the CI checks on a Mac
(workflow lint through Docker, then the steps of the `check` job; `--quick` skips `cargo test`).
The Windows-only steps still need the CI runner. The design is in
[docs/superpowers/specs/2026-11-23-photounwatermark-design.md](docs/superpowers/specs/2026-11-23-photounwatermark-design.md).

## License

PhotoUnwatermark is free software under the MIT License (see [LICENSE](LICENSE)). The AI models
it downloads keep their own licences, listed in the app under Settings > About and in
[tools/models/LICENSES.md](tools/models/LICENSES.md):

- Watermark finder: watermark-remover by DevynLabs, Apache License 2.0.
- Watermark remover: LaMa (big-lama) by Samsung Research, Apache License 2.0.
- Face finder: YuNet from OpenCV Zoo, MIT License.

The sample photos in the screenshots are from [Unsplash](https://unsplash.com) (Unsplash
License), with a made-up watermark added: Alexey Topolyanskiy, Philippe Wuyts, Andrew Ridley,
Wolfgang Lutz, Andrew Coelho, Rachel Davis, Christian Joudrey, Margaret Barley, Thomas Lefebvre,
Marat Gilyadzinov, Schicka and Vee O.
