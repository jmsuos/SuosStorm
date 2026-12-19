//! Het echte driverprogramma, gestart zoals SuosStorm het doet.

use suosstorm_dbproto::{read_msg, write_msg, ConnCfg, Driver, FromDriver, ToDriver, PROTOCOL};
use std::io::BufReader;
use std::process::{Command, Stdio};

/// Het echte programma: begroeting en een mislukte verbinding (niemand op poort 1).
#[test]
fn process_refused() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_suosstorm-db-postgres")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut inp = child.stdin.take().unwrap();
    assert!(matches!(read_msg(&mut out).unwrap(), Some(FromDriver::Hello { protocol: PROTOCOL, .. })));
    let cfg = ConnCfg { port: 1, ..ConnCfg::new(Driver::Postgres) };
    write_msg(&mut inp, &ToDriver::Open { cfg, password: "x".into() }).unwrap();
    assert!(matches!(read_msg(&mut out).unwrap(), Some(FromDriver::Failed { .. })));
    drop(inp);
    assert!(child.wait().unwrap().success());
}
