//! Ingebouwde foutcontrole voor XML/XHTML/SVG (strikte well-formedness) en HTML
//! (voorzichtige controle op niet-gesloten en verkeerd geneste tags). Werkt zonder
//! taalserver; de resultaten hebben hetzelfde formaat als LSP-diagnostiek.

use crate::lsp::Diag;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Xml,
    Html,
}

pub fn check(path: &Path, text: &str) -> Vec<Diag> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mode = match ext.as_str() {
        "xml" | "xhtml" | "svg" | "xsd" | "xsl" | "xslt" | "xaml" | "csproj" | "plist" | "rss"
        | "atom" => Mode::Xml,
        "html" | "htm" => Mode::Html,
        _ => return Vec::new(),
    };
    if text.len() > 4_000_000 {
        return Vec::new();
    }
    Checker::new(text, mode).run()
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr", "basefont", "frame", "keygen", "command",
];
const OPTIONAL_END: &[&str] = &[
    "html", "head", "body", "p", "li", "dt", "dd", "option", "optgroup", "rb", "rt", "rtc", "rp",
    "thead", "tbody", "tfoot", "tr", "td", "th", "colgroup", "caption",
];
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];

struct Open {
    name: String,
    start: usize,
    end: usize,
}

struct Checker<'a> {
    t: &'a str,
    b: &'a [u8],
    mode: Mode,
    line_starts: Vec<usize>,
    out: Vec<Diag>,
}

