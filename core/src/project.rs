//! Localiza proyectos .uproject, el motor asociado y sus módulos.
use crate::index::norm;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Debug, Default)]
pub struct Project {
    pub name: String,
    pub uproject: String,
    pub dir: String,
    pub engine: String,
    pub engine_version: String,
    pub engine_source: bool,
    pub association: String,
    pub targets: Vec<String>,
    pub modules: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub recent: Vec<String>,
    /// asociación o ruta del .uproject -> carpeta del motor elegida a mano
    pub engines: std::collections::BTreeMap<String, String>,
    pub config: String,
    pub check_on_save: Option<bool>,
    pub font_size: Option<u32>,
    /// acción -> pulsaciones del atajo. Solo las que cambió el usuario; una lista vacía deja la acción sin atajo.
    pub keys: std::collections::BTreeMap<String, Vec<String>>,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share"))).unwrap_or_else(std::env::temp_dir);
    let d = std::env::var_os("FORJA_DATA").map(PathBuf::from).unwrap_or(base.join("Forja"));
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read(data_dir().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(data_dir().join("settings.json"), b);
        }
    }
}

pub fn is_engine(p: &Path) -> bool {
    p.join("Engine/Source").is_dir() || p.join("Engine/Build/Build.version").is_file()
}

pub fn engine_version(root: &Path) -> String {
    let v: Option<Value> = std::fs::read(root.join("Engine/Build/Build.version")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    match v {
        Some(v) => format!("{}.{}.{}", v["MajorVersion"], v["MinorVersion"], v["PatchVersion"]),
        None => String::new(),
    }
}

/// Motores instalados: (identificador, carpeta)
pub fn engines() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = vec![];
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\EpicGames\\Unreal Engine") {
            for v in k.enum_keys().flatten() {
                if let Ok(d) = k.open_subkey(&v).and_then(|s| s.get_value::<String, _>("InstalledDirectory")) {
                    out.push((v, PathBuf::from(d)));
                }
            }
        }
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Epic Games\\Unreal Engine\\Builds") {
            for (n, v) in k.enum_values().flatten() {
                out.push((n, PathBuf::from(v.to_string().trim_matches('"').to_string())));
            }
        }
        let pd = std::env::var("PROGRAMDATA").unwrap_or("C:\\ProgramData".into());
        let f = Path::new(&pd).join("Epic\\UnrealEngineLauncher\\LauncherInstalled.dat");
        if let Some(v) = std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            for i in v["InstallationList"].as_array().into_iter().flatten() {
                let app = i["AppName"].as_str().unwrap_or("");
                if let (Some(ver), Some(loc)) = (app.strip_prefix("UE_"), i["InstallLocation"].as_str()) {
                    out.push((ver.to_string(), PathBuf::from(loc)));
                }
            }
        }
    }
    if let Ok(v) = std::env::var("FORJA_ENGINE") {
        out.push((engine_version(Path::new(&v)).rsplit_once('.').map(|x| x.0.to_string()).unwrap_or_default(), PathBuf::from(v)));
    }
    out.retain(|e| is_engine(&e.1));
    let mut seen = std::collections::HashSet::new();
    out.retain(|e| seen.insert((e.0.clone(), norm(&e.1).to_lowercase())));
    out
}

pub fn find_engine(assoc: &str, uproject: &Path, s: &Settings) -> Option<PathBuf> {
    for k in [norm(uproject), assoc.to_string()] {
        if let Some(p) = s.engines.get(&k).filter(|_| !k.is_empty()) {
            if is_engine(Path::new(p)) {
                return Some(PathBuf::from(p));
            }
        }
    }
    if !assoc.is_empty() {
        if let Some(e) = engines().into_iter().find(|e| e.0.eq_ignore_ascii_case(assoc)) {
            return Some(e.1);
        }
        let p = uproject.parent()?.join(assoc);
        if is_engine(&p) {
            return p.canonicalize().ok();
        }
    }
    // Proyecto dentro del árbol de un motor compilado desde fuente
    uproject.ancestors().skip(1).find(|a| is_engine(a)).map(|a| a.to_path_buf())
}

pub fn open(up: &Path, s: &Settings) -> Result<Project, String> {
    let up = if up.is_dir() {
        std::fs::read_dir(up)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "uproject"))
            .ok_or("Esa carpeta no contiene un archivo .uproject")?
    } else {
        up.to_path_buf()
    };
    let raw = crate::text::read(&up).map_err(|e| format!("No se pudo abrir el proyecto: {e}"))?;
    let v: Value = serde_json::from_str(&raw.text).map_err(|e| format!("El .uproject no es un JSON válido: {e}"))?;
    let assoc = v["EngineAssociation"].as_str().unwrap_or("").to_string();
    let dir = up.parent().ok_or("Ruta no válida")?.to_path_buf();
    let engine = find_engine(&assoc, &up, s);
    let name = up.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut targets = vec![];
    let mut modules = vec![];
    scan_source(&dir.join("Source"), 0, &mut targets, &mut modules);
    if let Ok(rd) = std::fs::read_dir(dir.join("Plugins")) {
        for e in rd.flatten() {
            scan_plugin(&e.path(), 0, &mut modules);
        }
    }
    targets.sort_by_key(|t| (!t.ends_with("Editor"), t.len()));
    modules.sort();
    Ok(Project {
        name,
        uproject: norm(&up),
        dir: norm(&dir),
        engine: engine.as_deref().map(norm).map(|s| s.trim_end_matches('/').to_string()).unwrap_or_default(),
        engine_version: engine.as_deref().map(engine_version).unwrap_or_default(),
        engine_source: engine.as_deref().map(|e| !e.join("Engine/Build/InstalledBuild.txt").exists()).unwrap_or(false),
        association: assoc,
        targets,
        modules,
    })
}

