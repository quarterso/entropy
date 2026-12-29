//! Which parts of a lot are good and which are bad, by the column that names them (`part = "serial"` in checks.toml). The judge reads the
//! findings of [`crate::rules`] with all their rows, so a part is never good where the table is not. `parts.rs` is about the parts list
//! of a board, and not about this.
//!
//! A part is bad when a rule failed in one of its rows. It is not checked when something about it is open: a cell without a value under a
//! limit, fewer rows than the others have, a value of a `unique`, `rises` or `gap` column that a later row of another part does not agree
//! with, a limit in another unit than the column, or anything that speaks of the whole table, such as a cut file. Doubt never makes a part
//! good.
//!
//! A row without a serial may belong to any part: the part above it where the serials were merged cells, and otherwise nobody knows. So when
//! its reading is missing, went wrong or is past a limit, no part is good. A row with nothing in it is a gap between the parts and says
//! nothing. Only where other rows without a serial have readings, it may be a reading of the part above it that is missing. A row that
//! says n/a is no such gap: somebody wrote that there is no reading. Rows with nothing in them, and empty lines between rows, are named
//! by their numbers.

use std::collections::{HashMap, HashSet};

use quarter_report::{Cell, Part as Piece, Table as Printed};
use serde::Serialize;

use crate::rules::{self, Finding, Rule, Table};
use crate::sheet::{Cells, Column, Sheet, clean, no_value, nothing, short};
use crate::tidy::rows_full;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Good,
    Bad,
    NotChecked,
}

impl Answer {
    /// As every table of Quarter says it.
    pub fn word(self) -> &'static str {
        match self { Answer::Good => "PASS", Answer::Bad => "FAIL", Answer::NotChecked => "Not checked" }
    }
}

/// One characteristic of a part that broke a rule, in the row where it is farthest from it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Miss {
    pub column: String,
    pub unit: String,
    /// "length ≤ 50.1"
    pub rule: String,
    /// Counted from 0, as the rows of a finding.
    pub row: usize,
    /// As the file wrote it.
    pub value: String,
    /// None for a word, and where a comma or a point can be read in two ways.
    pub number: Option<f64>,
    /// None for a rule that is no lower or upper limit.
    pub limit: Option<f64>,
    /// The limit is the upper one.
    pub upper: bool,
    /// How far the value is past the limit.
    pub over: Option<f64>,
    /// The same as percent of the band between the lower and the upper limit. None without both.
    pub percent: Option<f64>,
}

impl Miss {
    /// "length 50.2 mm, upper limit 50.1, 0.1 past it, 50 % of the band"
    pub fn words(&self) -> String {
        let unit = if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) };
        let value = if self.value.is_empty() { "nothing" } else { self.value.as_str() };
        match (self.limit, self.over) {
            (Some(l), Some(o)) => format!("{} {value}{unit}, {} limit {}, {} past it{}", self.column, self.side(), short(l), short(o), self.percent.map_or(String::new(), |p| format!(", {} % of the band", percent(p)))),
            (Some(l), None) => format!("{} {value}{unit}, {} limit {}, past it whichever way the number is read", self.column, self.side(), short(l)),
            _ => format!("{} {value}{unit} does not meet \"{}\"", self.column, self.rule),
        }
    }

    fn side(&self) -> &'static str {
        if self.upper { "upper" } else { "lower" }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    /// The serial as the file wrote it: 00123 and 123 are two parts.
    pub part: String,
    pub result: Answer,
    /// How many rows of the table are about it.
    pub rows: usize,
    /// The row to look at: that of the worst miss, or the first that is open, or the first of the part.
    pub row: usize,
    /// The worst first.
    pub misses: Vec<Miss>,
    /// What is open about this part alone, the first five reasons.
    pub why: Vec<String>,
    /// How many more reasons there are.
    pub why_more: usize,
}

impl Part {
    /// Adds a reason why it is not checked. A part with a million blank cells keeps a few of them, and the number of the others.
    fn open(&mut self, why: String) {
        if self.why.len() < WHY { self.why.push(why) } else { self.why_more += 1 }
    }

    /// The reasons in one line.
    fn reasons(&self) -> String {
        format!("{}{}", self.why.join("; "), if self.why_more > 0 { format!("; and {} more", self.why_more) } else { String::new() })
    }
}

/// The parts of a table: first the bad ones, the worst first, then those that are not checked, then the good ones.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Parts {
    pub column: String,
    /// Why there is no list, such as a column that is missing.
    pub no_list: Option<String>,
    pub list: Vec<Part>,
    /// What is open about the whole table. With one of these no part is good.
    pub for_every_part: Vec<String>,
    /// Rows without a serial, counted from 0. They are no part.
    pub rows_without_part: Vec<usize>,
    /// Rows such as Average or LSL under the parts, with what they say in place of a serial. They are no part.
    pub rows_of_results: Vec<(usize, String)>,
    /// Those of `rows_without_part` that have no reading in them. One may be missing there, so a person has to see which they are.
    pub empty_rows: Vec<usize>,
    /// Lines with nothing in them that the reader took for no rows, see [`Sheet::empty_lines`].
    pub empty_lines: Vec<usize>,
    /// A check of the table failed.
    pub table_fails: bool,
    /// Those of `rows_of_results` that do not meet a rule. No part is bad for them, so the first line says it.
    pub results_fail: Vec<(usize, String)>,
    pub learned: bool,
    /// A person chose the column in the window. The checks do not name it.
    #[serde(skip)]
    pub own: bool,
}

