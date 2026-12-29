//! Jobs 3 and 134 of the field job list: a .json file with one array of records is opened, and a table is written as a
//! real Excel workbook. The expected values are worked out by hand. 2026-12-15 is day 46371 as Excel counts days
//! (Python: (date(2026,12,15) - date(1899,12,30)).days), and 10:30 is 0.4375 of a day.
#![cfg(feature = "sql")]

mod close_common;

use close_common::{entropy, folder, put};
use ::entropy::workbook::{Book, Value};

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

fn words(out: &str) -> Vec<Vec<&str>> {
    out.lines().map(|l| l.split_whitespace().collect()).collect()
}

/// M1 is 4.5 + 1.5 = 6, M2 is 2 + 3 = 5, and one record has a note.
#[test]
fn a_json_array_is_a_table() {
    let d = folder("json-array");
    let f = put(&d, "runs.json", "[\n  {\"motor\": \"M1\", \"amps\": 4.5},\n  {\"motor\": \"M2\",\n   \"amps\": 2},\n  {\"motor\": \"M1\", \"amps\": 1.5, \"note\": \"hot, {wet}\"},\n  {\"motor\": \"M2\", \"amps\": 3.0}\n]\n");
    let (code, o, e) = entropy(&d, &["sql", "select motor, sum(amps) as total, count(note) as notes from runs group by motor order by motor", &f]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(words(&o), [vec!["motor", "total", "notes"], vec!["M1", "6", "1"], vec!["M2", "5", "0"]]);
    // An array that was cut is no shorter table.
    let half = put(&d, "half.json", "[{\"motor\": \"M1\", \"amps\": 4.5},\n {\"motor\": \"M2\", \"amps\": 2},");
    let (code, o, e) = entropy(&d, &["sql", "select count(*) from half", &half]);
    assert!(code == 2 && e.contains("may be cut"), "{code} {o}{e}");
}

#[test]
fn a_table_is_written_as_a_workbook_with_numbers_dates_and_texts() {
    let d = folder("xlsx-out");
    let f = put(&d, "t.csv", "id,name\n1,=1+1\n2,a<b & \"c\"\n");
    let to = d.join("out.xlsx");
    let q = "select id, name, to_timestamp('2026-12-15T10:30:00') as stamped, cast('2026-12-15' as date) as due, id = 1 as ok, 12345678901234567 as serial from t order by id";
    let (code, o, e) = entropy(&d, &["sql", q, &f, "--to", to.to_str().unwrap()]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("2 rows in"), "{o}");
    let book = Book::read("out.xlsx", &std::fs::read(&to).unwrap()).unwrap();
    assert!(book.missing.is_empty() && book.damage.is_empty(), "{:?} {:?}", book.missing, book.damage);
    let got: Vec<Vec<Value>> = book.pages[0].rows.iter().map(|r| r.cells.iter().map(|c| c.1.clone()).collect()).collect();
    let row = |id: f64, name: &str, first: bool| vec![Value::Number(id), text(name), Value::Date(46371.4375), Value::Date(46371.), Value::Yes(first), text("12345678901234567")];
    assert_eq!(got, [["id", "name", "stamped", "due", "ok", "serial"].map(text).to_vec(), row(1., "=1+1", true), row(2., "a<b & \"c\"", false)]);
    assert!(book.pages[0].rows.iter().all(|r| r.formulas.is_empty()), "a text is never a formula");
}

#[test]
fn a_file_that_cannot_be_written_as_named_is_refused() {
    let d = folder("xls-out");
    let f = put(&d, "t.csv", "a\n1\n2\n");
    for name in ["out.xls", "out.ods", "out.json"] {
        let to = d.join(name);
        let (code, o, e) = entropy(&d, &["sql", "select * from t", &f, "--to", to.to_str().unwrap()]);
        assert!(code == 2 && e.contains("cannot be written"), "{name}: {code} {o}{e}");
        assert!(!to.exists(), "{name}");
    }
}
