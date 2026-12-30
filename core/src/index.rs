//! Índice compacto de símbolos. Se guarda en disco y se abre con mmap: abrir el del motor es instantáneo.

use crate::parser::*;
use bytemuck::{Pod, Zeroable};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

/// Cambiar cuando cambie el formato o el analizador, para invalidar cachés.
const VERSION: u64 = 0x464f524a_0005;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Sym {
    pub name: u32,
    pub cont: u32,
    pub ty: u32,
    pub file: u32,
    pub line: u32,
    pub end: u32,
    pub col: u16,
    pub flags: u16,
    pub kind: u8,
    pub np: u8,
    pub pad: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Header {
    version: u64,
    sig: u64,
    nstr: u64,
    strbytes: u64,
    nsym: u64,
    nfile: u64,
}

enum Store {
    Owned { off: Vec<u32>, data: Vec<u8>, syms: Vec<Sym>, by_cont: Vec<u32>, files: Vec<u32> },
    Mapped { map: memmap2::Mmap, h: Header },
}

pub struct Index {
    store: Store,
    pub sig: u64,
    /// nombre de archivo en minúsculas -> ids de archivo
    by_file: HashMap<String, Vec<u32>, rustc_hash::FxBuildHasher>,
}

fn al8(n: usize) -> usize {
    (n + 7) & !7
}

impl Index {
    pub fn empty() -> Self {
        Self::build(vec![], 0)
    }

    pub fn build(files: Vec<(String, FileSyms)>, sig: u64) -> Self {
        let mut ids: FxHashMap<&str, u32> = FxHashMap::default();
        let mut strs: Vec<&str> = vec![""];
        ids.insert("", 0);
        let total: usize = files.iter().map(|f| f.1.syms.len()).sum();
        let mut syms: Vec<Sym> = Vec::with_capacity(total);
        let mut fids = Vec::with_capacity(files.len());
        for (fi, (path, fs)) in files.iter().enumerate() {
            let mut id = |s| -> u32 {
                *ids.entry(s).or_insert_with(|| {
                    strs.push(s);
                    strs.len() as u32 - 1
                })
            };
            fids.push(id(path.as_str()));
            for s in &fs.syms {
                syms.push(Sym {
                    name: id(fs.str(s.name)),
                    cont: id(fs.str(s.cont)),
                    ty: id(fs.str(s.ty)),
                    file: fi as u32,
                    line: s.line,
                    end: s.end,
                    col: s.col.min(65535) as u16,
                    flags: s.flags,
                    kind: s.kind,
                    np: s.np,
                    pad: 0,
                });
            }
        }
        // Orden alfabético: el id de una cadena conserva el orden, así buscar es búsqueda binaria.
        let mut order: Vec<u32> = (0..strs.len() as u32).collect();
        order.par_sort_unstable_by(|a, b| strs[*a as usize].cmp(strs[*b as usize]));
        let mut remap = vec![0u32; strs.len()];
        let mut off = Vec::with_capacity(strs.len() + 1);
        let mut data = Vec::with_capacity(strs.iter().map(|s| s.len()).sum());
        for (new, old) in order.iter().enumerate() {
            remap[*old as usize] = new as u32;
            off.push(data.len() as u32);
            data.extend_from_slice(strs[*old as usize].as_bytes());
        }
        off.push(data.len() as u32);
        syms.par_iter_mut().for_each(|s| {
            s.name = remap[s.name as usize];
            s.cont = remap[s.cont as usize];
            s.ty = remap[s.ty as usize];
        });
        for f in fids.iter_mut() {
            *f = remap[*f as usize];
        }
        syms.par_sort_unstable_by_key(|s| (s.name, s.kind, s.file, s.line));
        let mut by_cont: Vec<u32> = (0..syms.len() as u32).collect();
        by_cont.par_sort_unstable_by_key(|i| (syms[*i as usize].cont, *i));
        let mut ix = Index { store: Store::Owned { off, data, syms, by_cont, files: fids }, sig, by_file: Default::default() };
        ix.map_files();
        ix
    }

    fn map_files(&mut self) {
        let mut m: HashMap<String, Vec<u32>, rustc_hash::FxBuildHasher> = Default::default();
        for i in 0..self.nfiles() as u32 {
            let p = self.path(i);
            let b = p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
            m.entry(b).or_default().push(i);
        }
        self.by_file = m;
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let Store::Owned { off, data, syms, by_cont, files } = &self.store else { return Ok(()) };
        let h = Header {
            version: VERSION,
            sig: self.sig,
            nstr: off.len() as u64,
            strbytes: data.len() as u64,
            nsym: syms.len() as u64,
            nfile: files.len() as u64,
        };
        let tmp = path.with_extension("tmp");
        {
            let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
            let mut w = |b: &[u8]| -> std::io::Result<()> {
                f.write_all(b)?;
                f.write_all(&[0u8; 8][..al8(b.len()) - b.len()])
            };
            w(bytemuck::bytes_of(&h))?;
            w(bytemuck::cast_slice(off))?;
            w(data)?;
            w(bytemuck::cast_slice(syms))?;
            w(bytemuck::cast_slice(by_cont))?;
            w(bytemuck::cast_slice(files))?;
            f.flush()?;
        }
        std::fs::rename(&tmp, path)
    }

    pub fn load(path: &Path) -> Option<Self> {
        let f = std::fs::File::open(path).ok()?;
        // SAFETY: el archivo es de uso exclusivo de Forja y nunca se modifica en sitio (se escribe otro y se renombra).
        let map = unsafe { memmap2::Mmap::map(&f).ok()? };
        let hs = std::mem::size_of::<Header>();
        if map.len() < hs {
            return None;
        }
        let h: Header = *bytemuck::from_bytes(&map[..hs]);
        if h.version != VERSION {
            return None;
        }
        let need = hs
            + al8(h.nstr as usize * 4)
            + al8(h.strbytes as usize)
            + al8(h.nsym as usize * std::mem::size_of::<Sym>())
            + al8(h.nsym as usize * 4)
            + al8(h.nfile as usize * 4);
        if map.len() != need {
            return None;
        }
        let mut ix = Index { store: Store::Mapped { map, h }, sig: h.sig, by_file: Default::default() };
        ix.map_files();
        Some(ix)
    }

    fn seg(&self, n: usize) -> &[u8] {
        let Store::Mapped { map, h } = &self.store else { return &[] };
        let sz = [
            h.nstr as usize * 4,
            h.strbytes as usize,
            h.nsym as usize * std::mem::size_of::<Sym>(),
            h.nsym as usize * 4,
            h.nfile as usize * 4,
        ];
        let mut o = std::mem::size_of::<Header>();
        for s in &sz[..n] {
            o += al8(*s);
        }
        &map[o..o + sz[n]]
    }
    fn off(&self) -> &[u32] {
        match &self.store {
            Store::Owned { off, .. } => off,
            _ => bytemuck::cast_slice(self.seg(0)),
        }
    }
    fn data(&self) -> &[u8] {
        match &self.store {
            Store::Owned { data, .. } => data,
            _ => self.seg(1),
        }
    }
    pub fn syms(&self) -> &[Sym] {
        match &self.store {
            Store::Owned { syms, .. } => syms,
            _ => bytemuck::cast_slice(self.seg(2)),
        }
    }
    fn by_cont(&self) -> &[u32] {
        match &self.store {
            Store::Owned { by_cont, .. } => by_cont,
            _ => bytemuck::cast_slice(self.seg(3)),
        }
    }
    fn files(&self) -> &[u32] {
        match &self.store {
            Store::Owned { files, .. } => files,
            _ => bytemuck::cast_slice(self.seg(4)),
        }
    }

    pub fn str(&self, id: u32) -> &str {
        let o = self.off();
        let (Some(a), Some(b)) = (o.get(id as usize), o.get(id as usize + 1)) else { return "" };
        self.data().get(*a as usize..*b as usize).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("")
    }
    pub fn nfiles(&self) -> usize {
        self.files().len()
    }
    pub fn path(&self, f: u32) -> &str {
        self.files().get(f as usize).map(|i| self.str(*i)).unwrap_or("")
    }
    pub fn files_named(&self, base: &str) -> &[u32] {
        self.by_file.get(&base.to_ascii_lowercase()).map(|v| v.as_slice()).unwrap_or(&[])
    }

    fn lower_bound(&self, s: &str) -> u32 {
        let n = self.off().len().saturating_sub(1);
        let (mut a, mut b) = (0usize, n);
        while a < b {
            let m = (a + b) / 2;
            if self.str(m as u32) < s {
                a = m + 1
            } else {
                b = m
            }
        }
        a as u32
    }
    pub fn id(&self, s: &str) -> Option<u32> {
        let i = self.lower_bound(s);
        ((i as usize) + 1 < self.off().len() && self.str(i) == s).then_some(i)
    }
    /// Todos los símbolos con ese nombre exacto.
    pub fn named(&self, s: &str) -> &[Sym] {
        let Some(id) = self.id(s) else { return &[] };
        let v = self.syms();
        let a = v.partition_point(|x| x.name < id);
        let b = v.partition_point(|x| x.name <= id);
        &v[a..b]
    }
    pub fn members<'a>(&'a self, cont: &str) -> impl Iterator<Item = &'a Sym> + 'a {
        let bc = self.by_cont();
        let v = self.syms();
        let (a, b) = match self.id(cont) {
            Some(id) if !cont.is_empty() => {
                (bc.partition_point(|i| v[*i as usize].cont < id), bc.partition_point(|i| v[*i as usize].cont <= id))
            }
            _ => (0, 0),
        };
        bc[a..b].iter().map(move |i| &v[*i as usize])
    }
    pub fn member<'a>(&'a self, cont: &str, name: &str) -> Vec<&'a Sym> {
        let Some(c) = self.id(cont) else { return vec![] };
        self.named(name).iter().filter(|s| s.cont == c).collect()
    }
    /// Símbolos cuyo nombre empieza por `p` (distingue mayúsculas).
    pub fn prefixed(&self, p: &str) -> &[Sym] {
        let a = self.lower_bound(p);
        let mut hi = p.to_string();
        hi.push('\u{10ffff}');
        let b = self.lower_bound(&hi);
        let v = self.syms();
        &v[v.partition_point(|x| x.name < a)..v.partition_point(|x| x.name < b)]
    }

    /// Búsqueda difusa por nombre. Devuelve (puntuación, símbolo).
    pub fn fuzzy(&self, q: &str, limit: usize, filter: impl Fn(&Sym) -> bool + Sync) -> Vec<(i32, Sym)> {
        let q = q.as_bytes().to_ascii_lowercase();
        let v = self.syms();
        let mut r: Vec<(i32, Sym)> = v
            .par_chunks(16384)
            .flat_map_iter(|c| {
                let mut out: Vec<(i32, Sym)> = vec![];
                let mut last = (u32::MAX, None);
                for s in c {
                    if s.name != last.0 {
                        last = (s.name, score(&q, self.str(s.name).as_bytes()));
                    }
                    if let Some(sc) = last.1 {
                        if filter(s) {
                            out.push((sc, *s));
                        }
                    }
                }
                if out.len() > limit * 4 {
                    out.sort_unstable_by_key(|x| -x.0);
                    out.truncate(limit * 4);
                }
                out
            })
            .collect();
        r.sort_by_key(|x| (-x.0, x.1.kind));
        r.truncate(limit * 4);
        r
    }
}

