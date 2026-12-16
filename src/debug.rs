//! PHP-debugger via Xdebug (DBGp-protocol). SuosStorm luistert op een TCP-poort
//! (standaard 9003); Xdebug maakt verbinding zodra een script met
//! `xdebug.mode=debug` start. Berichten van Xdebug zijn `lengte\0<xml>\0`,
//! opdrachten naar Xdebug zijn `opdracht -i id argumenten\0`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::lsp::{path_to_uri, uri_to_path};
use crate::terminal::Repaint;

// ───────────────────────────── Mini-XML ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Xml {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Xml>,
    pub text: String,
}

impl Xml {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    pub fn child(&self, name: &str) -> Option<&Xml> {
        self.children.iter().find(|c| c.name == name || c.name.rsplit(':').next() == Some(name))
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let Some(e) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..e];
        let ch = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Diepste nesting die `parse_xml` accepteert; dieper zou bij het opruimen en
/// doorlopen (recursief) de stack kunnen laten overlopen.
const MAX_XML_DEPTH: usize = 256;

/// Grootste DBGp-pakket dat we aannemen (Xdebug stuurt hooguit enkele MB's).
const MAX_PACKET: usize = 64 << 20;

/// Eenvoudige XML-parser, genoeg voor DBGp-antwoorden.
pub fn parse_xml(s: &str) -> Option<Xml> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut stack: Vec<Xml> = Vec::new();
    let mut root: Option<Xml> = None;
    while i < b.len() {
        if b[i] == b'<' {
            if s[i..].starts_with("<?") {
                i = s[i..].find("?>").map(|p| i + p + 2)?;
            } else if s[i..].starts_with("<!--") {
                i = s[i..].find("-->").map(|p| i + p + 3)?;
            } else if s[i..].starts_with("<![CDATA[") {
                let e = s[i + 9..].find("]]>")? + i + 9;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&s[i + 9..e]);
                }
                i = e + 3;
            } else if s[i..].starts_with("</") {
                let e = s[i..].find('>')? + i;
                let el = stack.pop()?;
                match stack.last_mut() {
                    Some(p) => p.children.push(el),
                    None => root = Some(el),
                }
                i = e + 1;
            } else {
                // starttag
                let mut j = i + 1;
                while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                    j += 1;
                }
                let mut el = Xml { name: s[i + 1..j].to_string(), ..Default::default() };
                loop {
                    while j < b.len() && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j >= b.len() {
                        return None;
                    }
                    if b[j] == b'>' {
                        if stack.len() >= MAX_XML_DEPTH {
                            return None;
                        }
                        stack.push(el);
                        i = j + 1;
                        break;
                    }
                    if b[j] == b'/' {
                        let e = s[j..].find('>')? + j;
                        match stack.last_mut() {
                            Some(p) => p.children.push(el),
                            None => root = Some(el),
                        }
                        i = e + 1;
                        break;
                    }
                    let ks = j;
                    while j < b.len() && b[j] != b'=' && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                        j += 1;
                    }
                    let key = s[ks..j].to_string();
                    while j < b.len() && (b[j].is_ascii_whitespace() || b[j] == b'=') {
                        j += 1;
                    }
                    if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                        let q = b[j];
                        let vs = j + 1;
                        let ve = (vs..b.len()).find(|&k| b[k] == q)?;
                        el.attrs.push((key, unescape(&s[vs..ve])));
                        j = ve + 1;
                    } else {
                        el.attrs.push((key, String::new()));
                    }
                }
            }
        } else {
            let e = s[i..].find('<').map(|p| p + i).unwrap_or(b.len());
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape(&s[i..e]));
            }
            i = e;
        }
    }
    root
}

// ───────────────────────────── Base64 ─────────────────────────────

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        } as u32;
        buf = buf << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    out
}

// ───────────────────────────── Typen ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub level: usize,
    pub file: PathBuf,
    pub line: usize, // 1-gebaseerd
    pub func: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Var {
    pub name: String,
    pub fullname: String,
    pub typ: String,
    pub class: String,
    pub value: String,
    pub has_children: bool,
    pub numchildren: usize,
    pub children: Vec<Var>,
}

impl Var {
    /// Korte weergave, bijv. `"tekst"`, `42`, `array(3)`, `App\User`.
    pub fn summary(&self) -> String {
        match self.typ.as_str() {
            "string" => {
                let mut v: String = self.value.chars().take(200).collect();
                if self.value.chars().count() > 200 {
                    v.push('…');
                }
                format!("\"{}\"", v.replace('\n', "\\n"))
            }
            "array" => format!("array({})", self.numchildren),
            "object" => {
                if self.class.is_empty() {
                    "object".into()
                } else {
                    self.class.clone()
                }
            }
            "null" | "uninitialized" => "null".into(),
            // PHP: "1"/"0", JavaScript: "1"/"", Python: al "True"/"False"
            "bool" => match self.value.as_str() {
                "1" => "true".into(),
                "" | "0" => "false".into(),
                v => v.to_string(),
            },
            _ => self.value.clone(),
        }
    }
}

