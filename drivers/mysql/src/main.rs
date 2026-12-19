//! MySQL/MariaDB-driver voor SuosStorm. SuosStorm start dit programma per verbinding
//! en praat ermee via stdin/stdout (zie `suosstorm-dbproto`).

use mysql::prelude::Queryable;
use mysql::Value;
use std::time::Duration;
use suosstorm_dbproto::{blob_text, ColumnInfo, Conn, ConnCfg, QueryResult, TableInfo};

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("suosstorm-db-mysql {} (protocol {})", env!("CARGO_PKG_VERSION"), suosstorm_dbproto::PROTOCOL);
        return;
    }
    let _ = suosstorm_dbproto::serve_stdio("mysql", env!("CARGO_PKG_VERSION"), open);
}

struct My(mysql::Conn);

fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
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

