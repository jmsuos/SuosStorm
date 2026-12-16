//! Emmet: afkortingen als `ul>li.item$*3` (HTML) en `m10-20` (CSS) die met Tab uitklappen.
//! Het resultaat is een `snippet::Expanded`, zodat Tab daarna langs de lege plekken springt.

use crate::snippet::Expanded;

/// Elementen zonder sluittag.
const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

/// Bekende HTML-tags; een afkorting met een onbekende naam klapt niet uit (dan blijft Tab gewoon inspringen).
const TAGS: &[&str] = &[
    "a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "bdi", "bdo", "blockquote", "body", "br", "button",
    "canvas", "caption", "cite", "code", "col", "colgroup", "data", "datalist", "dd", "del", "details", "dfn", "dialog", "div", "dl",
    "dt", "em", "embed", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header",
    "hgroup", "hr", "html", "i", "iframe", "img", "input", "ins", "kbd", "label", "legend", "li", "link", "main", "map", "mark",
    "menu", "meta", "meter", "nav", "noscript", "object", "ol", "optgroup", "option", "output", "p", "param", "picture", "pre",
    "progress", "q", "rp", "rt", "ruby", "s", "samp", "script", "search", "section", "select", "slot", "small", "source", "span",
    "strong", "style", "sub", "summary", "sup", "svg", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "time",
    "title", "tr", "track", "u", "ul", "var", "video", "wbr",
];

const ALIASES: &[(&str, &str)] = &[
    ("bq", "blockquote"), ("btn", "button"), ("fig", "figure"), ("figc", "figcaption"), ("pic", "picture"), ("ifr", "iframe"),
    ("emb", "embed"), ("obj", "object"), ("cap", "caption"), ("colg", "colgroup"), ("fst", "fieldset"), ("sect", "section"),
    ("art", "article"), ("hdr", "header"), ("ftr", "footer"), ("adr", "address"), ("dlg", "dialog"), ("str", "strong"),
    ("prog", "progress"), ("tarea", "textarea"), ("mn", "main"), ("leg", "legend"), ("opt", "option"), ("optg", "optgroup"),
];

/// Standaardattributen (lege waarde = invulplek).
fn default_attrs(tag: &str) -> Vec<(String, String)> {
    let v: &[(&str, &str)] = match tag {
        "a" => &[("href", "")],
        "img" => &[("src", ""), ("alt", "")],
        "link" => &[("rel", "stylesheet"), ("href", "")],
        "form" => &[("action", "")],
        "label" => &[("for", "")],
        "input" => &[("type", "text")],
        "iframe" | "embed" | "audio" | "video" | "source" => &[("src", "")],
        "object" => &[("data", "")],
        "script" => &[],
        "meta" => &[],
        _ => &[],
    };
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[derive(Default, Debug)]
struct Node {
    name: String,
    id: String,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
    text: Option<String>,
    children: Vec<Node>,
    repeat: usize,
    group: bool,
}

struct Parser<'a> {
    cs: Vec<char>,
    i: usize,
    _s: &'a str,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.cs.get(self.i).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        self.i += 1;
        c
    }
    fn until(&mut self, close: char) -> Option<String> {
        let start = self.i;
        let mut depth = 0;
        while let Some(c) = self.bump() {
            if c == close && depth == 0 {
                return Some(self.cs[start..self.i - 1].iter().collect());
            }
            // geneste haakjes in tekst ({…{…}…})
            if close == '}' && c == '{' {
                depth += 1;
            } else if close == '}' && c == '}' {
                depth -= 1;
            }
        }
        None
    }
    fn ident(&mut self) -> String {
        let start = self.i;
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '$' | '@' | '!') {
                self.i += 1;
            } else {
                break;
            }
        }
        self.cs[start..self.i].iter().collect()
    }

    /// Een reeks elementen met `>`, `+` en `^`.
    fn list(&mut self) -> Option<Vec<Node>> {
        // pad van indexen naar de huidige ouder: leeg = bovenste niveau
        let mut roots: Vec<Node> = Vec::new();
        let mut path: Vec<usize> = Vec::new();
        loop {
            let node = self.element()?;
            let siblings = children_at(&mut roots, &path);
            siblings.push(node);
            let last = siblings.len() - 1;
            match self.peek() {
                Some('>') => {
                    self.i += 1;
                    path.push(last);
                }
                Some('+') => self.i += 1,
                Some('^') => {
                    while self.peek() == Some('^') {
                        self.i += 1;
                        path.pop();
                    }
                }
                Some(')') | None => return Some(roots),
                _ => return None,
            }
        }
    }

    fn element(&mut self) -> Option<Node> {
        let mut n = Node { repeat: 1, ..Default::default() };
        if self.peek() == Some('(') {
            self.i += 1;
            n.group = true;
            n.children = self.list()?;
            if self.bump() != Some(')') {
                return None;
            }
        } else {
            n.name = self.ident();
            loop {
                match self.peek() {
                    Some('#') => {
                        self.i += 1;
                        n.id = self.ident();
                    }
                    Some('.') => {
                        self.i += 1;
                        let c = self.ident();
                        if c.is_empty() {
                            return None;
                        }
                        n.classes.push(c);
                    }
                    Some('[') => {
                        self.i += 1;
                        let inner = self.until(']')?;
                        n.attrs.extend(parse_attrs(&inner));
                    }
                    Some('{') => {
                        self.i += 1;
                        n.text = Some(self.until('}')?);
                    }
                    _ => break,
                }
            }
            if n.name.is_empty() && n.id.is_empty() && n.classes.is_empty() && n.attrs.is_empty() && n.text.is_none() {
                return None;
            }
        }
        if self.peek() == Some('*') {
            self.i += 1;
            let start = self.i;
            while self.peek().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                self.i += 1;
            }
            let s: String = self.cs[start..self.i].iter().collect();
            n.repeat = s.parse().ok().filter(|&r| (1..=200).contains(&r))?;
        }
        Some(n)
    }
}

