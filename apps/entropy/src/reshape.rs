//! Putting tables together and into shape (jobs 23, 20, 26, 27, 85, 32 and 29): stack tables with the same columns, rename,
//! reorder and drop columns, clean text columns, read dates and times, line two series up in time, transform a skewed column,
//! and convert units.
//!
//! The same rules as [`crate::tidy`]: the file that is read is never changed, a table that comes out is a new file with a note
//! on top, and the note begins with [`tidy::CHANGED`] when a number that was measured is now another number or a row is gone
//! (then limits are not judged on it), and with [`tidy::MADE`] when only names, layout and new columns changed.
//!
//! Which command does which, and why:
//! - `stack`: rows are only put one below the other; a column that a file lacks is blank there and said. Made.
//! - `columns`: names and layout only. Made. A unit label that is changed by hand (`--relabel`) is Changed, because a limit
//!   written in the old unit would be held against numbers in the new one.
//! - `text`: Changed when a cell that was a number is another number (or a word became one), or when a result word (pass, fail)
//!   says something else; otherwise Made.
//! - `time`: new columns only. Made.
//! - `align`: Changed when rows were left out, rows were averaged or dropped into one time step, or a gap was filled.
//! - `transform`: a new column beside the old one. Made.
//! - `convert`: the numbers of a column are other numbers. Changed.

use std::collections::HashMap;

use crate::sheet;
use crate::yields::verdict;
use crate::tidy::{Cell, Out, Raw, Report, cell, civil, dated, derived, derived_in, finish, has_zone, iso, iso_own, marked, num, numbers, push_marked, rows_words, said_odd, said_wrong, shown, split_unit};

fn close_of(open: char) -> char {
    if open == '(' { ')' } else { ']' }
}

fn word(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// The lines that Entropy wrote above each table, once each.
fn union_history(raws: &[&Raw]) -> Vec<String> {
    let mut h: Vec<String> = vec![];
    for r in raws {
        for l in &r.history {
            if !h.contains(l) {
                h.push(l.clone());
            }
        }
    }
    h
}

fn push_text(r: &mut Raw, name: String, values: Vec<String>) -> Result<(), String> {
    if r.names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
        return Err(format!("the table already has a column {name}"));
    }
    r.names.push(name);
    for (row, v) in r.rows.iter_mut().zip(values) {
        row.push(v);
    }
    Ok(())
}

// ---------------------------------------------------------------- 23: stack tables

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Blank,
    Numbers,
    Dates,
    Text,
    Mixed,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Blank => "blank",
            Kind::Numbers => "numbers",
            Kind::Dates => "dates",
            Kind::Text => "text",
            Kind::Mixed => "a mix of numbers, dates and text",
        }
    }
}

fn kind_of(raw: &Raw, c: usize) -> Kind {
    let (mut nums, mut dates, mut words, mut given) = (0usize, 0usize, 0usize, 0usize);
    for r in &raw.rows {
        match cell(&r[c]) {
            Cell::Missing => continue,
            Cell::Number(_) | Cell::Unsure(..) => nums += 1,
            Cell::Odd => {
                if dated(&r[c], false).is_some() || dated(&r[c], true).is_some() {
                    dates += 1;
                } else {
                    words += 1;
                }
            }
        }
        given += 1;
    }
    if given == 0 {
        Kind::Blank
    } else if nums == given {
        Kind::Numbers
    } else if dates == given {
        Kind::Dates
    } else if words == given {
        Kind::Text
    } else {
        Kind::Mixed
    }
}

