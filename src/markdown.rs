//! Eenvoudige Markdown-parser voor het voorbeeld naast de editor (CommonMark-achtig, met
//! tabellen, doorhalen en taaklijsten uit GitHub-Markdown). Geen egui: `main.rs` tekent de blokken.

/// Een stuk tekst met één opmaak.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// doel van een link (of bron van een afbeelding)
    pub link: Option<String>,
    pub image: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// inspringniveau (0 = bovenste niveau)
    pub depth: usize,
    /// opsommingsteken: `None` voor `-`/`*`/`+`, anders het nummer
    pub number: Option<u64>,
    /// taaklijst: `Some(true)` voor `[x]`
    pub task: Option<bool>,
    pub text: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    /// (taal, code)
    Code(String, String),
    Quote(Vec<Block>),
    List(Vec<Item>),
    Rule,
    Table { align: Vec<Align>, head: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>> },
}

/// Regel `---`, `***` of `___` (minstens drie, spaties toegestaan).
fn is_rule(l: &str) -> bool {
    let t: String = l.trim().chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

fn heading(l: &str) -> Option<(u8, &str)> {
    let t = l.trim_start();
    if l.len() - t.len() > 3 {
        return None;
    }
    let n = t.chars().take_while(|&c| c == '#').count();
    if n == 0 || n > 6 {
        return None;
    }
    let rest = &t[n..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    // afsluitende hekjes weghalen
    let rest = rest.trim();
    let rest = rest.trim_end_matches('#');
    Some((n as u8, rest.trim_end()))
}

fn fence(l: &str) -> Option<(char, usize, &str)> {
    let t = l.trim_start();
    if l.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    (n >= 3).then(|| (c, n, t[n..].trim()))
}

/// Lijstpunt: (inspringing, nummer, rest).
fn list_item(l: &str) -> Option<(usize, Option<u64>, &str)> {
    let t = l.trim_start();
    let ind = l[..l.len() - t.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    if let Some(r) = t.strip_prefix(['-', '*', '+']) {
        if r.is_empty() {
            return Some((ind, None, ""));
        }
        if r.starts_with(' ') || r.starts_with('\t') {
            return Some((ind, None, r.trim_start()));
        }
        return None;
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let r = &t[digits..];
        if let Some(r) = r.strip_prefix(['.', ')']) {
            if r.is_empty() || r.starts_with(' ') {
                return Some((ind, t[..digits].parse().ok(), r.trim_start()));
            }
        }
    }
    None
}

fn table_cells(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut code = false;
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '`' => {
                code = !code;
                cur.push(c);
            }
            '|' if !code => cells.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn table_sep(l: &str) -> Option<Vec<Align>> {
    if !l.contains('-') || !l.contains('|') {
        return None;
    }
    let cells = table_cells(l);
    let mut out = Vec::new();
    for c in cells {
        let c = c.trim();
        if c.is_empty() || !c.trim_matches(':').chars().all(|x| x == '-') || !c.contains('-') {
            return None;
        }
        out.push(match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        });
    }
    Some(out)
}

/// Zet Markdown om in blokken.
pub fn parse(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(inline(&join_para(para))));
            para.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.trim().is_empty() {
            flush(&mut para, &mut out);
            i += 1;
            continue;
        }
        // code tussen ``` of ~~~
        if let Some((c, n, info)) = fence(l) {
            flush(&mut para, &mut out);
            let lang = info.split_whitespace().next().unwrap_or("").to_string();
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() {
                if let Some((c2, n2, rest)) = fence(lines[i]) {
                    if c2 == c && n2 >= n && rest.is_empty() {
                        break;
                    }
                }
                code.push(lines[i]);
                i += 1;
            }
            out.push(Block::Code(lang, code.join("\n")));
            i += 1;
            continue;
        }
        // Setext-koppen: tekst met === of --- eronder
        if !para.is_empty() && para.len() == 1 {
            let t = l.trim();
            if !t.is_empty() && t.chars().all(|c| c == '=') {
                out.push(Block::Heading(1, inline(para[0].trim())));
                para.clear();
                i += 1;
                continue;
            }
            if t.len() >= 2 && t.chars().all(|c| c == '-') {
                out.push(Block::Heading(2, inline(para[0].trim())));
                para.clear();
                i += 1;
                continue;
            }
        }
        if let Some((n, t)) = heading(l) {
            flush(&mut para, &mut out);
            out.push(Block::Heading(n, inline(t)));
            i += 1;
            continue;
        }
        if is_rule(l) {
            flush(&mut para, &mut out);
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if l.trim_start().starts_with('>') {
            flush(&mut para, &mut out);
            let mut inner = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                let t = lines[i].trim_start();
                let t = t.strip_prefix('>').map(|r| r.strip_prefix(' ').unwrap_or(r)).unwrap_or(t);
                inner.push(t);
                i += 1;
            }
            out.push(Block::Quote(parse(&inner.join("\n"))));
            continue;
        }
        // tabel: kopregel met | en daaronder een scheidingsregel
        if l.contains('|') && para.is_empty() {
            if let Some(align) = lines.get(i + 1).and_then(|s| table_sep(s)) {
                let head: Vec<Vec<Span>> = table_cells(l).iter().map(|c| inline(c)).collect();
                if head.len() == align.len() {
                    let mut rows = Vec::new();
                    i += 2;
                    while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                        let mut r: Vec<Vec<Span>> = table_cells(lines[i]).iter().map(|c| inline(c)).collect();
                        r.resize(head.len(), Vec::new());
                        rows.push(r);
                        i += 1;
                    }
                    out.push(Block::Table { align, head, rows });
                    continue;
                }
            }
        }
        if list_item(l).is_some() && (para.is_empty() || list_item(l).map(|x| !x.2.is_empty()).unwrap_or(false)) {
            flush(&mut para, &mut out);
            let (base, first, _) = list_item(l).unwrap_or((0, None, ""));
            let ordered = first.is_some();
            let mut items: Vec<Item> = Vec::new();
            // inspringing per niveau
            let mut levels: Vec<usize> = Vec::new();
            let mut text: Vec<String> = Vec::new();
            let finish = |items: &mut Vec<Item>, text: &mut Vec<String>| {
                if let Some(it) = items.last_mut() {
                    it.text = inline(&join_para(&text.iter().map(String::as_str).collect::<Vec<_>>()));
                }
                text.clear();
            };
            while i < lines.len() {
                let cur = lines[i];
                if cur.trim().is_empty() {
                    // lege regel: de lijst loopt door als er weer een punt volgt
                    let next = lines[i + 1..].iter().find(|x| !x.trim().is_empty());
                    match next {
                        Some(n) if list_item(n).map(|x| x.1.is_some() == ordered || x.0 > base).unwrap_or(false) => {
                            i += 1;
                            continue;
                        }
                        _ => break,
                    }
                }
                if let Some((ind, number, rest)) = list_item(cur) {
                    // ander soort lijst op het bovenste niveau: nieuwe lijst
                    if ind <= base && number.is_some() != ordered {
                        break;
                    }
                    finish(&mut items, &mut text);
                    while levels.last().map(|&x| ind < x).unwrap_or(false) {
                        levels.pop();
                    }
                    if levels.last().map(|&x| ind > x + 1).unwrap_or(true) {
                        levels.push(ind);
                    }
                    let (task, rest) = if let Some(r) = rest.strip_prefix("[ ] ") {
                        (Some(false), r)
                    } else if let Some(r) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
                        (Some(true), r)
                    } else {
                        (None, rest)
                    };
                    items.push(Item { depth: levels.len() - 1, number, task, text: Vec::new() });
                    text.push(rest.to_string());
                    i += 1;
                    continue;
                }
                // vervolgregel van het laatste punt
                if heading(cur).is_some() || fence(cur).is_some() || (is_rule(cur) && !cur.starts_with(' ')) {
                    break;
                }
                text.push(cur.trim().to_string());
                i += 1;
            }
            finish(&mut items, &mut text);
            out.push(Block::List(items));
            continue;
        }
        para.push(l);
        i += 1;
    }
    flush(&mut para, &mut out);
    out
}

