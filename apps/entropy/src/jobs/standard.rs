//! The record of a check standard and its chart (job 116): one thing that does not change is measured again and again, and the
//! readings after a baseline are held against it. A jump shows on three standard deviations, a slow drift on the EWMA.

use super::Panel;
use crate::cli::{fail, flags};
use crate::quality::mean_sd;
use crate::quality_cli::num;
use crate::sheet::{short, year_first};
use crate::tidy::{CHANGED, Raw};

/// A table of text, whole. None: said why not.
pub(super) fn table(file: &str) -> Option<Raw> {
    let bytes = quarter_report::read_file(std::path::Path::new(file), crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let raw = Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}. This command reads CSV or TSV text")));
    if let Some(why) = raw.torn() {
        println!("Not checked: {why}.");
        return None;
    }
    if raw.history.iter().any(|h| h.starts_with(CHANGED)) {
        println!("Not checked: Entropy left rows out of this table or filled values in. Take the original file.");
        return None;
    }
    Some(raw)
}

pub(super) fn column(raw: &Raw, file: &str, name: &str) -> usize {
    raw.col(name).unwrap_or_else(|e| fail(&format!("{file}: {e}")))
}

/// The numbers of a column, NaN for what is none. In a file with commas between the cells a point is the decimal sign, so 10.125
/// is read as it stands; in any other file it may group thousands, and the cells of the file have to settle it.
pub(super) fn numbers(raw: &Raw, c: usize) -> Vec<f64> {
    if raw.delim == ',' {
        raw.rows.iter().map(|r| r[c].trim().parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or(f64::NAN)).collect()
    } else {
        crate::tidy::numbers(raw, c).v
    }
}

/// Seconds since 1970 of a date in a cell, the year first. A 03/04/2026 can be two days and is no date here.
pub(super) fn date(raw: &Raw, row: usize, c: usize) -> Option<f64> {
    let t = year_first(&raw.rows[row][c]);
    if t.is_none() {
        println!("Not checked: row {} has \"{}\" in {}, which is no date with the year first (2026-12-24).", row + 1, raw.rows[row][c].trim(), raw.names[c]);
    }
    t
}

const NAMES: [&str; 4] = ["at", "standard", "value", "by"];

