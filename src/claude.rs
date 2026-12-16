//! Claude Code als chatpaneel: start `claude -p` met `--output-format stream-json` per
//! beurt (vervolgbeurten met `--resume <sessie>`), leest de JSON-regels in en houdt het
//! gesprek bij (`Chat`). Geen egui; het paneel zit in `claudeui.rs`.
//!
//! De prompt gaat via stdin, zodat lengte en tekens op de opdrachtregel geen rol spelen.
//! Toestemming voor tools kan in deze modus niet interactief worden gevraagd; daarvoor is
//! er de `Mode` (`--permission-mode`). Geweigerde tools staan in `Summary::denials`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::terminal::Repaint;

/// Toestemmingsmodus (`--permission-mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    /// alleen lezen en plannen, niets wijzigen
    Plan,
    /// lezen en zoeken; wijzigen en opdrachten worden geweigerd
    Default,
    /// bestanden bewerken mag, opdrachten niet
    #[default]
    AcceptEdits,
    /// alles mag, ook opdrachten uitvoeren
    Bypass,
}

pub const MODES: &[Mode] = &[Mode::Plan, Mode::Default, Mode::AcceptEdits, Mode::Bypass];

impl Mode {
    pub fn flag(self) -> &'static str {
        match self {
            Mode::Plan => "plan",
            Mode::Default => "default",
            Mode::AcceptEdits => "acceptEdits",
            Mode::Bypass => "bypassPermissions",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Plan => "Plannen (niets wijzigen)",
            Mode::Default => "Vragen (wijzigingen weigeren)",
            Mode::AcceptEdits => "Bestanden bewerken",
            Mode::Bypass => "Alles toestaan (ook opdrachten)",
        }
    }

    /// De volgende, ruimere modus (na geweigerde tools).
    pub fn wider(self) -> Mode {
        match self {
            Mode::Plan | Mode::Default => Mode::AcceptEdits,
            Mode::AcceptEdits | Mode::Bypass => Mode::Bypass,
        }
    }
}

/// Eén beurt: wat er naar `claude` gaat.
#[derive(Clone, Debug)]
pub struct Request {
    pub cwd: PathBuf,
    pub prompt: String,
    /// sessie om voort te zetten (`--resume`)
    pub session: Option<String>,
    pub mode: Mode,
    /// model-alias of -id; leeg = standaard van Claude Code
    pub model: String,
    /// extra systeemprompt (`--append-system-prompt`), bijv. over het `/buddy`-maatje
    pub system: Option<String>,
}

/// Opdrachtregelargumenten voor een beurt (de prompt gaat via stdin).
pub fn args(r: &Request) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-mode",
        r.mode.flag(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(s) = r.session.as_deref().filter(|s| !s.is_empty()) {
        a.push("--resume".into());
        a.push(s.into());
    }
    let m = r.model.trim();
    if !m.is_empty() {
        a.push("--model".into());
        a.push(m.into());
    }
    if let Some(sys) = r.system.as_deref().filter(|s| !s.is_empty()) {
        a.push("--append-system-prompt".into());
        a.push(sys.into());
    }
    a
}

/// Zoekt het `claude`-programma: eigen pad uit de instellingen, anders PATH (+ npm) en
/// `~/.local/bin`, waar de installer van Claude Code het neerzet.
pub fn find_claude(custom: &str) -> Option<PathBuf> {
    let custom = custom.trim();
    if !custom.is_empty() {
        return crate::lsp::find_program(custom);
    }
    if let Some(p) = crate::lsp::find_program("claude") {
        return Some(p);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let base = PathBuf::from(home).join(".local").join("bin");
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let p = base.join(name);
    p.is_file().then_some(p)
}

// ───────────────────────────── Gebeurtenissen ─────────────────────────────

/// Afsluiting van een beurt (de `result`-regel).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub session: String,
    pub text: String,
    pub error: bool,
    pub cost: f64,
    pub turns: u64,
    pub ms: u64,
    /// namen van tools die niet mochten
    pub denials: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Init { session: String, model: String },
    /// er begint een nieuw tekstblok (gestreamd)
    TextStart,
    TextDelta(String),
    /// volledig tekstblok van een antwoord
    Text(String),
    ToolUse { id: String, name: String, input: Value },
    ToolResult { id: String, text: String, error: bool },
    Done(Summary),
    /// het proces is gestopt (stderr: laatste uitvoer, voor foutmeldingen)
    Exit { code: Option<i32>, stderr: String },
}

