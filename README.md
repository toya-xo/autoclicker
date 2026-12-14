# Autoclicker

autoclicker and macro recorder for Windows, built with Rust and Tauri

<img width="200" height="200" alt="image" src="https://github.com/user-attachments/assets/1aaa1bac-9893-4edb-b942-7dd719755ff6" />
<img width="200" height="200" alt="image" src="https://github.com/user-attachments/assets/f6a162db-8eaa-4f5d-ae7e-1c98df5f6a07" />
<img width="200" height="200" alt="image" src="https://github.com/user-attachments/assets/0ae7261c-7416-4c19-9691-c29bdd69e579" />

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
