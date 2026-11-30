// descript.ion - per-folder description file, the feature the decompile proved is first-class
// in the original (its own strings: descript.ion, UseDescript.ion, FileDescription,
// "Sorts items by description.", "Edits the current image's description."). Our own reader/
// writer; format kept to the documented shape so files from other tools work:
//   one entry per line: FILENAME <whitespace> DESCRIPTION (CRLF or LF).
// Filenames are matched case-insensitively, like everything else on Windows. Encoding:
// strict UTF-8 first; if that fails the bytes decode as cp1252 - what era-appropriate writers
// emitted. Our writer emits cp1252 when fully representable, otherwise UTF-8, so plain-ASCII
// round trips are byte-stable and legacy files read back correctly.

use std::collections::HashMap;
use std::path::Path;

pub const FILE_NAME: &str = "descript.ion";

/// cp1252 -> unicode for the whole high half (byte 0x80..=0xFF): the 32 special slots first,
// then latin-1 identity from 0xA0 up; unmappable cp1252 slots are U+FFFD.
const CP1252_MAP: [char; 128] = ['\u{20AC}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{017D}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{017E}', '\u{0178}', '\u{FFFD}', '\u{00A0}', '\u{00A1}', '\u{00A2}', '\u{00A3}', '\u{00A4}', '\u{00A5}', '\u{00A6}', '\u{00A7}', '\u{00A8}', '\u{00A9}', '\u{00AA}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{00AF}', '\u{00B0}', '\u{00B1}', '\u{00B2}', '\u{00B3}', '\u{00B4}', '\u{00B5}', '\u{00B6}', '\u{00B7}', '\u{00B8}', '\u{00B9}', '\u{00BA}', '\u{00BB}', '\u{00BC}', '\u{00BD}', '\u{00BE}', '\u{00BF}', '\u{00C0}', '\u{00C1}', '\u{00C2}', '\u{00C3}', '\u{00C4}', '\u{00C5}', '\u{00C6}', '\u{00C7}', '\u{00C8}', '\u{00C9}', '\u{00CA}', '\u{00CB}', '\u{00CC}', '\u{00CD}', '\u{00CE}', '\u{00CF}', '\u{00D0}', '\u{00D1}', '\u{00D2}', '\u{00D3}', '\u{00D4}', '\u{00D5}', '\u{00D6}', '\u{00D7}', '\u{00D8}', '\u{00D9}', '\u{00DA}', '\u{00DB}', '\u{00DC}', '\u{00DD}', '\u{00DE}', '\u{00DF}', '\u{00E0}', '\u{00E1}', '\u{00E2}', '\u{00E3}', '\u{00E4}', '\u{00E5}', '\u{00E6}', '\u{00E7}', '\u{00E8}', '\u{00E9}', '\u{00EA}', '\u{00EB}', '\u{00EC}', '\u{00ED}', '\u{00EE}', '\u{00EF}', '\u{00F0}', '\u{00F1}', '\u{00F2}', '\u{00F3}', '\u{00F4}', '\u{00F5}', '\u{00F6}', '\u{00F7}', '\u{00F8}', '\u{00F9}', '\u{00FA}', '\u{00FB}', '\u{00FC}', '\u{00FD}', '\u{00FE}', '\u{00FF}'];

fn decode(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) { return s.to_string(); }
    bytes.iter().map(|&b| if b < 0x80 { (b as char).to_string() } else { CP1252_MAP[(b - 0x80) as usize].to_string() }).collect()
}

fn cp1252_index(ch: char) -> Option<usize> { CP1252_MAP.iter().position(|&c| c == ch) }

fn encode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if (ch as u32) < 0x80 { out.push(ch as u8); }
        else if let Some(i) = cp1252_index(ch) { out.push(0x80 + i as u8); }
        else { return s.as_bytes().to_vec(); } // not fully representable -> writer uses UTF-8
    }
    out
}

/// Read a folder's descript.ion into filename(lowercase) -> description; missing file = empty map.
pub fn load(dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(bytes) = std::fs::read(dir.join(FILE_NAME)) else { return map };
    for line in decode(&bytes).split(['\n', '\r']) {
        let line = line.trim_matches('\u{feff}');
        if line.is_empty() { continue; }
        let Some(pos) = line.find(|c: char| c == ' ' || c == '\t') else { continue };
        let name = &line[..pos];
        let desc = line[pos..].trim_start().to_string();
        if !name.is_empty() { map.insert(name.to_ascii_lowercase(), desc); }
    }
    map
}

/// Add/update/remove one entry and rewrite the file (sorted by filename, CRLF - the shape every
// tool in this lineage uses). An empty description removes the entry.
pub fn set(dir: &Path, filename: &str, description: &str) -> Result<(), String> {
    let mut entries: Vec<(String, String)> = load(dir).into_iter().collect();
    let key = filename.to_ascii_lowercase();
    entries.retain(|(n, _)| n != &key);
    if !description.is_empty() { entries.push((filename.to_string(), description.to_string())); }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let body: Vec<String> = entries.iter().map(|(n, d)| format!("{}  {}", n, d)).collect();
    let joined = body.join("\r\n");
    let joined = if joined.is_empty() { String::new() } else { joined + "\r\n" };
    std::fs::write(&dir.join(FILE_NAME), encode(&joined)).map_err(|e| format!("write {}: {}", FILE_NAME, e))
}

# [cfg(test)]
mod tests {
    use super::*;

    fn fixture(dir: &std::path::Path, bytes: &[u8]) { std::fs::write(dir.join(FILE_NAME), bytes).unwrap(); }

    #[test]
    fn descript_reader_writer_agree_on_documented_format() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures_descript");
        std::fs::create_dir_all(&dir).unwrap();

        // (a) our writer -> our reader, cp1252-representable text included
        set(&dir, "photo.jpg", "holiday caf\u{00e9}").unwrap();
        assert_eq!(load(&dir).get("photo.jpg").map(|s| s.as_str()), Some("holiday caf\u{00e9}"));

        // (b) a legacy cp1252 file (0xE9 is not valid UTF-8 alone) must decode, LF/CRLF both parse,
        //     multi-space padding, tab separator, empty description kept, case-insensitive lookup
        fixture(&dir, b"photo.jpg  caf\xe9 au lait\r\nOTHER.PNG  \r\nsmall   space padded\ntabbed\ttab value\n");
        let map = load(&dir);
        assert_eq!(map.get("photo.jpg").map(|s| s.as_str()), Some("caf\u{00e9} au lait"));
        assert_eq!(map.get("other.png").map(|s| s.as_str()), Some(""));
        assert_eq!(map.get("small").map(|s| s.as_str()), Some("space padded"));
        assert_eq!(map.get("tabbed").map(|s| s.as_str()), Some("tab value"));

        // (c) removal by empty description, and the file our writer emits is what our reader re-reads
        set(&dir, "photo.jpg", "").unwrap();
        assert!(!load(&dir).contains_key("photo.jpg"));
        set(&dir, "second.png", "keeps \u{00e9} accent").unwrap();
        let raw = std::fs::read(dir.join(FILE_NAME)).unwrap();
        let want = b"second.png  keeps \xe9 accent\r\n";
        assert!(raw.windows(want.len()).any(|w| w == want), "writer chose cp1252 as documented");

        // (d) not representable in cp1252 -> UTF-8 path, still round-trips through our reader
        set(&dir, "third.png", "ok \u{4e2d}").unwrap();
        assert_eq!(load(&dir).get("third.png").map(|s| s.as_str()), Some("ok \u{4e2d}"));

        std::fs::remove_dir_all(&dir).ok();
    }
}
