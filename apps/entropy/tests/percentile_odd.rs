//! `entropy percentile` on a column with "nan" and a word such as OVLD among its numbers: it says how many cells are no number
//! and which, and it is Not checked. It said that the column holds no numbers, which is wrong.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

#[test]
fn a_word_among_numbers_is_named_and_not_called_no_numbers() {
    let d = folder("pct-odd");
    // Two numbers, a nan and OVLD: by the reader's rule (8 in 10 are numbers) the column is words, as the file is read.
    let f = put(&d, "w.csv", "wait\n1.5\nnan\nOVLD\n2.5\n");
    let (code, o, e) = entropy(&d, &["percentile", &f, "wait"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(!o.contains("holds no numbers") && !e.contains("holds no numbers"), "{o}{e}");
    assert!(o.contains("Not checked: in wait 1 cell is no number: \"OVLD\" (row 3)"), "{o}");
    assert!(o.contains("2 cells hold numbers and 1 is blank or nan"), "{o}");
    // Words only: that is still a column with no numbers.
    let w = put(&d, "all.csv", "name\nabc\ndef\n");
    let (code, _, e) = entropy(&d, &["percentile", &w, "name"]);
    assert_eq!(code, 2, "{e}");
    // The same column with only a nan among the numbers is Not checked by the old rule, and the number of cells is said.
    let n = put(&d, "n.csv", "wait\n1.5\n2.5\nnan\n3.5\n4.5\n5.5\n6.5\n7.5\n");
    let (code, o, _) = entropy(&d, &["percentile", &n, "wait", "--p", "50"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 cell of wait is blank or no number"), "{o}");
}
