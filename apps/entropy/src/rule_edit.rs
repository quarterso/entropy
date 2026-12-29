//! Keeps a limit that a person typed in `checks.toml`. The lines of the file are edited, so its comments, its order and its line ends
//! stay. The result is read back: when anything but the limits of this one column would be different, nothing is written.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::rules::{self, FILE, Found, Rule, Rules, Table};
use crate::sheet::{Sheet, short, unit_apart};

/// The `[[table]]` that a limit goes into, by what it says of itself. One that is not there yet is added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At<'a> {
    pub files: &'a str,
    /// Empty: it names no sheet.
    pub sheet: &'a str,
}

/// The file of checks that a limit went into, and the `[[table]]` in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub at: PathBuf,
    pub files: String,
    pub sheet: String,
}

const CHANGED: &str = "checks.toml changed on disk meanwhile. Look at its limits, then press the button again";
const BY_HAND: &str = "checks.toml is written in a way that Entropy cannot edit safely. Type the limits into the file yourself";
const NO_END: &str = "checks.toml ends without a line end, so its last line may be cut. Add the line end if the file is whole";

/// The text of a file of checks with these limits for a column, in the unit of the column. A limit that is not given stays as it is.
pub fn with_limit(text: &str, table: At, column: &str, unit: &str, least: Option<f64>, most: Option<f64>) -> Result<String, String> {
    if least.is_none() && most.is_none() {
        return Err("type the lower or the upper limit first".into());
    }
    if [least, most].iter().flatten().any(|v| !v.is_finite()) {
        return Err("a limit must be a number".into());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(NO_END.into());
    }
    let old = Rules::read(text).map_err(|e| format!("checks.toml has a mistake already: {e}"))?;
    let hits: Vec<usize> = (0..old.tables.len()).filter(|i| old.tables[*i].files == table.files && old.tables[*i].sheet == table.sheet).collect();
    let (new, want) = match hits.as_slice() {
        [] => {
            sensible(least, most, false)?;
            (text.to_string() + &new_table(text, table, column, unit, least, most), None)
        }
        [n] => {
            let (new, table) = into_table(text, &old.tables, *n, column, unit, least, most)?;
            (new, Some((*n, table)))
        }
        _ => return Err(format!("checks.toml has more than one [[table]] with files = \"{}\". Write its limits into one of them", table.files)),
    };
    // What a person wrote is never taken on trust, and neither is this edit.
    let back = Rules::read(&new).map_err(|_| BY_HAND.to_string())?;
    let same = match want {
        Some((n, want)) => {
            let mut all = old.tables;
            all[n] = want;
            back.tables == all
        }
        None => {
            let n = old.tables.len();
            back.tables.len() == n + 1 && back.tables[..n] == old.tables[..] && {
                let t = &back.tables[n];
                t.files == table.files && t.sheet == table.sheet && t.column.len() == 1 && t.column.get(column).is_some_and(|r| (r.least, r.most) == (least, most))
            }
        }
    };
    if same { Ok(new) } else { Err(BY_HAND.into()) }
}

fn sensible(least: Option<f64>, most: Option<f64>, one_was_there: bool) -> Result<(), String> {
    match (least, most) {
        (Some(l), Some(u)) if l >= u => Err(format!("the lower limit {} is not below the upper limit {}{}", short(l), short(u), if one_was_there { ". One of them stands in checks.toml already" } else { "" })),
        _ => Ok(()),
    }
}

/// A number as TOML has it, with every digit that it needs to be the same number again.
fn number(v: f64) -> String {
    if v.abs() >= 1e15 { format!("{v:e}") } else if v == v.trunc() { format!("{v:.0}") } else { format!("{v}") }
}

fn quoted(s: &str) -> String {
    toml::Value::String(s.into()).to_string()
}

/// The line end that most lines of the file have.
fn line_end(text: &str) -> &'static str {
    if text.matches("\r\n").count() * 2 > text.matches('\n').count() { "\r\n" } else { "\n" }
}

fn new_rule(column: &str, unit: &str, least: Option<f64>, most: Option<f64>, eol: &str) -> String {
    let mut o = format!("[table.column.{}]{eol}", rules::toml_key(column));
    if !unit.is_empty() {
        o += &format!("unit = {}{eol}", quoted(unit));
    }
    for (name, v) in [("least", least), ("most", most)] {
        if let Some(v) = v {
            o += &format!("{name} = {}{eol}", number(v));
        }
    }
    o
}

fn new_table(text: &str, table: At, column: &str, unit: &str, least: Option<f64>, most: Option<f64>) -> String {
    let eol = line_end(text);
    let mut o = String::new();
    if text.is_empty() {
        o += "# Checks for these tables. Entropy runs them when a table is opened. So does: entropy check FILE\n\n";
    } else if text.lines().last().is_some_and(|l| !l.trim().is_empty()) {
        o += eol;
    }
    o += &format!("[[table]]{eol}files = {}{eol}", quoted(table.files));
    if !table.sheet.is_empty() {
        o += &format!("sheet = {}{eol}", quoted(table.sheet));
    }
    o + eol + &new_rule(column, unit, least, most, eol)
}