fn parse_var(x: &Xml) -> Var {
    let text = if x.attr("encoding") == Some("base64") {
        String::from_utf8_lossy(&b64_decode(&x.text)).into_owned()
    } else {
        x.text.clone()
    };
    // naam kan ook als <name encoding="base64"> kind voorkomen (bij extended_properties)
    let sub = |n: &str| -> Option<String> {
        x.child(n).map(|c| {
            if c.attr("encoding") == Some("base64") {
                String::from_utf8_lossy(&b64_decode(&c.text)).into_owned()
            } else {
                c.text.clone()
            }
        })
    };
    let value = sub("value").unwrap_or(text);
    Var {
        name: x.attr("name").map(String::from).or_else(|| sub("name")).unwrap_or_default(),
        fullname: x.attr("fullname").map(String::from).or_else(|| sub("fullname")).unwrap_or_default(),
        typ: x.attr("type").unwrap_or("").to_string(),
        class: x.attr("classname").map(String::from).or_else(|| sub("classname")).unwrap_or_default(),
        value: value.trim_matches(|c| c == '\n' || c == '\r').to_string(),
        has_children: x.attr("children") == Some("1"),
        numchildren: x.attr("numchildren").and_then(|n| n.parse().ok()).unwrap_or(0),
        children: x.children.iter().filter(|c| c.name == "property").map(parse_var).collect(),
    }
}

/// Koppeling tussen een pad op de server (bijv. in Docker) en een lokale map.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PathMap {
    pub remote: String,
    pub local: String,
}

/// Bestands-URI van Xdebug → lokaal pad (met padkoppelingen, bijv. Docker).
pub fn to_local(maps: &[PathMap], uri: &str) -> PathBuf {
    let raw = if uri.starts_with("file://") { uri.to_string() } else { format!("file://{uri}") };
    let local = uri_to_path(&raw).unwrap_or_else(|| PathBuf::from(uri));
    // servervorm met '/' (bijv. /var/www/html/src/a.php)
    let server = local.to_string_lossy().replace('\\', "/");
    for m in maps {
        let r = m.remote.trim().trim_end_matches('/');
        if r.is_empty() || m.local.trim().is_empty() {
            continue;
        }
        if server == r || server.starts_with(&format!("{r}/")) {
            let mut p = PathBuf::from(m.local.trim());
            for part in server[r.len()..].split('/').filter(|x| !x.is_empty()) {
                p.push(part);
            }
            return p;
        }
    }
    local
}

pub fn to_remote(maps: &[PathMap], local: &Path) -> String {
    let lk = local.to_string_lossy().replace('\\', "/");
    for m in maps {
        let l = m.local.trim().replace('\\', "/");
        let l = l.trim_end_matches('/');
        if l.is_empty() || m.remote.trim().is_empty() {
            continue;
        }
        let matches = if cfg!(windows) {
            lk.len() >= l.len() && lk[..l.len()].eq_ignore_ascii_case(l) && (lk.len() == l.len() || lk.as_bytes()[l.len()] == b'/')
        } else {
            lk == l || lk.starts_with(&format!("{l}/"))
        };
        if matches {
            let rest = lk[l.len()..].trim_start_matches('/');
            let r = m.remote.trim().trim_end_matches('/');
            let path = if rest.is_empty() { r.to_string() } else { format!("{r}/{rest}") };
            let enc: String = path.replace(' ', "%20");
            return format!("file://{enc}");
        }
    }
    // Xdebug geeft Windows-paden met een hoofdletter als stationsletter terug; doe hetzelfde.
    let mut u = path_to_uri(local);
    if u.len() > 10 && u.as_bytes()[9] == b':' {
        let d = u[8..9].to_ascii_uppercase();
        u.replace_range(8..9, &d);
    }
    u
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    Listening,
    /// Verbonden, script draait
    Running,
    /// Gepauzeerd op (bestand, regel 1-gebaseerd)
    Break(PathBuf, usize),
}

/// Extra instellingen van een breakpoint.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BpOpts {
    /// alleen pauzeren als deze expressie waar is (leeg = altijd)
    pub condition: String,
    /// pas pauzeren vanaf de zoveelste keer (0 of 1 = meteen)
    pub hits: u32,
}

impl BpOpts {
    pub fn is_empty(&self) -> bool {
        self.condition.trim().is_empty() && self.hits <= 1
    }
}

/// Argumenten voor Xdebug `breakpoint_set`.
pub fn xdebug_bp_args(uri: &str, line: usize, o: &BpOpts) -> String {
    let cond = o.condition.trim();
    let mut a = format!("-t {} -f {} -n {line}", if cond.is_empty() { "line" } else { "conditional" }, Debugger::quote(uri));
    if o.hits > 1 {
        a.push_str(&format!(" -h {} -o >=", o.hits));
    }
    if !cond.is_empty() {
        a.push_str(&format!(" -- {}", b64_encode(cond.as_bytes())));
    }
    a
}

pub enum Event {
    Notice(String, bool),
    Output(String),
    Paused,
    Ended,
}

enum Incoming {
    Conn(TcpStream),
    Packet(u64, Xml),
    Closed(u64),
    ListenError(String),
}

#[derive(Clone)]
enum Cmd {
    Init,
    Continue,
    Stack,
    Context(usize),
    Property(String),
    Eval(String),
    Watch(String),
    HoverEval(String),
    BpSet(String, usize),
    Other,
}

