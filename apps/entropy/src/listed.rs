//! Serials that are listed twice, or that are missing in a run that is otherwise whole. A list of 200 boards passed its limits with three
//! serials in two rows each and three others nowhere, and "All 4 checks passed" was read as 200 boards. No check asked about it, so what is
//! said from here changes no result. It says what is in the column, and never that a part was not measured: a scrapped board has no row either.

use std::collections::HashMap;

use crate::by_part::result_row;
use crate::mixed::plain;
use crate::rules::{Table, speaks_of, toml_key};
use crate::sheet::{Sheet, clean, nothing};

/// With fewer values nobody can say that nearly all of them differ.
const LEAST: usize = 10;
/// One in this many may be a repeat, and one in this many numbers may be missing. With more it is a log, or a sample of a lot.
const FEW: usize = 10;
/// How many values a note names.
const NAMED: usize = 5;

/// It is in every note from here, so that the window knows it among the others.
pub const NOT_ASKED: &str = "The checks do not ask about this, and the result stays the same.";

/// What is said of one column.
pub(crate) struct Listed {
    /// Its place in the table.
    pub column: usize,
    /// The note names numbers that are missing.
    pub missing: bool,
    pub note: String,
}

const SERIAL: [&str; 9] = ["serial", "serials", "serialno", "serialnr", "serialnum", "serialnumber", "serialid", "sn", "snr"];
const THINGS: [&str; 9] = ["board", "pcb", "pcba", "unit", "device", "dut", "uut", "module", "specimen"];
const ATTEMPT: [&str; 6] = ["attempt", "try", "trial", "retest", "repeat", "run"];
const OTHER_ATTEMPT: [&str; 7] = ["attempts", "retry", "retries", "retests", "repetition", "rep", "replicate"];

/// "", "id" and "no" behind the name of a thing.
fn numbered(rest: &str) -> bool {
    matches!(rest, "" | "id" | "no" | "nr" | "num" | "number")
}

/// Whether a heading names parts: Serial No., S/N, board, Unit ID, DUT serial. A part number names a kind of part, and is none.
fn names_parts(heading: &str) -> bool {
    let n = plain(heading);
    let after = |t: &str| n.strip_prefix(t).is_some_and(|rest| numbered(rest) || SERIAL.contains(&rest));
    SERIAL.contains(&n.as_str()) || THINGS.iter().any(|t| after(t)) || matches!(n.as_str(), "part" | "partid") || n.strip_prefix("part").is_some_and(|rest| SERIAL.contains(&rest))
}

fn names_attempts(heading: &str) -> bool {
    let n = plain(heading);
    OTHER_ATTEMPT.contains(&n.as_str()) || ATTEMPT.iter().any(|t| n.strip_prefix(t).is_some_and(numbered))
}

/// "a, b and c", and of many the first ones and how many more.
fn some(names: &[String], all: usize) -> String {
    match names {
        [one] if all == 1 => one.clone(),
        [before @ .., last] if all == names.len() => format!("{} and {last}", before.join(", ")),
        _ => format!("{} and {} more", names.join(", "), all - names.len()),
    }
}

/// The numbers that are not there in a run that is otherwise whole.
struct Run {
    first: String,
    last: String,
    /// How many numbers the whole run has.
    whole: usize,
    missing: usize,
    named: Vec<String>,
}

