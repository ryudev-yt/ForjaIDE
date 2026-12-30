//! Avisos específicos de Unreal. Regla de oro: solo se avisa de lo que se sabe con certeza.
use crate::parser::*;
use crate::resolve::{split_type, Ctx};
use serde_json::{json, Value};

pub fn lint(c: &Ctx, companion: Option<&str>) -> Vec<Value> {
    let mut out = vec![];
    let file = c.path.rsplit('/').next().unwrap_or("");
    let stem = file.split('.').next().unwrap_or("");
    let header = file.ends_with(".h");
    let mut push = |sev: &str, line: u32, code: &str, msg: String, hint: &str, fix: Value| {
        out.push(json!({"severity": sev, "line": line, "code": code, "message": msg, "hint": hint, "fix": fix, "path": c.path, "source": "Unreal"}));
    };

    if header {
        // Macros reflejadas y su clase
        let reflected = c.outline.syms.iter().filter(|s| matches!(s.kind, K_CLASS | K_STRUCT | K_ENUM) && s.flags & F_REFLECTED != 0).min_by_key(|s| s.line);
        let includes: Vec<(u32, String)> = c
            .src
            .lines()
            .enumerate()
            .filter_map(|(i, l)| {
                let r = l.trim().strip_prefix('#')?.trim_start().strip_prefix("include")?.trim();
                let r = r.trim_start_matches(['"', '<']);
                Some((i as u32 + 1, r[..r.find(['"', '>'])?].to_string()))
            })
            .collect();
        let gen = includes.iter().find(|i| i.1.ends_with(".generated.h"));
        let want = format!("{stem}.generated.h");
        match (reflected, gen) {
            (Some(s), None) => {
                let after = includes.last().map(|i| i.0).unwrap_or_else(|| c.src.lines().position(|l| l.contains("#pragma once")).map(|p| p as u32 + 1).unwrap_or(0));
                push(
                    "error",
                    s.line,
                    "UE001",
                    format!("Falta #include \"{want}\""),
                    "Todo header con UCLASS, USTRUCT o UENUM lo necesita, y debe ser el último include.",
                    json!({"title": format!("Agregar #include \"{want}\""), "edits": [{"path": c.path, "line": after + 1, "insert": format!("#include \"{want}\"\n")}]}),
                )
            }
            (_, Some(g)) => {
                if let Some(l) = includes.last().filter(|l| l.0 > g.0) {
                    push("error", l.0, "UE002", format!("\"{}\" debe ir antes de \"{}\"", l.1, g.1), "El .generated.h tiene que ser siempre el último include del archivo.", Value::Null)
                }
                if !g.1.rsplit('/').next().unwrap_or("").eq_ignore_ascii_case(&want) {
                    push(
                        "error",
                        g.0,
                        "UE003",
                        format!("El include generado no coincide con el archivo: debería ser \"{want}\""),
                        "Suele pasar al renombrar o duplicar un archivo.",
                        json!({"title": format!("Cambiar a \"{want}\""), "edits": [{"path": c.path, "line": g.0, "replace": format!("#include \"{want}\"")}]}),
                    )
                }
            }
            _ => {}
        }
    }

    for s in c.outline.syms.iter().filter(|s| matches!(s.kind, K_CLASS | K_STRUCT) && s.flags & F_REFLECTED != 0) {
        let name = c.outline.str(s.name);
        let a = c.toks.partition_point(|t| t.line < s.line);
        let b = c.toks.partition_point(|t| t.line <= s.end);
        let body = &c.toks[a..b];
        let has = |m: &str| body.iter().any(|t| t.t == T::Ident && t.text(c.src).starts_with(m));
        if !has("GENERATED_") {
            let open = body.iter().find(|t| t.is(b'{')).map(|t| t.line).unwrap_or(s.line);
            push(
                "error",
                s.line,
                "UE004",
                format!("{name} no tiene GENERATED_BODY()"),
                "Es obligatorio en la primera línea de toda clase o struct reflejada.",
                json!({"title": "Agregar GENERATED_BODY()", "edits": [{"path": c.path, "line": open + 1, "insert": "\tGENERATED_BODY()\n\n"}]}),
            );
        }
        let h = c.hierarchy(name);
        let is_actor = h.iter().any(|x| x == "AActor");
        let is_obj = is_actor || h.iter().any(|x| x == "UObject" || x == "UObjectBase");
        if s.kind == K_CLASS && is_obj && !name.starts_with('I') {
            let want = if is_actor { 'A' } else { 'U' };
            if !name.starts_with(want) && h.len() > 1 {
                push("error", s.line, "UE005", format!("{name} debe empezar por \"{want}\""), if is_actor { "Las clases que heredan de AActor llevan prefijo A." } else { "Las clases que heredan de UObject llevan prefijo U." }, Value::Null);
            }
        }
        if s.kind == K_STRUCT && !name.starts_with('F') && !name.starts_with('T') {
            push("error", s.line, "UE005", format!("El struct {name} debe empezar por \"F\""), "UnrealHeaderTool exige el prefijo F en los USTRUCT.", Value::Null);
        }

        // Miembros
        let mut replicated = None;
        for m in c.outline.syms.iter().filter(|m| m.kind == K_FIELD && m.line > s.line && m.line <= s.end && c.outline.str(m.cont) == name) {
            let ty = c.outline.str(m.ty);
            let mn = c.outline.str(m.name);
            let (core, _) = split_type(ty);
            if m.flags & (F_REFLECTED | F_STATIC) == 0 && ty.ends_with('*') && is_obj {
                let p = core.as_bytes();
                let uobj = p.len() > 2 && (p[0] == b'U' || p[0] == b'A') && p[1].is_ascii_uppercase() && c.hierarchy(&core).iter().any(|x| x == "UObjectBase" || x == "UObject");
                if uobj {
                    push(
                        "warning",
                        m.line,
                        "UE010",
                        format!("{mn} no está protegido del recolector de basura"),
                        "Sin UPROPERTY() el objeto puede destruirse y este puntero quedar colgando.",
                        json!({"title": "Agregar UPROPERTY()", "edits": [{"path": c.path, "line": m.line, "insert": "\tUPROPERTY()\n"}]}),
                    );
                }
            }
            if m.flags & F_REFLECTED != 0 {
                // tokens del UPROPERTY previo
                let k = c.toks.partition_point(|t| (t.line, t.col) < (m.line, m.col));
                let mut q = k;
                while q > a && c.toks[q].text(c.src) != "UPROPERTY" {
                    q -= 1;
                }
                let spec: Vec<&str> = c.toks[q..k].iter().map(|t| t.text(c.src)).collect();
                if replicated.is_none() && (spec.contains(&"Replicated") || spec.contains(&"ReplicatedUsing")) {
                    replicated = Some((m.line, mn.to_string()));
                }
            }
        }
        if let (Some((l, mn)), Some(cpp)) = (replicated, companion) {
            if s.kind == K_CLASS && !cpp.contains("GetLifetimeReplicatedProps") {
                push("error", l, "UE011", format!("{mn} es Replicated pero falta GetLifetimeReplicatedProps en el .cpp"), "Implementa la función y añade DOREPLIFETIME para cada propiedad replicada.", Value::Null);
            }
        }
        // RPC sin Reliable/Unreliable
        for m in c.outline.syms.iter().filter(|m| m.kind == K_METHOD && m.flags & F_REFLECTED != 0 && m.line > s.line && m.line <= s.end) {
            let k = c.toks.partition_point(|t| (t.line, t.col) < (m.line, m.col));
            let mut q = k;
            while q > a && c.toks[q].text(c.src) != "UFUNCTION" {
                q -= 1;
            }
            let spec: Vec<&str> = c.toks[q..k].iter().map(|t| t.text(c.src)).collect();
            let rpc = ["Server", "Client", "NetMulticast"].iter().find(|r| spec.contains(r));
            if let Some(r) = rpc {
                if !spec.contains(&"Reliable") && !spec.contains(&"Unreliable") && !spec.contains(&"SealedEvent") {
                    push("error", m.line, "UE012", format!("El RPC {} necesita Reliable o Unreliable", c.outline.str(m.name)), &format!("UFUNCTION({r}, Reliable) para eventos importantes; Unreliable para efectos frecuentes."), Value::Null);
                }
            }
        }
    }

    // Super:: olvidado
    const NEED_SUPER: &[&str] = &["BeginPlay", "EndPlay", "Tick", "TickComponent", "PostInitializeComponents", "SetupPlayerInputComponent", "GetLifetimeReplicatedProps", "NativeConstruct", "NativeDestruct", "NativeTick", "PossessedBy", "UnPossessed", "OnPossess", "OnUnPossess", "OnRegister", "OnUnregister", "InitializeComponent", "PostLoad", "BeginDestroy", "NativeInitializeAnimation", "NativeUpdateAnimation", "Initialize", "Deinitialize"];
    for f in c.outline.syms.iter().filter(|s| s.kind == K_METHOD && s.flags & F_BODY != 0) {
        let n = c.outline.str(f.name);
        if !NEED_SUPER.contains(&n) {
            continue;
        }
        let cls = c.outline.str(f.cont);
        let base_has = c.hierarchy(cls).iter().skip(1).any(|b| {
            c.ix.iter().any(|ix| ix.member(b, n).iter().any(|s| s.flags & F_BODY != 0 && s.end > s.line + 1 || s.flags & F_VIRTUAL != 0 && !b.starts_with('I')))
        });
        if !base_has {
            continue;
        }
        let a = c.toks.partition_point(|t| t.line < f.line);
        let b = c.toks.partition_point(|t| t.line <= f.end);
        let calls = (a + 2..b).any(|i| c.toks[i].text(c.src) == n && c.toks[i - 1].t == T::Scope && i > a + 3);
        if !calls {
            let args = param_names(c, a, b).join(", ");
            let open = c.toks[a..b].iter().find(|t| t.is(b'{')).map(|t| t.line).unwrap_or(f.line);
            push(
                "warning",
                f.line,
                "UE020",
                format!("{cls}::{n} no llama a Super::{n}"),
                "Sin esa llamada se pierde el comportamiento de la clase base.",
                if f.end > open { json!({"title": format!("Agregar Super::{n}({args})"), "edits": [{"path": c.path, "line": open + 1, "insert": format!("\tSuper::{n}({args});\n\n")}]}) } else { Value::Null },
            );
        }
        if n == "Tick" && !c.src.contains("bCanEverTick") && !c.src.contains("bStartWithTickEnabled") && !c.src.contains("SetActorTickEnabled") {
            let p = c.hierarchy(cls);
            if p.get(1).map(|x| x == "AActor").unwrap_or(false) {
                push("info", f.line, "UE021", format!("{cls} define Tick pero nunca activa bCanEverTick"), "En AActor el Tick está apagado: añade PrimaryActorTick.bCanEverTick = true; en el constructor.", Value::Null);
            }
        }
    }
    out
}

/// Nombres de los parámetros de la función que empieza en toks[a].
pub fn param_names(c: &Ctx, a: usize, b: usize) -> Vec<String> {
    let mut v = vec![];
    let Some(o) = (a..b).find(|i| c.toks[*i].is(b'(')) else { return v };
    let mut d = 0;
    let mut last: Option<String> = None;
    let mut stop = false;
    let mut words = 0;
    for t in &c.toks[o..b] {
        match t.t {
            T::P(b'(') | T::P(b'<') => d += 1,
            T::P(b')') | T::P(b'>') => {
                d -= 1;
                if d == 0 {
                    if words > 1 {
                        v.extend(last.take());
                    }
                    break;
                }
            }
            T::P(b',') if d == 1 => {
                v.extend(last.take());
                stop = false;
                words = 0;
            }
            T::P(b'=') if d == 1 => stop = true,
            T::P(b'*') | T::P(b'&') if d == 1 => words += 1,
            T::Ident if d == 1 && !stop => {
                last = Some(t.text(c.src).to_string());
                words += 1;
            }
            _ => {}
        }
    }
    v
}
