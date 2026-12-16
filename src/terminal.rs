//! Ingebouwde terminal: voert commando's uit via cmd.exe, PowerShell of sh, streamt
//! stdout/stderr in stukken terug (ook regels zonder regeleinde, zoals vragen) en
//! geeft invoer door via stdin. Er is geen echte console (ConPTY): programma's die
//! rechtstreeks van de console lezen, zoals wachtwoordvragen, werken niet.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Out(String),
    Err(String),
    Done(Option<i32>),
}

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

pub struct Job {
    pub rx: Receiver<Msg>,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Mutex<Option<ChildStdin>>,
}

impl Job {
    pub fn kill(&self) {
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
    }

    /// Stuurt een regel invoer naar het proces.
    pub fn send_line(&self, line: &str) -> bool {
        let Ok(mut g) = self.stdin.lock() else { return false };
        let Some(si) = g.as_mut() else { return false };
        let nl = if cfg!(windows) { "\r\n" } else { "\n" };
        si.write_all(format!("{line}{nl}").as_bytes()).and_then(|_| si.flush()).is_ok()
    }

    /// Sluit stdin (einde invoer, zoals Ctrl+Z / Ctrl+D).
    pub fn close_stdin(&self) {
        if let Ok(mut g) = self.stdin.lock() {
            *g = None;
        }
    }
}

/// Beschikbare shells: (sleutel, naam in de UI).
pub const SHELLS: &[(&str, &str)] = if cfg!(windows) {
    &[("cmd", "Opdrachtprompt (cmd)"), ("powershell", "Windows PowerShell"), ("pwsh", "PowerShell 7 (pwsh)")]
} else {
    &[("sh", "sh"), ("bash", "bash")]
};

pub fn shell_name(key: &str) -> &'static str {
    SHELLS.iter().find(|s| s.0 == key).map(|s| s.1).unwrap_or(SHELLS[0].1)
}

/// Zet een pad of naam veilig tussen aanhalingstekens voor de shell van `term_run`
/// (cmd op Windows, sh elders). Op Windows kan `"` niet binnen quotes en zit het niet
/// in bestandsnamen, dus het wordt weggelaten; sh krijgt enkele quotes, zodat `$(…)`,
/// backticks en `$VAR` niet worden uitgevoerd.
pub fn quote(s: &str) -> String {
    let s: String = s.chars().filter(|c| !matches!(c, '\0' | '\n' | '\r')).collect();
    if cfg!(windows) {
        format!("\"{}\"", s.replace('"', ""))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn shell_command(shell: &str, cmd: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = match shell {
            "powershell" | "pwsh" => {
                let mut c = Command::new(if shell == "pwsh" { "pwsh" } else { "powershell" });
                c.args(["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", cmd]);
                c
            }
            _ => {
                let mut c = Command::new("cmd");
                c.arg("/D").arg("/S").arg("/C");
                c.raw_arg(format!("\"{cmd}\""));
                c
            }
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new(if shell == "bash" { "bash" } else { "sh" });
        c.arg("-c").arg(cmd);
        c
    }
}

/// Leest ruwe stukken uitvoer en stuurt ze door zodra ze binnen zijn, ook zonder regeleinde.
fn pump<R: Read + Send + 'static>(mut r: R, tx: Sender<Msg>, err: bool, repaint: Repaint) {
    thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        let mut pending: Vec<u8> = Vec::new();
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    pending.extend_from_slice(&chunk[..n]);
                    // onvolledig UTF-8-teken aan het eind bewaren voor het volgende stuk
                    let keep = match std::str::from_utf8(&pending) {
                        Ok(_) => 0,
                        Err(e) if e.error_len().is_none() => pending.len() - e.valid_up_to(),
                        Err(_) => 0,
                    };
                    let cut = pending.len() - keep;
                    let s = String::from_utf8_lossy(&pending[..cut]).into_owned();
                    pending.drain(..cut);
                    if s.is_empty() {
                        continue;
                    }
                    let m = if err { Msg::Err(s) } else { Msg::Out(s) };
                    if tx.send(m).is_err() {
                        break;
                    }
                    repaint();
                }
            }
        }
        if !pending.is_empty() {
            let s = String::from_utf8_lossy(&pending).into_owned();
            let _ = tx.send(if err { Msg::Err(s) } else { Msg::Out(s) });
        }
    });
}

