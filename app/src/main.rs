#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use forja_core::service::Service;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn rpc(svc: State<'_, Arc<Service>>, method: String, params: String) -> Result<String, String> {
    let svc = svc.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let p = serde_json::from_str(&params).map_err(|e| e.to_string())?;
        // Un fallo en una consulta no debe cerrar el editor con trabajo sin guardar.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| svc.call(&method, p))).unwrap_or_else(|_| Err("Error interno de Forja en esta acción".into())).map(|v| v.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick(app: tauri::AppHandle, kind: String) -> Option<String> {
    let d = app.dialog().file();
    let r = if kind == "engine" {
        d.set_title("Carpeta del motor de Unreal").blocking_pick_folder()
    } else {
        d.set_title("Abrir proyecto de Unreal").add_filter("Proyecto de Unreal", &["uproject"]).blocking_pick_file()
    };
    r.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().replace('\\', "/"))
}

#[tauri::command]
fn start_arg() -> Option<String> {
    std::env::args().skip(1).find(|a| !a.starts_with('-')).map(|a| a.replace('\\', "/"))
}

/// Sin consola, un fallo al arrancar sería invisible: mostrarlo en un cuadro de Windows.
fn fatal(m: &str) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(h: isize, t: *const u16, c: *const u16, f: u32) -> i32;
        }
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // SAFETY: ambas cadenas terminan en cero y viven durante la llamada.
        unsafe { MessageBoxW(0, w(m).as_ptr(), w("Forja").as_ptr(), 0x10) };
    }
    #[cfg(not(windows))]
    eprintln!("{m}");
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![rpc, pick, start_arg])
        .setup(|app| {
            let h = app.handle().clone();
            app.manage(Service::new(Arc::new(move |n, d| {
                let _ = h.emit("forja", serde_json::json!([n, d]).to_string());
            })));
            // Oculta hasta que la interfaz esté pintada: evita el destello en blanco
            let w = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
                .title("Forja")
                .inner_size(1440.0, 900.0)
                .min_inner_size(900.0, 560.0)
                .maximized(true)
                .visible(false)
                .theme(Some(tauri::Theme::Dark))
                .background_color(tauri::window::Color(20, 22, 27, 255))
                .build();
            if let Err(e) = w {
                fatal(&format!("Forja no pudo crear su ventana. Suele faltar Microsoft WebView2: instálalo desde\nhttps://developer.microsoft.com/microsoft-edge/webview2/\n\nDetalle: {e}"));
                std::process::exit(1);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Forja");
}
