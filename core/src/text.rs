//! Lectura y escritura conservando la codificación original.
use std::path::Path;

pub struct Text {
    pub text: String,
    pub enc: &'static str,
}

pub fn decode(b: Vec<u8>) -> Text {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Text { text: String::from_utf8_lossy(&b[3..]).into_owned(), enc: "utf8bom" };
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        return Text { text: String::from_utf16_lossy(&u), enc: if le { "utf16le" } else { "utf16be" } };
    }
    match String::from_utf8(b) {
        Ok(text) => Text { text, enc: "utf8" },
        Err(e) => Text { text: e.into_bytes().iter().map(|c| cp1252(*c)).collect(), enc: "cp1252" },
    }
}

const HI: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018,
    0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];
fn cp1252(c: u8) -> char {
    if (0x80..0xA0).contains(&c) {
        char::from_u32(HI[c as usize - 0x80] as u32).unwrap_or('?')
    } else {
        c as char
    }
}

pub fn read(p: &Path) -> std::io::Result<Text> {
    std::fs::read(p).map(decode)
}

pub fn encode(t: &str, enc: &str) -> Vec<u8> {
    match enc {
        "utf8bom" => [&[0xEF, 0xBB, 0xBF], t.as_bytes()].concat(),
        "utf16le" => [0xFF, 0xFE].into_iter().chain(t.encode_utf16().flat_map(|u| u.to_le_bytes())).collect(),
        "utf16be" => [0xFE, 0xFF].into_iter().chain(t.encode_utf16().flat_map(|u| u.to_be_bytes())).collect(),
        "cp1252" => {
            let mut v = Vec::with_capacity(t.len());
            for c in t.chars() {
                let u = c as u32;
                if u < 0x80 || (0xA0..0x100).contains(&u) {
                    v.push(u as u8)
                } else if let Some(i) = HI.iter().position(|h| *h as u32 == u) {
                    v.push(0x80 + i as u8)
                } else {
                    return t.as_bytes().to_vec(); // no representable: pasar a UTF-8
                }
            }
            v
        }
        _ => t.as_bytes().to_vec(),
    }
}
