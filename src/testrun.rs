//! Testrunner: herkent het testframework van een project, bouwt de opdracht en leest
//! de resultaten (JUnit-XML van PHPUnit, pytest en Vitest, of de uitvoer van `cargo test`).

use std::path::{Path, PathBuf};

use crate::debug::{parse_xml, Xml};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    PhpUnit,
    Pytest,
    Vitest,
    Cargo,
    /// `npm test` zonder leesbare resultaten (alleen de uitvoer in de terminal)
    Npm,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::PhpUnit => "PHPUnit",
            Kind::Pytest => "pytest",
            Kind::Vitest => "Vitest",
            Kind::Cargo => "cargo test",
            Kind::Npm => "npm test",
        }
    }
}

/// Welk framework gebruikt dit project?
pub fn detect(root: &Path) -> Option<Kind> {
    let has = |p: &str| root.join(p).exists();
    if has("vendor/bin/phpunit") || has("phpunit.xml") || has("phpunit.xml.dist") {
        return Some(Kind::PhpUnit);
    }
    if has("Cargo.toml") {
        return Some(Kind::Cargo);
    }
    if let Ok(pj) = std::fs::read_to_string(root.join("package.json")) {
        if pj.contains("\"vitest\"") {
            return Some(Kind::Vitest);
        }
        if pj.contains("\"test\"") {
            return Some(Kind::Npm);
        }
    }
    let pyproject = std::fs::read_to_string(root.join("pyproject.toml")).unwrap_or_default();
    if has("pytest.ini") || has("conftest.py") || pyproject.contains("[tool.pytest") || has("tests/conftest.py") {
        return Some(Kind::Pytest);
    }
    None
}

