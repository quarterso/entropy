//! Rows 17, 18, 19, 25, 30, 31, 40, 81 and 84: tidying a table from the command line. Each test starts at a file, runs the
//! command a person runs, and reads the answer or the new file back. The numbers are worked by hand in the comments and agree
//! with NumPy (quartiles, median, standard deviation, polyfit) and pandas (rolling, shift, ewm, drop_duplicates, pivot, melt).
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use std::path::Path;

/// The rows of a table file as cells, without the lines that begin with # (Entropy's own note), header first.
fn table(path: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.starts_with('#')).map(|l| l.split(',').map(str::to_string).collect()).collect()
}

fn note(path: &str) -> String {
    std::fs::read_to_string(path).unwrap().lines().filter(|l| l.starts_with('#')).collect::<Vec<_>>().join("\n")
}

fn out(d: &Path, name: &str) -> String {
    d.join(name).to_string_lossy().into_owned()
}

fn csv(header: &str, rows: &[&str]) -> String {
    format!("{header}\n{}\n", rows.join("\n"))
}

// ---------------------------------------------------------------- row 30: outliers of a column

/// 12 readings 10 11 12 12 13 13 14 14 15 16 17 60, sorted as they stand. By hand, type 7 (NumPy, pandas): Q1 is at
/// 1 + 11 x 0.25 = rank 3.75, so 12 + 0.75 x (12 - 12) = 12; Q3 is at rank 9.25, so 15 + 0.25 x (16 - 15) = 15.25;
/// IQR 3.25; the fences 12 - 1.5 x 3.25 = 7.125 and 15.25 + 4.875 = 20.125. Only 60 (row 12) is beyond them.
/// MAD rule: median 13.5, distances 3.5 2.5 1.5 1.5 0.5 0.5 0.5 0.5 1.5 2.5 3.5 46.5 have median 1.5, so the modified
/// z of 60 is 0.6745 x 46.5 / 1.5 = 20.9 (more than 3.5) and of 10 it is 1.57. z rule (scipy.stats.zscore, n): mean 17.25,
/// deviation 13.0328, so 60 is 3.28 (more than 3), 10 is 0.56.
fn readings() -> String {
    let v = [10, 11, 12, 12, 13, 13, 14, 14, 15, 16, 17, 60];
    let rows: Vec<String> = v.iter().enumerate().map(|(i, x)| format!("{},{x}", i + 1)).collect();
    format!("id,reading\n{}\n", rows.join("\n"))
}

#[test]
fn row_30_the_outlier_is_found_by_a_named_rule_left_out_and_put_back_and_the_original_never_changes() {
    let d = folder("t30");
    let f = put(&d, "r.csv", &readings());
    // Found, with the rule and its numbers; nothing is changed without --to, and the exit says that something was found.
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("Rule: IQR rule (k 1.5)") && o.contains("Tukey's fences") && o.contains("type 7"), "{o}");
    assert!(o.contains("Q1 12 Q3 15.25 IQR 3.25: values below 7.125 or above 20.125 are outliers."), "{o}");
    assert!(o.contains("1 outlier of 12 values:") && o.contains("  row 12  60"), "{o}");
    assert!(o.contains("Nothing was changed"), "{o}");
    // Left out: a new file without row 12, and it says so in its first line.
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--to", &out(&d, "clean.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Wrote") && o.contains("11 of 12 rows, 1 left out") && o.contains("The file that was read is not changed"), "{o}");
    let t = table(&out(&d, "clean.csv"));
    assert_eq!(t.len(), 12, "header and 11 rows");
    assert!(t.iter().all(|r| r[1] != "60") && t[11] == ["11", "17"], "{t:?}");
    assert!(note(&out(&d, "clean.csv")).contains("1 of 12 rows of r.csv left out as outliers of reading by the IQR rule (k 1.5): row 12"), "{}", note(&out(&d, "clean.csv")));
    // The original is as it was.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), readings());
    // Put back: all 12 rows, the outlier flagged in a new column.
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--to", &out(&d, "kept.csv"), "--keep"]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&out(&d, "kept.csv"));
    assert_eq!(t.len(), 13);
    assert_eq!(t[0], ["id", "reading", "reading outlier"]);
    assert_eq!(t[12], ["12", "60", "yes"]);
    assert!(t[1..12].iter().all(|r| r[2].is_empty()), "{t:?}");
    // A file that exists is never written over.
    let (code, _, e) = entropy(&d, &["outliers", &f, "reading", "--to", &out(&d, "clean.csv")]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("already exists"), "{e}");
}

