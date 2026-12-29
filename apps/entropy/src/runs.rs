//! Run-metrics compare: the generic results file from Runs slice 1.
//!
//! A results file is one run's metrics: name, value, and optionally unit, low limit,
//! high limit and timestamp. It is CSV (a header row with `name` and `value`) or JSON
//! (a flat or nested object of numbers, a list of records, or `{"metrics": [...]}`).
//!
//! Each side of a compare is one or more runs. With one run on a side the report says
//! "may be noise": one run cannot tell a real move from run-to-run variation. With two
//! or more on each side it compares means and flags moves smaller than the spread.
//! This is done in Rust here; the engine's `runs_compare` is not built yet.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use quarter_engine::ExitCode;
use serde::Serialize;
use serde_json::Value;

/// One metric from one run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Metric {
    pub name: String,
    /// NaN when the file said nan or left the value empty; such a metric is not checked.
    pub value: f64,
    pub unit: Option<String>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub timestamp: Option<String>,
    /// The value was written with a % sign. `--abs-tol` is then in points of percent, as written.
    #[serde(skip)]
    pub pct: bool,
    /// The same for the low and the high limit.
    #[serde(skip)]
    pub limit_pct: (bool, bool),
}

/// One run's metrics, by name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunMetrics {
    pub source: String,
    pub metrics: BTreeMap<String, Metric>,
    /// Things the reader did that a person should know (a repeated name resolved by timestamp).
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MetricsError {
    Read(String),
    Parse(String),
    /// The same metric twice in one run, with no timestamps to pick the latest.
    Duplicate { source: String, name: String },
    Empty(String),
}

impl fmt::Display for MetricsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MetricsError::Read(m) => write!(f, "could not read: {m}"),
            MetricsError::Parse(m) => write!(f, "not a metrics file: {m}"),
            MetricsError::Duplicate { source, name } => write!(
                f,
                "{source}: metric {name} appears more than once with no timestamp to pick the latest"
            ),
            MetricsError::Empty(s) => write!(f, "{s}: no metrics found"),
        }
    }
}

impl std::error::Error for MetricsError {}

