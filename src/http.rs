//! HTTP-client voor `.http`-bestanden (zoals in PhpStorm en VS Code REST Client).
//! Verzoeken staan onder elkaar, gescheiden door `###`. Uitvoeren gaat via `curl`,
//! dat sinds Windows 10 standaard aanwezig is.
//!
//! ```text
//! @basis = https://example.com
//!
//! ### Gebruikers ophalen
//! GET {{basis}}/api/users?page=1
//! Accept: application/json
//!
//! ### Aanmaken
//! POST {{basis}}/api/users
//! Content-Type: application/json
//!
//! {"naam": "Jan"}
//! ```

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// naam achter `###` (of de verzoekregel)
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// regel (0-gebaseerd) van de verzoekregel
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    /// bijv. "HTTP/1.1 200 OK"
    pub status_line: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub millis: u128,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().rev().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1.as_str())
    }

    /// Body, als JSON netjes ingesprongen.
    pub fn pretty_body(&self) -> String {
        let json = self.header("content-type").map(|c| c.contains("json")).unwrap_or(false)
            || matches!(self.body.trim_start().chars().next(), Some('{') | Some('['));
        if json {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&self.body) {
                if let Ok(s) = serde_json::to_string_pretty(&v) {
                    return s;
                }
            }
        }
        self.body.clone()
    }
}

const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT"];

fn is_comment(l: &str) -> bool {
    let t = l.trim_start();
    (t.starts_with('#') && !t.starts_with("###")) || t.starts_with("//")
}

/// Vervangt `{{naam}}` door de waarde van de variabele (onbekende blijven staan).
pub fn substitute(s: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find("{{") {
        let Some(b) = rest[a + 2..].find("}}") else { break };
        let name = rest[a + 2..a + 2 + b].trim();
        out.push_str(&rest[..a]);
        match vars.get(name) {
            Some(v) => out.push_str(v),
            None => out.push_str(&rest[a..a + 2 + b + 2]),
        }
        rest = &rest[a + 2 + b + 2..];
    }
    out.push_str(rest);
    out
}

