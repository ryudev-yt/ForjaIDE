//! API única que usa la interfaz: `call(método, parámetros) -> JSON`.
use crate::build;
use crate::index::*;
use crate::lint;
use crate::parser::*;
use crate::project::{self, module_of, Project, Settings};
use crate::resolve::{split_type, Ctx, Found, Hit};
use crate::specs;
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct Service {
    emit: Emit,
    settings: Mutex<Settings>,
    proj: RwLock<Option<Project>>,
    pfiles: Mutex<BTreeMap<String, FileSyms>>,
    pix: RwLock<Arc<Index>>,
    eix: RwLock<Arc<Index>>,
    engine_ready: std::sync::atomic::AtomicBool,
    job: Arc<Mutex<Option<build::Job>>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    gen: AtomicU64,
    session: AtomicU64,
    cache: Mutex<HashMap<String, Arc<String>>>,
}

fn s<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or("")
}
fn n(p: &Value, k: &str) -> u32 {
    p[k].as_u64().unwrap_or(0) as u32
}

const KIND: [&str; 12] = ["class", "struct", "enum", "enumerator", "function", "method", "field", "variable", "macro", "typedef", "namespace", "delegate"];

impl Service {
    pub fn new(emit: Emit) -> Arc<Self> {
        Arc::new(Service {
            emit,
            settings: Mutex::new(Settings::load()),
            proj: Default::default(),
            pfiles: Default::default(),
            pix: RwLock::new(Arc::new(Index::empty())),
            eix: RwLock::new(Arc::new(Index::empty())),
            engine_ready: Default::default(),
            job: Default::default(),
            watcher: Default::default(),
            gen: Default::default(),
            session: Default::default(),
            cache: Default::default(),
        })
    }

    fn ixs(&self) -> [Arc<Index>; 2] {
        [self.pix.read().unwrap().clone(), self.eix.read().unwrap().clone()]
    }
    /// Índices vigentes en cada llamada: el del motor puede terminar de leerse a mitad de una compilación.
    fn live_ixs(self: &Arc<Self>) -> Arc<dyn Fn() -> [Arc<Index>; 2] + Send + Sync> {
        let me = self.clone();
        Arc::new(move || me.ixs())
    }
    fn project(&self) -> Result<Project, String> {
        self.proj.read().unwrap().clone().ok_or("No hay ningún proyecto abierto".into())
    }
    fn file(&self, p: &str) -> Arc<String> {
        if let Some(t) = self.cache.lock().unwrap().get(p) {
            return t.clone();
        }
        let t = Arc::new(crate::text::read(Path::new(p)).map(|t| t.text).unwrap_or_default());
        let mut c = self.cache.lock().unwrap();
        if c.len() > 96 {
            c.clear();
        }
        c.insert(p.into(), t.clone());
        t
    }