/// The names in a line such as `[table.column."shaft d"]`, and whether it begins one more of a list, as `[[table]]` does. None: it is no
/// such line.
fn head(line: &str) -> Option<(Vec<String>, bool)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    if !line.starts_with('[') {
        return None;
    }
    let mut now = toml::Value::Table(toml::from_str::<toml::Table>(line).ok()?);
    let mut names = vec![];
    loop {
        match now {
            toml::Value::Table(t) => match t.into_iter().next() {
                Some((name, inner)) => {
                    names.push(name);
                    now = inner;
                }
                None => return Some((names, false)),
            },
            toml::Value::Array(_) => return Some((names, true)),
            _ => return None,
        }
    }
}

/// Whether a line gives a value to `name` and to nothing else.
fn gives(line: &str, name: &str) -> bool {
    toml::from_str::<toml::Table>(line).is_ok_and(|t| t.len() == 1 && t.contains_key(name))
}

/// `least = 9.9   # of the drawing` with another number.
fn with_value(line: &str, value: &str) -> String {
    let body = line.trim_end_matches(['\n', '\r']);
    let after = body.find('=').map_or(body.len(), |i| i + 1);
    let from = body.len() - body[after..].trim_start().len();
    let to = body[from..].find(|c: char| c.is_whitespace() || c == '#').map_or(body.len(), |i| from + i);
    format!("{}{value}{}{}", &body[..from], &body[to..], &line[body.len()..])
}

/// The last line from `at` on that says something. Blank lines and comments behind it belong to what comes next.
fn last_said(lines: &[String], at: usize, end: usize) -> usize {
    (at..end).rev().find(|i| { let l = lines[*i].trim(); !l.is_empty() && !l.starts_with('#') }).unwrap_or(at)
}

/// The text with the limits in the `n`th table, and that table as it has to be read then.
fn into_table(text: &str, tables: &[Table], n: usize, column: &str, unit: &str, least: Option<f64>, most: Option<f64>) -> Result<(String, Table), String> {
    let table = &tables[n];
    let keys: Vec<&String> = table.column.keys().filter(|k| rules::speaks_of(k, column)).collect();
    let key = match keys.as_slice() {
        [] => None,
        [one] => Some((*one).clone()),
        _ => return Err(format!("there is more than one rule for the column {column} in checks.toml. Write them in one")),
    };
    let mut rule = key.as_ref().map_or_else(Rule::default, |k| table.column[k].clone());
    // A limit in mm must not come to stand beside one in cm.
    let of_name = key.as_deref().map_or("", |k| unit_apart(k).1);
    let its = rule.unit.clone().or_else(|| Some(of_name.to_string()).filter(|u| !u.is_empty()));
    if let Some(its) = its.as_ref().filter(|u| *u != unit) {
        let named = |u: &str| if u.is_empty() { "no unit".to_string() } else { u.to_string() };
        return Err(format!("checks.toml has the limits of {column} in {}, and these are in {}. Write both in one unit", named(its), named(unit)));
    }
    let say_unit = its.is_none() && !unit.is_empty();
    // The unit speaks for every limit of the rule. 0.9 without a unit can be 90 %, so it must not become 0.9 % because of the limit beside it.
    let stays = least.is_none() && rule.least.is_some() || most.is_none() && rule.most.is_some() || [rule.gap, rule.target, rule.fit_residual].iter().any(Option::is_some);
    if say_unit && unit.contains('%') && stays {
        return Err(format!("checks.toml has another limit of {column} without a unit, so it is not clear whether 5 % is 5 or 0.05 there. Write its limits in % and unit = {} beside them, then press the button again", quoted(unit)));
    }
    if say_unit {
        rule.unit = Some(unit.to_string());
    }
    (rule.least, rule.most) = (least.or(rule.least), most.or(rule.most));
    sensible(rule.least, rule.most, least.is_none() || most.is_none())?;

    let eol = line_end(text);
    let mut lines: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    let heads: Vec<Option<(Vec<String>, bool)>> = lines.iter().map(|l| head(l)).collect();
    let is = |i: usize, names: &[&str], list: bool| heads[i].as_ref().is_some_and(|h| h.1 == list && h.0 == names);
    let starts: Vec<usize> = (0..lines.len()).filter(|i| is(*i, &["table"], true)).collect();
    // A list of tables on one line has no lines to edit.
    if starts.len() != tables.len() {
        return Err(BY_HAND.into());
    }
    let (from, to) = (starts[n], starts.get(n + 1).copied().unwrap_or(lines.len()));
    match &key {
        Some(k) => {
            let at = (from + 1..to).find(|i| is(*i, &["table", "column", k.as_str()], false)).ok_or(BY_HAND)?;
            let mut end = (at + 1..to).find(|i| heads[*i].is_some()).unwrap_or(to);
            let lead: String = lines[at].chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
            for (name, v) in [("least", least), ("most", most)] {
                let Some(v) = v else { continue };
                match (at + 1..end).find(|i| gives(&lines[*i], name)) {
                    Some(i) => lines[i] = with_value(&lines[i], &number(v)),
                    None => {
                        lines.insert(last_said(&lines, at, end) + 1, format!("{lead}{name} = {}{eol}", number(v)));
                        end += 1;
                    }
                }
            }
            if say_unit {
                lines.insert(at + 1, format!("{lead}unit = {}{eol}", quoted(unit)));
            }
        }
        None => {
            let after = last_said(&lines, from, to) + 1;
            let mut new = format!("{eol}{}", new_rule(column, unit, least, most, eol));
            if lines.get(after).is_some_and(|l| !l.trim().is_empty()) {
                new += eol;
            }
            lines.insert(after, new);
        }
    }
    let mut table = table.clone();
    table.column.insert(key.unwrap_or_else(|| column.to_string()), rule);
    Ok((lines.concat(), table))
}