/// Coincidencia de subsecuencia con premio a prefijos, límites de palabra y nombres cortos.
pub fn score(q: &[u8], s: &[u8]) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    if q.len() > s.len() {
        return None;
    }
    // subcadena exacta
    let mut best = None;
    'o: for i in 0..=s.len() - q.len() {
        if s[i].to_ascii_lowercase() != q[0] {
            continue;
        }
        for k in 1..q.len() {
            if s[i + k].to_ascii_lowercase() != q[k] {
                continue 'o;
            }
        }
        let boundary = i == 0 || s[i].is_ascii_uppercase() || !s[i - 1].is_ascii_alphanumeric();
        let ue = i == 1 && s[0].is_ascii_uppercase(); // "actor" -> AActor
        let mut v = 1000 - (s.len() - q.len()) as i32 * 2;
        if i == 0 {
            v += 400
        } else if ue {
            v += 390
        } else if boundary {
            v += 150
        }
        if s.len() == q.len() || (ue && s.len() == q.len() + 1) {
            v += 600
        }
        best = Some(best.unwrap_or(i32::MIN).max(v));
        if i == 0 {
            break;
        }
    }
    if best.is_some() {
        return best;
    }
    if q.len() < 3 {
        return None;
    }
    let mut k = 0;
    let mut v = 200 - s.len() as i32;
    let mut prev = usize::MAX;
    for (i, c) in s.iter().enumerate() {
        if k < q.len() && c.to_ascii_lowercase() == q[k] {
            if i == 0 || c.is_ascii_uppercase() || !s[i - 1].is_ascii_alphanumeric() {
                v += 25
            }
            if prev != usize::MAX && prev + 1 == i {
                v += 12
            } else if prev != usize::MAX {
                v -= 4
            }
            prev = i;
            k += 1;
        }
    }
    (k == q.len() && v > 150).then_some(v)
}