/// Maximale lengte van bewaarde tooluitvoer.
const MAX_RESULT: usize = 20_000;

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Tekst uit de `content` van een tool-resultaat: een string of een lijst blokken.
fn content_text(v: &Value) -> String {
    let mut out = match v {
        Value::String(t) => t.clone(),
        Value::Array(a) => a
            .iter()
            .map(|b| match b.get("type").and_then(Value::as_str) {
                Some("text") => s(b, "text"),
                Some("image") => "[afbeelding]".into(),
                _ => String::new(),
            })
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        o => o.to_string(),
    };
    if out.len() > MAX_RESULT {
        let mut cut = MAX_RESULT;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n…");
    }
    out
}

/// Zet één regel stream-json om in gebeurtenissen. Onbekende of kapotte regels geven niets;
/// berichten van subagents (`parent_tool_use_id`) worden overgeslagen.
pub fn parse_line(line: &str) -> Vec<Event> {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return Vec::new() };
    if v.get("parent_tool_use_id").map(|p| !p.is_null()).unwrap_or(false) {
        return Vec::new();
    }
    let mut out = Vec::new();
    match v.get("type").and_then(Value::as_str) {
        Some("system") if v.get("subtype").and_then(Value::as_str) == Some("init") => {
            out.push(Event::Init { session: s(&v, "session_id"), model: s(&v, "model") });
        }
        Some("stream_event") => {
            let e = &v["event"];
            match e.get("type").and_then(Value::as_str) {
                Some("content_block_start") if e["content_block"]["type"] == "text" => out.push(Event::TextStart),
                Some("content_block_delta") if e["delta"]["type"] == "text_delta" => {
                    let t = s(&e["delta"], "text");
                    if !t.is_empty() {
                        out.push(Event::TextDelta(t));
                    }
                }
                _ => {}
            }
        }
        Some("assistant") => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                match b.get("type").and_then(Value::as_str) {
                    Some("text") => out.push(Event::Text(s(b, "text"))),
                    Some("tool_use") => out.push(Event::ToolUse {
                        id: s(b, "id"),
                        name: s(b, "name"),
                        input: b.get("input").cloned().unwrap_or(Value::Null),
                    }),
                    _ => {}
                }
            }
        }
        Some("user") => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                if b.get("type").and_then(Value::as_str) == Some("tool_result") {
                    out.push(Event::ToolResult {
                        id: s(b, "tool_use_id"),
                        text: content_text(b.get("content").unwrap_or(&Value::Null)),
                        error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                    });
                }
            }
        }
        Some("result") => {
            let mut denials: Vec<String> = v["permission_denials"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|d| s(d, "tool_name"))
                .filter(|n| !n.is_empty())
                .collect();
            denials.dedup();
            let error = v.get("is_error").and_then(Value::as_bool).unwrap_or(false)
                || v.get("subtype").and_then(Value::as_str).is_some_and(|t| t.starts_with("error"));
            out.push(Event::Done(Summary {
                session: s(&v, "session_id"),
                text: s(&v, "result"),
                error,
                cost: v.get("total_cost_usd").and_then(Value::as_f64).unwrap_or(0.0),
                turns: v.get("num_turns").and_then(Value::as_u64).unwrap_or(0),
                ms: v.get("duration_ms").and_then(Value::as_u64).unwrap_or(0),
                denials,
            }));
        }
        _ => {}
    }
    out
}

// ───────────────────────────── Proces ─────────────────────────────