    pub fn call(self: &Arc<Self>, m: &str, p: Value) -> Result<Value, String> {
        match m {
            "init" => {
                let st = self.settings.lock().unwrap().clone();
                Ok(json!({"settings": st, "version": env!("CARGO_PKG_VERSION")}))
            }
            "projects" => {
                let st = self.settings.lock().unwrap().clone();
                Ok(json!({"projects": project::discover(&st), "engines": project::engines().iter().map(|e| json!({"id": e.0, "path": norm(&e.1)})).collect::<Vec<_>>()}))
            }
            "settings" => {
                let mut st = self.settings.lock().unwrap();
                if let Some(c) = p["config"].as_str() {
                    st.config = c.into()
                }
                if let Some(c) = p["checkOnSave"].as_bool() {
                    st.check_on_save = Some(c)
                }
                if let Some(c) = p["fontSize"].as_u64() {
                    st.font_size = Some(c.clamp(9, 40) as u32)
                }
                if p["keys"].is_object() {
                    st.keys = serde_json::from_value(p["keys"].clone()).map_err(|e| format!("Atajos no válidos: {e}"))?
                }
                st.save();
                Ok(Value::Null)
            }
            "open" => self.open(s(&p, "path")),
            "setEngine" => {
                let e = PathBuf::from(s(&p, "path"));
                let root = e.ancestors().find(|a| project::is_engine(a)).ok_or("Esa carpeta no parece un motor de Unreal: debe contener la carpeta Engine")?.to_path_buf();
                let pr = self.project()?;
                {
                    let mut st = self.settings.lock().unwrap();
                    let k = if pr.association.is_empty() { pr.uproject.clone() } else { pr.association.clone() };
                    st.engines.insert(k, norm(&root));
                    st.save();
                }
                self.open(&pr.uproject)
            }
            "reindex" => {
                let pr = self.project()?;
                let g = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
                let me = self.clone();
                std::thread::spawn(move || me.index_engine(&pr, g, true));
                Ok(Value::Null)
            }
            "tree" => self.tree(),
            "read" => {
                let path = s(&p, "path");
                let t = crate::text::read(Path::new(path)).map_err(|e| format!("No se pudo leer {path}: {e}"))?;
                let pr = self.proj.read().unwrap();
                let ro = match pr.as_ref() {
                    Some(pr) => !starts_ci(path, &pr.dir),
                    None => true,
                };
                let (module, inc) = module_of(path);
                Ok(json!({"text": t.text, "enc": t.enc, "readonly": ro, "module": module, "include": inc}))
            }
            "write" => self.write(s(&p, "path"), s(&p, "text"), s(&p, "enc")),
            "definition" => self.definition(&p),
            "hover" => self.hover(&p),
            "complete" => self.complete(&p),
            "signature" => self.signature_help(&p),
            "describe" => Ok(self.describe(s(&p, "path"), n(&p, "line"))),
            "outline" => {
                let f = parse(s(&p, "text"), is_header(s(&p, "path")));
                Ok(Value::Array(
                    f.syms
                        .iter()
                        .map(|x| json!({"name": f.str(x.name), "cont": f.str(x.cont), "ty": f.str(x.ty), "kind": KIND[x.kind as usize], "line": x.line, "end": x.end, "col": x.col, "ue": x.flags & F_REFLECTED != 0}))
                        .collect(),
                ))
            }
            "lint" => {
                let [a, b] = self.ixs();
                let path = s(&p, "path");
                let c = Ctx::new(&a, &b, path, s(&p, "text"));
                let comp = path.ends_with(".h").then(|| counterpart(path)).flatten().map(|x| self.file(&x));
                // Sin el índice del motor no se conocen las bases: no avisar de más
                Ok(Value::Array(lint::lint(&c, comp.as_ref().map(|x| x.as_str()))))
            }
            "search" => self.search(s(&p, "q"), s(&p, "mode")),
            "grep" => self.grep(&p),
            "references" => {
                let w = s(&p, "name");
                self.grep(&json!({"q": w, "word": true, "case": true, "engine": p["engine"]}))
            }
            "derived" => {
                let ixs = self.ixs();
                let name = s(&p, "name");
                let mut v = vec![];
                for ix in &ixs {
                    for x in ix.syms().iter().filter(|x| matches!(x.kind, K_CLASS | K_STRUCT)) {
                        if ix.str(x.ty).split('|').any(|b| split_type(b).0 == name) {
                            v.push(sym_json(&Hit { ix, s: *x }));
                        }
                    }
                }
                v.truncate(500);
                Ok(json!(v))
            }
            "counterpart" => {
                let path = s(&p, "path");
                Ok(json!(counterpart(path).or_else(|| {
                    // por nombre, si no sigue la estructura Public/Private
                    let b = path.rsplit('/').next()?;
                    let (st, e) = b.rsplit_once('.')?;
                    let o = format!("{st}.{}", if e == "h" { "cpp" } else { "h" });
                    self.ixs().iter().find_map(|ix| ix.files_named(&o).first().map(|f| ix.path(*f).to_string()))
                })))
            }
            "fix" => self.fix(&p),
            "implement" => self.implement(&p),
            "newClass" => self.new_class(&p),
            "classTemplates" => Ok(specs::templates()),
            "build" => {
                let pr = self.ready()?;
                let c = build::command(&pr, s(&p, "target"), s(&p, "config"), None);
                build::run(c, "build", "", &pr.engine, self.job.clone(), self.live_ixs(), self.emit.clone())?;
                Ok(Value::Null)
            }
            "check" => {
                let pr = self.ready()?;
                let path = s(&p, "path");
                let c = build::command(&pr, s(&p, "target"), s(&p, "config"), Some(path));
                build::run(c, "check", path, &pr.engine, self.job.clone(), self.live_ixs(), self.emit.clone())?;
                Ok(Value::Null)
            }
            "cancel" => {
                build::cancel(&self.job);
                Ok(Value::Null)
            }
            "launch" => {
                let pr = self.ready()?;
                let e = Path::new(&pr.engine).join("Engine/Binaries/Win64");
                let exe = [e.join("UnrealEditor.exe"), e.join("UE4Editor.exe")].into_iter().find(|p| p.is_file()).ok_or("No encuentro UnrealEditor.exe en el motor")?;
                std::process::Command::new(exe).arg(pr.uproject.replace('/', "\\")).spawn().map_err(|e| e.to_string())?;
                Ok(Value::Null)
            }
            "reveal" => {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let path = s(&p, "path").replace('/', "\\");
                    if path.contains('"') || !Path::new(&path).exists() {
                        return Err("Ruta no válida".into());
                    }
                    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
                }
                Ok(Value::Null)
            }
            "stats" => {
                let [a, b] = self.ixs();
                Ok(json!({"project": {"files": a.nfiles(), "symbols": a.syms().len()}, "engine": {"files": b.nfiles(), "symbols": b.syms().len()}, "ready": self.engine_ready.load(Ordering::SeqCst)}))
            }
            _ => Err(format!("Método desconocido: {m}")),
        }
    }

    fn ready(&self) -> Result<Project, String> {
        let p = self.project()?;
        if p.engine.is_empty() {
            return Err("No sé dónde está el motor de este proyecto. Elígelo desde la barra inferior.".into());
        }
        Ok(p)
    }

    // ---------- abrir e indexar ----------
    fn open(self: &Arc<Self>, path: &str) -> Result<Value, String> {
        let st = self.settings.lock().unwrap().clone();
        let pr = project::open(Path::new(path), &st)?;
        {
            let mut st = self.settings.lock().unwrap();
            st.recent.retain(|r| r != &pr.uproject);
            st.recent.insert(0, pr.uproject.clone());
            st.recent.truncate(20);
            st.save();
        }
        let g = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
        *self.proj.write().unwrap() = Some(pr.clone());
        self.cache.lock().unwrap().clear();
        self.engine_ready.store(false, Ordering::SeqCst);

        // El proyecto se indexa antes de responder: son milisegundos y así todo funciona desde el primer clic.
        self.index_project(&pr);
        // Caché del motor: abrirla también es inmediato.
        let cached = self.engine_cache(&pr).and_then(|p| Index::load(&p));
        let has = cached.is_some();
        *self.eix.write().unwrap() = Arc::new(cached.unwrap_or_else(Index::empty));
        self.engine_ready.store(has, Ordering::SeqCst);
        self.watch(&pr);
        let me = self.clone();
        let p2 = pr.clone();
        std::thread::spawn(move || me.index_engine(&p2, g, false));
        let me = self.clone();
        let p2 = pr.clone();
        let ses = self.session.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || me.tail_log(p2, ses));
        Ok(json!({"project": pr, "engineReady": has}))
    }

    fn index_project(&self, pr: &Project) {
        let mut files = vec![];
        for d in ["Source", "Plugins"] {
            files.extend(walk(&Path::new(&pr.dir).join(d), false));
        }
        let m: BTreeMap<String, FileSyms> = parse_all(&files, |_, _| {}).into_iter().collect();
        *self.pfiles.lock().unwrap() = m;
        self.rebuild();
    }
    fn rebuild(&self) {
        let v: Vec<(String, FileSyms)> = self.pfiles.lock().unwrap().iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        *self.pix.write().unwrap() = Arc::new(Index::build(v, 0));
    }

    fn engine_cache(&self, pr: &Project) -> Option<PathBuf> {
        if pr.engine.is_empty() {
            return None;
        }
        use std::hash::{Hash, Hasher};
        let mut h = rustc_hash::FxHasher::default();
        pr.engine.to_lowercase().hash(&mut h);
        let d = project::data_dir().join("index");
        let _ = std::fs::create_dir_all(&d);
        let pre = format!("{:016x}-", h.finish());
        // Windows no deja reemplazar un archivo mapeado: cada índice lleva número y se usa el más nuevo.
        let mut v: Vec<PathBuf> = std::fs::read_dir(&d).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&pre)) && p.extension().is_some_and(|e| e == "idx")).collect();
        v.sort();
        let last = v.pop();
        for old in v {
            let _ = std::fs::remove_file(old); // versiones anteriores generadas por Forja
        }
        Some(last.unwrap_or_else(|| d.join(format!("{pre}{:013}.idx", 0))))
    }

    fn index_engine(&self, pr: &Project, g: u64, force: bool) {
        let Some(cache) = self.engine_cache(pr) else { return };
        let t0 = Instant::now();
        let ready = self.engine_ready.load(Ordering::SeqCst);
        if ready && !force {
            std::thread::sleep(Duration::from_millis(1500)); // dejar arrancar la interfaz
        }
        if !ready || force {
            (self.emit)("index/progress", json!({"done": 0, "total": 0}));
        }
        let e = Path::new(&pr.engine).join("Engine");
        let mut files = walk(&e.join("Source"), true);
        files.extend(walk(&e.join("Plugins"), true));
        let sig = signature(&files);
        if ready && !force && self.eix.read().unwrap().sig == sig {
            (self.emit)("index/ready", json!({"cached": true, "files": files.len(), "symbols": self.eix.read().unwrap().syms().len()}));
            return;
        }
        let emit = self.emit.clone();
        let parsed = parse_all(&files, |d, n| emit("index/progress", json!({"done": d, "total": n})));
        let ix = Index::build(parsed, sig);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let name = cache.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let _ = ix.save(&cache.with_file_name(format!("{}-{stamp:013}.idx", name.split('-').next().unwrap_or("e"))));
        if self.gen.load(Ordering::SeqCst) != g {
            return; // se abrió otro proyecto entretanto
        }
        let c = ix.syms().len();
        *self.eix.write().unwrap() = Arc::new(ix);
        self.engine_ready.store(true, Ordering::SeqCst);
        (self.emit)("index/ready", json!({"cached": false, "files": files.len(), "symbols": c, "ms": t0.elapsed().as_millis() as u64}));
    }

    fn watch(self: &Arc<Self>, pr: &Project) {
        use notify::{RecursiveMode, Watcher};
        let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
        let Ok(mut w) = notify::recommended_watcher(tx) else { return };
        for d in ["Source", "Plugins"] {
            let p = Path::new(&pr.dir).join(d);
            if p.is_dir() {
                let _ = w.watch(&p, RecursiveMode::Recursive);
            }
        }
        *self.watcher.lock().unwrap() = Some(w); // al reemplazarlo, el hilo anterior termina
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut set = HashSet::new();
                let mut add = |e: notify::Result<notify::Event>| {
                    if let Ok(e) = e {
                        if !matches!(e.kind, notify::EventKind::Access(_)) {
                            set.extend(e.paths.iter().map(|p| norm(p)));
                        }
                    }
                };
                add(first);
                while let Ok(e) = rx.recv_timeout(Duration::from_millis(250)) {
                    add(e)
                }
                let Some(me) = me.upgrade() else { return };
                let set: Vec<String> = set.into_iter().filter(|p| !p.contains("/Intermediate/") && !p.contains("/Binaries/")).collect();
                if !set.is_empty() {
                    me.files_changed(&set);
                }
            }
        });
    }

    fn files_changed(&self, set: &[String]) {
        let mut structure = false;
        let mut dirty = false;
        for p in set {
            self.cache.lock().unwrap().remove(p);
            let ex = Path::new(p).is_file();
            if is_code(p) {
                let mut m = self.pfiles.lock().unwrap();
                structure |= m.contains_key(p) != ex;
                dirty = true;
                if ex {
                    m.insert(p.clone(), parse_file(p));
                } else {
                    m.remove(p);
                }
            } else {
                structure = true;
                if !Path::new(p).exists() {
                    // carpeta borrada o renombrada
                    let pre = format!("{p}/");
                    let mut m = self.pfiles.lock().unwrap();
                    let b = m.len();
                    m.retain(|k, _| !k.starts_with(&pre));
                    dirty |= m.len() != b;
                }
            }
        }
        if dirty {
            self.rebuild();
        }
        (self.emit)("fs/changed", json!({"paths": set, "structure": structure}));
    }

    fn tail_log(&self, pr: Project, g: u64) {
        use std::io::{Read, Seek, SeekFrom};
        let p = Path::new(&pr.dir).join("Saved/Logs").join(format!("{}.log", pr.name));
        let mut pos: Option<u64> = None;
        let mut rest: Vec<u8> = vec![];
        while self.session.load(Ordering::SeqCst) == g {
            if let Ok(mut f) = std::fs::File::open(&p) {
                let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                let start = match pos {
                    None => len.saturating_sub(64 * 1024),
                    Some(x) if len < x => {
                        (self.emit)("log/reset", Value::Null);
                        rest.clear();
                        0
                    }
                    Some(x) => x,
                };
                if len > start && f.seek(SeekFrom::Start(start)).is_ok() {
                    let mut b = vec![];
                    let _ = f.take(4 << 20).read_to_end(&mut b);
                    pos = Some(start + b.len() as u64);
                    rest.extend_from_slice(&b);
                    if let Some(k) = rest.iter().rposition(|c| *c == b'\n') {
                        let t = String::from_utf8_lossy(&rest[..k]).into_owned();
                        rest.drain(..=k);
                        let lines: Vec<&str> = t.lines().collect();
                        let from = lines.len().saturating_sub(3000);
                        (self.emit)("log/lines", json!(lines[from..].iter().map(|l| l.trim_end().trim_start_matches('\u{feff}')).map(|l| json!({"text": l, "sev": build::log_tone(l)})).collect::<Vec<_>>()));
                    }
                } else {
                    pos = Some(len.max(pos.unwrap_or(0).min(len)));
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    // ---------- archivos ----------
    fn tree(&self) -> Result<Value, String> {
        let pr = self.project()?;
        fn go(d: &Path, out: &mut Vec<String>, depth: u8) {
            let Ok(rd) = std::fs::read_dir(d) else { return };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with('.') || matches!(n.as_str(), "Intermediate" | "Binaries" | "Content" | "Saved" | "DerivedDataCache" | "Resources" | "ThirdParty") {
                    continue;
                }
                let p = e.path();
                if p.is_dir() {
                    if depth < 14 {
                        go(&p, out, depth + 1)
                    }
                } else if is_code(&n) || n.ends_with(".cs") || n.ends_with(".ini") || n.ends_with(".uplugin") || n.ends_with(".usf") || n.ends_with(".ush") {
                    out.push(norm(&p));
                }
            }
        }
        let mut v = vec![];
        for d in ["Source", "Plugins", "Config"] {
            go(&Path::new(&pr.dir).join(d), &mut v, 0);
        }
        v.push(pr.uproject.clone());
        Ok(json!(v))
    }

    fn write(&self, path: &str, text: &str, enc: &str) -> Result<Value, String> {
        let pr = self.project()?;
        if !starts_ci(path, &pr.dir) || path.contains("/../") {
            return Err("Forja solo guarda archivos de tu proyecto; el motor se abre en modo lectura.".into());
        }
        std::fs::write(path, crate::text::encode(text, enc)).map_err(|e| format!("No se pudo guardar: {e}"))?;
        self.cache.lock().unwrap().remove(path);
        if is_code(path) {
            self.pfiles.lock().unwrap().insert(path.into(), parse(text, is_header(path)));
            self.rebuild();
        }
        Ok(Value::Null)
    }

    // ---------- navegación ----------
    fn definition(&self, p: &Value) -> Result<Value, String> {
        let [a, b] = self.ixs();
        let c = Ctx::new(&a, &b, s(p, "path"), s(p, "text"));
        let (line, col) = (n(p, "line"), n(p, "col"));
        let decl = s(p, "mode") == "declaration";
        Ok(match c.find(line, col) {
            Found::File(f) => json!([{"path": f, "line": 1, "col": 1, "end": 1, "name": ""}]),
            Found::Local { line, col, ty } => json!([{"path": c.path, "line": line, "col": col, "end": line, "name": "", "ty": ty}]),
            Found::None => json!([]),
            Found::Syms(v) => {
                // el índice puede ir un guardado por detrás: excluir el propio sitio del cursor
                let here = |h: &Hit| h.path() == c.path && h.s.line == line;
                let mut r: Vec<Hit> = v.iter().filter(|h| !here(h)).copied().collect();
                if r.is_empty() {
                    r = v.clone();
                }
                let on_body = v.iter().any(|h| here(h) && h.s.flags & F_BODY != 0);
                if decl || on_body {
                    r.sort_by_key(|h| (h.s.flags & F_BODY != 0 && !h.is_type(), h.s.flags & F_HEADER == 0));
                }
                // Un único destino claro cuando lo hay; las demás versiones quedan disponibles en "todas".
                let first = r[0];
                let all = s(p, "mode") == "all";
                let same: Vec<Value> = r
                    .iter()
                    .filter(|h| all || (h.cont() == first.cont() && h.s.flags & F_BODY == first.s.flags & F_BODY && h.s.np == first.s.np && h.s.kind == first.s.kind && !first.is_type()) || std::ptr::eq(*h, &r[0]))
                    .take(if all { 60 } else { 8 })
                    .map(sym_json)
                    .collect();
                json!(same)
            }
        })
    }

    fn describe(&self, path: &str, line: u32) -> Value {
        let t = self.file(path);
        let (sig, doc) = describe_text(&t, line);
        let (m, i) = module_of(path);
        json!({"sig": sig, "doc": doc, "module": m, "include": i})
    }

    fn hover(&self, p: &Value) -> Result<Value, String> {
        let [a, b] = self.ixs();
        let c = Ctx::new(&a, &b, s(p, "path"), s(p, "text"));
        let (line, col) = (n(p, "line"), n(p, "col"));
        if let Some(i) = c.tok_at(line, col) {
            // especificadores dentro de UPROPERTY(...) y similares
            let w = c.toks[i].text(c.src);
            if let Some(m) = macro_ctx(&c, i) {
                if let Some(d) = specs::doc(m, w) {
                    return Ok(json!({"sig": format!("{m}({w})"), "doc": d, "module": "", "include": ""}));
                }
            }
        }
        Ok(match c.find(line, col) {
            Found::Local { ty, line: l, .. } => {
                let w = c.tok_at(line, col).map(|i| c.toks[i].text(c.src)).unwrap_or("");
                json!({"sig": format!("{ty} {w}"), "doc": format!("Variable local, línea {l}"), "module": "", "include": ""})
            }
            Found::File(f) => {
                let (m, i) = module_of(&f);
                json!({"sig": format!("#include \"{i}\""), "doc": f, "module": m, "include": ""})
            }
            Found::Syms(v) => {
                // la documentación vive en la declaración del header
                let best = v.iter().filter(|h| h.name() == v[0].name() && h.cont() == v[0].cont() && h.s.np == v[0].s.np).find(|h| h.s.flags & F_HEADER != 0).unwrap_or(&v[0]);
                let mut d = self.describe(best.path(), best.s.line);
                d["cont"] = json!(best.cont());
                d["kind"] = json!(KIND[best.s.kind as usize]);
                d["path"] = json!(best.path());
                d["line"] = json!(best.s.line);
                d["n"] = json!(v.len());
                d
            }
            Found::None => Value::Null,
        })
    }

    fn signature_help(&self, p: &Value) -> Result<Value, String> {
        let [a, b] = self.ixs();
        let c = Ctx::new(&a, &b, s(p, "path"), s(p, "text"));
        let (line, col) = (n(p, "line"), n(p, "col"));
        let end = c.toks.partition_point(|t| (t.line, t.col) < (line, col));
        let (mut d, mut active, mut k, mut ang) = (0, 0, end, 0);
        while k > 0 && end - k < 600 {
            k -= 1;
            match c.toks[k].t {
                T::P(b')') | T::P(b'}') | T::P(b']') => d += 1,
                T::P(b'(') if d == 0 => {
                    if k == 0 {
                        return Ok(Value::Null);
                    }
                    let mut f = k - 1;
                    if c.toks[f].is(b'>') {
                        while f > 0 && !c.toks[f].is(b'<') {
                            f -= 1
                        }
                        f = f.saturating_sub(1);
                    }
                    if c.toks[f].t != T::Ident {
                        return Ok(Value::Null);
                    }
                    let t = c.toks[f];
                    let Found::Syms(mut v) = c.find(t.line, t.col) else { return Ok(Value::Null) };
                    if v[0].is_type() {
                        let nm = v[0].name().to_string();
                        v = c.member(&nm, &nm);
                    }
                    v.retain(|h| matches!(h.s.kind, K_FUNCTION | K_METHOD | K_MACRO));
                    v.sort_by_key(|h| (h.s.flags & F_HEADER == 0, h.s.np < active as u8 + 1, h.s.np));
                    let mut seen = HashSet::new();
                    let sigs: Vec<Value> = v
                        .iter()
                        .filter(|h| seen.insert((h.s.np, h.cont(), if h.s.flags & F_HEADER != 0 { h.s.line } else { 0 })))
                        .take(12)
                        .map(|h| self.describe(h.path(), h.s.line))
                        .collect();
                    return Ok(json!({"active": active, "sigs": sigs}));
                }
                T::P(b'(') | T::P(b'{') | T::P(b'[') => {
                    d -= 1;
                    if d < 0 {
                        return Ok(Value::Null);
                    }
                }
                T::P(b';') if d == 0 => return Ok(Value::Null),
                T::P(b'>') => ang += 1,
                T::P(b'<') => ang = (ang - 1).max(0),
                T::P(b',') if d == 0 && ang == 0 => active += 1,
                _ => {}
            }
        }
        Ok(Value::Null)
    }

    // ---------- autocompletado ----------
    fn complete(&self, p: &Value) -> Result<Value, String> {
        let [a, b] = self.ixs();
        let src = s(p, "text");
        let c = Ctx::new(&a, &b, s(p, "path"), src);
        let (line, col) = (n(p, "line"), n(p, "col"));
        let ltxt = src.lines().nth((line as usize).saturating_sub(1)).unwrap_or("");
        let upto: String = {
            let mut u = 0;
            ltxt.chars().take_while(|ch| { u += ch.len_utf16() as u32; u < col }).collect()
        };
        let mut items: Vec<Value> = vec![];

        // #include "..."
        let tl = upto.trim_start();
        if tl.starts_with('#') {
            if let Some(q) = tl.find(['"', '<']).filter(|_| tl.contains("include")) {
                let q = tl[q + 1..].to_ascii_lowercase();
                let last = q.rsplit('/').next().unwrap_or("").to_string();
                let mut v: Vec<(i32, String, String)> = vec![];
                for (k, ix) in [&a, &b].iter().enumerate() {
                    for f in 0..ix.nfiles() as u32 {
                        let path = ix.path(f);
                        if !path.ends_with(".h") || path.contains("/Private/") && k == 1 {
                            continue;
                        }
                        let base = path.rsplit('/').next().unwrap_or("");
                        if let Some(sc) = score(last.as_bytes(), base.as_bytes()) {
                            let (m, i) = module_of(path);
                            if i.to_ascii_lowercase().contains(&q) || sc > 1000 && !q.contains('/') {
                                v.push((sc + 300 * (k == 0) as i32, i, m));
                            }
                        }
                    }
                }
                v.sort_by_key(|x| (-x.0, x.1.len()));
                for (k, (_, i, m)) in v.into_iter().take(80).enumerate() {
                    items.push(json!({"label": i, "kind": "file", "detail": m, "insert": i, "sort": format!("{k:05}"), "path": true}));
                }
                return Ok(json!({"items": items, "incomplete": true}));
            }
            for w in ["include", "if", "ifdef", "ifndef", "else", "endif", "define", "pragma once"] {
                items.push(json!({"label": w, "kind": "keyword", "insert": w}));
            }
            return Ok(json!({"items": items}));
        }

        // Token parcial bajo el cursor
        let mut i = c.toks.partition_point(|t| (t.line, t.col) < (line, col));
        let mut prefix = "";
        if i > 0 {
            let t = &c.toks[i - 1];
            let w = t.text(src);
            if t.t == T::Str && t.line == line && t.col + w.chars().count() as u32 > col {
                return Ok(json!({"items": []}));
            }
            if t.t == T::Ident && t.line == line && t.col + w.len() as u32 >= col {
                prefix = &w[..((col - t.col) as usize).min(w.len())];
                i -= 1;
            }
        }
        if in_comment(src, line, &upto) {
            return Ok(json!({"items": []}));
        }

        // Especificadores de UPROPERTY, UFUNCTION, UCLASS...
        if let Some(m) = macro_ctx(&c, i) {
            for (k, (w, ins, d)) in specs::list(m).iter().enumerate() {
                items.push(json!({"label": w, "kind": "spec", "insert": ins, "snippet": true, "doc": d, "sort": format!("{k:04}")}));
            }
            return Ok(json!({"items": items}));
        }

        let cls = c.enclosing_class(line);
        // Miembros: a. a-> A::
        if let Some((t, op)) = c.receiver(i) {
            if let Some(t) = t {
                self.member_items(&c, &t, op == T::Scope, cls.as_deref(), &mut items, 0);
                if op == T::Scope {
                    for ix in [&a, &b] {
                        for m in ix.members(&t).filter(|m| matches!(m.kind, K_ENUMERATOR | K_CLASS | K_STRUCT | K_ENUM | K_FUNCTION | K_VARIABLE | K_TYPEDEF | K_NAMESPACE)) {
                            items.push(item(&Hit { ix, s: *m }, 0, ""));
                            if items.len() > 1500 {
                                break;
                            }
                        }
                    }
                }
                dedupe(&mut items);
            }
            return Ok(json!({"items": items, "member": true}));
        }

        let infn = c.outline.syms.iter().any(|f| matches!(f.kind, K_FUNCTION | K_METHOD) && f.flags & F_BODY != 0 && f.line <= line && line <= f.end);
        // Cuerpo de clase en un header: ofrecer overrides de las bases
        if !infn && prefix.len() >= 2 {
            if let Some(cl) = &cls {
                let q = prefix.to_ascii_lowercase();
                let mut seen: HashSet<String> = c.outline.syms.iter().filter(|x| c.outline.str(x.cont) == cl).map(|x| c.outline.str(x.name).to_string()).collect();
                let own = c.outline.syms.iter().find(|x| matches!(x.kind, K_CLASS | K_STRUCT) && c.outline.str(x.name) == cl);
                let on_line_start = upto.trim_start().len() == prefix.len();
                if own.is_some() && on_line_start {
                    for (depth, base) in c.hierarchy(cl).iter().skip(1).enumerate() {
                        for ix in [&a, &b] {
                            for m in ix.members(base).filter(|m| m.kind == K_METHOD && m.flags & F_VIRTUAL != 0 && m.flags & (F_HEADER | F_PRIVATE) == F_HEADER) {
                                let nm = ix.str(m.name);
                                if !nm.to_ascii_lowercase().starts_with(&q) || nm.starts_with('~') || items.len() > 40 || !seen.insert(nm.into()) {
                                    continue;
                                }
                                let sig = describe_text(&self.file(ix.path(m.file)), m.line).0;
                                let Some(ov) = override_decl(&sig) else { continue };
                                items.push(json!({"label": nm, "kind": "method", "detail": format!("override de {base}"), "insert": ov, "sort": format!("0{depth:02}{nm}"), "at": [ix.path(m.file), m.line]}));
                            }
                        }
                    }
                }
            }
        }
        // Variables locales
        if infn {
            let mut seen = HashSet::new();
            let f = c.outline.syms.iter().filter(|f| matches!(f.kind, K_FUNCTION | K_METHOD) && f.line <= line && line <= f.end).max_by_key(|f| f.line).unwrap();
            let lo = c.toks.partition_point(|t| t.line < f.line);
            for k in (lo..i).rev() {
                let t = &c.toks[k];
                if t.t == T::Ident && matches!(c.toks.get(k + 1).map(|t| t.t), Some(T::P(b'=' | b';' | b',' | b')' | b':' | b'(' | b'{' | b'['))) && k > 0 {
                    let w = t.text(src);
                    if !seen.insert(w) || seen.len() > 400 {
                        continue;
                    }
                    if let Found::Local { ty, .. } = c.find(t.line, t.col) {
                        items.push(json!({"label": w, "kind": "local", "detail": ty, "insert": w, "sort": format!("0{w}")}));
                    }
                }
            }
        }
        if let Some(cl) = &cls {
            self.member_items(&c, cl, false, Some(cl), &mut items, 1);
        }
        for (w, ins, d) in specs::SNIPPETS {
            items.push(json!({"label": w, "kind": "snippet", "insert": ins, "snippet": true, "detail": d, "sort": format!("1{w}")}));
        }
        for w in specs::KEYWORDS {
            items.push(json!({"label": w, "kind": "keyword", "insert": w, "sort": format!("5{w}")}));
        }
        // Tipos, funciones globales y macros
        if prefix.len() >= 2 {
            let have = includes(src);
            let header = is_header(c.path);
            let mut seen: HashSet<&str> = HashSet::new();
            let mut v: Vec<(i32, Hit)> = vec![];
            for (k, ix) in [&a, &b].iter().enumerate() {
                for (sc, x) in ix.fuzzy(prefix, 150, |x| {
                    x.flags & F_HEADER != 0 && matches!(x.kind, K_CLASS | K_STRUCT | K_ENUM | K_TYPEDEF | K_DELEGATE | K_MACRO | K_FUNCTION | K_NAMESPACE | K_VARIABLE)
                }) {
                    v.push((sc + 200 * (k == 0) as i32 + (x.flags & F_REFLECTED != 0) as i32 * 120, Hit { ix, s: x }));
                }
            }
            v.sort_by_key(|x| -x.0);
            for (k, (_, h)) in v.iter().enumerate() {
                if !seen.insert(h.name()) || seen.len() > 200 {
                    continue;
                }
                let mut it = item(h, 3, "");
                it["sort"] = json!(format!("3{k:05}"));
                let (m, inc) = module_of(h.path());
                it["detail"] = json!(m);
                let own = h.path() == c.path;
                let wants = matches!(h.s.kind, K_CLASS | K_STRUCT | K_ENUM) && (!header || h.s.kind == K_STRUCT);
                if wants && !own && !have.iter().any(|x| x.eq_ignore_ascii_case(&inc)) && !h.path().contains("/Private/") {
                    it["include"] = json!(inc);
                }
                items.push(it);
            }
        }
        Ok(json!({"items": items, "incomplete": true, "includeLine": include_line(src)}))
    }

    fn member_items(&self, c: &Ctx, class: &str, scope: bool, from: Option<&str>, items: &mut Vec<Value>, rank: u8) {
        let hier = c.hierarchy(class);
        // desde dentro de la jerarquía se ven los protected
        let inside = from.map(|f| c.hierarchy(f).iter().any(|x| x == class)).unwrap_or(false);
        let mut seen: HashSet<String> = HashSet::new();
        for (d, k) in hier.iter().enumerate() {
            let mut add = |h: Hit| {
                if !matches!(h.s.kind, K_METHOD | K_FIELD | K_DELEGATE) && !(rank > 0 && matches!(h.s.kind, K_ENUMERATOR | K_TYPEDEF)) {
                    return;
                }
                let nm = h.name();
                if nm.starts_with("operator") || nm.starts_with('~') || nm == k || h.s.flags & F_OUTOFLINE != 0 {
                    return;
                }
                let acc = h.s.flags & (F_PRIVATE | F_PROTECTED);
                let own = from == Some(k.as_str());
                if acc == F_PRIVATE && !own || acc == F_PROTECTED && !inside {
                    return;
                }
                if seen.insert(nm.to_string()) {
                    let mut it = item(&h, rank, k);
                    it["sort"] = json!(format!("{rank}{d:02}{nm}"));
                    items.push(it);
                }
            };
            for ix in c.ix {
                for m in ix.members(k) {
                    add(Hit { ix, s: *m });
                }
            }
            if items.len() > 3000 {
                break;
            }
            let _ = scope;
        }
    }

    // ---------- búsqueda ----------
    fn search(&self, q: &str, mode: &str) -> Result<Value, String> {
        let ixs = self.ixs();
        let mut out: Vec<(i32, Value)> = vec![];
        let ql = q.trim().to_ascii_lowercase();
        if mode != "symbols" {
            let base = ql.rsplit('/').next().unwrap_or("");
            for (k, ix) in ixs.iter().enumerate() {
                let mut v: Vec<(i32, u32)> = (0..ix.nfiles() as u32)
                    .into_par_iter()
                    .filter_map(|f| {
                        let p = ix.path(f);
                        let b = p.rsplit('/').next()?;
                        let sc = score(base.as_bytes(), b.as_bytes())?;
                        (ql.len() == base.len() || p.to_ascii_lowercase().contains(&ql)).then_some((sc + 500 * (k == 0) as i32 + p.ends_with(".h") as i32, f))
                    })
                    .collect();
                v.sort_unstable_by_key(|x| (-x.0, ix.path(x.1).len()));
                for (sc, f) in v.into_iter().take(60) {
                    let p = ix.path(f);
                    let (m, _) = module_of(p);
                    out.push((sc, json!({"name": p.rsplit('/').next(), "path": p, "line": 0, "kind": "file", "detail": m, "engine": k == 1})));
                }
            }
        }
        if mode != "files" && ql.len() >= 2 {
            let (cq, mq) = match ql.rsplit_once("::") {
                Some((a, b)) => (a.to_string(), b.to_string()),
                None => (String::new(), ql.clone()),
            };
            for (k, ix) in ixs.iter().enumerate() {
                let cq = &cq;
                let r = ix.fuzzy(&mq, 100, |x| {
                    x.kind != K_NAMESPACE && (cq.is_empty() || ix.str(x.cont).to_ascii_lowercase().contains(cq.as_str())) && !(x.flags & F_HEADER != 0 && x.flags & F_BODY == 0 && x.kind == K_METHOD && cq.is_empty() && k == 1 && mq.len() < 4)
                });
                let mut seen = HashSet::new();
                for (sc, x) in r {
                    let h = Hit { ix, s: x };
                    if !seen.insert((x.name, x.cont, x.kind)) {
                        continue;
                    }
                    let ty = match x.kind {
                        K_CLASS | K_STRUCT => 260,
                        K_ENUM | K_DELEGATE => 180,
                        K_FUNCTION | K_METHOD => 60,
                        _ => 0,
                    } + (x.flags & F_REFLECTED != 0) as i32 * 60
                        - (ix.str(x.name) == ix.str(x.cont)) as i32 * 300;
                    let mut v = sym_json(&h);
                    v["engine"] = json!(k == 1);
                    out.push((sc + ty + 350 * (k == 0) as i32, v));
                }
            }
        }
        out.sort_by_key(|x| -x.0);
        Ok(Value::Array(out.into_iter().take(100).map(|x| x.1).collect()))
    }

    fn grep(&self, p: &Value) -> Result<Value, String> {
        let q = s(p, "q");
        if q.len() < 2 {
            return Ok(json!({"hits": [], "more": false}));
        }
        let mut pat = if p["regex"] == true { q.to_string() } else { regex::escape(q) };
        if p["word"] == true {
            pat = format!(r"(?-u:\b){pat}(?-u:\b)");
        }
        let re = regex::RegexBuilder::new(&pat).case_insensitive(p["case"] != true).multi_line(true).build().map_err(|_| "Expresión regular no válida".to_string())?;
        let ixs = self.ixs();
        let mut paths: Vec<&str> = (0..ixs[0].nfiles() as u32).map(|f| ixs[0].path(f)).collect();
        let tree = self.tree().unwrap_or_default();
        let extra: Vec<&str> = tree.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).filter(|p| !is_code(p)).collect()).unwrap_or_default();
        paths.extend(extra);
        if p["engine"] == true {
            paths.extend((0..ixs[1].nfiles() as u32).map(|f| ixs[1].path(f)));
        }
        const MAX: usize = 2000;
        let count = std::sync::atomic::AtomicUsize::new(0);
        let mut hits: Vec<(usize, Value)> = paths
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, path)| {
                let mut out = vec![];
                if count.load(Ordering::Relaxed) >= MAX {
                    return out;
                }
                let Ok(t) = crate::text::read(Path::new(path)) else { return out };
                let t = t.text;
                let (mut line, mut last, mut ls) = (1u32, 0usize, 0usize);
                for m in re.find_iter(&t).take(300) {
                    for (k, ch) in t.as_bytes()[last..m.start()].iter().enumerate() {
                        if *ch == b'\n' {
                            line += 1;
                            ls = last + k + 1;
                        }
                    }
                    last = m.start();
                    let le = t[ls..].find('\n').map(|x| ls + x).unwrap_or(t.len());
                    let text: String = t[ls..le].trim_end().chars().take(260).collect();
                    let col = t[ls..m.start()].encode_utf16().count() + 1;
                    let len = t[m.start()..m.end().min(le).max(m.start())].encode_utf16().count();
                    out.push((i, json!({"path": path, "line": line, "col": col, "len": len, "text": text})));
                }
                count.fetch_add(out.len(), Ordering::Relaxed);
                out
            })
            .collect();
        hits.sort_by_key(|h| h.0);
        let more = hits.len() > MAX;
        hits.truncate(MAX);
        Ok(json!({"hits": hits.into_iter().map(|h| h.1).collect::<Vec<_>>(), "more": more}))
    }

    // ---------- arreglos y generación ----------
    fn module_file(&self, path: &str) -> Option<String> {
        let mut pr = self.project().ok()?;
        // de más profundo a menos: el módulo que contiene el archivo
        pr.modules.sort_by_key(|m| std::cmp::Reverse(m.len()));
        pr.modules.iter().find(|m| starts_ci(path, m.rsplit_once('/').map(|x| x.0).unwrap_or(""))).or_else(|| pr.modules.iter().find(|m| m.ends_with(&format!("/{}.Build.cs", pr.name)))).or(pr.modules.first()).cloned()
    }

    fn fix(&self, p: &Value) -> Result<Value, String> {
        let path = s(p, "path");
        let mut edits = vec![];
        if let Some(i) = p["include"].as_str() {
            let t = p["text"].as_str().map(String::from).unwrap_or_else(|| self.file(path).to_string());
            if !includes(&t).iter().any(|x| x.eq_ignore_ascii_case(i)) {
                edits.push(json!({"path": path, "line": include_line(&t), "insert": format!("#include \"{i}\"\n")}));
            }
        }
        if let Some(i) = p["replaceInclude"].as_str() {
            edits.push(json!({"path": path, "line": p["line"], "replace": format!("#include \"{i}\"")}));
        }
        if let Some(m) = p["module"].as_str() {
            let own = self.project()?.modules.iter().any(|x| x.ends_with(&format!("/{m}.Build.cs")) && Some(x) == self.module_file(path).as_ref());
            if !own {
                if let Some(b) = self.module_file(path) {
                    let t = crate::text::read(Path::new(&b)).map_err(|e| e.to_string())?.text;
                    match add_module(&t, m) {
                        Some((l, r)) => edits.push(json!({"path": b, "line": l, "replace": r})),
                        None if edits.is_empty() => return Err(format!("{m} ya está en {}", b.rsplit('/').next().unwrap_or(""))),
                        None => {}
                    }
                }
            }
        }
        if edits.is_empty() {
            return Err("No hay nada que cambiar".into());
        }
        Ok(json!(edits))
    }

    /// Genera en el .cpp la función declarada en la línea dada del header.
    fn implement(&self, p: &Value) -> Result<Value, String> {
        let (path, src, line) = (s(p, "path"), s(p, "text"), n(p, "line"));
        let [a, b] = self.ixs();
        let c = Ctx::new(&a, &b, path, src);
        let f = c.outline.syms.iter().find(|f| f.kind == K_METHOD && f.line == line && f.flags & F_BODY == 0).ok_or("Pon el cursor sobre una función declarada en el header")?;
        let cls = c.outline.str(f.cont).to_string();
        let name = c.outline.str(f.name).to_string();
        let cpp = counterpart(path).ok_or("No encuentro el .cpp de este header")?;
        let k = c.toks.partition_point(|t| (t.line, t.col) < (f.line, f.col));
        let end = (k..c.toks.len()).find(|i| c.toks[*i].is(b';')).unwrap_or(c.toks.len());
        let spec: Vec<&str> = {
            let mut q = k;
            while q > 0 && !matches!(c.toks[q - 1].t, T::P(b';') | T::P(b'}') | T::P(b'{')) {
                q -= 1
            }
            c.toks[q..k].iter().map(|t| t.text(src)).collect()
        };
        let suffix = if spec.contains(&"UFUNCTION") && ["Server", "Client", "NetMulticast", "BlueprintNativeEvent"].iter().any(|r| spec.contains(r)) { "_Implementation" } else { "" };
        // parámetros sin valores por defecto
        let raw = &src[c.toks[k].s as usize..c.toks.get(end).map(|t| t.s as usize).unwrap_or(src.len())];
        let po = raw.find('(').ok_or("Firma no reconocida")?;
        let (params, tail) = strip_defaults(&raw[po..]);
        let konst = if tail.split_whitespace().any(|w| w == "const") { " const" } else { "" };
        if tail.contains('=') {
            return Err("Esa función es virtual pura o =default: no lleva cuerpo".into());
        }
        let ty = c.outline.str(f.ty);
        let ty = if ty.is_empty() { String::new() } else { format!("{ty} ") };
        let args = lint::param_names(&c, k, end).join(", ");
        let mut body = String::new();
        if f.flags & F_OVERRIDE != 0 && c.hierarchy(&cls).iter().skip(1).any(|b| c.ix.iter().any(|ix| ix.member(b, &name).iter().any(|s| s.flags & F_BODY != 0))) {
            let ret = if ty == "void " || ty.is_empty() { "" } else { "return " };
            body = format!("\t{ret}Super::{name}{suffix}({args});\n");
        }
        let t = crate::text::read(Path::new(&cpp)).map_err(|e| e.to_string())?.text;
        let impl_name = format!("{name}{suffix}");
        let o = parse(&t, false);
        if let Some(x) = o.syms.iter().find(|x| o.str(x.name) == impl_name && o.str(x.cont) == cls && x.np == f.np) {
            return Ok(json!({"path": cpp, "line": x.line, "edits": []}));
        }
        let lines = t.lines().count() as u32;
        let pre = if t.ends_with('\n') || t.is_empty() { "" } else { "\n" };
        let ins = format!("{pre}\n{ty}{cls}::{impl_name}{params}{konst}\n{{\n{body}}}\n");
        Ok(json!({"path": cpp, "line": lines + 3, "edits": [{"path": cpp, "line": lines + 1, "insert": ins}]}))
    }

    fn new_class(&self, p: &Value) -> Result<Value, String> {
        let pr = self.project()?;
        let raw = s(p, "name").trim();
        if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || raw.starts_with(|c: char| c.is_ascii_digit()) {
            return Err("El nombre solo puede tener letras, números y guion bajo".into());
        }
        let module = pr.modules.iter().find(|m| m.as_str() == s(p, "module")).cloned().or_else(|| self.module_file(&format!("{}/Source/x", pr.dir))).ok_or("Este proyecto no tiene módulos de C++. Crea la primera clase desde el editor de Unreal.")?;
        let root = module.rsplit_once('/').unwrap().0.to_string();
        let mname = module.rsplit('/').next().unwrap().trim_end_matches(".Build.cs").to_string();
        let sub = s(p, "folder").trim().replace('\\', "/");
        let sub = sub.trim_matches('/').to_string();
        if sub.split('/').any(|x| x == "..") || sub.contains(':') {
            return Err("Carpeta no válida".into());
        }
        let split = Path::new(&root).join("Public").is_dir();
        let j = |k: &str| {
            let mut d = root.clone();
            if split {
                d = format!("{d}/{k}");
            }
            if sub.is_empty() { d } else { format!("{d}/{sub}") }
        };
        // Clase base: plantilla conocida o cualquier clase del motor/proyecto
        let ixs = self.ixs();
        let base = s(p, "base");
        let g = specs::generate(base, raw, &mname, &sub, split, |b| {
            ixs.iter().find_map(|ix| ix.named(b).iter().filter(|x| x.kind == K_CLASS && x.flags & F_HEADER != 0).max_by_key(|x| (x.flags & F_REFLECTED != 0, x.end - x.line)).map(|x| module_of(ix.path(x.file)).1))
        })?;
        let (h, c) = (format!("{}/{raw}.h", j("Public")), format!("{}/{raw}.cpp", j("Private")));
        for f in [&h, &c] {
            if Path::new(f).exists() {
                return Err(format!("Ya existe {}", f.rsplit('/').next().unwrap()));
            }
        }
        for (f, t) in [(&h, g.0), (&c, g.1)] {
            std::fs::create_dir_all(Path::new(f).parent().unwrap()).map_err(|e| e.to_string())?;
            self.write(f, &t.replace('\n', "\r\n"), "utf8")?;
        }
        Ok(json!({"header": h, "source": c}))
    }
}

