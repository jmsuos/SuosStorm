//! Automatisch bijwerken via GitHub Releases, zoals in SecureSpeak.
//!
//! De nieuwe versie wordt geïnstalleerd op dezelfde manier als de draaiende kopie:
//! - Windows, geïnstalleerd met de setup: de nieuwe setup draait stil nadat SuosStorm
//!   is afgesloten en start SuosStorm daarna opnieuw (`/UPDATE=1`).
//! - Windows portable: de .exe wordt ter plekke vervangen.
//! - Linux .deb (`/usr/bin/suosstorm`): `pkexec dpkg -i` (vraagt om je wachtwoord).
//! - Linux-programma in een beschrijfbare map: vervangen uit de .tar.gz.
//! - macOS: `SuosStorm.app` in een beschrijfbare map wordt vervangen uit de .zip.
//!
//! Elke download wordt gecontroleerd tegen `SHA256SUMS` van de release (en de
//! SHA-256 die GitHub zelf opgeeft). Staan er ondertekensleutels in
//! `installer/signing-keys.pem`, dan moet `SHA256SUMS.sig` een geldige
//! Ed25519-handtekening van een van die sleutels zijn.
//!
//! Netwerk en uitpakken gaan via `curl` en `tar`/`ditto`, die op Windows 10+, macOS
//! en Ubuntu/Mint standaard aanwezig zijn; zo heeft SuosStorm geen eigen TLS nodig.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// De GitHub-repository waarin releases verschijnen.
pub const REPO: &str = "jmsuos/SuosStorm";

const MAX_DOWNLOAD: u64 = 300 << 20;

/// Ingebouwde publieke sleutels (PEM, "PUBLIC KEY"); leeg = handtekening niet verplicht.
pub(crate) const SIGNING_KEYS: &str = include_str!("../installer/signing-keys.pem");

/// Hoe de draaiende kopie is geïnstalleerd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // welke vormen voorkomen hangt af van het platform
pub enum Kind {
    /// Kan zichzelf niet bijwerken: toon de downloadpagina.
    Manual,
    WinInstaller,
    WinPortable,
    LinuxDeb,
    LinuxBinary,
    MacApp,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Manual => "handmatig",
            Kind::WinInstaller => "installatie",
            Kind::WinPortable => "portable",
            Kind::LinuxDeb => "deb-pakket",
            Kind::LinuxBinary => "programma",
            Kind::MacApp => "app",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    #[serde(default)]
    pub size: u64,
    /// "sha256:…" (nieuwere GitHub-API)
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    #[serde(rename = "body", default)]
    pub notes: Option<String>,
    #[serde(rename = "html_url", default)]
    pub url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    /// Versie zonder "v" ervoor.
    pub fn version(&self) -> String {
        self.tag.trim_start_matches('v').trim_start_matches('.').to_string()
    }
    pub(crate) fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Bijwerker voor het draaiende programma.
#[derive(Clone, Debug)]
pub struct Updater {
    pub current: String,
    pub exe: PathBuf,
    pub kind: Kind,
    /// Waarom `kind` Manual is.
    pub reason: String,
    pub work_dir: PathBuf,
    pub arch: &'static str,
}

impl Updater {
    pub fn new(current: &str, work_dir: PathBuf) -> Self {
        let exe = std::env::current_exe().unwrap_or_default();
        let exe = std::fs::canonicalize(&exe).map(strip_verbatim).unwrap_or(exe);
        let (kind, reason) = detect(&exe);
        Updater { current: current.to_string(), exe, kind, reason, work_dir, arch: arch() }
    }

    /// Ruimt resten van een vorige update op (oude .exe, downloads).
    pub fn cleanup(&self) {
        let _ = std::fs::remove_file(with_suffix(&self.exe, ".old"));
        if let Some(b) = app_bundle(&self.exe) {
            let _ = std::fs::remove_dir_all(with_suffix(&b, ".old"));
        }
        let _ = std::fs::remove_dir_all(&self.work_dir);
    }

    /// Een ontwikkelbuild ("1.0.0-dev") wordt nooit automatisch bijgewerkt.
    pub fn is_dev(&self) -> bool {
        self.current.contains("-dev") || parse(&self.current).is_none()
    }

    pub fn newer(&self, r: &Release) -> bool {
        compare(&r.version(), &self.current) == std::cmp::Ordering::Greater
    }

