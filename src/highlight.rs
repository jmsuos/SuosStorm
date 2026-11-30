//! Lichtgewicht, dependency-vrije syntax highlighter.
//! Levert aaneengesloten byte-spans (start, eind, soort) die de hele tekst dekken.

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Text,
    Keyword,
    Str,
    Number,
    Comment,
    Function,
    Variable,
    Type,
    Tag,
    Attr,
    Punct,
    Meta,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Lang {
    Php,
    JavaScript,
    TypeScript,
    Html,
    Css,
    Rust,
    Python,
    Json,
    Sql,
    Markdown,
    Yaml,
    Toml,
    Shell,
    CFamily,
    Plain,
}

impl Lang {
    pub fn from_path(p: &Path) -> Lang {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if name == "dockerfile" || name == "makefile" || name == ".env" || name.starts_with(".env.") {
            return Lang::Shell;
        }
        if name == ".htaccess" || name == ".gitignore" {
            return Lang::Shell;
        }
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "php" | "phtml" | "php3" | "php4" | "php5" | "phpt" | "inc" => Lang::Php,
            "js" | "mjs" | "cjs" | "jsx" => Lang::JavaScript,
            "ts" | "tsx" | "mts" | "cts" => Lang::TypeScript,
            "html" | "htm" | "vue" | "svelte" | "twig" | "xml" | "svg" | "xhtml" => Lang::Html,
            "css" | "scss" | "sass" | "less" => Lang::Css,
            "rs" => Lang::Rust,
            "py" | "pyw" => Lang::Python,
            "json" | "jsonc" | "lock" => Lang::Json,
            "sql" => Lang::Sql,
            "md" | "markdown" => Lang::Markdown,
            "yml" | "yaml" | "neon" => Lang::Yaml,
            "toml" | "ini" | "cfg" | "conf" => Lang::Toml,
            "sh" | "bash" | "zsh" | "bat" | "cmd" | "ps1" | "env" => Lang::Shell,
            "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" | "java" | "cs" | "go" | "kt" | "kts"
            | "swift" | "dart" | "scala" => Lang::CFamily,
            _ => Lang::Plain,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Lang::Php => "PHP",
            Lang::JavaScript => "JavaScript",
            Lang::TypeScript => "TypeScript",
            Lang::Html => "HTML",
            Lang::Css => "CSS",
            Lang::Rust => "Rust",
            Lang::Python => "Python",
            Lang::Json => "JSON",
            Lang::Sql => "SQL",
            Lang::Markdown => "Markdown",
            Lang::Yaml => "YAML",
            Lang::Toml => "TOML/INI",
            Lang::Shell => "Shell",
            Lang::CFamily => "C-familie",
            Lang::Plain => "Platte tekst",
        }
    }

    /// Prefix voor regelcommentaar (Ctrl+/).
    pub fn line_comment(&self) -> &'static str {
        match self {
            Lang::Python | Lang::Yaml | Lang::Toml | Lang::Shell => "#",
            Lang::Sql => "--",
            _ => "//",
        }
    }

    pub fn keywords(&self) -> &'static [&'static str] {
        match self {
            Lang::Php => PHP_KW,
            Lang::JavaScript => JS_KW,
            Lang::TypeScript => TS_KW,
            Lang::Rust => RUST_KW,
            Lang::Python => PY_KW,
            Lang::Sql => SQL_KW,
            Lang::Shell => SH_KW,
            Lang::CFamily => C_KW,
            _ => &[],
        }
    }
}

