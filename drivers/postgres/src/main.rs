//! PostgreSQL-driver voor SuosStorm. SuosStorm start dit programma per verbinding
//! en praat ermee via stdin/stdout (zie `suosstorm-dbproto`).

use postgres::SimpleQueryMessage;
use std::time::Duration;
use suosstorm_dbproto::{ColumnInfo, Conn, ConnCfg, QueryResult, TableInfo};

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("suosstorm-db-postgres {} (protocol {})", env!("CARGO_PKG_VERSION"), suosstorm_dbproto::PROTOCOL);
        return;
    }
    let _ = suosstorm_dbproto::serve_stdio("postgres", env!("CARGO_PKG_VERSION"), open);
}

struct Pg(postgres::Client);

// ring blijft de TLS-provider (geen C-compiler voor aws-lc nodig); de
// post-quantum-waarschuwing daarover is hier niet van belang
#[allow(deprecated)]
fn open(cfg: &ConnCfg, password: &str) -> Result<Box<dyn Conn>, String> {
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

