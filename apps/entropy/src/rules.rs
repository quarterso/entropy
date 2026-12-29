//! What has to hold for a table: which columns, between which numbers, what may be empty. It stands in a text file,
//! `checks.toml`, beside the tables. Entropy looks when a file is opened, a pipeline stops at a table that does not
//! hold, and `entropy check FILE` tells a script.
//!
//! ```toml
//! [[table]]
//! files = "flight_*.csv"
//! rows = 100                 # at least
//! part = "serial"            # which parts are good, by this column: see by_part.rs
//!
//! [table.column.time_s]
//! rises = true
//! gap = 0.5                  # no two neighbours are further apart
//!
//! [table.column.amps]
//! unit = "A"
//! least = 0
//! most = 40
//! empty = 1                  # percent, at most
//!
//! [table.column.motor]
//! one_of = ["M1", "M2", "M3", "M4"]
//! ```

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::by_part::{self, Parts};
use crate::mixed::Stated;
use crate::sheet::{Cells, Column, Sheet, short, unit_apart};
use crate::sweep::Step;

pub const FILE: &str = "checks.toml";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    #[serde(rename = "table", default)]
    pub tables: Vec<Table>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// "flight_*.csv": the names that this is about, seen from the file of checks.
    pub files: String,
    /// The sheet of a workbook or the table of a database that this is about. Left out: the first one.
    #[serde(default)]
    pub sheet: String,
    /// At least this many.
    #[serde(default)]
    pub rows: usize,
    /// No other columns than the ones below.
    #[serde(default)]
    pub only: bool,
    #[serde(default)]
    pub column: BTreeMap<String, Rule>,
    /// "allowed": the table that Entropy changed (rows left out, values filled in) is the one to judge. Left out: a table
    /// that was changed is not judged, and what holds is Not checked.
    #[serde(default)]
    pub changed: String,
    /// The column that names the parts, such as serial. With it the result says which parts are good and which are bad.
    #[serde(default)]
    pub part: String,
    /// The limits were made from a table with `--learn`. It changes no result: it is said beside it.
    #[serde(default)]
    pub learned: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Rule {
    /// It may be missing as a whole.
    pub optional: bool,
    /// "number" or "text".
    pub kind: String,
    pub unit: Option<String>,
    pub least: Option<f64>,
    pub most: Option<f64>,
    /// Percent of the rows that may be empty, at most. Left out: nobody said, so an empty cell under a limit is Not checked.
    pub empty: Option<f64>,
    pub one_of: Vec<String>,
    /// No value is in two rows.
    pub unique: bool,
    /// Each value is more than the one before.
    pub rises: bool,
    /// No two neighbours are further apart.
    pub gap: Option<f64>,
    /// The mean of the column is held against this: is it inside the 95 % interval of the mean? (`entropy mean`)
    pub target: Option<f64>,
    /// A curve fitted to this column has R² of at least this (`entropy fitcheck`).
    pub fit_r2: Option<f64>,
    /// A curve fitted to this column leaves a residual standard deviation of at most this.
    pub fit_residual: Option<f64>,
}

/// One thing that was looked at.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub column: Option<String>,
    /// "amps ≤ 40"
    pub rule: String,
    pub holds: bool,
    /// It could not be looked at, as a column that is blank in every row. It never holds, and it did not fail either.
    pub not_checked: bool,
    /// "3 rows are not: the first is row 17, with 52.1"
    pub detail: String,
    /// Those that break it, counted from 0, the first thousand.
    pub rows: Vec<usize>,
}

impl Rules {
    pub fn read(text: &str) -> Result<Rules, String> {
        let r: Rules = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            // [table.column.diameter (mm)] is what a person writes who copies the heading, and TOML takes it only in quotes.
            let head = line.and_then(|l| text.lines().nth(l - 1)).and_then(|l| l.trim().strip_prefix("[table.column.")?.strip_suffix(']')).filter(|n| !n.contains(['"', '\'']) && n.contains(|c: char| !(c.is_ascii_alphanumeric() || "_-.".contains(c))));
            let quotes = head.map_or(String::new(), |n| format!(". Put the name of the column in quotes: [table.column.\"{n}\"]"));
            format!("{}{}{quotes}", line.map_or(String::new(), |l| format!("line {l}: ")), e.message().trim_end())
        })?;
        for t in &r.tables {
            if !matches!(t.changed.as_str(), "" | "allowed") {
                return Err(format!("changed must be \"allowed\" or left out, not \"{}\"", t.changed));
            }
            for (n, c) in &t.column {
                if !matches!(c.kind.as_str(), "" | "number" | "text") {
                    return Err(format!("{n}: kind must be \"number\" or \"text\", not \"{}\"", c.kind));
                }
                // TOML has a nan. Nothing is above or below it, so a limit of nan passed everything.
                if [c.least, c.most, c.empty, c.gap, c.target, c.fit_r2, c.fit_residual].iter().flatten().any(|x| x.is_nan()) {
                    return Err(format!("{n}: a limit must be a number, not nan"));
                }
                if c.least.zip(c.most).is_some_and(|(a, b)| a > b) {
                    return Err(format!("{n}: least is larger than most"));
                }
                if c.fit_r2.is_some_and(|r| !(0. ..=1.).contains(&r)) {
                    return Err(format!("{n}: fit_r2 must be a number from 0 to 1"));
                }
                if c.fit_residual.is_some_and(|r| !(r > 0.)) {
                    return Err(format!("{n}: fit_residual must be more than 0"));
                }
                if c.empty.is_some_and(|e| !(0. ..=100.).contains(&e)) {
                    return Err(format!("{n}: empty must be a percentage from 0 to 100"));
                }
            }
        }
        Ok(r)
    }
}

/// "flight_*.csv" for "flight_12.csv". Letters count as they are written.
fn fits(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None::<(usize, usize)>);
    while j < n.len() {
        if p.get(i) == Some(&'*') {
            star = Some((i, j));
            i += 1;
        } else if p.get(i).is_some_and(|c| *c == '?' || *c == n[j]) {
            (i, j) = (i + 1, j + 1);
        } else if let Some((a, b)) = star {
            star = Some((a, b + 1));
            (i, j) = (a + 1, b + 1);
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// The checks for a file: from the folder it is in, or one above it. None when nobody wrote any for it.
pub fn find(file: &Path) -> Option<Result<(PathBuf, Table), String>> {
    find_all(file).map(|r| r.map(|(at, mut t)| (at, t.swap_remove(0))))
}

/// The same with every table of the checks that counts for the file, never none: at most one that names no sheet, and one for each
/// sheet. Two for the same are refused: only one of them could be used, and the limits of the other would be dropped.
pub fn find_all(file: &Path) -> Option<Result<(PathBuf, Vec<Table>), String>> {
    for d in file.parent()?.ancestors().take(4) {
        let at = d.join(FILE);
        // Only a file that is not there is passed by. One that cannot be read is said, never looked past.
        let text = match quarter_report::read_text(&at, crate::LARGEST_FILE) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => return Some(Err(format!("{}: it is not UTF-8, so it is not used. Save it as UTF-8", at.display()))),
            Err(e) => return Some(Err(format!("{}: {e}{SHUT}", at.display()))),
        };
        if let Some(text) = text {
            // A file that ends in the middle of a line may be cut in a number (`most = 10.10` kept as `most = 10`): not used.
            if !text.is_empty() && !text.ends_with('\n') {
                return Some(Err(format!("{}: the file ends without a line end, so its last line may be cut. Add the line end if the file is whole", at.display())));
            }
            let r = match Rules::read(&text) { Ok(r) => r, Err(e) => return Some(Err(format!("{}: {e}", at.display()))) };
            let name = file.strip_prefix(d).ok()?.to_string_lossy().replace('\\', "/");
            let own = file.file_name()?.to_string_lossy().into_owned();
            // The nearest file of checks that speaks of it is the one.
            let all: Vec<Table> = r.tables.into_iter().filter(|t| fits(&t.files, &name) || !t.files.contains('/') && fits(&t.files, &own)).collect();
            if let Some((a, b)) = all.iter().enumerate().find_map(|(i, b)| all[..i].iter().find(|a| a.sheet == b.sheet).map(|a| (a, b))) {
                let of = if b.sheet.is_empty() { String::new() } else { format!(", sheet \"{}\"", b.sheet) };
                return Some(Err(format!("{}: two [[table]] parts are for {own}{of}: files = \"{}\" and files = \"{}\". Write all its limits into one part, or change files so that only one of them fits", at.display(), a.files, b.files)));
            }
            if !all.is_empty() {
                return Some(Ok((at, all)));
            }
        }
        // Not out of the project.
        if d.join(".git").exists() {
            break;
        }
    }
    None
}

/// Why no new file of checks may be written beside `file`: one is there, or one of a folder above already speaks of it
/// and would be hidden by the new one.
pub fn not_to_write(file: &Path) -> Option<String> {
    let to = file.with_file_name(FILE);
    if to.exists() {
        return Some(format!("{} already exists and was not changed", to.display()));
    }
    find(file).map(|found| match found {
        Ok((at, _)) => format!("{} already has checks for this file, and a new file beside it would be used in their place, so none was written", at.display()),
        Err(e) => format!("{e}. No new file was written, since it would be used in its place"),
    })
}

/// What [`find_all`] gives for a file. Kept, so that every answer about a table and the words beside it come from one reading of its checks.
pub type Found = Option<Result<(PathBuf, Vec<Table>), String>>;

/// How [`find_all`] ends what it says of a file of checks that could not be opened. One that was read and has a mistake is said in other words.
const SHUT: &str = ", so it is not used";

/// Whether a file of checks could not be opened, as when another program holds it. It is worth another try without a change on the disk.
pub fn unopened(found: &Found) -> bool {
    matches!(found, Some(Err(e)) if e.ends_with(SHUT))
}

/// The rule that the checks of a file hold for one column. None when nobody wrote one. Err: there are checks that cannot be
/// used, so nothing can be taken from them and nothing may be said as if there were none. `table` is `Sheet::table`: a limit
/// that is written for one sheet is none for another.
pub fn rule_of(file: &Path, table: &str, column: &str) -> Result<Option<(PathBuf, Rule)>, String> {
    rule_in(&find_all(file), table, column)
}

/// [`rule_of`] in checks that were read before.
pub fn rule_in(found: &Found, table: &str, column: &str) -> Result<Option<(PathBuf, Rule)>, String> {
    match found {
        None => Ok(None),
        Some(Err(e)) => Err(e.clone()),
        Some(Ok((at, all))) => {
            let Some(i) = pick(all, table) else { return Ok(None) };
            match one_rule(&all[i], column) {
                Ok(r) => Ok(r.map(|r| (at.clone(), r))),
                Err(e) => Err(format!("{}: {e}", at.display())),
            }
        }
    }
}

/// Whether a rule for `key` is for `column`. Each of them may have its unit, "Q1 (degC)", or not.
pub(crate) fn speaks_of(key: &str, column: &str) -> bool {
    let ((a, u), (b, w)) = (unit_apart(key), unit_apart(column));
    key == column || a == b && (u.is_empty() || w.is_empty() || u == w)
}

/// The one rule for a column. The unit in the name of the rule is the unit of its limits.
fn one_rule(t: &Table, column: &str) -> Result<Option<Rule>, String> {
    let all: Vec<(&String, &Rule)> = t.column.iter().filter(|(key, _)| speaks_of(key, column)).collect();
    let (key, r) = match all.as_slice() {
        [] => return Ok(None),
        [one] => *one,
        _ => return Err(two_rules(column, all.iter().map(|x| x.0))),
    };
    let (mut r, unit) = (r.clone(), unit_apart(key).1);
    // Only a reader that leaves the headings as they are (Parquet, SQLite) has a unit here. There may be a Q1 (K) beside this Q1 (degC), and
    // the rule for Q1 does not say which of them it means.
    let (name, own) = unit_apart(column);
    if unit.is_empty() && r.unit.is_none() && !own.is_empty() && [r.least, r.most, r.target, r.fit_r2, r.fit_residual].iter().any(Option::is_some) {
        return Err(format!("the rule for \"{key}\" gives no unit and the column is {column}, so its limits are not used. Write the rule for \"{name} ({own})\""));
    }
    if key != column && !unit.is_empty() {
        if let Some(u) = r.unit.as_ref().filter(|u| *u != unit) {
            return Err(format!("the rule for \"{key}\" says unit = \"{u}\", so its unit is not clear"));
        }
        r.unit = Some(unit.to_string());
    }
    Ok(Some(r))
}

fn two_rules<'a>(column: &str, keys: impl Iterator<Item = &'a String>) -> String {
    format!("there is more than one rule for the column {column}: {}. Write them in one", listed(keys))
}

