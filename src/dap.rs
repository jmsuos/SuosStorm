//! Python-debugger via het Debug Adapter Protocol (debugpy). Het script draait met
//! `python -m debugpy --listen 127.0.0.1:<poort> --wait-for-client script.py`;
//! SuosStorm maakt verbinding en praat DAP-berichten (`Content-Length` + JSON, zoals LSP).
//!
//! De sessiegegevens staan, net als bij PHP en Node, in `debug::Debugger`, zodat de UI
//! hetzelfde is. Elke publieke `Debugger`-methode geeft door aan een `py_*`-methode als
//! `Debugger::py` gezet is.

use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::debug::{key, replace_children, Debugger, Event, Frame, State, Var};
use crate::terminal::Repaint;

pub enum PyIn {
    Connected(TcpStream),
    Msg(Value),
    Closed(String),
}

enum Req {
    Stack { gen: u64 },
    Scopes { gen: u64, frame: usize },
    Vars { gen: u64, target: Option<String> },
    Eval { gen: u64, expr: String },
    Watch { gen: u64, expr: String },
    Hover { gen: u64, name: String },
    Bps { key: String },
    Other,
}

pub struct PyConn {
    write: Option<TcpStream>,
    inc: Receiver<PyIn>,
    stop: Arc<AtomicBool>,
    seq: i64,
    pending: HashMap<i64, Req>,
    thread: i64,
    /// frame-id's van de huidige stack
    frames: Vec<i64>,
    /// breakpoints per bestand (pad-sleutel → (pad, regels 1-gebaseerd))
    files: HashMap<String, (PathBuf, BTreeSet<usize>)>,
    pub connected: bool,
    configured: bool,
    gen: u64,
}

impl Drop for PyConn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = &self.write {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Opdracht om een script onder debugpy te starten.
pub fn python_debug_command(python: &str, file: &Path, port: u16) -> String {
    format!("{python} -X frozen_modules=off -m debugpy --listen 127.0.0.1:{port} --wait-for-client {}", crate::terminal::quote(&file.display().to_string()))
}

/// `python` (Windows: ook `py`), of None.
pub fn find_python() -> Option<String> {
    for p in ["python3", "python", "py"] {
        if crate::lsp::find_program(p).is_some() {
            // de Windows Store-snelkoppeling `python.exe` zonder Python telt niet
            let mut c = std::process::Command::new(p);
            c.arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
            }
            if c.status().map(|s| s.success()).unwrap_or(false) {
                return Some(p.to_string());
            }
        }
    }
    None
}

pub fn encode(v: &Value) -> Vec<u8> {
    let body = v.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Leest één DAP-bericht (None bij einde of fout).
pub fn read_msg(r: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let l = line.trim_end();
        if l.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some(v) = l.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    // een onzinnige lengte zou een enorme toewijzing (en afbreken) betekenen
    let mut buf = vec![0u8; len.filter(|&n| n <= 256 << 20)?];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn run_conn(port: u16, wait: Duration, tx: Sender<PyIn>, stop: Arc<AtomicBool>, rp: Repaint) {
    let start = Instant::now();
    let stream = loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)) {
            break s;
        }
        if start.elapsed() > wait {
            let _ = tx.send(PyIn::Closed(format!("geen debugpy gevonden op poort {port} (pip install debugpy)")));
            rp();
            return;
        }
        thread::sleep(Duration::from_millis(150));
    };
    let Ok(w) = stream.try_clone() else { return };
    let _ = tx.send(PyIn::Connected(w));
    rp();
    let mut r = BufReader::new(stream);
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match read_msg(&mut r) {
            Some(v) => {
                if tx.send(PyIn::Msg(v)).is_err() {
                    return;
                }
                rp();
            }
            None => {
                let _ = tx.send(PyIn::Closed(String::new()));
                rp();
                return;
            }
        }
    }
}

/// DAP-variabele → `Var`. `fullname` = variablesReference (voor uitklappen).
fn dap_var(v: &Value) -> Var {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let r = v.get("variablesReference").and_then(|x| x.as_i64()).unwrap_or(0);
    let n = v.get("namedVariables").and_then(|x| x.as_u64()).unwrap_or(0) + v.get("indexedVariables").and_then(|x| x.as_u64()).unwrap_or(0);
    // Python-waarden zijn al leesbaar (repr); de typenamen (str, list, dict, NoneType)
    // botsen niet met de PHP-opmaak in `Var::summary`
    Var {
        name: s("name"),
        fullname: if r > 0 { r.to_string() } else { String::new() },
        typ: s("type"),
        value: s("value"),
        has_children: r > 0,
        numchildren: n as usize,
        ..Default::default()
    }
}

