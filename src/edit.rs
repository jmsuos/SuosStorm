//! Tekstbewerkingen voor de editor. Alle posities in de API zijn *teken*-indexen
//! (zoals egui ze gebruikt); intern wordt naar byte-offsets omgerekend.

pub fn byte_at(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len())
}

pub fn char_at(s: &str, bi: usize) -> usize {
    let mut bi = bi.min(s.len());
    while !s.is_char_boundary(bi) {
        bi -= 1;
    }
    s[..bi].chars().count()
}

/// (regel, kolom), beide 0-gebaseerd.
pub fn line_col(s: &str, ci: usize) -> (usize, usize) {
    let b = byte_at(s, ci);
    let before = &s[..b];
    let line = before.bytes().filter(|&c| c == b'\n').count();
    let ls = before.rfind('\n').map(|p| p + 1).unwrap_or(0);
    (line, before[ls..].chars().count())
}

pub fn line_start_byte(s: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    let mut n = 0;
    for (i, c) in s.bytes().enumerate() {
        if c == b'\n' {
            n += 1;
            if n == line {
                return i + 1;
            }
        }
    }
    s.len()
}

/// Tekenindex voor (regel, kolom), begrensd tot het einde van de regel.
pub fn char_of_line_col(s: &str, line: usize, col: usize) -> usize {
    let ls = line_start_byte(s, line);
    let le = s[ls..].find('\n').map(|p| p + ls).unwrap_or(s.len());
    let mut b = ls;
    for (n, (i, _)) in s[ls..le].char_indices().enumerate() {
        if n == col {
            b = ls + i;
            break;
        }
        b = le;
    }
    if col == 0 {
        b = ls;
    }
    char_at(s, b)
}

pub fn line_count(s: &str) -> usize {
    s.bytes().filter(|&c| c == b'\n').count() + 1
}

/// Byte-bereik (start, eind-zonder-newline) van alle regels die de selectie raakt.
fn lines_span(s: &str, b0: usize, b1: usize) -> (usize, usize) {
    let start = s[..b0].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let mut b1 = b1;
    if b1 > b0 && b1 > 0 && s.as_bytes()[b1 - 1] == b'\n' {
        b1 -= 1;
    }
    let end = s[b1..].find('\n').map(|p| p + b1).unwrap_or(s.len());
    (start, end.max(start))
}

fn sorted(a: usize, b: usize) -> (usize, usize) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Ctrl+D: dupliceer de regel(s). Geeft nieuwe selectie terug.
pub fn duplicate_lines(s: &mut String, c0: usize, c1: usize) -> (usize, usize) {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let (ls, le) = lines_span(s, b0, b1);
    let block = s[ls..le].to_string();
    let n = block.chars().count() + 1;
    s.insert_str(le, &format!("\n{block}"));
    (c0 + n, c1 + n)
}

/// Ctrl+Y: verwijder de regel(s). Geeft cursorpositie terug.
pub fn delete_lines(s: &mut String, c0: usize, c1: usize) -> usize {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let (ls, le) = lines_span(s, b0, b1);
    if le < s.len() {
        s.replace_range(ls..le + 1, "");
        char_at(s, ls)
    } else if ls > 0 {
        s.replace_range(ls - 1..le, "");
        let p = s[..ls - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
        char_at(s, p)
    } else {
        s.clear();
        0
    }
}

fn replace_block(s: &mut String, ls: usize, le: usize, lines: Vec<String>) -> (usize, usize) {
    let new = lines.join("\n");
    let n = new.chars().count();
    s.replace_range(ls..le, &new);
    let c = char_at(s, ls);
    (c, c + n)
}

/// Ctrl+/: commentaar aan/uit.
pub fn toggle_comment(s: &mut String, c0: usize, c1: usize, prefix: &str) -> (usize, usize) {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let (ls, le) = lines_span(s, b0, b1);
    let lines: Vec<&str> = s[ls..le].split('\n').collect();
    let non_empty: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
    let all_commented =
        !non_empty.is_empty() && non_empty.iter().all(|l| l.trim_start().starts_with(prefix));
    let min_indent = non_empty
        .iter()
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let new: Vec<String> = lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                return l.to_string();
            }
            if all_commented {
                let ws = l.len() - l.trim_start().len();
                let rest = &l[ws + prefix.len()..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                format!("{}{}", &l[..ws], rest)
            } else {
                format!("{}{} {}", &l[..min_indent], prefix, &l[min_indent..])
            }
        })
        .collect();
    let single = c0 == c1;
    let (a, b) = replace_block(s, ls, le, new);
    if single {
        // cursor naar volgende regel, zoals PhpStorm
        let p = byte_at(s, b);
        let next = if p < s.len() { p + 1 } else { p };
        let c = char_at(s, next);
        (c, c)
    } else {
        (a, b)
    }
}