/// The column that a rule is for. Err: more than one column has that name when the units are left out. A name that the reader
/// changed because it stands twice in the file is for [`Sheet::clash`].
pub(crate) fn column_of(s: &Sheet, key: &str) -> Result<Option<usize>, String> {
    let (name, unit) = unit_apart(key);
    let exact = s.columns.iter().position(|c| c.name == key);
    if exact.is_some() && !unit.is_empty() {
        return Ok(exact);
    }
    let fits = |c: &Column| {
        let (n, u) = unit_apart(&c.name);
        n == name && (unit.is_empty() || u == unit || u.is_empty() && s.in_unit(c, unit)) || !unit.is_empty() && c.name == name && s.given_in(c, unit)
    };
    let hits: Vec<usize> = (0..s.columns.len()).filter(|i| fits(&s.columns[*i])).collect();
    match hits.as_slice() {
        [] => match exact.or_else(|| s.columns.iter().position(|c| c.name == name).filter(|i| s.clash(*i).is_some())) {
            None => s.by_unit(key),
            found => Ok(found),
        },
        [i] => Ok(Some(*i)),
        _ => Err(format!("Without their units {} columns are called {name}: {}. Write the whole heading with its unit", hits.len(), listed(hits.iter().map(|i| s.heading(&s.columns[*i])).collect::<Vec<_>>().iter()))),
    }
}

/// What a person may have meant by a column that is not there: other letters, or a different unit.
pub(crate) fn like(s: &Sheet, key: &str) -> String {
    if let Some(c) = s.columns.iter().find(|c| c.name.eq_ignore_ascii_case(key)) {
        return format!(" There is a column named {}.", c.name);
    }
    let (name, unit) = unit_apart(key);
    let whole: Vec<&String> = s.columns.iter().map(|c| &c.name).filter(|n| !unit.is_empty() && *n != name && unit_apart(n).0.eq_ignore_ascii_case(name)).collect();
    if !whole.is_empty() {
        return format!(" The file has {}.", listed(whole.into_iter()));
    }
    match s.columns.iter().find(|c| !unit.is_empty() && c.name.eq_ignore_ascii_case(name)) {
        Some(c) if c.unit.is_empty() => format!(" There is a column named {}, and the file gives it no unit.", c.name),
        Some(c) => format!(" There is a column named {} in {}.", c.name, c.unit),
        None => String::new(),
    }
}

/// Which of the checks are for a table: those that name it, or else those that name none.
fn pick(all: &[Table], table: &str) -> Option<usize> {
    all.iter().position(|t| !t.sheet.is_empty() && t.sheet == table).or_else(|| all.iter().position(|t| t.sheet.is_empty()))
}

/// Why a number of the checks cannot be held against a column: the rule names another unit than the file. A limit written in
/// mV says nothing about values in V until one of them is rewritten.
pub fn other_unit(rule: &Rule, c: &crate::sheet::Column) -> Option<String> {
    // A heading that has its unit in the name, "Q1 (K)" beside "Q1 (degC)", gives it too.
    let own = if c.unit.is_empty() { unit_apart(&c.name).1 } else { c.unit.as_str() };
    let u = rule.unit.as_ref().filter(|u| *u != own)?;
    let has = if own.is_empty() { "the file gives it no unit".to_string() } else { format!("the column is in {own}") };
    Some(format!("checks.toml gives the limits of {} in {u} and {has}, so they are not compared. Write both in one unit", c.name))
}

/// [`other_unit`] for the column of a table that is at hand, where a column of units beside it may give the unit of its rows.
pub(crate) fn other_unit_in(s: &Sheet, rule: &Rule, c: &Column) -> Option<String> {
    let u = rule.unit.as_ref()?;
    match s.stated_unit(c, u) {
        Stated::Yes => None,
        Stated::No(why) | Stated::Open(why) if why.starts_with("The column ") => Some(format!("checks.toml gives the limits of {} in {u}, so they are not compared. {}", c.name, why.trim_end_matches('.'))),
        _ => other_unit(rule, c),
    }
}

/// Why the numbers of a rule cannot be held against a column of percentages whose heading gives no unit: 4.5 % is 4.5 here and 0.045 in the
/// file, and a rule without a unit does not say which of the two it means.
pub fn percent_unsaid(s: &Sheet, rule: &Rule, c: &Column) -> Option<String> {
    let sized = [rule.least, rule.most, rule.gap, rule.target, rule.fit_residual].iter().any(Option::is_some);
    (sized && rule.unit.is_none() && s.percent_by_cells(c)).then(|| format!("the cells of {0} are percentages and its heading does not say so. checks.toml gives the limits of {0} without a unit, so it is not clear whether 5 % is 5 or 0.05 there. Write the limits in % and unit = \"%\" beside them", c.name))
}

/// The lower and upper limit of a column: each side that was not given comes from the checks of the file. The path is there
/// when one did.
pub fn limits(file: Option<&Path>, s: &Sheet, c: &crate::sheet::Column, least: Option<f64>, most: Option<f64>) -> Result<(Option<f64>, Option<f64>, Option<PathBuf>), String> {
    let given = Ok((least, most, None));
    let Some(file) = file.filter(|_| least.is_none() || most.is_none()) else { return given };
    let Some((at, r)) = rule_of(file, &s.table, &c.name)? else { return given };
    if !(least.is_none() && r.least.is_some() || most.is_none() && r.most.is_some()) {
        return given;
    }
    match other_unit(&r, c).or_else(|| percent_unsaid(s, &r, c)) {
        Some(why) => Err(why),
        None => Ok((least.or(r.least), most.or(r.most), Some(at))),
    }
}

fn many(rows: &[usize], all: usize, value: impl Fn(usize) -> String) -> String {
    match rows.first() {
        None => String::new(),
        Some(f) if all == 1 => format!("Row {} has {}.", f + 1, value(*f)),
        Some(f) => format!("{all} rows failed. The first is row {}, with {}.", f + 1, value(*f)),
    }
}

/// "The gap is 1050 s, between row 434 (4330) and row 435 (5380)." Of several, the largest.
fn gap_words(over: &[Step], unit: &str, value: impl Fn(usize) -> String) -> String {
    let Some(most) = over.iter().copied().reduce(|m, s| if s.size > m.size { s } else { m }) else { return String::new() };
    let at = most.words(unit, value);
    if over.len() == 1 { format!("The gap is {at}.") } else { format!("{} gaps are larger. The largest is {at}.", over.len()) }
}

/// The rules that name what they find in a cell, in words. by_part.rs knows its findings by them.
pub(crate) fn at_least(name: &str, a: f64) -> String {
    format!("{name} ≥ {}", short(a))
}

pub(crate) fn at_most(name: &str, b: f64) -> String {
    format!("{name} ≤ {}", short(b))
}

pub(crate) fn only_numbers(name: &str) -> String {
    format!("{name} contains only numbers")
}

pub(crate) fn how_empty(name: &str, most: f64) -> String {
    if most == 0. { format!("{name} is never empty") } else { format!("{name} is empty in no more than {} % of the rows", short(most)) }
}

pub(crate) fn no_duplicates(name: &str) -> String {
    format!("{name} has no duplicates")
}

pub(crate) fn only_rises(name: &str) -> String {
    format!("{name} rises")
}

pub(crate) fn no_gap(name: &str, g: f64) -> String {
    format!("{name} has no gap larger than {}", short(g))
}

/// The step from row `a` to row `b`. Two nanoseconds since 1970 can be one number, so where there are digits ([`Sheet::whole_numbers`]) the
/// step is taken from them.
pub(crate) fn step(digits: Option<&(Vec<Option<i128>>, i32)>, v: &[f64], a: usize, b: usize) -> f64 {
    match digits {
        Some((w, places)) => match (w[a], w[b]) { (Some(x), Some(y)) => (y - x) as f64 / 10f64.powi(*places), _ => v[b] - v[a] },
        None => v[b] - v[a],
    }
}

/// A cell as the rules that compare cells see it: as the file wrote it where the number does not say it (ERR, A9, 007, and 1.10 among
/// versions). A date that was read stays the time that it is, so that two ways of writing one instant are one value.
pub(crate) fn as_compared(s: &Sheet, c: &Column, row: usize) -> String {
    match s.kept.get(&c.name).and_then(|k| k.get(&row)) {
        Some(w) if !(c.dates && c.numbers().and_then(|v| v.get(row)).is_some_and(|x| x.is_finite())) => w.clone(),
        _ => s.version(c, row).unwrap_or_else(|| c.text(row)),
    }
}

/// Whether a rule holds the cells of a column against something, so that a blank cell was held against nothing.
pub(crate) fn limited(c: &Column, r: &Rule) -> bool {
    !r.one_of.is_empty() || c.numbers().is_some() && (r.least.is_some() || r.most.is_some() || r.rises || r.gap.is_some())
}

/// The cells of a column of numbers that hold something else, such as OVLD. Where the reader did not keep their text they cannot be
/// told from the blank ones, and all of them are given.
fn no_numbers(s: &Sheet, c: &Column) -> Vec<usize> {
    let Some(v) = c.numbers().filter(|_| c.odd > 0) else { return vec![] };
    let none: Vec<usize> = (0..v.len()).filter(|i| !v[*i].is_finite()).collect();
    let told: Vec<usize> = s.kept.get(&c.name).map_or(vec![], |k| none.iter().copied().filter(|i| k.contains_key(i)).collect());
    if told.len() == c.odd { told } else { none }
}

const NA: &str = "NA can be a value (a code such as Namibia) or a missing one, which cannot be told apart here";