fn children_at<'a>(roots: &'a mut Vec<Node>, path: &[usize]) -> &'a mut Vec<Node> {
    let mut cur = roots;
    for &i in path {
        cur = &mut cur[i].children;
    }
    cur
}

fn parse_attrs(s: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        while i < cs.len() && cs[i].is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < cs.len() && !cs[i].is_whitespace() && cs[i] != '=' {
            i += 1;
        }
        let name: String = cs[start..i].iter().collect();
        if name.is_empty() {
            break;
        }
        let mut val = None;
        if i < cs.len() && cs[i] == '=' {
            i += 1;
            if i < cs.len() && (cs[i] == '"' || cs[i] == '\'') {
                let q = cs[i];
                i += 1;
                let vs = i;
                while i < cs.len() && cs[i] != q {
                    i += 1;
                }
                val = Some(cs[vs..i].iter().collect());
                i += 1;
            } else {
                let vs = i;
                while i < cs.len() && !cs[i].is_whitespace() {
                    i += 1;
                }
                val = Some(cs[vs..i].iter().collect());
            }
        }
        out.push((name, val));
    }
    out
}

/// `$`-reeksen vervangen door het volgnummer (`$$` = met voorloopnul).
fn number(s: &str, n: usize) -> String {
    let mut out = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '$' {
            let k = cs[i..].iter().take_while(|&&c| c == '$').count();
            out.push_str(&format!("{n:0k$}"));
            i += k;
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    out
}

fn implicit(parent: &str) -> &'static str {
    match parent {
        "ul" | "ol" | "menu" => "li",
        "table" | "tbody" | "thead" | "tfoot" => "tr",
        "tr" => "td",
        "select" | "optgroup" | "datalist" => "option",
        "span" | "a" | "em" | "strong" | "b" | "i" | "small" | "label" | "button" | "p" => "span",
        _ => "div",
    }
}

fn real_name(name: &str, parent: &str) -> (String, Vec<(String, String)>) {
    if name.is_empty() {
        let n = implicit(parent);
        return (n.to_string(), Vec::new());
    }
    // input:checkbox, link:css enz.
    if let Some((tag, kind)) = name.split_once(':') {
        return match tag {
            "input" => ("input".into(), vec![("type".into(), kind.into()), ("name".into(), String::new())]),
            "link" if kind == "css" => ("link".into(), default_attrs("link")),
            "script" if kind == "src" => ("script".into(), vec![("src".into(), String::new())]),
            "a" if kind == "blank" => ("a".into(), vec![("href".into(), String::new()), ("target".into(), "_blank".into())]),
            _ => (name.into(), Vec::new()),
        };
    }
    let tag = ALIASES.iter().find(|a| a.0 == name).map(|a| a.1).unwrap_or(name);
    (tag.to_string(), default_attrs(tag))
}