/// Tab met selectie over meerdere regels: inspringen.
pub fn indent_lines(s: &mut String, c0: usize, c1: usize, unit: &str) -> (usize, usize) {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let (ls, le) = lines_span(s, b0, b1);
    let new = s[ls..le]
        .split('\n')
        .map(|l| if l.is_empty() { String::new() } else { format!("{unit}{l}") })
        .collect();
    replace_block(s, ls, le, new)
}

/// Shift+Tab: uitspringen.
pub fn outdent_lines(s: &mut String, c0: usize, c1: usize, unit: &str) -> (usize, usize) {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let (ls, le) = lines_span(s, b0, b1);
    let w = unit.len().max(1);
    let new = s[ls..le]
        .split('\n')
        .map(|l| {
            if let Some(r) = l.strip_prefix('\t') {
                return r.to_string();
            }
            let n = l.bytes().take(w).take_while(|&c| c == b' ').count();
            l[n..].to_string()
        })
        .collect();
    replace_block(s, ls, le, new)
}

/// Enter met automatisch inspringen. Vervangt de selectie, geeft cursor terug.
pub fn smart_newline(s: &mut String, c0: usize, c1: usize, unit: &str, colon_opens: bool) -> usize {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let ls = s[..b0].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let indent: String = s[ls..b0].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let before = s[ls..b0].trim_end();
    let last = before.chars().last();
    let opens = matches!(last, Some('{') | Some('[') | Some('('))
        || (colon_opens && last == Some(':'))
        || (before.ends_with('>') && !before.ends_with("/>") && !before.ends_with("->")
            && !before.ends_with("=>") && before.trim_start().starts_with('<')
            && !before.trim_start().starts_with("</") && !before.contains("</"));
    let next = s[b1..].chars().next();
    let closes = matches!(
        (last, next),
        (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')'))
    ) || (before.ends_with('>') && s[b1..].starts_with("</"));
    let ins = if opens && closes {
        format!("\n{indent}{unit}\n{indent}")
    } else if opens {
        format!("\n{indent}{unit}")
    } else {
        format!("\n{indent}")
    };
    let cursor_len = if opens && closes {
        1 + indent.chars().count() + unit.chars().count()
    } else {
        ins.chars().count()
    };
    s.replace_range(b0..b1, &ins);
    c0 + cursor_len
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Woord-prefix vóór de cursor: (start-tekenindex, prefix).
pub fn word_prefix(s: &str, ci: usize) -> (usize, String) {
    let b = byte_at(s, ci);
    let before = &s[..b];
    let mut start = b;
    for (i, c) in before.char_indices().rev() {
        if is_word(c) || c == '$' {
            start = i;
            if c == '$' {
                break;
            }
        } else {
            break;
        }
    }
    (char_at(s, start), s[start..b].to_string())
}

/// Woorden uit document + keywords die met prefix beginnen.
pub fn completions(s: &str, prefix: &str, keywords: &[&str], limit: usize) -> Vec<String> {
    use std::collections::HashMap;
    if prefix.is_empty() {
        return Vec::new();
    }
    let lp = prefix.to_lowercase();
    let mut freq: HashMap<&str, usize> = HashMap::new();
    let mut start: Option<usize> = None;
    let bytes_len = s.len();
    for (i, c) in s.char_indices().chain(std::iter::once((bytes_len, ' '))) {
        let w = is_word(c) || (c == '$' && start.is_none());
        match (w, start) {
            (true, None) => start = Some(i),
            (false, Some(st)) => {
                let word = &s[st..i];
                if word.len() > prefix.len() && word.to_lowercase().starts_with(&lp) {
                    *freq.entry(word).or_insert(0) += 1;
                }
                start = None;
                if c == '$' {
                    start = Some(i);
                }
            }
            _ => {}
        }
    }
    // het woord dat nu getypt wordt telt één keer mee; verwijder als het maar één keer voorkomt
    let mut v: Vec<(String, usize)> = freq.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
    for k in keywords {
        if k.len() > prefix.len() && k.to_lowercase().starts_with(&lp) && !v.iter().any(|x| x.0 == *k) {
            v.push((k.to_string(), 0));
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.len().cmp(&b.0.len())).then(a.0.cmp(&b.0)));
    v.into_iter().map(|x| x.0).take(limit).collect()
}

/// Alle voorkomens (byte-bereiken). Hoofdletterongevoelig werkt op ASCII.
pub fn find_all(s: &str, q: &str, case: bool) -> Vec<(usize, usize)> {
    if q.is_empty() {
        return Vec::new();
    }
    let limit = 100_000;
    if case {
        s.match_indices(q).take(limit).map(|(i, m)| (i, i + m.len())).collect()
    } else {
        let hs = s.to_ascii_lowercase();
        let qs = q.to_ascii_lowercase();
        hs.match_indices(qs.as_str()).take(limit).map(|(i, m)| (i, i + m.len())).collect()
    }
}