/// How much of a column is empty. `sure` are the blank cells, `na` those that say NA in a column of words.
fn empty_rule(name: &str, most: f64, all: usize, sure: Vec<usize>, na: Vec<usize>) -> Finding {
    let part = |n: usize| if all == 0 { 0. } else { 100. * n as f64 / all as f64 };
    let mut f = Finding { column: Some(name.to_string()), rule: how_empty(name, most), holds: true, not_checked: false, detail: String::new(), rows: vec![] };
    if part(sure.len()) > most {
        f.holds = false;
        f.detail = format!("{} of {all} cells {} empty ({} %). The first is row {}.", sure.len(), if sure.len() == 1 { "is" } else { "are" }, short((part(sure.len()) * 100.).round() / 100.), sure[0] + 1);
        f.rows = sure;
    } else if part(sure.len() + na.len()) > most {
        (f.holds, f.not_checked) = (false, true);
        f.detail = format!("{} {} NA, the first in row {}. {NA}.", na.len(), if na.len() == 1 { "cell says" } else { "cells say" }, na[0] + 1);
        f.rows = na;
    }
    f
}

/// Whether a column is in the unit that the checks name. Rows in that unit and rows in another one are Not checked, as the limits on them
/// are: the file gives the unit, and it is not one unit.
fn unit_rule(s: &Sheet, c: &Column, unit: &str) -> Finding {
    let (holds, not_checked, detail) = match s.stated_unit(c, unit) {
        Stated::Yes => (true, false, String::new()),
        Stated::No(why) => (false, false, why),
        Stated::Open(why) => (false, true, why),
    };
    Finding { column: Some(c.name.clone()), rule: format!("unit of {} is {unit}", c.name), holds, not_checked, detail, rows: vec![] }
}

/// Looks at a table. Each rule gives one finding, also when it holds.
/// The line that says, in the result of a table that was changed and is judged anyway, what was changed.
pub const CHANGED_RULE: &str = "the table was changed by Entropy";

/// The line that says which table of a file the checks name, and which were not asked for.
pub const NAMED_RULE: &str = "the checks name the table that they are for";

/// The same for a table that a person named with --sheet.
pub const ONE_RULE: &str = "one table of the file was asked for";

/// Whether a finding only says which table was looked at or what was changed in it. It is a note beside the checks, and it counts
/// as none of them.
pub fn note(f: &Finding) -> bool {
    [CHANGED_RULE, NAMED_RULE, ONE_RULE].contains(&f.rule.as_str())
}

/// Holds a table that was read already against the checks of its file, as the window does.
pub fn held(file: &Path, s: &Sheet) -> Option<Result<(PathBuf, Vec<Finding>), String>> {
    held_parts(file, s, None).map(|found| found.map(|l| (l.at, l.findings)))
}

/// [`held`], with the notes and the parts: by the column `part`, which a person chose in the window, or else by the one that the checks
/// name. There are no parts when there is neither.
pub fn held_parts(file: &Path, s: &Sheet, part: Option<&str>) -> Option<Result<Looked, String>> {
    held_in(&find_all(file), s, part)
}

/// [`held_parts`] with checks that were read before.
pub fn held_in(found: &Found, s: &Sheet, part: Option<&str>) -> Option<Result<Looked, String>> {
    found.as_ref().map(|found| found.as_ref().map_err(String::clone).map(|(at, all)| {
        let (findings, notes, parts) = match pick(all, &s.table) {
            Some(i) => {
                let (findings, parts) = look(&all[i], &among(all, s), part);
                (findings, hints(&all[i], s), parts.map(|p| Parts { own: part.is_some(), ..p }))
            }
            None => (vec![Finding { column: None, rule: "this table was held against the checks".into(), holds: false, not_checked: true, detail: format!("The checks are for {}, so \"{}\" was not checked.", listed(all.iter().map(|t| &t.sheet)), s.table), rows: vec![] }], vec![], None),
        };
        Looked { at: at.clone(), findings, notes, parts: parts.map(|p| (s.table.clone(), p)).into_iter().collect() }
    }))
}

fn listed<'a>(names: impl Iterator<Item = &'a String>) -> String {
    names.map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")
}

/// The table without the names of the others of its file that a part of the checks is for: those are not reported as left out.
fn among<'a>(all: &[Table], s: &'a Sheet) -> std::borrow::Cow<'a, Sheet> {
    let mut s = std::borrow::Cow::Borrowed(s);
    if s.others.iter().any(|o| all.iter().any(|t| t.sheet == *o)) {
        s.to_mut().others.retain(|o| !all.iter().any(|t| t.sheet == *o));
    }
    s
}

/// The most rows that a finding names for a person. The parts are judged from all of them.
const KEPT: usize = 1000;

/// The findings with the rows that a person is shown, and the parts, judged from every row: by the column `part`, or else by the one that
/// the checks name.
fn look(t: &Table, s: &Sheet, part: Option<&str>) -> (Vec<Finding>, Option<Parts>) {
    let mut all = check_all(t, s);
    let part = part.unwrap_or(t.part.as_str());
    let parts = (!part.trim().is_empty()).then(|| by_part::judge(t, s, part, &all));
    all.iter_mut().for_each(|f| f.rows.truncate(KEPT));
    (all, parts)
}

/// Holds a table against the rules. A table that Entropy changed is not what was measured: what holds is Not checked, with the
/// words that `capability` says, and what is broken stays broken. With `changed = "allowed"`, or with a reason that a person typed
/// ([`Sheet::allowed`]), it is judged, and a line says what was changed and who allowed it.
pub fn check(t: &Table, s: &Sheet) -> Vec<Finding> {
    let mut all = check_all(t, s);
    all.iter_mut().for_each(|f| f.rows.truncate(KEPT));
    all
}

/// [`check`], where a finding names every row that it is about.
fn check_all(t: &Table, s: &Sheet) -> Vec<Finding> {
    let mut all = check_rules(t, s);
    // A file with several tables is never passed on one of them in silence.
    if !s.others.is_empty() {
        let others = listed(s.others.iter());
        all.push(if s.chosen {
            Finding { column: None, rule: ONE_RULE.into(), holds: true, not_checked: false, detail: format!("Checked: \"{0}\". Not checked: {others}. The result is for \"{0}\" only, not for the whole file", s.table), rows: vec![] }
        } else if t.sheet.is_empty() {
            Finding { column: None, rule: "every table of the file was checked".into(), holds: false, not_checked: true, detail: format!("Only \"{}\" was checked, the first one. Not checked: {others}. To choose, write sheet = \"NAME\" under files in the checks, in one [[table]] for each.", s.table), rows: vec![] }
        } else {
            Finding { column: None, rule: NAMED_RULE.into(), holds: true, not_checked: false, detail: format!("Checked: \"{}\". The checks do not ask for {others}", s.table), rows: vec![] }
        });
    }
    if let (Some(c), Some(w)) = (&s.changed, s.changed_words()) {
        if t.changed == "allowed" || !s.allowed.is_empty() {
            let by = if s.allowed.is_empty() { "the checks say changed = \"allowed\"".to_string() } else { format!("--allow-changed was typed, with the reason: {}", s.allowed) };
            all.insert(0, Finding { column: None, rule: CHANGED_RULE.into(), holds: true, not_checked: false, detail: format!("{c}. It is judged because {by}"), rows: vec![] });
        } else {
            for f in all.iter_mut().filter(|f| f.holds) {
                f.holds = false;
                f.not_checked = true;
                f.detail = format!("{w}.");
            }
        }
    }
    all
}

/// The rules of a column that only numbers can keep, in words.
fn on_numbers(name: &str, r: &Rule) -> Vec<String> {
    [
        r.least.map(|a| at_least(name, a)),
        r.most.map(|b| at_most(name, b)),
        r.rises.then(|| only_rises(name)),
        r.gap.map(|g| no_gap(name, g)),
    ].into_iter().flatten().collect()
}

