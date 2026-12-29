//! Row 52: correlation and covariance of columns, in `entropy correlate FILE COLUMN COLUMN [COLUMN ...]`: the sample
//! covariance (divided by n - 1) and Pearson's r, as matrices. Only rows where every named column has a number are used,
//! and how many were left out is said. A column that does not vary has no correlation. Not read whole is Not checked.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The lines of the block that follows a title, as words.
fn block<'a>(out: &'a str, title: &str, rows: usize) -> Vec<Vec<&'a str>> {
    let at = out.lines().position(|l| l.starts_with(title)).unwrap_or_else(|| panic!("no {title}: {out}"));
    out.lines().skip(at + 2).take(rows).map(|l| l.split_whitespace().collect()).collect()
}

/// x = 1 to 5, y = 2 4 5 4 5, z = 2 x. Means 3, 4, 6. Sxx = 10, Syy = 6, Sxy = (-2)(-2) + 0 + 0 + 0 + (2)(1) = 6.
/// Sample covariance: x,x = 10 / 4 = 2.5, y,y = 6 / 4 = 1.5, x,y = 6 / 4 = 1.5; z doubles x: x,z = 5, y,z = 3, z,z = 10.
/// r(x,y) = 6 / sqrt(10 · 6) = 0.7746 (0.774596669), r(x,z) = 1, r(y,z) = r(x,y).
#[test]
fn the_matrices_against_hand_values() {
    let d = folder("52-hand");
    let f = put(&d, "t.csv", "x,y,z\n1,2,2\n2,4,4\n3,5,6\n4,4,8\n5,5,10\n");
    let (code, out, err) = entropy(&d, &["correlate", &f, "x", "y", "z"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("x, y, z over 5 rows"), "{out}");
    assert_eq!(block(&out, "Covariance", 3), [["x", "2.5", "1.5", "5"], ["y", "1.5", "1.5", "3"], ["z", "5", "3", "10"]], "{out}");
    assert_eq!(block(&out, "Correlation", 3), [["x", "1.0000", "0.7746", "1.0000"], ["y", "0.7746", "1.0000", "0.7746"], ["z", "1.0000", "0.7746", "1.0000"]], "{out}");
    // The order named is the order shown.
    let (_, out, _) = entropy(&d, &["correlate", &f, "z", "x"]);
    assert_eq!(block(&out, "Covariance", 2), [["z", "10", "5"], ["x", "5", "2.5"]], "{out}");
}

/// A row with a gap is left out of every cell, and that is said: Not checked, exit 5.
#[test]
fn a_row_with_a_gap_is_left_out_and_said() {
    let d = folder("52-gap");
    let f = put(&d, "t.csv", "x,y\n1,2\n2,4\n3,\n4,8\n5,10\n");
    let (code, out, _) = entropy(&d, &["correlate", &f, "x", "y"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("x, y over 4 rows") && out.contains("Not checked: 1 row of the table was left out"), "{out}");
    assert_eq!(block(&out, "Correlation", 2), [["x", "1.0000", "1.0000"], ["y", "1.0000", "1.0000"]], "{out}");
}

#[test]
fn a_column_that_does_not_vary_has_no_correlation_and_too_few_rows_are_not_checked() {
    let d = folder("52-flat");
    let f = put(&d, "t.csv", "x,k\n1,5\n2,5\n3,5\n4,5\n");
    let (code, out, _) = entropy(&d, &["correlate", &f, "x", "k"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: k has the same value in every row"), "{out}");
    assert_eq!(block(&out, "Correlation", 2), [["x", "1.0000", "-"], ["k", "-", "-"]], "{out}");
    let few = put(&d, "few.csv", "x,y\n1,2\n2,4\n");
    let (code, out, _) = entropy(&d, &["correlate", &few, "x", "y"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: 2 rows where every column has a number, and 3 are the least"), "{out}");
}

#[test]
fn a_table_that_was_not_read_whole_is_not_checked_and_bad_input_is_refused() {
    let d = folder("52-open");
    for (name, text, says) in [
        ("short.csv", "x,y\n1,2\n2\n3,6\n4,8\n", "Not checked: 1 line has a different number of cells"),
        ("cut.csv", "x,y\n1,2\n2,4\n3,6\n4,8", "Not checked: the file ends right after the number in row 4"),
    ] {
        let f = put(&d, name, text);
        let (code, out, err) = entropy(&d, &["correlate", &f, "x", "y"]);
        assert_eq!(code, 5, "{name}: {out}{err}");
        assert!(out.contains(says) && !out.contains("Pearson"), "{name}: {out}");
    }
    let f = put(&d, "w.csv", "x,y,w\n1,2,a\n2,4,b\n3,6,c\n");
    for (args, says) in [
        (vec!["correlate", &f, "x"], "usage"),
        (vec!["correlate", &f, "x", "nope"], "has no column nope"),
        (vec!["correlate", &f, "x", "w"], "w holds no numbers"),
    ] {
        let (code, out, err) = entropy(&d, &args);
        assert_eq!(code, 2, "{args:?}: {out}{err}");
        assert!(err.contains(says), "{args:?}: {err}");
    }
    assert_eq!(entropy(&d, &["correlate", &put(&d, "empty.csv", ""), "x", "y"]).0, 2);
}
