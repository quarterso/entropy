//! Round 5, the fault of two columns with one name. The reader renames the later one (`x` becomes `x 2`). The six quality
//! commands refused such a name, and the older ones (`mean`, `capability`, `normality`, `fitcheck` and the rest) used the first
//! column in silence. Every command that takes a column name now refuses it, through `cli::column_at` and `Sheet::clash`.
//! A table with a repeated name that nobody asks for stays readable.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// Columns x, x, y, z: `x` stands twice. Twelve rows, so that every command has enough to work on.
const TWICE: &str = "x,x,y,z\n1,2,3,4\n2,3,5,3\n3,5,4,6\n4,4,6,5\n5,6,5,8\n6,7,8,7\n7,9,7,9\n8,8,9,8\n9,10,8,11\n10,11,12,10\n11,12,11,13\n12,14,13,12\n";

#[test]
fn every_command_that_takes_a_column_name_refuses_a_name_that_stands_twice() {
    let d = folder("r5names");
    let f = put(&d, "t.csv", TWICE);
    let g = f.as_str();
    // The command, with the name that stands twice in it; and the same command with names that stand once.
    let asked: Vec<(Vec<&str>, Vec<&str>)> = vec![
        (vec!["mean", g, "x"], vec!["mean", g, "y"]),
        (vec!["capability", g, "x", "--least", "0", "--most", "30"], vec!["capability", g, "y", "--least", "0", "--most", "30"]),
        (vec!["normality", g, "x"], vec!["normality", g, "y"]),
        (vec!["fitcheck", g, "x", "y"], vec!["fitcheck", g, "y", "z"]),
        (vec!["fitcheck", g, "y", "x"], vec!["fitcheck", g, "y", "z"]),
        (vec!["control", g, "x"], vec!["control", g, "y"]),
        (vec!["hist", g, "x"], vec!["hist", g, "y"]),
        (vec!["percentile", g, "x"], vec!["percentile", g, "y"]),
        (vec!["correlate", g, "x", "y"], vec!["correlate", g, "y", "z"]),
        (vec!["paired", g, "x", "y"], vec!["paired", g, "y", "z"]),
        (vec!["tolerance", g, "x", "--coverage", "0.9", "--confidence", "0.95"], vec!["tolerance", g, "y", "--coverage", "0.9", "--confidence", "0.95"]),
        (vec!["gauge1", g, "x", "--reference", "5", "--tolerance", "10"], vec!["gauge1", g, "y", "--reference", "5", "--tolerance", "10"]),
        (vec!["attribute", g, "--chart", "c", "--count", "x"], vec!["attribute", g, "--chart", "c", "--count", "y"]),
        (vec!["spreads", g, "y", "--by", "x"], vec!["spreads", g, "y", "--by", "z"]),
        (vec!["capability", g, "y", "--least", "0", "--most", "30", "--by", "x"], vec!["capability", g, "y", "--least", "0", "--most", "30"]),
    ];
    for (bad, good) in asked {
        let (code, o, e) = entropy(&d, &bad);
        assert_eq!(code, 2, "{bad:?} must refuse: code {code}\n{o}{e}");
        assert!(e.contains("a column x and a column x 2") && e.contains("not clear which is meant"), "{bad:?}: {e}");
        // The same table, asked for a name that stands once: not refused for its names.
        let (code, o, e) = entropy(&d, &good);
        assert!(!e.contains("not clear which is meant"), "{good:?}: {e}");
        assert!(code != 2 || !e.contains("column x"), "{good:?} was refused over x: {e}{o}");
    }
    // The later column, asked for by the name the reader gave it, is refused too: it is one of the two.
    let (code, _, e) = entropy(&d, &["mean", g, "x 2"]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("not clear which is meant"), "{e}");
}

/// Names that differ only in capitals are one name to every command, and are two columns here.
#[test]
fn names_that_differ_only_in_capitals_are_refused_too() {
    let d = folder("r5caps");
    let f = put(&d, "t.csv", "X,x,y\n1,2,3\n2,3,5\n3,5,4\n4,4,6\n5,6,5\n");
    let (code, _, e) = entropy(&d, &["mean", &f, "x"]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("not clear which is meant"), "{e}");
    let (code, o, e) = entropy(&d, &["mean", &f, "y"]);
    assert_ne!(code, 2, "{o}{e}");
}

/// A column that is really called `x 2` is not a renamed one, when no name stands twice.
#[test]
fn a_column_really_called_x_2_is_read() {
    let d = folder("r5real");
    let f = put(&d, "t.csv", "x,x 2,y\n1,2,3\n2,3,5\n3,5,4\n4,4,6\n5,6,5\n");
    for c in ["x", "x 2", "y"] {
        let (code, o, e) = entropy(&d, &["mean", &f, c]);
        assert!(code == 0 || code == 1 || code == 5, "{c}: {code}\n{o}{e}");
        assert!(!e.contains("not clear which is meant"), "{c}: {e}");
    }
}

/// A table that has a name twice that nobody asks for stays readable: the other columns answer, and the table is not refused.
#[test]
fn a_repeated_name_that_nobody_asks_for_does_not_stop_the_other_columns() {
    let d = folder("r5unasked");
    let f = put(&d, "t.csv", TWICE);
    let (code, o, e) = entropy(&d, &["correlate", &f, "y", "z"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Pearson"), "{o}");
}