fn check_rules(t: &Table, s: &Sheet) -> Vec<Finding> {
    let mut out = vec![];
    let mut out_of_reach = vec![];
    let mut unsettled = vec![];
    let mut say = |column: Option<&str>, rule: String, rows: Vec<usize>, detail: String, holds: bool| out.push(Finding { column: column.map(String::from), rule, holds, not_checked: false, detail, rows });
    if t.rows > 0 {
        say(None, format!("at least {} rows", t.rows), vec![], if s.rows < t.rows { format!("The table has {}.", s.rows) } else { String::new() }, s.rows >= t.rows);
    }
    if t.only {
        let named: Vec<usize> = t.column.keys().filter_map(|k| column_of(s, k).ok().flatten()).collect();
        let more: Vec<&str> = s.columns.iter().enumerate().filter(|(i, _)| !named.contains(i)).map(|(_, c)| c.name.as_str()).collect();
        say(None, "no extra columns".into(), vec![], if more.is_empty() { String::new() } else { format!("Extra: {}.", more.join(", ")) }, more.is_empty());
    }
    let mut ruled: BTreeMap<usize, Vec<&String>> = BTreeMap::new();
    for (key, r) in &t.column {
        let at = match column_of(s, key) {
            Ok(Some(at)) => at,
            Ok(None) => {
                if !r.optional {
                    say(Some(key), format!("column {key} exists"), vec![], format!("The column is missing.{}", like(s, key)), false);
                }
                continue;
            }
            Err(why) => {
                out_of_reach.push(Finding { column: Some(key.clone()), rule: format!("which column is {key}"), holds: false, not_checked: true, rows: vec![], detail: format!("{why}.") });
                continue;
            }
        };
        ruled.entry(at).or_default().push(key);
        let c = &s.columns[at];
        let name = &c.name;
        // A name that stands twice would pick one of two columns and leave the other unlooked at.
        if let Some(why) = s.clash(at) {
            out_of_reach.push(Finding { column: Some(name.clone()), rule: format!("which column is {name}"), holds: false, not_checked: true, rows: vec![], detail: format!("{why}.") });
            continue;
        }
        // These are judged by their own commands and charts. A check of the table says so: it never passes over them.
        let elsewhere = [
            r.target.map(|v| (format!("{name} is on target {}", short(v)), "Mean on target (entropy mean)")),
            r.fit_r2.map(|v| (format!("a fit of {name} has R² of at least {}", short(v)), "a fit (entropy fitcheck)")),
            r.fit_residual.map(|v| (format!("a fit of {name} leaves no more than {}", short(v)), "a fit (entropy fitcheck)")),
        ];
        for (rule, by) in elsewhere.into_iter().flatten() {
            out_of_reach.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, rows: vec![], detail: format!("This is judged by {by}, not by the checks of the table.") });
        }
        let written = s.kept.get(name);
        let shown = |i: usize| as_compared(s, c, i);
        let text = |i: usize| { let x = shown(i); if x.is_empty() { "nothing".to_string() } else { x } };
        // In a column of words, NA, null and the like are blank cells, unless the checks list the word in one_of.
        let none = |i: usize| { let x = c.text(i); x.is_empty() || matches!(c.cells, Cells::Words { .. }) && crate::sheet::nothing(&x) && !r.one_of.contains(&x) };
        let na = |i: usize| matches!(c.cells, Cells::Words { .. }) && c.text(i) == "NA" && none(i);
        let emptiness = |e: f64| empty_rule(name, e, s.rows, (0..s.rows).filter(|i| none(*i) && !na(*i)).collect(), (0..s.rows).filter(|i| na(*i)).collect());
        let numbers = c.numbers();
        let (want_number, want_text) = (r.kind == "number" || r.least.is_some() || r.most.is_some() || r.rises || r.gap.is_some(), r.kind == "text");
        // A column with nothing in it: a rule on its values has nothing to hold against, so it is Not checked, and never a
        // pass. Whether it may be blank, and its unit, are still judged.
        if (0..s.rows).all(none) {
            if let Some(u) = &r.unit {
                let f = unit_rule(s, c, u);
                if f.not_checked { out_of_reach.push(f) } else { say(Some(name), f.rule, f.rows, f.detail, f.holds) }
            }
            let why = if s.rows == 0 { "The table has no rows, so this was not checked.".to_string() } else { format!("{name} is blank in every row, so this was not checked.") };
            let mut open = |rule: String| out_of_reach.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: why.clone(), rows: vec![] });
            if want_number || want_text {
                open(format!("{name} contains {}", if want_number { "numbers" } else { "text" }));
            }
            on_numbers(name, r).into_iter().for_each(&mut open);
            if !r.one_of.is_empty() {
                open(format!("{name} is one of {}", r.one_of.join(", ")));
            }
            if r.unique {
                open(no_duplicates(name));
            }
            if let Some(e) = r.empty.filter(|_| s.rows > 0) {
                let f = emptiness(e);
                if f.not_checked { out_of_reach.push(f) } else { say(Some(name), f.rule, f.rows, f.detail, f.holds) }
            } else if r.empty.is_some() {
                open(how_empty(name, r.empty.unwrap_or(0.)));
            }
            if *r == (Rule { optional: r.optional, ..Rule::default() }) {
                // Only asked to be there. It is, and that is all that was asked.
                say(Some(name), format!("column {name} exists"), vec![], String::new(), true);
            }
            continue;
        }
        if want_number || want_text {
            let ok = want_number == numbers.is_some();
            say(Some(name), format!("{name} contains {}", if want_number { "numbers" } else { "text" }), vec![], if ok { String::new() } else if want_number { "It contains text.".into() } else { "It contains only numbers.".into() }, ok);
            if !ok {
                continue;
            }
            if r.kind == "number" {
                say(Some(name), only_numbers(name), no_numbers(s, c), if c.odd == 0 { String::new() } else { format!("{}.", if c.odd == 1 { "1 cell is not a number".to_string() } else { format!("{} cells are not numbers", c.odd) }) }, c.odd == 0);
            }
        }
        if let Some(u) = &r.unit {
            let f = unit_rule(s, c, u);
            if f.not_checked { out_of_reach.push(f) } else { say(Some(name), f.rule, f.rows, f.detail, f.holds) }
        }
        // Numbers that may be a thousand times as large pass and fail nothing.
        let doubt = s.doubt_words(&[name]);
        let other = s.other_way.get(&c.name).copied();
        // `sure` are the rows that break the rule whichever way they are read: 3,451 is over 3.45 as 3.451 and as 3451.
        // `told` is what is said of `bad`, where that is more than a row and its value.
        let mut rows = |rule: String, bad: Vec<usize>, sure: Vec<usize>, told: Option<String>| {
            if doubt.is_some() && !sure.is_empty() {
                let d = format!("{} It breaks the limit with the comma or point as the decimal sign, and also with it as a sign that groups the digits.", many(&sure, sure.len(), text));
                say(Some(name), rule, sure, d, false);
                return;
            }
            if let Some(why) = &doubt {
                unsettled.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: format!("{why}."), rows: vec![] });
                return;
            }
            let d = told.unwrap_or_else(|| many(&bad, bad.len(), text));
            let ok = bad.is_empty();
            say(Some(name), rule, bad, d, ok)
        };
        // Rows in uA and rows in mA under one limit: not one of the rules on the numbers says anything.
        // The same for a limit that may be in % or not. The unit in the name of a rule is the unit of its limits.
        let mixed = numbers.and_then(|_| s.mixed_units(c).or_else(|| percent_unsaid(s, r, c).filter(|_| unit_apart(key).1.is_empty())));
        if let Some(why) = &mixed {
            out_of_reach.extend(on_numbers(name, r).into_iter().map(|rule| Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: format!("{why}."), rows: vec![] }));
        }
        if let Some(v) = numbers.filter(|_| mixed.is_none()) {
            let whole = s.whole_numbers(c);
            let apart = |a: usize, b: usize| step(whole.as_ref(), v, a, b);
            let find = |f: &dyn Fn(f64) -> bool| v.iter().enumerate().filter(|x| f(*x.1)).map(|x| x.0).collect::<Vec<_>>();
            // A little of room on both sides, so that a number on its limit is not beyond it by the rounding of the product.
            let both = |f: &dyn Fn(f64) -> bool| other.map_or(vec![], |k| find(&|x| f(x) && f(x * k * (1. - 1e-12)) && f(x * k * (1. + 1e-12))));
            if let Some(a) = r.least {
                rows(at_least(name, a), find(&|x| x < a), both(&|x| x < a), None);
            }
            if let Some(b) = r.most {
                rows(at_most(name, b), find(&|x| x > b), both(&|x| x > b), None);
            }
            // Beside each other are those that have a value. What lies between them is empty.
            let there: Vec<(usize, f64)> = v.iter().copied().enumerate().filter(|x| x.1.is_finite()).collect();
            if r.rises {
                rows(only_rises(name), there.windows(2).filter(|w| if whole.is_some() { apart(w[0].0, w[1].0) <= 0. } else { w[1].1 <= w[0].1 }).map(|w| w[1].0).collect(), vec![], None);
            }
            if let Some(g) = r.gap {
                // A little more than the gap is the rounding of the file.
                let over: Vec<Step> = there.windows(2).map(|w| Step { from: w[0].0, to: w[1].0, size: apart(w[0].0, w[1].0).abs() }).filter(|s| s.size > g * (1. + 1e-9)).collect();
                rows(no_gap(name, g), over.iter().map(|s| s.to).collect(), vec![], Some(gap_words(&over, &c.unit, text)));
            }
            // A number that was rounded onto its limit may be past it.
            if whole.is_some() && (r.least.is_some() || r.most.is_some()) {
                let on: Vec<usize> = v.iter().enumerate().filter(|(i, x)| (r.least == Some(**x) || r.most == Some(**x)) && { let t = shown(*i); let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { t.as_str() }; t != x.to_string() }).map(|x| x.0).collect();
                if !on.is_empty() {
                    out_of_reach.push(Finding { column: Some(name.clone()), rule: format!("every cell of {name} was held against its limits"), holds: false, not_checked: true, detail: format!("{} {} more digits than a limit holds and lies on it, so it is not known on which side. The first is row {}.", on.len(), if on.len() == 1 { "cell has" } else { "cells have" }, on[0] + 1), rows: on });
                }
            }
            // A cell such as OVLD, >40 or inf is no number, and no limit was held against it: those limits passed only for
            // the cells that are numbers. What the cells say is not known here, so it is Not checked, never a pass.
            if c.odd > 0 && (r.least.is_some() || r.most.is_some() || r.rises || r.gap.is_some()) {
                let n = c.odd;
                out_of_reach.push(Finding { column: Some(name.clone()), rule: format!("every cell of {name} was held against its limits"), holds: false, not_checked: true, rows: no_numbers(s, c), detail: format!("{n} {} of {name} {} not {}, so {} not held against the limits.", if n == 1 { "cell" } else { "cells" }, if n == 1 { "is" } else { "are" }, if n == 1 { "a number" } else { "numbers" }, if n == 1 { "it was" } else { "they were" }) });
            }
        }
        // A blank cell was held against no limit. How much may be empty is for the checks to say: `empty = 100` allows any.
        if r.empty.is_none() && limited(c, r) {
            // Of a column of numbers `text` is empty for a cell that is no number too, and those are named above.
            let blank: Vec<usize> = (0..s.rows).filter(|i| none(*i)).collect();
            let n = blank.len().saturating_sub(if numbers.is_some() { c.odd } else { 0 });
            if n > 0 {
                out_of_reach.push(Finding { column: Some(name.clone()), rule: format!("every row of {name} has a value"), holds: false, not_checked: true, detail: format!("{n} {} of {name} {} empty, so {} not held against the limits. If that is allowed, write how much in the checks: empty = {}.", if n == 1 { "cell" } else { "cells" }, if n == 1 { "is" } else { "are" }, if n == 1 { "it was" } else { "they were" }, (100. * n as f64 / s.rows as f64).ceil()), rows: blank });
            }
        }
        // A cell that is no number in a column of numbers has no number, and is still not empty.
        let absent = |i: usize| none(i) && !written.is_some_and(|k| k.contains_key(&i));
        if !r.one_of.is_empty() {
            let rule = format!("{name} is one of {}", r.one_of.join(", "));
            // Among versions 2.0 is 2 as well, and 1.10 is not 1.1.
            let whole = |i: usize| c.numbers().is_some_and(|v| v[i].is_finite() && v[i].fract() == 0.) && s.versions.contains(name) && r.one_of.contains(&c.text(i));
            let bad: Vec<usize> = (0..s.rows).filter(|i| !absent(*i) && !r.one_of.contains(&shown(*i)) && !whole(*i)).collect();
            let unsure: Vec<usize> = (0..s.rows).filter(|i| na(*i)).collect();
            if bad.is_empty() && !unsure.is_empty() {
                out_of_reach.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: format!("{NA}. If it is a value, list it in one_of; if not, leave the cell blank."), rows: unsure });
            } else {
                rows(rule, bad, vec![], None);
            }
        }
        if r.unique {
            let rule = no_duplicates(name);
            if let Some(detail) = s.merged(c) {
                out_of_reach.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: format!("{detail}."), rows: vec![] });
            } else {
                let mut seen: HashMap<String, usize> = HashMap::new();
                let bad: Vec<usize> = (0..s.rows).filter(|i| !absent(*i) && seen.insert(shown(*i), *i).is_some()).collect();
                let unsure: Vec<usize> = (0..s.rows).filter(|i| na(*i)).collect();
                if bad.is_empty() && unsure.len() > 1 {
                    out_of_reach.push(Finding { column: Some(name.clone()), rule, holds: false, not_checked: true, detail: format!("{NA}, and {} cells say it.", unsure.len()), rows: unsure });
                } else {
                    rows(rule, bad, vec![], None);
                }
            }
        }
        if let Some(e) = r.empty {
            let f = emptiness(e);
            if f.not_checked { out_of_reach.push(f) } else { say(Some(name), f.rule, f.rows, f.detail, f.holds) }
        }
    }
    for (at, keys) in ruled.iter().filter(|x| x.1.len() > 1) {
        let name = &s.columns[*at].name;
        out_of_reach.push(Finding { column: Some(name.clone()), rule: format!("which rule is for {name}"), holds: false, not_checked: true, rows: vec![], detail: format!("{}.", two_rules(name, keys.iter().copied())) });
    }
    // Lines that were not read were not checked: the checks above say nothing about them.
    if s.skipped > 0 {
        let n = s.skipped;
        out.push(Finding { column: None, rule: "every line of the file was read".into(), holds: false, not_checked: true, rows: vec![], detail: format!("{n} {} a different number of cells than the names ({}) and {} not read, so {} not checked. The first is line {}.", if n == 1 { "line has" } else { "lines have" }, "a cell with a line break inside counts too", if n == 1 { "was" } else { "were" }, if n == 1 { "it was" } else { "they were" }, s.first_skipped) });
    }
    // A file that ends inside a number looks whole: what stands in its last cell is not vouched for.
    if let Some((col, row)) = &s.torn {
        out.push(Finding { column: Some(col.clone()), rule: format!("the last number of {col} is whole"), holds: false, not_checked: true, rows: vec![row - 1], detail: format!("The file ends right after the number in row {row}, with no line end, so it may be cut and was not checked. To fix it, add a line end at the end of the file, or export it again.") });
    }
    // The reader of lists takes a cut or damaged table, and says what it saw of it.
    if !s.damage.is_empty() {
        out.push(Finding { column: None, rule: "the file is whole".into(), holds: false, not_checked: true, rows: vec![], detail: format!("The file may not be whole, so these checks may not cover all of it. {}", s.damage.join(" ")) });
    }
    // Rows past the most that is read were not read, and a bad value there would not be seen.
    if s.cut {
        out.push(Finding { column: None, rule: "every row of the table was read".into(), holds: false, not_checked: true, rows: vec![], detail: format!("Only the first {} rows were read, so the rows after them were not checked.", s.rows) });
    }
    out.append(&mut unsettled);
    out.append(&mut out_of_reach);
    // Nothing was looked at. A column that is only named is asked to be there; with not even that, it is no pass.
    if out.is_empty() {
        for (name, r) in &t.column {
            if matches!(column_of(s, name), Ok(Some(_))) && *r == (Rule { optional: r.optional, ..Rule::default() }) {
                out.push(Finding { column: Some(name.clone()), rule: format!("column {name} exists"), holds: true, not_checked: false, detail: String::new(), rows: vec![] });
            }
        }
    }
    if out.is_empty() {
        out.push(Finding { column: None, rule: "something was checked".into(), holds: false, not_checked: true, rows: vec![], detail: "checks.toml asks nothing of this table that could be looked at.".into() });
    }
    out
}