impl RunMetrics {
    /// Read a results file; the extension picks the reader (.json, else CSV).
    pub fn read(path: &Path) -> Result<RunMetrics, MetricsError> {
        let text = quarter_report::read_text(path, crate::LARGEST_FILE).map_err(|e| MetricsError::Read(format!("{}: {e}", path.display())))?;
        let source = path.display().to_string();
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("json"))
            .unwrap_or(false);
        if is_json {
            RunMetrics::from_json(&source, &text)
        } else {
            let mut m = RunMetrics::from_csv(&source, &text)?;
            // A file that ends with no line end may end inside its last field (12.5 kept as 12): that metric is not vouched for.
            if !quarter_report::ends_its_line(&text) {
                m.not_whole_end(&text);
            }
            Ok(m)
        }
    }

    fn not_whole_end(&mut self, text: &str) {
        let (records, _) = csv_records(text);
        let mut lines = records.into_iter().filter(|r| !(r.len() == 1 && r[0].trim().is_empty()));
        let Some(header) = lines.next() else { return };
        let Some(last) = lines.last() else { return };
        let Some(ni) = header.iter().position(|h| ["name", "metric"].iter().any(|w| h.trim().eq_ignore_ascii_case(w))) else { return };
        // Only the last field of the file can be cut. When it is not a number (the unit, say), the numbers were written whole. A limit of
        // 0.95 that is kept as 0.9 is another limit, and a line that ends before its last column may have lost one.
        let numbers = ["value", "low", "min_limit", "lower", "high", "max_limit", "upper"];
        let ends_in_one = header.get(last.len().saturating_sub(1)).is_some_and(|h| numbers.iter().any(|w| h.trim().eq_ignore_ascii_case(w)));
        if last.len() >= header.len() && !ends_in_one {
            return;
        }
        let name = last.get(ni).map(|s| s.trim().to_string()).unwrap_or_default();
        let line = self.source.clone();
        if let Some(m) = self.metrics.get_mut(&name) {
            m.value = f64::NAN;
            self.notes.push(format!("{line}: the line of {name} is the last one and the file ends with no line end, so its value or its limit may be cut and it was not checked. To fix it, add a line end at the end of the file, or export it again"));
        }
    }

    pub fn from_json(source: &str, text: &str) -> Result<RunMetrics, MetricsError> {
        let v: Value = serde_json::from_str(text).map_err(|e| {
            let hint = if text.contains("NaN") || text.contains("Infinity") {
                " (NaN and Infinity are not JSON; write null or a string)"
            } else {
                ""
            };
            MetricsError::Parse(format!("{source}: {e}{hint}"))
        })?;
        let mut rows = Vec::new();
        match &v {
            Value::Array(items) => records(source, items, &mut rows)?,
            Value::Object(o) => match o.get("metrics") {
                Some(Value::Array(items)) => records(source, items, &mut rows)?,
                Some(Value::Object(m)) => flatten(source, "", m, &mut rows)?,
                _ => flatten(source, "", o, &mut rows)?,
            },
            _ => return Err(MetricsError::Parse(format!("{source}: expected an object or a list"))),
        }
        RunMetrics::from_rows(source, rows)
    }

    pub fn from_csv(source: &str, text: &str) -> Result<RunMetrics, MetricsError> {
        let (records, open) = csv_records(text);
        if open {
            return Err(MetricsError::Parse(format!("{source}: a quote is not closed, so the rows after it cannot be told apart")));
        }
        let mut lines = records.into_iter().filter(|r| !(r.len() == 1 && r[0].trim().is_empty()));
        let header = lines.next().ok_or_else(|| MetricsError::Empty(source.to_string()))?;
        let col = |want: &[&str]| header.iter().position(|h| want.iter().any(|w| h.trim().eq_ignore_ascii_case(w)));
        let (Some(ni), Some(vi)) = (col(&["name", "metric"]), col(&["value"])) else {
            return Err(MetricsError::Parse(format!("{source}: the header needs a name and a value column")));
        };
        let ui = col(&["unit", "units"]);
        let li = col(&["low", "min_limit", "lower"]);
        let hi = col(&["high", "max_limit", "upper"]);
        let ti = col(&["timestamp", "time", "ts"]);
        let cell = |r: &Vec<String>, i: Option<usize>| -> Option<String> {
            i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        };
        let mut rows = Vec::new();
        for (n, r) in lines.enumerate() {
            let name = cell(&r, Some(ni))
                .ok_or_else(|| MetricsError::Parse(format!("{source}: row {} has no name", n + 2)))?;
            let value = match cell(&r, Some(vi)) {
                None => f64::NAN,
                Some(s) => number(&s)
                    .ok_or_else(|| MetricsError::Parse(format!("{source}: {name}: value {s:?} is not a number")))?,
            };
            let limit = |i| -> Result<Option<f64>, MetricsError> {
                match cell(&r, i) {
                    None => Ok(None),
                    // A limit of nan holds nothing: 99 > NaN is false. It is refused, as a word would be.
                    Some(s) => number(&s)
                        .filter(|x| x.is_finite())
                        .map(Some)
                        .ok_or_else(|| MetricsError::Parse(format!("{source}: {name}: limit {s:?} is not a number"))),
                }
            };
            let pct = cell(&r, Some(vi)).is_some_and(|s| s.ends_with('%'));
            let in_pct = |i| cell(&r, i).is_some_and(|s| s.ends_with('%'));
            rows.push(Metric { value, unit: cell(&r, ui), low: limit(li)?, high: limit(hi)?, timestamp: cell(&r, ti), pct, limit_pct: (in_pct(li), in_pct(hi)), name });
        }
        RunMetrics::from_rows(source, rows)
    }

    fn from_rows(source: &str, rows: Vec<Metric>) -> Result<RunMetrics, MetricsError> {
        if rows.is_empty() {
            return Err(MetricsError::Empty(source.to_string()));
        }
        let mut out = RunMetrics { source: source.to_string(), ..Default::default() };
        let mut repeated: BTreeMap<String, usize> = BTreeMap::new();
        for m in rows {
            match out.metrics.get(&m.name) {
                None => {
                    out.metrics.insert(m.name.clone(), m);
                }
                Some(prev) => {
                    let (Some(t0), Some(t1)) = (&prev.timestamp, &m.timestamp) else {
                        return Err(MetricsError::Duplicate { source: source.to_string(), name: m.name });
                    };
                    *repeated.entry(m.name.clone()).or_insert(1) += 1;
                    // ISO 8601 timestamps sort as text; steps and epoch seconds such as 9.5 and 10.2 sort as numbers.
                    // Ties keep the later row.
                    let later = match (t0.trim().parse::<f64>(), t1.trim().parse::<f64>()) {
                        (Ok(a), Ok(b)) => b >= a,
                        _ => t1 >= t0,
                    };
                    if later {
                        out.metrics.insert(m.name.clone(), m);
                    }
                }
            }
        }
        for (name, n) in repeated {
            out.notes.push(format!("{source}: {name} was logged {n} times; using the latest by timestamp"));
        }
        Ok(out)
    }
}

/// Parse a number cell. Accepts nan and inf spellings; NaN marks "not checked".
fn number(s: &str) -> Option<f64> {
    let t = s.trim();
    // 50 % is the fraction 0.5, so a metric written in percent meets the same one kept as a fraction.
    match t.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|v| v / 100.),
        None => t.parse::<f64>().ok(),
    }
}

fn json_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Null => Some(f64::NAN),
        Value::String(s) => number(s),
        _ => None,
    }
}

fn opt_str(o: &serde_json::Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(|v| v.as_str()).map(str::to_string)
}

fn opt_num(source: &str, name: &str, o: &serde_json::Map<String, Value>, k: &str) -> Result<Option<f64>, MetricsError> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        // A limit of "nan" holds nothing, as in a CSV.
        Some(v) => json_number(v)
            .filter(|x| x.is_finite())
            .map(Some)
            .ok_or_else(|| MetricsError::Parse(format!("{source}: {name}: {k} is not a number"))),
    }
}

