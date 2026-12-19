//! Het echte driverprogramma, gestart zoals SuosStorm het doet.

use std::io::BufReader;
use std::process::{Command, Stdio};
use suosstorm_dbproto::{read_msg, write_msg, ConnCfg, Driver, FromDriver, ToDriver, PROTOCOL};

/// Een database in het geheugen: begroeting, verbinden en een opdracht.
#[test]
fn process_in_memory() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_suosstorm-db-duckdb")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut inp = child.stdin.take().unwrap();
    assert!(matches!(read_msg(&mut out).unwrap(), Some(FromDriver::Hello { protocol: PROTOCOL, .. })));
    write_msg(&mut inp, &ToDriver::Open { cfg: ConnCfg::new(Driver::DuckDb), password: String::new() }).unwrap();
    assert!(matches!(read_msg(&mut out).unwrap(), Some(FromDriver::Connected { version }) if version.starts_with("DuckDB")));
    write_msg(&mut inp, &ToDriver::Query { sql: "SELECT 42 AS antwoord".into(), limit: 10 }).unwrap();
    match read_msg(&mut out).unwrap() {
        Some(FromDriver::Result(Ok(r))) => assert_eq!((r.columns, r.rows), (vec!["antwoord".to_string()], vec![vec![Some("42".to_string())]])),
        x => panic!("{x:?}"),
    }
    drop(inp);
    assert!(child.wait().unwrap().success());
}

/// Een bestand in een map die niet bestaat: netjes mislukken.
#[test]
fn process_bad_file() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_suosstorm-db-duckdb")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut inp = child.stdin.take().unwrap();
    read_msg::<FromDriver>(&mut out).unwrap();
    let cfg = ConnCfg { file: "/bestaat/niet/x.duckdb".into(), ..ConnCfg::new(Driver::DuckDb) };
    write_msg(&mut inp, &ToDriver::Open { cfg, password: String::new() }).unwrap();
    assert!(matches!(read_msg(&mut out).unwrap(), Some(FromDriver::Failed { .. })));
    drop(inp);
    assert!(child.wait().unwrap().success());
}