fn starts_ci(p: &str, d: &str) -> bool {
    p.len() > d.len() && p.as_bytes()[d.len()] == b'/' && p.as_bytes()[..d.len()].eq_ignore_ascii_case(d.as_bytes())
}

fn sym_json(h: &Hit) -> Value {
    let (m, _) = module_of(h.path());
    json!({"name": h.name(), "cont": h.cont(), "ty": h.ty(), "path": h.path(), "line": h.s.line, "col": h.s.col, "end": h.s.end, "kind": KIND[h.s.kind as usize], "body": h.s.flags & F_BODY != 0, "module": m, "ue": h.s.flags & F_REFLECTED != 0})
}

fn item(h: &Hit, rank: u8, owner: &str) -> Value {
    let nm = h.name();
    let f = matches!(h.s.kind, K_FUNCTION | K_METHOD);
    let ty = if h.is_type() || h.s.kind == K_DELEGATE { "" } else { h.ty() };
    let detail = if owner.is_empty() { ty.to_string() } else { format!("{ty}  ·  {owner}") };
    json!({
        "label": nm, "kind": KIND[h.s.kind as usize], "detail": detail,
        "insert": if f { if h.s.np == 0 { format!("{nm}()") } else { format!("{nm}($0)") } } else { nm.to_string() },
        "snippet": f && h.s.np > 0, "fn": f, "sort": format!("{rank}{nm}"), "at": [h.path(), h.s.line],
        "dep": h.s.flags & F_DEPRECATED != 0,
    })
}
fn dedupe(v: &mut Vec<Value>) {
    let mut s = HashSet::new();
    v.retain(|i| s.insert(i["label"].as_str().unwrap_or("").to_string()));
}