const PHP_KW: &[&str] = &[
    "abstract", "and", "array", "as", "break", "callable", "case", "catch", "class", "clone",
    "const", "continue", "declare", "default", "do", "echo", "else", "elseif", "empty",
    "enddeclare", "endfor", "endforeach", "endif", "endswitch", "endwhile", "enum", "extends",
    "final", "finally", "fn", "for", "foreach", "function", "global", "goto", "if", "implements",
    "include", "include_once", "instanceof", "insteadof", "interface", "isset", "list", "match",
    "namespace", "new", "or", "print", "private", "protected", "public", "readonly", "require",
    "require_once", "return", "static", "switch", "throw", "trait", "try", "unset", "use", "var",
    "while", "xor", "yield", "true", "false", "null", "self", "parent", "die", "exit",
];
const PHP_TYPES: &[&str] = &[
    "int", "float", "string", "bool", "void", "never", "mixed", "object", "iterable", "null",
];
const JS_KW: &[&str] = &[
    "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do",
    "else", "export", "extends", "finally", "for", "function", "if", "import", "in", "instanceof",
    "let", "new", "return", "super", "switch", "this", "throw", "try", "typeof", "var", "void",
    "while", "with", "yield", "async", "await", "of", "static", "get", "set", "true", "false",
    "null", "undefined", "from", "as",
];
const TS_KW: &[&str] = &[
    "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do",
    "else", "export", "extends", "finally", "for", "function", "if", "import", "in", "instanceof",
    "let", "new", "return", "super", "switch", "this", "throw", "try", "typeof", "var", "void",
    "while", "with", "yield", "async", "await", "of", "static", "get", "set", "true", "false",
    "null", "undefined", "from", "as", "interface", "type", "enum", "implements", "private",
    "protected", "public", "readonly", "abstract", "declare", "namespace", "keyof", "infer", "is",
    "satisfies",
];
const TS_TYPES: &[&str] = &[
    "string", "number", "boolean", "any", "unknown", "never", "symbol", "bigint", "object",
];
const RUST_KW: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
];
const RUST_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
    "f32", "f64", "bool", "char", "str",
];
const PY_KW: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
    "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try",
    "while", "with", "yield", "self", "match", "case",
];
const SQL_KW: &[&str] = &[
    "select", "from", "where", "insert", "into", "values", "update", "set", "delete", "create",
    "table", "alter", "drop", "index", "join", "left", "right", "inner", "outer", "on", "and",
    "or", "not", "null", "is", "as", "order", "by", "group", "having", "limit", "offset",
    "distinct", "union", "all", "primary", "key", "foreign", "references", "default", "exists",
    "in", "like", "between", "case", "when", "then", "else", "end", "begin", "commit",
    "rollback", "view", "asc", "desc", "count", "sum", "avg", "min", "max", "if", "unique",
    "auto_increment", "engine", "charset", "constraint", "cascade", "truncate", "with",
];
const SQL_TYPES: &[&str] = &[
    "int", "integer", "bigint", "smallint", "tinyint", "varchar", "char", "text", "date",
    "datetime", "timestamp", "decimal", "float", "double", "boolean", "json", "blob", "uuid",
];
const SH_KW: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "function",
    "in", "return", "export", "local", "echo", "exit", "set", "unset", "source", "alias",
    "FROM", "RUN", "CMD", "COPY", "ADD", "ENV", "WORKDIR", "EXPOSE", "ENTRYPOINT", "ARG",
];
const C_KW: &[&str] = &[
    "auto", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do",
    "else", "enum", "extern", "final", "finally", "for", "func", "go", "goto", "if", "import",
    "interface", "namespace", "new", "package", "private", "protected", "public", "return",
    "sizeof", "static", "struct", "switch", "template", "this", "throw", "try", "typedef",
    "union", "using", "virtual", "volatile", "while", "true", "false", "null", "nullptr", "nil",
    "var", "val", "fun", "override", "abstract", "extends", "implements", "defer", "chan",
    "select", "range", "type", "map", "let", "guard", "async", "await", "readonly", "sealed",
];
const C_TYPES: &[&str] = &[
    "int", "long", "short", "char", "float", "double", "void", "bool", "boolean", "byte",
    "string", "unsigned", "signed", "uint", "int32", "int64", "uint32", "uint64", "float64",
    "error", "any",
];

struct Out {
    v: Vec<(usize, usize, Kind)>,
}

impl Out {
    fn push(&mut self, a: usize, b: usize, k: Kind) {
        if a >= b {
            return;
        }
        if let Some(l) = self.v.last_mut() {
            if l.2 == k && l.1 == a {
                l.1 = b;
                return;
            }
        }
        self.v.push((a, b, k));
    }
}

#[inline]
fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}
#[inline]
fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn find_bytes(b: &[u8], from: usize, end: usize, pat: &[u8]) -> Option<usize> {
    if pat.is_empty() || from >= end {
        return None;
    }
    let hay = &b[from..end];
    hay.windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}

fn find_ci(b: &[u8], from: usize, end: usize, pat: &[u8]) -> Option<usize> {
    if from >= end || end - from < pat.len() {
        return None;
    }
    b[from..end]
        .windows(pat.len())
        .position(|w| w.eq_ignore_ascii_case(pat))
        .map(|p| p + from)
}

fn line_end(b: &[u8], from: usize, end: usize) -> usize {
    b[from..end]
        .iter()
        .position(|&c| c == b'\n')
        .map(|p| p + from)
        .unwrap_or(end)
}

/// Ga één teken (UTF-8) verder.
fn next_char(t: &str, i: usize) -> usize {
    let mut j = i + 1;
    let b = t.as_bytes();
    while j < b.len() && (b[j] & 0xC0) == 0x80 {
        j += 1;
    }
    j
}

