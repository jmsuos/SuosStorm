//! Databasevenster: verbindingen met MySQL/MariaDB, PostgreSQL en SQLite, SQL uitvoeren
//! en de structuur (tabellen en kolommen) ophalen. Elke verbinding draait op een eigen
//! draad; de UI stuurt `Req` en krijgt `Resp` terug, zoals bij de terminal.
//!
//! Wachtwoorden worden niet opgeslagen: ze blijven alleen in het geheugen zolang
//! SuosStorm open is.

use serde::{Deserialize, Serialize};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
#[cfg(feature = "database")]
use std::time::Duration;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Driver {
    #[default]
    MySql,
    Postgres,
    Sqlite,
}

impl Driver {
    pub const ALL: [Driver; 3] = [Driver::MySql, Driver::Postgres, Driver::Sqlite];
    pub fn name(self) -> &'static str {
        match self {
            Driver::MySql => "MySQL / MariaDB",
            Driver::Postgres => "PostgreSQL",
            Driver::Sqlite => "SQLite",
        }
    }
    pub fn default_port(self) -> u16 {
        match self {
            Driver::MySql => 3306,
            Driver::Postgres => 5432,
            Driver::Sqlite => 0,
        }
    }
}

/// Een opgeslagen verbinding (zonder wachtwoord).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConnCfg {
    pub name: String,
    pub driver: Driver,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: String,
    /// SQLite: pad naar het bestand
    pub file: String,
    /// MySQL: versleutelde verbinding (TLS)
    pub tls: bool,
}

/// Draait de database op deze computer (dan is TLS niet nodig)?
pub fn is_local_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.is_empty() || h.eq_ignore_ascii_case("localhost") || h == "::1" || h.starts_with("127.")
}
impl ConnCfg {
    pub fn new(driver: Driver) -> Self {
        ConnCfg {
            name: String::new(),
            driver,
            host: if driver == Driver::Sqlite { String::new() } else { "127.0.0.1".into() },
            port: driver.default_port(),
            user: match driver {
                Driver::MySql => "root".into(),
                Driver::Postgres => "postgres".into(),
                Driver::Sqlite => String::new(),
            },
            database: String::new(),
            file: String::new(),
            tls: false,
        }
    }

    /// Korte omschrijving voor de lijst.
    pub fn summary(&self) -> String {
        match self.driver {
            Driver::Sqlite => self.file.clone(),
            _ => {
                let db = if self.database.is_empty() { String::new() } else { format!("/{}", self.database) };
                format!("{}@{}:{}{db}", self.user, self.host, self.port)
            }
        }
    }

    pub fn needs_password(&self) -> bool {
        self.driver != Driver::Sqlite
    }
}

/// Resultaat van één opdracht.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryResult {
    pub sql: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    /// aantal gewijzigde rijen (bij INSERT/UPDATE/DELETE/…)
    pub affected: Option<u64>,
    /// er waren meer rijen dan `limit`
    pub truncated: bool,
    pub ms: u128,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableInfo {
    pub name: String,
    pub view: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColumnInfo {
    pub name: String,
    pub typ: String,
    pub nullable: bool,
    pub key: bool,
}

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

/// Een open verbinding: de draad stopt zodra `Session` wordt weggegooid.
pub struct Session {
    tx: Sender<Req>,
    pub rx: Receiver<Resp>,
}

impl Session {
    pub fn send(&self, r: Req) -> bool {
        self.tx.send(r).is_ok()
    }
}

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
        let mut conn = match open(&cfg, &password) {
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
                Req::Query(sql, limit) => Resp::Result(run(conn.as_mut(), &sql, limit)),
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

fn run(conn: &mut dyn Conn, sql: &str, limit: usize) -> Result<QueryResult, String> {
    let t = Instant::now();
    let mut r = conn.query(sql, limit)?;
    r.sql = sql.to_string();
    r.ms = t.elapsed().as_millis();
    Ok(r)
}

trait Conn: Send {
    fn version(&mut self) -> String;
    fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String>;
    fn tables(&mut self) -> Result<Vec<TableInfo>, String>;
    fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String>;
}

#[cfg(feature = "database")]
fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
    match cfg.driver {
        Driver::Sqlite => sqlite::open(cfg),
        Driver::MySql => my::open(cfg, password),
        Driver::Postgres => pg::open(cfg, password),
    }
}

#[cfg(not(feature = "database"))]
fn open(_cfg: &ConnCfg, _password: &str) -> Result<Box<dyn Conn>, String> {
    Err("Deze build van SuosStorm heeft geen databaseondersteuning (feature \"database\").".into())
}

/// Tekst van een rij-waarde inkorten voor weergave in een cel.
#[cfg(feature = "database")]
fn blob_text(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => format!("<binair, {} bytes>", b.len()),
    }
}

