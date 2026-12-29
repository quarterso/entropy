//! Table compare: two data files (CSV, TSV, Parquet, JSON, JSON Lines, Excel) matched by key.
//!
//! This is the Entropy face of the engine's Compare capability. It does not read the
//! files itself: it hands them to the engine (today [`ProcessEngine`], which runs the
//! real `quarter diff A B --key K --format json`) and turns the report into a summary
//! a data scientist reads: rows added, removed and changed, which columns changed most,
//! and schema moves.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use quarter_engine::process::{Found, ProcessEngine, ProcessRunner};
use quarter_engine::{CompareRequest, Engine, EngineError, ExitCode, Report};
use serde::Serialize;

/// The file formats `quarter diff` reads today, by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TableFormat {
    Csv,
    Tsv,
    Parquet,
    Json,
    JsonLines,
    Excel,
}

impl TableFormat {
    /// The format for a path, from its extension. None when the engine does not read it.
    pub fn detect(path: &str) -> Option<TableFormat> {
        let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "csv" => TableFormat::Csv,
            "tsv" | "tab" => TableFormat::Tsv,
            "parquet" | "pq" => TableFormat::Parquet,
            "json" => TableFormat::Json,
            "jsonl" | "ndjson" => TableFormat::JsonLines,
            "xlsx" | "xlsm" => TableFormat::Excel,
            _ => return None,
        })
    }
}

/// Why a table compare gave no summary.
#[derive(Debug)]
pub enum TableError {
    /// A file has an extension the engine does not read. Refused before the engine runs.
    UnsupportedFormat(String),
    /// The engine did not run or did not print a report.
    Engine(EngineError),
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TableError::UnsupportedFormat(p) => write!(
                f,
                "{p}: not a table format Entropy reads (CSV, TSV, Parquet, JSON, JSON Lines, Excel)"
            ),
            TableError::Engine(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for TableError {}

impl From<EngineError> for TableError {
    fn from(e: EngineError) -> Self {
        TableError::Engine(e)
    }
}

/// One table compare to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCompare {
    pub a: String,
    pub b: String,
    /// Key columns. Empty lets the engine guess (it says so on stderr).
    pub key: Vec<String>,
    pub show_values: bool,
}

impl TableCompare {
    pub fn new(a: impl Into<String>, b: impl Into<String>, key: &[&str]) -> Self {
        TableCompare {
            a: a.into(),
            b: b.into(),
            key: key.iter().map(|k| k.to_string()).collect(),
            show_values: false,
        }
    }

    pub fn request(&self) -> CompareRequest {
        CompareRequest { a: self.a.clone(), b: self.b.clone(), key: self.key.clone(), show_values: self.show_values }
    }

    /// Both formats, or the first path the engine cannot read.
    pub fn formats(&self) -> Result<(TableFormat, TableFormat), TableError> {
        let fa = TableFormat::detect(&self.a).ok_or_else(|| TableError::UnsupportedFormat(self.a.clone()))?;
        let fb = TableFormat::detect(&self.b).ok_or_else(|| TableError::UnsupportedFormat(self.b.clone()))?;
        Ok((fa, fb))
    }

    /// Run through any engine.
    pub fn run(&self, engine: &dyn Engine) -> Result<TableSummary, TableError> {
        let (fa, fb) = self.formats()?;
        let report = engine.compare(&self.request())?;
        Ok(TableSummary::from_report(report, fa, fb))
    }

    /// Run through the real `quarter` CLI (`QUARTER_BIN`, or `quarter` on PATH). By its bare name another program can
    /// be meant, such as the older Quarter Hub, so then the one that is quarter-cli is looked for.
    pub fn run_process(&self, runner: ProcessRunner) -> Result<TableSummary, TableError> {
        self.formats()?;
        let runner = if runner.program == "quarter" { Found::default().runner().map_err(EngineError::from)?.with_timeout(runner.timeout) } else { runner };
        self.run(&ProcessEngine::new(runner))
    }
}

/// What a person reads after a table compare.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TableSummary {
    pub a: String,
    pub b: String,
    pub format_a: TableFormat,
    pub format_b: TableFormat,
    pub key: Vec<String>,
    pub exit: i32,
    pub verdict: String,
    pub added: usize,
    pub removed: usize,
    pub changed: u64,
    /// Changed cells per column, from the changed list the engine printed.
    /// When the engine capped that list this counts only what it printed.
    pub changed_by_column: BTreeMap<String, u64>,
    pub changed_list_capped: bool,
    pub columns_added: Vec<String>,
    pub columns_removed: Vec<String>,
    pub columns_renamed: usize,
    pub columns_type_changed: usize,
    /// Rows that look re-keyed (the engine's possible_rekey).
    pub possible_rekey: usize,
    /// Set when the engine refused: its error kind (duplicate_key, missing_key, ...).
    pub refused: Option<String>,
}