    /// Het bestand dat deze installatie uit een release nodig heeft.
    pub fn asset_name(&self, v: &str) -> Option<String> {
        Some(match self.kind {
            Kind::WinInstaller => format!("SuosStorm-Setup-{v}.exe"),
            Kind::WinPortable => format!("SuosStorm-{v}-portable.exe"),
            Kind::LinuxDeb => format!("suosstorm_{v}_{}.deb", self.arch),
            Kind::LinuxBinary => format!("suosstorm-{v}-linux.tar.gz"),
            Kind::MacApp => format!("SuosStorm-{v}-macos.zip"),
            Kind::Manual => return None,
        })
    }

    /// Haalt de laatste stabiele release op.
    pub fn latest(&self) -> Result<Release, String> {
        let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
        let body = fetch(&url, &self.current, true)?;
        let r: Release = serde_json::from_slice(&body).map_err(|e| format!("Release-informatie onleesbaar: {e}"))?;
        if r.draft || r.prerelease || r.tag.is_empty() {
            return Err("Geen stabiele release gevonden.".into());
        }
        Ok(r)
    }

    /// Downloadt en controleert de update en installeert hem waar dat al kan (bestand
    /// vervangen, dpkg), zodat fouten gemeld worden terwijl SuosStorm nog open is.
    /// `progress` krijgt (gedaan, totaal) in bytes.
    pub fn prepare(&self, r: &Release, progress: &dyn Fn(u64, u64)) -> Result<Pending, String> {
        if self.kind == Kind::Manual {
            return Err(self.reason.clone());
        }
        let v = r.version();
        let name = self.asset_name(&v).unwrap_or_default();
        let asset = r.asset(&name).ok_or_else(|| format!("Release {} heeft geen {name}.", r.tag))?;
        let sums = r
            .asset("SHA256SUMS")
            .ok_or("Release heeft geen SHA256SUMS; een niet-gecontroleerde download wordt niet geïnstalleerd.")?;
        let sums_body = fetch(&sums.url, &self.current, false)?;
        let keys = parse_keys(SIGNING_KEYS)?;
        if !keys.is_empty() {
            let sig = r.asset("SHA256SUMS.sig").ok_or("Deze release is niet ondertekend; hij wordt niet geïnstalleerd.")?;
            let sig_body = fetch(&sig.url, &self.current, false)?;
            verify_sums(&sums_body, &sig_body, &keys)?;
        }
        let want = checksum_for(&String::from_utf8_lossy(&sums_body), &name)?;
        if let Some(d) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
            if !d.eq_ignore_ascii_case(&want) {
                return Err(format!("SHA256SUMS komt niet overeen met de controlesom van GitHub voor {name}."));
            }
        }
        std::fs::create_dir_all(&self.work_dir).map_err(|e| e.to_string())?;
        let file = self.work_dir.join(&name);
        download(&asset.url, &file, asset.size, &self.current, progress)?;
        let got = sha256_file(&file)?;
        if got != want {
            let _ = std::fs::remove_file(&file);
            return Err("Controlesom klopt niet: de download is beschadigd of gewijzigd.".into());
        }
        let mut p = Pending { version: v, kind: self.kind, file: file.clone() };
        match self.kind {
            Kind::WinPortable => {
                swap_exe(&self.exe, &file)?;
                p.file = self.exe.clone();
            }
            Kind::LinuxBinary => {
                swap_from_tarball(&self.exe, &file, &self.work_dir)?;
                p.file = self.exe.clone();
            }
            Kind::LinuxDeb => {
                install_deb(&file)?;
                p.file = self.exe.clone();
            }
            Kind::MacApp => {
                let bundle = app_bundle(&self.exe).ok_or("SuosStorm.app niet gevonden.")?;
                swap_bundle(&bundle, &file)?;
                p.file = bundle;
            }
            Kind::WinInstaller | Kind::Manual => {}
        }
        Ok(p)
    }
}

/// Een gedownloade en gecontroleerde update, klaar om af te ronden zodra SuosStorm sluit.
#[derive(Clone, Debug)]
pub struct Pending {
    pub version: String,
    kind: Kind,
    file: PathBuf,
}

