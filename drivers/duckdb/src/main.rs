//! DuckDB-driver voor SuosStorm: een databasebestand (`.duckdb`) of, zonder bestand, een
//! database in het geheugen (handig om CSV/Parquet te bevragen met `FROM 'data.csv'`).
//! SuosStorm start dit programma per verbinding en praat ermee via stdin/stdout.

use duckdb::types::{TimeUnit, Value, ValueRef};
use suosstorm_dbproto::{blob_text, ColumnInfo, Conn, ConnCfg, QueryResult, TableInfo};

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("suosstorm-db-duckdb {} (protocol {})", env!("CARGO_PKG_VERSION"), suosstorm_dbproto::PROTOCOL);
        return;
    }
    let _ = suosstorm_dbproto::serve_stdio("duckdb", env!("CARGO_PKG_VERSION"), open);
}

struct Duck(duckdb::Connection);

fn open(cfg: &ConnCfg, _password: &str) -> Result<Box<dyn Conn>, String> {
    let file = cfg.file.trim();
    let c = if file.is_empty() || file == ":memory:" { duckdb::Connection::open_in_memory() } else { duckdb::Connection::open(file) };
    Ok(Box::new(Duck(c.map_err(|e| e.to_string())?)))
}

/// (jaar, maand, dag) voor een aantal dagen sinds 1970-01-01 (H. Hinnant, civil_from_days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn date(days: i64) -> String {
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Tijd van de dag uit microseconden sinds middernacht.
fn time_of(us: i64) -> String {
    let (s, frac) = (us.div_euclid(1_000_000), us.rem_euclid(1_000_000));
    let t = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    if frac == 0 {
        t
    } else {
        format!("{t}.{}", format!("{frac:06}").trim_end_matches('0'))
    }
}

fn timestamp(unit: TimeUnit, v: i64) -> String {
    let us = unit.to_micros(v);
    let (days, rest) = (us.div_euclid(86_400_000_000), us.rem_euclid(86_400_000_000));
    format!("{} {}", date(days), time_of(rest))
}

/// Een waarde als tekst; `None` is NULL.
fn text(v: Value) -> Option<String> {
    Some(match v {
        Value::Null => return None,
        Value::Boolean(b) => b.to_string(),
        Value::TinyInt(i) => i.to_string(),
        Value::SmallInt(i) => i.to_string(),
        Value::Int(i) => i.to_string(),
        Value::BigInt(i) => i.to_string(),
        Value::HugeInt(i) => i.to_string(),
        Value::UHugeInt(i) => i.to_string(),
        Value::UTinyInt(i) => i.to_string(),
        Value::USmallInt(i) => i.to_string(),
        Value::UInt(i) => i.to_string(),
        Value::UBigInt(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Double(f) => f.to_string(),
        Value::Decimal(d) => d.to_string(),
        Value::Timestamp(u, t) => timestamp(u, t),
        Value::Text(s) => s,
        Value::Blob(b) => blob_text(&b),
        Value::Geometry(b) => format!("<geometrie, {} bytes>", b.len()),
        Value::Date32(d) => date(d.into()),
        Value::Time64(u, t) => time_of(u.to_micros(t)),
        Value::Interval { months, days, nanos } => format!("{months} maanden {days} dagen {}", time_of(nanos / 1000)),
        Value::List(l) | Value::Array(l) => format!("[{}]", l.into_iter().map(nested).collect::<Vec<_>>().join(", ")),
        Value::Enum(s) => s,
        Value::Struct(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("'{k}': {}", nested(v.clone()))).collect::<Vec<_>>().join(", ")),
        Value::Map(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}={}", nested(k.clone()), nested(v.clone()))).collect::<Vec<_>>().join(", ")),
        Value::Union(v) => return text(*v),
        // nieuwere soorten (Value is non_exhaustive)
        other => format!("{other:?}"),
    })
}

/// Waarde binnen een lijst/struct: tekst tussen aanhalingstekens, NULL als NULL.
fn nested(v: Value) -> String {
    match v {
        Value::Text(s) | Value::Enum(s) => format!("'{s}'"),
        v => text(v).unwrap_or_else(|| "NULL".into()),
    }
}

fn cell(v: ValueRef) -> Option<String> {
    text(v.to_owned())
}

impl Conn for Duck {
    fn version(&mut self) -> String {
        self.0.query_row("SELECT version()", [], |r| r.get::<_, String>(0)).map(|v| format!("DuckDB {v}")).unwrap_or_else(|_| "DuckDB".into())
    }

    fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String> {
        let mut stmt = self.0.prepare(sql).map_err(|e| e.to_string())?;
        let mut out = QueryResult::default();
        let mut q = stmt.query([]).map_err(|e| e.to_string())?;
        let columns = q.as_ref().map(|s| s.column_names()).unwrap_or_default();
        let n = columns.len();
        while let Some(r) = q.next().map_err(|e| e.to_string())? {
            if out.rows.len() >= limit {
                out.truncated = true;
                break;
            }
            out.rows.push((0..n).map(|i| r.get_ref(i).ok().and_then(cell)).collect());
        }
        // opdrachten die geen rijen opvragen (INSERT, UPDATE, CREATE, …) geven in DuckDB
        // alleen een kolom "Count" (met het aantal gewijzigde rijen, of leeg)
        let first = sql.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_uppercase();
        let asks_rows = matches!(
            first.as_str(),
            "SELECT" | "WITH" | "FROM" | "VALUES" | "TABLE" | "SHOW" | "DESCRIBE" | "SUMMARIZE" | "PRAGMA" | "EXPLAIN" | "CALL"
        );
        if n == 0 || (!asks_rows && columns == ["Count"]) {
            out.affected = Some(out.rows.first().and_then(|r| r.first().cloned().flatten()).and_then(|c| c.parse().ok()).unwrap_or(0));
            out.rows.clear();
        } else {
            out.columns = columns;
        }
        Ok(out)
    }

    fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
        let r = self.query(
            "SELECT CASE WHEN table_schema = current_schema() THEN table_name ELSE table_schema || '.' || table_name END, table_type \
             FROM information_schema.tables WHERE table_catalog = current_database() ORDER BY 1",
            100_000,
        )?;
        Ok(r.rows.into_iter().map(|row| TableInfo { name: row[0].clone().unwrap_or_default(), view: row[1].as_deref() == Some("VIEW") }).collect())
    }

    fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String> {
        let name = match table.split_once('.') {
            Some((s, t)) => format!("\"{}\".\"{}\"", s.replace('"', "\"\""), t.replace('"', "\"\"")),
            None => format!("\"{}\"", table.replace('"', "\"\"")),
        };
        // cid, name, type, notnull, dflt_value, pk
        let r = self.query(&format!("PRAGMA table_info('{}')", name.replace('\'', "''")), 10_000)?;
        Ok(r.rows
            .into_iter()
            .map(|row| ColumnInfo {
                name: row[1].clone().unwrap_or_default(),
                typ: row[2].clone().unwrap_or_default(),
                nullable: row[3].as_deref() != Some("true"),
                key: row[5].as_deref() == Some("true"),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Box<dyn Conn> {
        open(&ConnCfg::new(suosstorm_dbproto::Driver::DuckDb), "").unwrap()
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(20_801), "2026-12-14");
        assert_eq!(date(-1), "1969-12-31");
        assert_eq!(time_of(3_723_500_000), "01:02:03.5");
        assert_eq!(timestamp(TimeUnit::Second, 86_400 + 61), "1970-01-02 00:01:01");
    }

    /// Een echte DuckDB in het geheugen.
    #[test]
    fn in_memory() {
        let mut c = mem();
        assert!(c.version().starts_with("DuckDB v"), "{}", c.version());
        let r = c.query("CREATE TABLE klant (id INTEGER PRIMARY KEY, naam VARCHAR NOT NULL, sinds DATE, tags VARCHAR[])", 10).unwrap();
        assert_eq!(r.affected, Some(0), "{r:?}");
        let r = c.query("INSERT INTO klant VALUES (1, 'Jan', DATE '2024-02-29', ['a', 'b']), (2, 'Piet', NULL, NULL)", 10).unwrap();
        assert_eq!((r.affected, r.columns.len()), (Some(2), 0));
        let r = c.query("SELECT id, naam, sinds, tags, 1.50::DECIMAL(4,2) AS d, TIMESTAMP '2026-01-02 03:04:05' AS t FROM klant ORDER BY id", 1).unwrap();
        assert_eq!(r.columns, ["id", "naam", "sinds", "tags", "d", "t"]);
        assert!(r.truncated);
        assert_eq!(
            r.rows[0],
            vec![
                Some("1".into()),
                Some("Jan".into()),
                Some("2024-02-29".into()),
                Some("['a', 'b']".into()),
                Some("1.50".into()),
                Some("2026-01-02 03:04:05".into())
            ]
        );
        c.query("CREATE VIEW namen AS SELECT naam FROM klant", 10).unwrap();
        assert_eq!(c.tables().unwrap(), vec![TableInfo { name: "klant".into(), view: false }, TableInfo { name: "namen".into(), view: true }]);
        let cols = c.columns("klant").unwrap();
        assert_eq!(cols.len(), 4);
        assert!(cols[0].key && !cols[1].nullable && cols[2].nullable, "{cols:?}");
        assert!(c.query("SELECT * FROM bestaat_niet", 10).unwrap_err().contains("bestaat_niet"));
    }
}