fn names(list: &[serde_json::Value]) -> Vec<String> {
    list.iter()
        .map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Object(o) => o
                .get("name")
                .or_else(|| o.get("column"))
                .and_then(|n| n.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string()),
            other => other.to_string(),
        })
        .collect()
}

impl TableSummary {
    pub fn from_report(report: Report, format_a: TableFormat, format_b: TableFormat) -> TableSummary {
        let mut changed_by_column = BTreeMap::new();
        for c in &report.changed {
            if let Some(col) = c.get("column").and_then(|v| v.as_str()) {
                *changed_by_column.entry(col.to_string()).or_insert(0) += 1;
            }
        }
        let changed = report.changed_total();
        TableSummary {
            exit: report.exit_code().code(),
            verdict: report.verdict(),
            added: report.added.len(),
            removed: report.removed.len(),
            changed,
            changed_list_capped: changed > report.changed.len() as u64,
            changed_by_column,
            columns_added: names(&report.schema.added_columns),
            columns_removed: names(&report.schema.removed_columns),
            columns_renamed: report.schema.renamed.len(),
            columns_type_changed: report.schema.type_changed.len(),
            possible_rekey: report.possible_rekey.len(),
            refused: report.error.as_ref().map(|e| e.kind.clone()),
            a: report.a,
            b: report.b,
            key: report.key,
            format_a,
            format_b,
        }
    }

    pub fn exit_code(&self) -> ExitCode {
        ExitCode::from_code(self.exit).unwrap_or(ExitCode::Error)
    }