struct CLike {
    kw: &'static [&'static str],
    types: &'static [&'static str],
    line_comments: &'static [&'static str],
    block: bool,
    quotes: &'static [u8],
    var_prefix: Option<u8>,
    ci: bool,
    triple: bool,
    rust: bool,
    upper_is_type: bool,
    decorators: bool,
}

fn clike_for(lang: Lang) -> CLike {
    let base = CLike {
        kw: &[],
        types: &[],
        line_comments: &["//"],
        block: true,
        quotes: b"\"'",
        var_prefix: None,
        ci: false,
        triple: false,
        rust: false,
        upper_is_type: true,
        decorators: false,
    };
    match lang {
        Lang::Php => CLike {
            kw: PHP_KW,
            types: PHP_TYPES,
            line_comments: &["//", "#"],
            var_prefix: Some(b'$'),
            ci: true,
            ..base
        },
        Lang::JavaScript => CLike { kw: JS_KW, quotes: b"\"'`", decorators: true, ..base },
        Lang::TypeScript => CLike {
            kw: TS_KW,
            types: TS_TYPES,
            quotes: b"\"'`",
            decorators: true,
            ..base
        },
        Lang::Rust => CLike { kw: RUST_KW, types: RUST_TYPES, quotes: b"\"", rust: true, ..base },
        Lang::Python => CLike {
            kw: PY_KW,
            line_comments: &["#"],
            block: false,
            triple: true,
            decorators: true,
            ..base
        },
        Lang::Sql => CLike {
            kw: SQL_KW,
            types: SQL_TYPES,
            line_comments: &["--", "#"],
            quotes: b"\"'`",
            ci: true,
            upper_is_type: false,
            ..base
        },
        Lang::Shell => CLike {
            kw: SH_KW,
            line_comments: &["#", "REM ", "::"],
            block: false,
            var_prefix: Some(b'$'),
            upper_is_type: false,
            ..base
        },
        Lang::CFamily => CLike {
            kw: C_KW,
            types: C_TYPES,
            quotes: b"\"'`",
            decorators: true,
            ..base
        },
        _ => base,
    }
}