/// Een lopende beurt.
pub struct Run {
    pub rx: Receiver<Event>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Run {
    /// Stopt `claude` (op Windows de hele procesboom, voor `claude.cmd` via npm).
    pub fn kill(&self) {
        let Ok(mut g) = self.child.lock() else { return };
        let Some(c) = g.as_mut() else { return };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &c.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .status();
        }
        let _ = c.kill();
    }
}

/// Start een beurt met het gegeven programma.
pub fn start(program: &Path, r: &Request, repaint: Repaint) -> std::io::Result<Run> {
    let mut c = Command::new(program);
    // `claude.cmd` van npm roept `node` aan: niet eerst in de projectmap zoeken
    c.env("NoDefaultCurrentDirectoryInExePath", "1");
    c.args(args(r));
    // Niet als geneste sessie zien als SuosStorm zelf vanuit Claude Code is gestart.
    c.env_remove("CLAUDECODE");
    c.env("CLAUDE_CODE_ENTRYPOINT", "sdk-suosstorm");
    run_command(c, &r.cwd, r.prompt.clone(), repaint)
}

fn run_command(mut c: Command, cwd: &Path, input: String, repaint: Repaint) -> std::io::Result<Run> {
    c.current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = c.spawn()?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let child = Arc::new(Mutex::new(Some(child)));
    let (tx, rx) = channel();

    // prompt schrijven op een eigen thread (een grote prompt mag niet blokkeren)
    if let Some(mut si) = stdin {
        thread::spawn(move || {
            let _ = si.write_all(input.as_bytes());
        });
    }
    let err_buf = Arc::new(Mutex::new(String::new()));
    let err_thread = stderr.map(|mut e| {
        let buf = err_buf.clone();
        thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = e.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if let Ok(mut b) = buf.lock() {
                    b.push_str(&String::from_utf8_lossy(&chunk[..n]));
                    if b.len() > 8000 {
                        let mut cut = b.len() - 4000;
                        while !b.is_char_boundary(cut) {
                            cut += 1;
                        }
                        b.drain(..cut);
                    }
                }
            }
        })
    });
    let ch = child.clone();
    thread::spawn(move || {
        if let Some(out) = stdout {
            read_events(BufReader::new(out), &tx, &repaint);
        }
        if let Some(t) = err_thread {
            let _ = t.join();
        }
        let code = ch.lock().ok().and_then(|mut g| g.take()).and_then(|mut c| c.wait().ok()).and_then(|s| s.code());
        let stderr = err_buf.lock().map(|b| b.trim().to_string()).unwrap_or_default();
        let _ = tx.send(Event::Exit { code, stderr });
        repaint();
    });
    Ok(Run { rx, child })
}

fn read_events<R: BufRead>(r: R, tx: &Sender<Event>, repaint: &Repaint) {
    for line in r.split(b'\n') {
        let Ok(line) = line else { break };
        let line = String::from_utf8_lossy(&line);
        let evs = parse_line(&line);
        if evs.is_empty() {
            continue;
        }
        for e in evs {
            if tx.send(e).is_err() {
                return;
            }
        }
        repaint();
    }
}

// ───────────────────────────── Gesprek ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// (uitvoer, fout)
    pub result: Option<(String, bool)>,
}

impl Tool {
    /// Bestand dat deze tool wijzigt.
    pub fn edited_file(&self) -> Option<PathBuf> {
        let k = match self.name.as_str() {
            "Edit" | "Write" | "MultiEdit" => "file_path",
            "NotebookEdit" => "notebook_path",
            _ => return None,
        };
        self.input.get(k).and_then(Value::as_str).map(PathBuf::from)
    }

    /// Bestand dat deze tool leest of wijzigt (om te openen vanuit het paneel).
    pub fn file(&self) -> Option<PathBuf> {
        self.edited_file().or_else(|| {
            (self.name == "Read").then(|| self.input.get("file_path").and_then(Value::as_str).map(PathBuf::from))?
        })
    }

