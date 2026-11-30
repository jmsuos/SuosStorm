//! Structuurweergave: klassen, functies, methodes enz. per taal.

use crate::highlight::{highlight, php_regions, Kind, Lang};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymKind {
    Class,
    Interface,
    Trait,
    Enum,
    Struct,
    Impl,
    Module,
    Function,
    Method,
    Selector,
    Heading,
}

impl SymKind {
    pub fn badge(&self) -> &'static str {
        match self {
            SymKind::Class => "C",
            SymKind::Interface => "I",
            SymKind::Trait => "T",
            SymKind::Enum => "E",
            SymKind::Struct => "S",
            SymKind::Impl => "i",
            SymKind::Module => "M",
            SymKind::Function => "ƒ",
            SymKind::Method => "m",
            SymKind::Selector => "#",
            SymKind::Heading => "H",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub kind: SymKind,
    /// 0-gebaseerd regelnummer
    pub line: usize,
    pub depth: usize,
}

/// Tekst waarin strings en commentaar door spaties zijn vervangen (regels blijven gelijk).
fn code_only(t: &str, lang: Lang) -> String {
    let mut bytes: Vec<u8> = t.as_bytes().to_vec();
    for (a, b, k) in highlight(t, lang) {
        if matches!(k, Kind::Str | Kind::Comment) {
            for x in &mut bytes[a..b] {
                if *x != b'\n' {
                    *x = b' ';
                }
            }
        }
    }
    if lang == Lang::Php {
        // alles buiten <?php ... ?> wegpoetsen
        let regions = php_regions(t);
        let mut keep = vec![false; bytes.len()];
        for (s, e) in regions {
            for k in &mut keep[s..e] {
                *k = true;
            }
        }
        for (i, x) in bytes.iter_mut().enumerate() {
            if !keep[i] && *x != b'\n' {
                *x = b' ';
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn words(line: &str) -> Vec<&str> {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .filter(|w| !w.is_empty())
        .collect()
}

const NOT_METHOD: &[&str] = &[
    "if", "for", "while", "switch", "catch", "return", "function", "else", "do", "try", "with",
    "foreach", "elseif", "match", "new", "typeof", "await",
];

pub fn outline(t: &str, lang: Lang) -> Vec<Symbol> {
    match lang {
        Lang::Php | Lang::JavaScript | Lang::TypeScript | Lang::Rust | Lang::CFamily => {
            outline_braces(t, lang)
        }
        Lang::Python => outline_python(t),
        Lang::Css => outline_css(t),
        Lang::Markdown => outline_md(t),
        _ => Vec::new(),
    }
}

fn outline_braces(t: &str, lang: Lang) -> Vec<Symbol> {
    let code = code_only(t, lang);
    let mut out = Vec::new();
    let mut depth: usize = 0;
    // diepte binnen klasse-achtige blokken
    let mut class_stack: Vec<(usize, bool)> = Vec::new();
    for (ln, line) in code.lines().enumerate() {
        while let Some(&(top, opened)) = class_stack.last() {
            if opened && depth < top {
                class_stack.pop();
            } else {
                break;
            }
        }
        let in_class = class_stack.last().map(|&(d, _)| d == depth).unwrap_or(false);
        let w = words(line);
        let mut found: Option<(String, SymKind)> = None;
        if lang == Lang::Rust {
            let tl = line.trim_start();
            let tl = tl.strip_prefix("unsafe ").unwrap_or(tl);
            if let Some(rest) = tl.strip_prefix("impl") {
                if rest.starts_with(' ') || rest.starts_with('<') {
                    let mut r = rest.trim_start();
                    if r.starts_with('<') {
                        r = r.split_once('>').map(|x| x.1).unwrap_or("");
                    }
                    let r = r.split('{').next().unwrap_or("");
                    let r = r.split(" where").next().unwrap_or("").trim();
                    if !r.is_empty() {
                        found = Some((r.to_string(), SymKind::Impl));
                    }
                }
            }
        }
        // keyword ergens in de regel (public function, export class, pub fn …)
        if found.is_none() {
            for (i, word) in w.iter().enumerate() {
                let lw = word.to_ascii_lowercase();
                let next = w.get(i + 1);
                let k = match lw.as_str() {
                    "class" if !line.contains("::class") => Some(SymKind::Class),
                    "interface" => Some(SymKind::Interface),
                    "trait" if lang != Lang::TypeScript => Some(SymKind::Trait),
                    "enum" => Some(SymKind::Enum),
                    "struct" if lang == Lang::Rust => Some(SymKind::Struct),
                    "mod" if lang == Lang::Rust => Some(SymKind::Module),
                    "function" if lang != Lang::Rust => {
                        Some(if in_class { SymKind::Method } else { SymKind::Function })
                    }
                    "func" | "fun" if lang == Lang::CFamily => {
                        Some(if in_class { SymKind::Method } else { SymKind::Function })
                    }
                    "fn" if lang == Lang::Rust => {
                        Some(if in_class { SymKind::Method } else { SymKind::Function })
                    }
                    _ => None,
                };
                if let (Some(k), Some(n)) = (k, next) {
                    // anonieme functies: "function (" -> next is parameter
                    let after = line.split_once(word).map(|x| x.1).unwrap_or("");
                    if after.trim_start().starts_with('(') {
                        continue;
                    }
                    found = Some((n.to_string(), k));
                    break;
                }
            }
        }
        // JS/TS: const foo = (...) => / function
        if found.is_none() && matches!(lang, Lang::JavaScript | Lang::TypeScript) {
            let tl = line.trim_start();
            for pre in ["export const ", "const ", "let ", "export let ", "var "] {
                if let Some(rest) = tl.strip_prefix(pre) {
                    if let Some((name, val)) = rest.split_once('=') {
                        let val = val.trim_start();
                        if val.starts_with("function")
                            || val.starts_with("async")
                            || (val.starts_with('(') && line.contains("=>"))
                            || (val.split_whitespace().next().map(|x| x.ends_with("=>")).unwrap_or(false))
                        {
                            let n = name.trim().split(':').next().unwrap_or("").trim();
                            if !n.is_empty() {
                                found = Some((n.to_string(), SymKind::Function));
                            }
                        }
                    }
                    break;
                }
            }
            // methodes in klassen: naam(args) {
            if found.is_none() && in_class {
                let tl = tl
                    .trim_start_matches("public ")
                    .trim_start_matches("private ")
                    .trim_start_matches("protected ")
                    .trim_start_matches("static ")
                    .trim_start_matches("async ")
                    .trim_start_matches("get ")
                    .trim_start_matches("set ");
                if let Some(p) = tl.find('(') {
                    let n = tl[..p].trim();
                    if !n.is_empty()
                        && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '#')
                        && !NOT_METHOD.contains(&n)
                        && line.trim_end().ends_with('{')
                    {
                        found = Some((n.to_string(), SymKind::Method));
                    }
                }
            }
        }
        if let Some((name, kind)) = found {
            let name: String = name.chars().take(80).collect();
            out.push(Symbol { name, kind, line: ln, depth: class_stack.len() });
            if matches!(
                kind,
                SymKind::Class | SymKind::Interface | SymKind::Trait | SymKind::Enum | SymKind::Impl
            ) {
                class_stack.push((depth + 1, false));
            }
        }
        for c in line.bytes() {
            match c {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if let Some(top) = class_stack.last_mut() {
            if depth >= top.0 {
                top.1 = true;
            }
        }
    }
    out
}

fn outline_python(t: &str) -> Vec<Symbol> {
    let code = code_only(t, Lang::Python);
    let mut out = Vec::new();
    let mut stack: Vec<(usize, SymKind)> = Vec::new();
    for (ln, line) in code.lines().enumerate() {
        let tl = line.trim_start();
        if tl.is_empty() {
            continue;
        }
        let indent: usize = line[..line.len() - tl.len()]
            .chars()
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        while let Some(&(i, _)) = stack.last() {
            if indent <= i {
                stack.pop();
            } else {
                break;
            }
        }
        let tl2 = tl.strip_prefix("async ").unwrap_or(tl);
        let (kw, kind) = if let Some(r) = tl2.strip_prefix("def ") {
            let k = if matches!(stack.last(), Some((_, SymKind::Class))) {
                SymKind::Method
            } else {
                SymKind::Function
            };
            (r, k)
        } else if let Some(r) = tl2.strip_prefix("class ") {
            (r, SymKind::Class)
        } else {
            continue;
        };
        let name: String = kw.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if name.is_empty() {
            continue;
        }
        out.push(Symbol { name, kind, line: ln, depth: stack.len() });
        stack.push((indent, kind));
    }
    out
}

fn outline_css(t: &str) -> Vec<Symbol> {
    let code = code_only(t, Lang::Css);
    let mut out = Vec::new();
    let mut depth = 0usize;
    for (ln, line) in code.lines().enumerate() {
        if let Some(p) = line.find('{') {
            let sel = line[..p].trim();
            if !sel.is_empty() {
                out.push(Symbol {
                    name: sel.chars().take(80).collect(),
                    kind: SymKind::Selector,
                    line: ln,
                    depth,
                });
            }
        }
        for c in line.bytes() {
            match c {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    out
}

fn outline_md(t: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut fence = false;
    for (ln, line) in t.lines().enumerate() {
        let tl = line.trim_start();
        if tl.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if tl.starts_with('#') {
            let level = tl.chars().take_while(|c| *c == '#').count();
            let name = tl[level..].trim();
            if !name.is_empty() {
                out.push(Symbol {
                    name: name.to_string(),
                    kind: SymKind::Heading,
                    line: ln,
                    depth: level.saturating_sub(1),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_outline() {
        let t = "<?php\nnamespace App;\n\n// function fake()\nclass UserController extends Controller\n{\n    public function index(Request $r)\n    {\n        $f = function ($x) { return 1; };\n        return \"function nope()\";\n    }\n\n    private static function helper(): int { return 1; }\n}\n\nfunction global_fn() {}\n";
        let o = outline(t, Lang::Php);
        let names: Vec<_> = o.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("UserController", SymKind::Class),
                ("index", SymKind::Method),
                ("helper", SymKind::Method),
                ("global_fn", SymKind::Function)
            ]
        );
        assert_eq!(o[1].line, 6);
    }

    #[test]
    fn js_outline() {
        let t = "export class Foo {\n  constructor(a) {\n  }\n  async load() {\n    if (x) {\n    }\n  }\n}\nconst bar = (a) => a;\nfunction baz() {}\n";
        let o = outline(t, Lang::JavaScript);
        let names: Vec<_> = o.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["Foo", "constructor", "load", "bar", "baz"]);
    }

    #[test]
    fn rust_outline() {
        let t = "pub struct A;\nimpl A {\n    pub fn new() -> Self { A }\n}\nfn main() {}\n";
        let o = outline(t, Lang::Rust);
        let names: Vec<_> = o.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(
            names,
            vec![
                ("A", SymKind::Struct),
                ("A", SymKind::Impl),
                ("new", SymKind::Method),
                ("main", SymKind::Function)
            ]
        );
    }

    #[test]
    fn py_outline() {
        let t = "class A:\n    def f(self):\n        pass\n\ndef g():\n    pass\n";
        let o = outline(t, Lang::Python);
        let names: Vec<_> = o.iter().map(|s| (s.name.as_str(), s.kind)).collect();
        assert_eq!(
            names,
            vec![("A", SymKind::Class), ("f", SymKind::Method), ("g", SymKind::Function)]
        );
    }
}