/// Regels van een alinea samenvoegen; twee spaties of `\` aan het eind = harde regelovergang.
fn join_para(lines: &[&str]) -> String {
    let mut s = String::new();
    for (k, l) in lines.iter().enumerate() {
        let hard = l.ends_with("  ") || l.ends_with('\\');
        let t = l.trim();
        let t = if hard { t.strip_suffix('\\').unwrap_or(t) } else { t };
        s.push_str(t);
        if k + 1 < lines.len() {
            s.push(if hard { '\n' } else { ' ' });
        }
    }
    s
}

/// Inline-opmaak: `code`, **vet**, *cursief*, ~~doorhalen~~, [links](url), ![afbeeldingen](src)
/// en <https://…>.
pub fn inline(s: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut st = Span::default();
    let mut buf = String::new();
    let cs: Vec<char> = s.chars().collect();
    let push = |out: &mut Vec<Span>, buf: &mut String, st: &Span| {
        if !buf.is_empty() {
            out.push(Span { text: std::mem::take(buf), ..st.clone() });
        }
    };
    let find = |from: usize, pat: &[char]| -> Option<usize> {
        (from..cs.len().saturating_sub(pat.len() - 1)).find(|&k| cs[k..k + pat.len()] == *pat)
    };
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        // escape
        if c == '\\' && i + 1 < cs.len() && cs[i + 1].is_ascii_punctuation() {
            buf.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '`' {
            let n = cs[i..].iter().take_while(|&&x| x == '`').count();
            let pat = vec!['`'; n];
            if let Some(e) = find(i + n, &pat) {
                push(&mut out, &mut buf, &st);
                let code: String = cs[i + n..e].iter().collect();
                let code = if code.starts_with(' ') && code.ends_with(' ') && code.trim().len() > 0 { code[1..code.len() - 1].to_string() } else { code };
                out.push(Span { text: code, code: true, ..st.clone() });
                i = e + n;
                continue;
            }
        }
        // links en afbeeldingen
        if c == '[' || (c == '!' && cs.get(i + 1) == Some(&'[')) {
            let img = c == '!';
            let open = if img { i + 1 } else { i };
            if let Some(close) = matching(&cs, open, '[', ']') {
                if cs.get(close + 1) == Some(&'(') {
                    if let Some(end) = matching(&cs, close + 1, '(', ')') {
                        let label: String = cs[open + 1..close].iter().collect();
                        let target: String = cs[close + 2..end].iter().collect();
                        // titel ("…") achter de url weglaten
                        let url = target.split_whitespace().next().unwrap_or("").trim_matches(['<', '>']).to_string();
                        push(&mut out, &mut buf, &st);
                        if img {
                            let alt = if label.is_empty() { "afbeelding".to_string() } else { label };
                            out.push(Span { text: alt, link: Some(url), image: true, ..st.clone() });
                        } else {
                            for mut sp in inline(&label) {
                                sp.bold |= st.bold;
                                sp.italic |= st.italic;
                                sp.strike |= st.strike;
                                sp.link = Some(url.clone());
                                out.push(sp);
                            }
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        // <https://…>
        if c == '<' {
            if let Some(e) = find(i + 1, &['>']) {
                let inner: String = cs[i + 1..e].iter().collect();
                if (inner.starts_with("http://") || inner.starts_with("https://") || inner.starts_with("mailto:")) && !inner.contains(' ') {
                    push(&mut out, &mut buf, &st);
                    out.push(Span { text: inner.clone(), link: Some(inner), ..st.clone() });
                    i = e + 1;
                    continue;
                }
            }
        }
        if c == '~' && cs.get(i + 1) == Some(&'~') && (st.strike || find(i + 2, &['~', '~']).is_some()) {
            push(&mut out, &mut buf, &st);
            st.strike = !st.strike;
            i += 2;
            continue;
        }
        if c == '*' || c == '_' {
            let n = cs[i..].iter().take_while(|&&x| x == c).count().min(3);
            // `_` binnen een woord (snake_case) is geen opmaak
            let inword = c == '_' && i > 0 && cs[i - 1].is_alphanumeric() && cs.get(i + n).map(|x| x.is_alphanumeric()).unwrap_or(false);
            let before_space = cs.get(i + n).map(|x| x.is_whitespace()).unwrap_or(true);
            if !inword {
                let pat2 = [c, c];
                let can_bold = st.bold || (!before_space && find(i + 2, &pat2).is_some());
                let can_it = st.italic || (!before_space && find(i + 1, &[c]).is_some());
                if n >= 2 && can_bold {
                    push(&mut out, &mut buf, &st);
                    st.bold = !st.bold;
                    i += 2;
                    continue;
                }
                if n == 1 || (n >= 2 && !can_bold && can_it) {
                    if can_it {
                        push(&mut out, &mut buf, &st);
                        st.italic = !st.italic;
                        i += 1;
                        continue;
                    }
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    push(&mut out, &mut buf, &st);
    out
}

/// Positie van het sluitende haakje bij `cs[open]`, met nesting.
fn matching(cs: &[char], open: usize, o: char, c: char) -> Option<usize> {
    let mut depth = 0;
    for (k, &x) in cs.iter().enumerate().skip(open) {
        if x == '\\' {
            continue;
        }
        if x == o {
            depth += 1;
        } else if x == c {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// Platte tekst van spans (voor tests en tooltips).
#[cfg(test)]
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        let md = "# Titel\n\nEen *alinea*\nover twee regels.\n\n```rust\nfn main() {}\n```\n\n- een\n- twee\n  - dieper\n\n1. eerste\n2. tweede\n\n> citaat\n\n---\n\nKop 2\n-----\n";
        let b = parse(md);
        assert_eq!(b[0], Block::Heading(1, vec![Span { text: "Titel".into(), ..Default::default() }]));
        match &b[1] {
            Block::Para(s) => assert_eq!(plain(s), "Een alinea over twee regels."),
            x => panic!("{x:?}"),
        }
        assert_eq!(b[2], Block::Code("rust".into(), "fn main() {}".into()));
        match &b[3] {
            Block::List(items) => {
                assert_eq!(items.len(), 3);
                assert_eq!(items[2].depth, 1);
                assert_eq!(plain(&items[2].text), "dieper");
            }
            x => panic!("{x:?}"),
        }
        match &b[4] {
            Block::List(items) => assert_eq!(items[1].number, Some(2)),
            x => panic!("{x:?}"),
        }
        assert!(matches!(&b[5], Block::Quote(q) if q.len() == 1));
        assert_eq!(b[6], Block::Rule);
        assert!(matches!(&b[7], Block::Heading(2, s) if plain(s) == "Kop 2"));
        assert_eq!(b.len(), 8);
    }

    #[test]
    fn inline_styles() {
        let s = inline("a **vet** _cursief_ `x*y` ~~weg~~ [link](https://x.nl \"t\") snake_case_naam");
        let find = |t: &str| s.iter().find(|x| x.text == t).unwrap_or_else(|| panic!("{t} niet in {s:?}"));
        assert!(find("vet").bold);
        assert!(find("cursief").italic);
        assert!(find("x*y").code);
        assert!(find("weg").strike);
        assert_eq!(find("link").link.as_deref(), Some("https://x.nl"));
        assert!(plain(&s).ends_with("snake_case_naam"));
        // losse sterretjes blijven staan
        assert_eq!(plain(&inline("2 * 3 = 6")), "2 * 3 = 6");
        let img = inline("![logo](img/a.png)");
        assert!(img[0].image && img[0].link.as_deref() == Some("img/a.png"));
    }

    #[test]
    fn tables_and_tasks() {
        let b = parse("| a | b |\n|:--|--:|\n| 1 | `x|y` |\n\n- [ ] open\n- [x] klaar\n");
        match &b[0] {
            Block::Table { align, head, rows } => {
                assert_eq!(align, &vec![Align::Left, Align::Right]);
                assert_eq!(plain(&head[1]), "b");
                assert_eq!(plain(&rows[0][1]), "x|y");
            }
            x => panic!("{x:?}"),
        }
        match &b[1] {
            Block::List(items) => {
                assert_eq!(items[0].task, Some(false));
                assert_eq!(items[1].task, Some(true));
                assert_eq!(plain(&items[1].text), "klaar");
            }
            x => panic!("{x:?}"),
        }
    }
}
