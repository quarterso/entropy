//! Job 56, round 4: `entropy paired`, a paired comparison (same unit before and after). Each test starts at a file, runs the
//! command and reads the words and the exit code. Nothing here comes from a web page: the numbers are worked by hand below.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// before 10 12 9 11 13, after 12 15 10 14 14. Differences (after - before) 2 3 1 3 1: mean 2, deviations 0 1 -1 1 -1, sum of
/// squares 4, variance 1, sd 1, se = 1 / sqrt(5) = 0.4472136, t = 2 / 0.4472136 = 4.472136 on 4 degrees of freedom.
/// t(0.975, 4) = 2.7764451 (the tables), so the 95 % interval is 2 +- 2.7764451 * 0.4472136 = 2 +- 1.241664 = 0.758336 to 3.241664.
/// For 4 degrees of freedom the t curve has the closed form F(t) = 1/2 + 3/8 * t / sqrt(1 + t^2/4) * (1 - t^2 / (12 (1 + t^2/4))):
/// with t^2 = 20 it is 1/2 + 0.375 * 1.8257419 * 0.7222222 = 0.9944717, so two-sided p = 0.0110566.
const WIDE: &str = "before,after\n10,12\n12,15\n9,10\n11,14\n13,14\n";

fn check_numbers(o: &str) {
    near(field(o, "Pairs"), 5., 0., "pairs");
    near(field(o, "Mean difference"), 2., 1e-9, "mean");
    near(field(o, "Standard deviation"), 1., 1e-9, "sd");
    near(field(o, "t "), 4.472136, 1e-4, "t");
    near(after(o, "p = "), 0.0110566, 2e-4, "p");
    let line = o.lines().find(|l| l.contains("% interval")).unwrap();
    assert!(line.contains("95 % interval"), "{line}");
    let to: Vec<&str> = line.split("interval").nth(1).unwrap().split(" to ").collect();
    near(to[0].trim().parse().unwrap(), 0.758336, 1e-4, "low");
    near(to[1].trim().parse().unwrap(), 3.241664, 1e-4, "high");
    assert!(o.contains("after minus before") && o.contains("4 degrees of freedom"), "{o}");
}

