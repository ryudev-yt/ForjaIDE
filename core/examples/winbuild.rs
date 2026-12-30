//! Prueba manual en Windows: motor falso con Build.bat y rutas con espacios.
use serde_json::json;
use std::sync::{mpsc, Arc};
fn main() {
    let r = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let s = forja_core::service::Service::new(Arc::new(move |n, d| { let _ = tx.lock().unwrap().send((n.to_string(), d)); }));
    let p = s.call("open", json!({"path": r.join("Demo")})).unwrap();
    println!("{p}");
    s.call("check", json!({"path": format!("{}/Source/Demo/Private/Hero.cpp", p["project"]["dir"].as_str().unwrap()), "target": "DemoEditor", "config": "Development"})).unwrap();
    for (n, d) in rx { println!("{n} {d}"); if n == "build/end" { break } }
}