/// Zet aanhalingstekens om een naam (tabel/kolom) voor deze database.
pub fn quote_ident(driver: Driver, name: &str) -> String {
    match driver {
        Driver::MySql => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

// ───────────── SQLite ─────────────

#[cfg(feature = "database")]
mod sqlite {
    use super::*;
    use rusqlite::types::ValueRef;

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
            let columns: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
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

// ───────────── MySQL / MariaDB ─────────────

#[cfg(feature = "database")]
mod my {
    use super::*;
    use mysql::prelude::Queryable;
    use mysql::Value;

    pub struct My(mysql::Conn);

    pub fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
        let mut o = mysql::OptsBuilder::new()
            .ip_or_hostname(Some(cfg.host.trim()))
            .tcp_port(cfg.port)
            .user(Some(cfg.user.trim()))
            .pass(Some(password))
            .prefer_socket(false)
            .tcp_connect_timeout(Some(Duration::from_secs(8)));
        if !cfg.database.trim().is_empty() {
            o = o.db_name(Some(cfg.database.trim()));
        }
        if cfg.tls {
            o = o.ssl_opts(Some(mysql::SslOpts::default()));
        }
        let c = mysql::Conn::new(o).map_err(|e| e.to_string())?;
        Ok(Box::new(My(c)))
    }

    fn val(v: Value) -> Option<String> {
        Some(match v {
            Value::NULL => return None,
            Value::Bytes(b) => blob_text(&b),
            Value::Int(i) => i.to_string(),
            Value::UInt(u) => u.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Double(f) => f.to_string(),
            Value::Date(y, m, d, h, mi, s, us) => {
                if (h, mi, s, us) == (0, 0, 0, 0) {
                    format!("{y:04}-{m:02}-{d:02}")
                } else if us == 0 {
                    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}")
                } else {
                    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}.{us:06}")
                }
            }
            Value::Time(neg, d, h, mi, s, us) => {
                let hours = d * 24 + h as u32;
                let sign = if neg { "-" } else { "" };
                if us == 0 {
                    format!("{sign}{hours:02}:{mi:02}:{s:02}")
                } else {
                    format!("{sign}{hours:02}:{mi:02}:{s:02}.{us:06}")
                }
            }
        })
    }

    impl Conn for My {
        fn version(&mut self) -> String {
            let (a, b, c) = self.0.server_version();
            format!("MySQL/MariaDB {a}.{b}.{c}")
        }

        fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String> {
            let mut qr = self.0.query_iter(sql).map_err(|e| e.to_string())?;
            let mut out = QueryResult::default();
            let mut affected = 0u64;
            let mut any_rows = false;
            while let Some(set) = qr.iter() {
                let cols: Vec<String> = set.columns().as_ref().iter().map(|c| c.name_str().into_owned()).collect();
                affected += set.affected_rows();
                if !cols.is_empty() && !any_rows {
                    any_rows = true;
                    out.columns = cols;
                    for row in set {
                        let row = row.map_err(|e| e.to_string())?;
                        if out.rows.len() >= limit {
                            out.truncated = true;
                            continue;
                        }
                        out.rows.push(row.unwrap().into_iter().map(val).collect());
                    }
                } else {
                    for row in set {
                        row.map_err(|e| e.to_string())?;
                    }
                }
            }
            if !any_rows {
                out.affected = Some(affected);
            }
            Ok(out)
        }

        fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
            let r = self.query(
                "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME",
                100_000,
            )?;
            if r.rows.is_empty() {
                // geen database gekozen: toon de databases
                let dbs = self.query("SHOW DATABASES", 10_000)?;
                if self.0.query_first::<Option<String>, _>("SELECT DATABASE()").ok().flatten().flatten().is_none() {
                    return Err(format!(
                        "Geen database gekozen. Vul een database in bij de verbinding. Beschikbaar: {}",
                        dbs.rows.iter().filter_map(|r| r[0].clone()).collect::<Vec<_>>().join(", ")
                    ));
                }
            }
            Ok(r.rows.into_iter().map(|row| TableInfo { name: row[0].clone().unwrap_or_default(), view: row[1].as_deref() == Some("VIEW") }).collect())
        }

        fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String> {
            let t = table.replace('\'', "''");
            let r = self.query(
                &format!(
                    "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY FROM information_schema.COLUMNS \
                     WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{t}' ORDER BY ORDINAL_POSITION"
                ),
                10_000,
            )?;
            Ok(r.rows
                .into_iter()
                .map(|row| ColumnInfo {
                    name: row[0].clone().unwrap_or_default(),
                    typ: row[1].clone().unwrap_or_default(),
                    nullable: row[2].as_deref() == Some("YES"),
                    key: row[3].as_deref() == Some("PRI"),
                })
                .collect())
        }
    }
}

// ───────────── PostgreSQL ─────────────

#[cfg(feature = "database")]
mod pg {
    use super::*;
    use postgres::SimpleQueryMessage;

