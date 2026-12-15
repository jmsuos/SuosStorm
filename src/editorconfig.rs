//! `.editorconfig` lezen (zie editorconfig.org): inspringing, regeleinden en witruimte per bestand.

use crate::project::glob_match;
use std::fs;
use std::path::Path;

/// Eigenschappen die voor één bestand gelden. `None` = niet ingesteld.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props {
    /// `indent_style`: tabs (`true`) of spaties
    pub tabs: Option<bool>,
    pub indent_size: Option<usize>,
    pub tab_width: Option<usize>,
    /// `end_of_line`: crlf (`true`) of lf
    pub crlf: Option<bool>,
    pub final_newline: Option<bool>,
    pub trim_trailing: Option<bool>,
}

impl Props {
    pub fn is_empty(&self) -> bool {
        *self == Props::default()
    }
    /// Breedte van één inspringniveau.
    pub fn indent(&self) -> Option<usize> {
        self.indent_size.or(self.tab_width).filter(|n| (1..=16).contains(n))
    }
}

/// Leest alle `.editorconfig`-bestanden vanaf de map van `path` omhoog (tot `root = true`).
/// Dichterbij gelegen bestanden en latere secties winnen.
pub fn for_file(path: &Path) -> Props {
    let mut files = Vec::new();
    let mut dir = path.parent();
    while let Some(d) = dir {
        if let Ok(t) = fs::read_to_string(d.join(".editorconfig")) {
            let root = is_root(&t);
            files.push((d.to_path_buf(), t));
            if root {
                break;
            }
        }
        dir = d.parent();
    }
    let mut props = Props::default();
    for (d, t) in files.iter().rev() {
        apply(&mut props, d, t, path);
    }
    props
}

fn is_root(text: &str) -> bool {
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            return false;
        }
        if let Some((k, v)) = l.split_once('=') {
            if k.trim().eq_ignore_ascii_case("root") && v.trim().eq_ignore_ascii_case("true") {
                return true;
            }
        }
    }
    false
}

/// Past de secties van één `.editorconfig` (in map `dir`) toe op `path`.
pub fn apply(props: &mut Props, dir: &Path, text: &str, path: &Path) {
    let Ok(rel) = path.strip_prefix(dir) else { return };
    let rel = rel.to_string_lossy().replace('\\', "/");
    let mut active = false;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            active = section_matches(&l[1..l.len() - 1], &rel);
            continue;
        }
        if !active {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let k = k.trim().to_ascii_lowercase();
        let v = v.trim().to_ascii_lowercase();
        let unset = v == "unset";
        let flag = |v: &str| match v {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
        match k.as_str() {
            "indent_style" => props.tabs = if unset { None } else { Some(v == "tab") },
            "indent_size" if v == "tab" => props.indent_size = None,
            "indent_size" => props.indent_size = v.parse().ok(),
            "tab_width" => props.tab_width = v.parse().ok(),
            "end_of_line" => props.crlf = if unset { None } else { Some(v == "crlf") },
            "insert_final_newline" => props.final_newline = flag(&v),
            "trim_trailing_whitespace" => props.trim_trailing = flag(&v),
            _ => {}
        }
    }
}

/// Sectienaam → globs. Zonder `/` geldt het patroon in elke map.
fn section_matches(glob: &str, rel: &str) -> bool {
    let g = if glob.contains('/') { glob.trim_start_matches('/').to_string() } else { format!("**/{glob}") };
    expand_braces(&g).iter().any(|p| glob_match(p, rel))
}

/// `{a,b}` → meerdere patronen (genest mag). `{1..3}`-reeksen worden niet ondersteund.
fn expand_braces(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let Some(open) = chars.iter().position(|&c| c == '{') else { return vec![s.to_string()] };
    let mut depth = 0;
    let mut parts: Vec<String> = vec![String::new()];
    for (i, &c) in chars.iter().enumerate().skip(open + 1) {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                let pre: String = chars[..open].iter().collect();
                let post: String = chars[i + 1..].iter().collect();
                if parts.len() < 2 {
                    // geen alternatieven: letterlijk laten staan
                    return expand_braces(&post).into_iter().map(|p| format!("{pre}{{{}}}{p}", parts[0])).collect();
                }
                return parts
                    .iter()
                    .flat_map(|a| expand_braces(&format!("{pre}{a}{post}")))
                    .collect();
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        parts.last_mut().unwrap().push(c);
    }
    vec![s.to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_and_props() {
        let dir = Path::new("/p");
        let cfg = "root = true\n\n[*]\nindent_style = space\nindent_size = 4\nend_of_line = lf\n\
                   insert_final_newline = true\n\n[*.{js,ts}]\nindent_size = 2\n\n[Makefile]\nindent_style = tab\n\n\
                   [lib/**.php]\ntrim_trailing_whitespace = false\n";
        assert!(is_root(cfg));
        let get = |f: &str| {
            let mut p = Props::default();
            apply(&mut p, dir, cfg, &dir.join(f));
            p
        };
        let js = get("src/a.js");
        assert_eq!((js.tabs, js.indent(), js.crlf, js.final_newline), (Some(false), Some(2), Some(false), Some(true)));
        assert_eq!(get("a.php").indent(), Some(4));
        assert_eq!(get("x/Makefile").tabs, Some(true));
        assert_eq!(get("lib/a/b.php").trim_trailing, Some(false));
        assert_eq!(get("src/lib/b.php").trim_trailing, None);
        assert!(get("a.php").final_newline.is_some());
    }

    #[test]
    fn braces() {
        assert_eq!(expand_braces("*.{a,b}"), vec!["*.a", "*.b"]);
        assert_eq!(expand_braces("{x,y}/{1,2}"), vec!["x/1", "x/2", "y/1", "y/2"]);
        assert_eq!(expand_braces("a{b}c"), vec!["a{b}c"]);
        assert_eq!(expand_braces("geen"), vec!["geen"]);
    }

    #[test]
    fn reads_from_disk() {
        let dir = std::env::temp_dir().join(format!("suos_ec_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join(".editorconfig"), "root=true\n[*]\nindent_size=4\nindent_style=space\n").unwrap();
        fs::write(dir.join("sub/.editorconfig"), "[*.py]\nindent_size=8\n").unwrap();
        let p = for_file(&dir.join("sub/a.py"));
        assert_eq!((p.indent(), p.tabs), (Some(8), Some(false)));
        assert_eq!(for_file(&dir.join("sub/a.js")).indent(), Some(4));
        fs::remove_dir_all(&dir).unwrap();
    }
}