// ─────────── Zoekopdracht met opties (hoofdletters, heel woord, regex) ───────────

/// Een zoekopdracht zoals de zoekbalk en *Zoeken in bestanden* die opbouwen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Query {
    pub text: String,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

/// Gecompileerde zoekopdracht.
pub struct Matcher {
    q: Query,
    re: Option<regex::Regex>,
}

impl Query {
    #[cfg(test)]
    pub fn literal(text: &str, case: bool) -> Query {
        Query { text: text.to_string(), case, ..Default::default() }
    }
    /// Compileert de zoekopdracht. Een ongeldige reguliere expressie geeft een foutmelding.
    pub fn matcher(&self) -> Result<Matcher, String> {
        let re = if self.regex {
            let r = regex::RegexBuilder::new(&self.text)
                .case_insensitive(!self.case)
                .multi_line(true)
                .crlf(true)
                .size_limit(1 << 22)
                .build()
                .map_err(|e| match e {
                    regex::Error::Syntax(s) => s.lines().last().unwrap_or("ongeldige expressie").trim().to_string(),
                    regex::Error::CompiledTooBig(_) => "expressie is te groot".to_string(),
                    _ => "ongeldige expressie".to_string(),
                })?;
            Some(r)
        } else {
            None
        };
        Ok(Matcher { q: self.clone(), re })
    }
}

fn word_bounded(s: &str, a: usize, b: usize) -> bool {
    let before = s[..a].chars().next_back();
    let after = s[b..].chars().next();
    let first = s[a..b].chars().next();
    let last = s[a..b].chars().next_back();
    // grens alleen eisen waar de match zelf met een woordteken begint/eindigt
    let ok_start = !(first.is_some_and(is_word) && before.is_some_and(is_word));
    let ok_end = !(last.is_some_and(is_word) && after.is_some_and(is_word));
    ok_start && ok_end
}

impl Matcher {
    /// Alle niet-lege voorkomens als byte-bereiken (maximaal 100.000).
    pub fn find_all(&self, s: &str) -> Vec<(usize, usize)> {
        if self.q.text.is_empty() {
            return Vec::new();
        }
        let raw: Vec<(usize, usize)> = match &self.re {
            Some(re) => re
                .find_iter(s)
                .filter(|m| !m.is_empty())
                .map(|m| (m.start(), m.end()))
                .take(100_000)
                .collect(),
            None => find_all(s, &self.q.text, self.q.case),
        };
        if self.q.word {
            raw.into_iter().filter(|&(a, b)| word_bounded(s, a, b)).collect()
        } else {
            raw
        }
    }

    /// Vervangtekst voor de match `a..b` in `s`. Bij regex worden `$1`, `${naam}` ingevuld.
    pub fn replacement(&self, s: &str, a: usize, b: usize, rep: &str) -> String {
        if let Some(re) = &self.re {
            // opnieuw matchen vanaf het begin van de match, zodat ankers en groepen kloppen
            if let Some(c) = re.captures_at(s, a).filter(|c| c.get(0).map(|m| (m.start(), m.end())) == Some((a, b))) {
                let mut out = String::new();
                c.expand(rep, &mut out);
                return out;
            }
        }
        rep.to_string()
    }

    /// Is `a..b` in `s` precies een match? (voor *Vervangen* van de huidige selectie)
    pub fn is_match_at(&self, s: &str, a: usize, b: usize) -> bool {
        a < b && self.find_all(s).iter().any(|&r| r == (a, b))
    }

    /// Vervangt alle voorkomens. Geeft (nieuwe tekst, aantal) terug.
    pub fn replace_all(&self, s: &str, rep: &str) -> (String, usize) {
        let m = self.find_all(s);
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for &(a, b) in &m {
            out.push_str(&s[last..a]);
            out.push_str(&self.replacement(s, a, b, rep));
            last = b;
        }
        out.push_str(&s[last..]);
        (out, m.len())
    }
}

// ─────────── Haakjes en quotes automatisch sluiten ───────────

fn closer_of(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' | '\'' | '`' => Some(c),
        _ => None,
    }
}

