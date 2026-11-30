//! Git-integratie via de `git`-opdrachtregel: status, branches, inhoud uit HEAD en
//! een regel-diff voor de wijzigingsmarkeringen in de kantlijn.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Voert git uit. Ok(stdout) bij exitcode 0, anders Err(stderr of stdout).
pub fn run(dir: &Path, args: &[&str], input: Option<&str>) -> Result<String, String> {
    let mut child = git_cmd(dir).args(args).spawn().map_err(|e| format!("git niet gevonden: {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        if let Some(s) = input {
            let _ = si.write_all(s.as_bytes());
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let so = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(so)
    } else {
        let se = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if se.is_empty() { so.trim().to_string() } else { se })
    }
}

pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    let out = run(dir, &["rev-parse", "--show-toplevel"], None).ok()?;
    let s = out.trim();
    if s.is_empty() {
        return None;
    }
    Some(PathBuf::from(if cfg!(windows) { s.replace('/', "\\") } else { s.to_string() }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflict,
}

impl Change {
    pub fn letter(self) -> &'static str {
        match self {
            Change::Modified => "M",
            Change::Added => "A",
            Change::Deleted => "D",
            Change::Renamed => "R",
            Change::Untracked => "?",
            Change::Conflict => "!",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileStatus {
    /// pad relatief aan de repository, met '/'
    pub path: String,
    pub orig: Option<String>,
    pub change: Change,
    pub staged: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub branch: String,
    pub oid: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<FileStatus>,
}

fn classify(xy: &str) -> (Change, bool) {
    let b = xy.as_bytes();
    let (x, y) = (b.first().copied().unwrap_or(b'.'), b.get(1).copied().unwrap_or(b'.'));
    let staged = x != b'.';
    let c = |ch: u8| match ch {
        b'A' => Some(Change::Added),
        b'D' => Some(Change::Deleted),
        b'R' | b'C' => Some(Change::Renamed),
        b'M' | b'T' => Some(Change::Modified),
        _ => None,
    };
    // Werkboom gaat voor, behalve als index iets "groters" zegt (toegevoegd/hernoemd).
    let ch = match (c(x), c(y)) {
        (Some(Change::Added), _) => Change::Added,
        (Some(Change::Renamed), _) => Change::Renamed,
        (_, Some(Change::Deleted)) | (Some(Change::Deleted), None) => Change::Deleted,
        (_, Some(v)) => v,
        (Some(v), None) => v,
        (None, None) => Change::Modified,
    };
    (ch, staged)
}

/// Ontleedt `git status --porcelain=v2 --branch -z`.
pub fn parse_status(out: &str) -> Status {
    let mut st = Status::default();
    let mut parts = out.split('\0').peekable();
    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        if let Some(h) = rec.strip_prefix("# ") {
            if let Some(v) = h.strip_prefix("branch.head ") {
                st.branch = v.to_string();
            } else if let Some(v) = h.strip_prefix("branch.oid ") {
                st.oid = v.to_string();
            } else if let Some(v) = h.strip_prefix("branch.upstream ") {
                st.upstream = Some(v.to_string());
            } else if let Some(v) = h.strip_prefix("branch.ab ") {
                for t in v.split_whitespace() {
                    if let Some(n) = t.strip_prefix('+') {
                        st.ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = t.strip_prefix('-') {
                        st.behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        let kind = rec.as_bytes()[0];
        match kind {
            b'1' => {
                // 1 XY sub mH mI mW hH hI pad
                let f: Vec<&str> = rec.splitn(9, ' ').collect();
                if f.len() == 9 {
                    let (change, staged) = classify(f[1]);
                    st.files.push(FileStatus { path: f[8].to_string(), orig: None, change, staged });
                }
            }
            b'2' => {
                // 2 XY sub mH mI mW hH hI Xscore pad \0 oudpad
                let f: Vec<&str> = rec.splitn(10, ' ').collect();
                if f.len() == 10 {
                    let (change, staged) = classify(f[1]);
                    let orig = parts.next().map(|s| s.to_string());
                    st.files.push(FileStatus { path: f[9].to_string(), orig, change, staged });
                }
            }
            b'u' => {
                // u XY sub m1 m2 m3 mW h1 h2 h3 pad
                let f: Vec<&str> = rec.splitn(11, ' ').collect();
                if f.len() == 11 {
                    st.files.push(FileStatus {
                        path: f[10].to_string(),
                        orig: None,
                        change: Change::Conflict,
                        staged: false,
                    });
                }
            }
            b'?' => st.files.push(FileStatus {
                path: rec[2..].to_string(),
                orig: None,
                change: Change::Untracked,
                staged: false,
            }),
            _ => {}
        }
    }
    st.files.sort_by(|a, b| a.path.cmp(&b.path));
    st
}

pub fn status(root: &Path) -> Result<Status, String> {
    let out = run(root, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"], None)?;
    Ok(parse_status(&out))
}

pub fn branches(root: &Path) -> Vec<String> {
    run(root, &["branch", "--format=%(refname:short)"], None)
        .map(|s| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

/// Repo-relatief pad met '/' voor een absoluut pad binnen de repository.
pub fn rel_path(root: &Path, p: &Path) -> Option<String> {
    if let Ok(r) = p.strip_prefix(root) {
        return Some(r.to_string_lossy().replace('\\', "/"));
    }
    // Windows: paden zijn hoofdletterongevoelig
    let r = root.to_string_lossy().replace('\\', "/");
    let r = r.trim_end_matches('/');
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(windows) && s.len() > r.len() + 1 && s[..r.len()].eq_ignore_ascii_case(r) && s.as_bytes()[r.len()] == b'/' {
        return Some(s[r.len() + 1..].to_string());
    }
    None
}

/// Sleutel om paden te vergelijken (op Windows hoofdletterongevoelig).
pub fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Inhoud van een bestand in HEAD (genormaliseerd naar LF). `None` als het niet in HEAD staat.
pub fn head_content(root: &Path, rel: &str) -> Option<String> {
    let spec = format!("HEAD:{rel}");
    let out = git_cmd(root).args(["show", &spec]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut s = String::from_utf8(out.stdout).ok()?;
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
    Some(s.replace("\r\n", "\n"))
}

// ───────────────────────────── Regel-diff ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Added,
    Modified,
    /// Er zijn regels verwijderd direct boven deze regel.
    DeletedAbove,
}

/// Markering per regel van `new` ten opzichte van `old`.
/// Resultaat: (regelnummer in `new`, markering).
pub fn line_marks(old: &str, new: &str) -> Vec<(usize, Mark)> {
    let a: Vec<&str> = old.split('\n').collect();
    let b: Vec<&str> = new.split('\n').collect();
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let am = &a[pre..a.len() - suf];
    let bm = &b[pre..b.len() - suf];
    let mut out = Vec::new();
    if am.is_empty() && bm.is_empty() {
        return out;
    }
    // Hunks bepalen via LCS (alleen het middenstuk; te groot → alles als één hunk).
    let hunks: Vec<(usize, usize, usize, usize)> = if (am.len() as u64) * (bm.len() as u64) > 4_000_000 {
        vec![(0, am.len(), 0, bm.len())]
    } else {
        lcs_hunks(am, bm)
    };
    for (a0, a1, b0, b1) in hunks {
        let del = a1 - a0;
        let ins = b1 - b0;
        if ins == 0 {
            out.push((pre + b0, Mark::DeletedAbove));
            continue;
        }
        let modified = del.min(ins);
        for k in 0..ins {
            let m = if k < modified { Mark::Modified } else { Mark::Added };
            out.push((pre + b0 + k, m));
        }
    }
    out
}

/// Geeft hunks (a_start, a_end, b_start, b_end) van verschillen.
fn lcs_hunks(a: &[&str], b: &[&str]) -> Vec<(usize, usize, usize, usize)> {
    let (n, m) = (a.len(), b.len());
    // dp[i][j] = LCS-lengte van a[i..] en b[j..]
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if a[i] == b[j] {
                dp[(i + 1) * w + j + 1] + 1
            } else {
                dp[(i + 1) * w + j].max(dp[i * w + j + 1])
            };
        }
    }
    let mut hunks = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut start: Option<(usize, usize)> = None;
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if let Some((si, sj)) = start.take() {
                hunks.push((si, i, sj, j));
            }
            i += 1;
            j += 1;
        } else {
            if start.is_none() {
                start = Some((i, j));
            }
            if j < m && (i >= n || dp[i * w + j + 1] >= dp[(i + 1) * w + j]) {
                j += 1;
            } else {
                i += 1;
            }
        }
    }
    if let Some((si, sj)) = start {
        hunks.push((si, n, sj, m));
    }
    hunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_v2() {
        let raw = "# branch.oid abc123\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 h1 h2 src/main.rs\0\
1 A. N... 000000 100644 100644 h1 h2 nieuw bestand.txt\0\
2 R. N... 100644 100644 100644 h1 h2 R100 src/b.rs\0src/a.rs\0\
1 .D N... 100644 100644 000000 h1 h2 weg.txt\0\
u UU N... 100644 100644 100644 100644 h1 h2 h3 conflict.rs\0\
? los.txt\0";
        let st = parse_status(raw);
        assert_eq!(st.branch, "main");
        assert_eq!(st.oid, "abc123");
        assert_eq!(st.upstream.as_deref(), Some("origin/main"));
        assert_eq!((st.ahead, st.behind), (2, 1));
        let get = |p: &str| st.files.iter().find(|f| f.path == p).unwrap().clone();
        assert_eq!(get("src/main.rs").change, Change::Modified);
        assert!(!get("src/main.rs").staged);
        assert_eq!(get("nieuw bestand.txt").change, Change::Added);
        assert!(get("nieuw bestand.txt").staged);
        assert_eq!(get("src/b.rs").change, Change::Renamed);
        assert_eq!(get("src/b.rs").orig.as_deref(), Some("src/a.rs"));
        assert_eq!(get("weg.txt").change, Change::Deleted);
        assert_eq!(get("conflict.rs").change, Change::Conflict);
        assert_eq!(get("los.txt").change, Change::Untracked);
        assert_eq!(st.files.len(), 6);
    }

    #[test]
    fn marks() {
        assert!(line_marks("a\nb\nc", "a\nb\nc").is_empty());
        assert_eq!(line_marks("a\nb\nc", "a\nB\nc"), vec![(1, Mark::Modified)]);
        assert_eq!(line_marks("a\nc", "a\nb\nc"), vec![(1, Mark::Added)]);
        assert_eq!(line_marks("a\nb\nc", "a\nc"), vec![(1, Mark::DeletedAbove)]);
        assert_eq!(
            line_marks("a\nb\nc\nd", "x\na\nb\nC\nd\ny"),
            vec![(0, Mark::Added), (3, Mark::Modified), (5, Mark::Added)]
        );
        assert_eq!(line_marks("", "a"), vec![(0, Mark::Modified)]);
    }

    #[test]
    fn rel() {
        let root = Path::new(r"C:\p");
        assert_eq!(rel_path(root, Path::new(r"C:\p\src\a.rs")).as_deref(), Some("src/a.rs"));
        assert_eq!(rel_path(root, Path::new(r"C:\q\a.rs")), None);
    }

    #[test]
    #[ignore] // vereist git; `cargo test -- --ignored`
    fn real_repo() {
        let dir = std::env::temp_dir().join(format!("suos_git_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        run(&dir, &["init", "-q", "-b", "main"], None).unwrap();
        run(&dir, &["config", "user.email", "t@t"], None).unwrap();
        run(&dir, &["config", "user.name", "t"], None).unwrap();
        std::fs::write(dir.join("a.txt"), "een\ntwee\n").unwrap();
        run(&dir, &["add", "-A"], None).unwrap();
        run(&dir, &["commit", "-q", "-F", "-"], Some("eerste")).unwrap();
        std::fs::write(dir.join("a.txt"), "een\n2\n").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        let root = repo_root(&dir).unwrap();
        let st = status(&root).unwrap();
        assert_eq!(st.branch, "main");
        assert_eq!(st.files.len(), 2);
        assert_eq!(head_content(&root, "a.txt").as_deref(), Some("een\ntwee\n"));
        assert_eq!(head_content(&root, "b.txt"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