pub struct Debugger {
    pub maps: Vec<PathMap>,
    pub port: u16,
    pub allow_remote: bool,
    pub state: State,
    pub stack: Vec<Frame>,
    pub frame: usize,
    pub vars: Vec<Var>,
    pub output: Vec<String>,
    /// laatste evaluaties (expressie, resultaat)
    pub evals: Vec<(String, Result<Var, String>)>,
    /// hover: (expressie, waarde)
    pub hover: Option<(String, Option<Var>)>,
    pub stop_at_first_line: bool,
    /// voorwaarden en aantallen per breakpoint: (pad-sleutel, regel 1-gebaseerd)
    pub bp_opts: HashMap<(String, usize), BpOpts>,
    /// watch-expressies; worden bij elke pauze en framewissel opnieuw geëvalueerd
    pub watches: Vec<String>,
    pub watch_vals: HashMap<String, Result<Var, String>>,
    stop_flag: Option<Arc<AtomicBool>>,
    tx: Sender<Incoming>,
    rx: Receiver<Incoming>,
    conn: Option<TcpStream>,
    conn_id: u64,
    next_tid: u64,
    pending: HashMap<u64, Cmd>,
    /// (lokaal pad-sleutel, regel) → breakpoint-id bij Xdebug
    bp_ids: HashMap<(String, usize), String>,
    pub connected_once: bool,
    pub(crate) repaint: Repaint,
    /// actieve Node.js- of browsersessie (Chrome DevTools Protocol), zie `cdp.rs`
    pub(crate) node: Option<crate::cdp::NodeConn>,
    /// actieve Python-sessie (debugpy, Debug Adapter Protocol), zie `dap.rs`
    pub(crate) py: Option<crate::dap::PyConn>,
    /// waar JavaScript-bestanden lokaal staan (project en webmap)
    pub js_roots: crate::sourcemap::Roots,
}

pub fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

impl Debugger {
    pub fn new(repaint: Repaint) -> Self {
        let (tx, rx) = channel();
        Debugger {
            maps: Vec::new(),
            port: 9003,
            allow_remote: false,
            state: State::Off,
            stack: Vec::new(),
            frame: 0,
            vars: Vec::new(),
            output: Vec::new(),
            evals: Vec::new(),
            hover: None,
            stop_at_first_line: false,
            bp_opts: HashMap::new(),
            watches: Vec::new(),
            watch_vals: HashMap::new(),
            stop_flag: None,
            tx,
            rx,
            conn: None,
            conn_id: 0,
            next_tid: 1,
            pending: HashMap::new(),
            bp_ids: HashMap::new(),
            connected_once: false,
            repaint,
            node: None,
            py: None,
            js_roots: Default::default(),
        }
    }

    pub fn listening(&self) -> bool {
        self.stop_flag.is_some()
    }

    pub fn session(&self) -> bool {
        self.conn.is_some() || self.node.is_some() || self.py.is_some()
    }

    pub fn paused(&self) -> bool {
        matches!(self.state, State::Break(..))
    }

