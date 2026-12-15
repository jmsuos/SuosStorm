//! Lokale geschiedenis: bij elk opslaan een kopie van het bestand, plus een regel-diff om
//! versies te vergelijken. Per bestand een map `<basis>/<hash van het pad>/` met `<ms>.txt`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Zoveel versies per bestand blijven bewaard.
pub const KEEP: usize = 50;
/// Grotere bestanden worden niet bewaard.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

pub struct History {
    base: PathBuf,
}

/// FNV-1a: stabiel tussen versies van Rust (anders dan `DefaultHasher`).
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl History {
    pub fn new(base: PathBuf) -> History {
        History { base }
    }

    fn dir_for(&self, path: &Path) -> PathBuf {
        let key = path.to_string_lossy().replace('\\', "/");
        let key = if cfg!(windows) { key.to_lowercase() } else { key };
        self.base.join(format!("{:016x}", fnv(&key)))
    }

    /// Bewaart `text` als nieuwe versie van `path` (niet als die gelijk is aan de laatste).
    /// Geeft `true` als er een versie bijkwam.
    pub fn record(&self, path: &Path, text: &str) -> std::io::Result<bool> {
        if text.len() > MAX_BYTES {
            return Ok(false);
        }
        let list = self.list(path);
        if let Some((_, last)) = list.first() {
            if fs::read_to_string(last).ok().as_deref() == Some(text) {
                return Ok(false);
            }
        }
        let d = self.dir_for(path);
        fs::create_dir_all(&d)?;
        let info = d.join("pad.txt");
        if !info.exists() {
            fs::write(&info, path.to_string_lossy().as_bytes())?;
        }
        let mut ms = now_ms().max(list.first().map(|x| x.0 + 1).unwrap_or(0));
        while d.join(format!("{ms}.txt")).exists() {
            ms += 1;
        }
        fs::write(d.join(format!("{ms}.txt")), text)?;
        for (_, old) in self.list(path).into_iter().skip(KEEP) {
            let _ = fs::remove_file(old);
        }
        Ok(true)
    }

    /// Versies van `path`, nieuwste eerst: (tijd in ms sinds 1970, bestand).
    pub fn list(&self, path: &Path) -> Vec<(u64, PathBuf)> {
        let Ok(rd) = fs::read_dir(self.dir_for(path)) else { return Vec::new() };
        let mut v: Vec<(u64, PathBuf)> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let p = e.path();
                let ms = p.file_stem()?.to_str()?.parse::<u64>().ok()?;
                Some((ms, p))
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Same,
    Removed,
    Added,
}

/// Regel-diff van `old` naar `new` (LCS na het weghalen van gemeenschappelijk begin en eind).
/// Bij een te groot middenstuk worden alle middelste regels als weg + nieuw getoond.
pub fn diff_lines<'a>(old: &'a str, new: &'a str) -> Vec<(Line, &'a str)> {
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
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut out: Vec<(Line, &str)> = a[..pre].iter().map(|l| (Line::Same, *l)).collect();
    if am.len().saturating_mul(bm.len()) > 4_000_000 {
        out.extend(am.iter().map(|l| (Line::Removed, *l)));
        out.extend(bm.iter().map(|l| (Line::Added, *l)));
    } else {
        // lcs[i][j] = lengte van de LCS van am[i..] en bm[j..]
        let (n, m) = (am.len(), bm.len());
        let mut lcs = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                lcs[i * (m + 1) + j] = if am[i] == bm[j] {
                    lcs[(i + 1) * (m + 1) + j + 1] + 1
                } else {
                    lcs[(i + 1) * (m + 1) + j].max(lcs[i * (m + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && am[i] == bm[j] {
                out.push((Line::Same, am[i]));
                i += 1;
                j += 1;
            } else if j < m && (i == n || lcs[i * (m + 1) + j + 1] > lcs[(i + 1) * (m + 1) + j]) {
                out.push((Line::Added, bm[j]));
                j += 1;
            } else {
                out.push((Line::Removed, am[i]));
                i += 1;
            }
        }
    }
    out.extend(a[a.len() - suf..].iter().map(|l| (Line::Same, *l)));
    out
}

/// Eén rij van een diff naast elkaar: (regelnummer, tekst) links (oud) en rechts (nieuw).
/// Regelnummers zijn 0-gebaseerd.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub left: Option<(usize, &'a str)>,
    pub right: Option<(usize, &'a str)>,
}

#[cfg(test)]
impl Row<'_> {
    pub fn changed(&self) -> bool {
        match (self.left, self.right) {
            (Some(a), Some(b)) => a.1 != b.1,
            _ => true,
        }
    }
}

/// Zet een regel-diff om in rijen naast elkaar. Een reeks verwijderde regels gevolgd door
/// toegevoegde regels wordt naast elkaar gezet (gewijzigd), de rest staat tegenover een gat.
pub fn side_by_side<'a>(diff: &[(Line, &'a str)]) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let (mut ln, mut rn) = (0, 0);
    let mut i = 0;
    while i < diff.len() {
        match diff[i].0 {
            Line::Same => {
                rows.push(Row { left: Some((ln, diff[i].1)), right: Some((rn, diff[i].1)) });
                ln += 1;
                rn += 1;
                i += 1;
            }
            _ => {
                let mut del = Vec::new();
                let mut add = Vec::new();
                while i < diff.len() && diff[i].0 != Line::Same {
                    match diff[i].0 {
                        Line::Removed => del.push(diff[i].1),
                        _ => add.push(diff[i].1),
                    }
                    i += 1;
                }
                for k in 0..del.len().max(add.len()) {
                    let left = del.get(k).map(|t| {
                        ln += 1;
                        (ln - 1, *t)
                    });
                    let right = add.get(k).map(|t| {
                        rn += 1;
                        (rn - 1, *t)
                    });
                    rows.push(Row { left, right });
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides() {
        let d = diff_lines("a\nb\nc\nd", "a\nB\nc\nx\nd\ne");
        let r = side_by_side(&d);
        assert_eq!(r[0], Row { left: Some((0, "a")), right: Some((0, "a")) });
        assert_eq!(r[1], Row { left: Some((1, "b")), right: Some((1, "B")) });
        assert!(r[1].changed() && !r[0].changed());
        assert_eq!(r[2], Row { left: Some((2, "c")), right: Some((2, "c")) });
        assert_eq!(r[3], Row { left: None, right: Some((3, "x")) });
        assert_eq!(r[4], Row { left: Some((3, "d")), right: Some((4, "d")) });
        assert_eq!(r[5], Row { left: None, right: Some((5, "e")) });
        assert_eq!(r.len(), 6);
    }

    #[test]
    fn diffing() {
        let d = diff_lines("a\nb\nc\nd", "a\nB\nc\nd\ne");
        let s: Vec<String> = d
            .iter()
            .map(|(k, l)| format!("{}{l}", match k { Line::Same => ' ', Line::Removed => '-', Line::Added => '+' }))
            .collect();
        assert_eq!(s, [" a", "-b", "+B", " c", " d", "+e"]);
        assert!(diff_lines("x\ny", "x\ny").iter().all(|l| l.0 == Line::Same));
        assert_eq!(diff_lines("", "n"), vec![(Line::Removed, ""), (Line::Added, "n")]);
    }

    #[test]
    fn recording() {
        let base = std::env::temp_dir().join(format!("suos_hist_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let h = History::new(base.clone());
        let f = Path::new("C:/proj/a.php");
        assert!(h.list(f).is_empty());
        assert!(h.record(f, "een").unwrap());
        assert!(!h.record(f, "een").unwrap(), "gelijke versie niet dubbel bewaren");
        assert!(h.record(f, "twee").unwrap());
        let l = h.list(f);
        assert_eq!(l.len(), 2);
        assert!(l[0].0 > l[1].0);
        assert_eq!(fs::read_to_string(&l[0].1).unwrap(), "twee");
        for i in 0..KEEP + 5 {
            h.record(f, &format!("v{i}")).unwrap();
        }
        assert_eq!(h.list(f).len(), KEEP);
        assert!(h.list(Path::new("C:/proj/b.php")).is_empty());
        fs::remove_dir_all(&base).unwrap();
    }
}