/// SN0001 to SN0200 is a run: one beginning, and digits that count. 0001 and 1 in one column are two ways of writing, and no run.
fn run(names: &[&str]) -> Option<Run> {
    let apart = |n: &str| n.len() - n.bytes().rev().take_while(u8::is_ascii_digit).count();
    let head = names.first().map(|n| &n[..apart(n)])?;
    // 1.1 and 1.2 are numbers with decimals, and -5 is no serial.
    if head.ends_with(['.', ',']) || matches!(head, "-" | "+") {
        return None;
    }
    let digits: Vec<&str> = names.iter().map(|n| n.strip_prefix(head).filter(|d| (1..=18).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))).collect::<Option<_>>()?;
    let width = digits[0].len();
    let padded = digits.iter().any(|d| d.len() > 1 && d.starts_with('0'));
    if padded && digits.iter().any(|d| d.len() != width) {
        return None;
    }
    let mut n: Vec<u64> = digits.iter().map(|d| d.parse().ok()).collect::<Option<_>>()?;
    n.sort_unstable();
    n.dedup();
    let (first, last) = (*n.first()?, *n.last()?);
    let whole = usize::try_from(last - first + 1).ok()?;
    let missing = whole - n.len();
    if missing == 0 || missing > whole / FEW {
        return None;
    }
    let name = |v: u64| if padded { format!("{head}{v:0width$}") } else { format!("{head}{v}") };
    Some(Run { first: name(first), last: name(last), whole, missing, named: n.windows(2).flat_map(|w| w[0] + 1..w[1]).take(NAMED).map(name).collect() })
}

/// The first column of parts that has something to say.
pub(crate) fn look(t: &Table, s: &Sheet) -> Option<Listed> {
    (0..s.columns.len()).find_map(|at| of_column(t, s, at))
}

fn of_column(t: &Table, s: &Sheet, at: usize) -> Option<Listed> {
    let c = &s.columns[at];
    if !(names_parts(&c.name) || !t.part.trim().is_empty() && speaks_of(t.part.trim(), &c.name)) {
        return None;
    }
    // Where two serials may be read as one, or a number in two ways, nothing is known about repeats.
    if c.dates || s.rows < LEAST || s.clash(at).is_some() || s.merged(c).is_some() || s.doubt_words(&[&c.name]).is_some() {
        return None;
    }
    // Each value in the order of the file, with its rows.
    let (mut place, mut all, mut count): (HashMap<String, usize>, Vec<(String, Vec<usize>)>, usize) = (HashMap::new(), vec![], 0);
    for row in 0..s.rows {
        let written = s.written(c, row);
        let name = written.trim();
        if nothing(clean(name)) || result_row(name) {
            continue;
        }
        count += 1;
        match place.get(name) {
            Some(k) => all[*k].1.push(row),
            None => {
                place.insert(name.to_string(), all.len());
                all.push((name.to_string(), vec![row]));
            }
        }
        // A log with many rows for each part is left early.
        if count - all.len() > s.rows / FEW {
            return None;
        }
    }
    if count < LEAST || count - all.len() > count / FEW {
        return None;
    }
    let twice: Vec<&(String, Vec<usize>)> = all.iter().filter(|x| x.1.len() > 1).collect();
    if s.columns.iter().enumerate().any(|(i, k)| i != at && names_attempts(&k.name) && tells_apart(s, i, &twice)) {
        return None;
    }
    // A rule that is there is the one to add to, by the name that it has.
    let rule = t.column.iter().find(|(key, _)| speaks_of(key, &c.name));
    let unique = rule.is_some_and(|x| x.1.unique);
    let twice = if unique { vec![] } else { twice };
    // Rows that were not read may have the numbers.
    let read = !s.cut && s.skipped == 0 && s.torn.is_none() && s.damage.is_empty();
    let run = if read && rule.is_none_or(|x| x.1.gap.is_none()) { run(&all.iter().map(|x| x.0.as_str()).collect::<Vec<_>>()) } else { None };
    // With both rules the table fails for too few rows already.
    let run = run.filter(|r| !(unique && t.rows >= r.whole));
    if twice.is_empty() && run.is_none() {
        return None;
    }
    let mut said = vec![format!("{} has {} different values in {count} rows.", c.name, all.len())];
    if !twice.is_empty() {
        let named: Vec<String> = twice.iter().take(NAMED).map(|(name, rows)| match rows.as_slice() {
            [a, b] => format!("{name} (rows {} and {})", a + 1, b + 1),
            _ => format!("{name} ({} rows, the first is row {})", rows.len(), rows[0] + 1),
        }).collect();
        said.push(format!("{} in more than one row: {}.", if twice.len() == 1 { "1 value is".to_string() } else { format!("{} values are", twice.len()) }, some(&named, twice.len())));
    }
    if let Some(r) = &run {
        said.push(format!("The numbers run from {} to {}, and {} of them {} not in the column: {}.", r.first, r.last, r.missing, if r.missing == 1 { "is" } else { "are" }, some(&r.named, r.missing)));
    }
    said.push(NOT_ASKED.to_string());
    // `rows` counts rows, and a serial in two rows fills the place of one that is missing. So it needs `unique` beside it.
    let mut add = vec![];
    if !unique {
        add.push(format!("unique = true under [table.column.{}]", toml_key(rule.map_or(&c.name, |x| x.0))));
    }
    if let Some(r) = run.as_ref().filter(|r| t.rows < r.whole) {
        add.push(format!("rows = {} under files{}", r.whole, if t.rows > 0 { format!(" in place of rows = {}", t.rows) } else { String::new() }));
    }
    said.push(format!("To check it, write {} in checks.toml.", add.join(" and ")));
    Some(Listed { column: at, missing: run.is_some(), note: said.join(" ") })
}

