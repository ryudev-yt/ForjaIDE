//! Sirve la interfaz y el motor por HTTP local para probarlos en un navegador. No forma parte de la aplicación.
use std::io::Write;
use std::sync::{mpsc, Arc, Mutex};
fn main() {
    let ui = std::env::args().nth(1).unwrap_or("ui/dist".into());
    let port = std::env::args().nth(2).unwrap_or("4173".into());
    let subs: Arc<Mutex<Vec<mpsc::Sender<String>>>> = Default::default();
    let s2 = subs.clone();
    let svc = forja_core::service::Service::new(Arc::new(move |n, d| {
        let m = serde_json::to_string(&(n, d)).unwrap();
        s2.lock().unwrap().retain(|t| t.send(m.clone()).is_ok());
    }));
    let srv = Arc::new(tiny_http::Server::http(format!("127.0.0.1:{port}")).unwrap());
    println!("http://127.0.0.1:{port}");
    for mut rq in srv.incoming_requests() {
        let (svc, subs, ui) = (svc.clone(), subs.clone(), ui.clone());
        std::thread::spawn(move || {
            let url = rq.url().split('?').next().unwrap().to_string();
            if url == "/rpc" {
                let mut b = String::new();
                let _ = rq.as_reader().read_to_string(&mut b);
                let v: serde_json::Value = serde_json::from_str(&b).unwrap_or_default();
                let r = match svc.call(v["method"].as_str().unwrap_or(""), v["params"].clone()) {
                    Ok(o) => serde_json::json!({"ok": o}),
                    Err(e) => serde_json::json!({"error": e}),
                };
                let _ = rq.respond(tiny_http::Response::from_string(r.to_string()));
            } else if url == "/events" {
                let (tx, rx) = mpsc::channel();
                subs.lock().unwrap().push(tx);
                let mut w = rq.into_writer();
                let _ = w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n");
                let _ = w.flush();
                for m in rx {
                    if write!(w, "data: {m}\n\n").and_then(|_| w.flush()).is_err() {
                        return;
                    }
                }
            } else {
                let p = if url == "/" { "/index.html" } else { &url };
                let ct = match p.rsplit('.').next().unwrap() { "js" => "text/javascript", "css" => "text/css", "html" => "text/html", "woff2" => "font/woff2", "ttf" => "font/ttf", _ => "application/octet-stream" };
                let r = match std::fs::read(format!("{ui}{p}")) {
                    Ok(b) if !p.contains("..") => tiny_http::Response::from_data(b).with_header(tiny_http::Header::from_bytes("Content-Type", ct).unwrap()),
                    _ => tiny_http::Response::from_data(vec![]).with_status_code(404),
                };
                let _ = rq.respond(r);
            }
        });
    }
}