fn record(source: &str, name: String, o: &serde_json::Map<String, Value>) -> Result<Metric, MetricsError> {
    let value = json_number(o.get("value").unwrap_or(&Value::Null))
        .ok_or_else(|| MetricsError::Parse(format!("{source}: {name}: value is not a number")))?;
    let in_pct = |k: &str| matches!(o.get(k), Some(Value::String(s)) if s.trim().ends_with('%'));
    Ok(Metric {
        value,
        unit: opt_str(o, "unit"),
        low: opt_num(source, &name, o, "low")?,
        high: opt_num(source, &name, o, "high")?,
        timestamp: opt_str(o, "timestamp"),
        pct: in_pct("value"),
        limit_pct: (in_pct("low"), in_pct("high")),
        name,
    })
}

fn records(source: &str, items: &[Value], out: &mut Vec<Metric>) -> Result<(), MetricsError> {
    for (i, it) in items.iter().enumerate() {
        let o = it
            .as_object()
            .ok_or_else(|| MetricsError::Parse(format!("{source}: item {i} is not an object")))?;
        let name = opt_str(o, "name")
            .or_else(|| opt_str(o, "metric"))
            .ok_or_else(|| MetricsError::Parse(format!("{source}: item {i} has no name")))?;
        out.push(record(source, name, o)?);
    }
    Ok(())
}

/// `{"loss": 0.2, "eval": {"acc": 0.9}}` gives loss and eval.acc. An object with a
/// `value` field is one metric record.
fn flatten(source: &str, prefix: &str, o: &serde_json::Map<String, Value>, out: &mut Vec<Metric>) -> Result<(), MetricsError> {
    for (k, v) in o {
        let name = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        match v {
            Value::Object(inner) if inner.contains_key("value") => out.push(record(source, name, inner)?),
            Value::Object(inner) => flatten(source, &name, inner, out)?,
            // "NaN" as a string is what a program writes for a loss that broke down, since JSON has no NaN. It is a metric that is not checked.
            Value::Number(_) | Value::Null | Value::String(_) if !matches!(v, Value::String(s) if !number(s).is_some_and(f64::is_nan)) => out.push(Metric {
                value: json_number(v).unwrap_or(f64::NAN),
                unit: None,
                low: None,
                high: None,
                timestamp: None,
                pct: false,
                limit_pct: (false, false),
                name,
            }),
            // Strings, booleans and lists (a config value, a confusion matrix) are not metrics.
            _ => {}
        }
    }
    Ok(())
}

/// A small RFC 4180 reader: quoted fields, doubled quotes, commas and newlines in quotes.
/// The rows of a CSV, and whether a quote was still open at the end.
fn csv_records(text: &str) -> (Vec<Vec<String>>, bool) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                out.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        out.push(row);
    }
    (out, quoted)
}

/// One side's numbers for one metric.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SideStats {
    /// Runs on this side that have the metric with a number.
    pub n: usize,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub unit: Option<String>,
    /// Each run's value, in the order the runs were given.
    #[serde(skip)]
    pub values: Vec<f64>,
}