fn known(nodes: &[Node]) -> bool {
    nodes.iter().all(|n| {
        let base = n.name.split(':').next().unwrap_or("");
        let base = number(base, 1);
        let ok = n.group
            || base.is_empty()
            || TAGS.contains(&base.as_str())
            || ALIASES.iter().any(|a| a.0 == base)
            || (base.contains('-') && base.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false));
        ok && known(&n.children)
    })
}

struct Out<'a> {
    e: Expanded,
    pos: usize,
    unit: &'a str,
    indent: &'a str,
}

impl Out<'_> {
    fn push(&mut self, s: &str) {
        self.e.text.push_str(s);
        self.pos += s.chars().count();
    }
    fn stop(&mut self) {
        self.e.stops.push(vec![(self.pos, self.pos)]);
    }
    fn newline(&mut self, depth: usize) {
        self.push("\n");
        let ind = format!("{}{}", self.indent, self.unit.repeat(depth));
        self.push(&ind);
    }
}

fn render(out: &mut Out, nodes: &[Node], parent: &str, depth: usize, num: usize, first: &mut bool) {
    for n in nodes {
        for k in 1..=n.repeat {
            let idx = if n.repeat > 1 { k } else { num };
            if n.group {
                render(out, &n.children, parent, depth, idx, first);
                continue;
            }
            if !*first {
                out.newline(depth);
            }
            *first = false;
            let (tag, mut attrs) = real_name(&number(&n.name, idx), parent);
            // id en class vóór de standaardattributen, zoals Emmet
            let mut all: Vec<(String, Option<String>)> = Vec::new();
            if !n.id.is_empty() {
                all.push(("id".into(), Some(number(&n.id, idx))));
            }
            if !n.classes.is_empty() {
                let c: Vec<String> = n.classes.iter().map(|c| number(c, idx)).collect();
                all.push(("class".into(), Some(c.join(" "))));
            }
            for (a, v) in &n.attrs {
                attrs.retain(|x| x.0 != *a);
                all.push((number(a, idx), v.as_ref().map(|v| number(v, idx))));
            }
            for (a, v) in attrs {
                if !all.iter().any(|x| x.0 == a) {
                    all.push((a, Some(v)));
                }
            }
            out.push(&format!("<{tag}"));
            for (a, v) in &all {
                out.push(&format!(" {a}=\""));
                match v {
                    Some(v) if !v.is_empty() => out.push(v),
                    _ => out.stop(),
                }
                out.push("\"");
            }
            out.push(">");
            if VOID.contains(&tag.as_str()) {
                continue;
            }
            if let Some(t) = &n.text {
                out.push(&number(t, idx));
            }
            if n.children.is_empty() {
                if n.text.is_none() {
                    out.stop();
                }
            } else {
                let mut f = true;
                out.newline(depth + 1);
                render(out, &n.children, &tag, depth + 1, idx, &mut f);
                out.newline(depth);
            }
            out.push(&format!("</{tag}>"));
        }
    }
}

const DOC: &str = "<!DOCTYPE html>\n<html lang=\"nl\">\n<head>\n\t<meta charset=\"UTF-8\">\n\t<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\t<title>${title:Document}</title>\n</head>\n<body>\n\t${END}\n</body>\n</html>";

/// Klapt een HTML-afkorting uit. `None` als het geen (bekende) Emmet-afkorting is.
pub fn html(abbr: &str, indent: &str, unit: &str) -> Option<Expanded> {
    if abbr == "!" || abbr == "html:5" {
        return Some(crate::snippet::expand(DOC, indent, unit));
    }
    if abbr.is_empty() || abbr.starts_with(['>', '+', '^', '*']) {
        return None;
    }
    let mut p = Parser { cs: abbr.chars().collect(), i: 0, _s: abbr };
    let nodes = p.list()?;
    if p.i < p.cs.len() || !known(&nodes) {
        return None;
    }
    let mut out = Out { e: Expanded::default(), pos: 0, unit, indent };
    let mut first = true;
    render(&mut out, &nodes, "", 0, 1, &mut first);
    // laatste plek is het einde; zonder plekken komt de cursor achteraan
    Some(out.e)
}