/// Typt `ch` met automatisch sluiten van haakjes en quotes: een paar invoegen, een selectie
/// omsluiten of over een sluitteken heen typen. Geeft de nieuwe selectie terug, of `None`
/// als het teken gewoon ingevoegd moet worden. `quotes`: ook quotes koppelen.
pub fn type_char(s: &mut String, c0: usize, c1: usize, ch: char, quotes: bool) -> Option<(usize, usize)> {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let is_quote = matches!(ch, '"' | '\'' | '`');
    if is_quote && !quotes {
        return None;
    }
    let prev = s[..b0].chars().next_back();
    let next = s[b1..].chars().next();
    // over het sluitteken heen typen
    if c0 == c1 && (matches!(ch, ')' | ']' | '}') || is_quote) && next == Some(ch) {
        return Some((c0 + 1, c0 + 1));
    }
    let close = closer_of(ch)?;
    if c0 != c1 {
        let inner = s[b0..b1].to_string();
        s.replace_range(b0..b1, &format!("{ch}{inner}{close}"));
        let n = inner.chars().count();
        return Some((c0 + 1, c0 + 1 + n));
    }
    let next_ok = match next {
        None => true,
        Some(n) => n.is_whitespace() || matches!(n, ')' | ']' | '}' | ',' | ';' | ':' | '>'),
    };
    if !next_ok {
        return None;
    }
    // geen quotepaar na een woordteken (it's) of escape
    if is_quote && prev.is_some_and(|p| is_word(p) || p == ch || p == '\\') {
        return None;
    }
    s.insert(b0, close);
    s.insert(b0, ch);
    Some((c0 + 1, c0 + 1))
}

/// Backspace tussen een leeg paar (`(|)`, `"|"`) verwijdert beide tekens. Geeft de nieuwe cursor terug.
pub fn backspace_pair(s: &mut String, c0: usize, c1: usize) -> Option<usize> {
    if c0 != c1 || c0 == 0 {
        return None;
    }
    let b = byte_at(s, c0);
    let prev = s[..b].chars().next_back()?;
    let next = s[b..].chars().next()?;
    if closer_of(prev) != Some(next) {
        return None;
    }
    s.replace_range(b - prev.len_utf8()..b + next.len_utf8(), "");
    Some(c0 - 1)
}

// ─────────── Regels verplaatsen ───────────

/// Verplaatst de regels van de selectie (anker `a`, cursor `c`) één regel omhoog of omlaag.
/// Geeft de nieuwe (anker, cursor) terug, of `None` aan de rand van het bestand.
pub fn move_lines(s: &mut String, a: usize, c: usize, up: bool) -> Option<(usize, usize)> {
    let (lo, hi) = sorted(a, c);
    let lb = byte_at(s, lo);
    let mut hb = byte_at(s, hi);
    // een selectie die op kolom 0 van de volgende regel eindigt, telt die regel niet mee
    if hi > lo && hb > lb && s.as_bytes()[hb - 1] == b'\n' {
        hb -= 1;
    }
    let start = s[..lb].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let end = s[hb..].find('\n').map(|p| p + hb).unwrap_or(s.len());
    let block = s[start..end].to_string();
    if up {
        if start == 0 {
            return None;
        }
        let pstart = s[..start - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let prev = s[pstart..start - 1].to_string();
        s.replace_range(pstart..end, &format!("{block}\n{prev}"));
        let shift = prev.chars().count() + 1;
        Some((a - shift, c - shift))
    } else {
        if end >= s.len() {
            return None;
        }
        let nend = s[end + 1..].find('\n').map(|p| p + end + 1).unwrap_or(s.len());
        let next = s[end + 1..nend].to_string();
        s.replace_range(start..nend, &format!("{next}\n{block}"));
        let shift = next.chars().count() + 1;
        Some((a + shift, c + shift))
    }
}

// ─────────── Selectie uitbreiden ───────────

/// Alle haakjesparen `(open, sluit)` als byte-posities (strings en commentaar niet overgeslagen).
fn bracket_pairs(s: &str) -> Vec<(usize, usize)> {
    let mut stack: Vec<(char, usize)> = Vec::new();
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' | '{' => stack.push((c, i)),
            ')' | ']' | '}' => {
                let want = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if let Some(p) = stack.iter().rposition(|x| x.0 == want) {
                    out.push((stack[p].1, i));
                    stack.truncate(p);
                }
            }
            _ => {}
        }
    }
    out
}

