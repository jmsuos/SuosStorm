//! Projectbestanden: mappen lezen, indexeren, fuzzy zoeken en zoeken in bestanden.

use crate::edit::Matcher;
use std::fs;
use std::path::{Path, PathBuf};

/// Mappen die niet geïndexeerd worden (wel zichtbaar in de boom).
pub const IGNORED: &[&str] = &[
    ".git", "node_modules", "vendor", "target", ".idea", ".vscode", "dist", "build", ".next",
    "__pycache__", ".cache", ".svn", ".hg", "storage", "coverage", ".nuxt", "bin", "obj",
];

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
}

pub fn is_ignored(name: &str) -> bool {
    IGNORED.contains(&name)
}

// ─────────── Glob-patronen (.gitignore, .editorconfig) ───────────

/// Glob met `/` als scheidingsteken: `*` en `?` blijven binnen één pad-deel, `**` gaat over
/// mappen heen (`**/` mag ook nul mappen zijn), `[a-z]` / `[!x]` zijn tekenklassen.
/// Op Windows hoofdletterongevoelig.
pub fn glob_match(pat: &str, s: &str) -> bool {
    let fold = |x: &str| if cfg!(windows) { x.to_lowercase() } else { x.to_string() };
    let p: Vec<char> = fold(pat).chars().collect();
    let s: Vec<char> = fold(s).chars().collect();
    glob_m(&p, &s)
}

fn glob_m(p: &[char], s: &[char]) -> bool {
    let Some(&c) = p.first() else { return s.is_empty() };
    match c {
        '*' if p.get(1) == Some(&'*') => {
            let rest = &p[2..];
            if rest.first() == Some(&'/') && glob_m(&rest[1..], s) {
                return true;
            }
            (0..=s.len()).any(|i| glob_m(rest, &s[i..]))
        }
        '*' => {
            for i in 0..=s.len() {
                if glob_m(&p[1..], &s[i..]) {
                    return true;
                }
                if i < s.len() && s[i] == '/' {
                    break;
                }
            }
            false
        }
        '?' => !s.is_empty() && s[0] != '/' && glob_m(&p[1..], &s[1..]),
        '[' => {
            let Some(end) = p.iter().skip(2).position(|&x| x == ']').map(|i| i + 2) else {
                return !s.is_empty() && s[0] == '[' && glob_m(&p[1..], &s[1..]);
            };
            let Some(&ch) = s.first() else { return false };
            let mut cls = &p[1..end];
            let neg = matches!(cls.first(), Some('!') | Some('^'));
            if neg {
                cls = &cls[1..];
            }
            let mut hit = false;
            let mut i = 0;
            while i < cls.len() {
                if i + 2 < cls.len() && cls[i + 1] == '-' {
                    hit |= cls[i] <= ch && ch <= cls[i + 2];
                    i += 3;
                } else {
                    hit |= cls[i] == ch;
                    i += 1;
                }
            }
            hit != neg && ch != '/' && glob_m(&p[end + 1..], &s[1..])
        }
        '\\' if p.len() > 1 => !s.is_empty() && s[0] == p[1] && glob_m(&p[2..], &s[1..]),
        _ => !s.is_empty() && s[0] == c && glob_m(&p[1..], &s[1..]),
    }
}

#[derive(Clone, Debug)]
struct IgRule {
    base: PathBuf,
    pat: String,
    neg: bool,
    dir_only: bool,
    anchored: bool,
}

/// Regels uit `.gitignore`-bestanden (en `.git/info/exclude`). Geneste `.gitignore`-bestanden
/// worden geladen zodra hun map bekeken wordt (`add_dir`).
#[derive(Clone, Debug, Default)]
pub struct GitIgnore {
    rules: Vec<IgRule>,
    loaded: std::collections::HashSet<PathBuf>,
}

impl GitIgnore {
    pub fn new(root: &Path) -> GitIgnore {
        let mut g = GitIgnore::default();
        if let Ok(t) = fs::read_to_string(root.join(".git").join("info").join("exclude")) {
            g.parse(root, &t);
        }
        g.add_dir(root);
        g
    }

    /// Laadt `dir/.gitignore` (één keer per map).
    pub fn add_dir(&mut self, dir: &Path) {
        if self.loaded.insert(dir.to_path_buf()) {
            if let Ok(t) = fs::read_to_string(dir.join(".gitignore")) {
                self.parse(dir, &t);
            }
        }
    }

    pub fn parse(&mut self, base: &Path, text: &str) {
        for line in text.lines() {
            let mut l = line.trim_end();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let neg = l.starts_with('!');
            if neg {
                l = &l[1..];
            }
            let dir_only = l.ends_with('/');
            let l = l.trim_end_matches('/');
            let anchored = l.contains('/');
            let pat = l.trim_start_matches('/').to_string();
            if pat.is_empty() {
                continue;
            }
            self.rules.push(IgRule { base: base.to_path_buf(), pat, neg, dir_only, anchored });
        }
    }

