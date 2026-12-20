//! LSP-client: start taalservers (via stdio), houdt geopende documenten synchroon en
//! verwerkt aanvulling, hover, ga-naar-definitie en diagnostiek (foutcontrole).
//!
//! Posities in het LSP-protocol zijn (regel, UTF-16-kolom). De editor werkt met
//! teken-indexen; `to_lsp_pos` / `from_lsp_pos` rekenen om. Alle tekst is hier al
//! naar LF genormaliseerd.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::terminal::Repaint;

// ───────────────────────────── Servers ─────────────────────────────

pub struct ServerSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub cmd: &'static str,
    pub install: &'static str,
    /// uitleg als er geen installatieopdracht is (of die niet volstaat)
    pub hint: &'static str,
}

pub const SERVERS: &[ServerSpec] = &[
    ServerSpec {
        key: "php",
        name: "PHP (Intelephense)",
        cmd: "intelephense --stdio",
        install: "npm install -g intelephense",
        hint: "",
    },
    ServerSpec {
        key: "ts",
        name: "JavaScript / TypeScript",
        cmd: "typescript-language-server --stdio",
        install: "npm install -g typescript typescript-language-server",
        hint: "",
    },
    ServerSpec {
        key: "html",
        name: "HTML / XHTML",
        cmd: "vscode-html-language-server --stdio",
        install: "npm install -g vscode-langservers-extracted",
        hint: "",
    },
    ServerSpec {
        key: "css",
        name: "CSS / SCSS / Less",
        cmd: "vscode-css-language-server --stdio",
        install: "npm install -g vscode-langservers-extracted",
        hint: "",
    },
    ServerSpec {
        key: "json",
        name: "JSON",
        cmd: "vscode-json-language-server --stdio",
        install: "npm install -g vscode-langservers-extracted",
        hint: "",
    },
    ServerSpec {
        key: "python",
        name: "Python (Pyright)",
        cmd: "pyright-langserver --stdio",
        install: "npm install -g pyright",
        hint: "",
    },
    ServerSpec {
        key: "xml",
        name: "XML (LemMinX)",
        cmd: "lemminx",
        install: "",
        hint: "Download de binaire LemMinX uit de releases van redhat-developer/vscode-xml op GitHub en zet lemminx in PATH. Zonder LemMinX werkt de ingebouwde XML-controle.",
    },
    ServerSpec {
        key: "rust",
        name: "Rust (rust-analyzer)",
        cmd: "rust-analyzer",
        // rust-src: ga-naar-definitie in de standaardbibliotheek
        install: "rustup component add rust-analyzer rust-src",
        hint: "",
    },
    ServerSpec {
        key: "csharp",
        name: "C# (csharp-ls)",
        cmd: "csharp-ls",
        install: "dotnet tool install --global csharp-ls",
        hint: "Vereist de .NET SDK (dotnet).",
    },
    ServerSpec {
        key: "java",
        name: "Java (Eclipse JDT LS)",
        cmd: "jdtls",
        install: if cfg!(target_os = "macos") { "brew install jdtls" } else { "" },
        hint: "Vereist Java 21+ en Python 3. Download jdtls (download.eclipse.org/jdtls/milestones), pak het uit en zet de map bin in PATH (of vul hier het volledige pad naar bin/jdtls in). Projecten met Maven, Gradle of losse .java-bestanden.",
    },
    ServerSpec {
        key: "cpp",
        name: "C / C++ (clangd)",
        cmd: "clangd --header-insertion-decorators=0",
        install: if cfg!(windows) {
            "winget install --id LLVM.LLVM -e"
        } else if cfg!(target_os = "macos") {
            "brew install llvm"
        } else {
            "sudo apt install -y clangd"
        },
        hint: "Voor projecten met eigen include-mappen of compileropties: laat je buildsysteem een compile_commands.json maken (CMake: -DCMAKE_EXPORT_COMPILE_COMMANDS=ON) of zet de opties in compile_flags.txt in de projectmap.",
    },
];

pub fn spec(key: &str) -> Option<&'static ServerSpec> {
    SERVERS.iter().find(|s| s.key == key)
}

/// Welke server (sleutel) en welke LSP-taal-id bij dit bestand horen.
pub fn server_for(path: &Path) -> Option<(&'static str, &'static str)> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    Some(match ext.as_str() {
        "php" | "phtml" | "php3" | "php4" | "php5" | "phpt" | "inc" => ("php", "php"),
        "js" | "mjs" | "cjs" => ("ts", "javascript"),
        "jsx" => ("ts", "javascriptreact"),
        "ts" | "mts" | "cts" => ("ts", "typescript"),
        "tsx" => ("ts", "typescriptreact"),
        "html" | "htm" | "xhtml" => ("html", "html"),
        "css" => ("css", "css"),
        "scss" => ("css", "scss"),
        "less" => ("css", "less"),
        "json" | "jsonc" => ("json", "json"),
        "py" | "pyw" => ("python", "python"),
        "xml" | "xsd" | "xsl" | "xslt" | "svg" | "xaml" | "csproj" | "plist" => ("xml", "xml"),
        "rs" => ("rust", "rust"),
        "cs" | "csx" => ("csharp", "csharp"),
        "java" => ("java", "java"),
        "c" => ("cpp", "c"),
        "h" | "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" | "ipp" | "tpp" | "inl" | "ino" => ("cpp", "cpp"),
        _ => return None,
    })
}

/// Splits een opdrachtregel in woorden; "aanhalingstekens" groeperen.
pub fn split_cmd(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

/// Zoekt `typescript/lib/tsserver.js` bij een geïnstalleerde typescript-language-server:
/// lokaal (`node_modules/.bin/x.cmd` → `node_modules/typescript`) of globaal
/// (`%APPDATA%\npm\x.cmd` → `%APPDATA%\npm\node_modules\typescript`).
pub fn find_tsserver(server_exe: &Path) -> Option<PathBuf> {
    let bin = server_exe.parent()?;
    let cands = [
        bin.parent().map(|nm| nm.join("typescript").join("lib").join("tsserver.js")),
        Some(bin.join("node_modules").join("typescript").join("lib").join("tsserver.js")),
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("npm").join("node_modules").join("typescript").join("lib").join("tsserver.js")),
        // Linux/macOS: globale npm-installatie (`<prefix>/bin/x` → `<prefix>/lib/node_modules/typescript`)
        bin.parent().map(|pre| pre.join("lib").join("node_modules").join("typescript").join("lib").join("tsserver.js")),
        // `<prefix>/bin/x` is een symlink naar `.../node_modules/typescript-language-server/lib/cli.mjs`
        std::fs::canonicalize(server_exe).ok().and_then(|real| {
            let nm = real.ancestors().find(|a| a.file_name().map(|n| n == "node_modules").unwrap_or(false))?.to_path_buf();
            Some(nm.join("typescript").join("lib").join("tsserver.js"))
        }),
    ];
    cands.into_iter().flatten().find(|p| p.is_file())
}

/// `tsc` van TypeScript 7 of nieuwer (de native versie met ingebouwde taalserver: `tsc --lsp --stdio`).
pub fn find_native_tsc() -> Option<PathBuf> {
    let tsc = find_program("tsc")?;
    let bin = tsc.parent()?;
    let cands = [
        std::fs::canonicalize(&tsc).ok().and_then(|real| {
            let nm = real.ancestors().find(|a| a.file_name().map(|n| n == "node_modules").unwrap_or(false))?.to_path_buf();
            Some(nm.join("typescript").join("package.json"))
        }),
        bin.parent().map(|pre| pre.join("lib").join("node_modules").join("typescript").join("package.json")),
        Some(bin.join("node_modules").join("typescript").join("package.json")),
    ];
    let pkg = cands.into_iter().flatten().find(|p| p.is_file())?;
    let v: Value = serde_json::from_str(&std::fs::read_to_string(pkg).ok()?).ok()?;
    let major: u32 = v.get("version")?.as_str()?.split('.').next()?.parse().ok()?;
    (major >= 7).then_some(tsc)
}

/// Zoekt een programma in PATH (met PATHEXT op Windows, zodat `.cmd`-shims van npm werken).
pub fn find_program(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        Vec::new()
    };
    let try_file = |base: &Path| -> Option<PathBuf> {
        if base.extension().is_some() && base.is_file() {
            return Some(base.to_path_buf());
        }
        for e in &exts {
            let c = PathBuf::from(format!("{}{}", base.display(), e));
            if c.is_file() {
                return Some(c);
            }
        }
        if !cfg!(windows) && base.is_file() {
            return Some(base.to_path_buf());
        }
        None
    };
    if p.is_absolute() || name.contains('/') || name.contains('\\') {
        return try_file(p);
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // npm zet globale programma's in %APPDATA%\npm; die map staat niet altijd in de
    // PATH van een al draaiend proces (bijv. direct na het installeren van Node).
    if let Some(ad) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(ad).join("npm"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(PathBuf::from(&home).join(".cargo").join("bin"));
        // `dotnet tool install --global` (o.a. csharp-ls)
        dirs.push(PathBuf::from(&home).join(".dotnet").join("tools"));
    }
    // Plekken die vaak niet in de PATH van een GUI-programma staan
    if cfg!(windows) {
        for v in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(v) {
                dirs.push(PathBuf::from(pf).join("LLVM").join("bin")); // clangd
            }
        }
    } else {
        for d in ["/opt/homebrew/bin", "/opt/homebrew/opt/llvm/bin", "/usr/local/bin", "/usr/local/opt/llvm/bin"] {
            dirs.push(PathBuf::from(d));
        }
    }
    for dir in dirs {
        if let Some(f) = try_file(&dir.join(name)) {
            return Some(f);
        }
    }
    None
}

// ───────────────────────────── Posities & URI's ─────────────────────────────

/// Teken-index → (regel, UTF-16-kolom).
pub fn to_lsp_pos(text: &str, ci: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for (i, c) in text.chars().enumerate() {
        if i >= ci {
            break;
        }
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += c.len_utf16();
        }
    }
    (line, col)
}

/// (regel, UTF-16-kolom) → teken-index (begrensd tot het einde van de regel/tekst).
pub fn from_lsp_pos(text: &str, line: usize, col16: usize) -> usize {
    let mut ci = 0;
    let mut l = 0;
    let mut chars = text.chars().peekable();
    while l < line {
        match chars.next() {
            Some('\n') => {
                l += 1;
                ci += 1;
            }
            Some(_) => ci += 1,
            None => return ci,
        }
    }
    let mut c16 = 0;
    while c16 < col16 {
        match chars.peek() {
            Some('\n') | None => break,
            Some(c) => {
                c16 += c.len_utf16();
                ci += 1;
                chars.next();
            }
        }
    }
    ci
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Pad → `file:///C:/map/bestand.php`. De stationsletter wordt klein geschreven,
/// zodat URI's van verschillende servers op elkaar passen.
pub fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    let mut s = if s.starts_with('/') { s } else { format!("/{s}") };
    if s.len() >= 3 && s.as_bytes()[2] == b':' {
        let d = s[1..2].to_ascii_lowercase();
        s.replace_range(1..2, &d);
        // de dubbele punt van de stationsletter niet coderen
        return format!("file://{}:{}", pct_encode(&s[..2]), pct_encode(&s[3..]));
    }
    format!("file://{}", pct_encode(&s))
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let dec = pct_decode(rest);
    let b = dec.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[2] == b':' {
        let mut s = dec[1..].to_string();
        let d = s[..1].to_ascii_uppercase();
        s.replace_range(..1, &d);
        return Some(PathBuf::from(s.replace('/', "\\")));
    }
    Some(PathBuf::from(dec))
}

