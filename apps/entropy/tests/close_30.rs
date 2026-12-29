//! Row 30: find outliers, name the rule, leave them out, put them back. In `entropy fitcheck FILE X Y`: the points far from
//! the curve are found by a rule that is printed with the rows, left out of the fit (which then cannot be passed, as it was not
//! judged on all the points), and `--keep` puts them back in the fit.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// 21 readings that follow 20 + 0.15 sin(1.7 x), and row 11 reads 40. Without that point the line is flat at 20 and the
/// residual deviation is about 0.1; with it the line leans and the residual deviation is about 4. The point is 20 off, and
/// the rule leaves out what is more than 3.5 robust deviations (1.4826 times the median absolute deviation, here about 0.1)
/// from the middle of the distances.
fn table(bad: &[usize]) -> String {
    let mut t = String::from("x,y\n");
    for i in 0..21 {
        let y = if bad.contains(&i) { 40. } else { 20. + 0.15 * (f64::from(i as u32) * 1.7).sin() };
        t += &format!("{i},{y:.4}\n");
    }
    t
}

#[test]
fn the_outlier_is_named_with_its_rule_left_out_and_put_back() {
    let d = folder("30-one");
    let f = put(&d, "o.csv", &table(&[10]));
    // Left out: the fit is judged on 20 points and is not passed on them.
    let (code, out, err) = entropy(&d, &["fitcheck", &f, "x", "y", "--residual", "0.5"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("Left out of the fit: row 11 (y 40)."), "{out}");
    assert!(out.contains("more than 3.5 robust deviations from the middle of all the distances") && out.contains("At most one point in ten is left out."), "{out}");
    assert!(out.contains("Add --keep to put them back."), "{out}");
    assert!(out.contains("Points              20 (1 left out as far from the curve)"), "{out}");
    // Put back: all 21 points are in the fit, and the residual shows what that point does to it.
    let (code, out, err) = entropy(&d, &["fitcheck", &f, "x", "y", "--residual", "0.5", "--keep"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("Kept in the fit because of --keep: row 11 (y 40)."), "{out}");
    assert!(out.contains("Points              21") && !out.contains("left out as far from the curve"), "{out}");
    assert!(!out.contains("Left out of the fit"), "{out}");
}

/// No outlier: nothing is left out or kept, with or without --keep.
#[test]
fn a_clean_table_has_nothing_to_leave_out() {
    let d = folder("30-clean");
    let f = put(&d, "c.csv", &table(&[]));
    for more in [vec![], vec!["--keep"]] {
        let mut a = vec!["fitcheck", f.as_str(), "x", "y", "--residual", "0.5"];
        a.extend(more);
        let (code, out, err) = entropy(&d, &a);
        assert_eq!(code, 0, "{out}{err}");
        assert!(!out.contains("Left out") && !out.contains("Kept in the fit"), "{out}");
    }
}

/// When more than one point in ten stands out it is the curve that is wrong, not the points: none is left out, and the
/// fit that is bad says so with its FAIL.
#[test]
fn when_many_stand_out_none_is_left_out() {
    let d = folder("30-many");
    let f = put(&d, "m.csv", &table(&[3, 10, 17]));
    let (code, out, err) = entropy(&d, &["fitcheck", &f, "x", "y", "--residual", "0.5"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(!out.contains("Left out of the fit") && out.contains("Points              21"), "{out}");
}

/// The example that ships (examples/fitcheck/ozone.csv, with its limits in checks.toml beside it) is fitted without a point
/// being dropped silently: whatever is left out is named.
#[test]
fn the_example_that_ships_names_what_it_leaves_out() {
    let d = folder("30-example");
    let (_, out, err) = entropy(&d, &["fitcheck", &example("fitcheck/ozone.csv"), "reference", "reading"]);
    let left: Option<usize> = out.lines().find(|l| l.starts_with("Points")).and_then(|l| l.split("(").nth(1)).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse().ok());
    assert_eq!(left.is_some(), out.contains("Left out of the fit"), "{out}{err}");
}
