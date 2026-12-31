//! Compilación con UnrealBuildTool y traducción de sus errores a algo accionable.
use crate::index::{norm, Index};
use crate::parser::*;
use crate::project::{module_of, Project};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};

macro_rules! re {
    ($s:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($s).unwrap())
    }};
}

pub struct Diag {
    pub severity: String,
    pub path: String,
    pub line: u32,
    pub col: u32,
    pub code: String,
    pub message: String,
}

pub fn parse_line(l: &str) -> Option<Diag> {
    let l = l.trim();
    // El prefijo "[12/40] " o "  " de UBT no importa: se busca la ruta
    let msvc = re!(r"(?i)^(?:\[[^\]]*\]\s*)?(.+?\.(?:h|hpp|cpp|inl|c|cc|cs|ipp|uproject|uplugin))\((\d+)(?:[,-](\d+)[^)]*)?\)\s*:\s*(?:(fatal error|error|warning)\s*([A-Z]+\d+)?\s*:?\s*)(.*)$");
    if let Some(c) = msvc.captures(l) {
        return Some(Diag {
            severity: if c[4].to_lowercase().contains("warning") { "warning" } else { "error" }.into(),
            path: norm(Path::new(&c[1])),
            line: c[2].parse().unwrap_or(1),
            col: c.get(3).and_then(|x| x.as_str().parse().ok()).unwrap_or(0),
            code: c.get(5).map(|x| x.as_str().to_uppercase()).unwrap_or_default(),
            message: c[6].trim().into(),
        });
    }
    let clang = re!(r"^(.+?\.(?:h|hpp|cpp|inl|c|cc)):(\d+):(\d+):\s*(fatal error|error|warning):\s*(.*)$");
    if let Some(c) = clang.captures(l) {
        return Some(Diag { severity: if &c[4] == "warning" { "warning" } else { "error" }.into(), path: norm(Path::new(&c[1])), line: c[2].parse().unwrap_or(1), col: c[3].parse().unwrap_or(0), code: String::new(), message: c[5].into() });
    }
    let link = re!(r"^(.*?)\s*:\s*(?:fatal )?(error|warning)\s+(LNK\d+)\s*:\s*(.*)$");
    if let Some(c) = link.captures(l) {
        return Some(Diag { severity: c[2].into(), path: String::new(), line: 0, col: 0, code: c[3].into(), message: c[4].into() });
    }
    let gen = re!(r"(?i)^(?:UnrealBuildTool\s*:\s*|UnrealHeaderTool\s*:\s*|UBT\s*:\s*)?(error|warning)\s*:\s*(.+)$");
    if let Some(c) = gen.captures(l) {
        return Some(Diag { severity: c[1].to_lowercase(), path: String::new(), line: 0, col: 0, code: String::new(), message: c[2].into() });
    }
    if l.contains("Live Coding is active") {
        return Some(Diag { severity: "error".into(), path: String::new(), line: 0, col: 0, code: "LIVE".into(), message: l.into() });
    }
    None
}

/// Si la línea anuncia que algo terminó bien. Si también habla de un fallo ("1 succeeded, 1 failed"), no cuenta.
fn succeeded(l: &str) -> bool {
    re!(r"(?i)\b(?:succeeded|successful|successfully)\b|^\s*Target is up to date").is_match(l) && !re!(r"(?i)\bfail|\bnot successful|\b0 succeeded").is_match(l)
}

/// Color de una línea de la compilación: "error", "warning", "ok" o ninguno.
/// Reconoce más líneas que `parse_line`, porque aquí equivocarse solo cambia el color y no crea un problema en la lista.
pub fn build_tone(l: &str) -> Option<&'static str> {
    let sev = parse_line(l).map(|d| d.severity).or_else(|| re!(r"(?i)(?:^|:)\s*(?:(?:fatal|command line) )?(error|warning)(?: [A-Z]+\d+)?\s*:").captures(l).map(|c| c[1].to_lowercase()));
    match sev.as_deref() {
        Some("warning") => Some("warning"),
        Some(_) => Some("error"),
        None if re!(r"(?i)^\s*(?:Result: Failed|BUILD FAILED)").is_match(l) => Some("error"),
        None => succeeded(l).then_some("ok"),
    }
}

/// Color de una línea del log de Unreal. El rojo y el amarillo dependen solo del nivel que escribe Unreal:
/// un arranque normal está lleno de "Failed to load" que no son errores.
pub fn log_tone(l: &str) -> Option<&'static str> {
    match re!(r"^(?:\[[^\]]*\]\[[^\]]*\])?\w+: (Error|Warning|Fatal): ").captures(l).map(|c| c[1].to_string()).as_deref() {
        Some("Warning") => Some("warning"),
        Some(_) => Some("error"),
        None => succeeded(l).then_some("ok"),
    }
}

