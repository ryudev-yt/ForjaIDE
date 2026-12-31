# Forja

Forja is a desktop IDE dedicated to one thing: writing C++ for Unreal Engine on Windows. It brings code editing, navigation, Unreal-specific checks and builds together in one focused app.

A project by [Ryu GameDev](https://github.com/ryudev-yt), a Spanish-language game development YouTuber.

> **This project is vibecoded.** The code is written by AI, using [Claude Code](https://claude.com/claude-code), and directed by Ryu. It has not been reviewed by an experienced Rust developer, so keep that in mind before you rely on it. Corrections are welcome.

> **Status: early development (0.1.0).** Forja has been tested with a simulated engine, not yet with a real Unreal Engine installation. Expect rough edges, and keep your project under version control.

## Why

General-purpose IDEs such as Visual Studio can do almost anything, but for Unreal C++ that often means waiting for IntelliSense to load, red underlines on code that compiles fine, and a lot of settings to get right.

Forja is meant as a focused alternative. The goals are:

- **Fast**: it opens quickly and stays responsive.
- **Navigation from the start**: Peek Definition should work as soon as a project opens, engine code included.
- **No false errors**: it only reports what UnrealBuildTool says, or Unreal rules that can be checked.
- **Clear messages**: build errors are explained with Unreal in mind.
- **Little to configure**: a pleasant editor that works out of the box.

## Features

| Action | Shortcut |
|---|---|
| Find a file / find a symbol | `Ctrl+P` / `Ctrl+T` |
| Search text in files | `Ctrl+Shift+F` |
| Go to definition / Peek Definition | `F12` / `Alt+F12` |
| Find usages | `Shift+F12` |
| Switch between `.h` and `.cpp` | `Ctrl+K, Ctrl+O` (configurable) |
| Create the implementation in the `.cpp` | `Alt+Enter` |
| Build | `Ctrl+B` or `F7` |
| Open Unreal | `F5` |

It also has autocomplete that adds the `#include` for you, full function overrides, a new class wizard, a check of each `.cpp` when you save it, and the live Unreal log.

The `Atajos` button in the status bar opens the shortcut settings. For now only the `.h`/`.cpp` switch can be remapped.

The interface is currently in Spanish.

### Not there yet

- Debugger with breakpoints: you still need another tool to debug.
- Symbol renaming and Git integration.
- Macro expansion. Complex templates and similar overloads may resolve to the wrong place.

## How it works

Forja uses its own C++ index instead of clangd or IntelliSense. The index reads declarations, including macros such as `UCLASS` and `UPROPERTY`, without preprocessing or compiling the code. That is what avoids the long wait and the false errors.

Engine files always open as read-only. The engine index is stored in `%LOCALAPPDATA%\Forja\index`.

Built with Rust, [Tauri 2](https://tauri.app) and the [Monaco](https://microsoft.github.io/monaco-editor/) editor.

| Folder | Contents |
|---|---|
| `core/` | C++ index, symbol resolution, Unreal checks and builds |
| `ui/` | Interface, in TypeScript without a framework |
| `app/` | Native window |
| `devserver/` | Serves the interface in a browser for testing; not distributed |
| `e2e/` | End-to-end test of the interface |
| `installer/` | Per-user NSIS installer, no admin rights needed |

## Download

The repository contains only source code. Installers are published separately, in [Releases](https://github.com/ryudev-yt/ForjaIDE/releases). If there is no release yet, build Forja from source.

## Build from source

You need:

- Rust stable with the MSVC toolchain
- Visual Studio or Build Tools with the "Desktop development with C++" workload
- Node 22 or later
- WebView2 (included in Windows 11)
- NSIS 3, only for the installer

Build the interface first, because the app embeds it:

```powershell
cd ui; npm ci; npm run check; npm run build; cd ..
cargo build --release -p forja
.\target\release\forja.exe
```

To build the installer, replace `<path>` with the absolute path of the repository:

```powershell
makensis /DOUT=<path>\Forja-instalador.exe /DBIN=<path>\target\release /DICON=<path>\app\icons\icon.ico installer\forja.nsi
```

From Linux, with mingw-w64: `cargo build --release -p forja --target x86_64-pc-windows-gnu`.

### Tests

GitHub Actions runs them on every push, and builds the installer.

```powershell
cargo test --release
cargo build --release
cd e2e; npm ci; npx playwright install chromium; node run.mjs
```

The engine headers in `core/tests/fixture/Engine` were written for the tests. They are not Epic Games code.

## Disclaimer

Forja is an independent project. It is not affiliated with or endorsed by Epic Games or Microsoft.

## License

Forja is open source under the [MIT License](LICENSE). You can use, modify, redistribute and sell it, including in commercial projects, as long as you keep the license notice.

Third-party dependencies keep their own licenses.