pub struct FileMeta {
    pub path: String,
    pub mtime: u64,
    pub size: u64,
}

pub fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    s.strip_prefix("//?/").map(|x| x.to_string()).unwrap_or(s)
}

pub fn is_code(n: &str) -> bool {
    let e = n.rsplit('.').next().unwrap_or("");
    matches!(e, "h" | "cpp" | "inl" | "hpp" | "cc" | "c" | "ipp") && !n.ends_with(".gen.cpp") && !n.ends_with(".generated.h")
}

/// Recorre carpetas en paralelo recogiendo archivos de código.
pub fn walk(root: &Path, engine: bool) -> Vec<FileMeta> {
    fn go(d: PathBuf, engine: bool) -> Vec<FileMeta> {
        let Ok(rd) = std::fs::read_dir(&d) else { return vec![] };
        let mut dirs = vec![];
        let mut out = vec![];
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let n = e.file_name();
            let n = n.to_string_lossy();
            if ft.is_dir() {
                let skip = matches!(
                    &*n,
                    "Intermediate" | "Binaries" | "Content" | "Saved" | "DerivedDataCache" | "Resources" | "Shaders" | "node_modules"
                ) || n.starts_with('.')
                    || (engine && matches!(&*n, "ThirdParty" | "Programs" | "Extras" | "Documentation" | "Config"));
                if !skip {
                    dirs.push(e.path());
                }
            } else if ft.is_file() && is_code(&n) {
                let Ok(m) = e.metadata() else { continue };
                let mt = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0);
                out.push(FileMeta { path: norm(&e.path()), mtime: mt, size: m.len() });
            }
        }
        out.extend(dirs.into_par_iter().flat_map_iter(|d| go(d, engine)).collect::<Vec<_>>());
        out
    }
    go(root.to_path_buf(), engine)
}