fn lex_clike(t: &str, start: usize, end: usize, cfg: &CLike, out: &mut Out) {
    let b = t.as_bytes();
    let mut i = start;
    'outer: while i < end {
        let c = b[i];
        // Regelcommentaar
        for m in cfg.line_comments {
            let mb = m.as_bytes();
            if b[i..end].starts_with(mb) {
                // '#' in PHP alleen als het geen attribuut #[ is
                if *m == "#" && cfg.var_prefix == Some(b'$') && i + 1 < end && b[i + 1] == b'[' {
                    continue;
                }
                let j = line_end(b, i, end);
                out.push(i, j, Kind::Comment);
                i = j;
                continue 'outer;
            }
        }
        if cfg.block && b[i..end].starts_with(b"/*") {
            let j = find_bytes(b, i + 2, end, b"*/").map(|p| p + 2).unwrap_or(end);
            out.push(i, j, Kind::Comment);
            i = j;
            continue;
        }
        if cfg.triple && (b[i..end].starts_with(b"\"\"\"") || b[i..end].starts_with(b"'''")) {
            let pat = &b[i..i + 3];
            let j = find_bytes(b, i + 3, end, pat).map(|p| p + 3).unwrap_or(end);
            out.push(i, j, Kind::Str);
            i = j;
            continue;
        }
        if cfg.rust && c == b'\'' {
            let is_char = (i + 2 < end && b[i + 2] == b'\'') || (i + 1 < end && b[i + 1] == b'\\');
            if is_char {
                let mut j = i + 1;
                while j < end {
                    if b[j] == b'\\' {
                        j += 2;
                        continue;
                    }
                    if b[j] == b'\'' {
                        j += 1;
                        break;
                    }
                    if b[j] == b'\n' {
                        break;
                    }
                    j += 1;
                }
                let j = j.min(end);
                out.push(i, j, Kind::Str);
                i = j;
            } else {
                let mut j = i + 1;
                while j < end && is_ident(b[j]) {
                    j += 1;
                }
                out.push(i, j, Kind::Type);
                i = j;
            }
            continue;
        }
        if cfg.rust && c == b'#' && i + 1 < end && (b[i + 1] == b'[' || b[i + 1] == b'!') {
            let j = find_bytes(b, i, end, b"]").map(|p| p + 1).unwrap_or(end);
            out.push(i, j, Kind::Meta);
            i = j;
            continue;
        }
        if cfg.var_prefix == Some(b'$') && c == b'#' && i + 1 < end && b[i + 1] == b'[' {
            let j = find_bytes(b, i, end, b"]").map(|p| p + 1).unwrap_or(end);
            out.push(i, j, Kind::Meta);
            i = j;
            continue;
        }
        if cfg.quotes.contains(&c) {
            let mut j = i + 1;
            while j < end {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == c {
                    j += 1;
                    break;
                }
                j += 1;
            }
            let j = j.min(end);
            out.push(i, j, Kind::Str);
            i = j;
            continue;
        }
        if let Some(vp) = cfg.var_prefix {
            if c == vp && i + 1 < end && (is_ident_start(b[i + 1]) || b[i + 1] == b'{') {
                let mut j = i + 1;
                if b[j] == b'{' {
                    j = find_bytes(b, j, end, b"}").map(|p| p + 1).unwrap_or(end);
                } else {
                    while j < end && is_ident(b[j]) {
                        j += 1;
                    }
                }
                out.push(i, j, Kind::Variable);
                i = j;
                continue;
            }
        }
        if cfg.decorators && c == b'@' && i + 1 < end && is_ident_start(b[i + 1]) {
            let mut j = i + 1;
            while j < end && (is_ident(b[j]) || b[j] == b'.') {
                j += 1;
            }
            out.push(i, j, Kind::Meta);
            i = j;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i + 1;
            while j < end && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_') {
                j += 1;
            }
            out.push(i, j, Kind::Number);
            i = j;
            continue;
        }
        if is_ident_start(c) {
            let mut j = i + 1;
            while j < end && is_ident(b[j]) {
                j += 1;
            }
            let word = &t[i..j];
            let is_kw = if cfg.ci {
                cfg.kw.iter().any(|k| k.eq_ignore_ascii_case(word))
            } else {
                cfg.kw.contains(&word)
            };
            let kind = if is_kw {
                Kind::Keyword
            } else if (cfg.ci && cfg.types.iter().any(|k| k.eq_ignore_ascii_case(word)))
                || (!cfg.ci && cfg.types.contains(&word))
            {
                Kind::Type
            } else {
                let mut k = j;
                while k < end && (b[k] == b' ' || b[k] == b'\t') {
                    k += 1;
                }
                // vorige niet-spatie
                let mut p = i;
                while p > start && (b[p - 1] == b' ' || b[p - 1] == b'\t') {
                    p -= 1;
                }
                let after_access = p > start
                    && (b[p - 1] == b'.' || (p >= start + 2 && b[p - 1] == b'>' && b[p - 2] == b'-'));
                if k < end && b[k] == b'(' {
                    Kind::Function
                } else if cfg.rust && k < end && b[k] == b'!' {
                    Kind::Meta
                } else if cfg.upper_is_type && word.as_bytes()[0].is_ascii_uppercase() {
                    Kind::Type
                } else if after_access {
                    Kind::Attr
                } else {
                    Kind::Text
                }
            };
            out.push(i, j, kind);
            i = j;
            continue;
        }
        if c.is_ascii_whitespace() {
            let mut j = i + 1;
            while j < end && b[j].is_ascii_whitespace() {
                j += 1;
            }
            out.push(i, j, Kind::Text);
            i = j;
            continue;
        }
        if c.is_ascii() {
            out.push(i, i + 1, Kind::Punct);
            i += 1;
        } else {
            let j = next_char(t, i).min(end);
            out.push(i, j, Kind::Text);
            i = j;
        }
    }
}

