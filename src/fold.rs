//! Code folding: bepaalt welke regelblokken ingeklapt kunnen worden.
//!
//! Een bereik is `(start, eind)` (0-gebaseerde regels, eind ≥ start+1): regel
//! `start` blijft zichtbaar, regels `start+1 ..= eind` worden verborgen. Bij
//! accolades blijft de regel met de sluitende accolade zichtbaar (zoals in VS Code).

use crate::highlight::{self, Kind, Lang};

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];

fn line_starts(t: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, b) in t.bytes().enumerate() {
        if b == b'\n' {
            v.push(i + 1);
        }
    }
    v
}

fn line_text<'a>(text: &'a str, starts: &[usize], l: usize) -> &'a str {
    let a = starts.get(l).copied().unwrap_or(text.len());
    let b = starts.get(l + 1).map(|x| x - 1).unwrap_or(text.len());
    &text[a..b.max(a)]
}

fn line_of(starts: &[usize], byte: usize) -> usize {
    match starts.binary_search(&byte) {
        Ok(l) => l,
        Err(l) => l - 1,
    }
}

/// Alle inklapbare bereiken, gesorteerd op beginregel (één per beginregel, de grootste).
pub fn ranges(text: &str, lang: Lang) -> Vec<(usize, usize)> {
    if text.len() > 3_000_000 {
        return Vec::new();
    }
    let starts = line_starts(text);
    let mut out: Vec<(usize, usize)> = Vec::new();
    let spans = if matches!(lang, Lang::Plain | Lang::Markdown) { Vec::new() } else { highlight::highlight(text, lang) };
    match lang {
        Lang::Python | Lang::Yaml => indent_ranges(text, &mut out),
        Lang::Markdown => markdown_ranges(text, &mut out),
        Lang::Plain => {}
        _ => {
            bracket_ranges(text, &spans, &starts, &mut out);
            if lang == Lang::Html || lang == Lang::Php {
                tag_ranges(text, &spans, &starts, &mut out);
            }
        }
    }
    // meerregelig commentaar (alle talen met een highlighter)
    if !spans.is_empty() {
        let mut i = 0;
        while i < spans.len() {
            if spans[i].2 == Kind::Comment {
                let a = spans[i].0;
                let mut b = spans[i].1;
                // aaneengesloten commentaarregels (bijv. // … // …) samenvoegen
                let mut j = i + 1;
                while j < spans.len() && (spans[j].2 == Kind::Comment || text[spans[j].0..spans[j].1].trim().is_empty()) {
                    if spans[j].2 == Kind::Comment {
                        b = spans[j].1;
                    }
                    j += 1;
                }
                let (la, lb) = (line_of(&starts, a), line_of(&starts, b.saturating_sub(1).max(a)));
                if lb > la {
                    out.push((la, lb));
                }
                i = j;
            } else {
                i += 1;
            }
        }
    }
    out.retain(|r| r.1 > r.0);
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    out.dedup_by_key(|r| r.0);
    out
}

