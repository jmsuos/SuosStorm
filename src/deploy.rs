//! Deployment, zoals in PhpStorm: bestanden uploaden naar een server via SFTP (OpenSSH,
//! inloggen met een sleutel of ssh-agent), FTP/FTPS (via curl) of naar een lokale map,
//! handmatig of automatisch bij opslaan. Daarnaast de scripts uit `package.json` en
//! `composer.json` en Docker-containers.
//!
//! Alles loopt via programma's die al op het systeem staan (`sftp`, `curl`, `docker`),
//! op een achtergronddraad. FTP-wachtwoorden worden niet opgeslagen.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Protocol {
    #[default]
    Sftp,
    Ftp,
    Ftps,
    /// lokale of gekoppelde map
    Local,
}

impl Protocol {
    pub const ALL: [Protocol; 4] = [Protocol::Sftp, Protocol::Ftp, Protocol::Ftps, Protocol::Local];
    pub fn name(self) -> &'static str {
        match self {
            Protocol::Sftp => "SFTP (SSH-sleutel)",
            Protocol::Ftp => "FTP",
            Protocol::Ftps => "FTPS (FTP met TLS)",
            Protocol::Local => "Lokale of gedeelde map",
        }
    }
    pub fn default_port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftp | Protocol::Ftps => 21,
            Protocol::Local => 0,
        }
    }
    pub fn needs_password(self) -> bool {
        matches!(self, Protocol::Ftp | Protocol::Ftps)
    }
}

/// Een server om naartoe te uploaden (per project).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// map op de server (of de lokale doelmap) die overeenkomt met `local_root`
    pub remote_root: String,
    /// map in het project (relatief, leeg = projectmap)
    pub local_root: String,
    /// bij opslaan automatisch uploaden
    pub on_save: bool,
    /// patronen (glob) die niet worden geüpload
    pub excludes: Vec<String>,
}

impl Default for Target {
    fn default() -> Self {
        Target {
            name: "Server".into(),
            protocol: Protocol::Sftp,
            host: String::new(),
            port: 22,
            user: String::new(),
            remote_root: "/var/www/html".into(),
            local_root: String::new(),
            on_save: false,
            excludes: vec![".git".into(), ".idea".into(), "node_modules".into(), ".env".into()],
        }
    }
}

impl Target {
    pub fn summary(&self) -> String {
        match self.protocol {
            Protocol::Local => self.remote_root.clone(),
            p => {
                let scheme = match p {
                    Protocol::Sftp => "sftp",
                    Protocol::Ftps => "ftps",
                    _ => "ftp",
                };
                format!("{scheme}://{}@{}:{}{}", self.user, self.host, self.port, self.remote_root)
            }
        }
    }

    fn local_base(&self, root: &Path) -> PathBuf {
        let l = self.local_root.trim().trim_matches(['/', '\\']);
        if l.is_empty() {
            root.to_path_buf()
        } else {
            root.join(l)
        }
    }

    /// Pad op de server voor een lokaal bestand; None als het buiten de gekoppelde map valt
    /// of uitgesloten is.
    pub fn remote_path(&self, root: &Path, file: &Path) -> Option<String> {
        let rel = file.strip_prefix(self.local_base(root)).ok()?;
        let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        if parts.is_empty() || self.excluded(&parts) {
            return None;
        }
        let base = self.remote_root.trim_end_matches(['/', '\\']);
        let sep = if self.protocol == Protocol::Local && base.contains('\\') { "\\" } else { "/" };
        Some(format!("{base}{sep}{}", parts.join(sep)))
    }

    fn excluded(&self, parts: &[String]) -> bool {
        let rel = parts.join("/");
        self.excludes.iter().filter(|p| !p.trim().is_empty()).any(|p| {
            let p = p.trim().trim_matches('/');
            parts.iter().any(|seg| crate::project::glob_match(p, seg)) || crate::project::glob_match(p, &rel)
        })
    }
}

/// Alle bestanden onder `dir` (recursief), zonder uitgesloten delen.
pub fn collect_files(t: &Target, root: &Path, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    if dir.is_file() {
        return if t.remote_path(root, dir).is_some() { vec![dir.to_path_buf()] } else { Vec::new() };
    }
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if t.excludes.iter().any(|x| crate::project::glob_match(x.trim().trim_matches('/'), &name)) {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if t.remote_path(root, &p).is_some() {
                out.push(p);
            }
        }
        if out.len() > 20_000 {
            break;
        }
    }
    out.sort();
    out
}