/// Normaliseert een URI van een server tot dezelfde vorm als `path_to_uri`.
pub fn norm_uri(uri: &str) -> String {
    uri_to_path(uri).map(|p| path_to_uri(&p)).unwrap_or_else(|| uri.to_string())
}

// ───────────────────────────── Typen ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Diag {
    pub line: usize,
    /// UTF-16-kolom
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    /// 1 fout, 2 waarschuwing, 3 info, 4 hint
    pub severity: u8,
    pub message: String,
    pub source: String,
    /// oorspronkelijke diagnostiek van de server (meegestuurd bij code actions)
    pub raw: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct CItem {
    pub label: String,
    pub detail: String,
    /// LSP CompletionItemKind
    pub kind: u8,
    pub sort: String,
    pub filter: String,
    pub insert: String,
    pub snippet: bool,
    /// bereik dat vervangen wordt: (start, eind) als (regel, utf16-kolom)
    pub range: Option<((usize, usize), (usize, usize))>,
    pub extra: Vec<TextEdit>,
}

#[derive(Clone, Debug)]
pub struct TextEdit {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
}

/// Soort navigatie waarvoor locaties gevraagd zijn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nav {
    References,
    Implementation,
}

/// Parameterinfo: de actieve signatuur.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    pub label: String,
    /// actieve parameter als tekenbereik in `label`
    pub active: Option<(usize, usize)>,
    pub doc: String,
    /// (index, aantal) als er meerdere overloads zijn
    pub index: usize,
    pub count: usize,
}

/// Quick fix / refactoring van de server.
#[derive(Clone, Debug)]
pub struct CodeAction {
    pub title: String,
    pub kind: String,
    pub preferred: bool,
    /// reden waarom de actie nu niet kan
    pub disabled: Option<String>,
    key: &'static str,
    raw: Value,
}

impl CodeAction {
    /// Een actie van SuosStorm zelf (bijv. spelling) in dezelfde lijst als die van de server.
    pub fn local(title: String, kind: String) -> CodeAction {
        CodeAction { title, kind, preferred: false, disabled: None, key: "", raw: Value::Null }
    }
}

/// Symbool uit het hele project (workspace/symbol).
#[derive(Clone, Debug)]
pub struct WsSymbol {
    pub name: String,
    pub kind: u8,
    pub container: String,
    pub path: PathBuf,
    /// (regel, utf16-kolom)
    pub pos: (usize, usize),
}

/// Wat de editor van de LSP terugkrijgt.
pub enum Reply {
    Locations { uid: u64, nav: Nav, locs: Vec<Location> },
    Signature { uid: u64, seq: u64, sig: Option<Signature> },
    CodeActions { uid: u64, seq: u64, actions: Vec<CodeAction> },
    /// documentHighlight: bereiken (regel, utf16-kolom) in document `uid` op versie `rev`
    Highlights { uid: u64, rev: u64, ranges: Vec<((usize, usize), (usize, usize))> },
    Symbols { seq: u64, items: Vec<WsSymbol> },
    /// Bewerking van een code action of een `workspace/applyEdit` van de server
    ApplyEdit { label: String, files: Vec<(PathBuf, Vec<TextEdit>)>, skipped: usize },
    Completion { uid: u64, seq: u64, items: Vec<CItem> },
    Hover { uid: u64, seq: u64, text: String },
    Definition { uid: u64, locs: Vec<Location> },
    /// Hernoemen: per bestand de bewerkingen
    Rename { files: Vec<(PathBuf, Vec<TextEdit>)>, skipped: usize },
    /// Opmaken: bewerkingen voor document `uid` zoals het was op `rev`
    Format { uid: u64, rev: u64, save: bool, edits: Vec<TextEdit> },
    Notice { text: String, error: bool },
    Diagnostics,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    Starting,
    Running,
    Failed(String),
}

enum Pending {
    Init,
    Completion { uid: u64, seq: u64 },
    Hover { uid: u64, seq: u64 },
    Definition { uid: u64 },
    /// `csharp/metadata` of `java/classFileContents` voor een definitie in een
    /// gecompileerde bibliotheek (zie `metadata_file`)
    Metadata { uid: u64, uri: String, line: usize, col: usize },
    Rename,
    Format { uid: u64, rev: u64, save: bool },
    Locations { uid: u64, nav: Nav },
    Signature { uid: u64, seq: u64 },
    CodeActions { uid: u64, seq: u64 },
    Resolve { title: String },
    Highlight { uid: u64, rev: u64 },
    Symbols { seq: u64 },
    Execute,
}

enum Incoming {
    Msg(Value),
    Exited(String),
}

struct Server {
    stdin: Arc<Mutex<ChildStdin>>,
    child: Arc<Mutex<Option<Child>>>,
    next_id: i64,
    ready: bool,
    queue: Vec<Value>,
    docs: HashMap<String, i64>,
    triggers: Vec<String>,
    can_format: bool,
    can_range_format: bool,
    can_rename: bool,
    caps: Caps,
}

/// Overige mogelijkheden van een server.
#[derive(Default, Clone)]
pub struct Caps {
    pub references: bool,
    pub implementation: bool,
    pub signature: bool,
    pub sig_triggers: Vec<String>,
    pub code_action: bool,
    pub code_action_resolve: bool,
    pub highlight: bool,
    pub ws_symbol: bool,
}

impl Server {
    fn write(&self, v: &Value) {
        let body = v.to_string();
        if let Ok(mut w) = self.stdin.lock() {
            let _ = write!(w, "Content-Length: {}\r\n\r\n{}", body.len(), body);
            let _ = w.flush();
        }
    }
    fn send(&mut self, v: Value) {
        if self.ready {
            self.write(&v);
        } else {
            self.queue.push(v);
        }
    }
    fn kill(&self) {
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
    }
}

// ───────────────────────────── Beheer ─────────────────────────────