/// The names of the files that are of one kind with this one: `run_12.csv` gives `run_*.csv`, and a day at the end counts as such a number.
/// A name without a number behind a separator is itself: M4 is not judged by the limits of M3.
pub fn kind(name: &str) -> String {
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |i| name.split_at(i));
    let sep = |c: char| matches!(c, '-' | '_' | ' ' | '.');
    let tail = stem.trim_end_matches(|c: char| c.is_ascii_digit() || sep(c)).len();
    // The first separator with nothing but numbers behind it.
    match stem[tail..].find(sep).map(|i| stem.split_at(tail + i)) {
        Some((head, number)) if head.contains(char::is_alphabetic) && number.ends_with(|c: char| c.is_ascii_digit()) && !name.contains(['*', '?']) => {
            format!("{head}{}*{end}", number.chars().next().unwrap_or_default())
        }
        _ => name.to_string(),
    }
}

/// Whether some name could fit both patterns. A yes may be too careful, a no is sure.
fn may_meet(a: &str, b: &str) -> bool {
    let first = |p: &str| { let p = p.rsplit('/').next().unwrap_or(p); p[..p.find(['*', '?']).unwrap_or(p.len())].to_string() };
    let (a, b) = (first(a), first(b));
    a.starts_with(&b) || b.starts_with(&a)
}

/// Where the limits of this table go, from what was read of its checks. A new `[[table]]` is for all files of its kind (see [`kind`]) when
/// `alone` says that this takes no file from the checks that another table or another folder has for it, and for this file otherwise.
fn place_in(file: &Path, s: &Sheet, found: &Found, alone: impl Fn(&str) -> bool) -> Result<Place, String> {
    let one = |t: &&Table| t.sheet.is_empty();
    // A workbook with other sheets: these limits are of this one.
    let sheet = if s.others.is_empty() { String::new() } else { s.table.clone() };
    match found {
        Some(Err(e)) => Err(e.clone()),
        Some(Ok((at, all))) => Ok(match all.iter().find(|t| !t.sheet.is_empty() && t.sheet == s.table).or_else(|| all.iter().find(one)) {
            Some(t) => Place { at: at.clone(), files: t.files.clone(), sheet: t.sheet.clone() },
            None => Place { at: at.clone(), files: all.first().map(|t| t.files.clone()).unwrap_or_default(), sheet },
        }),
        None => {
            let name = file.file_name().ok_or("the file has no name")?.to_string_lossy().into_owned();
            let all = kind(&name);
            Ok(Place { at: file.with_file_name(FILE), files: if alone(&all) { all } else { name }, sheet })
        }
    }
}

/// No other checks are in reach that a new pattern could take a file from: none in a folder above, and none for such names beside it.
fn alone(file: &Path, pattern: &str) -> bool {
    let Some(dir) = file.parent() else { return false };
    let beside = match there(&dir.join(FILE)) {
        Ok(None) => vec![],
        Ok(Some(text)) => match Rules::read(&text) { Ok(r) => r.tables, Err(_) => return false },
        Err(_) => return false,
    };
    if beside.iter().any(|t| may_meet(&t.files, pattern)) {
        return false;
    }
    // As far as `rules::find_all` looks.
    let mut d = dir;
    for _ in 0..3 {
        if d.join(".git").exists() {
            break;
        }
        let Some(up) = d.parent() else { break };
        if up.join(FILE).exists() {
            return false;
        }
        d = up;
    }
    true
}

/// The text of a file of checks. None: there is no such file.
fn there(at: &Path) -> Result<Option<String>, String> {
    match quarter_report::read_text(at, crate::LARGEST_FILE) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} could not be read: {e}", at.display())),
    }
}

/// Writes the limits of a column of `s`, in the unit that it has there, into the checks of its file. `seen` is what the window shows of
/// these checks: when somebody changed them since, nothing is written, because one of the changes would go without a word.
pub fn keep(file: &Path, s: &Sheet, column: usize, least: Option<f64>, most: Option<f64>, seen: &Found) -> Result<Place, String> {
    keep_all(file, s, &[(column, least, most)], seen)
}

