//! End to end: Entropy compares two tables through the engine's ProcessEngine,
//! which runs the real `quarter` CLI (quarter-cli).
//!
//! Needs quarter-cli: set `QUARTER_BIN` to its `quarter`, or have it on PATH (other
//! programs of that name are passed over). Without it each test prints "SKIPPED ..."
//! and passes. When `QUARTER_BIN` is set and does not run, the test fails. The Parquet test also needs a Python with duckdb
//! next to `QUARTER_BIN` (the venv quarter-cli lives in) to write its fixture.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use entropy::tables::{TableCompare, TableError, TableFormat};
use quarter_engine::process::{ProcessError, ProcessRunner, QUARTER_BIN_ENV, find_engine};
use quarter_engine::ExitCode;

// A small feature table: one prediction score moves, one row leaves, one arrives,
// and a column is added.
const TRAIN_V1: &str = "user_id,day,clicks,score\n\
101,2026-12-01,4,0.12\n\
101,2026-12-02,0,0.08\n\
102,2026-12-01,9,0.77\n\
103,2026-12-01,2,0.31\n";
const TRAIN_V2: &str = "user_id,day,clicks,score,fold\n\
101,2026-12-01,4,0.12,1\n\
101,2026-12-02,0,0.11,1\n\
102,2026-12-01,9,0.77,2\n\
104,2026-12-01,5,0.42,2\n";

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("entropy-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn write(&self, name: &str, body: &str) -> String {
        let p = self.0.join(name);
        fs::write(&p, body).unwrap();
        p.to_string_lossy().into_owned()
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn runner(test: &str) -> Option<ProcessRunner> {
    let named = std::env::var(QUARTER_BIN_ENV).ok().filter(|s| !s.trim().is_empty());
    match find_engine(named.as_deref(), &std::env::var_os("PATH").unwrap_or_default()) {
        Ok((r, version)) => {
            eprintln!("{test}: using {} (quarter-cli {version})", r.program);
            Some(r.with_timeout(Duration::from_secs(120)))
        }
        Err(e @ (ProcessError::NotFound(_) | ProcessError::Another(_))) if named.is_none() => {
            eprintln!("SKIPPED {test}: {e}");
            None
        }
        Err(e) => panic!("{test}: {QUARTER_BIN_ENV}={named:?}: {e}"),
    }
}

#[test]
fn e2e_two_csv_tables_by_compound_key() {
    let Some(r) = runner("e2e_two_csv_tables") else { return };
    let dir = TempDir::new("csv");
    let cmp = TableCompare::new(dir.write("v1.csv", TRAIN_V1), dir.write("v2.csv", TRAIN_V2), &["user_id", "day"]);
    let s = cmp.run_process(r).unwrap_or_else(|e| panic!("compare failed: {e}"));
    eprintln!("{}", s.render_text());
    assert_eq!(s.exit_code(), ExitCode::Different, "{s:?}");
    assert_eq!(s.refused, None);
    assert_eq!(s.key, ["user_id", "day"]);
    assert_eq!((s.added, s.removed, s.changed), (1, 1, 1), "{s:?}");
    assert_eq!(s.changed_by_column.get("score"), Some(&1), "{s:?}");
    assert!(s.columns_added.iter().any(|c| c.contains("fold")), "{s:?}");
}

#[test]
fn e2e_same_table_is_fine() {
    let Some(r) = runner("e2e_same_table") else { return };
    let dir = TempDir::new("same");
    let cmp = TableCompare::new(dir.write("a.csv", TRAIN_V1), dir.write("b.csv", TRAIN_V1), &["user_id", "day"]);
    let s = cmp.run_process(r).unwrap();
    assert_eq!(s.exit_code(), ExitCode::Fine, "{s:?}");
    assert_eq!(s.verdict, "same");
}

#[test]
fn e2e_a_key_that_is_not_unique_is_refused() {
    let Some(r) = runner("e2e_key_not_unique") else { return };
    let dir = TempDir::new("dup");
    // user_id alone repeats (101 twice), so the engine must refuse.
    let cmp = TableCompare::new(dir.write("a.csv", TRAIN_V1), dir.write("b.csv", TRAIN_V2), &["user_id"]);
    let s = cmp.run_process(r).unwrap();
    assert_eq!(s.exit_code(), ExitCode::Error, "{s:?}");
    assert_eq!(s.refused.as_deref(), Some("duplicate_key"));
}

#[test]
fn e2e_unknown_format_never_reaches_the_engine() {
    // Runs without quarter-cli: the refusal happens first.
    let r = TableCompare::new("a.csv", "model.pkl", &["id"]).run_process(ProcessRunner::new("/nonexistent/quarter"));
    assert!(matches!(r, Err(TableError::UnsupportedFormat(_))), "{r:?}");
}

/// The Python in the same folder as the `quarter` program (its venv), if it has duckdb.
fn duckdb_python(program: &str) -> Option<PathBuf> {
    let bin = which(program)?;
    let py = bin.parent()?.join("python");
    let ok = Command::new(&py).args(["-c", "import duckdb"]).output().ok()?.status.success();
    ok.then_some(py)
}

fn which(program: &str) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return Some(p.to_path_buf());
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(program)).find(|c| c.is_file())
}

#[test]
fn e2e_parquet_against_csv() {
    let Some(r) = runner("e2e_parquet") else { return };
    let Some(py) = duckdb_python(&r.program) else {
        eprintln!("SKIPPED e2e_parquet: no Python with duckdb next to the quarter program to write the fixture");
        return;
    };
    let dir = TempDir::new("pq");
    let csv = dir.write("v2.csv", TRAIN_V2);
    let pq = dir.path("v2.parquet");
    let script = "import duckdb, sys\n\
                  duckdb.sql(f\"COPY (SELECT * FROM read_csv('{sys.argv[1]}', all_varchar=true)) TO '{sys.argv[2]}' (FORMAT parquet)\")";
    let out = Command::new(&py).args(["-I", "-c", script, &csv, &pq]).output().unwrap();
    assert!(out.status.success(), "fixture: {}", String::from_utf8_lossy(&out.stderr));

    let v1 = dir.write("v1.csv", TRAIN_V1);
    let s = TableCompare::new(v1, pq.clone(), &["user_id", "day"]).run_process(r.clone()).unwrap();
    eprintln!("{}", s.render_text());
    assert_eq!(s.format_b, TableFormat::Parquet);
    assert_eq!(s.exit_code(), ExitCode::Different, "{s:?}");
    assert_eq!((s.added, s.removed, s.changed), (1, 1, 1), "{s:?}");

    // The same rows as CSV and as Parquet are the same table.
    let s = TableCompare::new(csv, pq, &["user_id", "day"]).run_process(r).unwrap();
    assert_eq!(s.exit_code(), ExitCode::Fine, "{s:?}");
}
