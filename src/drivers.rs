//! Databasedrivers downloaden, zoals in PhpStorm: MySQL/MariaDB en PostgreSQL zitten
//! niet in SuosStorm zelf, maar komen als los programma uit de GitHub-release
//! `drivers-v<protocol>` zodra je ze nodig hebt. Een herstart is niet nodig: de
//! volgende verbinding start het nieuwe programma.
//!
//! De download wordt gecontroleerd zoals een update: `SHA256SUMS` (en de controlesom
//! van GitHub) en, als SuosStorm een releasesleutel heeft, `SHA256SUMS.sig`.

use crate::db::{self, Driver};
use crate::update::{self, Release};
use std::path::{Path, PathBuf};
use suosstorm_dbproto::PROTOCOL;

/// De release met drivers voor deze protocolversie.
pub fn release_tag() -> String {
    format!("drivers-v{PROTOCOL}")
}

/// Platformdeel van de bestandsnaam in de release (`None`: geen drivers voor dit platform).
pub fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        // Windows op ARM draait de x64-versie via emulatie
        ("windows", _) => Some("windows-x64.exe"),
        ("linux", "x86_64") => Some("linux-amd64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", _) => Some("macos"),
        _ => None,
    }
}

/// Naam van het bestand in de release, bv. `suosstorm-db-mysql-windows-x64.exe`.
pub fn asset_name(helper: &str, platform: &str) -> String {
    format!("{helper}-{platform}")
}

/// Downloadt en controleert de driver en zet hem in `dir`. Geeft het pad terug.
/// `progress` krijgt (gedaan, totaal) in bytes.
pub fn install(driver: Driver, dir: &Path, ua: &str, progress: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let helper = driver.helper().ok_or("SQLite is ingebouwd en heeft geen driver nodig.")?;
    let plat = platform().ok_or("Voor dit platform zijn geen drivers beschikbaar.")?;
    let name = asset_name(helper, plat);
    let url = format!("https://api.github.com/repos/{}/releases/tags/{}", update::REPO, release_tag());
    let body = update::fetch(&url, ua, true).map_err(|e| format!("Drivers niet gevonden: {e}"))?;
    let r: Release = serde_json::from_slice(&body).map_err(|e| format!("Release-informatie onleesbaar: {e}"))?;
    let asset = r.asset(&name).ok_or_else(|| format!("Release {} heeft geen {name}.", r.tag))?;
    let sums = r.asset("SHA256SUMS").ok_or("De drivers hebben geen SHA256SUMS; een niet-gecontroleerde download wordt niet gebruikt.")?;
    let sums_body = update::fetch(&sums.url, ua, false)?;
    let keys = update::parse_keys(update::SIGNING_KEYS)?;
    if !keys.is_empty() {
        let sig = r.asset("SHA256SUMS.sig").ok_or("De drivers zijn niet ondertekend; ze worden niet gebruikt.")?;
        let sig_body = update::fetch(&sig.url, ua, false)?;
        update::verify_sums(&sums_body, &sig_body, &keys)?;
    }
    let want = update::checksum_for(&String::from_utf8_lossy(&sums_body), &name)?;
    if let Some(d) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        if !d.eq_ignore_ascii_case(&want) {
            return Err(format!("SHA256SUMS komt niet overeen met de controlesom van GitHub voor {name}."));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Kan {} niet aanmaken: {e}", dir.display()))?;
    let tmp = dir.join(format!("{name}.download"));
    update::download(&asset.url, &tmp, asset.size, ua, progress)?;
    let got = update::sha256_file(&tmp)?;
    if got != want {
        let _ = std::fs::remove_file(&tmp);
        return Err("Controlesom klopt niet: de download is beschadigd of gewijzigd.".into());
    }
    let dst = dir.join(db::helper_file(helper));
    put_in_place(&tmp, &dst)?;
    Ok(dst)
}

/// Zet het gedownloade bestand op zijn plaats (uitvoerbaar op Unix).
fn put_in_place(tmp: &Path, dst: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(dst);
    std::fs::rename(tmp, dst).map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        format!("Kan de driver niet plaatsen ({e}); verbreek eerst de verbindingen die hem gebruiken.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(release_tag(), "drivers-v1");
        assert_eq!(asset_name("suosstorm-db-mysql", "linux-arm64"), "suosstorm-db-mysql-linux-arm64");
        // de pipeline (.github/workflows/drivers.yml) maakt precies deze namen
        #[cfg(windows)]
        assert_eq!(platform(), Some("windows-x64.exe"));
        #[cfg(target_os = "macos")]
        assert_eq!(platform(), Some("macos"));
    }

    /// Echte download uit de release drivers-v1 (netwerk), zoals de knop "Driver downloaden",
    /// en daarna een echte verbinding via het gedownloade DuckDB-programma.
    #[test]
    #[ignore]
    fn real_download() {
        use crate::db::{ConnCfg, Req, Resp};
        use std::sync::Arc;
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("suos_drivers_{}", std::process::id()));
        db::set_drivers_dir(dir.clone());
        for d in [Driver::MySql, Driver::Postgres, Driver::MsSql, Driver::DuckDb] {
            let p = install(d, &dir, "test", &|_, _| {}).unwrap_or_else(|e| panic!("{}: {e}", d.name()));
            let out = std::process::Command::new(&p).arg("--version").output().unwrap();
            let v = String::from_utf8_lossy(&out.stdout);
            assert!(v.contains(&format!("protocol {PROTOCOL}")), "{}: {v}", d.name());
            assert_eq!(db::driver_path(d).as_deref(), Some(p.as_path()));
        }
        let s = db::connect(&ConnCfg::new(Driver::DuckDb), "", Arc::new(|| {}));
        let wait = || s.rx.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(matches!(wait(), Resp::Connected(v) if v.starts_with("DuckDB")));
        s.send(Req::Query("SELECT 6 * 7 AS antwoord".into(), 10));
        assert!(matches!(wait(), Resp::Result(Ok(r)) if r.rows == vec![vec![Some("42".to_string())]]));
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_existing() {
        let dir = std::env::temp_dir().join(format!("suos_drv_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tmp, dst) = (dir.join("x.download"), dir.join("x"));
        std::fs::write(&dst, b"oud").unwrap();
        std::fs::write(&tmp, b"nieuw").unwrap();
        put_in_place(&tmp, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"nieuw");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
