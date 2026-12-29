//! What changed between two versions of a file of Entropy's: what Kernel and Hub show, asked through `--explain`.
#![allow(unused_imports)]

use std::path::Path;

use quarter_explain::{Line, Parts, Sort, count, headline, line, num, plain, with_unit};
use quarter_link::Kind;

/// A file's text, without the mark at its start. A file that is no UTF-8 is not compared.
fn text(b: &[u8]) -> Result<String, Parts> {
    String::from_utf8(b.to_vec()).map(|s| s.trim_start_matches('\u{feff}').to_string()).map_err(|_| Parts::no("it is not plain UTF-8 text"))
}

macro_rules! both {
    ($a:expr, $b:expr) => {
        match (text($a), text($b)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(p), _) | (_, Err(p)) => return Some(p),
        }
    };
}

/// Entropy's engine for [`quarter_explain::serve`].
pub fn parts(kind: Kind, path: &Path, before: &[u8], after: &[u8]) -> Option<Parts> {
    Some(match kind {
        Kind::Metrics => { let (a, b) = both!(before, after); metrics(path, &a, &b) }
        _ => return None,
    })
}

// ---------- Entropy

fn metrics(path: &Path, a: &str, b: &str) -> Parts {
    use crate::runs::{MetricStatus, RunMetrics, RunsOptions, compare_runs};
    let json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let read = |side: &str, t: &str| if json { RunMetrics::from_json(side, t) } else { RunMetrics::from_csv(side, t) };
    let (a, b) = match (read("before", a), read("after", b)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Parts::no(e.to_string()),
    };
    let r = compare_runs(&[a], &[b], RunsOptions::default());
    let mean = |s: &Option<crate::runs::SideStats>| s.as_ref().map(|s| with_unit(s.mean, s.unit.as_ref())).unwrap_or_default();
    let mut lines = vec![];
    for m in &r.metrics {
        match m.status {
            MetricStatus::Moved => {
                let by = m.delta_pct.map(|p| format!(" ({}{:.1}%)", if p > 0. { "+" } else { "" }, p)).unwrap_or_default();
                lines.push(line(Sort::Changed, &m.name, "", mean(&m.a), format!("{}{by}", mean(&m.b))));
            }
            MetricStatus::Added => lines.push(line(Sort::Added, &m.name, "", "", mean(&m.b))),
            MetricStatus::Removed => lines.push(line(Sort::Removed, &m.name, "", mean(&m.a), "")),
            MetricStatus::Same | MetricStatus::NotChecked => {}
        }
        if m.out_of_limits {
            lines.push(line(Sort::Look, &m.name, "is outside its limits now", "", mean(&m.b)));
        }
    }
    let not: Vec<String> = r.metrics.iter().filter(|m| m.status == MetricStatus::NotChecked).map(|m| format!("{}: {}", m.name, m.note.clone().unwrap_or_else(|| "no number to compare".into()))).collect();
    Parts {
        headline: headline(&[(r.count(MetricStatus::Moved), "number moved", "numbers moved"), (r.count(MetricStatus::Added), "number added", "numbers added"), (r.count(MetricStatus::Removed), "number removed", "numbers removed")], "The same numbers"),
        lines,
        not_checked: not.into_iter().chain(r.noise_note).chain(r.notes).collect(),
        refused: None,
    }
}
