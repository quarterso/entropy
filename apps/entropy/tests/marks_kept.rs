//! A cell that says that a reading went wrong (null, NaN, a dash) stays such a cell in every table that Entropy writes. An empty cell and a
//! row that is not there would pass a check: 1 empty reading in 40 needs no reason. The numbers are made up, 9, 10 and 11 again and
//! again against 4 and 16, and small enough to work out the new cells by hand.
#![cfg(feature = "sql")]

mod gaps_common;

use std::path::Path;

use entropy::sheet::Sheet;
use entropy::xlsx_out::{self, MARKED};
use gaps_common::{entropy, folder, put};
use quarter_query::Lake;

/// 40 readings with another text in row 8.
fn forty(cell: &str) -> String {
    std::iter::once("id,x\n".to_string()).chain((1..=40).map(|i| if i == 8 { format!("8,{cell}\n") } else { format!("{i},{}\n", 9 + i % 3) })).collect()
}

/// The lines of a table, without the one that Entropy writes on top.
fn lines(d: &Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(d.join(name)).unwrap().lines().filter(|l| !l.starts_with("# entropy ")).map(String::from).collect()
}

fn first_line(d: &Path, name: &str) -> String {
    std::fs::read_to_string(d.join(name)).unwrap().lines().next().unwrap_or_default().to_string()
}

fn judged(d: &Path, file: &str) -> (i32, String) {
    let (code, out, err) = entropy(d, &["capability", file, "x", "--least", "4", "--most", "16"]);
    (code, out + &err)
}

/// The case that was found: amps.csv is Not checked, and the copy of it that a query wrote said PASS.
#[test]
fn a_query_into_a_csv_keeps_the_mark() {
    let d = folder("marks-csv");
    for cell in ["null", "NaN", "-", "None"] {
        put(&d, "amps.csv", &forty(cell));
        assert_eq!(judged(&d, "amps.csv").0, 5, "{cell}");
        let (code, o, e) = entropy(&d, &["sql", "select * from amps", "amps.csv", "--to", "new.csv"]);
        assert!(code == 0 && o.contains("40 rows in new.csv") && e.contains(MARKED), "{cell}: {code} {o}{e}");
        // The engine knows NaN as a number and writes it so. It has nothing for the other words, and those become null.
        let kept = if cell == "NaN" { "NaN" } else { "null" };
        assert!(lines(&d, "new.csv")[8].ends_with(&format!(",{kept}")), "{cell}: {:?}", lines(&d, "new.csv"));
        let (code, out) = judged(&d, "new.csv");
        assert!(code == 5 && out.contains(&format!("row 8 (\"{kept}\")")) && !out.contains("PASS."), "{cell}: {code} {out}");
        std::fs::remove_file(d.join("new.csv")).unwrap();
    }
    // A row that the question leaves out is not in the file, and that is said.
    let (code, _, e) = entropy(&d, &["sql", "select * from amps where x is not null", "amps.csv", "--to", "less.csv"]);
    assert!(code == 0 && e.contains("A row that the query leaves out is not in the file"), "{code} {e}");
    let _ = std::fs::remove_dir_all(d);
}