    /// Begin met luisteren naar Xdebug-verbindingen.
    pub fn listen(&mut self) -> Result<(), String> {
        if self.listening() {
            return Ok(());
        }
        let host = if self.allow_remote { "0.0.0.0" } else { "127.0.0.1" };
        let l = TcpListener::bind((host, self.port)).map_err(|e| format!("poort {} niet beschikbaar: {e}", self.port))?;
        l.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let tx = self.tx.clone();
        let rp = self.repaint.clone();
        thread::spawn(move || {
            while !st.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let _ = tx.send(Incoming::Conn(s));
                        rp();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(80));
                    }
                    Err(e) => {
                        let _ = tx.send(Incoming::ListenError(e.to_string()));
                        rp();
                        break;
                    }
                }
            }
        });
        self.stop_flag = Some(stop);
        if self.state == State::Off {
            self.state = State::Listening;
        }
        Ok(())
    }

    pub fn stop_listening(&mut self) {
        if let Some(f) = self.stop_flag.take() {
            f.store(true, Ordering::Relaxed);
        }
        if self.conn.is_none() {
            self.state = State::Off;
        }
    }

    fn send(&mut self, cmd: &str, args: &str, kind: Cmd) {
        let tid = self.next_tid;
        self.next_tid += 1;
        let line = if args.is_empty() { format!("{cmd} -i {tid}\0") } else { format!("{cmd} -i {tid} {args}\0") };
        if let Some(c) = &mut self.conn {
            if c.write_all(line.as_bytes()).is_err() {
                self.end_session();
                return;
            }
        }
        self.pending.insert(tid, kind);
    }

    fn quote(s: &str) -> String {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }

    // ─────────── Bediening ───────────

    pub fn resume(&mut self) {
        if self.py.is_some() {
            return if self.paused() { self.py_step("continue") };
        }
        if self.node.is_some() {
            return if self.paused() { self.node_cmd("Debugger.resume") };
        }
        if self.paused() {
            self.state = State::Running;
            self.send("run", "", Cmd::Continue);
        }
    }
    pub fn step_over(&mut self) {
        if self.py.is_some() {
            return if self.paused() { self.py_step("next") };
        }
        if self.node.is_some() {
            return if self.paused() { self.node_cmd("Debugger.stepOver") };
        }
        if self.paused() {
            self.state = State::Running;
            self.send("step_over", "", Cmd::Continue);
        }
    }
    pub fn step_into(&mut self) {
        if self.py.is_some() {
            return if self.paused() { self.py_step("stepIn") };
        }
        if self.node.is_some() {
            return if self.paused() { self.node_cmd("Debugger.stepInto") };
        }
        if self.paused() {
            self.state = State::Running;
            self.send("step_into", "", Cmd::Continue);
        }
    }
    pub fn step_out(&mut self) {
        if self.py.is_some() {
            return if self.paused() { self.py_step("stepOut") };
        }
        if self.node.is_some() {
            return if self.paused() { self.node_cmd("Debugger.stepOut") };
        }
        if self.paused() {
            self.state = State::Running;
            self.send("step_out", "", Cmd::Continue);
        }
    }
    /// Script afbreken.
    pub fn stop(&mut self) {
        if self.py.is_some() {
            return self.py_stop();
        }
        if self.node.is_some() {
            // verbinding sluiten; het Node-proces zelf wordt door de terminal gestopt
            self.node_end();
            return;
        }
        if self.session() {
            self.send("stop", "", Cmd::Other);
            // Xdebug sluit de verbinding zelf; zeker weten:
            if let Some(c) = &self.conn {
                let _ = c.shutdown(std::net::Shutdown::Write);
            }
            self.end_session();
        }
    }

    pub fn select_frame(&mut self, level: usize) {
        if self.paused() && level < self.stack.len() {
            self.frame = level;
            self.vars.clear();
            if self.py.is_some() {
                self.py_load_scopes(level);
                return self.refresh_watches();
            }
            if self.node.is_some() {
                return self.node_load_scopes(level);
            }
            self.send("context_get", &format!("-d {level} -c 0"), Cmd::Context(level));
            self.refresh_watches();
        }
    }

    pub fn opts_for(&self, path: &Path, line: usize) -> BpOpts {
        self.bp_opts.get(&(key(path), line)).cloned().unwrap_or_default()
    }

    /// Breakpoint opnieuw zetten na het wijzigen van de voorwaarde of het aantal.
    pub fn update_breakpoint(&mut self, path: &Path, line: usize) {
        self.remove_breakpoint(path, line);
        self.set_breakpoint(path, line);
    }

    /// Alle watches opnieuw evalueren (alleen als het script gepauzeerd is).
    pub fn refresh_watches(&mut self) {
        if !self.paused() {
            return;
        }
        for w in self.watches.clone() {
            if w.trim().is_empty() {
                continue;
            }
            if self.py.is_some() {
                self.py_eval(&w, "watch");
            } else if self.node.is_some() {
                self.node_watch(&w);
            } else {
                let args = format!("-- {}", b64_encode(w.as_bytes()));
                self.send("eval", &args, Cmd::Watch(w));
            }
        }
    }

    /// Kinderen van een array/object ophalen.
    pub fn expand(&mut self, fullname: &str) {
        if self.paused() {
            if self.py.is_some() {
                return self.py_expand(fullname);
            }
            if self.node.is_some() {
                return self.node_expand(fullname);
            }
            let args = format!("-d {} -n {}", self.frame, Self::quote(fullname));
            self.send("property_get", &args, Cmd::Property(fullname.to_string()));
        }
    }

    pub fn eval(&mut self, expr: &str) {
        if self.paused() && !expr.trim().is_empty() {
            if self.py.is_some() {
                return self.py_eval(expr, "repl");
            }
            if self.node.is_some() {
                return self.node_eval(expr, false);
            }
            let args = format!("-- {}", b64_encode(expr.as_bytes()));
            self.send("eval", &args, Cmd::Eval(expr.to_string()));
        }
    }

    /// Waarde van een variabele onder de muis (bijv. `$user`).
    pub fn hover_eval(&mut self, name: &str) {
        if self.paused() && self.hover.as_ref().map(|h| h.0 != name).unwrap_or(true) {
            self.hover = Some((name.to_string(), None));
            if self.py.is_some() {
                return self.py_eval(name, "hover");
            }
            if self.node.is_some() {
                return self.node_eval(name, true);
            }
            let args = format!("-d {} -n {}", self.frame, Self::quote(name));
            self.send("property_get", &args, Cmd::HoverEval(name.to_string()));
        }
    }

    pub fn set_breakpoint(&mut self, path: &Path, line: usize) {
        if self.py.is_some() {
            return self.py_set_breakpoint(path, line);
        }
        if self.node.is_some() {
            return self.node_set_breakpoint(path, line);
        }
        if !self.session() {
            return;
        }
        let uri = to_remote(&self.maps, path);
        let args = xdebug_bp_args(&uri, line, &self.opts_for(path, line));
        self.send("breakpoint_set", &args, Cmd::BpSet(key(path), line));
    }

    pub fn remove_breakpoint(&mut self, path: &Path, line: usize) {
        if self.py.is_some() {
            return self.py_remove_breakpoint(path, line);
        }
        if self.node.is_some() {
            return self.node_remove_breakpoint(path, line);
        }
        if let Some(id) = self.bp_ids.remove(&(key(path), line)) {
            self.send("breakpoint_remove", &format!("-d {id}"), Cmd::Other);
        }
    }

    fn end_session(&mut self) {
        if let Some(c) = self.conn.take() {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
        self.pending.clear();
        self.bp_ids.clear();
        self.stack.clear();
        self.vars.clear();
        self.hover = None;
        self.state = if self.listening() { State::Listening } else { State::Off };
    }

    /// Verwerkt binnenkomende berichten. `breakpoints` = alle breakpoints (pad, regel 1-gebaseerd),
    /// die bij een nieuwe verbinding worden doorgegeven.
    pub fn poll(&mut self, breakpoints: &[(PathBuf, usize)]) -> Vec<Event> {
        let mut out = Vec::new();
        self.node_poll(breakpoints, &mut out);
        self.py_poll(breakpoints, &mut out);
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Incoming::ListenError(e) => {
                    self.stop_flag = None;
                    out.push(Event::Notice(format!("Debugger luistert niet meer: {e}"), true));
                }
                Incoming::Conn(s) => {
                    if self.conn.is_some() {
                        // al een sessie: nieuwe verbinding weigeren (Xdebug gaat dan gewoon door)
                        drop(s);
                        continue;
                    }
                    self.conn_id += 1;
                    let id = self.conn_id;
                    let Ok(reader) = s.try_clone() else { continue };
                    let tx = self.tx.clone();
                    let rp = self.repaint.clone();
                    thread::spawn(move || read_packets(reader, id, tx, rp));
                    self.conn = Some(s);
                    self.connected_once = true;
                    self.state = State::Running;
                    self.pending.insert(0, Cmd::Init);
                    self.output.clear();
                    self.evals.clear();
                    let _ = breakpoints;
                }
                Incoming::Closed(id) => {
                    if id == self.conn_id && self.conn.is_some() {
                        self.end_session();
                        out.push(Event::Ended);
                    }
                }
                Incoming::Packet(id, x) => {
                    if id != self.conn_id {
                        continue;
                    }
                    self.handle(x, breakpoints, &mut out);
                }
            }
        }
        out
    }

    fn handle(&mut self, x: Xml, breakpoints: &[(PathBuf, usize)], out: &mut Vec<Event>) {
        match x.name.as_str() {
            "init" => {
                let file = x.attr("fileuri").unwrap_or("").to_string();
                let local = to_local(&self.maps, &file);
                out.push(Event::Notice(
                    format!("Xdebug verbonden: {}", local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(file)),
                    false,
                ));
                self.pending.remove(&0);
                self.send("feature_set", "-n max_depth -v 1", Cmd::Other);
                self.send("feature_set", "-n max_children -v 200", Cmd::Other);
                self.send("feature_set", "-n max_data -v 4096", Cmd::Other);
                self.send("stdout", "-c 1", Cmd::Other);
                for (p, l) in breakpoints {
                    self.set_breakpoint(p, *l);
                }
                if self.stop_at_first_line {
                    self.send("step_into", "", Cmd::Continue);
                } else {
                    self.send("run", "", Cmd::Continue);
                }
            }
            "stream" => {
                let t = if x.attr("encoding") == Some("base64") {
                    String::from_utf8_lossy(&b64_decode(&x.text)).into_owned()
                } else {
                    x.text.clone()
                };
                self.output.push(t.clone());
                out.push(Event::Output(t));
            }
            "response" => {
                let tid: u64 = x.attr("transaction_id").and_then(|t| t.parse().ok()).unwrap_or(0);
                let cmd = self.pending.remove(&tid).unwrap_or(Cmd::Other);
                let err = x.child("error").map(|e| {
                    e.child("message").map(|m| m.text.clone()).unwrap_or_else(|| format!("fout {}", e.attr("code").unwrap_or("?")))
                });
                match cmd {
                    Cmd::Continue => {
                        match x.attr("status") {
                            Some("break") => {
                                let (f, l) = x
                                    .child("message")
                                    .map(|m| {
                                        (
                                            m.attr("filename").unwrap_or("").to_string(),
                                            m.attr("lineno").and_then(|n| n.parse().ok()).unwrap_or(1),
                                        )
                                    })
                                    .unwrap_or_default();
                                let path = to_local(&self.maps, &f);
                                self.state = State::Break(path, l.max(1));
                                self.frame = 0;
                                self.hover = None;
                                self.send("stack_get", "", Cmd::Stack);
                                self.send("context_get", "-d 0 -c 0", Cmd::Context(0));
                                self.refresh_watches();
                                out.push(Event::Paused);
                            }
                            Some("stopping") | Some("stopped") => {
                                // script is klaar: sessie netjes afsluiten
                                self.send("stop", "", Cmd::Other);
                                self.end_session();
                                out.push(Event::Ended);
                            }
                            _ => {}
                        }
                        if let Some(e) = err {
                            out.push(Event::Notice(format!("Debugger: {e}"), true));
                        }
                    }
                    Cmd::Stack => {
                        self.stack = x
                            .children
                            .iter()
                            .filter(|c| c.name == "stack")
                            .map(|s| Frame {
                                level: s.attr("level").and_then(|n| n.parse().ok()).unwrap_or(0),
                                file: to_local(&self.maps, s.attr("filename").unwrap_or("")),
                                line: s.attr("lineno").and_then(|n| n.parse().ok()).unwrap_or(1),
                                func: s.attr("where").unwrap_or("").to_string(),
                            })
                            .collect();
                    }
                    Cmd::Context(level) => {
                        if level == self.frame {
                            self.vars = x.children.iter().filter(|c| c.name == "property").map(parse_var).collect();
                        }
                    }
                    Cmd::Property(full) => {
                        if let Some(p) = x.child("property") {
                            let v = parse_var(p);
                            replace_children(&mut self.vars, &full, v.children);
                        } else if let Some(e) = err {
                            out.push(Event::Notice(format!("Debugger: {e}"), true));
                        }
                    }
                    Cmd::HoverEval(name) => {
                        let v = x.child("property").map(parse_var);
                        if self.hover.as_ref().map(|h| h.0 == name).unwrap_or(false) {
                            self.hover = Some((name, v));
                        }
                    }
                    Cmd::Eval(expr) => {
                        let r = match (x.child("property"), err) {
                            (Some(p), _) => Ok(parse_var(p)),
                            (None, Some(e)) => Err(e),
                            (None, None) => Err("geen resultaat".into()),
                        };
                        self.evals.push((expr, r));
                        if self.evals.len() > 50 {
                            let _ = self.evals.remove(0);
                        }
                    }
                    Cmd::Watch(expr) => {
                        let r = match (x.child("property"), err) {
                            (Some(p), _) => Ok(parse_var(p)),
                            (None, Some(e)) => Err(e),
                            (None, None) => Err("geen resultaat".into()),
                        };
                        self.watch_vals.insert(expr, r);
                    }
                    Cmd::BpSet(k, line) => match (x.attr("id"), err) {
                        (Some(id), _) => {
                            self.bp_ids.insert((k, line), id.to_string());
                        }
                        (None, Some(e)) => out.push(Event::Notice(format!("Breakpoint op regel {line}: {e}"), true)),
                        _ => {}
                    },
                    Cmd::Init | Cmd::Other => {}
                }
            }
            _ => {}
        }
    }
}

