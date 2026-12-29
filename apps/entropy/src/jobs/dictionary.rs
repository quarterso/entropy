//! A data dictionary (job 143): for each column its name, unit, kind, gaps, range and examples, and a description that a person
//! writes. Descriptions of an earlier dictionary are carried over by column name.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::cli::{fail, flags};
use crate::quality_cli::open_as;
use crate::sheet::{Cells, Column, Sheet, nothing, short};
use crate::tidy::Raw;

const HEADS: [&str; 10] = ["column", "unit", "kind", "rows", "blank", "distinct", "min", "max", "examples", "description"];

/// One row of the dictionary, without the description.
fn entry(s: &Sheet, c: &Column) -> Vec<String> {
    let (mut blank, mut seen, mut examples) = (0usize, HashSet::<String>::new(), Vec::<String>::new());
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let kept = s.kept.get(&c.name);
    for row in 0..s.rows {
        // What the file has, where that says more than the number (00123, <0.5, and 1.10 among versions).
        let written = kept.and_then(|k| k.get(&row)).cloned();
        let value = match &c.cells {
            Cells::Numbers(v) => match v.get(row) {
                Some(x) if x.is_finite() => {
                    low = low.min(*x);
                    high = high.max(*x);
                    Some(written.or_else(|| s.version(c, row)).unwrap_or_else(|| c.text(row)))
                }
                // Something that is no number is not blank.
                _ => written.filter(|w| !nothing(w.trim())),
            },
            Cells::Words { .. } => Some(c.text(row)).filter(|w| !nothing(w.trim())),
        };
        match value {
            None => blank += 1,
            Some(v) => {
                if seen.insert(v.clone()) && examples.len() < 3 {
                    examples.push(v);
                }
            }
        }
    }
    let numbers = matches!(c.cells, Cells::Numbers(_));
    let kind = if c.dates {
        "date or time".to_string()
    } else if numbers && c.odd > 0 {
        format!("number ({} cells are no number)", c.odd)
    } else if numbers {
        "number".to_string()
    } else {
        "text".to_string()
    };
    let range = |v: f64| if numbers && !c.dates && v.is_finite() { short(v) } else { String::new() };
    let examples = if c.dates { String::new() } else { examples.join(" | ") };
    vec![c.name.clone(), c.unit.clone(), kind, s.rows.to_string(), blank.to_string(), seen.len().to_string(), range(low), range(high), examples]
}

/// The descriptions of an earlier dictionary, by column name, in the order of its rows.
fn earlier(file: &str) -> Option<Vec<(String, String)>> {
    let bytes = quarter_report::read_file(file, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let old = Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if let Some(t) = old.torn() {
        println!("Not checked: {file}: {t}.");
        return None;
    }
    let name = old.col("column").unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let text = old.col("description").unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let mut out: Vec<(String, String)> = vec![];
    for r in &old.rows {
        if out.iter().any(|o| o.0 == r[name].trim()) {
            fail(&format!("{file}: {} is described twice", r[name].trim()));
        }
        out.push((r[name].trim().to_string(), r[text].clone()));
    }
    Some(out)
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy dictionary FILE [--keep OLD.csv] [--to NEW.csv]";
    let (set, plain) = flags(args, &["--keep", "--to"]);
    let [file] = plain.as_slice() else { fail(U) };
    let old = match set.get("--keep") {
        Some(f) => {
            let Some(o) = earlier(f) else { return 5 };
            o
        }
        None => vec![],
    };
    let Some((s, _)) = open_as(file, &[], false) else { return 5 };
    let described: HashMap<&str, &str> = old.iter().filter(|o| !o.1.trim().is_empty()).map(|o| (o.0.as_str(), o.1.as_str())).collect();
    let rows: Vec<Vec<String>> = s
        .columns
        .iter()
        .map(|c| {
            let mut r = entry(&s, c);
            r.push(described.get(c.name.as_str()).map_or_else(String::new, |d| d.to_string()));
            r
        })
        .collect();
    for r in &rows {
        let unit = if r[1].is_empty() { String::new() } else { format!(" ({})", r[1]) };
        let range = if r[6].is_empty() { String::new() } else { format!(", {} to {}", r[6], r[7]) };
        println!("{}{unit}: {}, {} rows, {} blank, {} distinct{range}. {}", r[0], r[2], r[3], r[4], r[5], r[9]);
    }
    for (first, later) in &s.renamed {
        println!("note: two columns are called {first}. The later one is listed as {later}.");
    }
    if set.contains_key("--keep") {
        let gone: Vec<&str> = old.iter().filter(|o| described.contains_key(o.0.as_str()) && !s.columns.iter().any(|c| c.name == o.0)).map(|o| o.0.as_str()).collect();
        let bare: Vec<&str> = s.columns.iter().map(|c| c.name.as_str()).filter(|n| !described.contains_key(n)).collect();
        if !gone.is_empty() {
            println!("Not carried over, since the table has no such column: {}.", gone.join(", "));
        }
        if !bare.is_empty() {
            println!("Without a description: {}.", bare.join(", "));
        }
    }
    if let Some(to) = set.get("--to") {
        let table = Raw { names: HEADS.iter().map(|h| h.to_string()).collect(), rows, delim: ',', history: vec![], unended: false };
        crate::lists_out::write_new(Path::new(to), table.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Saved {to}. Write the descriptions in its last column; --keep {to} carries them into the next one.");
    }
    0
}