/// Bovenliggende mappen van een pad op de server ("/a/b/c.php" → ["/a", "/a/b"]).
fn parents(remote: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let parts: Vec<&str> = remote.split('/').collect();
    for (i, p) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            break;
        }
        if p.is_empty() && i == 0 {
            continue;
        }
        cur.push('/');
        cur.push_str(p);
        if !p.is_empty() {
            v.push(if remote.starts_with('/') { cur.clone() } else { cur[1..].to_string() });
        }
    }
    v
}

fn sftp_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Een regeleinde in een (map)naam zou in het batchscript een nieuwe sftp-opdracht
/// beginnen, bijv. `!opdracht` (lokaal uitvoeren). Zulke namen weigeren we.
fn sftp_name_ok(s: &str) -> Result<(), String> {
    if s.chars().any(|c| c.is_control()) {
        return Err(format!("Naam met een regeleinde of stuurteken kan niet via SFTP: {:?}", s));
    }
    Ok(())
}

/// Batchscript voor `sftp -b -`: mappen aanmaken (fouten negeren met `-`) en uploaden.
pub fn sftp_batch(pairs: &[(PathBuf, String)]) -> Result<String, String> {
    for (l, r) in pairs {
        sftp_name_ok(&l.to_string_lossy())?;
        sftp_name_ok(r)?;
    }
    let mut dirs: Vec<String> = Vec::new();
    for (_, r) in pairs {
        for d in parents(r) {
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    let mut s = String::new();
    for d in dirs {
        s.push_str(&format!("-mkdir {}\n", sftp_quote(&d)));
    }
    for (l, r) in pairs {
        s.push_str(&format!("put {} {}\n", sftp_quote(&l.to_string_lossy()), sftp_quote(r)));
    }
    Ok(s)
}

fn quiet(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = c;
}

fn sftp_cmd(t: &Target) -> Command {
    let mut c = Command::new("sftp");
    c.args(["-b", "-", "-P", &t.port.to_string(), "-o", "BatchMode=yes", "-o", "ConnectTimeout=15", "-o", "StrictHostKeyChecking=accept-new"]);
    c.arg(if t.user.is_empty() { t.host.clone() } else { format!("{}@{}", t.user, t.host) });
    quiet(&mut c);
    c
}

fn run_with_input(mut c: Command, input: &str) -> Result<String, String> {
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{} niet gevonden: {e}", c.get_program().to_string_lossy()))?;
    if let Some(mut si) = child.stdin.take() {
        use std::io::Write;
        let _ = si.write_all(input.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(if err.is_empty() { format!("mislukt (code {:?})", out.status.code()) } else { err })
    }
}

fn ftp_url(t: &Target, remote: &str) -> String {
    let path: String = remote
        .split('/')
        .map(|seg| seg.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>())
        .collect::<Vec<_>>()
        .join("/");
    let path = if path.starts_with('/') { path } else { format!("/{path}") };
    format!("ftp://{}:{}{path}", t.host, t.port)
}

/// curl-configuratie via stdin, zodat het wachtwoord niet in de procesargumenten staat.
pub fn curl_config(t: &Target, password: &str) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut s = format!("user = \"{}:{}\"\n", esc(&t.user), esc(password));
    if t.protocol == Protocol::Ftps {
        s.push_str("ssl-reqd\n");
    }
    s.push_str("ftp-create-dirs\nsilent\nshow-error\nconnect-timeout = 15\n");
    s
}

fn curl_cmd() -> Command {
    let mut c = Command::new("curl");
    c.args(["-K", "-"]);
    quiet(&mut c);
    c
}

/// Uploadt bestanden; geeft per bestand een regel voor het logboek terug.
pub fn upload(t: &Target, password: &str, pairs: &[(PathBuf, String)]) -> Result<Vec<String>, String> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    match t.protocol {
        Protocol::Local => {
            let mut log = Vec::new();
            for (l, r) in pairs {
                let dst = PathBuf::from(r);
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
                }
                std::fs::copy(l, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
                log.push(r.clone());
            }
            Ok(log)
        }
        Protocol::Sftp => {
            if t.host.trim().is_empty() {
                return Err("Geen host ingesteld.".into());
            }
            run_with_input(sftp_cmd(t), &sftp_batch(pairs)?)?;
            Ok(pairs.iter().map(|p| p.1.clone()).collect())
        }
        Protocol::Ftp | Protocol::Ftps => {
            if t.host.trim().is_empty() {
                return Err("Geen host ingesteld.".into());
            }
            let mut log = Vec::new();
            for (l, r) in pairs {
                let mut c = curl_cmd();
                c.arg("-T").arg(l).arg(ftp_url(t, r));
                run_with_input(c, &curl_config(t, password)).map_err(|e| format!("{r}: {e}"))?;
                log.push(r.clone());
            }
            Ok(log)
        }
    }
}

/// Downloadt één bestand van de server naar `local`.
pub fn download(t: &Target, password: &str, remote: &str, local: &Path) -> Result<(), String> {
    if let Some(p) = local.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    match t.protocol {
        Protocol::Local => std::fs::copy(remote, local).map(|_| ()).map_err(|e| e.to_string()),
        Protocol::Sftp => {
            sftp_name_ok(remote)?;
            sftp_name_ok(&local.to_string_lossy())?;
            let batch = format!("get {} {}\n", sftp_quote(remote), sftp_quote(&local.to_string_lossy()));
            run_with_input(sftp_cmd(t), &batch).map(|_| ())
        }
        Protocol::Ftp | Protocol::Ftps => {
            let mut c = curl_cmd();
            c.arg("-o").arg(local).arg(ftp_url(t, remote));
            run_with_input(c, &curl_config(t, password)).map(|_| ())
        }
    }
}

/// Test de verbinding (inloggen en de doelmap bekijken).
pub fn test(t: &Target, password: &str) -> Result<String, String> {
    match t.protocol {
        Protocol::Local => {
            if Path::new(&t.remote_root).is_dir() {
                Ok("Map bestaat".into())
            } else {
                Err(format!("Map bestaat niet: {}", t.remote_root))
            }
        }
        Protocol::Sftp => {
            sftp_name_ok(&t.remote_root)?;
            let out = run_with_input(sftp_cmd(t), &format!("cd {}\npwd\n", sftp_quote(&t.remote_root)))?;
            Ok(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("Verbonden").trim().to_string())
        }
        Protocol::Ftp | Protocol::Ftps => {
            let mut c = curl_cmd();
            c.arg("--list-only").arg(format!("{}/", ftp_url(t, t.remote_root.trim_end_matches('/'))));
            let out = run_with_input(c, &curl_config(t, password))?;
            Ok(format!("Verbonden ({} items in de map)", out.lines().count()))
        }
    }
}

// ───────────── scripts (npm, Composer) ─────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    /// "npm", "pnpm", "yarn", "bun" of "composer"
    pub tool: &'static str,
    pub name: String,
    /// wat het script doet (de opdracht uit het bestand)
    pub body: String,
}

