//! Gedeelde typen en het protocol tussen SuosStorm en zijn databasedrivers.
//!
//! MySQL/MariaDB en PostgreSQL zitten niet in SuosStorm zelf maar in losse
//! helperprogramma's (`suosstorm-db-mysql`, `suosstorm-db-postgres`) die je pas
//! downloadt als je ze nodig hebt. SuosStorm start zo'n programma per verbinding
//! en praat ermee via stdin/stdout, één JSON-bericht per regel:
//!
//! 1. driver → `FromDriver::Hello` (protocolversie)
//! 2. SuosStorm → `ToDriver::Open` (verbinding + wachtwoord; nooit op de opdrachtregel)
//! 3. driver → `Connected` of `Failed`
//! 4. daarna per `ToDriver`-verzoek precies één antwoord, tot stdin sluit.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Read, Write};
use std::time::Instant;

/// Versie van het protocol; een driver met een andere versie wordt niet gebruikt.
pub const PROTOCOL: u32 = 1;

/// Langste regel die gelezen wordt (een resultaat van hooguit duizenden rijen).
pub const MAX_LINE: usize = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Driver {
    #[default]
    MySql,
    Postgres,
    Sqlite,
    /// Microsoft SQL Server (ook Azure SQL)
    MsSql,
    /// DuckDB: een bestand, of een database in het geheugen
    DuckDb,
}

impl Driver {
    pub const ALL: [Driver; 5] = [Driver::MySql, Driver::Postgres, Driver::MsSql, Driver::Sqlite, Driver::DuckDb];
    pub fn name(self) -> &'static str {
        match self {
            Driver::MySql => "MySQL / MariaDB",
            Driver::Postgres => "PostgreSQL",
            Driver::Sqlite => "SQLite",
            Driver::MsSql => "SQL Server",
            Driver::DuckDb => "DuckDB",
        }
    }
    pub fn default_port(self) -> u16 {
        match self {
            Driver::MySql => 3306,
            Driver::Postgres => 5432,
            Driver::Sqlite | Driver::DuckDb => 0,
            Driver::MsSql => 1433,
        }
    }
    /// Een databasebestand in plaats van een server (geen host, gebruiker of wachtwoord).
    pub fn is_file(self) -> bool {
        matches!(self, Driver::Sqlite | Driver::DuckDb)
    }
    /// Naam van het helperprogramma (zonder `.exe`); `None` = ingebouwd.
    pub fn helper(self) -> Option<&'static str> {
        match self {
            Driver::MySql => Some("suosstorm-db-mysql"),
            Driver::Postgres => Some("suosstorm-db-postgres"),
            Driver::MsSql => Some("suosstorm-db-mssql"),
            Driver::DuckDb => Some("suosstorm-db-duckdb"),
            Driver::Sqlite => None,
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
    /// SQLite/DuckDB: pad naar het bestand (DuckDB: leeg = in het geheugen)
    pub file: String,
    /// MySQL/PostgreSQL/SQL Server: versleutelde verbinding (TLS)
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
            host: if driver.is_file() { String::new() } else { "127.0.0.1".into() },
            port: driver.default_port(),
            user: match driver {
                Driver::MySql => "root".into(),
                Driver::Postgres => "postgres".into(),
                Driver::MsSql => "sa".into(),
                Driver::Sqlite | Driver::DuckDb => String::new(),
            },
            database: String::new(),
            file: String::new(),
            tls: false,
        }
    }

    /// Korte omschrijving voor de lijst.
    pub fn summary(&self) -> String {
        match self.driver {
            Driver::DuckDb if self.file.trim().is_empty() => "(in het geheugen)".into(),
            Driver::Sqlite | Driver::DuckDb => self.file.clone(),
            _ => {
                let db = if self.database.is_empty() { String::new() } else { format!("/{}", self.database) };
                format!("{}@{}:{}{db}", self.user, self.host, self.port)
            }
        }
    }

    pub fn needs_password(&self) -> bool {
        !self.driver.is_file()
    }
}