/// Whether a column for the attempt says why a part has several rows: it is a list of retests, and in the rows of one part it never says
/// the same. A column that says one thing in the whole table, such as run 7, tells nothing apart.
fn tells_apart(s: &Sheet, at: usize, twice: &[&(String, Vec<usize>)]) -> bool {
    let c = &s.columns[at];
    let says = |row: usize| s.written(c, row).trim().to_string();
    let first = says(0);
    (1..s.rows).any(|row| says(row) != first) && twice.iter().all(|(_, rows)| {
        let mut said: Vec<String> = rows.iter().map(|r| says(*r)).collect();
        said.sort_unstable();
        said.windows(2).all(|w| w[0] != w[1])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;

    /// What is said of a table with a serial and a voltage in each row. `under` stands under files in the checks.
    fn said(head: &str, rows: &[String], under: &str) -> Option<String> {
        let s = Sheet::read(format!("{head}\n{}", rows.iter().map(|r| format!("{r}\n")).collect::<String>()).as_bytes()).unwrap();
        let t = Rules::read(&format!("[[table]]\nfiles = \"*\"\n{under}")).unwrap().tables.remove(0);
        look(&t, &s).map(|l| l.note)
    }

    /// The numbers from 1 to `last` without some of them.
    fn but(last: u32, without: &[u32], name: impl Fn(u32) -> String) -> Vec<String> {
        (1..=last).filter(|n| !without.contains(n)).map(|n| format!("{},{}.5", name(n), n % 7)).collect()
    }

    /// 1 to 40 without 8 is 39 rows. With 3 and 12 once more it is 41 rows: 3 is in row 3 and in row 40, and 12, behind the 8 that is not
    /// there, in row 11 and in row 41.
    #[test]
    fn what_is_twice_and_what_is_missing_is_named() {
        let mut rows = but(40, &[8], |n| n.to_string());
        rows.extend(["3,1.5".to_string(), "12,1.5".to_string()]);
        assert_eq!(said("board,volts", &rows, "").unwrap(), format!("board has 39 different values in 41 rows. 2 values are in more than one row: 3 (rows 3 and 40) and 12 (rows 11 and 41). The numbers run from 1 to 40, and 1 of them is not in the column: 8. {NOT_ASKED} To check it, write unique = true under [table.column.board] and rows = 40 under files in checks.toml."));
        // What the checks ask already is not said, and what they do not ask is.
        let w = said("board,volts", &rows, "rows = 30\n[table.column.board]\nunique = true\n").unwrap();
        assert!(!w.contains("more than one row") && w.ends_with("To check it, write rows = 40 under files in place of rows = 30 in checks.toml."), "{w}");
        assert!(said("board,volts", &rows, "rows = 40\n").unwrap().ends_with("To check it, write unique = true under [table.column.board] in checks.toml."));
        assert_eq!(said("board,volts", &rows, "rows = 40\n[table.column.board]\nunique = true\n"), None);
    }

    /// SN001 to SN030 without SN007 is 29 rows. The zeros are written as the file has them.
    #[test]
    fn a_run_may_have_letters_before_its_numbers() {
        let sn = |n: u32| format!("SN{n:03}");
        let w = said("Serial No.,volts", &but(30, &[7], sn), "").unwrap();
        assert!(w.contains("29 different values in 29 rows. The numbers run from SN001 to SN030, and 1 of them is not in the column: SN007.") && w.contains("[table.column.\"Serial No.\"]"), "{w}");
        // A whole run has nothing to name.
        assert_eq!(said("serial,volts", &but(30, &[], sn), ""), None);
        // Two ways of writing are no run.
        assert_eq!(said("serial,volts", &but(30, &[7], |n| if n < 15 { sn(n) } else { format!("SN{n}") }), ""), None);
    }

    /// 100 rows with 93 serials: seven of them are there twice. Five are named and 7 - 5 = 2 are counted.
    #[test]
    fn of_many_the_first_five_are_named() {
        let mut rows = but(93, &[], |n| format!("A{n}"));
        rows.extend((1..=7).map(|n| format!("A{n},2.5")));
        let w = said("sn,volts", &rows, "").unwrap();
        assert!(w.contains("93 different values in 100 rows. 7 values are in more than one row: A1 (rows 1 and 94), ") && w.contains("A5 (rows 5 and 98) and 2 more.") && !w.contains("The numbers run"), "{w}");
    }

    /// 1 to 40 without 33 are 39 boards, and 5, 9 and 21 were measured again: 42 rows. The column for the attempt says 2 there.
    #[test]
    fn a_list_of_retests_with_a_column_for_the_attempt_is_as_it_should_be() {
        let list = |again: &str| but(40, &[33], |n| n.to_string()).into_iter().map(|r| format!("{r},1")).chain([5, 9, 21].map(|n| format!("{n},1.5,{again}"))).collect::<Vec<_>>();
        for head in ["attempt", "Attempt No.", "retest", "Run"] {
            assert_eq!(said(&format!("serial,volts,{head}"), &list("2"), ""), None, "{head}");
        }
        // Attempt 1 twice is no retest, and a column of remarks says nothing about attempts.
        assert!(said("serial,volts,attempt", &list("1"), "").is_some_and(|w| w.contains("3 values are in more than one row")));
        assert!(said("serial,volts,station", &list("2"), "").is_some());
    }

    #[test]
    fn a_log_a_sample_and_other_columns_get_no_note() {
        // 20 boards with 10 rows each.
        let log: Vec<String> = (0..200).map(|i| format!("{},{}.5", i / 10 + 1, i % 7)).collect();
        assert_eq!(said("serial,volts", &log, ""), None);
        // Every seventh board of a lot: 1, 8, 15 and so on. It is no run with gaps.
        let sample: Vec<String> = (0..30).map(|i| format!("{},{}.5", 7 * i + 1, i % 7)).collect();
        assert_eq!(said("serial,volts", &sample, ""), None);
        // Nine rows are too few to say that nearly all differ.
        assert_eq!(said("serial,volts", &but(10, &[4], |n| n.to_string()), ""), None);
        // The heading names no part, unless the checks say that it does.
        let rows = but(40, &[8], |n| n.to_string());
        assert_eq!(said("n,volts", &rows, ""), None);
        assert!(said("n,volts", &rows, "part = \"n\"\n").is_some());
    }

    #[test]
    fn the_headings_that_name_parts() {
        for h in ["serial", "Serial No.", "S/N", "SN", "board", "Board ID", "unit id", "unit", "DUT", "dut_serial", "PCB number", "part", "part serial"] {
            assert!(names_parts(h), "{h}");
        }
        for h in ["part number", "Part No.", "n", "time", "Iq_unit", "sample", "units", "id", "snow", "onboard temperature"] {
            assert!(!names_parts(h), "{h}");
        }
    }
}
