//! Mide qué fracción de identificadores de un proyecto real resuelve cada consulta y cuánto tarda.
use forja_core::{index::*, parser::*, resolve::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = walk(a[1].as_ref(), false);
    let px = Index::build(parse_all(&f, |_, _| {}), 0);
    let e = if a.len() > 2 { walk(a[2].as_ref(), true) } else { vec![] };
    let ex = Index::build(parse_all(&e, |_, _| {}), 0);
    let (mut own, mut ok, mut miss, mut n) = (0, 0, std::collections::BTreeMap::<String, u32>::new(), 0u32);
    let t = std::time::Instant::now();
    for m in &f {
        let src = std::fs::read(&m.path).map(forja_core::text::decode).unwrap().text;
        let c = Ctx::new(&px, &ex, &m.path, &src);
        for t in c.toks.iter().filter(|t| t.t == T::Ident) {
            n += 1;
            let w = t.text(&src);
            // solo nombres que el proyecto declara: los demás son del motor
            if !px.named(w).iter().any(|s| s.kind != K_MACRO) { continue }
            own += 1;
            match c.find(t.line, t.col) { Found::None => *miss.entry(w.to_string()).or_default() += 1, _ => ok += 1 }
        }
    }
    println!("identificadores {n}, propios {own}, resueltos {ok} ({:.1}%), {:?}/consulta", ok as f64 * 100. / own as f64, t.elapsed() / own);
    let mut v: Vec<_> = miss.into_iter().collect();
    v.sort_by_key(|x| -(x.1 as i64));
    println!("{:?}", &v[..v.len().min(40)]);
}