pub fn signature(files: &[FileMeta]) -> u64 {
    use std::hash::{Hash, Hasher};
    files.iter().fold(files.len() as u64, |a, f| {
        let mut h = rustc_hash::FxHasher::default();
        (&f.path, f.mtime, f.size).hash(&mut h);
        a.wrapping_add(h.finish())
    })
}

pub fn is_header(p: &str) -> bool {
    !(p.ends_with(".cpp") || p.ends_with(".cc") || p.ends_with(".c"))
}

pub fn parse_file(path: &str) -> FileSyms {
    match crate::text::read(Path::new(path)) {
        Ok(t) if t.text.len() < 12_000_000 => {
            // Un archivo patológico no debe tumbar todo el índice.
            std::panic::catch_unwind(|| parse(&t.text, is_header(path))).unwrap_or_default()
        }
        _ => FileSyms::default(),
    }
}

pub fn parse_all(files: &[FileMeta], progress: impl Fn(usize, usize) + Sync) -> Vec<(String, FileSyms)> {
    let done = AtomicUsize::new(0);
    let n = files.len();
    files
        .par_iter()
        .with_max_len(64)
        .map(|f| {
            let r = parse_file(&f.path);
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            if d % 1000 == 0 || d == n {
                progress(d, n);
            }
            (f.path.clone(), r)
        })
        .collect()
}