/// Waar de afkorting vóór de cursor begint (tekenindex binnen `line`, het deel vóór de cursor).
pub fn abbr_start(line: &str) -> usize {
    let cs: Vec<char> = line.chars().collect();
    let mut i = cs.len();
    let mut depth_b = 0; // []
    let mut depth_c = 0; // {}
    while i > 0 {
        let c = cs[i - 1];
        match c {
            ']' => depth_b += 1,
            '[' if depth_b > 0 => depth_b -= 1,
            '}' => depth_c += 1,
            '{' if depth_c > 0 => depth_c -= 1,
            _ if c.is_whitespace() && depth_b == 0 && depth_c == 0 => break,
            _ => {}
        }
        i -= 1;
    }
    // na een tag (`<div>ul>li`, `<p class="x">a`): alleen het deel na het `>` van die tag
    if let Some(lt) = cs.iter().rposition(|&c| c == '<') {
        match cs[lt..].iter().position(|&c| c == '>') {
            Some(gt) if lt + gt + 1 > i => return lt + gt + 1,
            None => return cs.len(), // nog binnen een tag
            _ => {}
        }
    }
    i
}

// ─────────── CSS ───────────

/// (afkorting, eigenschap, standaardwaarde)
const CSS_PROPS: &[(&str, &str, &str)] = &[
    ("m", "margin", ""), ("mt", "margin-top", ""), ("mr", "margin-right", ""), ("mb", "margin-bottom", ""), ("ml", "margin-left", ""),
    ("p", "padding", ""), ("pt", "padding-top", ""), ("pr", "padding-right", ""), ("pb", "padding-bottom", ""), ("pl", "padding-left", ""),
    ("w", "width", ""), ("h", "height", ""), ("maw", "max-width", ""), ("mah", "max-height", ""), ("miw", "min-width", ""), ("mih", "min-height", ""),
    ("t", "top", ""), ("r", "right", ""), ("b", "bottom", ""), ("l", "left", ""), ("z", "z-index", ""),
    ("d", "display", ""), ("pos", "position", "relative"), ("fl", "float", "left"), ("cl", "clear", "both"),
    ("c", "color", "#000"), ("bg", "background", ""), ("bgc", "background-color", "#fff"), ("bgi", "background-image", "url()"),
    ("fz", "font-size", ""), ("fw", "font-weight", ""), ("fs", "font-style", "italic"), ("ff", "font-family", ""), ("lh", "line-height", ""),
    ("ta", "text-align", "left"), ("td", "text-decoration", "none"), ("tt", "text-transform", "uppercase"), ("va", "vertical-align", "top"),
    ("bd", "border", "1px solid #000"), ("bdt", "border-top", "1px solid #000"), ("bdb", "border-bottom", "1px solid #000"),
    ("bdl", "border-left", "1px solid #000"), ("bdr", "border-right", "1px solid #000"), ("bdrs", "border-radius", ""), ("br", "border-radius", ""),
    ("bxz", "box-sizing", "border-box"), ("bxsh", "box-shadow", "0 0 0 #000"), ("ov", "overflow", "hidden"), ("op", "opacity", ""),
    ("cur", "cursor", "pointer"), ("v", "visibility", "hidden"), ("ws", "white-space", "nowrap"), ("jc", "justify-content", ""),
    ("ai", "align-items", ""), ("ac", "align-content", ""), ("as", "align-self", ""), ("fd", "flex-direction", ""), ("fxd", "flex-direction", ""),
    ("fw", "flex-wrap", ""), ("fxw", "flex-wrap", "wrap"), ("fx", "flex", ""), ("fg", "flex-grow", ""), ("fsh", "flex-shrink", ""),
    ("g", "gap", ""), ("gtc", "grid-template-columns", "repeat()"), ("ord", "order", ""), ("trf", "transform", ""), ("trs", "transition", "all 0.2s"),
    ("ct", "content", "''"), ("lis", "list-style", "none"), ("ol", "outline", "none"), ("us", "user-select", "none"),
];

