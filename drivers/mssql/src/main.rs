//! Microsoft SQL Server-driver (ook Azure SQL) voor SuosStorm. SuosStorm start dit
//! programma per verbinding en praat ermee via stdin/stdout (zie `suosstorm-dbproto`).

use futures_util::TryStreamExt;
use std::time::Duration;
use suosstorm_dbproto::{blob_text, ColumnInfo, Conn, ConnCfg, QueryResult, TableInfo};
use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel, QueryItem, Row};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

/// Kolomnaam van het aantal gewijzigde rijen dat de driver zelf achter een opdracht vraagt.
const ROWCOUNT: &str = "__suosstorm_rowcount";

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("suosstorm-db-mssql {} (protocol {})", env!("CARGO_PKG_VERSION"), suosstorm_dbproto::PROTOCOL);
        return;
    }
    let _ = suosstorm_dbproto::serve_stdio("mssql", env!("CARGO_PKG_VERSION"), open);
}

struct Ms {
    rt: Runtime,
    client: Client<Compat<TcpStream>>,
}

fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().map_err(|e| e.to_string())?;
    let mut c = Config::new();
    c.host(cfg.host.trim());
    c.port(cfg.port);
    c.authentication(AuthMethod::sql_server(cfg.user.trim(), password));
    c.application_name("SuosStorm");
    if !cfg.database.trim().is_empty() {
        c.database(cfg.database.trim());
    }
    if cfg.tls {
        // alles versleuteld, certificaat gecontroleerd tegen de certificaten van het systeem
        c.encryption(EncryptionLevel::Required);
    } else {
        // alleen het inloggen versleuteld (zoals SQL Server-clients standaard doen);
        // het certificaat is dan vaak zelfondertekend en wordt niet gecontroleerd
        c.encryption(EncryptionLevel::Off);
        c.trust_cert();
    }
    let client = rt.block_on(async {
        let addr = c.get_addr();
        let tcp = tokio::time::timeout(Duration::from_secs(8), TcpStream::connect(&addr))
            .await
            .map_err(|_| format!("Geen antwoord van {addr}."))?
            .map_err(|e| format!("{addr}: {e}"))?;
        let _ = tcp.set_nodelay(true);
        Client::connect(c, tcp.compat_write()).await.map_err(err_text)
    })?;
    Ok(Box::new(Ms { rt, client }))
}

fn err_text(e: tiberius::error::Error) -> String {
    match e {
        tiberius::error::Error::Server(t) => format!("{}: {}", t.code(), t.message()),
        e => e.to_string(),
    }
}

fn date(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month() as u8, d.day())
}

fn time_of(t: Time) -> String {
    let ns = t.nanosecond();
    if ns == 0 {
        format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second())
    } else {
        let frac = format!("{ns:09}");
        format!("{:02}:{:02}:{:02}.{}", t.hour(), t.minute(), t.second(), frac.trim_end_matches('0'))
    }
}

fn date_time(d: PrimitiveDateTime) -> String {
    if d.time() == Time::MIDNIGHT {
        date(d.date())
    } else {
        format!("{} {}", date(d.date()), time_of(d.time()))
    }
}

/// Een cel als tekst; `None` is NULL.
fn cell(row: &Row, i: usize, data: &ColumnData) -> Option<String> {
    match data {
        ColumnData::U8(v) => v.map(|x| x.to_string()),
        ColumnData::I16(v) => v.map(|x| x.to_string()),
        ColumnData::I32(v) => v.map(|x| x.to_string()),
        ColumnData::I64(v) => v.map(|x| x.to_string()),
        ColumnData::F32(v) => v.map(|x| x.to_string()),
        ColumnData::F64(v) => v.map(|x| x.to_string()),
        ColumnData::Bit(v) => v.map(|x| if x { "1".into() } else { "0".into() }),
        ColumnData::String(v) => v.as_ref().map(|s| s.to_string()),
        ColumnData::Guid(v) => v.map(|g| g.to_string().to_uppercase()),
        ColumnData::Binary(v) => v.as_ref().map(|b| blob_text(b)),
        ColumnData::Numeric(v) => v.map(|n| n.to_string()),
        ColumnData::Xml(v) => v.as_ref().map(|x| x.to_string()),
        ColumnData::DateTime(_) | ColumnData::SmallDateTime(_) | ColumnData::DateTime2(_) => {
            row.try_get::<PrimitiveDateTime, _>(i).ok().flatten().map(date_time)
        }
        ColumnData::Date(_) => row.try_get::<Date, _>(i).ok().flatten().map(date),
        ColumnData::Time(_) => row.try_get::<Time, _>(i).ok().flatten().map(time_of),
        ColumnData::DateTimeOffset(_) => row.try_get::<OffsetDateTime, _>(i).ok().flatten().map(|d| {
            let o = d.offset();
            let (h, m, _) = o.as_hms();
            let sign = if o.is_negative() { '-' } else { '+' };
            format!("{} {sign}{:02}:{:02}", date_time(PrimitiveDateTime::new(d.date(), d.time())), h.unsigned_abs(), m.unsigned_abs())
        }),
    }
}