/// The order of the question stays: with the last id first, id 8 is in row 33.
#[test]
fn a_query_into_a_workbook_or_parquet_keeps_the_mark() {
    let d = folder("marks-kinds");
    put(&d, "amps.csv", &forty("null"));
    for name in ["new.xlsx", "new.parquet"] {
        let (code, o, e) = entropy(&d, &["sql", "select * from amps order by id desc", "amps.csv", "--to", name]);
        assert!(code == 0 && e.contains(MARKED), "{name}: {code} {o}{e}");
        let (code, out) = judged(&d, name);
        assert!(code == 5 && out.contains("row 33 (") && !out.contains("PASS."), "{name}: {code} {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The other columns of a Parquet file keep their types beside one with a mark, and so do their digits.
#[test]
fn parquet_keeps_the_types_of_the_other_columns() {
    let d = folder("marks-types");
    let l = Lake::new().unwrap();
    l.add(Path::new(&put(&d, "t.csv", "a\n1\n2\n"))).unwrap();
    l.tell("t", MARKED.into());
    let to = d.join("types.parquet");
    let q = "select 9007199254740993 as big, cast(1.10 as decimal(12, 2)) as cents, timestamp '2026-12-25T08:00:00' as stamp, a = 1 as flag, 'x' as word, case when a = 1 then a end as gone, case when a = 1 then 'k' end as label from t order by a";
    let (n, notes) = xlsx_out::answer(&l, q, &to).unwrap();
    assert!(n == 2 && notes.iter().filter(|n| *n == MARKED).count() == 1, "{notes:?}");
    let back = Lake::new().unwrap();
    let t = back.add(&to).unwrap();
    let kinds: Vec<&str> = t.columns.iter().map(|c| c.1.as_str()).collect();
    assert_eq!((kinds[0], kinds[1], kinds[3], kinds[5]), ("Int64", "Decimal128(12, 2)", "Boolean", "Float64"), "{kinds:?}");
    assert!(kinds[2].starts_with("Timestamp"), "{kinds:?}");
    let r = back.rows("select big, isnan(gone), label from types order by isnan(gone)", 10).unwrap();
    let text = |s: &str| quarter_query::Value::Text(s.into());
    assert_eq!(r.rows, [vec![text("9007199254740993"), quarter_query::Value::Yes(false), text("k")], vec![text("9007199254740993"), quarter_query::Value::Yes(true), text("null")]]);
    let _ = std::fs::remove_dir_all(d);
}

/// Each NULL of an answer over a table with a mark is the word, also one that a join makes.
#[test]
fn a_join_over_a_table_with_a_mark_has_no_empty_cell() {
    let d = folder("marks-join");
    put(&d, "a.csv", "id,x\n1,1\n2,null\n");
    put(&d, "b.csv", "id,y\n1,5\n");
    let (code, o, e) = entropy(&d, &["sql", "select a.x, b.y from a left join b on a.id = b.id order by a.id", "a.csv", "b.csv", "--to", "j.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "j.csv")[2], "null,null");
    let _ = std::fs::remove_dir_all(d);
}

/// x.csv has a mark and is passed along, and the question does not name it. The empty cell of the other table stays empty.
#[test]
fn a_table_that_the_query_does_not_name_marks_nothing() {
    let d = folder("marks-other");
    put(&d, "x.csv", "a\n1\nnull\n");
    put(&d, "runs.csv", "id,v\n1,\n2,5\n");
    let (code, o, e) = entropy(&d, &["sql", "select * from runs order by id", "runs.csv", "x.csv", "--to", "new.csv"]);
    assert!(code == 0 && !e.contains(MARKED), "{code} {o}{e}");
    assert_eq!(lines(&d, "new.csv"), ["id,v", "1,", "2,5"]);
    let _ = std::fs::remove_dir_all(d);
}

/// NaN of a Parquet file that a question turns into nothing.
#[test]
fn a_query_over_parquet_with_nan_keeps_the_mark() {
    let d = folder("marks-parquet");
    let l = Lake::new().unwrap();
    l.add(Path::new(&put(&d, "t.csv", &forty("10")))).unwrap();
    l.write("select id, case when id = 8 then cast('NaN' as double) else cast(x as double) end as x from t order by id", &d.join("r.parquet")).unwrap();
    let (code, o, e) = entropy(&d, &["sql", "select id, case when isnan(x) then null else x end as x from r order by id", "r.parquet", "--to", "new.csv"]);
    assert!(code == 0 && e.contains(MARKED), "{code} {o}{e}");
    assert_eq!(lines(&d, "new.csv")[8], "8,null");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_step_of_a_pipeline_keeps_the_mark() {
    let d = folder("marks-flow");
    put(&d, "amps.csv", &forty("null"));
    for name in ["new.csv", "new.xlsx", "new.parquet"] {
        put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"copy\"\nfrom = [\"amps.csv\"]\nsql = \"select * from amps\"\nto = \"{name}\"\n"));
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        assert_eq!(code, 0, "{name}: {o}{e}");
        let (code, out) = judged(&d, name);
        assert!(code == 5 && out.contains("row 8 (") && !out.contains("PASS."), "{name}: {code} {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// `derive` writes the mark, and `origin` asks the question again in the same way, so the same comes out.
#[test]
fn a_derived_table_keeps_the_mark_and_its_origin_holds() {
    let d = folder("marks-derive");
    put(&d, "amps.csv", &forty("null"));
    let (code, o, e) = entropy(&d, &["derive", "select * from amps order by id", "amps.csv", "--to", "new.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(judged(&d, "new.csv").0, 5);
    let (code, o, e) = entropy(&d, &["origin", "new.csv"]);
    assert!(code == 0 && o.contains("asked again, the same comes out"), "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// A database has one NULL for both. A column of text gets the word, and a column of numbers is refused with what to do.
#[test]
fn an_answer_into_a_database_keeps_the_mark_or_is_refused() {
    let d = folder("marks-put");
    put(&d, "amps.csv", &forty("null"));
    let go = |q: &str| entropy(&d, &["put", q, "amps.csv", "--into", "lab.sqlite", "--table", "runs"]);
    let (code, o, e) = go("select * from amps");
    assert!(code == 2 && e.contains("x has an empty cell") && e.contains("where x is not null") && !d.join("lab.sqlite").exists(), "{code} {o}{e}");
    let (code, o, e) = go("select id, case when x is not null then 'read' end as state from amps");
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = entropy(&d, &["sql", "select count(*) as n from runs where state = 'null'", "lab.sqlite", "--to", "n.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "n.csv")[1], "1");
    let _ = std::fs::remove_dir_all(d);
}

/// A table with truly empty cells and no mark: byte for byte what the engine writes, in each kind of file and from the window.
#[test]
fn a_table_without_a_mark_is_written_as_before() {
    let d = folder("marks-clean");
    let f = put(&d, "amps.csv", &forty(""));
    let l = Lake::new().unwrap();
    l.add(Path::new(&f)).unwrap();
    for ending in ["csv", "parquet"] {
        let (new, old) = (format!("new.{ending}"), d.join(format!("old.{ending}")));
        let (code, o, e) = entropy(&d, &["sql", "select * from amps order by id", "amps.csv", "--to", &new]);
        assert!(code == 0 && !e.contains(MARKED), "{code} {o}{e}");
        l.write("select * from amps order by id", &old).unwrap();
        assert_eq!(std::fs::read(d.join(&new)).unwrap(), std::fs::read(&old).unwrap(), "{ending}");
        assert_eq!(judged(&d, &new).0, 0, "{ending}");
    }
    assert_eq!(lines(&d, "new.csv")[8], "8,");
    // The export of the window, with a unit, a code and a date.
    let s = Sheet::read(b"day,part,x (V)\n2026-12-01,007,1.5\n2026-12-02,012,\n2026-12-03,100,2.5\n").unwrap();
    assert!(!s.holds_marks());
    let (columns, times, _) = s.export_columns();
    let own = Lake::new().unwrap();
    let t = own.add_timed(Path::new("w.csv"), &columns, &times).unwrap();
    own.write(&format!("select * from {}", t.name), &d.join("then.csv")).unwrap();
    let (n, notes, as_text) = xlsx_out::whole(&s, Path::new("w.csv"), &d.join("now.csv")).unwrap();
    assert_eq!((n, notes.len(), as_text), (3, 0, vec!["part".to_string()]));
    assert_eq!(std::fs::read(d.join("now.csv")).unwrap(), std::fs::read(d.join("then.csv")).unwrap());
    assert!(lines(&d, "now.csv")[2].ends_with(",012,"), "{:?}", lines(&d, "now.csv"));
    let _ = std::fs::remove_dir_all(d);
}

/// Export table in the window. A mark stays in a column of numbers and in one of dates, and an empty cell stays empty beside it. In Parquet
/// it is not known which of the two rows is NaN, so both need a reason there.
#[test]
fn the_export_of_the_window_keeps_the_mark() {
    let d = folder("marks-window");
    let s = Sheet::read(b"day,x (V)\n2026-12-01,1.5\nnull,null\n2026-12-03,\n2026-12-04,2.5\n").unwrap();
    assert!(s.holds_marks());
    for name in ["w.csv", "w.xlsx", "w.parquet"] {
        let (n, _, _) = xlsx_out::whole(&s, Path::new("lot.csv"), &d.join(name)).unwrap();
        assert_eq!(n, 4, "{name}");
        let back = entropy::rules::read(&d.join(name)).unwrap();
        let x = &back.columns[1];
        assert_eq!((back.rows, x.numbers().unwrap()[0], x.numbers().unwrap()[3]), (4, 1.5, 2.5), "{name}");
        assert!(back.blank_words(&x.name, 1).is_some(), "{name}");
        assert_eq!(back.blank_words(&x.name, 2).is_none(), name != "w.parquet", "{name}");
        let day = &back.columns[0];
        assert!(day.text(1) == "null" || back.blank_words(&day.name, 1).is_some(), "{name}");
    }
    assert_eq!(lines(&d, "w.csv")[2], "null,null");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn unpivot_keeps_the_row_with_its_mark() {
    let d = folder("marks-unpivot");
    let f = put(&d, "wide.csv", "part,a,b\nP1,1.5,-\nP2,,2.5\nP3,n/a,null\n");
    let (code, o, e) = entropy(&d, &["unpivot", &f, "--keep", "part", "--names", "site", "--values", "x", "--to", "long.csv"]);
    assert!(code == 0 && o.contains("2 cells say that a reading went wrong"), "{code} {o}{e}");
    assert_eq!(lines(&d, "long.csv"), ["part,site,x", "P1,a,1.5", "P1,b,-", "P2,b,2.5", "P3,b,null"]);
    let _ = std::fs::remove_dir_all(d);
}

/// Lot A has 10 and null at site 1. No sum, mean, minimum, maximum or first value hides the null. A count says how many readings there
/// are, 1, and says that the other cell is not counted.
#[test]
fn pivot_keeps_the_mark_for_every_way_to_sum_up() {
    let d = folder("marks-pivot");
    let f = put(&d, "long.csv", "lot,site,x\nA,1,10\nA,1,null\nA,2,12\nB,1,9\nB,2,11\n");
    let go = |agg: &str, to: &str| entropy(&d, &["pivot", &f, "--rows", "lot", "--cols", "site", "--values", "x", "--agg", agg, "--to", to]);
    for agg in ["sum", "mean", "min", "max", "first"] {
        let to = format!("{agg}.csv");
        let (code, o, e) = go(agg, &to);
        assert!(code == 5 && o.contains("Not checked: 1 cell in x says that a reading went wrong"), "{agg}: {code} {o}{e}");
        assert_eq!(lines(&d, &to), ["lot,1,2", "A,null,12", "B,9,11"], "{agg}");
    }
    let (code, o, e) = go("count", "count.csv");
    assert!(code == 5 && o.contains("It is not counted"), "{code} {o}{e}");
    assert_eq!(lines(&d, "count.csv"), ["lot,1,2", "A,1,1", "B,1,1"]);
    assert!(first_line(&d, "count.csv").contains("is not counted"), "{}", first_line(&d, "count.csv"));
    // A word such as OVER beside a number: the 10 alone is no sum of the two.
    let f = put(&d, "over.csv", "lot,site,x\nA,1,10\nA,1,OVER\nB,1,9\n");
    let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "lot", "--cols", "site", "--values", "x", "--agg", "sum", "--to", "over_wide.csv"]);
    assert!(code == 5 && o.contains("Not checked: 1 cell in x is no number"), "{code} {o}{e}");
    assert_eq!(lines(&d, "over_wide.csv"), ["lot,1", "A,null", "B,9"]);
    // One row in each place: the cell is written as it is.
    let f = put(&d, "one.csv", "lot,site,x\nA,1,-\nA,2,12\n");
    let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "lot", "--cols", "site", "--values", "x", "--to", "one_wide.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "one_wide.csv")[1], "A,-,12");
    let _ = std::fs::remove_dir_all(d);
}

/// Rows 2 and 3 have the null of row 2 in their window of two, in their difference, and row 3 in the cell above it.
#[test]
fn rolling_columns_say_the_mark() {
    let d = folder("marks-roll");
    let f = put(&d, "f.csv", "id,x\n1,1\n2,null\n3,3\n4,4\n");
    let (code, o, e) = entropy(&d, &["roll", &f, "x", "--window", "2", "--lag", "1", "--diff", "1", "--to", "r.csv"]);
    assert!(code == 0 && o.contains("1 cell of x holds no number that can be used"), "{code} {o}{e}");
    assert_eq!(lines(&d, "r.csv")[1..], ["1,1,,,", "2,null,null,1,null", "3,3,null,null,null", "4,4,3.5,3,1"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_smoothed_column_says_the_mark() {
    let d = folder("marks-smooth");
    let f = put(&d, "f.csv", "id,x\n1,1\n2,null\n3,3\n4,4\n");
    let (code, o, e) = entropy(&d, &["smooth", &f, "x", "--average", "2", "--to", "s.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "s.csv")[1..], ["1,1,", "2,null,null", "3,3,null", "4,4,3.5"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_transformed_column_says_the_mark() {
    let d = folder("marks-transform");
    let f = put(&d, "f.csv", "id,x\n1,1\n2,NaN\n3,3\n4,\n5,2\n");
    let (code, o, e) = entropy(&d, &["transform", &f, "x", "--power", "2", "--to", "t.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "t.csv")[1..], ["1,1,1", "2,NaN,NaN", "3,3,9", "4,,", "5,2,4"]);
    let _ = std::fs::remove_dir_all(d);
}

/// Filled when the person asks for it, and then the table says that it was changed.
#[test]
fn two_series_lined_up_keep_the_mark() {
    let d = folder("marks-align");
    let (a, b) = (put(&d, "a.csv", "t,x\n0,1\n1,null\n2,3\n"), put(&d, "b.csv", "t,y\n0,5\n1,6\n2,7\n"));
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--to", "o.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "o.csv")[1..], ["0,1,5", "1,null,6", "2,3,7"]);
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--fill", "previous", "--to", "p.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "p.csv")[2], "1,1,6");
    assert!(first_line(&d, "p.csv").starts_with("# entropy changed this table"), "{}", first_line(&d, "p.csv"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_new_columns_of_a_date_say_the_mark() {
    let d = folder("marks-time");
    let f = put(&d, "f.csv", "d,x\n2026-12-21,1\nnull,2\n,3\n");
    let (code, o, e) = entropy(&d, &["time", &f, "d", "--parts", "year", "--to", "t.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "t.csv")[1..], ["2026-12-21,1,2026-12-21,2026", "null,2,null,null", ",3,,"]);
    let _ = std::fs::remove_dir_all(d);
}

/// A part that is taken out of a dash is that dash. A pattern that takes the mark away changes the table, so no limit is judged on it.
#[test]
fn the_parts_of_a_text_say_the_mark() {
    let d = folder("marks-text");
    let f = put(&d, "f.csv", "code,x\nB-1,1\n-,2\n");
    let (code, o, e) = entropy(&d, &["text", &f, "code", "--extract", "B-(\\d)", "--to", "x.csv"]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(lines(&d, "x.csv")[1..], ["B-1,1,1", "-,2,-"]);
    let (code, o, e) = entropy(&d, &["text", &f, "code", "--split", "-", "--into", "a,b", "--to", "s.csv"]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(lines(&d, "s.csv")[1..], ["B-1,1,B,1", "-,2,-,-"]);
    let (code, o, e) = entropy(&d, &["text", &f, "code", "--replace", "^-$", "--to", "r.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(first_line(&d, "r.csv").starts_with("# entropy changed this table"), "{}", first_line(&d, "r.csv"));
    let _ = std::fs::remove_dir_all(d);
}

/// The null of JSON is the word, and a field that is not there is an empty cell.
#[test]
fn a_flat_table_of_json_keeps_null() {
    let d = folder("marks-flatten");
    let f = put(&d, "f.json", "[{\"id\":1,\"x\":1.5},{\"id\":2,\"x\":null},{\"id\":3}]");
    let (code, o, e) = entropy(&d, &["flatten", &f, "--to", "f.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d, "f.csv"), ["id,x", "1,1.5", "2,null", "3,"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_order_of_levels_says_the_mark() {
    let d = folder("marks-levels");
    let f = put(&d, "f.csv", "c,x\nred,1\n-,2\nblue,3\n");
    let (code, o, e) = entropy(&d, &["levels", &f, "c", "--order", "blue,red", "--to", "l.csv"]);
    // The row without a category makes it Not checked.
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(lines(&d, "l.csv")[1..], ["blue,3,1", "red,1,2", "-,2,-"]);
    let _ = std::fs::remove_dir_all(d);
}

/// Nothing is learned from a row whose target is null, and nothing is predicted for it. Its cells say why.
#[test]
fn the_table_of_predictions_says_the_mark() {
    let d = folder("marks-models");
    let rows: String = (1..=60).map(|i| if i == 8 { "8,null\n".to_string() } else { format!("{i},{}\n", 2 * i + i % 3) }).collect();
    let f = put(&d, "f.csv", &format!("load,amps\n{rows}"));
    let (code, o, e) = entropy(&d, &["models", &f, "--tell", "amps", "--from", "load", "--to", "p.csv"]);
    assert!(d.join("p.csv").exists(), "{code} {o}{e}");
    let row = lines(&d, "p.csv")[8].clone();
    assert!(row.starts_with("8,null,") && row.split(',').skip(1).all(|c| c == "null"), "{row}");
    let _ = std::fs::remove_dir_all(d);
}