fn dap_vars(res: &Value, top: bool) -> Vec<Var> {
    res.get("variables")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter(|v| {
                    let n = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    !(top && (n == "special variables" || n == "function variables")) && n != "__builtins__"
                })
                .map(dap_var)
                .collect()
        })
        .unwrap_or_default()
}

impl PyConn {
    fn send(&mut self, command: &str, args: Value, req: Req) -> i64 {
        let seq = self.seq;
        self.seq += 1;
        let msg = json!({"seq": seq, "type": "request", "command": command, "arguments": args});
        if let Some(w) = &mut self.write {
            let _ = w.write_all(&encode(&msg));
        }
        self.pending.insert(seq, req);
        seq
    }

    fn set_file_bps(&mut self, k: &str, opts: &HashMap<(String, usize), crate::debug::BpOpts>) {
        let Some((path, lines)) = self.files.get(k).cloned() else { return };
        let bps: Vec<Value> = lines
            .iter()
            .map(|&l| {
                let mut b = json!({"line": l});
                if let Some(o) = opts.get(&(k.to_string(), l)) {
                    if !o.condition.trim().is_empty() {
                        b["condition"] = json!(o.condition.trim());
                    }
                    if o.hits > 1 {
                        b["hitCondition"] = json!(format!(">= {}", o.hits));
                    }
                }
                b
            })
            .collect();
        self.send("setBreakpoints", json!({"source": {"path": path}, "breakpoints": bps}), Req::Bps { key: k.to_string() });
    }
}

impl Debugger {
    pub fn is_python(&self) -> bool {
        self.py.is_some()
    }