/// The same for columns that are one measurement, such as x1, x2 and x3 across a row: each with its lower and its upper limit. All of them
/// get their limits, or nothing is written and the reason names the column.
pub fn keep_all(file: &Path, s: &Sheet, limits: &[(usize, Option<f64>, Option<f64>)], seen: &Found) -> Result<Place, String> {
    let of = |column: usize, why: &str| match s.columns.get(column) {
        Some(c) if limits.len() > 1 => format!("{}: {}", c.name, why.trim_end_matches('.')),
        _ => why.trim_end_matches('.').to_string(),
    };
    if limits.is_empty() {
        return Err("there is no column".into());
    }
    let mut columns = vec![];
    for (i, ..) in limits {
        let c = s.columns.get(*i).filter(|c| c.numbers().is_some() && !c.dates).ok_or_else(|| of(*i, "only a column of numbers has limits"))?;
        if let Some(why) = s.clash(*i) {
            return Err(of(*i, &why));
        }
        columns.push(c);
    }
    let found = rules::find_all(file);
    if found != *seen {
        return Err(CHANGED.into());
    }
    // A rule that cannot be used for this column is mended by a person. A unit that is written into it here would make it one that is used.
    for ((i, ..), c) in limits.iter().zip(&columns) {
        rules::rule_in(&found, &s.table, &c.name).map_err(|e| of(*i, &e))?;
    }
    let place = place_in(file, s, &found, |p| alone(file, p))?;
    let text = there(&place.at)?;
    let mut new = text.clone().unwrap_or_default();
    for ((i, least, most), c) in limits.iter().zip(&columns) {
        let unit = if c.unit.is_empty() { unit_apart(&c.name).1 } else { c.unit.as_str() };
        new = with_limit(&new, At { files: &place.files, sheet: &place.sheet }, &c.name, unit, *least, *most).map_err(|e| of(*i, &e))?;
    }
    if text.as_ref() == Some(&new) {
        return Ok(place);
    }
    put(&place.at, text.as_deref(), &new)?;
    // The limits are only kept when this file is held against them.
    let now = rules::find_all(file);
    for ((i, least, most), c) in limits.iter().zip(&columns) {
        match rules::rule_in(&now, &s.table, &c.name) {
            Ok(Some((_, r))) if (least.is_none() || r.least == *least) && (most.is_none() || r.most == *most) => {}
            Ok(_) => return Err(of(*i, &format!("the limits stand in {} now, and they are not used for this file. Look at the file of checks", place.at.display()))),
            Err(e) => return Err(of(*i, &format!("the limits stand in {} now, and the checks cannot be used: {e}", place.at.display()))),
        }
    }
    Ok(place)
}