pub struct Lsp {
    pub enabled: bool,
    pub overrides: HashMap<String, String>,
    /// licentiesleutel voor Intelephense Premium (leeg = gratis versie)
    pub intelephense_key: String,
    root: Option<PathBuf>,
    servers: HashMap<&'static str, Server>,
    pub failed: HashMap<&'static str, String>,
    tx: Sender<(&'static str, Incoming)>,
    rx: Receiver<(&'static str, Incoming)>,
    pending: HashMap<(&'static str, i64), Pending>,
    /// genormaliseerde URI → (pad, diagnostiek)
    pub diags: HashMap<String, (PathBuf, Vec<Diag>)>,
    pub log: Vec<String>,
    /// antwoorden die binnenkwamen tijdens `format_sync` en bij de volgende `poll` worden geleverd
    stash: Vec<Reply>,
    repaint: Repaint,
}

impl Lsp {
    pub fn new(repaint: Repaint) -> Self {
        let (tx, rx) = channel();
        Lsp {
            enabled: true,
            overrides: HashMap::new(),
            intelephense_key: String::new(),
            root: None,
            servers: HashMap::new(),
            failed: HashMap::new(),
            tx,
            rx,
            pending: HashMap::new(),
            diags: HashMap::new(),
            log: Vec::new(),
            stash: Vec::new(),
            repaint,
        }
    }

    pub fn command_for(&self, key: &str) -> String {
        self.overrides
            .get(key)
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .or_else(|| spec(key).map(|s| s.cmd.to_string()))
            .unwrap_or_default()
    }

    pub fn state(&self, key: &str) -> State {
        if let Some(e) = self.failed.get(key) {
            return State::Failed(e.clone());
        }
        match self.servers.get(key) {
            Some(s) if s.ready => State::Running,
            Some(_) => State::Starting,
            None => State::Off,
        }
    }

    pub fn triggers(&self, key: &str) -> &[String] {
        self.servers.get(key).map(|s| s.triggers.as_slice()).unwrap_or(&[])
    }

    fn logln(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
        if self.log.len() > 300 {
            self.log.drain(0..100);
        }
    }

    /// Nieuwe projectmap: alle servers stoppen (ze worden per root gestart).
    pub fn set_root(&mut self, root: Option<PathBuf>) {
        if self.root != root {
            self.shutdown_all();
            self.root = root;
        }
    }

    /// Alles stoppen en mislukte servers opnieuw laten proberen.
    pub fn restart(&mut self) {
        self.shutdown_all();
        self.failed.clear();
    }

    pub fn shutdown_all(&mut self) {
        for (_, s) in self.servers.drain() {
            s.write(&json!({"jsonrpc":"2.0","id":999_999,"method":"shutdown","params":null}));
            s.write(&json!({"jsonrpc":"2.0","method":"exit","params":null}));
            let child = s.child.clone();
            thread::spawn(move || {
                thread::sleep(std::time::Duration::from_millis(800));
                if let Ok(mut g) = child.lock() {
                    if let Some(c) = g.as_mut() {
                        let _ = c.kill();
                    }
                }
            });
        }
        self.pending.clear();
        self.diags.clear();
    }

    /// Start de server voor `key` als die nog niet draait. `false` als dat niet lukt.
    fn ensure(&mut self, key: &'static str) -> bool {
        if !self.enabled || self.failed.contains_key(key) {
            return false;
        }
        if self.servers.contains_key(key) {
            return true;
        }
        let cmd = self.command_for(key);
        let mut parts = split_cmd(&cmd);
        // TypeScript 7 (native) heeft geen tsserver.js meer, maar is zelf een taalserver
        if key == "ts" && !self.overrides.get(key).map(|o| !o.trim().is_empty()).unwrap_or(false) {
            let tsls = find_program("typescript-language-server");
            let local = self.root.as_ref().map(|r| r.join("node_modules").join("typescript").join("lib").join("tsserver.js").is_file()).unwrap_or(false);
            let has_tsserver = local || tsls.as_deref().and_then(find_tsserver).is_some();
            if !has_tsserver {
                if let Some(tsc) = find_native_tsc() {
                    self.logln(format!("[{key}] TypeScript 7+ gevonden: {} --lsp --stdio", tsc.display()));
                    parts = vec![tsc.display().to_string(), "--lsp".into(), "--stdio".into()];
                }
            }
        }
        let Some(prog) = parts.first() else {
            self.failed.insert(key, "geen opdracht ingesteld".into());
            return false;
        };
        let Some(exe) = find_program(prog) else {
            self.failed.insert(key, format!("'{prog}' niet gevonden in PATH"));
            return false;
        };
        let mut c = Command::new(&exe);
        // npm-servers zijn .cmd-wrappers die `node` aanroepen; cmd.exe zou die eerst
        // in de projectmap zoeken (de werkmap)
        c.env("NoDefaultCurrentDirectoryInExePath", "1");
        c.args(&parts[1..]);
        // jdtls: eigen werkmap per project (index, instellingen), tenzij zelf opgegeven
        if key == "java" && !parts.iter().any(|a| a == "-data") {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            self.root.hash(&mut h);
            let data = std::env::temp_dir().join("suosstorm-lsp").join(format!("jdtls-{:016x}", h.finish()));
            c.arg("-data").arg(data);
        }
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(r) = &self.root {
            c.current_dir(r);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(e) => {
                self.failed.insert(key, format!("starten mislukt: {e}"));
                return false;
            }
        };
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let errbuf = Arc::new(Mutex::new(Vec::<String>::new()));
        {
            let eb = errbuf.clone();
            thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut g) = eb.lock() {
                        g.push(line);
                        if g.len() > 50 {
                            g.remove(0);
                        }
                    }
                }
            });
        }
        {
            let tx = self.tx.clone();
            let rp = self.repaint.clone();
            let eb = errbuf.clone();
            thread::spawn(move || {
                let mut rd = BufReader::new(stdout);
                loop {
                    match read_message(&mut rd) {
                        Some(v) => {
                            if tx.send((key, Incoming::Msg(v))).is_err() {
                                break;
                            }
                            rp();
                        }
                        None => {
                            let tail = eb.lock().map(|g| g.join("\n")).unwrap_or_default();
                            let _ = tx.send((key, Incoming::Exited(tail)));
                            rp();
                            break;
                        }
                    }
                }
            });
        }
        let srv = Server {
            stdin: Arc::new(Mutex::new(stdin)),
            child: Arc::new(Mutex::new(Some(child))),
            next_id: 1,
            ready: false,
            queue: Vec::new(),
            docs: HashMap::new(),
            triggers: Vec::new(),
            can_format: false,
            can_range_format: false,
            can_rename: false,
            caps: Caps::default(),
        };
        let root_uri = self.root.as_deref().map(path_to_uri);
        let folders = match (&self.root, &root_uri) {
            (Some(r), Some(u)) => json!([{
                "uri": u,
                "name": r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }]),
            _ => Value::Null,
        };
        let mut init_opts = json!({
            "provideFormatter": true,
            "storagePath": std::env::temp_dir().join("suosstorm-lsp").display().to_string(),
        });
        // typescript-language-server: tsserver naast de server zelf zoeken (lokale of globale npm-installatie)
        if key == "ts" {
            if let Some(ts) = find_tsserver(&exe) {
                init_opts["tsserver"] = json!({"path": ts.display().to_string()});
            }
        }
        // jdtls: definities in .class-bestanden (JDK, Maven-jars) als `jdt://`-URI's
        if key == "java" {
            init_opts["extendedClientCapabilities"] = json!({"classFileContentsSupport": true});
        }
        // Intelephense Premium (o.a. hernoemen)
        if key == "php" && !self.intelephense_key.trim().is_empty() {
            init_opts["licenceKey"] = json!(self.intelephense_key.trim());
        }
        let init = json!({
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "clientInfo": {"name": "SuosStorm", "version": env!("CARGO_PKG_VERSION")},
                "rootUri": root_uri,
                "rootPath": self.root.as_ref().map(|r| r.display().to_string()),
                "workspaceFolders": folders,
                "initializationOptions": init_opts,
                "capabilities": {
                    "general": {"positionEncodings": ["utf-16"]},
                    "workspace": {"configuration": true, "workspaceFolders": true, "workspaceEdit": {"documentChanges": true},
                                  "applyEdit": true, "executeCommand": {"dynamicRegistration": false},
                                  "symbol": {"dynamicRegistration": false}},
                    "textDocument": {
                        "synchronization": {"didSave": true, "dynamicRegistration": false},
                        "completion": {
                            "completionItem": {
                                "snippetSupport": true,
                                "documentationFormat": ["markdown", "plaintext"],
                                "insertReplaceSupport": false,
                                "labelDetailsSupport": true
                            },
                            "contextSupport": true
                        },
                        "hover": {"contentFormat": ["markdown", "plaintext"]},
                        "definition": {"linkSupport": true},
                        "references": {"dynamicRegistration": false},
                        "implementation": {"linkSupport": true},
                        "documentHighlight": {"dynamicRegistration": false},
                        "signatureHelp": {
                            "signatureInformation": {
                                "documentationFormat": ["markdown", "plaintext"],
                                "parameterInformation": {"labelOffsetSupport": true},
                                "activeParameterSupport": true
                            },
                            "contextSupport": true
                        },
                        "codeAction": {
                            "codeActionLiteralSupport": {"codeActionKind": {"valueSet": [
                                "", "quickfix", "refactor", "refactor.extract", "refactor.inline",
                                "refactor.rewrite", "source", "source.organizeImports", "source.fixAll"
                            ]}},
                            "isPreferredSupport": true,
                            "disabledSupport": true,
                            "dataSupport": true,
                            "resolveSupport": {"properties": ["edit"]}
                        },
                        "rename": {"prepareSupport": false},
                        "formatting": {"dynamicRegistration": false},
                        "rangeFormatting": {"dynamicRegistration": false},
                        "publishDiagnostics": {"relatedInformation": false}
                    },
                    "window": {"workDoneProgress": false},
                    // csharp-ls: definities in .NET-assemblies als `csharp:/metadata/...` (gedecompileerde bron)
                    "experimental": {"csharp": {"metadataUris": true}}
                }
            }
        });
        srv.write(&init);
        self.pending.insert((key, 0), Pending::Init);
        self.servers.insert(key, srv);
        self.logln(format!("[{key}] gestart: {}", exe.display()));
        true
    }

    fn request(&mut self, key: &'static str, method: &str, params: Value, p: Pending) {
        let Some(s) = self.servers.get_mut(key) else { return };
        let id = s.next_id;
        s.next_id += 1;
        s.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        self.pending.insert((key, id), p);
    }

    fn notify(&mut self, key: &str, method: &str, params: Value) {
        if let Some(s) = self.servers.get_mut(key) {
            s.send(json!({"jsonrpc":"2.0","method":method,"params":params}));
        }
    }

    // ─────────── Documenten ───────────

    pub fn did_open(&mut self, path: &Path, text: &str) {
        let Some((key, lang_id)) = server_for(path) else { return };
        if !self.ensure(key) {
            return;
        }
        let uri = path_to_uri(path);
        let s = self.servers.get_mut(key).unwrap();
        if s.docs.contains_key(&uri) {
            return;
        }
        s.docs.insert(uri.clone(), 1);
        s.send(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument": {"uri": uri, "languageId": lang_id, "version": 1, "text": text}
        }}));
    }

    pub fn did_change(&mut self, path: &Path, text: &str) {
        let Some((key, _)) = server_for(path) else { return };
        let uri = path_to_uri(path);
        let Some(s) = self.servers.get_mut(key) else { return };
        let Some(v) = s.docs.get_mut(&uri) else {
            return self.did_open(path, text);
        };
        *v += 1;
        let ver = *v;
        s.send(json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument": {"uri": uri, "version": ver},
            "contentChanges": [{"text": text}]
        }}));
    }

    pub fn did_save(&mut self, path: &Path) {
        let Some((key, _)) = server_for(path) else { return };
        let uri = path_to_uri(path);
        if self.servers.get(key).map(|s| s.docs.contains_key(&uri)).unwrap_or(false) {
            self.notify(key, "textDocument/didSave", json!({"textDocument": {"uri": uri}}));
        }
    }

    pub fn did_close(&mut self, path: &Path) {
        let Some((key, _)) = server_for(path) else { return };
        let uri = path_to_uri(path);
        let Some(s) = self.servers.get_mut(key) else { return };
        if s.docs.remove(&uri).is_some() {
            s.send(json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{
                "textDocument": {"uri": uri}
            }}));
        }
        self.diags.remove(&uri);
    }

    /// Diagnostiek voor een geopend bestand.
    pub fn diags_for(&self, path: &Path) -> &[Diag] {
        self.diags.get(&path_to_uri(path)).map(|x| x.1.as_slice()).unwrap_or(&[])
    }

    /// Is er een draaiende server die dit bestand geopend heeft?
    pub fn has_doc(&self, path: &Path) -> bool {
        server_for(path)
            .and_then(|(k, _)| self.servers.get(k))
            .map(|s| s.docs.contains_key(&path_to_uri(path)))
            .unwrap_or(false)
    }

    fn doc_pos(&self, path: &Path, (l, c): (usize, usize)) -> Option<(&'static str, Value)> {
        let (key, _) = server_for(path)?;
        let s = self.servers.get(key)?;
        let uri = path_to_uri(path);
        if !s.docs.contains_key(&uri) {
            return None;
        }
        Some((key, json!({"textDocument": {"uri": uri}, "position": {"line": l, "character": c}})))
    }

    // ─────────── Verzoeken (posities als (regel, utf16-kolom)) ───────────

    pub fn completion(&mut self, path: &Path, pos: (usize, usize), uid: u64, seq: u64, trigger: Option<char>) -> bool {
        let Some((key, mut params)) = self.doc_pos(path, pos) else { return false };
        params["context"] = match trigger {
            Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string()}),
            None => json!({"triggerKind": 1}),
        };
        self.request(key, "textDocument/completion", params, Pending::Completion { uid, seq });
        true
    }

    pub fn hover(&mut self, path: &Path, pos: (usize, usize), uid: u64, seq: u64) -> bool {
        let Some((key, params)) = self.doc_pos(path, pos) else { return false };
        self.request(key, "textDocument/hover", params, Pending::Hover { uid, seq });
        true
    }

    pub fn definition(&mut self, path: &Path, pos: (usize, usize), uid: u64) -> bool {
        let Some((key, params)) = self.doc_pos(path, pos) else { return false };
        self.request(key, "textDocument/definition", params, Pending::Definition { uid });
        true
    }

    /// (opmaken, selectie opmaken, hernoemen) volgens de server van dit bestand.
    pub fn caps(&self, path: &Path) -> (bool, bool, bool) {
        if !self.has_doc(path) {
            return (false, false, false);
        }
        server_for(path)
            .and_then(|(k, _)| self.servers.get(k))
            .map(|s| (s.can_format, s.can_range_format, s.can_rename))
            .unwrap_or((false, false, false))
    }

    /// Mogelijkheden van de server voor dit (geopende) bestand.
    pub fn caps_for(&self, path: &Path) -> Caps {
        if !self.has_doc(path) {
            return Caps::default();
        }
        server_for(path).and_then(|(k, _)| self.servers.get(k)).map(|s| s.caps.clone()).unwrap_or_default()
    }

    pub fn references(&mut self, path: &Path, pos: (usize, usize), uid: u64) -> bool {
        if !self.caps_for(path).references {
            return false;
        }
        let Some((key, mut params)) = self.doc_pos(path, pos) else { return false };
        params["context"] = json!({"includeDeclaration": true});
        self.request(key, "textDocument/references", params, Pending::Locations { uid, nav: Nav::References });
        true
    }

    pub fn implementation(&mut self, path: &Path, pos: (usize, usize), uid: u64) -> bool {
        if !self.caps_for(path).implementation {
            return false;
        }
        let Some((key, params)) = self.doc_pos(path, pos) else { return false };
        self.request(key, "textDocument/implementation", params, Pending::Locations { uid, nav: Nav::Implementation });
        true
    }

    /// Parameterinfo. `trigger`: getypt triggerteken; `retrigger`: de popup staat al open.
    pub fn signature_help(&mut self, path: &Path, pos: (usize, usize), uid: u64, seq: u64, trigger: Option<char>, retrigger: bool) -> bool {
        if !self.caps_for(path).signature {
            return false;
        }
        let Some((key, mut params)) = self.doc_pos(path, pos) else { return false };
        params["context"] = match trigger {
            Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string(), "isRetrigger": retrigger}),
            None if retrigger => json!({"triggerKind": 3, "isRetrigger": true}),
            None => json!({"triggerKind": 1, "isRetrigger": false}),
        };
        self.request(key, "textDocument/signatureHelp", params, Pending::Signature { uid, seq });
        true
    }

    /// Quick fixes en refactorings voor een bereik, met de diagnostiek die daar ligt.
    /// Code actions voor een bereik. `only` = alleen deze soort (bijv. `"refactor"`).
    pub fn code_actions(&mut self, path: &Path, range: ((usize, usize), (usize, usize)), diags: &[Diag], only: Option<&str>, uid: u64, seq: u64) -> bool {
        if !self.caps_for(path).code_action {
            return false;
        }
        let Some((key, _)) = server_for(path) else { return false };
        let raw: Vec<Value> = diags.iter().filter_map(|d| d.raw.clone()).collect();
        let mut params = json!({
            "textDocument": {"uri": path_to_uri(path)},
            "range": {"start": {"line": range.0 .0, "character": range.0 .1}, "end": {"line": range.1 .0, "character": range.1 .1}},
            "context": {"diagnostics": raw, "triggerKind": 1}
        });
        if let Some(k) = only {
            params["context"]["only"] = json!([k]);
        }
        self.request(key, "textDocument/codeAction", params, Pending::CodeActions { uid, seq });
        true
    }

    /// Voert een gekozen code action uit: eerst de bewerking (geleverd bij de volgende `poll`),
    /// dan het commando. Zonder beide wordt de actie eerst bij de server opgevraagd (resolve).
    pub fn run_code_action(&mut self, a: &CodeAction) {
        let key = a.key;
        // een kaal Command
        if a.raw.get("command").map(|c| c.is_string()).unwrap_or(false) {
            let raw = a.raw.clone();
            self.execute(key, &raw);
            return;
        }
        let edit = a.raw.get("edit");
        let cmd = a.raw.get("command").filter(|c| c.is_object()).cloned();
        if edit.is_none() && cmd.is_none() {
            let can_resolve = self.servers.get(key).map(|s| s.caps.code_action_resolve).unwrap_or(false);
            if can_resolve {
                self.request(key, "codeAction/resolve", a.raw.clone(), Pending::Resolve { title: a.title.clone() });
            } else {
                self.stash.push(Reply::Notice { text: format!("‘{}’ bevat geen bewerking", a.title), error: true });
            }
            return;
        }
        if let Some(e) = edit {
            let (files, skipped) = parse_workspace_edit(e);
            self.stash.push(Reply::ApplyEdit { label: a.title.clone(), files, skipped });
        }
        if let Some(c) = cmd {
            self.execute(key, &c);
        }
    }

    fn execute(&mut self, key: &'static str, cmd: &Value) {
        let Some(name) = cmd.get("command").and_then(|c| c.as_str()) else { return };
        let args = cmd.get("arguments").cloned().unwrap_or(json!([]));
        self.request(key, "workspace/executeCommand", json!({"command": name, "arguments": args}), Pending::Execute);
    }

    /// Andere voorkomens van het symbool onder de cursor.
    pub fn document_highlight(&mut self, path: &Path, pos: (usize, usize), uid: u64, rev: u64) -> bool {
        if !self.caps_for(path).highlight {
            return false;
        }
        let Some((key, params)) = self.doc_pos(path, pos) else { return false };
        self.request(key, "textDocument/documentHighlight", params, Pending::Highlight { uid, rev });
        true
    }

    /// Zoekt symbolen in het hele project bij alle draaiende servers die dat kunnen.
    /// Geeft het aantal gevraagde servers terug.
    pub fn workspace_symbols(&mut self, query: &str, seq: u64) -> usize {
        let keys: Vec<&'static str> = self
            .servers
            .iter()
            .filter(|(_, s)| s.caps.ws_symbol || !s.ready)
            .map(|(k, _)| *k)
            .collect();
        for k in &keys {
            self.request(k, "workspace/symbol", json!({"query": query}), Pending::Symbols { seq });
        }
        keys.len()
    }

    pub fn rename(&mut self, path: &Path, pos: (usize, usize), new_name: &str) -> bool {
        let Some((key, mut params)) = self.doc_pos(path, pos) else { return false };
        params["newName"] = json!(new_name);
        self.request(key, "textDocument/rename", params, Pending::Rename);
        true
    }

    /// Hele document (`range` = None) of een selectie opmaken.
    #[allow(clippy::too_many_arguments)]
    pub fn format(
        &mut self,
        path: &Path,
        range: Option<((usize, usize), (usize, usize))>,
        tab_size: usize,
        spaces: bool,
        uid: u64,
        rev: u64,
        save: bool,
    ) -> bool {
        let Some((key, _)) = server_for(path) else { return false };
        if !self.has_doc(path) {
            return false;
        }
        let uri = path_to_uri(path);
        let opts = json!({"tabSize": tab_size, "insertSpaces": spaces, "trimTrailingWhitespace": true, "insertFinalNewline": true});
        let (method, params) = match range {
            Some((a, b)) => (
                "textDocument/rangeFormatting",
                json!({"textDocument": {"uri": uri}, "options": opts,
                       "range": {"start": {"line": a.0, "character": a.1}, "end": {"line": b.0, "character": b.1}}}),
            ),
            None => ("textDocument/formatting", json!({"textDocument": {"uri": uri}, "options": opts})),
        };
        self.request(key, method, params, Pending::Format { uid, rev, save });
        true
    }

    /// Document opmaken en op het antwoord wachten (maximaal `timeout`), voor
    /// "opmaken bij opslaan". Andere berichten worden bewaard voor de volgende `poll`.
    pub fn format_sync(&mut self, path: &Path, tab_size: usize, spaces: bool, uid: u64, rev: u64, timeout: std::time::Duration) -> Option<Vec<TextEdit>> {
        if !self.format(path, None, tab_size, spaces, uid, rev, true) {
            return None;
        }
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.checked_duration_since(std::time::Instant::now())?;
            match self.rx.recv_timeout(left) {
                Ok((key, Incoming::Msg(v))) => {
                    let mut out = Vec::new();
                    self.handle(key, v, &mut out);
                    for r in out {
                        match r {
                            Reply::Format { uid: u, save: true, edits, .. } if u == uid => return Some(edits),
                            Reply::Notice { ref text, .. } if text.starts_with("Opmaken mislukt") => {
                                self.stash.push(r);
                                return None;
                            }
                            other => self.stash.push(other),
                        }
                    }
                }
                Ok((key, m @ Incoming::Exited(_))) => {
                    // later normaal verwerken
                    let _ = self.tx.send((key, m));
                    return None;
                }
                Err(_) => return None,
            }
        }
    }

    // ─────────── Berichten verwerken ───────────

    pub fn poll(&mut self) -> Vec<Reply> {
        let mut out = std::mem::take(&mut self.stash);
        while let Ok((key, m)) = self.rx.try_recv() {
            match m {
                Incoming::Exited(tail) => {
                    if self.servers.remove(key).is_some() {
                        let last = tail.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
                        let why = if last.is_empty() { "server is gestopt".to_string() } else { last };
                        self.logln(format!("[{key}] gestopt: {tail}"));
                        self.failed.insert(key, why.clone());
                        self.diags.retain(|u, _| {
                            uri_to_path(u).and_then(|p| server_for(&p)).map(|x| x.0 != key).unwrap_or(true)
                        });
                        let name = spec(key).map(|s| s.name).unwrap_or(key);
                        out.push(Reply::Notice { text: format!("Taalserver {name} gestopt: {why}"), error: true });
                    }
                }
                Incoming::Msg(v) => self.handle(key, v, &mut out),
            }
        }
        out
    }

    fn handle(&mut self, key: &'static str, v: Value, out: &mut Vec<Reply>) {
        let method = v.get("method").and_then(|m| m.as_str()).map(|s| s.to_string());
        let id = v.get("id").cloned();
        match (method, id) {
            // Antwoord op een verzoek van ons
            (None, Some(id)) => {
                let Some(id) = id.as_i64() else { return };
                let Some(p) = self.pending.remove(&(key, id)) else { return };
                if let Some(err) = v.get("error") {
                    let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("?");
                    self.logln(format!("[{key}] fout: {msg}"));
                    match &p {
                        Pending::Rename => out.push(Reply::Notice { text: format!("Hernoemen niet mogelijk: {msg}"), error: true }),
                        Pending::Format { .. } => out.push(Reply::Notice { text: format!("Opmaken mislukt: {msg}"), error: true }),
                        Pending::Resolve { title } => out.push(Reply::Notice { text: format!("‘{title}’ mislukt: {msg}"), error: true }),
                        Pending::Execute => out.push(Reply::Notice { text: format!("Actie mislukt: {msg}"), error: true }),
                        Pending::Locations { uid, nav } => out.push(Reply::Locations { uid: *uid, nav: *nav, locs: Vec::new() }),
                        Pending::CodeActions { uid, seq } => out.push(Reply::CodeActions { uid: *uid, seq: *seq, actions: Vec::new() }),
                        Pending::Metadata { .. } => out.push(Reply::Notice { text: format!("Bron van de assembly niet beschikbaar: {msg}"), error: false }),
                        _ => {}
                    }
                    if matches!(p, Pending::Init) {
                        self.failed.insert(key, format!("initialisatie mislukt: {msg}"));
                        if let Some(s) = self.servers.remove(key) {
                            s.kill();
                        }
                    }
                    return;
                }
                let res = v.get("result").cloned().unwrap_or(Value::Null);
                match p {
                    Pending::Init => {
                        let Some(s) = self.servers.get_mut(key) else { return };
                        s.triggers = res
                            .pointer("/capabilities/completionProvider/triggerCharacters")
                            .and_then(|t| t.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                            .unwrap_or_default();
                        let cap = |name: &str| res.pointer(&format!("/capabilities/{name}")).map(|v| !v.is_null() && v != &Value::Bool(false)).unwrap_or(false);
                        s.can_format = cap("documentFormattingProvider");
                        s.can_range_format = cap("documentRangeFormattingProvider");
                        s.can_rename = cap("renameProvider");
                        s.caps = Caps {
                            references: cap("referencesProvider"),
                            implementation: cap("implementationProvider"),
                            signature: cap("signatureHelpProvider"),
                            sig_triggers: ["triggerCharacters", "retriggerCharacters"]
                                .iter()
                                .flat_map(|k| {
                                    res.pointer(&format!("/capabilities/signatureHelpProvider/{k}"))
                                        .and_then(|t| t.as_array())
                                        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>())
                                        .unwrap_or_default()
                                })
                                .collect(),
                            code_action: cap("codeActionProvider"),
                            code_action_resolve: res
                                .pointer("/capabilities/codeActionProvider/resolveProvider")
                                .and_then(|b| b.as_bool())
                                .unwrap_or(false),
                            highlight: cap("documentHighlightProvider"),
                            ws_symbol: cap("workspaceSymbolProvider"),
                        };
                        s.ready = true;
                        s.write(&json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
                        for m in std::mem::take(&mut s.queue) {
                            s.write(&m);
                        }
                        self.logln(format!("[{key}] klaar"));
                    }
                    Pending::Completion { uid, seq } => {
                        let (items, _incomplete) = parse_completion(&res);
                        out.push(Reply::Completion { uid, seq, items });
                    }
                    Pending::Hover { uid, seq } => {
                        let text = parse_hover(&res);
                        out.push(Reply::Hover { uid, seq, text });
                    }
                    Pending::Definition { uid } => {
                        let locs = parse_locations(&res);
                        // definitie in een assembly / .class → eerst de (gedecompileerde) bron ophalen
                        match first_metadata_location(&res) {
                            Some((uri, line, col)) if locs.is_empty() => {
                                let (method, params) = if uri.starts_with("jdt:") {
                                    ("java/classFileContents", json!({"uri": uri}))
                                } else {
                                    ("csharp/metadata", json!({"textDocument": {"uri": uri}}))
                                };
                                self.request(key, method, params, Pending::Metadata { uid, uri, line, col });
                            }
                            _ => out.push(Reply::Definition { uid, locs }),
                        }
                    }
                    Pending::Metadata { uid, uri, line, col } => {
                        let locs = match metadata_file(&uri, &res) {
                            Some(path) => vec![Location { path, line, col }],
                            None => {
                                out.push(Reply::Notice { text: "Bron van de assembly kon niet worden opgehaald".into(), error: false });
                                Vec::new()
                            }
                        };
                        out.push(Reply::Definition { uid, locs });
                    }
                    Pending::Rename => {
                        let (files, skipped) = parse_workspace_edit(&res);
                        out.push(Reply::Rename { files, skipped });
                    }
                    Pending::Format { uid, rev, save } => {
                        out.push(Reply::Format { uid, rev, save, edits: parse_edits(&res) });
                    }
                    Pending::Locations { uid, nav } => {
                        out.push(Reply::Locations { uid, nav, locs: parse_locations(&res) });
                    }
                    Pending::Signature { uid, seq } => {
                        out.push(Reply::Signature { uid, seq, sig: parse_signature(&res) });
                    }
                    Pending::CodeActions { uid, seq } => {
                        out.push(Reply::CodeActions { uid, seq, actions: parse_code_actions(&res, key) });
                    }
                    Pending::Resolve { title } => {
                        if let Some(e) = res.get("edit") {
                            let (files, skipped) = parse_workspace_edit(e);
                            out.push(Reply::ApplyEdit { label: title.clone(), files, skipped });
                        }
                        if let Some(c) = res.get("command").filter(|c| c.is_object()) {
                            self.execute(key, c);
                        }
                    }
                    Pending::Highlight { uid, rev } => {
                        let ranges = res
                            .as_array()
                            .map(|a| a.iter().filter_map(|h| range_of(h.get("range")?)).collect())
                            .unwrap_or_default();
                        out.push(Reply::Highlights { uid, rev, ranges });
                    }
                    Pending::Symbols { seq } => {
                        out.push(Reply::Symbols { seq, items: parse_ws_symbols(&res) });
                    }
                    Pending::Execute => {}
                }
            }
            // Verzoek van de server aan ons: altijd antwoorden
            (Some(m), Some(id)) => {
                let result = match m.as_str() {
                    "workspace/configuration" => {
                        let n = v.pointer("/params/items").and_then(|i| i.as_array()).map(|a| a.len()).unwrap_or(1);
                        Value::Array(vec![json!({}); n])
                    }
                    "workspace/workspaceFolders" => match &self.root {
                        Some(r) => json!([{"uri": path_to_uri(r), "name": r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()}]),
                        None => Value::Null,
                    },
                    "window/showMessageRequest" => Value::Null,
                    "workspace/applyEdit" => {
                        let label = v.pointer("/params/label").and_then(|l| l.as_str()).unwrap_or("Bewerking").to_string();
                        let (files, skipped) = v.pointer("/params/edit").map(parse_workspace_edit).unwrap_or_default();
                        out.push(Reply::ApplyEdit { label, files, skipped });
                        json!({"applied": true})
                    }
                    _ => Value::Null,
                };
                if let Some(s) = self.servers.get(key) {
                    s.write(&json!({"jsonrpc":"2.0","id":id,"result":result}));
                }
            }
            // Notificatie
            (Some(m), None) => match m.as_str() {
                "textDocument/publishDiagnostics" => {
                    let Some(uri) = v.pointer("/params/uri").and_then(|u| u.as_str()) else { return };
                    let uri = norm_uri(uri);
                    let list = v.pointer("/params/diagnostics").cloned().unwrap_or(Value::Null);
                    let d = parse_diags(&list, key);
                    match uri_to_path(&uri) {
                        Some(p) if !d.is_empty() => {
                            self.diags.insert(uri, (p, d));
                        }
                        _ => {
                            self.diags.remove(&uri);
                        }
                    }
                    out.push(Reply::Diagnostics);
                }
                "window/showMessage" | "window/logMessage" => {
                    let t = v.pointer("/params/type").and_then(|t| t.as_i64()).unwrap_or(4);
                    let msg = v.pointer("/params/message").and_then(|m| m.as_str()).unwrap_or("").to_string();
                    self.logln(format!("[{key}] {msg}"));
                    if m == "window/showMessage" && t <= 2 {
                        out.push(Reply::Notice { text: msg, error: t == 1 });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

}

impl Drop for Lsp {
    fn drop(&mut self) {
        for (_, s) in self.servers.drain() {
            s.write(&json!({"jsonrpc":"2.0","method":"exit","params":null}));
            s.kill();
        }
    }
}

/// Leest één `Content-Length`-bericht; `None` bij einde van de stroom.
fn read_message<R: BufRead>(rd: &mut R) -> Option<Value> {
    loop {
        let mut len: Option<usize> = None;
        let mut line = String::new();
        loop {
            line.clear();
            if rd.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let l = line.trim_end();
            if l.is_empty() {
                if len.is_some() {
                    break;
                }
                continue;
            }
            if let Some((k, v)) = l.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().ok();
                }
            }
        }
        // een onzinnige lengte zou een enorme toewijzing (en afbreken) betekenen
        let mut buf = vec![0u8; len.filter(|&n| n <= 256 << 20)?];
        rd.read_exact(&mut buf).ok()?;
        if let Ok(v) = serde_json::from_slice(&buf) {
            return Some(v);
        }
    }
}

// ───────────────────────────── Antwoorden ontleden ─────────────────────────────

fn pos_of(v: &Value) -> (usize, usize) {
    (
        v.get("line").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        v.get("character").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
    )
}

fn range_of(v: &Value) -> Option<((usize, usize), (usize, usize))> {
    Some((pos_of(v.get("start")?), pos_of(v.get("end")?)))
}

fn parse_diags(list: &Value, key: &str) -> Vec<Diag> {
    let mut out: Vec<Diag> = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    let ((line, col), (end_line, end_col)) = range_of(d.get("range")?)?;
                    Some(Diag {
                        line,
                        col,
                        end_line,
                        end_col,
                        severity: d.get("severity").and_then(|s| s.as_u64()).unwrap_or(1) as u8,
                        message: d.get("message").and_then(|m| m.as_str()).unwrap_or("").to_string(),
                        source: d
                            .get("source")
                            .and_then(|m| m.as_str())
                            .unwrap_or(key)
                            .to_string(),
                        raw: Some(d.clone()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|d| (d.line, d.col));
    out
}

fn parse_completion(res: &Value) -> (Vec<CItem>, bool) {
    let (arr, incomplete) = if let Some(a) = res.as_array() {
        (a.clone(), false)
    } else {
        (
            res.get("items").and_then(|i| i.as_array()).cloned().unwrap_or_default(),
            res.get("isIncomplete").and_then(|b| b.as_bool()).unwrap_or(false),
        )
    };
    let items = arr
        .iter()
        .filter_map(|it| {
            let label = it.get("label")?.as_str()?.to_string();
            let te = it.get("textEdit");
            let (insert, range) = match te {
                Some(t) => (
                    t.get("newText").and_then(|x| x.as_str()).unwrap_or(&label).to_string(),
                    t.get("range").or_else(|| t.get("replace")).and_then(range_of),
                ),
                None => (
                    it.get("insertText").and_then(|x| x.as_str()).unwrap_or(&label).to_string(),
                    None,
                ),
            };
            let detail = it
                .get("detail")
                .and_then(|x| x.as_str())
                .or_else(|| it.pointer("/labelDetails/description").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            let extra = it
                .get("additionalTextEdits")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|e| {
                            let (s, en) = range_of(e.get("range")?)?;
                            Some(TextEdit { start: s, end: en, text: e.get("newText")?.as_str()?.to_string() })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(CItem {
                sort: it.get("sortText").and_then(|x| x.as_str()).unwrap_or(&label).to_string(),
                filter: it.get("filterText").and_then(|x| x.as_str()).unwrap_or(&label).to_string(),
                kind: it.get("kind").and_then(|k| k.as_u64()).unwrap_or(0) as u8,
                snippet: it.get("insertTextFormat").and_then(|f| f.as_u64()) == Some(2),
                label,
                detail,
                insert,
                range,
                extra,
            })
        })
        .collect();
    (items, incomplete)
}

fn parse_hover(res: &Value) -> String {
    fn part(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Object(o) => {
                let val = o.get("value").and_then(|x| x.as_str()).unwrap_or("");
                match o.get("language").and_then(|l| l.as_str()) {
                    Some(l) => format!("```{l}\n{val}\n```"),
                    None => val.to_string(),
                }
            }
            Value::Array(a) => a.iter().map(part).collect::<Vec<_>>().join("\n\n"),
            _ => String::new(),
        }
    }
    res.get("contents").map(part).unwrap_or_default().trim().to_string()
}

pub fn parse_edits(v: &Value) -> Vec<TextEdit> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let (s, en) = range_of(e.get("range")?)?;
                    Some(TextEdit { start: s, end: en, text: e.get("newText")?.as_str()?.to_string() })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// WorkspaceEdit → per bestand de tekstbewerkingen. Bestandsoperaties (aanmaken,
/// hernoemen, verwijderen) worden overgeslagen en geteld.
pub fn parse_workspace_edit(v: &Value) -> (Vec<(PathBuf, Vec<TextEdit>)>, usize) {
    let mut out: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
    let mut skipped = 0;
    let mut add = |uri: &str, edits: Vec<TextEdit>| {
        if let Some(p) = uri_to_path(uri) {
            match out.iter_mut().find(|x| x.0 == p) {
                Some(x) => x.1.extend(edits),
                None => out.push((p, edits)),
            }
        }
    };
    if let Some(dc) = v.get("documentChanges").and_then(|d| d.as_array()) {
        for c in dc {
            match (c.pointer("/textDocument/uri").and_then(|u| u.as_str()), c.get("edits")) {
                (Some(uri), Some(e)) => add(uri, parse_edits(e)),
                _ => skipped += 1,
            }
        }
    } else if let Some(ch) = v.get("changes").and_then(|c| c.as_object()) {
        for (uri, e) in ch {
            add(uri, parse_edits(e));
        }
    }
    (out, skipped)
}

/// Snelle omrekening van LSP-posities (regel, UTF-16-kolom) naar tekenindexen voor één tekst.
pub struct PosMap {
    /// per regel: (tekenindex van het begin, de regel zelf)
    lines: Vec<(usize, String)>,
}

impl PosMap {
    pub fn new(text: &str) -> PosMap {
        let mut lines = Vec::new();
        let mut ci = 0;
        for l in text.split('\n') {
            lines.push((ci, l.to_string()));
            ci += l.chars().count() + 1;
        }
        PosMap { lines }
    }

    pub fn to_char(&self, (line, col16): (usize, usize)) -> usize {
        let Some((start, l)) = self.lines.get(line) else {
            return self.lines.last().map(|(s, l)| s + l.chars().count()).unwrap_or(0);
        };
        let mut c16 = 0;
        let mut n = 0;
        for ch in l.chars() {
            if c16 >= col16 {
                break;
            }
            c16 += ch.len_utf16();
            n += 1;
        }
        start + n
    }

    /// LSP-bewerkingen → (begin, eind, tekst) als tekenindexen, voor `edit::apply_edits`.
    pub fn edits(&self, edits: &[TextEdit]) -> Vec<(usize, usize, String)> {
        edits.iter().map(|e| (self.to_char(e.start), self.to_char(e.end), e.text.clone())).collect()
    }
}

/// Eerste locatie met een `csharp:`-URI (csharp-ls: symbool uit een .NET-assembly)
/// of een `jdt:`-URI (jdtls: symbool uit een .class-bestand).
fn first_metadata_location(res: &Value) -> Option<(String, usize, usize)> {
    let one = |v: &Value| -> Option<(String, usize, usize)> {
        let uri = v.get("uri").or_else(|| v.get("targetUri"))?.as_str()?;
        if !(uri.starts_with("csharp:") || uri.starts_with("jdt:")) {
            return None;
        }
        let r = v.get("range").or_else(|| v.get("targetSelectionRange"))?;
        let ((line, col), _) = range_of(r)?;
        Some((uri.to_string(), line, col))
    };
    match res {
        Value::Array(a) => a.iter().find_map(one),
        Value::Object(_) => one(res),
        _ => None,
    }
}

/// Schrijft de bron uit een `csharp/metadata`- of `java/classFileContents`-antwoord naar
/// een tijdelijk bestand (`<temp>/suosstorm-lsp/metadata/<assembly of jar>/<symbool>.cs|java`)
/// en geeft het pad terug.
fn metadata_file(uri: &str, res: &Value) -> Option<PathBuf> {
    if uri.starts_with("jdt:") {
        return java_class_file(uri, res.as_str()?);
    }
    let source = res.get("source")?.as_str()?;
    let clean = |s: &str| -> String {
        let t: String = s
            .chars()
            .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
            .collect();
        t.trim_matches('.').chars().take(120).collect()
    };
    let asm = res.get("assemblyName").and_then(|a| a.as_str()).map(clean).filter(|s| !s.is_empty());
    let sym = res
        .get("symbolName")
        .and_then(|a| a.as_str())
        .map(clean)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean(uri.rsplit('/').next().unwrap_or("symbol").trim_end_matches(".cs")));
    let dir = std::env::temp_dir().join("suosstorm-lsp").join("metadata").join(asm.unwrap_or_else(|| "assembly".into()));
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{sym}.cs"));
    let text = source.replace("\r\n", "\n");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

/// `jdt://contents/rt.jar/java.lang/String.class?=...` → `<temp>/.../metadata/rt.jar/java.lang.String.java`
fn java_class_file(uri: &str, source: &str) -> Option<PathBuf> {
    if source.trim().is_empty() {
        return None;
    }
    let clean = |s: &str| -> String { s.chars().map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).take(120).collect() };
    let path = pct_decode(uri.split('?').next().unwrap_or(uri));
    let mut parts: Vec<&str> = path.trim_start_matches("jdt://").trim_start_matches("contents/").split('/').filter(|p| !p.is_empty()).collect();
    let class = parts.pop().unwrap_or("Klasse.class").trim_end_matches(".class");
    let pkg = parts.pop().unwrap_or("");
    let jar = parts.pop().map(clean).filter(|s| !s.is_empty()).unwrap_or_else(|| "classes".into());
    let name = if pkg.is_empty() || pkg == "(default package)" { clean(class) } else { clean(&format!("{pkg}.{class}")) };
    let dir = std::env::temp_dir().join("suosstorm-lsp").join("metadata").join(jar);
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("{name}.java"));
    let text = source.replace("\r\n", "\n");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&file, text).ok()?;
    }
    Some(file)
}

fn parse_locations(res: &Value) -> Vec<Location> {
    let one = |v: &Value| -> Option<Location> {
        let uri = v.get("uri").or_else(|| v.get("targetUri"))?.as_str()?;
        let r = v.get("range").or_else(|| v.get("targetSelectionRange"))?;
        let ((line, col), _) = range_of(r)?;
        Some(Location { path: uri_to_path(uri)?, line, col })
    };
    match res {
        Value::Array(a) => a.iter().filter_map(one).collect(),
        Value::Object(_) => one(res).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// UTF-16-offset in `s` → tekenindex.
pub fn utf16_to_char(s: &str, off16: usize) -> usize {
    let mut n16 = 0;
    for (i, c) in s.chars().enumerate() {
        if n16 >= off16 {
            return i;
        }
        n16 += c.len_utf16();
    }
    s.chars().count()
}

fn doc_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(o @ Value::Object(_)) => o.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

pub fn parse_signature(res: &Value) -> Option<Signature> {
    let sigs = res.get("signatures")?.as_array()?;
    if sigs.is_empty() {
        return None;
    }
    let index = (res.get("activeSignature").and_then(|x| x.as_u64()).unwrap_or(0) as usize).min(sigs.len() - 1);
    let s = &sigs[index];
    let label = s.get("label")?.as_str()?.to_string();
    let ap = s
        .get("activeParameter")
        .or_else(|| res.get("activeParameter"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as usize;
    let params = s.get("parameters").and_then(|p| p.as_array());
    let active = params.and_then(|p| p.get(ap)).and_then(|p| match p.get("label")? {
        Value::String(t) if !t.is_empty() => {
            let b = label.find(t.as_str())?;
            let a = label[..b].chars().count();
            Some((a, a + t.chars().count()))
        }
        Value::Array(r) if r.len() == 2 => {
            let a = r[0].as_u64()? as usize;
            let b = r[1].as_u64()? as usize;
            Some((utf16_to_char(&label, a), utf16_to_char(&label, b)))
        }
        _ => None,
    });
    let pdoc = params.and_then(|p| p.get(ap)).map(|p| doc_text(p.get("documentation"))).unwrap_or_default();
    let sdoc = doc_text(s.get("documentation"));
    let doc = [pdoc, sdoc].into_iter().filter(|d| !d.trim().is_empty()).collect::<Vec<_>>().join("\n\n");
    Some(Signature { label, active, doc: doc.trim().to_string(), index, count: sigs.len() })
}

fn parse_code_actions(res: &Value, key: &'static str) -> Vec<CodeAction> {
    let mut v: Vec<CodeAction> = res
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(CodeAction {
                        title: x.get("title")?.as_str()?.to_string(),
                        kind: x.get("kind").and_then(|k| k.as_str()).unwrap_or("").to_string(),
                        preferred: x.get("isPreferred").and_then(|b| b.as_bool()).unwrap_or(false),
                        disabled: x.pointer("/disabled/reason").and_then(|r| r.as_str()).map(String::from),
                        key,
                        raw: x.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // voorkeursacties en quick fixes eerst, uitgeschakelde achteraan
    v.sort_by_key(|a| (a.disabled.is_some(), !a.preferred, !a.kind.starts_with("quickfix")));
    v
}

fn parse_ws_symbols(res: &Value) -> Vec<WsSymbol> {
    res.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let loc = x.get("location")?;
                    let path = uri_to_path(loc.get("uri")?.as_str()?)?;
                    let pos = loc.get("range").and_then(range_of).map(|r| r.0).unwrap_or((0, 0));
                    Some(WsSymbol {
                        name: x.get("name")?.as_str()?.to_string(),
                        kind: x.get("kind").and_then(|k| k.as_u64()).unwrap_or(0) as u8,
                        container: x.get("containerName").and_then(|c| c.as_str()).unwrap_or("").to_string(),
                        path,
                        pos,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Korte letter voor een LSP SymbolKind.
pub fn symbol_badge(k: u8) -> &'static str {
    match k {
        5 => "c",
        6 | 9 => "m",
        12 => "f",
        7 | 8 => "p",
        11 => "I",
        10 => "E",
        23 => "s",
        13 => "v",
        14 => "k",
        2 | 3 | 4 => "n",
        _ => "·",
    }
}

/// Verwijdert snippet-syntaxis (`$1`, `${2:naam}`, `$0`). Geeft de tekst en de
/// cursorpositie (tekenindex) van de eerste tabstop terug.
pub fn strip_snippet(s: &str) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut first: Option<(u32, usize)> = None;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mark = |n: u32, pos: usize, first: &mut Option<(u32, usize)>| {
        // tabstop 0 is het einde; liever de laagste tabstop > 0
        let rank = if n == 0 { u32::MAX } else { n };
        if first.map(|(r, _)| rank < r).unwrap_or(true) {
            *first = Some((rank, pos));
        }
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() && matches!(chars[i + 1], '$' | '}' | '\\') {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '$' && i + 1 < chars.len() {
            if chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                let mut n = 0u32;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    n = n * 10 + chars[j].to_digit(10).unwrap();
                    j += 1;
                }
                mark(n, out.chars().count(), &mut first);
                i = j;
                continue;
            }
            if chars[i + 1] == '{' {
                let mut j = i + 2;
                let mut n = 0u32;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    n = n * 10 + chars[j].to_digit(10).unwrap();
                    j += 1;
                }
                if j > i + 2 {
                    mark(n, out.chars().count(), &mut first);
                    // ${1:standaard} of ${1|a,b|}
                    let mut depth = 1;
                    let mut k = j;
                    let mut inner = String::new();
                    if k < chars.len() && (chars[k] == ':' || chars[k] == '|') {
                        k += 1;
                    }
                    while k < chars.len() {
                        match chars[k] {
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        inner.push(chars[k]);
                        k += 1;
                    }
                    let inner = inner.trim_end_matches('|');
                    let inner = inner.split(',').next().unwrap_or("");
                    let (t, _) = strip_snippet(inner);
                    out.push_str(&t);
                    i = k + 1;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    (out, first.map(|f| f.1))
}

pub fn kind_badge(k: u8) -> &'static str {
    match k {
        2 | 3 => "f",
        4 => "c",
        5 | 10 => "p",
        6 => "v",
        7 | 22 => "C",
        8 => "I",
        9 => "n",
        13 => "E",
        14 => "k",
        15 => "s",
        21 => "K",
        _ => "·",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_languages_and_java_class_files() {
        assert_eq!(server_for(Path::new("Main.java")), Some(("java", "java")));
        assert_eq!(server_for(Path::new("main.c")), Some(("cpp", "c")));
        assert_eq!(server_for(Path::new("x.hpp")), Some(("cpp", "cpp")));
        assert_eq!(server_for(Path::new("x.h")), Some(("cpp", "cpp")));
        let uri = "jdt://contents/java.base/java.lang/String.class?=demo/%5C/usr%5C/lib%5C/jvm%3Cjava.lang(String.class";
        let res = json!({"uri": uri, "range": {"start": {"line": 140, "character": 19}, "end": {"line": 140, "character": 25}}});
        assert!(parse_locations(&res).is_empty());
        assert_eq!(first_metadata_location(&res), Some((uri.to_string(), 140, 19)));
        let p = metadata_file(uri, &json!("package java.lang;\r\npublic final class String {}\r\n")).unwrap();
        assert_eq!(p.file_name().unwrap(), "java.lang.String.java");
        assert_eq!(p.parent().unwrap().file_name().unwrap(), "java.base");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "package java.lang;\npublic final class String {}\n");
        assert_eq!(metadata_file(uri, &json!("")), None);
    }

    /// Ctrl+klik op iets uit de standaardbibliotheek moet bij de bron (of stubs/headers) uitkomen.
    /// Draait voor elke server die gevonden wordt: `cargo test real_library_definitions -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_library_definitions() {
        let dir = std::env::temp_dir().join(format!("suos_libdef_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").unwrap();
        // (sleutel, bestand, tekst, positie van het symbool, verwacht fragment in de bron)
        let cases: Vec<(&str, &str, &str, (usize, usize), &str)> = vec![
            ("php", "a.php", "<?php\n$n = strlen('x');\n", (1, 7), "function strlen"),
            ("ts", "a.ts", "const s = 'x'.toUpperCase();\n", (0, 16), "toUpperCase"),
            ("ts", "b.js", "const s = 'x'.toUpperCase();\n", (0, 16), "toUpperCase"),
            ("python", "a.py", "import os\nos.getcwd()\n", (1, 5), "def getcwd"),
            ("rust", "src/main.rs", "fn main() {\n    let v: Vec<i32> = Vec::new();\n}\n", (1, 28), "fn new"),
            ("cpp", "a.c", "#include <stdio.h>\nint main(void) { printf(\"x\"); return 0; }\n", (1, 18), "printf"),
            ("cpp", "b.cpp", "#include <string>\nint main() { std::string s; return (int)s.size(); }\n", (1, 20), "string"),
            ("java", "Main.java", "public class Main {\n  public static void main(String[] a) { System.out.println(a.length); }\n}\n", (1, 54), "println"),
        ];
        let mut ran = Vec::new();
        for (key, file, text, pos, want) in cases {
            let mut l = Lsp::new(Arc::new(|| {}));
            if let Ok(cmd) = std::env::var(format!("SUOS_LSP_{}", key.to_uppercase())) {
                l.overrides.insert(key.into(), cmd);
            }
            if split_cmd(&l.command_for(key)).first().and_then(|p| find_program(p)).is_none() {
                println!("[{key}] niet geïnstalleerd, overgeslagen");
                continue;
            }
            l.set_root(Some(dir.clone()));
            let p = dir.join(file);
            std::fs::write(&p, text).unwrap();
            l.did_open(&p, text);
            let start = std::time::Instant::now();
            let mut def: Option<Vec<Location>> = None;
            let mut last_ask: Option<std::time::Instant> = None;
            while start.elapsed() < std::time::Duration::from_secs(120) && def.as_ref().map(|d| d.is_empty()).unwrap_or(true) {
                for r in l.poll() {
                    if let Reply::Definition { locs, .. } = r {
                        def = Some(locs);
                    }
                }
                // servers die nog indexeren geven eerst niets terug: opnieuw vragen
                if l.state(key) == State::Running && last_ask.map(|t| t.elapsed() > std::time::Duration::from_secs(3)).unwrap_or(true) {
                    l.definition(&p, pos, 1);
                    last_ask = Some(std::time::Instant::now());
                }
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let def = def.filter(|d| !d.is_empty()).unwrap_or_else(|| panic!("[{key}] {file}: geen definitie; status {:?}; log:\n{}", l.state(key), l.log.join("\n")));
            let src = std::fs::read_to_string(&def[0].path).unwrap_or_default();
            let line = src.lines().nth(def[0].line).unwrap_or("").trim().to_string();
            println!("[{key}] {file} → {} regel {}: {line}", def[0].path.display(), def[0].line + 1);
            assert_ne!(crate::git::path_key(&def[0].path), crate::git::path_key(&p), "[{key}] definitie in hetzelfde bestand");
            assert!(src.contains(want), "[{key}] '{want}' niet in {}", def[0].path.display());
            // aanvulling midden in hetzelfde symbool
            l.completion(&p, (pos.0, pos.1 + 1), 1, 2, None);
            let t = std::time::Instant::now();
            let mut items = None;
            while t.elapsed() < std::time::Duration::from_secs(20) && items.is_none() {
                for r in l.poll() {
                    if let Reply::Completion { items: i, .. } = r {
                        items = Some(i);
                    }
                }
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let items = items.unwrap_or_default();
            println!("[{key}] {file}: {} suggesties, bijv. {:?}", items.len(), items.iter().take(5).map(|i| &i.label).collect::<Vec<_>>());
            assert!(!items.is_empty(), "[{key}] geen aanvulling");
            ran.push(file);
        }
        println!("getest: {ran:?}");
    }

    /// Echte csharp-ls: aanvulling na `Console.` en Ctrl+klik op een .NET-type (gedecompileerde bron).
    /// `SUOS_LSP_CSHARP=csharp-ls cargo test real_csharp -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_csharp() {
        let Ok(cmd) = std::env::var("SUOS_LSP_CSHARP") else { return };
        let dir = std::env::temp_dir().join(format!("suos_cs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("App.csproj"), "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>").unwrap();
        let text = "using System;\nclass P {\n    static void Main() {\n        Console.WriteLine(\"x\");\n        Console.\n    }\n}\n";
        let p = dir.join("Program.cs");
        std::fs::write(&p, text).unwrap();
        let mut l = Lsp::new(Arc::new(|| {}));
        l.overrides.insert("csharp".into(), cmd);
        l.set_root(Some(dir.clone()));
        l.did_open(&p, text);
        let start = std::time::Instant::now();
        let (mut asked, mut items, mut def) = (false, None, None);
        while start.elapsed() < std::time::Duration::from_secs(120) && (items.is_none() || def.is_none()) {
            for r in l.poll() {
                match r {
                    Reply::Completion { items: i, .. } if !i.is_empty() => items = Some(i),
                    Reply::Completion { .. } => asked = false,
                    Reply::Definition { locs, .. } if !locs.is_empty() => def = Some(locs),
                    Reply::Definition { .. } => asked = false,
                    _ => {}
                }
            }
            if l.state("csharp") == State::Running && !asked {
                // even wachten tot de solution geladen is
                thread::sleep(std::time::Duration::from_secs(3));
                if items.is_none() {
                    l.completion(&p, (4, 16), 1, 1, Some('.'));
                }
                if def.is_none() {
                    l.definition(&p, (3, 18), 1);
                }
                asked = true;
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        let items = items.unwrap_or_else(|| panic!("geen aanvulling; log:\n{}", l.log.join("\n")));
        println!("[cs] {} suggesties, bijv. {:?}", items.len(), items.iter().take(8).map(|i| &i.label).collect::<Vec<_>>());
        assert!(items.iter().any(|i| i.label == "WriteLine"));
        let def = def.unwrap_or_else(|| panic!("geen definitie; log:\n{}", l.log.join("\n")));
        println!("[cs] definitie: {def:?}");
        let src = std::fs::read_to_string(&def[0].path).unwrap();
        assert!(src.contains("class Console"), "{}", &src[..src.len().min(400)]);
        println!("[cs] regel {}: {}", def[0].line, src.lines().nth(def[0].line).unwrap_or(""));
    }

    #[test]
    fn csharp_metadata_definition() {
        assert_eq!(server_for(Path::new("MainWindow.xaml.cs")), Some(("csharp", "csharp")));
        let uri = "csharp:/metadata/projects/App/assemblies/PresentationCore/symbols/System.Windows.Input.CommandManager.cs";
        let res = json!([{"uri": uri, "range": {"start": {"line": 12, "character": 4}, "end": {"line": 12, "character": 9}}}]);
        assert!(parse_locations(&res).is_empty());
        assert_eq!(first_metadata_location(&res), Some((uri.to_string(), 12, 4)));
        let file_res = json!([{"uri": "file:///tmp/a.cs", "range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 1}}}]);
        assert_eq!(first_metadata_location(&file_res), None);
        let meta = json!({"projectName": "App", "assemblyName": "PresentationCore", "symbolName": "System.Windows.Input.CommandManager",
                          "source": "namespace System.Windows.Input;\r\npublic sealed class CommandManager {}\r\n"});
        let p = metadata_file(uri, &meta).unwrap();
        assert!(p.ends_with("PresentationCore/System.Windows.Input.CommandManager.cs") || p.ends_with("PresentationCore\\System.Windows.Input.CommandManager.cs"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "namespace System.Windows.Input;\npublic sealed class CommandManager {}\n");
    }

    #[test]
    fn signature_parsing() {
        // parameter als string
        let r = json!({"signatures": [{"label": "foo(int $a, string $b): void", "parameters": [{"label": "int $a"}, {"label": "string $b", "documentation": "De naam"}]}],
                       "activeSignature": 0, "activeParameter": 1});
        let s = parse_signature(&r).unwrap();
        assert_eq!(s.active, Some((12, 21)));
        assert_eq!(s.doc, "De naam");
        assert_eq!((s.index, s.count), (0, 1));
        // parameter als utf16-offsets, actieve parameter per signatuur, ook na een emoji
        let r = json!({"signatures": [{"label": "a()"}, {"label": "f(😀, x)", "parameters": [{"label": [2, 4]}, {"label": [6, 7]}], "activeParameter": 1}],
                       "activeSignature": 1});
        let s = parse_signature(&r).unwrap();
        assert_eq!(s.label, "f(😀, x)");
        assert_eq!(s.active, Some((5, 6)));
        assert_eq!((s.index, s.count), (1, 2));
        assert!(parse_signature(&json!({"signatures": []})).is_none());
        assert!(parse_signature(&Value::Null).is_none());
        assert_eq!(utf16_to_char("a😀b", 3), 2);
    }

    #[test]
    fn code_action_parsing() {
        let r = json!([
            {"title": "Organize imports", "kind": "source.organizeImports", "edit": {}},
            {"title": "Uitgeschakeld", "kind": "quickfix", "disabled": {"reason": "kan niet"}},
            {"title": "Import Foo", "kind": "quickfix", "isPreferred": true, "edit": {"changes": {}}},
            {"title": "Kaal commando", "command": "x.y", "arguments": [1]},
        ]);
        let v = parse_code_actions(&r, "php");
        let titles: Vec<&str> = v.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, ["Import Foo", "Organize imports", "Kaal commando", "Uitgeschakeld"]);
        assert_eq!(v[3].disabled.as_deref(), Some("kan niet"));
        assert!(parse_code_actions(&Value::Null, "php").is_empty());
    }

    #[test]
    fn workspace_symbol_parsing() {
        let uri = if cfg!(windows) { "file:///c%3A/p/a.php" } else { "file:///p/a.php" };
        let r = json!([
            {"name": "Foo", "kind": 5, "containerName": "App", "location": {"uri": uri, "range": {"start": {"line": 3, "character": 6}, "end": {"line": 3, "character": 9}}}},
            {"name": "bar", "kind": 12, "location": {"uri": uri}},
            {"name": "kapot"},
        ]);
        let v = parse_ws_symbols(&r);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name.as_str(), v[0].container.as_str(), v[0].pos), ("Foo", "App", (3, 6)));
        assert_eq!(v[1].pos, (0, 0));
        assert_eq!(symbol_badge(5), "c");
    }

    #[test]
    fn positions() {
        let t = "ab\n😀x\ny";
        assert_eq!(to_lsp_pos(t, 0), (0, 0));
        assert_eq!(to_lsp_pos(t, 3), (1, 0));
        assert_eq!(to_lsp_pos(t, 4), (1, 2)); // emoji = 2 UTF-16-eenheden
        assert_eq!(to_lsp_pos(t, 5), (1, 3));
        assert_eq!(from_lsp_pos(t, 1, 2), 4);
        assert_eq!(from_lsp_pos(t, 1, 99), 5);
        assert_eq!(from_lsp_pos(t, 2, 1), 7);
        assert_eq!(from_lsp_pos(t, 9, 0), 7);
        for ci in 0..=t.chars().count() {
            let (l, c) = to_lsp_pos(t, ci);
            assert_eq!(from_lsp_pos(t, l, c), ci);
        }
    }

    #[test]
    #[cfg(windows)] // Windows-paden
    fn uris() {
        let p = Path::new(r"C:\Users\Jo dy\proj\a#b.php");
        let u = path_to_uri(p);
        assert_eq!(u, "file:///c:/Users/Jo%20dy/proj/a%23b.php");
        assert_eq!(uri_to_path(&u).unwrap(), PathBuf::from(r"C:\Users\Jo dy\proj\a#b.php"));
        assert_eq!(norm_uri("file:///C%3A/Users/Jo%20dy/proj/a%23b.php"), u);
        assert_eq!(norm_uri("file:///c:/x/%C3%A9.php"), path_to_uri(Path::new(r"C:\x\é.php")));
    }

    #[test]
    fn snippets() {
        assert_eq!(strip_snippet("foo($1)"), ("foo()".into(), Some(4)));
        assert_eq!(strip_snippet("foo(${1:\\$a}, ${2:b})$0"), ("foo($a, b)".into(), Some(4)));
        assert_eq!(strip_snippet("plain"), ("plain".into(), None));
        assert_eq!(strip_snippet("a$0b"), ("ab".into(), Some(1)));
        assert_eq!(strip_snippet("${1|x,y|}"), ("x".into(), Some(0)));
    }

    #[test]
    fn cmd_split() {
        assert_eq!(split_cmd("intelephense --stdio"), vec!["intelephense", "--stdio"]);
        assert_eq!(
            split_cmd(r#""C:\Program Files\x\ls.exe" --stdio"#),
            vec![r"C:\Program Files\x\ls.exe", "--stdio"]
        );
    }

    /// Echte taalservers. Draai met bijv.:
    /// `SUOS_LSP_CSS="vscode-css-language-server --stdio" SUOS_LSP_PHP="intelephense --stdio" cargo test real_servers -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_servers() {
        let dir = std::env::temp_dir().join(format!("suos_lsp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cases: Vec<(&str, &str, &str, (usize, usize))> = vec![
            ("css", "a.css", "a { colr: red; }\nb { co }\n", (1, 6)),
            ("php", "a.php", "<?php\nfunction hallo(int $x): int { return $x; }\nhal\n$y = ;\nhallo(1);\n", (2, 3)),
            ("ts", "a.ts", "const z = 1;\nfunction hallo(x: number) {  return x; }\nhal\nlet y: number = 'tekst';\nhallo(1);\n", (2, 3)),
        ];
        let mut ran = 0;
        for (key, file, text, pos) in cases {
            let Ok(cmd) = std::env::var(format!("SUOS_LSP_{}", key.to_uppercase())) else { continue };
            ran += 1;
            let mut l = Lsp::new(Arc::new(|| {}));
            l.overrides.insert(key.into(), cmd);
            l.set_root(Some(dir.clone()));
            let p = dir.join(file);
            std::fs::write(&p, text).unwrap();
            l.did_open(&p, text);
            assert!(l.failed.is_empty(), "{:?}", l.failed);
            let start = std::time::Instant::now();
            let mut asked = false;
            let mut got_items = None;
            while start.elapsed() < std::time::Duration::from_secs(40) {
                for r in l.poll() {
                    if let Reply::Completion { items, .. } = r {
                        got_items = Some(items);
                    }
                }
                if l.state(key) == State::Running && !asked {
                    l.completion(&p, pos, 1, 1, None);
                    asked = true;
                }
                if got_items.is_some() && !l.diags_for(&p).is_empty() {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(50));
            }
            let Some(items) = got_items else {
                panic!("[{key}] geen aanvulantwoord; status {:?}; log:\n{}", l.state(key), l.log.join("\n"));
            };
            println!("[{key}] {} suggesties, bijv. {:?}", items.len(), items.iter().take(5).map(|i| &i.label).collect::<Vec<_>>());
            println!("[{key}] diagnostiek: {:?}", l.diags_for(&p).iter().map(|d| (&d.message, d.line, d.severity)).collect::<Vec<_>>());
            assert!(!items.is_empty());
            assert!(!l.diags_for(&p).is_empty(), "geen diagnostiek ontvangen");
            if key == "php" {
                assert!(items.iter().any(|i| i.label == "hallo"), "eigen functie ontbreekt");
                // hover op 'hallo' in regel 1
                l.hover(&p, (1, 10), 1, 2);
                l.definition(&p, (4, 2), 1);
                let t = std::time::Instant::now();
                let (mut h, mut d) = (None, None);
                while t.elapsed() < std::time::Duration::from_secs(10) && (h.is_none() || d.is_none()) {
                    for r in l.poll() {
                        match r {
                            Reply::Hover { text, .. } => h = Some(text),
                            Reply::Definition { locs, .. } => d = Some(locs),
                            _ => {}
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(50));
                }
                println!("[php] hover: {h:?}\n[php] definitie: {d:?}");
                assert!(h.unwrap().contains("hallo"));
                let d = d.unwrap();
                assert_eq!(d[0].line, 1);
                assert_eq!(git_key(&d[0].path), git_key(&p));
            }
            // gebruik, markeren, parameterinfo en quick fixes (php en ts: `hallo` in regel 1 en 4)
            if key != "css" {
                let caps = l.caps_for(&p);
                println!("[{key}] refs {} impl {} sig {} {:?} acties {} markeren {} symbolen {}",
                    caps.references, caps.implementation, caps.signature, caps.sig_triggers, caps.code_action, caps.highlight, caps.ws_symbol);
                l.references(&p, (1, 10), 1);
                l.document_highlight(&p, (1, 10), 1, 7);
                l.signature_help(&p, (4, 6), 1, 3, Some('('), false);
                l.code_actions(&p, ((3, 0), (3, 5)), &l.diags_for(&p).to_vec(), None, 1, 4);
                l.workspace_symbols("hallo", 5);
                let t = std::time::Instant::now();
                let (mut refs, mut hl, mut sig, mut acts, mut syms) = (None, None, None, None, None);
                while t.elapsed() < std::time::Duration::from_secs(10)
                    && (refs.is_none() || hl.is_none() || sig.is_none() || acts.is_none() || syms.is_none())
                {
                    for r in l.poll() {
                        match r {
                            Reply::Locations { locs, .. } => refs = Some(locs),
                            Reply::Highlights { ranges, rev, .. } => hl = Some((rev, ranges)),
                            Reply::Signature { sig: s, .. } => sig = Some(s),
                            Reply::CodeActions { actions, .. } => acts = Some(actions),
                            Reply::Symbols { items, .. } => syms = Some(items),
                            _ => {}
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(50));
                }
                println!("[{key}] gebruik {refs:?}\n[{key}] markeren {hl:?}\n[{key}] parameterinfo {sig:?}");
                println!("[{key}] acties {:?}", acts.as_ref().map(|a| a.iter().map(|x| &x.title).collect::<Vec<_>>()));
                println!("[{key}] symbolen {:?}", syms.as_ref().map(|a| a.iter().map(|x| &x.name).collect::<Vec<_>>()));
                if caps.references {
                    assert!(refs.unwrap().len() >= 2, "definitie en aanroep verwacht");
                }
                if caps.highlight {
                    let (rev, r) = hl.unwrap();
                    assert_eq!(rev, 7);
                    assert!(r.len() >= 2);
                }
                if caps.signature {
                    let s = sig.unwrap().expect("parameterinfo verwacht");
                    assert!(s.label.contains('x'), "{}", s.label);
                    assert!(s.active.is_some());
                }
                if caps.ws_symbol {
                    assert!(syms.unwrap().iter().any(|x| x.name.contains("hallo")));
                }
            }
            // hernoemen: hallo → groet (definitie + aanroep); Intelephense doet dit alleen met licentie
            if key != "css" && !l.caps(&p).2 {
                println!("[{key}] server biedt geen hernoemen aan (overgeslagen)");
            } else if key != "css" {
                l.rename(&p, (1, 10), "groet");
                let t = std::time::Instant::now();
                let mut ren = None;
                while t.elapsed() < std::time::Duration::from_secs(10) && ren.is_none() {
                    for r in l.poll() {
                        match r {
                            Reply::Rename { files, .. } => ren = Some(files),
                            Reply::Notice { text, .. } => println!("melding: {text}"),
                            _ => {}
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(50));
                }
                let files = ren.expect("geen antwoord op hernoemen");
                println!("[{key}] hernoemen: {files:?}");
                let mut txt = text.to_string();
                let e = PosMap::new(&txt).edits(&files[0].1);
                crate::edit::apply_edits(&mut txt, &e, 0);
                assert!(txt.contains("function groet(") && txt.contains("groet(1);"), "{txt}");
            }
            if l.caps(&p).0 {
                // opmaken (synchroon, zoals bij "opmaken bij opslaan")
                let edits = l.format_sync(&p, 4, true, 1, 1, std::time::Duration::from_secs(10)).expect("geen antwoord op opmaken");
                let mut txt = text.to_string();
                let e = PosMap::new(&txt).edits(&edits);
                crate::edit::apply_edits(&mut txt, &e, 0);
                println!("[{key}] opgemaakt:\n{txt}");
                // Intelephense maakt bewust niets op zolang het bestand een syntaxfout bevat (zoals hier)
                if key != "php" {
                    assert!(!edits.is_empty(), "opmaken gaf geen wijzigingen");
                }
            } else {
                panic!("[{key}] server ondersteunt geen opmaken");
            }
            l.shutdown_all();
        }
        assert!(ran > 0, "zet SUOS_LSP_CSS en/of SUOS_LSP_PHP");
        let _ = std::fs::remove_dir_all(&dir);

        fn git_key(p: &Path) -> String {
            p.to_string_lossy().to_lowercase()
        }
    }

    #[test]
    #[cfg(windows)] // Windows-paden
    fn workspace_edits() {
        let v = json!({"documentChanges": [
            {"textDocument": {"uri": "file:///c%3A/p/a.php", "version": 3},
             "edits": [{"range": {"start": {"line": 1, "character": 4}, "end": {"line": 1, "character": 7}}, "newText": "nieuw"}]},
            {"kind": "rename", "oldUri": "file:///c:/p/x.php", "newUri": "file:///c:/p/y.php"}
        ]});
        let (files, skipped) = parse_workspace_edit(&v);
        assert_eq!(skipped, 1);
        assert_eq!(files[0].0, PathBuf::from(r"C:\p\a.php"));
        assert_eq!(files[0].1[0].text, "nieuw");
        let v = json!({"changes": {"file:///c:/p/b.js": [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": "y"}]}});
        assert_eq!(parse_workspace_edit(&v).0.len(), 1);

        let pm = PosMap::new("ab\n😀cd\n");
        assert_eq!(pm.to_char((1, 0)), 3);
        assert_eq!(pm.to_char((1, 2)), 4); // na de emoji
        assert_eq!(pm.to_char((1, 99)), 6);
        assert_eq!(pm.to_char((9, 0)), 7);
        let mut t = String::from("let oud = 1;\nprint(oud);\n");
        let pm = PosMap::new(&t);
        let e = pm.edits(&[
            TextEdit { start: (0, 4), end: (0, 7), text: "nieuw".into() },
            TextEdit { start: (1, 6), end: (1, 9), text: "nieuw".into() },
        ]);
        crate::edit::apply_edits(&mut t, &e, 0);
        assert_eq!(t, "let nieuw = 1;\nprint(nieuw);\n");
    }

    #[test]
    fn framing() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":null}"#;
        let raw = format!("Content-Length: {}\r\nContent-Type: x\r\n\r\n{body}", body.len());
        let mut rd = BufReader::new(raw.as_bytes());
        let v = read_message(&mut rd).unwrap();
        assert_eq!(v["id"], 1);
        assert!(read_message(&mut rd).is_none());
    }

    #[test]
    #[cfg(windows)] // Windows-paden
    fn parse_results() {
        let res = json!({"isIncomplete": true, "items": [
            {"label": "strlen", "kind": 3, "insertTextFormat": 2,
             "textEdit": {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}}, "newText": "strlen($1)"}},
            {"label": "x"}
        ]});
        let (items, inc) = parse_completion(&res);
        assert!(inc);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].range, Some(((0, 0), (0, 3))));
        assert!(items[0].snippet);
        assert_eq!(items[1].insert, "x");

        let h = json!({"contents": {"kind": "markdown", "value": "**hi**"}});
        assert_eq!(parse_hover(&h), "**hi**");
        let h = json!({"contents": [{"language": "php", "value": "<?php f()"}, "doc"]});
        assert_eq!(parse_hover(&h), "```php\n<?php f()\n```\n\ndoc");

        let l = json!([{"targetUri": "file:///c%3A/a/b.php",
            "targetRange": {"start": {"line": 1, "character": 0}, "end": {"line": 9, "character": 0}},
            "targetSelectionRange": {"start": {"line": 3, "character": 4}, "end": {"line": 3, "character": 8}}}]);
        let locs = parse_locations(&l);
        assert_eq!(locs[0].path, PathBuf::from(r"C:\a\b.php"));
        assert_eq!((locs[0].line, locs[0].col), (3, 4));

        let d = json!([{"range": {"start": {"line": 2, "character": 1}, "end": {"line": 2, "character": 5}},
            "severity": 2, "message": "m"}]);
        let ds = parse_diags(&d, "php");
        assert_eq!(ds[0].severity, 2);
        assert_eq!(ds[0].source, "php");
    }
}