    /// Wordt `path` genegeerd? (alleen de regels; mappen erboven worden niet bekeken)
    pub fn is_ignored(&self, path: &Path, is_dir: bool) -> bool {
        let mut res = false;
        for r in &self.rules {
            if r.dir_only && !is_dir {
                continue;
            }
            let Ok(rel) = path.strip_prefix(&r.base) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if rel.is_empty() {
                continue;
            }
            let hit = if r.anchored {
                glob_match(&r.pat, &rel)
            } else {
                glob_match(&r.pat, rel.rsplit('/').next().unwrap_or(&rel))
            };
            if hit {
                res = !r.neg;
            }
        }
        res
    }
}

// ─────────── Windows-1252 ───────────

/// Tekens voor de bytes 0x80–0x9F (ongebruikte posities blijven C1-stuurtekens, zodat alles omkeerbaar is).
const CP1252: [u32; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D,
    0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A,
    0x0153, 0x9D, 0x017E, 0x0178,
];

pub fn decode_1252(b: &[u8]) -> String {
    b.iter()
        .map(|&x| match x {
            0x80..=0x9F => char::from_u32(CP1252[(x - 0x80) as usize]).unwrap_or('\u{fffd}'),
            _ => x as char,
        })
        .collect()
}

/// Codeert naar Windows-1252; `Err(teken)` voor het eerste teken dat niet past.
pub fn encode_1252(s: &str) -> Result<Vec<u8>, char> {
    s.chars()
        .map(|c| {
            let u = c as u32;
            if u < 0x80 || (0xA0..=0xFF).contains(&u) {
                Ok(u as u8)
            } else {
                CP1252.iter().position(|&x| x == u).map(|i| 0x80 + i as u8).ok_or(c)
            }
        })
        .collect()
}

