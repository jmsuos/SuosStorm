//! Databasevenster: verbindingen met MySQL/MariaDB, PostgreSQL en SQLite, SQL uitvoeren
//! en de structuur (tabellen en kolommen) ophalen. Elke verbinding draait op een eigen
//! draad; de UI stuurt `Req` en krijgt `Resp` terug, zoals bij de terminal.
//!
//! SQLite is ingebouwd. MySQL/MariaDB en PostgreSQL draaien in een los driverprogramma
//! (`suosstorm-db-mysql`, `suosstorm-db-postgres`; zie `suosstorm-dbproto` en
//! `drivers.rs` voor het downloaden), waarmee deze draad via stdin/stdout praat.
//!
//! Wachtwoorden worden niet opgeslagen: ze blijven alleen in het geheugen zolang
//! SuosStorm open is, en gaan via stdin (niet de opdrachtregel) naar de driver.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
#[cfg(feature = "database")]
use std::time::Duration;
pub use suosstorm_dbproto::{is_local_host, ColumnInfo, ConnCfg, Driver, QueryResult, TableInfo};
use suosstorm_dbproto::{read_msg, write_msg, Conn, FromDriver, ToDriver, PROTOCOL};

pub enum Req {
    Query(String, usize),
    Tables,
    Columns(String),
}

pub enum Resp {
    Connected(String),
    Failed(String),
    Result(Result<QueryResult, String>),
    Tables(Result<Vec<TableInfo>, String>),
    Columns(String, Result<Vec<ColumnInfo>, String>),
}

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Een open verbinding: de draad (en een driverprogramma) stopt zodra `Session` wordt weggegooid.
pub struct Session {
    tx: Sender<Req>,
    pub rx: Receiver<Resp>,
}

impl Session {
    pub fn send(&self, r: Req) -> bool {
        self.tx.send(r).is_ok()
    }
}

// ───────────── drivers zoeken ─────────────

static DRIVERS_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Map waarin gedownloade drivers staan (eenmalig bij het starten gezet).
pub fn set_drivers_dir(dir: PathBuf) {
    let _ = DRIVERS_DIR.set(dir);
}

pub fn drivers_dir() -> Option<&'static PathBuf> {
    DRIVERS_DIR.get()
}

/// Bestandsnaam van een driverprogramma op dit platform.
pub fn helper_file(helper: &str) -> String {
    format!("{helper}{}", std::env::consts::EXE_SUFFIX)
}

/// Het driverprogramma voor `driver`: naast SuosStorm zelf (eigen build, of handmatig
/// neergezet) of in de map met gedownloade drivers. `None` voor SQLite of als hij ontbreekt.
pub fn driver_path(driver: Driver) -> Option<PathBuf> {
    let file = helper_file(driver.helper()?);
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(&file)));
    beside.into_iter().chain(drivers_dir().map(|d| d.join(&file))).find(|p| p.is_file())
}

/// Heeft deze soort verbinding een driver nodig die er (nog) niet is?
pub fn driver_missing(driver: Driver) -> bool {
    driver.helper().is_some() && driver_path(driver).is_none()
}

pub fn missing_text(driver: Driver) -> String {
    format!("De driver voor {} is nog niet geïnstalleerd.", driver.name())
}

// ───────────── verbinden ─────────────

/// Start een verbinding op een eigen draad; het antwoord (`Connected` of `Failed`) komt via `rx`.
pub fn connect(cfg: &ConnCfg, password: &str, repaint: Repaint) -> Session {
    let (tx, req_rx) = channel::<Req>();
    let (resp_tx, rx) = channel::<Resp>();
    let cfg = cfg.clone();
    let password = password.to_string();
    std::thread::spawn(move || {
        let send = |r: Resp| {
            let ok = resp_tx.send(r).is_ok();
            repaint();
            ok
        };
        if cfg.driver.helper().is_some() {
            helper_session(&cfg, password, req_rx, &send);
            return;
        }
        let mut conn = match open_builtin(&cfg) {
            Ok(c) => c,
            Err(e) => {
                send(Resp::Failed(e));
                return;
            }
        };
        if !send(Resp::Connected(conn.version())) {
            return;
        }
        while let Ok(req) = req_rx.recv() {
            let r = match req {
                Req::Query(sql, limit) => Resp::Result(suosstorm_dbproto::run(conn.as_mut(), &sql, limit)),
                Req::Tables => Resp::Tables(conn.tables()),
                Req::Columns(t) => {
                    let c = conn.columns(&t);
                    Resp::Columns(t, c)
                }
            };
            if !send(r) {
                break;
            }
        }
    });
    Session { tx, rx }
}