/// The words under a table that name a number worked out from it, or a limit, and no part. Letters and digits alone are compared.
const RESULTS: [&str; 52] = [
    "average", "avg", "mean", "median", "mode", "min", "minimum", "max", "maximum", "range", "sum", "total", "totals", "grandtotal", "count", "std", "stdev", "stddev", "stdevp", "stdevs", "standarddeviation", "sd",
    "sigma", "variance", "var", "cp", "cpk", "pp", "ppk", "lsl", "usl", "lcl", "ucl", "lowerlimit", "upperlimit", "lowerspeclimit", "upperspeclimit", "lowerspec", "upperspec", "limit", "limits", "nominal", "target",
    "tolerance", "tol", "spec", "specification", "unit", "units", "xbar", "yield", "passrate",
];

pub(crate) fn result_row(name: &str) -> bool {
    let k: String = name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    RESULTS.contains(&k.as_str())
}

/// The digits that the subtraction of two readings leaves behind are none of the reading: 10.03 - 10.02 is 0.01.
fn tidy(v: f64) -> f64 {
    format!("{v:.9e}").parse().unwrap_or(v)
}

fn percent(p: f64) -> String {
    if p >= 10. { short((p * 10.).round() / 10.) } else if p >= 0.01 { short((p * 1000.).round() / 1000.) } else { short(p) }
}

/// Why a cell was held against no limit, and whether it is only blank. None when it was.
fn open_cell(s: &Sheet, c: &Column, r: &Rule, row: usize) -> Option<(String, bool)> {
    let name = &c.name;
    match &c.cells {
        Cells::Numbers(v) => {
            let x = v.get(row).copied().unwrap_or(f64::NAN);
            if x.is_finite() {
                return None;
            }
            if let Some(w) = s.kept.get(name).and_then(|k| k.get(&row)).filter(|w| !nothing(clean(w))) {
                // A word that the checks allow is a value, as long as no limit asks for a number.
                let number = r.kind == "number" || r.least.is_some() || r.most.is_some() || r.rises || r.gap.is_some();
                return (number || !r.one_of.contains(w)).then(|| (format!("{name} says \"{w}\", which is not a number"), false));
            }
            if x.is_infinite() {
                return Some((format!("{name} is {x}, which is not a measured value"), false));
            }
            Some(match s.blank_words(name, row) {
                Some(w) if w.starts_with('"') => (format!("{name} says {w} and has no value"), false),
                Some(w) => (format!("{name} is {w}"), false),
                None => (format!("{name} has no value"), true),
            })
        }
        Cells::Words { .. } => {
            let x = c.text(row);
            if x.is_empty() {
                Some((format!("{name} has no value"), true))
            } else if nothing(&x) && !r.one_of.contains(&x) {
                Some((format!("{name} says \"{x}\" and has no value"), no_value(&x)))
            } else {
                None
            }
        }
    }
}

/// "row 7", or "3 rows, the first is row 7". The rows are counted from 0.
fn rows_said(rows: &[usize]) -> String {
    match rows {
        [] => String::new(),
        [one] => format!("row {}", one + 1),
        [first, ..] => format!("{} rows, the first is row {}", rows.len(), first + 1),
    }
}

/// How many rows, or runs of rows, a note names.
const RUNS: usize = 20;

/// "rows 3, 7-9": every row by its number, and of very many the first ones and how many more.
fn rows_named(rows: &[usize]) -> String {
    // The place where the first run begins that is not named any more.
    let end = (1..rows.len()).filter(|i| rows[*i] != rows[*i - 1] + 1).nth(RUNS - 1).unwrap_or(rows.len());
    format!("{}{}", rows_full(&rows[..end]), if end < rows.len() { format!(" and {} more", rows.len() - end) } else { String::new() })
}