#[cfg(test)]
pub fn spawn(cmd: &str, cwd: &Path, repaint: Repaint) -> std::io::Result<Job> {
    spawn_in(SHELLS[0].0, cmd, cwd, repaint, false)
}

/// `own`: een opdracht die SuosStorm zelf samenstelt (Docker, PHP-server, tests…). Dan
/// zoekt cmd.exe programma's niet eerst in de projectmap, zodat een `docker.bat` of
/// `node.cmd` uit een onbekend project niet in plaats van het echte programma draait.
pub fn spawn_in(shell: &str, cmd: &str, cwd: &Path, repaint: Repaint, own: bool) -> std::io::Result<Job> {
    let mut c = shell_command(shell, cmd);
    if own {
        c.env("NoDefaultCurrentDirectoryInExePath", "1");
    }
    c.current_dir(cwd)
        .env("FORCE_COLOR", "1")
        .env("CLICOLOR_FORCE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn()?;
    let stdin = Mutex::new(child.stdin.take());
    let (tx, rx) = channel();
    if let Some(o) = child.stdout.take() {
        pump(o, tx.clone(), false, repaint.clone());
    }
    if let Some(e) = child.stderr.take() {
        pump(e, tx.clone(), true, repaint.clone());
    }
    let child = Arc::new(Mutex::new(Some(child)));
    let ch = child.clone();
    thread::spawn(move || loop {
        let status = {
            let mut g = match ch.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            match g.as_mut() {
                Some(c) => match c.try_wait() {
                    Ok(Some(st)) => Some(st.code()),
                    Ok(None) => None,
                    Err(_) => Some(None),
                },
                None => Some(None),
            }
        };
        if let Some(code) = status {
            // even wachten zodat de laatste uitvoer binnen is
            thread::sleep(Duration::from_millis(60));
            let _ = tx.send(Msg::Done(code));
            repaint();
            break;
        }
        thread::sleep(Duration::from_millis(40));
    });
    Ok(Job { rx, child, stdin })
}

/// Stand van het samenvoegen van uitvoer tot regels.
#[derive(Default, Clone, Copy)]
pub struct Feed {
    /// de laatste regel is nog niet afgesloten
    pub open: bool,
    /// er kwam een `\r`; bij een volgend teken (geen `\n`) begint de regel opnieuw
    cr: bool,
}

/// Voegt een stuk uitvoer van soort `kind` toe aan `lines`. Een `\r` zonder `\n` laat de
/// regel opnieuw beginnen (voortgangsbalken); een regel van een andere soort wordt niet voortgezet.
pub fn feed<K: Copy + PartialEq>(lines: &mut Vec<(String, K)>, st: &mut Feed, kind: K, chunk: &str) {
    for c in chunk.chars() {
        let same = st.open && lines.last().map(|l| l.1 == kind).unwrap_or(false);
        match c {
            '\r' => st.cr = true,
            '\n' => {
                if !same {
                    lines.push((String::new(), kind));
                }
                st.open = false;
                st.cr = false;
            }
            c => {
                if !same {
                    lines.push((String::new(), kind));
                    st.open = true;
                } else if st.cr {
                    if let Some(l) = lines.last_mut() {
                        l.0.clear();
                    }
                }
                st.cr = false;
                if let Some(l) = lines.last_mut() {
                    l.0.push(c);
                }
            }
        }
    }
}

/// Een stuk tekst met een ANSI-kleur (index 0–15 in het palet, `None` = standaard).
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub fg: Option<u8>,
    pub bold: bool,
}

fn xterm_to_16(n: u16) -> Option<u8> {
    match n {
        0..=15 => Some(n as u8),
        16..=231 => {
            let v = n - 16;
            let (r, g, b) = (v / 36, (v / 6) % 6, v % 6);
            let bright = r.max(g).max(b) >= 4;
            let idx = (r >= 2) as u8 | ((g >= 2) as u8) << 1 | ((b >= 2) as u8) << 2;
            Some(if bright && idx != 0 { idx + 8 } else if idx == 0 && r.max(g).max(b) >= 2 { 8 } else { idx })
        }
        232..=243 => Some(8),
        244..=255 => Some(7),
        _ => None,
    }
}