/// Breidt de selectie stapsgewijs uit: woord → inhoud van string/haakjes → met haakjes →
/// regel → hele tekst. Geeft de nieuwe selectie (tekenindexen) terug.
pub fn expand_selection(s: &str, c0: usize, c1: usize) -> Option<(usize, usize)> {
    let (c0, c1) = sorted(c0, c1);
    let (b0, b1) = (byte_at(s, c0), byte_at(s, c1));
    let mut cands: Vec<(usize, usize)> = Vec::new();
    // woord
    let ws = s[..b0].char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map(|(i, _)| i).unwrap_or(b0);
    let we = s[b1..].char_indices().find(|(_, c)| !is_word(*c)).map(|(i, _)| i + b1).unwrap_or(s.len());
    cands.push((ws, we));
    // strings op de huidige regel
    let ls = s[..b0].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let le = s[b1..].find('\n').map(|p| p + b1).unwrap_or(s.len());
    let line = &s[ls..le];
    for q in ['"', '\'', '`'] {
        let mut open: Option<usize> = None;
        let mut prev_bs = false;
        for (i, c) in line.char_indices() {
            if c == q && !prev_bs {
                match open.take() {
                    Some(o) => {
                        cands.push((ls + o + 1, ls + i));
                        cands.push((ls + o, ls + i + 1));
                    }
                    None => open = Some(i),
                }
            }
            prev_bs = c == '\\' && !prev_bs;
        }
    }
    // haakjes
    for (o, c) in bracket_pairs(s) {
        if o <= b0 && c >= b1 {
            cands.push((o + 1, c));
            cands.push((o, c + 1));
        }
    }
    // regel(s): eerst zonder inspringing, dan helemaal
    let t = &s[ls..le];
    let lead = t.len() - t.trim_start().len();
    let trail = t.len() - t.trim_end().len();
    if lead + trail < t.len() {
        cands.push((ls + lead, le - trail));
    }
    cands.push((ls, le));
    cands.push((0, s.len()));
    cands
        .into_iter()
        .filter(|&(x, y)| x <= b0 && y >= b1 && (x, y) != (b0, b1))
        .min_by_key(|&(x, y)| y - x)
        .map(|(x, y)| (char_at(s, x), char_at(s, y)))
}

/// Witruimte aan regeleinden weghalen. Geeft de nieuwe positie van teken-index `track` terug.
pub fn trim_trailing_ws(s: &mut String, track: usize) -> usize {
    let mut edits = Vec::new();
    let mut ci = 0;
    for line in s.split('\n') {
        let n = line.chars().count();
        let t = line.trim_end_matches([' ', '\t']).chars().count();
        if t < n {
            edits.push((ci + t, ci + n, String::new()));
        }
        ci += n + 1;
    }
    if edits.is_empty() {
        return track;
    }
    apply_edits(s, &edits, track)
}

/// Past meerdere niet-overlappende bewerkingen toe (tekenbereiken in de oorspronkelijke
/// tekst). Geeft de nieuwe positie van teken-index `track` terug.
pub fn apply_edits(s: &mut String, edits: &[(usize, usize, String)], track: usize) -> usize {
    let mut v: Vec<&(usize, usize, String)> = edits.iter().collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut pos = track;
    let mut last_start = usize::MAX;
    for (a, b, t) in v {
        let (a, b) = (*a.min(b), *a.max(b));
        if b > last_start {
            continue; // overlapt met een eerder toegepaste bewerking
        }
        last_start = a;
        let (ba, bb) = (byte_at(s, a), byte_at(s, b));
        s.replace_range(ba..bb, t);
        let n = t.chars().count();
        if track >= b {
            pos = pos + n - (b - a);
        } else if track > a {
            pos = a + n;
        }
    }
    pos
}

/// Hoe een lokale variabele gedeclareerd wordt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarStyle {
    /// `$naam = …;`
    Php,
    /// `const naam = …;`
    Js,
    /// `naam = …`
    Python,
    /// `let naam = …;`
    Rust,
}

/// Naamvoorstel voor een uitdrukking: het laatste woord (zonder `get`), anders `waarde`.
pub fn suggest_name(expr: &str) -> String {
    let words: Vec<&str> = expr
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| w.chars().next().map(|c| c.is_alphabetic() || c == '_').unwrap_or(false))
        .collect();
    let Some(w) = words.last() else { return "waarde".into() };
    let w = w.strip_prefix("get").filter(|r| r.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)).unwrap_or(w);
    let mut c = w.chars();
    let first = c.next().map(|f| f.to_lowercase().to_string()).unwrap_or_default();
    let n = format!("{first}{}", c.as_str());
    if n.is_empty() || matches!(n.as_str(), "new" | "this" | "self" | "true" | "false" | "null") {
        "waarde".into()
    } else {
        n
    }
}