/// Judges the parts of a table. `all` are the findings of [`rules::check`] with every row that they are about.
pub(crate) fn judge(t: &Table, s: &Sheet, part: &str, all: &[Finding]) -> Parts {
    let part = part.trim();
    let mut out = Parts { column: part.to_string(), learned: t.learned, ..Parts::default() };
    let at = match rules::column_of(s, part) {
        Ok(Some(at)) => at,
        Ok(None) => {
            out.no_list = Some(format!("The table has no column {part}.{}", rules::like(s, part)));
            return out;
        }
        Err(why) => {
            out.no_list = Some(format!("{why}."));
            return out;
        }
    };
    if let Some(why) = s.clash(at) {
        out.no_list = Some(format!("It is not clear which column names the parts: {why}."));
        return out;
    }
    let c = &s.columns[at];
    out.column.clone_from(&c.name);
    // Which part each row is about. A serial is read as the file wrote it, never as a number.
    let dated = |i: usize| c.dates && c.numbers().and_then(|v| v.get(i)).is_some_and(|x| x.is_finite());
    let mut place: HashMap<String, usize> = HashMap::new();
    let mut of: Vec<Option<usize>> = Vec::with_capacity(s.rows);
    for i in 0..s.rows {
        let written = if dated(i) { s.shown(c, i) } else { s.written(c, i) };
        let name = written.trim();
        if nothing(clean(name)) {
            out.rows_without_part.push(i);
            of.push(None);
            continue;
        }
        if result_row(name) {
            out.rows_of_results.push((i, name.to_string()));
            of.push(None);
            continue;
        }
        let k = match place.get(name) {
            Some(k) => *k,
            None => {
                let k = out.list.len();
                place.insert(name.to_string(), k);
                out.list.push(Part { part: name.to_string(), result: Answer::Good, rows: 0, row: i, misses: vec![], why: vec![], why_more: 0 });
                k
            }
        };
        out.list[k].rows += 1;
        of.push(Some(k));
    }
    let serial = c.name.as_str();
    let nameless: HashSet<usize> = out.rows_without_part.iter().copied().collect();
    // The rule of each column that is there. Two rules for one column are a finding of their own, and that one is about every part.
    let ruled: Vec<(&Column, &Rule)> = t.column.iter().filter_map(|(key, r)| {
        let i = rules::column_of(s, key).ok().flatten()?;
        s.clash(i).is_none().then(|| (&s.columns[i], r))
    }).collect();
    let rule_for = |f: &Finding| ruled.iter().find(|x| f.column.as_ref() == Some(&x.0.name)).copied();
    // n/a says that a reading was not taken where readings stand: in a column of numbers, and in one that the checks have a rule for.
    // Beside them, as in a column of remarks, it says nothing.
    let for_readings = |k: &Column| k.numbers().is_some() || ruled.iter().any(|x| std::ptr::eq(x.0, k));
    // Those of them that have something in another column. The others are empty lines.
    let used: HashSet<usize> = nameless.iter().copied().filter(|row| s.columns.iter().enumerate().any(|(i, k)| i != at && (s.blank_words(&k.name, *row).is_some() || !no_value(clean(&s.written(k, *row))) || for_readings(k) && s.says_none(k, *row)))).collect();
    out.empty_rows = out.rows_without_part.iter().copied().filter(|row| !used.contains(row)).collect();
    out.empty_lines.clone_from(&s.empty_lines);
    // A row of results that breaks a rule fails the table and is no part, so the list alone would not show it.
    let failed: HashSet<usize> = all.iter().filter(|f| !f.holds && !f.not_checked).flat_map(|f| f.rows.iter().copied()).collect();
    out.table_fails = all.iter().any(|f| !f.holds && !f.not_checked);
    out.results_fail = out.rows_of_results.iter().filter(|r| failed.contains(&r.0)).cloned().collect();
    // The rows of each part when a row without a serial belongs to the part above it, as it does where the serials were merged cells.
    let mut under: Vec<usize> = out.list.iter().map(|p| p.rows).collect();
    let last = (0..s.rows).rev().find(|row| of[*row].is_some() || used.contains(row)).unwrap_or(0);
    let mut above: Option<usize> = None;
    for (row, k) in of.iter().enumerate() {
        if k.is_some() || !nameless.contains(&row) {
            // Under a row of results there is no part.
            above = *k;
            continue;
        }
        let Some(k) = above else { continue };
        if used.contains(&row) {
            under[k] += 1;
        } else if !used.is_empty() && row < last {
            note(&mut out.list[k], row, format!("it has nothing in it and no {serial}, so a reading of this part may be missing"));
        }
    }

    // What is open about the whole table.
    let mut whole: Vec<String> = vec![];
    let changed = s.changed_words().filter(|_| t.changed != "allowed" && s.allowed.is_empty());
    whole.extend(changed.iter().map(|w| format!("{}.", capital(w))));
    whole.extend(s.merged(c).map(|w| format!("Two serials may be read as one: {w}.")));
    whole.extend(s.doubt_words(&[&c.name]).map(|w| format!("{w}.")));
    if !ruled.iter().any(|(c, r)| rules::limited(c, r)) {
        whole.push("No column of the table has a limit in the checks, so nothing was checked about a part.".into());
    }
    let torn = s.torn.as_ref().map(|(col, _)| format!("the last number of {col} is whole"));
    for f in all.iter().filter(|f| !f.holds) {
        // A file that ends inside a number may have lost rows of any part, so that finding is about all of them, though it names one row.
        if f.rows.is_empty() || torn.as_ref() == Some(&f.rule) {
            // Every rule of a changed table says the same, and it is said above.
            if !(f.not_checked && changed.as_ref().is_some_and(|w| f.detail == format!("{w}."))) {
                whole.push(format!("{}: {}. {}", f.rule, if f.not_checked { "not checked" } else { "no" }, f.detail).trim_end().to_string());
            }
        }
    }
    // Of a column with a comma or a point in doubt the findings name only the rows that are wrong either way. The others are open.
    let mut in_doubt: HashSet<&str> = HashSet::new();
    for (c, r) in &ruled {
        if !(rules::limited(c, r) || r.unique) {
            continue;
        }
        if let Some(w) = s.doubt_words(&[&c.name]) {
            in_doubt.insert(c.name.as_str());
            let w = format!("{w}.");
            if !whole.iter().any(|x| x.ends_with(&w)) {
                whole.push(w);
            }
        }
    }

    // Cells that were held against no limit. `empty` says how many of them a table may have, and nothing about the part.
    let mut loose: Vec<usize> = vec![];
    // Rows without a serial in which a reading is missing.
    let mut unread: Vec<usize> = vec![];
    let mut said: HashSet<(usize, &str)> = HashSet::new();
    for (c, r) in ruled.iter().filter(|x| rules::limited(x.0, x.1)) {
        for (row, k) in of.iter().enumerate() {
            let Some((why, blank)) = open_cell(s, c, r, row) else { continue };
            said.insert((row, c.name.as_str()));
            match k {
                Some(k) => note(&mut out.list[*k], row, why),
                // A reading that went wrong or is missing may be of any part. The blank serial itself is no reading.
                None if !blank && nameless.contains(&row) => loose.push(row),
                None if c.name != serial && used.contains(&row) => unread.push(row),
                None => {}
            }
        }
    }

    let mut other_unit: HashSet<(usize, &str)> = HashSet::new();
    for f in all.iter().filter(|f| !f.holds && !f.rows.is_empty() && torn.as_ref() != Some(&f.rule)) {
        let of_column = rule_for(f);
        // How much of a column may be empty is a rule of the table. A cell that is no number is a reading that is not there.
        let of_cells = of_column.is_some_and(|(c, r)| f.rule == rules::only_numbers(&c.name) || r.empty.is_some_and(|e| f.rule == rules::how_empty(&c.name, e)));
        if f.not_checked || of_cells {
            for row in &f.rows {
                let Some(k) = of.get(*row).copied().flatten() else {
                    // What a blank or odd cell under a limit means was settled above. Here are the columns that only may not be empty.
                    let cells = of_cells && of_column.is_some_and(|(c, _)| c.name != serial);
                    match of_column.and_then(|(c, r)| open_cell(s, c, r, *row)) {
                        None if !of_cells && nameless.contains(row) => loose.push(*row),
                        Some((_, false)) if cells && nameless.contains(row) => loose.push(*row),
                        Some((_, true)) if cells && used.contains(row) => unread.push(*row),
                        _ => {}
                    }
                    continue;
                };
                // One reason for a cell is enough.
                if of_column.is_some_and(|(c, _)| !said.insert((*row, c.name.as_str()))) {
                    continue;
                }
                let why = of_column.and_then(|(c, r)| open_cell(s, c, r, *row)).map_or_else(|| format!("{}: {}", f.rule, f.detail.trim_end_matches('.')), |x| x.0);
                note(&mut out.list[k], *row, why);
            }
            continue;
        }
        // A limit in another unit says nothing about a value, so there is no distance and no bad part. The table fails for its unit.
        let sized = |c: &Column, r: &Rule| [r.least.map(|a| rules::at_least(&c.name, a)), r.most.map(|b| rules::at_most(&c.name, b)), r.gap.map(|g| rules::no_gap(&c.name, g))].iter().flatten().any(|w| *w == f.rule);
        if let Some((c, why)) = of_column.filter(|(c, r)| sized(c, r)).and_then(|(c, r)| Some((c, rules::other_unit_in(s, r, c)?))) {
            for row in &f.rows {
                if let Some(k) = of.get(*row).copied().flatten()
                    && other_unit.insert((k, c.name.as_str()))
                {
                    note(&mut out.list[k], *row, why.clone());
                }
            }
            continue;
        }
        let mut worst: HashMap<usize, Miss> = HashMap::new();
        for row in &f.rows {
            let Some(k) = of.get(*row).copied().flatten() else {
                if nameless.contains(row) {
                    loose.push(*row);
                }
                continue;
            };
            let m = miss(s, f, of_column, *row, &in_doubt);
            match worst.get_mut(&k) {
                Some(w) if m.over > w.over => *w = m,
                Some(_) => {}
                None => _ = worst.insert(k, m),
            }
        }
        for (k, m) in worst {
            out.list[k].misses.push(m);
        }
        // A step is between two rows, and the rule names the later one. The one before it may be the wrong one, so its part is not good.
        let step = of_column.and_then(|(c, r)| {
            let falls = f.rule == rules::only_rises(&c.name);
            (falls || r.gap.is_some_and(|g| f.rule == rules::no_gap(&c.name, g))).then_some((c, falls))
        });
        if let Some((c, falls)) = step
            && let Some(v) = c.numbers()
        {
            let later: HashSet<usize> = f.rows.iter().copied().collect();
            let mut before: Option<usize> = None;
            for row in (0..s.rows).filter(|i| v.get(*i).is_some_and(|x| x.is_finite())) {
                let Some(from) = before.replace(row).filter(|_| later.contains(&row)) else { continue };
                // A row such as Average is no reading, so a step to it says nothing about the part before it.
                if of[row].is_none() && !nameless.contains(&row) || of[from].is_some() && of[from] == of[row] {
                    continue;
                }
                match of[from] {
                    Some(k) => note(&mut out.list[k], from, if falls { format!("{} does not rise from here to row {}, and either of the two may be wrong", c.name, row + 1) } else { format!("the gap of {} from here to row {} is too large, and either of the two may be wrong", c.name, row + 1) }),
                    None if nameless.contains(&from) => loose.push(from),
                    None => {}
                }
            }
        }
        // A value that stands twice is named at its later row. Which of the two is wrong is not known, so the part that had it first
        // is not good either.
        let Some((c, _)) = of_column.filter(|(c, _)| f.rule == rules::no_duplicates(&c.name)) else { continue };
        let mut first: HashMap<String, usize> = HashMap::new();
        for row in 0..s.rows {
            first.entry(rules::as_compared(s, c, row)).or_insert(row);
        }
        let mut told: HashSet<usize> = HashSet::new();
        for row in &f.rows {
            let Some(&from) = first.get(&rules::as_compared(s, c, *row)) else { continue };
            let Some(k) = of.get(from).copied().flatten() else {
                loose.extend(nameless.contains(&from).then_some(from));
                continue;
            };
            if of.get(*row).copied().flatten() != Some(k) && told.insert(from) {
                note(&mut out.list[k], from, format!("{} is the same as in row {}", c.name, row + 1));
            }
        }
    }
    // The table check takes each step to a row of results and from it, so nothing looked at the step between the two rows around it. When
    // that one breaks the rule, neither of the two is good. The row is one of results only by its word, so neither is bad for it.
    let results: HashSet<usize> = out.rows_of_results.iter().map(|r| r.0).collect();
    for (c, r) in ruled.iter().filter(|x| !results.is_empty() && (x.1.rises || x.1.gap.is_some()) && !in_doubt.contains(x.0.name.as_str()) && s.mixed_units(x.0).is_none()) {
        let Some(v) = c.numbers() else { continue };
        let digits = s.whole_numbers(c);
        let gap = r.gap.filter(|_| rules::other_unit_in(s, r, c).is_none());
        let words = |falls: bool, a: &str, b: &str| {
            let what = if falls { format!("{} does not rise from {a} to {b}", c.name) } else { format!("the gap of {} from {a} to {b} is too large", c.name) };
            format!("{what}, with only rows of results between them, and either of the two may be wrong")
        };
        let (mut before, mut across) = (None::<usize>, false);
        for row in (0..s.rows).filter(|i| v.get(*i).is_some_and(|x| x.is_finite())) {
            if results.contains(&row) {
                across = true;
                continue;
            }
            let hidden = std::mem::take(&mut across);
            let Some(from) = before.replace(row).filter(|_| hidden) else { continue };
            let size = rules::step(digits.as_ref(), v, from, row);
            for (falls, wrong) in [(true, r.rises && size <= 0.), (false, gap.is_some_and(|g| size.abs() > g * (1. + 1e-9)))] {
                if !wrong {
                    continue;
                }
                for (one, why) in [(from, words(falls, "here", &format!("row {}", row + 1))), (row, words(falls, &format!("row {}", from + 1), "here"))] {
                    match of[one] {
                        Some(k) => note(&mut out.list[k], one, why),
                        None => loose.push(one),
                    }
                }
            }
        }
    }
    if !loose.is_empty() {
        loose.sort_unstable();
        loose.dedup();
        whole.push(format!("Rows without a {serial} do not meet a rule or have a reading that went wrong, and they may belong to any part: {}.", rows_said(&loose)));
    }
    if !unread.is_empty() {
        unread.sort_unstable();
        unread.dedup();
        // The nearest row above that has a serial. Under a row of results there is no part, as when the rows are counted.
        let owner = (0..unread[0]).rev().find(|row| !nameless.contains(row)).and_then(|row| of[row]).map_or(String::new(), |k| format!(" In a table with merged cells a row belongs to the {serial} above it, here {} for row {}, but the file does not say that its cells were merged.", out.list[k].part, unread[0] + 1));
        whole.push(format!("Rows without a {serial} have no value in a column of the checks, and the missing reading may be of any part: {}.{owner} Write the {serial} in every row.", rows_said(&unread)));
    }

    // One with fewer rows than the others was not measured as they were. Counted by the serials, and also with the rows without one.
    let (by_name, by_place) = (usual(out.list.iter().map(|p| p.rows)), usual(under.iter().copied()));
    for (p, n) in out.list.iter_mut().zip(under) {
        let (has, (rows, most), aside) = if p.rows < by_name.0 {
            (p.rows, by_name, String::new())
        } else if n < by_place.0 {
            (n, by_place, format!(", counted with the rows without a {serial} under them"))
        } else {
            continue;
        };
        p.open(format!("it has {has} {}, and {} {rows} or more{aside}", if has == 1 { "row" } else { "rows" }, if most { "most parts have" } else { "other parts have" }));
    }

    let mut seen = HashSet::new();
    whole.retain(|w| seen.insert(w.clone()));
    for p in &mut out.list {
        p.misses.sort_by(|a, b| further(b.percent, a.percent).then(further(b.over, a.over)).then(a.row.cmp(&b.row)).then_with(|| a.rule.cmp(&b.rule)));
        if let Some(m) = p.misses.first() {
            (p.result, p.row) = (Answer::Bad, m.row);
        } else if !p.why.is_empty() || !whole.is_empty() {
            p.result = Answer::NotChecked;
        }
    }
    out.for_every_part = whole;
    // Percent of a band can be held against each other. A distance alone is in the unit of its column, so those are sorted column by column.
    let key = |p: &Part| p.misses.first().map(|m| (m.percent, if m.percent.is_some() { String::new() } else { m.column.clone() }, m.over));
    out.list.sort_by(|a, b| {
        order(a.result).cmp(&order(b.result)).then_with(|| match (key(a), key(b)) {
            (Some(x), Some(y)) => further(y.0, x.0).then_with(|| x.1.cmp(&y.1)).then(further(y.2, x.2)).then(a.row.cmp(&b.row)),
            _ => std::cmp::Ordering::Equal,
        })
    });
    out
}