/// Splitst een regel met ANSI-codes in gekleurde stukken; andere escapereeksen vallen weg.
pub fn ansi_spans(s: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let (mut fg, mut bold) = (None::<u8>, false);
    let mut cur = String::new();
    let flush = |out: &mut Vec<Span>, cur: &mut String, fg: Option<u8>, bold: bool| {
        if !cur.is_empty() {
            out.push(Span { text: std::mem::take(cur), fg, bold });
        }
    };
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == 0x1b {
            match b.get(i + 1) {
                Some(b'[') => {
                    // CSI: parameters tot een eindteken 0x40–0x7E
                    let mut j = i + 2;
                    while j < b.len() && !(0x40..=0x7e).contains(&b[j]) {
                        j += 1;
                    }
                    if j < b.len() && b[j] == b'm' {
                        flush(&mut out, &mut cur, fg, bold);
                        let params: Vec<u16> = s[i + 2..j].split(';').map(|p| p.parse().unwrap_or(0)).collect();
                        let mut k = 0;
                        while k < params.len() {
                            match params[k] {
                                0 => {
                                    fg = None;
                                    bold = false;
                                }
                                1 => bold = true,
                                22 => bold = false,
                                30..=37 => fg = Some((params[k] - 30) as u8),
                                90..=97 => fg = Some((params[k] - 90 + 8) as u8),
                                39 => fg = None,
                                38 => {
                                    match params.get(k + 1) {
                                        Some(5) => {
                                            fg = params.get(k + 2).and_then(|n| xterm_to_16(*n));
                                            k += 2;
                                        }
                                        Some(2) => {
                                            fg = None; // truecolor: standaardkleur
                                            k += 4;
                                        }
                                        _ => {}
                                    }
                                }
                                48 => k += if params.get(k + 1) == Some(&5) { 2 } else { 4 },
                                _ => {}
                            }
                            k += 1;
                        }
                    }
                    i = (j + 1).min(b.len());
                    continue;
                }
                Some(b']') => {
                    // OSC (bijv. venstertitel): tot BEL of ESC \\
                    let mut j = i + 2;
                    while j < b.len() && b[j] != 0x07 && !(b[j] == 0x1b && b.get(j + 1) == Some(&b'\\')) {
                        j += 1;
                    }
                    i = if j < b.len() && b[j] == 0x1b { j + 2 } else { j + 1 };
                    continue;
                }
                Some(_) => {
                    i += 2;
                    continue;
                }
                None => break,
            }
        }
        // gewoon teken (UTF-8 veilig)
        let ch = s[i..].chars().next().unwrap_or(' ');
        if ch != '\u{7}' && ch != '\u{8}' {
            cur.push(ch);
        }
        i += ch.len_utf8();
    }
    flush(&mut out, &mut cur, fg, bold);
    out
}

