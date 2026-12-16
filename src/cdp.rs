//! Node.js-debugger via het Chrome DevTools Protocol (de inspector van Node).
//! Node draait met `--inspect-brk=127.0.0.1:<poort>`; SuosStorm haalt de
//! WebSocket-URL op via `http://127.0.0.1:<poort>/json/list` en praat daarna
//! JSON-berichten (`{id, method, params}`) over die WebSocket.
//!
//! De sessiegegevens (state, stack, vars, …) staan in `debug::Debugger`, zodat de
//! UI voor PHP en Node hetzelfde is.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::debug::{replace_children, BpOpts, Debugger, Event, Frame, State, Var};
use crate::sourcemap::{self, SourceMap};
use crate::terminal::Repaint;

pub enum NodeIn {
    Connected,
    Msg(Value),
    Closed(String),
}

enum Req {
    Scope { gen: u64, frame: usize, order: usize },
    Props { gen: u64, target: String },
    Eval { gen: u64, expr: String },
    Watch { gen: u64, expr: String },
    Hover { gen: u64, name: String },
    BpSet { key: String, line: usize },
    Other,
}

/// Een geladen source map van een script.
pub struct Loaded {
    /// URL van het gegenereerde script
    pub url: String,
    pub map: SourceMap,
    /// lokale paden van `map.sources`
    pub sources: Vec<PathBuf>,
}

type MapMsg = (String, String, Result<SourceMap, String>, String);

pub struct NodeConn {
    out: Sender<String>,
    inc: Receiver<NodeIn>,
    stop: Arc<AtomicBool>,
    next_id: i64,
    pending: HashMap<i64, Req>,
    /// scriptId → url
    scripts: HashMap<String, String>,
    /// per frame: (callFrameId, [(scopetype, objectId)], this-object)
    frames: Vec<(String, Vec<(String, String)>, Option<Value>)>,
    /// variabelen per scope-volgorde, tot alle scopes binnen zijn
    scope_parts: Vec<Option<Vec<Var>>>,
    bp_ids: HashMap<(String, usize), Vec<String>>,
    pub connected: bool,
    first_pause: bool,
    gen: u64,
    /// browser (Chrome/Edge) in plaats van Node
    pub browser: bool,
    /// scriptId → source map
    maps: HashMap<String, Arc<Loaded>>,
    loading: std::collections::HashSet<String>,
    map_tx: Sender<MapMsg>,
    map_rx: Receiver<MapMsg>,
    /// gepauzeerd vóór een script met source map: wachten tot de map er is
    wait_resume: Option<(String, Instant)>,
    /// breakpoints van de laatste `poll` (voor maps die later binnenkomen)
    bps: Vec<(PathBuf, usize)>,
}

impl Drop for NodeConn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Vrije TCP-poort op 127.0.0.1.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(9229)
}

pub fn node_debug_command(node: &str, file: &Path, port: u16) -> String {
    format!("{node} --inspect-brk=127.0.0.1:{port} {}", crate::terminal::quote(&file.display().to_string()))
}

/// Eenvoudige HTTP GET (zonder extra crates) voor `/json/list`.
fn http_get(port: u16, path: &str) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").ok()?;
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf);
    let txt = String::from_utf8_lossy(&buf).into_owned();
    let body = txt.split_once("\r\n\r\n")?.1;
    Some(body.to_string())
}

fn ws_url(port: u16) -> Option<String> {
    let body = http_get(port, "/json/list")?;
    let v: Value = serde_json::from_str(body.trim()).ok()?;
    let list = v.as_array()?;
    let url = |t: &Value| t.get("webSocketDebuggerUrl")?.as_str().map(String::from);
    // browser: het tabblad (page), niet een service worker of extensie
    list.iter()
        .filter(|t| matches!(t.get("type").and_then(|x| x.as_str()), Some("page") | Some("node")))
        .find_map(url)
        .or_else(|| list.iter().find_map(url))
}

/// Chrome, Edge of Chromium op dit systeem.
pub fn find_browser() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut c = Vec::new();
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                let b = PathBuf::from(base);
                c.push(b.join("Google\\Chrome\\Application\\chrome.exe"));
                c.push(b.join("Microsoft\\Edge\\Application\\msedge.exe"));
                c.push(b.join("Chromium\\Application\\chrome.exe"));
                c.push(b.join("BraveSoftware\\Brave-Browser\\Application\\brave.exe"));
            }
        }
        c.into_iter().find(|p| p.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "brave-browser"]
            .iter()
            .find_map(|n| crate::lsp::find_program(n))
    }
}

/// Eigen browserprofiel, alleen voor deze gebruiker. Op Linux is /tmp gedeeld: daar
/// zou een andere gebruiker de map vooraf kunnen aanmaken en cookies meelezen, dus
/// gebruiken we ~/.cache en eisen we rechten 0700.
fn browser_profile_dir() -> Result<PathBuf, String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let base = std::env::temp_dir();
    let profile = base.join("suosstorm-browser");
    std::fs::create_dir_all(&profile).map_err(|e| format!("{}: {e}", profile.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::symlink_metadata(&profile).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("{} is een snelkoppeling; browserprofiel niet gebruikt", profile.display()));
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::MetadataExt;
            // /proc/self is van de gebruiker van dit proces
            if let Ok(me) = std::fs::metadata("/proc/self") {
                if meta.uid() != me.uid() {
                    return Err(format!("{} is van een andere gebruiker; browserprofiel niet gebruikt", profile.display()));
                }
            }
        }
        std::fs::set_permissions(&profile, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    Ok(profile)
}

/// Start de browser met een eigen profiel en de debugpoort open.
pub fn launch_browser(exe: &Path, port: u16, url: &str) -> Result<std::process::Child, String> {
    let profile = browser_profile_dir()?;
    std::process::Command::new(exe)
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .arg(url)
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))
}

