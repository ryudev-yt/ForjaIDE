# Forja

IDE de C++ para Unreal Engine en Windows. Rust + WebView2 + Monaco.

- `core/`: índice de C++, resolución de símbolos, avisos de Unreal, compilación con UnrealBuildTool.
- `ui/`: interfaz (TypeScript, sin framework).
- `app/`: ventana nativa (Tauri 2).
- `devserver/`: sirve la interfaz en un navegador para probarla. No se distribuye.
- `installer/`: instalador NSIS por usuario, sin permisos de administrador.

## Compilar

    cd ui && npm ci && npm run build && cd ..
    cargo test                       # pruebas del motor
    cargo build --release -p forja   # en Windows; desde Linux: --target x86_64-pc-windows-gnu
    makensis -DOUT=Forja-instalador.exe -DBIN=<carpeta del .exe> -DICON=app/icons/icon.ico installer/forja.nsi

## Decisiones

- El índice no preprocesa ni compila: por eso no hay falsos errores. Los errores salen solo de UnrealBuildTool o de reglas de Unreal comprobables.
- El índice del motor se guarda en `%LOCALAPPDATA%\Forja\index` y se abre con mmap. Si cambia el analizador, subir `VERSION` en `core/src/index.rs`.
- Los archivos del motor se abren en modo lectura.
- Los headers de `core/tests/fixture/Engine` están escritos para las pruebas; no son código de Epic.