fn lex_html(t: &str, start: usize, end: usize, out: &mut Out) {
    let b = t.as_bytes();
    let mut i = start;
    while i < end {
        if b[i..end].starts_with(b"<!--") {
            let j = find_bytes(b, i + 4, end, b"-->").map(|p| p + 3).unwrap_or(end);
            out.push(i, j, Kind::Comment);
            i = j;
            continue;
        }
        if b[i] == b'<'
            && i + 1 < end
            && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'/' || b[i + 1] == b'!')
        {
            let mut j = i + 1;
            let closing = b[j] == b'/';
            if closing || b[j] == b'!' {
                j += 1;
            }
            let ns = j;
            while j < end && (is_ident(b[j]) || b[j] == b'-' || b[j] == b':' || b[j] == b'.') {
                j += 1;
            }
            let name = t[ns..j].to_ascii_lowercase();
            out.push(i, j, Kind::Tag);
            // attributen
            while j < end && b[j] != b'>' {
                let c = b[j];
                if c == b'/' && j + 1 < end && b[j + 1] == b'>' {
                    break;
                }
                if c.is_ascii_whitespace() {
                    let s = j;
                    while j < end && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    out.push(s, j, Kind::Text);
                } else if c == b'"' || c == b'\'' {
                    let s = j;
                    j = find_bytes(b, j + 1, end, &[c]).map(|p| p + 1).unwrap_or(end);
                    out.push(s, j, Kind::Str);
                } else if is_ident_start(c) || c == b'@' || c == b':' || c == b'-' || c == b'#' {
                    let s = j;
                    while j < end
                        && (is_ident(b[j]) || matches!(b[j], b'-' | b':' | b'@' | b'.' | b'#'))
                    {
                        j += 1;
                    }
                    out.push(s, j, Kind::Attr);
                } else if c.is_ascii() {
                    out.push(j, j + 1, Kind::Punct);
                    j += 1;
                } else {
                    let s = j;
                    j = next_char(t, j).min(end);
                    out.push(s, j, Kind::Text);
                }
            }
            if j < end {
                if b[j] == b'/' {
                    let e = (j + 2).min(end);
                    out.push(j, e, Kind::Tag);
                    j = e;
                } else {
                    out.push(j, j + 1, Kind::Tag);
                    j += 1;
                }
            }
            i = j;
            if !closing && (name == "script" || name == "style") {
                let close = if name == "script" { &b"</script"[..] } else { &b"</style"[..] };
                let ce = find_ci(b, i, end, close).unwrap_or(end);
                if name == "script" {
                    lex_clike(t, i, ce, &clike_for(Lang::JavaScript), out);
                } else {
                    lex_css(t, i, ce, out);
                }
                i = ce;
            }
            continue;
        }
        // tekst tot volgende '<'
        let mut j = i + 1;
        while j < end && b[j] != b'<' {
            j += 1;
        }
        // zorg dat j op tekengrens ligt (alleen '<' is ascii, dus ok)
        out.push(i, j, Kind::Text);
        i = j;
    }
}

fn lex_css(t: &str, start: usize, end: usize, out: &mut Out) {
    let b = t.as_bytes();
    let mut i = start;
    let mut depth: i32 = 0;
    let mut expect_prop = false;
    while i < end {
        let c = b[i];
        if b[i..end].starts_with(b"/*") {
            let j = find_bytes(b, i + 2, end, b"*/").map(|p| p + 2).unwrap_or(end);
            out.push(i, j, Kind::Comment);
            i = j;
            continue;
        }
        if b[i..end].starts_with(b"//") {
            let j = line_end(b, i, end);
            out.push(i, j, Kind::Comment);
            i = j;
            continue;
        }
        if c == b'"' || c == b'\'' {
            let j = find_bytes(b, i + 1, end, &[c]).map(|p| p + 1).unwrap_or(end);
            out.push(i, j, Kind::Str);
            i = j;
            continue;
        }
        if c == b'{' {
            depth += 1;
            expect_prop = true;
            out.push(i, i + 1, Kind::Punct);
            i += 1;
            continue;
        }
        if c == b'}' {
            depth = (depth - 1).max(0);
            expect_prop = depth > 0;
            out.push(i, i + 1, Kind::Punct);
            i += 1;
            continue;
        }
        if c == b';' {
            expect_prop = depth > 0;
            out.push(i, i + 1, Kind::Punct);
            i += 1;
            continue;
        }
        if c == b'@' || (c == b'$' && i + 1 < end && is_ident_start(b[i + 1])) {
            let mut j = i + 1;
            while j < end && (is_ident(b[j]) || b[j] == b'-') {
                j += 1;
            }
            out.push(i, j, if c == b'@' { Kind::Keyword } else { Kind::Variable });
            i = j;
            continue;
        }
        if c.is_ascii_whitespace() {
            let mut j = i + 1;
            while j < end && b[j].is_ascii_whitespace() {
                j += 1;
            }
            out.push(i, j, Kind::Text);
            i = j;
            continue;
        }
        let in_value = depth > 0 && !expect_prop;
        if in_value {
            if c == b'#' {
                let mut j = i + 1;
                while j < end && b[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                out.push(i, j, Kind::Number);
                i = j;
                continue;
            }
            if c.is_ascii_digit() || (c == b'.' && i + 1 < end && b[i + 1].is_ascii_digit()) {
                let mut j = i + 1;
                while j < end && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'%') {
                    j += 1;
                }
                out.push(i, j, Kind::Number);
                i = j;
                continue;
            }
            if c == b'!' {
                let mut j = i + 1;
                while j < end && b[j].is_ascii_alphabetic() {
                    j += 1;
                }
                out.push(i, j, Kind::Keyword);
                i = j;
                continue;
            }
        }
        if is_ident_start(c) || c == b'-' || c == b'.' || c == b'#' || c == b':' || c == b'&' {
            let s = i;
            let mut j = i + 1;
            while j < end && (is_ident(b[j]) || b[j] == b'-') {
                j += 1;
            }
            let kind = if depth > 0 && expect_prop {
                // eigenschap of geneste selector
                let mut k = j;
                while k < end && b[k] == b' ' {
                    k += 1;
                }
                if c == b':' {
                    expect_prop = false;
                    Kind::Punct
                } else if k < end && b[k] == b':' {
                    Kind::Attr
                } else {
                    Kind::Tag
                }
            } else if in_value {
                let mut k = j;
                while k < end && b[k] == b' ' {
                    k += 1;
                }
                if k < end && b[k] == b'(' {
                    Kind::Function
                } else {
                    Kind::Text
                }
            } else if c == b'.' || c == b'#' {
                Kind::Function
            } else if c == b':' {
                Kind::Keyword
            } else {
                Kind::Tag
            };
            if c == b':' && kind == Kind::Punct {
                out.push(s, s + 1, Kind::Punct);
                i = s + 1;
                continue;
            }
            out.push(s, j, kind);
            i = j;
            continue;
        }
        if c.is_ascii() {
            out.push(i, i + 1, Kind::Punct);
            i += 1;
        } else {
            let j = next_char(t, i).min(end);
            out.push(i, j, Kind::Text);
            i = j;
        }
    }
}