fn scan_source(d: &Path, depth: u8, t: &mut Vec<String>, m: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if let Some(x) = n.strip_suffix(".Target.cs") {
            t.push(x.into())
        } else if n.ends_with(".Build.cs") {
            m.push(norm(&e.path()))
        } else if depth < 3 && e.path().is_dir() {
            scan_source(&e.path(), depth + 1, t, m)
        }
    }
}
fn scan_plugin(d: &Path, depth: u8, m: &mut Vec<String>) {
    if d.join("Source").is_dir() {
        scan_source(&d.join("Source"), 0, &mut vec![], m)
    } else if depth < 2 && d.is_dir() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            scan_plugin(&e.path(), depth + 1, m)
        }
    }
}

/// Proyectos conocidos: los abiertos en Forja y los que ya usó el editor de Unreal o el launcher.
pub fn discover(s: &Settings) -> Vec<Value> {
    let mut v: Vec<PathBuf> = s.recent.iter().map(PathBuf::from).collect();
    if let Some(l) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for e in std::fs::read_dir(l.join("UnrealEngine")).into_iter().flatten().flatten() {
            for p in ["WindowsEditor", "Windows"] {
                if let Ok(t) = crate::text::read(&e.path().join("Saved/Config").join(p).join("EditorSettings.ini")) {
                    for part in t.text.split('"') {
                        if part.ends_with(".uproject") {
                            v.push(PathBuf::from(part));
                        }
                    }
                    for line in t.text.lines() {
                        if let Some(d) = line.strip_prefix("CreatedProjectPaths=") {
                            v.extend(in_dir(Path::new(d)));
                        }
                    }
                }
            }
        }
        if let Ok(t) = crate::text::read(&l.join("EpicGamesLauncher/Saved/Config/Windows/GameUserSettings.ini")) {
            for line in t.text.lines() {
                if let Some(d) = line.strip_prefix("CreatedProjectPaths=") {
                    v.extend(in_dir(Path::new(d)));
                }
            }
        }
    }
    // hermanos de los proyectos recientes
    let parents: std::collections::BTreeSet<PathBuf> = v.iter().filter_map(|p| p.parent()?.parent().map(|x| x.to_path_buf())).collect();
    for p in parents.iter().take(8) {
        v.extend(in_dir(p));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for p in v {
        let n = norm(&p);
        if !seen.insert(n.to_lowercase()) || !p.is_file() {
            continue;
        }
        let assoc = std::fs::read(&p).ok().map(crate::text::decode).and_then(|t| serde_json::from_str::<Value>(&t.text).ok()).and_then(|v| v["EngineAssociation"].as_str().map(String::from)).unwrap_or_default();
        out.push(serde_json::json!({
            "name": p.file_stem().unwrap_or_default().to_string_lossy(),
            "path": n,
            "engine": if assoc.starts_with('{') { "motor propio".into() } else { assoc },
            "cpp": p.parent().map(|d| d.join("Source").is_dir()).unwrap_or(false),
            "recent": s.recent.contains(&n),
        }));
        if out.len() >= 60 {
            break;
        }
    }
    out
}
fn in_dir(d: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten().take(400) {
        let n = e.file_name();
        let p = e.path().join(&n).with_extension("uproject");
        if p.is_file() {
            v.push(p);
        } else if e.path().is_dir() {
            v.extend(std::fs::read_dir(e.path()).into_iter().flatten().flatten().map(|x| x.path()).filter(|x| x.extension().is_some_and(|q| q == "uproject")));
        }
    }
    v
}

/// (módulo, ruta para #include) deducidos de la ruta de un archivo.
pub fn module_of(path: &str) -> (String, String) {
    for k in ["/Public/", "/Private/", "/Classes/", "/Internal/"] {
        if let Some(i) = path.rfind(k) {
            // la carpeta más externa del módulo
            let i = path.find("/Source/").and_then(|s| path[s..].find(k).map(|x| x + s)).unwrap_or(i);
            let m = path[..i].rsplit('/').next().unwrap_or("");
            return (m.into(), path[i + k.len()..].into());
        }
    }
    if let Some(i) = path.rfind("/Source/") {
        let mut r = &path[i + 8..];
        if path[..i].ends_with("/Engine") {
            for k in ["Runtime/", "Developer/", "Editor/"] {
                if let Some(x) = r.strip_prefix(k) {
                    r = x;
                    break;
                }
            }
        }
        if let Some((m, rest)) = r.split_once('/') {
            return (m.into(), rest.into());
        }
    }
    (String::new(), path.rsplit('/').next().unwrap_or(path).into())
}