#[test]
fn row_56_two_columns_give_the_mean_difference_interval_t_p_and_pairs() {
    let d = folder("56a");
    let f = put(&d, "w.csv", WIDE);
    let (code, o, e) = entropy(&d, &["paired", &f, "before", "after"]);
    assert_eq!(code, 0, "{o}{e}");
    check_numbers(&o);
    // A level of 90 % is a narrower interval: t(0.95, 4) = 2.1318468, 2 +- 0.953401 = 1.046599 to 2.953401.
    let (code, o, _) = entropy(&d, &["paired", &f, "before", "after", "--level", "0.9"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("90 % interval        1.0466") || o.contains("90 % interval"), "{o}");
    let line = o.lines().find(|l| l.contains("90 % interval")).unwrap();
    let to: Vec<&str> = line.split("interval").nth(1).unwrap().split(" to ").collect();
    near(to[0].trim().parse().unwrap(), 1.046599, 2e-4, "90 low");
    near(to[1].trim().parse().unwrap(), 2.953401, 2e-4, "90 high");
}

/// The same five units in a long table, in another order, with a unit column and a before/after column. The units are matched
/// by name, not by place.
#[test]
fn row_56_a_unit_column_and_a_before_after_column_give_the_same_answer() {
    let d = folder("56b");
    let long = "unit,when,v\nu3,after,10\nu1,before,10\nu2,before,12\nu1,after,12\nu3,before,9\nu2,after,15\nu5,after,14\nu4,before,11\nu4,after,14\nu5,before,13\n";
    let f = put(&d, "l.csv", long);
    let (code, o, e) = entropy(&d, &["paired", &f, "--unit", "unit", "--when", "when", "--value", "v"]);
    assert_eq!(code, 0, "{o}{e}");
    check_numbers(&o);
    // Other names for the two kinds of row: they must be named, they are not guessed.
    let g = put(&d, "g.csv", &long.replace("before", "pre").replace("after", "post"));
    let (code, o, e) = entropy(&d, &["paired", &g, "--unit", "unit", "--when", "when", "--value", "v"]);
    assert_eq!(code, 2, "{o}{e}");
    assert!(e.contains("name the two values of when with --before and --after"), "{e}");
    let (code, o, e) = entropy(&d, &["paired", &g, "--unit", "unit", "--when", "when", "--value", "v", "--before", "pre", "--after", "post"]);
    assert_eq!(code, 0, "{o}{e}");
    check_numbers(&o);
}

/// A row with one side missing is not a pair: counted, said, and the exit is 5 (not everything was compared). The numbers are
/// those of the five whole pairs.
#[test]
fn row_56_a_row_with_one_side_missing_is_not_a_pair_and_is_said() {
    let d = folder("56c");
    for (name, text, says) in [
        ("blank.csv", format!("{WIDE}20,\n"), "1 row had a number missing"),
        ("word.csv", format!("{WIDE}20,oops\n"), "1 row had a number missing"),
    ] {
        let f = put(&d, name, &text);
        let (code, o, e) = entropy(&d, &["paired", &f, "before", "after"]);
        assert_eq!(code, 5, "{name}: {o}{e}");
        assert!(o.contains("Not pairs, left out: 1") && o.contains(says), "{name}: {o}");
        assert!(o.contains("Not everything was compared"), "{name}: {o}");
        near(field(&o, "Pairs"), 5., 0., name);
        near(field(&o, "Mean difference"), 2., 1e-9, name);
    }
    // Long: u6 has a before and no after, u7 a blank value.
    let long = "unit,when,v\nu1,before,10\nu1,after,12\nu2,before,12\nu2,after,15\nu6,before,5\nu7,before,\nu7,after,3\n";
    let f = put(&d, "l.csv", long);
    let (code, o, e) = entropy(&d, &["paired", &f, "--unit", "unit", "--when", "when", "--value", "v"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("2 units had a side missing, blank or not a number"), "{o}");
    near(field(&o, "Pairs"), 2., 0., "long pairs");
    // A unit with two rows on one side is not guessed.
    let f = put(&d, "dup.csv", "unit,when,v\nu1,before,10\nu1,before,11\nu1,after,12\nu2,before,1\nu2,after,2\n");
    let (code, o, _) = entropy(&d, &["paired", &f, "--unit", "unit", "--when", "when", "--value", "v"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("the unit u1 has more than one row for before"), "{o}");
}

#[test]
fn row_56_no_spread_or_too_few_pairs_is_not_checked_and_never_a_t() {
    let d = folder("56d");
    // All differences equal 3: no spread, no t.
    let f = put(&d, "eq.csv", "b,a\n1,4\n2,5\n7,10\n");
    let (code, o, _) = entropy(&d, &["paired", &f, "b", "a"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: all the differences are equal") && o.contains("difference is 3") && !o.contains("p ="), "{o}");
    // Nearly equal large numbers whose differences are equal up to the rounding of the values: still no spread.
    let f = put(&d, "eqbig.csv", "b,a\n1000000.001,1000000.002\n1000000.002,1000000.003\n1000000.003,1000000.004\n");
    let (code, o, _) = entropy(&d, &["paired", &f, "b", "a"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: all the differences are equal"), "{o}");
    // One pair.
    let f = put(&d, "one.csv", "b,a\n1,2\n");
    let (code, o, _) = entropy(&d, &["paired", &f, "b", "a"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: a paired comparison needs at least 2 pairs, and there is 1"), "{o}");
    // No rows at all but a header.
    let f = put(&d, "none.csv", "b,a\n");
    let (code, o, e) = entropy(&d, &["paired", &f, "b", "a"]);
    assert!(code == 5 || code == 2, "{code} {o}{e}");
    assert!(!o.contains("p ="), "{o}");
}

/// The spread keeps its digits: before 1000000.001 .. , differences 0.002 0.004 0.003 0.005: mean 0.0035, deviations -0.0015
/// 0.0005 -0.0005 0.0015, sum of squares 5e-6, variance 1.666667e-6, sd 0.001290994, t = 0.0035 / (0.001290994 / 2) = 5.422177.
#[test]
fn row_56_nearly_equal_large_numbers_keep_their_digits() {
    let d = folder("56e");
    let f = put(&d, "big.csv", "b,a\n1000000.001,1000000.003\n1000000.002,1000000.006\n1000000.003,1000000.006\n1000000.004,1000000.009\n");
    let (code, o, e) = entropy(&d, &["paired", &f, "b", "a"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Mean difference"), 0.0035, 1e-8, "mean");
    near(field(&o, "Standard deviation"), 0.001290994, 1e-7, "sd");
    near(field(&o, "t "), 5.422177, 2e-3, "t");
}

#[test]
fn row_56_names_that_do_not_exist_or_stand_twice_and_files_that_are_no_table() {
    let d = folder("56f");
    let f = put(&d, "w.csv", WIDE);
    let (code, _, e) = entropy(&d, &["paired", &f, "before", "later"]);
    assert_eq!(code, 2);
    assert!(e.contains("has no column later"), "{e}");
    let (code, _, e) = entropy(&d, &["paired", &f, "before", "before"]);
    assert_eq!(code, 2);
    assert!(e.contains("same column"), "{e}");
    let g = put(&d, "twice.csv", "x,x\n1,2\n3,5\n");
    let (code, _, e) = entropy(&d, &["paired", &g, "x", "x"]);
    assert_eq!(code, 2, "{e}");
    let (code, _, e) = entropy(&d, &["paired", &f, "before", "after", "--level", "1.5"]);
    assert_eq!(code, 2, "{e}");
    let h = put(&d, "empty.csv", "");
    let (code, _, e) = entropy(&d, &["paired", &h, "a", "b"]);
    assert_eq!(code, 2, "{e}");
    let (code, _, e) = entropy(&d, &["paired", &d.join("nothere.csv").to_string_lossy(), "a", "b"]);
    assert_eq!(code, 2, "{e}");
    // Text under both names: no numbers.
    let t = put(&d, "t.csv", "a,b\nx,y\nz,w\nq,r\nm,n\n");
    let (code, _, e) = entropy(&d, &["paired", &t, "a", "b"]);
    assert_eq!(code, 2, "{e}");
}

/// A table that Entropy changed (rows left out) is not judged: the first line says so.
#[test]
fn row_56_a_table_that_was_changed_is_not_checked() {
    let d = folder("56g");
    let f = put(&d, "c.csv", "# entropy changed this table: 2 rows were left out.\nbefore,after\n10,12\n12,15\n9,10\n");
    let (code, o, _) = entropy(&d, &["paired", &f, "before", "after"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked") && !o.contains("p ="), "{o}");
}

#[test]
fn row_56_a_cut_file_is_never_answered() {
    let d = folder("56h");
    cut_everywhere(&d, "w.csv", WIDE, &["paired", "@", "before", "after"]);
    let long = "unit,when,v\nu1,before,10\nu1,after,12\nu2,before,12\nu2,after,15\nu3,before,9\nu3,after,10\n";
    cut_everywhere(&d, "l.csv", long, &["paired", "@", "--unit", "unit", "--when", "when", "--value", "v"]);
}

/// Two pairs with the differences 1 and 3: mean 2, sd 1.414214, standard error 1. On one degree of freedom t is a tangent: at 99.99 % it is
/// tan(0.49995 pi) = 6366.198, so the interval is -6364.198 to 6368.198. A search that stops at t = 1000 would give -998 to 1002.
#[test]
fn row_56_a_high_level_with_two_pairs_keeps_its_wide_interval() {
    let d = folder("56wide");
    let f = put(&d, "w.csv", "b,a\n10,11\n10,13\n");
    let (code, o, e) = entropy(&d, &["paired", &f, "b", "a", "--level", "0.9999"]);
    assert_eq!(code, 0, "{o}{e}");
    let l = o.lines().find(|l| l.contains("interval  ")).unwrap_or_else(|| panic!("{o}"));
    let n: Vec<f64> = l.split_whitespace().rev().filter_map(|w| w.parse().ok()).take(2).collect();
    assert!((n[0] - 6368.198).abs() < 0.5 && (n[1] + 6364.198).abs() < 0.5, "{l}");
}