/// Resultaat van één opdracht.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryResult {
    pub sql: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    /// aantal gewijzigde rijen (bij INSERT/UPDATE/DELETE/…)
    pub affected: Option<u64>,
    /// er waren meer rijen dan `limit`
    pub truncated: bool,
    pub ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableInfo {
    pub name: String,
    pub view: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnInfo {
    pub name: String,
    pub typ: String,
    pub nullable: bool,
    pub key: bool,
}

/// Van SuosStorm naar de driver.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum ToDriver {
    Open { cfg: ConnCfg, password: String },
    Query { sql: String, limit: usize },
    Tables,
    Columns { table: String },
}

/// Van de driver naar SuosStorm.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum FromDriver {
    Hello { protocol: u32, driver: String, version: String },
    Connected { version: String },
    Failed { error: String },
    Result(Result<QueryResult, String>),
    Tables(Result<Vec<TableInfo>, String>),
    Columns { table: String, result: Result<Vec<ColumnInfo>, String> },
}

/// Een open databaseverbinding.
pub trait Conn: Send {
    fn version(&mut self) -> String;
    fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String>;
    fn tables(&mut self) -> Result<Vec<TableInfo>, String>;
    fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String>;
}

/// Voert een opdracht uit en vult `sql` en de duur in.
pub fn run(conn: &mut dyn Conn, sql: &str, limit: usize) -> Result<QueryResult, String> {
    let t = Instant::now();
    let mut r = conn.query(sql, limit)?;
    r.sql = sql.to_string();
    r.ms = t.elapsed().as_millis() as u64;
    Ok(r)
}

/// Tekst van een binaire waarde voor weergave in een cel.
pub fn blob_text(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => format!("<binair, {} bytes>", b.len()),
    }
}

/// Leest één bericht; `None` bij het einde van de invoer.
pub fn read_msg<T: DeserializeOwned>(r: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bericht te groot"));
    }
    serde_json::from_slice(&buf).map(Some).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Schrijft één bericht als regel.
pub fn write_msg<T: Serialize>(w: &mut impl Write, msg: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *w, msg).map_err(io::Error::other)?;
    w.write_all(b"\n")?;
    w.flush()
}

pub type Opener = fn(&ConnCfg, &str) -> Result<Box<dyn Conn>, String>;

/// De lus van een driverprogramma: begroeten, verbinden en verzoeken beantwoorden
/// tot de invoer sluit.
pub fn serve(driver: &str, version: &str, open: Opener, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
    write_msg(&mut out, &FromDriver::Hello { protocol: PROTOCOL, driver: driver.into(), version: version.into() })?;
    let mut conn = loop {
        match read_msg::<ToDriver>(&mut input)? {
            None => return Ok(()),
            Some(ToDriver::Open { cfg, password }) => match open(&cfg, &password) {
                Ok(c) => break c,
                Err(error) => return write_msg(&mut out, &FromDriver::Failed { error }),
            },
            Some(_) => write_msg(&mut out, &FromDriver::Failed { error: "Nog geen verbinding.".into() })?,
        }
    };
    write_msg(&mut out, &FromDriver::Connected { version: conn.version() })?;
    while let Some(req) = read_msg::<ToDriver>(&mut input)? {
        let resp = match req {
            ToDriver::Open { .. } => FromDriver::Failed { error: "Al verbonden.".into() },
            ToDriver::Query { sql, limit } => FromDriver::Result(run(conn.as_mut(), &sql, limit)),
            ToDriver::Tables => FromDriver::Tables(conn.tables()),
            ToDriver::Columns { table } => {
                let result = conn.columns(&table);
                FromDriver::Columns { table, result }
            }
        };
        write_msg(&mut out, &resp)?;
    }
    Ok(())
}

