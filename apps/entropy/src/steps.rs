//! Cleaning a table step by step, without SQL: keep or drop rows, drop and rename columns, convert a unit, add a column made
//! of two others, join a second table and group. The steps are a small text file, one step on each line, that runs again on
//! the next data file. A step that no longer fits the table stops the run and says why; nothing is guessed.
//!
//! No row is lost or changed without a count. The file that is read is never changed.

use std::collections::HashMap;

use crate::reshape;
use crate::tidy::{self, Cell, Raw, cell, derived, num, numbers, rows_words, said_odd, split_unit};

/// The first line of a saved file of steps.
pub const HEAD: &str = "# Entropy steps, one on each line. Run them on a table: entropy steps THIS-FILE DATA.csv --to NEW.csv";

/// How a step can be written, for the window and the help.
pub const FORMS: [&str; 16] = [
    "keep rows where COLUMN > 5   (also drop rows; = != < <= >= , is, is not, contains, does not contain, is empty, is not empty)",
    "drop columns COLUMN, COLUMN",
    "rename COLUMN to NAME",
    "convert COLUMN to UNIT   (or: convert COLUMN from UNIT to UNIT)",
    "add NAME = COLUMN * COLUMN   (one of + - * /, each side a column or a number)",
    "join OTHER.csv on COLUMN   (or: on COLUMN = COLUMN-IN-OTHER)",
    "group by COLUMN, COLUMN: mean COLUMN, max COLUMN   (mean, sum, min, max, median; rows are always counted)",
    "sort by COLUMN   (or: sort by COLUMN largest first)",
    "remove repeated rows   (or: remove repeated rows by COLUMN, COLUMN)",
    "fill empty COLUMN with 0   (or with: previous, mean, median, a word)",
    "replace TEXT with TEXT in COLUMN",
    "add NAME = sqrt COLUMN   (also ln, log10, abs; round COLUMN to 2)",
    "add NAME = if COLUMN > 5 then high else low",
    "add NAME = slope of COLUMN over COLUMN   (also area of ... over ..., running total of COLUMN)",
    "pivot rows COLUMN cols COLUMN values COLUMN mean   |   unpivot keep COLUMN, COLUMN   |   stack OTHER.csv",
    "Put a name in \"quotes\" when it holds a comma, a colon or a word such as to, on or is.",
];

/// A made-up table of tested boards, and the made-up list it is joined with.
pub const EXAMPLE_DATA: &str = "serial,lot,status,supply (V),current (mA),temperature (degC)\nS001,A,ok,12.01,410,24.1\nS002,A,ok,11.98,405,24.6\nS003,A,fail,11.20,655,31.0\nS004,A,ok,12.03,398,24.0\nS005,B,ok,12.00,441,26.2\nS006,B,ok,11.99,,26.0\nS007,B,fail,12.02,702,33.5\nS008,B,ok,11.97,437,25.8\nS009,C,ok,12.04,415,24.9\nS010,C,ok,12.01,420,25.1\n";
pub const EXAMPLE_OTHER: &str = "serial,supplier\nS001,Nord\nS002,Nord\nS003,Nord\nS004,Volta\nS005,Volta\nS006,Volta\nS007,Nord\nS008,Nord\nS009,Volta\nS010,Nord\n";
pub const EXAMPLE_OTHER_NAME: &str = "suppliers.csv";
pub const EXAMPLE_STEPS: [&str; 5] = [
    "keep rows where status is ok",
    "convert current (mA) to A",
    "add power (W) = supply (V) * current (A)",
    "join suppliers.csv on serial",
    "group by supplier: mean power (W), max temperature (degC)",
];

/// Words that a name in a step cannot hold without quotes.
const SPLITS: [&str; 16] = [" = ", " == ", " != ", " > ", " < ", " >= ", " <= ", " is ", " contains ", " does not contain ", " to ", " from ", " on ", " + ", " - ", " * "];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Contains,
    Lacks,
    Empty,
    Filled,
}

impl Op {
    fn word(self) -> &'static str {
        match self {
            Op::Eq => "is",
            Op::Ne => "is not",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Contains => "contains",
            Op::Lacks => "does not contain",
            Op::Empty => "is empty",
            Op::Filled => "is not empty",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Take {
    Mean,
    Sum,
    Min,
    Max,
    Median,
}

impl Take {
    fn word(self) -> &'static str {
        match self {
            Take::Mean => "mean",
            Take::Sum => "sum",
            Take::Min => "min",
            Take::Max => "max",
            Take::Median => "median",
        }
    }
}

/// One side of an added column: a column, or a number.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub text: String,
    /// It was written in quotes, so it is a column and never a number.
    pub quoted: bool,
}

/// A column worked out along the rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Along {
    /// The change of y for each change of x, from the rows on both sides.
    Slope,
    /// The area under y over x from the first row on, by trapezoids.
    Area,
    Total,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Filter { keep: bool, col: String, op: Op, value: String },
    Drop { cols: Vec<String> },
    Rename { col: String, to: String },
    Convert { col: String, from: Option<String>, to: String },
    Add { name: String, a: Side, op: char, b: Side },
    Join { file: String, on: String, other: Option<String> },
    Group { by: Vec<String>, take: Vec<(Take, String)> },
    Sort { col: String, down: bool },
    Unique { by: Vec<String> },
    Fill { col: String, with: String },
    Replace { col: String, find: String, put: String },
    /// `what` is sqrt, ln, log10, abs or round.
    Math { name: String, what: String, col: String, digits: u32 },
    When { name: String, col: String, op: Op, value: String, yes: String, no: String },
    Along { name: String, kind: Along, y: String, x: Option<String> },
    Pivot { rows: String, cols: String, values: Option<String>, agg: Option<String> },
    Unpivot { keep: Vec<String> },
    Stack { file: String },
}

/// Where `what` first stands outside quotes.
fn find_out(s: &str, what: &str) -> Option<usize> {
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && s[i..].starts_with(what) {
            return Some(i);
        }
    }
    None
}

fn split_at_word<'a>(s: &'a str, what: &str) -> Option<(&'a str, &'a str)> {
    find_out(s, what).map(|i| (s[..i].trim(), s[i + what.len()..].trim()))
}

fn split_list(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(i) = find_out(rest, ",") {
        out.push(rest[..i].trim());
        rest = &rest[i + 1..];
    }
    out.push(rest.trim());
    out
}