impl Pending {
    /// Start de bijgewerkte SuosStorm (of de setup, die hem daarna start).
    /// Roep dit aan vlak voor het afsluiten; `args` gaan mee naar de nieuwe SuosStorm.
    pub fn finish(&self, args: &[String]) -> Result<(), String> {
        let mut cmd = match self.kind {
            Kind::WinInstaller => {
                let mut c = Command::new(&self.file);
                c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/UPDATE=1"]);
                c
            }
            Kind::MacApp => {
                let mut c = Command::new("open");
                c.arg("-n").arg(&self.file).arg("--args").arg("--na-update").args(args);
                c
            }
            _ => {
                let mut c = Command::new(&self.file);
                c.arg("--na-update").args(args);
                c
            }
        };
        detach(&mut cmd);
        cmd.spawn().map(|_| ()).map_err(|e| format!("Kon de update niet starten: {e}"))
    }
}

// ───────────── installatievorm herkennen ─────────────

#[cfg(windows)]
fn detect(exe: &Path) -> (Kind, String) {
    let dir = exe.parent().unwrap_or(Path::new("."));
    if dir.join("unins000.exe").exists() {
        return (Kind::WinInstaller, String::new());
    }
    if writable(dir) {
        return (Kind::WinPortable, String::new());
    }
    (Kind::Manual, format!("SuosStorm kan niet schrijven in {}; download de nieuwe versie van GitHub.", dir.display()))
}

#[cfg(target_os = "macos")]
fn detect(exe: &Path) -> (Kind, String) {
    let Some(b) = app_bundle(exe) else {
        return (Kind::Manual, "Start SuosStorm vanuit SuosStorm.app om automatisch bij te werken.".into());
    };
    let s = b.to_string_lossy();
    if s.contains("/AppTranslocation/") || s.starts_with("/Volumes/") {
        return (Kind::Manual, "Sleep SuosStorm naar de map Programma's om automatisch bij te werken.".into());
    }
    let parent = b.parent().unwrap_or(Path::new("/"));
    if !writable(parent) {
        return (Kind::Manual, format!("SuosStorm kan niet schrijven in {}; download de nieuwe versie van GitHub.", parent.display()));
    }
    (Kind::MacApp, String::new())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn detect(exe: &Path) -> (Kind, String) {
    if exe == Path::new("/usr/bin/suosstorm") && Path::new("/var/lib/dpkg/info/suosstorm.list").exists() {
        if find_in_path("pkexec").is_none() {
            return (Kind::Manual, "Voor het installeren is pkexec (policykit-1) nodig; download het nieuwe .deb-pakket van GitHub.".into());
        }
        return (Kind::LinuxDeb, String::new());
    }
    let dir = exe.parent().unwrap_or(Path::new("."));
    if writable(dir) {
        return (Kind::LinuxBinary, String::new());
    }
    (Kind::Manual, format!("SuosStorm kan niet schrijven in {}; werk bij met je pakketbeheerder of download van GitHub.", dir.display()))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn find_in_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|f| f.is_file()))
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".suosstorm-schrijftest-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        a => a,
    }
}

/// `\\?\C:\…` (van canonicalize op Windows) terug naar `C:\…`.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// De `.app`-map waaruit het programma draait.
pub fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let s = exe.to_string_lossy();
    let i = s.rfind(".app/Contents/MacOS/")?;
    Some(PathBuf::from(&s[..i + 4]))
}

#[cfg(windows)]
fn detach(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
}

#[cfg(unix)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = cmd;
}

// ───────────── netwerk (curl) ─────────────

fn curl(ua: &str) -> Command {
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--proto", "=https", "--max-time", "600", "-A"]).arg(format!("SuosStorm/{ua}"));
    quiet(&mut c);
    c
}

fn curl_error(code: Option<i32>, stderr: &[u8], url: &str) -> String {
    let err = String::from_utf8_lossy(stderr);
    if err.contains("404") {
        return "Nog geen release gepubliceerd (of de repository is niet openbaar).".into();
    }
    if err.contains("403") || err.contains("429") {
        return "GitHub beperkt het aantal controles; probeer het later opnieuw.".into();
    }
    match code {
        Some(6) | Some(7) | Some(28) | Some(35) => "GitHub is niet bereikbaar; controleer je internetverbinding.".into(),
        _ => {
            let host = url.split('/').nth(2).unwrap_or(url);
            format!("Ophalen van {host} mislukt: {}", err.trim())
        }
    }
}

pub(crate) fn fetch(url: &str, ua: &str, api: bool) -> Result<Vec<u8>, String> {
    let mut c = curl(ua);
    if api {
        c.args(["-H", "Accept: application/vnd.github+json"]);
    }
    let out = c.arg(url).output().map_err(|e| format!("curl niet gevonden ({e}); download de update van GitHub."))?;
    if !out.status.success() {
        return Err(curl_error(out.status.code(), &out.stderr, url));
    }
    if out.stdout.len() > 4 << 20 {
        return Err("Antwoord van GitHub is onverwacht groot.".into());
    }
    Ok(out.stdout)
}