/// Afkortingen voor eigenschap + waarde ineen.
const CSS_WHOLE: &[(&str, &str)] = &[
    ("dn", "display: none"), ("db", "display: block"), ("di", "display: inline"), ("dib", "display: inline-block"), ("df", "display: flex"),
    ("dif", "display: inline-flex"), ("dg", "display: grid"), ("dt", "display: table"), ("posa", "position: absolute"), ("posr", "position: relative"),
    ("posf", "position: fixed"), ("poss", "position: sticky"), ("fll", "float: left"), ("flr", "float: right"), ("fln", "float: none"),
    ("tac", "text-align: center"), ("tal", "text-align: left"), ("tar", "text-align: right"), ("taj", "text-align: justify"),
    ("tdn", "text-decoration: none"), ("tdu", "text-decoration: underline"), ("ttu", "text-transform: uppercase"), ("ttl", "text-transform: lowercase"),
    ("fwb", "font-weight: bold"), ("fwn", "font-weight: normal"), ("fsi", "font-style: italic"), ("ovh", "overflow: hidden"), ("ova", "overflow: auto"),
    ("ovs", "overflow: scroll"), ("ovv", "overflow: visible"), ("jcc", "justify-content: center"), ("jcsb", "justify-content: space-between"),
    ("jcsa", "justify-content: space-around"), ("jcfs", "justify-content: flex-start"), ("jcfe", "justify-content: flex-end"),
    ("aic", "align-items: center"), ("aifs", "align-items: flex-start"), ("aife", "align-items: flex-end"), ("ais", "align-items: stretch"),
    ("fdc", "flex-direction: column"), ("fdr", "flex-direction: row"), ("fxdc", "flex-direction: column"), ("fxdr", "flex-direction: row"),
    ("fww", "flex-wrap: wrap"), ("curp", "cursor: pointer"), ("curd", "cursor: default"), ("vh", "visibility: hidden"), ("vv", "visibility: visible"),
    ("wsnw", "white-space: nowrap"), ("bdn", "border: none"), ("bgn", "background: none"), ("lisn", "list-style: none"), ("m0a", "margin: 0 auto"),
];

/// Eigenschappen zonder eenheid bij een getal.
const UNITLESS: &[&str] = &["z-index", "opacity", "line-height", "font-weight", "flex", "flex-grow", "flex-shrink", "order"];

fn css_value(prop: &str, v: &str) -> Option<String> {
    if v.is_empty() {
        return Some(String::new());
    }
    if let Some(hex) = v.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) || hex.is_empty() || hex.len() > 6 {
            return None;
        }
        let full = match hex.len() {
            1 => hex.repeat(6),
            2 => hex.repeat(3),
            3 | 6 => hex.to_string(),
            _ => return None,
        };
        return Some(format!("#{}", full.to_lowercase()));
    }
    // getallen gescheiden door `-`; een `-` aan het begin of na een scheiding is een minteken
    let cs: Vec<char> = v.chars().collect();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let mut num = String::new();
        if cs[i] == '-' {
            num.push('-');
            i += 1;
        }
        let start = i;
        while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
            i += 1;
        }
        if i == start {
            return None;
        }
        num.extend(&cs[start..i]);
        let ustart = i;
        while i < cs.len() && cs[i].is_ascii_alphabetic() {
            i += 1;
        }
        let u: String = cs[ustart..i].iter().collect();
        let unit = match u.as_str() {
            "" if UNITLESS.contains(&prop) || num == "0" => "",
            "" => "px",
            "p" => "%",
            "e" => "em",
            "r" => "rem",
            "x" => "ex",
            "w" => "vw",
            "h" => "vh",
            "px" | "em" | "rem" | "vw" | "vh" | "pt" | "s" | "ms" | "deg" | "fr" | "ch" => &u,
            _ => return None,
        };
        let num = if prop == "font-weight" && num.len() == 1 && unit.is_empty() { format!("{num}00") } else { num };
        parts.push(format!("{num}{unit}"));
        if i < cs.len() {
            if cs[i] != '-' {
                return None;
            }
            i += 1;
        }
    }
    Some(parts.join(" "))
}