fn unq(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') { t[1..t.len() - 1].replace("\"\"", "\"") } else { t.to_string() }
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// A name as a step writes it.
fn q(name: &str) -> String {
    let spaced = format!("{name} ");
    let begins = ["sqrt ", "ln ", "log10 ", "abs ", "round ", "if ", "slope of ", "area of ", "running total of "].iter().any(|w| name.to_lowercase().starts_with(w));
    if begins || name.contains(['"', ',', ':']) || SPLITS.iter().chain([" / ", " then ", " else ", " over ", " with ", " in ", " cols ", " values "].iter()).any(|w| spaced.contains(w)) || name.ends_with(" is empty") || name.ends_with(" is not empty") {
        quoted(name)
    } else {
        name.to_string()
    }
}

fn need(s: &str, what: &str) -> Result<String, String> {
    let v = unq(s);
    if v.is_empty() { Err(format!("{what} is missing")) } else { Ok(v) }
}

fn side(s: &str) -> Result<Side, String> {
    let quoted = s.trim().starts_with('"');
    Ok(Side { text: need(s, "a side of the new column")?, quoted })
}

impl Step {
    pub fn parse(line: &str) -> Result<Step, String> {
        let line = line.trim();
        let after = |head: &str| line.get(..head.len()).filter(|h| h.eq_ignore_ascii_case(head)).map(|_| line[head.len()..].trim());
        for (head, keep) in [("keep rows where ", true), ("drop rows where ", false)] {
            if let Some(rest) = after(head) {
                return filter(keep, rest);
            }
        }
        if let Some(rest) = after("drop columns ").or_else(|| after("drop column ")) {
            let cols = split_list(rest).into_iter().map(|c| need(c, "a column name")).collect::<Result<Vec<_>, _>>()?;
            return Ok(Step::Drop { cols });
        }
        if let Some(rest) = after("rename ") {
            let (a, b) = split_at_word(rest, " to ").ok_or("write it as: rename COLUMN to NAME")?;
            return Ok(Step::Rename { col: need(a, "the column")?, to: need(b, "the new name")? });
        }
        if let Some(rest) = after("convert ") {
            let (a, to) = split_at_word(rest, " to ").ok_or("write it as: convert COLUMN to UNIT")?;
            let (col, from) = match split_at_word(a, " from ") {
                Some((c, f)) => (c, Some(need(f, "the unit after from")?)),
                None => (a, None),
            };
            return Ok(Step::Convert { col: need(col, "the column")?, from, to: need(to, "the unit")? });
        }
        if let Some(rest) = after("sort by ") {
            let (col, down) = match rest.strip_suffix(" largest first") {
                Some(c) => (c, true),
                None => (rest.strip_suffix(" smallest first").unwrap_or(rest), false),
            };
            return Ok(Step::Sort { col: need(col, "the column")?, down });
        }
        if line.eq_ignore_ascii_case("remove repeated rows") {
            return Ok(Step::Unique { by: vec![] });
        }
        if let Some(rest) = after("remove repeated rows by ") {
            let by = split_list(rest).into_iter().map(|c| need(c, "a column name")).collect::<Result<Vec<_>, _>>()?;
            return Ok(Step::Unique { by });
        }
        if let Some(rest) = after("fill empty ") {
            let (col, with) = split_at_word(rest, " with ").ok_or("write it as: fill empty COLUMN with VALUE")?;
            return Ok(Step::Fill { col: need(col, "the column")?, with: need(with, "the value")? });
        }
        if let Some(rest) = after("replace ") {
            let (find, tail) = split_at_word(rest, " with ").ok_or("write it as: replace TEXT with TEXT in COLUMN")?;
            let (put, col) = split_at_word(tail, " in ").ok_or("write it as: replace TEXT with TEXT in COLUMN")?;
            return Ok(Step::Replace { col: need(col, "the column")?, find: need(find, "the text to find")?, put: unq(put) });
        }
        if let Some(rest) = after("pivot rows ") {
            let (rows, tail) = split_at_word(rest, " cols ").ok_or("write it as: pivot rows COLUMN cols COLUMN values COLUMN mean")?;
            let (cols, values) = split_at_word(tail, " values ").map_or((tail, None), |(c, v)| (c, Some(v)));
            let (values, agg) = match values {
                Some(v) => match v.rsplit_once(' ').filter(|(_, a)| ["sum", "mean", "count", "min", "max", "first"].contains(a)) {
                    Some((v, a)) => (Some(need(v, "the values column")?), Some(a.to_string())),
                    None => (Some(need(v, "the values column")?), None),
                },
                None => (None, None),
            };
            return Ok(Step::Pivot { rows: need(rows, "the row column")?, cols: need(cols, "the column column")?, values, agg });
        }
        if let Some(rest) = after("unpivot keep ") {
            let keep = split_list(rest).into_iter().map(|c| need(c, "a column name")).collect::<Result<Vec<_>, _>>()?;
            return Ok(Step::Unpivot { keep });
        }
        if let Some(rest) = after("stack ") {
            return Ok(Step::Stack { file: need(rest, "the file")? });
        }
        if let Some(rest) = after("add ") {
            let (name, made) = split_at_word(rest, " = ").ok_or("write it as: add NAME = COLUMN * COLUMN")?;
            if let Some(s) = made_by_word(name, made)? {
                return Ok(s);
            }
            let found = ['+', '-', '*', '/'].into_iter().filter_map(|o| find_out(made, &format!(" {o} ")).map(|i| (i, o))).min_by_key(|x| x.0);
            let (i, op) = found.ok_or("a new column is made of two sides with one of + - * / between spaces")?;
            let (a, b) = (made[..i].trim(), made[i + 3..].trim());
            if ['+', '-', '*', '/'].into_iter().any(|o| find_out(b, &format!(" {o} ")).is_some()) {
                return Err("one step takes two sides. Add one column first, then use it in the next step".into());
            }
            return Ok(Step::Add { name: need(name, "the new name")?, a: side(a)?, op, b: side(b)? });
        }
        if let Some(rest) = after("join ") {
            let (file, on) = split_at_word(rest, " on ").ok_or("write it as: join OTHER.csv on COLUMN")?;
            let (on, other) = match split_at_word(on, " = ") {
                Some((a, b)) => (a, Some(need(b, "the column of the other table")?)),
                None => (on, None),
            };
            return Ok(Step::Join { file: need(file, "the file")?, on: need(on, "the column")?, other });
        }
        if let Some(rest) = after("group by ") {
            let (by, take) = split_at_word(rest, ":").unwrap_or((rest, ""));
            let by = split_list(by).into_iter().map(|c| need(c, "a column to group by")).collect::<Result<Vec<_>, _>>()?;
            let mut all = vec![];
            for item in split_list(take).into_iter().filter(|x| !x.is_empty() && !x.eq_ignore_ascii_case("count")) {
                let (word, col) = item.split_once(' ').ok_or_else(|| format!("\"{item}\" needs a column: write mean COLUMN"))?;
                let t = [Take::Mean, Take::Sum, Take::Min, Take::Max, Take::Median].into_iter().find(|t| t.word().eq_ignore_ascii_case(word)).ok_or_else(|| format!("\"{word}\" is not supported. Use mean, sum, min, max or median"))?;
                all.push((t, need(col, "the column")?));
            }
            return Ok(Step::Group { by, take: all });
        }
        Err(format!("\"{line}\" is not a step. A step begins with keep rows where, drop rows where, drop columns, rename, convert, add, join, group by, sort by, remove repeated rows, fill empty, replace, pivot rows, unpivot keep or stack"))
    }

    /// The line that says this step, which `parse` reads back.
    pub fn line(&self) -> String {
        match self {
            Step::Filter { keep, col, op, value } => {
                let value = if matches!(op, Op::Empty | Op::Filled) { String::new() } else if value.is_empty() || value.starts_with('"') || value != value.trim() { format!(" {}", quoted(value)) } else { format!(" {value}") };
                format!("{} rows where {} {}{value}", if *keep { "keep" } else { "drop" }, q(col), op.word())
            }
            Step::Drop { cols } => format!("drop columns {}", cols.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ")),
            Step::Rename { col, to } => format!("rename {} to {}", q(col), q(to)),
            Step::Convert { col, from, to } => format!("convert {}{} to {to}", q(col), from.as_ref().map_or_else(String::new, |f| format!(" from {f}"))),
            Step::Add { name, a, op, b } => {
                let s = |x: &Side| if x.quoted { quoted(&x.text) } else { q(&x.text) };
                format!("add {} = {} {op} {}", q(name), s(a), s(b))
            }
            Step::Join { file, on, other } => format!("join {} on {}{}", q(file), q(on), other.as_ref().map_or_else(String::new, |o| format!(" = {}", q(o)))),
            Step::Group { by, take } => {
                let by = by.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ");
                let take = take.iter().map(|(t, c)| format!("{} {}", t.word(), q(c))).collect::<Vec<_>>().join(", ");
                if take.is_empty() { format!("group by {by}") } else { format!("group by {by}: {take}") }
            }
            Step::Sort { col, down } => format!("sort by {}{}", q(col), if *down { " largest first" } else { "" }),
            Step::Unique { by } if by.is_empty() => "remove repeated rows".to_string(),
            Step::Unique { by } => format!("remove repeated rows by {}", by.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ")),
            Step::Fill { col, with } => format!("fill empty {} with {with}", q(col)),
            Step::Replace { col, find, put } => format!("replace {} with {} in {}", quoted(find), quoted(put), q(col)),
            Step::Math { name, what, col, digits } => {
                let to = if what == "round" { format!(" to {digits}") } else { String::new() };
                format!("add {} = {what} {}{to}", q(name), q(col))
            }
            Step::When { name, col, op, value, yes, no } => {
                let test = Step::Filter { keep: true, col: col.clone(), op: *op, value: value.clone() }.line();
                format!("add {} = if {} then {} else {}", q(name), test.trim_start_matches("keep rows where "), quoted(yes), quoted(no))
            }
            Step::Along { name, kind, y, x } => {
                let what = match kind {
                    Along::Slope => "slope of",
                    Along::Area => "area of",
                    Along::Total => "running total of",
                };
                format!("add {} = {what} {}{}", q(name), q(y), x.as_ref().map_or_else(String::new, |x| format!(" over {}", q(x))))
            }
            Step::Pivot { rows, cols, values, agg } => format!("pivot rows {} cols {}{}{}", q(rows), q(cols), values.as_ref().map_or_else(String::new, |v| format!(" values {}", q(v))), agg.as_ref().map_or_else(String::new, |a| format!(" {a}"))),
            Step::Unpivot { keep } => format!("unpivot keep {}", keep.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ")),
            Step::Stack { file } => format!("stack {}", q(file)),
        }
    }

    /// The same step with the whole name of every column, its unit too, as `raw` has it. A saved step then stops at a table
    /// that has the column in another unit.
    pub fn whole_names(mut self, raw: &Raw) -> Result<Step, String> {
        let full = |name: &mut String| -> Result<(), String> {
            *name = raw.names[find(raw, name)?].clone();
            Ok(())
        };
        match &mut self {
            Step::Filter { col, .. } | Step::Rename { col, .. } | Step::Convert { col, .. } => full(col)?,
            Step::Drop { cols } => cols.iter_mut().try_for_each(full)?,
            Step::Add { a, b, .. } => {
                for s in [a, b] {
                    if let Operand::Column(c) = operand(raw, s)? {
                        s.text = raw.names[c].clone();
                    }
                }
            }
            Step::Join { on, .. } => full(on)?,
            Step::Group { by, take } => {
                by.iter_mut().try_for_each(full)?;
                take.iter_mut().try_for_each(|t| full(&mut t.1))?;
            }
            Step::Sort { col, .. } | Step::Fill { col, .. } | Step::Replace { col, .. } | Step::Math { col, .. } | Step::When { col, .. } => full(col)?,
            Step::Unique { by } => by.iter_mut().try_for_each(full)?,
            Step::Unpivot { keep } => keep.iter_mut().try_for_each(full)?,
            Step::Along { y, x, .. } => {
                full(y)?;
                if let Some(x) = x {
                    full(x)?;
                }
            }
            Step::Pivot { rows, cols, values, .. } => {
                full(rows)?;
                full(cols)?;
                if let Some(v) = values {
                    full(v)?;
                }
            }
            Step::Stack { .. } => {}
        }
        Ok(self)
    }
}

/// The new columns that begin with a word: a function of one column, a condition, or something along the rows.
fn made_by_word(name: &str, made: &str) -> Result<Option<Step>, String> {
    let name = need(name, "the new name")?;
    let after = |head: &str| made.get(..head.len()).filter(|h| h.eq_ignore_ascii_case(head)).map(|_| made[head.len()..].trim());
    for what in ["sqrt", "ln", "log10", "abs"] {
        if let Some(col) = after(&format!("{what} ")) {
            return Ok(Some(Step::Math { name, what: what.into(), col: need(col, "the column")?, digits: 0 }));
        }
    }
    if let Some(rest) = after("round ") {
        let (col, digits) = split_at_word(rest, " to ").ok_or("write it as: add NAME = round COLUMN to 2")?;
        let digits = digits.parse::<u32>().ok().filter(|d| *d <= 12).ok_or("round to 0 to 12 decimals")?;
        return Ok(Some(Step::Math { name, what: "round".into(), col: need(col, "the column")?, digits }));
    }
    if let Some(rest) = after("if ") {
        const HOW: &str = "write it as: add NAME = if COLUMN > 5 then high else low";
        let (test, tail) = split_at_word(rest, " then ").ok_or(HOW)?;
        let (yes, no) = split_at_word(tail, " else ").ok_or(HOW)?;
        let Step::Filter { col, op, value, .. } = filter(true, test)? else { return Err(HOW.into()) };
        return Ok(Some(Step::When { name, col, op, value, yes: unq(yes), no: unq(no) }));
    }
    for (head, kind) in [("slope of ", Along::Slope), ("area of ", Along::Area)] {
        if let Some(rest) = after(head) {
            let (y, x) = split_at_word(rest, " over ").ok_or("write it as: add NAME = slope of COLUMN over COLUMN")?;
            return Ok(Some(Step::Along { name, kind, y: need(y, "the y column")?, x: Some(need(x, "the x column")?) }));
        }
    }
    if let Some(y) = after("running total of ") {
        return Ok(Some(Step::Along { name, kind: Along::Total, y: need(y, "the column")?, x: None }));
    }
    Ok(None)
}

fn filter(keep: bool, rest: &str) -> Result<Step, String> {
    for (tail, op) in [(" is not empty", Op::Filled), (" is empty", Op::Empty)] {
        if let Some(col) = rest.strip_suffix(tail) {
            return Ok(Step::Filter { keep, col: need(col, "the column")?, op, value: String::new() });
        }
    }
    // The first sign that stands in the line. Of two at the same place the longer one.
    let signs = [(" does not contain ", Op::Lacks), (" contains ", Op::Contains), (" is not ", Op::Ne), (" is ", Op::Eq), (" >= ", Op::Ge), (" <= ", Op::Le), (" != ", Op::Ne), (" == ", Op::Eq), (" = ", Op::Eq), (" > ", Op::Gt), (" < ", Op::Lt)];
    let found = signs.iter().filter_map(|(w, op)| find_out(rest, w).map(|i| (i, *w, *op))).min_by_key(|x| (x.0, usize::MAX - x.1.len()));
    let (i, word, op) = found.ok_or("write it as: keep rows where COLUMN > 5, with spaces around the sign")?;
    let value = rest[i + word.len()..].trim();
    if value.is_empty() {
        return Err("the value to compare with is missing".into());
    }
    Ok(Step::Filter { keep, col: need(&rest[..i], "the column")?, op, value: unq(value) })
}

/// A column by its name. A name with a unit finds only a column with exactly that unit: mA is not MA, and a step written for
/// m/s does not run on a column in mph.
fn find(raw: &Raw, name: &str) -> Result<usize, String> {
    let (base, unit) = split_unit(name);
    let other = || raw.names.iter().find(|n| split_unit(n).0.eq_ignore_ascii_case(base)).cloned();
    let wrong_unit = |has: &str| format!("there is no column {name}. The table has {has}, so the unit is not the same. Convert it first or change the step");
    match raw.col(name) {
        Ok(c) => match (unit, split_unit(&raw.names[c]).1) {
            (Some(w), Some(h)) if w.1 != h.1 => Err(wrong_unit(&raw.names[c])),
            _ => Ok(c),
        },
        Err(e) => Err(match other() {
            Some(has) if unit.is_some() && !has.eq_ignore_ascii_case(name) => wrong_unit(&has),
            _ => e,
        }),
    }
}

enum Operand {
    Column(usize),
    Number(f64),
}

fn operand(raw: &Raw, s: &Side) -> Result<Operand, String> {
    match find(raw, &s.text) {
        Ok(c) => Ok(Operand::Column(c)),
        Err(e) => match s.text.parse::<f64>() {
            Ok(v) if !s.quoted && v.is_finite() => Ok(Operand::Number(v)),
            _ => Err(e),
        },
    }
}

fn rows(n: usize) -> String {
    if n == 1 { "1 row".into() } else { format!("{n} rows") }
}

/// What one step did.
struct Made {
    raw: Raw,
    said: Vec<String>,
    /// A row is gone or a value is another one: limits are not judged on the table.
    changed: bool,
}

fn apply(step: &Step, raw: &Raw, load: &dyn Fn(&str) -> Result<Raw, String>) -> Result<Made, String> {
    match step {
        Step::Filter { keep, col, op, value } => keep_rows(raw, *keep, col, *op, value),
        Step::Drop { cols } => {
            let mut gone = vec![];
            for c in cols {
                gone.push(find(raw, c)?);
            }
            let stay: Vec<usize> = (0..raw.names.len()).filter(|c| !gone.contains(c)).collect();
            if stay.is_empty() {
                return Err("every column would be dropped".into());
            }
            let mut r = raw.clone();
            r.names = stay.iter().map(|c| raw.names[*c].clone()).collect();
            r.rows = raw.rows.iter().map(|row| stay.iter().map(|c| row[*c].clone()).collect()).collect();
            let said = vec![format!("Dropped {}. All rows stay.", gone.iter().map(|c| raw.names[*c].clone()).collect::<Vec<_>>().join(", "))];
            Ok(Made { raw: r, said, changed: false })
        }
        Step::Rename { col, to } => {
            let c = find(raw, col)?;
            let old = raw.names[c].clone();
            if let (Some(a), Some(b)) = (split_unit(&old).1, split_unit(to).1) {
                if a.1 != b.1 {
                    return Err(format!("{old} is in {} and the new name says {}. A new name converts nothing: use a convert step", a.1, b.1));
                }
            }
            let rep = reshape::columns(raw, &[(old.clone(), to.clone())], None, None, false, "")?;
            let out = rep.out.ok_or_else(|| rep.lines.join(" "))?;
            let said = vec![format!("{old} is now {}.", out.raw.names[c])];
            Ok(Made { raw: out.raw, said, changed: false })
        }
        Step::Convert { col, from, to } => {
            let c = find(raw, col)?;
            let rep = reshape::convert(raw, &raw.names[c], to, from.as_deref(), "")?;
            let Some(out) = rep.out else { return Err(rep.lines.join(" ")) };
            let said = rep.lines.into_iter().filter(|l| l.starts_with("Not checked") || l.contains(" converted, ")).collect();
            Ok(Made { raw: out.raw, said, changed: true })
        }
        Step::Add { name, a, op, b } => add(raw, name, a, *op, b),
        Step::Join { file, on, other } => {
            let right = load(file).map_err(|e| format!("{file}: {e}"))?;
            join(raw, &right, file, on, other.as_deref())
        }
        Step::Group { by, take } => group(raw, by, take),
        Step::Sort { col, down } => sort(raw, col, *down),
        Step::Unique { by } => unique(raw, by),
        Step::Fill { col, with } => fill(raw, col, with),
        Step::Replace { col, find: what, put } => replace(raw, col, what, put),
        Step::Math { name, what, col, digits } => math(raw, name, what, col, *digits),
        Step::When { name, col, op, value, yes, no } => when(raw, name, col, *op, value, yes, no),
        Step::Along { name, kind, y, x } => along(raw, name, *kind, y, x.as_deref()),
        Step::Pivot { rows, cols, values, agg } => {
            let (r, c) = (raw.names[find(raw, rows)?].clone(), raw.names[find(raw, cols)?].clone());
            let v = match values {
                Some(v) => Some(raw.names[find(raw, v)?].clone()),
                None => None,
            };
            let agg = match agg {
                Some(a) => Some(tidy::Agg::parse(a)?),
                None => None,
            };
            taken(tidy::pivot(raw, &r, &c, v.as_deref(), agg, "")?, true)
        }
        Step::Unpivot { keep } => {
            let mut all = vec![];
            for k in keep {
                all.push(raw.names[find(raw, k)?].clone());
            }
            taken(tidy::unpivot(raw, &all.join(","), "variable", "value", "")?, true)
        }
        Step::Stack { file } => {
            let other = load(file).map_err(|e| format!("{file}: {e}"))?;
            if let Some(t) = other.torn() {
                return Err(format!("{file}: {t}"));
            }
            taken(reshape::stack(&[("this table".to_string(), raw.clone()), (file.clone(), other)], "source")?, false)
        }
    }
}

/// What a command of the table tools made, as a step.
fn taken(rep: tidy::Report, changed: bool) -> Result<Made, String> {
    let Some(out) = rep.out else { return Err(rep.lines.join(" ")) };
    Ok(Made { changed: changed || out.blocks, raw: out.raw, said: rep.lines })
}

/// The table with one more column.
fn with_column(raw: &Raw, name: &str, cells: Vec<String>) -> Result<Raw, String> {
    if raw.names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(format!("the table already has a column {name}"));
    }
    let mut r = raw.clone();
    r.names.push(name.to_string());
    r.rows.iter_mut().zip(cells).for_each(|(row, c)| row.push(c));
    Ok(r)
}

fn sure_numbers(raw: &Raw, c: usize) -> Result<tidy::Nums, String> {
    let n = numbers(raw, c);
    if !n.unsure.is_empty() {
        return Err(said_odd(raw, c, &n).join(" "));
    }
    Ok(n)
}

fn sort(raw: &Raw, col: &str, down: bool) -> Result<Made, String> {
    let c = find(raw, col)?;
    let n = sure_numbers(raw, c)?;
    // By value where every filled cell is a number, else by the text.
    let as_numbers = n.odd.is_empty() && n.v.iter().any(|v| !v.is_nan());
    let empty = |i: usize| if as_numbers { n.v[i].is_nan() } else { raw.rows[i][c].trim().is_empty() };
    let mut order: Vec<usize> = (0..raw.rows.len()).collect();
    order.sort_by(|a, b| {
        empty(*a).cmp(&empty(*b)).then_with(|| {
            let o = if as_numbers { n.v[*a].total_cmp(&n.v[*b]) } else { raw.rows[*a][c].trim().to_lowercase().cmp(&raw.rows[*b][c].trim().to_lowercase()) };
            if down { o.reverse() } else { o }
        })
    });
    let blank = order.iter().filter(|i| empty(**i)).count();
    let mut r = raw.clone();
    r.rows = order.iter().map(|i| raw.rows[*i].clone()).collect();
    let mut said = vec![format!("Sorted by {} {}. All rows stay.", raw.names[c], if as_numbers { "as numbers" } else { "as text" })];
    if blank > 0 {
        said.push(format!("{} with nothing there {} at the end.", rows(blank), if blank == 1 { "is" } else { "are" }));
    }
    Ok(Made { raw: r, said, changed: false })
}

fn unique(raw: &Raw, by: &[String]) -> Result<Made, String> {
    let mut keys = vec![];
    for b in by {
        keys.push(find(raw, b)?);
    }
    if keys.is_empty() {
        keys = (0..raw.names.len()).collect();
    }
    let mut seen = std::collections::HashSet::new();
    let mut gone = vec![];
    let mut r = raw.clone();
    r.rows.clear();
    for (i, row) in raw.rows.iter().enumerate() {
        if seen.insert(keys.iter().map(|c| row[*c].trim().to_string()).collect::<Vec<_>>()) {
            r.rows.push(row.clone());
        } else {
            gone.push(i);
        }
    }
    let said = vec![if gone.is_empty() { "No row is repeated.".to_string() } else { format!("Removed {} that repeat an earlier one ({}), {} stay.", rows(gone.len()), rows_words(&gone), r.rows.len()) }];
    Ok(Made { changed: !gone.is_empty(), raw: r, said })
}

fn fill(raw: &Raw, col: &str, with: &str) -> Result<Made, String> {
    let c = find(raw, col)?;
    let fixed = if with.eq_ignore_ascii_case("mean") || with.eq_ignore_ascii_case("median") {
        let n = sure_numbers(raw, c)?;
        let mut v: Vec<f64> = n.v.iter().copied().filter(|v| !v.is_nan()).collect();
        v.sort_by(f64::total_cmp);
        if v.is_empty() {
            return Err(format!("{} holds no numbers, so it has no {with}", raw.names[c]));
        }
        Some(num(if with.eq_ignore_ascii_case("mean") { v.iter().sum::<f64>() / v.len() as f64 } else { tidy::median(&v) }))
    } else if with.eq_ignore_ascii_case("previous") {
        None
    } else {
        Some(unq(with))
    };
    let mut r = raw.clone();
    let (mut filled, mut left, mut last) = (vec![], 0, None::<String>);
    for (i, row) in r.rows.iter_mut().enumerate() {
        if cell(&row[c]) != Cell::Missing {
            last = Some(row[c].clone());
        } else if let Some(v) = fixed.clone().or_else(|| last.clone()) {
            row[c] = v;
            filled.push(i);
        } else {
            left += 1;
        }
    }
    let mut said = vec![if filled.is_empty() { "No cell was filled.".to_string() } else { format!("Filled {} of {} with {} ({}).", filled.len(), raw.names[c], fixed.as_deref().unwrap_or("the value before"), rows_words(&filled)) }];
    if left > 0 {
        said.push(format!("{} at the top had no value before and stay empty.", rows(left)));
    }
    Ok(Made { changed: !filled.is_empty(), raw: r, said })
}

fn replace(raw: &Raw, col: &str, what: &str, put: &str) -> Result<Made, String> {
    let c = find(raw, col)?;
    let mut r = raw.clone();
    let mut changed = vec![];
    for (i, row) in r.rows.iter_mut().enumerate() {
        if row[c].contains(what) {
            row[c] = row[c].replace(what, put);
            changed.push(i);
        }
    }
    let said = vec![if changed.is_empty() { format!("No cell of {} holds \"{what}\".", raw.names[c]) } else { format!("Changed {} cells of {} ({}).", changed.len(), raw.names[c], rows_words(&changed)) }];
    Ok(Made { changed: !changed.is_empty(), raw: r, said })
}

fn math(raw: &Raw, name: &str, what: &str, col: &str, digits: u32) -> Result<Made, String> {
    let c = find(raw, col)?;
    let n = sure_numbers(raw, c)?;
    let unit = split_unit(&raw.names[c]).1.map(|u| u.1);
    // A root and a logarithm have another unit than the value: none is written unless the new name gives one.
    let full = match (split_unit(name).1, unit) {
        (None, Some(u)) if matches!(what, "abs" | "round") => format!("{name} ({u})"),
        _ => name.to_string(),
    };
    let mut none = vec![];
    let cells: Vec<String> = n.v.iter().enumerate().map(|(i, v)| {
        let out = match what {
            "sqrt" => v.sqrt(),
            "ln" => v.ln(),
            "log10" => v.log10(),
            "abs" => v.abs(),
            _ => {
                let k = 10f64.powi(digits as i32);
                (v * k).round() / k
            }
        };
        if out.is_finite() {
            num(out)
        } else {
            none.push(i);
            n.wrong(&raw.rows[i][c]).unwrap_or_else(|| if v.is_nan() { String::new() } else { "null".into() })
        }
    }).collect();
    let mut said = vec![format!("Added {full}: {what} of {}.", raw.names[c])];
    if !none.is_empty() {
        said.push(format!("Not checked: {} got no value ({}). No row was removed.", rows(none.len()), rows_words(&none)));
    }
    Ok(Made { raw: with_column(raw, &full, cells)?, said, changed: false })
}

fn when(raw: &Raw, name: &str, col: &str, op: Op, value: &str, yes: &str, no: &str) -> Result<Made, String> {
    // The rows that a filter would keep are the rows that are true.
    let mut marked = raw.clone();
    let tag = "row of the test";
    marked.names.push(tag.into());
    marked.rows.iter_mut().enumerate().for_each(|(i, r)| r.push(i.to_string()));
    let kept = keep_rows(&marked, true, col, op, value)?;
    let last = raw.names.len();
    let mut cells = vec![no.to_string(); raw.rows.len()];
    let mut hits = 0;
    for row in &kept.raw.rows {
        if let Some(c) = row[last].parse::<usize>().ok().and_then(|i| cells.get_mut(i)) {
            *c = yes.to_string();
            hits += 1;
        }
    }
    let mut said = vec![format!("Added {name}: {} got {yes}, {} got {no}. A cell with nothing to compare got {no}.", rows(hits), rows(raw.rows.len() - hits))];
    said.extend(kept.said.into_iter().filter(|s| s.contains("upper and lower case") || s.contains("compared in")));
    Ok(Made { raw: with_column(raw, name, cells)?, said, changed: false })
}

fn along(raw: &Raw, name: &str, kind: Along, y: &str, x: Option<&str>) -> Result<Made, String> {
    let cy = find(raw, y)?;
    let ys = sure_numbers(raw, cy)?.v;
    let cx = match x {
        Some(x) => Some(find(raw, x)?),
        None => None,
    };
    let xs = match cx {
        Some(c) => sure_numbers(raw, c)?.v,
        None => (0..ys.len()).map(|i| i as f64).collect(),
    };
    // The rows that have both numbers, in the order of the table.
    let have: Vec<usize> = (0..ys.len()).filter(|i| !ys[*i].is_nan() && !xs[*i].is_nan()).collect();
    if have.len() < 2 {
        return Err("fewer than 2 rows have both numbers".into());
    }
    if kind != Along::Total && have.windows(2).any(|w| xs[w[1]] <= xs[w[0]]) {
        return Err(format!("{} does not rise from row to row. Sort by it first", x.unwrap_or("x")));
    }
    let mut out = vec![String::new(); ys.len()];
    let mut sum = 0.;
    for (k, &i) in have.iter().enumerate() {
        out[i] = match kind {
            Along::Total => {
                sum += ys[i];
                num(sum)
            }
            Along::Area => {
                if k > 0 {
                    let j = have[k - 1];
                    sum += (ys[i] + ys[j]) / 2. * (xs[i] - xs[j]);
                }
                num(sum)
            }
            Along::Slope => {
                let (a, b) = (have[k.saturating_sub(1)], have[(k + 1).min(have.len() - 1)]);
                num((ys[b] - ys[a]) / (xs[b] - xs[a]))
            }
        };
    }
    let uy = split_unit(&raw.names[cy]).1.map(|u| u.1);
    let ux = cx.and_then(|c| split_unit(&raw.names[c]).1.map(|u| u.1));
    let unit = match kind {
        Along::Total => uy.map(String::from),
        Along::Area => made_unit(uy, '*', ux),
        Along::Slope => made_unit(uy, '/', ux),
    };
    let full = match (split_unit(name).1, unit) {
        (None, Some(u)) => format!("{name} ({u})"),
        (Some(_), Some(u)) if !split_unit(name).1.is_some_and(|t| same_unit(t.1, &u)) => return Err(format!("the sides give {u}. Leave the unit out of the new name")),
        _ => name.to_string(),
    };
    let mut said = vec![format!("Added {full} from {} rows.", have.len())];
    if have.len() < ys.len() {
        said.push(format!("Not checked: {} without both numbers got no value and were stepped over. No row was removed.", rows(ys.len() - have.len())));
    }
    Ok(Made { raw: with_column(raw, &full, out)?, said, changed: false })
}

fn keep_rows(raw: &Raw, keep: bool, col: &str, op: Op, value: &str) -> Result<Made, String> {
    let c = find(raw, col)?;
    let name = &raw.names[c];
    let number = match cell(value) {
        Cell::Number(v) => Some(v),
        Cell::Unsure(..) => return Err(format!("{value} may be two numbers. Write it without the sign that groups the digits, with a point for the decimals")),
        _ => None,
    };
    let ordered = matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge);
    if ordered && number.is_none() {
        return Err(format!("{} needs a number, not \"{value}\"", op.word()));
    }
    // Numbers are only read where a number is compared.
    let nums = (ordered || number.is_some() && matches!(op, Op::Eq | Op::Ne)).then(|| numbers(raw, c));
    if let Some(n) = &nums {
        if !n.unsure.is_empty() {
            return Err(said_odd(raw, c, n).join(" "));
        }
        if ordered && !raw.rows.is_empty() && n.v.iter().all(|v| v.is_nan()) {
            return Err(format!("{name} holds no numbers, so it cannot be compared with {value}"));
        }
    }
    let mut r = raw.clone();
    r.rows.clear();
    let (mut gone, mut blind, mut near) = (vec![], vec![], 0usize);
    for (i, row) in raw.rows.iter().enumerate() {
        let text = row[c].trim();
        let v = nums.as_ref().map(|n| n.v[i]).filter(|v| !v.is_nan());
        let same = match (number, v) {
            (Some(a), Some(b)) => a == b,
            _ => text == value.trim(),
        };
        let hit = match op {
            Op::Eq => same,
            Op::Ne => !same,
            Op::Lt | Op::Le | Op::Gt | Op::Ge => match (v, number) {
                (Some(v), Some(x)) => match op {
                    Op::Lt => v < x,
                    Op::Le => v <= x,
                    Op::Gt => v > x,
                    _ => v >= x,
                },
                _ => {
                    blind.push(i);
                    false
                }
            },
            Op::Contains => text.contains(value),
            Op::Lacks => !text.contains(value),
            Op::Empty => cell(text) == Cell::Missing,
            Op::Filled => cell(text) != Cell::Missing,
        };
        if matches!(op, Op::Eq | Op::Ne) && !same && text.to_lowercase() == value.trim().to_lowercase() {
            near += 1;
        }
        if hit == keep {
            r.rows.push(row.clone());
        } else {
            gone.push(i);
        }
    }
    let mut said = vec![if gone.is_empty() { "No row was removed.".to_string() } else { format!("Removed {} ({}), {} stay.", rows(gone.len()), rows_words(&gone), r.rows.len()) }];
    if ordered {
        if let Some((_, u)) = split_unit(name).1 {
            said.push(format!("{value} was compared in {u}."));
        }
    }
    if !blind.is_empty() {
        said.push(format!("{} with no number in {name} ({}) did not match, so {} {}.", rows(blind.len()), rows_words(&blind), if blind.len() == 1 { "it was" } else { "they were" }, if keep { "removed" } else { "kept" }));
    }
    if near > 0 {
        said.push(format!("{} differ from \"{value}\" only in upper and lower case and did not count as the same.", rows(near)));
    }
    if matches!(op, Op::Empty | Op::Filled) {
        said.push("Empty means blank, NA, n/a, null, nan or a dash.".into());
    }
    if r.rows.is_empty() && !raw.rows.is_empty() {
        said.push("No row is left.".into());
    }
    // A cut file stays said to be cut, also when its last row went.
    Ok(Made { changed: !gone.is_empty(), raw: r, said })
}

fn same_unit(a: &str, b: &str) -> bool {
    a == b || matches!((crate::reshape::unit_as_written(a), crate::reshape::unit_as_written(b)), (Some(x), Some(y)) if x == y)
}

/// The unit of `a op b`, and None when it has none.
fn made_unit(a: Option<&str>, op: char, b: Option<&str>) -> Option<String> {
    // Units are written as the converter reads them: what is multiplied first, then one / before each divisor. No brackets.
    let parts = |u: &str| -> (Vec<String>, Vec<String>) {
        let mut it = u.split('/');
        let top: Vec<String> = it.next().unwrap_or_default().split('*').map(str::trim).filter(|x| *x != "1" && !x.is_empty()).map(String::from).collect();
        (top, it.map(|x| x.trim().to_string()).collect())
    };
    if op == '/' && a.is_some() && a == b {
        return None;
    }
    let (mut top, mut under) = a.map(parts).unwrap_or_default();
    if let Some((t, u)) = b.map(parts) {
        if op == '*' {
            top.extend(t);
            under.extend(u);
        } else {
            top.extend(u);
            under.extend(t);
        }
    }
    if top.is_empty() && under.is_empty() {
        return None;
    }
    let mut out = if top.is_empty() { "1".to_string() } else { top.join("*") };
    for u in under {
        out.push('/');
        out.push_str(&u);
    }
    Some(out)
}

fn add(raw: &Raw, name: &str, a: &Side, op: char, b: &Side) -> Result<Made, String> {
    let (x, y) = (operand(raw, a)?, operand(raw, b)?);
    let col = |o: &Operand| if let Operand::Column(c) = o { Some(*c) } else { None };
    if col(&x).is_none() && col(&y).is_none() {
        return Err("both sides are numbers. One side has to be a column".into());
    }
    let unit = |o: &Operand| col(o).and_then(|c| split_unit(&raw.names[c]).1.map(|u| u.1.to_string()));
    let (ua, ub) = (unit(&x), unit(&y));
    let mut said = vec![];
    let auto = if op == '+' || op == '-' {
        if col(&x).is_some() && col(&y).is_some() {
            if ua != ub {
                let word = |u: &Option<String>| u.clone().unwrap_or_else(|| "no unit".into());
                return Err(format!("{} is in {} and {} is in {}. Convert one first", a.text, word(&ua), b.text, word(&ub)));
            }
            ua
        } else {
            let u = ua.or(ub);
            if let Some(u) = &u {
                said.push(format!("The number was read as {u}."));
            }
            u
        }
    } else {
        made_unit(ua.as_deref(), op, ub.as_deref())
    };
    let (base, typed) = split_unit(name);
    let full = match (typed, &auto) {
        (Some((_, t)), Some(u)) if !same_unit(t, u) => return Err(format!("the sides give {u}, not {t}. Leave the unit out of the new name, then convert the new column")),
        (Some(_), Some(_)) => name.trim().to_string(),
        (Some((_, t)), None) => {
            if ua_or_ub_given(raw, &x, &y) {
                return Err(format!("the units cancel, so {base} has no unit. Leave {t} out of the new name"));
            }
            said.push(format!("The unit {t} is as you wrote it: the sides have none."));
            name.trim().to_string()
        }
        (None, Some(u)) => format!("{} ({u})", name.trim()),
        (None, None) => name.trim().to_string(),
    };
    if raw.names.iter().any(|n| n.eq_ignore_ascii_case(&full)) {
        return Err(format!("the table already has a column {full}"));
    }
    let read = |o: &Operand| col(o).map(|c| (c, numbers(raw, c)));
    let (na, nb) = (read(&x), read(&y));
    for (c, n) in na.iter().chain(nb.iter()) {
        if !n.unsure.is_empty() {
            return Err(said_odd(raw, *c, n).join(" "));
        }
    }
    let mut r = raw.clone();
    r.names.push(full.clone());
    let mut blank = vec![];
    for (i, row) in r.rows.iter_mut().enumerate() {
        let value = |o: &Operand, n: &Option<(usize, tidy::Nums)>| match (o, n) {
            (Operand::Number(v), _) => *v,
            (_, Some((_, n))) => n.v[i],
            _ => f64::NAN,
        };
        let (p, s) = (value(&x, &na), value(&y, &nb));
        let v = match op {
            '+' => p + s,
            '-' => p - s,
            '*' => p * s,
            _ => p / s,
        };
        let out = if v.is_finite() {
            num(v)
        } else {
            blank.push(i);
            // A reading that went wrong stays marked in the new column. An empty cell stays empty.
            let wrong = |n: &Option<(usize, tidy::Nums)>| n.as_ref().and_then(|(c, n)| n.wrong(&raw.rows[i][*c]));
            wrong(&na).or_else(|| wrong(&nb)).unwrap_or_else(|| if p.is_nan() || s.is_nan() { String::new() } else { "null".into() })
        };
        row.push(out);
    }
    said.insert(0, format!("Added {full}: {} got a value.", rows(raw.rows.len() - blank.len())));
    if !blank.is_empty() {
        said.push(format!("Not checked: {} got none ({}): a side is empty or no number, or the division is by zero. No row was removed.", rows(blank.len()), rows_words(&blank)));
    }
    Ok(Made { raw: r, said, changed: false })
}

fn ua_or_ub_given(raw: &Raw, x: &Operand, y: &Operand) -> bool {
    [x, y].into_iter().any(|o| matches!(o, Operand::Column(c) if split_unit(&raw.names[*c]).1.is_some()))
}

fn join(raw: &Raw, right: &Raw, file: &str, on: &str, other: Option<&str>) -> Result<Made, String> {
    if let Some(t) = right.torn() {
        return Err(format!("{file}: {t}"));
    }
    let c = find(raw, on)?;
    let key = match other {
        Some(o) => find(right, o),
        None => find(right, &raw.names[c]),
    }
    .map_err(|e| format!("in {file}: {e}"))?;
    if let (Some(a), Some(b)) = (split_unit(&raw.names[c]).1, split_unit(&right.names[key]).1) {
        if a.1 != b.1 {
            return Err(format!("{} is in {} here and in {} in {file}", raw.names[c], a.1, b.1));
        }
    }
    let mut at: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, row) in right.rows.iter().enumerate() {
        let k = row[key].trim();
        if !k.is_empty() {
            at.entry(k).or_default().push(i);
        }
    }
    let add: Vec<usize> = (0..right.names.len()).filter(|k| *k != key).collect();
    if add.is_empty() {
        return Err(format!("{file} has no column besides the one that is joined on"));
    }
    let stem = std::path::Path::new(file).file_stem().map_or_else(|| file.to_string(), |s| s.to_string_lossy().into_owned());
    let mut r = raw.clone();
    for k in &add {
        let mut n = right.names[*k].clone();
        if r.names.iter().any(|m| m.eq_ignore_ascii_case(&n)) {
            n = derived(&n, &format!("from {stem}"));
        }
        if r.names.iter().any(|m| m.eq_ignore_ascii_case(&n)) {
            return Err(format!("the table already has a column {n}. Rename it first"));
        }
        r.names.push(n);
    }
    let (mut alone, mut used) = (vec![], vec![false; right.rows.len()]);
    for (i, row) in r.rows.iter_mut().enumerate() {
        let k = raw.rows[i][c].trim();
        match at.get(k).map(Vec::as_slice) {
            Some([j]) => {
                used[*j] = true;
                row.extend(add.iter().map(|k| right.rows[*j][*k].clone()));
            }
            Some(many) => return Err(format!("{file} has {k} {} times ({}), so row {} would become {} rows. Each key may be listed once there", many.len(), rows_words(many), i + 1, many.len())),
            None => {
                alone.push(i);
                row.extend(add.iter().map(|_| String::new()));
            }
        }
    }
    if !raw.rows.is_empty() && alone.len() == raw.rows.len() {
        return Err(format!("no row found its {} in {file}", raw.names[c]));
    }
    for l in &right.history {
        if !r.history.contains(l) {
            r.history.push(l.clone());
        }
    }
    let mut said = vec![format!("All {} stay. {} found a match in {file}.", rows(raw.rows.len()), rows(raw.rows.len() - alone.len()))];
    if !alone.is_empty() {
        said.push(format!("Not checked: {} found none ({}), so the new cells are empty there.", rows(alone.len()), rows_words(&alone)));
    }
    let unused = used.iter().filter(|u| !**u).count();
    if unused > 0 {
        said.push(format!("{} of {file} matched nothing here and {} not added.", rows(unused), if unused == 1 { "is" } else { "are" }));
    }
    Ok(Made { raw: r, said, changed: false })
}

fn group(raw: &Raw, by: &[String], take: &[(Take, String)]) -> Result<Made, String> {
    let mut keys = vec![];
    for b in by {
        keys.push(find(raw, b)?);
    }
    let mut cols = vec![];
    for (t, name) in take {
        let c = find(raw, name)?;
        let n = numbers(raw, c);
        if !n.unsure.is_empty() {
            return Err(said_odd(raw, c, &n).join(" "));
        }
        if !raw.rows.is_empty() && n.v.iter().all(|v| v.is_nan()) {
            return Err(format!("{} holds no numbers, so it has no {}", raw.names[c], t.word()));
        }
        cols.push((*t, c, n));
    }
    // The groups in the order in which they are first seen.
    let mut order: Vec<(Vec<String>, Vec<usize>)> = vec![];
    let mut seen: HashMap<Vec<String>, usize> = HashMap::new();
    for (i, row) in raw.rows.iter().enumerate() {
        let k: Vec<String> = keys.iter().map(|c| row[*c].trim().to_string()).collect();
        let g = *seen.entry(k.clone()).or_insert_with(|| {
            order.push((k, vec![]));
            order.len() - 1
        });
        order[g].1.push(i);
    }
    let mut names: Vec<String> = keys.iter().map(|c| raw.names[*c].clone()).collect();
    names.push("rows".into());
    names.extend(cols.iter().map(|(t, c, _)| derived(&raw.names[*c], t.word())));
    for (i, n) in names.iter().enumerate() {
        if names[..i].iter().any(|m| m.eq_ignore_ascii_case(n)) {
            return Err(format!("two columns would be called {n}. Rename one first"));
        }
    }
    let mut out = vec![];
    for (k, members) in &order {
        let mut row = k.clone();
        row.push(members.len().to_string());
        for (t, c, n) in &cols {
            let mut v: Vec<f64> = members.iter().map(|i| n.v[*i]).filter(|v| !v.is_nan()).collect();
            v.sort_by(f64::total_cmp);
            let made = if v.is_empty() {
                members.iter().find_map(|i| n.wrong(&raw.rows[*i][*c])).unwrap_or_default()
            } else {
                num(match t {
                    Take::Mean => v.iter().sum::<f64>() / v.len() as f64,
                    Take::Sum => v.iter().sum(),
                    Take::Min => v[0],
                    Take::Max => v[v.len() - 1],
                    Take::Median => tidy::median(&v),
                })
            };
            row.push(made);
        }
        out.push(row);
    }
    let mut said = vec![format!("{} became {} {}, every row is in one. The column rows says how many.", rows(raw.rows.len()), out.len(), if out.len() == 1 { "group" } else { "groups" })];
    let mut told: Vec<usize> = vec![];
    for (_, c, n) in &cols {
        let left: Vec<usize> = (0..raw.rows.len()).filter(|i| n.v[*i].is_nan()).collect();
        if !left.is_empty() && !told.contains(c) {
            told.push(*c);
            said.push(format!("Not checked: {} with no number in {} ({}) {} not in its mean, sum, min, max or median.", rows(left.len()), raw.names[*c], rows_words(&left), if left.len() == 1 { "is" } else { "are" }));
        }
    }
    if order.iter().any(|g| g.0.iter().any(String::is_empty)) {
        said.push("Rows with an empty cell to group by are a group of their own.".into());
    }
    let mut r = raw.clone();
    r.names = names;
    r.rows = out;
    Ok(Made { raw: r, said, changed: true })
}

/// What one step of a run did.
#[derive(Debug, Clone)]
pub struct Done {
    pub line: String,
    pub before: usize,
    pub after: usize,
    pub said: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Run {
    /// The table after the last step that ran.
    pub raw: Raw,
    pub done: Vec<Done>,
    /// The step that did not run, and why. Steps after it did not run either.
    pub stopped: Option<String>,
    /// Rows are gone or values are other ones.
    pub changed: bool,
}

impl Run {
    /// The new table as text, with a note on top that says what was done.
    pub fn table(&self, source: &str, start_rows: usize) -> String {
        let steps = self.done.iter().map(|d| d.line.as_str()).collect::<Vec<_>>().join(". Then ");
        let note = format!("steps run on {source}: {steps}. {start_rows} rows in and {} rows out.", self.raw.rows.len());
        self.raw.write(Some((&note, self.changed)))
    }
}

/// Runs the steps one after the other. `load` reads the other table of a join.
pub fn run(start: &Raw, lines: &[String], load: &dyn Fn(&str) -> Result<Raw, String>) -> Run {
    let mut out = Run { raw: start.clone(), done: vec![], stopped: None, changed: false };
    for (i, line) in lines.iter().enumerate() {
        match Step::parse(line).and_then(|s| apply(&s, &out.raw, load)) {
            Ok(m) => {
                out.done.push(Done { line: line.clone(), before: out.raw.rows.len(), after: m.raw.rows.len(), said: m.said });
                out.changed |= m.changed;
                out.raw = m.raw;
            }
            Err(e) => {
                let rest = lines.len() - i - 1;
                let after = if rest == 0 { String::new() } else { format!(" The {rest} after it {} not run.", if rest == 1 { "was" } else { "were" }) };
                out.stopped = Some(format!("Step {} ({line}) no longer applies or cannot be read: {e}.{after}", i + 1));
                break;
            }
        }
    }
    out
}

/// Runs the steps on every .csv and .tsv file of `from`, and writes each new table under the same name into `to`. A file on
/// which a step no longer applies is not written and is said. Answers a line for each file, and whether all were written.
pub fn on_folder(lines: &[String], from: &std::path::Path, to: &std::path::Path, load: &dyn Fn(&str) -> Result<Raw, String>) -> Result<(Vec<String>, bool), String> {
    // The other table of a join or a stack is no data file of the folder.
    let others: Vec<String> = lines.iter().filter_map(|l| match Step::parse(l) {
        Ok(Step::Join { file, .. }) | Ok(Step::Stack { file }) => Some(file),
        _ => None,
    }).collect();
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(from).and_then(|d| d.map(|e| e.map(|e| e.path())).collect()).map_err(|e| format!("{}: {e}", from.display()))?;
    files.sort();
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    if from.canonicalize().ok() == to.canonicalize().ok() {
        return Err("the new tables need a folder of their own".into());
    }
    let (mut said, mut all, mut read) = (vec![], true, 0);
    for f in files.into_iter().filter(|f| f.is_file()) {
        let name = f.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let ending = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.starts_with('.') || others.contains(&name) {
            continue;
        }
        if !matches!(ending.as_str(), "csv" | "tsv") {
            // A workbook or a data file of another kind may hold rows that are then missing.
            if matches!(ending.as_str(), "xlsx" | "xlsm" | "xls" | "parquet" | "txt" | "dat" | "tab") {
                said.push(format!("{name}: not read, only .csv and .tsv files are."));
                all = false;
            }
            continue;
        }
        read += 1;
        let raw = match quarter_report::read_file(&f, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|b| Raw::read(&b)) {
            Ok(r) => r,
            Err(e) => {
                said.push(format!("{name}: not read: {e}"));
                all = false;
                continue;
            }
        };
        let done = run(&raw, lines, load);
        if let Some(why) = &done.stopped {
            said.push(format!("{name}: not written. {why}"));
            all = false;
            continue;
        }
        match crate::lists_out::write_new(&to.join(&name), done.table(&name, raw.rows.len()).as_bytes()) {
            Ok(()) => {
                let marks = done.done.iter().flat_map(|d| d.said.iter()).filter(|s| s.starts_with("Not checked")).count();
                let note = if raw.torn().is_some() { " The file may be cut: it ends without a line end." } else { "" };
                said.push(format!("{name}: {} rows in, {} out{}.{note}", raw.rows.len(), done.raw.rows.len(), if marks > 0 { ", with cells that were not checked" } else { "" }));
                all &= marks == 0 && note.is_empty();
            }
            Err(e) => {
                said.push(format!("{name}: not written: {e}"));
                all = false;
            }
        }
    }
    if read == 0 {
        return Err(format!("{} holds no .csv or .tsv file", from.display()));
    }
    Ok((said, all))
}

/// The steps of a saved file: every line that is not empty and not a remark.
pub fn lines_of(text: &str) -> Vec<String> {
    text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect()
}

/// A saved file of these steps.
pub fn file_of(lines: &[String]) -> String {
    format!("{HEAD}\n{}\n", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example_other(name: &str) -> Result<Raw, String> {
        if name == EXAMPLE_OTHER_NAME { Raw::read(EXAMPLE_OTHER.as_bytes()) } else { Err("not there".into()) }
    }

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_example_runs_and_counts_every_row() {
        let raw = Raw::read(EXAMPLE_DATA.as_bytes()).unwrap();
        let r = run(&raw, &lines(&EXAMPLE_STEPS), &example_other);
        assert_eq!(r.stopped, None);
        assert_eq!((r.done[0].before, r.done[0].after), (10, 8), "{:?}", r.done[0].said);
        assert_eq!((r.done[3].before, r.done[3].after), (8, 8), "a join keeps every row");
        assert_eq!(r.raw.names, ["supplier", "rows", "power mean (W)", "temperature max (degC)"]);
        assert!(r.changed && r.table("boards.csv", 10).starts_with(tidy::CHANGED));
    }

    #[test]
    fn sort_fill_condition_and_area_keep_every_row() {
        let raw = Raw::read(b"t (s),f (N)\n2,4\n0,0\n1,\n").unwrap();
        let r = run(&raw, &lines(&["sort by t (s)", "add work (J) = area of f (N) over t (s)", "fill empty f (N) with previous", "add big = if f (N) > 1 then yes else no"]), &example_other);
        assert!(r.stopped.is_some(), "N*s is not J");
        let r = run(&raw, &lines(&["sort by t (s)", "add push = area of f (N) over t (s)", "fill empty f (N) with previous", "add big = if f (N) > 1 then yes else no"]), &example_other);
        assert_eq!(r.stopped, None);
        assert_eq!(r.raw.names, ["t (s)", "f (N)", "push (N*s)", "big"]);
        assert_eq!(r.raw.rows, [["0", "0", "0", "no"], ["1", "0", "", "no"], ["2", "4", "4", "yes"]]);
    }

    #[test]
    fn a_folder_is_run_file_by_file_and_a_misfit_is_named() {
        let dir = std::env::temp_dir().join(format!("entropy-steps-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.csv"), "v\n1\n5\n").unwrap();
        std::fs::write(dir.join("b.csv"), "w\n1\n").unwrap();
        let (said, all) = on_folder(&lines(&["keep rows where v > 2"]), &dir, &dir.join("cleaned"), &example_other).unwrap();
        assert!(!all && said[0].starts_with("a.csv: 2 rows in, 1 out") && said[1].starts_with("b.csv: not written"), "{said:?}");
        assert!(!dir.join("cleaned").join("b.csv").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_step_reads_back_as_it_was_written() {
        for l in EXAMPLE_STEPS.into_iter().chain(["sort by a largest first", "remove repeated rows by a, b", "fill empty a with previous", "replace \"x\" with \"\" in a", "add r = round a to 2", "add s = if a >= 3 then hi else lo", "add d = slope of y over t", "pivot rows a cols b values c mean", "unpivot keep a", "stack other.csv", "drop rows where \"time to fail\" is empty", "rename a to b (s)", "add d = \"2\" - 3", "drop columns \"x, y\", z"]) {
            let s = Step::parse(l).unwrap();
            assert_eq!(Step::parse(&s.line()).unwrap(), s, "{l}");
        }
    }

    #[test]
    fn a_column_in_another_unit_stops_the_run() {
        let raw = Raw::read(b"speed (mph),n\n5,1\n").unwrap();
        let r = run(&raw, &lines(&["keep rows where speed (m/s) > 1"]), &example_other);
        assert!(r.stopped.as_deref().is_some_and(|s| s.contains("speed (mph)")), "{:?}", r.stopped);
        assert_eq!(r.raw.rows.len(), 1, "nothing was removed");
    }

    #[test]
    fn rows_without_a_number_are_counted_when_a_filter_removes_them() {
        let raw = Raw::read(b"id,v\n1,5\n2,\n3,x\n4,9\n").unwrap();
        let r = run(&raw, &lines(&["keep rows where v > 4"]), &example_other);
        assert_eq!(r.done[0].after, 2);
        assert!(r.done[0].said.iter().any(|s| s.starts_with("2 rows with no number")), "{:?}", r.done[0].said);
    }

    #[test]
    fn a_join_that_would_multiply_rows_stops() {
        let raw = Raw::read(b"id,v\na,1\n").unwrap();
        let other = |_: &str| Raw::read(b"id,w\na,1\na,2\n");
        let r = run(&raw, &lines(&["join o.csv on id"]), &other);
        assert!(r.stopped.as_deref().is_some_and(|s| s.contains("would become 2 rows")), "{:?}", r.stopped);
    }

    #[test]
    fn units_of_a_product_and_a_quotient_need_no_brackets() {
        assert_eq!(made_unit(Some("m/s"), '*', Some("s")).as_deref(), Some("m*s/s"));
        assert_eq!(made_unit(Some("V"), '/', Some("m/s")).as_deref(), Some("V*s/m"));
        assert_eq!(made_unit(Some("A"), '/', Some("A")), None);
        assert_eq!(made_unit(None, '/', Some("s")).as_deref(), Some("1/s"));
    }

    #[test]
    fn a_wrong_unit_of_a_new_column_is_refused() {
        let raw = Raw::read(b"u (V),i (A)\n2,3\n").unwrap();
        assert!(run(&raw, &lines(&["add p (kW) = u (V) * i (A)"]), &example_other).stopped.is_some());
        let r = run(&raw, &lines(&["add p = u (V) * i (A)"]), &example_other);
        assert_eq!((r.raw.names[2].as_str(), r.raw.rows[0][2].as_str()), ("p (V*A)", "6"));
    }
}
