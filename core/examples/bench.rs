use forja_core::{index::*, parser::*};
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let f = walk(std::path::Path::new(&a[1]), false);
    println!("walk {} archivos {:?}", f.len(), t.elapsed());
    let t = Instant::now();
    let p = parse_all(&f, |_, _| {});
    println!("parse {:?}", t.elapsed());
    let t = Instant::now();
    let ix = Index::build(p, signature(&f));
    println!("build {:?} syms {}", t.elapsed(), ix.syms().len());
    let t = Instant::now();
    ix.save("/tmp/t.idx".as_ref()).unwrap();
    println!("save {:?} {} MB", t.elapsed(), std::fs::metadata("/tmp/t.idx").unwrap().len() >> 20);
    let t = Instant::now();
    let ix = Index::load("/tmp/t.idx".as_ref()).unwrap();
    println!("load {:?}", t.elapsed());
    for q in a.iter().skip(2) {
        let t = Instant::now();
        let r = ix.fuzzy(q, 5, |_| true);
        println!("fuzzy {q} {:?}", t.elapsed());
        for (sc, s) in r.iter().take(6) { println!("  {sc} k{} {} in {} : {} {}:{}-{}", s.kind, ix.str(s.name), ix.str(s.cont), ix.str(s.ty), ix.path(s.file), s.line, s.end) }
    }
    if a.len() == 2 {
        for s in ix.syms().iter() { println!("k{} {}::{} ty[{}] np{} fl{} {}:{}-{}", s.kind, ix.str(s.cont), ix.str(s.name), ix.str(s.ty), s.np, s.flags, ix.path(s.file).rsplit('/').next().unwrap(), s.line, s.end) }
    }
    let _ = K_CLASS;
}