/// `serve` op stdin/stdout van het proces.
pub fn serve_stdio(driver: &str, version: &str, open: Opener) -> io::Result<()> {
    serve(driver, version, open, io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Fake;
    impl Conn for Fake {
        fn version(&mut self) -> String {
            "Nep 1.0".into()
        }
        fn query(&mut self, sql: &str, _limit: usize) -> Result<QueryResult, String> {
            if sql.contains("fout") {
                return Err("syntaxfout".into());
            }
            Ok(QueryResult { columns: vec!["a".into()], rows: vec![vec![Some("1".into()), None]], ..Default::default() })
        }
        fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
            Ok(vec![TableInfo { name: "t".into(), view: false }])
        }
        fn columns(&mut self, _t: &str) -> Result<Vec<ColumnInfo>, String> {
            Ok(vec![ColumnInfo { name: "id".into(), typ: "int".into(), nullable: false, key: true }])
        }
    }

    fn open(cfg: &ConnCfg, pw: &str) -> Result<Box<dyn Conn>, String> {
        if pw == "goed" && cfg.port == 1234 {
            Ok(Box::new(Fake))
        } else {
            Err("toegang geweigerd".into())
        }
    }

    fn input(msgs: &[ToDriver]) -> Cursor<Vec<u8>> {
        let mut v = Vec::new();
        for m in msgs {
            write_msg(&mut v, m).unwrap();
        }
        Cursor::new(v)
    }

    fn output(out: Vec<u8>) -> Vec<FromDriver> {
        let mut r = Cursor::new(out);
        std::iter::from_fn(|| read_msg(&mut r).unwrap()).collect()
    }

    #[test]
    fn session() {
        let cfg = ConnCfg { port: 1234, ..ConnCfg::new(Driver::MySql) };
        let inp = input(&[
            ToDriver::Open { cfg, password: "goed".into() },
            ToDriver::Query { sql: "SELECT a".into(), limit: 10 },
            ToDriver::Query { sql: "fout".into(), limit: 10 },
            ToDriver::Tables,
            ToDriver::Columns { table: "t".into() },
        ]);
        let mut out = Vec::new();
        serve("nep", "0.1", open, inp, &mut out).unwrap();
        let o = output(out);
        assert_eq!(o.len(), 6, "{o:?}");
        assert!(matches!(&o[0], FromDriver::Hello { protocol: PROTOCOL, .. }));
        assert_eq!(o[1], FromDriver::Connected { version: "Nep 1.0".into() });
        match &o[2] {
            FromDriver::Result(Ok(r)) => {
                assert_eq!(r.sql, "SELECT a");
                assert_eq!(r.rows, vec![vec![Some("1".into()), None]]);
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(o[3], FromDriver::Result(Err("syntaxfout".into())));
        assert!(matches!(&o[4], FromDriver::Tables(Ok(t)) if t.len() == 1));
        assert!(matches!(&o[5], FromDriver::Columns { table, result: Ok(c) } if table == "t" && c[0].key));
    }

    #[test]
    fn failed_open() {
        let inp = input(&[ToDriver::Open { cfg: ConnCfg::new(Driver::Postgres), password: "fout".into() }, ToDriver::Tables]);
        let mut out = Vec::new();
        serve("nep", "0.1", open, inp, &mut out).unwrap();
        let o = output(out);
        assert_eq!(o.len(), 2);
        assert_eq!(o[1], FromDriver::Failed { error: "toegang geweigerd".into() });
    }

    #[test]
    fn oversized_and_garbage() {
        let mut r = Cursor::new(b"geen json\n".to_vec());
        assert!(read_msg::<ToDriver>(&mut r).is_err());
        let mut r = Cursor::new(Vec::new());
        assert!(read_msg::<ToDriver>(&mut r).unwrap().is_none());
    }

    #[test]
    fn config_compatible() {
        // zo staat een verbinding in de opgeslagen instellingen van SuosStorm
        let c: ConnCfg = serde_json::from_str(r#"{"name":"lokaal","driver":"Postgres","host":"db","port":5433}"#).unwrap();
        assert_eq!((c.driver, c.port, c.user.as_str()), (Driver::Postgres, 5433, ""));
        assert_eq!(serde_json::to_string(&Driver::MySql).unwrap(), "\"MySql\"");
        assert!(is_local_host("[::1]") && !is_local_host("db.example.com"));
    }
}