impl SideStats {
    pub fn spread(&self) -> f64 {
        self.max - self.min
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricStatus {
    Same,
    Moved,
    Added,
    Removed,
    /// It could not be compared: NaN, units that differ, or a run of a side that lacks it.
    NotChecked,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricDelta {
    pub name: String,
    pub status: MetricStatus,
    pub a: Option<SideStats>,
    pub b: Option<SideStats>,
    pub unit: Option<String>,
    /// b mean minus a mean.
    pub delta: Option<f64>,
    /// delta as a percent of |a mean|; None when a mean is 0.
    pub delta_pct: Option<f64>,
    /// With 2+ runs a side: the move is no larger than the bigger side's spread.
    pub within_spread: bool,
    /// A run of side B lies outside the limits (low, high): its own, or where B gives none, those of A.
    pub out_of_limits: bool,
    pub note: Option<String>,
    /// For a metric that moved, with two or more runs on each side: how often luck alone makes a gap this large (Welch's
    /// t-test on the runs of each side). None when it cannot be told.
    pub luck: Option<f64>,
    /// In words: is the gap luck? Set for every metric that moved.
    pub luck_words: Option<String>,
}

/// The p under which a gap is called unlikely to be luck.
pub const LUCK_BELOW: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunsOptions {
    /// Moves at or below this absolute size count as the same, in the units the values are written in (points for values
    /// written as %, the fraction itself for values written as fractions).
    pub abs_tol: f64,
    /// Moves at or below this fraction of |a| count as the same.
    pub rel_tol: f64,
}

impl Default for RunsOptions {
    fn default() -> Self {
        RunsOptions { abs_tol: 0.0, rel_tol: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunsReport {
    pub runs_a: Vec<String>,
    pub runs_b: Vec<String>,
    pub metrics: Vec<MetricDelta>,
    /// Set when a side has one run: the moves may be noise.
    pub noise_note: Option<String>,
    pub notes: Vec<String>,
    pub exit: i32,
    pub verdict: String,
}

impl RunsReport {
    pub fn exit_code(&self) -> ExitCode {
        ExitCode::from_code(self.exit).unwrap_or(ExitCode::Error)
    }

    pub fn count(&self, s: MetricStatus) -> usize {
        self.metrics.iter().filter(|m| m.status == s).count()
    }

    pub fn get(&self, name: &str) -> Option<&MetricDelta> {
        self.metrics.iter().find(|m| m.name == name)
    }

    pub fn render_text(&self) -> String {
        let mut s = format!("{}\n", self.verdict);
        if let Some(n) = &self.noise_note {
            s.push_str(&format!("note: {n}\n"));
        }
        for m in &self.metrics {
            let unit = m.unit.as_deref().map(|u| format!(" {u}")).unwrap_or_default();
            let v = |x: &Option<SideStats>| x.as_ref().map(|x| fmt_num(x.mean)).unwrap_or_else(|| "-".into());
            let line = match m.status {
                MetricStatus::Same => format!("  same     {}: {}{unit}", m.name, v(&m.b)),
                MetricStatus::Added => format!("  added    {}: {}{unit}", m.name, v(&m.b)),
                MetricStatus::Removed => format!("  removed  {}: was {}{unit}", m.name, v(&m.a)),
                MetricStatus::NotChecked => {
                    format!("  unchecked {}: {}", m.name, m.note.clone().unwrap_or_default())
                }
                MetricStatus::Moved => {
                    let d = m.delta.unwrap_or(0.0);
                    let pct = m.delta_pct.map(|p| format!(" ({p:+.2}%)")).unwrap_or_default();
                    let mut l = format!("  moved    {}: {} -> {}{unit}, {}{pct}", m.name, v(&m.a), v(&m.b), fmt_signed(d));
                    if m.within_spread {
                        l.push_str(", within run-to-run spread");
                    }
                    if let Some(w) = &m.luck_words {
                        l.push_str(&format!(", {w}"));
                    }
                    l
                }
            };
            s.push_str(&line);
            if m.out_of_limits {
                s.push_str(", OUT OF LIMITS");
            }
            s.push('\n');
        }
        for n in &self.notes {
            s.push_str(&format!("note: {n}\n"));
        }
        s
    }
}

fn fmt_num(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn fmt_signed(x: f64) -> String {
    if x >= 0.0 { format!("+{}", fmt_num(x)) } else { fmt_num(x) }
}

/// The note the plan asks for when a side has one run.
pub fn noise_note(n_a: usize, n_b: usize) -> Option<String> {
    match (n_a, n_b) {
        (1, 1) => Some("one run each side: may be noise".into()),
        (1, _) => Some("one run on side A: may be noise".into()),
        (_, 1) => Some("one run on side B: may be noise".into()),
        _ => None,
    }
}

/// Stats for one metric over a side's runs, or a reason it cannot be compared.
fn side(runs: &[RunMetrics], name: &str) -> Option<Result<(SideStats, Option<f64>, Option<f64>), String>> {
    let ms: Vec<&Metric> = runs.iter().filter_map(|r| r.metrics.get(name)).collect();
    if ms.is_empty() {
        return None;
    }
    let units: Vec<&str> = ms.iter().filter_map(|m| m.unit.as_deref()).collect();
    if units.windows(2).any(|w| w[0] != w[1]) {
        return Some(Err(format!("units differ between runs on one side ({})", units.join(", "))));
    }
    if !units.is_empty() && units.len() < ms.len() {
        return Some(Err(format!("only some of the runs on one side give the unit {}", units[0])));
    }
    if ms.iter().any(|m| !m.value.is_finite()) {
        return Some(Err("a value is NaN, empty or infinite".into()));
    }
    let vals: Vec<f64> = ms.iter().map(|m| m.value).collect();
    let mean = vals.iter().sum::<f64>() / vals.len() as f64;
    let min = vals.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let low = ms.iter().rev().find_map(|m| m.low);
    let high = ms.iter().rev().find_map(|m| m.high);
    Some(Ok((SideStats { n: vals.len(), mean, min, max, unit: units.first().map(|u| u.to_string()), values: vals }, low, high)))
}

/// A limit and the values held against it, where one is written with % and the other is a bare number over 1: 99% is 0.99
/// inside, and under a high of 95 it would pass. Which scale was meant is not known, so the words say why nothing is judged.
fn scales_differ(a: &[RunMetrics], b: &[RunMetrics], name: &str) -> Option<String> {
    let of = |runs: &[RunMetrics], get: fn(&Metric) -> Option<(f64, bool)>| runs.iter().rev().filter_map(|r| r.metrics.get(name)).find_map(get);
    let low: fn(&Metric) -> Option<(f64, bool)> = |m| m.low.map(|l| (l, m.limit_pct.0));
    let high: fn(&Metric) -> Option<(f64, bool)> = |m| m.high.map(|h| (h, m.limit_pct.1));
    for (word, get) in [("low", low), ("high", high)] {
        let Some((limit, limit_pct)) = of(b, get).or_else(|| of(a, get)) else { continue };
        for m in b.iter().filter_map(|r| r.metrics.get(name)) {
            if m.pct != limit_pct && (if m.pct { limit } else { m.value }).abs() > 1. {
                let show = |x: f64, pct: bool| if pct { format!("{}%", fmt_num(x * 100.)) } else { fmt_num(x) };
                return Some(format!("the value {} and the {word} limit {} are not on one scale: one has a % sign and one has not. Write both with %, or both without", show(m.value, m.pct), show(limit, limit_pct)));
            }
        }
    }
    None
}

/// Is the gap between two sides luck? Welch's t-test on the values of the runs of each side, which needs two on each side.
fn luck_of(x: &SideStats, y: &SideStats) -> (Option<f64>, Option<String>) {
    if x.n < 2 || y.n < 2 {
        return (None, Some(format!("cannot say if it is luck: {} has one run, and one run cannot show how much a result varies by chance", if x.n < 2 { "side A" } else { "side B" })));
    }
    match crate::groups::compare(&[("A".into(), x.values.clone()), ("B".into(), y.values.clone())]) {
        Ok(a) if a.pairs[0].luck.is_finite() => {
            let p = a.pairs[0].luck;
            let say = crate::groups::p_value(p);
            (Some(p), Some(if p < LUCK_BELOW { format!("unlikely to be luck ({say}, Welch's t-test)") } else { format!("luck cannot be ruled out ({say}, Welch's t-test)") }))
        }
        _ => (None, Some("cannot say if it is luck: the runs of a side all gave the same value, so no test is possible".into())),
    }
}

/// Compare side A's runs with side B's runs, metric by metric.
pub fn compare_runs(a: &[RunMetrics], b: &[RunMetrics], opts: RunsOptions) -> RunsReport {
    let mut names: Vec<&String> = a.iter().chain(b).flat_map(|r| r.metrics.keys()).collect();
    names.sort();
    names.dedup();
    let mut metrics = Vec::new();
    for name in names {
        let sa = side(a, name);
        let sb = side(b, name);
        let mut d = MetricDelta {
            name: name.clone(),
            status: MetricStatus::Same,
            a: None,
            b: None,
            unit: None,
            delta: None,
            delta_pct: None,
            within_spread: false,
            out_of_limits: false,
            note: None,
            luck: None,
            luck_words: None,
        };
        let mut limits = (None, None);
        match (sa, sb) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => {
                d.status = MetricStatus::NotChecked;
                d.note = Some(e);
            }
            (None, None) => continue,
            (Some(Ok((x, ..))), None) => {
                d.unit = x.unit.clone();
                d.a = Some(x);
                d.status = MetricStatus::Removed;
            }
            (None, Some(Ok((y, lo, hi)))) => {
                d.unit = y.unit.clone();
                d.b = Some(y);
                d.status = MetricStatus::Added;
                limits = (lo, hi);
            }
            (Some(Ok((x, alo, ahi))), Some(Ok((y, lo, hi)))) => {
                // B's own limits, and where B gives none, A's.
                limits = (lo.or(alo), hi.or(ahi));
                let units = match (&x.unit, &y.unit) {
                    (Some(ua), Some(ub)) if ua != ub => Some(format!("unit changed from {ua} to {ub}")),
                    // 40 ms and a bare 40 may be 40 ms and 40 s.
                    (Some(u), None) => Some(format!("side A gives the unit {u}, and side B gives none")),
                    (None, Some(u)) => Some(format!("side B gives the unit {u}, and side A gives none")),
                    _ => None,
                };
                if units.is_some() {
                    // The limits of A are in the unit of A.
                    limits = (lo, hi);
                    d.status = MetricStatus::NotChecked;
                    d.note = units;
                }
                if d.status != MetricStatus::NotChecked {
                    let delta = y.mean - x.mean;
                    // --abs-tol is in the units the values are written in: 5 for values written as % is 5 points, which are
                    // 0.05 of the fractions that are kept inside; for values written as fractions it is 5 of them.
                    let written_pct = a.iter().chain(b).any(|r| r.metrics.get(name).is_some_and(|m| m.pct));
                    let abs = if written_pct { opts.abs_tol / 100. } else { opts.abs_tol };
                    // A mean of the same values in another order differs in its last digit, and that is no move. A side of one
                    // run has no mean that was worked out, so there every digit counts.
                    let runs = x.n.max(y.n);
                    let largest = [x.min, x.max, y.min, y.max].iter().fold(0f64, |a, v| a.max(v.abs()));
                    let rounding = if runs > 1 { 2. * f64::EPSILON * runs as f64 * largest } else { 0. };
                    let tol = abs.max(opts.rel_tol * x.mean.abs()).max(rounding);
                    d.status = if delta.abs() <= tol { MetricStatus::Same } else { MetricStatus::Moved };
                    d.delta = Some(delta);
                    d.delta_pct = (x.mean != 0.0).then(|| delta / x.mean.abs() * 100.0);
                    d.within_spread = d.status == MetricStatus::Moved
                        && x.n >= 2
                        && y.n >= 2
                        && delta.abs() <= x.spread().max(y.spread());
                    if d.status == MetricStatus::Moved {
                        (d.luck, d.luck_words) = luck_of(&x, &y);
                    }
                }
                d.unit = y.unit.clone().or_else(|| x.unit.clone());
                d.a = Some(x);
                d.b = Some(y);
            }
        }
        if let Some(y) = &d.b {
            let (lo, hi) = limits;
            // Every run of B is held against the limits, not only their mean: 44 and 55 against a high of 50 is out.
            d.out_of_limits = lo.is_some_and(|l| y.min < l) || hi.is_some_and(|h| y.max > h);
            if let Some(why) = scales_differ(a, b, name) {
                (d.status, d.out_of_limits, d.note) = (MetricStatus::NotChecked, false, Some(why));
            }
        }
        // A metric that one run of a side lost is not compared: the runs that have it do not speak for that one.
        let lost: Vec<&str> = [(a, d.a.is_some()), (b, d.b.is_some())].iter().filter(|x| x.1).flat_map(|x| x.0.iter().filter(|r| !r.metrics.contains_key(name)).map(|r| r.source.as_str())).collect();
        if !lost.is_empty() && d.status != MetricStatus::NotChecked {
            (d.status, d.luck, d.luck_words) = (MetricStatus::NotChecked, None, None);
            d.note = Some(format!("missing in {}", lost.join(", ")));
        }
        metrics.push(d);
    }

    let mut notes: Vec<String> = a.iter().chain(b).flat_map(|r| r.notes.iter().cloned()).collect();
    if a.is_empty() || b.is_empty() {
        notes.push("a side has no runs".into());
    }
    if metrics.iter().any(|m| m.luck.is_some()) {
        notes.push(format!("Luck is asked with Welch's t-test on the values of the runs of each side: a gap with p under {LUCK_BELOW} is called unlikely to be luck. Passing it does not prove the change is real, and failing it does not prove it is luck."));
    }
    let mut report = RunsReport {
        runs_a: a.iter().map(|r| r.source.clone()).collect(),
        runs_b: b.iter().map(|r| r.source.clone()).collect(),
        metrics,
        noise_note: noise_note(a.len(), b.len()),
        notes,
        exit: 0,
        verdict: String::new(),
    };
    let moved = report.count(MetricStatus::Moved);
    let added = report.count(MetricStatus::Added);
    let removed = report.count(MetricStatus::Removed);
    let unchecked = report.count(MetricStatus::NotChecked);
    let out = report.metrics.iter().filter(|m| m.out_of_limits).count();
    let mut codes = Vec::new();
    if a.is_empty() || b.is_empty() {
        codes.push(ExitCode::Error);
    }
    if out > 0 {
        codes.push(ExitCode::Condition);
    }
    if moved + added + removed > 0 {
        codes.push(ExitCode::Different);
    }
    if unchecked > 0 {
        codes.push(ExitCode::Unchecked);
    }
    let exit = ExitCode::combine(&codes);
    report.exit = exit.code();
    report.verdict = match exit {
        ExitCode::Error => "refused: each side needs at least one run".into(),
        ExitCode::Fine => format!("same: {} metrics", report.metrics.len()),
        _ => {
            let mut parts = vec![format!("{moved} moved"), format!("{added} added"), format!("{removed} removed")];
            if unchecked > 0 {
                parts.push(format!("{unchecked} not checked"));
            }
            if out > 0 {
                parts.push(format!("{out} out of limits"));
            }
            let head = if moved + added + removed > 0 { "differs" } else if out > 0 { "limits crossed" } else { "same where checked" };
            format!("{head}: {}", parts.join(", "))
        }
    };
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(src: &str, body: &str) -> RunMetrics {
        RunMetrics::from_csv(src, body).unwrap()
    }

    fn json(src: &str, body: &str) -> RunMetrics {
        RunMetrics::from_json(src, body).unwrap()
    }

    #[test]
    fn csv_with_units_limits_and_quotes() {
        let r = csv(
            "run12.csv",
            "name,value,unit,low,high\naccuracy,0.912,,0.9,\n\"val loss, smoothed\",0.31,,,\nlatency_p95,41.5,ms,,50\n",
        );
        assert_eq!(r.metrics.len(), 3);
        assert_eq!(r.metrics["latency_p95"].unit.as_deref(), Some("ms"));
        assert_eq!(r.metrics["latency_p95"].high, Some(50.0));
        assert_eq!(r.metrics["accuracy"].low, Some(0.9));
        assert!(r.metrics.contains_key("val loss, smoothed"));
    }

    /// Test plan R2 and R4: a limit of nan, and a quote that is never closed, are refused and not read as something.
    #[test]
    fn a_nan_limit_and_an_open_quote_are_refused() {
        let e = RunMetrics::from_csv("b.csv", "name,value,high\nlat,99,nan\n").unwrap_err();
        assert!(e.to_string().contains("limit \"nan\" is not a number"), "{e}");
        let e = RunMetrics::from_csv("b.csv", "name,value\n\"acc,0.9\nloss,0.3\n").unwrap_err();
        assert!(e.to_string().contains("a quote is not closed"), "{e}");
    }

    #[test]
    fn csv_needs_name_and_value() {
        let e = RunMetrics::from_csv("x.csv", "accuracy,loss\n0.9,0.3\n").unwrap_err();
        assert!(e.to_string().contains("name and a value"), "{e}");
    }

    #[test]
    fn csv_bad_number_is_refused() {
        let e = RunMetrics::from_csv("x.csv", "name,value\nacc,high\n").unwrap_err();
        assert!(e.to_string().contains("not a number"), "{e}");
    }

    #[test]
    fn json_flat_nested_and_records() {
        let r = json("m.json", r#"{"loss": 0.21, "eval": {"acc": 0.88, "f1": 0.8}, "model": "resnet", "epochs": 10}"#);
        let names: Vec<_> = r.metrics.keys().cloned().collect();
        assert_eq!(names, ["epochs", "eval.acc", "eval.f1", "loss"]);
        let r = json("m.json", r#"{"metrics":[{"name":"rmse","value":3.2,"unit":"degC","high":4}]}"#);
        assert_eq!(r.metrics["rmse"].high, Some(4.0));
        let r = json("m.json", r#"[{"name":"auc","value":0.93}]"#);
        assert_eq!(r.metrics["auc"].value, 0.93);
        let r = json("m.json", r#"{"throughput": {"value": 1200, "unit": "rows/s"}}"#);
        assert_eq!(r.metrics["throughput"].unit.as_deref(), Some("rows/s"));
    }

    #[test]
    fn json_nan_gets_a_hint() {
        let e = RunMetrics::from_json("m.json", r#"{"loss": NaN}"#).unwrap_err();
        assert!(e.to_string().contains("NaN and Infinity are not JSON"), "{e}");
    }

    #[test]
    fn repeated_names_need_timestamps() {
        let e = RunMetrics::from_csv("x.csv", "name,value\nloss,0.5\nloss,0.4\n").unwrap_err();
        assert!(matches!(e, MetricsError::Duplicate { .. }));
        let r = csv(
            "x.csv",
            "name,value,timestamp\nloss,0.5,2026-12-13T10:00:00Z\nloss,0.3,2026-12-13T10:05:00Z\nloss,0.4,2026-12-13T10:02:00Z\n",
        );
        assert_eq!(r.metrics["loss"].value, 0.3);
        assert!(r.notes[0].contains("logged 3 times"), "{:?}", r.notes);
        // Steps as numbers: 10.2 is later than 9.5, though "1" sorts before "9" as text.
        let r = csv("x.csv", "name,value,timestamp\nloss,0.5,9.5\nloss,0.3,10.2\n");
        assert_eq!(r.metrics["loss"].value, 0.3);
    }

    #[test]
    fn one_run_each_side_moves_with_the_noise_note() {
        let a = csv("run12.csv", "name,value,unit\naccuracy,0.900,\nloss,0.30,\nlatency,40,ms\nold_metric,1,\n");
        let b = csv("run14.csv", "name,value,unit\naccuracy,0.918,\nloss,0.30,\nlatency,38,ms\nnew_metric,2,\n");
        let r = compare_runs(&[a], &[b], RunsOptions::default());
        assert_eq!(r.noise_note.as_deref(), Some("one run each side: may be noise"));
        assert_eq!(r.exit_code(), ExitCode::Different);
        assert_eq!(r.verdict, "differs: 2 moved, 1 added, 1 removed");
        let acc = r.get("accuracy").unwrap();
        assert_eq!(acc.status, MetricStatus::Moved);
        assert!((acc.delta.unwrap() - 0.018).abs() < 1e-12);
        assert!((acc.delta_pct.unwrap() - 2.0).abs() < 1e-9);
        assert!(!acc.within_spread);
        assert_eq!(r.get("loss").unwrap().status, MetricStatus::Same);
        assert_eq!(r.get("latency").unwrap().unit.as_deref(), Some("ms"));
        assert_eq!(r.get("old_metric").unwrap().status, MetricStatus::Removed);
        assert_eq!(r.get("new_metric").unwrap().status, MetricStatus::Added);
        let t = r.render_text();
        assert!(t.contains("note: one run each side: may be noise"), "{t}");
        assert!(t.contains("moved    accuracy: 0.9 -> 0.918, +0.018 (+2.00%)"), "{t}");
        assert!(t.contains("moved    latency: 40 -> 38 ms, -2 (-5.00%)"), "{t}");
    }

    #[test]
    fn identical_runs_are_fine() {
        let a = json("a.json", r#"{"acc": 0.9, "loss": 0.2}"#);
        let r = compare_runs(&[a.clone()], &[a], RunsOptions::default());
        assert_eq!(r.exit_code(), ExitCode::Fine);
        assert_eq!(r.verdict, "same: 2 metrics");
    }

    #[test]
    fn several_runs_a_side_use_means_and_spread() {
        let seeds_a = [0.90, 0.92, 0.91].map(|v| json("a.json", &format!(r#"{{"acc": {v}, "loss": 0.5}}"#)));
        let seeds_b = [0.915, 0.925, 0.905].map(|v| json("b.json", &format!(r#"{{"acc": {v}, "loss": 0.3}}"#)));
        let r = compare_runs(&seeds_a, &seeds_b, RunsOptions::default());
        assert_eq!(r.noise_note, None);
        let acc = r.get("acc").unwrap();
        assert_eq!(acc.status, MetricStatus::Moved);
        assert_eq!(acc.a.as_ref().unwrap().n, 3);
        assert!(acc.within_spread, "a 0.005 move inside a 0.02 spread");
        let loss = r.get("loss").unwrap();
        assert!(!loss.within_spread, "0.5 to 0.3 with no spread is a real move");
        assert!(r.render_text().contains("within run-to-run spread"));
    }

    #[test]
    fn tolerance_makes_tiny_moves_the_same() {
        let a = json("a.json", r#"{"acc": 0.9000001}"#);
        let b = json("b.json", r#"{"acc": 0.9000002}"#);
        let r = compare_runs(&[a], &[b], RunsOptions { abs_tol: 1e-6, rel_tol: 0.0 });
        assert_eq!(r.exit_code(), ExitCode::Fine);
    }

    #[test]
    fn a_limit_crossed_is_exit_3() {
        let a = csv("a.csv", "name,value,unit,low,high\nlatency_p95,45,ms,,50\n");
        let b = csv("b.csv", "name,value,unit,low,high\nlatency_p95,55,ms,,50\n");
        let r = compare_runs(&[a], &[b], RunsOptions::default());
        assert_eq!(r.exit_code(), ExitCode::Condition);
        assert!(r.get("latency_p95").unwrap().out_of_limits);
        assert!(r.verdict.contains("1 out of limits"), "{}", r.verdict);
        assert!(r.render_text().contains("OUT OF LIMITS"));
    }

    /// Audit M17. B was judged by its mean, and A's limits were not used: 44 and 55 against a high of 50 passed.
    #[test]
    fn each_run_of_b_is_held_against_the_limits_of_a_or_b() {
        let a = || csv("a.csv", "name,value,unit,low,high\nlatency_p95,45,ms,,50\n");
        let b = |v: &str| csv("b.csv", &format!("name,value,unit\nlatency_p95,{v},ms\n"));
        let r = compare_runs(&[a()], &[b("44"), b("55")], RunsOptions::default());
        assert!(r.get("latency_p95").unwrap().out_of_limits, "55 is over A's high of 50, though the mean is 49.5");
        assert_ne!(r.exit_code(), ExitCode::Fine);
        let r = compare_runs(&[a()], &[b("44"), b("46")], RunsOptions::default());
        assert!(!r.get("latency_p95").unwrap().out_of_limits);
    }

    #[test]
    fn unit_change_and_nan_are_not_checked() {
        let a = csv("a.csv", "name,value,unit\nlatency,40,ms\nloss,0.3,\n");
        let b = csv("b.csv", "name,value,unit\nlatency,0.04,s\nloss,nan,\n");
        let r = compare_runs(&[a], &[b], RunsOptions::default());
        assert_eq!(r.exit_code(), ExitCode::Unchecked);
        assert_eq!(r.get("latency").unwrap().note.as_deref(), Some("unit changed from ms to s"));
        assert_eq!(r.get("loss").unwrap().status, MetricStatus::NotChecked);
        assert_eq!(r.verdict, "same where checked: 0 moved, 0 added, 0 removed, 2 not checked");
    }

    #[test]
    fn an_empty_side_is_refused() {
        let a = json("a.json", r#"{"acc": 0.9}"#);
        let r = compare_runs(&[a], &[], RunsOptions::default());
        assert_eq!(r.exit_code(), ExitCode::Error);
    }

    #[test]
    fn read_picks_the_reader_by_extension() {
        let dir = std::env::temp_dir().join(format!("entropy-runs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let j = dir.join("metrics.json");
        let c = dir.join("metrics.csv");
        std::fs::write(&j, r#"{"acc": 0.9}"#).unwrap();
        std::fs::write(&c, "name,value\nacc,0.91\n").unwrap();
        let r = compare_runs(&[RunMetrics::read(&j).unwrap()], &[RunMetrics::read(&c).unwrap()], RunsOptions::default());
        assert_eq!(r.get("acc").unwrap().status, MetricStatus::Moved);
        assert!(matches!(RunMetrics::read(&dir.join("missing.json")), Err(MetricsError::Read(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn report_serializes_for_agents() {
        let a = json("a.json", r#"{"acc": 0.9}"#);
        let b = json("b.json", r#"{"acc": 0.95}"#);
        let v = serde_json::to_value(compare_runs(&[a], &[b], RunsOptions::default())).unwrap();
        assert_eq!(v["exit"], 1);
        assert_eq!(v["metrics"][0]["status"], "moved");
        assert_eq!(v["noise_note"], "one run each side: may be noise");
    }

    /// (0.1 + 0.2 + 0.3) / 3 and (0.3 + 0.2 + 0.1) / 3 differ by 6e-17 in a computer, and it said "moved by +0". A real move of a
    /// millionth is still one, and so is one between two single runs.
    #[test]
    fn the_same_values_in_another_order_have_not_moved() {
        let side = |v: &[&str]| -> Vec<RunMetrics> { v.iter().enumerate().map(|(i, x)| RunMetrics::from_csv(&format!("{i}.csv"), &format!("name,value\nloss,{x}\n")).unwrap()).collect() };
        let status = |a: &[&str], b: &[&str]| compare_runs(&side(a), &side(b), RunsOptions::default()).get("loss").unwrap().status.clone();
        assert_eq!(status(&["0.1", "0.2", "0.3"], &["0.3", "0.2", "0.1"]), MetricStatus::Same);
        assert_eq!(status(&["0.1", "0.2", "0.3"], &["0.3", "0.2", "0.100001"]), MetricStatus::Moved);
        assert_eq!(status(&["0.1"], &["0.10000000000000002"]), MetricStatus::Moved);
    }
}