impl Ms {
    /// Voert `sql` uit en geeft de resultaatsets terug: (kolommen, rijen, afgekapt).
    fn sets(&mut self, sql: &str, limit: usize) -> Result<Vec<(Vec<String>, Vec<Vec<Option<String>>>, bool)>, String> {
        let client = &mut self.client;
        self.rt.block_on(async {
            let mut stream = client.simple_query(sql).await.map_err(err_text)?;
            let mut sets: Vec<(Vec<String>, Vec<Vec<Option<String>>>, bool)> = Vec::new();
            while let Some(item) = stream.try_next().await.map_err(err_text)? {
                match item {
                    QueryItem::Metadata(m) => sets.push((m.columns().iter().map(|c| c.name().to_string()).collect(), Vec::new(), false)),
                    QueryItem::Row(r) => {
                        if sets.is_empty() {
                            sets.push((r.columns().iter().map(|c| c.name().to_string()).collect(), Vec::new(), false));
                        }
                        let set = sets.last_mut().unwrap();
                        if set.1.len() >= limit {
                            set.2 = true;
                            continue;
                        }
                        let row: Vec<Option<String>> = r.cells().enumerate().map(|(i, (_, d))| cell(&r, i, d)).collect();
                        set.1.push(row);
                    }
                }
            }
            Ok(sets)
        })
    }
}

impl Conn for Ms {
    fn version(&mut self) -> String {
        match self.sets("SELECT @@VERSION", 1) {
            Ok(s) => s
                .first()
                .and_then(|s| s.1.first())
                .and_then(|r| r.first().cloned().flatten())
                .and_then(|v| v.lines().next().map(|l| l.trim().to_string()))
                .unwrap_or_else(|| "SQL Server".into()),
            Err(_) => "SQL Server".into(),
        }
    }

    fn query(&mut self, sql: &str, limit: usize) -> Result<QueryResult, String> {
        // SQL Server meldt het aantal gewijzigde rijen niet bij een gewone batch; vraag het
        // erachteraan (op een nieuwe regel, zodat een afsluitend `--`-commentaar niet stoort)
        let batch = format!("{sql}\n;SELECT @@ROWCOUNT AS {ROWCOUNT}");
        let mut sets = self.sets(&batch, limit)?;
        let rowcount = match sets.last() {
            Some((cols, rows, _)) if cols.len() == 1 && cols[0] == ROWCOUNT => {
                let n = rows.first().and_then(|r| r[0].as_deref()).and_then(|v| v.parse::<u64>().ok());
                sets.pop();
                n
            }
            _ => None,
        };
        let mut out = QueryResult::default();
        match sets.into_iter().find(|s| !s.0.is_empty()) {
            Some((columns, rows, truncated)) => {
                out.columns = columns;
                out.rows = rows;
                out.truncated = truncated;
            }
            None => out.affected = Some(rowcount.unwrap_or(0)),
        }
        Ok(out)
    }

    fn tables(&mut self) -> Result<Vec<TableInfo>, String> {
        let r = self.query(
            "SELECT CASE WHEN TABLE_SCHEMA = SCHEMA_NAME() THEN TABLE_NAME ELSE TABLE_SCHEMA + '.' + TABLE_NAME END, TABLE_TYPE \
             FROM INFORMATION_SCHEMA.TABLES ORDER BY 1",
            100_000,
        )?;
        Ok(r.rows.into_iter().map(|row| TableInfo { name: row[0].clone().unwrap_or_default(), view: row[1].as_deref() == Some("VIEW") }).collect())
    }

    fn columns(&mut self, table: &str) -> Result<Vec<ColumnInfo>, String> {
        let (schema, name) = match table.split_once('.') {
            Some((s, t)) => (format!("N'{}'", s.replace('\'', "''")), t),
            None => ("SCHEMA_NAME()".to_string(), table),
        };
        let t = name.replace('\'', "''");
        let r = self.query(
            &format!(
                "SELECT c.COLUMN_NAME, c.DATA_TYPE, c.IS_NULLABLE, \
                 CASE WHEN EXISTS (SELECT 1 FROM INFORMATION_SCHEMA.TABLE_CONSTRAINTS tc JOIN INFORMATION_SCHEMA.KEY_COLUMN_USAGE k \
                   ON tc.CONSTRAINT_NAME = k.CONSTRAINT_NAME AND tc.TABLE_SCHEMA = k.TABLE_SCHEMA \
                   WHERE tc.CONSTRAINT_TYPE = 'PRIMARY KEY' AND k.TABLE_SCHEMA = c.TABLE_SCHEMA AND k.TABLE_NAME = c.TABLE_NAME AND k.COLUMN_NAME = c.COLUMN_NAME) \
                 THEN 1 ELSE 0 END \
                 FROM INFORMATION_SCHEMA.COLUMNS c WHERE c.TABLE_SCHEMA = {schema} AND c.TABLE_NAME = N'{t}' ORDER BY c.ORDINAL_POSITION"
            ),
            10_000,
        )?;
        Ok(r.rows
            .into_iter()
            .map(|row| ColumnInfo {
                name: row[0].clone().unwrap_or_default(),
                typ: row[1].clone().unwrap_or_default(),
                nullable: row[2].as_deref() == Some("YES"),
                key: row[3].as_deref() == Some("1"),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let d = Date::from_calendar_date(2026, time::Month::December, 9).unwrap();
        assert_eq!(date(d), "2026-12-09");
        assert_eq!(time_of(Time::from_hms_nano(7, 5, 3, 120_000_000).unwrap()), "07:05:03.12");
        assert_eq!(date_time(PrimitiveDateTime::new(d, Time::MIDNIGHT)), "2026-12-09");
        assert_eq!(date_time(PrimitiveDateTime::new(d, Time::from_hms(13, 0, 1).unwrap())), "2026-12-09 13:00:01");
    }
}