fn quoted(m: &str) -> Vec<String> {
    re!(r#"['"«‘“]([^'"»’”]+)['"»’”]"#).captures_iter(m).map(|c| c[1].to_string()).collect()
}

fn type_header(ixs: &[Arc<Index>; 2], name: &str) -> Option<(String, String)> {
    for ix in ixs {
        let s = ix.named(name).iter().filter(|s| matches!(s.kind, K_CLASS | K_STRUCT | K_ENUM) && s.flags & F_HEADER != 0).max_by_key(|s| (s.flags & F_REFLECTED != 0, s.end - s.line));
        if let Some(s) = s {
            return Some(module_of(ix.path(s.file)));
        }
    }
    None
}

/// Explicación breve y arreglo sugerido.
pub fn explain(d: &Diag, ixs: &[Arc<Index>; 2]) -> (String, Value) {
    let q = quoted(&d.message);
    let first = q.first().map(|s| s.split(['<', '(', ' ']).next().unwrap_or("").rsplit("::").next().unwrap_or("").to_string()).unwrap_or_default();
    let inc = |n: &str| -> Option<(String, Value)> {
        let (m, i) = type_header(ixs, n)?;
        Some((format!("{n} existe en el módulo {m}, pero este archivo no incluye su header."), json!({"title": format!("Agregar #include \"{i}\""), "include": i, "path": d.path, "module": m})))
    };
    let none = |s: &str| (s.to_string(), Value::Null);
    match d.code.as_str() {
        "C1083" => {
            let want = q.iter().find(|x| x.contains('.')).cloned().unwrap_or_default().replace('\\', "/");
            if want.ends_with(".generated.h") {
                return none("El header generado no existe todavía. Revisa que el nombre coincida con el del archivo y compila el proyecto completo.");
            }
            let base = want.rsplit('/').next().unwrap_or("").to_string();
            for ix in ixs {
                let suffix = format!("/{}", want.to_lowercase());
                let hits = ix.files_named(&base);
                let f = hits.iter().find(|f| ix.path(**f).to_lowercase().ends_with(&suffix)).or(hits.first());
                if let Some(f) = f {
                    let (m, i) = module_of(ix.path(*f));
                    if i.eq_ignore_ascii_case(&want) {
                        return (format!("Ese header es del módulo {m}, que no está en las dependencias."), json!({"title": format!("Agregar \"{m}\" al Build.cs"), "module": m, "path": d.path}));
                    }
                    return (format!("La ruta correcta es \"{i}\" (módulo {m})."), json!({"title": format!("Cambiar a \"{i}\""), "replaceInclude": i, "path": d.path, "line": d.line, "module": m}));
                }
            }
            none("No hay ningún archivo con ese nombre en el proyecto ni en el motor.")
        }
        "C2065" | "C3861" | "C2027" | "C2061" | "C2653" | "C2504" | "C3646" | "C2614" => {
            for w in std::iter::once(&first).chain(q.iter()) {
                let w = w.trim();
                if let Some(r) = inc(w) {
                    return r;
                }
            }
            match d.code.as_str() {
                "C2027" => none("Solo hay una declaración adelantada de ese tipo: falta incluir su header."),
                "C2065" | "C3861" => none("Ese nombre no existe aquí. Revisa la ortografía o si falta un include."),
                _ => none("El compilador no conoce ese tipo en este punto."),
            }
        }
        "C2039" => none("Esa clase no tiene ese miembro. Escribe -> para ver los disponibles o revisa si cambió en esta versión del motor."),
        "C2143" | "C2059" | "C1075" | "C2146" | "C4430" => none("Error de sintaxis: suele faltar un ; o una } en esta línea o la anterior, o un tipo sin incluir."),
        "C2511" | "C2509" => none("La firma del .cpp no coincide con la del .h. Compara const, parámetros y tipo de retorno."),
        "C2440" | "C2664" | "C2446" => none("Los tipos no son compatibles. Si son clases de Unreal, usa Cast<T>() o incluye el header de la clase derivada."),
        "C2248" => none("Ese miembro es private o protected en su clase."),
        "C2259" => none("Falta implementar una función virtual pura de la clase base."),
        "C2660" | "C2661" => none("El número de argumentos no coincide con ninguna versión de la función."),
        "C2672" => none("Ninguna sobrecarga acepta esos tipos."),
        "C4458" | "C4457" | "C4456" => none("Una variable local oculta a otra con el mismo nombre. Unreal lo trata como error: renómbrala."),
        "C4996" => none("Función obsoleta: funciona hoy, pero Epic la eliminará. El mensaje indica el reemplazo."),
        "C3668" => none("Pusiste override, pero la base no tiene una función virtual con esa firma exacta."),
        "LNK2019" | "LNK2001" => {
            let sym = re!(r"([A-Za-z_][A-Za-z0-9_]*)::(~?[A-Za-z_][A-Za-z0-9_]*)\(").captures(&d.message);
            let imp = re!(r"(?:class|struct)\s+([A-Z][A-Za-z0-9_]*)").captures(&d.message);
            let cls = sym.as_ref().map(|c| c[1].to_string()).or(imp.map(|c| c[1].to_string()));
            if let Some(c) = cls {
                if !ixs[0].named(&c).iter().any(|s| matches!(s.kind, K_CLASS | K_STRUCT)) {
                    if let Some((m, _)) = type_header(ixs, &c) {
                        return (format!("{c} vive en el módulo {m}. Si ya está en Build.cs, esa función no está exportada."), json!({"title": format!("Agregar \"{m}\" al Build.cs"), "module": m, "path": d.path}));
                    }
                }
                if let Some(s) = &sym {
                    return none(&format!("Declaraste {}::{} pero falta su implementación en el .cpp (o la clase no exporta con XXX_API).", &s[1], &s[2]));
                }
            }
            none("Hay una función declarada sin implementar, o falta un módulo en Build.cs.")
        }
        "LNK1120" => none("Resumen del enlazador: corrige los símbolos sin resolver de arriba."),
        "LNK1104" => none("No se puede escribir la DLL: normalmente el editor de Unreal está abierto y la bloquea."),
        "LIVE" => none("El editor está abierto con Live Coding. Pulsa Ctrl+Alt+F11 en el editor para aplicar los cambios, o ciérralo y compila aquí."),
        _ => {
            let m = d.message.to_lowercase();
            if m.contains("unable to find") && m.contains("with name") {
                if let Some(r) = q.iter().find_map(|w| inc(w)) {
                    return r;
                }
                return none("UnrealHeaderTool no encuentra ese tipo: revisa el nombre, el prefijo o el include.");
            }
            if m.contains("could not find definition for module") {
                return none("Un Build.cs o el .uproject pide un módulo que no existe. Revisa el nombre.");
            }
            none("")
        }
    }
}

pub fn diag_json(d: &Diag, ixs: &[Arc<Index>; 2]) -> Value {
    let (hint, fix) = explain(d, ixs);
    json!({"severity": d.severity, "path": d.path, "line": d.line, "col": d.col, "code": d.code, "message": d.message, "hint": hint, "fix": fix, "source": "Compilador"})
}

#[cfg(windows)]
pub fn hide(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000)
}
#[cfg(not(windows))]
pub fn hide(c: &mut Command) -> &mut Command {
    c
}

