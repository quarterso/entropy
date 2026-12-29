//! A unit can stand in the number format of a cell alone: 0 "mm" shows 5 mm. The same number under 0 "in" is another
//! length, and two lists with it passed as the same.

use std::io::{Cursor, Write};
use std::sync::Arc;

use entropy::lists::Work;
use entropy::lists_out::{json, sum, words};
use entropy::workbook::Book;

/// A parts list of three rows. The column Length has the number `first` in its first row, in the format `code`.
fn xlsx(code: &str, first: &str) -> Vec<u8> {
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let mut put = |n: &str, t: String| {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    };
    put("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>"));
    put("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"BOM\" sheetId=\"1\" r:id=\"s\"/></sheets></workbook>".into());
    put("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s\" Type=\"http://x/worksheet\" Target=\"sheet.xml\"/><Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"styles.xml\"/>"));
    let code = code.replace('&', "&amp;").replace('"', "&quot;");
    put("xl/styles.xml", format!("<styleSheet><numFmts><numFmt numFmtId=\"170\" formatCode=\"{code}\"/></numFmts><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"170\"/></cellXfs></styleSheet>"));
    let word = |r: usize, c: char, t: &str| format!("<c r=\"{c}{r}\" t=\"inlineStr\"><is><t>{t}</t></is></c>");
    let row = |r: usize, part: &str, v: &str| format!("<row r=\"{r}\">{}<c r=\"B{r}\" s=\"1\"><v>{v}</v></c>{}</row>", word(r, 'A', part), word(r, 'C', "Foo"));
    let head = format!("<row r=\"1\">{}{}{}</row>", word(1, 'A', "Part number"), word(1, 'B', "Length"), word(1, 'C', "Maker"));
    put("xl/sheet.xml", format!("<worksheet><sheetData>{head}{}{}{}</sheetData></worksheet>", row(2, "A1", first), row(3, "A2", "7"), row(4, "A3", "9")));
    z.finish().unwrap().into_inner()
}

fn work(a: &[u8], b: &[u8]) -> Work {
    Work::new([Arc::new(Book::read("old.xlsx", a).unwrap()), Arc::new(Book::read("new.xlsx", b).unwrap())])
}

#[test]
fn another_unit_in_the_number_format_is_a_change() {
    for (a, b, was, is) in [
        ("0 \"mm\"", "0 \"in\"", "mm", "in"),
        ("0.00\\ \\m\\m", "0.00\\ \\c\\m", "mm", "cm"),
        ("\"$\"#,##0", "[$€-407]#,##0", "$", "€"),
        ("#,##0 \"kΩ\"", "#,##0 \"MΩ\"", "kΩ", "MΩ"),
        ("\"₹\"#,##0", "\"$\"#,##0", "₹", "$"),
    ] {
        let w = work(&xlsx(a, "5"), &xlsx(b, "5"));
        assert_eq!(sum(&w).exit_code(), 1, "{a} and {b}: {}", sum(&w).line());
        let say = json(&w)["sheets"][0]["changed"][0]["say"].as_str().unwrap().to_string();
        assert!(say.contains(was) && say.contains(is), "{say}");
        assert!(words(&w).contains(&say), "{}", words(&w));
    }
}

#[test]
fn the_same_unit_written_another_way_is_no_change() {
    for (a, b) in [
        ("0 \"mm\"", "0.00\\ \\m\\m"),
        ("0\" mm\"", "#,##0 \"mm\";[Red]-#,##0 \"mm\""),
        ("\"$\"#,##0.00", "_($* #,##0.00_)"),
        ("[$-409]0.0", "General"),
        ("0.00", "0.000"),
        // Only one of them shows a unit: the other file may have lost its formats, and the number is the same.
        ("0 \"mm\"", "General"),
    ] {
        let w = work(&xlsx(a, "5"), &xlsx(b, "5"));
        assert_eq!(sum(&w).exit_code(), 0, "{a} and {b}: {}", words(&w));
    }
}

#[test]
fn another_number_in_another_unit_names_both_units() {
    let w = work(&xlsx("0 \"g\"", "5"), &xlsx("0 \"kg\"", "6"));
    let say = json(&w)["sheets"][0]["changed"][0]["say"].as_str().unwrap().to_string();
    assert!(say.contains("g, now kg"), "{say}");
}