/// Nombre de la macro reflejada cuyos paréntesis contienen el token i.
fn macro_ctx<'a>(c: &Ctx<'a>, i: usize) -> Option<&'static str> {
    let mut d = 0;
    let mut k = i;
    while k > 0 && i - k < 120 {
        k -= 1;
        match c.toks[k].t {
            T::P(b')') => d += 1,
            T::P(b'(') => {
                if d == 0 {
                    let p = k.checked_sub(1)?;
                    let mut w = c.toks[p].text(c.src);
                    if w == "=" && p > 0 && c.toks[p - 1].text(c.src) == "meta" {
                        w = "meta";
                    }
                    return ["UPROPERTY", "UFUNCTION", "UCLASS", "USTRUCT", "UENUM", "UINTERFACE", "meta"].into_iter().find(|m| *m == w);
                }
                d -= 1
            }
            T::P(b';') | T::P(b'{') | T::P(b'}') => return None,
            _ => {}
        }
    }
    None
}

fn in_comment(src: &str, line: u32, upto: &str) -> bool {
    if let Some(i) = upto.find("//") {
        if upto[..i].matches('"').count() % 2 == 0 {
            return true;
        }
    }
    // comentario de bloque
    let mut off = 0;
    for (k, l) in src.split('\n').enumerate() {
        if k + 1 == line as usize {
            break;
        }
        off += l.len() + 1;
    }
    let before = &src[..(off + upto.len()).min(src.len())];
    match (before.rfind("/*"), before.rfind("*/")) {
        (Some(a), Some(b)) => a > b,
        (Some(_), None) => true,
        _ => false,
    }
}