    /// Verbindt met debugpy op `port` (wacht maximaal `wait`).
    pub fn attach_python(&mut self, port: u16, wait: Duration) {
        if self.session() {
            return;
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let rp = self.repaint.clone();
        thread::spawn(move || run_conn(port, wait, tx, st, rp));
        self.py = Some(PyConn {
            write: None,
            inc: rx,
            stop,
            seq: 1,
            pending: HashMap::new(),
            thread: 0,
            frames: Vec::new(),
            files: HashMap::new(),
            connected: false,
            configured: false,
            gen: 0,
        });
        self.output.clear();
        self.evals.clear();
        self.state = State::Running;
    }

    pub(crate) fn py_step(&mut self, command: &str) {
        let Some(n) = &mut self.py else { return };
        let t = n.thread;
        n.send(command, json!({"threadId": t}), Req::Other);
        self.state = State::Running;
    }

    pub(crate) fn py_stop(&mut self) {
        if let Some(n) = &mut self.py {
            n.send("disconnect", json!({"terminateDebuggee": true}), Req::Other);
        }
        self.py_end();
    }

    pub(crate) fn py_end(&mut self) {
        self.py = None;
        self.stack.clear();
        self.vars.clear();
        self.hover = None;
        self.state = if self.listening() { State::Listening } else { State::Off };
    }

    pub(crate) fn py_set_breakpoint(&mut self, path: &Path, line: usize) {
        let opts = self.bp_opts.clone();
        let Some(n) = &mut self.py else { return };
        let k = key(path);
        n.files.entry(k.clone()).or_insert_with(|| (path.to_path_buf(), BTreeSet::new())).1.insert(line);
        if n.configured {
            n.set_file_bps(&k, &opts);
        }
    }

    pub(crate) fn py_remove_breakpoint(&mut self, path: &Path, line: usize) {
        let opts = self.bp_opts.clone();
        let Some(n) = &mut self.py else { return };
        let k = key(path);
        if let Some(f) = n.files.get_mut(&k) {
            f.1.remove(&line);
        }
        if n.configured {
            n.set_file_bps(&k, &opts);
        }
    }

    pub(crate) fn py_load_scopes(&mut self, level: usize) {
        let Some(n) = &mut self.py else { return };
        let Some(&fid) = n.frames.get(level) else { return };
        self.vars.clear();
        let gen = n.gen;
        n.send("scopes", json!({"frameId": fid}), Req::Scopes { gen, frame: level });
    }

    pub(crate) fn py_expand(&mut self, reference: &str) {
        let Some(n) = &mut self.py else { return };
        let Ok(r) = reference.parse::<i64>() else { return };
        let gen = n.gen;
        n.send("variables", json!({"variablesReference": r}), Req::Vars { gen, target: Some(reference.to_string()) });
    }

    pub(crate) fn py_eval(&mut self, expr: &str, kind: &str) {
        let frame = self.frame;
        let Some(n) = &mut self.py else { return };
        let Some(&fid) = n.frames.get(frame) else { return };
        let gen = n.gen;
        let req = match kind {
            "watch" => Req::Watch { gen, expr: expr.to_string() },
            "hover" => Req::Hover { gen, name: expr.to_string() },
            _ => Req::Eval { gen, expr: expr.to_string() },
        };
        n.send("evaluate", json!({"expression": expr, "frameId": fid, "context": kind}), req);
    }

    pub(crate) fn py_poll(&mut self, breakpoints: &[(PathBuf, usize)], out: &mut Vec<Event>) {
        loop {
            let Some(n) = &mut self.py else { return };
            let m = match n.inc.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => PyIn::Closed(String::new()),
            };
            match m {
                PyIn::Connected(w) => {
                    n.write = Some(w);
                    n.connected = true;
                    self.connected_once = true;
                    for (p, l) in breakpoints {
                        n.files.entry(key(p)).or_insert_with(|| (p.clone(), BTreeSet::new())).1.insert(*l);
                    }
                    n.send(
                        "initialize",
                        json!({"clientID": "suosstorm", "clientName": "SuosStorm", "adapterID": "debugpy", "pathFormat": "path",
                               "linesStartAt1": true, "columnsStartAt1": true, "supportsVariableType": true}),
                        Req::Other,
                    );
                    n.send("attach", json!({"justMyCode": true, "redirectOutput": false}), Req::Other);
                    out.push(Event::Notice("Python-debugger verbonden".into(), false));
                }
                PyIn::Closed(reason) => {
                    let was = n.connected;
                    self.py_end();
                    if !reason.is_empty() {
                        out.push(Event::Notice(format!("Python-debugger: {reason}"), !was));
                    }
                    out.push(Event::Ended);
                    return;
                }
                PyIn::Msg(v) => self.py_msg(v, out),
            }
        }
    }