pub(crate) fn download(url: &str, dst: &Path, size: u64, ua: &str, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    if size > MAX_DOWNLOAD {
        return Err("De download is onverwacht groot.".into());
    }
    let part = with_suffix(dst, ".part");
    let mut child = curl(ua)
        .arg("--max-filesize")
        .arg(MAX_DOWNLOAD.to_string())
        .arg("-o")
        .arg(&part)
        .arg(url)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl niet gevonden ({e})."))?;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            let mut err = Vec::new();
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_end(&mut err);
            }
            if !status.success() {
                let _ = std::fs::remove_file(&part);
                return Err(curl_error(status.code(), &err, url));
            }
            break;
        }
        let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        progress(done, size);
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    progress(done, done);
    let _ = std::fs::remove_file(dst);
    std::fs::rename(&part, dst).map_err(|e| e.to_string())
}

pub fn sha256_file(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Controlesom voor `name` uit een SHA256SUMS-bestand (`<hex>  <naam>`).
pub fn checksum_for(sums: &str, name: &str) -> Result<String, String> {
    for line in sums.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() == 2 && f[1].trim_start_matches('*') == name && f[0].len() == 64 && f[0].chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(f[0].to_ascii_lowercase());
        }
    }
    Err(format!("SHA256SUMS heeft geen regel voor {name}."))
}

// ───────────── handtekening (Ed25519) ─────────────

/// Leest Ed25519-sleutels uit PEM-blokken "PUBLIC KEY" (SPKI); tekst eromheen telt niet.
pub fn parse_keys(pem: &str) -> Result<Vec<[u8; 32]>, String> {
    let mut keys = Vec::new();
    let mut rest = pem;
    while let Some(i) = rest.find("-----BEGIN ") {
        let after = &rest[i + 11..];
        let label_end = after.find("-----").ok_or("Onvolledig PEM-blok.")?;
        let label = &after[..label_end];
        if label != "PUBLIC KEY" {
            return Err(format!("Onverwacht PEM-blok {label:?} (hier horen alleen publieke sleutels)."));
        }
        let body_start = &after[label_end + 5..];
        let end = body_start.find("-----END").ok_or("PEM-blok zonder einde.")?;
        let b64: String = body_start[..end].chars().filter(|c| !c.is_whitespace()).collect();
        let der = crate::debug::b64_decode(&b64);
        // SPKI voor Ed25519: 30 2a 30 05 06 03 2b 65 70 03 21 00 <32 bytes>
        const PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
        if der.len() != 44 || der[..12] != PREFIX {
            return Err("De ondertekensleutel is geen Ed25519-sleutel.".into());
        }
        let mut k = [0u8; 32];
        k.copy_from_slice(&der[12..]);
        keys.push(k);
        rest = &body_start[end + 8..];
    }
    Ok(keys)
}

/// Controleert een base64 Ed25519-handtekening over de bytes van SHA256SUMS.
pub fn verify_sums(sums: &[u8], sig: &[u8], keys: &[[u8; 32]]) -> Result<(), String> {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let raw = crate::debug::b64_decode(String::from_utf8_lossy(sig).trim());
    let Ok(arr) = <[u8; 64]>::try_from(raw.as_slice()) else {
        return Err("De handtekening van de release is ongeldig van vorm.".into());
    };
    let sig = Signature::from_bytes(&arr);
    for k in keys {
        if let Ok(vk) = VerifyingKey::from_bytes(k) {
            if vk.verify(sums, &sig).is_ok() {
                return Ok(());
            }
        }
    }
    Err("De handtekening klopt niet: deze update is niet door de makers van SuosStorm ondertekend.".into())
}

// ───────────── vervangen ─────────────

/// Vervangt `exe` door `new_file`. Op Windows wordt de draaiende .exe eerst
/// hernoemd naar .old (hernoemen mag, overschrijven niet).
fn swap_exe(exe: &Path, new_file: &Path) -> Result<(), String> {
    let dir = exe.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.new", exe.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::copy(new_file, &tmp).map_err(|e| format!("Kan niet schrijven in {}: {e}", dir.display()))?;
    replace(exe, &tmp)
}