/// Tables with the same columns, one below the other. Columns are matched by their names (every character, capitals too),
/// never by their place. `parts` are the label of each table (its file name) and the table.
pub fn stack(parts: &[(String, Raw)], source_col: &str) -> Result<Report, String> {
    if parts.len() < 2 {
        return Err("stack needs two or more files".into());
    }
    let mut seen: Vec<&String> = vec![];
    for (l, _) in parts {
        if seen.contains(&l) {
            return Err(format!("{l} is named twice. Stacking a file on itself would only repeat its rows"));
        }
        seen.push(l);
    }
    let src = source_col.trim();
    if src.is_empty() || src.contains(['\n', '\r']) {
        return Err("--source-column needs a name".into());
    }
    let mut names: Vec<String> = vec![];
    for (label, raw) in parts {
        if raw.names.iter().any(|n| n.eq_ignore_ascii_case(src)) {
            return Err(format!("{label} already has a column {src}. Name the column that says the file with --source-column NAME"));
        }
        for n in &raw.names {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
    }
    let total: usize = parts.iter().map(|p| p.1.rows.len()).sum();
    let mut lines = vec![format!("{} tables stacked on their column names: {}. {total} rows, none left out.", parts.len(), parts.iter().map(|(l, r)| format!("{l} ({})", word(r.rows.len(), "row", "rows"))).collect::<Vec<_>>().join(", "))];
    let mut differ = 0usize;
    for (label, raw) in parts {
        for n in &names {
            if raw.names.contains(n) {
                continue;
            }
            differ += 1;
            let others: Vec<&str> = parts.iter().filter(|p| p.1.names.contains(n)).map(|p| p.0.as_str()).collect();
            lines.push(format!("Differs: column {n} is not in {label}, only in {}. Its {} stand blank there.", others.join(", "), word(raw.rows.len(), "row", "rows")));
            let (base, unit) = split_unit(n);
            let same_name = raw.names.iter().find(|m| {
                let (mb, mu) = split_unit(m);
                mb.eq_ignore_ascii_case(base) && mu.map(|x| x.1) != unit.map(|x| x.1)
            });
            if let Some(other) = same_name {
                lines.push(format!("Differs: {n} and {other} have the same name and not the same unit ({label} has {other}), so they are not put in one column. Convert one table with entropy convert, then stack."));
            } else if let Some(other) = raw.names.iter().find(|m| m.eq_ignore_ascii_case(n)) {
                lines.push(format!("Differs: {n} and {other} differ only in capitals, so they are two columns. Rename one with entropy columns, then stack."));
            }
        }
        let shared: Vec<&String> = names.iter().filter(|n| raw.names.contains(n)).collect();
        let own: Vec<&String> = raw.names.iter().collect();
        if shared != own {
            lines.push(format!("{label} has its columns in another order than the others. They were matched by name."));
        }
    }
    for n in &names {
        let ks: Vec<(&str, Kind)> = parts.iter().filter_map(|(l, r)| r.names.iter().position(|m| m == n).map(|c| (l.as_str(), kind_of(r, c)))).collect();
        let real: Vec<&(&str, Kind)> = ks.iter().filter(|k| k.1 != Kind::Blank).collect();
        for k in &real {
            if k.1 == Kind::Mixed {
                differ += 1;
                lines.push(format!("Differs: column {n} is {} in {}.", k.1.word(), k.0));
            }
        }
        if let Some(first) = real.first() {
            if real.iter().any(|k| k.1 != first.1) {
                differ += 1;
                lines.push(format!("Differs: column {n} is {}.", real.iter().map(|k| format!("{} in {}", k.1.word(), k.0)).collect::<Vec<_>>().join(", ")));
            }
        }
    }
    let mut torn = false;
    for (label, raw) in parts {
        if let Some(t) = raw.torn() {
            torn = true;
            lines.push(format!("Not checked: {label}: {t}."));
        }
    }
    let mut rows: Vec<Vec<String>> = vec![];
    for (label, raw) in parts {
        let at: Vec<Option<usize>> = names.iter().map(|n| raw.names.iter().position(|m| m == n)).collect();
        for r in &raw.rows {
            let mut row: Vec<String> = at.iter().map(|a| a.map_or(String::new(), |i| r[i].clone())).collect();
            row.push(label.clone());
            rows.push(row);
        }
    }
    let mut out_names = names.clone();
    out_names.push(src.to_string());
    let all: Vec<&Raw> = parts.iter().map(|p| &p.1).collect();
    let r = Raw { names: out_names, rows, delim: parts[0].1.delim, history: union_history(&all), unended: torn };
    let note = format!("{} tables stacked on their column names ({}). {total} rows, none left out. The column {src} says which file each row came from.{}", parts.len(), parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(" and "), if differ > 0 { format!(" The tables were not alike: {} so blank cells stand where a file had no such column.", word(differ, "difference is said above,", "differences are said above,")) } else { String::new() });
    let out = Some(Out { said: format!("{total} rows from {} files, column {src} says the file", parts.len()), raw: r, note, blocks: false });
    let code = if differ > 0 || torn { 5 } else { 0 };
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 20: rename, reorder, drop

/// `renames`: (old name, new name). `order`: the names, as they are after renaming, that come first. `drop`: names to leave
/// out. A unit at the end of a name stays with it: renaming "Speed (m/s)" to "v" gives "v (m/s)".
pub fn columns(raw: &Raw, renames: &[(String, String)], order: Option<&str>, drop: Option<&str>, relabel: bool, source: &str) -> Result<Report, String> {
    if renames.is_empty() && order.is_none() && drop.is_none() {
        return Err("give --rename OLD=NEW, --order A,B,C or --drop A,B, or more than one".into());
    }
    let n = raw.names.len();
    let mut dropped: Vec<usize> = vec![];
    if let Some(d) = drop {
        for c in raw.cols(d)? {
            if dropped.contains(&c) {
                return Err(format!("{} is named twice in --drop", raw.names[c]));
            }
            dropped.push(c);
        }
    }
    if dropped.len() == n {
        return Err("every column would be dropped, and nothing would be left".into());
    }
    let mut names: Vec<String> = raw.names.clone();
    let mut lines = vec![];
    let mut said: Vec<String> = vec![];
    let mut blocks = false;
    let mut renamed: Vec<usize> = vec![];
    for (old, new) in renames {
        let c = raw.col(old)?;
        if dropped.contains(&c) {
            return Err(format!("{} is dropped, so it cannot be renamed", raw.names[c]));
        }
        if renamed.contains(&c) {
            return Err(format!("{} is renamed twice", raw.names[c]));
        }
        renamed.push(c);
        let new = new.trim();
        if new.is_empty() || new.contains(['\n', '\r']) {
            return Err(format!("the new name of {} is empty or runs over two lines", raw.names[c]));
        }
        let old_unit = split_unit(&raw.names[c]).1.map(|x| (x.0, x.1.to_string()));
        let new_unit = split_unit(new).1.map(|x| x.1.to_string());
        let mut final_name = new.to_string();
        match (old_unit, new_unit) {
            (Some((b, u)), None) => {
                final_name = format!("{new} {b}{u}{}", close_of(b));
                lines.push(format!("{} keeps its unit {u}: the new name is {final_name}.", raw.names[c]));
            }
            (Some((_, a)), Some(b)) if a != b => {
                if !relabel {
                    return Err(format!("{} is in {a} and the new name says {b}. A new name does not convert anything. Convert with entropy convert, give the new name without a unit to keep {a}, or add --relabel if the old unit was wrong", raw.names[c]));
                }
                blocks = true;
                lines.push(format!("The unit of {} was written {a} and is now written {b}. No value was converted. Limits are not judged on the new table unless checks.toml says changed = \"allowed\".", raw.names[c]));
            }
            _ => {}
        }
        said.push(format!("{} to {final_name}", raw.names[c]));
        names[c] = final_name;
    }
    let kept: Vec<usize> = (0..n).filter(|c| !dropped.contains(c)).collect();
    for (i, a) in kept.iter().enumerate() {
        for b in &kept[i + 1..] {
            if names[*a].eq_ignore_ascii_case(&names[*b]) {
                return Err(format!("columns {} and {} would both be called {}{}", a + 1, b + 1, names[*a], if names[*a] == names[*b] { "" } else { " (the names differ only in capitals, and Entropy treats them as one)" }));
            }
        }
    }
    let mut seq: Vec<usize> = vec![];
    if let Some(o) = order {
        for want in o.split(',') {
            let w = want.trim();
            let found = kept.iter().find(|c| names[**c].eq_ignore_ascii_case(w));
            let Some(c) = found else {
                let gone = dropped.iter().any(|d| raw.names[*d].eq_ignore_ascii_case(w));
                return Err(format!("there is no column {w} to put in order{}. The columns are {}", if gone { " (it is dropped)" } else { "" }, kept.iter().map(|c| names[*c].clone()).collect::<Vec<_>>().join(", ")));
            };
            if seq.contains(c) {
                return Err(format!("{w} is named twice in --order"));
            }
            seq.push(*c);
        }
    }
    let first_n = seq.len();
    for c in &kept {
        if !seq.contains(c) {
            seq.push(*c);
        }
    }
    let r = Raw { names: seq.iter().map(|c| names[*c].clone()).collect(), rows: raw.rows.iter().map(|row| seq.iter().map(|c| row[*c].clone()).collect()).collect(), delim: raw.delim, history: raw.history.clone(), unended: raw.unended };
    let mut parts: Vec<String> = vec![];
    if !said.is_empty() {
        parts.push(format!("renamed {}", said.join("; ")));
    }
    if !dropped.is_empty() {
        parts.push(format!("dropped {}", dropped.iter().map(|c| raw.names[*c].clone()).collect::<Vec<_>>().join(", ")));
    }
    if first_n > 0 {
        parts.push(format!("put first, in this order: {}", seq[..first_n].iter().map(|c| names[*c].clone()).collect::<Vec<_>>().join(", ")));
    }
    lines.insert(0, format!("Columns of {source}: {}. {} rows, none left out. The values are as they were.", parts.join("; "), raw.rows.len()));
    lines.push(format!("Now {} columns: {}.", r.names.len(), r.names.join(", ")));
    let note = format!("columns of {source} {}. {} rows, none left out, values untouched.", parts.join("; "), raw.rows.len());
    let out = Some(Out { said: format!("{} rows, {} columns", raw.rows.len(), r.names.len()), raw: r, note, blocks });
    let (lines, code) = finish(lines, raw, 0, false);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 26: clean text columns

#[derive(Clone, Copy)]
enum Case {
    Lower,
    Upper,
    Title,
}

fn title(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if start {
                out.extend(ch.to_uppercase());
            } else {
                out.extend(ch.to_lowercase());
            }
            start = false;
        } else {
            out.push(ch);
            start = ch.is_whitespace() || matches!(ch, '-' | '/' | '(');
        }
    }
    out
}

fn pattern(flag: &str, p: &str) -> Result<regex::Regex, String> {
    regex::Regex::new(p).map_err(|e| format!("{flag}: \"{p}\" is not a pattern that is understood ({})", e.to_string().lines().last().unwrap_or("").trim()))
}

/// Trim, change case, replace by a pattern, then take a part out by a pattern or split at a sign. In this order. Trim, case and
/// replace change the column; extract and split make new columns and leave it as it is.
pub fn text(raw: &Raw, col: &str, trim: bool, case: Option<&str>, replace: Option<&str>, with: &str, extract: Option<&str>, split: Option<&str>, into: &[String], source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    if !trim && case.is_none() && replace.is_none() && extract.is_none() && split.is_none() {
        return Err("give --trim, --case lower|upper|title, --replace PATTERN [--with TEXT], --extract PATTERN or --split SIGN --into A,B, or more than one".into());
    }
    let mode = match case {
        None => None,
        Some("lower") => Some(Case::Lower),
        Some("upper") => Some(Case::Upper),
        Some("title") => Some(Case::Title),
        Some(o) => return Err(format!("--case is lower, upper or title, not \"{o}\"")),
    };
    let re = replace.map(|p| pattern("--replace", p)).transpose()?;
    let ex = extract.map(|p| pattern("--extract", p)).transpose()?;
    if split.is_some() == into.is_empty() {
        return Err("--split SIGN and --into A,B (the names of the new columns) go together".into());
    }
    if let Some(s) = split && s.is_empty() {
        return Err("--split needs a sign that is not empty".into());
    }
    if split.is_some() && into.len() < 2 {
        return Err("--into needs at least two names: a split makes two parts or more".into());
    }
    let mut fresh: Vec<String> = vec![];
    if ex.is_some() {
        fresh.push(derived(&raw.names[c], "extract"));
    }
    fresh.extend(into.iter().map(|n| n.trim().to_string()));
    for (i, f) in fresh.iter().enumerate() {
        if f.is_empty() || f.contains(['\n', '\r']) {
            return Err("a new column needs a name that is not empty".into());
        }
        if raw.names.iter().any(|n| n.eq_ignore_ascii_case(f)) || fresh[..i].iter().any(|n| n.eq_ignore_ascii_case(f)) {
            return Err(format!("the table already has a column {f}, or it is named twice"));
        }
    }
    let total = raw.rows.len();
    let mut r = raw.clone();
    let (mut changed, mut measured, mut first) = (0usize, false, String::new());
    let mut cleaned: Vec<String> = Vec::with_capacity(total);
    for (i, row) in raw.rows.iter().enumerate() {
        let old = &row[c];
        let mut s = old.clone();
        if trim {
            s = s.trim().to_string();
        }
        match mode {
            Some(Case::Lower) => s = s.to_lowercase(),
            Some(Case::Upper) => s = s.to_uppercase(),
            Some(Case::Title) => s = title(&s),
            None => {}
        }
        if let Some(re) = &re {
            s = re.replace_all(&s, with).into_owned();
        }
        if s != *old {
            changed += 1;
            if first.is_empty() {
                first = format!("row {}: {} became {}", i + 1, shown(old), shown(&s));
            }
            let (a, b) = (cell(old), cell(&s));
            let num_a = matches!(a, Cell::Number(_) | Cell::Unsure(..));
            let num_b = matches!(b, Cell::Number(_) | Cell::Unsure(..));
            measured |= match (a, b) {
                (Cell::Number(x), Cell::Number(y)) => x != y,
                // A word that says pass or fail and now says something else is another result.
                _ => num_a || num_b || verdict(old) != verdict(&s),
            };
            // A mark such as null or a dash that is taken away leaves an empty cell or a word, and neither says that a reading went wrong.
            measured |= marked(old).is_some() && marked(&s).is_none();
        }
        r.rows[i][c] = s.clone();
        cleaned.push(s);
    }
    let mut lines = vec![];
    let mut did: Vec<String> = vec![];
    if trim {
        did.push("trimmed".into());
    }
    if let Some(m) = case {
        did.push(format!("{m} case"));
    }
    if let Some(p) = replace {
        did.push(format!("pattern {p} replaced by \"{with}\""));
    }
    lines.push(format!("{}: {} of {} changed{}.", raw.names[c], word(changed, "cell", "cells"), total, if first.is_empty() { String::new() } else { format!(", the first is {first}") }));
    if trim {
        lines.push("Trim takes away spaces, tabs and line ends at both ends of a cell.".into());
    }
    if matches!(mode, Some(Case::Title)) {
        lines.push("Title case: the first letter of each word, after a space, a hyphen, a slash or a bracket, is a capital, the rest small.".into());
    }
    if replace.is_some() {
        lines.push("Patterns are those of the Rust regex crate (like RE2): every match is replaced, $1 is the first group, $$ is a dollar sign.".into());
    }
    let mut open = false;
    if let Some(re) = &ex {
        let mut missed = 0usize;
        let vals: Vec<String> = cleaned.iter().map(|s| {
            let got = re.captures(s).and_then(|k| if re.captures_len() > 1 { k.get(1) } else { k.get(0) }).map(|m| m.as_str().to_string());
            if got.is_none() {
                missed += 1;
            }
            got.or_else(|| marked(s)).unwrap_or_default()
        }).collect();
        let name = fresh[0].clone();
        push_text(&mut r, name.clone(), vals)?;
        lines.push(format!("{name}: the {} of the pattern {} in each cell, blank where it is not found; {} of {} had no match.{}", if re.captures_len() > 1 { "first group" } else { "match" }, extract.unwrap_or(""), missed, total, if cleaned.iter().any(|s| marked(s).is_some()) { " A cell such as null or a dash is written again instead of a blank." } else { "" }));
        did.push(format!("{name} extracted"));
        open |= missed > 0;
    }
    if let Some(sep) = split {
        let k = into.len();
        let mut short = 0usize;
        let mut cols: Vec<Vec<String>> = vec![Vec::with_capacity(total); k];
        for s in &cleaned {
            // Each part of a mark such as null or a dash is that mark: an empty cell would not say that a reading went wrong.
            if let Some(m) = marked(s) {
                short += 1;
                cols.iter_mut().for_each(|col| col.push(m.clone()));
                continue;
            }
            let parts: Vec<&str> = s.splitn(k, sep).collect();
            if parts.len() < k && !s.trim().is_empty() {
                short += 1;
            }
            for (j, col) in cols.iter_mut().enumerate() {
                let p = parts.get(j).copied().unwrap_or("");
                col.push(if trim { p.trim().to_string() } else { p.to_string() });
            }
        }
        let first_new = if extract.is_some() { 1 } else { 0 };
        for (j, vals) in cols.into_iter().enumerate() {
            push_text(&mut r, fresh[first_new + j].clone(), vals)?;
        }
        lines.push(format!("Split at \"{sep}\" into {}: at most {k} parts, the last one keeps the rest; {} of {} had fewer parts, and the parts that are missing are blank.{}", into.iter().map(|n| n.trim()).collect::<Vec<_>>().join(", "), short, total, if trim { " Each part is trimmed." } else { "" }));
        did.push(format!("split into {}", into.join(" and ")));
        open |= short > 0;
    }
    if changed == 0 && did.len() == usize::from(trim) + usize::from(case.is_some()) + usize::from(replace.is_some()) {
        lines.push("No cell was changed.".into());
    }
    if measured {
        lines.push("Some cells are another number or another result now (pass, fail), or no longer say that a reading went wrong, so limits are not judged on the new table unless checks.toml says changed = \"allowed\".".into());
    }
    let note = format!("column {} of {source}: {}. {} of {total} cells changed, {total} rows, none left out.{}", raw.names[c], did.join("; "), changed, if measured { " Numbers or results were changed." } else { "" });
    let out = Some(Out { said: format!("{total} rows, {} cells changed", changed), raw: r, note, blocks: measured });
    let (lines, code) = finish(lines, raw, 0, open);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 27: dates and times

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn weeks_in_year(y: i64) -> i64 {
    let p = |y: i64| (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)).rem_euclid(7);
    if p(y) == 4 || p(y - 1) == 3 { 53 } else { 52 }
}

/// The ISO 8601 week number: weeks begin on Monday, and week 1 is the one with the first Thursday of the year.
fn iso_week(y: i64, doy: i64, wd: i64) -> i64 {
    let w = (doy - wd + 10) / 7;
    if w < 1 {
        weeks_in_year(y - 1)
    } else if w > weeks_in_year(y) {
        1
    } else {
        w
    }
}

pub const PARTS: [&str; 9] = ["year", "month", "day", "hour", "minute", "second", "weekday", "dayofyear", "week"];

fn part_value(secs: f64, part: &str) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    let dn = (secs / 86_400.).floor() as i64;
    let wd = (dn + 3).rem_euclid(7) + 1;
    let doy = days_from_civil(y, m, d) - days_from_civil(y, 1, 1) + 1;
    match part {
        "year" => y.to_string(),
        "month" => m.to_string(),
        "day" => d.to_string(),
        "hour" => h.to_string(),
        "minute" => mi.to_string(),
        "second" => (s.floor() as i64).to_string(),
        "weekday" => wd.to_string(),
        "dayofyear" => doy.to_string(),
        _ => iso_week(y, doy, wd).to_string(),
    }
}

