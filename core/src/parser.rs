//! Analizador de declaraciones C++ tolerante a errores y consciente de las macros de Unreal.
//! No preprocesa ni resuelve includes: por eso puede recorrer el motor completo en segundos.

pub const K_CLASS: u8 = 0;
pub const K_STRUCT: u8 = 1;
pub const K_ENUM: u8 = 2;
pub const K_ENUMERATOR: u8 = 3;
pub const K_FUNCTION: u8 = 4;
pub const K_METHOD: u8 = 5;
pub const K_FIELD: u8 = 6;
pub const K_VARIABLE: u8 = 7;
pub const K_MACRO: u8 = 8;
pub const K_TYPEDEF: u8 = 9;
pub const K_NAMESPACE: u8 = 10;
pub const K_DELEGATE: u8 = 11;

pub const F_HEADER: u16 = 1;
pub const F_BODY: u16 = 2;
pub const F_REFLECTED: u16 = 4;
pub const F_STATIC: u16 = 8;
pub const F_VIRTUAL: u16 = 16;
pub const F_CONST: u16 = 32;
pub const F_PROTECTED: u16 = 64;
pub const F_PRIVATE: u16 = 128;
pub const F_DEPRECATED: u16 = 256;
pub const F_TEMPLATE: u16 = 512;
pub const F_OUTOFLINE: u16 = 1024;
pub const F_OVERRIDE: u16 = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum T {
    Ident,
    Num,
    Str,
    Scope, // ::
    Arrow, // ->
    P(u8),
    Block, // bloque { } ya saltado
    Eof,
}

#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub t: T,
    pub s: u32,
    pub e: u32,
    pub line: u32,
    pub col: u32,
}

impl Tok {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        src.get(self.s as usize..self.e as usize).unwrap_or("")
    }
    pub fn is(&self, c: u8) -> bool {
        self.t == T::P(c)
    }
}

pub type Span = (u32, u32);

#[derive(Clone, Debug)]
pub struct PSym {
    pub name: Span,
    pub cont: Span,
    pub ty: Span,
    pub line: u32,
    pub end: u32,
    pub col: u32,
    pub flags: u16,
    pub kind: u8,
    pub np: u8,
}

/// Símbolos de un archivo; los textos viven en `arena`.
#[derive(Clone, Default, Debug)]
pub struct FileSyms {
    pub arena: String,
    pub syms: Vec<PSym>,
}

impl FileSyms {
    pub fn str(&self, s: Span) -> &str {
        &self.arena[s.0 as usize..(s.0 + s.1) as usize]
    }
    fn put(&mut self, s: &str) -> Span {
        if s.is_empty() {
            return (0, 0);
        }
        let o = self.arena.len() as u32;
        self.arena.push_str(s);
        (o, s.len() as u32)
    }
}

#[inline]
fn is_id0(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80
}
#[inline]
fn is_id(c: u8) -> bool {
    is_id0(c) || c.is_ascii_digit()
}