/// Writes `new` where `old` stood. Somebody else's change in between stays, and that is an error.
fn put(at: &Path, old: Option<&str>, new: &str) -> Result<(), String> {
    if there(at)?.as_deref() != old {
        return Err(CHANGED.into());
    }
    let failed = |e: std::io::Error| format!("{} could not be written: {e}", at.display());
    if old.is_some() {
        return quarter_link::whole(at, new).map_err(failed);
    }
    let mut f = std::fs::File::create_new(at).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { CHANGED.to_string() } else { failed(e) })?;
    f.write_all(new.as_bytes()).map_err(|e| {
        // Half a file of checks would be used as a whole one.
        let _ = std::fs::remove_file(at);
        failed(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOT: At = At { files: "lot.csv", sheet: "" };
    const TWO: &str = "# of drawing 7, rev B\n[[table]]\nfiles = \"lot.csv\"\nrows = 10\n\n[table.column.bore]   # the reamed one\nunit = \"mm\"\nleast = 9.9   # nominal 10\nmost = 10.1\nempty = 0\n\n# the thread\n[table.column.\"pitch d\"]\nmost = 5\n";

    fn ok(text: &str, column: &str, unit: &str, least: Option<f64>, most: Option<f64>) -> String {
        with_limit(text, LOT, column, unit, least, most).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    fn no(text: &str, column: &str, unit: &str, least: Option<f64>, most: Option<f64>) -> String {
        with_limit(text, LOT, column, unit, least, most).unwrap_err()
    }

    fn rule(text: &str, table: usize, column: &str) -> Rule {
        Rules::read(text).unwrap().tables[table].column[column].clone()
    }

    #[test]
    fn a_limit_that_is_there_is_replaced_and_nothing_else() {
        assert_eq!(ok(TWO, "bore", "mm", Some(9.95), None), TWO.replace("least = 9.9   # nominal 10", "least = 9.95   # nominal 10"));
        assert_eq!(ok(TWO, "bore", "mm", Some(9.95), Some(10.05)), TWO.replace("least = 9.9 ", "least = 9.95 ").replace("most = 10.1\n", "most = 10.05\n"));
    }

    #[test]
    fn the_same_limit_again_changes_no_letter() {
        assert_eq!(ok(TWO, "bore", "mm", Some(9.9), Some(10.1)), TWO);
    }

    #[test]
    fn a_limit_that_is_not_there_goes_behind_the_last_line_of_its_column() {
        let new = ok(TWO, "pitch d", "", Some(4.5), None);
        assert_eq!(new, format!("{TWO}least = 4.5\n"));
        let one = "[[table]]\nfiles = \"lot.csv\"\n[table.column.a]\nleast = 1\n\n# of b\n[table.column.b]\nmost = 5\n";
        assert_eq!(ok(one, "a", "", None, Some(2.)), one.replace("least = 1\n", "least = 1\nmost = 2\n"), "not behind the comment of the next one");
    }

    #[test]
    fn a_new_column_stands_behind_the_others_of_its_table() {
        let new = ok(TWO, "depth", "mm", Some(3.), Some(4.25));
        assert_eq!(new, format!("{TWO}\n[table.column.depth]\nunit = \"mm\"\nleast = 3\nmost = 4.25\n"));
    }

    #[test]
    fn a_name_with_blanks_quotes_or_a_bracket_is_written_in_quotes() {
        for name in ["shaft d", "Ø [outer] 1", "a\"b", "a.b", "a # b", "a]b", ""] {
            let new = ok(TWO, name, "", None, Some(2.));
            assert_eq!(rule(&new, 0, name).most, Some(2.), "{new}");
            // And it is found again, so that a second press makes no second rule.
            assert_eq!(rule(&ok(&new, name, "", None, Some(3.)), 0, name).most, Some(3.), "{new}");
        }
        // A name in single quotes, and blanks inside the brackets.
        let odd = "[[table]]\nfiles = \"lot.csv\"\n[ table . column . 'pitch d' ]\n\"most\" = 5\n";
        assert_eq!(ok(odd, "pitch d", "", None, Some(6.)), odd.replace("= 5", "= 6"));
    }

    #[test]
    fn a_rule_in_another_unit_is_refused() {
        let e = no(TWO, "bore", "cm", Some(0.99), None);
        assert!(e.contains("in mm") && e.contains("in cm"), "{e}");
        assert!(no(TWO, "bore", "", Some(9.), None).contains("no unit"), "the file gives no unit");
        // The unit may stand in the name of the rule.
        let named = "[[table]]\nfiles = \"lot.csv\"\n[table.column.\"bore (mm)\"]\nmost = 10.1\n";
        assert!(no(named, "bore", "in", None, Some(0.4)).contains("in mm"));
        assert_eq!(ok(named, "bore", "mm", None, Some(10.2)), named.replace("10.1", "10.2"));
    }

    #[test]
    fn a_rule_without_a_unit_gets_the_one_of_the_file() {
        let text = "[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nmost = 10.1\n";
        assert_eq!(ok(text, "bore", "mm", None, Some(10.2)), "[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nunit = \"mm\"\nmost = 10.2\n");
    }

    /// A yield of at least 0.9, written without a unit, means 90 %. With unit = "%" beside it, it is 0.9 %, and 85 % passed.
    #[test]
    fn a_limit_without_a_unit_does_not_become_one_in_percent() {
        let with = |lines: &str| format!("[[table]]\nfiles = \"lot.csv\"\n[table.column.Yield]\n{lines}");
        for (old, least, most) in [("least = 0.9\n", None, Some(100.)), ("most = 1\n", Some(90.), None), ("least = 0.9\nmost = 1\n", None, Some(100.)), ("target = 0.95\n", Some(90.), Some(100.)), ("gap = 0.1\n", Some(90.), Some(100.)), ("fit_residual = 0.01\n", Some(90.), Some(100.))] {
            let e = no(&with(old), "Yield", "%", least, most);
            assert!(e.contains("another limit of Yield without a unit") && e.contains("unit = \"%\""), "{old}: {e}");
        }
        // Nothing of the old numbers stays, or the rule says what they are, or it asks for no size.
        let new = ok(&with("least = 0.9\nmost = 1\n"), "Yield", "%", Some(90.), Some(100.));
        assert_eq!(new, with("unit = \"%\"\nleast = 90\nmost = 100\n"));
        assert_eq!(ok(&with("unit = \"%\"\nleast = 90\n"), "Yield", "%", None, Some(100.)), with("unit = \"%\"\nleast = 90\nmost = 100\n"));
        assert!(ok(&with("empty = 0\n"), "Yield", "%", None, Some(100.)).contains("unit = \"%\""));
        // In mm the numbers of the file and of the rule are the same ones, and the unit only makes a file in another one Not checked.
        assert_eq!(ok(&with("least = 9.9\n"), "Yield", "mm", None, Some(10.1)), with("unit = \"mm\"\nleast = 9.9\nmost = 10.1\n"));
    }

    #[test]
    fn a_lower_limit_above_the_upper_one_is_refused() {
        assert!(no(TWO, "bore", "mm", Some(11.), Some(10.)).contains("not below"));
        assert!(no(TWO, "new", "", Some(1.), Some(1.)).contains("not below"));
        let e = no(TWO, "bore", "mm", Some(10.1), None);
        assert!(e.contains("not below the upper limit 10.1") && e.contains("already"), "{e}");
        assert!(no("", "bore", "", Some(2.), Some(1.)).contains("not below"));
    }

    #[test]
    fn no_limit_and_no_number_are_refused() {
        assert!(no(TWO, "bore", "mm", None, None).contains("first"));
        assert!(no(TWO, "bore", "mm", Some(f64::NAN), None).contains("number") && no(TWO, "bore", "mm", None, Some(f64::INFINITY)).contains("number"));
    }

    #[test]
    fn of_two_tables_only_the_one_that_is_meant_changes() {
        let other = TWO.replace("lot.csv", "log_*.csv").replace("10.1", "20");
        for text in [format!("{TWO}\n{other}"), format!("{other}\n{TWO}")] {
            let new = ok(&text, "bore", "mm", None, Some(10.05));
            assert_eq!(new, text.replace("most = 10.1\n", "most = 10.05\n"));
            let new = ok(&text, "depth", "", None, Some(3.));
            assert!(new.contains("[table.column.depth]\nmost = 3\n") && Rules::read(&new).unwrap().tables.iter().filter(|t| t.column.contains_key("depth")).all(|t| t.files == "lot.csv"), "{new}");
        }
        // Two that cannot be told apart.
        assert!(no(&format!("{TWO}\n{TWO}"), "bore", "mm", None, Some(10.05)).contains("more than one"));
    }

    #[test]
    fn a_sheet_has_its_own_table() {
        let text = "[[table]]\nfiles = \"b.xlsx\"\nsheet = \"two\"\n[table.column.x]\nmost = 5\n";
        let new = with_limit(text, At { files: "b.xlsx", sheet: "one" }, "x", "", None, Some(7.)).unwrap();
        assert_eq!(new, format!("{text}\n[[table]]\nfiles = \"b.xlsx\"\nsheet = \"one\"\n\n[table.column.x]\nmost = 7\n"));
        assert_eq!(with_limit(&new, At { files: "b.xlsx", sheet: "two" }, "x", "", None, Some(6.)).unwrap(), new.replace("most = 5", "most = 6"));
    }

    /// The other limits of such a file are still those that Entropy made, so the line stays, and the result says it.
    #[test]
    fn limits_that_entropy_made_stay_marked_as_such() {
        let s = Sheet::read(b"id,bore (mm)\n1,9.8\n2,10.2\n3,10.1\n").unwrap();
        let text = rules::learn("lot.csv", &s);
        let new = ok(&text, "bore", "mm", Some(9.7), Some(10.3));
        let r = Rules::read(&new).unwrap();
        assert!(r.tables[0].learned && new.contains("\nlearned = true\n"), "{new}");
        assert_eq!((rule(&new, 0, "bore").least, rule(&new, 0, "bore").most), (Some(9.7), Some(10.3)));
        assert_eq!(rule(&new, 0, "id"), rule(&text, 0, "id"));
    }

    #[test]
    fn line_ends_of_windows_stay() {
        let text = TWO.replace('\n', "\r\n");
        let new = ok(&text, "bore", "mm", Some(9.95), None);
        assert_eq!(new, text.replace("least = 9.9 ", "least = 9.95 "));
        for new in [ok(&text, "pitch d", "", Some(4.), None), ok(&text, "depth", "mm", Some(3.), None), with_limit(&text, At { files: "z.csv", sheet: "" }, "a", "", Some(1.), None).unwrap()] {
            assert!(new.starts_with(&text) && new.len() > text.len() && new.matches('\n').count() == new.matches("\r\n").count(), "{new:?}");
        }
    }

    #[test]
    fn an_empty_and_a_missing_file_begin_a_new_one() {
        let new = ok("", "bore", "mm", Some(9.9), Some(10.1));
        assert!(new.starts_with("# Checks for these tables.") && new.ends_with("\n[[table]]\nfiles = \"lot.csv\"\n\n[table.column.bore]\nunit = \"mm\"\nleast = 9.9\nmost = 10.1\n"), "{new}");
        // One with nothing but a comment keeps it.
        assert!(ok("# mine\n", "bore", "", Some(9.9), None).starts_with("# mine\n\n[[table]]\nfiles = \"lot.csv\"\n"));
    }

    #[test]
    fn a_broken_file_is_left_alone() {
        assert!(no("[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nmost = = 3\n", "bore", "", None, Some(2.)).contains("mistake already"));
        assert!(no("[[table]]\nfiles = \"lot.csv\"\ncolour = 3\n", "bore", "", None, Some(2.)).contains("mistake already"), "a word that means nothing");
        assert!(no("[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nmost = 10.1", "bore", "", None, Some(2.)).contains("line end"));
    }

    /// Forms that TOML allows and that have no line for the limit. They are refused, and never made into something else.
    #[test]
    fn what_cannot_be_edited_by_its_lines_is_refused() {
        for text in [
            "[[table]]\nfiles = \"lot.csv\"\ncolumn = { bore = { most = 5 } }\n",
            "[[table]]\nfiles = \"lot.csv\"\n[table.column]\nbore = { most = 5 }\n",
            "[[table]]\nfiles = \"lot.csv\"\n[table.column]\nbore.most = 5\n",
            "table = [ { files = \"lot.csv\", column = { bore = { most = 5 } } } ]\n",
        ] {
            assert_eq!(no(text, "bore", "", None, Some(4.)), BY_HAND, "{text}");
        }
        // A line in a list of words that looks like the beginning of a table.
        let list = "[[table]]\nfiles = \"lot.csv\"\n[table.column.word]\none_of = [\n  \"most = 3\",\n  \"b\",\n]\n[table.column.bore]\nmost = 5\n";
        assert_eq!(ok(list, "bore", "", None, Some(4.)), list.replace("most = 5", "most = 4"));
    }

    #[test]
    fn two_rules_for_one_column_are_refused() {
        let text = "[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nmost = 5\n[table.column.\"bore (mm)\"]\nmost = 6\n";
        assert!(no(text, "bore", "mm", None, Some(4.)).contains("more than one rule"));
    }

    #[test]
    fn every_digit_of_a_limit_is_kept() {
        for v in [0.1 + 0.2, -1e-9, 1e300, -4., 123456789.125, 1e15, 0.] {
            assert_eq!(rule(&ok("", "x", "", Some(v), None), 0, "x").least, Some(v), "{v}");
        }
    }

    #[test]
    fn files_of_one_kind_have_a_number_at_the_end() {
        for (name, want) in [("run_12.csv", "run_*.csv"), ("log-2026-12-26.csv", "log-*.csv"), ("lot 5.xlsx", "lot *.xlsx"), ("line2_7.csv", "line2_*.csv"), ("M3.csv", "M3.csv"), ("lot.csv", "lot.csv"), ("12.csv", "12.csv"), ("run_12b.csv", "run_12b.csv"), ("run_.csv", "run_.csv"), ("run_1", "run_*"), ("2026-12-26.csv", "2026-12-26.csv"), ("M3_5.csv", "M3_*.csv"), ("größe_1.csv", "größe_*.csv")] {
            assert_eq!(kind(name), want, "{name}");
        }
        assert!(may_meet("*.csv", "run_*.csv") && may_meet("run_11.csv", "run_*.csv") && may_meet("in/run_1*.csv", "run_*.csv"));
        assert!(!may_meet("temp_*.csv", "run_*.csv") && !may_meet("lot.csv", "run_*.csv"));
    }

    fn room(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entropy-keep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // A folder of its own project, so that nothing above it counts.
        std::fs::create_dir_all(d.join(".git")).unwrap();
        d
    }

    /// The whole way: a limit is kept from one file, and the next file of its kind fails on it.
    #[test]
    fn a_limit_that_was_kept_judges_the_next_file() {
        let d = room("next");
        let (a, b) = (d.join("run_1.csv"), d.join("run_2.csv"));
        std::fs::write(&a, "id,bore (mm)\n1,9.8\n2,10.0\n").unwrap();
        std::fs::write(&b, "id,bore (mm)\n1,9.8\n2,10.3\n").unwrap();
        let s = Sheet::read(&std::fs::read(&a).unwrap()).unwrap();
        let p = keep(&a, &s, 1, Some(9.7), Some(10.1), &rules::find_all(&a)).unwrap();
        assert_eq!((p.at, p.files.as_str()), (d.join(FILE), "run_*.csv"));
        let of = |f: &Path| rules::held(f, &Sheet::read(&std::fs::read(f).unwrap()).unwrap()).unwrap().unwrap().1;
        assert!(of(&a).iter().all(|f| f.holds), "{:?}", of(&a));
        assert!(of(&b).iter().any(|f| !f.holds && !f.not_checked && f.rows == [1]), "{:?}", of(&b));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The limit of x1, x2 and x3 across a row is one limit of three columns. Only x1 got it, and the next file passed with x2 = 400.
    #[test]
    fn a_limit_of_columns_across_a_row_is_kept_for_all_of_them() {
        let d = room("across");
        let (a, b) = (d.join("run_1.csv"), d.join("run_2.csv"));
        std::fs::write(&a, "id,x1 (mm),x2 (mm),x3 (mm)\n1,9.8,9.9,10\n2,10.0,9.9,9.8\n").unwrap();
        std::fs::write(&b, "id,x1 (mm),x2 (mm),x3 (mm)\n1,9.8,400,10\n2,10.0,9.9,9.8\n").unwrap();
        let s = Sheet::read(&std::fs::read(&a).unwrap()).unwrap();
        let limits: Vec<_> = crate::subgroups::alike(&s, 1).into_iter().map(|i| (i, Some(9.7), Some(10.1))).collect();
        assert_eq!(limits.len(), 3);
        // One that cannot get it, and none of them has it. The reason names the column.
        let theirs = "[[table]]\nfiles = \"run_*.csv\"\n[table.column.x3]\nunit = \"cm\"\nmost = 1.2\n";
        std::fs::write(d.join(FILE), theirs).unwrap();
        let why = keep_all(&a, &s, &limits, &rules::find_all(&a)).unwrap_err();
        assert!(why.starts_with("x3: "), "{why}");
        assert_eq!(std::fs::read_to_string(d.join(FILE)).unwrap(), theirs);
        std::fs::remove_file(d.join(FILE)).unwrap();
        // Without checks they begin one file with one [[table]].
        let p = keep_all(&a, &s, &limits, &rules::find_all(&a)).unwrap();
        assert_eq!(p.files, "run_*.csv");
        let r = Rules::read(&std::fs::read_to_string(&p.at).unwrap()).unwrap();
        assert_eq!((r.tables.len(), r.tables[0].column.len()), (1, 3));
        assert!(r.tables[0].column.values().all(|r| (r.least, r.most) == (Some(9.7), Some(10.1))));
        let of = |f: &Path| rules::held(f, &Sheet::read(&std::fs::read(f).unwrap()).unwrap()).unwrap().unwrap().1;
        assert!(of(&a).iter().all(|f| f.holds), "{:?}", of(&a));
        assert!(of(&b).iter().any(|f| !f.holds && !f.not_checked && f.rows == [0]), "{:?}", of(&b));
        assert!(keep_all(&a, &s, &[], &rules::find_all(&a)).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Somebody wrote another limit since the window read the checks. It stays, and nothing is written.
    #[test]
    fn a_change_of_somebody_else_is_never_written_over() {
        let d = room("meanwhile");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,bore\n1,9.8\n2,10.0\n").unwrap();
        let s = Sheet::read(&std::fs::read(&f).unwrap()).unwrap();
        let seen = rules::find_all(&f);
        let theirs = "[[table]]\nfiles = \"lot.csv\"\n[table.column.bore]\nmost = 12\n";
        std::fs::write(d.join(FILE), theirs).unwrap();
        assert_eq!(keep(&f, &s, 1, None, Some(10.1), &seen), Err(CHANGED.to_string()));
        assert_eq!(put(&d.join(FILE), None, "x"), Err(CHANGED.to_string()));
        assert_eq!(put(&d.join(FILE), Some("what it was"), "x"), Err(CHANGED.to_string()));
        assert_eq!(std::fs::read_to_string(d.join(FILE)).unwrap(), theirs);
        assert!(keep(&f, &s, 1, None, Some(10.1), &rules::find_all(&f)).is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    /// The whole way with a sheet of percentages: 85 % under "at least 0.9" is Not checked before and after, and never a PASS.
    #[test]
    fn a_kept_limit_gives_an_older_one_no_new_meaning() {
        use crate::workbook::{Page, Row, Value};
        let d = room("percent");
        let f = d.join("lot.xlsx");
        std::fs::write(&f, "x").unwrap();
        let cells = [Value::Text("Yield".into()), Value::Percent(0.85), Value::Percent(0.96), Value::Percent(0.97)];
        let rows = cells.into_iter().enumerate().map(|(i, v)| Row { at: i as u32 + 1, hidden: false, formulas: vec![], cells: vec![(0, Value::Text(if i == 0 { "Sample".into() } else { format!("S{i}").into() })), (1, v)] }).collect();
        let s = crate::lists::table(&Page { rows, ..Page::default() });
        assert!(s.percent_by_cells(&s.columns[1]));
        let old = "[[table]]\nfiles = \"lot.xlsx\"\n[table.column.Yield]\nleast = 0.9\n";
        std::fs::write(d.join(FILE), old).unwrap();
        let why = keep(&f, &s, 1, None, Some(100.), &rules::find_all(&f)).unwrap_err();
        assert!(why.contains("without a unit"), "{why}");
        assert_eq!(std::fs::read_to_string(d.join(FILE)).unwrap(), old);
        assert!(rules::held(&f, &s).unwrap().unwrap().1.iter().all(|f| !f.holds || !f.rule.contains("0.9")));
        // Both typed in % take the place of the old one, and then 85 % fails.
        keep(&f, &s, 1, Some(90.), Some(100.), &rules::find_all(&f)).unwrap();
        assert!(rules::held(&f, &s).unwrap().unwrap().1.iter().any(|f| !f.holds && !f.not_checked && f.rows == [0]));
        let _ = std::fs::remove_dir_all(d);
    }

    /// A Parquet file can have Q1 (K) beside Q1 (degC). A rule for Q1 without a unit is used for neither, and a kept limit does not change that.
    #[test]
    fn a_rule_that_cannot_be_used_is_not_made_usable() {
        let d = room("whole-heading");
        let f = d.join("run.parquet");
        std::fs::write(&f, "x").unwrap();
        let mut s = Sheet::read(b"id,Q1\n1,290\n2,291\n").unwrap();
        s.columns[1].name = "Q1 (K)".into();
        let old = "[[table]]\nfiles = \"run.parquet\"\n[table.column.Q1]\nleast = 15\n";
        std::fs::write(d.join(FILE), old).unwrap();
        let why = keep(&f, &s, 1, None, Some(300.), &rules::find_all(&f)).unwrap_err();
        assert!(why.contains("gives no unit"), "{why}");
        assert_eq!(std::fs::read_to_string(d.join(FILE)).unwrap(), old);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Checks of a folder above speak of other runs. A new pattern beside them would take those runs from them, so only this file is named.
    #[test]
    fn a_new_pattern_takes_no_file_from_other_checks() {
        let d = room("above");
        let sub = d.join("day");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(d.join(FILE), "[[table]]\nfiles = \"day/run_9*.csv\"\n[table.column.bore]\nmost = 12\n").unwrap();
        let f = sub.join("run_1.csv");
        std::fs::write(&f, "id,bore\n1,9.8\n2,10.0\n").unwrap();
        let s = Sheet::read(&std::fs::read(&f).unwrap()).unwrap();
        assert_eq!(keep(&f, &s, 1, None, Some(10.1), &rules::find_all(&f)).unwrap().files, "run_1.csv");
        // Beside it: names that cannot meet leave the pattern, others do not.
        std::fs::remove_file(d.join(FILE)).unwrap();
        for (theirs, want) in [("temp_*.csv", "run_*.csv"), ("run_9*.csv", "run_1.csv")] {
            std::fs::write(sub.join(FILE), format!("[[table]]\nfiles = \"{theirs}\"\n[table.column.bore]\nmost = 12\n")).unwrap();
            assert_eq!(keep(&f, &s, 1, None, Some(10.1), &rules::find_all(&f)).unwrap().files, want);
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