fn cut_text(secs: f64, cut: &str, zone: bool) -> String {
    match cut {
        "minute" => iso((secs / 60.).floor() * 60., true, zone),
        "hour" => iso((secs / 3600.).floor() * 3600., true, zone),
        "day" => iso((secs / 86_400.).floor() * 86_400., false, false),
        _ => {
            let (y, m, ..) = civil(secs);
            format!("{y:04}-{m:02}")
        }
    }
}

const ZONE_WORDS: &str = "Times with a zone (Z or +02:00) are converted to UTC and written with Z, and hours and days are UTC ones; UTC has no daylight saving. Names of zones such as Europe/Berlin are not understood.";
const WALL_WORDS: &str = "These times have no zone, so they are kept on the clock they are written on: no time zone and no daylight saving is assumed or applied. A day of 23 or 25 hours, and the hour that comes twice in autumn, are not seen.";

/// Parses the dates of a column and adds: the date written plainly (always), the date cut to `cut` (minute, hour, day or month)
/// and the `parts` (year, month, day, hour, minute, second, weekday as 1 Monday to 7 Sunday, dayofyear, week as the ISO week).
/// `said` is true for a day first order and false for month first, when the person said which.
pub fn time(raw: &Raw, col: &str, said: Option<bool>, cut: Option<&str>, parts: &[String], source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let name = raw.names[c].clone();
    if let Some(k) = cut && !matches!(k, "minute" | "hour" | "day" | "month") {
        return Err(format!("--cut is minute, hour, day or month, not \"{k}\""));
    }
    for (i, p) in parts.iter().enumerate() {
        if !PARTS.contains(&p.as_str()) {
            return Err(format!("the part \"{p}\" is not known. They are {}", PARTS.join(", ")));
        }
        if parts[..i].contains(p) {
            return Err(format!("the part {p} is named twice"));
        }
    }
    let total = raw.rows.len();
    let cells: Vec<&str> = raw.rows.iter().map(|r| r[c].as_str()).collect();
    let given: Vec<usize> = (0..total).filter(|i| !matches!(cell(cells[*i]), Cell::Missing)).collect();
    if given.is_empty() {
        return Err(format!("{name} is blank in every row"));
    }
    let readable = given.iter().filter(|i| dated(cells[**i], false).is_some() || dated(cells[**i], true).is_some()).count();
    if readable == 0 {
        return Err(format!("{name} holds no dates or times. They are written 2026-12-14, 2026-12-14 08:30:15 or 14/12/2026"));
    }
    let both: Vec<usize> = given.iter().copied().filter(|i| matches!((dated(cells[*i], false), dated(cells[*i], true)), (Some(a), Some(b)) if a != b)).collect();
    let only_day = given.iter().filter(|i| dated(cells[**i], true).is_some() && dated(cells[**i], false).is_none()).count();
    let only_month = given.iter().filter(|i| dated(cells[**i], false).is_some() && dated(cells[**i], true).is_none()).count();
    let ask = |why: String| -> Result<Report, String> {
        let (lines, code) = finish(vec![format!("Asked: {name}: {why} Nothing was written.")], raw, 5, false);
        Ok(Report { lines, out: None, code })
    };
    let order = if let Some(o) = said {
        o
    } else if only_day > 0 && only_month > 0 {
        return ask(format!("some dates can only be day first and some only month first ({only_day} and {only_month} cells). Say which is meant with --day-first or --month-first."));
    } else if only_day > 0 {
        true
    } else if only_month > 0 {
        false
    } else if let Some(i) = both.first() {
        return ask(format!("dates such as {} (row {}) may be {} or {}. Say --day-first or --month-first.", shown(cells[*i]), i + 1, iso(dated(cells[*i], true).unwrap_or(0.), false, false), iso(dated(cells[*i], false).unwrap_or(0.), false, false)));
    } else {
        false
    };
    let parsed: Vec<Option<f64>> = (0..total).map(|i| if given.contains(&i) { dated(cells[i], order) } else { None }).collect();
    let odd: Vec<usize> = given.iter().copied().filter(|i| parsed[*i].is_none()).collect();
    let zoned = given.iter().filter(|i| parsed[**i].is_some() && has_zone(cells[**i])).count();
    let read = given.len() - odd.len();
    if zoned > 0 && zoned < read {
        return Err(format!("{zoned} of the {read} times in {name} have a zone and the others have none, so they cannot be put on one clock. Give all of them a zone or none"));
    }
    let zone = zoned > 0;
    let with_time = parsed.iter().flatten().any(|s| s.rem_euclid(86_400.) != 0.);
    let mut r = raw.clone();
    let mut added: Vec<String> = vec![];
    let mut fresh = |r: &mut Raw, what: &str, vals: Vec<String>| -> Result<(), String> {
        let n = derived(&name, what);
        push_text(r, n.clone(), vals)?;
        added.push(n);
        Ok(())
    };
    // A cell such as null or a dash is written again: an empty one would only say that nothing was taken.
    let none = |i: usize| marked(cells[i]).unwrap_or_default();
    fresh(&mut r, if zone { "utc" } else { "iso" }, parsed.iter().enumerate().map(|(i, p)| p.map_or_else(|| none(i), |s| iso_own(cells[i], order, s, with_time, zone))).collect())?;
    if let Some(k) = cut {
        fresh(&mut r, format!("cut {k}").as_str(), parsed.iter().enumerate().map(|(i, p)| p.map_or_else(|| none(i), |s| cut_text(s, k, zone))).collect())?;
    }
    for p in parts {
        fresh(&mut r, p.as_str(), parsed.iter().enumerate().map(|(i, v)| v.map_or_else(|| none(i), |s| part_value(s, p))).collect())?;
    }
    let blank = total - read;
    let mut lines = vec![format!("{name}: {} read as dates, {} first{}, {} blank or not a date. New columns: {}.", word(read, "cell", "cells"), if order { "day" } else { "month" }, if said.is_some() { " (as you said)" } else { "" }, blank, added.join(", "))];
    if let Some(i) = odd.first() {
        lines.push(format!("Not checked: {} of {name} {} no date, the first is row {} {}: {} blank in the new columns.", odd.len(), if odd.len() == 1 { "is" } else { "are" }, i + 1, shown(cells[*i]), if odd.len() == 1 { "it is" } else { "they are" }));
    }
    lines.push(if zone { ZONE_WORDS.into() } else { WALL_WORDS.to_string() });
    if let Some(k) = cut {
        lines.push(format!("Cut to the {k}: the start of the {k} the time lies in, as the clock reads (earlier, never later){}.", if k == "day" || k == "month" { "; written as a date without a time" } else { "" }));
    }
    if parts.iter().any(|p| p == "weekday") {
        lines.push("weekday: 1 is Monday, 7 is Sunday (ISO 8601). week: the ISO week number, weeks begin on Monday and week 1 has the first Thursday of the year; the week's own year can differ from the year near New Year.".into());
    }
    if parts.iter().any(|p| p == "second") {
        lines.push("second: whole seconds, a fraction is cut off.".into());
    }
    let note = format!("columns added to {source} from {name}: {}. {total} rows, none left out. {}", added.join("; "), if zone { "Times with a zone are in UTC." } else { "No time zone and no daylight saving assumed." });
    let out = Some(Out { said: format!("{total} rows, new {}: {}", if added.len() == 1 { "column" } else { "columns" }, added.join(", ")), raw: r, note, blocks: false });
    let (lines, code) = finish(lines, raw, 0, !odd.is_empty());
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 85: line two series up in time

pub struct Side<'a> {
    pub label: &'a str,
    pub raw: &'a Raw,
    pub time: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bin {
    Mean,
    First,
    Last,
}

impl Bin {
    pub fn parse(s: &str) -> Result<Bin, String> {
        Ok(match s {
            "mean" => Bin::Mean,
            "first" => Bin::First,
            "last" => Bin::Last,
            _ => return Err(format!("--bin is mean, first or last, not \"{s}\"")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FillHow {
    Previous,
    Linear,
}

impl FillHow {
    pub fn parse(s: &str) -> Result<FillHow, String> {
        Ok(match s {
            "previous" => FillHow::Previous,
            "linear" => FillHow::Linear,
            _ => return Err(format!("--fill is previous or linear, not \"{s}\"")),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum V {
    No,
    Num(f64),
    Words(String),
    /// A column of numbers has no number here, and a cell says that a reading went wrong: its word.
    Wrong(String),
}

struct Times {
    dates: bool,
    zone: bool,
    t: Vec<Option<f64>>,
    left: Vec<usize>,
}

fn read_times(label: &str, raw: &Raw, c: usize) -> Result<Times, String> {
    let (mut nums, mut dates, mut zones) = (0usize, 0usize, 0usize);
    let mut t: Vec<Option<f64>> = vec![];
    let mut left: Vec<usize> = vec![];
    let n = numbers(raw, c);
    for (i, r) in raw.rows.iter().enumerate() {
        let s = &r[c];
        if !n.v[i].is_nan() {
            nums += 1;
            t.push(Some(n.v[i]));
            continue;
        }
        match cell(s) {
            Cell::Number(_) | Cell::Missing | Cell::Unsure(..) => {
                left.push(i);
                t.push(None);
            }
            Cell::Odd => match sheet::year_first(s) {
                Some(v) => {
                    dates += 1;
                    if has_zone(s) {
                        zones += 1;
                    }
                    t.push(Some(v));
                }
                None => {
                    left.push(i);
                    t.push(None);
                }
            },
        }
    }
    if nums > 0 && dates > 0 {
        return Err(format!("the time column {} of {label} mixes numbers and dates", raw.names[c]));
    }
    if nums + dates == 0 {
        return Err(format!("the time column {} of {label} holds no time. Dates are written year first (2026-12-14 08:30:15), or the time is a number", raw.names[c]));
    }
    if zones > 0 && zones < dates {
        return Err(format!("some times of {label} have a zone and some have none, so they cannot be put on one clock"));
    }
    Ok(Times { dates: dates > 0, zone: zones > 0, t, left })
}

fn step_of(s: &str, dates: bool) -> Result<f64, String> {
    let t = s.trim();
    if !dates {
        return t.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.).ok_or_else(|| format!("--every needs a number above 0, in the unit of the time column, not \"{s}\""));
    }
    let bad = || format!("--every needs a number and a unit for dates: 500ms, 30s, 5min, 1h or 1d, not \"{s}\"");
    let at = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).ok_or_else(bad)?;
    let (n, u) = t.split_at(at);
    let n: f64 = n.parse().map_err(|_| bad())?;
    let mult = match u {
        "ms" => 0.001,
        "s" => 1.,
        "min" => 60.,
        "h" => 3600.,
        "d" => 86_400.,
        _ => return Err(bad()),
    };
    let step = n * mult;
    if step.is_finite() && step > 0. { Ok(step) } else { Err(bad()) }
}

/// The step that a time lies in, counted from 0. Dates are seconds since 1970 near 1.8e9, where a number is only good to
/// 2.4e-7, so 10:00:00.1 divided by 0.1 fell into the step before. They are counted in whole microseconds, `step` too. For
/// numbers, a time that is a whole multiple of the step up to the rounding of the two is that multiple.
fn step_at(t: f64, step: f64, dates: bool) -> i64 {
    if dates {
        return ((t * 1e6).round() as i64).div_euclid((step * 1e6).round() as i64);
    }
    let q = t / step;
    if (q - q.round()).abs() <= (4. * f64::EPSILON * q.abs()).max(1e-9) { q.round() as i64 } else { q.floor() as i64 }
}

/// A time that is a number, as the new table has it. Twelve digits are enough for most, and seconds since 1970 with thousandths have
/// 13: two steps were written alike. A time of a file keeps its own digits, and one of a step (`step`) the decimals of the step.
fn time_text(t: f64, step: Option<f64>) -> String {
    let short = num(t);
    if short.parse() == Ok(t) {
        return short;
    }
    let Some(step) = step else { return t.to_string() };
    let places = step.to_string().split_once('.').map_or(0, |x| x.1.len());
    let s = format!("{t:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

struct Cols {
    idx: usize,
    name: String,
    numeric: bool,
    v: Vec<f64>,
    /// For a column of numbers, what [`crate::tidy::Nums::wrong`] says of each row.
    wrong: Vec<Option<String>>,
}

fn side_cols(raw: &Raw, time: usize, lines: &mut Vec<String>, open: &mut bool) -> Vec<Cols> {
    let mut out = vec![];
    for c in 0..raw.names.len() {
        if c == time {
            continue;
        }
        let n = numbers(raw, c);
        let valid = n.v.iter().filter(|x| !x.is_nan()).count();
        let bad = n.odd.len() + n.unsure.len();
        let numeric = bad == 0 || valid > bad;
        if numeric && bad > 0 {
            lines.extend(said_odd(raw, c, &n));
            *open = true;
        }
        let wrong: Vec<Option<String>> = if numeric { raw.rows.iter().map(|r| n.wrong(&r[c])).collect() } else { vec![] };
        lines.extend(said_wrong(&raw.names[c], &wrong));
        out.push(Cols { idx: c, name: raw.names[c].clone(), numeric, v: n.v, wrong });
    }
    out
}

struct Slot {
    t: f64,
    a: Vec<usize>,
    b: Vec<usize>,
}

fn pick(rows: &[usize], col: &Cols, raw: &Raw, bin: Bin) -> V {
    if col.numeric {
        let vals: Vec<f64> = rows.iter().map(|i| col.v[*i]).filter(|x| !x.is_nan()).collect();
        if vals.is_empty() {
            return rows.iter().find_map(|i| col.wrong[*i].clone()).map_or(V::No, V::Wrong);
        }
        return V::Num(match bin {
            Bin::Mean => vals.iter().sum::<f64>() / vals.len() as f64,
            Bin::First => vals[0],
            Bin::Last => vals[vals.len() - 1],
        });
    }
    let words: Vec<&String> = rows.iter().map(|i| &raw.rows[*i][col.idx]).filter(|s| !s.trim().is_empty()).collect();
    match (bin, words.first(), words.last()) {
        (Bin::Last, _, Some(w)) => V::Words((*w).clone()),
        (_, Some(w), _) => V::Words((*w).clone()),
        _ => V::No,
    }
}

/// Two series lined up in time. Without `every` the times must match exactly, and a time that only one of them has stands in a
/// row of its own with blanks for the other. With `every` (a step: 30s, 5min, 1h, 1d for dates, a number for numbers) both are cut
/// into steps from 0, several rows in one step are combined by `bin` (mean unless said), and a step with nothing in it is a row
/// of blanks. Nothing is filled unless `fill` says so.
pub fn align(a: &Side, b: &Side, every: Option<&str>, bin: Option<Bin>, fill: Option<FillHow>) -> Result<Report, String> {
    if every.is_none() && bin.is_some() {
        return Err("--bin needs --every: without steps no rows are combined".into());
    }
    let (ca, cb) = (a.raw.col(a.time)?, b.raw.col(b.time)?);
    let (ta, tb) = (read_times(a.label, a.raw, ca)?, read_times(b.label, b.raw, cb)?);
    if ta.dates != tb.dates {
        return Err(format!("the time of {} is {} and the time of {} is {}: they cannot be lined up", a.label, if ta.dates { "dates" } else { "numbers" }, b.label, if tb.dates { "dates" } else { "numbers" }));
    }
    if ta.zone != tb.zone {
        return Err(format!("the times of {} have {} zone and those of {} have {}, so they are not on one clock", a.label, if ta.zone { "a" } else { "no" }, b.label, if tb.zone { "a" } else { "no" }));
    }
    let dates = ta.dates;
    // 59 s and 59 ms are one number and two times.
    if let Some(said) = crate::mixed::headings_apart((a.label, a.raw.names[ca].as_str()), (b.label, b.raw.names[cb].as_str())).filter(|_| !dates) {
        return Err(format!("the two time columns do not give one unit: {said}. Bring them to one unit and write it in both headings first"));
    }
    let mode = bin.unwrap_or(Bin::Mean);
    let mut lines: Vec<String> = vec![];
    let mut open = false;
    let cols_a = side_cols(a.raw, ca, &mut lines, &mut open);
    let cols_b = side_cols(b.raw, cb, &mut lines, &mut open);
    if every.is_some() && mode == Bin::Mean {
        for (side, cols) in [(a, &cols_a), (b, &cols_b)] {
            if let Some(w) = cols.iter().find(|c| !c.numeric) {
                return Err(format!("{} of {} holds words, and a mean of words is none. Use --bin first or --bin last, or drop the column with entropy columns", w.name, side.label));
            }
        }
    }
    if fill == Some(FillHow::Linear) {
        for (side, cols) in [(a, &cols_a), (b, &cols_b)] {
            if let Some(w) = cols.iter().find(|c| !c.numeric) {
                return Err(format!("--fill linear needs numbers, and {} of {} holds words. Use --fill previous", w.name, side.label));
            }
        }
    }
    // The grid of times, and which rows of each series fall on each time.
    let mut slots: Vec<Slot> = vec![];
    let mut of_step = None;
    if let Some(e) = every {
        let step = step_of(e, dates)?;
        of_step = Some(step);
        let micros = step * 1e6;
        if dates && (micros.round() < 1. || (micros - micros.round()).abs() > 1e-9 * micros) {
            return Err(format!("steps of {e} are no whole number of microseconds, and dates are placed by microseconds. Take another step"));
        }
        let key = |t: f64| step_at(t, step, dates);
        let all: Vec<i64> = ta.t.iter().chain(tb.t.iter()).flatten().map(|t| key(*t)).collect();
        let (Some(k0), Some(k1)) = (all.iter().copied().min(), all.iter().copied().max()) else {
            return Err("no row has a time that can be read".into());
        };
        // As decimals: whole numbers this far apart could overflow.
        let apart = k1 as f64 - k0 as f64;
        if !(apart < 2_000_000.) {
            return Err(format!("steps of {e} from the first time to the last would make {} rows, and Entropy makes at most two million. Take a longer step", num(apart + 1.)));
        }
        for k in k0..=k1 {
            let t = if dates { (k as f64 * micros.round()) / 1e6 } else { k as f64 * step };
            slots.push(Slot { t, a: vec![], b: vec![] });
        }
        for (i, t) in ta.t.iter().enumerate() {
            if let Some(t) = t {
                slots[(key(*t) - k0) as usize].a.push(i);
            }
        }
        for (i, t) in tb.t.iter().enumerate() {
            if let Some(t) = t {
                slots[(key(*t) - k0) as usize].b.push(i);
            }
        }
    } else {
        let mut times: Vec<f64> = ta.t.iter().chain(tb.t.iter()).flatten().map(|t| if *t == 0. { 0. } else { *t }).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let at: HashMap<u64, usize> = times.iter().enumerate().map(|(i, t)| (t.to_bits(), i)).collect();
        slots = times.iter().map(|t| Slot { t: *t, a: vec![], b: vec![] }).collect();
        for (i, t) in ta.t.iter().enumerate() {
            if let Some(t) = t {
                slots[at[&(if *t == 0. { 0. } else { *t }).to_bits()]].a.push(i);
            }
        }
        for (i, t) in tb.t.iter().enumerate() {
            if let Some(t) = t {
                slots[at[&(if *t == 0. { 0. } else { *t }).to_bits()]].b.push(i);
            }
        }
        for (side, ix) in [(a, slots.iter().map(|s| &s.a).collect::<Vec<_>>()), (b, slots.iter().map(|s| &s.b).collect::<Vec<_>>())] {
            if let Some(s) = ix.iter().find(|v| v.len() > 1) {
                return Err(format!("{} has the same time in {}. Give --every STEP to combine them (mean unless --bin first or last), or remove the repeats with entropy dupes", side.label, rows_words(s)));
            }
        }
    }
    // What had a partner.
    let both = slots.iter().filter(|s| !s.a.is_empty() && !s.b.is_empty()).count();
    let a_alone: usize = slots.iter().filter(|s| s.b.is_empty()).map(|s| s.a.len()).sum();
    let b_alone: usize = slots.iter().filter(|s| s.a.is_empty()).map(|s| s.b.len()).sum();
    let empty = slots.iter().filter(|s| s.a.is_empty() && s.b.is_empty()).count();
    let folded: usize = slots.iter().map(|s| s.a.len().saturating_sub(1) + s.b.len().saturating_sub(1)).sum();
    // The cells, one list for each column of each series.
    let mut table: Vec<Vec<V>> = vec![];
    for (cols, raw, pick_a) in [(&cols_a, a.raw, true), (&cols_b, b.raw, false)] {
        for col in cols.iter() {
            table.push(slots.iter().map(|s| pick(if pick_a { &s.a } else { &s.b }, col, raw, mode)).collect());
        }
    }
    let times: Vec<f64> = slots.iter().map(|s| s.t).collect();
    let mut filled = 0usize;
    if let Some(how) = fill {
        for col in table.iter_mut() {
            let n = col.len();
            match how {
                FillHow::Previous => {
                    let mut last: Option<V> = None;
                    for cellv in col.iter_mut() {
                        if matches!(cellv, V::No | V::Wrong(_)) {
                            if let Some(l) = &last {
                                *cellv = l.clone();
                                filled += 1;
                            }
                        } else {
                            last = Some(cellv.clone());
                        }
                    }
                }
                FillHow::Linear => {
                    let mut next: Vec<Option<usize>> = vec![None; n];
                    let mut nx = None;
                    for i in (0..n).rev() {
                        if matches!(col[i], V::Num(_)) {
                            nx = Some(i);
                        }
                        next[i] = nx;
                    }
                    let mut prev: Option<usize> = None;
                    for i in 0..n {
                        let here = col[i].clone();
                        match here {
                            V::Num(_) => prev = Some(i),
                            V::No | V::Wrong(_) => {
                                if let (Some(p), Some(q)) = (prev, next[i]) {
                                    if let (V::Num(y0), V::Num(y1)) = (col[p].clone(), col[q].clone()) {
                                        let f = (times[i] - times[p]) / (times[q] - times[p]);
                                        col[i] = V::Num(y0 + (y1 - y0) * f);
                                        filled += 1;
                                    }
                                }
                            }
                            V::Words(_) => {}
                        }
                    }
                }
            }
        }
    }
    // The names of the new table.
    let tn = a.raw.names[ca].clone();
    let others_a: Vec<&String> = cols_a.iter().map(|c| &c.name).collect();
    let others_b: Vec<&String> = cols_b.iter().map(|c| &c.name).collect();
    let mut names = vec![tn.clone()];
    for n in &others_a {
        names.push(if others_b.contains(n) || **n == tn { derived(n, &format!("from {}", a.label)) } else { (*n).clone() });
    }
    for n in &others_b {
        names.push(if others_a.contains(n) || **n == tn { derived(n, &format!("from {}", b.label)) } else { (*n).clone() });
    }
    for i in 0..names.len() {
        if names[..i].iter().any(|n| n.eq_ignore_ascii_case(&names[i])) {
            return Err(format!("the new table would have two columns called {}. Rename one with entropy columns first", names[i]));
        }
    }
    let with_time = times.iter().any(|t| t.rem_euclid(86_400.) != 0.);
    let rows: Vec<Vec<String>> = (0..slots.len()).map(|i| {
        let mut row = vec![if dates { iso(times[i], with_time, ta.zone) } else { time_text(times[i], of_step) }];
        for col in &table {
            row.push(match &col[i] {
                V::No => String::new(),
                V::Num(v) => num(*v),
                V::Words(w) | V::Wrong(w) => w.clone(),
            });
        }
        row
    }).collect();
    let left_a = &ta.left;
    let left_b = &tb.left;
    let mut left_said = false;
    for (side, left) in [(a, left_a), (b, left_b)] {
        if !left.is_empty() {
            left_said = true;
            lines.push(format!("Not checked: {} of {} {} no time that can be read ({}), so {} left out of the new table.", left.len(), side.label, if left.len() == 1 { "has" } else { "have" }, rows_words(left), if left.len() == 1 { "it is" } else { "they are" }));
        }
    }
    let mut head = vec![format!("{} ({} {}) and {} ({} {}) lined up on {}: {} {}.", a.label, a.raw.rows.len(), if a.raw.rows.len() == 1 { "row" } else { "rows" }, b.label, b.raw.rows.len(), if b.raw.rows.len() == 1 { "row" } else { "rows" }, if every.is_some() { format!("steps of {}", every.unwrap_or("")) } else { "the times they have exactly".to_string() }, slots.len(), if slots.len() == 1 { "time" } else { "times" })];
    head.push(format!("{both} with rows of both. {a_alone} {} of {} had no partner in {}, {b_alone} {} of {} had none in {}{}.", if a_alone == 1 { "row" } else { "rows" }, a.label, b.label, if b_alone == 1 { "row" } else { "rows" }, b.label, a.label, if every.is_some() { format!("; {empty} {} with rows of neither", if empty == 1 { "step" } else { "steps" }) } else { String::new() }));
    if b.raw.names[cb] != tn {
        head.push(format!("The time column {} of {} was matched with {} of {}.", b.raw.names[cb], b.label, tn, a.label));
    }
    if every.is_some() {
        head.push(format!("Each step begins at a whole multiple of the step from 0 ({}); a row belongs to the step it lies in{}. Several rows in one step: {} {}.", if dates { "1970-01-01 00:00:00" } else { "time 0" }, if dates { ", counted in whole microseconds" } else { ", to within a billionth of a step or the last digit of the time" }, match mode { Bin::Mean => "their mean", Bin::First => "the first of them", Bin::Last => "the last of them" }, if folded > 0 { format!("({} rows were combined or dropped this way)", folded) } else { "(none had to be)".to_string() }));
    }
    match fill {
        None => head.push("Gaps stay blank: nothing was filled.".into()),
        Some(h) => head.push(format!("{} blank {} filled {}.", filled, if filled == 1 { "cell was" } else { "cells were" }, if h == FillHow::Previous { "with the value before it (no limit on how far it reaches)" } else { "by a straight line between the values before and after, in time (never outside them)" })),
    }
    head.push(if ta.zone { ZONE_WORDS.to_string() } else if dates { WALL_WORDS.to_string() } else { "The times are numbers, in the unit of the files.".to_string() });
    head.push("Rows are in the order of time. Whole numbers and times are written in full, others with at most 12 digits.".into());
    head.extend(lines);
    if both == 0 {
        head.push("Not checked: no time has rows of both, so nothing is lined up. Look at the time columns, their unit and their zone.".into());
        open = true;
    }
    let blocks = left_said || folded > 0 || filled > 0 || open;
    let mut note = format!("{} and {} lined up in time on {}: {} rows, {both} with both, {a_alone} rows of {} and {b_alone} rows of {} without a partner", a.label, b.label, if every.is_some() { format!("steps of {}", every.unwrap_or("")) } else { "exact times".to_string() }, slots.len(), a.label, b.label);
    if every.is_some() {
        note += &format!(", {empty} steps with neither");
    }
    if folded > 0 {
        note += &format!(". {folded} rows were combined or dropped within a step");
    }
    if filled > 0 {
        note += &format!(". {filled} blank cells were filled ({})", if fill == Some(FillHow::Previous) { "previous" } else { "linear" });
    }
    if left_said {
        note += &format!(". {} rows without a readable time are left out", left_a.len() + left_b.len());
    }
    note += ".";
    let all = [a.raw, b.raw];
    let r = Raw { names, rows, delim: a.raw.delim, history: union_history(&all), unended: all.iter().any(|r| r.unended) };
    let said = format!("{} rows, {} columns", r.rows.len(), r.names.len());
    let mut code = if open || left_said { 5 } else { 0 };
    for side in [a, b] {
        if let Some(t) = side.raw.torn() {
            head.push(format!("Not checked: {}: {t}.", side.label));
            code = 5;
        }
    }
    Ok(Report { lines: head, out: Some(Out { raw: r, note, blocks, said }), code })
}

// ---------------------------------------------------------------- 32: transform a skewed column

#[derive(Debug, Clone, Copy)]
pub enum Tf {
    Ln,
    Log10,
    Log2,
    Power(f64),
    /// None: the exponent is found by maximum likelihood.
    BoxCox(Option<f64>),
    Johnson,
}

/// (x^l - 1) / l, and ln x for l = 0 (Box and Cox 1964; scipy.stats.boxcox).
pub fn boxcox_y(x: f64, l: f64) -> f64 {
    if l.abs() < 1e-12 { x.ln() } else { (x.powf(l) - 1.) / l }
}

/// The same as [`boxcox_y`] for x / g, g being the geometric mean of the values. That is a times it plus b, a above 0, so the
/// skewness and the best exponent are the same, and it keeps its digits: for 3000 to the power -4 the plain form is 1 less 1e-14.
fn boxcox_centred(x: &[f64], l: f64) -> Vec<f64> {
    let mean = x.iter().map(|v| v.ln()).sum::<f64>() / x.len() as f64;
    x.iter().map(|v| { let u = v.ln() - mean; if l.abs() < 1e-12 { u } else { (l * u).exp_m1() / l } }).collect()
}

/// The log-likelihood of the exponent l for values above 0: (l - 1) sum ln x - n / 2 ln(variance of y), the variance with the
/// divisor n (scipy.stats.boxcox_llf). With m, the mean of ln x, the variance of y is that of the centred form times e^(2 l m).
pub fn boxcox_llf(x: &[f64], l: f64) -> f64 {
    let n = x.len() as f64;
    let y = boxcox_centred(x, l);
    let mean = y.iter().sum::<f64>() / n;
    let var = y.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
    if !(var > 0.) || !var.is_finite() {
        return f64::NEG_INFINITY;
    }
    -x.iter().map(|v| v.ln()).sum::<f64>() - n / 2. * var.ln()
}

/// The exponent with the largest log-likelihood from -5 to 5: a search in steps of 0.01 for the best, then the golden section
/// inside the two steps around it. None when no exponent has a finite likelihood, or the best lies at the edge.
pub fn boxcox_lambda(x: &[f64]) -> Option<f64> {
    let (mut best, mut at) = (f64::NEG_INFINITY, 0.);
    for k in -500..=500 {
        let l = f64::from(k) / 100.;
        let v = boxcox_llf(x, l);
        if v > best {
            best = v;
            at = l;
        }
    }
    if !best.is_finite() || at.abs() >= 5. - 1e-9 {
        return None;
    }
    let g = 0.618_033_988_749_895;
    let (mut lo, mut hi) = (at - 0.01, at + 0.01);
    let (mut c, mut d) = (hi - g * (hi - lo), lo + g * (hi - lo));
    let (mut fc, mut fd) = (boxcox_llf(x, c), boxcox_llf(x, d));
    for _ in 0..80 {
        if fc > fd {
            hi = d;
            d = c;
            fd = fc;
            c = hi - g * (hi - lo);
            fc = boxcox_llf(x, c);
        } else {
            lo = c;
            c = d;
            fc = fd;
            d = lo + g * (hi - lo);
            fd = boxcox_llf(x, d);
        }
    }
    Some((lo + hi) / 2.)
}

/// scipy.stats.skew (Fisher-Pearson, the population moments): m3 / m2^1.5.
pub fn skewness(v: &[f64]) -> Option<f64> {
    let n = v.len() as f64;
    if v.len() < 3 {
        return None;
    }
    let m = v.iter().sum::<f64>() / n;
    let m2 = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n;
    let m3 = v.iter().map(|x| (x - m).powi(3)).sum::<f64>() / n;
    (m2 > 0. && m2.is_finite()).then(|| m3 / m2.powf(1.5))
}

fn skew_text(v: &[f64]) -> String {
    skewness(v).map_or("not defined".to_string(), |s| format!("{s:.4}"))
}

/// A transformed copy of a column, as a new column beside it. Blank cells stay blank, and a cell that says that a reading went wrong still
/// says so there.
pub fn transform(raw: &Raw, col: &str, tf: Tf, source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let name = raw.names[c].clone();
    let n = numbers(raw, c);
    let valid: Vec<f64> = n.v.iter().copied().filter(|x| !x.is_nan()).collect();
    if valid.is_empty() {
        return Err(format!("{name} holds no numbers"));
    }
    let first_bad = |bad: &dyn Fn(f64) -> bool| -> Vec<usize> { n.v.iter().enumerate().filter(|(_, x)| !x.is_nan() && bad(**x)).map(|(i, _)| i).collect() };
    let refuse = |rows: Vec<usize>, why: &str| -> Result<(), String> {
        if rows.is_empty() {
            return Ok(());
        }
        let r = rows[0];
        Err(format!("{} of {name} {} not allowed ({}, the first is {}): {why}. Nothing was written", word(rows.len(), "value", "values"), if rows.len() == 1 { "is" } else { "are" }, rows_words(&rows), shown(&raw.rows[r][c])))
    };
    let mut lines: Vec<String> = vec![];
    let what: String;
    let unit: Option<String>;
    let old_unit = split_unit(&name).1.map(|x| x.1.to_string());
    let mut out_v: Vec<f64> = n.v.clone();
    match tf {
        Tf::Ln | Tf::Log10 | Tf::Log2 => {
            let nm = match tf { Tf::Ln => "ln", Tf::Log10 => "log10", _ => "log2" };
            refuse(first_bad(&|x: f64| x <= 0.), &format!("a logarithm needs values above 0: the logarithm of 0 is minus infinity, and of a negative number there is none, so {nm} is refused"))?;
            for v in out_v.iter_mut() {
                if !v.is_nan() {
                    *v = match tf { Tf::Ln => v.ln(), Tf::Log10 => v.log10(), _ => v.log2() };
                }
            }
            what = nm.to_string();
            unit = old_unit.map(|u| format!("{nm} of {u}"));
            lines.push(format!("{name}: the {} of each value. {} values, skewness {} before and {} after (scipy.stats.skew, 0 is symmetric).", match tf { Tf::Ln => "natural logarithm", Tf::Log10 => "logarithm to base 10", _ => "logarithm to base 2" }, valid.len(), skew_text(&valid), skew_text(&out_v.iter().copied().filter(|x| !x.is_nan()).collect::<Vec<_>>())));
        }
        Tf::Power(p) => {
            if !p.is_finite() || p == 0. {
                return Err("--power needs a number that is not 0 (power 0 is the logarithm: use --log)".into());
            }
            refuse(first_bad(&|x: f64| p.fract() != 0. && x < 0.), "a negative number to a power with a fraction has no real value")?;
            refuse(first_bad(&|x: f64| p < 0. && x == 0.), "0 to a negative power is not a number")?;
            for v in out_v.iter_mut() {
                if !v.is_nan() {
                    *v = if p.fract() == 0. && p.abs() <= 1000. { v.powi(p as i32) } else { v.powf(p) };
                }
            }
            if let Some(i) = out_v.iter().position(|x| !x.is_nan() && !x.is_finite()) {
                return Err(format!("row {} to the power {} is too large to write. Nothing was written", i + 1, num(p)));
            }
            what = format!("power {}", num(p));
            unit = old_unit.map(|u| format!("{u} to the power {}", num(p)));
            lines.push(format!("{name}: each value to the power {}. {} values, skewness {} before and {} after (scipy.stats.skew, 0 is symmetric).", num(p), valid.len(), skew_text(&valid), skew_text(&out_v.iter().copied().filter(|x| !x.is_nan()).collect::<Vec<_>>())));
        }
        Tf::BoxCox(given) => {
            refuse(first_bad(&|x: f64| x <= 0.), "Box-Cox needs values above 0: it takes the logarithm of every value in its likelihood (the logarithm of 0 is minus infinity, of a negative number there is none), and (x^l - 1) / l has no meaning for them")?;
            if valid.len() < 3 {
                return Err(format!("Box-Cox needs at least 3 values, and {name} has {}", valid.len()));
            }
            if valid.iter().all(|x| *x == valid[0]) {
                return Err(format!("every value of {name} is {}, so there is nothing to transform: the variance is 0", num(valid[0])));
            }
            let (l, found) = match given {
                Some(l) => (l, false),
                None => match boxcox_lambda(&valid) {
                    Some(l) => (l, true),
                    None => {
                        let (lines, code) = finish(vec![format!("Not checked: the log-likelihood of the Box-Cox exponent has no maximum between -5 and 5 for {name}, so no exponent was chosen and nothing was written. The values may not need a transform, or may need a shift first.")], raw, 5, false);
                        return Ok(Report { lines, out: None, code });
                    }
                },
            };
            if !l.is_finite() {
                return Err("--lambda needs a number".into());
            }
            for v in out_v.iter_mut() {
                if !v.is_nan() {
                    *v = boxcox_y(*v, l);
                }
            }
            if let Some(i) = out_v.iter().position(|x| !x.is_nan() && !x.is_finite()) {
                return Err(format!("row {} is too large for the exponent {}. Nothing was written", i + 1, num(l)));
            }
            let l4: f64 = format!("{l:.4}").parse().unwrap_or(l);
            let l4 = if l4 == 0. { 0. } else { l4 };
            what = format!("boxcox lambda {}", num(l4));
            unit = old_unit.map(|u| format!("boxcox of {u}"));
            let after = boxcox_centred(&valid, l);
            // The new column is written with 12 digits. What the values differ by must be in them.
            let ys: Vec<f64> = out_v.iter().copied().filter(|x| !x.is_nan()).collect();
            let (low, high) = ys.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| (a.min(*y), b.max(*y)));
            if high - low < 1e-6 * low.abs().max(high.abs()) {
                let (lines, code) = finish(vec![format!("Not checked: with lambda {l:.4} the values of {name}, about {}, all become nearly the same number ({}), and the digits that tell them apart would be lost. Nothing was written. Lambda does not depend on the unit: take a unit in which the values are near 1 (entropy convert), and transform that column.", num(valid[0]), num(low))], raw, 5, false);
                return Ok(Report { lines, out: None, code });
            }
            lines.push(format!("{name}: Box-Cox with lambda {} {} ({} values). y = (x^lambda - 1) / lambda, and ln x for lambda 0. Skewness {} before and {} after (scipy.stats.skew, 0 is symmetric).", format!("{l:.4}"), if found { "by maximum likelihood" } else { "as you gave it" }, valid.len(), skew_text(&valid), skew_text(&after)));
            lines.push(format!("Log-likelihood (as scipy.stats.boxcox_llf: (lambda - 1) sum ln x - n/2 ln(variance of y), divisor n): {:.4} at lambda {l:.4}, {:.4} at lambda 1 (no change), {:.4} at lambda 0 (the logarithm).{}", boxcox_llf(&valid, l), boxcox_llf(&valid, 1.), boxcox_llf(&valid, 0.), if found { " The search runs from -5 to 5 in steps of 0.01, then refines the best." } else { "" }));
            if valid.len() < 10 {
                lines.push(format!("Not everything is sure: {} values are few, and the exponent found from so few can move a lot with one more value.", valid.len()));
            }
        }
        Tf::Johnson => {
            let stop = |why: String| {
                let (lines, code) = finish(vec![format!("Not checked: {why}. Nothing was written.")], raw, 5, false);
                Ok(Report { lines, out: None, code })
            };
            if valid.len() < 20 {
                return stop(format!("{name} has {} values, and the four percentiles that choose a Johnson curve need at least 20", valid.len()));
            }
            // A curve is tried 300 times, and each try sorts the values.
            if valid.len() > 200_000 {
                return stop(format!("{name} has {} values, more than are fitted here. Take a sample (entropy sample)", valid.len()));
            }
            let before = crate::johnson::anderson_darling(&valid);
            let Some((curve, z, p)) = crate::johnson::best(&valid) else {
                return stop(format!("no Johnson curve holds every value of {name}: too many of them are the same"));
            };
            if p < 0.1 {
                return stop(format!("the best Johnson curve leaves values that are still not normal (Anderson-Darling p = {p:.4}, and 0.10 is asked). There may be two groups or outliers in {name}, which no transformation makes one normal curve"));
            }
            for v in out_v.iter_mut() {
                if !v.is_nan() {
                    *v = curve.at(*v);
                }
            }
            what = "johnson".to_string();
            unit = old_unit.map(|u| format!("johnson of {u}"));
            lines.push(format!("{name}: Johnson {} ({} values, z = {z:.2}).", curve.words(), valid.len()));
            lines.push(format!("Anderson-Darling test of a normal curve: p = {} before and {p:.4} after. Of all curves the one with the largest p was taken, so the p after is larger than chance would give.", before.map_or("not defined".to_string(), |b| format!("{:.4}", b.1))));
            lines.push(format!("Skewness {} before and {} after (scipy.stats.skew, 0 is symmetric). Limits have to go through the same formula.", skew_text(&valid), skew_text(&out_v.iter().copied().filter(|x| !x.is_nan()).collect::<Vec<_>>())));
        }
    }
    let new_name = derived_in(&name, &what, unit.as_deref());
    let mut r = raw.clone();
    let wrong: Vec<Option<String>> = raw.rows.iter().map(|r| n.wrong(&r[c])).collect();
    push_marked(&mut r, new_name.clone(), &out_v, |i| wrong[i].clone())?;
    let blank = (0..n.v.len()).filter(|i| n.v[*i].is_nan() && wrong[*i].is_none()).count();
    lines.push(format!("New column {new_name}; {name} stays beside it, as it was. {} blank {} blank.", blank, if blank == 1 { "cell stays" } else { "cells stay" }));
    lines.extend(said_wrong(&name, &wrong));
    let open = !n.odd.is_empty() || !n.unsure.is_empty();
    let mut all = said_odd(raw, c, &n);
    all.extend(lines);
    let total = raw.rows.len();
    let note = format!("column added to {source}: {new_name}, made from {name}. {total} rows, none left out. The column {name} is as it was.");
    let out = Some(Out { raw: r, note, blocks: false, said: format!("{total} rows, new column: {new_name}") });
    let (lines, code) = finish(all, raw, 0, open);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 29: units

#[derive(Debug, Clone, Copy, PartialEq)]
enum Temp {
    C,
    F,
    K,
}

#[derive(Debug, Clone, Copy)]
enum Unit {
    Temp(Temp),
    /// The factor to the SI unit, and the dimension as powers of: kg, m, s, K, A, rad.
    Lin(f64, [i8; 6]),
}

const LEN: [i8; 6] = [0, 1, 0, 0, 0, 0];
const MASS: [i8; 6] = [1, 0, 0, 0, 0, 0];
const TIME: [i8; 6] = [0, 0, 1, 0, 0, 0];
const FORCE: [i8; 6] = [1, 1, -2, 0, 0, 0];
const PRESS: [i8; 6] = [1, -1, -2, 0, 0, 0];
const ENERGY: [i8; 6] = [1, 2, -2, 0, 0, 0];
const POWER: [i8; 6] = [1, 2, -3, 0, 0, 0];
const AMP: [i8; 6] = [0, 0, 0, 0, 1, 0];
const VOLT: [i8; 6] = [1, 2, -3, 0, -1, 0];
const OHM: [i8; 6] = [1, 2, -3, 0, -2, 0];
const HERTZ: [i8; 6] = [0, 0, -1, 0, 0, 0];
const VOLUME: [i8; 6] = [0, 3, 0, 0, 0, 0];
const ANGLE: [i8; 6] = [0, 0, 0, 0, 0, 1];
const RATIO: [i8; 6] = [0; 6];

/// (name, factor to SI, dimension, may take an SI prefix)
const TABLE: &[(&str, f64, [i8; 6], bool)] = &[
    ("m", 1., LEN, true),
    ("in", 0.0254, LEN, false),
    ("ft", 0.3048, LEN, false),
    ("yd", 0.9144, LEN, false),
    ("mi", 1609.344, LEN, false),
    ("mil", 0.0000254, LEN, false),
    ("g", 1e-3, MASS, true),
    ("lb", 0.453_592_37, MASS, false),
    ("oz", 0.028_349_523_125, MASS, false),
    ("t", 1000., MASS, false),
    ("s", 1., TIME, true),
    ("min", 60., TIME, false),
    ("h", 3600., TIME, false),
    ("d", 86_400., TIME, false),
    ("N", 1., FORCE, true),
    ("lbf", 4.448_221_615_260_5, FORCE, false),
    ("kgf", 9.806_65, FORCE, false),
    ("Pa", 1., PRESS, true),
    ("bar", 1e5, PRESS, true),
    ("psi", 4.448_221_615_260_5 / (0.0254 * 0.0254), PRESS, false),
    ("atm", 101_325., PRESS, false),
    ("mmHg", 133.322_387_415, PRESS, false),
    ("J", 1., ENERGY, true),
    ("Wh", 3600., ENERGY, true),
    ("W", 1., POWER, true),
    ("hp", 745.699_871_582_270_2, POWER, false),
    ("A", 1., AMP, true),
    ("V", 1., VOLT, true),
    ("ohm", 1., OHM, true),
    ("Ω", 1., OHM, true),
    ("Hz", 1., HERTZ, true),
    ("rpm", 1. / 60., HERTZ, false),
    ("L", 1e-3, VOLUME, true),
    ("l", 1e-3, VOLUME, true),
    ("rad", 1., ANGLE, true),
    ("deg", std::f64::consts::PI / 180., ANGLE, false),
    ("°", std::f64::consts::PI / 180., ANGLE, false),
    ("%", 0.01, RATIO, false),
    ("ppm", 1e-6, RATIO, false),
    ("mph", 0.447_04, [0, 1, -1, 0, 0, 0], false),
    ("K", 1., [0, 0, 0, 1, 0, 0], false),
];

fn lookup(name: &str) -> Option<(f64, [i8; 6])> {
    if let Some(u) = TABLE.iter().find(|u| u.0 == name) {
        return Some((u.1, u.2));
    }
    let mut ch = name.chars();
    let first = ch.next()?;
    let rest = ch.as_str();
    let by = match first {
        'G' => 1e9,
        'M' => 1e6,
        'k' => 1e3,
        'm' => 1e-3,
        'u' | 'µ' | 'μ' => 1e-6,
        'n' => 1e-9,
        'p' => 1e-12,
        'c' => 1e-2,
        'd' => 1e-1,
        _ => return None,
    };
    if matches!(first, 'c' | 'd') && !matches!(rest, "m" | "L" | "l") {
        return None;
    }
    let u = TABLE.iter().find(|u| u.0 == rest && u.3)?;
    Some((by * u.1, u.2))
}

fn parse_unit(text: &str) -> Result<Unit, String> {
    let t: String = text.trim().replace('²', "^2").replace('³', "^3").replace(['·', '⋅'], "*");
    if t.is_empty() {
        return Err("a unit is empty".into());
    }
    match t.as_str() {
        "K" => return Ok(Unit::Temp(Temp::K)),
        "°C" | "degC" => return Ok(Unit::Temp(Temp::C)),
        "°F" | "degF" => return Ok(Unit::Temp(Temp::F)),
        "C" => return Ok(Unit::Temp(Temp::C)),
        "F" => return Err("F alone could be a degree or a farad. Write °F or degF".to_string()),
        _ => {}
    }
    let (mut f, mut dim, mut sign, mut slashed) = (1.0f64, [0i8; 6], 1i8, false);
    let mut rest = t.as_str();
    loop {
        let end = rest.find(['*', '/']).unwrap_or(rest.len());
        let tok = rest[..end].trim();
        let (name, power): (&str, i8) = match tok.split_once('^') {
            Some((n, p)) => (n, p.trim().parse::<i8>().map_err(|_| format!("the power \"{p}\" in {text} is not a whole number"))?),
            None => {
                let n = tok.trim_end_matches(|c: char| c.is_ascii_digit());
                if n.is_empty() || lookup(tok).is_some() { (tok, 1) } else { (n, tok[n.len()..].parse().unwrap_or(1)) }
            }
        };
        if matches!(name, "°C" | "degC" | "°F" | "degF" | "C" | "F") {
            return Err(format!("a temperature inside {text} is not converted: it is a difference of temperature there, and Entropy only converts temperature readings"));
        }
        if name != "1" {
            let (a, d) = lookup(name).ok_or_else(|| format!("\"{name}\" is not a unit that Entropy knows"))?;
            let p = power.saturating_mul(sign);
            f *= a.powi(i32::from(p));
            for i in 0..6 {
                dim[i] = dim[i].saturating_add(d[i].saturating_mul(p));
            }
        }
        if end == rest.len() {
            break;
        }
        if rest[end..].starts_with('/') {
            slashed = true;
            sign = -1;
        } else if slashed {
            return Err(format!("{text}: after a / write only more / (kg/m/s), so that it is clear what is divided"));
        }
        rest = &rest[end + 1..];
    }
    if !f.is_finite() || f == 0. {
        return Err(format!("{text} is out of range"));
    }
    Ok(Unit::Lin(f, dim))
}

/// A unit that is known, as a word that is the same for uA and µA and different for uA and mA, and its dimension. A torque is also
/// read as "N m", "Nm" and "lbf ft".
fn known_unit(text: &str) -> Option<(String, [i8; 6])> {
    let t = text.split_whitespace().collect::<Vec<_>>().join("*");
    let t = match t.as_str() {
        "Nm" => "N*m",
        "mNm" => "mN*m",
        "kNm" => "kN*m",
        t => t,
    };
    // A1 and A2 are the names of two boards, and mm2 is an area.
    let plain = t.trim_end_matches(|c: char| c.is_ascii_digit());
    if plain.is_empty() || plain.len() < t.len() && !plain.contains(['/', '*', '^']) && !plain.ends_with('m') {
        return None;
    }
    Some(match parse_unit(t).ok()? {
        Unit::Temp(t) => (format!("{t:?}"), [0, 0, 0, 1, 0, 0]),
        Unit::Lin(f, d) => (format!("{f:.9e} {d:?}"), d),
    })
}

/// Units that are not converted here, and their dimension.
const OTHERS: &[(&str, [i8; 6])] = &[
    ("F", [-1, -2, 4, 0, 2, 0]),
    ("H", [1, 2, -2, 0, -2, 0]),
    ("S", [-1, -2, 3, 0, 2, 0]),
    ("T", [1, 0, -2, 0, -1, 0]),
    ("Ah", [0, 0, 1, 0, 1, 0]),
    ("VA", POWER),
    ("var", POWER),
    ("eV", ENERGY),
];

/// A level in dB has a dimension that no other unit has.
const LEVEL: [i8; 6] = [i8::MAX; 6];

/// [`known_unit`], and also a word that is plainly a unit and is not converted: nF, mAh, dBm, or MHZ in other letters. Such a word
/// is the same as itself only. F, H, S and T alone are as often names, so they are none.
pub(crate) fn unit_word(text: &str) -> Option<(String, [i8; 6])> {
    unit_as_written(text).or_else(|| in_table(one_sign(text), |a, b| a.eq_ignore_ascii_case(b)))
}

/// [`unit_word`] with the case that a unit has: nA and kPa, and not NA or KPA.
pub(crate) fn unit_as_written(text: &str) -> Option<(String, [i8; 6])> {
    let w = one_sign(text);
    if let Some(u) = known_unit(&w) {
        return Some(u);
    }
    if w.starts_with("dB") {
        return Some((w, LEVEL));
    }
    in_table(w, |a, b| a == b)
}

/// A unit with one sign for micro and one for ohm.
fn one_sign(text: &str) -> String {
    text.trim().replace(['µ', 'μ'], "u").replace('\u{2126}', "Ω")
}

/// A word of two letters or more that is the same as a unit here, with or without a prefix. `same` compares the two.
fn in_table(w: String, same: fn(&str, &str) -> bool) -> Option<(String, [i8; 6])> {
    if w.chars().count() < 2 {
        return None;
    }
    let mut all = TABLE.iter().map(|u| (u.0, u.2, u.3)).chain(OTHERS.iter().map(|u| (u.0, u.1, true)));
    let dim = all.find(|u| ["", "p", "n", "u", "m", "k", "M", "G"].iter().any(|f| (f.is_empty() || u.2) && same(&format!("{f}{}", u.0), &w))).map(|u| u.1)?;
    Some((w, dim))
}

fn dim_word(d: [i8; 6]) -> &'static str {
    match d {
        LEN => "a length",
        MASS => "a mass",
        TIME => "a time",
        FORCE => "a force",
        PRESS => "a pressure",
        ENERGY => "an energy",
        POWER => "a power",
        AMP => "a current",
        VOLT => "a voltage",
        OHM => "a resistance",
        HERTZ => "a frequency",
        VOLUME => "a volume",
        ANGLE => "an angle",
        RATIO => "a plain ratio",
        [0, 1, -1, 0, 0, 0] => "a speed",
        [0, 1, -2, 0, 0, 0] => "an acceleration",
        _ => "a quantity of another kind",
    }
}

enum Conv {
    Scale(f64),
    Temp(Temp, Temp),
}

impl Conv {
    fn plan(from: &str, to: &str) -> Result<Conv, String> {
        match (parse_unit(from)?, parse_unit(to)?) {
            (Unit::Temp(a), Unit::Temp(b)) => Ok(Conv::Temp(a, b)),
            (Unit::Lin(f1, d1), Unit::Lin(f2, d2)) => {
                if d1 == d2 {
                    Ok(Conv::Scale(f1 / f2))
                } else {
                    Err(format!("{from} is {} and {to} is {}: they cannot be converted into each other", dim_word(d1), dim_word(d2)))
                }
            }
            (Unit::Temp(_), Unit::Lin(_, d)) => Err(format!("{from} is a temperature and {to} is {}: they cannot be converted into each other", dim_word(d))),
            (Unit::Lin(_, d), Unit::Temp(_)) => Err(format!("{from} is {} and {to} is a temperature: they cannot be converted into each other", dim_word(d))),
        }
    }

    fn apply(&self, v: f64) -> f64 {
        match self {
            Conv::Scale(k) => v * k,
            // Written pair by pair, so that 32 F is 0 C and not 0.00000000000006.
            Conv::Temp(a, b) => match (a, b) {
                (Temp::C, Temp::F) => v * 9. / 5. + 32.,
                (Temp::F, Temp::C) => (v - 32.) * 5. / 9.,
                (Temp::C, Temp::K) => v + 273.15,
                (Temp::K, Temp::C) => v - 273.15,
                (Temp::F, Temp::K) => (v - 32.) * 5. / 9. + 273.15,
                (Temp::K, Temp::F) => (v - 273.15) * 9. / 5. + 32.,
                _ => v,
            },
        }
    }

    fn words(&self) -> String {
        match self {
            Conv::Scale(k) => format!("each value times {}", num(*k)),
            Conv::Temp(a, b) => format!("temperature readings, not differences ({})", match (a, b) { (Temp::C, Temp::F) => "F = C x 9/5 + 32", (Temp::F, Temp::C) => "C = (F - 32) x 5/9", (Temp::C, Temp::K) => "K = C + 273.15", (Temp::K, Temp::C) => "C = K - 273.15", (Temp::F, Temp::K) => "K = (F - 32) x 5/9 + 273.15", (Temp::K, Temp::F) => "F = (K - 273.15) x 9/5 + 32", _ => "the same unit" }),
        }
    }
}

/// One column in another unit. The unit is the one at the end of the name, "Pressure (bar)" or "Pressure [bar]", or `from`.
/// The column keeps its place and gets the new unit in its name.
pub fn convert(raw: &Raw, col: &str, to_unit: &str, from: Option<&str>, source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let name = raw.names[c].clone();
    let (base, in_name) = split_unit(&name);
    let (base, open, in_name) = (base.to_string(), in_name.map(|x| x.0), in_name.map(|x| x.1.to_string()));
    let to_unit = to_unit.trim();
    let from_unit = match (&in_name, from) {
        (Some(a), Some(b)) if a != b.trim() => return Err(format!("the name {name} says {a} and --from says {}. Say one of them", b.trim())),
        (Some(a), _) => a.clone(),
        (None, Some(b)) => b.trim().to_string(),
        (None, None) => return Err(format!("{name} has no unit at the end of its name, like \"{name} (mm)\". Say it with --from UNIT")),
    };
    if from_unit == to_unit {
        return Err(format!("{name} is already in {to_unit}"));
    }
    let conv = Conv::plan(&from_unit, to_unit)?;
    let b = open.unwrap_or('(');
    let new_name = format!("{base} {b}{to_unit}{}", close_of(b));
    if raw.names.iter().enumerate().any(|(i, n)| i != c && n.eq_ignore_ascii_case(&new_name)) {
        return Err(format!("the table already has a column {new_name}"));
    }
    let n = numbers(raw, c);
    if n.v.iter().all(|x| x.is_nan()) {
        return Err(format!("{name} holds no numbers"));
    }
    let total = raw.rows.len();
    if !n.unsure.is_empty() {
        let mut l = said_odd(raw, c, &n);
        l.push("Nothing was written: a cell that cannot be told would be left in the old unit under the new unit's name.".into());
        let (lines, code) = finish(l, raw, 5, false);
        return Ok(Report { lines, out: None, code });
    }
    let mut r = raw.clone();
    r.names[c] = new_name.clone();
    let mut done = 0usize;
    let mut first = String::new();
    for (i, row) in r.rows.iter_mut().enumerate() {
        // The values of the column, where a cell such as 101.325 is read as the other cells of its column say.
        let v = n.v[i];
        if !v.is_nan() {
            let w = conv.apply(v);
            if !w.is_finite() {
                return Err(format!("row {} is out of range in {to_unit}", i + 1));
            }
            row[c] = num(w);
            if first.is_empty() {
                first = format!("row {}: {} {from_unit} is {} {to_unit}", i + 1, num(v), num(w));
            }
            done += 1;
        }
    }
    let mut lines = vec![format!("{name} to {new_name}: {}. {} converted, the first is {first}.", conv.words(), word(done, "value", "values"))];
    lines.push("Whole numbers are written in full, others with at most 12 digits. A value that is no number stays as it was.".into());
    if from_unit == "C" || to_unit == "C" {
        lines.push("C is read as degrees Celsius.".into());
    }
    lines.push(format!("Limits are not judged on the new table unless checks.toml says changed = \"allowed\": a limit written in {from_unit} would be held against numbers in {to_unit}."));
    let open_cells = !n.odd.is_empty();
    let mut all = said_odd(raw, c, &n);
    all.extend(lines);
    let note = format!("column {name} of {source} converted from {from_unit} to {to_unit} and now called {new_name}: {done} values changed. {total} rows, none left out.");
    let out = Some(Out { raw: r, note, blocks: true, said: format!("{total} rows, {name} now in {to_unit}") });
    let (lines, code) = finish(all, raw, 0, open_cells);
    Ok(Report { lines, out, code })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 rows a second for a minute, from 10:00:00.0 to 10:00:59.9, and the same for the other series. Steps of 100 ms are
    /// 600 steps with one row of each, and row i lies in step i. 120 of them fell into the step before.
    #[test]
    fn a_time_of_day_lies_in_its_own_step_also_when_the_step_is_short() {
        let text = |name: &str| (0..600).fold(format!("time,{name}\n"), |s, i| s + &format!("2026-12-24T10:00:{:02}.{},{i}\n", i / 10, i % 10));
        let (a, b) = (Raw::read(text("x").as_bytes()).unwrap(), Raw::read(text("y").as_bytes()).unwrap());
        let r = align(&Side { label: "a.csv", raw: &a, time: "time" }, &Side { label: "b.csv", raw: &b, time: "time" }, Some("100ms"), None, None).unwrap();
        assert_eq!(r.code, 0, "{:?}", r.lines);
        let rows = r.out.unwrap().raw.rows;
        assert_eq!(rows.len(), 600);
        assert!(rows.iter().enumerate().all(|(i, x)| x[1] == i.to_string() && x[2] == i.to_string()), "{:?}", &rows[..12]);
        assert_eq!((rows[0][0].as_str(), rows[1][0].as_str(), rows[599][0].as_str()), ("2026-12-24T10:00:00", "2026-12-24T10:00:00.100", "2026-12-24T10:00:59.900"));
        // Less than a microsecond is no step for dates.
        assert!(align(&Side { label: "a.csv", raw: &a, time: "time" }, &Side { label: "b.csv", raw: &b, time: "time" }, Some("0.0001ms"), None, None).is_err());
    }

    /// Seconds since 1970 written as numbers have the same trouble: 1766570400.3 is step 17 665 704 003 of 0.1. A time inside a
    /// step stays in it, and so does one before 0.
    #[test]
    fn a_large_number_of_seconds_lies_in_its_own_step() {
        for i in 0..1000i64 {
            let t: f64 = format!("1766570400.{:03}", i).parse().unwrap();
            assert_eq!(step_at(t, 0.001, false), 1_766_570_400_000 + i, "{t}");
            assert_eq!(step_at(t, 0.001, true), 1_766_570_400_000 + i, "{t}");
        }
        assert_eq!((step_at(0.29, 0.1, false), step_at(0.3, 0.1, false), step_at(-0.05, 0.1, false), step_at(-0.05, 0.1, true)), (2, 3, -1, -1));
    }
}
