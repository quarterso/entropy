//! Row 120: yield by station, shift or week, in `entropy yield --by COLUMN` and `--week DATECOLUMN`. A unit belongs to the
//! group of its first test. A week comes from a date column written year first (2026-12-14), and the ISO week is told
//! (Monday first). A blank group or a date that cannot be placed is Not checked (exit 5) and the unit is counted under (none).
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The tester file of close_119: by the station of the first test, S1 holds A, B, E and F, and S2 holds C and D.
/// S1: first pass A and E = 2 of 4 = 50.0 %, final A, B, E = 3 of 4 = 75.0 %. S2: C and D both fail twice or once = 0 of 2.
const TESTER: &str = "serial,station,result\nA,S1,pass\nB,S1,fail\nC,S2,fail\nB,S2,pass\nD,S2,fail\nE,S1,pass\nC,S1,fail\nF,S1,FAIL\n";

fn group<'a>(out: &'a str, name: &str) -> Vec<&'a str> {
    out.lines().find(|l| l.split_whitespace().next() == Some(name)).unwrap_or_else(|| panic!("no line for {name}: {out}")).split_whitespace().collect()
}

#[test]
fn by_station_and_by_shift() {
    let d = folder("120-station");
    let f = put(&d, "t.csv", TESTER);
    let (code, out, err) = entropy(&d, &["yield", &f, "--serial", "serial", "--result", "result", "--by", "station"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(group(&out, "S1")[1..], ["4", "units,", "first", "pass", "50.0", "%,", "final", "75.0", "%"], "{out}");
    assert_eq!(group(&out, "S2")[1..], ["2", "units,", "first", "pass", "0.0", "%,", "final", "0.0", "%"], "{out}");
    // A shift is only another column.
    let by_shift = TESTER.replace("station", "shift").replace("S1", "day").replace("S2", "night");
    let g = put(&d, "shift.csv", &by_shift);
    let (code, out, _) = entropy(&d, &["yield", &g, "--serial", "serial", "--result", "result", "--by", "shift"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(group(&out, "day")[1..3], ["4", "units,"], "{out}");
    assert_eq!(group(&out, "night")[1..3], ["2", "units,"], "{out}");
}

/// A blank station: the unit is counted under (none), the row is named, and the answer is Not checked.
#[test]
fn a_blank_group_is_not_checked_and_counted_under_none() {
    let d = folder("120-blank");
    let f = put(&d, "t.csv", "serial,station,result\nA,S1,pass\nB,,fail\nC,S1,pass\n");
    let (code, out, _) = entropy(&d, &["yield", &f, "--serial", "serial", "--result", "result", "--by", "station"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("not checked: Row 2: its group is blank, so unit B is counted under (none)."), "{out}");
    assert_eq!(group(&out, "(none)")[1..3], ["1", "units,"], "{out}");
}

/// Dates 2026-12-14 and 20 are week 51, the 21st week 52, the 28th and 2027-01-03 week 53 of 2026, 2027-01-04 week 1 of 2027
/// (checked with Python's isocalendar). A: W51 pass. B: W51 fail, retest in W52 pass, stays in W51. C: W53 pass. D: W53 fail.
/// E: 2027-W01 pass. W51: A, B: first 1 of 2 = 50.0 %, final 2 of 2 = 100.0 %. W53: C, D: 50.0 % and 50.0 %. W01: 100 %.
/// All: 5 units, first pass A, C, E = 60.0 %, final A, B, C, E = 80.0 %.
fn week_checks(f: &str, d: &std::path::Path) {
    let (code, out, err) = entropy(d, &["yield", f, "--serial", "serial", "--result", "result", "--week", "date"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("5 units. First pass yield 60.0 % (3 of 5). Final yield 80.0 % (4)."), "{out}");
    assert_eq!(group(&out, "2026-W51")[1..], ["2", "units,", "first", "pass", "50.0", "%,", "final", "100.0", "%"], "{out}");
    assert_eq!(group(&out, "2026-W53")[1..], ["2", "units,", "first", "pass", "50.0", "%,", "final", "50.0", "%"], "{out}");
    assert_eq!(group(&out, "2027-W01")[1..], ["1", "units,", "first", "pass", "100.0", "%,", "final", "100.0", "%"], "{out}");
    assert!(!out.contains("2026-W52"), "the retest of B in week 52 does not make a group: {out}");
}

#[test]
fn by_week_from_a_date_column_of_words() {
    let d = folder("120-week-words");
    let f = put(&d, "t.csv", "date,serial,result\n2026-12-14,A,pass\n2026-12-20,B,fail\n2026-12-21,B,pass\n2026-12-28,C,pass\n2027-01-03,D,fail\n2027-01-04,E,pass\n");
    week_checks(&f, &d);
}

/// With a column of numbers in the table the reader turns the dates into seconds from the first row: the week must still
/// come out the same.
#[test]
fn by_week_from_a_date_column_the_reader_made_numbers_of() {
    let d = folder("120-week-numbers");
    let f = put(&d, "t.csv", "date,value,serial,result\n2026-12-14 08:00,1.5,A,pass\n2026-12-20 23:59,2.5,B,fail\n2026-12-21 00:00,2.4,B,pass\n2026-12-28 12:00,1.1,C,pass\n2027-01-03 09:30,3.3,D,fail\n2027-01-04 07:00,1.9,E,pass\n");
    week_checks(&f, &d);
}

#[test]
fn a_week_that_may_be_missing_is_not_checked() {
    let d = folder("120-week-missing");
    // No date in a row.
    let f = put(&d, "blank.csv", "date,serial,result\n2026-12-14,A,pass\n,B,fail\n2026-12-21,C,pass\n");
    let (code, out, _) = entropy(&d, &["yield", &f, "--serial", "serial", "--result", "result", "--week", "date"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("not checked: Row 2: its group is blank, so unit B is counted under (none)."), "{out}");
    assert!(group(&out, "(none)").contains(&"1"), "{out}");
    // A date that is no date, or is written so that the day and the month could be swapped.
    let g = put(&d, "words.csv", "date,serial,result\n2026-12-14,A,pass\ntomorrow,B,fail\n03/04/2026,C,pass\n");
    let (code, out, _) = entropy(&d, &["yield", &g, "--serial", "serial", "--result", "result", "--week", "date"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("2 dates of date cannot be placed in a week") && out.contains("The first is row 2: \"tomorrow\""), "{out}");
}

#[test]
fn a_week_of_something_that_is_no_date_and_both_ways_at_once_are_refused() {
    let d = folder("120-week-refused");
    let f = put(&d, "t.csv", "date,serial,result,value\n2026-12-14,A,pass,1.5\n2026-12-15,B,pass,2.5\n2026-12-16,C,fail,3.5\n");
    let (code, _, err) = entropy(&d, &["yield", &f, "--serial", "serial", "--result", "result", "--week", "value"]);
    assert_eq!(code, 2);
    assert!(err.contains("value is not a column of dates"), "{err}");
    let (code, _, err) = entropy(&d, &["yield", &f, "--serial", "serial", "--result", "result", "--week", "date", "--by", "serial"]);
    assert_eq!(code, 2);
    assert!(err.contains("cannot be used together"), "{err}");
}