pub fn includes(src: &str) -> Vec<String> {
    src.lines()
        .filter_map(|l| {
            let r = l.trim().strip_prefix('#')?.trim_start().strip_prefix("include")?.trim().trim_start_matches(['"', '<']);
            Some(r[..r.find(['"', '>'])?].to_string())
        })
        .collect()
}
/// Línea donde insertar un include nuevo: tras el último, pero antes del .generated.h
pub fn include_line(src: &str) -> u32 {
    let mut last = 0;
    let mut pragma = 0;
    let mut depth = 0;
    for (i, l) in src.lines().enumerate() {
        let t = l.trim();
        if t.starts_with("#if") {
            depth += 1
        } else if t.starts_with("#endif") {
            depth -= 1
        }
        if t.starts_with("#include") {
            if t.contains(".generated.h") {
                return i as u32 + 1;
            }
            if depth <= 0 {
                last = i as u32 + 1;
            }
        } else if t.starts_with("#pragma once") {
            pragma = i as u32 + 1;
        }
    }
    last.max(pragma) + 1
}

/// Añade un módulo a PublicDependencyModuleNames. Devuelve (línea, texto nuevo de la línea).
pub fn add_module(t: &str, m: &str) -> Option<(u32, String)> {
    let live: String = t.lines().map(|l| l.split("//").next().unwrap_or("").to_string() + "\n").collect();
    if live.contains(&format!("\"{m}\"")) {
        return None;
    }
    let at = live.find("PublicDependencyModuleNames.AddRange").or_else(|| live.find("PrivateDependencyModuleNames.AddRange"))?;
    let close = at + live[at..].find('}')?;
    let last = live[at..close].rfind('"').map(|x| at + x);
    let (pos, ins) = match last {
        Some(q) => (q + 1, format!(", \"{m}\"")),
        None => (at + live[at..].find('{')? + 1, format!(" \"{m}\" ")),
    };
    let line = live[..pos].matches('\n').count();
    let col = pos - live[..pos].rfind('\n').map(|x| x + 1).unwrap_or(0);
    let l = t.lines().nth(line)?;
    Some((line as u32 + 1, format!("{}{}{}", &l[..col], ins, &l[col..])))
}