fn replace(exe: &Path, tmp: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(tmp, std::fs::Permissions::from_mode(0o755));
        // POSIX: hernoemen over het draaiende programma is atomair en veilig
        std::fs::rename(tmp, exe).map_err(|e| {
            let _ = std::fs::remove_file(tmp);
            e.to_string()
        })
    }
    #[cfg(not(unix))]
    {
        let old = with_suffix(exe, ".old");
        let _ = std::fs::remove_file(&old);
        if let Err(e) = std::fs::rename(exe, &old) {
            let _ = std::fs::remove_file(tmp);
            return Err(e.to_string());
        }
        if let Err(e) = std::fs::rename(tmp, exe) {
            let _ = std::fs::rename(&old, exe);
            let _ = std::fs::remove_file(tmp);
            return Err(e.to_string());
        }
        Ok(())
    }
}

fn swap_from_tarball(exe: &Path, tarball: &Path, work: &Path) -> Result<(), String> {
    let member = if arch() == "arm64" { "suosstorm-arm64" } else { "suosstorm" };
    let dir = work.join("uitgepakt");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = Command::new("tar")
        .arg("-xzf")
        .arg(tarball)
        .arg("-C")
        .arg(&dir)
        .arg(member)
        .output()
        .map_err(|e| format!("tar niet gevonden: {e}"))?;
    if !out.status.success() {
        return Err(format!("De download bevat geen {member}."));
    }
    let new = dir.join(member);
    if !new.is_file() {
        return Err(format!("De download bevat geen {member}."));
    }
    swap_exe(exe, &new)
}

fn install_deb(deb: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // dpkg draait als root en moet het bestand kunnen lezen
        if let Some(d) = deb.parent() {
            let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::set_permissions(deb, std::fs::Permissions::from_mode(0o644));
    }
    let out = Command::new("pkexec")
        .arg("/usr/bin/dpkg")
        .arg("-i")
        .arg(deb)
        .output()
        .map_err(|_| "pkexec is niet geïnstalleerd; installeer het .deb-pakket zelf.".to_string())?;
    if !out.status.success() {
        if matches!(out.status.code(), Some(126) | Some(127)) {
            return Err("Installatie geannuleerd (geen toestemming als beheerder).".into());
        }
        let msg = String::from_utf8_lossy(&out.stderr);
        let msg = msg.trim();
        let tail: String = msg.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(format!("dpkg mislukt: {tail}"));
    }
    Ok(())
}