    fn py_msg(&mut self, v: Value, out: &mut Vec<Event>) {
        let opts = self.bp_opts.clone();
        let Some(n) = &mut self.py else { return };
        let typ = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if typ == "response" {
            let Some(req) = v.get("request_seq").and_then(|s| s.as_i64()).and_then(|s| n.pending.remove(&s)) else { return };
            let ok = v.get("success").and_then(|s| s.as_bool()).unwrap_or(false);
            let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("fout").to_string();
            let body = v.get("body").cloned().unwrap_or(Value::Null);
            match req {
                Req::Stack { gen } if gen == n.gen && ok => {
                    let frames = body.get("stackFrames").and_then(|f| f.as_array()).cloned().unwrap_or_default();
                    n.frames = frames.iter().map(|f| f.get("id").and_then(|i| i.as_i64()).unwrap_or(0)).collect();
                    self.stack = frames
                        .iter()
                        .enumerate()
                        .map(|(i, f)| Frame {
                            level: i,
                            file: PathBuf::from(f.pointer("/source/path").and_then(|p| p.as_str()).unwrap_or("")),
                            line: f.get("line").and_then(|l| l.as_u64()).unwrap_or(1) as usize,
                            func: f.get("name").and_then(|x| x.as_str()).unwrap_or("?").to_string(),
                        })
                        .collect();
                    let (file, line) = self.stack.first().map(|f| (f.file.clone(), f.line)).unwrap_or_default();
                    self.frame = 0;
                    self.hover = None;
                    self.state = State::Break(file, line);
                    self.py_load_scopes(0);
                    self.refresh_watches();
                    out.push(Event::Paused);
                }
                Req::Scopes { gen, frame } if gen == n.gen && frame == self.frame && ok => {
                    let scopes = body.get("scopes").and_then(|s| s.as_array()).cloned().unwrap_or_default();
                    // alleen de lokale variabelen (op moduleniveau zijn dat ook de globale)
                    let s = scopes
                        .iter()
                        .find(|s| s.get("presentationHint").and_then(|h| h.as_str()) == Some("locals") || s.get("name").and_then(|h| h.as_str()) == Some("Locals"))
                        .or(scopes.first());
                    if let Some(r) = s.and_then(|s| s.get("variablesReference")).and_then(|r| r.as_i64()) {
                        n.send("variables", json!({"variablesReference": r}), Req::Vars { gen, target: None });
                    }
                }
                Req::Vars { gen, target } if gen == n.gen && ok => match target {
                    None => self.vars = dap_vars(&body, true),
                    Some(t) => {
                        replace_children(&mut self.vars, &t, dap_vars(&body, false));
                    }
                },
                Req::Eval { gen, expr } if gen == n.gen => {
                    self.evals.push((expr.clone(), eval_result(ok, &body, &msg, &expr)));
                    if self.evals.len() > 50 {
                        let _ = self.evals.remove(0);
                    }
                }
                Req::Watch { gen, expr } if gen == n.gen => {
                    let r = eval_result(ok, &body, &msg, &expr);
                    self.watch_vals.insert(expr, r);
                }
                Req::Hover { gen, name } if gen == n.gen && ok => {
                    if self.hover.as_ref().map(|h| h.0 == name).unwrap_or(false) {
                        let var = dap_var(&json!({"name": name, "value": body.get("result"), "type": body.get("type")}));
                        self.hover = Some((name, Some(var)));
                    }
                }
                Req::Bps { key } => {
                    if !ok {
                        out.push(Event::Notice(format!("Breakpoints: {msg}"), true));
                    } else if let Some(a) = body.get("breakpoints").and_then(|b| b.as_array()) {
                        for b in a.iter().filter(|b| b.get("verified").and_then(|x| x.as_bool()) == Some(false)) {
                            if let Some(m) = b.get("message").and_then(|m| m.as_str()) {
                                out.push(Event::Notice(format!("Breakpoint in {key}: {m}"), true));
                            }
                        }
                    }
                }
                Req::Other => {
                    if !ok && v.get("command").and_then(|c| c.as_str()) != Some("disconnect") {
                        out.push(Event::Notice(format!("Python-debugger: {msg}"), true));
                    }
                }
                _ => {}
            }
            return;
        }
        if typ != "event" {
            return;
        }
        let body = v.get("body").cloned().unwrap_or(Value::Null);
        match v.get("event").and_then(|e| e.as_str()).unwrap_or("") {
            "initialized" => {
                n.configured = true;
                let keys: Vec<String> = n.files.keys().cloned().collect();
                for k in keys {
                    n.set_file_bps(&k, &opts);
                }
                n.send("setExceptionBreakpoints", json!({"filters": ["uncaught"]}), Req::Other);
                n.send("configurationDone", json!({}), Req::Other);
            }
            "stopped" => {
                n.thread = body.get("threadId").and_then(|t| t.as_i64()).unwrap_or(n.thread);
                n.gen += 1;
                let (t, gen) = (n.thread, n.gen);
                n.send("stackTrace", json!({"threadId": t, "startFrame": 0, "levels": 60}), Req::Stack { gen });
                if body.get("reason").and_then(|r| r.as_str()) == Some("exception") {
                    let d = body.get("text").or(body.get("description")).and_then(|x| x.as_str()).unwrap_or("Exception");
                    out.push(Event::Notice(format!("Python: {d}"), true));
                }
            }
            "continued" => {
                if self.paused() {
                    self.state = State::Running;
                }
            }
            "output" => {
                let cat = body.get("category").and_then(|c| c.as_str()).unwrap_or("console");
                if cat != "telemetry" {
                    if let Some(t) = body.get("output").and_then(|o| o.as_str()) {
                        self.output.push(t.to_string());
                    }
                }
            }
            "terminated" => {
                self.py_end();
                out.push(Event::Ended);
            }
            _ => {}
        }
    }

}