fn lex_json(t: &str, out: &mut Out) {
    let b = t.as_bytes();
    let end = b.len();
    let mut i = 0;
    while i < end {
        let c = b[i];
        if c == b'"' {
            let mut j = i + 1;
            while j < end {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'"' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            let j = j.min(end);
            let mut k = j;
            while k < end && b[k].is_ascii_whitespace() {
                k += 1;
            }
            out.push(i, j, if k < end && b[k] == b':' { Kind::Attr } else { Kind::Str });
            i = j;
        } else if c.is_ascii_digit() || c == b'-' {
            let mut j = i + 1;
            while j < end && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'.' | b'+' | b'-')) {
                j += 1;
            }
            out.push(i, j, Kind::Number);
            i = j;
        } else if c.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < end && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            out.push(i, j, Kind::Keyword);
            i = j;
        } else if b[i..].starts_with(b"//") {
            let j = line_end(b, i, end);
            out.push(i, j, Kind::Comment);
            i = j;
        } else if c.is_ascii() {
            out.push(i, i + 1, if c.is_ascii_whitespace() { Kind::Text } else { Kind::Punct });
            i += 1;
        } else {
            let j = next_char(t, i);
            out.push(i, j, Kind::Text);
            i = j;
        }
    }
}

fn lex_markdown(t: &str, out: &mut Out) {
    let b = t.as_bytes();
    let mut i = 0;
    let mut fence = false;
    while i < b.len() {
        let le = line_end(b, i, b.len());
        let next = (le + 1).min(b.len());
        let line = &t[i..le];
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = !fence;
            out.push(i, next, Kind::Meta);
        } else if fence {
            out.push(i, next, Kind::Str);
        } else if trimmed.starts_with('#') {
            out.push(i, next, Kind::Keyword);
        } else if trimmed.starts_with('>') {
            out.push(i, next, Kind::Comment);
        } else {
            // inline `code`
            let mut j = i;
            let lb = line.as_bytes();
            let mut k = 0;
            let ws = lb.len() - trimmed.len();
            if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
                out.push(i, i + ws, Kind::Text);
                out.push(i + ws, i + ws + 1, Kind::Punct);
                j = i + ws + 1;
                k = ws + 1;
            }
            while k < lb.len() {
                if lb[k] == b'`' {
                    if let Some(p) = line[k + 1..].find('`') {
                        out.push(j, i + k, Kind::Text);
                        out.push(i + k, i + k + p + 2, Kind::Str);
                        k = k + p + 2;
                        j = i + k;
                        continue;
                    }
                }
                k += 1;
            }
            out.push(j, next, Kind::Text);
        }
        i = next;
    }
}