impl Script {
    /// De opdracht om het script te starten.
    pub fn command(&self) -> String {
        let safe = !self.name.is_empty() && self.name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.' | '/'));
        let n = if safe { self.name.clone() } else { crate::terminal::quote(&self.name) };
        match self.tool {
            "composer" => format!("composer run-script {n}"),
            "yarn" => format!("yarn {n}"),
            "bun" => format!("bun run {n}"),
            t => format!("{t} run {n}"),
        }
    }
}

/// Welke pakketbeheerder het project gebruikt (aan de hand van het lockbestand).
pub fn js_tool(root: &Path) -> &'static str {
    if root.join("pnpm-lock.yaml").exists() {
        "pnpm"
    } else if root.join("yarn.lock").exists() {
        "yarn"
    } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
        "bun"
    } else {
        "npm"
    }
}

/// Scripts uit `package.json` en `composer.json` in de projectmap.
pub fn scripts(root: &Path) -> Vec<Script> {
    let mut out = Vec::new();
    if let Ok(s) = std::fs::read_to_string(root.join("package.json")) {
        out.extend(parse_package_json(&s, js_tool(root)));
    }
    if let Ok(s) = std::fs::read_to_string(root.join("composer.json")) {
        out.extend(parse_composer_json(&s));
    }
    out
}