/// Antwoord op `evaluate` → waarde of foutmelding (laatste regel van de traceback).
fn eval_result(ok: bool, body: &Value, msg: &str, expr: &str) -> Result<Var, String> {
    if !ok {
        return Err(msg.lines().last().unwrap_or("fout").to_string());
    }
    let mut var = dap_var(&json!({"name": expr, "value": body.get("result"), "type": body.get("type"), "variablesReference": body.get("variablesReference")}));
    var.name = expr.to_string();
    Ok(var)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn framing() {
        let v = json!({"seq": 1, "type": "event", "event": "initialized"});
        let mut data = encode(&v);
        data.extend(encode(&json!({"a": "ë"})));
        let mut r = BufReader::new(&data[..]);
        assert_eq!(read_msg(&mut r), Some(v));
        assert_eq!(read_msg(&mut r), Some(json!({"a": "ë"})));
        assert_eq!(read_msg(&mut r), None);
        let v = dap_var(&json!({"name": "x", "value": "'abc'", "type": "str", "variablesReference": 0}));
        assert_eq!((v.summary(), v.has_children), ("'abc'".to_string(), false));
        let v = dap_var(&json!({"name": "l", "value": "[1, 2]", "type": "list", "variablesReference": 7, "indexedVariables": 2}));
        assert_eq!((v.fullname.as_str(), v.numchildren, v.typ.as_str()), ("7", 2, "list"));
        assert_eq!(dap_var(&json!({"name": "b", "value": "True", "type": "bool"})).summary(), "True");
    }

    /// Een nagespeelde debugpy: initialize/attach, breakpoints, pauze, variabelen, eval, einde.
    #[test]
    fn fake_debugpy_session() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let script = std::env::temp_dir().join("suos_fake.py");
        let sp = script.display().to_string();
        let server = thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            // nooit eeuwig wachten: zonder antwoord van de client stopt de server (en `join`)
            s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            let mut w = s.try_clone().unwrap();
            let mut r = BufReader::new(s);
            let mut seq = 100;
            let mut log = Vec::new();
            let send = |w: &mut TcpStream, v: Value| {
                w.write_all(&encode(&v)).unwrap();
            };
            while let Some(m) = read_msg(&mut r) {
                let cmd = m["command"].as_str().unwrap_or("").to_string();
                log.push(cmd.clone());
                let rs = m["seq"].clone();
                seq += 1;
                let reply = |body: Value| json!({"seq": seq, "type": "response", "request_seq": rs, "success": true, "command": cmd, "body": body});
                match cmd.as_str() {
                    "initialize" => send(&mut w, reply(json!({"supportsConfigurationDoneRequest": true}))),
                    "attach" => {
                        send(&mut w, reply(json!({})));
                        send(&mut w, json!({"seq": 1, "type": "event", "event": "initialized"}));
                    }
                    "setBreakpoints" => {
                        assert_eq!(m["arguments"]["breakpoints"][0]["line"], 3);
                        assert_eq!(m["arguments"]["breakpoints"][0]["condition"], "x > 1");
                        send(&mut w, reply(json!({"breakpoints": [{"verified": true, "line": 3}]})));
                    }
                    "configurationDone" => {
                        send(&mut w, reply(json!({})));
                        send(&mut w, json!({"seq": 2, "type": "event", "event": "output", "body": {"category": "stdout", "output": "hallo\n"}}));
                        send(&mut w, json!({"seq": 3, "type": "event", "event": "stopped", "body": {"reason": "breakpoint", "threadId": 9}}));
                    }
                    "stackTrace" => {
                        assert_eq!(m["arguments"]["threadId"], 9);
                        send(&mut w, reply(json!({"stackFrames": [
                            {"id": 11, "name": "som", "line": 3, "column": 1, "source": {"path": sp}},
                            {"id": 12, "name": "<module>", "line": 5, "column": 1, "source": {"path": sp}}]})));
                    }
                    "scopes" => send(&mut w, reply(json!({"scopes": [{"name": "Locals", "presentationHint": "locals", "variablesReference": 20}, {"name": "Globals", "variablesReference": 21}]}))),
                    "variables" => {
                        let r = m["arguments"]["variablesReference"].as_i64().unwrap();
                        let vars = if r == 20 {
                            json!([{"name": "special variables", "value": "", "variablesReference": 30},
                                   {"name": "x", "value": "2", "type": "int", "variablesReference": 0},
                                   {"name": "lijst", "value": "[1, 2]", "type": "list", "variablesReference": 22, "indexedVariables": 2}])
                        } else {
                            json!([{"name": "0", "value": "1", "type": "int", "variablesReference": 0}, {"name": "1", "value": "2", "type": "int", "variablesReference": 0}])
                        };
                        send(&mut w, reply(json!({"variables": vars})));
                    }
                    "evaluate" => {
                        assert_eq!(m["arguments"]["frameId"], 11);
                        send(&mut w, reply(json!({"result": "4", "type": "int", "variablesReference": 0})));
                    }
                    "next" => {
                        send(&mut w, reply(json!({})));
                        send(&mut w, json!({"seq": 4, "type": "event", "event": "continued", "body": {"threadId": 9}}));
                        send(&mut w, json!({"seq": 5, "type": "event", "event": "terminated", "body": {}}));
                    }
                    _ => send(&mut w, reply(json!({}))),
                }
            }
            log
        });
        let mut d = Debugger::new(Arc::new(|| {}));
        d.bp_opts.insert((key(&script), 3), crate::debug::BpOpts { condition: "x > 1".into(), hits: 0 });
        d.attach_python(port, Duration::from_secs(5));
        assert!(d.is_python() && d.session());
        let bps = vec![(script.clone(), 3usize)];
        let until = |d: &mut Debugger, what: &str, cond: &dyn Fn(&Debugger) -> bool| {
            let t = Instant::now();
            while !cond(d) && t.elapsed() < Duration::from_secs(5) {
                d.poll(&bps);
                thread::sleep(Duration::from_millis(5));
            }
            assert!(cond(d), "time-out: {what}");
        };
        until(&mut d, "pauze", &|d| d.paused() && !d.vars.is_empty());
        assert_eq!(d.state, State::Break(script.clone(), 3));
        assert_eq!(d.stack.len(), 2);
        assert_eq!(d.stack[1].func, "<module>");
        assert_eq!(d.vars.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), vec!["x", "lijst"]);
        assert_eq!(d.output, vec!["hallo\n".to_string()]);
        let lijst = d.vars[1].clone();
        d.expand(&lijst.fullname);
        until(&mut d, "uitklappen", &|d| !d.vars[1].children.is_empty());
        d.eval("x * 2");
        until(&mut d, "eval", &|d| !d.evals.is_empty());
        assert_eq!(d.evals[0].1.as_ref().unwrap().summary(), "4");
        d.step_over();
        until(&mut d, "einde", &|d| !d.session());
        drop(d);
        let log = server.join().unwrap();
        assert_eq!(&log[..4], &["initialize", "attach", "setBreakpoints", "setExceptionBreakpoints"]);
        assert!(log.contains(&"configurationDone".to_string()) && log.contains(&"next".to_string()));
    }

    /// Echte debugpy: zet `SUOS_PYTHON` op een Python met `pip install debugpy`.
    #[test]
    #[ignore]
    fn real_debugpy() {
        let Ok(py) = std::env::var("SUOS_PYTHON") else {
            println!("SUOS_PYTHON niet gezet; overgeslagen");
            return;
        };
        let dir = std::env::temp_dir().join(format!("suos_py_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("app.py");
        std::fs::write(&file, "def som(a, b):\n    totaal = a + b\n    return totaal\n\nprint(som(1, 41))\n").unwrap();
        let port = crate::cdp::free_port();
        let mut child = std::process::Command::new(&py)
            .args(["-X", "frozen_modules=off", "-m", "debugpy", "--listen", &format!("127.0.0.1:{port}"), "--wait-for-client"])
            .arg(&file)
            .spawn()
            .unwrap();
        let mut d = Debugger::new(Arc::new(|| {}));
        d.attach_python(port, Duration::from_secs(15));
        let bps = vec![(file.clone(), 3usize)];
        let t = Instant::now();
        while !(d.paused() && d.vars.iter().any(|v| v.name == "totaal")) && t.elapsed() < Duration::from_secs(20) {
            for e in d.poll(&bps) {
                if let Event::Notice(m, _) = e {
                    println!("melding: {m}");
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        let ok = d.paused() && d.vars.iter().find(|v| v.name == "totaal").map(|v| v.value == "42").unwrap_or(false);
        d.stop();
        let _ = child.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ok, "geen pauze met totaal = 42: {:?}", d.vars);
    }
}
