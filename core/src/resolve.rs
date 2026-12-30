//! Resolución de definiciones, tipos y miembros sobre el índice, sin compilar.
use crate::index::{Index, Sym};
use crate::parser::*;
use std::collections::HashSet;

pub struct Ctx<'a> {
    pub ix: [&'a Index; 2], // [proyecto, motor]
    pub src: &'a str,
    pub path: &'a str,
    pub toks: Vec<Tok>,
    pub outline: FileSyms,
}

#[derive(Clone, Copy)]
pub struct Hit<'a> {
    pub ix: &'a Index,
    pub s: Sym,
}
impl<'a> Hit<'a> {
    pub fn name(&self) -> &'a str {
        self.ix.str(self.s.name)
    }
    pub fn cont(&self) -> &'a str {
        self.ix.str(self.s.cont)
    }
    pub fn ty(&self) -> &'a str {
        self.ix.str(self.s.ty)
    }
    pub fn path(&self) -> &'a str {
        self.ix.path(self.s.file)
    }
    pub fn is_type(&self) -> bool {
        matches!(self.s.kind, K_CLASS | K_STRUCT | K_ENUM | K_TYPEDEF | K_DELEGATE)
    }
}

pub enum Found<'a> {
    Syms(Vec<Hit<'a>>),
    Local { line: u32, col: u32, ty: String },
    File(String),
    None,
}

#[derive(Debug)]
struct Seg {
    name: String,
    call: bool,
    targs: Vec<String>,
    index: bool,
    /// operador que sigue a este segmento
    op: T,
}

const KW: &[&str] = &[
    "return", "else", "new", "delete", "case", "goto", "throw", "co_return", "co_await", "co_yield", "if", "while", "for", "switch", "do", "sizeof",
    "using", "typedef", "public", "private", "protected", "break", "continue", "default", "not", "and", "or", "operator", "nullptr", "true",
    "false", "this", "namespace", "template", "typename", "try", "catch", "static_assert",
];

/// Quita const, &, * y envoltorios: `const TObjectPtr<UFoo>&` -> ("TObjectPtr", ["UFoo"])
pub fn split_type(t: &str) -> (String, Vec<String>) {
    let mut s = t.trim();
    loop {
        let o = s;
        for p in ["const ", "class ", "struct ", "enum ", "typename ", "volatile ", "::"] {
            s = s.strip_prefix(p).unwrap_or(s).trim_start();
        }
        s = s.trim_end_matches(['*', '&', ' ']);
        s = s.strip_suffix(" const").unwrap_or(s).trim_end();
        if o == s {
            break;
        }
    }
    let (base, args) = match s.find('<') {
        Some(i) if s.ends_with('>') => {
            let inner = &s[i + 1..s.len() - 1];
            let mut v = vec![];
            let mut d = 0;
            let mut a = 0;
            for (k, c) in inner.char_indices() {
                match c {
                    '<' | '(' => d += 1,
                    '>' | ')' => d -= 1,
                    ',' if d == 0 => {
                        v.push(inner[a..k].trim().to_string());
                        a = k + 1;
                    }
                    _ => {}
                }
            }
            if !inner[a..].trim().is_empty() {
                v.push(inner[a..].trim().to_string());
            }
            (&s[..i], v)
        }
        Some(i) => (&s[..i], vec![]),
        None => (s, vec![]),
    };
    (base.rsplit("::").next().unwrap_or(base).trim().to_string(), args)
}

const SMART: &[&str] = &[
    "TObjectPtr", "TSharedPtr", "TSharedRef", "TWeakPtr", "TWeakObjectPtr", "TUniquePtr", "TStrongObjectPtr", "TSoftObjectPtr", "TScriptInterface",
    "TNonNullPtr", "TNotNull", "TOptional", "TStructOnScope", "TInstancedStruct", "TNonNullSubclassOf", "unique_ptr", "shared_ptr",
];
const TO_ARG: &[&str] = &[
    "Cast", "CastChecked", "ExactCast", "NewObject", "CreateDefaultSubobject", "CreateOptionalDefaultSubobject", "CreateEditorOnlyDefaultSubobject",
    "CreateAbstractDefaultSubobject", "SpawnActor", "SpawnActorDeferred", "GetComponentByClass", "FindComponentByClass", "GetSubsystem", "LoadObject",
    "StaticLoadObject", "FindObject", "FindObjectChecked", "GetGameInstance", "GetAuthGameMode", "GetGameState", "GetPlayerState", "GetController",
    "GetPawn", "GetOwner", "GetOuter", "GetTypedOuter", "CreateWidget", "GetPlayerController", "GetFirstPlayerController", "static_cast",
    "reinterpret_cast", "const_cast", "dynamic_cast", "StaticCastSharedPtr", "GetDefault", "GetMutableDefault", "DuplicateObject", "MakeShared",
    "MakeUnique", "MakeShareable", "StaticCastSharedRef", "FindRow", "GetInstigator", "AddDefaultSubobject", "FindFProperty", "GetWorldSubsystem",
];