/// Puts one reading at the end of the record, or begins the record.
fn add(file: &str, value: &str, set: &std::collections::HashMap<&str, &str>) -> i32 {
    let need = |k: &str| set.get(k).map(|v| v.trim()).filter(|v| !v.is_empty()).unwrap_or_else(|| fail(&format!("{k} is needed with --add: a record says which standard, when and by whom")));
    let (standard, at, by) = (need("--standard"), need("--at"), need("--by"));
    if num(set, "--add").is_none() {
        fail("--add needs a number");
    }
    let Some(when) = year_first(at) else { fail("--at needs a date with the year first, such as 2026-12-24 or \"2026-12-24 08:30\"") };
    let to = std::path::Path::new(file);
    let row = Raw { names: NAMES.map(String::from).to_vec(), rows: vec![vec![at.into(), standard.into(), value.trim().into(), by.into()]], delim: ',', history: vec![], unended: false };
    if row.rows[0].iter().any(|c| c.contains(['\n', '\r'])) {
        fail("a cell of the record stands on one line");
    }
    if to.symlink_metadata().is_err() {
        crate::lists_out::write_new(to, row.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        println!("Began {file} with {value} for {standard}.");
        return 0;
    }
    let Some(old) = table(file) else { return 5 };
    if old.names != row.names || old.delim != ',' {
        fail(&format!("{file} is no record of this command: its columns are {}, and they must be {}", old.names.join(", "), NAMES.join(",")));
    }
    for r in (0..old.rows.len()).filter(|r| old.rows[*r][1].trim() == standard) {
        let Some(t) = date(&old, r, 0) else { return 5 };
        if t > when {
            fail(&format!("row {} of {file} has a later reading of {standard} ({}). The record is kept in the order of time", r + 1, old.rows[r][0]));
        }
    }
    let text = row.write(None);
    let line = text.split_once('\n').map_or("", |t| t.1);
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(to).and_then(|mut f| f.write_all(line.as_bytes()).and_then(|()| f.sync_all())).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    println!("Added {value} for {standard} to {file}, reading {}.", old.rows.iter().filter(|r| r[1].trim() == standard).count() + 1);
    0
}

/// The name of a standard without what people write in more than one way: spaces, signs and capitals. "1.0 g" and "10 g", "-5 V" and "5 V", or
/// "1 mOhm" and "1 MOhm" are names that say a value, and each of them is a standard of its own, so there only the spaces go.
fn bare(name: &str) -> String {
    if name.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) {
        return name.chars().filter(|c| !c.is_whitespace()).collect();
    }
    name.chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | ',')).collect::<String>().to_lowercase()
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy checkstd RECORD.csv --add VALUE --standard NAME --at DATE --by WHO   or   entropy checkstd RECORD.csv --baseline N [--standard NAME] [--svg NEW.svg]";
    const LEAST: usize = 20;
    let (set, plain) = flags(args, &["--add", "--standard", "--at", "--by", "--baseline", "--svg"]);
    let [file] = plain.as_slice() else { fail(U) };
    if let Some(v) = set.get("--add") {
        if set.contains_key("--baseline") || set.contains_key("--svg") {
            fail(U);
        }
        return add(file, v, &set);
    }
    let Some(base) = super::whole(&set, "--baseline") else { fail(U) };
    if set.contains_key("--at") || set.contains_key("--by") {
        fail(U);
    }
    let base = usize::try_from(base).unwrap_or(usize::MAX);
    if base < LEAST {
        fail(&format!("--baseline needs {LEAST} readings or more (this program's own choice)"));
    }
    let Some(raw) = table(file) else { return 5 };
    let [at, which, value] = ["at", "standard", "value"].map(|n| column(&raw, file, n));
    let mut names: Vec<&str> = raw.rows.iter().map(|r| r[which].trim()).collect();
    names.sort_unstable();
    names.dedup();
    let standard = match set.get("--standard") {
        Some(s) => s.trim(),
        None if names.len() == 1 => names[0],
        None => fail(&format!("the record holds {} standards ({}). Name one with --standard", names.len(), names.join(", "))),
    };
    let rows: Vec<usize> = (0..raw.rows.len()).filter(|r| raw.rows[*r][which].trim() == standard).collect();
    if rows.is_empty() {
        fail(&format!("{file} has no standard {standard}"));
    }
    // "w100" beside "W100" may be the same standard, and a reading that is left out is not left out in silence.
    let mut open = 0;
    for (r, row) in raw.rows.iter().enumerate() {
        let name = row[which].trim();
        if crate::sheet::nothing(name) {
            println!("Not checked: row {} does not say which standard was measured.", r + 1);
            open += 1;
        } else if name != standard && !bare(standard).is_empty() && bare(name) == bare(standard) {
            println!("Not checked: row {} is a reading of {name}, which may be {standard} written another way.", r + 1);
            open += 1;
        }
    }
    let all = numbers(&raw, value);
    let (mut x, mut before) = (vec![], f64::NEG_INFINITY);
    for r in &rows {
        if !all[*r].is_finite() {
            println!("Not checked: row {} has \"{}\" as its value.", r + 1, raw.rows[*r][value].trim());
            return 5;
        }
        let Some(t) = date(&raw, *r, at) else { return 5 };
        if t < before {
            println!("Not checked: row {} is earlier than the reading of {standard} before it. The chart needs the order of time.", r + 1);
            return 5;
        }
        before = t;
        x.push(all[*r]);
    }
    if x.len() <= base {
        println!("Not checked: {standard} has {} readings, and none after a baseline of {base}.", x.len());
        return 5;
    }
    let (old, new) = x.split_at(base);
    let (mean, sd) = mean_sd(old);
    if crate::quality::no_spread(old, sd) {
        println!("Not checked: the readings of the baseline do not vary. Write more digits.");
        return 5;
    }
    let (low, high) = (mean - 3. * sd, mean + 3. * sd);
    let beyond = |v: f64| v < low || v > high;
    println!("Check standard {standard}: baseline of {base} readings, mean {}, standard deviation {}, limits {} to {}.", short(mean), short(sd), short(low), short(high));
    // A baseline that is itself not steady gives limits that mean nothing.
    let runs = crate::quality2::runs_about_median(old);
    let wrong = if let Some(i) = old.iter().position(|v| beyond(*v)) {
        Some(format!("reading {} of it is outside its own limits", i + 1))
    } else if let Some(i) = crate::quality2::ewma(old, mean, sd, 0.2, 3.).out.first() {
        Some(format!("its EWMA leaves the limits at reading {}", i + 1))
    } else {
        runs.p.filter(|p| *p < 0.01).map(|p| format!("its readings are not in a random order ({} runs about the median, {})", runs.runs, crate::groups::p_value(p)))
    };
    if let Some(why) = wrong {
        println!("Not checked: the baseline is not steady: {why}. Find the cause or take another baseline.");
        return 5;
    }
    // The EWMA of the new readings starts at the mean of the baseline.
    let e = crate::quality2::ewma(new, mean, sd, 0.2, 3.);
    if let Some(svg) = set.get("--svg") {
        let nth = |i: usize| (i + 1) as f64;
        let level = |y: f64| vec![(1., y), (nth(x.len() - 1), y)];
        let dots: Vec<(f64, f64)> = x.iter().enumerate().map(|(i, v)| (nth(i), *v)).collect();
        let smooth: Vec<(f64, f64)> = e.z.iter().enumerate().map(|(i, v)| (nth(base + i), *v)).collect();
        super::picture(svg, &[Panel { title: format!("Check standard {standard}: readings with their limits, and the EWMA after the baseline"), x: "reading".into(), y: "value".into(), dots, lines: vec![level(mean), level(low), level(high), smooth] }]);
    }
    let when = |i: usize| raw.rows[rows[base + i]][at].trim();
    let jumps: Vec<usize> = (0..new.len()).filter(|i| beyond(new[*i])).collect();
    for i in &jumps {
        println!("  outside: reading {} ({}), {}", base + i + 1, when(*i), short(new[*i]));
    }
    if let Some(i) = e.out.first() {
        println!("  drift: the EWMA (weight 0.2, 3 sigma) is outside from reading {} ({}), at {} with limits {} to {}", base + i + 1, when(*i), short(e.z[*i]), short(e.lcl[*i]), short(e.ucl[*i]));
    }
    if jumps.is_empty() && e.out.is_empty() && open > 0 {
        println!("Not checked: {} readings after the baseline are inside, and {open} rows that may belong to {standard} are not among them.", new.len());
        5
    } else if jumps.is_empty() && e.out.is_empty() {
        println!("In control: {} readings after the baseline, none outside and no drift.", new.len());
        println!("This says that the measurement has not changed. Whether it is right needs the certified value of the standard.");
        0
    } else {
        println!("Out of control: measure the standard again, and do not trust the readings since the last good one until the cause is found.");
        1
    }
}