pub fn parse_package_json(s: &str, tool: &'static str) -> Vec<Script> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(s) else { return Vec::new() };
    let Some(obj) = v.get("scripts").and_then(|x| x.as_object()) else { return Vec::new() };
    obj.iter().map(|(k, b)| Script { tool, name: k.clone(), body: b.as_str().unwrap_or("").to_string() }).collect()
}

pub fn parse_composer_json(s: &str) -> Vec<Script> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(s) else { return Vec::new() };
    let Some(obj) = v.get("scripts").and_then(|x| x.as_object()) else { return Vec::new() };
    obj.iter()
        .filter(|(k, _)| !k.starts_with("pre-") && !k.starts_with("post-"))
        .map(|(k, b)| {
            let body = match b {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" && "),
                _ => String::new(),
            };
            Script { tool: "composer", name: k.clone(), body }
        })
        .collect()
}

// ───────────── Docker ─────────────

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    /// docker compose-project en -service (labels)
    pub project: String,
    pub service: String,
}

impl Container {
    pub fn running(&self) -> bool {
        self.state == "running"
    }
}

/// `docker ps -a --format '{{json .}}'`: één JSON-object per regel.
pub fn parse_docker_ps(out: &str) -> Vec<Container> {
    let mut v: Vec<Container> = out
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok())
        .map(|j| {
            let g = |k: &str| j.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let labels = g("Labels");
            let label = |key: &str| {
                labels.split(',').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v.to_string())).unwrap_or_default()
            };
            Container {
                id: g("ID"),
                name: g("Names"),
                image: g("Image"),
                state: g("State").to_lowercase(),
                status: g("Status"),
                ports: g("Ports"),
                project: label("com.docker.compose.project"),
                service: label("com.docker.compose.service"),
            }
        })
        .collect();
    v.sort_by(|a, b| (&a.project, &a.name).cmp(&(&b.project, &b.name)));
    v
}

fn docker() -> Command {
    let mut c = Command::new("docker");
    quiet(&mut c);
    c
}

pub fn docker_ps() -> Result<Vec<Container>, String> {
    let out = docker()
        .args(["ps", "-a", "--format", "{{json .}}"])
        .output()
        .map_err(|_| "Docker niet gevonden. Installeer Docker Desktop of docker-ce.".to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if e.contains("daemon") || e.contains("pipe") { format!("Docker draait niet: {e}") } else { e });
    }
    Ok(parse_docker_ps(&String::from_utf8_lossy(&out.stdout)))
}