impl<'a> Checker<'a> {
    fn new(t: &'a str, mode: Mode) -> Self {
        let mut line_starts = vec![0];
        for (i, c) in t.bytes().enumerate() {
            if c == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Checker { t, b: t.as_bytes(), mode, line_starts, out: Vec::new() }
    }

    fn pos(&self, byte: usize) -> (usize, usize) {
        let byte = byte.min(self.t.len());
        let line = match self.line_starts.binary_search(&byte) {
            Ok(l) => l,
            Err(l) => l - 1,
        };
        let mut s = self.line_starts[line];
        let mut e = byte;
        while !self.t.is_char_boundary(e) {
            e -= 1;
        }
        while !self.t.is_char_boundary(s) {
            s += 1;
        }
        let col = self.t[s..e.max(s)].encode_utf16().count();
        (line, col)
    }

    fn sev(&self) -> u8 {
        if self.mode == Mode::Xml {
            1
        } else {
            2
        }
    }

    fn report(&mut self, a: usize, b: usize, sev: u8, msg: String) {
        let (line, col) = self.pos(a);
        let (end_line, end_col) = self.pos(b.max(a + 1));
        self.out.push(Diag {
            line,
            col,
            end_line,
            end_col,
            severity: sev,
            message: msg,
            source: if self.mode == Mode::Xml { "xml".into() } else { "html".into() },
            raw: None,
        });
    }

    fn find(&self, from: usize, pat: &[u8]) -> Option<usize> {
        if pat.is_empty() || from >= self.b.len() {
            return None;
        }
        self.b[from..].windows(pat.len()).position(|w| w == pat).map(|p| p + from)
    }

    fn find_ci(&self, from: usize, pat: &[u8]) -> Option<usize> {
        if from >= self.b.len() {
            return None;
        }
        self.b[from..]
            .windows(pat.len())
            .position(|w| w.eq_ignore_ascii_case(pat))
            .map(|p| p + from)
    }

    fn is_name_start(c: u8) -> bool {
        c.is_ascii_alphabetic() || c == b'_' || c == b':' || c >= 0x80
    }

    fn is_name(c: u8) -> bool {
        Self::is_name_start(c) || c.is_ascii_digit() || c == b'-' || c == b'.'
    }

    fn norm(&self, n: &str) -> String {
        if self.mode == Mode::Html {
            n.to_ascii_lowercase()
        } else {
            n.to_string()
        }
    }

    fn run(mut self) -> Vec<Diag> {
        let b = self.b;
        let n = b.len();
        let mut stack: Vec<Open> = Vec::new();
        let mut roots = 0usize;
        let mut i = 0;

        while i < n {
            if b[i] != b'<' {
                if self.mode == Mode::Xml && b[i] == b'&' {
                    self.check_entity(i);
                }
                if self.mode == Mode::Xml
                    && stack.is_empty()
                    && !b[i].is_ascii_whitespace()
                    && !(i == 0 && self.t.starts_with('\u{feff}'))
                {
                    // tekst buiten het hoofdelement
                    let e = (i..n).find(|&j| b[j] == b'<').unwrap_or(n);
                    self.report(i, e.min(i + 40), 1, "Tekst buiten het hoofdelement".into());
                    i = e;
                    continue;
                }
                i += 1;
                continue;
            }
            let rest = &b[i..];
            if rest.starts_with(b"<!--") {
                match self.find(i + 4, b"-->") {
                    Some(e) => i = e + 3,
                    None => {
                        self.report(i, i + 4, self.sev(), "Commentaar wordt niet afgesloten met -->".into());
                        break;
                    }
                }
                continue;
            }
            if rest.starts_with(b"<![CDATA[") {
                match self.find(i + 9, b"]]>") {
                    Some(e) => i = e + 3,
                    None => {
                        self.report(i, i + 9, self.sev(), "CDATA-sectie wordt niet afgesloten met ]]>".into());
                        break;
                    }
                }
                continue;
            }
            if rest.starts_with(b"<?") {
                match self.find(i + 2, b"?>") {
                    Some(e) => i = e + 2,
                    None => {
                        if self.mode == Mode::Xml {
                            self.report(i, i + 2, 1, "Verwerkingsinstructie wordt niet afgesloten met ?>".into());
                        }
                        break;
                    }
                }
                continue;
            }
            if rest.starts_with(b"<!") {
                // DOCTYPE (eventueel met interne subset [...])
                let mut j = i + 2;
                let mut depth = 0;
                while j < n {
                    match b[j] {
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        b'>' if depth <= 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                if j >= n {
                    self.report(i, i + 2, self.sev(), "Declaratie wordt niet afgesloten met >".into());
                    break;
                }
                i = j + 1;
                continue;
            }
            if rest.starts_with(b"</") {
                let ns = i + 2;
                let mut ne = ns;
                while ne < n && Self::is_name(b[ne]) {
                    ne += 1;
                }
                if ne == ns {
                    if self.mode == Mode::Xml {
                        self.report(i, i + 2, 1, "Ongeldige sluittag".into());
                    }
                    i += 2;
                    continue;
                }
                let name = self.norm(&self.t[ns..ne]);
                let mut j = ne;
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= n || b[j] != b'>' {
                    self.report(i, ne, self.sev(), format!("Sluittag </{name}> wordt niet afgesloten met >"));
                    let e = (j..n).find(|&k| b[k] == b'>' || b[k] == b'<').unwrap_or(n);
                    i = if e < n && b[e] == b'>' { e + 1 } else { e };
                } else {
                    i = j + 1;
                }
                self.close_tag(&mut stack, &name, ns - 2, i);
                continue;
            }
            if i + 1 < n && Self::is_name_start(b[i + 1]) {
                let ns = i + 1;
                let mut ne = ns;
                while ne < n && Self::is_name(b[ne]) {
                    ne += 1;
                }
                let raw = &self.t[ns..ne];
                let name = self.norm(raw);
                let (end, self_closing, ok) = self.attrs(ne, &name);
                if !ok {
                    self.report(i, ne, self.sev(), format!("Tag <{name}> wordt niet afgesloten met >"));
                    i = end;
                    continue;
                }
                i = end;
                if self.mode == Mode::Xml && stack.is_empty() {
                    roots += 1;
                    if roots == 2 {
                        self.report(ns - 1, ne, 1, "Er mag maar één hoofdelement zijn".into());
                    }
                }
                let void = self.mode == Mode::Html && VOID.contains(&name.as_str());
                if self_closing || void {
                    continue;
                }
                if self.mode == Mode::Html && RAW_TEXT.contains(&name.as_str()) {
                    let pat = format!("</{name}");
                    match self.find_ci(i, pat.as_bytes()) {
                        Some(e) => {
                            let close = (e..n).find(|&k| b[k] == b'>').map(|k| k + 1).unwrap_or(n);
                            i = close;
                        }
                        None => {
                            self.report(ns - 1, ne, 2, format!("Tag <{name}> wordt niet gesloten"));
                            i = n;
                        }
                    }
                    continue;
                }
                if self.mode == Mode::Html {
                    self.implied_close(&mut stack, &name);
                }
                stack.push(Open { name, start: ns - 1, end: ne });
                continue;
            }
            // losse '<'
            if self.mode == Mode::Xml {
                self.report(i, i + 1, 1, "Losse '<' — gebruik &lt;".into());
            }
            i += 1;
        }
        for o in stack.into_iter().rev() {
            if self.mode == Mode::Html && OPTIONAL_END.contains(&o.name.as_str()) {
                continue;
            }
            self.report(o.start, o.end, self.sev(), format!("Tag <{}> wordt niet gesloten", o.name));
        }
        if self.mode == Mode::Xml && roots == 0 && !self.t.trim().is_empty() && self.out.is_empty() {
            self.report(0, 1, 1, "Geen hoofdelement gevonden".into());
        }
        self.out.sort_by_key(|d| (d.line, d.col));
        self.out
    }

    /// HTML sluit sommige elementen impliciet (bijv. <li> na <li>, <p> voor een blok).
    fn implied_close(&mut self, stack: &mut Vec<Open>, name: &str) {
        const P_CLOSERS: &[&str] = &[
            "address", "article", "aside", "blockquote", "details", "div", "dl", "fieldset",
            "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header",
            "hgroup", "hr", "main", "menu", "nav", "ol", "p", "pre", "section", "table", "ul",
        ];
        let Some(top) = stack.last() else { return };
        let t = top.name.as_str();
        let pop = match name {
            "li" => t == "li",
            "dt" | "dd" => t == "dt" || t == "dd",
            "option" => t == "option",
            "optgroup" => t == "option" || t == "optgroup",
            "tr" => t == "tr" || t == "td" || t == "th",
            "td" | "th" => t == "td" || t == "th",
            "tbody" | "tfoot" | "thead" => t == "tbody" || t == "thead",
            "body" => t == "head",
            _ => P_CLOSERS.contains(&name) && t == "p",
        };
        if pop {
            stack.pop();
            if name == "tr" || name == "tbody" || name == "tfoot" {
                // <td> ... <tr>: ook de vorige <tr> sluiten
                if let Some(t2) = stack.last() {
                    if t2.name == "tr" && name != "tr" {
                        stack.pop();
                    } else if t2.name == "tr" && name == "tr" {
                        stack.pop();
                    }
                }
            }
        }
    }

    fn close_tag(&mut self, stack: &mut Vec<Open>, name: &str, a: usize, b: usize) {
        if self.mode == Mode::Html && VOID.contains(&name) {
            if name != "br" {
                self.report(a, b, 2, format!("<{name}> is een leeg element en heeft geen sluittag"));
            }
            return;
        }
        match stack.iter().rposition(|o| o.name == name) {
            Some(pos) => {
                let above: Vec<Open> = stack.drain(pos + 1..).collect();
                stack.pop();
                for o in above.into_iter().rev() {
                    if self.mode == Mode::Html && OPTIONAL_END.contains(&o.name.as_str()) {
                        continue;
                    }
                    let msg = format!("Tag <{}> wordt niet gesloten voor </{name}>", o.name);
                    self.report(o.start, o.end, self.sev(), msg);
                }
            }
            None => {
                if self.mode == Mode::Html && OPTIONAL_END.contains(&name) && name != "p" {
                    return;
                }
                self.report(a, b, self.sev(), format!("Sluittag </{name}> zonder bijbehorende openingstag"));
            }
        }
    }

    /// Leest attributen tot '>' of '/>'. Geeft (positie na de tag, zelfsluitend, gelukt).
    fn attrs(&mut self, mut i: usize, tag: &str) -> (usize, bool, bool) {
        let b = self.b;
        let n = b.len();
        let mut seen: Vec<String> = Vec::new();
        loop {
            while i < n && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= n {
                return (n, false, false);
            }
            match b[i] {
                b'>' => return (i + 1, false, true),
                b'/' if i + 1 < n && b[i + 1] == b'>' => return (i + 2, true, true),
                b'<' => return (i, false, false),
                _ => {}
            }
            let as_ = i;
            while i < n && !b[i].is_ascii_whitespace() && !b"=>/<\"'".contains(&b[i]) {
                i += 1;
            }
            if i == as_ {
                // vreemd teken (bijv. losse / of een aanhalingsteken)
                if self.mode == Mode::Xml {
                    self.report(i, i + 1, 1, format!("Onverwacht teken in tag <{tag}>"));
                }
                i += 1;
                continue;
            }
            let aname = self.norm(&self.t[as_..i]);
            if seen.contains(&aname) {
                self.report(as_, i, self.sev(), format!("Attribuut '{aname}' komt dubbel voor"));
            } else {
                seen.push(aname.clone());
            }
            let mut j = i;
            while j < n && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < n && b[j] == b'=' {
                j += 1;
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < n && (b[j] == b'"' || b[j] == b'\'') {
                    let q = b[j];
                    match (j + 1..n).find(|&k| b[k] == q) {
                        Some(e) => {
                            if self.mode == Mode::Xml {
                                if let Some(lt) = (j + 1..e).find(|&k| b[k] == b'<') {
                                    self.report(lt, lt + 1, 1, "'<' is niet toegestaan in een attribuutwaarde".into());
                                }
                                let mut k = j + 1;
                                while k < e {
                                    if b[k] == b'&' {
                                        self.check_entity(k);
                                    }
                                    k += 1;
                                }
                            }
                            i = e + 1;
                        }
                        None => {
                            self.report(j, j + 1, self.sev(), format!("Attribuutwaarde van '{aname}' wordt niet afgesloten"));
                            return (n, false, false);
                        }
                    }
                } else {
                    if self.mode == Mode::Xml {
                        self.report(as_, j, 1, format!("Attribuutwaarde van '{aname}' moet tussen aanhalingstekens"));
                    }
                    while j < n && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                        if b[j] == b'/' && j + 1 < n && b[j + 1] == b'>' {
                            break;
                        }
                        j += 1;
                    }
                    i = j;
                }
            } else {
                if self.mode == Mode::Xml {
                    self.report(as_, i, 1, format!("Attribuut '{aname}' heeft geen waarde"));
                }
                i = j.max(i);
            }
        }
    }

    fn check_entity(&mut self, i: usize) {
        let b = self.b;
        let n = b.len();
        let mut j = i + 1;
        if j < n && b[j] == b'#' {
            j += 1;
            let hex = j < n && (b[j] == b'x' || b[j] == b'X');
            if hex {
                j += 1;
            }
            let ds = j;
            while j < n && (if hex { b[j].is_ascii_hexdigit() } else { b[j].is_ascii_digit() }) {
                j += 1;
            }
            if j > ds && j < n && b[j] == b';' {
                return;
            }
        } else {
            let ns = j;
            while j < n && Self::is_name(b[j]) {
                j += 1;
            }
            if j > ns && j < n && b[j] == b';' {
                return;
            }
        }
        self.report(i, i + 1, 1, "Losse '&' — gebruik &amp;".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(t: &str) -> Vec<Diag> {
        check(Path::new("a.xml"), t)
    }
    fn html(t: &str) -> Vec<Diag> {
        check(Path::new("a.html"), t)
    }

    #[test]
    fn xml_ok() {
        let t = "<?xml version=\"1.0\"?>\n<!DOCTYPE x [<!ENTITY a \"b\">]>\n<!-- c -->\n<root a=\"1\" b='&amp;'>\n  <k/><![CDATA[<x>]]>&#x41;&lt;\n</root>\n";
        assert!(xml(t).is_empty(), "{:?}", xml(t));
        assert!(check(Path::new("a.xhtml"), "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><br/></body></html>").is_empty());
    }

    #[test]
    fn xml_errors() {
        let d = xml("<a>\n  <b>\n</a>");
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].line, d[0].col), (1, 2));
        assert!(d[0].message.contains("<b>"));

        assert_eq!(xml("<a><b></b>").len(), 1); // a niet gesloten
        assert_eq!(xml("<a x=1></a>").len(), 1); // geen aanhalingstekens
        assert_eq!(xml("<a x=\"1\" x=\"2\"></a>").len(), 1); // dubbel
        assert_eq!(xml("<a>&</a>").len(), 1);
        assert_eq!(xml("<a></a><b/>").len(), 1); // twee hoofdelementen
        assert_eq!(xml("<a></b></a>").len(), 1);
        assert_eq!(xml("<a><!-- x</a>").len(), 2); // commentaar + open <a>
        assert_eq!(xml("<a></a>tekst").len(), 1);
        assert!(xml("<A></a>").len() >= 1); // hoofdlettergevoelig
    }

    #[test]
    fn html_lenient() {
        let t = "<!DOCTYPE html>\n<html><head><meta charset=utf-8><title>a < b</title>\n<script>if (a<b && c) { x('</div>') }</script>\n</head><body>\n<ul><li>een<li>twee</ul>\n<p>alinea<p>nog een<div>blok</div>\n<table><tr><td>1<td>2<tr><td>3</table>\n<img src=x alt><br></br><input disabled>\n<svg><path d=\"M0\"/></svg>\n</body></html>";
        let d = html(t);
        assert!(d.is_empty(), "{:?}", d);
    }

    #[test]
    fn html_errors() {
        let d = html("<div><span></div>");
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("<span>"));
        assert_eq!(d[0].severity, 2);
        assert_eq!(html("<div>").len(), 1);
        assert_eq!(html("</section>").len(), 1);
        assert_eq!(html("<a href=\"x\" href=\"y\">a</a>").len(), 1);
        assert_eq!(html("<img src=\"x\"></img>").len(), 1);
    }

    #[test]
    fn utf16_columns() {
        let d = xml("<a>😀<b></a>");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].col, 5); // '<a>' = 3, emoji = 2
    }

    #[test]
    fn no_panic_on_garbage() {
        for t in ["<", "<a", "<a b", "<a b=", "<a b=\"", "</", "</a", "<!", "<!--", "<?", "&", "<a>&#", "é<é>", "<a\u{0}>"] {
            let _ = xml(t);
            let _ = html(t);
        }
    }
}
