//! Not checked is never a pass. A column that a check names, and that is blank in every row, gave "All checks passed":
//! a limit over no values held. Now each such check is Not checked, names the column, and the sum never says passed.

use entropy::rules::{self, Rules};
use entropy::sheet::Sheet;

fn held(rules: &str, csv: &str) -> Vec<rules::Finding> {
    let r = Rules::read(&format!("[[table]]\nfiles = \"*\"\n{rules}")).unwrap();
    rules::check(&r.tables[0], &Sheet::read(csv.as_bytes()).unwrap())
}

#[test]
fn a_blank_column_is_never_a_pass() {
    let all = held("[table.column.time]\nrises = true\n[table.column.amps]\nleast = 0\nmost = 40\n", "time,amps\n1,\n2,\n3,\n");
    let sum = rules::sum(&all);
    assert!(!all.iter().all(|f| f.holds), "{sum}: {all:?}");
    assert!(!sum.starts_with("All"), "{sum}");
    assert!(sum.contains("not checked"), "{sum}");
    let open: Vec<&rules::Finding> = all.iter().filter(|f| f.not_checked).collect();
    assert!(!open.is_empty() && open.iter().all(|f| f.column.as_deref() == Some("amps") && !f.holds), "{all:?}");
    assert!(rules::told(&all).contains("amps"), "{}", rules::told(&all));
    // The time column was there, and its check stays a pass.
    assert!(all.iter().any(|f| f.column.as_deref() == Some("time") && f.holds), "{all:?}");
    // What failed still fails, and the sum says both.
    let all = held("[table.column.time]\nmost = 2\n[table.column.amps]\nmost = 40\n", "time,amps\n1,\n2,\n3,\n");
    let sum = rules::sum(&all);
    assert!(sum.contains("failed") && sum.contains("not checked"), "{sum}");
}

/// Every rule on values says nothing over a blank column: a list of words, no duplicates, a kind.
#[test]
fn every_rule_on_values_of_a_blank_column_is_not_checked() {
    let all = held("[table.column.motor]\none_of = [\"M1\"]\nunique = true\n[table.column.amps]\nkind = \"number\"\n", "time,motor,amps\n1,,\n2,,\n");
    assert!(all.iter().all(|f| !f.holds), "{all:?}");
    assert!(all.iter().filter(|f| f.column.as_deref() == Some("motor")).all(|f| f.not_checked), "{all:?}");
    // A blank column may be allowed to be blank: that rule is judged, and fails here.
    let all = held("[table.column.amps]\nmost = 40\nempty = 0\n", "time,amps\n1,\n2,\n");
    assert!(all.iter().any(|f| f.rule.contains("never empty") && !f.holds && !f.not_checked), "{all:?}");
}

/// Gate blocker 2. Cells such as OVLD, >40 or inf are no numbers. A limit was not held against them, and the window said
/// "All checks passed" and `entropy check` exited 0.
#[test]
fn cells_that_are_not_numbers_are_never_passed_by_a_limit() {
    // Twelve numbers and three that are not: the column is still one of numbers.
    let csv = format!("time,amps\n{}1,OVLD\n2,>40\n3,inf\n", (0..12).map(|i| format!("{i},{}\n", 10 + i)).collect::<String>());
    let all = held("[table.column.amps]\nmost = 40\n", &csv);
    let sum = rules::sum(&all);
    assert!(!sum.starts_with("All"), "{sum}");
    assert!(sum.contains("not checked"), "{sum}");
    let open: Vec<&rules::Finding> = all.iter().filter(|f| f.not_checked).collect();
    assert!(open.len() == 1 && open[0].column.as_deref() == Some("amps") && open[0].detail.starts_with("3 cells of amps are not numbers"), "{all:?}");
    // A column of numbers alone is judged as before.
    let all = held("[table.column.amps]\nmost = 40\n", "time,amps\n1,12\n2,15\n");
    assert_eq!(rules::sum(&all), "All 2 checks passed");
}

/// Audit H6. A big Parquet or SQLite file is read up to a most number of rows. A bad value past the cut was never seen,
/// and the checks said "All checks passed".
#[test]
fn a_table_that_was_cut_is_never_all_passed() {
    let r = Rules::read("[[table]]\nfiles = \"*\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let s = Sheet { cut: true, ..Sheet::read(b"time,amps\n1,12\n2,15\n").unwrap() };
    let all = rules::check(&r.tables[0], &s);
    let sum = rules::sum(&all);
    assert!(!sum.starts_with("All") && sum.contains("not checked"), "{sum}");
    assert!(all.iter().any(|f| f.not_checked && f.detail.contains("Only the first 2 rows were read")), "{all:?}");
}

/// Audit H6, where the cut comes from. An answer of the SQL engine that has more rows than were asked for is a cut table,
/// and its checks say so. A table of one row less than the limit is whole.
#[test]
fn an_answer_with_more_rows_than_were_taken_is_a_cut_table() {
    let lake = quarter_query::Lake::new().unwrap();
    let cols = [quarter_query::Column { name: "amps".into(), kind: "Float64".into(), cells: quarter_query::Cells::Numbers(vec![12., 15., 99.]) }];
    lake.add_cells(std::path::Path::new("big.csv"), &cols).unwrap();
    let r = Rules::read("[[table]]\nfiles = \"*\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let cut = entropy::sheet::answer(&lake.ask("select * from big", 2).unwrap());
    assert!(cut.cut && cut.rows == 2, "{cut:?}");
    let sum = rules::sum(&rules::check(&r.tables[0], &cut));
    assert!(!sum.starts_with("All") && sum.contains("not checked"), "{sum}");
    let whole = entropy::sheet::answer(&lake.ask("select * from big", 3).unwrap());
    assert!(!whole.cut, "{whole:?}");
    assert!(rules::sum(&rules::check(&r.tables[0], &whole)).contains("failed"), "99 is over the limit");
}

#[test]
fn na_in_a_column_of_words_is_not_checked_never_failed_or_passed() {
    let csv = "id,region\n1,DE\n2,NA\n3,NA\n";
    for rule in ["empty = 0", "one_of = [\"DE\"]\nempty = 100", "unique = true"] {
        let all = held(&format!("[table.column.region]\n{rule}\n"), csv);
        assert!(all.iter().any(|f| f.not_checked) && all.iter().all(|f| f.holds || f.not_checked), "{rule}: {all:?}");
    }
    // A blank cell is still missing.
    let all = held("[table.column.region]\nempty = 0\n", "id,region\n1,DE\n2,NA\n3,\n");
    assert!(all.iter().any(|f| !f.holds && !f.not_checked), "{all:?}");
}
