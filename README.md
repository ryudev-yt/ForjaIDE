# Forja

IDE de C++ para Unreal Engine en Windows. Rust + WebView2 + Monaco.

- `core/`: índice de C++, resolución de símbolos, avisos de Unreal, compilación con UnrealBuildTool.
- `ui/`: interfaz (TypeScript, sin framework).
- `app/`: ventana nativa (Tauri 2).
- `devserver/`: sirve la interfaz en un navegador para probarla. No se distribuye.
- `installer/`: instalador NSIS por usuario, sin permisos de administrador.

## Compilar en Windows

Requisitos: Rust estable con toolchain MSVC, Visual Studio o Build Tools con "Desarrollo para el escritorio con C++", Node 22 o posterior, WebView2 y NSIS 3 (solo para el instalador).

    cd ui; npm ci; npm run check; npm run build; cd ..
    cargo test --release                # pruebas del motor
    cargo build --release               # núcleo y servidor de desarrollo
    cargo build --release -p forja      # target/release/forja.exe (ui/dist debe existir antes)
    makensis /DOUT=<ruta absoluta>\Forja-instalador.exe /DBIN=<ruta absoluta>\target\release /DICON=<ruta absoluta>\app\icons\icon.ico installer\forja.nsi

Desde Linux: `cargo build --release -p forja --target x86_64-pc-windows-gnu` con mingw-w64.

## Probar la interfaz

    cd e2e; npm install; npx playwright install chromium; node run.mjs

## Decisiones

- El índice no preprocesa ni compila: por eso no hay falsos errores. Los errores salen solo de UnrealBuildTool o de reglas de Unreal comprobables.
- El índice del motor se guarda en `%LOCALAPPDATA%\Forja\index` y se abre con mmap. Si cambia el analizador, subir `VERSION` en `core/src/index.rs`.
- Los archivos del motor se abren en modo lectura.
- Los headers de `core/tests/fixture/Engine` están escritos para las pruebas; no son código de Epic.