/// Alle verzoeken in een `.http`-bestand, met variabelen (`@naam = waarde`) ingevuld.
pub fn parse(text: &str) -> Vec<Request> {
    let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut vars: HashMap<String, String> = HashMap::new();
    // variabelen mogen overal staan (buiten een body); eerst allemaal verzamelen
    for l in &lines {
        let t = l.trim();
        if let Some(rest) = t.strip_prefix('@') {
            if let Some((k, v)) = rest.split_once('=') {
                vars.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    // blokken tussen `###`
    let mut blocks: Vec<(String, usize, usize)> = Vec::new(); // (naam, eerste regel, eind)
    let mut start = 0;
    let mut name = String::new();
    for (i, l) in lines.iter().enumerate() {
        if l.trim_start().starts_with("###") {
            blocks.push((std::mem::take(&mut name), start, i));
            name = l.trim_start().trim_start_matches('#').trim().to_string();
            start = i + 1;
        }
    }
    blocks.push((name, start, lines.len()));
    let mut out = Vec::new();
    for (name, a, b) in blocks {
        let mut i = a;
        // verzoekregel: eerste regel die geen commentaar, variabele of leeg is
        while i < b && (lines[i].trim().is_empty() || is_comment(lines[i]) || lines[i].trim_start().starts_with('@')) {
            i += 1;
        }
        if i >= b {
            continue;
        }
        let req_line = substitute(lines[i].trim(), &vars);
        let mut parts = req_line.split_whitespace();
        let first = parts.next().unwrap_or("");
        let (method, url) = if METHODS.contains(&first.to_ascii_uppercase().as_str()) {
            (first.to_ascii_uppercase(), parts.next().unwrap_or("").to_string())
        } else {
            ("GET".to_string(), first.to_string())
        };
        let line = i;
        i += 1;
        // vervolg van de URL op volgende regels die met ? of & beginnen
        let mut url = url;
        while i < b && matches!(lines[i].trim_start().chars().next(), Some('?') | Some('&')) {
            url.push_str(&substitute(lines[i].trim(), &vars));
            i += 1;
        }
        let mut headers = Vec::new();
        while i < b && !lines[i].trim().is_empty() {
            if !is_comment(lines[i]) {
                if let Some((k, v)) = lines[i].split_once(':') {
                    headers.push((k.trim().to_string(), substitute(v.trim(), &vars)));
                }
            }
            i += 1;
        }
        let body: Vec<&str> = lines[i.min(b)..b].iter().copied().filter(|l| !is_comment(l)).collect();
        let body = substitute(body.join("\n").trim(), &vars);
        let name = if name.is_empty() { format!("{method} {url}") } else { name };
        out.push(Request { name, method, url, headers, body, line });
    }
    out
}

/// Het verzoek waar regel `line` (0-gebaseerd) in valt.
pub fn request_at(text: &str, line: usize) -> Option<Request> {
    let reqs = parse(text);
    // blokgrenzen: een verzoek loopt tot het volgende `###`
    let lines: Vec<&str> = text.split('\n').collect();
    let block_start = |l: usize| lines[..=l.min(lines.len().saturating_sub(1))].iter().rposition(|x| x.trim_start().starts_with("###"));
    let cur = block_start(line);
    reqs.into_iter().find(|r| block_start(r.line) == cur)
}

/// Argumenten voor curl. De body gaat via stdin (`--data-binary @-`).
pub fn curl_args(r: &Request) -> Vec<String> {
    let mut a: Vec<String> = vec!["-sS".into(), "-i".into(), "--max-time".into(), "120".into()];
    if r.method == "HEAD" {
        a.push("-I".into());
    } else {
        a.extend(["-X".into(), r.method.clone()]);
    }
    for (k, v) in &r.headers {
        a.extend(["-H".into(), format!("{k}: {v}")]);
    }
    if !r.body.is_empty() {
        a.extend(["--data-binary".into(), "@-".into()]);
    }
    a.push(r.url.clone());
    a
}

/// Leest de uitvoer van `curl -i`: neemt het laatste kopblok (na 100 Continue of omleidingen).
pub fn parse_response(raw: &str) -> Response {
    let mut rest = raw;
    let mut head = "";
    loop {
        let sep = rest.find("\r\n\r\n").map(|p| (p, 4)).or_else(|| rest.find("\n\n").map(|p| (p, 2)));
        let Some((p, n)) = sep else {
            if rest.starts_with("HTTP/") {
                head = rest;
                rest = "";
            }
            break;
        };
        head = &rest[..p];
        rest = &rest[p + n..];
        if !rest.starts_with("HTTP/") {
            break;
        }
    }
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("").trim().to_string();
    let status = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    Response { status_line, status, headers, body: rest.to_string(), millis: 0 }
}

/// Voert het verzoek uit met curl (blokkerend; gebruik een thread).
pub fn send(curl: &str, r: &Request) -> Result<Response, String> {
    if !r.url.starts_with("http://") && !r.url.starts_with("https://") {
        return Err(format!("Ongeldige URL: {}", r.url));
    }
    let mut c = Command::new(curl);
    c.args(curl_args(r)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let t = Instant::now();
    let mut child = c.spawn().map_err(|e| format!("curl kon niet starten: {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(r.body.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let millis = t.elapsed().as_millis();
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if e.is_empty() { format!("curl stopte met code {:?}", out.status.code()) } else { e });
    }
    let mut resp = parse_response(&String::from_utf8_lossy(&out.stdout));
    resp.millis = millis;
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "@basis = https://example.com\n@token=abc\n\n### Lijst\nGET {{basis}}/api/users\n  ?page=1\n  &size=10\nAccept: application/json\n# commentaar\nAuthorization: Bearer {{token}}\n\n### Nieuw\nPOST {{basis}}/api/users HTTP/1.1\nContent-Type: application/json\n\n{\"naam\": \"{{token}}\"}\n\n###\nhttps://example.com/ping\n";

    #[test]
    fn parsing() {
        let r = parse(FILE);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].name, "Lijst");
        assert_eq!(r[0].method, "GET");
        assert_eq!(r[0].url, "https://example.com/api/users?page=1&size=10");
        assert_eq!(r[0].headers, vec![("Accept".into(), "application/json".into()), ("Authorization".into(), "Bearer abc".into())]);
        assert_eq!(r[0].body, "");
        assert_eq!(r[0].line, 4);
        assert_eq!(r[1].method, "POST");
        assert_eq!(r[1].url, "https://example.com/api/users");
        assert_eq!(r[1].body, "{\"naam\": \"abc\"}");
        assert_eq!(r[2].method, "GET");
        assert_eq!(r[2].name, "GET https://example.com/ping");
        // regel → verzoek
        assert_eq!(request_at(FILE, 9).unwrap().name, "Lijst");
        assert_eq!(request_at(FILE, 15).unwrap().name, "Nieuw");
        assert_eq!(request_at(FILE, 19).unwrap().url, "https://example.com/ping");
        assert!(request_at(FILE, 0).is_none());
        assert_eq!(substitute("{{x}} {{ onbekend }}", &HashMap::from([("x".into(), "1".into())])), "1 {{ onbekend }}");
    }

    #[test]
    fn curl_and_response() {
        let r = &parse(FILE)[1];
        let a = curl_args(r);
        assert!(a.windows(2).any(|w| w[0] == "-X" && w[1] == "POST"));
        assert!(a.windows(2).any(|w| w[0] == "-H" && w[1] == "Content-Type: application/json"));
        assert!(a.contains(&"@-".to_string()));
        assert_eq!(a.last().unwrap(), "https://example.com/api/users");
        let raw = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Created\r\nContent-Type: application/json\r\nX-A: 1\r\n\r\n{\"id\":7,\"naam\":\"Jan\"}";
        let resp = parse_response(raw);
        assert_eq!(resp.status, 201);
        assert_eq!(resp.status_line, "HTTP/1.1 201 Created");
        assert_eq!(resp.header("content-type"), Some("application/json"));
        assert_eq!(resp.body, "{\"id\":7,\"naam\":\"Jan\"}");
        assert!(resp.pretty_body().contains("\n  \"id\": 7"));
        let head = parse_response("HTTP/2 204\r\nServer: x\r\n");
        assert_eq!(head.status, 204);
        assert_eq!(head.body, "");
    }

    /// Echt verzoek met curl naar een kleine server op 127.0.0.1 (geen internet nodig).
    #[test]
    fn real_curl() {
        use std::io::{BufRead, BufReader, Read};
        let Some(curl) = crate::lsp::find_program("curl") else {
            eprintln!("curl niet gevonden; test overgeslagen");
            return;
        };
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut rd = BufReader::new(s.try_clone().unwrap());
            let mut first = String::new();
            rd.read_line(&mut first).unwrap();
            let mut len = 0;
            let mut auth = String::new();
            loop {
                let mut h = String::new();
                rd.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                let lower = h.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if lower.starts_with("x-token:") {
                    auth = h.trim().to_string();
                }
            }
            let mut body = vec![0u8; len];
            rd.read_exact(&mut body).unwrap();
            let reply = format!("{{\"ontvangen\":{},\"regel\":\"{}\",\"auth\":\"{}\"}}", String::from_utf8_lossy(&body), first.trim(), auth);
            let mut s = s;
            use std::io::Write;
            write!(s, "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", reply.len(), reply).unwrap();
        });
        let file = format!("@poort = {port}\n### maken\nPOST http://127.0.0.1:{{{{poort}}}}/api?x=1\nX-Token: geheim\nContent-Type: application/json\n\n{{\"a\": 1}}\n");
        let req = request_at(&file, 3).unwrap();
        let resp = send(&curl.to_string_lossy(), &req).unwrap();
        server.join().unwrap();
        assert_eq!(resp.status, 201);
        let v: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
        assert_eq!(v["ontvangen"]["a"], 1);
        assert_eq!(v["regel"], "POST /api?x=1 HTTP/1.1");
        assert_eq!(v["auth"], "X-Token: geheim");
        assert!(send("curl", &Request { url: "ftp://x".into(), ..req }).is_err());
    }
}