#[test]
fn row_30_the_mad_and_z_rules_say_their_numbers_and_find_the_same_point() {
    let d = folder("t30-rules");
    let f = put(&d, "r.csv", &readings());
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--rule", "mad"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("median 13.5 MAD 1.5: values more than 7.78354336546 from the median are outliers.") && o.contains("row 12  60") && !o.contains("row 1  10"), "{o}");
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--rule", "z"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("mean 17.25 standard deviation 13.0328") && o.contains("row 12  60"), "{o}");
    // A value exactly at its limit is not beyond it: with k = 3.25 the z of 60 (3.28) is beyond, with k = 3.3 it is not.
    let (code, o, _) = entropy(&d, &["outliers", &f, "reading", "--rule", "z", "--k", "3.3"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("No outlier by this rule."), "{o}");
    let (code, _, e) = entropy(&d, &["outliers", &f, "reading", "--rule", "median"]);
    assert_eq!(code, 2, "{e}");
}

/// What was left out cannot make a limit pass: a limit check on the new file is Not checked, and on the file that has all
/// rows (flagged) it is judged. 12 readings with mean 17.25 are far from a target of 100: FAIL, exit 1, on the whole table.
#[test]
fn row_30_nothing_passes_a_limit_because_points_were_left_out() {
    let d = folder("t30-limit");
    let f = put(&d, "r.csv", &readings());
    let (_, _, e) = entropy(&d, &["outliers", &f, "reading", "--to", &out(&d, "clean.csv")]);
    assert_eq!(e, "");
    let (code, o, _) = entropy(&d, &["mean", &out(&d, "clean.csv"), "reading", "--target", "14"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: this table was changed by Entropy") && o.contains("row 12"), "{o}");
    let (code, o, _) = entropy(&d, &["capability", &out(&d, "clean.csv"), "reading", "--least", "5", "--most", "30"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("changed by Entropy"), "{o}");
    let (code, o, _) = entropy(&d, &["hist", &out(&d, "clean.csv"), "reading", "--usl", "30"]);
    assert_eq!(code, 5, "{o}");
    // The same file judged without a limit is not stopped.
    let (code, o, _) = entropy(&d, &["percentile", &out(&d, "clean.csv"), "reading", "--p", "50"]);
    assert_eq!(code, 0, "{o}");
    // The table with every row is judged.
    let (_, _, _) = entropy(&d, &["outliers", &f, "reading", "--to", &out(&d, "kept.csv"), "--keep"]);
    let (code, o, _) = entropy(&d, &["mean", &out(&d, "kept.csv"), "reading", "--target", "100"]);
    assert_eq!(code, 1, "{o}");
    assert!(!o.contains("changed by Entropy"), "{o}");
}

#[test]
fn row_30_harsh_inputs_are_said_and_nothing_is_left_out_in_silence() {
    let d = folder("t30-harsh");
    // Too few values: Not checked, no file.
    let few = put(&d, "few.csv", &csv("x", &["1", "2", "3", "100"]));
    let (code, o, _) = entropy(&d, &["outliers", &few, "x", "--to", &out(&d, "few-out.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 4 numbers in the column, and 8 are the least"), "{o}");
    assert!(!d.join("few-out.csv").exists());
    // More than half the same: the MAD is 0, and it is said instead of calling everything an outlier.
    let same = put(&d, "same.csv", &csv("x", &["5", "5", "5", "5", "5", "5", "5", "5", "9", "5"]));
    let (code, o, _) = entropy(&d, &["outliers", &same, "x", "--rule", "mad"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("the MAD is 0"), "{o}");
    // A cell that is no number is listed and the answer is not whole.
    let odd = put(&d, "odd.csv", &csv("x", &["10", "11", "12", "12", "13", "13", "14", "14", "15", "OVLD", "16", "17", "60"]));
    let (code, o, _) = entropy(&d, &["outliers", &odd, "x"]);
    assert_eq!(code, 1, "something was found, and the cell that was not judged is said: {o}");
    assert!(o.contains("Not checked: 1 cell of x is no number") && o.contains("row 10 \"OVLD\"") && o.contains("row 13  60"), "{o}");
    // A cut file: the last row is half there.
    let cut = put(&d, "cut.csv", "id,reading\n1,10\n2,11\n3,12\n4,12\n5,13\n6,13\n7,14\n8,14\n9,15\n10,16\n11,17\n12,16");
    let (code, o, _) = entropy(&d, &["outliers", &cut, "reading"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("ends without a line end after row 12"), "{o}");
    // Empty, wrong kind, no column, words.
    let empty = put(&d, "e.csv", "");
    assert_eq!(entropy(&d, &["outliers", &empty, "x"]).0, 2);
    let words = put(&d, "w.csv", &csv("x", &["a", "b", "c"]));
    let (code, _, e) = entropy(&d, &["outliers", &words, "x"]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("holds no numbers"), "{e}");
    let (code, _, e) = entropy(&d, &["outliers", &few, "nothere"]);
    assert_eq!(code, 2, "{e}");
    let (code, _, e) = entropy(&d, &["outliers", &few, "x", "--keep"]);
    assert_eq!(code, 2, "{e}");
}

// ---------------------------------------------------------------- row 17: missing values

fn gappy() -> String {
    csv("t,temp,site", &["1,20,a", "2,NA,b", "3,22,", "4,,d", "5,26,e"])
}

#[test]
fn row_17_missing_values_are_counted_and_listed_then_dropped_filled_or_flagged_into_a_new_file() {
    let d = folder("t17");
    let f = put(&d, "g.csv", &gappy());
    let (code, o, e) = entropy(&d, &["missing", &f]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("3 missing cells"), "{o}");
    assert!(o.contains("temp: 2 of 5 missing (rows 2, 4)") && o.contains("site: 1 of 5 missing (row 3)"), "{o}");
    // Drop: rows with a gap in temp are gone: 5 - 2 = 3 rows; the file says which.
    let (code, o, e) = entropy(&d, &["missing", &f, "temp", "--drop", "--to", &out(&d, "dropped.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("3 of 5 rows, 2 dropped"), "{o}");
    assert_eq!(table(&out(&d, "dropped.csv")), vec![vec!["t", "temp", "site"], vec!["1", "20", "a"], vec!["3", "22", ""], vec!["5", "26", "e"]]);
    assert!(note(&out(&d, "dropped.csv")).contains("2 of 5 rows of g.csv dropped because a value was missing in temp: rows 2/4"), "{}", note(&out(&d, "dropped.csv")));
    // Fill with the median of 20, 22, 26 (22), the mean (22.6666666667), the value above and the value below.
    let fill = |how: &str, name: &str| {
        let to = out(&d, name);
        let (code, o, e) = entropy(&d, &["missing", &f, "temp", "--fill", how, "--to", &to]);
        assert_eq!(code, 0, "{how}: {o}{e}");
        table(&to).iter().skip(1).map(|r| r[1].clone()).collect::<Vec<_>>()
    };
    assert_eq!(fill("median", "med.csv"), ["20", "22", "22", "22", "26"]);
    assert_eq!(fill("mean", "mean.csv"), ["20", "22.6666666667", "22", "22.6666666667", "26"]);
    assert_eq!(fill("previous", "prev.csv"), ["20", "20", "22", "22", "26"]);
    assert_eq!(fill("next", "next.csv"), ["20", "22", "22", "26", "26"]);
    assert_eq!(fill("0", "zero.csv"), ["20", "0", "22", "0", "26"]);
    // Flag: nothing changes in the values, and a column says where the gaps were.
    let (code, o, e) = entropy(&d, &["missing", &f, "temp", "--flag", "--to", &out(&d, "flag.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&out(&d, "flag.csv"));
    assert_eq!(t[0], ["t", "temp", "site", "temp was missing"]);
    assert_eq!(t.iter().skip(1).map(|r| r[3].as_str()).collect::<Vec<_>>(), ["no", "yes", "no", "yes", "no"]);
    assert_eq!(t[2][1], "NA", "the cell itself is as it was");
    // The original is as it was, and a filled table is not judged against a limit.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), gappy());
    let (code, o, _) = entropy(&d, &["mean", &out(&d, "med.csv"), "temp", "--target", "22"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("changed by Entropy"), "{o}");
}

#[test]
fn row_17_harsh_inputs() {
    let d = folder("t17-harsh");
    // Nothing before the first row: previous cannot fill it, and it is said.
    let f = put(&d, "lead.csv", &csv("t,temp", &["1,", "2,5", "3,", "4,7"]));
    let (code, o, _) = entropy(&d, &["missing", &f, "temp", "--fill", "previous", "--to", &out(&d, "p.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 missing cell could not be filled"), "{o}");
    assert_eq!(table(&out(&d, "p.csv")).iter().skip(1).map(|r| r[1].clone()).collect::<Vec<_>>(), ["", "5", "5", "7"]);
    // A cell that is no number is not a missing value: it stays and it is said.
    let odd = put(&d, "odd.csv", &csv("t,temp", &["1,5", "2,OVLD", "3,", "4,7"]));
    let (code, o, _) = entropy(&d, &["missing", &odd, "temp", "--fill", "median", "--to", &out(&d, "m.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 cell of temp is no number") && o.contains("not counted as missing"), "{o}");
    assert_eq!(table(&out(&d, "m.csv")).iter().skip(1).map(|r| r[1].clone()).collect::<Vec<_>>(), ["5", "OVLD", "6", "7"]);
    // A mean of words, a word in a column of numbers, a file that needs --to, an empty file.
    let words = put(&d, "w.csv", &csv("t,site", &["1,a", "2,", "3,c"]));
    assert_eq!(entropy(&d, &["missing", &words, "site", "--fill", "mean", "--to", &out(&d, "x.csv")]).0, 2);
    assert_eq!(entropy(&d, &["missing", &odd, "temp", "--fill", "high", "--to", &out(&d, "y.csv")]).0, 2);
    assert_eq!(entropy(&d, &["missing", &odd, "temp", "--drop"]).0, 2);
    assert_eq!(entropy(&d, &["missing", &put(&d, "e.csv", "")]).0, 2);
    // A cut file: not whole, so not 0.
    let cut = put(&d, "cut.csv", "t,temp\n1,5\n2,");
    assert_eq!(entropy(&d, &["missing", &cut, "temp"]).0, 5);
    let (code, o, _) = entropy(&d, &["missing", &cut, "temp", "--drop", "--to", &out(&d, "c.csv")]);
    assert_eq!(code, 5, "{o}");
}

// ---------------------------------------------------------------- row 19: repeated rows

/// Rows 1, 3 and 5 are the same (1,a,5); rows 2 and 6 share an id (2,b) but not the qty.
fn repeats() -> String {
    csv("id,name,qty", &["1,a,5", "2,b,6", "1,a,5", "3,c,7", "1,a,5", "2,b,9"])
}

#[test]
fn row_19_repeated_rows_are_listed_and_left_out_keeping_the_first_the_last_or_none() {
    let d = folder("t19");
    let f = put(&d, "r.csv", &repeats());
    let (code, o, e) = entropy(&d, &["dupes", &f]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("rows 1, 3, 5 are the same (row 1 stays)") && o.contains("3 of 6 rows have a twin, in 1 group") && o.contains("drop_duplicates"), "{o}");
    let ids = |keep: &str, by: &str, name: &str| {
        let mut a = vec!["dupes", f.as_str(), "--keep", keep, "--to"];
        let to = out(&d, name);
        a.push(&to);
        if !by.is_empty() {
            a.extend(["--by", by]);
        }
        let (code, o, e) = entropy(&d, &a);
        assert_eq!(code, 0, "{o}{e}");
        table(&to).iter().skip(1).map(|r| r.join("/")).collect::<Vec<_>>()
    };
    // pandas drop_duplicates(keep=...) on all columns: first drops rows 3 and 5, last drops 1 and 3, none drops 1, 3 and 5.
    assert_eq!(ids("first", "", "a.csv"), ["1/a/5", "2/b/6", "3/c/7", "2/b/9"]);
    assert_eq!(ids("last", "", "b.csv"), ["2/b/6", "3/c/7", "1/a/5", "2/b/9"]);
    assert_eq!(ids("none", "", "c.csv"), ["2/b/6", "3/c/7", "2/b/9"]);
    // By id alone (subset=["id"]): ids 1 (rows 1, 3, 5) and 2 (rows 2, 6); first keeps rows 1, 2 and 4.
    assert_eq!(ids("first", "id", "d.csv"), ["1/a/5", "2/b/6", "3/c/7"]);
    assert!(note(&out(&d, "d.csv")).contains("3 of 6 rows of r.csv left out as repeats (kept: the first) by id: rows 3/5/6"), "{}", note(&out(&d, "d.csv")));
    // What is gone is limit-blind: a limit check on it is Not checked.
    let (code, o, _) = entropy(&d, &["mean", &out(&d, "d.csv"), "qty", "--target", "6"]);
    assert_eq!(code, 5, "{o}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), repeats());
}

#[test]
fn row_19_what_counts_as_the_same_is_said_and_nothing_else_is() {
    let d = folder("t19-same");
    // The case of a letter and the spaces count; two blanks and an NA are the same missing value.
    let f = put(&d, "s.csv", &csv("id,name", &["1,A", "1,a", "2,", "2,NA", "3,x", "3, x"]));
    let (code, o, _) = entropy(&d, &["dupes", &f]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("rows 3, 4 are the same") && !o.contains("rows 1, 2") && !o.contains("rows 5"), "{o}");
    // None repeated: 0 and no file needed; with --to a whole new copy.
    let one = put(&d, "one.csv", &csv("id", &["1", "2"]));
    assert_eq!(entropy(&d, &["dupes", &one]).0, 0);
    let (code, o, _) = entropy(&d, &["dupes", &one, "--to", &out(&d, "o.csv")]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(table(&out(&d, "o.csv")).len(), 3);
    // Broken input: a quote never closed, a line with a cell too many, no such column, a cut last row.
    assert_eq!(entropy(&d, &["dupes", &put(&d, "q.csv", "a,b\n1,\"x\n")]).0, 2);
    let (code, _, e) = entropy(&d, &["dupes", &put(&d, "r.csv", "a,b\n1,2\n3,4,5\n")]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("line 3 has 3 cells and the names have 2"), "{e}");
    assert_eq!(entropy(&d, &["dupes", &one, "--by", "zz"]).0, 2);
    assert_eq!(entropy(&d, &["dupes", &put(&d, "c.csv", "a,b\n1,2\n1,2")]).0, 5);
}

// ---------------------------------------------------------------- row 18: column types

#[test]
fn row_18_numbers_and_dates_are_parsed_and_written_plainly() {
    let d = folder("t18");
    // Semicolons, comma decimals (1,5 and 2,25 settle the column), and days over 12 (13/04 settles day first).
    let f = put(&d, "t.csv", "id;price;when;note\n1;1,5;13/04/2026;x\n2;2,25;02/03/2026;y\n3;1.234,5;2026-12-01;z\n");
    let (code, o, e) = entropy(&d, &["types", &f, "--to", &out(&d, "t2.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("price: numbers (comma is the decimal sign)") && o.contains("when: dates, day first (a date with a day over 12 settles it)") && o.contains("note: text"), "{o}");
    let t = std::fs::read_to_string(out(&d, "t2.csv")).unwrap();
    let rows: Vec<&str> = t.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(rows, ["id;price;when;note", "1;1.5;2026-04-13;x", "2;2.25;2026-03-02;y", "3;1234.5;2026-12-01;z"], "{t}");
    assert!(t.starts_with("# entropy made this table:"), "{t}");
    // A cell that is no number in a column of numbers stays, and is said.
    let odd = put(&d, "odd.csv", &csv("x", &["1.5", "2", "OVLD", "4"]));
    let (code, o, _) = entropy(&d, &["types", &odd, "--to", &out(&d, "odd2.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 cell is no number and stays as it is, the first is row 3 \"OVLD\""), "{o}");
}

#[test]
fn row_18_a_day_month_order_that_cannot_be_told_is_asked_and_never_guessed() {
    let d = folder("t18-ask");
    let f = put(&d, "d.csv", &csv("id,when", &["1,03/04/2026", "2,05/06/2026"]));
    let (code, o, _) = entropy(&d, &["types", &f, "--to", &out(&d, "n.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Asked: when: dates such as \"03/04/2026\" (row 1) may be 2026-04-03 or 2026-03-04") && o.contains("--day-first when") && o.contains("--month-first when"), "{o}");
    assert!(o.contains("Nothing was written"), "{o}");
    assert!(!d.join("n.csv").exists(), "nothing is written while a question is open");
    // Answered either way, and each answer is what it says: 03/04 is 3 April day first, 4 March month first.
    let (code, _, _) = entropy(&d, &["types", &f, "--day-first", "when", "--to", &out(&d, "day.csv")]);
    assert_eq!(code, 0);
    assert_eq!(table(&out(&d, "day.csv")), vec![vec!["id", "when"], vec!["1", "2026-04-03"], vec!["2", "2026-06-05"]]);
    let (code, _, _) = entropy(&d, &["types", &f, "--month-first", "when", "--to", &out(&d, "month.csv")]);
    assert_eq!(code, 0);
    assert_eq!(table(&out(&d, "month.csv")), vec![vec!["id", "when"], vec!["1", "2026-03-04"], vec!["2", "2026-05-06"]]);
    // 05/05 reads the same both ways and is no question; a year first date is never asked.
    let same = put(&d, "same.csv", &csv("when", &["05/05/2026", "2026-01-02"]));
    let (code, o, _) = entropy(&d, &["types", &same, "--to", &out(&d, "same2.csv")]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(table(&out(&d, "same2.csv"))[1..], [vec!["2026-05-05"], vec!["2026-01-02"]]);
    // One date that can only be day first and one that can only be month first: asked, not settled by the first.
    let two = put(&d, "two.csv", &csv("when", &["13/04/2026", "04/13/2026"]));
    let (code, o, _) = entropy(&d, &["types", &two]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Asked: when: some dates can only be day first and some only month first"), "{o}");
    // Dashes are no answer either: a file from the US writes 03-04-2026 for March 4. It was always 3 April.
    let dash = put(&d, "dash.csv", &csv("id,when", &["1,03-04-2026", "2,05-06-2026"]));
    let (code, o, _) = entropy(&d, &["types", &dash, "--to", &out(&d, "dash2.csv")]);
    assert!(code == 5 && o.contains("may be 2026-04-03 or 2026-03-04") && !d.join("dash2.csv").exists(), "{o}");
    let (code, o, _) = entropy(&d, &["types", &dash, "--month-first", "when", "--to", &out(&d, "dash3.csv")]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(table(&out(&d, "dash3.csv"))[1..], [vec!["1", "2026-03-04"], vec!["2", "2026-05-06"]]);
    let (code, o, _) = entropy(&d, &["time", &dash, "when", "--to", &out(&d, "dash4.csv")]);
    assert!(code == 5 && o.contains("Say --day-first or --month-first"), "{o}");
    // The same for a number: 1,250 is 1250 or 1.25.
    let n = put(&d, "n.csv", "price\n\"1,250\"\n\"2,500\"\n");
    let (code, o, _) = entropy(&d, &["types", &n, "--to", &out(&d, "n2.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Asked: price: \"1,250\" may be 1250 or 1.25"), "{o}");
    let (code, _, _) = entropy(&d, &["types", &n, "--decimal-point", "price", "--to", &out(&d, "n3.csv")]);
    assert_eq!(code, 0);
    assert_eq!(table(&out(&d, "n3.csv"))[1..], [vec!["1250"], vec!["2500"]]);
    let (code, _, _) = entropy(&d, &["types", &n, "--decimal-comma", "price", "--to", &out(&d, "n4.csv")]);
    assert_eq!(code, 0);
    // With the digits that the cells have: 1,250 was written with three decimals.
    assert_eq!(table(&out(&d, "n4.csv"))[1..], [vec!["1.250"], vec!["2.500"]]);
    // A day that is not in the calendar is no date: it stays and is said.
    let bad = put(&d, "bad.csv", &csv("when", &["2026-02-30", "2026-03-01", "2026-03-02"]));
    let (code, o, _) = entropy(&d, &["types", &bad]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 cell is no date") && o.contains("2026-02-30"), "{o}");
}

/// Said to be month first, 03.04.2026 is March 4, also with a time and a fraction of a second behind it. It was written as April 3.
/// 13.04.2026 has no such month: it stays, and is said.
#[test]
fn row_18_month_first_holds_for_dates_with_points() {
    let d = folder("t18-points");
    let f = put(&d, "p.csv", &csv("when", &["03.04.2026", "12.31.2026"]));
    let (code, o, e) = entropy(&d, &["types", &f, "--month-first", "when", "--to", &out(&d, "p2.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(column(&out(&d, "p2.csv"), 0), ["2026-03-04", "2026-12-31"]);
    let t = put(&d, "t.csv", &csv("when", &["03.04.2026 10:00:00.25", "13.04.2026 10:00:00", "05.06.2026 10:00:01"]));
    let (code, o, _) = entropy(&d, &["types", &t, "--month-first", "when", "--to", &out(&d, "t2.csv")]);
    assert!(code == 5 && o.contains("the first is row 2 \"13.04.2026"), "{code} {o}");
    assert_eq!(column(&out(&d, "t2.csv"), 0), ["2026-03-04T10:00:00.25", "13.04.2026 10:00:00", "2026-05-06T10:00:01"]);
}

/// A time in milliseconds since 1970 has 13 digits and was cut to 12, a part number lost its zeros, and a time in nanoseconds was
/// cut to milliseconds. What `types` and `roll --lag` write has the digits of the file.
#[test]
fn row_18_no_digit_of_a_number_a_code_or_a_time_is_lost() {
    let d = folder("t18-digits");
    let rows = ["1766534400123,00123,2026-12-24T10:00:00.123456789,1.10", "1766534400124,00007,2026-12-24T10:00:01.999999999,2.25"];
    let f = put(&d, "d.csv", &csv("ms,part,at,v", &rows));
    let (code, o, e) = entropy(&d, &["types", &f, "--to", &out(&d, "d2.csv")]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("part: numbers, 0 rewritten as plain numbers with a point; 2 with leading zeros keep them"), "{o}");
    let want: Vec<Vec<String>> = rows.iter().map(|r| r.split(',').map(str::to_string).collect()).collect();
    assert_eq!(table(&out(&d, "d2.csv"))[1..], want);
    // An offset moves the time and not its fraction: 10:00:00.5 at +02:00 is 08:00:00.5 UTC.
    let z = put(&d, "z.csv", &csv("at", &["2026-12-24 10:00:00.5000001+02:00", "2026-12-24 10:00:01"]));
    entropy(&d, &["types", &z, "--to", &out(&d, "z2.csv")]);
    assert_eq!(table(&out(&d, "z2.csv"))[1..], [vec!["2026-12-24T08:00:00.5000001Z"], vec!["2026-12-24T10:00:01"]]);
    for (col, last) in [("ms", "1766534400123"), ("part", "00123")] {
        let to = out(&d, &format!("lag-{col}.csv"));
        let (code, o, e) = entropy(&d, &["roll", &f, col, "--lag", "1", "--to", &to]);
        assert_eq!(code, 0, "{o}{e}");
        assert_eq!(column(&to, 4), ["", last]);
    }
}

/// (10.125 + 10.5) / 2 = 10.3125. 10.125 alone may be 10125 too, so it was left out and called no number. The column says it.
#[test]
fn row_25_and_40_a_measurement_with_three_decimals_is_a_number() {
    let d = folder("t25-three");
    let f = put(&d, "p.csv", &csv("part,station,mm", &["A,x,10.125", "A,x,10.5"]));
    for (agg, want) in [("mean", "10.3125"), ("sum", "20.625"), ("min", "10.125"), ("max", "10.5")] {
        let to = out(&d, &format!("{agg}.csv"));
        let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "part", "--cols", "station", "--values", "mm", "--agg", agg, "--to", &to]);
        assert_eq!(code, 0, "{o}{e}");
        assert_eq!(table(&to)[1..], [vec!["A", want]]);
    }
    // A is 1.125 + 0.5 = 1.625 of 2: 81.25 %, which is over 80 % alone.
    let p = put(&d, "h.csv", &csv("cause,hours", &["A,1.125", "A,0.5", "B,0.375"]));
    let (code, o, _) = entropy(&d, &["pareto", &p, "cause", "--count", "hours"]);
    assert!(code == 0 && o.contains("2 in all") && o.contains("The first 1 cause makes 81."), "{o}");
    // With semicolons and nothing that shows the sign, it is said what the cell can be, and never that it is no number.
    let s = put(&d, "s.csv", "part;station;mm\nA;x;10.125\nA;x;11\n");
    let (code, o, _) = entropy(&d, &["pivot", &s, "--rows", "part", "--cols", "station", "--values", "mm", "--agg", "mean", "--to", &out(&d, "s2.csv")]);
    assert!(code == 5 && o.contains("may be 10125 or 10.125") && !o.contains("is no number"), "{o}");
}

// ---------------------------------------------------------------- rows 31 and 81: rolling windows, lags, smoothing

/// v = 2 4 6 8 10. pandas rolling(3).mean() is NaN NaN 4 6 8 ((2+4+6)/3 = 4); shift(1) is NaN 2 4 6 8; rolling(3).std()
/// (n - 1) of 2 4 6 is sqrt(((2-4)^2 + 0 + (6-4)^2) / 2) = 2; rolling(3, min_periods=1).mean() is 2 3 4 6 8;
/// rolling(3, center=True).mean() is NaN 4 6 8 NaN; rolling(2).sum() is NaN 6 10 14 18.
fn ramp() -> String {
    csv("t,v", &["1,2", "2,4", "3,6", "4,8", "5,10"])
}

fn column(path: &str, n: usize) -> Vec<String> {
    table(path).iter().skip(1).map(|r| r[n].clone()).collect()
}

/// The difference to the row above and to the one two above, by hand: 5, 8, (blank), 7, 3 and 3.5.
#[test]
fn row_31_the_difference_between_rows_is_a_new_column_and_a_gap_stays_a_gap() {
    let d = folder("t31d");
    let f = put(&d, "s.csv", "t,v\n1,5\n2,8\n3,\n4,7\n5,3\n6,3.5\n");
    let to = out(&d, "s2.csv");
    let (code, o, e) = entropy(&d, &["roll", &f, "v", "--diff", "1,2", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to)[0], ["t", "v", "v diff 1", "v diff 2"]);
    assert_eq!(column(&to, 2), ["", "3", "", "", "-4", "0.5"]);
    assert_eq!(column(&to, 3), ["", "", "", "-1", "", "-3.5"]);
    assert!(o.contains("v diff 1: the value less the one 1 row above, 3 blank rows") && o.contains("pandas diff(1)"), "{o}");
    for bad in ["0", "6", "x", "-1"] {
        let to = out(&d, "bad.csv");
        assert_eq!(entropy(&d, &["roll", &f, "v", "--diff", bad, "--to", &to]).0, 2, "{bad}");
        assert!(!std::path::Path::new(&to).exists());
    }
}

#[test]
fn row_31_rolling_windows_and_lags_become_new_columns_by_the_pandas_definitions() {
    let d = folder("t31");
    let f = put(&d, "r.csv", &ramp());
    let to = out(&d, "r2.csv");
    let (code, o, e) = entropy(&d, &["roll", &f, "v", "--window", "3", "--lag", "1,2", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("v rolling mean 3: window of 3 rows (this row and the rows above), at least 3 numbers in it, 2 blank rows. Same as pandas rolling(3, min_periods=3)."), "{o}");
    assert!(o.contains("v lag 1: the value 1 row above") && o.contains("v lag 2:") && o.contains("5 rows, new columns"), "{o}");
    assert_eq!(table(&to)[0], ["t", "v", "v rolling mean 3", "v lag 1", "v lag 2"]);
    assert_eq!(column(&to, 2), ["", "", "4", "6", "8"]);
    assert_eq!(column(&to, 3), ["", "2", "4", "6", "8"]);
    assert_eq!(column(&to, 4), ["", "", "2", "4", "6"]);
    assert_eq!(column(&to, 0), ["1", "2", "3", "4", "5"], "the other columns are as they were");
    let run = |args: &[&str], name: &str| {
        let to = out(&d, name);
        let mut a = vec!["roll", f.as_str(), "v"];
        a.extend(args);
        a.extend(["--to", &to]);
        let (code, o, e) = entropy(&d, &a);
        assert_eq!(code, 0, "{o}{e}");
        column(&to, 2)
    };
    assert_eq!(run(&["--window", "3", "--stat", "std"], "std.csv"), ["", "", "2", "2", "2"]);
    assert_eq!(run(&["--window", "3", "--min-periods", "1"], "mp.csv"), ["2", "3", "4", "6", "8"]);
    assert_eq!(run(&["--window", "3", "--center"], "c.csv"), ["", "4", "6", "8", ""]);
    assert_eq!(run(&["--window", "2", "--stat", "sum"], "s.csv"), ["", "6", "10", "14", "18"]);
    assert_eq!(run(&["--window", "3", "--stat", "median"], "m.csv"), ["", "", "4", "6", "8"]);
    // The original is as it was.
    assert_eq!(std::fs::read_to_string(&f).unwrap(), ramp());
}

#[test]
fn row_31_gaps_and_bad_arguments_are_said() {
    let d = folder("t31-harsh");
    // A blank in the window: pandas leaves the result blank where fewer numbers than min_periods are in it.
    let g = put(&d, "g.csv", &csv("t,v", &["1,2", "2,4", "3,", "4,8", "5,10", "6,12"]));
    let to = out(&d, "g2.csv");
    let (code, o, _) = entropy(&d, &["roll", &g, "v", "--window", "2", "--to", &to]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(column(&to, 2), ["", "3", "", "", "9", "11"]);
    // A word in the column is said and the answer is not whole.
    let odd = put(&d, "odd.csv", &csv("t,v", &["1,2", "2,4", "3,OVLD", "4,8"]));
    let (code, o, _) = entropy(&d, &["roll", &odd, "v", "--window", "2", "--to", &out(&d, "odd2.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("row 3 \"OVLD\""), "{o}");
    let f = put(&d, "f.csv", &ramp());
    for bad in [vec!["--window", "0"], vec!["--window", "9"], vec!["--window", "3", "--min-periods", "4"], vec!["--lag", "0"], vec!["--lag", "5"], vec![], vec!["--window", "3", "--stat", "mode"]] {
        let mut a = vec!["roll", f.as_str(), "v"];
        a.extend(bad.clone());
        let to = out(&d, "never.csv");
        a.extend(["--to", &to]);
        assert_eq!(entropy(&d, &a).0, 2, "{bad:?}");
        assert!(!d.join("never.csv").exists());
    }
    assert_eq!(entropy(&d, &["roll", &f, "v", "--window", "3"]).0, 2, "--to is needed");
}

/// Moving average of 3 over 2 4 6 8 10 is 4 6 8 (pandas rolling(3).mean()). Exponential smoothing with alpha 0.5, adjust=False:
/// y1 = 2, y2 = 0.5 x 4 + 0.5 x 2 = 3, y3 = 0.5 x 6 + 0.5 x 3 = 4.5, y4 = 0.5 x 8 + 0.5 x 4.5 = 6.25, y5 = 0.5 x 10 + 0.5 x 6.25 =
/// 8.125. --span 3 means alpha = 2 / (3 + 1) = 0.5, the same.
#[test]
fn row_81_a_moving_average_and_an_exponential_smoothing_are_new_columns() {
    let d = folder("t81");
    let f = put(&d, "r.csv", &ramp());
    let to = out(&d, "a.csv");
    let (code, o, e) = entropy(&d, &["smooth", &f, "v", "--average", "3", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("v average 3: the mean of 3 rows") && o.contains("pandas rolling(3).mean()"), "{o}");
    assert_eq!(column(&to, 2), ["", "", "4", "6", "8"]);
    let to = out(&d, "e.csv");
    let (code, o, e) = entropy(&d, &["smooth", &f, "v", "--alpha", "0.5", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("pandas ewm(alpha=0.5, adjust=False).mean()"), "{o}");
    assert_eq!(table(&to)[0][2], "v smoothed a=0.5");
    assert_eq!(column(&to, 2), ["2", "3", "4.5", "6.25", "8.125"]);
    let to = out(&d, "s.csv");
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--span", "3", "--to", &to]).0, 0);
    assert_eq!(column(&to, 2), ["2", "3", "4.5", "6.25", "8.125"]);
    // A centred average, as pandas rolling(3, center=True).
    let to = out(&d, "c.csv");
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--average", "3", "--center", "--to", &to]).0, 0);
    assert_eq!(column(&to, 2), ["", "4", "6", "8", ""]);
    // A blank row: the exponential one asks to be filled first and writes nothing; two ways at once, or none, are refused.
    let g = put(&d, "g.csv", &csv("t,v", &["1,2", "2,", "3,6"]));
    let (code, o, _) = entropy(&d, &["smooth", &g, "v", "--alpha", "0.5", "--to", &out(&d, "g2.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("needs a number in every row") && !d.join("g2.csv").exists(), "{o}");
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--to", &out(&d, "z.csv")]).0, 2);
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--alpha", "0", "--to", &out(&d, "z.csv")]).0, 2);
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--alpha", "0.5", "--average", "3", "--to", &out(&d, "z.csv")]).0, 2);
    assert_eq!(entropy(&d, &["smooth", &f, "v", "--average", "1", "--to", &out(&d, "z.csv")]).0, 2);
}

// ---------------------------------------------------------------- row 40: Pareto

/// Causes A x5, B x3, C x1, D x1 of 10 rows. Cumulative: A 5/10 = 50 %, B 8/10 = 80 %, C 90 %, D 100 %. The 80 % line is reached
/// at B, so the few are 2. C and D are both 1, and stay in the order first seen.
fn causes() -> String {
    csv("cause", &["B", "A", "A", "C", "A", "B", "D", "A", "B", "A"])
}

#[test]
fn row_40_a_pareto_of_causes_has_the_counts_the_cumulative_share_the_few_and_a_chart() {
    let d = folder("t40");
    let f = put(&d, "c.csv", &causes());
    let svg = out(&d, "p.svg");
    let (code, o, e) = entropy(&d, &["pareto", &f, "cause", "--svg", &svg]);
    assert_eq!(code, 0, "{o}{e}");
    let lines: Vec<&str> = o.lines().collect();
    let bar = |i: usize| lines[i].split_whitespace().collect::<Vec<_>>();
    assert!(lines[0].contains("4 causes, 10 in all, counted as rows"), "{o}");
    assert_eq!(bar(1)[..6], ["A", "5", "50.0", "%", "cumulative", "50.0"]);
    assert_eq!(bar(2)[..6], ["B", "3", "30.0", "%", "cumulative", "80.0"]);
    assert!(lines[2].contains("80 % is reached here"), "{o}");
    assert_eq!(bar(3)[..2], ["C", "1"]);
    assert_eq!(bar(4)[..2], ["D", "1"]);
    assert!(o.contains("The first 2 causes make 80.0 % of rows"), "{o}");
    let s = std::fs::read_to_string(&svg).unwrap();
    assert!(s.starts_with("<svg") && s.matches("<rect").count() == 4 && s.contains("<polyline") && s.contains("Pareto of cause"), "{s}");
    // Counted by a column of counts: A 2 + 3, B 4, C 1 of 10; A is 5 (50 %), B 4 (90 %), C 1 (100 %).
    let w = put(&d, "w.csv", &csv("cause,n", &["A,2", "B,4", "A,3", "C,1"]));
    let (code, o, _) = entropy(&d, &["pareto", &w, "cause", "--count", "n"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("3 causes, 10 in all, counted as the sum of n") && o.contains("The first 2 causes make 90.0 %"), "{o}");
    let b: Vec<&str> = o.lines().nth(2).unwrap().split_whitespace().collect();
    assert_eq!(b[..6], ["B", "4", "40.0", "%", "cumulative", "90.0"], "{o}");
    // The rest as one bar.
    let (code, o, _) = entropy(&d, &["pareto", &f, "cause", "--top", "2"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("Other (2 causes)"), "{o}");
}

#[test]
fn row_40_a_cause_that_is_blank_is_a_bar_and_said_and_bad_counts_are_refused() {
    let d = folder("t40-harsh");
    let f = put(&d, "b.csv", &csv("cause,n", &["A,3", ",1", "B,1"]));
    let (code, o, _) = entropy(&d, &["pareto", &f, "cause", "--count", "n"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("(blank)") && o.contains("Not checked: some rows have no cause"), "{o}");
    let neg = put(&d, "n.csv", &csv("cause,n", &["A,3", "B,-1"]));
    let (code, _, e) = entropy(&d, &["pareto", &neg, "cause", "--count", "n"]);
    assert_eq!(code, 2, "{e}");
    let odd = put(&d, "o.csv", &csv("cause,n", &["A,3", "B,x"]));
    let (code, o, _) = entropy(&d, &["pareto", &odd, "cause", "--count", "n"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 1 cell of n"), "{o}");
    assert_eq!(entropy(&d, &["pareto", &put(&d, "e.csv", ""), "cause"]).0, 2);
    assert_eq!(entropy(&d, &["pareto", &put(&d, "h.csv", "cause\n"), "cause"]).0, 2, "no rows is nothing to count, not 0 %");
}

// ---------------------------------------------------------------- row 84: a drift or a stuck sensor

/// 1 2 2 4 5 5 7 8 9 10 over rows 1 to 10: Sxx = 82.5, Sxy = 376 - 10 x 5.5 x 5.3 = 84.5, slope 84.5 / 82.5 = 1.0242 (NumPy
/// polyfit 1.02424), 9 rows x slope = 9.218 over the series, residual deviation 0.4404 (n - 2 = 8), t = slope / (0.4404 /
/// sqrt(82.5)) = 21.1, p about 1e-8, far under 0.01, and 9.218 is more than 2 x 0.44: a drift.
#[test]
fn row_84_a_drift_is_found_and_a_steady_series_with_noise_is_not_called_one() {
    let d = folder("t84");
    let f = put(&d, "d.csv", &csv("v", &["1", "2", "2", "4", "5", "5", "7", "8", "9", "10"]));
    let (code, o, e) = entropy(&d, &["drift", &f, "v"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("slope 1.02424242424 per row") && o.contains("noise around the line 0.440385506"), "{o}");
    assert!(o.contains("DRIFT: the line rises by 9.21818181818"), "{o}");
    // 5 7 5 7 ...: slope 0.0606, 9 x 0.0606 = 0.545 is less than 2 x the noise (about 1): no drift.
    let s = put(&d, "s.csv", &csv("v", &["5", "7", "5", "7", "5", "7", "5", "7", "5", "7"]));
    let (code, o, _) = entropy(&d, &["drift", &s, "v"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("no drift") && o.contains("Stuck: 10 or more readings") && o.contains("none."), "{o}");
    // A falling series is a drift too.
    let fall = put(&d, "f.csv", &csv("v", &["10", "9", "9", "7", "6", "6", "4", "3", "2", "1"]));
    let (code, o, _) = entropy(&d, &["drift", &fall, "v"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("the line falls by"), "{o}");
}

/// Rows 5 to 15 read exactly 20 (row 5 and rows 6 to 15): 11 readings in a row, one more than the 10 that make a stuck run.
#[test]
fn row_84_a_stuck_sensor_is_found_by_its_run_and_a_run_one_short_is_not() {
    let d = folder("t84-stuck");
    let mut v = vec!["20.1", "19.9", "20.2", "19.8", "20.0"];
    v.extend(["20.0"; 10]);
    v.extend(["19.9", "20.1", "20.0", "19.8", "20.2"]);
    let f = put(&d, "k.csv", &csv("v", &v));
    let (code, o, _) = entropy(&d, &["drift", &f, "v"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("rows 5 to 15: 11 readings, all 20"), "{o}");
    assert!(o.contains("no drift"), "a stuck sensor is not a drift: {o}");
    // A run of 12 is needed: the same file is clean.
    let (code, o, _) = entropy(&d, &["drift", &f, "v", "--run", "12"]);
    assert_eq!(code, 0, "{o}");
    // Exactly at the limit: --run 11 finds it.
    assert_eq!(entropy(&d, &["drift", &f, "v", "--run", "11"]).0, 1);
    // A blank in the run ends it.
    let rows: Vec<String> = v.iter().enumerate().map(|(i, x)| format!("{},{}", i + 1, if i == 9 { "" } else { x })).collect();
    let gf = put(&d, "g.csv", &csv("t,v", &rows.iter().map(String::as_str).collect::<Vec<_>>()));
    let (code, o, _) = entropy(&d, &["drift", &gf, "v"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 1 cell is blank") && o.contains("none."), "{o}");
}

#[test]
fn row_84_too_few_readings_are_not_judged() {
    let d = folder("t84-few");
    let f = put(&d, "f.csv", &csv("v", &["1", "2", "3", "4", "5"]));
    let (code, o, _) = entropy(&d, &["drift", &f, "v"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: a drift needs 10 readings, and there are 5"), "{o}");
    let w = put(&d, "w.csv", &csv("v", &["a", "b"]));
    assert_eq!(entropy(&d, &["drift", &w, "v"]).0, 2);
    assert_eq!(entropy(&d, &["drift", &f, "v", "--run", "1"]).0, 2);
}

// ---------------------------------------------------------------- row 25: pivot, cross-tab, long to wide and back

fn long() -> String {
    csv("region,month,sales", &["N,1,10", "N,2,20", "S,1,5", "S,2,7", "S,3,3"])
}

#[test]
fn row_25_long_to_wide_and_back_gives_the_same_rows() {
    let d = folder("t25");
    let f = put(&d, "l.csv", &long());
    let wide = out(&d, "w.csv");
    let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "region", "--cols", "month", "--values", "sales", "--to", &wide]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("5 rows of region, month, sales became 2 rows by 3 columns"), "{o}");
    // pandas pivot(index="region", columns="month", values="sales"): N has no month 3.
    assert_eq!(table(&wide), vec![vec!["region", "1", "2", "3"], vec!["N", "10", "20", ""], vec!["S", "5", "7", "3"]]);
    // And back: pandas melt(id_vars="region", var_name="month", value_name="sales"), empty cells are no rows.
    let back = out(&d, "b.csv");
    let (code, o, e) = entropy(&d, &["unpivot", &wide, "--keep", "region", "--names", "month", "--values", "sales", "--to", &back]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("1 of the 6 cells were empty and are no rows") && o.contains("2 rows with 3 columns became 5 rows"), "{o}");
    let mut a: Vec<Vec<String>> = table(&back).into_iter().skip(1).collect();
    let mut b: Vec<Vec<String>> = table(&f).into_iter().skip(1).collect();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    assert_eq!(table(&back)[0], ["region", "month", "sales"]);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), long());
}

#[test]
fn row_25_cross_tab_counts_and_aggregations_by_the_pandas_definitions() {
    let d = folder("t25-agg");
    let f = put(&d, "l.csv", &csv("region,month,sales", &["N,1,10", "N,1,30", "N,2,20", "S,1,5", "S,2,7", "S,2,9"]));
    // Two rows for N and 1: pivot would have to choose, so it asks for an aggregation that is named.
    let (code, _, e) = entropy(&d, &["pivot", &f, "--rows", "region", "--cols", "month", "--values", "sales", "--to", &out(&d, "never.csv")]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("rows 1, 2 come in the same place (region N, month 1)") && e.contains("--agg"), "{e}");
    assert!(!d.join("never.csv").exists());
    let go = |agg: &str, name: &str| {
        let to = out(&d, name);
        let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "region", "--cols", "month", "--values", "sales", "--agg", agg, "--to", &to]);
        assert_eq!(code, 0, "{o}{e}");
        table(&to)
    };
    // pivot_table(aggfunc=...): N/1 has 10 and 30, N/2 has 20, S/1 has 5, S/2 has 7 and 9.
    assert_eq!(go("sum", "sum.csv")[1..], [vec!["N", "40", "20"], vec!["S", "5", "16"]]);
    assert_eq!(go("mean", "mean.csv")[1..], [vec!["N", "20", "20"], vec!["S", "5", "8"]]);
    assert_eq!(go("max", "max.csv")[1..], [vec!["N", "30", "20"], vec!["S", "5", "9"]]);
    assert_eq!(go("count", "cnt.csv")[1..], [vec!["N", "2", "1"], vec!["S", "1", "2"]]);
    // A cross-tab of counts without values (pandas crosstab): an empty pair is 0, not blank.
    let g = put(&d, "g.csv", &csv("region,month", &["N,1", "N,1", "S,2"]));
    let to = out(&d, "x.csv");
    assert_eq!(entropy(&d, &["pivot", &g, "--rows", "region", "--cols", "month", "--to", &to]).0, 0);
    assert_eq!(table(&to), vec![vec!["region", "1", "2"], vec!["N", "2", "0"], vec!["S", "0", "1"]]);
    // Words are not summed: the cell is said, and the sum is of the others.
    let w = put(&d, "w.csv", &csv("region,month,sales", &["N,1,10", "N,2,x"]));
    let (code, o, _) = entropy(&d, &["pivot", &w, "--rows", "region", "--cols", "month", "--values", "sales", "--agg", "sum", "--to", &out(&d, "w2.csv")]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 1 cell in sales is no number"), "{o}");
    // Same column twice, no column, no file.
    assert_eq!(entropy(&d, &["pivot", &f, "--rows", "region", "--cols", "region", "--to", &out(&d, "z.csv")]).0, 2);
    assert_eq!(entropy(&d, &["pivot", &f, "--rows", "nope", "--cols", "month", "--to", &out(&d, "z.csv")]).0, 2);
    assert_eq!(entropy(&d, &["unpivot", &f, "--keep", "region,month,sales", "--to", &out(&d, "z.csv")]).0, 2);
}