pub fn counterpart(p: &str) -> Option<String> {
    let (st, e) = p.rsplit_once('.')?;
    let ex: &[&str] = if e == "h" || e == "hpp" { &["cpp", "cc", "c"] } else { &["h", "hpp"] };
    let mut c = vec![st.to_string()];
    for (a, b) in [("/Public/", "/Private/"), ("/Private/", "/Public/"), ("/Classes/", "/Private/"), ("/Private/", "/Classes/")] {
        if let Some(i) = st.rfind(a) {
            c.push(format!("{}{b}{}", &st[..i], &st[i + a.len()..]));
        }
    }
    c.iter().flat_map(|s| ex.iter().map(move |e| format!("{s}.{e}"))).find(|f| Path::new(f).is_file())
}

fn strip_defaults(s: &str) -> (String, String) {
    let mut out = String::new();
    let (mut d, mut skip) = (0, false);
    for (i, c) in s.char_indices() {
        match c {
            '(' | '<' | '{' => d += 1,
            ')' | '>' | '}' => d -= 1,
            '=' if d == 1 => {
                skip = true;
                while out.ends_with(' ') {
                    out.pop();
                }
            }
            ',' if d == 1 => skip = false,
            _ => {}
        }
        if d == 0 {
            out.push(c);
            return (out, s[i + 1..].to_string());
        }
        if !skip {
            out.push(c)
        }
    }
    (out, String::new())
}