pub fn list_dir(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| {
                let path = e.path();
                let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                Entry { name: e.file_name().to_string_lossy().into_owned(), path, is_dir }
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    v
}

/// Alle bestanden onder root (zonder genegeerde mappen en zonder wat `.gitignore` uitsluit), maximaal `limit`.
pub fn index_files(root: &Path, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut ig = GitIgnore::new(root);
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        ig.add_dir(&d);
        let rd = match fs::read_dir(&d) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.filter_map(|e| e.ok()) {
            let ft = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            let name = e.file_name();
            let name = name.to_string_lossy();
            let path = e.path();
            if ig.is_ignored(&path, ft.is_dir()) {
                continue;
            }
            if ft.is_dir() {
                if !is_ignored(&name) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                out.push(path);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out.sort();
    out
}

pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Fuzzy score à la "Search Everywhere". None = geen match.
pub fn fuzzy_score(query: &str, cand: &str) -> Option<i64> {
    let q: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let c: Vec<char> = cand.chars().collect();
    let cl: Vec<char> = c.iter().map(|ch| ch.to_lowercase().next().unwrap_or(*ch)).collect();
    let name_start = c.iter().rposition(|&ch| ch == '/' || ch == '\\').map(|p| p + 1).unwrap_or(0);

    let mut score: i64 = 0;
    let mut qi = 0;
    let mut last: Option<usize> = None;
    for (i, &ch) in cl.iter().enumerate() {
        if qi < q.len() && ch == q[qi] {
            score += 1;
            if let Some(l) = last {
                if l + 1 == i {
                    score += 5;
                } else {
                    score -= ((i - l) as i64).min(5);
                }
            }
            let boundary = i == 0
                || matches!(c[i - 1], '/' | '\\' | '_' | '-' | '.' | ' ')
                || (c[i - 1].is_lowercase() && c[i].is_uppercase());
            if boundary {
                score += 8;
            }
            if i >= name_start {
                score += 3;
            }
            last = Some(i);
            qi += 1;
        }
    }
    if qi < q.len() {
        return None;
    }
    let qs: String = q.iter().collect();
    let name: String = cl[name_start..].iter().collect();
    if name.starts_with(&qs) {
        score += 25;
    } else if name.contains(&qs) {
        score += 15;
    }
    score -= (c.len() as i64) / 12;
    Some(score)
}

pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&b| b == 0)
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub text: String,
}

pub fn search_in_files(files: &[PathBuf], m: &Matcher, max: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    for p in files {
        let meta = match fs::metadata(p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let bytes = match fs::read(p) {
            Ok(b) => b,
            Err(_) => continue,
        };
        if is_binary(&bytes) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for (ln, line) in text.lines().enumerate() {
            if let Some(&(b, _)) = m.find_all(line).first() {
                let col = line[..b].chars().count();
                let t: String = line.trim().chars().take(200).collect();
                hits.push(Hit { path: p.clone(), line: ln, col, text: t });
                if hits.len() >= max {
                    return hits;
                }
            }
        }
    }
    hits
}

/// Vervang in alle bestanden. Geeft (bestanden, vervangingen) terug.
pub fn replace_in_files(files: &[PathBuf], m: &Matcher, rep: &str) -> (usize, usize) {
    let mut nf = 0;
    let mut nr = 0;
    for p in files {
        let bytes = match fs::read(p) {
            Ok(b) => b,
            Err(_) => continue,
        };
        if is_binary(&bytes) {
            continue;
        }
        let text = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let (out, n) = m.replace_all(&text, rep);
        if n == 0 {
            continue;
        }
        if fs::write(p, out).is_ok() {
            nf += 1;
            nr += n;
        }
    }
    (nf, nr)
}

/// Pad op een andere computer (`\\server\share`, `//server/share`)? Windows maakt daar
/// vanzelf verbinding mee en stuurt je inlog-hash (NTLM) mee. Links en verwijzingen uit
/// bestanden (Markdown, SVG, source maps) mogen daarom niet naar zo'n pad wijzen.
pub fn is_network_path(p: &std::path::Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with(r"\\") || s.starts_with("//") || s.starts_with(r"/\") || s.starts_with(r"\/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy() {
        assert!(fuzzy_score("usc", "app/Http/UserController.php").is_some());
        assert!(fuzzy_score("xyz", "app/Http/UserController.php").is_none());
        let a = fuzzy_score("user", "app/Http/UserController.php").unwrap();
        let b = fuzzy_score("user", "app/u/s/e/r/Thing.php").unwrap();
        assert!(a > b, "{a} <= {b}");
        let c = fuzzy_score("index", "public/index.php").unwrap();
        let d = fuzzy_score("index", "src/indexer/main.rs").unwrap();
        assert!(c > d);
    }

    #[test]
    fn globs() {
        assert!(glob_match("*.log", "a.log"));
        assert!(!glob_match("*.log", "x/a.log"));
        assert!(glob_match("**/*.log", "a.log"));
        assert!(glob_match("**/*.log", "x/y/a.log"));
        assert!(glob_match("src/**/gen", "src/a/b/gen"));
        assert!(glob_match("a?c", "abc") && !glob_match("a?c", "a/c"));
        assert!(glob_match("[a-c]x", "bx") && !glob_match("[!a-c]x", "bx"));
        assert!(glob_match("\\*", "*") && !glob_match("\\*", "a"));
    }

    #[test]
    fn gitignore_rules() {
        let root = Path::new("/p");
        let mut g = GitIgnore::default();
        g.parse(root, "# commentaar\n*.log\n!keep.log\n/cache/\nbuild\ndocs/*.tmp\n");
        assert!(g.is_ignored(&root.join("a.log"), false));
        assert!(g.is_ignored(&root.join("x/y/b.log"), false));
        assert!(!g.is_ignored(&root.join("x/keep.log"), false));
        assert!(g.is_ignored(&root.join("cache"), true));
        assert!(!g.is_ignored(&root.join("cache"), false)); // alleen mappen
        assert!(!g.is_ignored(&root.join("x/cache"), true)); // verankerd aan de root
        assert!(g.is_ignored(&root.join("x/build"), true));
        assert!(g.is_ignored(&root.join("docs/a.tmp"), false));
        assert!(!g.is_ignored(&root.join("x/docs/a.tmp"), false));
        assert!(!g.is_ignored(&root.join("src/main.rs"), false));
    }

    #[test]
    fn windows_1252() {
        let bytes = b"caf\xe9 \x80 \x93x\x94 \x81";
        let s = decode_1252(bytes);
        assert_eq!(s, "café € “x” \u{81}");
        assert_eq!(encode_1252(&s).unwrap(), bytes.to_vec());
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(encode_1252(&decode_1252(&all)).unwrap(), all);
        assert_eq!(encode_1252("ok ✓"), Err('✓'));
    }

    #[test]
    fn index_and_search() {
        let dir = std::env::temp_dir().join(format!("suos_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("node_modules/x")).unwrap();
        fs::write(dir.join("src/a.php"), "<?php\necho 'Hallo Wereld';\n").unwrap();
        fs::write(dir.join("node_modules/x/b.js"), "hallo").unwrap();
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::write(dir.join("logs/c.txt"), "hallo").unwrap();
        fs::write(dir.join("src/d.log"), "hallo").unwrap();
        fs::write(dir.join(".gitignore"), "logs/\n*.log\n").unwrap();
        let files: Vec<PathBuf> = index_files(&dir, 1000).into_iter().filter(|p| !p.ends_with(".gitignore")).collect();
        assert_eq!(files.len(), 1, "{files:?}");
        let q = |t: &str, case| crate::edit::Query::literal(t, case).matcher().unwrap();
        let hits = search_in_files(&files, &q("hallo", false), 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 1);
        assert_eq!(hits[0].col, 6);
        let (nf, nr) = replace_in_files(&files, &q("Wereld", true), "World");
        assert_eq!((nf, nr), (1, 1));
        assert!(fs::read_to_string(dir.join("src/a.php")).unwrap().contains("World"));
        // regex met groep
        let re = crate::edit::Query { text: r"echo '(\w+)".into(), regex: true, ..Default::default() };
        let (nf, nr) = replace_in_files(&files, &re.matcher().unwrap(), "print '$1!");
        assert_eq!((nf, nr), (1, 1));
        assert!(fs::read_to_string(dir.join("src/a.php")).unwrap().contains("print 'Hallo! World"));
        let l = list_dir(&dir);
        assert!(l[0].is_dir);
        fs::remove_dir_all(&dir).unwrap();
    }
}