    /// Korte omschrijving voor in het paneel, met paden relatief aan `root`.
    pub fn summary(&self, root: Option<&Path>) -> String {
        let i = &self.input;
        let rel = |p: &str| -> String {
            let pb = Path::new(p);
            root.and_then(|r| pb.strip_prefix(r).ok())
                .map(|x| x.display().to_string())
                .unwrap_or_else(|| p.to_string())
        };
        let one_line = |t: String| -> String {
            let first = t.lines().next().unwrap_or("").to_string();
            let mut f: String = first.chars().take(160).collect();
            if f.len() < t.len() {
                f.push('…');
            }
            f
        };
        let t = match self.name.as_str() {
            "Bash" | "PowerShell" => s(i, "command"),
            "Read" | "Edit" | "Write" | "MultiEdit" => rel(&s(i, "file_path")),
            "NotebookEdit" => rel(&s(i, "notebook_path")),
            "Grep" => {
                let p = s(i, "path");
                if p.is_empty() { s(i, "pattern") } else { format!("{}  in {}", s(i, "pattern"), rel(&p)) }
            }
            "Glob" => s(i, "pattern"),
            "WebFetch" => s(i, "url"),
            "WebSearch" => s(i, "query"),
            "Task" | "Agent" => s(i, "description"),
            "TodoWrite" => "takenlijst bijgewerkt".into(),
            _ => match i {
                Value::Null => String::new(),
                Value::Object(o) if o.is_empty() => String::new(),
                o => o.to_string(),
            },
        };
        one_line(t)
    }

