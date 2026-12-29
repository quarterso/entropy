//! Row 119: yield, in `entropy yield`: first pass yield, final yield, and the failure ranking, from a tester's file.
//! A retest counts the unit once. Rows that cannot be counted are Not checked (exit 5), never a yield that looks whole.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// Units A to F, counted by hand (the order of the rows is the order of the tests):
///   A pass                      first pass, final pass
///   B fail (short), pass        first fail,  final pass
///   C fail (open), fail (open)  first fail,  final fail
///   D fail (short)              first fail,  final fail
///   E pass                      first pass,  final pass
///   F fail (short)              first fail,  final fail
/// 6 units. First pass: A and E = 2 of 6 = 33.3 %. Final pass: A, B and E = 3 of 6 = 50.0 %. 8 tests, 2 of them retests.
/// Failed tests: B short, C open, D short, C open, F short = 5, so short 3 (60.0 %), then open 2 (100.0 % together).
const TESTER: &str = "serial,station,result,reason\nA,S1,pass,\nB,S1,fail,short\nC,S2,fail,open\nB,S2,pass,\nD,S2,fail,short\nE,S1,pass,\nC,S1,fail,open\nF,S1,FAIL,short\n";

fn args<'a>(f: &'a str, more: &[&'a str]) -> Vec<&'a str> {
    let mut a = vec!["yield", f, "--serial", "serial", "--result", "result"];
    a.extend_from_slice(more);
    a
}

fn words(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

#[test]
fn first_pass_final_and_the_ranking_of_failures() {
    let d = folder("119-main");
    let f = put(&d, "tester.csv", TESTER);
    let (code, out, err) = entropy(&d, &args(&f, &["--reason", "reason"]));
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("6 units. First pass yield 33.3 % (2 of 6). Final yield 50.0 % (3)."), "{out}");
    let at = out.lines().position(|l| l.starts_with("Failures, most first")).expect(&out);
    let rank: Vec<Vec<&str>> = out.lines().skip(at + 1).take(2).map(words).collect();
    assert_eq!(rank, [["3", "60.0", "%", "short"], ["2", "100.0", "%", "open"]], "{out}");
    assert!(out.contains("8 tests of 6 units were read; 2 of them repeated a unit."), "{out}");
}

/// The order of the tests is the order of the rows, or of a time column. A passes at time 2 (row 1) and fails at time 1 (row 2).
/// By the rows A passed first and failed last: first pass 2 of 2 (A and B), final 1 of 2 (B). By the time A failed first and
/// passed last: first pass 1 of 2 (B), final 2 of 2.
#[test]
fn the_time_column_decides_which_test_was_first() {
    let d = folder("119-time");
    let f = put(&d, "t.csv", "serial,result,seconds\nA,pass,2\nA,fail,1\nB,pass,3\n");
    let (code, out, err) = entropy(&d, &args(&f, &[]));
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 units. First pass yield 100.0 % (2 of 2). Final yield 50.0 % (1)."), "{out}");
    let (code, out, err) = entropy(&d, &args(&f, &["--time", "seconds"]));
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2). Final yield 100.0 % (2)."), "{out}");
}

/// Rows that are no test are Not checked and named, and the answer says that it is of the other rows only.
#[test]
fn rows_that_cannot_be_counted_are_not_checked() {
    let d = folder("119-open");
    let f = put(&d, "t.csv", "serial,result\nA,pass\n,pass\nB,maybe\nC,fail\n");
    let (code, out, _) = entropy(&d, &args(&f, &[]));
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2)."), "{out}");
    assert!(out.contains("not checked: Row 2: no serial") && out.contains("not checked: Row 3: the result \"maybe\""), "{out}");
    assert!(out.contains("Not checked: 2 lines above say why, so these yields are not the whole answer."), "{out}");
    // Nothing could be counted: no yield at all, and not 0.0 %.
    let none = put(&d, "none.csv", "serial,result\nA,n/a\nB,\nC,n/a\nD,?\n");
    let (code, out, _) = entropy(&d, &args(&none, &[]));
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: no row could be counted as a test") && !out.contains("First pass yield"), "{out}");
}

/// A file that was cut: a line with a cell too few, or a result cut in its last letters, is Not checked, and a file that is
/// empty or a header alone is refused.
#[test]
fn a_cut_or_empty_file_is_not_a_yield() {
    let d = folder("119-cut");
    let short = put(&d, "short.csv", "serial,station,result\nA,S1,pass\nB,S1\n");
    let (code, out, _) = entropy(&d, &args(&short, &[]));
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("not checked: Row 2"), "{out}");
    let cut = put(&d, "cut.csv", "serial,station,result\nA,S1,pass\nB,S1,pas");
    let (code, out, _) = entropy(&d, &args(&cut, &[]));
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("not checked: Row 2: the result \"pas\""), "{out}");
    for (name, text) in [("empty.csv", ""), ("header.csv", "serial,station,result\n")] {
        let f = put(&d, name, text);
        let (code, out, err) = entropy(&d, &args(&f, &[]));
        assert_eq!(code, 2, "{name}: {out}{err}");
        assert!(!out.contains("yield"), "{name}: {out}");
    }
    // A column that is not there is refused, not guessed.
    let f = put(&d, "ok.csv", TESTER);
    let (code, _, err) = entropy(&d, &["yield", &f, "--serial", "sn", "--result", "result"]);
    assert_eq!(code, 2);
    assert!(err.contains("no column sn"), "{err}");
}
