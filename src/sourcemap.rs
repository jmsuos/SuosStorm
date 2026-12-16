//! Source maps (versie 3): vertaalt posities in gegenereerde JavaScript (tsc, esbuild,
//! Vite, webpack, …) naar het originele bestand en terug. Gebruikt door de
//! JavaScript-debugger (`cdp.rs`) voor breakpoints en de stack.
//!
//! Alle regels en kolommen zijn hier 0-gebaseerd, zoals in de source map en in CDP.

use serde_json::Value;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seg {
    gen_col: u32,
    src: u32,
    line: u32,
    col: u32,
}

#[derive(Debug, Default)]
pub struct SourceMap {
    /// bronnen zoals ze in de map staan (na `sourceRoot`)
    pub sources: Vec<String>,
    /// per gegenereerde regel de segmenten met een bron, gesorteerd op kolom
    lines: Vec<Vec<Seg>>,
}

fn vlq_digit(c: u8) -> Option<i64> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    } as i64)
}

/// Decodeert één segment (lijst VLQ-getallen).
fn vlq(seg: &str) -> Option<Vec<i64>> {
    let mut out = Vec::new();
    let mut val: i64 = 0;
    let mut shift = 0;
    for &c in seg.as_bytes() {
        let d = vlq_digit(c)?;
        val += (d & 31) << shift;
        if d & 32 != 0 {
            shift += 5;
            if shift > 60 {
                return None;
            }
        } else {
            let neg = val & 1 == 1;
            let v = val >> 1;
            out.push(if neg { -v } else { v });
            val = 0;
            shift = 0;
        }
    }
    if shift != 0 {
        return None;
    }
    Some(out)
}

