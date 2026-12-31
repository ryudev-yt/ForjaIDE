# Forja

Desktop IDE for Unreal Engine C++ on Windows, meant to replace Visual Studio. Rust + Tauri 2 (WebView2) + Monaco. "Forja" is a provisional name.

Goals: open and respond very fast, Peek Definition working from the moment a project opens (engine code included), no false errors, clear Unreal-specific errors, few settings.

The app language (UI and messages) is Spanish. The README is in English. This repository is public: never commit personal paths, private data or Epic source code.

## Build and test (Windows, PowerShell)

Requirements: Rust stable (MSVC toolchain), Visual Studio or Build Tools with the C++ desktop workload, Node 22 or later, WebView2. NSIS 3 only for the installer.

Order matters: the app embeds `ui/dist` when it compiles.

```powershell
cd ui; npm ci; npm run check; npm run build; cd ..
cargo test --release
cargo build --release
cargo build --release -p forja
.\target\release\forja.exe
```

`cargo test` should report 12 passing tests. UI end-to-end test, with a simulated engine (must end with `TODO BIEN`):

```powershell
cd e2e; npm install; npx playwright install chromium; node run.mjs
```

The installer command is in `README.md`.

## Automated tests (required)

Every new feature or behavior change ships with automated tests that prove it works, written in the same task. A bug fix gets a test that fails without the fix.

- Logic in `core/`: tests in `core/tests/`, using the fixture project and engine there.
- UI behavior: steps in `e2e/run.mjs`.
- Run the affected tests before reporting the work as done, and report the real result. If something cannot be tested automatically (for example, it needs a real engine or the native window), say so and explain how to check it by hand.

## Layout

- `core/`: all the logic, no UI.
  - `parser.rs`: error-tolerant C++ declaration parser that understands `UCLASS`, `UPROPERTY`, delegates. It does not preprocess or compile.
  - `index.rs`: compact on-disk index, opened with mmap.
  - `resolve.rs`: go to definition, expression types, inheritance, `Super`, `Cast<T>`, `TObjectPtr`, `auto`.
  - `lint.rs`: Unreal-specific warnings (UE001 to UE021).
  - `build.rs`: runs UnrealBuildTool, parses and explains its errors, proposes fixes.
  - `project.rs`: reads the .uproject and locates the engine.
  - `specs.rs`: specifiers, snippets and class templates.
  - `service.rs`: the only entry point for the UI, `call(method, params)`, plus events.
- `ui/`: TypeScript without a framework. `main.ts` holds most of it, `lang.ts` highlighting and colors, `keys.ts` configurable shortcuts (the actions are listed in `COMMANDS` in `main.ts`), `rpc.ts` the bridge to Rust.
- `app/`: native Tauri window.
- `devserver/`: serves the UI in a browser for testing. Not distributed.
- `e2e/`: UI test. `installer/`: per-user NSIS installer, no admin rights.

Runtime data lives in `%LOCALAPPDATA%\Forja`.

## Decisions to keep

- Own index instead of clangd or IntelliSense: this is what avoids the wait and the false errors.
- Errors come only from UnrealBuildTool or from Unreal rules that can be verified. When in doubt, do not warn.
- Headers that the module's PCH provides are never reported as missing, same as Visual Studio IntelliSense and Rider. UnrealBuildTool never uses the PCH with `-SingleFile=`, so when check-on-save fails, `build.rs` repeats it with `cl.exe`, the PCH and the `.rsp` files in `Intermediate`, and that result counts. Without a previous full build there is no PCH and the first result stands.
- Engine files open read-only. Forja writes only inside the user's project.
- Bump `VERSION` in `core/src/index.rs` whenever the parser or the index format changes.
- `dangerousDisableAssetCspModification` in `tauri.conf.json` is intentional: without it styles are blocked and the file tree loses its indentation.
- The headers in `core/tests/fixture/Engine` were written for the tests. Never add Epic code.

## Not verified yet

- Building with MSVC: version 0.1.0 was cross-compiled from Linux with mingw.
- A real engine: read time, memory and accuracy on Epic's code.
- Building while the editor is open (Live Coding usually blocks it).
- The window on real Windows with WebView2, including whether F5, F7, F12 and Ctrl+P reach the app.
- Automatic detection of engines and projects.

Before building or saving in a real Unreal project, ask the user and check that the project is under version control.

## Missing

- Debugger with breakpoints (the biggest gap), symbol rename, Git integration, code signing.
- Index limits: it does not expand macros, and complex templates or similar overloads may resolve wrong.