fn override_decl(sig: &str) -> Option<String> {
    let v = sig.find("virtual ")?;
    let s = &sig[v..];
    let o = s.find('(')?;
    let mut d = 0;
    let mut e = None;
    for (i, c) in s[o..].char_indices() {
        if c == '(' {
            d += 1
        } else if c == ')' {
            d -= 1;
            if d == 0 {
                e = Some(o + i + 1);
                break;
            }
        }
    }
    let e = e?;
    let k = s[e..].split(['{', ';']).next().unwrap_or("").split_whitespace().any(|w| w == "const");
    let (params, _) = strip_defaults(&s[o..e]);
    let head: Vec<&str> = s[..o].split_whitespace().filter(|w| !w.ends_with("_API")).collect();
    Some(format!("{}{params}{} override;", head.join(" "), if k { " const" } else { "" }))
}

/// (firma en una línea, comentario de documentación) del símbolo declarado en `line`.
pub fn describe_text(t: &str, line: u32) -> (String, String) {
    let ls: Vec<&str> = t.lines().collect();
    let i = (line as usize).saturating_sub(1);
    if i >= ls.len() {
        return Default::default();
    }
    let mut sig = String::new();
    let mut d = 0i32;
    let is_def = ls[i].trim_start().starts_with("#");
    'o: for l in ls[i..].iter().take(if is_def { 6 } else { 25 }) {
        let l = l.trim_end();
        let code = if is_def { l } else { l.split("//").next().unwrap_or("").trim() };
        for c in code.chars() {
            match c {
                '(' => d += 1,
                ')' => d -= 1,
                '{' | ';' if d <= 0 && !is_def => break 'o,
                _ => {}
            }
            sig.push(c);
        }
        if is_def && !l.ends_with('\\') {
            break;
        }
        sig.push(if is_def { '\n' } else { ' ' });
    }
    let sig = if is_def { sig } else { sig.split_whitespace().filter(|w| !w.ends_with("_API")).collect::<Vec<_>>().join(" ") };
    // comentario: subir saltando macros de reflexión y plantillas
    let mut k = i;
    let mut doc: Vec<String> = vec![];
    let mut guard = 0;
    while k > 0 && guard < 60 {
        guard += 1;
        let l = ls[k - 1].trim();
        if doc.is_empty() && (l.starts_with("UFUNCTION") || l.starts_with("UPROPERTY") || l.starts_with("UCLASS") || l.starts_with("USTRUCT") || l.starts_with("UENUM") || l.starts_with("UE_") || l.starts_with("template") || l.starts_with("UINTERFACE") || (l.ends_with(')') && !l.contains(';') && l.contains('"'))) {
            k -= 1;
            continue;
        }
        if l.ends_with("*/") {
            let mut b = vec![];
            while k > 0 {
                let x = ls[k - 1].trim();
                b.push(x.trim_start_matches("/**").trim_start_matches("/*").trim_end_matches("*/").trim_start_matches('*').trim().to_string());
                k -= 1;
                if x.starts_with("/*") {
                    break;
                }
            }
            b.reverse();
            doc = b;
            break;
        }
        if l.starts_with("//") {
            doc.insert(0, l.trim_start_matches('/').trim_start_matches('!').trim().to_string());
            k -= 1;
            continue;
        }
        break;
    }
    // comentario al final de la línea
    if doc.is_empty() {
        if let Some((_, c)) = ls[i].split_once("//") {
            doc.push(c.trim_start_matches(['/', '<', '!']).trim().into());
        }
    }
    let doc = doc.join("\n").trim().to_string();
    (sig.trim().chars().take(1200).collect(), doc.chars().take(2500).collect())
}