    pub struct Pg(postgres::Client);

    pub fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
        let mut c = postgres::Config::new();
        c.host(cfg.host.trim()).port(cfg.port).user(cfg.user.trim()).password(password).connect_timeout(Duration::from_secs(8));
        c.application_name("SuosStorm");
        if !cfg.database.trim().is_empty() {
            c.dbname(cfg.database.trim());
        }
        let client = if cfg.tls {
            // TLS verplicht, certificaat gecontroleerd tegen de Mozilla-rootcertificaten
            c.ssl_mode(postgres::config::SslMode::Require);
            let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
            let tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_root_certificates(roots)
                .with_no_client_auth();
            c.connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls)).map_err(|e| e.to_string())?
        } else {
            c.ssl_mode(postgres::config::SslMode::Disable);
            c.connect(postgres::NoTls).map_err(|e| {
                let s = e.to_string();
                if s.contains("SSL") || s.contains("ssl") {
                    format!("{s} (zet 'Versleutelde verbinding (TLS)' aan)")
                } else {
                    s
                }
            })?
        };
        Ok(Box::new(Pg(client)))
    }

    impl Conn for Pg {
        fn version(&mut self) -> String {
            self.0
                .simple_query("SHOW server_version")
                .ok()
                .and_then(|m| {
                    m.into_iter().find_map(|x| match x {
                        SimpleQueryMessage::Row(r) => r.get(0).map(|v| format!("PostgreSQL {v}")),
                        _ => None,
                    })
                })
                .unwrap_or_else(|| "PostgreSQL".into())
        }

        fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String> {
            let msgs = self.0.simple_query(sql).map_err(|e| match e.as_db_error() {
                Some(d) => format!("{}: {}", d.code().code(), d.message()),
                None => e.to_string(),
            })?;
            let mut out = QueryResult::default();
            let mut affected = None;
            let mut have_set = false;
            for m in msgs {
                match m {
                    SimpleQueryMessage::RowDescription(cols) => {
                        if !have_set {
                            out.columns = cols.iter().map(|c| c.name().to_string()).collect();
                            have_set = true;
                        }
                    }
                    SimpleQueryMessage::Row(r) => {
                        if out.columns.is_empty() {
                            out.columns = r.columns().iter().map(|c| c.name().to_string()).collect();
                            have_set = true;
                        }
                        if out.rows.len() >= limit {
                            out.truncated = true;
                            continue;
                        }
                        out.rows.push((0..r.len()).map(|i| r.get(i).map(String::from)).collect());
                    }
                    SimpleQueryMessage::CommandComplete(n) => {
                        if !have_set {
                            affected = Some(n);
                        }
                    }
                    _ => {}
                }
            }
            out.affected = affected;
            Ok(out)
        }

        fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
            let r = self.query(
                "SELECT CASE WHEN table_schema = 'public' THEN table_name ELSE table_schema || '.' || table_name END, table_type \
                 FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY 1",
                100_000,
            )?;
            Ok(r.rows.into_iter().map(|row| TableInfo { name: row[0].clone().unwrap_or_default(), view: row[1].as_deref() == Some("VIEW") }).collect())
        }

        fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String> {
            let (schema, name) = table.split_once('.').unwrap_or(("public", table));
            let (s, t) = (schema.replace('\'', "''"), name.replace('\'', "''"));
            let r = self.query(
                &format!(
                    "SELECT c.column_name, c.data_type, c.is_nullable, \
                     EXISTS (SELECT 1 FROM information_schema.table_constraints tc JOIN information_schema.key_column_usage k \
                       ON tc.constraint_name = k.constraint_name AND tc.table_schema = k.table_schema \
                       WHERE tc.constraint_type = 'PRIMARY KEY' AND k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name) \
                     FROM information_schema.columns c WHERE c.table_schema = '{s}' AND c.table_name = '{t}' ORDER BY c.ordinal_position"
                ),
                10_000,
            )?;
            Ok(r.rows
                .into_iter()
                .map(|row| ColumnInfo {
                    name: row[0].clone().unwrap_or_default(),
                    typ: row[1].clone().unwrap_or_default(),
                    nullable: row[2].as_deref() == Some("YES"),
                    key: row[3].as_deref() == Some("t"),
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
        // niemand luistert op poort 1
        let cfg = ConnCfg { port: 1, ..ConnCfg::new(Driver::MySql) };
        let s = connect(&cfg, "x", Arc::new(|| {}));
        assert!(matches!(s.rx.recv_timeout(Duration::from_secs(20)).unwrap(), Resp::Failed(_)));
        let cfg = ConnCfg { port: 1, ..ConnCfg::new(Driver::Postgres) };
        let s = connect(&cfg, "x", Arc::new(|| {}));
        assert!(matches!(s.rx.recv_timeout(Duration::from_secs(20)).unwrap(), Resp::Failed(_)));
    }
}