/// Zet de selectie (char-indices, op één regel) in een nieuwe variabele op de regel erboven.
/// Geeft de char-index van de naam in de declaratie terug (om daarna te hernoemen).
pub fn extract_variable(t: &mut String, lo: usize, hi: usize, style: VarStyle) -> Option<usize> {
    let (b0, b1) = (byte_at(t, lo.min(hi)), byte_at(t, lo.max(hi)));
    let expr = t[b0..b1].trim().to_string();
    if expr.is_empty() || expr.contains('\n') {
        return None;
    }
    let expr = expr.trim_end_matches(';').trim().to_string();
    let base = suggest_name(&expr);
    let mut name = base.clone();
    let mut n = 2;
    let taken = |nm: &str| {
        let m = Query { text: nm.to_string(), case: true, word: true, regex: false };
        m.matcher().map(|m| !m.find_all(t).is_empty()).unwrap_or(false)
    };
    while taken(&name) {
        name = format!("{base}{n}");
        n += 1;
    }
    let var = if style == VarStyle::Php { format!("${name}") } else { name.clone() };
    let line_start = t[..b0].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let indent: String = t[line_start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let decl = match style {
        VarStyle::Php => format!("{indent}{var} = {expr};\n"),
        VarStyle::Js => format!("{indent}const {var} = {expr};\n"),
        VarStyle::Python => format!("{indent}{var} = {expr}\n"),
        VarStyle::Rust => format!("{indent}let {var} = {expr};\n"),
    };
    // eerst de selectie vervangen (die ligt achter het invoegpunt), dan de declaratie invoegen
    let (s0, s1) = {
        // alleen het niet-witruimte-deel van de selectie vervangen
        let sel = &t[b0..b1];
        let lead = sel.len() - sel.trim_start().len();
        let trail = sel.len() - sel.trim_end().len();
        let semi = if sel.trim().ends_with(';') && !sel.trim().trim_end_matches(';').is_empty() { sel.trim_end().len() - sel.trim_end().trim_end_matches(';').len() } else { 0 };
        (b0 + lead, b1 - trail - semi)
    };
    t.replace_range(s0..s1, &var);
    t.insert_str(line_start, &decl);
    let name_byte = line_start + decl.find(&var).unwrap_or(indent.len());
    Some(char_at(t, name_byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions() {
        let s = "ab\nçd\n\nx";
        assert_eq!(line_col(s, 0), (0, 0));
        assert_eq!(line_col(s, 4), (1, 1));
        assert_eq!(line_col(s, 7), (3, 0));
        assert_eq!(char_of_line_col(s, 1, 1), 4);
        assert_eq!(char_of_line_col(s, 1, 99), 5);
        assert_eq!(char_of_line_col(s, 2, 0), 6);
        assert_eq!(char_of_line_col(s, 99, 0), 8);
        assert_eq!(line_count(s), 4);
    }

    #[test]
    fn dup_delete() {
        let mut s = String::from("a\nbé\nc");
        let sel = duplicate_lines(&mut s, 3, 3);
        assert_eq!(s, "a\nbé\nbé\nc");
        assert_eq!(sel, (6, 6));
        let c = delete_lines(&mut s, 6, 6);
        assert_eq!(s, "a\nbé\nc");
        assert_eq!(c, 5);
        let c = delete_lines(&mut s, 5, 5);
        assert_eq!(s, "a\nbé");
        assert_eq!(c, 2);
        let mut one = String::from("x");
        delete_lines(&mut one, 0, 0);
        assert_eq!(one, "");
    }

    #[test]
    fn comments() {
        let mut s = String::from("  a\n  b\n");
        let sel = toggle_comment(&mut s, 0, 5, "//");
        assert_eq!(s, "  // a\n  // b\n");
        toggle_comment(&mut s, sel.0, sel.1, "//");
        assert_eq!(s, "  a\n  b\n");
        let mut s = String::from("x\ny");
        let c = toggle_comment(&mut s, 0, 0, "#");
        assert_eq!(s, "# x\ny");
        assert_eq!(c, (4, 4));
    }

    #[test]
    fn indent() {
        let mut s = String::from("a\nb");
        let sel = indent_lines(&mut s, 0, 3, "    ");
        assert_eq!(s, "    a\n    b");
        outdent_lines(&mut s, sel.0, sel.1, "    ");
        assert_eq!(s, "a\nb");
    }

    #[test]
    fn newline() {
        let mut s = String::from("    if (x) {}");
        let c = smart_newline(&mut s, 12, 12, "    ", false);
        assert_eq!(s, "    if (x) {\n        \n    }");
        assert_eq!(c, 21);
        let mut s = String::from("  abc");
        let c = smart_newline(&mut s, 5, 5, "    ", false);
        assert_eq!(s, "  abc\n  ");
        assert_eq!(c, 8);
        let mut s = String::from("def f():");
        smart_newline(&mut s, 8, 8, "    ", true);
        assert_eq!(s, "def f():\n    ");
        let mut s = String::from("<div></div>");
        smart_newline(&mut s, 5, 5, "  ", false);
        assert_eq!(s, "<div>\n  \n</div>");
    }

    #[test]
    fn complete() {
        let s = "$user = getUser(); $username; getUsers(); $u";
        let (st, p) = word_prefix(s, s.chars().count());
        assert_eq!(p, "$u");
        assert_eq!(st, s.chars().count() - 2);
        let c = completions(s, "$u", &[], 10);
        assert!(c.contains(&"$user".to_string()));
        assert!(c.contains(&"$username".to_string()));
        let c = completions(s, "getu", &["get"], 10);
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn fuzz_ops() {
        let alphabet: Vec<char> = "ab \n\t{}()[]:<>/é🎉".chars().collect();
        let mut seed: u64 = 99;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..4000 {
            let len = (rnd() % 20) as usize;
            let base: String = (0..len).map(|_| alphabet[(rnd() % alphabet.len() as u64) as usize]).collect();
            let n = base.chars().count();
            let a = (rnd() as usize) % (n + 1);
            let b = (rnd() as usize) % (n + 1);
            for op in 0..7 {
                let mut s = base.clone();
                let r = match op {
                    0 => { let x = duplicate_lines(&mut s, a, b); x.1 }
                    1 => delete_lines(&mut s, a, b),
                    2 => toggle_comment(&mut s, a, b, "//").1,
                    3 => indent_lines(&mut s, a, b, "  ").1,
                    4 => outdent_lines(&mut s, a, b, "  ").1,
                    5 => smart_newline(&mut s, a, b, "    ", true),
                    _ => { let _ = word_prefix(&s, a); let _ = line_col(&s, a); a }
                };
                assert!(r <= s.chars().count(), "op {op} {base:?} {a} {b} -> {s:?} {r}");
            }
        }
    }

    #[test]
    fn finding() {
        assert_eq!(find_all("Aa aA", "aa", false), vec![(0, 2), (3, 5)]);
        assert_eq!(find_all("Aa aA", "aa", true), vec![]);
        assert_eq!(find_all("éa ÉA", "a", false), vec![(2, 3), (6, 7)]);
    }

    #[test]
    fn query_options() {
        let m = |t: &str, case, word, regex| Query { text: t.into(), case, word, regex }.matcher().unwrap();
        // heel woord
        assert_eq!(m("foo", false, true, false).find_all("foo food Foo _foo"), vec![(0, 3), (9, 12)]);
        assert_eq!(m("$x", true, true, false).find_all("$x $xy a$x"), vec![(0, 2), (8, 10)]);
        // regex, hoofdletterongevoelig, lege matches overgeslagen
        assert_eq!(m(r"f\w+", false, false, true).find_all("Foo bar fiets"), vec![(0, 3), (8, 13)]);
        assert_eq!(m(r"^", false, false, true).find_all("a\nb"), vec![]);
        assert_eq!(m(r"^b", true, false, true).find_all("a\nb"), vec![(2, 3)]);
        // vervangen met groepen
        let r = m(r"(\w+)@(\w+)", true, false, true);
        assert_eq!(r.replace_all("jan@x, piet@y", "$2:$1"), ("x:jan, y:piet".to_string(), 2));
        assert!(r.is_match_at("a jan@x", 2, 7));
        assert!(!r.is_match_at("a jan@x", 3, 7));
        // letterlijk: geen $-expansie
        assert_eq!(m("a", true, false, false).replace_all("aba", "$1"), ("$1b$1".to_string(), 2));
        // ongeldige regex
        assert!(Query { text: "(".into(), regex: true, ..Default::default() }.matcher().is_err());
    }

    #[test]
    fn auto_close() {
        let t = |s: &str, a: usize, b: usize, ch: char| {
            let mut s = s.to_string();
            let r = type_char(&mut s, a, b, ch, true);
            (s, r)
        };
        assert_eq!(t("f", 1, 1, '('), ("f()".into(), Some((2, 2))));
        assert_eq!(t("f()", 2, 2, ')'), ("f()".into(), Some((3, 3))));
        assert_eq!(t("x = ;", 4, 4, '"'), ("x = \"\";".into(), Some((5, 5))));
        assert_eq!(t("\"ab\"", 3, 3, '"'), ("\"ab\"".into(), Some((4, 4))));
        // niet koppelen vóór een woord of na een woordteken
        assert_eq!(t("abc", 0, 0, '('), ("abc".into(), None));
        assert_eq!(t("it", 2, 2, '\''), ("it".into(), None));
        // selectie omsluiten
        assert_eq!(t("a bc d", 2, 4, '['), ("a [bc] d".into(), Some((3, 5))));
        assert_eq!(t("a bc d", 4, 2, '\''), ("a 'bc' d".into(), Some((3, 5))));
        // quotes uit
        let mut s = String::from("x");
        assert_eq!(type_char(&mut s, 1, 1, '\'', false), None);
        // backspace
        let mut s = String::from("f(é)");
        assert_eq!(backspace_pair(&mut s, 2, 2), None);
        let mut s = String::from("f()");
        assert_eq!(backspace_pair(&mut s, 2, 2), Some(1));
        assert_eq!(s, "f");
    }

    #[test]
    fn moving_lines() {
        let mut s = String::from("a\nbb\nc");
        assert_eq!(move_lines(&mut s, 3, 3, true), Some((1, 1)));
        assert_eq!(s, "bb\na\nc");
        assert_eq!(move_lines(&mut s, 0, 0, true), None);
        assert_eq!(move_lines(&mut s, 1, 1, false), Some((3, 3)));
        assert_eq!(s, "a\nbb\nc");
        assert_eq!(move_lines(&mut s, 5, 5, false), None);
        // meerdere regels; selectie die op kolom 0 eindigt
        let mut s = String::from("1\n2\n3\n4");
        assert_eq!(move_lines(&mut s, 2, 6, false), Some((4, 8)));
        assert_eq!(s, "1\n4\n2\n3");
        assert_eq!(move_lines(&mut s, 4, 7, true), Some((2, 5)));
        assert_eq!(s, "1\n2\n3\n4");
    }

    #[test]
    fn expanding_selection() {
        let s = "if (foo(\"a b\", x)) {\n    run();\n}";
        let mut sel = (11, 11); // vóór de b in "a b"
        let mut seen = Vec::new();
        while let Some(n) = expand_selection(s, sel.0, sel.1) {
            assert!(n.0 <= sel.0 && n.1 >= sel.1 && n != sel);
            sel = n;
            let (b0, b1) = (byte_at(s, n.0), byte_at(s, n.1));
            seen.push(s[b0..b1].to_string());
        }
        assert_eq!(seen[0], "b");
        assert_eq!(seen[1], "a b");
        assert_eq!(seen[2], "\"a b\"");
        assert_eq!(seen[3], "\"a b\", x");
        assert_eq!(seen[4], "(\"a b\", x)");
        assert_eq!(seen.last().unwrap(), s);
    }

    #[test]
    fn extracting() {
        assert_eq!(suggest_name("$user->getNaam()"), "naam");
        assert_eq!(suggest_name("prijs * 1.21"), "prijs");
        assert_eq!(suggest_name("42"), "waarde");
        assert_eq!(suggest_name("new Foo()"), "foo");
        let mut t = String::from("<?php\nfunction f($user) {\n    echo strtoupper($user->getNaam());\n}\n");
        let lo = t.find("$user->getNaam()").unwrap();
        let hi = lo + "$user->getNaam()".len();
        let (lo, hi) = (char_at(&t, lo), char_at(&t, hi));
        let at = extract_variable(&mut t, lo, hi, VarStyle::Php).unwrap();
        assert_eq!(t, "<?php\nfunction f($user) {\n    $naam = $user->getNaam();\n    echo strtoupper($naam);\n}\n");
        assert_eq!(t.chars().skip(at).take(5).collect::<String>(), "$naam");
        // naam bestaat al: nummer erachter; puntkomma in de selectie blijft staan
        let mut j = String::from("const naam = 1;\nlog(a.naam + 1);\n");
        let s0 = j.find("a.naam + 1").unwrap();
        extract_variable(&mut j, s0, s0 + "a.naam + 1".len(), VarStyle::Js).unwrap();
        assert_eq!(j, "const naam = 1;\nconst naam2 = a.naam + 1;\nlog(naam2);\n");
        let mut py = String::from("def f(x):\n    return x * 2\n");
        let s0 = py.find("x * 2").unwrap();
        extract_variable(&mut py, s0, s0 + 5, VarStyle::Python).unwrap();
        assert_eq!(py, "def f(x):\n    x2 = x * 2\n    return x2\n");
        // meerdere regels of leeg: niet
        let mut m = String::from("a(\n1)");
        assert!(extract_variable(&mut m, 0, 4, VarStyle::Js).is_none());
        assert!(extract_variable(&mut m, 1, 1, VarStyle::Js).is_none());
    }

    #[test]
    fn trimming() {
        let mut s = String::from("a  \nbé\t \n\nc ");
        assert_eq!(trim_trailing_ws(&mut s, 10), 6);
        assert_eq!(s, "a\nbé\n\nc");
    }

    #[test]
    fn multi_edits() {
        let mut s = String::from("<?php\n$x = new Foo\n");
        // hoofdbewerking: "Foo" → "FooBar()", extra: use-regel na <?php
        let p = apply_edits(&mut s, &[(15, 18, "FooBar()".into()), (5, 5, "\nuse A\\FooBar;".into())], 18);
        assert_eq!(s, "<?php\nuse A\\FooBar;\n$x = new FooBar()\n");
        assert_eq!(p, 18 + 5 + 14);
        let mut s = String::from("abc");
        assert_eq!(apply_edits(&mut s, &[(1, 2, "XYZ".into())], 3), 5);
        assert_eq!(s, "aXYZc");
    }
}