/// YAML (sep ':') en TOML/INI (sep '=').
fn lex_kv(t: &str, sep: u8, out: &mut Out) {
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let le = line_end(b, i, b.len());
        let next = (le + 1).min(b.len());
        let line = &t[i..le];
        let trimmed = line.trim_start();
        let ws = line.len() - trimmed.len();
        out.push(i, i + ws, Kind::Text);
        let s = i + ws;
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            out.push(s, next, Kind::Comment);
        } else if sep == b'=' && trimmed.starts_with('[') {
            out.push(s, next, Kind::Tag);
        } else {
            let mut p = s;
            if sep == b':' && trimmed.starts_with("- ") {
                out.push(p, p + 1, Kind::Punct);
                p += 1;
            }
            // sleutel
            let key_end = {
                let lb = &b[p..le];
                let mut q = None;
                let mut inq = 0u8;
                for (idx, &c) in lb.iter().enumerate() {
                    if inq != 0 {
                        if c == inq {
                            inq = 0;
                        }
                        continue;
                    }
                    if c == b'"' || c == b'\'' {
                        inq = c;
                        continue;
                    }
                    if c == sep && (sep == b'=' || idx + 1 == lb.len() || lb[idx + 1] == b' ') {
                        q = Some(p + idx);
                        break;
                    }
                    if c == b'#' {
                        break;
                    }
                }
                q
            };
            let vstart = if let Some(k) = key_end {
                out.push(p, k, Kind::Attr);
                out.push(k, k + 1, Kind::Punct);
                k + 1
            } else {
                p
            };
            // waarde
            let mut cfg = clike_for(Lang::Plain);
            cfg.line_comments = &["#"];
            cfg.block = false;
            cfg.kw = &["true", "false", "null", "yes", "no", "on", "off", "~"];
            cfg.upper_is_type = false;
            lex_clike(t, vstart, le, &cfg, out);
            out.push(le, next, Kind::Text);
        }
        i = next;
    }
}

/// Bereiken met PHP-code (tussen <?php en ?>), exclusief de tags.
pub fn php_regions(t: &str) -> Vec<(usize, usize)> {
    let b = t.as_bytes();
    let n = b.len();
    let mut v = Vec::new();
    let mut i = 0;
    while i < n {
        let p = match find_bytes(b, i, n, b"<?") {
            Some(p) => p,
            None => break,
        };
        let te = if b[p..].len() >= 5 && b[p..p + 5].eq_ignore_ascii_case(b"<?php") {
            p + 5
        } else if b[p..].starts_with(b"<?=") {
            p + 3
        } else {
            p + 2
        };
        let q = find_bytes(b, te, n, b"?>").unwrap_or(n);
        v.push((te, q));
        i = (q + 2).min(n);
        if q >= n {
            break;
        }
    }
    v
}

fn lex_php(t: &str, out: &mut Out) {
    let n = t.len();
    let mut i = 0;
    let cfg = clike_for(Lang::Php);
    for (s, e) in php_regions(t) {
        // tag-begin ligt vóór s: zoek "<?" terug
        let tag_start = t[..s].rfind("<?").unwrap_or(s);
        lex_html(t, i, tag_start, out);
        out.push(tag_start, s, Kind::Meta);
        lex_clike(t, s, e, &cfg, out);
        if e < n {
            out.push(e, (e + 2).min(n), Kind::Meta);
        }
        i = (e + 2).min(n);
    }
    if i < n {
        lex_html(t, i, n, out);
    }
}

pub fn highlight(t: &str, lang: Lang) -> Vec<(usize, usize, Kind)> {
    let mut out = Out { v: Vec::new() };
    match lang {
        Lang::Php => lex_php(t, &mut out),
        Lang::Html => lex_html(t, 0, t.len(), &mut out),
        Lang::Css => lex_css(t, 0, t.len(), &mut out),
        Lang::Json => lex_json(t, &mut out),
        Lang::Markdown => lex_markdown(t, &mut out),
        Lang::Yaml => lex_kv(t, b':', &mut out),
        Lang::Toml => lex_kv(t, b'=', &mut out),
        Lang::Plain => out.push(0, t.len(), Kind::Text),
        other => lex_clike(t, 0, t.len(), &clike_for(other), &mut out),
    }
    out.v
}

