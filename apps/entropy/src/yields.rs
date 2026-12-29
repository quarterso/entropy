//! How many passed, and what failed most (job 4). From the rows of a tester's file: one row per test, with the serial of
//! the unit and its result. A unit that was tested again counts once:
//!
//! - first pass yield: the units that passed their first test, of all units;
//! - final yield: the units whose last test passed, of all units.
//!
//! The order of the tests is the order of the rows, or of a time column when one is given. A row without a serial, or
//! with a result that is neither a pass nor a fail, is Not checked and named, and never counted as either.

use std::collections::HashMap;

use crate::sheet::{Cells, Sheet};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    /// The day, the station: what the units are grouped by. Empty for all.
    pub name: String,
    pub units: usize,
    pub first_pass: usize,
    pub final_pass: usize,
}

impl Part {
    pub fn first_rate(&self) -> f64 {
        self.first_pass as f64 / self.units.max(1) as f64
    }

    pub fn final_rate(&self) -> f64 {
        self.final_pass as f64 / self.units.max(1) as f64
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Yields {
    pub all: Part,
    /// For each group, in the order in which they first come. A unit belongs to the group of its first test.
    pub by: Vec<Part>,
    /// Tests that were read, and those that were a second or later test of a unit.
    pub tests: usize,
    pub retests: usize,
    /// Failure reasons over the failed tests, most first, with how many and the share of all failed tests so far in %.
    /// Reasons below the cutoff stand together as "Other", last.
    pub pareto: Vec<(String, usize, f64)>,
    /// Rows that were not counted, and why, counted from 1.
    pub not_checked: Vec<String>,
    /// How it was counted, in words, for the page.
    pub how: Vec<String>,
}

const PASS: &[&str] = &["pass", "passed", "ok", "good", "p", "1", "true", "yes", "i.o.", "io"];
const FAIL: &[&str] = &["fail", "failed", "ng", "bad", "f", "0", "false", "no", "n.i.o.", "nio", "reject", "rejected"];

/// Pass, fail, or neither.
pub fn verdict(s: &str) -> Option<bool> {
    let s = s.trim().to_lowercase();
    if PASS.contains(&s.as_str()) {
        Some(true)
    } else if FAIL.contains(&s.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// The columns by name in a table, and the cutoff for "Other" in percent of the failed tests.
pub struct Ask<'a> {
    pub serial: &'a str,
    pub result: &'a str,
    pub reason: Option<&'a str>,
    pub by: Option<&'a str>,
    /// A column of dates: the units are grouped by the ISO week (Monday first) of their first test, "2026-W51".
    pub week: Option<&'a str>,
    pub time: Option<&'a str>,
    pub other_below: f64,
}

pub fn of_sheet(s: &Sheet, a: &Ask) -> Result<Yields, String> {
    let col = |n: &str| -> Result<&crate::sheet::Column, String> {
        let i = s.column(n)?.ok_or_else(|| format!("The table has no column {n}"))?;
        match s.clash(i) { Some(why) => Err(why), None => Ok(&s.columns[i]) }
    };
    let words = |n: &str| -> Result<Vec<String>, String> {
        let c = col(n)?;
        match s.merged(c) { Some(why) => Err(why), None => Ok((0..s.rows).map(|i| s.written(c, i)).collect()) }
    };
    // 1 and 0 are a pass and a fail as numbers, however they are written.
    let result = |n: &str| -> Result<Vec<String>, String> { let c = col(n)?; Ok((0..s.rows).map(|i| { let t = c.text(i); if t.is_empty() { s.written(c, i) } else { t } }).collect()) };
    let time = a.time.map(|t| col(t).and_then(|c| match &c.cells {
        Cells::Numbers(v) => Ok(v.clone()),
        // A tester file of words keeps its dates as words: those written year first are times, as for --week.
        Cells::Words { .. } => {
            let v: Vec<f64> = (0..s.rows).map(|i| crate::sheet::year_first(&c.text(i)).unwrap_or(f64::NAN)).collect();
            if v.iter().any(|x| x.is_finite()) { Ok(v) } else { Err(format!("{t} holds no numbers or times. Write dates year first, such as 2026-12-14 10:00")) }
        }
    })).transpose()?;
    if a.by.is_some() && a.week.is_some() {
        return Err("--by and --week cannot be used together: a unit is in one group".into());
    }
    let mut notes = vec![];
    // With the day first the order of the tests is another: first and final yield can change places, and weeks too.
    for name in [a.time, a.week].into_iter().flatten() {
        if let Ok(c) = col(name) && s.unsure_dates(&c.name) {
            notes.push(format!("{}: nothing says whether 03/04/2026 is March 4 or April 3. The dates were read month first; with the day first, the yields can be others. Write dates year first, such as 2026-04-03.", c.name));
        }
    }
    let by = match (a.by, a.week) {
        (Some(b), _) => Some(words(b)?),
        (_, Some(w)) => Some(weeks(s, col(w)?, &mut notes)?),
        _ => None,
    };
    let mut y = yields(&words(a.serial)?, &result(a.result)?, a.reason.map(words).transpose()?.as_deref(), by.as_deref(), time.as_deref(), a.other_below);
    y.not_checked.extend(notes);
    Ok(y)
}

/// The ISO week of a count of days since 1970, "2026-W51": weeks start on Monday, and week 1 is the one with the first Thursday.
pub fn iso_week(days: i64) -> String {
    // Howard Hinnant's way, in both directions.
    let from_civil = |y: i64, m: i64, d: i64| { let (y, m2) = (if m <= 2 { y - 1 } else { y }, (m + 9) % 12); let era = y.div_euclid(400); let yoe = y - era * 400; era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1 - 719_468 };
    let year = |days: i64| { let z = days + 719_468; let era = z.div_euclid(146_097); let doe = z - era * 146_097; let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let m = (5 * doy + 2) / 153; yoe + era * 400 + i64::from(m >= 10) };
    // The Thursday of this week says which year the week belongs to.
    let thursday = days - (days + 3).rem_euclid(7) + 3;
    let y = year(thursday);
    format!("{y}-W{:02}", (thursday - from_civil(y, 1, 1)) / 7 + 1)
}

/// The week of each row, from a column of dates: dates the reader turned into seconds, or words written year first
/// (2026-12-14). A row with no date, or a date that cannot be placed, has no week: it is "" and said in `notes`.
fn weeks(s: &Sheet, c: &crate::sheet::Column, notes: &mut Vec<String>) -> Result<Vec<String>, String> {
    let secs: Vec<Option<f64>> = match &c.cells {
        Cells::Numbers(v) if c.dates => {
            let start = s.starts.iter().find(|x| x.0 == c.name).map(|x| x.1).ok_or_else(|| format!("{} is a column of dates whose first date is not known here, so the week cannot be told", c.name))?;
            v.iter().map(|x| x.is_finite().then(|| start + x)).collect()
        }
        Cells::Numbers(_) => return Err(format!("{} is not a column of dates. Dates written year first, such as 2026-12-14, give a week", c.name)),
        Cells::Words { .. } => (0..s.rows).map(|i| crate::sheet::year_first(&c.text(i))).collect(),
    };
    let unplaced: Vec<usize> = (0..s.rows).filter(|i| secs[*i].is_none() && !c.text(*i).trim().is_empty()).collect();
    if let Some(f) = unplaced.first() {
        notes.push(format!("{} of {} cannot be placed in a week: write dates year first, such as 2026-12-14. The first is row {}: \"{}\".", crate::sheet::short(unplaced.len() as f64) + if unplaced.len() == 1 { " date" } else { " dates" }, c.name, f + 1, c.text(*f)));
    }
    Ok(secs.iter().map(|x| x.map(|x| iso_week((x / 86_400.).floor() as i64)).unwrap_or_default()).collect())
}

pub fn yields(serial: &[String], result: &[String], reason: Option<&[String]>, by: Option<&[String]>, time: Option<&[f64]>, other_below: f64) -> Yields {
    let mut y = Yields::default();
    let mut order: Vec<usize> = (0..serial.len().min(result.len())).collect();
    if let Some(t) = time {
        // Stable: tests at the same time keep the order of their rows. A test without a time goes last.
        order.sort_by(|a, b| t.get(*a).copied().unwrap_or(f64::NAN).total_cmp(&t.get(*b).copied().unwrap_or(f64::NAN)).then(a.cmp(b)));
        let no_time = order.iter().filter(|i| !t.get(**i).is_some_and(|x| x.is_finite())).count();
        if no_time > 0 {
            y.not_checked.push(format!("{no_time} {} no time and {} counted after the others.", if no_time == 1 { "test has" } else { "tests have" }, if no_time == 1 { "is" } else { "are" }));
        }
    }
    // Each unit: its group, the result of its first test, and of its last.
    let mut units: HashMap<&str, (usize, bool, bool)> = HashMap::new();
    let mut groups: Vec<String> = vec![];
    let mut failed: HashMap<String, usize> = HashMap::new();
    for i in order {
        let (s, r) = (serial[i].trim(), result[i].trim());
        // N/A is no serial either: all units without one would be one unit that was tested again and again.
        if crate::sheet::nothing(s) {
            y.not_checked.push(format!("Row {}: no serial, so it cannot be told which unit it is.", i + 1));
            continue;
        }
        let Some(pass) = verdict(r) else {
            y.not_checked.push(format!("Row {}: the result \"{r}\" is neither a pass nor a fail.", i + 1));
            continue;
        };
        y.tests += 1;
        if !pass {
            let why = reason.and_then(|w| w.get(i)).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).unwrap_or_else(|| "(no reason given)".into());
            *failed.entry(why).or_default() += 1;
        }
        match units.get_mut(s) {
            Some(u) => {
                y.retests += 1;
                u.2 = pass;
            }
            None => {
                let g = by.and_then(|b| b.get(i)).map(|g| g.trim().to_string()).unwrap_or_default();
                if by.is_some() && g.is_empty() {
                    y.not_checked.push(format!("Row {}: its group is blank, so unit {s} is counted under (none).", i + 1));
                }
                let at = groups.iter().position(|x| *x == g).unwrap_or_else(|| { groups.push(g); groups.len() - 1 });
                units.insert(s, (at, pass, pass));
            }
        }
    }
    y.by = groups.iter().map(|g| Part { name: g.clone(), ..Part::default() }).collect();
    for (g, first, last) in units.values() {
        for p in [&mut y.all, &mut y.by[*g]] {
            p.units += 1;
            p.first_pass += usize::from(*first);
            p.final_pass += usize::from(*last);
        }
    }
    if by.is_none() {
        y.by.clear();
    }
    // Most first; of two alike, the name decides, so the page is the same every time.
    let all_failed: usize = failed.values().sum();
    let mut reasons: Vec<(String, usize)> = failed.into_iter().collect();
    reasons.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let (mut kept, mut other, mut sum) = (vec![], 0, 0);
    for (r, n) in reasons {
        if (n as f64) * 100. < other_below * all_failed as f64 {
            other += n;
        } else {
            sum += n;
            kept.push((r, n, 100. * sum as f64 / all_failed as f64));
        }
    }
    if other > 0 {
        kept.push(("Other".into(), other, 100.));
    }
    y.pareto = kept;
    y.how = vec![
        format!("A unit is one serial. {} tests of {} units were read; {} of them repeated a unit.", y.tests, y.all.units, y.retests),
        "First pass yield: units that passed their first test. Final yield: units whose last test passed. A retest never counts a unit twice.".into(),
        format!("The order of the tests is {}.", if time.is_some() { "that of the time column" } else { "that of the rows" }),
    ];
    if all_failed > 0 {
        y.how.push(format!("The failure reasons are counted over the {all_failed} failed tests{}.", if other_below > 0. { format!(". Reasons below {} % of them stand together as Other", crate::sheet::short(other_below)) } else { String::new() }));
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    /// Counted by hand: units A to E. B failed and passed on its retest, C failed twice, D was tested twice and passed
    /// both times, E passed. First pass: A, D, E = 3 of 5. Final: A, B, D, E = 4 of 5.
    #[test]
    fn a_retest_counts_a_unit_once() {
        let serial = v(&["A", "B", "C", "B", "D", "C", "D", "E"]);
        let result = v(&["pass", "FAIL", "fail", "Pass", "ok", "NG", "pass", "1"]);
        let reason = v(&["", "short", "open", "", "", "open", "", ""]);
        let y = yields(&serial, &result, Some(&reason), None, None, 0.);
        assert_eq!(y.all, Part { name: String::new(), units: 5, first_pass: 3, final_pass: 4 });
        assert_eq!((y.tests, y.retests), (8, 3));
        assert_eq!(y.pareto, [("open".to_string(), 2, 100. * 2. / 3.), ("short".into(), 1, 100.)]);
        assert!(y.not_checked.is_empty());
        assert!(y.how[1].contains("never counts a unit twice"));
    }

    #[test]
    fn rows_that_say_nothing_are_not_checked_and_named() {
        let y = yields(&v(&["A", "", "B", "C"]), &v(&["pass", "pass", "maybe", "fail"]), None, None, None, 0.);
        assert_eq!((y.all.units, y.all.first_pass, y.tests), (2, 1, 2));
        assert_eq!(y.not_checked, ["Row 2: no serial, so it cannot be told which unit it is.", "Row 3: the result \"maybe\" is neither a pass nor a fail."]);
        assert_eq!(y.pareto, [("(no reason given)".to_string(), 1, 100.)]);
    }

    #[test]
    fn by_station_and_by_time_and_the_rest_as_other() {
        // In time order: A fails at 1, then passes at 2. The rows are the other way round.
        let y = yields(&v(&["A", "A", "B"]), &v(&["pass", "fail", "pass"]), None, Some(&v(&["S2", "S1", "S2"])), Some(&[2., 1., 3.]), 0.);
        assert_eq!((y.all.first_pass, y.all.final_pass), (1, 2));
        // A belongs to S1, where its first test was.
        assert_eq!(y.by.iter().map(|p| (p.name.as_str(), p.units, p.first_pass)).collect::<Vec<_>>(), [("S1", 1, 0), ("S2", 1, 1)]);
        assert!((y.by[1].first_rate() - 1.).abs() < 1e-12);
        let fails = v(&["f"; 20]);
        let serial: Vec<String> = (0..20).map(|i| format!("U{i}")).collect();
        let reason: Vec<String> = (0..20).map(|i| if i < 15 { "solder" } else if i < 19 { "label" } else { "scratch" }.to_string()).collect();
        let y = yields(&serial, &fails, Some(&reason), None, None, 10.);
        assert_eq!(y.pareto, [("solder".to_string(), 15, 75.), ("label".into(), 4, 95.), ("Other".into(), 1, 100.)]);
    }

    /// Days since 1970 worked out with Python's isocalendar: Monday starts the week, and week 1 holds the first Thursday.
    #[test]
    fn the_iso_week_at_the_turn_of_the_year() {
        for (days, week) in [(20_801, "2026-W51"), (20_807, "2026-W51"), (20_808, "2026-W52"), (20_815, "2026-W53"), (20_821, "2026-W53"), (20_822, "2027-W01"), (20_087, "2025-W01"), (18_630, "2020-W53"), (20_454, "2026-W01"), (0, "1970-W01"), (10_957, "1999-W52")] {
            assert_eq!(iso_week(days), week, "{days}");
        }
    }

    #[test]
    fn from_a_tester_file() {
        // A tester file is mostly words: the reader of tables of any kind opens it, as the command does.
        let s = crate::lists::read_any("tester.csv", b"time,serial,station,result,reason\n1,SN1,S1,PASS,\n2,SN2,S1,FAIL,leak\n3,SN2,S2,PASS,\n4,SN3,S2,PASS,\n").unwrap();
        let y = of_sheet(&s, &Ask { serial: "serial", result: "result", reason: Some("reason"), by: Some("station"), week: None, time: Some("time"), other_below: 0. }).unwrap();
        assert_eq!((y.all.units, y.all.first_pass, y.all.final_pass), (3, 2, 3));
        assert_eq!(y.by.len(), 2);
        assert!(of_sheet(&s, &Ask { serial: "sn", result: "result", reason: None, by: None, week: None, time: None, other_below: 0. }).unwrap_err().contains("no column sn"));
    }
}