/// How many rows a part should have, and whether most parts have so many: the count that is there most often, and of two that are there
/// equally often the larger one. It is never less than what more than half of the parts have.
fn usual(rows: impl Iterator<Item = usize>) -> (usize, bool) {
    let mut counts: Vec<usize> = rows.collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    // More than half of the parts have at least as many as the one in this place.
    let half = counts.get(counts.len() / 2).copied().unwrap_or(0);
    let mut often: HashMap<usize, usize> = HashMap::new();
    counts.iter().for_each(|n| *often.entry(*n).or_default() += 1);
    let common = often.into_iter().map(|(n, times)| (times, n)).max().map_or(0, |x| x.1);
    let most = half.max(common);
    (most, counts.iter().filter(|n| **n >= most).count() * 2 > counts.len())
}

fn order(a: Answer) -> u8 {
    match a { Answer::Bad => 0, Answer::NotChecked => 1, Answer::Good => 2 }
}

/// Nothing is less than any number.
fn further(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    a.unwrap_or(f64::NEG_INFINITY).total_cmp(&b.unwrap_or(f64::NEG_INFINITY))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Adds what is open about a part. The row to look at is the first of them.
fn note(p: &mut Part, row: usize, why: String) {
    if p.why.is_empty() {
        p.row = row;
    }
    p.open(format!("row {}: {why}", row + 1));
}

fn miss(s: &Sheet, f: &Finding, of: Option<(&Column, &Rule)>, row: usize, in_doubt: &HashSet<&str>) -> Miss {
    let mut m = Miss { column: f.column.clone().unwrap_or_default(), unit: String::new(), rule: f.rule.clone(), row, value: String::new(), number: None, limit: None, upper: false, over: None, percent: None };
    let Some((c, r)) = of else { return m };
    let x = c.numbers().and_then(|v| v.get(row)).copied().filter(|x| x.is_finite());
    m.value = if c.dates && x.is_some() { s.shown(c, row) } else { s.written(c, row) };
    m.unit = if c.dates { String::new() } else { c.unit.clone() };
    let least = r.least.filter(|a| f.rule == rules::at_least(&c.name, *a));
    let most = r.most.filter(|b| f.rule == rules::at_most(&c.name, *b));
    (m.limit, m.upper) = (least.or(most), least.is_none() && most.is_some());
    if in_doubt.contains(c.name.as_str()) {
        return m;
    }
    m.number = x;
    m.over = x.zip(m.limit).map(|(x, l)| if m.upper { x - l } else { l - x }).filter(|o| o.is_finite()).map(tidy);
    let band = r.least.zip(r.most).map(|(a, b)| b - a).filter(|b| *b > 0. && b.is_finite());
    m.percent = m.over.zip(band).map(|(o, b)| tidy(100. * o / b));
    m
}

impl Parts {
    pub fn count(&self, a: Answer) -> usize {
        self.list.iter().filter(|p| p.result == a).count()
    }

    /// Something about the parts was not checked: a part, or all of them because there is no list. Such a file is no pass.
    pub fn open(&self) -> bool {
        self.no_list.is_some() || self.list.is_empty() || self.count(Answer::NotChecked) > 0
    }

    /// What is open of the parts, for the list in a report: each part that is not checked and why, or why there is no list. Past `NAMES` of
    /// them, how many more.
    pub fn unchecked(&self) -> Vec<(String, String)> {
        if self.no_list.is_some() || self.list.is_empty() {
            return vec![("every part".into(), self.line().trim_end_matches('.').to_string())];
        }
        let open: Vec<&Part> = self.list.iter().filter(|p| p.result == Answer::NotChecked).collect();
        let more = open.len().saturating_sub(NAMES);
        let why = |p: &Part| if p.why.is_empty() { self.for_every_part.first().map_or("it was not checked".to_string(), |w| w.trim_end_matches('.').to_string()) } else { p.reasons() };
        let mut out: Vec<(String, String)> = open[..open.len() - more].iter().map(|p| (p.part.clone(), why(p))).collect();
        if more > 0 {
            out.push((format!("{more} more parts"), "the table Parts has the reason of each".into()));
        }
        out
    }

    /// "2 of 5 parts good, 2 bad, 1 not checked." Where the table fails and no part is bad, it begins with that, and a row of results that
    /// does not meet a rule is named at its end.
    pub fn line(&self) -> String {
        if let Some(why) = &self.no_list {
            return format!("There is no list of parts. {why}");
        }
        if self.list.is_empty() {
            return format!("There is no list of parts. No row has a value in {}.", self.column);
        }
        let (n, bad) = (self.list.len(), self.count(Answer::Bad));
        let table = if self.table_fails && bad == 0 { "The table fails its checks. " } else { "" };
        let results = match self.results_fail.as_slice() {
            [] => String::new(),
            [(i, w)] => format!(" Row {} ({w}) does not meet a rule and is not counted as a part.", i + 1),
            [(i, w), more @ ..] => format!(" Row {} ({w}) and {} more do not meet a rule and are not counted as parts.", i + 1, more.len()),
        };
        format!("{table}{} of {n} {} good, {bad} bad, {} not checked.{results}", self.count(Answer::Good), if n == 1 { "part" } else { "parts" }, self.count(Answer::NotChecked))
    }

    /// What has to be known beside the list: where the column is from, what is open for every part, and the rows that are no part.
    pub fn notes(&self) -> Vec<String> {
        let mut out = vec![];
        if self.no_list.is_none() {
            out.push(format!("A part is one value of the column {}.{}", self.column, if self.own { " It was chosen in the window for this tab. checks.toml does not have it." } else { "" }));
        }
        out.extend(self.learned.then(|| rules::LEARNED.to_string()));
        out.extend(self.for_every_part.iter().map(|w| format!("No part is good while this is open: {w}")));
        // One note, because the window shows only the first four.
        let mut none = vec![];
        if !self.rows_without_part.is_empty() {
            none.push(format!("Rows without a value in {} are not parts: {}.", self.column, rows_named(&self.rows_without_part)));
        }
        if !self.empty_rows.is_empty() {
            none.push(format!("{} {} no reading, so one may be missing there.", capital(&rows_named(&self.empty_rows)), if self.empty_rows.len() == 1 { "has" } else { "have" }));
        }
        if !self.empty_lines.is_empty() {
            let lines: Vec<usize> = self.empty_lines.iter().map(|n| n.saturating_sub(1)).collect();
            none.push(format!("Empty lines of the file, not read as rows: {}, counted from the top of the file. A reading may be missing there.", rows_named(&lines).replacen("row", "line", 1)));
        }
        out.extend((!none.is_empty()).then(|| none.join(" ")));
        if !self.rows_of_results.is_empty() {
            let first: Vec<String> = self.rows_of_results.iter().take(10).map(|(i, w)| format!("row {} ({w})", i + 1)).collect();
            let more = self.rows_of_results.len() - first.len();
            out.push(format!("Rows with results or limits, not parts: {}{}.", first.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
        }
        out
    }

    /// The file is not what was read any more: what was good is not known to be, and what is bad stays bad.
    pub fn stale(&mut self, why: &str) {
        for p in self.list.iter_mut().filter(|p| p.result == Answer::Good) {
            p.result = Answer::NotChecked;
        }
        self.for_every_part.insert(0, why.to_string());
    }

    /// What `entropy check` prints under the checks: the count, the bad parts, and those that are not checked.
    pub fn printed(&self) -> Vec<String> {
        let mut out = vec![self.line()];
        out.extend(self.notes().into_iter().map(|n| format!("  note   {n}")));
        for p in self.list.iter().filter(|p| p.result == Answer::Bad) {
            out.extend(p.misses.iter().map(|m| format!("  bad   {}, row {}: {}", p.part, m.row + 1, m.words())));
        }
        let open = || self.list.iter().filter(|p| p.result == Answer::NotChecked);
        out.extend(open().filter(|p| !p.why.is_empty()).map(|p| format!("  not checked   {}, {}", p.part, p.reasons())));
        // The reason that is the same for all of them stands above, and the names are enough here.
        let rest: Vec<&str> = open().filter(|p| p.why.is_empty()).map(|p| p.part.as_str()).collect();
        if !rest.is_empty() {
            let more = rest.len().saturating_sub(NAMES);
            out.push(format!("  not checked   {}{}", rest[..rest.len() - more].join(", "), if more > 0 { format!(" and {more} more. --json has all of them") } else { String::new() }));
        }
        out
    }

    /// For a program. `table` is the sheet or the table of the file, empty for a file with one.
    pub fn json(&self, table: &str) -> serde_json::Value {
        serde_json::json!({
            "table": Some(table).filter(|t| !t.is_empty()), "line": self.line(), "good": self.count(Answer::Good), "bad": self.count(Answer::Bad), "not_checked": self.count(Answer::NotChecked),
            "column": self.column, "no_list": self.no_list, "learned": self.learned, "for_every_part": self.for_every_part,
            "rows_without_part": self.rows_without_part, "rows_of_results": self.rows_of_results, "list": self.list,
        })
    }

    /// The table Parts of a report: a row for each limit that a part broke, and one for every other part.
    pub fn table(&self) -> Printed {
        let head = [self.column.as_str(), "Result", "Characteristic", "Value", "Limit", "Over", "Percent of the band", "Reason"].map(String::from).to_vec();
        let mut rows = vec![];
        for p in &self.list {
            let start = |row: &mut Vec<Cell>| row.extend([Cell::from(p.part.as_str()), Cell::from(p.result.word())]);
            for m in &p.misses {
                let mut row = vec![];
                start(&mut row);
                let label = if m.unit.is_empty() { m.column.clone() } else { format!("{} ({})", m.column, m.unit) };
                let number = |v: Option<f64>, said: String| v.map_or(Cell::Empty, |v| Cell::Shown(v, said));
                row.push(label.into());
                row.push(m.number.map_or_else(|| Cell::from(m.value.as_str()), |v| Cell::Shown(v, m.value.clone())));
                row.push(m.limit.map_or_else(|| Cell::from(m.rule.as_str()), |l| Cell::Shown(l, short(l))));
                row.push(number(m.over, m.over.map(short).unwrap_or_default()));
                row.push(number(m.percent, m.percent.map(percent).unwrap_or_default()));
                row.push(format!("{}Row {}.", match m.limit { Some(_) if m.upper => "Upper limit. ", Some(_) => "Lower limit. ", None => "" }, m.row + 1).into());
                rows.push(row);
            }
            if p.misses.is_empty() {
                let mut row = vec![];
                start(&mut row);
                row.extend(std::iter::repeat_n(Cell::Empty, 5));
                row.push(match p.result {
                    Answer::NotChecked if !p.why.is_empty() => format!("{}.", capital(&p.reasons())).into(),
                    Answer::NotChecked => self.for_every_part.first().map_or(Cell::Empty, |w| Cell::from(w.as_str())),
                    _ => Cell::Empty,
                });
                rows.push(row);
            }
        }
        Printed { title: "Parts".into(), head, rows }
    }

    /// The parts for a saved report: the count with its notes, and the table. A page with very many rows opens slowly, so past
    /// `PAGE` rows it has the first of them, which are the bad ones, and the workbook has all.
    pub fn report(&self) -> Vec<Piece> {
        let mut lines = vec![self.line()];
        lines.extend(self.notes());
        if self.list.is_empty() {
            return vec![Piece::Head("Good and bad parts".into()), Piece::List(lines)];
        }
        let all = self.table();
        if all.rows.len() <= PAGE {
            return vec![Piece::Head("Good and bad parts".into()), Piece::List(lines), Piece::Table(all)];
        }
        lines.push(format!("The table shows the first {PAGE} of {} rows. The Excel report has all of them.", all.rows.len()));
        let first = Printed { title: format!("Parts, the first {PAGE} rows"), head: all.head.clone(), rows: all.rows[..PAGE].to_vec() };
        vec![Piece::Head("Good and bad parts".into()), Piece::List(lines), Piece::Table(first), Piece::Sheet(all)]
    }
}

/// The most rows of the table Parts on a page.
const PAGE: usize = 2000;

/// The most names in one line of the command line.
const NAMES: usize = 50;

/// The most reasons that are kept of one part.
const WHY: usize = 5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_of_results_are_known_by_their_words() {
        for w in ["Average", "Std. Dev", "MIN", "Cpk:", "Upper limit", "USL", "x-bar"] {
            assert!(result_row(w), "{w}");
        }
        for w in ["A1", "MAX-001", "00123", "Mean 7 rig", "SN12"] {
            assert!(!result_row(w), "{w}");
        }
    }

    /// Of 2, 2, 1, 1 both are there twice, so the larger counts. Of 3, 3, 2, 2, 1, 1, 1 four of seven have 2 or more, although 1 is there most.
    #[test]
    fn the_usual_count_of_rows_is_the_larger_of_two() {
        for (rows, want) in [(vec![2, 2, 1, 1], (2, false)), (vec![1, 2], (2, false)), (vec![2, 2, 2, 1], (2, true)), (vec![3, 1, 1], (1, true)), (vec![3, 3, 2, 2, 1, 1, 1], (2, true)), (vec![], (0, false))] {
            assert_eq!(usual(rows.iter().copied()), want, "{rows:?}");
        }
    }

    /// 10.03 - 10.02 leaves 0.00999999999999979 behind.
    #[test]
    fn a_distance_has_the_digits_of_the_reading() {
        assert_eq!(tidy(10.03 - 10.02), 0.01);
        assert_eq!((percent(25.), percent(33.333_333), percent(0.123_456)), ("25".into(), "33.3".into(), "0.123".into()));
    }
}