impl<'a> Ctx<'a> {
    pub fn new(proj: &'a Index, eng: &'a Index, path: &'a str, src: &'a str) -> Self {
        let header = crate::index::is_header(path);
        let outline = std::panic::catch_unwind(|| parse(src, header)).unwrap_or_default();
        Ctx { ix: [proj, eng], src, path, toks: tokenize(src), outline }
    }

    pub fn named(&self, n: &str) -> Vec<Hit<'a>> {
        let mut v = vec![];
        for ix in self.ix {
            v.extend(ix.named(n).iter().map(|s| Hit { ix, s: *s }));
        }
        v
    }

    /// Índice del token en (línea, columna) o el que termina justo ahí.
    pub fn tok_at(&self, line: u32, col: u32) -> Option<usize> {
        let i = self.toks.partition_point(|t| (t.line, t.col) <= (line, col));
        let i = i.checked_sub(1)?;
        let t = &self.toks[i];
        let w = t.text(self.src).chars().map(|c| c.len_utf16() as u32).sum::<u32>();
        if t.line == line && col <= t.col + w {
            // en el borde derecho de un operador, preferir el identificador anterior
            if t.t != T::Ident && i > 0 {
                let p = &self.toks[i - 1];
                if p.t == T::Ident && p.line == line && p.col + p.text(self.src).len() as u32 == col {
                    return Some(i - 1);
                }
            }
            return Some(i);
        }
        None
    }

    fn tx(&self, i: usize) -> &'a str {
        self.toks.get(i).map(|t| t.text(self.src)).unwrap_or("")
    }

    /// Función que contiene la línea: (primer token, clase)
    fn enclosing_fn(&self, line: u32) -> Option<&PSym> {
        self.outline
            .syms
            .iter()
            .filter(|s| matches!(s.kind, K_FUNCTION | K_METHOD) && s.flags & F_BODY != 0 && s.line <= line && line <= s.end)
            .max_by_key(|s| s.line)
    }
    pub fn enclosing_class(&self, line: u32) -> Option<String> {
        if let Some(f) = self.enclosing_fn(line) {
            let c = self.outline.str(f.cont);
            if !c.is_empty() && f.kind == K_METHOD {
                return Some(c.to_string());
            }
        }
        self.outline
            .syms
            .iter()
            .filter(|s| matches!(s.kind, K_CLASS | K_STRUCT) && s.line <= line && line <= s.end)
            .max_by_key(|s| s.line)
            .map(|s| self.outline.str(s.name).to_string())
    }

    pub fn class(&self, name: &str) -> Option<Hit<'a>> {
        self.class_d(name, 0)
    }
    fn class_d(&self, name: &str, depth: u8) -> Option<Hit<'a>> {
        if depth > 6 || name.is_empty() {
            return None;
        }
        let v = self.named(name);
        let best = v.iter().filter(|h| matches!(h.s.kind, K_CLASS | K_STRUCT)).max_by_key(|h| {
            let members = h.s.end.saturating_sub(h.s.line).min(4000) as i32;
            (h.s.flags & F_REFLECTED != 0) as i32 * 5000 + (h.s.flags & F_HEADER != 0) as i32 * 3000 + (h.cont().is_empty()) as i32 * 1000 + members
        });
        if let Some(b) = best {
            return Some(*b);
        }
        if let Some(h) = v.iter().find(|h| h.s.kind == K_TYPEDEF) {
            let (b, _) = split_type(h.ty());
            if b != name {
                return self.class_d(&b, depth + 1);
            }
        }
        // FVector -> UE::Math::TVector<double> por macro; el nombre T* suele existir
        if name.starts_with('F') {
            let t = format!("T{}", &name[1..]);
            if self.named(&t).iter().any(|h| matches!(h.s.kind, K_CLASS | K_STRUCT) && h.s.np > 0) {
                return self.class_d(&t, depth + 1);
            }
        }
        None
    }

    fn bases_of(&self, name: &str) -> Vec<String> {
        // el archivo abierto puede estar más actualizado que el índice
        let own = self.outline.syms.iter().find(|s| matches!(s.kind, K_CLASS | K_STRUCT) && self.outline.str(s.name) == name).map(|s| self.outline.str(s.ty).to_string());
        let t = own.or_else(|| self.class(name).map(|h| h.ty().to_string())).unwrap_or_default();
        t.split('|').map(|b| split_type(b).0).filter(|b| !b.is_empty()).collect()
    }

    /// Clase y todas sus bases, en orden de cercanía.
    pub fn hierarchy(&self, name: &str) -> Vec<String> {
        let first = self.class(name).map(|h| h.name().to_string()).unwrap_or(name.to_string());
        let mut out = vec![];
        let mut seen = HashSet::new();
        let mut q = std::collections::VecDeque::from([first]);
        if q[0] != name {
            q.push_back(name.to_string());
        }
        while let Some(c) = q.pop_front() {
            if !seen.insert(c.clone()) || out.len() > 80 {
                continue;
            }
            q.extend(self.bases_of(&c));
            out.push(c);
        }
        out
    }

    pub fn member(&self, class: &str, name: &str) -> Vec<Hit<'a>> {
        for c in self.hierarchy(class) {
            let mut v = vec![];
            for ix in self.ix {
                v.extend(ix.member(&c, name).into_iter().map(|s| Hit { ix, s: *s }));
            }
            if !v.is_empty() {
                return v;
            }
        }
        vec![]
    }

    fn stmt_type(&self, i: usize, lo: usize) -> Option<(usize, usize)> {
        // tipo situado justo antes del token i
        let mut j = i;
        let mut d = 0;
        while j > lo {
            let t = &self.toks[j - 1];
            match t.t {
                T::P(b'>') => d += 1,
                T::P(b'<') => {
                    d -= 1;
                    if d < 0 {
                        return None;
                    }
                }
                T::P(b',') | T::P(b'(') | T::P(b')') if d > 0 => {}
                T::Ident | T::Scope | T::P(b'*') | T::P(b'&') | T::Num => {}
                _ if d > 0 => return None,
                T::P(b';') | T::P(b'{') | T::P(b'}') | T::P(b'(') | T::P(b',') | T::P(b')') => break,
                _ => return None,
            }
            j -= 1;
        }
        if j == i || self.toks[j].t != T::Ident && self.toks[j].t != T::Scope {
            return None;
        }
        if KW.contains(&self.tx(j)) {
            return None;
        }
        // `A * B` como expresión: exigir que el tipo termine en ident, '>' , '*' o '&' y que haya ident
        Some((j, i))
    }

    /// Declaración local o parámetro visible en la posición del token `at`.
    fn local(&self, name: &str, at: usize, depth: u8) -> Option<(usize, String)> {
        let line = self.toks.get(at.min(self.toks.len().checked_sub(1)?))?.line;
        let f = self.enclosing_fn(line)?;
        let lo = self.toks.partition_point(|t| t.line < f.line);
        let mut i = at.min(self.toks.len());
        let mut blocks = 0i32; // bloques ya cerrados: sus variables no son visibles
        while i > lo {
            i -= 1;
            let t = &self.toks[i];
            if t.is(b'}') {
                blocks += 1;
            } else if t.is(b'{') {
                blocks = (blocks - 1).max(0);
            }
            if blocks > 0 || t.t != T::Ident || t.text(self.src) != name || i == lo {
                continue;
            }
            let nx = self.toks.get(i + 1).map(|t| t.t).unwrap_or(T::Eof);
            if !matches!(nx, T::P(b'=') | T::P(b';') | T::P(b',') | T::P(b')') | T::P(b'(') | T::P(b'{') | T::P(b':') | T::P(b'[')) {
                continue;
            }
            let pv = &self.toks[i - 1];
            if !(pv.t == T::Ident || pv.is(b'*') || pv.is(b'&') || pv.is(b'>')) {
                continue;
            }
            let Some((a, b)) = self.stmt_type(i, lo) else { continue };
            let ty = join_type(self.src, &self.toks[a..b], &[]);
            let core = split_type(&ty).0;
            if core == "auto" {
                if depth > 5 {
                    return Some((i, ty));
                }
                if nx == T::P(b'=') {
                    let mut e = i + 2;
                    let mut d = 0;
                    while e < self.toks.len() {
                        match self.toks[e].t {
                            T::P(b'(') | T::P(b'{') | T::P(b'[') => d += 1,
                            T::P(b')') | T::P(b'}') | T::P(b']') if d == 0 => break,
                            T::P(b')') | T::P(b'}') | T::P(b']') => d -= 1,
                            T::P(b';') if d == 0 => break,
                            _ => {}
                        }
                        e += 1;
                    }
                    let r = self.expr_type(i + 2, e, i, depth + 1).unwrap_or(ty);
                    return Some((i, r));
                }
                if nx == T::P(b':') {
                    let mut e = i + 2;
                    let mut d = 0;
                    while e < self.toks.len() {
                        if self.toks[e].is(b'(') {
                            d += 1
                        }
                        if self.toks[e].is(b')') {
                            if d == 0 {
                                break;
                            }
                            d -= 1
                        }
                        e += 1;
                    }
                    let c = self.expr_type(i + 2, e, i, depth + 1).unwrap_or_default();
                    let (b, args) = split_type(&c);
                    let el = match b.as_str() {
                        "TMap" | "TMultiMap" | "TSortedMap" if args.len() >= 2 => format!("TPair<{}, {}>", args[0], args[1]),
                        _ => args.first().cloned().unwrap_or(ty),
                    };
                    return Some((i, el));
                }
            }
            return Some((i, ty));
        }
        None
    }

    /// Tipo de la expresión toks[a..b].
    fn expr_type(&self, mut a: usize, b: usize, at: usize, depth: u8) -> Option<String> {
        while a < b && (self.toks[a].is(b'*') || self.toks[a].is(b'&') || self.toks[a].is(b'!')) {
            a += 1;
        }
        if a >= b {
            return None;
        }
        if self.tx(a) == "new" && a + 1 < b {
            return Some(format!("{}*", self.tx(a + 1)));
        }
        // operador ternario: usar la rama verdadera
        let mut d = 0;
        let mut end = b;
        for k in a..b {
            match self.toks[k].t {
                T::P(b'(') | T::P(b'[') | T::P(b'{') => d += 1,
                T::P(b')') | T::P(b']') | T::P(b'}') => d -= 1,
                T::P(b'?') if d == 0 => {
                    let c = (k + 1..b).find(|q| self.toks[*q].is(b':')).unwrap_or(b);
                    return self.expr_type(k + 1, c, at, depth + 1);
                }
                T::P(b'+' | b'-' | b'/' | b'%' | b'|') if d == 0 && end == b => end = k,
                _ => {}
            }
        }
        let segs = self.chain_back(end, a)?;
        self.eval(&segs, at, depth)
    }

    fn back_match(&self, mut i: usize, open: u8, close: u8, lo: usize) -> Option<usize> {
        let mut d = 0;
        loop {
            if self.toks[i].is(close) {
                d += 1
            } else if self.toks[i].is(open) {
                d -= 1;
                if d == 0 {
                    return Some(i);
                }
            } else if open == b'<' && matches!(self.toks[i].t, T::P(b';') | T::P(b'{') | T::P(b'}')) {
                return None;
            }
            if i <= lo {
                return None;
            }
            i -= 1;
        }
    }

    /// Lee hacia atrás la cadena postfija que termina antes de `end`: A->B(x).C[0]
    fn chain_back(&self, end: usize, lo: usize) -> Option<Vec<Seg>> {
        let mut segs = vec![];
        let mut i = end; // exclusivo
        let mut op = T::Eof;
        loop {
            if i <= lo {
                break;
            }
            let mut seg = Seg { name: String::new(), call: false, targs: vec![], index: false, op };
            let mut k = i - 1;
            while self.toks[k].is(b']') {
                seg.index = true;
                k = self.back_match(k, b'[', b']', lo)?.checked_sub(1)?;
                if k < lo {
                    return None;
                }
            }
            if self.toks[k].is(b')') {
                let o = self.back_match(k, b'(', b')', lo)?;
                if o > lo && (self.toks[o - 1].t == T::Ident || self.toks[o - 1].is(b'>')) && !KW.contains(&self.tx(o - 1)) {
                    seg.call = true;
                    k = o - 1;
                } else {
                    // expresión entre paréntesis
                    let inner = self.expr_type(o + 1, k, o, 3)?;
                    seg.name = format!("\0{inner}");
                    segs.push(seg);
                    break;
                }
            }
            if self.toks[k].is(b'>') {
                let o = self.back_match(k, b'<', b'>', lo)?;
                let t = join_type(self.src, &self.toks[o..=k], &[]);
                seg.targs = split_type(&format!("X{t}")).1;
                k = o.checked_sub(1)?;
            }
            if self.toks[k].t != T::Ident {
                return None;
            }
            seg.name = self.tx(k).to_string();
            segs.push(seg);
            if k <= lo {
                break;
            }
            match self.toks[k - 1].t {
                T::Arrow | T::Scope | T::P(b'.') => {
                    op = self.toks[k - 1].t;
                    i = k - 1;
                    if op == T::Scope && (i <= lo || !(self.toks[i - 1].t == T::Ident || self.toks[i - 1].is(b'>')) || KW.contains(&self.tx(i - 1))) {
                        break; // ::Global
                    }
                }
                _ => break,
            }
        }
        segs.reverse();
        // tras invertir, `op` guarda el operador que sigue a cada segmento
        (!segs.is_empty()).then_some(segs)
    }

    fn index_type(&self, t: &str) -> String {
        let (b, a) = split_type(t);
        match b.as_str() {
            "TMap" | "TSortedMap" if a.len() > 1 => a[1].clone(),
            _ if !a.is_empty() => a[0].clone(),
            _ => t.trim_end_matches('*').to_string(),
        }
    }

    fn result(&self, h: &Hit, seg: &Seg, owner: Option<&str>) -> String {
        let ty = h.ty().to_string();
        if !seg.targs.is_empty() && ty.contains('$') {
            let mut r = ty.clone();
            for (i, a) in seg.targs.iter().enumerate() {
                r = r.replace(&format!("${i}"), a);
            }
            return r;
        }
        if let Some(o) = owner {
            let (b, args) = split_type(o);
            let (rb, _) = split_type(&ty);
            if !args.is_empty() {
                let pick = match rb.as_str() {
                    "ElementType" | "ObjectType" | "T" | "InElementType" | "KeyInitType" | "KeyType" | "OptionalType" | "ElementAllocatorType" => Some(0),
                    "ValueType" | "ValueInitType" => Some(args.len().min(2) - 1),
                    _ => None,
                };
                if let Some(p) = pick {
                    let suffix = if ty.ends_with('*') || SMART.contains(&b.as_str()) { "*" } else { "" };
                    return format!("{}{suffix}", args[p]);
                }
            }
        }
        ty
    }

    fn eval(&self, segs: &[Seg], at: usize, depth: u8) -> Option<String> {
        if depth > 8 {
            return None;
        }
        let line = self.toks.get(at)?.line;
        let mut cur: Option<String> = None;
        let mut statik = false; // cur es un nombre de tipo (antes de ::)
        for (i, s) in segs.iter().enumerate() {
            let next_scope = s.op == T::Scope;
            let mut r: Option<String>;
            if let Some(inner) = s.name.strip_prefix('\0') {
                r = Some(inner.to_string());
            } else if i == 0 {
                let class = self.enclosing_class(line);
                if s.name == "this" {
                    r = class.map(|c| c + "*");
                } else if s.name == "Super" || s.name == "ThisClass" {
                    let c = class?;
                    r = if s.name == "Super" { self.bases_of(&c).first().cloned() } else { Some(c) };
                } else if next_scope {
                    r = Some(s.name.clone());
                } else if s.call && !s.targs.is_empty() && TO_ARG.contains(&s.name.as_str()) {
                    let a = &s.targs[0];
                    r = Some(match s.name.as_str() {
                        "static_cast" | "reinterpret_cast" | "const_cast" | "dynamic_cast" => a.clone(),
                        "MakeShared" => format!("TSharedRef<{a}>"),
                        "MakeUnique" => format!("TUniquePtr<{a}>"),
                        "StaticCastSharedPtr" | "StaticCastSharedRef" => format!("TSharedPtr<{a}>"),
                        _ => format!("{a}*"),
                    });
                } else {
                    r = if s.call { None } else { self.local(&s.name, at, depth).map(|x| x.1) };
                    if r.is_none() {
                        if let Some(c) = &class {
                            r = self.member(c, &s.name).iter().find(|h| !h.ty().is_empty()).map(|h| self.result(h, s, None));
                        }
                    }
                    if r.is_none() {
                        let v = self.named(&s.name);
                        if let Some(h) = v.iter().find(|h| matches!(h.s.kind, K_CLASS | K_STRUCT | K_TYPEDEF)) {
                            r = Some(h.name().to_string());
                        } else if let Some(h) = v.iter().find(|h| matches!(h.s.kind, K_FUNCTION | K_VARIABLE) && !h.ty().is_empty() && !macro_type(h.ty())) {
                            r = Some(self.result(h, s, None));
                        } else if s.name == "GEngine" {
                            r = Some("UEngine*".into());
                        }
                    }
                }
            } else {
                let c = cur?;
                if s.call && !s.targs.is_empty() && TO_ARG.contains(&s.name.as_str()) {
                    r = Some(format!("{}*", s.targs[0]));
                } else if next_scope {
                    r = Some(s.name.clone());
                } else {
                    let prev_op = segs[i - 1].op;
                    let (b, args) = split_type(&c);
                    let through = prev_op == T::Arrow && SMART.contains(&b.as_str()) && !args.is_empty();
                    if through {
                        let ib = split_type(&args[0]).0;
                        r = self.member(&ib, &s.name).iter().find(|h| !h.ty().is_empty()).map(|h| self.result(h, s, Some(&args[0])));
                    } else if SMART.contains(&b.as_str()) && matches!(s.name.as_str(), "Get" | "Pin" | "LoadSynchronous" | "ToSharedRef" | "GetValue" | "GetObject") && !args.is_empty() {
                        r = Some(format!("{}*", args[0]));
                    } else if b == "TPair" && args.len() == 2 && matches!(s.name.as_str(), "Key" | "Value") {
                        r = Some(args[(s.name == "Value") as usize].clone());
                    } else {
                        r = self.member(&b, &s.name).iter().find(|h| !h.ty().is_empty()).map(|h| self.result(h, s, Some(&c)));
                        if r.is_none() && b == "TMap" && matches!(s.name.as_str(), "Find" | "FindOrAdd" | "FindRef" | "FindChecked" | "Add") && args.len() > 1 {
                            r = Some(args[1].clone());
                        }
                        if r.is_none() && b == "TArray" && !args.is_empty() && matches!(s.name.as_str(), "Last" | "Pop" | "Top" | "GetData" | "FindByPredicate" | "AddDefaulted_GetRef" | "Emplace_GetRef") {
                            r = Some(args[0].clone());
                        }
                    }
                }
            }
            if s.index {
                r = r.map(|t| self.index_type(&t));
            }
            statik = next_scope;
            cur = r;
            cur.as_ref()?;
        }
        let _ = statik;
        cur
    }

    /// Clase sobre la que se accede si antes del token `i` hay `.`, `->` o `::`.
    pub fn receiver(&self, i: usize) -> Option<(Option<String>, T)> {
        let op = self.toks.get(i.checked_sub(1)?)?.t;
        if !matches!(op, T::Arrow | T::Scope | T::P(b'.')) {
            return None;
        }
        let mut lo = i.saturating_sub(400);
        // no cruzar sentencias
        let mut k = i - 1;
        let mut d = 0;
        while k > lo {
            k -= 1;
            match self.toks[k].t {
                T::P(b')') | T::P(b'}') => d += 1,
                T::P(b'(') | T::P(b'{') if d == 0 => {
                    lo = k + 1;
                    break;
                }
                T::P(b'(') | T::P(b'{') => d -= 1,
                T::P(b';') if d == 0 => {
                    lo = k + 1;
                    break;
                }
                _ => {}
            }
        }
        let segs = match self.chain_back(i - 1, lo) {
            Some(mut s) => {
                if let Some(l) = s.last_mut() {
                    l.op = op;
                }
                s
            }
            None => return Some((None, op)),
        };
        let t = self.eval(&segs, i - 1, 0);
        let t = t.map(|t| {
            let (b, a) = split_type(&t);
            if op == T::Arrow && SMART.contains(&b.as_str()) && !a.is_empty() {
                split_type(&a[0]).0
            } else {
                b
            }
        });
        Some((t, op))
    }

    fn arg_count(&self, i: usize) -> Option<u8> {
        let mut k = i + 1;
        if self.toks.get(k)?.is(b'<') {
            let mut d = 0;
            while k < self.toks.len() && k < i + 60 {
                if self.toks[k].is(b'<') {
                    d += 1
                } else if self.toks[k].is(b'>') {
                    d -= 1;
                    if d == 0 {
                        k += 1;
                        break;
                    }
                }
                k += 1;
            }
        }
        if !self.toks.get(k)?.is(b'(') {
            return None;
        }
        let mut d = 0;
        let mut n = 0u8;
        let mut any = false;
        for t in &self.toks[k..] {
            match t.t {
                T::P(b'(') | T::P(b'{') | T::P(b'[') => {
                    d += 1;
                    if d > 1 {
                        any = true
                    }
                }
                T::P(b')') | T::P(b'}') | T::P(b']') => {
                    d -= 1;
                    if d == 0 {
                        break;
                    }
                }
                T::P(b',') if d == 1 => n = n.saturating_add(1),
                _ => any = true,
            }
        }
        Some(if any { n.saturating_add(1) } else { 0 })
    }

    pub fn include_target(&self, line: u32) -> Option<String> {
        let l = self.src.lines().nth(line as usize - 1)?.trim();
        let r = l.strip_prefix('#')?.trim_start().strip_prefix("include")?.trim();
        let q = r.trim_start_matches(['"', '<']);
        let q = &q[..q.find(['"', '>'])?];
        self.find_header(q)
    }
    pub fn find_header(&self, q: &str) -> Option<String> {
        let q = q.replace('\\', "/");
        let q = q.trim_start_matches("../").trim_start_matches("./");
        let base = q.rsplit('/').next()?;
        let suffix = format!("/{q}").to_ascii_lowercase();
        let mut best: Option<(i64, &str)> = None;
        for (n, ix) in self.ix.iter().enumerate() {
            for f in ix.files_named(base) {
                let p = ix.path(*f);
                let common = p.bytes().zip(self.path.bytes()).take_while(|(a, b)| a == b).count() as i64;
                let m = p.to_ascii_lowercase().ends_with(&suffix);
                let score = m as i64 * 10000 + (n == 0) as i64 * 100 + common - p.len() as i64 / 8;
                if best.map(|b| score > b.0).unwrap_or(true) {
                    best = Some((score, p));
                }
            }
        }
        best.map(|b| b.1.to_string())
    }

    pub fn find(&self, line: u32, col: u32) -> Found<'a> {
        if let Some(f) = self.include_target(line) {
            return Found::File(f);
        }
        let Some(i) = self.tok_at(line, col) else { return self.directive_word(line, col) };
        if self.toks[i].t != T::Ident {
            return Found::None;
        }
        let name = self.tx(i);
        let nargs = self.arg_count(i);
        if let Some((cls, op)) = self.receiver(i) {
            if let Some(c) = cls {
                let v = self.member(&c, name);
                if !v.is_empty() {
                    return Found::Syms(self.with_impl(v, &c, name, nargs));
                }
                if op == T::Scope {
                    // espacio de nombres o clase anidada
                    let v: Vec<Hit> = self.named(name).into_iter().filter(|h| h.cont() == c).collect();
                    if !v.is_empty() {
                        return Found::Syms(rank(v, nargs));
                    }
                }
                if name == "Super" {
                    return self.type_hits(&c);
                }
            }
            // Tipo desconocido: solo ofrecer candidatos si son pocos, nunca adivinar entre cientos.
            let v: Vec<Hit> = self.named(name).into_iter().filter(|h| op == T::Scope || matches!(h.s.kind, K_METHOD | K_FIELD)).collect();
            let owners: HashSet<&str> = v.iter().map(|h| h.cont()).collect();
            if owners.len() <= 12 && !v.is_empty() {
                return Found::Syms(rank(v, nargs));
            }
            return Found::None;
        }
        let next_scope = self.toks.get(i + 1).map(|t| t.t == T::Scope).unwrap_or(false);
        let cls = self.enclosing_class(line);
        if name == "Super" || name == "ThisClass" {
            let c = cls.unwrap_or_default();
            let t = if name == "Super" { self.bases_of(&c).into_iter().next().unwrap_or_default() } else { c };
            return self.type_hits(&t);
        }
        if name == "this" {
            return self.type_hits(&cls.unwrap_or_default());
        }
        if !next_scope {
            if let Some((k, ty)) = self.local(name, i + 1, 0) {
                let core = split_type(&ty).0;
                // `UFoo Foo` : no confundir el propio tipo con la variable
                if core != name {
                    let t = &self.toks[k];
                    return Found::Local { line: t.line, col: t.col, ty };
                }
            }
            if let Some(c) = &cls {
                let mut v = self.member(c, name);
                // El nombre de la clase es el tipo, salvo en la propia declaración del constructor
                let ctor = self.outline.syms.iter().any(|s| s.kind == K_METHOD && s.line == line && self.outline.str(s.name) == name);
                if !ctor {
                    v.retain(|h| h.name() != h.cont());
                }
                if !v.is_empty() {
                    return Found::Syms(self.with_impl(v, c, name, nargs));
                }
            }
        }
        let v = self.named(name);
        let types: Vec<Hit> = v.iter().filter(|h| h.is_type() || h.s.kind == K_NAMESPACE).copied().collect();
        let real: Vec<Hit> = types.iter().filter(|h| h.is_type()).copied().collect();
        if !real.is_empty() {
            return Found::Syms(rank(real, None));
        }
        let glob: Vec<Hit> = v.iter().filter(|h| matches!(h.s.kind, K_FUNCTION | K_MACRO | K_VARIABLE)).copied().collect();
        if !glob.is_empty() {
            return Found::Syms(rank(glob, nargs));
        }
        if !types.is_empty() {
            return Found::Syms(rank(types, None));
        }
        // FVector y compañía se generan por macro: ir a la plantilla real
        if let Some(h) = self.class(name) {
            return Found::Syms(vec![h]);
        }
        let owners: HashSet<&str> = v.iter().map(|h| h.cont()).collect();
        if !v.is_empty() && owners.len() <= 12 {
            return Found::Syms(rank(v, nargs));
        }
        Found::None
    }

    /// Identificadores dentro de directivas (`#if WITH_EDITOR`, cuerpos de #define).
    fn directive_word(&self, line: u32, col: u32) -> Found<'a> {
        let Some(l) = self.src.lines().nth(line as usize - 1) else { return Found::None };
        let b = l.as_bytes();
        let ok = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut a = (col as usize - 1).min(b.len());
        let mut e = a;
        while a > 0 && ok(b[a - 1]) {
            a -= 1
        }
        while e < b.len() && ok(b[e]) {
            e += 1
        }
        if a == e || l.trim_start().starts_with("//") {
            return Found::None;
        }
        // Solo directivas o continuaciones de macro
        if !(l.trim_start().starts_with('#') || l.trim_end().ends_with('\\')) {
            return Found::None;
        }
        let v: Vec<Hit> = self.named(&l[a..e]).into_iter().filter(|h| h.s.cont == 0 || h.is_type()).collect();
        if v.is_empty() {
            Found::None
        } else {
            Found::Syms(rank(v, None))
        }
    }

    fn type_hits(&self, t: &str) -> Found<'a> {
        match self.class(t) {
            Some(h) => Found::Syms(vec![h]),
            None => Found::None,
        }
    }

    /// Añade Foo_Implementation cuando Foo es un UFUNCTION sin cuerpo (RPC, BlueprintNativeEvent).
    fn with_impl(&self, v: Vec<Hit<'a>>, class: &str, name: &str, n: Option<u8>) -> Vec<Hit<'a>> {
        let mut v = v;
        if v.iter().all(|h| matches!(h.s.kind, K_METHOD) && h.s.flags & F_BODY == 0) && v.iter().any(|h| h.s.flags & F_REFLECTED != 0) {
            let im: Vec<Hit> = self.member(class, &format!("{name}_Implementation")).into_iter().filter(|h| h.s.flags & F_BODY != 0).collect();
            if !im.is_empty() {
                v.extend(im);
            }
        }
        rank(v, n)
    }
}

fn macro_type(t: &str) -> bool {
    t.starts_with("DECLARE_") || t.starts_with("DEFINE_") || t.starts_with("UE_")
}

/// Ordena: primero la definición con cuerpo y con el número de argumentos adecuado.
pub fn rank(mut v: Vec<Hit>, nargs: Option<u8>) -> Vec<Hit> {
    v.sort_by_key(|h| {
        let s = &h.s;
        let args = match nargs {
            Some(n) if matches!(s.kind, K_FUNCTION | K_METHOD) => {
                if s.np == n {
                    0
                } else if s.np > n {
                    1 + (s.np - n) as i32
                } else {
                    40
                }
            }
            _ => 0,
        };
        let body = (s.flags & F_BODY == 0 && s.kind != K_FIELD) as i32;
        let small = if h.is_type() { -((s.end - s.line).min(5000) as i32) } else { 0 };
        let refl = (h.is_type() && s.flags & F_REFLECTED == 0) as i32;
        (args, body, refl, small, h.path().len() as i32)
    });
    v
}