/// Tekst zonder ANSI-codes.
pub fn strip_ansi(s: &str) -> String {
    if !s.contains('\u{1b}') {
        return s.to_string();
    }
    ansi_spans(s).into_iter().map(|p| p.text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        if cfg!(windows) {
            assert_eq!(quote(r"C:\a b\x.php"), "\"C:\\a b\\x.php\"");
            assert_eq!(quote("x\" & calc & \""), "\"x & calc & \"");
        } else {
            assert_eq!(quote("/tmp/$(id).html"), "'/tmp/$(id).html'");
            assert_eq!(quote("a'b"), "'a'\\''b'");
        }
        assert!(!quote("a\nb").contains('\n'));
    }

    #[test]
    fn feeding() {
        let mut l: Vec<(String, u8)> = Vec::new();
        let mut st = Feed::default();
        feed(&mut l, &mut st, 0, "een\ntw");
        feed(&mut l, &mut st, 0, "ee\r\nvraag? ");
        assert_eq!(l, vec![("een".into(), 0), ("twee".into(), 0), ("vraag? ".into(), 0)]);
        assert!(st.open);
        // stderr midden in een open regel: nieuwe regel
        feed(&mut l, &mut st, 1, "fout\n");
        assert_eq!(l.last().unwrap(), &("fout".into(), 1));
        // voortgangsbalk met \r, ook als \r en \n in verschillende stukken zitten
        feed(&mut l, &mut st, 0, "10%\r20%\r");
        feed(&mut l, &mut st, 0, "100%\r");
        feed(&mut l, &mut st, 0, "\nklaar\n");
        let n = l.len();
        assert_eq!(l[n - 2].0, "100%");
        assert_eq!(l[n - 1].0, "klaar");
        assert!(!st.open);
        feed(&mut l, &mut st, 0, "\n");
        assert_eq!(l.last().unwrap().0, "");
    }

    #[test]
    fn ansi() {
        let s = "\u{1b}[1;31mfout\u{1b}[0m: \u{1b}[92mok\u{1b}[39m \u{1b}]0;titel\u{7}\u{1b}[2Kklaar \u{1b}[38;5;208moranje\u{1b}[38;2;1;2;3mrgb";
        let sp = ansi_spans(s);
        assert_eq!(sp[0], Span { text: "fout".into(), fg: Some(1), bold: true });
        assert_eq!(sp[1], Span { text: ": ".into(), fg: None, bold: false });
        assert_eq!(sp[2], Span { text: "ok".into(), fg: Some(10), bold: false });
        assert_eq!(sp[3].text, " klaar ");
        assert_eq!(sp[4].text, "oranje");
        assert!(sp[4].fg.is_some());
        assert_eq!(sp[5], Span { text: "rgb".into(), fg: None, bold: false });
        assert_eq!(strip_ansi(s), "fout: ok klaar oranjergb");
        assert_eq!(strip_ansi("geen codes é"), "geen codes é");
        assert_eq!(ansi_spans("half \u{1b}["), vec![Span { text: "half ".into(), fg: None, bold: false }]);
    }

    #[test]
    fn stdin_input() {
        // set /p leest een regel van stdin (cmd); sh: read
        let cmd = if cfg!(windows) { "set /p NAAM=Naam? & call echo hallo %^NAAM%" } else { "printf 'Naam? '; read NAAM; echo hallo $NAAM" };
        let job = spawn(cmd, Path::new("."), Arc::new(|| {})).unwrap();
        let mut lines: Vec<(String, u8)> = Vec::new();
        let mut st = Feed::default();
        let mut asked = false;
        loop {
            let m = job.rx.recv_timeout(Duration::from_secs(5)).unwrap();
            match m {
                Msg::Out(s) => feed(&mut lines, &mut st, 0, &s),
                Msg::Err(s) => feed(&mut lines, &mut st, 1, &s),
                Msg::Done(_) => break,
            }
            if !asked && lines.iter().any(|l| l.0.contains("Naam?")) {
                // de vraag staat er al voordat er een regeleinde komt
                asked = true;
                assert!(job.send_line("Jan"));
            }
        }
        assert!(asked, "{lines:?}");
        assert!(lines.iter().any(|l| l.0.trim_end().ends_with("hallo Jan")), "{lines:?}");
    }

    #[test]
    #[cfg(windows)]
    fn powershell() {
        let job = spawn_in("powershell", "Write-Output (1+2)", Path::new("."), Arc::new(|| {}), false).unwrap();
        let mut out = String::new();
        loop {
            match job.rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                Msg::Out(s) => out.push_str(&s),
                Msg::Err(_) => {}
                Msg::Done(c) => {
                    assert_eq!(c, Some(0));
                    break;
                }
            }
        }
        assert_eq!(out.trim(), "3");
    }

    #[test]
    fn runs_echo() {
        let job = spawn("echo hallo && echo fout 1>&2", Path::new("."), Arc::new(|| {})).unwrap();
        let mut lines: Vec<(String, bool)> = Vec::new();
        let mut st = Feed::default();
        let code = loop {
            match job.rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Msg::Out(s) => feed(&mut lines, &mut st, false, &s),
                Msg::Err(s) => feed(&mut lines, &mut st, true, &s),
                Msg::Done(c) => break c,
            }
        };
        // cmd.exe neemt de spatie voor && mee in de echo-uitvoer
        let got: Vec<(String, bool)> = lines.into_iter().map(|(s, e)| (s.trim_end().to_string(), e)).collect();
        assert!(got.contains(&("hallo".into(), false)), "{got:?}");
        assert!(got.contains(&("fout".into(), true)));
        assert_eq!(code, Some(0));
    }
}
