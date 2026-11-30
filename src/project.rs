//! Projectbestanden: mappen lezen, indexeren, fuzzy zoeken en zoeken in bestanden.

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

/// Alle bestanden onder root (zonder genegeerde mappen), maximaal `limit`.
pub fn index_files(root: &Path, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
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
            if ft.is_dir() {
                if !is_ignored(&name) {
                    stack.push(e.path());
                }
            } else if ft.is_file() {
                out.push(e.path());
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

pub fn search_in_files(files: &[PathBuf], q: &str, case: bool, max: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    if q.is_empty() {
        return hits;
    }
    let ql = q.to_ascii_lowercase();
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
            let found = if case {
                line.find(q)
            } else {
                line.to_ascii_lowercase().find(&ql)
            };
            if let Some(b) = found {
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
pub fn replace_in_files(files: &[PathBuf], q: &str, rep: &str, case: bool) -> (usize, usize) {
    let mut nf = 0;
    let mut nr = 0;
    if q.is_empty() {
        return (0, 0);
    }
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
        let ranges = crate::edit::find_all(&text, q, case);
        if ranges.is_empty() {
            continue;
        }
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (a, b) in &ranges {
            out.push_str(&text[last..*a]);
            out.push_str(rep);
            last = *b;
        }
        out.push_str(&text[last..]);
        if fs::write(p, out).is_ok() {
            nf += 1;
            nr += ranges.len();
        }
    }
    (nf, nr)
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
    fn index_and_search() {
        let dir = std::env::temp_dir().join(format!("suos_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("node_modules/x")).unwrap();
        fs::write(dir.join("src/a.php"), "<?php\necho 'Hallo Wereld';\n").unwrap();
        fs::write(dir.join("node_modules/x/b.js"), "hallo").unwrap();
        let files = index_files(&dir, 1000);
        assert_eq!(files.len(), 1);
        let hits = search_in_files(&files, "hallo", false, 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 1);
        assert_eq!(hits[0].col, 6);
        let (nf, nr) = replace_in_files(&files, "Wereld", "World", true);
        assert_eq!((nf, nr), (1, 1));
        assert!(fs::read_to_string(dir.join("src/a.php")).unwrap().contains("World"));
        let l = list_dir(&dir);
        assert!(l[0].is_dir);
        fs::remove_dir_all(&dir).unwrap();
    }
}