/// Klapt een CSS-afkorting uit (`m10` → `margin: 10px;`).
pub fn css(abbr: &str) -> Option<Expanded> {
    let (abbr, important) = match abbr.strip_suffix('!') {
        Some(a) => (a, " !important"),
        None => (abbr, ""),
    };
    if abbr.is_empty() || !abbr.chars().next()?.is_ascii_lowercase() {
        return None;
    }
    if let Some((_, whole)) = CSS_WHOLE.iter().find(|w| w.0 == abbr) {
        let text = format!("{whole}{important};");
        return Some(Expanded { text, stops: Vec::new(), end: None });
    }
    // langste eigenschap-afkorting waarvan de rest een geldige waarde is
    let mut props: Vec<&(&str, &str, &str)> = CSS_PROPS.iter().filter(|p| abbr.starts_with(p.0)).collect();
    props.sort_by_key(|p| std::cmp::Reverse(p.0.len()));
    for (a, prop, default) in props {
        let rest = &abbr[a.len()..];
        if let Some(v) = css_value(prop, rest) {
            let head = format!("{prop}: ");
            let n = head.chars().count();
            if v.is_empty() {
                // lege waarde (of standaardwaarde) geselecteerd, zodat je meteen typt
                let text = format!("{head}{default}{important};");
                let len = default.chars().count();
                return Some(Expanded { text, stops: vec![vec![(n, n + len)]], end: None });
            }
            return Some(Expanded { text: format!("{head}{v}{important};"), stops: Vec::new(), end: None });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(a: &str) -> String {
        html(a, "", "  ").map(|e| e.text).unwrap_or_else(|| "<geen>".into())
    }

    #[test]
    fn html_basics() {
        assert_eq!(h("div"), "<div></div>");
        assert_eq!(h(".box"), "<div class=\"box\"></div>");
        assert_eq!(h("p#intro.a.b"), "<p id=\"intro\" class=\"a b\"></p>");
        assert_eq!(h("a"), "<a href=\"\"></a>");
        assert_eq!(h("img"), "<img src=\"\" alt=\"\">");
        assert_eq!(h("ul>li.item$*3"), "<ul>\n  <li class=\"item1\"></li>\n  <li class=\"item2\"></li>\n  <li class=\"item3\"></li>\n</ul>");
        assert_eq!(h("div+p"), "<div></div>\n<p></p>");
        assert_eq!(h("div>p>span^h2"), "<div>\n  <p>\n    <span></span>\n  </p>\n  <h2></h2>\n</div>");
        assert_eq!(h("a[href=/ data-x='1 2']{Klik}"), "<a href=\"/\" data-x=\"1 2\">Klik</a>");
        assert_eq!(h("(dt+dd)*2"), "<dt></dt>\n<dd></dd>\n<dt></dt>\n<dd></dd>");
        assert_eq!(h("ul>.x"), "<ul>\n  <li class=\"x\"></li>\n</ul>");
        assert_eq!(h("input:email"), "<input type=\"email\" name=\"\">");
        assert_eq!(h("btn"), "<button></button>");
        assert!(h("!").starts_with("<!DOCTYPE html>"));
        // geen Emmet: gewone woorden en onzin
        assert_eq!(h("foo"), "<geen>");
        assert_eq!(h("hello.world"), "<geen>");
        assert_eq!(h("div>"), "<geen>");
        assert_eq!(h("li*0"), "<geen>");
    }

    #[test]
    fn html_stops() {
        let e = html("a+img", "", "\t").unwrap();
        // href, inhoud van a, src en alt
        assert_eq!(e.stops.len(), 4);
        assert_eq!(e.stops[0], vec![(9, 9)]);
        let e = html("p{tekst}", "", "\t").unwrap();
        assert!(e.stops.is_empty());
    }

    #[test]
    fn abbreviation_start() {
        assert_eq!(abbr_start("    ul>li"), 4);
        assert_eq!(abbr_start("<div>ul>li"), 5);
        assert_eq!(abbr_start("x a[title='a b']"), 2);
        assert_eq!(abbr_start("p{Hallo wereld}"), 0);
        assert_eq!(abbr_start("<div class=\"a\">"), 15);
    }

    #[test]
    fn css_abbreviations() {
        let c = |a: &str| css(a).map(|e| e.text).unwrap_or_else(|| "<geen>".into());
        assert_eq!(c("m10"), "margin: 10px;");
        assert_eq!(c("m10-20"), "margin: 10px 20px;");
        assert_eq!(c("m-10"), "margin: -10px;");
        assert_eq!(c("p0"), "padding: 0;");
        assert_eq!(c("w100p"), "width: 100%;");
        assert_eq!(c("fz1.5r"), "font-size: 1.5rem;");
        assert_eq!(c("lh1.5"), "line-height: 1.5;");
        assert_eq!(c("fw7"), "font-weight: 700;");
        assert_eq!(c("c#f"), "color: #ffffff;");
        assert_eq!(c("df"), "display: flex;");
        assert_eq!(c("posa"), "position: absolute;");
        assert_eq!(c("jcsb"), "justify-content: space-between;");
        assert_eq!(c("dn!"), "display: none !important;");
        assert_eq!(c("z10"), "z-index: 10;");
        let pos = css("pos").unwrap();
        assert_eq!(pos.text, "position: relative;");
        assert_eq!(pos.stops, vec![vec![(10, 18)]]);
        assert_eq!(c("m"), "margin: ;");
        assert_eq!(c("hello"), "<geen>");
        assert_eq!(c("Color"), "<geen>");
    }
}