    /// Plain text for the bottom panel or a terminal.
    pub fn render_text(&self) -> String {
        let mut s = format!("{} vs {} (key: {})\n{}\n", self.a, self.b, self.key.join(","), self.verdict);
        if self.refused.is_some() {
            return s;
        }
        if !self.changed_by_column.is_empty() {
            let mut cols: Vec<_> = self.changed_by_column.iter().collect();
            cols.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
            let parts: Vec<String> = cols.iter().map(|(c, n)| format!("{c} {n}")).collect();
            s.push_str(&format!("changed cells by column: {}", parts.join(", ")));
            if self.changed_list_capped {
                s.push_str(" (list capped; counts are a sample)");
            }
            s.push('\n');
        }
        if !self.columns_added.is_empty() {
            s.push_str(&format!("columns added: {}\n", self.columns_added.join(", ")));
        }
        if !self.columns_removed.is_empty() {
            s.push_str(&format!("columns removed: {}\n", self.columns_removed.join(", ")));
        }
        if self.columns_renamed > 0 {
            s.push_str(&format!("columns renamed: {}\n", self.columns_renamed));
        }
        if self.columns_type_changed > 0 {
            s.push_str(&format!("columns with a new type: {}\n", self.columns_type_changed));
        }
        if self.possible_rekey > 0 {
            s.push_str(&format!("rows that may have a new key: {}\n", self.possible_rekey));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quarter_engine::{CheckpointRequest, ReportError, RunsCompareRequest};
    use std::cell::RefCell;

    /// An engine that returns a canned report and records the request.
    struct Canned {
        report: Report,
        seen: RefCell<Option<CompareRequest>>,
    }

    impl Engine for Canned {
        fn compare(&self, req: &CompareRequest) -> Result<Report, EngineError> {
            *self.seen.borrow_mut() = Some(req.clone());
            Ok(self.report.clone())
        }
        fn checkpoint(&self, _: &CheckpointRequest) -> Result<Report, EngineError> {
            Err(EngineError::NotYet("checkpoint"))
        }
        fn runs_compare(&self, _: &RunsCompareRequest) -> Result<Report, EngineError> {
            Err(EngineError::NotYet("runs compare"))
        }
    }

    fn canned(json: &str) -> Canned {
        Canned { report: Report::from_json_line(json).unwrap(), seen: RefCell::new(None) }
    }

    #[test]
    fn formats_by_extension() {
        assert_eq!(TableFormat::detect("data/train.CSV"), Some(TableFormat::Csv));
        assert_eq!(TableFormat::detect("x.parquet"), Some(TableFormat::Parquet));
        assert_eq!(TableFormat::detect("evals.jsonl"), Some(TableFormat::JsonLines));
        assert_eq!(TableFormat::detect("book.xlsx"), Some(TableFormat::Excel));
        assert_eq!(TableFormat::detect("model.pkl"), None);
        assert_eq!(TableFormat::detect("noext"), None);
    }

    #[test]
    fn an_unknown_format_is_refused_before_the_engine_runs() {
        let e = canned(r#"{"a":"a","b":"b"}"#);
        let r = TableCompare::new("a.csv", "model.pkl", &["id"]).run(&e);
        assert!(matches!(r, Err(TableError::UnsupportedFormat(ref p)) if p == "model.pkl"), "{r:?}");
        assert!(e.seen.borrow().is_none());
    }

    #[test]
    fn the_request_carries_files_and_key() {
        let e = canned(r#"{"a":"a.csv","b":"b.parquet","key":["user_id","day"]}"#);
        let s = TableCompare::new("a.csv", "b.parquet", &["user_id", "day"]).run(&e).unwrap();
        let req = e.seen.borrow().clone().unwrap();
        assert_eq!(req.key, ["user_id", "day"]);
        assert_eq!(s.format_b, TableFormat::Parquet);
        assert_eq!(s.exit_code(), ExitCode::Fine);
        assert_eq!(s.verdict, "same");
    }

    #[test]
    fn changes_are_counted_by_column() {
        let e = canned(
            r#"{"a":"a.csv","b":"b.csv","key":["id"],
                "added":[[7]],"removed":[],
                "changed":[{"key":[1],"column":"score"},{"key":[2],"column":"score"},{"key":[2],"column":"label"}],
                "changed_count":5,
                "schema":{"added_columns":["fold"],"removed_columns":[],"renamed":[],"type_changed":[]}}"#,
        );
        let s = TableCompare::new("a.csv", "b.csv", &["id"]).run(&e).unwrap();
        assert_eq!(s.exit_code(), ExitCode::Different);
        assert_eq!((s.added, s.removed, s.changed), (1, 0, 5));
        assert_eq!(s.changed_by_column["score"], 2);
        assert_eq!(s.changed_by_column["label"], 1);
        assert!(s.changed_list_capped);
        assert_eq!(s.columns_added, ["fold"]);
        let t = s.render_text();
        assert!(t.contains("changed cells by column: score 2, label 1 (list capped"), "{t}");
        assert!(t.contains("columns added: fold"), "{t}");
    }

    #[test]
    fn a_refusal_keeps_its_kind() {
        let mut e = canned(r#"{"a":"a.csv","b":"b.csv","key":["id"]}"#);
        e.report.error = Some(ReportError { kind: "duplicate_key".into(), message: "id 1 appears twice".into() });
        let s = TableCompare::new("a.csv", "b.csv", &["id"]).run(&e).unwrap();
        assert_eq!(s.exit_code(), ExitCode::Error);
        assert_eq!(s.refused.as_deref(), Some("duplicate_key"));
        assert!(s.render_text().contains("refused: id 1 appears twice"));
    }

    #[test]
    fn an_engine_error_passes_through() {
        struct Down;
        impl Engine for Down {
            fn compare(&self, _: &CompareRequest) -> Result<Report, EngineError> {
                Err(EngineError::Spawn("quarter was not found".into()))
            }
            fn checkpoint(&self, _: &CheckpointRequest) -> Result<Report, EngineError> {
                Err(EngineError::NotYet("checkpoint"))
            }
            fn runs_compare(&self, _: &RunsCompareRequest) -> Result<Report, EngineError> {
                Err(EngineError::NotYet("runs compare"))
            }
        }
        let r = TableCompare::new("a.csv", "b.csv", &["id"]).run(&Down);
        assert!(matches!(r, Err(TableError::Engine(EngineError::Spawn(_)))), "{r:?}");
    }
}