pub struct Lexer<'a> {
    pub b: &'a [u8],
    pub src: &'a str,
    pub i: usize,
    pub line: u32,
    pub ls: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer { b: src.as_bytes(), src, i: 0, line: 1, ls: 0 }
    }
    #[inline]
    fn at(&self, i: usize) -> u8 {
        *self.b.get(i).unwrap_or(&0)
    }
    #[inline]
    fn nl(&mut self) {
        self.line += 1;
        self.ls = self.i + 1;
    }
    /// Salta una cadena o carácter que empieza en i (comilla q). Deja i tras la comilla final.
    fn quoted(&mut self, q: u8) {
        self.i += 1;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'\\' {
                if self.at(self.i + 1) == b'\n' {
                    self.i += 1;
                    self.nl();
                } else if self.at(self.i + 1) == b'\r' && self.at(self.i + 2) == b'\n' {
                    self.i += 2;
                    self.nl();
                } else {
                    self.i += 1;
                }
            } else if c == q {
                self.i += 1;
                return;
            } else if c == b'\n' {
                return; // cadena sin cerrar: no arrastrar el error
            }
            self.i += 1;
        }
        self.i = self.b.len();
    }
    fn raw_string(&mut self) {
        // en i está la comilla de R"
        let mut j = self.i + 1;
        while j < self.b.len() && self.b[j] != b'(' && j - self.i < 20 {
            j += 1;
        }
        let mut close = Vec::with_capacity(20);
        close.push(b')');
        close.extend_from_slice(&self.b[(self.i + 1).min(j)..j.min(self.b.len())]);
        close.push(b'"');
        self.i = j;
        while self.i < self.b.len() {
            if self.b[self.i] == b'\n' {
                self.nl();
            }
            if self.b[self.i] == b')' && self.b[self.i..].starts_with(&close) {
                self.i += close.len();
                return;
            }
            self.i += 1;
        }
    }
    fn line_comment(&mut self) {
        while self.i < self.b.len() && self.b[self.i] != b'\n' {
            self.i += 1;
        }
    }
    fn block_comment(&mut self) {
        self.i += 2;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'*' && self.at(self.i + 1) == b'/' {
                self.i += 2;
                return;
            }
            if c == b'\n' {
                self.nl();
            }
            self.i += 1;
        }
    }
    fn mk(&self, t: T, s: usize) -> Tok {
        Tok { t, s: s as u32, e: self.i as u32, line: self.line, col: (s.saturating_sub(self.ls)) as u32 + 1 }
    }
    /// Siguiente token. Las directivas salen como P('#') con i justo tras '#'.
    pub fn next(&mut self) -> Tok {
        loop {
            if self.i >= self.b.len() {
                self.i = self.b.len();
                return self.mk(T::Eof, self.i);
            }
            let c = self.b[self.i];
            match c {
                b'\n' => {
                    self.nl();
                    self.i += 1;
                }
                b' ' | b'\t' | b'\r' | b'\\' | 0x0c => self.i += 1,
                b'/' if self.at(self.i + 1) == b'/' => self.line_comment(),
                b'/' if self.at(self.i + 1) == b'*' => self.block_comment(),
                b'"' => {
                    let (s, l, c0) = (self.i, self.line, self.i.saturating_sub(self.ls) as u32 + 1);
                    self.quoted(b'"');
                    return Tok { t: T::Str, s: s as u32, e: self.i as u32, line: l, col: c0 };
                }
                b'\'' => {
                    let s = self.i;
                    self.quoted(b'\'');
                    return self.mk(T::Str, s);
                }
                _ if is_id0(c) => {
                    let s = self.i;
                    while self.i < self.b.len() && is_id(self.b[self.i]) {
                        self.i += 1;
                    }
                    if self.at(self.i) == b'"' {
                        let id = &self.b[s..self.i];
                        if matches!(id, b"R" | b"LR" | b"uR" | b"UR" | b"u8R") {
                            let mut t = self.mk(T::Str, s);
                            self.raw_string();
                            t.e = self.i as u32;
                            return t;
                        }
                    }
                    return self.mk(T::Ident, s);
                }
                _ if c.is_ascii_digit() || (c == b'.' && self.at(self.i + 1).is_ascii_digit()) => {
                    let s = self.i;
                    self.i += 1;
                    while self.i < self.b.len() {
                        let d = self.b[self.i];
                        if is_id(d) || d == b'.' || (d == b'\'' && is_id(self.at(self.i + 1))) {
                            self.i += 1;
                        } else if (d == b'+' || d == b'-')
                            && matches!(self.b[self.i - 1], b'e' | b'E')
                            && !self.b[s..self.i].starts_with(b"0x")
                        {
                            self.i += 1;
                        } else {
                            break;
                        }
                    }
                    return self.mk(T::Num, s);
                }
                b':' if self.at(self.i + 1) == b':' => {
                    let s = self.i;
                    self.i += 2;
                    return self.mk(T::Scope, s);
                }
                b'-' if self.at(self.i + 1) == b'>' => {
                    let s = self.i;
                    self.i += 2;
                    return self.mk(T::Arrow, s);
                }
                _ => {
                    let s = self.i;
                    self.i += 1;
                    return self.mk(T::P(c), s);
                }
            }
        }
    }
    /// Lee el resto de una directiva (con continuaciones). Deja i en el '\n' final.
    fn directive_end(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'\\' && self.at(self.i + 1) == b'\n' {
                self.i += 1;
                self.nl();
            } else if c == b'\\' && self.at(self.i + 1) == b'\r' && self.at(self.i + 2) == b'\n' {
                self.i += 2;
                self.nl();
            } else if c == b'/' && self.at(self.i + 1) == b'/' {
                self.line_comment();
                return;
            } else if c == b'/' && self.at(self.i + 1) == b'*' {
                self.block_comment();
                continue;
            } else if c == b'\n' {
                return;
            }
            self.i += 1;
        }
    }
    fn directive_word(&mut self) -> &'a str {
        while matches!(self.at(self.i), b' ' | b'\t') {
            self.i += 1;
        }
        let s = self.i;
        while self.i < self.b.len() && is_id(self.b[self.i]) {
            self.i += 1;
        }
        self.src.get(s..self.i).unwrap_or("")
    }
}

/// Todos los tokens de un texto (sin directivas de preprocesador).
pub fn tokenize(src: &str) -> Vec<Tok> {
    let mut lx = Lexer::new(src);
    let mut v = Vec::with_capacity(src.len() / 5);
    loop {
        let t = lx.next();
        if t.t == T::Eof {
            return v;
        }
        if t.is(b'#') {
            lx.directive_end();
            continue;
        }
        v.push(t);
    }
}

#[derive(Clone)]
struct ScopeS {
    name: Span,
    class: bool,
    access: u16,
    sym: usize,
}

struct Cond {
    scopes: Vec<ScopeS>,
    pend: Vec<Tok>,
}

pub struct Parser<'a> {
    lx: Lexer<'a>,
    src: &'a str,
    out: FileSyms,
    scopes: Vec<ScopeS>,
    pend: Vec<Tok>,
    conds: Vec<Cond>,
    base: u16,
}

pub fn parse(src: &str, header: bool) -> FileSyms {
    let mut p = Parser {
        lx: Lexer::new(src),
        src,
        out: FileSyms { arena: String::with_capacity(src.len() / 16), syms: Vec::with_capacity(src.len() / 256) },
        scopes: vec![],
        pend: Vec::with_capacity(64),
        conds: vec![],
        base: if header { F_HEADER } else { 0 },
    };
    p.run();
    let last = p.lx.line;
    for s in std::mem::take(&mut p.scopes) {
        if s.sym != usize::MAX {
            p.out.syms[s.sym].end = last;
        }
    }
    p.out.arena.shrink_to_fit();
    p.out.syms.shrink_to_fit();
    p.out
}

fn all_caps(s: &str) -> bool {
    s.len() > 2 && s.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}