/// La consola de Windows en español usa CP850; MSVC suele emitir ANSI.
fn decode_line(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => {
            #[cfg(windows)]
            {
                extern "system" {
                    fn MultiByteToWideChar(cp: u32, f: u32, s: *const u8, n: i32, w: *mut u16, wn: i32) -> i32;
                }
                let mut w = vec![0u16; b.len() + 1];
                // SAFETY: punteros y longitudes válidos; el destino cabe porque una página OEM da como mucho una unidad por byte.
                let n = unsafe { MultiByteToWideChar(1, 0, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), w.len() as i32) };
                if n > 0 {
                    return String::from_utf16_lossy(&w[..n as usize]);
                }
            }
            crate::text::decode(b.to_vec()).text
        }
    }
}

pub struct Job {
    pub child: Child,
    pub cancelled: bool,
}

pub fn command(p: &Project, target: &str, config: &str, single: Option<&str>) -> Command {
    let root = Path::new(&p.engine);
    let mut c = if cfg!(windows) {
        Command::new(root.join("Engine/Build/BatchFiles/Build.bat").to_string_lossy().replace('/', "\\"))
    } else {
        Command::new(root.join("Engine/Build/BatchFiles/Build.sh"))
    };
    c.arg(target).arg(if cfg!(windows) { "Win64" } else { "Linux" }).arg(config);
    let native = |s: &str| if cfg!(windows) { s.replace('/', "\\") } else { s.to_string() };
    c.arg(format!("-Project={}", native(&p.uproject)));
    c.arg("-WaitMutex");
    if let Some(s) = single {
        c.arg(format!("-SingleFile={}", native(s)));
    }
    c.current_dir(&p.dir);
    hide(&mut c);
    c
}