impl SourceMap {
    pub fn parse(json: &str) -> Result<SourceMap, String> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("ongeldige source map: {e}"))?;
        if v.get("sections").is_some() {
            return Err("source maps met secties worden niet ondersteund".into());
        }
        let root = v.get("sourceRoot").and_then(|r| r.as_str()).unwrap_or("");
        let sources: Vec<String> = v
            .get("sources")
            .and_then(|s| s.as_array())
            .map(|a| {
                a.iter()
                    .map(|s| {
                        let s = s.as_str().unwrap_or("");
                        if root.is_empty() || s.contains("://") || s.starts_with('/') {
                            s.to_string()
                        } else {
                            format!("{}/{s}", root.trim_end_matches('/'))
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mappings = v.get("mappings").and_then(|m| m.as_str()).unwrap_or("");
        let mut lines = Vec::new();
        let (mut src, mut line, mut col) = (0i64, 0i64, 0i64);
        for l in mappings.split(';') {
            let mut segs = Vec::new();
            let mut gen_col = 0i64;
            for s in l.split(',').filter(|s| !s.is_empty()) {
                let f = vlq(s).ok_or("ongeldige mappings")?;
                gen_col += f[0];
                if f.len() >= 4 {
                    src += f[1];
                    line += f[2];
                    col += f[3];
                    if gen_col >= 0 && src >= 0 && line >= 0 && col >= 0 {
                        segs.push(Seg { gen_col: gen_col as u32, src: src as u32, line: line as u32, col: col as u32 });
                    }
                }
            }
            segs.sort_by_key(|s| s.gen_col);
            lines.push(segs);
        }
        Ok(SourceMap { sources, lines })
    }

    /// Originele positie (bron-index, regel, kolom) voor een gegenereerde positie.
    pub fn original(&self, line: usize, col: usize) -> Option<(usize, usize, usize)> {
        let segs = self.lines.get(line)?;
        let s = segs.iter().rev().find(|s| s.gen_col as usize <= col).or(segs.first())?;
        Some((s.src as usize, s.line as usize, s.col as usize))
    }

    /// Gegenereerde posities (regel, kolom) voor een regel in bron `src`: per gegenereerde
    /// regel de eerste kolom. Valt de regel zelf niet in de map, dan de eerstvolgende regel
    /// (maximaal een paar regels verder), zoals debuggers dat doen.
    pub fn generated(&self, src: usize, line: usize) -> Vec<(usize, usize)> {
        for l in line..line + 4 {
            let mut out: Vec<(usize, usize)> = Vec::new();
            for (gl, segs) in self.lines.iter().enumerate() {
                if let Some(s) = segs.iter().find(|s| s.src as usize == src && s.line as usize == l) {
                    out.push((gl, s.gen_col as usize));
                }
            }
            if !out.is_empty() {
                // bij een bundel kan één regel op meerdere plekken staan; de eerste is meestal goed,
                // maar alle plekken een breakpoint geven is veiliger (bijv. na inlinen)
                out.truncate(8);
                return out;
            }
        }
        Vec::new()
    }
}

/// `sourceMappingURL` van een script: data-URL of adres relatief aan het script.
pub enum MapRef {
    Inline(String),
    Url(String),
}

pub fn map_ref(script_url: &str, map_url: &str) -> Option<MapRef> {
    let m = map_url.trim();
    if m.is_empty() {
        return None;
    }
    if let Some(rest) = m.strip_prefix("data:") {
        let (meta, data) = rest.split_once(',')?;
        let text = if meta.ends_with(";base64") {
            String::from_utf8(crate::debug::b64_decode(data)).ok()?
        } else {
            percent_decode(data)
        };
        return Some(MapRef::Inline(text));
    }
    Some(MapRef::Url(join_url(script_url, m)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // op bytes, niet op de &str: `%aé` zou midden in een teken knippen
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Relatief adres `rel` oplossen tegen `base` (URL of pad).
pub fn join_url(base: &str, rel: &str) -> String {
    if rel.contains("://") || rel.starts_with("data:") {
        return rel.to_string();
    }
    let (prefix, path) = match base.find("://") {
        Some(i) => {
            let after = &base[i + 3..];
            let slash = after.find('/').map(|j| i + 3 + j).unwrap_or(base.len());
            (&base[..slash], &base[slash..])
        }
        None => ("", base),
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    let joined = if rel.starts_with('/') {
        rel.to_string()
    } else {
        let dir = match path.rfind(['/', '\\']) {
            Some(i) => &path[..=i],
            None => "",
        };
        format!("{dir}{rel}")
    };
    // . en .. wegwerken
    let mut parts: Vec<&str> = Vec::new();
    let lead = joined.starts_with('/');
    for p in joined.split('/') {
        match p {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let body = parts.join("/");
    format!("{prefix}{}{body}", if lead || !prefix.is_empty() { "/" } else { "" })
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// Waar de JavaScript-debugger lokale bestanden zoekt.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    /// projectmap (voor `webpack://…/./src/x.ts`)
    pub project: Option<PathBuf>,
    /// map die de webserver op `/` serveert (browserdebuggen)
    pub web: Option<PathBuf>,
}

impl Roots {
    /// Lokaal pad voor een script- of bron-URL.
    pub fn to_local(&self, url: &str) -> PathBuf {
        let url = url.split(['?', '#']).next().unwrap_or(url);
        if url.starts_with("file://") {
            return crate::lsp::uri_to_path(url).unwrap_or_else(|| PathBuf::from(url));
        }
        for pre in ["webpack://", "vite://", "rollup://", "ng://"] {
            if let Some(rest) = url.strip_prefix(pre) {
                // webpack://<naam>/./src/x.ts  of  webpack:///./src/x.ts
                let rest = rest.trim_start_matches('/');
                let rest = match rest.find("/./") {
                    Some(i) => &rest[i + 3..],
                    None => rest.split_once('/').map(|x| x.1).unwrap_or(rest),
                };
                let base = self.project.clone().unwrap_or_default();
                return normalize(&base.join(rest));
            }
        }
        if let Some(i) = url.find("://") {
            if url.starts_with("http") {
                let path = url[i + 3..].split_once('/').map(|x| x.1).unwrap_or("");
                let path = percent_decode(path);
                if let Some(w) = self.web.as_ref().or(self.project.as_ref()) {
                    return normalize(&w.join(path));
                }
                return PathBuf::from(url);
            }
        }
        normalize(Path::new(url))
    }

    /// URL-patroon (regex) waarmee de browser dit lokale bestand laadt, als het onder de webmap valt.
    pub fn http_regex(&self, local: &Path) -> Option<String> {
        let web = self.web.as_ref()?;
        let rel = local.strip_prefix(web).ok()?;
        let rel = rel.to_string_lossy().replace('\\', "/");
        let mut esc = String::new();
        for c in rel.chars() {
            if "\\^$.|?*+()[]{}/".contains(c) {
                esc.push('\\');
            }
            if c == ' ' {
                esc.push_str("(?: |%20)");
                continue;
            }
            esc.push(c);
        }
        Some(format!("^https?://[^/]+/{esc}(?:[?#].*)?$"))
    }
}

/// Grootste source map die we inlezen.
const MAX_MAP: u64 = 64 << 20;

/// Leest een map-URL: bestand, of http(s) via een korte GET (lokale dev-server).
/// Het adres komt uit het script (dus van wie de pagina of het script maakte):
/// alleen gewone lokale bestanden en http(s), met een maximale grootte.
pub fn fetch(url: &str) -> Result<String, String> {
    if url.starts_with("file://") || !url.contains("://") {
        let p = if url.starts_with("file://") { crate::lsp::uri_to_path(url).unwrap_or_else(|| PathBuf::from(url)) } else { PathBuf::from(url) };
        if crate::project::is_network_path(&p) || url.starts_with("file:////") || url.starts_with("file://") && !url.starts_with("file:///") {
            return Err(format!("{}: source maps op een netwerkpad worden niet geladen", p.display()));
        }
        let meta = std::fs::metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        if !meta.is_file() || meta.len() > MAX_MAP {
            return Err(format!("{}: geen gewoon bestand of te groot", p.display()));
        }
        return std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()));
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let mut c = std::process::Command::new("curl");
        // -g: geen [1-999]-reeksen; alleen http(s), ook na een doorverwijzing
        c.args(["-s", "-f", "-g", "-L", "--proto", "=http,https", "--proto-redir", "=http,https", "--max-time", "5"])
            .args(["--max-filesize", &MAX_MAP.to_string(), url]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let out = c.output().map_err(|e| format!("curl: {e}"))?;
        if !out.status.success() {
            return Err(format!("{url} niet op te halen"));
        }
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Err(format!("onbekend adres {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_map_urls() {
        // geen paniek op een half %-teken voor een niet-ASCII-teken
        assert_eq!(percent_decode("%aé"), "%aé");
        assert_eq!(percent_decode("a%20b"), "a b");
        assert!(crate::project::is_network_path(Path::new(r"\\evil\share\x.map")));
        assert!(crate::project::is_network_path(Path::new("//evil/share/x.map")));
        assert!(!crate::project::is_network_path(Path::new("/home/a/x.map")));
        assert!(fetch("file:////evil.example/share/x.map").is_err());
        assert!(fetch("file://evil.example/share/x.map").is_err());
        #[cfg(unix)]
        assert!(fetch("/dev/zero").is_err());
    }

    #[test]
    fn vlq_decoding() {
        assert_eq!(vlq("AAAA"), Some(vec![0, 0, 0, 0]));
        assert_eq!(vlq("AACA"), Some(vec![0, 0, 1, 0]));
        assert_eq!(vlq("D"), Some(vec![-1]));
        assert_eq!(vlq("2HwBC"), Some(vec![123, 24, 1]));
        assert_eq!(vlq("g"), None);
    }

    /// Echte uitvoer van `tsc --sourceMap` voor:
    /// ```ts
    /// function groet(naam: string): string {
    ///   const tekst: string = "Hallo " + naam;
    ///   return tekst;
    /// }
    /// console.log(groet("wereld"));
    /// ```
    /// met `"use strict";` als extra eerste regel in de .js.
    const TSC: &str = r#"{"version":3,"file":"app.js","sourceRoot":"","sources":["../src/app.ts"],"names":[],"mappings":";AAAA,SAAS,KAAK,CAAC,IAAY;IACzB,MAAM,KAAK,GAAW,QAAQ,GAAG,IAAI,CAAC;IACtC,OAAO,KAAK,CAAC;AACf,CAAC;AACD,OAAO,CAAC,GAAG,CAAC,KAAK,CAAC,QAAQ,CAAC,CAAC,CAAC"}"#;

    #[test]
    fn tsc_map() {
        let m = SourceMap::parse(TSC).unwrap();
        assert_eq!(m.sources, vec!["../src/app.ts"]);
        // js-regel 2 (0-gebaseerd: 1) = ts-regel 0
        let orig = |l, c| m.original(l, c).map(|x| (x.0, x.1));
        assert_eq!(orig(1, 0), Some((0, 0)));
        assert_eq!(orig(2, 10), Some((0, 1)));
        assert_eq!(orig(3, 4), Some((0, 2)));
        assert_eq!(orig(5, 3), Some((0, 4)));
        // terug: ts-regel 2 (return) → js-regel 3
        assert_eq!(m.generated(0, 2), vec![(3, 4)]);
        assert_eq!(m.generated(0, 4), vec![(5, 0)]);
        // regel zonder code (bijv. na de laatste) → niets
        assert!(m.generated(0, 40).is_empty());
        assert!(m.original(0, 0).is_none());
    }

    #[test]
    fn urls_and_paths() {
        assert_eq!(join_url("file:///C:/p/dist/app.js", "app.js.map"), "file:///C:/p/dist/app.js.map");
        assert_eq!(join_url("http://localhost:5173/assets/index.js?v=1", "../maps/i.map"), "http://localhost:5173/maps/i.map");
        assert_eq!(join_url("http://localhost:5173/a.js", "/b.map"), "http://localhost:5173/b.map");
        assert_eq!(join_url("/p/dist/app.js", "../src/app.ts"), "/p/src/app.ts");
        let r = Roots { project: Some(PathBuf::from("/proj")), web: Some(PathBuf::from("/proj/public")) };
        assert_eq!(r.to_local("webpack://shop/./src/main.ts"), PathBuf::from("/proj/src/main.ts"));
        assert_eq!(r.to_local("webpack:///./src/x.js?abcd"), PathBuf::from("/proj/src/x.js"));
        assert_eq!(r.to_local("http://localhost:8000/js/app.js?v=3"), PathBuf::from("/proj/public/js/app.js"));
        assert_eq!(r.to_local("http://localhost:8000/mijn%20map/a.js"), PathBuf::from("/proj/public/mijn map/a.js"));
        let re = r.http_regex(Path::new("/proj/public/js/app.js")).unwrap();
        let rx = regex::Regex::new(&re).unwrap();
        assert!(rx.is_match("http://localhost:8000/js/app.js"));
        assert!(rx.is_match("https://dev.test/js/app.js?v=2"));
        assert!(!rx.is_match("http://localhost:8000/js/app.jsx"));
        assert!(r.http_regex(Path::new("/elders/a.js")).is_none());
        match map_ref("file:///x.js", "data:application/json;base64,eyJhIjoxfQ==") {
            Some(MapRef::Inline(t)) => assert_eq!(t, "{\"a\":1}"),
            _ => panic!(),
        }
        match map_ref("http://h/a/b.js", "b.js.map") {
            Some(MapRef::Url(u)) => assert_eq!(u, "http://h/a/b.js.map"),
            _ => panic!(),
        }
    }
}