/// What a pass does not speak of: the table is sorted by its first column, or by its time, with a step far larger than the usual
/// one, and no gap rule asks for it. Before it, that the limits were learned, and behind it the serials that are listed twice or are not
/// there (see listed.rs). It is said beside the result and changes none.
pub fn hints(t: &Table, s: &Sheet) -> Vec<String> {
    let mut said: Vec<String> = t.learned.then(|| LEARNED.to_string()).into_iter().collect();
    let listed = crate::listed::look(t, s);
    // The numbers that are missing in a run of serials are named there, so the hole in the same column is not said once more.
    said.extend(holes(t, s, listed.as_ref().filter(|l| l.missing).map(|l| l.column)));
    said.extend(listed.map(|l| l.note));
    said
}

/// Said with every result of limits that `--learn` wrote, until a person takes `learned = true` out of the checks.
pub const LEARNED: &str = "These limits were made from a table and not typed by a person.";

fn holes(t: &Table, s: &Sheet, but: Option<usize>) -> Vec<String> {
    if !t.column.values().any(|r| r.least.is_some() || r.most.is_some()) {
        return vec![];
    }
    let mut at: Vec<usize> = std::iter::once(0).chain(s.along()).collect();
    at.dedup();
    at.into_iter().filter(|i| Some(*i) != but).filter_map(|i| hint(t, s, i)).collect()
}

fn hint(t: &Table, s: &Sheet, at: usize) -> Option<String> {
    let c = s.columns.get(at)?;
    // A rule that is there is the one to add to, by the name that it has.
    let rule = t.column.iter().find(|(key, _)| speaks_of(key, &c.name));
    if s.clash(at).is_some() || rule.is_some_and(|(_, r)| r.gap.is_some()) {
        return None;
    }
    let h = crate::sweep::holes(c.numbers()?)?;
    let usual = if h.ratio { format!("{} %", short((h.usual * 1e4).round() / 100.)) } else if c.unit.is_empty() { short(h.usual) } else { format!("{} {}", short(h.usual), c.unit) };
    let largest = h.largest.words(&c.unit, |i| c.text(i));
    let found = if h.count == 1 { format!("1 step is far larger than the usual {usual}: {largest}") } else { format!("{} steps are far larger than the usual {usual}. The largest is {largest}", h.count) };
    let add = match h.allow {
        Some(g) => format!("To check it, add gap = {g} under [table.column.{}] in checks.toml", toml_key(rule.map_or(&c.name, |r| r.0))),
        None => "One gap rule cannot check it, because steps without a hole are as large. Write how many rows the table must have under files in checks.toml: rows = NUMBER".to_string(),
    };
    Some(format!("No gap rule was given, so this says nothing about holes in {}. {found}. {add}.", c.name))
}

/// "All 9 checks passed", "2 of 9 checks failed, 1 not checked", "Not everything was checked: 8 of 9 checks passed, 1 not
/// checked". What was not checked never counts as passed, and a [`note`] is no check.
pub fn sum(all: &[Finding]) -> String {
    let all: Vec<&Finding> = all.iter().filter(|f| !note(f)).collect();
    let (good, open) = (all.iter().filter(|f| f.holds).count(), all.iter().filter(|f| f.not_checked).count());
    let failed = all.len() - good - open;
    let rest = if open > 0 { format!(", {open} not checked") } else { String::new() };
    match (failed, open) {
        (0, 0) => format!("All {good} checks passed"),
        (0, _) => format!("Not everything was checked: {good} of {} checks passed{rest}", all.len()),
        _ => format!("{failed} of {} checks failed{rest}", all.len()),
    }
}

/// A round number at or beyond a value: 2 digits are enough for a limit.
pub(crate) fn beyond(v: f64, up: bool) -> f64 {
    if v == 0. || !v.is_finite() {
        return 0.;
    }
    let ten = 10f64.powf(v.abs().log10().floor() - 1.);
    let k = v / ten;
    let r = if up { (k - 1e-9).ceil() } else { (k + 1e-9).floor() } * ten;
    // Powers of ten below one leave digits behind.
    format!("{r:.12e}").parse().unwrap_or(r)
}

/// A name as TOML has it behind `[table.column.`: with quotes where it needs them.
pub(crate) fn toml_key(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) { s.to_string() } else { toml::Value::String(s.into()).to_string() }
}

/// Checks to begin with, from a table that a person takes for good. They are a little wider than what it holds, and a
/// person should read them: a table says what was, and not what may be.
pub fn learn(files: &str, s: &Sheet) -> String {
    let q = |s: &str| toml::Value::String(s.into()).to_string();
    let n = |v: f64| if v == v.trunc() && v.abs() < 1e15 { format!("{v:.0}") } else { format!("{v}") };
    let mut o = format!("# Checks for these tables. Entropy runs them when a table is opened. So does: entropy check FILE\n# The limits come from one table, a little wider. Review them.\n# When you have typed the limits of the drawing, take out the line learned = true.\n\n[[table]]\nfiles = {}\nrows = 1\nlearned = true\n", q(files));
    if !s.others.is_empty() {
        o = o.replacen("\nrows = 1\n", &format!("\nsheet = {}\nrows = 1\n", q(&s.table)), 1);
    }
    let along = s.along();
    let mut seen: Vec<&str> = vec![];
    for (i, c) in s.columns.iter().enumerate() {
        // Two of one name cannot both be named in the file.
        if seen.contains(&c.name.as_str()) || c.name.is_empty() {
            continue;
        }
        seen.push(&c.name);
        o += &format!("\n[table.column.{}]\n", toml_key(&c.name));
        if !c.unit.is_empty() {
            o += &format!("unit = {}\n", q(&c.unit));
        }
        let empty = (0..s.rows).filter(|i| { let x = c.text(*i); x.is_empty() || matches!(c.cells, Cells::Words { .. }) && crate::sheet::nothing(&x) }).count();
        match &c.cells {
            Cells::Numbers(v) => {
                if c.odd == 0 {
                    o += "kind = \"number\"\n";
                }
                let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
                let (a, b) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
                if v.len() < 2 {
                    // One value says nothing about its limits.
                } else if along == Some(i) && v.windows(2).all(|w| w[1] > w[0]) {
                    let mut d: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
                    d.sort_unstable_by(f64::total_cmp);
                    let (middle, most) = (d[d.len() / 2], d[d.len() - 1]);
                    o += &format!("rises = true\ngap = {}\n", n(beyond((middle * 10.).max(most), true)));
                } else {
                    // A tenth of the range on each side. What is never below zero has zero for its end.
                    let room = (b - a).max(b.abs().max(a.abs()) * 0.01) * 0.1;
                    let least = if a >= 0. && a - room < 0. { 0. } else { beyond(a - room, false) };
                    let most = if b <= 0. && b + room > 0. { 0. } else { beyond(b + room, true) };
                    o += &format!("least = {}\nmost = {}\n", n(least), n(most));
                }
            }
            Cells::Words { .. } => {
                let mut words: Vec<String> = vec![];
                for i in 0..s.rows {
                    let x = c.text(i);
                    if !x.is_empty() && !words.contains(&x) {
                        words.push(x);
                        if words.len() > 12 {
                            break;
                        }
                    }
                }
                words.sort();
                // A few words in many rows are a list. Each word once is a name.
                if words.len() <= 12 && s.rows >= words.len() * 4 && !words.is_empty() {
                    o += &format!("one_of = [{}]\n", words.iter().map(|w| q(w)).collect::<Vec<_>>().join(", "));
                } else {
                    o += "kind = \"text\"\n";
                }
            }
        }
        if s.rows > 0 {
            o += &format!("empty = {}\n", if empty == 0 { "0".into() } else { n(beyond(100. * empty as f64 / s.rows as f64 * 1.5, true).min(100.)) });
        }
    }
    o
}

/// No checks were found for what a person named. The checks speak of files, so a folder gets its own sentence.
fn none_for(f: &Path) -> String {
    if f.is_dir() { format!("{} is a folder. Name the files in it that you want checked", f.display()) } else { format!("no {FILE} has checks for {}", f.display()) }
}

/// Looks at a file as a pipeline and the command line do: its checks, and what they come to.
pub fn file(f: &Path, read: impl Fn(&Path) -> Result<Sheet, String>) -> Result<(PathBuf, Vec<Finding>), String> {
    file_said(f, read).map(|(at, all, _)| (at, all))
}

/// [`file`], and beside the findings what they do not speak of: see [`hints`].
pub fn file_said(f: &Path, read: impl Fn(&Path) -> Result<Sheet, String>) -> Result<(PathBuf, Vec<Finding>, Vec<String>), String> {
    file_looked(f, read).map(|l| (l.at, l.findings, l.notes))
}

/// What came out of the checks of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Looked {
    /// The file of checks.
    pub at: PathBuf,
    pub findings: Vec<Finding>,
    /// What the findings do not speak of: see [`hints`].
    pub notes: Vec<String>,
    /// The parts of each table whose checks name a part column, with the name of the table. The name is empty for a file that holds one table.
    pub parts: Vec<(String, Parts)>,
}