/// Argumentos para revisar `source` con el PCH de su módulo, como en la compilación completa.
/// Salen de los .rsp que UnrealBuildTool deja en Intermediate. None si el módulo no usa PCH o aún no se compiló completo.
pub fn pch_args(source: &str) -> Option<String> {
    fn find(d: &Path, module: &str, rsp: &str, depth: u32, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.is_dir() || e.file_name() == "Inc" {
                continue;
            }
            if e.file_name().to_string_lossy().eq_ignore_ascii_case(module) {
                if let Ok(t) = p.join("SingleFile").join(rsp).metadata().and_then(|m| m.modified()) {
                    out.push((t, p));
                    continue;
                }
            }
            if depth > 0 {
                find(&p, module, rsp, depth - 1, out);
            }
        }
    }
    let src = Path::new(source);
    let name = src.file_name()?.to_string_lossy();
    let single = format!("{name}.rsp");
    let root = src.ancestors().skip(1).map(|a| a.join("Intermediate/Build")).find(|p| p.is_dir())?;
    // Puede haber una carpeta por objetivo y configuración: vale la que acaba de usar la revisión.
    let mut dirs = vec![];
    find(&root, &module_of(source).0, &single, 5, &mut dirs);
    let dir = dirs.into_iter().max()?.1;
    let mut rsps: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rsp")).collect();
    rsps.sort_by_key(|p| !p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&*name)));
    let (header, pch) = rsps.iter().find_map(|p| {
        let t = std::fs::read_to_string(p).ok()?;
        let get = |r: &Regex| r.captures(&t).map(|c| c[1].to_string());
        Some((get(re!(r#"(?m)^\s*/Yu"([^"]+)""#))?, get(re!(r#"(?m)^\s*/Fp"([^"]+)""#))?))
    })?;
    if !Path::new(&pch).is_file() {
        return None;
    }
    let base = std::fs::read_to_string(dir.join("SingleFile").join(single)).ok()?;
    // Sin archivos de salida: solo interesa saber si compila.
    let base = base.lines().filter(|l| !["/Fo", "/sourceDependencies", "/experimental:log"].iter().any(|x| l.trim_start().starts_with(x)));
    // El PCH tiene que ser el primer /FI.
    let first = [format!("/FI\"{header}\""), format!("/Yu\"{header}\""), format!("/Fp\"{pch}\""), "/Zs".into()];
    Some(first.iter().map(|s| s.as_str()).chain(base).collect::<Vec<_>>().join("\n"))
}

/// Segunda revisión de un .cpp, con el PCH. `lines` es la salida de UnrealBuildTool, que dice qué compilador usa.
fn pch_command(source: &str, engine_source: &Path, lines: &[String]) -> Option<Command> {
    let tools = lines.iter().find_map(|l| re!(r"Using Visual Studio .*?toolchain \((.+?)\) and ").captures(l).map(|c| c[1].to_string()))?;
    let cl = Path::new(&tools).join("bin/Hostx64/x64/cl.exe");
    let args = pch_args(source).filter(|_| cl.is_file())?;
    let rsp = std::env::temp_dir().join(format!("forja-revision-{}.rsp", std::process::id()));
    std::fs::write(&rsp, args).ok()?;
    let mut c = Command::new(cl);
    // Las rutas de include del .rsp son relativas a Engine/Source.
    c.arg(format!("@{}", rsp.to_string_lossy())).current_dir(engine_source).env("VSLANG", "1033");
    hide(&mut c);
    Some(c)
}

fn start(c: &mut Command) -> std::io::Result<(Child, [Box<dyn std::io::Read + Send>; 2])> {
    c.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut child = c.spawn()?;
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    Ok((child, [Box::new(out), Box::new(err)]))
}

/// Lee ambas salidas hasta que se cierran.
fn pump(pipes: [Box<dyn std::io::Read + Send>; 2], line: &(dyn Fn(String) + Sync)) {
    std::thread::scope(|s| {
        for p in pipes {
            s.spawn(move || {
                let mut r = BufReader::new(p);
                let mut buf = vec![];
                while r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                    line(decode_line(&buf).trim_end().to_string());
                    buf.clear();
                }
            });
        }
    });
}

fn has_errors(lines: &[String]) -> bool {
    lines.iter().filter_map(|l| parse_line(l)).any(|d| d.severity == "error")
}

/// Ejecuta y emite eventos build/line, build/diag y build/end.
///
/// Con -SingleFile, UnrealBuildTool no usa el PCH y da errores por includes que la compilación completa no necesita.
/// Por eso, si revisar un archivo (`kind` "check") falla, se repite con el PCH y vale ese resultado.
pub fn run(mut c: Command, kind: &str, path: &str, engine: &str, slot: Arc<Mutex<Option<Job>>>, ixs: Arc<dyn Fn() -> [Arc<Index>; 2] + Send + Sync>, emit: Arc<dyn Fn(&str, Value) + Send + Sync>) -> Result<(), String> {
    let mut g = slot.lock().unwrap();
    if g.is_some() {
        return Err("Ya hay una compilación en curso".into());
    }
    let (child, pipes) = start(&mut c).map_err(|e| format!("No se pudo iniciar UnrealBuildTool: {e}"))?;
    *g = Some(Job { child, cancelled: false });
    drop(g);
    let (kind, path, engine_source) = (kind.to_string(), path.to_string(), Path::new(engine).join("Engine/Source"));
    emit("build/start", json!({"kind": kind, "path": path}));
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let seen = Mutex::new(HashSet::<String>::new());
        let counts = Mutex::new((0u32, 0u32));
        let show = |l: String| {
            if let Some(c) = re!(r"^\s*\[(\d+)/(\d+)\]").captures(&l) {
                emit("build/progress", json!({"done": c[1].parse::<u32>().unwrap_or(0), "total": c[2].parse::<u32>().unwrap_or(0)}));
            }
            emit("build/line", json!({"text": l, "sev": build_tone(&l)}));
            let Some(d) = parse_line(&l) else { return };
            if seen.lock().unwrap().insert(format!("{}|{}|{}|{}", d.path, d.line, d.code, d.message)) {
                let mut c = counts.lock().unwrap();
                if d.severity == "error" {
                    c.0 += 1
                } else {
                    c.1 += 1
                }
                drop(c);
                let mut v = diag_json(&d, &ixs());
                v["kind"] = json!(kind);
                emit("build/diag", v);
            }
        };
        let mut with_pch = None;
        if kind == "check" {
            // La salida espera hasta saber cuál de las dos revisiones vale.
            let collect = |pipes| {
                let v = Mutex::new(vec![]);
                pump(pipes, &|l| v.lock().unwrap().push(l));
                v.into_inner().unwrap()
            };
            let mut lines = collect(pipes);
            if has_errors(&lines) {
                let second = pch_command(&path, &engine_source, &lines).and_then(|mut c| {
                    let mut g = slot.lock().unwrap();
                    let j = g.as_mut().filter(|j| !j.cancelled)?;
                    let _ = j.child.wait();
                    let (child, pipes) = start(&mut c).ok()?;
                    j.child = child;
                    Some(pipes)
                });
                if let Some(pipes) = second {
                    let again = collect(pipes);
                    let ok = slot.lock().unwrap().as_mut().is_some_and(|j| j.child.wait().is_ok_and(|s| s.success()));
                    // Si lo que falla es el propio PCH (por ejemplo, es de otra versión del compilador), vale la primera revisión.
                    let broken = again.iter().filter_map(|l| parse_line(l)).any(|d| ["C1853", "C1852", "C2857", "C2858", "C2859", "C3859", "C1076"].contains(&d.code.as_str()) || d.message.contains(".pch'"));
                    with_pch = Some(!broken && (ok || has_errors(&again))).filter(|x| *x).map(|_| ok);
                    if with_pch.is_some() {
                        lines = again;
                        lines.insert(0, "Revisado con el PCH del módulo, igual que en la compilación completa.".into());
                    }
                }
            }
            lines.into_iter().for_each(show);
        } else {
            pump(pipes, &show);
        }
        let job = slot.lock().unwrap().take();
        let (ok, cancelled) = match job {
            Some(mut j) => (j.child.wait().map(|s| s.success()).unwrap_or(false), j.cancelled),
            None => (false, true),
        };
        let c = *counts.lock().unwrap();
        emit("build/end", json!({"kind": kind, "path": path, "ok": with_pch.unwrap_or(ok), "cancelled": cancelled, "errors": c.0, "warnings": c.1, "ms": t0.elapsed().as_millis() as u64}));
    });
    Ok(())
}

pub fn cancel(slot: &Mutex<Option<Job>>) {
    if let Some(j) = slot.lock().unwrap().as_mut() {
        j.cancelled = true;
        #[cfg(windows)]
        {
            // Solo el árbol de procesos que lanzó Forja
            let mut c = Command::new("taskkill");
            c.args(["/T", "/F", "/PID", &j.child.id().to_string()]);
            let _ = hide(&mut c).output();
        }
        let _ = j.child.kill();
    }
}
