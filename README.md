# Autoclicker

autoclicker and macro recorder for Windows, built with Rust and Tauri

## Features
- **Clicker:** set the delay in ms, pick left, right or middle button, and optionally a max click count.
- **Macro:** record mouse and keyboard input, then play it
  - Positions replay on the exact pixel on every monitor, including monitors at negative coordinates
  - Macros are saved as JSON in `%APPDATA%\dev.local.autoclicker\macros\`.

## Build
```powershell
cd src-tauri
cargo +stable-x86_64-pc-windows-msvc build --release --target x86_64-pc-windows-msvc
```

## Tests
```powershell
cargo +stable-x86_64-pc-windows-msvc test --release --target x86_64-pc-windows-msvc
```

The cursor accuracy test moves the real mouse.

```powershell
$env:PTS = "0,0;1919,1079"
cargo +stable-x86_64-pc-windows-msvc test --release --target x86_64-pc-windows-msvc -- --ignored
```