/// [`file_said`], with the parts.
pub fn file_looked(f: &Path, read: impl Fn(&Path) -> Result<Sheet, String>) -> Result<Looked, String> {
    let (at, tables) = find_all(f).ok_or_else(|| none_for(f))??;
    let (mut all, mut said, mut parts) = (vec![], vec![], vec![]);
    for (i, t) in tables.iter().enumerate() {
        let s = if t.sheet.is_empty() { read(f) } else { read_table(f, &t.sheet) }.map_err(|e| format!("{}: {e}", f.display()))?;
        // The first table has checks of its own by name: those count for it, and not the ones that name none.
        if pick(&tables, &s.table) != Some(i) {
            continue;
        }
        let (mut found, by_part) = look(t, &among(&tables, &s), None);
        parts.extend(by_part.map(|p| (s.table.clone(), p)));
        where_missing(f, &s, &mut found);
        if tables.len() > 1 && !s.table.is_empty() {
            found.iter_mut().filter(|x| !note(x)).for_each(|x| x.rule = format!("{}: {}", s.table, x.rule));
        }
        all.append(&mut found);
        said.extend(hints(t, &s).into_iter().map(|h| if tables.len() > 1 && !s.table.is_empty() { format!("{}: {h}", s.table) } else { h }));
    }
    Ok(Looked { at, findings: all, notes: said, parts })
}

/// [`file_looked`] for one sheet of a workbook or table of a database that a person named: the checks that name it, or else those that
/// name none.
pub fn sheet_looked(f: &Path, sheet: &str) -> Result<Looked, String> {
    let (at, tables) = find_all(f).ok_or_else(|| none_for(f))??;
    let mut s = read_table(f, sheet).map_err(|e| format!("{}: {e}", f.display()))?;
    let Some(i) = pick(&tables, sheet) else { return Err(format!("{} has checks for {} and none for \"{sheet}\"", at.display(), listed(tables.iter().map(|t| &t.sheet)))) };
    s.chosen = true;
    let (mut found, parts) = look(&tables[i], &s, None);
    where_missing(f, &s, &mut found);
    let mut said = hints(&tables[i], &s);
    let rest: Vec<&String> = tables.iter().map(|t| &t.sheet).filter(|n| !n.is_empty() && *n != sheet).collect();
    if !rest.is_empty() {
        said.push(format!("{FILE} also has checks for {}. They were not run.", listed(rest.into_iter())));
    }
    Ok(Looked { at, findings: found, notes: said, parts: parts.map(|p| (s.table.clone(), p)).into_iter().collect() })
}

/// The other sheets or tables of the file that have a column.
pub fn sheets_with(f: &Path, s: &Sheet, column: &str) -> Vec<String> {
    let has = |t: &Sheet| !matches!(column_of(t, column), Ok(None)) || !matches!(t.column(column), Ok(None));
    if s.others.is_empty() {
        return vec![];
    }
    if matches!(f.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str(), "xlsx" | "xlsm") {
        let Ok(b) = crate::workbook::Book::open(f) else { return vec![] };
        return b.pages.iter().filter(|p| s.others.contains(&p.name) && !p.rows.is_empty() && has(&crate::lists::table(p))).map(|p| p.name.clone()).collect();
    }
    s.others.iter().take(50).filter(|o| read_table(f, o).is_ok_and(|t| has(&t))).cloned().collect()
}

/// A missing column of a file with several sheets is often in one of the others.
fn where_missing(f: &Path, s: &Sheet, found: &mut [Finding]) {
    for x in found.iter_mut().filter(|x| !x.holds && !x.not_checked) {
        let Some(c) = x.column.as_ref().filter(|c| x.rule == format!("column {c} exists")) else { continue };
        let on = sheets_with(f, s, c);
        if !on.is_empty() {
            x.detail += &format!(" It is in {}. To check that one, write sheet = \"NAME\" under files in the checks.", listed(on.iter()));
        }
    }
}

/// For those who only want to know what does not hold.
pub fn told(all: &[Finding]) -> String {
    all.iter().filter(|f| !f.holds).map(|f| format!("{}: {}. {}", f.rule, if f.not_checked { "not checked" } else { "no" }, f.detail)).collect::<Vec<_>>().join("\n")
}

/// [`read`], and also a text table of words alone, such as serials and results. It is read strictly: a cut or ragged
/// file is refused, a blank is a blank, and Entropy's note that it changed the table is kept.
pub fn read_words(f: &Path) -> Result<Sheet, String> {
    read_words_in(f, "")
}

/// [`read_words`] for the sheet or table with the name `want`. Empty: the first one.
pub fn read_words_in(f: &Path, want: &str) -> Result<Sheet, String> {
    let why = match read_table(f, want) {
        Err(e) if e.contains("no table with numbers") => e,
        other => return other,
    };
    let bytes = quarter_report::read_file(f, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    let mut raw = crate::tidy::Raw::read(&bytes)?;
    if let Some(t) = raw.torn() {
        return Err(t);
    }
    // Excel saves the empty rows that it formatted below a table as lines of separators. They are no rows, as in a table with numbers.
    let below = lines_below(&bytes, raw.delim);
    raw.rows.truncate(raw.rows.len().saturating_sub(below.len()));
    if raw.rows.is_empty() {
        return Err(why);
    }
    let (mut blanks, mut places) = (HashMap::new(), HashMap::new());
    let whole = crate::sheet::keep_whole(&raw.names);
    let columns = raw.names.iter().enumerate().map(|(i, full)| {
        let (mut name, mut unit) = (full.clone(), String::new());
        if let Some(at) = full.rfind(['(', '[']).filter(|at| *at > 0 && !whole[i] && full.ends_with([')', ']'])) {
            unit = full[at + 1..full.len() - 1].trim().to_string();
            name = full[..at].trim().to_string();
        }
        // A code with a leading zero (007) or more digits than a number holds is a name: it is kept as it is written.
        let code = raw.rows.iter().any(|r| {
            let t = r[i].trim();
            let digits = !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
            digits && (t.len() > 15 || t.len() > 1 && t.starts_with('0'))
        });
        let numbers: Option<Vec<f64>> = raw.rows.iter().map(|r| match crate::tidy::cell(&r[i]) {
            crate::tidy::Cell::Number(x) => Some(x),
            crate::tidy::Cell::Missing => Some(f64::NAN),
            _ => None,
        }).collect();
        // Also of a column of words, where such a cell becomes an empty one.
        crate::sheet::keep_marks(&mut blanks, &name, raw.rows.iter().map(|r| crate::sheet::mark_or_none(crate::sheet::clean(&r[i]))).collect());
        let cells = match numbers.filter(|v| !code && v.iter().any(|x| x.is_finite())) {
            Some(v) => {
                // Where a cell ends with a zero after its decimals (1.10), as in a table with measured numbers.
                let written: Vec<(u8, bool)> = raw.rows.iter().map(|r| decimals_of(crate::sheet::clean(&r[i]))).collect();
                if written.iter().any(|w| w.1) {
                    places.insert(name.clone(), written.into_iter().map(|w| w.0).collect());
                }
                Cells::Numbers(v)
            }
            None => {
                let mut words = vec![String::new()];
                let rows = raw.rows.iter().map(|r| {
                    // NA, null, None, - and the like are blank cells, not words.
                    let w = if crate::sheet::nothing(r[i].trim()) { "" } else { r[i].trim() };
                    words.iter().position(|x| x == w).unwrap_or_else(|| {
                        words.push(w.to_string());
                        words.len() - 1
                    }) as u32
                }).collect();
                Cells::Words { rows, words }
            }
        };
        Column { name, unit, cells, odd: 0, dates: false }
    }).collect();
    let changed: Vec<&str> = raw.history.iter().filter_map(|l| l.strip_prefix(crate::tidy::CHANGED)).map(str::trim).collect();
    let mut s = Sheet { columns, rows: raw.rows.len(), changed: (!changed.is_empty()).then(|| changed.join(" Then: ")), blanks, places, empty_lines: below, ..Sheet::default() };
    s.note_versions();
    Ok(s)
}

/// How many decimals a cell has, see [`Sheet::places`], and whether the last of them is a zero.
fn decimals_of(cell: &str) -> (u8, bool) {
    use crate::sheet::{NO_PLACES, Reading, places, reading};
    match reading(cell) {
        Reading::Plain(_) => (0, false),
        Reading::Settled(_, dec) => { let n = places(cell, dec); (n, n != NO_PLACES && n > 0 && cell.ends_with('0')) }
        _ => (NO_PLACES, false),
    }
}

/// The lines below the last row of a text table that have separators and nothing else, counted from the top of the file.
fn lines_below(bytes: &[u8], delim: char) -> Vec<usize> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut below = vec![];
    for (i, l) in lines.iter().enumerate().rev().filter(|(_, l)| !l.trim().is_empty() || l.contains(delim)) {
        if !l.contains(delim) || !l.split(delim).all(|c| c.is_empty() || c == "\"\"") {
            break;
        }
        below.push(i + 1);
    }
    below.reverse();
    below
}

/// The other sheets of a workbook that hold something, or that could not be read, also the hidden ones.
pub fn other_sheets(b: &crate::workbook::Book, but: &str) -> Vec<String> {
    b.pages.iter().filter(|p| p.name != but && (!p.rows.is_empty() || p.refused.is_some())).map(|p| p.name.clone()).collect()
}

/// A sheet of a workbook by its name, or the first visible one, as the window shows it and holds its checks against it.
fn workbook_sheet(f: &Path, want: &str) -> Result<Sheet, String> {
    let b = crate::workbook::Book::open(f)?;
    let p = if want.is_empty() {
        b.pages.iter().find(|p| !p.hidden && !p.rows.is_empty()).ok_or("the workbook has no visible sheet with data")?
    } else {
        b.pages.iter().find(|p| p.name == want && !p.rows.is_empty()).ok_or_else(|| format!("the workbook has no sheet \"{want}\" with data. Its sheets are {}", listed(other_sheets(&b, "").iter())))?
    };
    let mut s = crate::lists::table(p);
    s.table.clone_from(&p.name);
    s.others = other_sheets(&b, &p.name);
    say_missing(&mut s, &b, p);
    Ok(s)
}

/// Writes into the table of a sheet what is missing from it and from its workbook. The window and the command line both take it from here, so
/// that one file has one answer. A sheet that holds only a chart takes nothing from a table, so it is a note.
pub fn say_missing(s: &mut Sheet, b: &crate::workbook::Book, p: &crate::workbook::Page) {
    use crate::workbook::NO_LIST;
    s.damage.clone_from(&b.damage);
    s.damage.extend(b.missing.iter().filter(|m| !b.damage.contains(m) && !m.ends_with(NO_LIST)).cloned());
    if p.unsaved > 0 {
        s.damage.push(format!("{} formulas have no usable saved result, so their cells were not read.", p.unsaved));
    }
    s.notes.extend(b.missing.iter().filter_map(|m| m.strip_suffix(NO_LIST)).map(|name| format!("{name} is a chart or dialog sheet. It has no table.")));
}

/// The table in a file. Text is read here, whatever it is called (.log, .lvm, .asc, .prn), and a workbook by the reader of
/// workbooks. Parquet, JSON lines and SQLite need the SQL engine, where it is built in. The UCI data
/// sets end in .data and are text with spaces: the SQL engine took them for one column of a comma file, the window did not.
pub fn read(f: &Path) -> Result<Sheet, String> {
    read_table(f, "")
}

