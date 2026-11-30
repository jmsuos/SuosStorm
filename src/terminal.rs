//! Ingebouwde terminal: voert commando's uit via cmd.exe (Windows) of sh,
//! en streamt stdout/stderr regel voor regel terug.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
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
}

impl Job {
    pub fn kill(&self) {
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
    }
}

fn shell_command(cmd: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("cmd");
        c.arg("/D").arg("/S").arg("/C");
        c.raw_arg(format!("\"{cmd}\""));
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    }
}

fn pump<R: Read + Send + 'static>(r: R, tx: Sender<Msg>, err: bool, repaint: Repaint) {
    thread::spawn(move || {
        let mut rd = BufReader::new(r);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match rd.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let mut s = String::from_utf8_lossy(&buf).into_owned();
                    while s.ends_with('\n') || s.ends_with('\r') {
                        s.pop();
                    }
                    let m = if err { Msg::Err(s) } else { Msg::Out(s) };
                    if tx.send(m).is_err() {
                        break;
                    }
                    repaint();
                }
            }
        }
    });
}

pub fn spawn(cmd: &str, cwd: &Path, repaint: Repaint) -> std::io::Result<Job> {
    let mut c = shell_command(cmd);
    c.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn()?;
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
    Ok(Job { rx, child })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_echo() {
        let job = spawn("echo hallo && echo fout 1>&2", Path::new("."), Arc::new(|| {})).unwrap();
        let mut got = Vec::new();
        loop {
            let m = job.rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let done = matches!(m, Msg::Done(_));
            got.push(m);
            if done {
                break;
            }
        }
        // cmd.exe neemt de spatie voor && mee in de echo-uitvoer
        let got: Vec<Msg> = got
            .into_iter()
            .map(|m| match m {
                Msg::Out(s) => Msg::Out(s.trim_end().to_string()),
                Msg::Err(s) => Msg::Err(s.trim_end().to_string()),
                d => d,
            })
            .collect();
        assert!(got.contains(&Msg::Out("hallo".into())), "{got:?}");
        assert!(got.contains(&Msg::Err("fout".into())));
        assert_eq!(got.last(), Some(&Msg::Done(Some(0))));
    }
}
