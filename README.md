# Autoclicker

A small pixel-style autoclicker and macro recorder for Windows. It is built with Rust and Tauri 2 and ships as a single portable `.exe`.

## Features
- **Clicker:** set the delay in ms, pick left, right or middle button, and optionally a max click count. The segment bar fills as real clicks happen.
- **Macro:** record mouse and keyboard input, then play it back with speed (0.25x to 4x) and repeat (0 loops until stopped).
  - Positions replay on the exact pixel on every monitor, including monitors at negative coordinates.
  - Macros are saved as JSON in `%APPDATA%\dev.local.autoclicker\macros\`. You can load them from that list or pick any file.
- **Hotkey:** global, default `F6`. On the Clicker tab it starts and stops clicking. On the Macro tab it stops a recording or playback, or starts playback when idle.
- **Settings (⚙):** change the hotkey and pick one of 7 color themes.
- The pixel fonts (Press Start 2P and VT323, both OFL) are bundled, so the app works offline.

## Build
You need Rust with the `stable-x86_64-pc-windows-msvc` toolchain and the VS Build Tools (C++).

```powershell
cd src-tauri
cargo +stable-x86_64-pc-windows-msvc build --release --target x86_64-pc-windows-msvc
```

The output is `target/x86_64-pc-windows-msvc/release/autoclicker.exe`. It is a standalone file: no DLLs, no installer. It uses the WebView2 runtime that ships with Windows 10 and 11.

## Tests
```powershell
cargo +stable-x86_64-pc-windows-msvc test --release --target x86_64-pc-windows-msvc
```

The cursor accuracy test moves the real mouse. It only runs when you ask for it:

```powershell
$env:PTS = "0,0;1919,1079"
cargo +stable-x86_64-pc-windows-msvc test --release --target x86_64-pc-windows-msvc -- --ignored
```