/// Macros con aspecto de atributo o declaración: MAYÚSCULAS con algún sufijo libre (DECLARE_DELEGATE_OneParam).
fn macro_like(s: &str) -> bool {
    all_caps(s)
        || s.starts_with("DECLARE_")
        || s.starts_with("DEFINE_")
        || s.starts_with("IMPLEMENT_")
        || s.starts_with("UE_")
        || s.starts_with("GENERATED_")
}
fn specifier(s: &str) -> bool {
    matches!(
        s,
        "inline" | "constexpr" | "consteval" | "constinit" | "static" | "virtual" | "explicit" | "extern" | "mutable" | "thread_local"
            | "FORCEINLINE" | "FORCENOINLINE" | "FORCEINLINE_DEBUGGABLE" | "CONSTEXPR" | "register" | "typename" | "volatile"
            | "class" | "struct" | "enum" | "__forceinline" | "union"
    ) || s.ends_with("_API")
        || (s.starts_with("UE_") && all_caps(s))
        || s.ends_with("_VTABLE")
}

impl<'a> Parser<'a> {
    fn tx(&self, i: usize) -> &'a str {
        self.pend.get(i).map(|t| t.text(self.src)).unwrap_or("")
    }

    fn run(&mut self) {
        loop {
            let t = self.lx.next();
            match t.t {
                T::Eof => return,
                T::P(b'#') => self.directive(),
                T::P(b';') => {
                    self.statement(false, t.line);
                    self.pend.clear();
                }
                T::P(b'{') => self.open_brace(t),
                T::P(b'}') => {
                    self.pend.clear();
                    if let Some(s) = self.scopes.pop() {
                        if s.sym != usize::MAX {
                            self.out.syms[s.sym].end = t.line;
                        }
                    }
                }
                T::P(b':') => {
                    let l = self.pend.len();
                    if l > 0 && matches!(self.tx(l - 1), "public" | "protected" | "private") {
                        let prev_colon = l > 1 && (self.pend[l - 2].is(b':') || self.pend[l - 2].is(b','));
                        if !prev_colon {
                            let a = match self.tx(l - 1) {
                                "protected" => F_PROTECTED,
                                "private" => F_PRIVATE,
                                _ => 0,
                            };
                            if let Some(s) = self.scopes.last_mut() {
                                s.access = a;
                            }
                            self.pend.clear();
                            continue;
                        }
                    }
                    self.pend.push(t);
                }
                _ => {
                    self.pend.push(t);
                    if self.pend.len() > 6000 {
                        self.pend.clear(); // tablas de datos gigantes
                    }
                }
            }
        }
    }

    fn directive(&mut self) {
        let word = self.lx.directive_word();
        match word {
            "define" => {
                let line = self.lx.line;
                let save = self.lx.i;
                let name = self.lx.directive_word();
                let col = (self.lx.i - name.len() - self.lx.ls) as u32 + 1;
                let _ = save;
                if !name.is_empty() {
                    let n = self.out.put(name);
                    self.out.syms.push(PSym {
                        name: n,
                        cont: (0, 0),
                        ty: (0, 0),
                        line,
                        end: line,
                        col,
                        flags: self.base,
                        kind: K_MACRO,
                        np: 0,
                    });
                }
                self.lx.directive_end();
            }
            "if" | "ifdef" | "ifndef" => {
                let s = self.lx.i;
                self.lx.directive_end();
                let zero = word == "if" && self.src.get(s..self.lx.i).unwrap_or("").trim() == "0";
                self.conds.push(Cond { scopes: self.scopes.clone(), pend: self.pend.clone() });
                if zero {
                    self.skip_disabled();
                }
            }
            "else" | "elif" | "elifdef" | "elifndef" => {
                self.lx.directive_end();
                if let Some(c) = self.conds.last() {
                    self.scopes = c.scopes.clone();
                    self.pend = c.pend.clone();
                }
            }
            "endif" => {
                self.lx.directive_end();
                self.conds.pop();
            }
            _ => self.lx.directive_end(),
        }
    }

    /// Tras `#if 0`: avanza hasta el #else/#endif correspondiente.
    fn skip_disabled(&mut self) {
        let mut depth = 0;
        while self.lx.i < self.lx.b.len() {
            // inicio de línea
            while matches!(self.lx.at(self.lx.i), b' ' | b'\t' | b'\r') {
                self.lx.i += 1;
            }
            if self.lx.at(self.lx.i) == b'#' {
                let save = self.lx.i;
                self.lx.i += 1;
                let w = self.lx.directive_word();
                if w.starts_with("if") {
                    depth += 1;
                } else if w == "endif" {
                    if depth == 0 {
                        self.lx.i = save;
                        return;
                    }
                    depth -= 1;
                } else if w.starts_with("el") && depth == 0 {
                    self.lx.i = save;
                    return;
                }
            }
            while self.lx.i < self.lx.b.len() && self.lx.b[self.lx.i] != b'\n' {
                self.lx.i += 1;
            }
            if self.lx.i < self.lx.b.len() {
                self.lx.nl();
                self.lx.i += 1;
            }
        }
    }

    /// Salta un bloque balanceado; la '{' ya fue consumida. Devuelve la línea de cierre.
    fn skip_block(&mut self) -> u32 {
        let mut depth = 1i32;
        let mut entry = self.conds.len();
        let mut local: Vec<i32> = vec![];
        let lx = &mut self.lx;
        while lx.i < lx.b.len() {
            let c = lx.b[lx.i];
            match c {
                b'{' => {
                    depth += 1;
                    lx.i += 1;
                }
                b'}' => {
                    depth -= 1;
                    lx.i += 1;
                    if depth <= 0 {
                        return lx.line;
                    }
                }
                b'\n' => {
                    lx.nl();
                    lx.i += 1;
                }
                b'"' => lx.quoted(b'"'),
                b'\'' => lx.quoted(b'\''),
                b'/' if lx.at(lx.i + 1) == b'/' => lx.line_comment(),
                b'/' if lx.at(lx.i + 1) == b'*' => lx.block_comment(),
                b'#' => {
                    let save = lx.i;
                    lx.i += 1;
                    let w = lx.directive_word();
                    match w {
                        "if" | "ifdef" | "ifndef" => local.push(depth),
                        "else" | "elif" | "elifdef" | "elifndef" => match local.last() {
                            Some(d) => depth = *d,
                            None if entry > 0 => {
                                // La función empezó dentro de una rama #if que aquí termina.
                                lx.i = save;
                                return lx.line;
                            }
                            None => {}
                        },
                        "endif" => {
                            if local.pop().is_none() && entry > 0 {
                                entry -= 1;
                                self.conds.pop();
                            }
                        }
                        _ => {}
                    }
                    lx.directive_end();
                }
                _ if is_id0(c) || c.is_ascii_digit() => {
                    let s = lx.i;
                    while lx.i < lx.b.len() && (is_id(lx.b[lx.i]) || (c.is_ascii_digit() && lx.b[lx.i] == b'\'' && is_id(lx.at(lx.i + 1)))) {
                        lx.i += 1;
                    }
                    if lx.at(lx.i) == b'"' && matches!(&lx.b[s..lx.i], b"R" | b"LR" | b"uR" | b"UR" | b"u8R") {
                        lx.raw_string();
                    }
                }
                _ => lx.i += 1,
            }
        }
        lx.line
    }

    /// Quita plantillas, macros de atributo y especificadores del inicio de la declaración.
    /// Devuelve (inicio, flags, parámetros de plantilla).
    fn prefix(&self) -> (usize, u16, Vec<&'a str>) {
        let mut i = 0;
        let mut fl = 0;
        let mut tp = vec![];
        let p = &self.pend;
        while i < p.len() {
            let t = p[i];
            if t.t == T::Ident {
                let s = t.text(self.src);
                if s == "template" {
                    fl |= F_TEMPLATE;
                    if i + 1 < p.len() && p[i + 1].is(b'<') {
                        let e = self.angle_end(i + 1);
                        tp.clear();
                        let mut d = 0;
                        for k in i + 1..e {
                            if p[k].is(b'<') || p[k].is(b'(') {
                                d += 1
                            }
                            if (p[k].is(b',') || p[k].is(b'=') || p[k].is(b'>')) && d == 1 && p[k - 1].t == T::Ident {
                                let nm = p[k - 1].text(self.src);
                                if !matches!(nm, "typename" | "class") && !(p[k].is(b'>') && tp.last() == Some(&nm)) {
                                    // `typename T = X>`: X no es un parámetro
                                    let after_eq = (i + 1..k).rev().take_while(|q| !p[*q].is(b',')).any(|q| p[q].is(b'='));
                                    if !after_eq {
                                        tp.push(nm);
                                    }
                                }
                            }
                            if p[k].is(b'>') || p[k].is(b')') {
                                d -= 1
                            }
                        }
                        i = e;
                        continue;
                    }
                    i += 1;
                    continue;
                }
                let paren = i + 1 < p.len() && p[i + 1].is(b'(');
                if paren && (macro_like(s) || matches!(s, "alignas" | "__declspec" | "requires")) {
                    let own = self.scopes.last().map(|x| x.class && self.out.str(x.name) == s).unwrap_or(false);
                    if !own {
                        let e = self.paren_end(i + 1);
                        if e < p.len() || p.len() == e {
                            match s {
                                "UCLASS" | "USTRUCT" | "UENUM" | "UFUNCTION" | "UPROPERTY" | "UINTERFACE" | "UDELEGATE" => fl |= F_REFLECTED,
                                "UE_DEPRECATED" | "DEPRECATED" => fl |= F_DEPRECATED,
                                _ => {}
                            }
                            // Una macro que ocupa toda la sentencia se trata aparte
                            if e >= p.len() {
                                return (i, fl, tp);
                            }
                            i = e;
                            continue;
                        }
                    }
                }
                match s {
                    "static" => fl |= F_STATIC,
                    "virtual" => fl |= F_VIRTUAL,
                    _ => {}
                }
                if specifier(s) && !matches!(s, "class" | "struct" | "enum" | "union") {
                    i += 1;
                    continue;
                }
            } else if t.is(b'[') && i + 1 < p.len() && p[i + 1].is(b'[') {
                while i < p.len() && !(p[i].is(b']') && i + 1 < p.len() && p[i + 1].is(b']')) {
                    i += 1;
                }
                i += 2;
                continue;
            } else if t.t == T::Block || t.is(b'}') {
                i += 1;
                continue;
            }
            break;
        }
        (i.min(p.len()), fl, tp)
    }

    fn paren_end(&self, i: usize) -> usize {
        let mut d = 0;
        for k in i..self.pend.len() {
            if self.pend[k].is(b'(') {
                d += 1
            } else if self.pend[k].is(b')') {
                d -= 1;
                if d == 0 {
                    return k + 1;
                }
            }
        }
        self.pend.len()
    }
    fn angle_end(&self, i: usize) -> usize {
        let mut d = 0;
        let mut par = 0;
        for k in i..self.pend.len() {
            match self.pend[k].t {
                T::P(b'(') => par += 1,
                T::P(b')') => par -= 1,
                T::P(b'<') if par == 0 => d += 1,
                T::P(b'>') if par == 0 => {
                    d -= 1;
                    if d == 0 {
                        return k + 1;
                    }
                }
                _ => {}
            }
        }
        self.pend.len()
    }

    /// Índice del '(' de parámetros si la declaración es una función.
    fn fn_paren(&self, st: usize) -> Option<usize> {
        let p = &self.pend;
        let mut k = st;
        let mut brack = 0;
        while k < p.len() {
            match p[k].t {
                T::P(b'=') => return None,
                T::P(b'[') => brack += 1,
                T::P(b']') => brack -= 1,
                T::Ident => {
                    let s = p[k].text(self.src);
                    if s == "operator" {
                        // operator(), operator<, operator bool, ...
                        let mut j = k + 1;
                        if j + 1 < p.len() && p[j].is(b'(') && p[j + 1].is(b')') {
                            j += 2;
                        }
                        while j < p.len() && !p[j].is(b'(') {
                            j += 1;
                        }
                        return if j < p.len() { Some(j) } else { None };
                    }
                    if matches!(s, "decltype" | "alignas" | "__declspec" | "noexcept" | "requires") && k + 1 < p.len() && p[k + 1].is(b'(') {
                        k = self.paren_end(k + 1);
                        continue;
                    }
                    if k + 1 < p.len() && p[k + 1].is(b'<') {
                        let e = self.angle_end(k + 1);
                        if e < p.len() {
                            if p[e].is(b'(') {
                                return Some(e); // especialización: Foo<int>(...)
                            }
                            k = e;
                            continue;
                        }
                    }
                }
                T::P(b'(') if brack == 0 => {
                    return if k > st && p[k - 1].t == T::Ident { Some(k) } else { None };
                }
                _ => {}
            }
            k += 1;
        }
        None
    }

    fn join(&self, a: usize, b: usize, tp: &[&str]) -> String {
        join_type(self.src, &self.pend[a.min(b)..b], tp)
    }

    fn add(&mut self, tok: Tok, cont: Span, ty: &str, kind: u8, flags: u16, end: u32, np: u8, name: Option<&str>) -> usize {
        let nm = self.out.put(name.unwrap_or(tok.text(self.src)));
        let ty = self.out.put(ty);
        let access = self.scopes.last().filter(|s| s.class).map(|s| s.access).unwrap_or(0);
        self.out.syms.push(PSym { name: nm, cont, ty, line: tok.line, end, col: tok.col, flags: flags | self.base | access, kind, np });
        self.out.syms.len() - 1
    }

    fn scope_name(&self) -> Span {
        self.scopes.last().map(|s| s.name).unwrap_or((0, 0))
    }
    fn in_class(&self) -> bool {
        self.scopes.last().map(|s| s.class).unwrap_or(false)
    }

    fn function(&mut self, st: usize, par: usize, mut fl: u16, tp: &[&str], body: bool) -> Option<usize> {
        let p = &self.pend;
        // nombre
        let mut j = par - 1;
        let mut opname = None;
        if let Some(o) = (st..par).find(|k| self.tx(*k) == "operator") {
            let mut s = String::from("operator");
            for k in o + 1..par {
                if p[k].t == T::Ident && k == o + 1 {
                    s.push(' ');
                }
                s.push_str(self.tx(k));
            }
            opname = Some(s);
            j = o;
        } else if p[j].is(b'>') {
            // Foo<int>(...)
            let mut d = 0;
            loop {
                if p[j].is(b'>') {
                    d += 1
                }
                if p[j].is(b'<') {
                    d -= 1
                }
                if d == 0 || j <= st {
                    break;
                }
                j -= 1;
            }
            if j <= st {
                return None;
            }
            j -= 1;
        }
        let name_i = j;
        if p[name_i].t != T::Ident {
            return None;
        }
        let nm = self.tx(name_i);
        if matches!(nm, "if" | "while" | "for" | "switch" | "return" | "sizeof" | "static_assert" | "defined" | "else" | "do" | "case") {
            return None;
        }
        let mut dtor = false;
        let mut start = name_i;
        if start > st && p[start - 1].is(b'~') {
            dtor = true;
            start -= 1;
        }
        let mut qual: Option<usize> = None;
        while start >= st + 2 && p[start - 1].t == T::Scope {
            let mut q = start - 2;
            if p[q].is(b'>') {
                let mut d = 0;
                while q > st {
                    if p[q].is(b'>') {
                        d += 1
                    }
                    if p[q].is(b'<') {
                        d -= 1
                    }
                    if d == 0 {
                        break;
                    }
                    q -= 1;
                }
                if q == st {
                    break;
                }
                q -= 1;
            }
            if p[q].t != T::Ident {
                break;
            }
            if qual.is_none() {
                qual = Some(q);
            }
            start = q;
        }
        if start > st && p[start - 1].t == T::Scope {
            start -= 1;
        }
        let ty = self.join(st, start, tp);
        if ty.is_empty() && !dtor && opname.is_none() {
            let ok = match qual {
                Some(_) => true,
                None => self.in_class() && self.out.str(self.scope_name()) == nm,
            };
            if !ok {
                return None;
            }
        }
        // `FVector A(1, 2);` es una variable
        let e = self.paren_end(par);
        if !self.in_class() && !body && qual.is_none() && par + 1 < p.len() && (matches!(p[par + 1].t, T::Num | T::Str) || self.tx(par + 1) == "TEXT") {
            let tok = p[name_i];
            return Some(self.add(tok, self.scope_name(), &ty, K_VARIABLE, fl, tok.line, 0, None));
        }
        // parámetros
        let mut np = 0u8;
        let mut d = 0;
        let mut any = false;
        for k in par..e {
            match p[k].t {
                T::P(b'(') | T::P(b'<') | T::P(b'[') => d += 1,
                T::P(b')') | T::P(b'>') | T::P(b']') => d -= 1,
                T::P(b',') if d == 1 => np = np.saturating_add(1),
                _ => any = true,
            }
        }
        if any && !(e - par == 3 && self.tx(par + 1) == "void") {
            np = np.saturating_add(1);
        }
        for k in e..p.len() {
            match self.tx(k) {
                "const" => fl |= F_CONST,
                "override" | "final" => fl |= F_OVERRIDE,
                ":" => break,
                _ => {}
            }
        }
        if body {
            fl |= F_BODY;
        }
        let tok = p[name_i];
        let class = self.in_class();
        let (cont, kind) = match qual {
            Some(q) => {
                fl |= F_OUTOFLINE;
                let s = self.tx(q);
                (self.out.put(s), K_METHOD)
            }
            None => (self.scope_name(), if class { K_METHOD } else { K_FUNCTION }),
        };
        let name = opname.or(if dtor { Some(format!("~{nm}")) } else { None });
        Some(self.add(tok, cont, &ty, kind, fl, tok.line, np, name.as_deref()))
    }

    fn variables(&mut self, st: usize, fl: u16, tp: &[&str]) {
        let p = &self.pend;
        let n = p.len();
        let mut k = st;
        let mut ty_end = None;
        let mut names: Vec<usize> = vec![];
        let mut last: Option<usize> = None;
        let mut in_init = false;
        let mut cond = 0;
        while k <= n {
            let end = k == n;
            let t = if end { T::P(b',') } else { p[k].t };
            match t {
                T::Ident if !in_init => {
                    if k + 1 < n && p[k + 1].is(b'<') && names.is_empty() {
                        k = self.angle_end(k + 1);
                        last = None;
                        continue;
                    }
                    last = Some(k);
                }
                T::P(b'(') => {
                    if !in_init {
                        return; // punteros a función y similares
                    }
                    k = self.paren_end(k);
                    continue;
                }
                T::P(b'?') => cond += 1,
                T::P(b'=') | T::P(b'[') | T::P(b':') | T::Block | T::P(b',') => {
                    if !in_init {
                        match last {
                            Some(l) => {
                                if names.is_empty() {
                                    ty_end = Some(l);
                                }
                                names.push(l);
                            }
                            None => return,
                        }
                    }
                    in_init = !matches!(t, T::P(b','));
                    last = None;
                }
                T::P(b'<') if in_init => {
                    // `= TArray<A, B>()`: evitar cortar por la coma
                    let e = self.angle_end(k);
                    if e < n && k > 0 && p[k - 1].t == T::Ident {
                        k = e;
                        continue;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let _ = cond;
        let Some(te) = ty_end else { return };
        if te <= st {
            return;
        }
        if te >= 1 && p[te - 1].t == T::Scope {
            // definición de miembro estático: int AFoo::Bar = 1;
            if te >= st + 3 {
                let ty = self.join(st, te - 2, tp);
                let c = self.out.put(p[te - 2].text(self.src));
                let tok = p[te];
                if !ty.is_empty() {
                    self.add(tok, c, &ty, K_FIELD, fl | F_OUTOFLINE | F_BODY, tok.line, 0, None);
                }
            }
            return;
        }
        let ty = self.join(st, te, tp);
        if ty.is_empty() || matches!(self.tx(st), "return" | "goto" | "delete" | "new" | "throw" | "else" | "case" | "break") {
            return;
        }
        let kind = if self.in_class() { K_FIELD } else { K_VARIABLE };
        let toks: Vec<Tok> = names.iter().map(|i| self.pend[*i]).collect();
        for tok in toks {
            let end = self.lx.line;
            self.add(tok, self.scope_name(), &ty, kind, fl, end, 0, None);
        }
    }

    /// Procesa la sentencia pendiente terminada en ';'
    fn statement(&mut self, _b: bool, line: u32) {
        if self.pend.is_empty() {
            return;
        }
        let (st, fl, tp) = self.prefix();
        if st >= self.pend.len() {
            return;
        }
        let first = self.tx(st);
        if self.pend[st].t != T::Ident && self.pend[st].t != T::Scope && !self.pend[st].is(b'~') {
            return;
        }
        match first {
            "friend" | "public" | "private" | "protected" | "static_assert" | "return" | "asm" => return,
            "using" => {
                if self.tx(st + 1) == "namespace" {
                    return;
                }
                if let Some(eq) = (st..self.pend.len()).find(|k| self.pend[*k].is(b'=')) {
                    if eq > st + 1 && self.pend[st + 1].t == T::Ident {
                        let ty = self.join(eq + 1, self.pend.len(), &[]);
                        let tok = self.pend[st + 1];
                        self.add(tok, self.scope_name(), &ty, K_TYPEDEF, fl, line, 0, None);
                    }
                }
                return;
            }
            "typedef" => {
                let l = self.pend.len() - 1;
                if self.pend[l].t == T::Ident && l > st + 1 {
                    let ty = self.join(st + 1, l, &[]);
                    let tok = self.pend[l];
                    self.add(tok, self.scope_name(), &ty, K_TYPEDEF, fl, line, 0, None);
                }
                return;
            }
            "class" | "struct" | "enum" | "union" => {
                // declaración adelantada (`class UFoo;`) o variable (`class UFoo* X;`)
                let l = self.pend.len();
                let simple = (st + 1..l).all(|k| self.pend[k].t == T::Ident || self.pend[k].t == T::Scope || self.pend[k].is(b':'));
                let idents = (st + 1..l).filter(|k| self.pend[*k].t == T::Ident && !specifier(self.tx(*k))).count();
                if simple && (idents < 2 || first == "enum") {
                    return;
                }
            }
            _ => {}
        }
        // Macros declarativas
        if macro_like(first) && st + 1 < self.pend.len() && self.pend[st + 1].is(b'(') {
            self.decl_macro(st, fl, line);
            return;
        }
        if let Some(par) = self.fn_paren(st) {
            self.function(st, par, fl, &tp, false);
            return;
        }
        self.variables(st, fl, &tp);
    }

    fn decl_macro(&mut self, st: usize, fl: u16, line: u32) {
        let m = self.tx(st);
        let e = self.paren_end(st + 1);
        let args: Vec<usize> = {
            let mut v = vec![st + 2];
            let mut d = 0;
            for k in st + 1..e {
                match self.pend[k].t {
                    T::P(b'(') | T::P(b'<') => d += 1,
                    T::P(b')') | T::P(b'>') => d -= 1,
                    T::P(b',') if d == 1 => v.push(k + 1),
                    _ => {}
                }
            }
            v
        };
        let (idx, kind) = if m.contains("DELEGATE") && m.starts_with("DECLARE_") {
            let ix = if m.contains("RetVal") || m.starts_with("DECLARE_EVENT") || m.contains("_EVENT") { 1 } else { 0 };
            (ix, K_DELEGATE)
        } else if m.starts_with("DECLARE_EVENT") {
            (1, K_DELEGATE)
        } else if m.contains("LOG_CATEGORY") {
            (0, K_VARIABLE)
        } else if m.contains("GAMEPLAY_TAG") {
            (0, K_VARIABLE)
        } else {
            return;
        };
        let Some(&a) = args.get(idx) else { return };
        // el nombre es el último identificador del argumento
        let mut k = a;
        let mut name = None;
        while k < e && !self.pend[k].is(b',') && !self.pend[k].is(b')') {
            if self.pend[k].t == T::Ident {
                name = Some(k);
            }
            k += 1;
        }
        if let Some(n) = name {
            let tok = self.pend[n];
            let m = m.to_string();
            self.add(tok, self.scope_name(), &m, kind, fl | F_BODY, line, 0, None);
        }
    }

    fn push_scope(&mut self, name: Span, class: bool, access: u16, sym: usize) {
        self.scopes.push(ScopeS { name, class, access, sym });
        self.pend.clear();
    }

    fn open_brace(&mut self, brace: Tok) {
        let (st, fl, tp) = self.prefix();
        let n = self.pend.len();
        if st >= n {
            if n == 0 {
                self.push_scope(self.scope_name(), self.in_class(), 0, usize::MAX);
            } else {
                self.skip_block();
                self.pend.clear();
            }
            return;
        }
        let first = self.tx(st);
        // extern "C" {
        if self.pend[st].t == T::Str {
            if n == st + 1 {
                self.push_scope((0, 0), false, 0, usize::MAX);
                return;
            }
        }
        match first {
            "namespace" => {
                let toks: Vec<Tok> = (st + 1..n).filter(|k| self.pend[*k].t == T::Ident && self.tx(*k) != "inline").map(|k| self.pend[k]).collect();
                let mut idx = usize::MAX;
                let mut nm = self.scope_name();
                for tok in toks {
                    idx = self.add(tok, nm, "", K_NAMESPACE, fl | F_BODY, tok.line, 0, None);
                    nm = self.out.syms[idx].name;
                }
                self.push_scope(nm, false, 0, idx);
                return;
            }
            "enum" => {
                self.enumeration(st, fl);
                return;
            }
            "class" | "struct" | "union" => {
                // class [macros] [API] Nombre [<...>] [final] [: bases] {
                let mut k = st + 1;
                let mut name = None;
                while k < n {
                    match self.pend[k].t {
                        T::Ident => {
                            let s = self.tx(k);
                            if k + 1 < n && self.pend[k + 1].is(b'(') {
                                k = self.paren_end(k + 1);
                                continue;
                            }
                            if s != "final" && !specifier(s) {
                                name = Some(k);
                            }
                        }
                        T::P(b'<') => {
                            k = self.angle_end(k);
                            continue;
                        }
                        T::P(b':') => break,
                        T::Scope => {}
                        T::P(b'[') | T::P(b']') => {}
                        _ => {
                            // `struct FFoo* Bar() {` -> función
                            name = None;
                            break;
                        }
                    }
                    k += 1;
                }
                if k < n && !self.pend[k].is(b':') || self.fn_paren(st + 1).map(|p| p < k).unwrap_or(false) && name.is_none() {
                    // cae a función
                } else {
                    let mut bases = String::new();
                    if k < n {
                        let mut a = k + 1;
                        let mut d = 0;
                        for q in k + 1..=n {
                            let sep = q == n || (self.pend[q].is(b',') && d == 0);
                            if q < n {
                                if self.pend[q].is(b'<') || self.pend[q].is(b'(') {
                                    d += 1
                                }
                                if self.pend[q].is(b'>') || self.pend[q].is(b')') {
                                    d -= 1
                                }
                            }
                            if sep {
                                while a < q && matches!(self.tx(a), "public" | "private" | "protected" | "virtual") {
                                    a += 1;
                                }
                                let b = self.join(a, q, &[]);
                                if !b.is_empty() {
                                    if !bases.is_empty() {
                                        bases.push('|');
                                    }
                                    bases.push_str(&b);
                                }
                                a = q + 1;
                            }
                        }
                    }
                    let kind = if first == "class" { K_CLASS } else { K_STRUCT };
                    let access = if first == "class" { F_PRIVATE } else { 0 };
                    match name {
                        Some(nk) => {
                            let tok = self.pend[nk];
                            let ix = self.add(tok, self.scope_name(), &bases, kind, fl | F_BODY, tok.line, tp.len() as u8, None);
                            let nm = self.out.syms[ix].name;
                            self.push_scope(nm, true, access, ix);
                        }
                        None => {
                            // anónima: sus miembros pertenecen al contenedor
                            self.push_scope(self.scope_name(), self.in_class(), 0, usize::MAX);
                        }
                    }
                    return;
                }
            }
            _ => {}
        }
        if let Some(par) = self.fn_paren(st) {
            let e = self.paren_end(par);
            if e <= n {
                // lista de inicialización con llaves: `: A{1}, B(2) {`
                let mut depth = 0;
                let mut init = false;
                for k in e..n {
                    match self.pend[k].t {
                        T::P(b'(') => depth += 1,
                        T::P(b')') => depth -= 1,
                        T::P(b':') if depth == 0 => init = true,
                        _ => {}
                    }
                }
                if init {
                    let l = self.pend[n - 1];
                    if l.t == T::Ident || l.is(b'>') || depth > 0 {
                        self.skip_block();
                        self.pend.push(Tok { t: T::Block, ..brace });
                        return;
                    }
                }
                if depth > 0 {
                    self.skip_block();
                    self.pend.push(Tok { t: T::Block, ..brace });
                    return;
                }
                let s = self.function(st, par, fl, &tp, true);
                let end = self.skip_block();
                if let Some(s) = s {
                    self.out.syms[s].end = end;
                }
                self.pend.clear();
                return;
            } else {
                // llaves dentro de los paréntesis: valor por defecto `= {}`
                self.skip_block();
                self.pend.push(Tok { t: T::Block, ..brace });
                return;
            }
        }
        // inicializador de variable: `int A[] = { ... };` o `FVector X{0};`
        self.skip_block();
        let has_open_paren = {
            let mut d = 0;
            for t in &self.pend {
                if t.is(b'(') {
                    d += 1
                } else if t.is(b')') {
                    d -= 1
                }
            }
            d > 0
        };
        let is_init = has_open_paren || (st..n).any(|k| self.pend[k].is(b'=')) || (n - st >= 2 && self.pend[n - 1].t == T::Ident);
        if is_init {
            self.pend.push(Tok { t: T::Block, ..brace });
        } else {
            self.pend.clear();
        }
    }

    fn enumeration(&mut self, st: usize, fl: u16) {
        let n = self.pend.len();
        let mut name = None;
        for k in st + 1..n {
            if self.pend[k].is(b':') {
                break;
            }
            if self.pend[k].t == T::Ident && !specifier(self.tx(k)) {
                name = Some(self.pend[k]);
            }
        }
        let mut ix = usize::MAX;
        let mut cont = self.scope_name();
        if let Some(t) = name {
            ix = self.add(t, cont, "", K_ENUM, fl | F_BODY, t.line, 0, None);
            cont = self.out.syms[ix].name;
        }
        let ty = name.map(|t| t.text(self.src)).unwrap_or("");
        let mut depth = 0;
        let mut expect = true;
        loop {
            let t = self.lx.next();
            match t.t {
                T::Eof => break,
                T::P(b'#') => {
                    // no toca scopes: basta con balancear la pila de condicionales
                    let w = self.lx.directive_word();
                    match w {
                        "if" | "ifdef" | "ifndef" => self.conds.push(Cond { scopes: self.scopes.clone(), pend: vec![] }),
                        "endif" => {
                            self.conds.pop();
                        }
                        _ => {}
                    }
                    self.lx.directive_end();
                }
                T::P(b'(') | T::P(b'{') => depth += 1,
                T::P(b')') => depth -= 1,
                T::P(b'}') => {
                    if depth == 0 {
                        if ix != usize::MAX {
                            self.out.syms[ix].end = t.line;
                        }
                        break;
                    }
                    depth -= 1;
                }
                T::P(b',') if depth == 0 => expect = true,
                T::Ident if expect && depth == 0 => {
                    self.add(t, cont, ty, K_ENUMERATOR, F_BODY, t.line, 0, None);
                    expect = false;
                }
                _ => {}
            }
        }
        self.pend.clear();
    }
}

/// Une tokens de tipo de forma normalizada, quitando especificadores.
pub fn join_type(src: &str, toks: &[Tok], tp: &[&str]) -> String {
    let mut s = String::new();
    let mut k = 0;
    while k < toks.len() {
        let t = toks[k];
        let x = t.text(src);
        if t.t == T::Ident {
            if specifier(x) {
                k += 1;
                continue;
            }
            if (macro_like(x)) && k + 1 < toks.len() && toks[k + 1].is(b'(') {
                let mut d = 0;
                k += 1;
                while k < toks.len() {
                    if toks[k].is(b'(') {
                        d += 1
                    }
                    if toks[k].is(b')') {
                        d -= 1
                    }
                    k += 1;
                    if d == 0 {
                        break;
                    }
                }
                continue;
            }
            if s.as_bytes().last().map(|c| is_id(*c) || *c == b'>' || *c == b'*' || *c == b'&').unwrap_or(false) {
                s.push(' ');
            }
            if let Some(p) = tp.iter().position(|p| *p == x) {
                s.push('$');
                s.push((b'0' + (p.min(9)) as u8) as char);
            } else {
                s.push_str(x);
            }
        } else if t.is(b',') {
            s.push_str(", ");
        } else if t.t != T::Block {
            s.push_str(x);
        }
        k += 1;
    }
    s
}