/// Verbindingsthread: zoekt de inspector (met herhaalpogingen), verbindt via
/// WebSocket en pompt berichten heen en weer.
fn run_conn(port: u16, wait: Duration, out_rx: Receiver<String>, tx: Sender<NodeIn>, stop: Arc<AtomicBool>, rp: Repaint) {
    let start = Instant::now();
    let url = loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if let Some(u) = ws_url(port) {
            break u;
        }
        if start.elapsed() > wait {
            let _ = tx.send(NodeIn::Closed(format!("geen Node-inspector gevonden op poort {port}")));
            rp();
            return;
        }
        thread::sleep(Duration::from_millis(150));
    };
    let addr = url.trim_start_matches("ws://").split('/').next().unwrap_or("127.0.0.1:9229").to_string();
    let stream = match TcpStream::connect(&addr) {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(NodeIn::Closed(format!("verbinden mislukt: {e}")));
            rp();
            return;
        }
    };
    let (mut ws, _) = match tungstenite::client(url.as_str(), stream) {
        Ok(x) => x,
        Err(e) => {
            let _ = tx.send(NodeIn::Closed(format!("WebSocket mislukt: {e}")));
            rp();
            return;
        }
    };
    let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(30)));
    let _ = tx.send(NodeIn::Connected);
    rp();
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            let _ = ws.flush();
            return;
        }
        // uitgaand
        loop {
            match out_rx.try_recv() {
                Ok(m) => {
                    if ws.send(tungstenite::Message::text(m)).is_err() {
                        let _ = tx.send(NodeIn::Closed("verbinding verbroken".into()));
                        rp();
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
            }
        }
        // inkomend
        match ws.read() {
            Ok(tungstenite::Message::Text(t)) => {
                if let Ok(v) = serde_json::from_str::<Value>(t.as_str()) {
                    if tx.send(NodeIn::Msg(v)).is_err() {
                        return;
                    }
                    rp();
                }
            }
            Ok(tungstenite::Message::Close(_)) => {
                let _ = tx.send(NodeIn::Closed(String::new()));
                rp();
                return;
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => {
                let _ = tx.send(NodeIn::Closed(String::new()));
                rp();
                return;
            }
        }
    }
}

// ───────────────────────────── RemoteObject → Var ─────────────────────────────

fn remote_to_var(name: &str, o: &Value) -> Var {
    let typ = o.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let sub = o.get("subtype").and_then(|t| t.as_str()).unwrap_or("");
    let desc = o.get("description").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let oid = o.get("objectId").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let mut v = Var { name: name.to_string(), fullname: oid.clone(), ..Default::default() };
    match (typ, sub) {
        ("string", _) => {
            v.typ = "string".into();
            v.value = o.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string();
        }
        ("number", _) => {
            let d = o.get("value").map(|x| x.to_string()).unwrap_or(desc.clone());
            v.typ = if d.contains('.') || d.contains('e') || d == "NaN" || d.contains("Infinity") { "float" } else { "int" }.into();
            v.value = if desc.is_empty() { d } else { desc.clone() };
        }
        ("bigint", _) => {
            v.typ = "int".into();
            v.value = desc.clone();
        }
        ("boolean", _) => {
            v.typ = "bool".into();
            v.value = if o.get("value").and_then(|x| x.as_bool()).unwrap_or(false) { "1".into() } else { String::new() };
        }
        ("undefined", _) => {
            v.typ = "undefined".into();
            v.value = "undefined".into();
        }
        ("object", "null") => {
            v.typ = "null".into();
        }
        ("function", _) => {
            v.typ = "function".into();
            let first = desc.lines().next().unwrap_or("").to_string();
            v.value = if first.len() > 80 { format!("{}…", &first[..first.char_indices().nth(80).map(|x| x.0).unwrap_or(first.len())]) } else { first };
            v.has_children = false;
        }
        ("symbol", _) => {
            v.typ = "symbol".into();
            v.value = desc.clone();
        }
        _ => {
            // object, array, map, …
            v.typ = "object".into();
            v.class = if desc.is_empty() { "Object".into() } else { desc.clone() };
            v.has_children = !oid.is_empty();
            v.numchildren = usize::MAX; // onbekend; kinderen worden opgehaald bij uitklappen
        }
    }
    v
}

fn props_to_vars(res: &Value) -> Vec<Var> {
    res.get("result")
        .and_then(|r| r.as_array())
        .map(|a| {
            a.iter()
                .filter(|p| p.get("isOwn").and_then(|b| b.as_bool()).unwrap_or(true))
                .filter_map(|p| {
                    let name = p.get("name")?.as_str()?;
                    if name == "__proto__" {
                        return None;
                    }
                    match p.get("value") {
                        Some(val) => Some(remote_to_var(name, val)),
                        None => {
                            // getter zonder waarde
                            let mut v = Var { name: name.to_string(), typ: "accessor".into(), value: "(getter)".into(), ..Default::default() };
                            v.has_children = false;
                            Some(v)
                        }
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Regex (JavaScript) die de script-URL van een lokaal bestand matcht, zowel als
/// `file:///C:/…` als als `C:\…`, met hoofdletterongevoelige stationsletter.
enum ReqKind {
    Watch,
    Other,
}

/// CDP-voorwaarde voor een breakpoint. Een minimum aantal keer wordt met een teller in
/// `globalThis.__suosHits[id]` nagebootst; die telt alleen als de voorwaarde waar is.
pub fn node_condition(o: &BpOpts, id: &str) -> String {
    let c = o.condition.trim();
    if o.hits <= 1 {
        return c.to_string();
    }
    let id = serde_json::to_string(id).unwrap_or_default();
    let cnt = format!(
        "((globalThis.__suosHits = globalThis.__suosHits || {{}})[{id}] = (globalThis.__suosHits[{id}] || 0) + 1) >= {}",
        o.hits
    );
    if c.is_empty() {
        cnt
    } else {
        format!("({c}) && {cnt}")
    }
}

pub fn url_regex(path: &Path) -> String {
    fn esc(s: &str) -> String {
        let mut o = String::new();
        for c in s.chars() {
            if "\\^$.|?*+()[]{}/".contains(c) {
                o.push('\\');
            }
            o.push(c);
        }
        o
    }
    let p = path.to_string_lossy().replace('\\', "/");
    let (drive, rest) = if p.len() > 2 && p.as_bytes()[1] == b':' {
        let d = p[..1].to_string();
        (Some(d), p[2..].to_string())
    } else {
        (None, p.clone())
    };
    let enc_rest: String = rest.split('/').map(|seg| seg.replace(' ', "%20")).collect::<Vec<_>>().join("/");
    match drive {
        Some(d) => {
            let dc = format!("[{}{}]", d.to_ascii_lowercase(), d.to_ascii_uppercase());
            let file_url = format!("^file:///{dc}:{}$", esc(&enc_rest));
            let win = format!("^{dc}:{}$", esc(&rest.replace('/', "\\")));
            format!("{file_url}|{win}")
        }
        None => format!("^file://{}$|^{}$", esc(&enc_rest), esc(&rest)),
    }
}

/// Laadt een source map op een eigen draad.
fn load_map(tx: Sender<MapMsg>, rp: Repaint, script_id: String, script_url: String, map_url: String) {
    thread::spawn(move || {
        let (base, res) = match sourcemap::map_ref(&script_url, &map_url) {
            Some(sourcemap::MapRef::Inline(t)) => (script_url.clone(), SourceMap::parse(&t)),
            Some(sourcemap::MapRef::Url(u)) => (u.clone(), sourcemap::fetch(&u).and_then(|t| SourceMap::parse(&t))),
            None => (script_url.clone(), Err("geen source map".into())),
        };
        let _ = tx.send((script_id, script_url, res, base));
        rp();
    });
}

// ───────────────────────────── Debugger-integratie ─────────────────────────────

impl NodeConn {
    fn send(&mut self, method: &str, params: Value, req: Req) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        let _ = self.out.send(json!({"id": id, "method": method, "params": params}).to_string());
        self.pending.insert(id, req);
        id
    }
}

impl Debugger {
    pub fn is_node(&self) -> bool {
        self.node.is_some()
    }

    /// Verbindt met de Node-inspector op `port` (wacht maximaal `wait` tot die er is).
    pub fn attach_node(&mut self, port: u16, wait: Duration) {
        if self.session() {
            return;
        }
        let (out_tx, out_rx) = channel();
        let (tx, rx) = channel();
        let (map_tx, map_rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let rp = self.repaint.clone();
        thread::spawn(move || run_conn(port, wait, out_rx, tx, st, rp));
        self.node = Some(NodeConn {
            out: out_tx,
            inc: rx,
            stop,
            next_id: 1,
            pending: HashMap::new(),
            scripts: HashMap::new(),
            frames: Vec::new(),
            scope_parts: Vec::new(),
            bp_ids: HashMap::new(),
            connected: false,
            first_pause: true,
            gen: 0,
            browser: false,
            maps: HashMap::new(),
            loading: Default::default(),
            map_tx,
            map_rx,
            wait_resume: None,
            bps: Vec::new(),
        });
        self.output.clear();
        self.evals.clear();
        self.state = State::Running;
    }

    /// Verbindt met een browser (Chrome/Edge) met `--remote-debugging-port`.
    pub fn attach_browser(&mut self, port: u16, wait: Duration) {
        self.attach_node(port, wait);
        if let Some(n) = &mut self.node {
            n.browser = true;
            n.first_pause = false;
        }
    }

    pub fn is_browser(&self) -> bool {
        self.node.as_ref().map(|n| n.browser).unwrap_or(false)
    }


    pub(crate) fn node_cmd(&mut self, method: &str) {
        if let Some(n) = &mut self.node {
            n.send(method, json!({}), Req::Other);
        }
        self.state = State::Running;
    }

    pub(crate) fn node_end(&mut self) {
        self.node = None;
        self.stack.clear();
        self.vars.clear();
        self.hover = None;
        self.state = if self.listening() { State::Listening } else { State::Off };
    }

    pub(crate) fn node_set_breakpoint(&mut self, path: &Path, line: usize) {
        let web_re = self.js_roots.http_regex(path);
        let Some(n) = &mut self.node else { return };
        if !n.connected {
            return; // wordt bij verbinden alsnog gezet
        }
        let k = key(path);
        let o = self.bp_opts.get(&(k.clone(), line)).cloned().unwrap_or_default();
        let cond = node_condition(&o, &format!("{k}:{line}:{}", n.next_id));
        // via source maps: op de gegenereerde plek(ken)
        let mut mapped = false;
        let maps: Vec<Arc<Loaded>> = n.maps.values().cloned().collect();
        for m in maps {
            for (si, src) in m.sources.iter().enumerate() {
                if key(src) != k {
                    continue;
                }
                mapped = true;
                for (gl, gc) in m.map.generated(si, line.saturating_sub(1)) {
                    let mut params = json!({"lineNumber": gl, "columnNumber": gc, "url": m.url});
                    if !cond.is_empty() {
                        params["condition"] = json!(cond);
                    }
                    n.send("Debugger.setBreakpointByUrl", params, Req::BpSet { key: k.clone(), line });
                }
            }
        }
        if mapped {
            return;
        }
        let mut re = url_regex(path);
        if let Some(w) = web_re {
            re = format!("{re}|{w}");
        }
        let mut params = json!({"lineNumber": line.saturating_sub(1), "urlRegex": re, "columnNumber": 0});
        if !cond.is_empty() {
            params["condition"] = json!(cond);
        }
        n.send("Debugger.setBreakpointByUrl", params, Req::BpSet { key: k, line });
    }

    pub(crate) fn node_remove_breakpoint(&mut self, path: &Path, line: usize) {
        let Some(n) = &mut self.node else { return };
        for id in n.bp_ids.remove(&(key(path), line)).unwrap_or_default() {
            n.send("Debugger.removeBreakpoint", json!({"breakpointId": id}), Req::Other);
        }
    }

    /// Een source map is binnen: breakpoints in de originele bestanden zetten en zo nodig
    /// het wachtende script laten doorlopen.
    fn node_map_loaded(&mut self, msg: MapMsg, out: &mut Vec<Event>) {
        let (sid, url, res, base) = msg;
        let roots = self.js_roots.clone();
        let Some(n) = &mut self.node else { return };
        n.loading.remove(&sid);
        match res {
            Ok(map) => {
                let sources = map.sources.iter().map(|s| roots.to_local(&sourcemap::join_url(&base, s))).collect();
                n.maps.insert(sid.clone(), Arc::new(Loaded { url, map, sources }));
                let bps = n.bps.clone();
                // alleen de breakpoints van bestanden in deze map (opnieuw) zetten
                let srcs: Vec<String> = n.maps[&sid].sources.iter().map(|p| key(p)).collect();
                for (p, l) in bps {
                    if srcs.contains(&key(&p)) {
                        self.node_remove_breakpoint(&p, l);
                        self.node_set_breakpoint(&p, l);
                    }
                }
            }
            Err(e) => out.push(Event::Notice(format!("Source map van {url}: {e}"), false)),
        }
        let Some(n) = &mut self.node else { return };
        if n.wait_resume.as_ref().map(|w| w.0 == sid).unwrap_or(false) {
            n.wait_resume = None;
            n.send("Debugger.resume", json!({}), Req::Other);
        }
    }

    /// Variabelen van frame `level` ophalen (alle scopes behalve global).
    pub(crate) fn node_load_scopes(&mut self, level: usize) {
        let Some(n) = &mut self.node else { return };
        let Some((_, scopes, this)) = n.frames.get(level).cloned() else { return };
        self.vars.clear();
        let gen = n.gen;
        let mut order = 0;
        let mut parts: Vec<Option<Vec<Var>>> = Vec::new();
        for (typ, oid) in scopes.iter() {
            if typ == "global" {
                continue;
            }
            parts.push(None);
            n.send(
                "Runtime.getProperties",
                json!({"objectId": oid, "ownProperties": true, "generatePreview": false}),
                Req::Scope { gen, frame: level, order },
            );
            order += 1;
        }
        // `this` (als het een object is) als extra onderdeel
        if let Some(t) = this.filter(|t| t.get("type").and_then(|x| x.as_str()) == Some("object") && t.get("objectId").is_some()) {
            parts.push(Some(vec![remote_to_var("this", &t)]));
        }
        n.scope_parts = parts;
        if n.scope_parts.iter().all(|p| p.is_some()) {
            self.vars = n.scope_parts.iter().flatten().flatten().cloned().collect();
        }
    }

    pub(crate) fn node_expand(&mut self, object_id: &str) {
        let Some(n) = &mut self.node else { return };
        if object_id.is_empty() {
            return;
        }
        let gen = n.gen;
        n.send(
            "Runtime.getProperties",
            json!({"objectId": object_id, "ownProperties": true, "generatePreview": false}),
            Req::Props { gen, target: object_id.to_string() },
        );
    }

    pub(crate) fn node_watch(&mut self, expr: &str) {
        let frame = self.frame;
        let Some(n) = &mut self.node else { return };
        let Some((cfid, _, _)) = n.frames.get(frame).cloned() else { return };
        let gen = n.gen;
        n.send(
            "Debugger.evaluateOnCallFrame",
            json!({"callFrameId": cfid, "expression": expr, "silent": true}),
            Req::Watch { gen, expr: expr.to_string() },
        );
    }

    pub(crate) fn node_eval(&mut self, expr: &str, hover: bool) {
        let frame = self.frame;
        let Some(n) = &mut self.node else { return };
        let Some((cfid, _, _)) = n.frames.get(frame).cloned() else { return };
        let gen = n.gen;
        let req = if hover { Req::Hover { gen, name: expr.to_string() } } else { Req::Eval { gen, expr: expr.to_string() } };
        n.send(
            "Debugger.evaluateOnCallFrame",
            json!({"callFrameId": cfid, "expression": expr, "silent": true, "throwOnSideEffect": hover}),
            req,
        );
    }

    /// Verwerkt berichten van Node.
    pub(crate) fn node_poll(&mut self, breakpoints: &[(PathBuf, usize)], out: &mut Vec<Event>) {
        if let Some(n) = &mut self.node {
            if n.bps.as_slice() != breakpoints {
                n.bps = breakpoints.to_vec();
            }
            // niet eindeloos wachten op een source map
            if n.wait_resume.as_ref().map(|w| w.1.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
                n.wait_resume = None;
                n.send("Debugger.resume", json!({}), Req::Other);
            }
        }
        while let Some(m) = self.node.as_ref().and_then(|n| n.map_rx.try_recv().ok()) {
            self.node_map_loaded(m, out);
        }
        loop {
            let Some(n) = &mut self.node else { return };
            let m = match n.inc.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => NodeIn::Closed(String::new()),
            };
            match m {
                NodeIn::Connected => {
                    n.connected = true;
                    self.connected_once = true;
                    n.send("Runtime.enable", json!({}), Req::Other);
                    n.send("Debugger.enable", json!({}), Req::Other);
                    n.send("Debugger.setBlackboxPatterns", json!({"patterns": ["^node:internal"]}), Req::Other);
                    // pauzeren vóór scripts met een source map, zodat breakpoints in .ts e.d. op tijd staan
                    n.send(
                        "Debugger.setInstrumentationBreakpoint",
                        json!({"instrumentation": "beforeScriptWithSourceMapExecution"}),
                        Req::Other,
                    );
                    let what = if n.browser { "Browser" } else { "Node" };
                    for (p, l) in breakpoints {
                        let (p, l) = (p.clone(), *l);
                        self.node_set_breakpoint(&p, l);
                    }
                    if let Some(n) = &mut self.node {
                        n.send("Runtime.runIfWaitingForDebugger", json!({}), Req::Other);
                    }
                    out.push(Event::Notice(format!("{what}-debugger verbonden"), false));
                }
                NodeIn::Closed(reason) => {
                    let was = n.connected;
                    self.node_end();
                    if !reason.is_empty() {
                        out.push(Event::Notice(format!("Node-debugger: {reason}"), !was));
                    }
                    out.push(Event::Ended);
                    return;
                }
                NodeIn::Msg(v) => self.node_msg(v, out),
            }
        }
    }

    fn node_msg(&mut self, v: Value, out: &mut Vec<Event>) {
        let Some(n) = &mut self.node else { return };
        if let Some(id) = v.get("id").and_then(|i| i.as_i64()) {
            let Some(req) = n.pending.remove(&id) else { return };
            let req_kind = if matches!(req, Req::Watch { .. }) { ReqKind::Watch } else { ReqKind::Other };
            let res = v.get("result").cloned().unwrap_or(Value::Null);
            let err = v.pointer("/error/message").and_then(|m| m.as_str()).map(String::from);
            match req {
                Req::Scope { gen, frame, order } => {
                    if gen != n.gen || frame != self.frame {
                        return;
                    }
                    if let Some(slot) = n.scope_parts.get_mut(order) {
                        *slot = Some(props_to_vars(&res));
                    }
                    if n.scope_parts.iter().all(|p| p.is_some()) {
                        self.vars = n.scope_parts.iter().flatten().flatten().cloned().collect();
                    }
                }
                Req::Props { gen, target } => {
                    if gen == n.gen {
                        let kids = props_to_vars(&res);
                        replace_children(&mut self.vars, &target, kids);
                    }
                }
                Req::Eval { gen, expr } | Req::Watch { gen, expr } if gen == n.gen => {
                    let watch = matches!(req_kind, ReqKind::Watch);
                    let r = if let Some(ex) = res.get("exceptionDetails") {
                        Err(ex
                            .pointer("/exception/description")
                            .and_then(|d| d.as_str())
                            .or_else(|| ex.get("text").and_then(|d| d.as_str()))
                            .unwrap_or("fout")
                            .lines()
                            .next()
                            .unwrap_or("fout")
                            .to_string())
                    } else if let Some(e) = err {
                        Err(e)
                    } else {
                        Ok(remote_to_var(&expr, res.get("result").unwrap_or(&Value::Null)))
                    };
                    if watch {
                        self.watch_vals.insert(expr, r);
                    } else {
                        self.evals.push((expr, r));
                        if self.evals.len() > 50 {
                            let _ = self.evals.remove(0);
                        }
                    }
                }
                Req::Eval { .. } | Req::Watch { .. } => {}
                Req::Hover { gen, name } => {
                    if gen != n.gen || res.get("exceptionDetails").is_some() {
                        return;
                    }
                    if let Some(r) = res.get("result") {
                        if self.hover.as_ref().map(|h| h.0 == name).unwrap_or(false) {
                            let mut var = remote_to_var(&name, r);
                            var.children.clear();
                            self.hover = Some((name, Some(var)));
                        }
                    }
                }
                Req::BpSet { key, line } => match (res.get("breakpointId").and_then(|b| b.as_str()), err) {
                    (Some(id), _) => {
                        n.bp_ids.entry((key, line)).or_default().push(id.to_string());
                    }
                    (None, Some(e)) => out.push(Event::Notice(format!("Breakpoint op regel {line}: {e}"), true)),
                    _ => {}
                },
                Req::Other => {
                    if let Some(e) = err {
                        out.push(Event::Notice(format!("Node-debugger: {e}"), true));
                    }
                }
            }
            return;
        }
        let method = v.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let p = v.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "Debugger.scriptParsed" => {
                if let (Some(id), Some(url)) = (p.get("scriptId").and_then(|x| x.as_str()), p.get("url").and_then(|x| x.as_str())) {
                    n.scripts.insert(id.to_string(), url.to_string());
                    let map = p.get("sourceMapURL").and_then(|x| x.as_str()).unwrap_or("");
                    if !map.is_empty() && !url.starts_with("node:") && !url.contains("/node_modules/") && n.loading.insert(id.to_string()) {
                        load_map(n.map_tx.clone(), self.repaint.clone(), id.to_string(), url.to_string(), map.to_string());
                    }
                }
            }
            "Debugger.paused" => {
                let frames = p.get("callFrames").and_then(|f| f.as_array()).cloned().unwrap_or_default();
                let hit = p.get("hitBreakpoints").and_then(|h| h.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
                let reason = p.get("reason").and_then(|r| r.as_str()).unwrap_or("");
                if reason == "instrumentation" {
                    // vóór een script met source map: wachten tot die geladen is
                    let sid = p.pointer("/data/scriptId").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if n.loading.contains(&sid) {
                        n.wait_resume = Some((sid, Instant::now()));
                    } else {
                        n.send("Debugger.resume", json!({}), Req::Other);
                    }
                    return;
                }
                let first = std::mem::replace(&mut n.first_pause, false);
                // --inspect-brk stopt altijd op de eerste regel; alleen blijven staan als dat gevraagd is
                if first && !hit && (reason == "Break on start" || reason == "other") && !self.stop_at_first_line {
                    n.send("Debugger.resume", json!({}), Req::Other);
                    return;
                }
                n.gen += 1;
                n.frames.clear();
                let mut stack = Vec::new();
                let maps = n.maps.clone();
                for (i, f) in frames.iter().enumerate() {
                    let sid = f.pointer("/location/scriptId").and_then(|x| x.as_str()).unwrap_or("");
                    let url = f
                        .get("url")
                        .and_then(|x| x.as_str())
                        .filter(|u| !u.is_empty())
                        .map(String::from)
                        .or_else(|| n.scripts.get(sid).cloned())
                        .unwrap_or_default();
                    let gl = f.pointer("/location/lineNumber").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                    let gc = f.pointer("/location/columnNumber").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                    let func = f.get("functionName").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).unwrap_or("(anoniem)");
                    // via de source map naar het originele bestand
                    let (file, line) = match maps.get(sid).and_then(|m| m.map.original(gl, gc).and_then(|(s, l, _)| Some((m.sources.get(s)?.clone(), l + 1)))) {
                        Some(x) => x,
                        None => (self.js_roots.to_local(&url), gl + 1),
                    };
                    stack.push(Frame { level: i, file, line, func: func.to_string() });
                    let scopes = f
                        .get("scopeChain")
                        .and_then(|s| s.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| {
                                    Some((s.get("type")?.as_str()?.to_string(), s.pointer("/object/objectId")?.as_str()?.to_string()))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    n.frames.push((f.get("callFrameId").and_then(|x| x.as_str()).unwrap_or("").to_string(), scopes, f.get("this").cloned()));
                }
                let (file, line) = stack.first().map(|f| (f.file.clone(), f.line)).unwrap_or_default();
                self.stack = stack;
                self.frame = 0;
                self.hover = None;
                self.state = State::Break(file, line);
                self.node_load_scopes(0);
                self.refresh_watches();
                out.push(Event::Paused);
            }
            "Debugger.resumed" => {
                if self.paused() {
                    self.state = State::Running;
                }
            }
            "Runtime.consoleAPICalled" => {
                let args = p.get("args").and_then(|a| a.as_array()).cloned().unwrap_or_default();
                let line = args
                    .iter()
                    .map(|a| {
                        a.get("value")
                            .map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))
                            .or_else(|| a.get("description").and_then(|d| d.as_str()).map(String::from))
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                self.output.push(format!("{line}\n"));
            }
            "Runtime.exceptionThrown" => {
                let d = p.pointer("/exceptionDetails/exception/description").and_then(|d| d.as_str()).unwrap_or("Exception");
                self.output.push(format!("{d}\n"));
            }
            // Script klaar: Node wacht dan op het loskoppelen van de debugger.
            // (In de browser gebeurt dit bij elke paginawissel; dan blijft de sessie staan.)
            "Runtime.executionContextDestroyed" => {
                if n.browser {
                    if self.paused() {
                        self.state = State::Running;
                    }
                    return;
                }
                self.node_end();
                out.push(Event::Ended);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions() {
        assert_eq!(node_condition(&BpOpts::default(), "a"), "");
        assert_eq!(node_condition(&BpOpts { condition: " i > 2 ".into(), hits: 1 }, "a"), "i > 2");
        let h = node_condition(&BpOpts { condition: String::new(), hits: 3 }, "x:1");
        assert!(h.contains("[\"x:1\"]") && h.ends_with(">= 3"), "{h}");
        let both = node_condition(&BpOpts { condition: "i > 2".into(), hits: 3 }, "x");
        assert!(both.starts_with("(i > 2) && "), "{both}");
    }

    #[test]
    #[cfg(windows)] // Windows-paden
    fn regex_for_paths() {
        let r = url_regex(Path::new(r"C:\Pro jecten\app.v2\index.js"));
        assert_eq!(r, r"^file:///[cC]:\/Pro%20jecten\/app\.v2\/index\.js$|^[cC]:\\Pro jecten\\app\.v2\\index\.js$");
    }

    #[test]
    fn remote_objects() {
        let v = remote_to_var("x", &json!({"type": "number", "value": 42, "description": "42"}));
        assert_eq!((v.typ.as_str(), v.summary()), ("int", "42".to_string()));
        let v = remote_to_var("s", &json!({"type": "string", "value": "hoi"}));
        assert_eq!(v.summary(), "\"hoi\"");
        let v = remote_to_var("a", &json!({"type": "object", "subtype": "array", "className": "Array", "description": "Array(3)", "objectId": "1.2"}));
        assert_eq!(v.summary(), "Array(3)");
        assert!(v.has_children);
        assert_eq!(v.fullname, "1.2");
        let v = remote_to_var("n", &json!({"type": "object", "subtype": "null", "value": null}));
        assert_eq!(v.summary(), "null");
        let v = remote_to_var("u", &json!({"type": "undefined"}));
        assert_eq!(v.summary(), "undefined");
        let v = remote_to_var("b", &json!({"type": "boolean", "value": true}));
        assert_eq!(v.summary(), "true");
        let v = remote_to_var("f", &json!({"type": "function", "className": "Function", "description": "function som(a, b) {\n  return a + b;\n}", "objectId": "9"}));
        assert_eq!(v.summary(), "function som(a, b) {");
    }

    /// Echte Node: `cargo test real_node -- --ignored --nocapture` (Node moet in PATH staan).
    #[test]
    #[ignore]
    fn real_node() {
        let node = crate::lsp::find_program("node").expect("node niet gevonden");
        let dir = std::env::temp_dir().join(format!("suos_node_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("app.js");
        std::fs::write(
            &file,
            "const lijst = [1, 2, 3];\nfunction som(a, b) {\n  const totaal = a + b;\n  return totaal;\n}\nconst obj = { naam: 'test', diep: { x: 1 } };\nconsole.log(som(lijst[0], 41), obj.naam);\n",
        )
        .unwrap();
        let port = free_port();
        let mut child = std::process::Command::new(&node)
            .arg(format!("--inspect-brk=127.0.0.1:{port}"))
            .arg(&file)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.attach_node(port, Duration::from_secs(10));
        let bps = vec![(file.clone(), 4usize)]; // "return totaal;"
        let until = |d: &mut Debugger, what: &str, cond: &dyn Fn(&Debugger) -> bool| {
            let t = Instant::now();
            while !cond(d) && t.elapsed() < Duration::from_secs(15) {
                for e in d.poll(&bps) {
                    if let Event::Notice(m, _) = e {
                        println!("melding: {m}");
                    }
                }
                thread::sleep(Duration::from_millis(15));
            }
            assert!(cond(d), "time-out: {what}");
        };
        until(&mut d, "pauze op breakpoint", &|d| d.paused() && d.vars.iter().any(|v| v.name == "totaal"));
        println!("stack: {:?}", d.stack.iter().map(|f| format!("{}:{}", f.func, f.line)).collect::<Vec<_>>());
        println!("vars: {:?}", d.vars.iter().map(|v| (v.name.clone(), v.summary())).collect::<Vec<_>>());
        match &d.state {
            State::Break(p, l) => {
                assert_eq!(key(p), key(&file));
                assert_eq!(*l, 4);
            }
            s => panic!("verkeerde toestand {s:?}"),
        }
        assert_eq!(d.stack[0].func, "som");
        assert_eq!(d.vars.iter().find(|v| v.name == "totaal").unwrap().summary(), "42");
        assert_eq!(d.vars.iter().find(|v| v.name == "a").unwrap().summary(), "1");
        d.eval("totaal * 2");
        until(&mut d, "eval", &|d| !d.evals.is_empty());
        assert_eq!(d.evals[0].1.as_ref().unwrap().summary(), "84");
        d.hover_eval("b");
        until(&mut d, "hover", &|d| d.hover.as_ref().map(|h| h.1.is_some()).unwrap_or(false));
        assert_eq!(d.hover.as_ref().unwrap().1.as_ref().unwrap().summary(), "41");
        // frame 1 (hoofdscript): obj uitklappen
        d.select_frame(1);
        until(&mut d, "frame 1", &|d| d.vars.iter().any(|v| v.name == "lijst"));
        let lijst = d.vars.iter().find(|v| v.name == "lijst").unwrap().clone();
        assert_eq!(lijst.summary(), "Array(3)");
        d.expand(&lijst.fullname);
        until(&mut d, "uitklappen", &|d| d.vars.iter().find(|v| v.name == "lijst").map(|v| !v.children.is_empty()).unwrap_or(false));
        let kids = &d.vars.iter().find(|v| v.name == "lijst").unwrap().children;
        assert!(kids.iter().any(|k| k.name == "0" && k.summary() == "1"), "{kids:?}");
        d.step_over();
        // na `return totaal;` (regel 4) gaat "stap over" terug naar de aanroeper op regel 7
        until(&mut d, "stap", &|d| matches!(&d.state, State::Break(_, 7)) && d.stack.first().map(|f| f.line) == Some(7));
        d.resume();
        until(&mut d, "einde", &|d| !d.session());
        assert!(d.output.iter().any(|o| o.contains("42 test")), "{:?}", d.output);
        let t = Instant::now();
        while child.try_wait().unwrap().is_none() && t.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(50));
        }
        let ended = child.try_wait().unwrap().is_some();
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ended, "Node is na de sessie niet gestopt");
    }

    /// Source map (zoals tsc die maakt): breakpoint in het originele .ts-bestand,
    /// pauze wordt in het .ts-bestand getoond. Echte Node.js.
    #[test]
    #[ignore]
    fn real_node_source_map() {
        let node = crate::lsp::find_program("node").expect("node niet gevonden");
        let dir = std::env::temp_dir().join(format!("suos_node_map_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("dist")).unwrap();
        let ts = dir.join("src").join("app.ts");
        std::fs::write(&ts, "function groet(naam: string): string {\n  const tekst: string = \"Hallo \" + naam;\n  return tekst;\n}\nconsole.log(groet(\"wereld\"));\n").unwrap();
        let js = dir.join("dist").join("app.js");
        std::fs::write(&js, "\"use strict\";\nfunction groet(naam) {\n    const tekst = \"Hallo \" + naam;\n    return tekst;\n}\nconsole.log(groet(\"wereld\"));\n//# sourceMappingURL=app.js.map\n").unwrap();
        std::fs::write(dir.join("dist").join("app.js.map"), r#"{"version":3,"file":"app.js","sourceRoot":"","sources":["../src/app.ts"],"names":[],"mappings":";AAAA,SAAS,KAAK,CAAC,IAAY;IACzB,MAAM,KAAK,GAAW,QAAQ,GAAG,IAAI,CAAC;IACtC,OAAO,KAAK,CAAC;AACf,CAAC;AACD,OAAO,CAAC,GAAG,CAAC,KAAK,CAAC,QAAQ,CAAC,CAAC,CAAC"}"#).unwrap();
        let port = free_port();
        let mut child = std::process::Command::new(&node)
            .arg(format!("--inspect-brk=127.0.0.1:{port}"))
            .arg(&js)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.js_roots.project = Some(dir.clone());
        d.attach_node(port, Duration::from_secs(10));
        let bps = vec![(ts.clone(), 3usize)]; // "return tekst;" in app.ts
        let t = Instant::now();
        while !d.paused() && t.elapsed() < Duration::from_secs(15) {
            for e in d.poll(&bps) {
                if let Event::Notice(m, _) = e {
                    println!("melding: {m}");
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        let state = d.state.clone();
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&dir);
        match state {
            State::Break(p, l) => {
                assert_eq!(key(&p), key(&ts), "pauze moet in het .ts-bestand zijn");
                assert_eq!(l, 3);
            }
            s => panic!("geen pauze: {s:?}"),
        }
    }

    /// Browserdebuggen met een echte (headless) Chrome/Edge en een lokale pagina.
    #[test]
    #[ignore]
    fn real_browser() {
        let Some(exe) = find_browser() else {
            println!("geen browser gevonden; overgeslagen");
            return;
        };
        let dir = std::env::temp_dir().join(format!("suos_browser_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><script src=\"app.js\"></script>").unwrap();
        let js = dir.join("app.js");
        std::fs::write(&js, "let teller = 0;\nfunction tik() {\n  teller += 1;\n  document.title = 'tik ' + teller;\n}\nsetInterval(tik, 50);\n").unwrap();
        let port = free_port();
        let profile = dir.join("profiel");
        let url = crate::lsp::path_to_uri(&dir.join("index.html"));
        let mut child = std::process::Command::new(&exe)
            .arg("--headless=new")
            .arg(format!("--remote-debugging-port={port}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check", "--disable-gpu"])
            .arg(&url)
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.attach_browser(port, Duration::from_secs(20));
        let bps = vec![(js.clone(), 4usize)];
        let t = Instant::now();
        while !(d.paused() && d.vars.iter().any(|v| v.name == "teller" || !d.vars.is_empty())) && t.elapsed() < Duration::from_secs(25) {
            for e in d.poll(&bps) {
                if let Event::Notice(m, _) = e {
                    println!("melding: {m}");
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        let state = d.state.clone();
        let browser = d.is_browser();
        let func = d.stack.first().map(|f| f.func.clone());
        d.stop();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(browser);
        match state {
            State::Break(p, l) => {
                assert_eq!(key(&p), key(&js));
                assert_eq!(l, 4);
                assert_eq!(func.as_deref(), Some("tik"));
            }
            s => panic!("geen pauze: {s:?}"),
        }
    }

    /// Voorwaardelijk breakpoint met minimum aantal en een watch, met echte Node.js.
    #[test]
    #[ignore]
    fn real_node_conditions() {
        let node = crate::lsp::find_program("node").expect("node niet gevonden");
        let dir = std::env::temp_dir().join(format!("suos_nodec_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("lus.js");
        std::fs::write(&file, "let som = 0;\nfor (let i = 0; i < 10; i++) {\n  som += i;\n}\nconsole.log(som);\n").unwrap();
        let port = free_port();
        let mut child = std::process::Command::new(&node)
            .arg(format!("--inspect-brk=127.0.0.1:{port}"))
            .arg(&file)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        // oneven i, en dan de derde keer: i = 5
        d.bp_opts.insert((key(&file), 3), BpOpts { condition: "i % 2 === 1".into(), hits: 3 });
        d.watches = vec!["i * 10".into()];
        d.attach_node(port, Duration::from_secs(10));
        let bps = vec![(file.clone(), 3usize)];
        let t = Instant::now();
        while !(d.paused() && d.watch_vals.contains_key("i * 10")) && t.elapsed() < Duration::from_secs(15) {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(15));
        }
        // vanaf de derde keer pauzeert hij bij elke oneven i: 5, 7 en 9
        let mut seen = Vec::new();
        let t = Instant::now();
        while d.session() && t.elapsed() < Duration::from_secs(20) {
            d.poll(&bps);
            if d.paused() {
                if let Some(Ok(v)) = d.watch_vals.get("i * 10") {
                    seen.push(v.summary());
                    d.watch_vals.clear();
                    d.resume();
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(seen, vec!["50", "70", "90"]);
    }

    /// TypeScript zonder bronkaarten: Node haalt de types weg en de regels blijven gelijk.
    #[test]
    #[ignore]
    fn real_node_typescript() {
        let node = crate::lsp::find_program("node").expect("node niet gevonden");
        let dir = std::env::temp_dir().join(format!("suos_nodets_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("groet.ts");
        std::fs::write(
            &file,
            "interface P {\n  naam: string;\n}\nfunction groet(p: P): string {\n  const t: string = `hoi ${p.naam}`;\n  return t;\n}\nconsole.log(groet({ naam: 'x' }));\n",
        )
        .unwrap();
        let port = free_port();
        let mut child = std::process::Command::new(&node)
            .arg(format!("--inspect-brk=127.0.0.1:{port}"))
            .arg(&file)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.attach_node(port, Duration::from_secs(10));
        let bps = vec![(file.clone(), 6usize)]; // return t;
        let t = Instant::now();
        while !(d.paused() && d.vars.iter().any(|v| v.name == "t")) && t.elapsed() < Duration::from_secs(15) {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(15));
        }
        let state = d.state.clone();
        let tv = d.vars.iter().find(|v| v.name == "t").map(|v| v.summary());
        d.resume();
        let t = Instant::now();
        while d.session() && t.elapsed() < Duration::from_secs(5) {
            d.poll(&bps);
            thread::sleep(Duration::from_millis(15));
        }
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(state, State::Break(_, 6)), "{state:?}");
        assert_eq!(tv.as_deref(), Some("\"hoi x\""));
    }
}