/// Combineer spans met gemarkeerde bereiken (zoekresultaten).
pub fn segments(
    spans: &[(usize, usize, Kind)],
    marks: &[(usize, usize)],
) -> Vec<(usize, usize, Kind, bool)> {
    let mut out = Vec::with_capacity(spans.len() + marks.len() * 2);
    let mut mi = 0;
    for &(a, b, k) in spans {
        let mut pos = a;
        while pos < b {
            while mi < marks.len() && marks[mi].1 <= pos {
                mi += 1;
            }
            if mi < marks.len() && marks[mi].0 <= pos {
                let end = marks[mi].1.min(b);
                out.push((pos, end, k, true));
                pos = end;
            } else {
                let end = if mi < marks.len() { marks[mi].0.min(b) } else { b };
                out.push((pos, end, k, false));
                pos = end;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_cover(t: &str, lang: Lang) -> Vec<(usize, usize, Kind)> {
        let s = highlight(t, lang);
        let mut pos = 0;
        for &(a, b, _) in &s {
            assert_eq!(a, pos, "gat in spans voor {:?}", lang);
            assert!(b > a);
            assert!(t.is_char_boundary(a) && t.is_char_boundary(b));
            pos = b;
        }
        assert_eq!(pos, t.len());
        s
    }

    fn kind_of(t: &str, s: &[(usize, usize, Kind)], word: &str) -> Kind {
        let p = t.find(word).unwrap();
        s.iter().find(|x| x.0 <= p && p < x.1).unwrap().2
    }

    #[test]
    fn php_basic() {
        let t = "<h1>Hoi ü</h1>\n<?php\n// comment\nclass Foo extends Bar {\n  public function baz($x) { return \"str $x\"; }\n}\n?>\n<p class=\"a\">é</p>";
        let s = check_cover(t, Lang::Php);
        assert_eq!(kind_of(t, &s, "class Foo"), Kind::Keyword);
        assert_eq!(kind_of(t, &s, "Foo"), Kind::Type);
        assert_eq!(kind_of(t, &s, "baz"), Kind::Function);
        assert_eq!(kind_of(t, &s, "$x)"), Kind::Variable);
        assert_eq!(kind_of(t, &s, "// comment"), Kind::Comment);
        assert_eq!(kind_of(t, &s, "\"str"), Kind::Str);
        assert_eq!(kind_of(t, &s, "h1"), Kind::Tag);
        assert_eq!(kind_of(t, &s, "class=\"a"), Kind::Attr);
    }

    #[test]
    fn all_langs_cover_unicode() {
        let t = "héllo /* ✓ */ 'naïve' \"x\" 12.5 #[a] `b` <a href='x'>ü</a> {color:#fff; a: 1px} $v // 🎉\n# kop\n- k: v\n[s]\nk = 'v' ; c\n";
        for l in [
            Lang::Php, Lang::JavaScript, Lang::TypeScript, Lang::Html, Lang::Css, Lang::Rust,
            Lang::Python, Lang::Json, Lang::Sql, Lang::Markdown, Lang::Yaml, Lang::Toml,
            Lang::Shell, Lang::CFamily, Lang::Plain,
        ] {
            check_cover(t, l);
            check_cover("", l);
            check_cover("'", l);
            check_cover("\"unterminated", l);
            check_cover("/*", l);
            check_cover("<?php", l);
            check_cover("<", l);
            check_cover("$", l);
            check_cover("ü", l);
        }
    }

    #[test]
    fn rust_lifetime_and_char() {
        let t = "fn a<'b>(x: &'b str) -> char { 'c' }";
        let s = check_cover(t, Lang::Rust);
        assert_eq!(kind_of(t, &s, "'b>"), Kind::Type);
        assert_eq!(kind_of(t, &s, "'c'"), Kind::Str);
        assert_eq!(kind_of(t, &s, "fn"), Kind::Keyword);
    }

    #[test]
    fn html_script_style() {
        let t = "<style>.a { color: red; }</style><script>const x = 1;</script>";
        let s = check_cover(t, Lang::Html);
        assert_eq!(kind_of(t, &s, "const"), Kind::Keyword);
        assert_eq!(kind_of(t, &s, "color"), Kind::Attr);
        assert_eq!(kind_of(t, &s, ".a"), Kind::Function);
    }

    #[test]
    fn fuzz_no_panic() {
        let alphabet: Vec<char> = "<?php>/*'\"`#$@{}[]();:=-!.\\\n \taZ09éü🎉".chars().collect();
        let mut seed: u64 = 0x1234_5678;
        for _ in 0..3000 {
            let len = (seed % 40) as usize;
            let mut s = String::new();
            for _ in 0..len {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                s.push(alphabet[(seed % alphabet.len() as u64) as usize]);
            }
            for l in [
                Lang::Php, Lang::JavaScript, Lang::Html, Lang::Css, Lang::Rust, Lang::Python,
                Lang::Json, Lang::Sql, Lang::Markdown, Lang::Yaml, Lang::Toml, Lang::Shell,
            ] {
                check_cover(&s, l);
                let _ = crate::structure::outline(&s, l);
            }
        }
    }

    #[test]
    fn segments_merge() {
        let spans = vec![(0, 5, Kind::Text), (5, 10, Kind::Keyword)];
        let marks = vec![(3, 7)];
        let seg = segments(&spans, &marks);
        assert_eq!(
            seg,
            vec![
                (0, 3, Kind::Text, false),
                (3, 5, Kind::Text, true),
                (5, 7, Kind::Keyword, true),
                (7, 10, Kind::Keyword, false)
            ]
        );
    }
}
