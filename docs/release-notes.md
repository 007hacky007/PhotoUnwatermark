## What is new

<!-- Replace this paragraph before publishing the draft. -->
PhotoUnwatermark {{version}} finds the watermarks that repeat across a set of photos and removes them, on your own computer.

## Downloads

- **macOS:** [{{dmg}}](https://github.com/007hacky007/PhotoUnwatermark/releases/download/v{{version}}/{{dmg}}). Apple silicon Macs only (M1 or newer); Intel Macs are not supported yet. macOS 12 or newer.
- **Windows:** [{{exe}}](https://github.com/007hacky007/PhotoUnwatermark/releases/download/v{{version}}/{{exe}}). Windows 10 or 11, 64-bit. A single portable exe, no installer.

On first launch the app downloads the models it needs (and, on Windows, a graphics card helper) and then works offline.

## Opening on macOS

The app is not notarized by Apple, so macOS blocks the first open. The DMG window shows the same steps:

1. Open the DMG and double-click PhotoUnwatermark ("Run me"). macOS says it cannot check the app.
2. Click **Done**.
3. Open System Settings > Privacy & Security (scroll down).
4. Click **Open Anyway** and confirm.

Tip: on macOS 14 or older, right-click the app and choose Open instead.

If macOS still refuses, remove the download mark from the DMG in Terminal and open it again:

```
xattr -d com.apple.quarantine {{dmg}}
```

## Opening on Windows

The exe is not signed, so Microsoft Defender SmartScreen may show "Windows protected your PC" on the first start:

1. Click **More info**.
2. Click **Run anyway**.

The app needs the Microsoft Edge WebView2 Runtime, which Windows 10 and 11 usually have. If it is missing, the app says so and opens the download page: install the Evergreen runtime, then start PhotoUnwatermark again.

## Checksums

Each download has a `.sha256` file. Put both in one folder and check:

- macOS: `shasum -a 256 -c {{dmg}}.sha256`
- Windows (PowerShell): `Get-FileHash {{exe}}`, then compare the hash with the first word of `{{exe}}.sha256` (case does not matter).

## Responsible use

Intended for photos you own or have permission to edit.