fn bracket_ranges(text: &str, spans: &[(usize, usize, Kind)], starts: &[usize], out: &mut Vec<(usize, usize)>) {
    let mut stack: Vec<(u8, usize)> = Vec::new(); // (teken, regel)
    let b = text.as_bytes();
    for &(s, e, k) in spans {
        if matches!(k, Kind::Str | Kind::Comment) {
            continue;
        }
        for (i, &c) in b[s..e].iter().enumerate() {
            match c {
                b'{' | b'[' | b'(' => stack.push((c, line_of(starts, s + i))),
                b'}' | b']' | b')' => {
                    let open = match c {
                        b'}' => b'{',
                        b']' => b'[',
                        _ => b'(',
                    };
                    if let Some(p) = stack.iter().rposition(|x| x.0 == open) {
                        let (_, mut ol) = stack[p];
                        stack.truncate(p);
                        let cl = line_of(starts, s + i);
                        // `{` alleen op een regel (PSR/Allman-stijl): blok begint bij de declaratie erboven
                        if open == b'{' && ol > 0 {
                            let this = line_text(text, starts, ol).trim();
                            let prev = line_text(text, starts, ol - 1).trim_end();
                            if this.starts_with('{') && !prev.trim().is_empty() && !prev.ends_with([';', '{', '}', ',']) {
                                ol -= 1;
                            }
                        }
                        // regel met de sluiter blijft zichtbaar
                        if cl >= ol + 2 {
                            out.push((ol, cl - 1));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn tag_ranges(text: &str, spans: &[(usize, usize, Kind)], starts: &[usize], out: &mut Vec<(usize, usize)>) {
    let b = text.as_bytes();
    let mut stack: Vec<(String, usize)> = Vec::new();
    for &(s, e, k) in spans {
        if k != Kind::Tag {
            continue;
        }
        // tag-spans bevatten "<naam" of "</naam"
        let t = &text[s..e];
        let Some(rest) = t.strip_prefix('<') else { continue };
        let (closing, name) = match rest.strip_prefix('/') {
            Some(n) => (true, n),
            None => (false, rest),
        };
        let name: String = name.chars().take_while(|c| c.is_alphanumeric() || *c == '-' || *c == ':').collect::<String>().to_ascii_lowercase();
        if name.is_empty() || VOID.contains(&name.as_str()) {
            continue;
        }
        let line = line_of(starts, s);
        if closing {
            if let Some(p) = stack.iter().rposition(|x| x.0 == name) {
                let ol = stack[p].1;
                stack.truncate(p);
                if line >= ol + 2 {
                    out.push((ol, line - 1));
                }
            }
        } else {
            // zelfsluitend (<x/>)? zoek het einde van de tag
            let end = b[e..].iter().position(|&c| c == b'>').map(|p| e + p);
            let self_closing = end.map(|p| p > 0 && b[p - 1] == b'/').unwrap_or(false);
            if !self_closing {
                stack.push((name, line));
            }
        }
    }
}

fn indent_of(l: &str) -> Option<usize> {
    if l.trim().is_empty() {
        return None;
    }
    Some(l.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum())
}

fn indent_ranges(text: &str, out: &mut Vec<(usize, usize)>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let ind: Vec<Option<usize>> = lines.iter().map(|l| indent_of(l)).collect();
    for i in 0..lines.len() {
        let Some(base) = ind[i] else { continue };
        let mut end = i;
        let mut j = i + 1;
        while j < lines.len() {
            match ind[j] {
                Some(x) if x > base => {
                    end = j;
                }
                Some(_) => break,
                None => {}
            }
            j += 1;
        }
        if end > i {
            out.push((i, end));
        }
    }
}

fn markdown_ranges(text: &str, out: &mut Vec<(usize, usize)>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let level = |l: &str| -> Option<usize> {
        let n = l.chars().take_while(|c| *c == '#').count();
        (n > 0 && n <= 6 && l[n..].starts_with(' ')).then_some(n)
    };
    let mut in_code = false;
    let heads: Vec<Option<usize>> = lines
        .iter()
        .map(|l| {
            if l.trim_start().starts_with("```") {
                in_code = !in_code;
                return None;
            }
            if in_code {
                None
            } else {
                level(l)
            }
        })
        .collect();
    for i in 0..lines.len() {
        let Some(h) = heads[i] else { continue };
        let mut end = lines.len() - 1;
        for (j, hj) in heads.iter().enumerate().skip(i + 1) {
            if matches!(hj, Some(x) if *x <= h) {
                end = j - 1;
                break;
            }
        }
        while end > i && lines[end].trim().is_empty() {
            end -= 1;
        }
        if end > i {
            out.push((i, end));
        }
    }
}

/// Verborgen regels (0-gebaseerd, gesorteerd) voor de ingeklapte beginregels.
pub fn hidden_lines(ranges: &[(usize, usize)], folded: &[usize]) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = ranges
        .iter()
        .filter(|r| folded.contains(&r.0))
        .map(|r| (r.0 + 1, r.1))
        .collect();
    v.sort();
    // samenvoegen (geneste ingeklapte blokken)
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 + 1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Is regel `l` verborgen?
pub fn is_hidden(hidden: &[(usize, usize)], l: usize) -> bool {
    hidden.iter().any(|&(a, b)| l >= a && l <= b)
}

/// Bytebereiken van de verborgen regels (inclusief hun regeleinde).
pub fn hidden_bytes(text: &str, hidden: &[(usize, usize)]) -> Vec<(usize, usize)> {
    if hidden.is_empty() {
        return Vec::new();
    }
    let starts = line_starts(text);
    hidden
        .iter()
        .filter(|(a, _)| *a < starts.len())
        .map(|&(a, b)| {
            let s = starts[a];
            let e = starts.get(b + 1).copied().unwrap_or(text.len());
            (s, e)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn braces() {
        let t = "<?php\nfunction a() {\n    $x = '{';\n    if ($x) {\n        b();\n    }\n}\n$y = [\n  1,\n  2,\n];\n";
        let r = ranges(t, Lang::Php);
        assert!(r.contains(&(1, 5)), "{r:?}"); // function a() { … } (sluiter op regel 6 blijft zichtbaar)
        assert!(r.contains(&(3, 4)), "{r:?}");
        assert!(r.contains(&(7, 9)), "{r:?}");
        // de '{' in de string telt niet mee
        assert_eq!(r.iter().filter(|x| x.0 == 2).count(), 0);

        // PSR-stijl: inklappen vanaf "class Groet", niet vanaf de losse "{"
        let t = "<?php\nclass Groet\n{\n    public function a()\n    {\n        return 1;\n    }\n}\n";
        let r = ranges(t, Lang::Php);
        assert!(r.contains(&(1, 6)), "{r:?}");
        assert!(r.contains(&(3, 5)), "{r:?}");
    }

    #[test]
    fn tags_and_comments() {
        let t = "<ul>\n  <li>a</li>\n  <li>b</li>\n</ul>\n<!--\nlang\ncommentaar\n-->\n<br>\n";
        let r = ranges(t, Lang::Html);
        assert!(r.contains(&(0, 2)), "{r:?}");
        assert!(r.contains(&(4, 7)), "{r:?}");
        let t = "/**\n * doc\n */\nfn x() {}\n";
        assert!(ranges(t, Lang::Rust).contains(&(0, 2)));
    }

    #[test]
    fn python_and_markdown() {
        let t = "def f():\n    a = 1\n\n    return a\nx = 2\n";
        assert_eq!(ranges(t, Lang::Python), vec![(0, 3)]);
        let t = "# Titel\ntekst\n## Sub\nmeer\n\n# Twee\nx\n";
        let r = ranges(t, Lang::Markdown);
        assert!(r.contains(&(0, 3)), "{r:?}");
        assert!(r.contains(&(2, 3)), "{r:?}");
        assert!(r.contains(&(5, 6)), "{r:?}");
    }

    #[test]
    fn hidden() {
        let r = vec![(1, 5), (3, 4), (7, 9)];
        let h = hidden_lines(&r, &[1, 3]);
        assert_eq!(h, vec![(2, 5)]);
        assert!(is_hidden(&h, 4));
        assert!(!is_hidden(&h, 1));
        let t = "a\nb\nc\nd\n";
        assert_eq!(hidden_bytes(t, &[(1, 2)]), vec![(2, 6)]);
    }
}