/// Opdracht voor de terminal (cmd). `junit` = pad voor het XML-rapport.
/// `filter` = alleen tests waarvan de naam hierop past (leeg = alle).
pub fn command(kind: Kind, root: &Path, junit: &Path, filter: &str) -> String {
    let j = crate::terminal::quote(&junit.display().to_string());
    let f = filter.trim();
    let q = crate::terminal::quote(f);
    match kind {
        Kind::PhpUnit => {
            let bin = if root.join("vendor/bin/phpunit").exists() { "php vendor/bin/phpunit" } else { "phpunit" };
            let flt = if f.is_empty() { String::new() } else { format!(" --filter {q}") };
            format!("{bin} --colors=always --log-junit {j}{flt}")
        }
        Kind::Pytest => {
            let flt = if f.is_empty() { String::new() } else { format!(" -k {q}") };
            format!("python -m pytest --color=yes --junitxml={j}{flt}")
        }
        Kind::Vitest => {
            let flt = if f.is_empty() { String::new() } else { format!(" -t {q}") };
            format!("npx vitest run --reporter=default --reporter=junit --outputFile={j}{flt}")
        }
        Kind::Cargo => {
            if f.is_empty() {
                "cargo test".into()
            } else {
                format!("cargo test {q}")
            }
        }
        Kind::Npm => "npm test".into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Failed,
    Error,
    Passed,
    Skipped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestCase {
    /// klasse of module
    pub suite: String,
    pub name: String,
    pub file: Option<PathBuf>,
    /// 1-gebaseerd
    pub line: Option<usize>,
    pub status: Status,
    pub message: String,
    pub seconds: f64,
}

fn collect(x: &Xml, root: &Path, out: &mut Vec<TestCase>) {
    if x.name == "testcase" {
        let mut status = Status::Passed;
        let mut message = String::new();
        for c in &x.children {
            let s = match c.name.as_str() {
                "failure" => Status::Failed,
                "error" => Status::Error,
                "skipped" => Status::Skipped,
                _ => continue,
            };
            status = s;
            let m = c.attr("message").unwrap_or("").trim();
            let t = c.text.trim();
            message = match (m.is_empty(), t.is_empty()) {
                (false, false) if !t.starts_with(m) => format!("{m}\n{t}"),
                (_, false) => t.to_string(),
                _ => m.to_string(),
            };
        }
        let file = x.attr("file").map(|f| {
            let p = PathBuf::from(f);
            if p.is_absolute() {
                p
            } else {
                root.join(p)
            }
        });
        out.push(TestCase {
            suite: x.attr("classname").or_else(|| x.attr("class")).unwrap_or("").to_string(),
            name: x.attr("name").unwrap_or("").to_string(),
            file,
            line: x.attr("line").and_then(|l| l.parse().ok()),
            status,
            message,
            seconds: x.attr("time").and_then(|t| t.parse().ok()).unwrap_or(0.0),
        });
        return;
    }
    for c in &x.children {
        collect(c, root, out);
    }
}

/// Leest een JUnit-XML-rapport. Relatieve bestandsnamen worden t.o.v. `root` gelezen.
pub fn parse_junit(xml: &str, root: &Path) -> Vec<TestCase> {
    let mut out = Vec::new();
    if let Some(x) = parse_xml(xml) {
        collect(&x, root, &mut out);
    }
    out
}

/// Leest de uitvoer van `cargo test` (`test naam ... ok`, `FAILED`, `ignored`) en de
/// panic-meldingen (`thread 'naam' panicked at bestand:regel:kolom:`).
pub fn parse_cargo(lines: &[&str], root: &Path) -> Vec<TestCase> {
    let mut out: Vec<TestCase> = Vec::new();
    for l in lines {
        let l = l.trim_end();
        let Some(rest) = l.strip_prefix("test ") else { continue };
        let Some((name, res)) = rest.rsplit_once(" ... ") else { continue };
        let status = match res.trim() {
            "ok" => Status::Passed,
            "FAILED" => Status::Failed,
            r if r.starts_with("ignored") => Status::Skipped,
            _ => continue,
        };
        let (suite, short) = match name.rsplit_once("::") {
            Some((s, n)) => (s.to_string(), n.to_string()),
            None => (String::new(), name.to_string()),
        };
        out.push(TestCase { suite, name: short, file: None, line: None, status, message: String::new(), seconds: 0.0 });
    }
    // meldingen bij mislukte tests
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if let Some(rest) = l.strip_prefix("thread '") {
            if let Some((full, after)) = rest.split_once("' ") {
                let loc = after.split(" panicked at ").nth(1).unwrap_or("").trim_end_matches(':');
                let mut parts = loc.rsplitn(3, ':');
                let (_col, line, file) = (parts.next(), parts.next(), parts.next());
                let mut msg = Vec::new();
                let mut j = i + 1;
                while j < lines.len() && !lines[j].starts_with("note:") && !lines[j].starts_with("thread '") && !lines[j].starts_with("----") && !lines[j].trim().is_empty() {
                    msg.push(lines[j]);
                    j += 1;
                }
                let short = full.rsplit("::").next().unwrap_or(full);
                let suite = full.rsplit_once("::").map(|x| x.0).unwrap_or("");
                if let Some(t) = out.iter_mut().find(|t| t.name == short && t.suite == suite) {
                    t.message = msg.join("\n");
                    if let (Some(f), Some(ln)) = (file, line.and_then(|x| x.parse().ok())) {
                        t.file = Some(root.join(f));
                        t.line = Some(ln);
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// (geslaagd, mislukt incl. fouten, overgeslagen)
pub fn summary(t: &[TestCase]) -> (usize, usize, usize) {
    let p = t.iter().filter(|c| c.status == Status::Passed).count();
    let f = t.iter().filter(|c| matches!(c.status, Status::Failed | Status::Error)).count();
    (p, f, t.len() - p - f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn junit_phpunit() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites>
  <testsuite name="Tests" tests="3">
    <testsuite name="Tests\RekenTest" file="tests/RekenTest.php">
      <testcase name="testOptellen" class="Tests\RekenTest" classname="Tests.RekenTest" file="tests/RekenTest.php" line="12" time="0.01"/>
      <testcase name="testDelen" classname="Tests.RekenTest" file="tests/RekenTest.php" line="20" time="0.02">
        <failure type="PHPUnit\Framework\ExpectationFailedException">Tests\RekenTest::testDelen
Failed asserting that 2 matches expected 3.

tests/RekenTest.php:22</failure>
      </testcase>
      <testcase name="testOverslaan" classname="Tests.RekenTest" file="tests/RekenTest.php" line="30"><skipped/></testcase>
    </testsuite>
  </testsuite>
</testsuites>"#;
        let root = Path::new("C:/p");
        let t = parse_junit(xml, root);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].status, Status::Passed);
        assert_eq!(t[0].line, Some(12));
        assert_eq!(t[0].file.as_deref(), Some(root.join("tests/RekenTest.php").as_path()));
        assert_eq!(t[1].status, Status::Failed);
        assert!(t[1].message.contains("Failed asserting that 2 matches expected 3."));
        assert_eq!(t[2].status, Status::Skipped);
        assert_eq!(summary(&t), (1, 1, 1));
    }

    #[test]
    fn junit_pytest() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?><testsuites><testsuite name="pytest" errors="1" failures="0"><testcase classname="tests.test_a" name="test_x" time="0.001" /><testcase classname="tests.test_a" name="test_y" time="0.001"><error message="fixture 'db' not found">E fixture 'db' not found</error></testcase></testsuite></testsuites>"#;
        let t = parse_junit(xml, Path::new("."));
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].status, Status::Error);
        assert!(t[1].message.starts_with("fixture 'db' not found"));
        assert_eq!(t[1].suite, "tests.test_a");
        assert!(t[1].file.is_none());
    }

    #[test]
    fn cargo_output() {
        let out = "running 3 tests\ntest edit::tests::een ... ok\ntest git::tests::twee ... FAILED\ntest lsp::tests::echt ... ignored, vereist server\n\nfailures:\n\n---- git::tests::twee stdout ----\n\nthread 'git::tests::twee' (1234) panicked at src\\git.rs:40:9:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1`\n";
        let lines: Vec<&str> = out.lines().collect();
        let t = parse_cargo(&lines, Path::new("C:/p"));
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].name, "een");
        assert_eq!(t[0].suite, "edit::tests");
        assert_eq!(t[1].status, Status::Failed);
        assert_eq!(t[1].line, Some(40));
        assert_eq!(t[1].file.as_deref(), Some(Path::new("C:/p").join("src\\git.rs").as_path()));
        assert!(t[1].message.starts_with("assertion `left == right` failed"));
        assert_eq!(t[2].status, Status::Skipped);
    }

    #[test]
    fn detection_and_commands() {
        let dir = std::env::temp_dir().join(format!("suos_tr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(detect(&dir), None);
        std::fs::write(dir.join("package.json"), r#"{"scripts":{"test":"vitest"},"devDependencies":{"vitest":"^1"}}"#).unwrap();
        assert_eq!(detect(&dir), Some(Kind::Vitest));
        std::fs::write(dir.join("phpunit.xml"), "<phpunit/>").unwrap();
        assert_eq!(detect(&dir), Some(Kind::PhpUnit));
        let c = command(Kind::PhpUnit, &dir, Path::new("r.xml"), "testDelen");
        assert_eq!(c, format!("phpunit --colors=always --log-junit {} --filter {}", crate::terminal::quote("r.xml"), crate::terminal::quote("testDelen")));
        assert_eq!(command(Kind::Cargo, &dir, Path::new("x"), ""), "cargo test");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
