//! Meerdere cursors: bewerken en verplaatsen van alle cursors tegelijk, volgende voorkomen
//! selecteren (Alt+J) en kolomselectie. Posities zijn tekenindexen (zoals in `edit.rs`);
//! een cursor is `(anker, cursor)`.

use crate::edit;

#[derive(Clone, Debug, PartialEq)]
pub struct Carets {
    pub list: Vec<(usize, usize)>,
    /// de cursor die egui zelf tekent en die het scherm volgt
    pub primary: usize,
}

impl Carets {
    #[cfg(test)]
    pub fn one(a: usize, c: usize) -> Carets {
        Carets { list: vec![(a, c)], primary: 0 }
    }
    pub fn main(&self) -> (usize, usize) {
        self.list[self.primary.min(self.list.len() - 1)]
    }
    /// De andere cursors (zonder de primaire).
    pub fn extra(&self) -> Vec<(usize, usize)> {
        self.list.iter().enumerate().filter(|(i, _)| *i != self.primary).map(|(_, s)| *s).collect()
    }
}

pub enum Edit<'a> {
    /// dezelfde tekst bij elke cursor
    Insert(&'a str),
    /// per cursor (in documentvolgorde) een eigen tekst, bijv. bij plakken van evenveel regels
    InsertEach(&'a [String]),
    /// nieuwe regel met de inspringing van de huidige regel
    Newline,
    Backspace,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    WordLeft,
    WordRight,
}

fn lo_hi(s: (usize, usize)) -> (usize, usize) {
    (s.0.min(s.1), s.0.max(s.1))
}

/// Sorteert de cursors en voegt overlappende samen.
pub fn normalize(c: &Carets) -> Carets {
    let mut idx: Vec<usize> = (0..c.list.len()).collect();
    idx.sort_by_key(|&i| lo_hi(c.list[i]));
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut primary = 0;
    for i in idx {
        let s = c.list[i];
        let (lo, hi) = lo_hi(s);
        let merge = match out.last() {
            Some(&last) => {
                let (plo, phi) = lo_hi(last);
                lo < phi || (lo == phi && (lo == hi || plo == phi)) || (lo == plo && hi == phi)
            }
            None => false,
        };
        if merge {
            let last = out.last_mut().unwrap();
            let (plo, phi) = lo_hi(*last);
            let (nlo, nhi) = (plo.min(lo), phi.max(hi));
            *last = if last.1 >= last.0 { (nlo, nhi) } else { (nhi, nlo) };
        } else {
            out.push(s);
        }
        if i == c.primary {
            primary = out.len() - 1;
        }
    }
    Carets { list: out, primary }
}

/// Voert een bewerking uit bij alle cursors. Geeft de nieuwe tekst en cursors terug
/// (in dezelfde volgorde als `c.list`).
pub fn edit(text: &str, c: &Carets, e: &Edit) -> (String, Carets) {
    let cs: Vec<char> = text.chars().collect();
    let mut order: Vec<usize> = (0..c.list.len()).collect();
    order.sort_by_key(|&i| lo_hi(c.list[i]));
    let mut out = String::with_capacity(text.len() + 16 * c.list.len());
    let mut pos = 0;
    let mut written = 0;
    let mut res = vec![(0, 0); c.list.len()];
    for (k, &i) in order.iter().enumerate() {
        let (lo, hi) = lo_hi(c.list[i]);
        let (lo, hi) = (lo.clamp(pos, cs.len()), hi.clamp(pos, cs.len()));
        let (mut dlo, mut dhi) = (lo, hi);
        if lo == hi {
            match e {
                Edit::Backspace => dlo = lo.saturating_sub(1).max(pos),
                Edit::Delete => dhi = (hi + 1).min(cs.len()),
                _ => {}
            }
        }
        out.extend(&cs[pos..dlo]);
        written += dlo - pos;
        let ins: String = match e {
            Edit::Insert(s) => s.to_string(),
            Edit::InsertEach(v) => v.get(k).cloned().unwrap_or_default(),
            Edit::Newline => {
                let ls = cs[..lo].iter().rposition(|&x| x == '\n').map(|p| p + 1).unwrap_or(0);
                let ind: String = cs[ls..].iter().take_while(|&&x| x == ' ' || x == '\t').collect();
                format!("\n{ind}")
            }
            Edit::Backspace | Edit::Delete => String::new(),
        };
        written += ins.chars().count();
        out.push_str(&ins);
        res[i] = (written, written);
        pos = dhi;
    }
    out.extend(&cs[pos..]);
    let nc = Carets { list: res, primary: c.primary };
    (out, normalize(&nc))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn move_one(cs: &[char], text: &str, s: (usize, usize), m: Move, extend: bool) -> (usize, usize) {
    let (lo, hi) = lo_hi(s);
    let cur = s.1;
    let n = cs.len();
    let new = match m {
        Move::Left if lo != hi && !extend => lo,
        Move::Right if lo != hi && !extend => hi,
        Move::Left => cur.saturating_sub(1),
        Move::Right => (cur + 1).min(n),
        Move::Up | Move::Down => {
            let (l, col) = edit::line_col(text, cur);
            let lines = edit::line_count(text);
            if m == Move::Up && l == 0 {
                0
            } else if m == Move::Down && l + 1 >= lines {
                n
            } else {
                let t = if m == Move::Up { l - 1 } else { l + 1 };
                edit::char_of_line_col(text, t, col)
            }
        }
        Move::Home => {
            let ls = cs[..cur].iter().rposition(|&x| x == '\n').map(|p| p + 1).unwrap_or(0);
            let first = ls + cs[ls..].iter().take_while(|&&x| x == ' ' || x == '\t').count();
            if cur == first {
                ls
            } else {
                first
            }
        }
        Move::End => cur + cs[cur..].iter().take_while(|&&x| x != '\n').count(),
        Move::WordLeft => {
            let mut p = cur;
            while p > 0 && cs[p - 1].is_whitespace() {
                p -= 1;
            }
            if p > 0 && is_word(cs[p - 1]) {
                while p > 0 && is_word(cs[p - 1]) {
                    p -= 1;
                }
            } else if p > 0 {
                p -= 1;
            }
            p
        }
        Move::WordRight => {
            let mut p = cur;
            if p < n && is_word(cs[p]) {
                while p < n && is_word(cs[p]) {
                    p += 1;
                }
            } else if p < n {
                p += 1;
            }
            while p < n && cs[p].is_whitespace() && cs[p] != '\n' {
                p += 1;
            }
            p
        }
    };
    if extend {
        (s.0, new)
    } else {
        (new, new)
    }
}

/// Verplaatst alle cursors; met `extend` (Shift) groeit de selectie.
pub fn move_all(text: &str, c: &Carets, m: Move, extend: bool) -> Carets {
    let cs: Vec<char> = text.chars().collect();
    let list = c.list.iter().map(|&s| move_one(&cs, text, s, m, extend)).collect();
    normalize(&Carets { list, primary: c.primary })
}

/// Geselecteerde tekst van alle cursors (documentvolgorde, per regel één). `None` als niets geselecteerd is.
pub fn copy_text(text: &str, c: &Carets) -> Option<String> {
    let mut sels: Vec<(usize, usize)> = c.list.iter().map(|&s| lo_hi(s)).filter(|(a, b)| a != b).collect();
    if sels.is_empty() {
        return None;
    }
    sels.sort();
    let parts: Vec<String> = sels.iter().map(|&(a, b)| text[edit::byte_at(text, a)..edit::byte_at(text, b)].to_string()).collect();
    Some(parts.join("\n"))
}

/// Plakken: evenveel regels als cursors → één regel per cursor.
pub fn paste<'a>(clip: &'a str, n: usize, lines: &'a mut Vec<String>) -> Edit<'a> {
    let clip_t = clip.strip_suffix('\n').unwrap_or(clip);
    *lines = clip_t.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
    if n > 1 && lines.len() == n {
        Edit::InsertEach(lines)
    } else {
        Edit::Insert(clip)
    }
}

/// Woord rond tekenindex `ci`.
pub fn word_at(text: &str, ci: usize) -> Option<(usize, usize)> {
    let cs: Vec<char> = text.chars().collect();
    let mut a = ci.min(cs.len());
    let mut b = a;
    while a > 0 && is_word(cs[a - 1]) {
        a -= 1;
    }
    while b < cs.len() && is_word(cs[b]) {
        b += 1;
    }
    (a < b).then_some((a, b))
}

/// Alle voorkomens van `needle` als (begin, eind) in tekenindexen.
fn occurrences(text: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let n = needle.chars().count();
    let mut out = Vec::new();
    let mut from = 0;
    let mut ci = 0;
    let mut last_b = 0;
    while let Some(off) = text[from..].find(needle) {
        let b = from + off;
        ci += text[last_b..b].chars().count();
        last_b = b;
        out.push((ci, ci + n));
        from = b + needle.len();
    }
    out
}

/// Alt+J: zonder selectie het woord onder de cursor selecteren, anders het volgende voorkomen
/// van de selectie erbij (de nieuwe wordt primair). `false` als er niets meer te vinden is.
pub fn add_next(text: &str, c: &mut Carets) -> bool {
    let (a, b) = c.main();
    if a == b {
        let Some((wa, wb)) = word_at(text, b) else { return false };
        c.list[c.primary] = (wa, wb);
        return true;
    }
    let (lo, hi) = lo_hi((a, b));
    let needle = &text[edit::byte_at(text, lo)..edit::byte_at(text, hi)];
    let occ = occurrences(text, needle);
    let taken = |r: &(usize, usize)| c.list.iter().any(|&s| lo_hi(s) == *r);
    let next = occ.iter().find(|r| r.0 >= hi && !taken(r)).or_else(|| occ.iter().find(|r| !taken(r)));
    match next {
        Some(&r) => {
            c.list.push(r);
            c.primary = c.list.len() - 1;
            *c = normalize(c);
            true
        }
        None => false,
    }
}

/// Shift+Alt+J: laatst toegevoegde (primaire) selectie weer weghalen.
pub fn remove_primary(c: &mut Carets) {
    if c.list.len() > 1 {
        c.list.remove(c.primary);
        c.primary = c.primary.saturating_sub(1).min(c.list.len() - 1);
    }
}

/// Ctrl+Alt+Shift+J: alle voorkomens van de selectie (of het woord onder de cursor).
pub fn select_all(text: &str, c: &Carets) -> Option<Carets> {
    let (a, b) = c.main();
    let (lo, hi) = if a == b { word_at(text, b)? } else { lo_hi((a, b)) };
    let needle = &text[edit::byte_at(text, lo)..edit::byte_at(text, hi)];
    let occ = occurrences(text, needle);
    let primary = occ.iter().position(|r| r.0 == lo).unwrap_or(0);
    (!occ.is_empty()).then(|| Carets { list: occ, primary })
}

/// Kolomselectie van (regel, kolom) `from` tot `to`: één selectie per regel. De regel van `to` is primair.
pub fn column(text: &str, from: (usize, usize), to: (usize, usize)) -> Carets {
    let (l0, l1) = (from.0.min(to.0), from.0.max(to.0));
    let mut list = Vec::new();
    let mut primary = 0;
    for l in l0..=l1 {
        let a = edit::char_of_line_col(text, l, from.1);
        let b = edit::char_of_line_col(text, l, to.1);
        if l == to.0 {
            primary = list.len();
        }
        list.push((a, b));
    }
    Carets { list, primary }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, c: &Carets, e: Edit) -> (String, Vec<(usize, usize)>) {
        let (t, c) = edit(text, c, &e);
        (t, c.list)
    }

    #[test]
    fn typing_at_several_carets() {
        let c = Carets { list: vec![(4, 4), (0, 0)], primary: 0 };
        let (t, l) = apply("abc\ndef", &c, Edit::Insert("X"));
        assert_eq!(t, "Xabc\nXdef");
        assert_eq!(l, vec![(1, 1), (6, 6)]);
        // selecties worden vervangen
        let c = Carets { list: vec![(0, 1), (4, 5)], primary: 1 };
        let (t, l) = apply("abc\ndef", &c, Edit::Insert("é"));
        assert_eq!(t, "ébc\néef");
        assert_eq!(l, vec![(1, 1), (5, 5)]);
    }

    #[test]
    fn deleting() {
        let c = Carets { list: vec![(1, 1), (5, 5)], primary: 0 };
        assert_eq!(apply("abc\ndef", &c, Edit::Backspace).0, "bc\nef");
        assert_eq!(apply("abc\ndef", &c, Edit::Delete).0, "ac\ndf");
        // twee cursors die samenvallen na backspace worden één
        let c = Carets { list: vec![(1, 1), (2, 2)], primary: 1 };
        let (t, c) = edit("abc", &c, &Edit::Backspace);
        assert_eq!(t, "c");
        assert_eq!(c.list, vec![(0, 0)]);
    }

    #[test]
    fn newline_keeps_indent() {
        let c = Carets { list: vec![(6, 6), (13, 13)], primary: 0 };
        let (t, _) = apply("  a(1)\n  b(2)", &c, Edit::Newline);
        assert_eq!(t, "  a(1)\n  \n  b(2)\n  ");
    }

    #[test]
    fn moving() {
        let text = "abc\nde\nfghi";
        let c = Carets { list: vec![(2, 2), (6, 6)], primary: 0 };
        assert_eq!(move_all(text, &c, Move::Down, false).list, vec![(6, 6), (9, 9)]);
        assert_eq!(move_all(text, &c, Move::End, false).list, vec![(3, 3), (6, 6)]);
        assert_eq!(move_all(text, &c, Move::Left, true).list, vec![(2, 1), (6, 5)]);
        assert_eq!(move_all(text, &c, Move::Home, false).list, vec![(0, 0), (4, 4)]);
        assert_eq!(move_all("foo bar", &Carets::one(0, 0), Move::WordRight, false).list, vec![(4, 4)]);
    }

    #[test]
    fn next_occurrence() {
        let text = "foo bar foo foo";
        let mut c = Carets::one(1, 1);
        assert!(add_next(text, &mut c));
        assert_eq!(c.list, vec![(0, 3)]);
        assert!(add_next(text, &mut c));
        assert_eq!(c.list, vec![(0, 3), (8, 11)]);
        assert_eq!(c.main(), (8, 11));
        assert!(add_next(text, &mut c));
        assert!(!add_next(text, &mut c), "alles al geselecteerd");
        remove_primary(&mut c);
        assert_eq!(c.list.len(), 2);
        let all = select_all(text, &Carets::one(9, 9)).unwrap();
        assert_eq!(all.list.len(), 3);
        assert_eq!(all.main(), (8, 11));
        let (t, _) = edit(text, &all, &Edit::Insert("x"));
        assert_eq!(t, "x bar x x");
    }

    #[test]
    fn columns_copy_paste() {
        let text = "abcd\nef\nghij";
        let c = column(text, (0, 1), (2, 3));
        assert_eq!(c.list, vec![(1, 3), (6, 7), (9, 11)]);
        assert_eq!(c.main(), (9, 11));
        assert_eq!(copy_text(text, &c).unwrap(), "bc\nf\nhi");
        let mut lines = Vec::new();
        let e = paste("1\n2\n3\n", 3, &mut lines);
        let (t, _) = edit(text, &c, &e);
        assert_eq!(t, "a1d\ne2\ng3j");
        // ander aantal regels: overal alles
        let mut lines = Vec::new();
        let e = paste("x\ny", 3, &mut lines);
        assert_eq!(edit("ab", &Carets { list: vec![(0, 0), (1, 1), (2, 2)], primary: 0 }, &e).0, "x\nyax\nybx\ny");
    }
}