/// Een compose-bestand in de projectmap.
pub fn compose_file(root: &Path) -> Option<PathBuf> {
    ["compose.yaml", "compose.yml", "docker-compose.yml", "docker-compose.yaml"].iter().map(|f| root.join(f)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_paths() {
        let root = Path::new("/proj");
        let t = Target { remote_root: "/var/www/site/".into(), ..Default::default() };
        assert_eq!(t.remote_path(root, Path::new("/proj/src/a.php")).as_deref(), Some("/var/www/site/src/a.php"));
        assert_eq!(t.remote_path(root, Path::new("/proj/.git/config")), None);
        assert_eq!(t.remote_path(root, Path::new("/proj/node_modules/x/i.js")), None);
        assert_eq!(t.remote_path(root, Path::new("/proj/.env")), None);
        assert_eq!(t.remote_path(root, Path::new("/elders/a.php")), None);
        let t = Target { local_root: "public".into(), remote_root: "/www".into(), excludes: vec!["*.log".into(), "cache/tmp".into()], ..Default::default() };
        assert_eq!(t.remote_path(root, Path::new("/proj/public/index.php")).as_deref(), Some("/www/index.php"));
        assert_eq!(t.remote_path(root, Path::new("/proj/src/a.php")), None);
        assert_eq!(t.remote_path(root, Path::new("/proj/public/debug.log")), None);
        assert_eq!(t.remote_path(root, Path::new("/proj/public/cache/tmp")), None);
    }

    #[test]
    fn sftp_script() {
        let pairs = vec![
            (PathBuf::from("/p/a/b.php"), "/www/a/b.php".to_string()),
            (PathBuf::from("/p/a/c d.php"), "/www/a/c d.php".to_string()),
        ];
        let bad = vec![(PathBuf::from("/p/x"), "/www/a\n!id\n".to_string())];
        assert!(sftp_batch(&bad).is_err());
        assert_eq!(sftp_batch(&pairs).unwrap(), "-mkdir \"/www\"\n-mkdir \"/www/a\"\nput \"/p/a/b.php\" \"/www/a/b.php\"\nput \"/p/a/c d.php\" \"/www/a/c d.php\"\n");
        assert_eq!(parents("/a/b/c.txt"), vec!["/a", "/a/b"]);
        assert_eq!(parents("rel/x.txt"), vec!["rel"]);
    }

    #[test]
    fn ftp_bits() {
        let t = Target { protocol: Protocol::Ftps, host: "ftp.example.nl".into(), port: 21, user: "jan".into(), ..Default::default() };
        assert_eq!(ftp_url(&t, "/www/mijn map/ä.php"), "ftp://ftp.example.nl:21/www/mijn%20map/%C3%A4.php");
        let c = curl_config(&t, "ge\"heim");
        assert!(c.starts_with("user = \"jan:ge\\\"heim\"\n") && c.contains("ssl-reqd"), "{c}");
        assert_eq!(t.summary(), "ftps://jan@ftp.example.nl:21/var/www/html");
    }

    #[test]
    fn local_target_and_collect() {
        let base = std::env::temp_dir().join(format!("suos_deploy_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("proj");
        std::fs::create_dir_all(proj.join("src")).unwrap();
        std::fs::create_dir_all(proj.join("node_modules/x")).unwrap();
        std::fs::write(proj.join("src/a.php"), "a").unwrap();
        std::fs::write(proj.join("index.php"), "i").unwrap();
        std::fs::write(proj.join("node_modules/x/i.js"), "n").unwrap();
        let dest = base.join("doel");
        let t = Target { protocol: Protocol::Local, remote_root: dest.display().to_string(), ..Default::default() };
        let files = collect_files(&t, &proj, &proj);
        assert_eq!(files, vec![proj.join("index.php"), proj.join("src").join("a.php")]);
        let pairs: Vec<(PathBuf, String)> = files.iter().map(|f| (f.clone(), t.remote_path(&proj, f).unwrap())).collect();
        let log = upload(&t, "", &pairs).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(std::fs::read_to_string(dest.join("src").join("a.php")).unwrap(), "a");
        assert!(test(&t, "").is_ok());
        download(&t, "", &dest.join("index.php").display().to_string(), &base.join("terug.php")).unwrap();
        assert_eq!(std::fs::read_to_string(base.join("terug.php")).unwrap(), "i");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scripts_and_docker() {
        let p = parse_package_json(r#"{"scripts": {"dev": "vite", "build": "vite build"}}"#, "pnpm");
        assert_eq!(p.len(), 2);
        assert_eq!(p.iter().find(|s| s.name == "build").unwrap().command(), "pnpm run build");
        let c = parse_composer_json(r#"{"scripts": {"test": ["phpunit", "phpstan"], "post-install-cmd": "x", "cs": "php-cs-fixer fix"}}"#);
        assert_eq!(c.len(), 2);
        assert_eq!(c.iter().find(|s| s.name == "test").unwrap().body, "phpunit && phpstan");
        assert_eq!(c[0].command(), "composer run-script cs");
        assert_eq!(Script { tool: "yarn", name: "dev".into(), body: String::new() }.command(), "yarn dev");
        let ps = r#"{"ID":"abc","Image":"mysql:8","Labels":"com.docker.compose.project=shop,com.docker.compose.service=db","Names":"shop-db-1","Ports":"0.0.0.0:3306->3306/tcp","State":"running","Status":"Up 2 hours"}
{"ID":"def","Image":"nginx","Labels":"","Names":"los","Ports":"","State":"exited","Status":"Exited (0) 3 days ago"}"#;
        let cs = parse_docker_ps(ps);
        assert_eq!(cs.len(), 2);
        assert_eq!(cs[0].name, "los");
        assert!(!cs[0].running());
        assert_eq!((cs[1].project.as_str(), cs[1].service.as_str()), ("shop", "db"));
        assert!(cs[1].running());
    }
}