/// Vervangt een .app-map door die uit een zip (SuosStorm.app/...). Het draaiende
/// programma blijft uit de oude map draaien, die naar `<map>.old` gaat.
fn swap_bundle(bundle: &Path, zip: &Path) -> Result<(), String> {
    let parent = bundle.parent().ok_or("Ongeldige app-map.")?;
    let tmp = parent.join(format!(".suosstorm-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("Kan niet schrijven in {}: {e}", parent.display()))?;
    let result = (|| {
        let out = Command::new("ditto")
            .args(["-x", "-k"])
            .arg(zip)
            .arg(&tmp)
            .output()
            .map_err(|e| format!("ditto niet gevonden: {e}"))?;
        if !out.status.success() {
            return Err("De download kon niet worden uitgepakt.".to_string());
        }
        let new_app = tmp.join("SuosStorm.app");
        if !new_app.join("Contents").join("MacOS").is_dir() {
            return Err("De download bevat geen SuosStorm-app.".into());
        }
        let old = with_suffix(bundle, ".old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(bundle, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&new_app, bundle) {
            let _ = std::fs::rename(&old, bundle);
            return Err(e.to_string());
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

// ───────────── versies ─────────────

/// (kern, pre-release-delen); None als het geen versie is.
fn parse(v: &str) -> Option<([u64; 3], Vec<String>)> {
    let v = v.trim().trim_start_matches('v').trim_start_matches('.');
    let v = v.split('+').next().unwrap_or(v);
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, p.split('.').map(String::from).collect()),
        None => (v, Vec::new()),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut n = [0u64; 3];
    for (i, p) in parts.iter().enumerate() {
        n[i] = p.parse().ok()?;
    }
    Some((n, pre))
}

/// Vergelijkt twee versies zoals semver; onleesbare versies komen onderaan.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (va, vb) = match (parse(a), parse(b)) {
        (None, None) => return Equal,
        (None, _) => return Less,
        (_, None) => return Greater,
        (Some(x), Some(y)) => (x, y),
    };
    match va.0.cmp(&vb.0) {
        Equal => {}
        o => return o,
    }
    // een release is nieuwer dan zijn pre-releases (1.2.0 > 1.2.0-dev.7)
    match (va.1.is_empty(), vb.1.is_empty()) {
        (true, true) => return Equal,
        (true, false) => return Greater,
        (false, true) => return Less,
        _ => {}
    }
    for (x, y) in va.1.iter().zip(vb.1.iter()) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Less,
            (Err(_), Ok(_)) => Greater,
            _ => x.cmp(y),
        };
        if o != Equal {
            return o;
        }
    }
    va.1.len().cmp(&vb.1.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    #[test]
    fn versions() {
        assert_eq!(compare("1.2.0", "1.1.9"), Greater);
        assert_eq!(compare("v1.2.0", "1.2.0"), Equal);
        assert_eq!(compare("1.2.0", "1.2.0-dev.7"), Greater);
        assert_eq!(compare("1.2.0-dev.7", "1.2.0-dev.10"), Less);
        assert_eq!(compare("1.10.0", "1.9.0"), Greater);
        assert_eq!(compare("dev", "0.0.1"), Less);
        let u = Updater { current: "1.0.0-dev".into(), exe: PathBuf::new(), kind: Kind::WinPortable, reason: String::new(), work_dir: PathBuf::new(), arch: "amd64" };
        assert!(u.is_dev());
        assert_eq!(u.asset_name("1.2.0").unwrap(), "SuosStorm-1.2.0-portable.exe");
        let u = Updater { kind: Kind::LinuxDeb, current: "1.0.0".into(), ..u };
        assert!(!u.is_dev());
        assert_eq!(u.asset_name("1.2.0").unwrap(), "suosstorm_1.2.0_amd64.deb");
        let r = Release { tag: "v1.0.1".into(), ..Default::default() };
        assert!(u.newer(&r));
    }

    /// De ingebouwde releasesleutel: openssl-handtekening (zoals de pipeline die maakt) klopt.
    #[test]
    fn built_in_key() {
        let keys = parse_keys(SIGNING_KEYS).unwrap();
        assert_eq!(keys.len(), 1);
        let sums = b"abc123  SuosStorm-Setup-1.0.0.exe\n";
        let sig = b"5B4A5V2aDZJF4t3Yi/151UoUCD6Oemfggs3dvTlYYvgJL6LI3+hxGk+5f9tGwNeRxqeb2gMbtOUm6ttnALOeDA==\n";
        assert!(verify_sums(sums, sig, &keys).is_ok());
        assert!(verify_sums(b"abc124  SuosStorm-Setup-1.0.0.exe\n", sig, &keys).is_err());
    }

    #[test]
    fn sums_and_signature() {
        let sums = "0000000000000000000000000000000000000000000000000000000000000000  andere.exe\n\
                    ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *SuosStorm-Setup-1.0.0.exe\n";
        assert_eq!(checksum_for(sums, "SuosStorm-Setup-1.0.0.exe").unwrap(), "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789");
        assert!(checksum_for(sums, "ontbreekt.exe").is_err());

        // sleutel en handtekening (RFC 8032, test 2) als PEM en base64
        use ed25519_dalek::{Signer, SigningKey};
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let mut der = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
        der.extend_from_slice(sk.verifying_key().as_bytes());
        let pem = format!("# commentaar\n-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n", crate::debug::b64_encode(&der));
        let keys = parse_keys(&pem).unwrap();
        assert_eq!(keys.len(), 1);
        let sig = crate::debug::b64_encode(&sk.sign(sums.as_bytes()).to_bytes());
        assert!(verify_sums(sums.as_bytes(), sig.as_bytes(), &keys).is_ok());
        assert!(verify_sums(b"iets anders", sig.as_bytes(), &keys).is_err());
        assert!(parse_keys("-----BEGIN PRIVATE KEY-----\nAA==\n-----END PRIVATE KEY-----").is_err());
        assert!(parse_keys(SIGNING_KEYS).is_ok());
    }

    #[test]
    fn hashing_and_paths() {
        let dir = std::env::temp_dir().join(format!("suos-upd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(sha256_file(&f).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // vervangen met .old ernaast
        let exe = dir.join("prog");
        std::fs::write(&exe, b"oud").unwrap();
        swap_exe(&exe, &f).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"abc");
        assert!(writable(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(app_bundle(Path::new("/Applications/SuosStorm.app/Contents/MacOS/SuosStorm")).unwrap(), PathBuf::from("/Applications/SuosStorm.app"));
        assert!(app_bundle(Path::new("/usr/bin/suosstorm")).is_none());
    }
}