/// [`read`] for the sheet of a workbook or the table of a SQLite file with the name `want`. Empty: the first one.
pub fn read_table(f: &Path, want: &str) -> Result<Sheet, String> {
    let ext = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if matches!(ext.as_str(), "xlsx" | "xlsm") {
        return workbook_sheet(f, want);
    }
    #[cfg(feature = "sql")]
    let database = quarter_query::db::is_sqlite(f);
    #[cfg(not(feature = "sql"))]
    let database = false;
    if !want.is_empty() && !database {
        return Err(format!("the sheet \"{want}\" was asked for, and only a workbook or a SQLite file has tables with names"));
    }
    #[cfg(feature = "sql")]
    if matches!(ext.as_str(), "parquet" | "pq" | "json" | "jsonl" | "ndjson") || database {
        let l = quarter_query::Lake::new()?;
        let all = l.open(f.to_str().ok_or("the path contains characters that are not supported")?)?;
        let t = if want.is_empty() { all.first().ok_or("the file has no table")? } else { all.iter().find(|t| t.name == want).ok_or_else(|| format!("the file has no table \"{want}\". Its tables are {}", listed(all.iter().map(|t| &t.name))))? };
        let mut s = crate::sheet::whole_table(&l, &t.name, 5_000_000)?;
        if database {
            s.table.clone_from(&t.name);
            s.others = all.iter().filter(|o| o.name != t.name).map(|o| o.name.clone()).collect();
        }
        return Ok(s);
    }
    let bytes = quarter_report::read_file(f, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    // A .data file of mostly words (UCI's adult.data, car.data) is read as the window reads it: as a list, not as measurements.
    match Sheet::read(&bytes) {
        Err(e) if ext == "data" => crate::lists::read_any(&f.file_name().unwrap_or_default().to_string_lossy(), &bytes).map_err(|_| e),
        read => read,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "[[table]]\nfiles = \"flight_*.csv\"\nrows = 4\nonly = true\n[table.column.time_s]\nrises = true\ngap = 0.5\n[table.column.amps]\nleast = 0\nmost = 40\nempty = 20\n[table.column.motor]\none_of = [\"M1\", \"M2\"]\nempty = 0\n[table.column.id]\nunique = true\n[table.column.gone]\noptional = true\n";

    fn sheet(t: &str) -> Sheet {
        Sheet::read(t.as_bytes()).unwrap()
    }

    /// A file that another program holds is worth another try. One that was read and has a mistake is not, until somebody changes it.
    #[test]
    fn checks_that_could_not_be_opened_are_told_from_those_with_a_mistake() {
        let d = std::env::temp_dir().join(format!("entropy-unopened-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("run_1.csv");
        std::fs::write(&f, "a\n1\n").unwrap();
        assert!(!unopened(&None));
        for text in ["[[table]]\nfiles = \"run_*.csv\"\n[table.column.a]\nmost = 5\n".as_bytes(), b"most = = 5\n", b"[[table]]\nfiles = \"\xff\"\n"] {
            std::fs::write(d.join(FILE), text).unwrap();
            let found = find_all(&f);
            assert!(found.is_some() && !unopened(&found), "{:?}", found.map(|r| r.err()));
        }
        std::fs::remove_file(d.join(FILE)).unwrap();
        // A folder of that name cannot be read as a file either.
        std::fs::create_dir(d.join(FILE)).unwrap();
        let found = find_all(&f);
        assert!(unopened(&found), "{:?}", found.map(|r| r.err()));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Only the first of two parts for one table was used, so 95 passed although the second part allows 80.
    #[test]
    fn two_parts_for_one_table_are_refused_and_no_limit_is_dropped() {
        let d = std::env::temp_dir().join(format!("entropy-two-parts-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("run_1.csv");
        std::fs::write(&f, "a,b\n1,95\n2,20\n").unwrap();
        let go = |second: &str| {
            std::fs::write(d.join(FILE), format!("[[table]]\nfiles = \"run_*.csv\"\n[table.column.a]\nleast = 0\n[[table]]\n{second}\n[table.column.b]\nmost = 80\n")).unwrap();
            file(&f, read)
        };
        for second in ["files = \"run_1.csv\"", "files = \"*\""] {
            let e = go(second).unwrap_err();
            assert!(e.contains("two [[table]] parts are for run_1.csv: files = \"run_*.csv\" and"), "{e}");
        }
        // A part for another file, or for a sheet by name, is no second one.
        for second in ["files = \"soak_*.csv\"", "files = \"run_*.csv\"\nsheet = \"Soak\""] {
            std::fs::write(d.join(FILE), format!("[[table]]\nfiles = \"run_*.csv\"\n[table.column.a]\nleast = 0\n[[table]]\n{second}\n[table.column.b]\nmost = 80\n")).unwrap();
            assert!(find_all(&f).unwrap().is_ok(), "{second}");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_table_is_held_against_its_checks() {
        let r = Rules::read(RULES).unwrap();
        let good = sheet("time_s,amps,motor,id\n0,1,M1,a\n0.1,39.9,M2,b\n0.2,3,M1,c\n0.3,,M2,d\n0.4,5,M1,e\n");
        let f = check(&r.tables[0], &good);
        assert!(f.iter().all(|f| f.holds), "{}", told(&f));
        assert_eq!(sum(&f), format!("All {} checks passed", f.len()));
        let bad = sheet("time_s,amps,motor,id,more\n0,-1,M1,a,1\n0.1,52.1,M3,b,1\n0.1,41,,a,1\n9,,M2,d,1\n");
        let f = check(&r.tables[0], &bad);
        let no: Vec<(&str, &str, &[usize])> = f.iter().filter(|f| !f.holds).map(|f| (f.rule.as_str(), f.detail.as_str(), f.rows.as_slice())).collect();
        assert_eq!(no, [
            ("no extra columns", "Extra: more.", &[][..]),
            ("amps ≥ 0", "Row 1 has -1.", &[0]),
            ("amps ≤ 40", "2 rows failed. The first is row 2, with 52.1.", &[1, 2]),
            ("amps is empty in no more than 20 % of the rows", "1 of 4 cells is empty (25 %). The first is row 4.", &[3]),
            ("id has no duplicates", "Row 3 has a.", &[2]),
            ("motor is one of M1, M2", "Row 2 has M3.", &[1]),
            ("motor is never empty", "1 of 4 cells is empty (25 %). The first is row 3.", &[2]),
            ("time_s rises", "Row 3 has 0.1.", &[2]),
            ("time_s has no gap larger than 0.5", "The gap is 8.9, between row 3 (0.1) and row 4 (9).", &[3]),
        ]);
        assert!(sum(&f).starts_with("9 of "));
    }

    #[test]
    fn missing_columns_and_wrong_kinds_are_told() {
        let t = |r: &str, s: &str| told(&check(&Rules::read(&format!("[[table]]\nfiles = \"*\"\n{r}")).unwrap().tables[0], &sheet(s)));
        assert_eq!(t("[table.column.Amps]\nleast = 0\n", "amps\n1\n2\n"), "column Amps exists: no. The column is missing. There is a column named amps.");
        assert_eq!(t("[table.column.amps]\nleast = 0\n", "amps,n\nhigh,1\nlow,2\n"), "amps contains numbers: no. It contains text.");
        assert_eq!(t("[table.column.amps]\nkind = \"text\"\n", "amps\n1\n2\n"), "amps contains text: no. It contains only numbers.");
        assert_eq!(t("rows = 9\n", "amps\n1\n2\n"), "at least 9 rows: no. The table has 2.");
        assert!(t("[table.column.amps]\nunit = \"A\"\n", "amps [mA]\n1\n2\n").contains("The unit is mA."));
    }

    /// A soak log every 10 s: 0 to 4330 is 434 rows, then 5380. The gap is 5380 - 4330 = 1050 s, and not 5380.
    #[test]
    fn the_gap_is_told_and_not_the_time_after_it() {
        let r = |g: &str| Rules::read(&format!("[[table]]\nfiles = \"*\"\n[table.column.Time]\ngap = {g}\n")).unwrap();
        let mut text = "Time (s),amps\n".to_string() + &(0..434).map(|i| format!("{},1\n", i * 10)).collect::<String>() + "5380,1\n5390,1\n";
        let f = check(&r("60").tables[0], &sheet(&text));
        assert_eq!(told(&f), "Time has no gap larger than 60: no. The gap is 1050 s, between row 434 (4330) and row 435 (5380).");
        // The gap itself is allowed, so it holds.
        assert!(check(&r("1050").tables[0], &sheet(&text)).iter().all(|f| f.holds));
        // 5390 to 5500 is 110, row 436 to 437: two gaps, and the first is the larger.
        text += "5500,1\n";
        let f = check(&r("60").tables[0], &sheet(&text));
        assert_eq!(told(&f), "Time has no gap larger than 60: no. 2 gaps are larger. The largest is 1050 s, between row 434 (4330) and row 435 (5380).");
        assert_eq!(f.last().unwrap().rows, [434, 436]);
        // A blank cell between them is passed over: 0 in row 1, 100 in row 3.
        let f = check(&r("60").tables[0], &sheet("Time (s),amps\n0,1\n,1\n100,1\n"));
        assert!(told(&f).contains("The gap is 100 s, between row 1 (0) and row 3 (100)."), "{}", told(&f));
        // Down the scale: 9, 8, 2.
        let f = check(&r("1").tables[0], &sheet("Time (s),amps\n9,1\n8,1\n2,1\n"));
        assert!(told(&f).contains("The gap is 6 s, between row 2 (8) and row 3 (2)."), "{}", told(&f));
    }

    /// The vertical antenna of an emission table: 30, 34 ... 990 MHz, then 1405. The levels are all under the limit, and nothing asked for the rows
    /// between them. The step is 1405 - 990 = 415, between row 241 (30 + 240 x 4 = 990) and row 242.
    #[test]
    fn a_pass_over_a_sweep_with_a_hole_says_so_and_which_line_to_add() {
        let r = |more: &str| Rules::read(&format!("[[table]]\nfiles = \"*\"\n[table.column.level]\nmost = 40\n{more}")).unwrap();
        let rows = |v: &[i32]| "f (MHz),level\n".to_string() + &v.iter().map(|f| format!("{f},30\n")).collect::<String>();
        let sweep: Vec<i32> = (0..=240).map(|i| 30 + 4 * i).chain([1405, 1409, 1413]).collect();
        let (t, s) = (r(""), sheet(&rows(&sweep)));
        assert_eq!(sum(&check(&t.tables[0], &s)), "All 2 checks passed", "the result stays");
        assert_eq!(hints(&t.tables[0], &s), ["No gap rule was given, so this says nothing about holes in f. 1 step is far larger than the usual 4 MHz: 415 MHz, between row 241 (990) and row 242 (1405). To check it, add gap = 4 under [table.column.f] in checks.toml."]);
        // With that line the table does not pass, and there is no more to say.
        let t = r("[table.column.f]\ngap = 4\n");
        assert!(told(&check(&t.tables[0], &s)).contains("The gap is 415 MHz, between row 241 (990) and row 242 (1405)."));
        assert!(hints(&t.tables[0], &s).is_empty());
        // The whole sweep, a table with no limit, and one that is not sorted have nothing to say.
        assert!(hints(&r("").tables[0], &sheet(&rows(&sweep[..241]))).is_empty());
        assert!(hints(&Rules::read("[[table]]\nfiles = \"*\"\nrows = 1\n").unwrap().tables[0], &s).is_empty());
        assert!(hints(&r("").tables[0], &sheet(&rows(&[30, 34, 38, 42, 46, 500, 30]))).is_empty());
        // The time is not the first column: serial, then 0 1 2 3 4 60 s.
        let s = sheet("serial,time (s),level\n7,0,1\n7,1,1\n7,2,1\n7,3,1\n7,4,1\n7,60,1\n");
        let h = hints(&r("").tables[0], &s);
        assert!(h.len() == 1 && h[0].contains("holes in time. 1 step is far larger than the usual 1 s: 56 s, between row 5 (4) and row 6 (60)"), "{h:?}");
    }

    /// Q1 is 81.2 degC in row 2, over 80. The heading of the file is "Q1 (degC)", and the rule may write it with the unit or without.
    #[test]
    fn a_rule_names_a_column_with_or_without_its_unit() {
        let t = |key: &str, more: &str| Rules::read(&format!("[[table]]\nfiles = \"*\"\nonly = true\n[table.column.t]\n[table.column.\"{key}\"]\nmost = 80\n{more}")).unwrap().tables.remove(0);
        let s = sheet("t,Q1 (degC)\n0,79\n1,81.2\n2,80\n");
        for key in ["Q1", "Q1 (degC)", "Q1 [degC]"] {
            assert_eq!(told(&check(&t(key, ""), &s)), "Q1 ≤ 80: no. Row 2 has 81.2.", "{key}");
        }
        // A limit in K says nothing about degC, and one with a unit nothing about a file that gives none.
        assert!(told(&check(&t("Q1 (K)", ""), &s)).contains("column Q1 (K) exists: no. The column is missing. There is a column named Q1 in degC."));
        assert!(told(&check(&t("Q1 (degC)", ""), &sheet("t,Q1\n0,79\n1,80\n"))).contains("There is a column named Q1, and the file gives it no unit."));
        // Two columns that are both Q1 without their units, 79 degC and 353 K: Q1 alone is never the first of them, and the whole heading is clear.
        let two = sheet("t,Q1 (degC),Q1 (K)\n0,79,352\n1,80,353\n");
        let all = check(&t("Q1", ""), &two);
        assert!(all.iter().any(|f| f.not_checked && f.rule == "which column is Q1" && f.detail.contains("Q1 (degC)") && f.detail.contains("Q1 (K)")), "{all:?}");
        assert!(!all.iter().any(|f| f.rule.contains("≤ 80")), "{all:?}");
        let all = check(&t("Q1 (degC)", ""), &two);
        assert!(all.iter().any(|f| f.holds && f.rule == "Q1 (degC) ≤ 80"), "{all:?}");
        assert!(told(&check(&t("Q1 (K)", ""), &two)).contains("Q1 (K) ≤ 80: no. 2 rows failed. The first is row 1, with 352."));
        assert!(told(&check(&t("Q1 (F)", ""), &two)).contains("column Q1 (F) exists: no. The column is missing. The file has \"Q1 (degC)\", \"Q1 (K)\"."), "{}", told(&check(&t("Q1 (F)", ""), &two)));
        // The same heading twice says nothing about which one is meant.
        let same = sheet("t,Q1 (degC),Q1 (degC)\n0,79,352\n1,80,353\n");
        for key in ["Q1", "Q1 (degC)"] {
            let all = check(&t(key, ""), &same);
            assert!(all.iter().any(|f| f.not_checked && f.rule.starts_with("which column is Q1")) && !all.iter().any(|f| f.rule.contains("≤ 80")), "{key}: {all:?}");
        }
        // A reader that leaves the headings as they are, as for Parquet: the whole heading is clear, and Q1 alone is not.
        let mut whole = sheet("t,a,b\n0,79,352\n1,81,353\n");
        whole.columns[1].name = "Q1 (degC)".into();
        whole.columns[2].name = "Q1 (K)".into();
        assert!(told(&check(&t("Q1 (degC)", ""), &whole)).contains("Q1 (degC) ≤ 80: no. Row 2 has 81."));
        assert!(told(&check(&t("Q1", ""), &whole)).contains("which column is Q1: not checked. Without their units 2 columns are called Q1"));
        // Two rules for one column: both are held, and it is no pass.
        let all = check(&t("Q1", "[table.column.\"Q1 (degC)\"]\nmost = 90\n"), &sheet("t,Q1 (degC)\n0,79\n1,80\n"));
        assert!(all.iter().any(|f| f.not_checked && f.rule == "which rule is for Q1") && sum(&all).starts_with("Not everything was checked"), "{all:?}");
    }

    /// The commands that take their limits from the checks ask by the name that the reader gave the column.
    #[test]
    fn the_unit_in_the_name_of_a_rule_is_the_unit_of_its_limits() {
        let t = |r: &str| Rules::read(&format!("[[table]]\nfiles = \"*\"\n{r}")).unwrap().tables.remove(0);
        let r = one_rule(&t("[table.column.\"Q1 (degC)\"]\nmost = 80\n"), "Q1").unwrap().unwrap();
        assert_eq!((r.most, r.unit.as_deref()), (Some(80.), Some("degC")));
        let s = sheet("t,Q1 (K)\n0,79\n1,80\n");
        assert!(other_unit(&r, &s.columns[1]).is_some(), "80 degC is no limit for K");
        assert_eq!(one_rule(&t("[table.column.Q1]\nmost = 80\n"), "Q1").unwrap().unwrap().unit, None);
        assert_eq!(one_rule(&t("[table.column.Q2]\nmost = 80\n"), "Q1").unwrap(), None);
        assert!(one_rule(&t("[table.column.Q1]\nmost = 80\n[table.column.\"Q1 (degC)\"]\nmost = 90\n"), "Q1").unwrap_err().contains("more than one rule"));
        assert!(one_rule(&t("[table.column.\"Q1 (degC)\"]\nunit = \"K\"\nmost = 90\n"), "Q1").is_err());
        // A Parquet file keeps the whole heading. 353 may be the limit in K or the one in degC, and 81 degC would pass it.
        assert!(one_rule(&t("[table.column.Q1]\nmost = 353\n"), "Q1 (degC)").unwrap_err().contains("Write the rule for \"Q1 (degC)\""));
        assert_eq!(one_rule(&t("[table.column.\"Q1 (degC)\"]\nmost = 80\n"), "Q1 (degC)").unwrap().unwrap().most, Some(80.));
    }

    /// Sleep currents against 2000 uA. Rows 1 and 3 are 900 and 850 uA, and row 2 is 3.1 mA = 3100 uA, over the limit: 3.1 passed.
    #[test]
    fn a_limit_on_rows_in_two_units_is_not_checked() {
        let r = Rules::read("[[table]]\nfiles = \"*\"\n[table.column.Iq]\nmost = 2000\nempty = 0\n").unwrap();
        let all = check(&r.tables[0], &sheet("id,Iq,unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n"));
        let limit = all.iter().find(|f| f.rule == "Iq ≤ 2000").unwrap();
        assert!(!limit.holds && limit.not_checked && limit.detail.contains("uA in 2 rows and mA in 1 row"), "{limit:?}");
        assert!(sum(&all).starts_with("Not everything was checked"));
        // It is no FAIL either: 2500 may be nA for all that is known of the limit.
        let all = check(&r.tables[0], &sheet("id,Iq,unit\n1,2500,nA\n2,3.1,mA\n"));
        assert!(all.iter().all(|f| f.holds || f.not_checked), "{all:?}");
        // In one unit the limit is held: 3100 is over 2000.
        let all = check(&r.tables[0], &sheet("id,Iq,unit\n1,900,uA\n2,3100,uA\n3,850,uA\n"));
        assert!(told(&all).contains("Iq ≤ 2000: no. Row 2 has 3100."));
    }

    #[test]
    fn mistakes_in_the_file_are_said() {
        let bad = |s: &str| Rules::read(s).unwrap_err();
        assert!(bad("[[table]]\nfiles = \"*\"\n[table.column.a]\nleats = 1\n").starts_with("line 4"));
        assert!(bad("[[table]]\nfiles = \"*\"\n[table.column.a]\nleast = 2\nmost = 1\n").contains("larger than most"));
        assert!(bad("[[table]]\nfiles = \"*\"\n[table.column.a]\nkind = \"int\"\n").contains("\"number\" or \"text\""));
        assert!(bad("[[table]]\nfiles = \"*\"\n[table.column.a]\nempty = 101\n").contains("percent"));
    }

    #[test]
    fn names_fit_a_pattern() {
        for (p, n, want) in [("flight_*.csv", "flight_12.csv", true), ("flight_*.csv", "flight_.csv", true), ("*", "x", true), ("a?c", "abc", true), ("a?c", "ac", false), ("*.csv", "a.csv.gz", false), ("*a*b", "xaab", true), ("", "", true), ("a", "", false), ("日*", "日本", true)] {
            assert_eq!(fits(p, n), want, "{p} {n}");
        }
    }

    #[test]
    fn what_is_learned_from_a_table_holds_for_it() {
        let tables = [
            "time_s,amps [A],motor,note\n0,4.2,M1,\n0.01,4.4,M2,x\n0.02,-3.9,M1,\n0.03,4.1,M2,\n0.04,4.1,M1,\n0.05,4.0,M2,\n0.06,4.0,M1,\n0.07,4.0,M2,\n",
            "a b,c\n1e-7,0\n3e-7,0\n2e-7,0\n", "x\n5\n5\n", "n\n1200000\n1300000\n", "w,n\none,1\ntwo,1\nthree,1\n", "z\n-5\n-1\n-3\n", "only\n1\n",
        ];
        for t in tables {
            let s = sheet(t);
            let text = learn("*.csv", &s);
            let r = Rules::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            let f = check(&r.tables[0], &s);
            assert!(f.iter().all(|f| f.holds), "{}\n{text}", told(&f));
        }
        let text = learn("flight_*.csv", &sheet(tables[0]));
        for part in ["files = \"flight_*.csv\"", "[table.column.time_s]\nkind = \"number\"\nrises = true\ngap = 0.1", "unit = \"A\"", "one_of = [\"M1\", \"M2\"]\nempty = 0", "[table.column.note]"] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        assert_eq!((beyond(4.41, true), beyond(-3.94, false), beyond(0.0123, true), beyond(40., true), beyond(1234., false)), (4.5, -4., 0.013, 40., 1200.));
    }

    #[test]
    fn the_nearest_file_of_checks_is_taken() {
        let d = std::env::temp_dir().join(format!("entropy-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("logs/today")).unwrap();
        std::fs::write(d.join(FILE), "[[table]]\nfiles = \"logs/*/a.csv\"\nrows = 1\n[[table]]\nfiles = \"b.csv\"\nrows = 2\n").unwrap();
        std::fs::write(d.join("logs/checks.toml"), "[[table]]\nfiles = \"c.csv\"\nrows = 3\n").unwrap();
        let rows = |f: &str| find(&d.join("logs/today").join(f)).map(|r| r.unwrap().1.rows);
        assert_eq!((rows("a.csv"), rows("b.csv"), rows("c.csv"), rows("d.csv")), (Some(1), Some(2), Some(3), None));
        std::fs::write(d.join("logs/checks.toml"), "nonsense").unwrap();
        assert!(find(&d.join("logs/today/a.csv")).unwrap().unwrap_err().contains("checks.toml"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