/// Start het driverprogramma en vertaalt `Req`/`Resp` naar het protocol.
fn helper_session(cfg: &ConnCfg, password: String, req_rx: Receiver<Req>, send: &dyn Fn(Resp) -> bool) {
    let Some(path) = driver_path(cfg.driver) else {
        send(Resp::Failed(missing_text(cfg.driver)));
        return;
    };
    let mut cmd = Command::new(&path);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).current_dir(std::env::temp_dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            send(Resp::Failed(format!("Kon de driver {} niet starten: {e}", path.display())));
            return;
        }
    };
    let out = BufReader::new(child.stdout.take().unwrap());
    let inp = child.stdin.take().unwrap();
    talk(out, inp, cfg, password, req_rx, send);
    let _ = child.kill();
    let _ = child.wait();
}

/// Het gesprek met een driver (los van het proces, zodat het te testen is).
fn talk(mut out: impl BufRead, mut inp: impl Write, cfg: &ConnCfg, password: String, req_rx: Receiver<Req>, send: &dyn Fn(Resp) -> bool) {
    let stopped = || format!("De driver voor {} is onverwacht gestopt.", cfg.driver.name());
    match read_msg::<FromDriver>(&mut out) {
        Ok(Some(FromDriver::Hello { protocol, .. })) if protocol == PROTOCOL => {}
        Ok(Some(FromDriver::Hello { .. })) => {
            send(Resp::Failed(format!("De driver voor {} past niet bij deze SuosStorm; download hem opnieuw.", cfg.driver.name())));
            return;
        }
        _ => {
            send(Resp::Failed(stopped()));
            return;
        }
    }
    if write_msg(&mut inp, &ToDriver::Open { cfg: cfg.clone(), password }).is_err() {
        send(Resp::Failed(stopped()));
        return;
    }
    match read_msg::<FromDriver>(&mut out) {
        Ok(Some(FromDriver::Connected { version })) => {
            if !send(Resp::Connected(version)) {
                return;
            }
        }
        Ok(Some(FromDriver::Failed { error })) => {
            send(Resp::Failed(error));
            return;
        }
        _ => {
            send(Resp::Failed(stopped()));
            return;
        }
    }
    while let Ok(req) = req_rx.recv() {
        let msg = match req {
            Req::Query(sql, limit) => ToDriver::Query { sql, limit },
            Req::Tables => ToDriver::Tables,
            Req::Columns(table) => ToDriver::Columns { table },
        };
        let r = match write_msg(&mut inp, &msg).ok().and_then(|_| read_msg::<FromDriver>(&mut out).ok().flatten()) {
            Some(FromDriver::Result(r)) => Resp::Result(r),
            Some(FromDriver::Tables(t)) => Resp::Tables(t),
            Some(FromDriver::Columns { table, result }) => Resp::Columns(table, result),
            Some(FromDriver::Failed { error }) => Resp::Failed(error),
            _ => {
                send(Resp::Failed(stopped()));
                return;
            }
        };
        if !send(r) {
            return;
        }
    }
}

#[cfg(feature = "database")]
fn open_builtin(cfg: &ConnCfg) -> Result<Box<dyn Conn>, String> {
    sqlite::open(cfg)
}

#[cfg(not(feature = "database"))]
fn open_builtin(_cfg: &ConnCfg) -> Result<Box<dyn Conn>, String> {
    Err("Deze build van SuosStorm heeft geen SQLite-ondersteuning (feature \"database\").".into())
}

