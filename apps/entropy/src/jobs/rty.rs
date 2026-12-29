//! Rolled throughput yield (job 121): the first pass yield of each step, multiplied together.

use std::collections::{HashMap, HashSet};

use crate::cli::{fail, flags};
use crate::sheet::short;
use crate::tidy::{CHANGED, Raw};

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy rty FILE --step COLUMN --serial COLUMN --result COLUMN";
    let (set, plain) = flags(args, &["--step", "--serial", "--result"]);
    let ([file], Some(step), Some(serial), Some(result)) = (plain.as_slice(), set.get("--step"), set.get("--serial"), set.get("--result")) else { fail(U) };
    // Read as text: a serial is a name, and 007 is not 7 nor are two long numbers one.
    let bytes = quarter_report::read_file(file.as_str(), crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let raw = Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}. rty reads CSV or TSV text")));
    if let Some(t) = raw.torn() {
        println!("Not checked: {t}.");
        return 5;
    }
    if raw.history.iter().any(|l| l.starts_with(CHANGED)) {
        println!("Not checked: Entropy changed this table (rows left out or filled in). Use the original file.");
        return 5;
    }
    let col = |name: &str| raw.col(name).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let (a, b, c) = (col(step), col(serial), col(result));
    let mut steps: Vec<(String, usize, usize)> = vec![];
    let mut place: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<(usize, String)> = HashSet::new();
    for (r, row) in raw.rows.iter().enumerate() {
        let name = row[a].trim().to_string();
        let unit = row[b].trim().to_string();
        let passed = crate::yields::verdict(&row[c]);
        let Some(passed) = passed.filter(|_| !crate::sheet::nothing(&name) && !crate::sheet::nothing(&unit)) else {
            println!("Not checked: row {} has no step, no serial, or a result that is neither a pass nor a fail.", r + 1);
            return 5;
        };
        let k = *place.entry(name.to_lowercase()).or_insert_with(|| {
            steps.push((name.clone(), 0, 0));
            steps.len() - 1
        });
        if steps[k].0 != name {
            println!("Not checked: the step is spelled both \"{}\" and \"{name}\". Write it one way.", steps[k].0);
            return 5;
        }
        // Only the first test of a unit at a step counts: a retest is rework.
        if seen.insert((k, unit)) {
            steps[k].1 += 1;
            steps[k].2 += usize::from(passed);
        }
    }
    if steps.is_empty() {
        println!("Not checked: no rows.");
        return 5;
    }
    let mut rty = 1.;
    for (name, units, first) in &steps {
        let y = *first as f64 / *units as f64;
        rty *= y;
        println!("  {name:<16} first pass {} % ({first} of {units})", short((y * 10000.).round() / 100.));
    }
    println!("Rolled throughput yield {} % over {} steps.", short((rty * 10000.).round() / 100.), steps.len());
    println!("how: the rows are taken as tests in the order they happened, so the first row of a unit at a step is its first test. The order is not checked and no time column is read: sort by time first. The yields of the steps are multiplied.");
    0
}
