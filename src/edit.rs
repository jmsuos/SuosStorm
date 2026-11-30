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