/// Zet aanhalingstekens om een naam (tabel/kolom) voor deze database.
pub fn quote_ident(driver: Driver, name: &str) -> String {
    match driver {
        Driver::MySql => format!("`{}`", name.replace('`', "``")),
        Driver::MsSql => format!("[{}]", name.replace(']', "]]")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// De eerste `n` rijen van een tabel. PostgreSQL en SQL Server tonen tabellen buiten
/// het standaardschema als `schema.tabel`.
pub fn browse_sql(driver: Driver, table: &str, n: usize) -> String {
    let name = match table.split_once('.') {
        Some((s, t)) if matches!(driver, Driver::Postgres | Driver::MsSql | Driver::DuckDb) => format!("{}.{}", quote_ident(driver, s), quote_ident(driver, t)),
        _ => quote_ident(driver, table),
    };
    match driver {
        Driver::MsSql => format!("SELECT TOP {n} * FROM {name}"),
        _ => format!("SELECT * FROM {name} LIMIT {n}"),
    }
}

// ───────────── SQLite ─────────────

#[cfg(feature = "database")]
mod sqlite {
    use super::*;
    use rusqlite::types::ValueRef;
    use suosstorm_dbproto::blob_text;

    pub struct Lite(rusqlite::Connection);

    pub fn open(cfg: &ConnCfg) -> Result<Box<dyn Conn>, String> {
        if cfg.file.trim().is_empty() {
            return Err("Kies een SQLite-bestand.".into());
        }
        let c = rusqlite::Connection::open(cfg.file.trim()).map_err(|e| e.to_string())?;
        let _ = c.busy_timeout(Duration::from_secs(5));
        Ok(Box::new(Lite(c)))
    }

    fn val(v: ValueRef) -> Option<String> {
        match v {
            ValueRef::Null => None,
            ValueRef::Integer(i) => Some(i.to_string()),
            ValueRef::Real(f) => Some(f.to_string()),
            ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Blob(b) => Some(blob_text(b)),
        }
    }

    impl Conn for Lite {
        fn version(&mut self) -> String {
            format!("SQLite {}", rusqlite::version())
        }

        fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String> {
            let mut stmt = self.0.prepare(sql).map_err(|e| e.to_string())?;
            let ncol = stmt.column_count();
            if ncol == 0 {
                let n = stmt.execute([]).map_err(|e| e.to_string())?;
                return Ok(QueryResult { affected: Some(n as u64), ..Default::default() });
            }
            let columns: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
            let mut rows = Vec::new();
            let mut truncated = false;
            let mut q = stmt.query([]).map_err(|e| e.to_string())?;
            while let Some(r) = q.next().map_err(|e| e.to_string())? {
                if rows.len() >= limit {
                    truncated = true;
                    break;
                }
                rows.push((0..ncol).map(|i| r.get_ref(i).ok().and_then(val)).collect());
            }
            Ok(QueryResult { columns, rows, truncated, ..Default::default() })
        }

        fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
            let r = self.query("SELECT name, type FROM sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' ORDER BY name", 100_000)?;
            Ok(r.rows.into_iter().map(|row| TableInfo { name: row[0].clone().unwrap_or_default(), view: row[1].as_deref() == Some("view") }).collect())
        }

        fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String> {
            let r = self.query(&format!("PRAGMA table_info({})", quote_ident(Driver::Sqlite, table)), 10_000)?;
            // cid, name, type, notnull, dflt_value, pk
            Ok(r.rows
                .into_iter()
                .map(|row| ColumnInfo {
                    name: row[1].clone().unwrap_or_default(),
                    typ: row[2].clone().unwrap_or_default(),
                    nullable: row[3].as_deref() != Some("1"),
                    key: row[5].as_deref().map(|p| p != "0").unwrap_or(false),
                })
                .collect())
        }
    }
}

// ───────────── SQL-tekst ─────────────

/// Byte-bereiken van de losse opdrachten (gescheiden door `;`), zonder witruimte eromheen.
/// Strings, `-- `/`#`-commentaar, `/* */` en `$$`-blokken (PostgreSQL) tellen niet mee.
pub fn split_statements(sql: &str) -> Vec<(usize, usize)> {
    let b = sql.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let push = |out: &mut Vec<(usize, usize)>, s: usize, e: usize| {
        let seg = &sql[s..e];
        let lead = seg.len() - seg.trim_start().len();
        let trail = seg.len() - seg.trim_end().len();
        if s + lead < e - trail && !only_comments(&sql[s + lead..e - trail]) {
            out.push((s + lead, e - trail));
        }
    };
    while i < b.len() {
        match b[i] {
            b'\'' | b'"' | b'`' => {
                let q = b[i];
                i += 1;
                while i < b.len() {
                    if b[i] == b'\\' && q != b'`' {
                        i += 2;
                        continue;
                    }
                    if b[i] == q {
                        if b.get(i + 1) == Some(&q) {
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'-' if b.get(i + 1) == Some(&b'-') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
            }
            b'$' => {
                // $$ of $tag$ … $tag$
                let rest = &sql[i + 1..];
                if let Some(end) = rest.find('$') {
                    let tag = &rest[..end];
                    if tag.chars().all(|c| c.is_alphanumeric() || c == '_') && !tag.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        let delim = format!("${tag}$");
                        let body = i + delim.len();
                        match sql[body.min(sql.len())..].find(&delim) {
                            Some(p) => i = body + p + delim.len(),
                            None => i = b.len(),
                        }
                        continue;
                    }
                }
                i += 1;
            }
            b';' => {
                push(&mut out, start, i);
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    push(&mut out, start.min(b.len()), b.len());
    out
}

fn only_comments(s: &str) -> bool {
    s.lines().all(|l| {
        let t = l.trim();
        t.is_empty() || t.starts_with("--") || t.starts_with('#')
    }) || (s.starts_with("/*") && s.ends_with("*/"))
}

/// De opdracht onder (of vlak voor) byte-positie `pos`.
pub fn statement_at(sql: &str, pos: usize) -> Option<(usize, usize)> {
    let all = split_statements(sql);
    all.iter()
        .copied()
        .find(|&(s, e)| s <= pos && pos <= e + 1)
        .or_else(|| all.iter().copied().filter(|&(_, e)| e <= pos).last())
        .or_else(|| all.first().copied())
}

/// Resultaat als CSV (RFC 4180; NULL als leeg veld).
pub fn to_csv(r: &QueryResult) -> String {
    fn cell(s: &str) -> String {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    }
    let mut out = r.columns.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    out.push_str("\r\n");
    for row in &r.rows {
        out.push_str(&row.iter().map(|v| v.as_deref().map(cell).unwrap_or_default()).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// Resultaat als tab-gescheiden tekst (plakken in een spreadsheet).
pub fn to_tsv(r: &QueryResult) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let mut out = r.columns.iter().map(|c| clean(c)).collect::<Vec<_>>().join("\t");
    out.push('\n');
    for row in &r.rows {
        out.push_str(&row.iter().map(|v| v.as_deref().map(clean).unwrap_or_else(|| "NULL".into())).collect::<Vec<_>>().join("\t"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn splitting() {
        let sql = "SELECT 1;\n-- commentaar; met puntkomma\nSELECT ';' AS a, \"x;y\" FROM t /* ; */ WHERE b = 'it''s';\n\nCREATE FUNCTION f() RETURNS int AS $$ BEGIN; RETURN 1; END $$ LANGUAGE plpgsql;\n  -- alleen commentaar\n";
        let parts: Vec<&str> = split_statements(sql).into_iter().map(|(s, e)| &sql[s..e]).collect();
        assert_eq!(parts.len(), 3, "{parts:?}");
        assert_eq!(parts[0], "SELECT 1");
        assert!(parts[1].starts_with("-- commentaar") && parts[1].ends_with("'it''s'"), "{:?}", parts[1]);
        assert!(parts[2].starts_with("CREATE FUNCTION") && parts[2].ends_with("plpgsql"), "{:?}", parts[2]);
        // cursor in de tweede opdracht, of direct na de puntkomma van de eerste
        let p = sql.find("FROM t").unwrap();
        assert_eq!(statement_at(sql, p).map(|(s, e)| &sql[s..e]), Some(parts[1]));
        assert_eq!(statement_at(sql, 9).map(|(s, e)| &sql[s..e]), Some("SELECT 1"));
        assert_eq!(split_statements("  ").len(), 0);
        assert_eq!(split_statements("SELECT 2").len(), 1);
    }

    #[test]
    fn export() {
        let r = QueryResult {
            columns: vec!["id".into(), "naam".into()],
            rows: vec![vec![Some("1".into()), Some("a, \"b\"".into())], vec![Some("2".into()), None]],
            ..Default::default()
        };
        assert_eq!(to_csv(&r), "id,naam\r\n1,\"a, \"\"b\"\"\"\r\n2,\r\n");
        assert_eq!(to_tsv(&r), "id\tnaam\n1\ta, \"b\"\n2\tNULL\n");
        assert_eq!(quote_ident(Driver::MySql, "a`b"), "`a``b`");
        assert_eq!(quote_ident(Driver::Postgres, "t"), "\"t\"");
        assert_eq!(quote_ident(Driver::MsSql, "a]b"), "[a]]b]");
        assert_eq!(browse_sql(Driver::MsSql, "verkoop.order", 5), "SELECT TOP 5 * FROM [verkoop].[order]");
        assert_eq!(browse_sql(Driver::Postgres, "s.t", 5), "SELECT * FROM \"s\".\"t\" LIMIT 5");
        assert_eq!(browse_sql(Driver::MySql, "a.b", 5), "SELECT * FROM `a.b` LIMIT 5");
    }

    /// Echte SQLite-database in een tijdelijk bestand, via de draad zoals in de UI.
    #[test]
    #[cfg(feature = "database")]
    fn sqlite_session() {
        let dir = std::env::temp_dir().join(format!("suos_db_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("test.db");
        let _ = std::fs::remove_file(&file);
        let cfg = ConnCfg { file: file.display().to_string(), ..ConnCfg::new(Driver::Sqlite) };
        let s = connect(&cfg, "", Arc::new(|| {}));
        let wait = || s.rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(wait(), Resp::Connected(v) if v.starts_with("SQLite")));
        s.send(Req::Query("CREATE TABLE klant (id INTEGER PRIMARY KEY, naam TEXT NOT NULL, foto BLOB)".into(), 100));
        assert!(matches!(wait(), Resp::Result(Ok(_))));
        s.send(Req::Query("INSERT INTO klant (naam, foto) VALUES ('Jan', x'00ff'), ('Piet', NULL), ('Kees', NULL)".into(), 100));
        match wait() {
            Resp::Result(Ok(r)) => assert_eq!(r.affected, Some(3)),
            _ => panic!(),
        }
        s.send(Req::Query("CREATE VIEW namen AS SELECT naam FROM klant".into(), 100));
        wait();
        s.send(Req::Query("SELECT * FROM klant ORDER BY id".into(), 2));
        match wait() {
            Resp::Result(Ok(r)) => {
                assert_eq!(r.columns, vec!["id", "naam", "foto"]);
                assert_eq!(r.rows.len(), 2);
                assert!(r.truncated);
                assert_eq!(r.rows[0], vec![Some("1".into()), Some("Jan".into()), Some("<binair, 2 bytes>".into())]);
                assert_eq!(r.rows[1][2], None);
            }
            _ => panic!(),
        }
        s.send(Req::Query("SELECT * FROM bestaat_niet".into(), 10));
        assert!(matches!(wait(), Resp::Result(Err(e)) if e.contains("bestaat_niet")));
        s.send(Req::Tables);
        match wait() {
            Resp::Tables(Ok(t)) => assert_eq!(t, vec![TableInfo { name: "klant".into(), view: false }, TableInfo { name: "namen".into(), view: true }]),
            _ => panic!(),
        }
        s.send(Req::Columns("klant".into()));
        match wait() {
            Resp::Columns(t, Ok(c)) => {
                assert_eq!(t, "klant");
                assert_eq!(c.len(), 3);
                assert!(c[0].key && c[0].name == "id");
                assert!(!c[1].nullable && c[2].nullable);
            }
            _ => panic!(),
        }
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(feature = "database")]
    fn failed_connections() {
        let s = connect(&ConnCfg::new(Driver::Sqlite), "", Arc::new(|| {}));
        assert!(matches!(s.rx.recv_timeout(Duration::from_secs(5)).unwrap(), Resp::Failed(_)));
        // zonder driver (of met driver: niemand luistert op poort 1) mislukt het netjes
        for d in [Driver::MySql, Driver::Postgres, Driver::MsSql] {
            let cfg = ConnCfg { port: 1, ..ConnCfg::new(d) };
            let s = connect(&cfg, "x", Arc::new(|| {}));
            assert!(matches!(s.rx.recv_timeout(Duration::from_secs(20)).unwrap(), Resp::Failed(_)));
        }
    }

    struct Fake;
    impl Conn for Fake {
        fn version(&mut self) -> String {
            "Nep 2".into()
        }
        fn query(&mut self, sql: &str, _limit: usize) -> Result<QueryResult, String> {
            Ok(QueryResult { columns: vec![sql.into()], ..Default::default() })
        }
        fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
            Ok(vec![TableInfo { name: "t".into(), view: true }])
        }
        fn columns(&mut self, _t: &str) -> Result<Vec<ColumnInfo>, String> {
            Err("geen kolommen".into())
        }
    }

    fn fake_open(_cfg: &ConnCfg, pw: &str) -> Result<Box<dyn Conn>, String> {
        if pw == "geheim" {
            Ok(Box::new(Fake))
        } else {
            Err("verkeerd wachtwoord".into())
        }
    }

    /// Het gesprek met een driver over echte pijpen, met de driverlus uit dbproto ertegenover.
    fn with_fake_driver(password: &str) -> (Sender<Req>, Receiver<Resp>) {
        let (to_client_r, to_client_w) = std::io::pipe().unwrap();
        let (to_driver_r, to_driver_w) = std::io::pipe().unwrap();
        std::thread::spawn(move || suosstorm_dbproto::serve("nep", "0", fake_open, BufReader::new(to_driver_r), to_client_w));
        let (tx, req_rx) = channel();
        let (resp_tx, rx) = channel();
        let pw = password.to_string();
        std::thread::spawn(move || {
            let cfg = ConnCfg::new(Driver::MySql);
            talk(BufReader::new(to_client_r), to_driver_w, &cfg, pw, req_rx, &|r| resp_tx.send(r).is_ok());
        });
        (tx, rx)
    }

    #[test]
    fn helper_protocol() {
        let wait = |rx: &Receiver<Resp>| rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let (tx, rx) = with_fake_driver("geheim");
        assert!(matches!(wait(&rx), Resp::Connected(v) if v == "Nep 2"));
        tx.send(Req::Query("SELECT 7".into(), 10)).unwrap();
        assert!(matches!(wait(&rx), Resp::Result(Ok(r)) if r.columns == ["SELECT 7"] && r.sql == "SELECT 7"));
        tx.send(Req::Tables).unwrap();
        assert!(matches!(wait(&rx), Resp::Tables(Ok(t)) if t[0].view));
        tx.send(Req::Columns("t".into())).unwrap();
        assert!(matches!(wait(&rx), Resp::Columns(t, Err(e)) if t == "t" && e == "geen kolommen"));
        drop(tx);

        let (_tx, rx) = with_fake_driver("fout");
        assert!(matches!(wait(&rx), Resp::Failed(e) if e == "verkeerd wachtwoord"));
    }

    #[test]
    fn helper_lookup() {
        assert_eq!(driver_path(Driver::Sqlite), None);
        assert!(!driver_missing(Driver::Sqlite));
        assert!(helper_file("suosstorm-db-mysql").starts_with("suosstorm-db-mysql"));
    }
}