    /// (oud, nieuw) voor een diff-weergave van een bewerking.
    pub fn edit_texts(&self) -> Vec<(String, String)> {
        let i = &self.input;
        match self.name.as_str() {
            "Edit" => vec![(s(i, "old_string"), s(i, "new_string"))],
            "MultiEdit" => i["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| (s(e, "old_string"), s(e, "new_string")))
                .collect(),
            "Write" => vec![(String::new(), s(i, "content"))],
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    User(String),
    /// antwoordtekst; `done` = definitief (niet meer aan het streamen)
    Assistant { text: String, done: bool },
    Tool(Tool),
    Error(String),
    Summary(Summary),
    /// kaart van het `/buddy`-maatje
    Buddy,
}

/// Het gesprek in het paneel.
#[derive(Default)]
pub struct Chat {
    pub items: Vec<Item>,
    /// sessie voor de volgende beurt
    pub session: Option<String>,
    pub model: String,
    /// bestanden die Claude in dit gesprek heeft gewijzigd
    pub changed: Vec<PathBuf>,
    /// tekstblokken die nog gestreamd worden (indexen in `items`)
    streaming: Vec<usize>,
    /// de huidige beurt kreeg een `result`
    got_done: bool,
}

impl Chat {
    /// Begin van een nieuwe beurt.
    pub fn user(&mut self, prompt: &str) {
        self.items.push(Item::User(prompt.to_string()));
        self.streaming.clear();
        self.got_done = false;
    }

    /// Verwerkt een gebeurtenis. Geeft `true` als bestanden gewijzigd kunnen zijn.
    pub fn apply(&mut self, e: Event) -> bool {
        match e {
            Event::Init { session, model } => {
                if !session.is_empty() {
                    self.session = Some(session);
                }
                self.model = model;
            }
            Event::TextStart => {
                self.items.push(Item::Assistant { text: String::new(), done: false });
                self.streaming.push(self.items.len() - 1);
            }
            Event::TextDelta(t) => {
                let open = self.streaming.last().copied().filter(|&i| {
                    matches!(self.items.get(i), Some(Item::Assistant { done: false, .. }))
                });
                let i = match open {
                    Some(i) => i,
                    None => {
                        self.items.push(Item::Assistant { text: String::new(), done: false });
                        self.streaming.push(self.items.len() - 1);
                        self.items.len() - 1
                    }
                };
                if let Some(Item::Assistant { text, .. }) = self.items.get_mut(i) {
                    text.push_str(&t);
                }
            }
            Event::Text(t) => {
                // het oudste gestreamde blok krijgt de definitieve tekst
                let first = (!self.streaming.is_empty()).then(|| self.streaming.remove(0));
                match first.and_then(|i| self.items.get_mut(i)) {
                    Some(Item::Assistant { text, done }) => {
                        *text = t;
                        *done = true;
                    }
                    _ => {
                        if !t.trim().is_empty() {
                            self.items.push(Item::Assistant { text: t, done: true });
                        }
                    }
                }
            }
            Event::ToolUse { id, name, input } => {
                if !self.items.iter().any(|it| matches!(it, Item::Tool(t) if t.id == id)) {
                    self.items.push(Item::Tool(Tool { id, name, input, result: None }));
                }
            }
            Event::ToolResult { id, text, error } => {
                let mut edited = None;
                for it in self.items.iter_mut().rev() {
                    if let Item::Tool(t) = it {
                        if t.id == id {
                            t.result = Some((text, error));
                            if !error {
                                edited = t.edited_file();
                            }
                            break;
                        }
                    }
                }
                if let Some(p) = edited {
                    if !self.changed.contains(&p) {
                        self.changed.push(p);
                    }
                }
                return true;
            }
            Event::Done(sm) => {
                self.got_done = true;
                self.finish_streaming();
                if !sm.session.is_empty() {
                    self.session = Some(sm.session.clone());
                }
                if sm.error && !sm.text.is_empty() {
                    // een foutmelding staat vaak al als antwoordtekst in het gesprek
                    let last = self.items.iter().rposition(|i| matches!(i, Item::Assistant { .. }));
                    let same = last.filter(|&i| matches!(&self.items[i], Item::Assistant { text, .. } if text.trim() == sm.text.trim()));
                    match same {
                        Some(i) => self.items[i] = Item::Error(sm.text.clone()),
                        None => self.items.push(Item::Error(sm.text.clone())),
                    }
                }
                self.items.push(Item::Summary(sm));
                return true;
            }
            Event::Exit { code, stderr } => {
                self.finish_streaming();
                if !self.got_done {
                    let msg = if !stderr.is_empty() {
                        stderr
                    } else {
                        match code {
                            Some(c) => format!("Claude Code stopte onverwacht (code {c})."),
                            None => "Claude Code is gestopt.".into(),
                        }
                    };
                    self.items.push(Item::Error(msg));
                }
                return true;
            }
        }
        false
    }

    fn finish_streaming(&mut self) {
        for i in std::mem::take(&mut self.streaming) {
            if let Some(Item::Assistant { done, .. }) = self.items.get_mut(i) {
                *done = true;
            }
        }
    }

    /// Nieuw gesprek.
    pub fn clear(&mut self) {
        *self = Chat::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(evs: &[Value]) -> Vec<Event> {
        evs.iter().flat_map(|v| parse_line(&v.to_string())).collect()
    }

    #[test]
    fn args_for_new_and_resumed_turns() {
        let mut r = Request {
            cwd: PathBuf::from("."),
            prompt: "hoi".into(),
            session: None,
            mode: Mode::AcceptEdits,
            model: String::new(),
            system: None,
        };
        let a = args(&r);
        assert!(a.contains(&"stream-json".to_string()));
        assert!(a.windows(2).any(|w| w == ["--permission-mode", "acceptEdits"]));
        assert!(!a.contains(&"--resume".to_string()) && !a.contains(&"--model".to_string()));
        assert!(!a.contains(&"hoi".to_string()), "prompt hoort via stdin te gaan");
        r.session = Some("abc".into());
        r.model = " sonnet ".into();
        r.mode = Mode::Plan;
        let a = args(&r);
        assert!(a.windows(2).any(|w| w == ["--resume", "abc"]));
        assert!(a.windows(2).any(|w| w == ["--model", "sonnet"]));
        assert!(a.windows(2).any(|w| w == ["--permission-mode", "plan"]));
        assert_eq!(Mode::Plan.wider(), Mode::AcceptEdits);
        assert_eq!(Mode::AcceptEdits.wider(), Mode::Bypass);
    }

    #[test]
    fn parses_stream_json() {
        let evs = lines(&[
            json!({"type":"system","subtype":"init","session_id":"s1","model":"claude-x","tools":["Read"]}),
            json!({"type":"system","subtype":"status","status":"requesting"}),
            json!({"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}},"parent_tool_use_id":null}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hal"}},"parent_tool_use_id":null}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{"}}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"Hallo"},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"/p/a.txt"}}]},"parent_tool_use_id":null}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"van subagent"}]},"parent_tool_use_id":"t9"}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"inhoud"}],"is_error":false}]}}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"Hallo","session_id":"s1","total_cost_usd":0.0123,"num_turns":2,"duration_ms":1500,
                   "permission_denials":[{"tool_name":"Bash","tool_use_id":"x","tool_input":{}},{"tool_name":"Bash","tool_use_id":"y","tool_input":{}}]}),
        ]);
        assert_eq!(
            evs,
            vec![
                Event::Init { session: "s1".into(), model: "claude-x".into() },
                Event::TextStart,
                Event::TextDelta("Hal".into()),
                Event::Text("Hallo".into()),
                Event::ToolUse { id: "t1".into(), name: "Read".into(), input: json!({"file_path":"/p/a.txt"}) },
                Event::ToolResult { id: "t1".into(), text: "inhoud".into(), error: false },
                Event::Done(Summary {
                    session: "s1".into(),
                    text: "Hallo".into(),
                    error: false,
                    cost: 0.0123,
                    turns: 2,
                    ms: 1500,
                    denials: vec!["Bash".into()],
                }),
            ]
        );
        assert!(parse_line("geen json").is_empty());
        assert!(parse_line("").is_empty());
    }

    #[test]
    fn streamed_text_is_replaced_not_duplicated() {
        let mut c = Chat::default();
        c.user("vraag");
        for e in [
            Event::Init { session: "s1".into(), model: "m".into() },
            Event::TextStart,
            Event::TextDelta("Een ".into()),
            Event::TextDelta("antwoord".into()),
        ] {
            c.apply(e);
        }
        assert_eq!(c.items[1], Item::Assistant { text: "Een antwoord".into(), done: false });
        c.apply(Event::Text("Een antwoord.".into()));
        // tool, dan een tweede blok zonder streaming
        c.apply(Event::ToolUse { id: "t".into(), name: "Edit".into(), input: json!({"file_path":"/p/x.rs","old_string":"a","new_string":"b"}) });
        assert!(c.apply(Event::ToolResult { id: "t".into(), text: "ok".into(), error: false }));
        c.apply(Event::Text("Klaar.".into()));
        c.apply(Event::Done(Summary { session: "s2".into(), text: "Klaar.".into(), ..Default::default() }));
        let texts: Vec<&Item> = c.items.iter().filter(|i| matches!(i, Item::Assistant { .. })).collect();
        assert_eq!(
            texts,
            vec![
                &Item::Assistant { text: "Een antwoord.".into(), done: true },
                &Item::Assistant { text: "Klaar.".into(), done: true },
            ]
        );
        assert_eq!(c.session.as_deref(), Some("s2"));
        assert_eq!(c.changed, vec![PathBuf::from("/p/x.rs")]);
        assert!(matches!(c.items.last(), Some(Item::Summary(_))));
        // dubbele tool_use (zelfde id) maar één keer
        let n = c.items.len();
        c.apply(Event::ToolUse { id: "t".into(), name: "Edit".into(), input: Value::Null });
        assert_eq!(c.items.len(), n);
    }

    #[test]
    fn errors_become_error_items() {
        // foutmelding als antwoordtekst én als result: één foutregel
        let mut c = Chat::default();
        c.user("hoi");
        c.apply(Event::Text("Geen toegang".into()));
        c.apply(Event::Done(Summary { text: "Geen toegang".into(), error: true, ..Default::default() }));
        assert_eq!(c.items.iter().filter(|i| matches!(i, Item::Error(_))).count(), 1);
        assert!(!c.items.iter().any(|i| matches!(i, Item::Assistant { .. })));
        c.apply(Event::Exit { code: Some(1), stderr: String::new() });
        assert_eq!(c.items.iter().filter(|i| matches!(i, Item::Error(_))).count(), 1, "na een result geen extra fout");

        // proces stopt zonder result: stderr tonen
        let mut c = Chat::default();
        c.user("hoi");
        c.apply(Event::Exit { code: Some(1), stderr: "error: unknown option".into() });
        assert_eq!(c.items.last(), Some(&Item::Error("error: unknown option".into())));
        let mut c = Chat::default();
        c.user("hoi");
        c.apply(Event::Exit { code: Some(3), stderr: String::new() });
        assert!(matches!(c.items.last(), Some(Item::Error(m)) if m.contains("code 3")));
    }

    #[test]
    fn tool_summaries() {
        let t = |name: &str, input: Value| Tool { id: "1".into(), name: name.into(), input, result: None };
        let root = if cfg!(windows) { PathBuf::from(r"C:\p") } else { PathBuf::from("/p") };
        let f = root.join("src").join("a.rs").display().to_string();
        assert_eq!(t("Read", json!({"file_path": f})).summary(Some(&root)), Path::new("src").join("a.rs").display().to_string());
        assert_eq!(t("Bash", json!({"command":"cargo test\necho x"})).summary(None), "cargo test…");
        assert_eq!(t("Grep", json!({"pattern":"fn main"})).summary(None), "fn main");
        assert_eq!(t("TodoWrite", json!({"todos":[]})).summary(None), "takenlijst bijgewerkt");
        assert_eq!(t("Onbekend", json!({})).summary(None), "");
        assert_eq!(t("Write", json!({"file_path":"/x","content":"c"})).edited_file(), Some(PathBuf::from("/x")));
        assert_eq!(t("Read", json!({"file_path":"/x"})).edited_file(), None);
        assert_eq!(t("Read", json!({"file_path":"/x"})).file(), Some(PathBuf::from("/x")));
        assert_eq!(
            t("MultiEdit", json!({"file_path":"/x","edits":[{"old_string":"a","new_string":"b"}]})).edit_texts(),
            vec![("a".to_string(), "b".to_string())]
        );
    }

    #[test]
    fn content_text_variants() {
        assert_eq!(content_text(&json!("x")), "x");
        assert_eq!(content_text(&json!([{"type":"text","text":"a"},{"type":"image"}])), "a\n[afbeelding]");
        let long = "é".repeat(MAX_RESULT);
        assert!(content_text(&json!(long)).ends_with('…'));
    }

    /// Het proces-deel met een nep-`claude` die vaste stream-json-regels uitvoert.
    #[test]
    fn process_pipeline() {
        let dir = std::env::temp_dir().join(format!("suos_claude_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("uit.jsonl");
        let body = [
            json!({"type":"system","subtype":"init","session_id":"s9","model":"m"}).to_string(),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"Hallo"}]}}).to_string(),
            json!({"type":"result","subtype":"success","is_error":false,"result":"Hallo","session_id":"s9"}).to_string(),
        ]
        .join("\n");
        std::fs::write(&file, body).unwrap();
        let c = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/D", "/C", "type"]).arg(&file);
            c
        } else {
            let mut c = Command::new("cat");
            c.arg(&file);
            c
        };
        let run = run_command(c, &dir, "genegeerd".into(), Arc::new(|| {})).unwrap();
        let mut chat = Chat::default();
        chat.user("hoi");
        loop {
            let e = run.rx.recv_timeout(std::time::Duration::from_secs(20)).expect("geen einde");
            let end = matches!(e, Event::Exit { .. });
            chat.apply(e);
            if end {
                break;
            }
        }
        assert_eq!(chat.session.as_deref(), Some("s9"));
        assert!(chat.items.contains(&Item::Assistant { text: "Hallo".into(), done: true }));
        assert!(!chat.items.iter().any(|i| matches!(i, Item::Error(_))), "{:?}", chat.items);
        run.kill(); // al gestopt: mag niets doen
        let _ = std::fs::remove_dir_all(&dir);
    }
}