impl Drop for Debugger {
    fn drop(&mut self) {
        if let Some(c) = &mut self.conn {
            let _ = c.write_all(b"detach -i 999999\0");
        }
        self.stop_listening();
    }
}

pub(crate) fn replace_children(vars: &mut [Var], full: &str, children: Vec<Var>) -> bool {
    for v in vars.iter_mut() {
        if v.fullname == full {
            v.children = children;
            return true;
        }
        if replace_children(&mut v.children, full, children.clone()) {
            return true;
        }
    }
    false
}

/// Leest `lengte\0xml\0`-pakketten tot de verbinding sluit.
fn read_packets(mut s: TcpStream, id: u64, tx: Sender<Incoming>, rp: Repaint) {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        // volledige pakketten uit de buffer halen
        loop {
            let Some(z) = buf.iter().position(|&b| b == 0) else {
                // een lengte is hooguit een paar cijfers: zonder \0 is dit geen DBGp
                if buf.len() > 64 {
                    let _ = tx.send(Incoming::Closed(id));
                    rp();
                    return;
                }
                break;
            };
            let len: usize = match std::str::from_utf8(&buf[..z]).ok().and_then(|t| t.trim().parse().ok()) {
                Some(l) if l <= MAX_PACKET => l,
                Some(_) => {
                    // onzinnige lengte: verbinding sluiten in plaats van eindeloos bufferen
                    let _ = tx.send(Incoming::Closed(id));
                    rp();
                    return;
                }
                None => {
                    buf.drain(..=z);
                    continue;
                }
            };
            if buf.len() < z + 1 + len + 1 {
                break;
            }
            let xml = String::from_utf8_lossy(&buf[z + 1..z + 1 + len]).into_owned();
            buf.drain(..z + 1 + len + 1);
            if let Some(x) = parse_xml(&xml) {
                if tx.send(Incoming::Packet(id, x)).is_err() {
                    return;
                }
                rp();
            }
        }
        match s.read(&mut chunk) {
            Ok(0) | Err(_) => {
                let _ = tx.send(Incoming::Closed(id));
                rp();
                return;
            }
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

/// Opdracht om een PHP-script met Xdebug te debuggen.
pub fn php_debug_command(php: &str, file: &Path, port: u16) -> String {
    format!(
        "{php} -dxdebug.mode=debug -dxdebug.start_with_request=yes -dxdebug.client_host=127.0.0.1 -dxdebug.client_port={port} \"{}\"",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Een vijandige lengte of diepe nesting sluit de verbinding in plaats van te crashen.
    #[test]
    fn hostile_packets() {
        for payload in [b"18446744073709551615\0".to_vec(), b"999999999999\0<x/>\0".to_vec(), vec![b'1'; 200]] {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = l.local_addr().unwrap();
            let mut c = TcpStream::connect(addr).unwrap();
            let (s, _) = l.accept().unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let h = thread::spawn(move || read_packets(s, 1, tx, Arc::new(|| {})));
            c.write_all(&payload).unwrap();
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Incoming::Closed(1)) => {}
                _ => panic!("verbinding niet gesloten"),
            }
            drop(c);
            h.join().unwrap();
        }
        let deep = "<a>".repeat(100_000) + &"</a>".repeat(100_000);
        assert!(parse_xml(&deep).is_none());
        assert!(parse_xml(&("<a>".repeat(10) + &"</a>".repeat(10))).is_some());
    }

    #[test]
    fn xml() {
        let s = r#"<?xml version="1.0" encoding="iso-8859-1"?>
<response xmlns="urn:debugger_protocol_v1" xmlns:xdebug="https://xdebug.org/dbgp/xdebug" command="run" transaction_id="7" status="break" reason="ok"><xdebug:message filename="file:///C:/p/a.php" lineno="12"></xdebug:message></response>"#;
        let x = parse_xml(s).unwrap();
        assert_eq!(x.name, "response");
        assert_eq!(x.attr("status"), Some("break"));
        let m = x.child("message").unwrap();
        assert_eq!(m.attr("lineno"), Some("12"));

        let s = r#"<response command="context_get"><property name="$a" fullname="$a" type="string" size="5" encoding="base64"><![CDATA[aGFsbG8=]]></property><property name="$n" fullname="$n" type="int"><![CDATA[42]]></property><property name="$arr" fullname="$arr" type="array" children="1" numchildren="2"><property name="0" fullname="$arr[0]" type="int"><![CDATA[1]]></property><property name="k" fullname="$arr[&quot;k&quot;]" type="null"></property></property><property name="$o" fullname="$o" type="object" classname="App\User" children="1" numchildren="3"/></response>"#;
        let x = parse_xml(s).unwrap();
        let vars: Vec<Var> = x.children.iter().map(parse_var).collect();
        assert_eq!(vars[0].value, "hallo");
        assert_eq!(vars[0].summary(), "\"hallo\"");
        assert_eq!(vars[1].summary(), "42");
        assert_eq!(vars[2].summary(), "array(2)");
        assert_eq!(vars[2].children[1].fullname, "$arr[\"k\"]");
        assert_eq!(vars[2].children[1].summary(), "null");
        assert_eq!(vars[3].summary(), "App\\User");
        assert!(vars[3].has_children);
    }

    #[test]
    fn base64() {
        for s in ["", "a", "ab", "abc", "hallo wereld", "€ü"] {
            assert_eq!(String::from_utf8(b64_decode(&b64_encode(s.as_bytes()))).unwrap(), s);
        }
        assert_eq!(b64_encode(b"$x + 1"), "JHggKyAx");
    }

    #[test]
    #[cfg(windows)] // Windows-paden
    fn mapping() {
        let maps = vec![PathMap { remote: "/var/www/html".into(), local: r"C:\proj\site".into() }];
        assert_eq!(to_local(&maps, "file:///var/www/html/src/a.php"), PathBuf::from(r"C:\proj\site\src\a.php"));
        assert_eq!(to_remote(&maps, Path::new(r"C:\Proj\Site\src\a.php")), "file:///var/www/html/src/a.php");
        // zonder koppeling: gewoon het lokale pad
        assert_eq!(to_local(&[], "file:///C:/p/a%20b.php"), PathBuf::from(r"C:\p\a b.php"));
        assert_eq!(to_remote(&[], Path::new(r"C:\p\a b.php")), "file:///C:/p/a%20b.php");
    }

    /// Echte PHP met Xdebug. Draai met: `SUOS_PHP=php cargo test real_xdebug -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_xdebug() {
        let php = std::env::var("SUOS_PHP").expect("zet SUOS_PHP (pad naar php met Xdebug)");
        let dir = std::env::temp_dir().join(format!("suos_xdbg_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.php");
        std::fs::write(&file, "<?php\n$x = 5;\n$lijst = ['a' => 1, 'b' => 'twee'];\necho $x + 1;\n").unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.port = 39_500 + (std::process::id() % 400) as u16;
        d.listen().unwrap();
        let cmd = php_debug_command(&php, &file, d.port);
        let mut child = std::process::Command::new("cmd").args(["/C", &cmd]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let bps = vec![(file.clone(), 4usize)];
        let t = std::time::Instant::now();
        while !(d.paused() && !d.vars.is_empty()) && t.elapsed() < Duration::from_secs(15) {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(20));
        }
        assert!(d.connected_once, "Xdebug maakte geen verbinding — is de extensie geladen? (php -v)");
        assert_eq!(d.state, State::Break(file.clone(), 4), "niet gestopt op het breakpoint");
        let x = d.vars.iter().find(|v| v.name == "$x").expect("$x ontbreekt");
        assert_eq!(x.summary(), "5");
        d.expand("$lijst");
        d.eval("$x * 10");
        let t = std::time::Instant::now();
        while (d.evals.is_empty() || d.vars.iter().find(|v| v.name == "$lijst").map(|v| v.children.is_empty()).unwrap_or(true))
            && t.elapsed() < Duration::from_secs(5)
        {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(20));
        }
        println!("variabelen: {:?}", d.vars.iter().map(|v| (v.name.clone(), v.summary())).collect::<Vec<_>>());
        assert_eq!(d.evals[0].1.as_ref().unwrap().summary(), "50");
        let lijst = d.vars.iter().find(|v| v.name == "$lijst").unwrap();
        assert_eq!(lijst.children.len(), 2);
        d.resume();
        let t = std::time::Instant::now();
        while d.session() && t.elapsed() < Duration::from_secs(10) {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!d.session(), "sessie niet beëindigd");
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Simuleert Xdebug: verbindt met de debugger en speelt een korte sessie af.
    #[test]
    fn bp_args() {
        let plain = xdebug_bp_args("file:///c:/a.php", 7, &BpOpts::default());
        assert_eq!(plain, "-t line -f \"file:///c:/a.php\" -n 7");
        let o = BpOpts { condition: " $i == 3 ".into(), hits: 0 };
        assert!(!o.is_empty());
        assert_eq!(xdebug_bp_args("f", 1, &o), format!("-t conditional -f \"f\" -n 1 -- {}", b64_encode(b"$i == 3")));
        let h = BpOpts { condition: String::new(), hits: 5 };
        assert_eq!(xdebug_bp_args("f", 1, &h), "-t line -f \"f\" -n 1 -h 5 -o >=");
        assert!(BpOpts { condition: "  ".into(), hits: 1 }.is_empty());
    }

    #[test]
    fn fake_xdebug_session() {
        let mut d = Debugger::new(Arc::new(|| {}));
        d.port = 39_003 + (std::process::id() % 1000) as u16;
        d.listen().unwrap();
        let port = d.port;
        let file = std::env::temp_dir().join("suos_dbg_test.php");
        let uri = path_to_uri(&file);
        let uri2 = uri.clone();
        let fake = thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let send = |s: &mut TcpStream, xml: &str| {
                let _ = s.write_all(format!("{}\0{}\0", xml.len(), xml).as_bytes());
            };
            send(&mut s, &format!(r#"<?xml version="1.0"?><init xmlns="urn:debugger_protocol_v1" fileuri="{uri2}" language="PHP" protocol_version="1.0"/>"#));
            let mut buf = Vec::new();
            let mut cmds: Vec<String> = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                while let Some(z) = buf.iter().position(|&b| b == 0) {
                    let c = String::from_utf8_lossy(&buf[..z]).into_owned();
                    buf.drain(..=z);
                    let name = c.split_whitespace().next().unwrap_or("").to_string();
                    let tid = c.split_whitespace().skip_while(|w| *w != "-i").nth(1).unwrap_or("0").to_string();
                    cmds.push(c.clone());
                    let resp = match name.as_str() {
                        "breakpoint_set" => format!(r#"<response command="breakpoint_set" transaction_id="{tid}" id="1001"/>"#),
                        "run" if !cmds.iter().any(|c| c.starts_with("stack_get")) => format!(
                            r#"<response command="run" transaction_id="{tid}" status="break" reason="ok"><xdebug:message filename="{uri2}" lineno="3"/></response>"#
                        ),
                        "run" => format!(r#"<response command="run" transaction_id="{tid}" status="stopping" reason="ok"/>"#),
                        "stack_get" => format!(
                            r#"<response command="stack_get" transaction_id="{tid}"><stack where="{{main}}" level="0" type="file" filename="{uri2}" lineno="3"/></response>"#
                        ),
                        "context_get" => format!(
                            r#"<response command="context_get" transaction_id="{tid}"><property name="$x" fullname="$x" type="int"><![CDATA[5]]></property><property name="$a" fullname="$a" type="array" children="1" numchildren="1"></property></response>"#
                        ),
                        "property_get" => format!(
                            r#"<response command="property_get" transaction_id="{tid}"><property name="$a" fullname="$a" type="array" children="1" numchildren="1"><property name="0" fullname="$a[0]" type="string" encoding="base64"><![CDATA[aGk=]]></property></property></response>"#
                        ),
                        "eval" => format!(
                            r#"<response command="eval" transaction_id="{tid}"><property type="int"><![CDATA[6]]></property></response>"#
                        ),
                        "stop" => break,
                        _ => format!(r#"<response command="{name}" transaction_id="{tid}" success="1"/>"#),
                    };
                    send(&mut s, &resp);
                }
            }
            cmds
        });
        let bps = vec![(file.clone(), 3usize)];
        d.bp_opts.insert((key(&file), 3), BpOpts { condition: "$x > 1".into(), hits: 2 });
        d.watches = vec!["$x * 2".into()];
        let wait = |d: &mut Debugger, cond: &dyn Fn(&Debugger) -> bool| {
            let t = std::time::Instant::now();
            while !cond(d) && t.elapsed() < Duration::from_secs(5) {
                d.poll(&bps);
                thread::sleep(Duration::from_millis(10));
            }
            assert!(cond(d), "time-out");
        };
        wait(&mut d, &|d| d.paused() && d.vars.len() == 2 && !d.stack.is_empty());
        assert_eq!(d.state, State::Break(file.clone(), 3));
        assert_eq!(d.vars[0].summary(), "5");
        wait(&mut d, &|d| d.watch_vals.contains_key("$x * 2"));
        assert_eq!(d.watch_vals["$x * 2"].as_ref().unwrap().summary(), "6");
        d.expand("$a");
        wait(&mut d, &|d| !d.vars[1].children.is_empty());
        assert_eq!(d.vars[1].children[0].summary(), "\"hi\"");
        d.eval("$x + 1");
        wait(&mut d, &|d| !d.evals.is_empty());
        assert_eq!(d.evals[0].1.as_ref().unwrap().summary(), "6");
        d.resume();
        wait(&mut d, &|d| !d.session());
        let cmds = fake.join().unwrap();
        let bp = cmds.iter().find(|c| c.starts_with("breakpoint_set")).expect("geen breakpoint_set");
        assert!(bp.contains("-t conditional") && bp.contains("-n 3") && bp.contains("-h 2 -o >="), "{bp}");
        assert!(bp.ends_with(&format!("-- {}", b64_encode(b"$x > 1"))), "{bp}");
        assert!(cmds.iter().any(|c| c.starts_with("eval") && c.contains("JHggKyAx")));
        d.stop_listening();
    }
}
