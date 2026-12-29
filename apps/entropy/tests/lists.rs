//! Two versions of a list with changes that were put there on purpose. What cannot be compared is never passed as the
//! same. Public parts lists, and the same comparison in another program: tools/check/lists.py.

use std::io::{Cursor, Write};
use std::sync::Arc;

use entropy::lists::{Choice, Found, Mode, Say, VERSIONS, Work, older_first, table};
use entropy::lists_out::{column, few, guessed, json, key, parts, report, sum, sum_of, words, write_new};
use entropy::workbook::{Book, Value};
use quarter_report::{Worst, book, page};

/// A workbook of the sheets that are given as their own XML: name, attributes, and what stands in <worksheet>.
fn xlsx(sheets: &[(&str, &str, &str)], calc: &str) -> Vec<u8> {
    let rels = |b: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let each = |f: &dyn Fn(usize) -> String| (0..sheets.len()).map(f).collect::<String>();
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let mut put = |n: &str, t: String| {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    };
    put("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>".into()));
    put("xl/workbook.xml", format!("<workbook xmlns:r=\"r\"><sheets>{}</sheets>{calc}</workbook>", each(&|i| format!("<sheet name=\"{}\" sheetId=\"{i}\" {} r:id=\"s{i}\"/>", sheets[i].0, sheets[i].1))));
    put("xl/_rels/workbook.xml.rels", rels(each(&|i| format!("<Relationship Id=\"s{i}\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>")) + "<Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"/xl/styles.xml\"/><Relationship Id=\"ss\" Type=\"http://x/sharedStrings\" Target=\"sharedStrings.xml\"/>"));
    // Style 1 is a day, 2 is five digits with zeros before them.
    put("xl/styles.xml", "<styleSheet><numFmts><numFmt numFmtId=\"170\" formatCode=\"00000\"/><numFmt numFmtId=\"171\" formatCode=\"[h]:mm\"/></numFmts><cellStyleXfs><xf numFmtId=\"14\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"170\"/><xf numFmtId=\"171\"/><xf numFmtId=\"20\"/></cellXfs></styleSheet>".into());
    put("xl/sharedStrings.xml", "<sst><si><t>Part number</t></si><si><r><t>10 </t></r><r><t>k&#937; &amp; 5 %</t></r><rPh><t>spoken</t></rPh></si></sst>".into());
    for (i, s) in sheets.iter().enumerate() {
        put(&format!("xl/worksheets/sheet{i}.xml"), format!("<worksheet>{}</worksheet>", s.2));
    }
    z.finish().unwrap().into_inner()
}

/// Rows of cells, each as "n:5" a number, "d:46371" a day, "z:123" shown as 00123, "f:" a formula without its result,
/// "e:#REF!" an error, "b:1" yes, or words.
fn rows(r: &[&[&str]]) -> String {
    let cell = |x: usize, y: usize, s: &str| {
        let at = format!("{}{}", entropy::workbook::letters(x), y + 1);
        match s.split_once(':').unwrap_or(("", s)) {
            (_, "") if s.is_empty() => String::new(),
            ("n", v) => format!("<c r=\"{at}\"><v>{v}</v></c>"),
            ("d", v) => format!("<c r=\"{at}\" s=\"1\"><v>{v}</v></c>"),
            ("z", v) => format!("<c r=\"{at}\" s=\"2\"><v>{v}</v></c>"),
            ("f", v) => format!("<c r=\"{at}\"><f>SUM(A1:A2)</f>{}</c>", if v.is_empty() { "<v></v>".into() } else { format!("<v>{v}</v>") }),
            ("e", v) => format!("<c r=\"{at}\" t=\"e\"><v>{v}</v></c>"),
            ("b", v) => format!("<c r=\"{at}\" t=\"b\"><v>{v}</v></c>"),
            _ => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{}</t></is></c>", s.replace('&', "&amp;").replace('<', "&lt;")),
        }
    };
    format!("<sheetData>{}</sheetData>", r.iter().enumerate().map(|(y, r)| format!("<row r=\"{}\">{}</row>", y + 1, r.iter().enumerate().map(|(x, s)| cell(x, y, s)).collect::<String>())).collect::<String>())
}

fn work(a: &[u8], b: &[u8]) -> Work {
    Work::new([Arc::new(Book::read("old", a).unwrap()), Arc::new(Book::read("new", b).unwrap())])
}

fn csv(a: &str, b: &str) -> Work {
    work(a.as_bytes(), b.as_bytes())
}

fn one(w: &Work) -> &Found {
    assert_eq!(w.pairs.len(), 1);
    w.pairs[0].found.as_ref().unwrap()
}

fn again(w: &Work, f: impl FnOnce(&mut Choice)) -> Work {
    let mut ch = w.pairs[0].choice.clone();
    f(&mut ch);
    Work { books: w.books.clone(), pairs: vec![w.run(w.pairs[0].at, ch)] }
}

/// Every change as "key column old new".
fn changed(w: &Work) -> Vec<String> {
    let (f, p) = (one(w), w.pages(w.pairs[0].at));
    f.changed.iter().map(|c| { let [a, b] = entropy::lists_out::cells(p, f, c); format!("{} {} {a} {b}", key(p[1], f, 1, c.row[1]), column(f, c.pair as usize)) }).collect()
}

fn lone(w: &Work, s: usize) -> Vec<String> {
    let (f, p) = (one(w), w.pages(w.pairs[0].at));
    f.only[s].iter().map(|r| key(p[s], f, s, *r)).collect()
}

fn key_is(w: &Work) -> Vec<&str> {
    let f = one(w);
    f.key.iter().map(|k| f.lists[0].names[f.pairs[*k].at[0]].as_str()).collect()
}

/// One cell of a list with a key that is sure, old and new.
fn cell(name: &str, a: &str, b: &str) -> (Vec<String>, Vec<Say>, Vec<Say>) {
    let list = |x: &str| format!("Part number,{name},Maker\nA1,\"{x}\",Foo\nA2,\"other\",Bar\nA3,\"third\",Baz\n");
    let w = csv(&list(a), &list(b));
    assert_eq!(key_is(&w), ["Part number"]);
    let f = one(&w);
    (changed(&w), f.equal.iter().map(|c| c.say).collect(), f.open.iter().map(|c| c.say).collect())
}

const OLD: &str = "Item,Part number,Description,Qty\n1,P-10,Screw M3,4\n2,P-20,Nut M3,4\n3,P-30,\"Plate, steel\",1\n4,P-40,Washer,8\n5,P-50,Pin,2\n";

#[test]
fn every_planted_change_is_found_and_nothing_else() {
    // A row was put in at the top, so every item counts one more. P-40 went, the quantity of P-20 changed, and P-50
    // stands in another place.
    let w = csv(OLD, "Item,Part number,Description,Qty\n1,P-05,Spring,1\n2,P-50,Pin,2\n3,P-10,Screw M3,4\n4,P-20,Nut M3,6\n5,P-30,\"Plate, steel\",1\n");
    assert_eq!(key_is(&w), ["Part number"], "a number that only counts the rows is no key: {}", one(&w).why);
    let w = again(&w, |c| _ = c.modes.insert(0, Mode::Out));
    assert_eq!((changed(&w), lone(&w, 0), lone(&w, 1)), (vec!["P-20 Qty 4 6".into()], vec!["P-40".into()], vec!["P-05".into()]));
    assert_eq!((one(&w).moved, sum(&w).exit_code(), sum(&w).rows), (1, 1, 1));
    // The column that was left out is named.
    assert!(report(&w, "").not_read.iter().any(|n| n.contains("Item")));
    // And the page says it at the top, with the readers that no real file has proven.
    let p = page::page(&report(&w, ""));
    assert!(p.contains("<h2>Not checked</h2>") && p[p.find("<h2>Not checked</h2>").unwrap()..].contains("Parquet"), "{p}");
}

#[test]
fn the_same_list_has_no_difference() {
    let w = csv(OLD, OLD);
    let (r, f) = (report(&w, ""), one(&w));
    assert!(sum(&w).same() && sum(&w).whole() && r.summary == "No difference was found." && r.worst() == Worst::NoLimits, "{}", r.summary);
    assert_eq!((f.matched.len(), f.equal.len(), f.moved), (5, 0, 0));
    // The order of rows and of columns is no change.
    let w = csv(OLD, "Qty,Part number,Item,Description\n2,P-50,5,Pin\n1,P-30,3,\"Plate, steel\"\n4,P-10,1,Screw M3\n4,P-20,2,Nut M3\n8,P-40,4,Washer\n");
    assert!(sum(&w).same() && one(&w).pairs.iter().any(|p| p.moved) && one(&w).moved > 0, "{}", words(&w));
}

#[test]
fn a_key_that_repeats_or_is_empty_is_listed_and_not_compared() {
    let a = "Part number,Place,Qty\nA,x,1\nB,x,2\nB,y,3\nC,x,4\nD,x,5\nE,x,6\nF,x,7\nG,x,8\nG,y,9\nH,y,1\n,z,9\n";
    let b = "Part number,Place,Qty\nA,x,1\nB,x,2\nB,y,30\nC,x,4\nD,x,5\nE,x,6\nF,x,7\nK,x,8\nK,y,9\nH,y,1\n,z,10\n";
    let w = again(&csv(a, b), |c| c.key = Some(vec![0]));
    let f = one(&w);
    assert_eq!((f.twice.len(), f.twice[0].key.as_str(), f.grouped.len()), (1, "B", 0));
    // G was there twice and is gone: that is sure. K came twice.
    assert_eq!((lone(&w, 0), lone(&w, 1), changed(&w).len()), (vec!["G".to_string(); 2], vec!["K".to_string(); 2], 0));
    assert_eq!((f.blank[0].len(), f.blank[1].len(), sum(&w).open_rows), (1, 1, [3, 3]));
    assert!(words(&w).contains("B: duplicate key, 2 old and 2 new rows") && report(&w, "").worst() == Worst::Open);
    // Two columns together tell every row but the one without a part number, whose place is enough.
    let w = again(&w, |c| c.key = Some(vec![0, 1]));
    assert!(one(&w).twice.is_empty() && one(&w).blank[0].is_empty());
    assert_eq!(changed(&w), ["B, y Qty 3 30", ", z Qty 9 10"]);
    // Without differences, rows that share a key are the same as a group.
    let w = again(&csv(a, a), |c| c.key = Some(vec![0]));
    assert!(passes(&w) && one(&w).twice.is_empty() && one(&w).grouped.len() == 2, "{}", words(&w));
}

#[test]
fn two_columns_are_proposed_where_one_does_not_tell_the_rows() {
    let list = |q: i32| (0..40).fold("Cable,Core,Signal,Length\n".to_string(), |a, i| a + &format!("W{},{},S{},{}\n", i / 4, i % 4, i % 7, if i == 9 { q } else { i % 5 }));
    let w = csv(&list(3), &list(77));
    assert_eq!(key_is(&w), ["Cable", "Core"], "{}", one(&w).why);
    assert_eq!(changed(&w), ["W2, 1 Length 3 77"]);
}

/// As in the published results of a benchmark: what was measured changes in every row, and a few numbers stay by chance.
#[test]
fn what_was_measured_is_no_key() {
    let list = |k: usize| (0..120).fold("Model,Precision,Input,Latency (ms),Rate\n".to_string(), |a, i| { let ms = if i % 5 == 0 { 300 + i } else { 300 + i * k }; a + &format!("net-{},{},{},{}.{},{}.5\n", i / 6, ["INT4", "INT8", "FP16"][i % 3], [32, 1024][i / 3 % 2], ms / 10, ms % 10, 9000 / ms) });
    let w = csv(&list(7), &list(11));
    assert_eq!(key_is(&w), ["Model", "Precision", "Input"], "{}", one(&w).why);
    assert_eq!((lone(&w, 0).len(), lone(&w, 1).len(), one(&w).twice.len()), (0, 0, 0));
}

#[test]
fn numbers_are_held_by_value_and_names_by_letters() {
    let same = |v: Vec<Say>| (vec![], v, vec![]);
    assert_eq!(cell("Qty", "1.0", "1"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Qty", "1,234.50", "1234.5"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Qty", "1 234,5", "1234.5"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Qty", "1'234", "1234"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Qty", "0,5", "0.5"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Qty", "5%", "0.05"), same(vec![Say::AsNumber]));
    assert_eq!(cell("Note", " two   words ", "two words"), same(vec![Say::AnySpaces]));
    assert_eq!(cell("Note", "10 \u{b5}F", "10 \u{3bc}F"), same(vec![Say::Signs]));
    // One or a thousand: nobody can say.
    assert_eq!(cell("Qty", "1,234", "1234"), (vec![], vec![], vec![Say::Comma]));
    assert_eq!(cell("Qty", "1,234", "1.234"), (vec![], vec![], vec![Say::Comma]));
    // Neither reading fits, so it did change.
    for (n, a, b) in [("Qty", "1,234", "1235"), ("Qty", "1.5", "1.50001"), ("Rev", "1.10", "1.1"), ("Version", "2.0", "2"), ("Order number", "1.50", "1.5"), ("Size", "0012", "12"), ("Code", "1E3", "1000"), ("Note", "kOhm", "kohm"), ("Tolerance", "+0.1", "0.1"), ("Note", "", "x"), ("Qty", "0", ""), ("Serial", "12345678901234567", "12345678901234568"), ("Amount", "12345678901234567", "12345678901234568"), ("Thread", "1/4-20", "1/4-28"), ("Note", "1,2,3", "1,2,4"), ("Address", "1.2.3", "1.2.30"), ("Size", "1/2", "2/1"), ("Range", "10-12", "12-10")] {
        let (c, e, o) = cell(n, a, b);
        assert_eq!((c.len(), e.len(), o.len()), (1, 0, 0), "{n}: {a} and {b}");
    }
}

#[test]
fn the_other_cells_of_a_column_say_what_its_comma_means() {
    let list = |a: &str, b: &str| format!("Part number;Price;Maker\nA1;{a};Foo\nA2;{b};Bar\nA3;7,25;Baz\n");
    let w = csv(&list("1,234", "2,5"), "Part number,Price,Maker\nA1,1.234,Foo\nA2,2.5,Bar\nA3,7.25,Baz\n");
    assert!(sum(&w).same() && sum(&w).whole(), "{}", words(&w));
    // There 1.234 is one thousand.
    let w = csv(&list("1.234", "2,5"), "Part number,Price,Maker\nA1,1234,Foo\nA2,2.5,Bar\nA3,7.25,Baz\n");
    assert!(sum(&w).same() && sum(&w).whole(), "{}", words(&w));
    let w = csv(&list("1.234", "2,5"), "Part number,Price,Maker\nA1,1.234,Foo\nA2,2.5,Bar\nA3,7.25,Baz\n");
    assert_eq!(one(&w).open.iter().map(|c| c.say).collect::<Vec<_>>(), [Say::Comma], "the same letters, and another number: {}", words(&w));
}

#[test]
fn what_excel_makes_of_a_thread_is_not_called() {
    let sheet = |x: &str| xlsx(&[("BOM", "", &rows(&[&["Part number", "Size", "Qty"], &["A1", x, "n:1"], &["A2", "M5x20", "n:2"], &["A3", "M6x10", "n:3"]]))], "");
    // 43834 is 4 January 2020, which Excel makes of 1/4-20.
    let w = work(&sheet("1/4-20"), &sheet("d:43834"));
    let f = one(&w);
    assert_eq!((f.changed.len(), f.open.len(), f.open[0].say), (0, 1, Say::MaybeDate));
    assert!(f.notes.iter().any(|n| n.contains("1 cell in column \"Size\" is a date in a text column (row 2)")), "{:?}", f.notes);
    assert_eq!(sum(&w).exit_code(), 5);
    // Not every date can have been every word.
    assert_eq!(changed(&work(&sheet("M4x12"), &sheet("d:43834"))), ["A1 Size M4x12 2020-01-04"]);
    // The same in text files, where Excel writes 4-Jan or 1/4/2020.
    assert_eq!(cell("Size", "1/4-20", "1/4/2020").2, [Say::MaybeDate]);
    assert_eq!(cell("Size", "1/4-20", "4-Jan").2, [Say::MaybeDate]);
    // A day with its year and only one way to read it is sure.
    assert_eq!(cell("Due", "2026-12-15", "15.12.2026").1, [Say::AsDate]);
    assert_eq!(cell("Due", "2026-03-04", "04.03.2026").2, [Say::MaybeDate]);
}

#[test]
fn zeros_and_capitals_count_until_a_person_says_otherwise() {
    let (a, b) = ("Part number,Maker\n00123,Foo\nab7,Bar\nC9,Baz\nC10,Qux\n", "Part number,Maker\n123,Foo\nAB7,Bar\nC9,BAZ\nC10,Qux\n");
    let w = again(&csv(a, b), |c| c.key = Some(vec![0]));
    assert_eq!((lone(&w, 0), lone(&w, 1)), (vec!["00123".to_string(), "ab7".into()], vec!["123".to_string(), "AB7".into()]));
    // Both are offered as perhaps the same row.
    assert_eq!(one(&w).near.len(), 2);
    assert_eq!(changed(&w), ["C9 Maker Baz BAZ"]);
    let w = again(&w, |c| (c.any_zeros, c.any_capitals) = (true, true));
    assert!(sum(&w).same() && sum(&w).whole());
    // What was taken as the same is listed, with its rule.
    assert_eq!(one(&w).equal.iter().map(|c| c.say).collect::<Vec<_>>(), [Say::AnyZeros, Say::AnyCapitals, Say::AnyCapitals]);
    assert!(page::page(&report(&w, "")).contains("Only leading zeros differ: 1 cell, such as &quot;00123&quot; and &quot;123&quot;"));
    // A number that is only shown with zeros is what it shows.
    let z = xlsx(&[("S", "", &rows(&[&["Part number", "Maker"], &["z:123", "Foo"], &["ab7", "Bar"], &["C9", "Baz"], &["C10", "Qux"]]))], "");
    assert!(sum(&work(a.as_bytes(), &z)).same());
}

#[test]
fn formulas_and_errors_are_never_passed() {
    let sheet = |x: &str, calc: &str| xlsx(&[("S", "", &rows(&[&["Part number", "Total", "Maker"], &["A1", x, "Foo"], &["A2", "n:2", "Bar"], &["A3", "n:3", "Baz"]]))], calc);
    for (a, b, say) in [("f:", "f:", Say::SameFormula), ("n:5", "f:", Say::Unsaved), ("e:#REF!", "e:#REF!", Say::Fault)] {
        let w = work(&sheet(a, ""), &sheet(b, ""));
        let gathered = one(&w).unsaved.iter().flat_map(|u| u.rows.iter().map(|_| Say::SameFormula));
        assert_eq!((one(&w).open.iter().map(|c| c.say).chain(gathered).collect::<Vec<_>>(), sum(&w).exit_code()), (vec![say], 5), "{a} {b}");
    }
    // With its result it is a number like any other.
    assert!(passes(&work(&sheet("f:5", ""), &sheet("f:5", ""))));
    // Some programs write a 0 for every formula and ask Excel to work it out. That 0 says nothing.
    let w = work(&sheet("f:0", "<calcPr fullCalcOnLoad=\"1\"/>"), &sheet("n:0", ""));
    assert_eq!((one(&w).open.len(), sum(&w).exit_code()), (1, 5));
    assert!(page::page(&report(&w, "")).contains("its saved results were not used"));
}

#[test]
fn titles_merged_cells_hidden_rows_and_styles_are_read_as_excel_shows_them() {
    let x = "<cols><col min=\"3\" max=\"3\" hidden=\"1\"/></cols><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Cable list, plant 4</t></is></c></row><row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>Cabinet</t></is></c><c r=\"B3\" t=\"s\"><v>0</v></c><c r=\"C3\" t=\"str\"><v>Value</v></c></row><row r=\"4\"><c r=\"A4\" t=\"inlineStr\"><is><t>K1</t></is></c><c r=\"B4\" t=\"str\"><v>W1</v></c><c r=\"C4\" t=\"s\"><v>1</v></c></row><row r=\"5\" hidden=\"1\"><c r=\"B5\" t=\"str\"><v>W2</v></c><c r=\"C5\" s=\"1\"><v>46371</v></c></row><row r=\"6\"><c r=\"B6\" t=\"str\"><v>W_x0041_3</v></c><c r=\"C6\" t=\"b\"><v>1</v></c></row></sheetData><mergeCells><mergeCell ref=\"A4:A6\"/></mergeCells>";
    let b = Book::read("x", &xlsx(&[("S", "", x)], "")).unwrap();
    let p = &b.pages[0];
    assert_eq!(p.rows.iter().map(|r| r.at).collect::<Vec<_>>(), [1, 3, 4, 5, 6]);
    let says = |r: usize| (0..3).map(|c| p.rows[r].cell(c).to_string()).collect::<Vec<_>>();
    assert_eq!((says(1), says(2)), (vec!["Cabinet".to_string(), "Part number".into(), "Value".into()], vec!["K1".to_string(), "W1".into(), "10 kΩ & 5 %".into()]));
    assert_eq!((says(3), says(4)), (vec!["K1".to_string(), "W2".into(), "2026-12-15".into()], vec!["K1".to_string(), "WA3".into(), "TRUE".into()]));
    let plain = "Cabinet,Part number,Value\nK1,W1,10 kΩ & 5 %\nK1,W2,2026-12-15\nK1,WA3,TRUE\n";
    let w = work(&xlsx(&[("S", "", x)], ""), plain.as_bytes());
    // The title stands in one file only, and that is all that is open.
    assert!(sum(&w).same() && sum(&w).unheld == 1 && sum(&w).open_cells == 0, "{}", words(&w));
    let notes = one(&w).notes.join(" ");
    for n in ["1 row above the header (row 3) was not compared. The other list has none", "1 row is hidden in Excel (row 5)", "the column \"Value\" is hidden", "2 cells filled from merged cells"] {
        assert!(notes.contains(n), "{n}: {notes}");
    }
    // A table to look at has the same cells.
    let t = table(p);
    assert_eq!((t.rows, t.columns[0].text(2), t.columns[1].name.as_str()), (3, "K1".into(), "Part number"));
}

/// Excel on old Macs counts its days from 1904. 44909 there is 46371 elsewhere: 15 December 2026.
#[test]
fn days_of_an_old_mac_are_the_same_days() {
    let sheet = |d: &str, calc: &str| xlsx(&[("S", "", &rows(&[&["Part number", "Due", "Maker"], &["A1", d, "Foo"], &["A2", "d:", "Bar"], &["A3", "", "Baz"]]))], calc);
    let w = work(&sheet("d:44909", "<workbookPr date1904=\"1\"/>"), &sheet("d:46371", ""));
    assert!(sum(&w).same() && sum(&w).whole(), "{}", words(&w));
    assert_eq!(sum(&work(&sheet("d:44909", ""), &sheet("d:46371", ""))).cells, 1);
}

#[test]
fn columns_come_go_move_and_get_new_names() {
    let a = "Part number,Description,Weight,Colour,Qty\nA1,Bolt,10,red,1\nA2,Nut,11,blue,2\nA3,Pin,12,red,3\nA4,Cap,13,green,4\nA5,Rod,14,blue,5\n";
    let b = "Qty,P/N,Description,Mass,Supplier\n1,A1,Bolt,10,X\n2,A2,Nut,11,Y\n3,A3,Pin,12,X\n4,A4,Cap,13.5,Z\n5,A5,Rod,14,X\n";
    let w = csv(a, b);
    let f = one(&w);
    assert_eq!((f.pairs.iter().filter(|p| p.renamed.is_some()).map(|p| (f.lists[0].names[p.at[0]].as_str(), f.lists[1].names[p.at[1]].as_str())).collect::<Vec<_>>(), key_is(&w)), (vec![("Part number", "P/N"), ("Weight", "Mass")], vec!["Part number"]));
    assert_eq!((f.alone[0].iter().map(|c| f.lists[0].names[*c].as_str()).collect::<Vec<_>>(), f.alone[1].iter().map(|c| f.lists[1].names[*c].as_str()).collect::<Vec<_>>()), (vec!["Colour"], vec!["Supplier"]));
    assert_eq!((f.pairs.iter().filter(|p| p.moved).count(), changed(&w), sum(&w).columns.iter().map(Vec::len).sum::<usize>()), (1, vec!["A4 Weight, now Mass 13 13.5".into()], 4));
    // A person can say that they are two columns.
    let w = again(&w, |c| _ = c.apart.insert(2));
    assert_eq!((one(&w).alone[0].len(), changed(&w).len()), (2, 0));
}

#[test]
fn designators_that_went_and_came_are_named() {
    let w = csv("Value,Designator,Maker\n10k,\"R1, R2, R5\",X\n1k,\"R3, R4\",Y\n4k7,R9,Z\n", "Value,Designator,Maker\n10k,\"R1, R2, R7\",X\n1k,\"R4, R3\",Y\n4k7,R9,Z\n");
    let w = again(&w, |c| c.key = Some(vec![0]));
    let t = json(&w);
    let say: Vec<&str> = t["sheets"][0]["changed"].as_array().unwrap().iter().map(|c| c["say"].as_str().unwrap()).collect();
    assert_eq!(say, ["Removed: R5. Added: R7.", "Same designators, different order."]);
    // Where the designators are the key, a row with one more is another row, and is offered as perhaps the same.
    let w = csv("Designator,Value,Maker\n\"C1, C2, C3\",1u,X\nR1,5k,Y\nR9,6k,Z\n", "Designator,Value,Maker\n\"C1, C2, C3, C7\",2u,W\nR1,5k,Y\nR2,6k2,Z\n");
    let w = again(&w, |c| c.key = Some(vec![0]));
    assert_eq!((one(&w).near.as_slice(), lone(&w, 0).len()), (&[([0, 0], "They share most of their designators")][..], 2));
}

/// Files that are read again by themselves: two sheets that a person put together were apart again, and two that were taken apart were back.
#[test]
fn files_that_are_read_again_keep_the_sheets_together_as_they_were() {
    let s = |q: &str| rows(&[&["Part number", "Qty"], &["A1", q], &["A2", "n:2"], &["A3", "n:3"]]);
    let a = xlsx(&[("BOM", "", &s("n:1")), ("Costs", "", &s("n:1")), ("Gone", "", &s("n:1")), ("Later", "", "<sheetData/>")], "");
    let b = |q: &str, later: &str| xlsx(&[("BOM", "", &s(q)), ("Costs", "", &s("n:9")), ("Came", "", &s("n:1")), ("Too", "", &s("n:1")), ("Later", "", later)], "");
    let named = |w: &Work| { let mut v: Vec<[String; 2]> = w.pairs.iter().map(|p| w.pages(p.at).map(|p| p.name.clone())).collect(); v.sort(); v };
    let two = |a: &str, b: &str| [a.to_string(), b.to_string()];
    let mut was = work(&a, &b("n:1", "<sheetData/>"));
    assert_eq!(named(&was), [two("BOM", "BOM"), two("Costs", "Costs")]);
    was.pairs.retain(|p| was.books[0].pages[p.at[0]].name != "Costs");
    assert!(was.settle(&two("Gone", "Came"), Choice::default()));
    let mut now = work(&a, &b("n:7", "<sheetData/>"));
    now.pair_as(&was);
    assert_eq!((named(&now), sum(&now).cells), (vec![two("BOM", "BOM"), two("Gone", "Came")], 1));
    // A sheet that had no rows was not taken apart by anybody: it is compared as soon as it has some.
    let full = xlsx(&[("BOM", "", &s("n:1")), ("Costs", "", &s("n:1")), ("Gone", "", &s("n:1")), ("Later", "", &s("n:1"))], "");
    let mut now = work(&full, &b("n:1", &s("n:4")));
    now.pair_as(&was);
    assert_eq!(named(&now), [two("BOM", "BOM"), two("Gone", "Came"), two("Later", "Later")]);
}

#[test]
fn every_sheet_is_compared_or_named() {
    let s = |q: &str| rows(&[&["Part number", "Qty"], &["A1", q], &["A2", "n:2"], &["A3", "n:3"]]);
    let a = xlsx(&[("BOM", "", &s("n:1")), ("Costs", "state=\"hidden\"", &s("n:1")), ("Gone", "", &s("n:1")), ("Empty", "", "<sheetData/>")], "");
    let b = xlsx(&[("bom", "", &s("n:1")), ("Costs", "state=\"hidden\"", &s("n:9")), ("Came", "", &s("n:1")), ("Too", "", &s("n:1"))], "");
    let w = work(&a, &b);
    assert_eq!((w.pairs.len(), sum(&w).cells, sum(&w).missing), (2, 1, 3));
    let t = words(&w);
    for n in ["Costs (hidden): 1 cell changed in 1 row.", "\"Gone\" in the old file was not compared. It has no matching sheet", "\"Came\" in the new file", "\"Too\" in the new file"] {
        assert!(t.contains(n), "{n}: {t}");
    }
    // A sheet that is damaged does not stand for one without differences.
    let w = work(&xlsx(&[("S", "", &s("n:1"))], ""), &xlsx(&[("S", "", "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v>")], ""));
    assert!(w.pairs[0].found.is_err() && sum(&w).exit_code() == 5 && report(&w, "").worst() == Worst::Open, "{}", words(&w));
}

#[test]
fn what_is_no_list_is_refused_with_the_reason() {
    let good = xlsx(&[("S", "", &rows(&[&["a", "b"], &["x", "n:1"]]))], "");
    let cut = &good[..good.len() - 200];
    for (bytes, why) in [(&b""[..], "empty"), (cut, "damaged or incomplete"), (b"\xd0\xcf\x11\xe0abc", "password"), (b"<html><table>", "HTML"), (b"a\0b\0\x01", "not a text file"), (b"\n\n\n", "empty")] {
        let e = Book::read("x", bytes).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    // A text file that ends inside of quotes may have swallowed rows.
    let w = csv(OLD, &OLD.replace("\"Plate, steel\"", "\"Plate, steel"));
    assert!(sum(&w).missing == 1 && !sum(&w).whole());
    // Letters of Windows, a separator that is named, line breaks in a cell, and the same list in UTF-16.
    let b = Book::read("x", b"sep=;\r\nPart;Value\r\nC1;2.2\xb5F\r\nC2;\"two\r\nlines; one\"\r\n").unwrap();
    assert_eq!((b.pages[0].rows[2].at, b.pages[0].rows[1].cell(1).clone(), b.pages[0].rows[2].cell(1).to_string()), (4, Value::Text("2.2µF".into()), "two\r\nlines; one".into()));
    assert!(b.notes[0].contains("1252"));
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(OLD.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert!(sum(&work(OLD.as_bytes(), &wide)).same());
    // Nothing in common.
    assert!(csv(OLD, "Colour,Taste\nred,sweet\nblue,sour\n").pairs[0].found.is_err());
}

#[test]
fn a_column_that_has_no_name_and_a_list_without_names_are_still_compared() {
    let w = csv("Part number,,Qty\nA1,x,1\nA2,y,2\nA3,z,3\n", "Part number,,Qty\nA1,x,1\nA2,w,2\nA3,z,3\n");
    assert_eq!(changed(&w), ["A2 Column B y w"]);
    let w = csv("1001,5,0.5\n1002,6,0.6\n1003,7,0.7\n", "1001,5,0.5\n1002,6,0.9\n1003,7,0.7\n");
    assert_eq!((one(&w).lists[0].head, changed(&w).len(), one(&w).notes.len()), (None, 1, 2), "{}", words(&w));
}

#[test]
fn the_page_and_the_workbook_hold_everything_also_hostile_names() {
    let list = |q: &str| (0..700).fold("Part number,<b>Qty\n".to_string(), |a, i| a + &format!("=1+{i}\"<i>,{q}{i}\n"));
    let w = csv(&list("1"), &list("2"));
    let r = report(&w, "A & B");
    let p = page::page(&r);
    assert!(p.contains("These are the first 300 of 700.") && !p.contains("<i>") && !p.contains("<b>Qty") && p.contains("A &amp; B"));
    assert!(p.contains(&w.books[0].sha256) && p.contains(&w.books[1].sha256) && p.contains("Entropy "));
    // Our own reader finds each change in the workbook again, the key as words and the values as numbers.
    let b = Book::read("out", &book::book(&r).unwrap()).unwrap();
    let s = b.pages.iter().find(|s| s.name == "Changed").unwrap();
    assert_eq!((s.rows.len(), s.rows[1].cell(0).to_string(), s.rows[700].cell(2).clone()), (701, "=1+0\"<i>".into(), Value::Text("1699".into())));
    assert!(b.pages.iter().any(|s| s.name == "About"));
}

// ---------- what an independent reader found on 15 December 2026, each first as a test that failed

/// Whether the answer says that nothing differs, without any "but".
fn passes(w: &Work) -> bool {
    sum(w).exit_code() == 0 || report(w, "").summary.starts_with("No difference was found.")
}

#[test]
fn a_name_that_changed_its_unit_or_its_sign_is_a_difference() {
    let list = |a: &str, b: &str| format!("Part number,{a},{b},Maker\nA1,1,7,Foo\nA2,2,8,Bar\nA3,3,9,Baz\n");
    for (a, b) in [("Power (mW)", "Power (MW)"), ("Power mW", "Power MW"), ("Force at 1.5 mm", "Force at 15 mm"), ("Tol +", "Tol -"), ("Limit >", "Limit <"), ("Temp °C", "Temp C")] {
        let w = csv(&list(a, "Qty"), &list(b, "Qty"));
        assert!(!passes(&w) && sum(&w).exit_code() == 1 && sum(&w).cells == 0, "{a} and {b}: {}", words(&w));
        assert!(words(&w).contains(a) && words(&w).contains(b), "{a} and {b}: {}", words(&w));
    }
    // Both names changed places, and the cells did not: every tolerance is another one now.
    let w = csv(&list("Tol +", "Tol -"), &list("Tol -", "Tol +"));
    assert_eq!(sum(&w).cells, 6, "{}", words(&w));
    // They moved together with their cells: nothing changed.
    let w = csv(&list("Tol +", "Tol -"), "Part number,Tol -,Tol +,Maker\nA1,7,1,Foo\nA2,8,2,Bar\nA3,9,3,Baz\n");
    assert!(sum(&w).same(), "{}", words(&w));
    // Another spelling is only told.
    let w = csv(&list("Unit-Price", "Stock No."), &list("unit price", "Stock no"));
    assert!(sum(&w).same() && words(&w).contains("unit price"), "{}", words(&w));
}

#[test]
fn rows_above_the_names_are_compared_too() {
    let list = |rev: &str, n: &str| format!("Pump 4\nRevision {rev}\nBoards to build,{n}\nPart number,Value,Maker\nA1,1,Foo\nA2,2,Bar\nA3,3,Baz\n");
    let w = csv(&list("B", "10"), &list("C", "100"));
    let t = words(&w);
    assert!(!passes(&w) && sum(&w).exit_code() == 1 && t.contains("Revision B") && t.contains("Revision C") && t.contains("100"), "{t}");
    // The same title on both sides was compared, and an empty row between is no change.
    assert!(passes(&csv(&list("B", "10"), &list("B", "10"))));
    assert!(passes(&csv(&list("B", "10"), &list("B", "10").replace("Revision", "\n\nRevision"))));
    // A title in one file only has nothing beside it: no change, and not all was compared.
    let w = csv(&list("B", "10"), "Part number,Value,Maker\nA1,1,Foo\nA2,2,Bar\nA3,3,Baz\n");
    assert!(sum(&w).same() && !passes(&w) && sum(&w).exit_code() == 5, "{}", words(&w));
}

#[test]
fn a_column_that_is_left_out_keeps_the_answer_open() {
    let w = again(&csv("Part number,Qty,Maker\nA1,1,Foo\nA2,2,Bar\nA3,3,Baz\n", "Part number,Qty,Maker\nA1,5,Foo\nA2,6,Bar\nA3,7,Baz\n"), |c| _ = c.modes.insert(1, Mode::Out));
    assert!(sum(&w).same() && !passes(&w) && sum(&w).exit_code() == 5, "{}", words(&w));
}

#[test]
fn a_list_without_names_loses_no_rows() {
    let list = |q: &str| format!("W1,K1:1,K2:1,{q}\nW2,K1:2,K2:2,1.5\nW3,K1:3,K2:3,\nW4,K1:4,K2:4,2.5\nW5,K1:5,K2:5,1.5\nW6,K1:6,K2:6,1.5\n");
    let w = csv(&list("1.5"), &list("2.5"));
    assert!(!passes(&w) && changed(&w).len() == 1, "{}", words(&w));
    // Also when a person picks a row in the middle as the one with the names.
    let w = again(&w, |c| c.head = [Some(3), Some(3)]);
    assert!(!passes(&w) && sum(&w).exit_code() == 1, "{}", words(&w));
}

#[test]
fn revisions_and_part_numbers_are_codes_however_the_column_is_called() {
    for n in ["HW Rev", "Part Rev", "Drawing Rev", "Rev Level", "Issue", "Firmware", "SW Ver", "Mfr Part", "Manufacturer Part", "HwRev", "FW", "Serial no.", "MPN 1"] {
        let (c, e, o) = cell(n, "1.1", "1.10");
        assert_eq!((c.len(), e.len(), o.len()), (1, 0, 0), "{n}");
    }
    // A measure of a part is a number. What was taken as the same stands in the first line.
    for n in ["Part weight", "Part length", "Nominal", "Number of pins", "Note 2", "Price per part"] {
        assert_eq!(cell(n, "1.0", "1").1, [Say::AsNumber], "{n}");
    }
    let w = csv("Part number,Weight\nA1,1.0\nA2,2\nA3,3\n", "Part number,Weight\nA1,1\nA2,2\nA3,3\n");
    assert!(report(&w, "").summary.contains("1 cell"), "{}", report(&w, "").summary);
}

#[test]
fn long_whole_numbers_in_a_workbook_keep_every_digit() {
    let sheet = |v: &str| xlsx(&[("S", "", &rows(&[&["Part number", "Serial", "Maker"], &["A1", v, "Foo"], &["A2", "n:2", "Bar"], &["A3", "n:3", "Baz"]]))], "");
    let w = work(&sheet("n:12345678901234567"), &sheet("n:12345678901234568"));
    assert!(!passes(&w) && changed(&w).len() == 1, "{}", words(&w));
    // Excel's own numbers have 15 digits, however they are written.
    assert!(passes(&work(&sheet("n:1234567890123450"), &sheet("n:1.23456789012345E+15"))));
    assert!(passes(&work(&sheet("n:12345678901234567"), b"Part number,Serial,Maker\nA1,12345678901234567,Foo\nA2,2,Bar\nA3,3,Baz\n")));
    assert!(passes(&work(&sheet("n:0.30000000000000004"), &sheet("n:0.30000000000000004"))));
}

#[test]
fn spans_of_time_are_no_days() {
    // Style 3 is [h]:mm, style 4 is h:mm.
    let sheet = |style: u8, v: &str, calc: &str| xlsx(&[("S", "", &format!("<sheetData><row><c t=\"str\"><v>Part number</v></c><c t=\"str\"><v>Burn-in</v></c><c t=\"str\"><v>Maker</v></c></row>{}</sheetData>", ["A1", "A2", "A3"].iter().enumerate().map(|(i, k)| format!("<row><c t=\"str\"><v>{k}</v></c><c s=\"{style}\"><v>{}</v></c><c t=\"str\"><v>M{i}</v></c></row>", if i == 0 { v } else { "0.25" })).collect::<String>()))], calc);
    const OLD_MAC: &str = "<workbookPr date1904=\"1\"/>";
    let w = work(&sheet(3, "59", ""), &sheet(3, "60", ""));
    assert!(!passes(&w) && changed(&w) == ["A1 Burn-in 1416:00:00 1440:00:00"], "{}", words(&w));
    assert_eq!(changed(&work(&sheet(3, "1.0625", ""), &sheet(3, "1.125", ""))), ["A1 Burn-in 25:30:00 27:00:00"]);
    for (style, v) in [(4, "0.5"), (3, "0.5"), (3, "59")] {
        let w = work(&sheet(style, v, OLD_MAC), &sheet(style, v, ""));
        assert!(passes(&w), "{style} {v}: {}", words(&w));
    }
    // As words in the other file.
    let plain = |v: &str| format!("Part number,Burn-in,Maker\nA1,{v},M0\nA2,6:00:00,M1\nA3,6:00:00,M2\n");
    assert!(sum(&work(&sheet(3, "1.0625", ""), plain("25:30:00").as_bytes())).same());
    let w = work(&sheet(3, "1.0625", ""), plain("25:30").as_bytes());
    assert_eq!((one(&w).changed.len(), one(&w).open.len()), (0, 1), "hours and minutes, or minutes and seconds: {}", words(&w));
    assert_eq!(changed(&work(&sheet(3, "1.0625", ""), plain("25:31:00").as_bytes())).len(), 1);
}

#[test]
fn a_document_number_that_looks_like_a_day_is_compared_as_written() {
    let w = csv("Designator,Part number,Maker\nU1,2010-1-2,Foo\nU2,B7,Bar\nU3,C9,Baz\n", "Designator,Part number,Maker\nU1,2010-01-02,Foo\nU2,B7,Bar\nU3,C9,Baz\n");
    let w = again(&w, |c| c.key = Some(vec![0]));
    assert!(!passes(&w) && changed(&w).len() == 1, "{}", words(&w));
    assert_eq!(cell("Due", "2010-1-2", "2010-01-02").1, [Say::AsDate]);
}

#[test]
fn a_small_file_cannot_take_all_the_memory() {
    // 2,000 times the same 16,384 hidden columns.
    let b = Book::read("x", &xlsx(&[("S", "", &format!("<cols>{}</cols>{}", "<col min=\"1\" max=\"16384\" hidden=\"1\"/>".repeat(2000), rows(&[&["a", "b"], &["x", "n:1"]])))], "")).unwrap();
    assert!(b.pages[0].hidden_columns.len() <= 16_384, "{}", b.pages[0].hidden_columns.len());
}

#[test]
fn a_weak_key_is_said_wherever_the_changes_are_handed_in() {
    let list = |k: i32| (0..30).fold("Kind,Place,Qty\n".to_string(), |a, i| a + &format!("K{},{},{}\n", i % 20, (i * k) % 7, (i * k) % 5));
    let w = again(&csv(&list(3), &list(11)), |c| c.key = Some(vec![0]));
    assert!(words(&w).contains("The key is weak"), "{}", words(&w));
    assert!(report(&w, "").not_read.iter().any(|n| n.contains("The key is weak")));
}

#[test]
fn a_value_that_became_an_error_is_a_change() {
    let sheet = |x: &str| xlsx(&[("S", "", &rows(&[&["Part number", "Total", "Maker"], &["A1", x, "Foo"], &["A2", "n:2", "Bar"], &["A3", "n:3", "Baz"]]))], "");
    for (a, b) in [("n:5", "e:#REF!"), ("e:#N/A", "n:5"), ("", "e:#N/A"), ("e:#N/A", "e:#REF!")] {
        let w = work(&sheet(a), &sheet(b));
        assert_eq!((changed(&w).len(), one(&w).open.len(), sum(&w).exit_code()), (1, 0, 1), "{a} {b}: {}", words(&w));
    }
    // The same error on both sides says nothing about the value.
    assert_eq!(sum(&work(&sheet("e:#N/A"), &sheet("e:#N/A"))).exit_code(), 5);
}

#[test]
fn a_formula_that_was_typed_over_is_told() {
    let cell = |at: &str, f: &str, v: &str| format!("<c r=\"{at}\">{}<v>{v}</v></c>", if f.is_empty() { String::new() } else { format!("<f>{f}</f>") });
    let sheet = |c: &str| xlsx(&[("S", "", &format!("<sheetData><row r=\"1\"><c r=\"A1\" t=\"str\"><v>Part number</v></c><c r=\"B1\" t=\"str\"><v>Qty</v></c><c r=\"C1\" t=\"str\"><v>Total</v></c></row><row r=\"2\"><c r=\"A2\" t=\"str\"><v>A1</v></c>{}{c}</row><row r=\"3\"><c r=\"A3\" t=\"str\"><v>A2</v></c>{}{}</row></sheetData>", cell("B2", "", "5"), cell("B3", "", "6"), cell("C3", "", "7")))], "");
    let w = work(&sheet(&cell("C2", "B2*2", "10")), &sheet(&cell("C2", "", "10")));
    assert!(!passes(&w) && sum(&w).exit_code() == 1 && words(&w).contains("formula"), "{}", words(&w));
    // Another formula with the same result: no change that is sure, and no pass either.
    let w = work(&sheet(&cell("C2", "B2*2", "10")), &sheet(&cell("C2", "B2+5", "10")));
    assert!(!passes(&w) && sum(&w).exit_code() == 5, "{}", words(&w));
    assert!(passes(&work(&sheet(&cell("C2", "B2*2", "10")), &sheet(&cell("C2", "B2*2", "10")))));
}

#[test]
fn a_press_that_ends_in_an_error_can_be_taken_back() {
    let list = (0..40).fold("Cable,Core,Signal,Length\n".to_string(), |a, i| a + &format!("W{},{},S{},{}\n", i / 4, i % 4, i % 3, i % 5));
    let w = csv(&list, &list);
    assert!(passes(&w), "{}", words(&w));
    // "One row higher" in the new list: it has no names then, and nothing can be compared.
    let broken = again(&w, |c| c.head[1] = Some(0));
    assert!(broken.pairs[0].found.is_err());
    // What the window needs to show its buttons is still there, and the next press goes back.
    assert_eq!(broken.pairs[0].heads, [Some(1), None]);
    assert!(passes(&again(&broken, |c| c.head[1] = Some(1))) && passes(&again(&broken, |c| *c = Choice::default())));
}

#[test]
fn the_old_list_is_told_by_its_name_and_not_by_the_alphabet() {
    let t = |s: u64| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(s));
    for (old, new) in [("BOM old.xlsx", "BOM new.xlsx"), ("BOM rev9.xlsx", "BOM rev10.xlsx"), ("BOM_v3.4.csv", "BOM_v3.10.csv"), ("Liste_alt.csv", "Liste_neu.csv"), ("before.csv", "after.csv"), ("BOM.xlsx", "BOM (1).xlsx"), ("BOM rev A.xlsx", "BOM rev B.xlsx"), ("parts 2026-09-30.csv", "parts 2026-10-01.csv")] {
        // Their dates say the opposite, and a name is the better witness.
        assert_eq!(older_first([old, new], [t(9), t(1)]).0, false, "{old} {new}");
        assert_eq!(older_first([new, old], [t(1), t(9)]).0, true, "{old} {new}");
    }
    // Names that say nothing: then the dates, and when those are the same it says so.
    assert_eq!(older_first(["parts.csv", "liste.csv"], [t(9), t(1)]), (true, "from the file dates"));
    assert!(older_first(["parts.csv", "liste.csv"], [t(1), t(1)]).1.starts_with("without evidence"));
}

#[test]
fn a_file_that_is_there_is_never_written_over() {
    let dir = std::env::temp_dir().join(format!("entropy-lists-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (list, report) = (dir.join("new.csv"), dir.join("report.xlsx"));
    std::fs::write(&list, OLD).unwrap();
    assert!(write_new(&list, b"report").unwrap_err().contains("already exists"));
    assert_eq!(std::fs::read_to_string(&list).unwrap(), OLD);
    #[cfg(unix)]
    {
        let link = dir.join("link.csv");
        std::os::unix::fs::symlink(&list, &link).unwrap();
        assert!(write_new(&link, b"report").is_err());
        assert_eq!(std::fs::read_to_string(&list).unwrap(), OLD);
        std::fs::remove_file(link).unwrap();
    }
    write_new(&report, b"report").unwrap();
    assert!(write_new(&report, b"again").is_err() && std::fs::read(&report).unwrap() == b"report");
    [list, report].iter().for_each(|f| std::fs::remove_file(f).unwrap());
    std::fs::remove_dir(dir).unwrap();
}

// ---------- what a third reader found on 16 December 2026, each first as a test that failed

#[test]
fn a_point_is_no_mark_of_thousands_because_of_another_column() {
    // Pins "3,4" are two pins and no number. What they say must not make 1250 of 1.250.
    let pins = |l: &str| format!("Connector,Pins,Length,Maker\nX1,\"1,2\",{l},Foo\nX2,\"3,4\",2.500,Bar\nX3,5,3.000,Baz\nX4,\"6,7\",1.250,Foo\nX5,8,4.750,Bar\n");
    let w = csv(&pins("1.250"), &pins("1250"));
    assert!(!passes(&w) && one(&w).equal.is_empty(), "{}", words(&w));
    assert!(sum(&csv(&pins("1.250"), &pins("1.25"))).same());
    // Semicolons alone say nothing of a point, and neither do real decimal commas in another column: then both are said.
    let semis = |l: &str, p: &str| format!("Connector;Price;Length;Maker\nX1;{p};{l};Foo\nX2;3;2.500;Bar\nX3;5;3.000;Baz\nX4;6;1.250;Foo\n");
    for p in ["4", "0,75"] {
        for l in ["1250", "1.25"] {
            let w = csv(&semis("1.250", p), &semis(l, p));
            assert_eq!(one(&w).open.iter().map(|c| c.say).collect::<Vec<_>>(), [Say::Comma], "{p} {l}: {}", words(&w));
            assert!(words(&w).contains("1.250 can be 1.25 or 1250"), "{}", words(&w));
        }
        assert_eq!(changed(&csv(&semis("1.250", p), &semis("1.300", p))).len(), 1);
    }
}

#[test]
fn the_same_letters_from_another_kind_of_file_may_be_another_number() {
    // With semicolons 1.250 may be 1250. In the other file the column itself says that points stand before decimals.
    let w = csv("Connector;Length;Maker\nX1;1.250;Foo\nX2;2.500;Bar\nX3;3.000;Baz\n", "Connector,Length,Maker\nX1,1.250,Foo\nX2,2.500,Bar\nX3,3.000,Baz\nX4,0.75,Foo\n");
    assert_eq!(one(&w).open.len(), 3, "{}", words(&w));
}

/// Serial and chamber name a row, and every measurement is another one the next time.
#[test]
fn the_key_of_a_test_that_was_repeated_is_what_was_tested() {
    for seed in 1..=8u32 {
        let list = |run: u32| {
            let mut x = seed * 7919 + run * 104_729;
            let mut noise = |least: f64, span: f64| { x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345); least + f64::from(x >> 16 & 0x3ff) / 1024. * span };
            (0..30).fold("Serial,Chamber (C),V3V3 (V),V5 (V),Idle (mA)\n".to_string(), |a, i| a + &format!("SN{:03},{},{:.3},{:.3},{:.2}\n", i / 3, [-20, 25, 60][i % 3], noise(3.28, 0.04), noise(4.95, 0.1), noise(11., 3.)))
        };
        let w = csv(&list(1), &list(2));
        assert_eq!(key_is(&w), ["Serial", "Chamber (C)"], "{seed}: {}", one(&w).why);
        assert_eq!((one(&w).matched.len(), lone(&w, 0).len(), one(&w).doubt.clone()), (30, 0, None), "{seed}");
    }
    // A running number that was counted anew is still no key.
    let parts = |skip: usize| (0..40).filter(|i| *i != skip).enumerate().fold("Item,Part number,Description,Weight\n".to_string(), |a, (n, i)| a + &format!("{},P-{},Thing {},{}.5\n", n + 1, 100 + i, i % 9, i));
    assert_eq!(key_is(&csv(&parts(99), &parts(2))), ["Part number"]);
}

#[test]
fn rows_with_one_key_that_are_the_same_in_both_lists_were_compared() {
    let a = "Part number,Place,Qty\nA,x,1\nDNP,x,2\nDNP,y,3\nC,x,4\nD,x,5\n,z,9\n,z,7\n";
    let key = |w: Work| again(&w, |c| c.key = Some(vec![0]));
    // Also when they stand in another order.
    for b in [a.to_string(), "Part number,Place,Qty\n,z,7\nA,x,1\nDNP,y,3\nC,x,4\nDNP,x,2\nD,x,5\n,z,9\n".into()] {
        let w = key(csv(a, &b));
        assert!(passes(&w) && sum(&w).exit_code() == 0 && sum(&w).open_rows == [0, 0], "{}", words(&w));
        assert!(words(&w).contains("4 rows have a duplicate key or no key. They were compared as groups, and both lists have the same rows"), "{}", words(&w));
    }
    // Rows that were found as a group were found: the key is not called weak for them.
    let many = "Part number,Place,Qty\nA,x,1\nDNP,x,2\nDNP,y,3\nDNP,z,3\nDNP,v,3\nDNP,w,3\n";
    let w = key(csv(many, &many.replace("A,x,1", "A,x,5")));
    assert!(sum(&w).cells == 1 && one(&w).doubt.is_none(), "{}", words(&w));
    // One of them differs: then nobody can say which is which, and only that group is open.
    let w = key(csv(a, &a.replace("DNP,y,3", "DNP,y,30")));
    assert!(!passes(&w) && sum(&w).open_rows.iter().sum::<usize>() == 4, "{}", words(&w));
    let w = key(csv(a, &a.replace(",z,9", ",z,10")));
    assert!(!passes(&w) && sum(&w).open_rows.iter().sum::<usize>() == 2, "{}", words(&w));
    // The same values, and one of them was typed over a formula.
    let sheet = |f: &str| xlsx(&[("S", "", &format!("<sheetData><row><c t=\"str\"><v>Part number</v></c><c t=\"str\"><v>Total</v></c></row>{}<row><c t=\"str\"><v>DNP</v></c><c>{f}<v>6</v></c></row></sheetData>", ["A", "B", "C", "DNP"].iter().map(|k| format!("<row><c t=\"str\"><v>{k}</v></c><c><f>1+4</f><v>5</v></c></row>")).collect::<String>()))], "");
    assert!(passes(&key(work(&sheet("<f>1+5</f>"), &sheet("<f>1+5</f>")))));
    let w = key(work(&sheet("<f>1+5</f>"), &sheet("")));
    assert!(!passes(&w), "{}", words(&w));
}

#[test]
fn a_wide_title_does_not_hide_the_names_of_a_narrow_list() {
    let list = |rev: &str, hw: &str| format!("Drawing,12345,Rev,{rev}\nCable,From,To,Size,HW Rev\nW1,K1:1,K2:1,1.5,{hw}\nW2,K1:2,K2:2,2.5,2.1\nW3,K1:3,K2:3,1.5,3.1\nW4,K1:4,K2:4,2.5,1.1\n");
    let w = csv(&list("B", "1.1"), &list("B", "1.10"));
    assert_eq!(one(&w).lists[0].head, Some(2));
    assert_eq!(changed(&w), ["W1 HW Rev 1.1 1.10"], "{}", words(&w));
    // A column that was put in between moves no other.
    let colour = list("C", "1.1").lines().enumerate().map(|(i, l)| if i == 0 { l.to_string() } else { let c: Vec<&str> = l.split(',').collect(); format!("{},{},{},{},{},{}", c[0], c[1], c[2], if i == 1 { "Colour" } else { "red" }, c[3], c[4]) }).collect::<Vec<_>>().join("\n");
    let w = csv(&list("B", "1.1"), &colour);
    assert_eq!((changed(&w).len(), one(&w).beside.len(), one(&w).alone[1].len()), (0, 1, 1), "{}", words(&w));
    // All words, so only the names themselves tell it.
    let words_only = |x: &str| format!("Project,Pump,Rev,B\nCable,From,To,Colour\nW1,K1,K2,red\nW2,K1,K3,{x}\nW3,K4,K5,blue\n");
    let w = csv(&words_only("green"), &words_only("grey"));
    assert_eq!((one(&w).lists[0].head, changed(&w)), (Some(2), vec!["W2 Colour green grey".to_string()]));
}

#[test]
fn another_formula_with_the_same_result_is_one_line_for_each_column() {
    let sheet = |last: u32, qty: &str| xlsx(&[("S", "", &format!("<sheetData><row r=\"1\"><c r=\"A1\" t=\"str\"><v>Part number</v></c><c r=\"B1\" t=\"str\"><v>Price</v></c><c r=\"C1\" t=\"str\"><v>Qty</v></c></row>{}</sheetData>", (2..42).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"str\"><v>P{r}</v></c><c r=\"B{r}\"><f>VLOOKUP(A{r},Prices!$A$2:$D${last},4,FALSE)</f><v>{}</v></c><c r=\"C{r}\"><v>{}</v></c></row>", r + 5, if r == 9 { qty } else { "3" })).collect::<String>()))], "");
    let w = work(&sheet(120, "3"), &sheet(121, "3"));
    let t = words(&w);
    assert!(!passes(&w) && sum(&w).exit_code() == 5 && sum(&w).open_cells == 0, "{t}");
    assert!(t.contains("40 formulas changed with the same result"), "{t}");
    // One line, with the formula as it stands in the first of them.
    let lines: Vec<&str> = t.lines().filter(|l| l.contains("$D$121")).collect();
    assert!(lines.len() == 1 && lines[0].contains("VLOOKUP(A2,Prices!$A$2:$D$120,4,FALSE)") && lines[0].contains("40 cells"), "{t}");
    assert!(page::page(&report(&w, "")).contains("$D$121"));
    // A real change beside them is still the one that counts.
    assert_eq!(sum(&work(&sheet(120, "3"), &sheet(121, "4"))).exit_code(), 1);
    assert!(passes(&work(&sheet(120, "3"), &sheet(120, "3"))));
}

#[test]
fn an_error_of_a_workbook_is_the_same_one_in_a_text_file() {
    let book = |x: &str| xlsx(&[("S", "", &rows(&[&["Part number", "Total", "Maker"], &["A1", x, "Foo"], &["A2", "n:2", "Bar"], &["A3", "n:3", "Baz"]]))], "");
    let plain = |x: &str| format!("Part number,Total,Maker\nA1,{x},Foo\nA2,2,Bar\nA3,3,Baz\n").into_bytes();
    let says = |w: &Work| (one(w).changed.iter().map(|c| c.say).collect::<Vec<_>>(), one(w).open.iter().map(|c| c.say).collect::<Vec<_>>());
    assert_eq!(says(&work(&book("e:#N/A"), &plain("#N/A"))), (vec![], vec![Say::Fault]));
    assert_eq!(says(&work(&plain("#N/A"), &book("e:#N/A"))), (vec![], vec![Say::Fault]));
    assert_eq!(says(&work(&book("e:#N/A"), &plain("#REF!"))), (vec![Say::OtherError], vec![]));
    assert_eq!(says(&work(&plain("#REF!"), &book("e:#N/A"))), (vec![Say::OtherError], vec![]));
    assert_eq!(says(&work(&book("e:#N/A"), &plain("5"))), (vec![Say::WasError], vec![]));
    assert_eq!(says(&work(&plain("5"), &plain("#N/A"))), (vec![Say::IsError], vec![]));
    assert_eq!(says(&work(&plain("#N/A"), &plain("#N/A"))), (vec![], vec![Say::Fault]));
}

#[test]
fn a_name_that_says_nothing_leaves_it_to_the_dates() {
    let t = |s: u64| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(s));
    // The older one first in each, with the dates of the files as given.
    for (old, new, when) in [
        ("BOM backup.xlsx", "BOM.xlsx", [1, 9]),
        ("BOM final.xlsx", "BOM.xlsx", [1, 9]),
        ("BOM.xlsx", "BOM copy.xlsx", [1, 9]),
        ("BOM copy.xlsx", "BOM.xlsx", [1, 9]),
        // A day in the name is the better witness than the file, when it can be read in one way.
        ("BOM 30-11-2026.xlsx", "BOM 01-12-2026.xlsx", [9, 1]),
        ("BOM 30.11.2026.xlsx", "BOM 01.12.2026.xlsx", [9, 1]),
        ("12-30-2025.csv", "01-05-2026.csv", [9, 1]),
        // 1 February and 2 January, or 2 January and 1 February.
        ("BOM 01-02-2026.xlsx", "BOM 02-01-2026.xlsx", [1, 9]),
        ("BOM 02-01-2026.xlsx", "BOM 01-02-2026.xlsx", [1, 9]),
    ] {
        assert_eq!(older_first([old, new], when.map(t)).0, false, "{old} {new}");
        assert_eq!(older_first([new, old], [t(when[1]), t(when[0])]).0, true, "{new} {old}");
    }
    assert_eq!(older_first(["BOM A.xlsx", "BOM B.xlsx"], [t(9000), t(1)]), (false, "from the file names, but the file dates show the opposite"));
    // Two files that came a few seconds apart say nothing.
    assert_eq!(older_first(["BOM A.xlsx", "BOM B.xlsx"], [t(9), t(1)]), (false, "from the file names"));
    // A version is no guess that anybody has to confirm, whenever the files were saved.
    for (a, b) in [("BOM_v3.3.csv", "BOM_v3.4_48V.csv"), ("BOM rev 1.xlsx", "BOM rev 2.xlsx"), ("parts Rev A.csv", "parts Rev B.csv"), ("list_r9.csv", "list_r10.csv")] {
        assert_eq!(older_first([b, a], [t(1), t(9000)]), (true, VERSIONS), "{a} {b}");
    }
    assert_ne!(older_first(["board 3.csv", "board 4.csv"], [t(1), t(9)]).1, VERSIONS);
    // The page that is handed in says that it was a guess, and knows its sources by what is in them: the window never saves
    // over those.
    let mut r = report(&csv(OLD, OLD), "");
    guessed(&mut r, "from the file dates");
    assert!(page::page(&r).contains("guessed from the file dates"));
    assert!(r.made_of("old", b"changed since") && r.made_of("new", b"changed since") && !r.made_of("report.html", b"x"));
    assert!(r.sources.len() == 2 && r.sources.iter().all(|s| s.sha256 == quarter_report::sha256(OLD.as_bytes())));
}

// ---------- what a person who buys parts missed on 16 December 2026, each first as a test that failed

/// The lines that tell of single parts.
fn parts_told(w: &Work) -> Vec<String> {
    words(w).lines().filter(|l| l.starts_with("  [part")).map(str::to_string).collect()
}

/// As in the change of a motor controller from 24 V to 48 V.
const BOARD: &str = "Quantity,Designator,Description,Comment,LibRef\n7,\"C19, C20, C21, C26, C40, C44, C55\",CAP CER 35V,4.7uF,GRM219\n1,R6,RES 10K,10K,RC-10K\n3,\"R16, R21, R39\",RES 18K,18k,RC-18K\n2,\"R1, R2\",RES 1K,1k,RC-1K\n1,U1,CAN,,SN65\n1,L1,Coil,,L-1\n";
const BOARD_48: &str = "Quantity,Designator,Description,Comment,LibRef\n8,\"C19, C20, C21, C26, C40, C44, C55, C60\",CAP CER 50V,4.7uF,GRM21B\n4,\"R6, R16, R21, R39\",RES 18K,18k,RC-18K\n2,\"R1, R2\",RES 1K,1k,RC-1K\n1,U1,CAN,,SN65\n";

#[test]
fn each_part_is_told_where_the_key_is_a_list_of_designators() {
    let w = again(&csv(BOARD, BOARD_48), |c| c.key = Some(vec![1]));
    let p = parts_told(&w);
    let of = |s: &str| p.iter().find(|l| l.contains(s)).unwrap_or_else(|| panic!("{s}: {p:#?}")).clone();
    // The most important line of that list: R6 was 10K and is 18K.
    let r6 = of("] R6:");
    assert!(r6.contains("changed") && r6.contains("10K") && r6.contains("18k") && !r6.contains("R16"), "{r6}");
    let c = of("C19, C20, C21, C26, C40, C44, C55:");
    assert!(c.contains("changed") && c.contains("CAP CER 35V") && c.contains("CAP CER 50V") && !c.contains("4.7uF"), "{c}");
    assert!(of("] C60").contains("added") && of("] L1").contains("removed"));
    assert!(of("R16, R21, R39").contains("another row"));
    assert_eq!(p.len(), 5, "R1, R2 and U1 are as they were: {p:#?}");
    assert!(report(&w, "").summary.contains("By designator: 8 changed, 1 added, 1 removed."), "{}", report(&w, "").summary);
    // The rows stand as before, and the page and the workbook have the parts too.
    assert_eq!((lone(&w, 0).len(), lone(&w, 1).len()), (4, 2));
    let r = report(&w, "");
    assert!(page::page(&r).contains("Changes by designator"));
    assert!(Book::read("out", &book::book(&r).unwrap()).unwrap().pages.iter().any(|p| p.name == "Changes by designator" && p.rows.len() == 6));
    // A column that only counts the rows is another one in each row now, and says nothing of a part.
    let count = |t: &str| t.lines().enumerate().map(|(i, l)| if i == 0 { format!("Id,{l}\n") } else { format!("{i},{l}\n") }).collect::<String>();
    assert_eq!(parts_told(&csv(&count(BOARD), &count(BOARD_48))).len(), 5);
    // With another key the answer is the same.
    let w = again(&w, |c| c.key = Some(vec![4]));
    assert_eq!(parts_told(&w).len(), 5);
    assert!(parts_told(&csv(BOARD, BOARD)).is_empty() && passes(&csv(BOARD, BOARD)));
}

/// The list with one more column, as "Voltage - Rated" came into the BOM of the motor controller.
fn with_column(t: &str, name: &str, value: &str) -> String {
    t.lines().enumerate().map(|(i, l)| format!("{l},{}\n", if i == 0 { name } else { value })).collect()
}

#[test]
fn a_bom_is_answered_by_designator_first_and_by_row_below() {
    let w = again(&csv(BOARD, &with_column(BOARD_48, "Voltage - Rated", "50V")), |c| c.key = Some(vec![1]));
    let (head, below) = sum(&w).lines();
    assert_eq!(head, "By designator: 8 changed, 1 added, 1 removed.");
    assert_eq!(below, "By row: 2 rows added, 4 rows removed. Column added: Voltage - Rated.");
    // The page, the workbook and the terminal have both in this order.
    assert!(words(&w).starts_with(&format!("{head} {below}\n")) && report(&w, "").summary == format!("{head} {below}"));
    // A screw has no designator. It must not be missing from the answer above.
    let w = again(&csv(BOARD, &format!("{BOARD}4,,Screw M3,,ISO4762\n")), |c| c.key = Some(vec![4]));
    assert_eq!(sum(&w).lines().0, "By designator: 0 changed, 0 added, 0 removed. Rows without a designator: 0 changed, 1 added, 0 removed.");
    // Neither must another quantity of the same designators.
    let w = again(&csv(BOARD, &BOARD.replace("\n2,\"R1", "\n3,\"R1")), |c| c.key = Some(vec![4]));
    assert_eq!(sum(&w).lines().0, "By designator: 0 changed, 0 added, 0 removed. Quantity changed in 1 row with the same designators.");
    assert_eq!(sum(&w).lines().1, "By row: 1 cell changed in 1 row.");
    // A part in two rows could not be followed, and the answer says so.
    let w = csv(BOARD, &BOARD_48.replace("\"R1, R2\"", "\"R1, R2, R6\""));
    assert!(sum(&w).lines().0.contains(" removed, not all checked."), "{}", sum(&w).line());
}

#[test]
fn columns_are_counted_and_named_by_what_became_of_them() {
    let w = csv("Tag,Maker,Range,Old\nA1,Foo,1,x\nA2,Bar,2,y\nA3,Baz,3,z\n", "Tag,Maker,Range,Area,Zone\nA1,Foo,1,7,k\nA2,Bar,2,8,l\nA3,Baz,3,9,m\n");
    let s = sum(&w);
    assert_eq!(s.lines(), ("Columns added: Area and Zone. Column removed: Old.".to_string(), String::new()));
    assert_eq!((s.exit_code(), s.short()), (1, ("differs".to_string(), false)));
    let w = csv("Tag,Serial number\nA1,S-101\nA2,S-102\nA3,S-103\n", "Tag,Serial\nA1,S-101\nA2,S-102\nA3,S-103\n");
    assert_eq!(sum(&w).line(), "Column renamed: Serial number to Serial.");
    // Headers as they come: many, with a comma, and a whole sentence.
    let more = |v: &[&str]| { let head = v.iter().map(|n| format!(",\"{n}\"")).collect::<String>(); csv("Tag,Serial\nA1,S-101\nA2,S-102\n", &format!("Tag,Serial{head}\nA1,S-101{0}\nA2,S-102{0}\n", ",q".repeat(v.len()))) };
    assert_eq!(sum(&more(&["Range, low", "Results may vary. For workloads and configurations visit our page"])).line(), "Columns added: \"Range, low\" and \"Results may vary. For workloads and conf…\".");
    assert_eq!(sum(&more(&["C1", "C2", "C3", "C4", "C5", "C6"])).line(), "Columns added: C1, C2, C3, C4 and 2 more columns.");
}

#[test]
fn what_was_not_checked_is_counted_for_each_file_with_its_columns() {
    // A row without a key and 26 formulas without a result in each file, and one change.
    let sheet = |q: &str, more: &str| xlsx(&[("Bill of materials", "", &format!("<sheetData><row r=\"1\"><c r=\"A1\" t=\"str\"><v>Part number</v></c><c r=\"B1\" t=\"str\"><v>Qty</v></c><c r=\"C1\" t=\"str\"><v>Total</v></c><c r=\"D1\" t=\"str\"><v>Unit price</v></c></row>{}<row r=\"28\"><c r=\"B28\"><v>77</v></c><c r=\"D28\"><v>{q}</v></c></row>{more}</sheetData>", (2..28).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"str\"><v>E{r}</v></c><c r=\"B{r}\"><v>{}</v></c><c r=\"{1}{r}\"><f>B{r}*2</f></c></row>", if r == 9 { q.to_string() } else { r.to_string() }, if r < 15 { "C" } else { "D" })).collect::<String>())), ("Notes", "", &rows(&[&["Tag", "Text"], &["N1", "a"], &["N2", "b"]]))], "");
    let w = work(&sheet("500", ""), &sheet("600", ""));
    let one_sheet = sum_of(w.pairs[0].found.as_ref().unwrap());
    assert_eq!(one_sheet.line(), "1 cell changed in 1 row. Not checked: 1 row in each file, and 26 cells in Total and Unit price.");
    // The line over everything has the same counts, and the list of sheets says it too, though something differs.
    assert_eq!(sum(&w).line(), one_sheet.line());
    assert_eq!(one_sheet.short(), ("1 row differs, not all checked".to_string(), true));
    let r = report(&w, "");
    assert!(r.not_read.iter().any(|n| n == "Bill of materials: 1 row in each file: the key is duplicated, empty or unreadable.") && r.not_read.iter().any(|n| n == "Bill of materials: 26 cells in Total and Unit price. The reason is given for each."), "{:#?}", r.not_read);
    // Another number of them in each file.
    let w = work(&sheet("500", ""), &sheet("600", "<row r=\"29\"><c r=\"B29\"><v>78</v></c></row>"));
    assert!(sum(&w).line().contains("Not checked: 1 row in the old file and 2 in the new file, and 26 cells in Total and Unit price."), "{}", sum(&w).line());
}

#[test]
fn a_sheet_with_another_formula_was_compared_completely() {
    let sheet = |n: u32| xlsx(&[("S", "", &format!("<sheetData><row r=\"1\"><c r=\"A1\" t=\"str\"><v>Part number</v></c><c r=\"B1\" t=\"str\"><v>Price</v></c></row>{}</sheetData>", (2..6).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"str\"><v>P{r}</v></c><c r=\"B{r}\"><f>{r}+{}</f><v>{}</v></c></row>", if r < 2 + n { "1+0" } else { "1" }, r + 1)).collect::<String>()))], "");
    let says = |n: u32| sum_of(one(&work(&sheet(0), &sheet(n)))).short();
    assert_eq!(says(0), ("no difference".to_string(), false));
    assert_eq!(says(1), ("formula changed".to_string(), true));
    assert_eq!(says(2), ("formulas changed".to_string(), true));
}

#[test]
fn each_column_of_a_part_has_its_name_and_both_values_whole() {
    let long = "GRM21BR61H475KE51L-".repeat(8);
    let w = again(&csv(BOARD, &BOARD_48.replace("GRM21B", &long)), |c| c.key = Some(vec![1]));
    let pages = w.pages(w.pairs[0].at);
    let t = parts(pages, one(&w)).into_iter().find(|t| t.names.len() == 7).unwrap();
    let says = |l: &entropy::lists_out::Line| [0, 1].map(|s| l.of(s).map(|(n, v)| format!("{n}: {v}")).unwrap());
    assert_eq!(t.lines.iter().map(says).collect::<Vec<_>>(), [["Description: CAP CER 35V".to_string(), "Description: CAP CER 50V".into()], ["LibRef: GRM219".into(), format!("LibRef: {long}")]]);
    assert_eq!(t.text(1), format!("Description: CAP CER 50V; LibRef: {long}"));
    // A new part has no old value, and an empty cell says that it is empty.
    let new = parts(pages, one(&w)).into_iter().find(|t| t.what == "added").unwrap();
    assert!(new.lines.iter().all(|l| l.of(0).is_none() && l.of(1).is_some()), "{new:#?}");
    let t = words(&w);
    assert!(t.contains("] R6: Description: RES 10K changed to RES 18K; Comment: 10K changed to 18k; LibRef: RC-10K changed to RC-18K (row 3"), "{t}");
}

#[test]
fn many_designators_are_shortened_and_never_into_a_wrong_run() {
    let run = |p: &str, v: &[u32]| v.iter().map(|n| format!("{p}{n}")).collect::<Vec<_>>();
    let all: Vec<u32> = (1..=28).collect();
    assert_eq!(few(&run("Q", &all)), "Q1 to Q28 (28)");
    assert_eq!(few(&run("C", &[6, 7, 8, 9, 10, 22, 25, 28, 30])), "C6, C7, C8, C9, C10, C22 and 3 more");
    assert_eq!(few(&run("C", &[6, 7, 9])), "C6, C7, C9");
    // One is missing in the middle, one is written twice, and one is of another kind.
    let without: Vec<u32> = all.iter().copied().filter(|n| *n != 14).collect();
    assert_eq!(few(&run("Q", &without)), "Q1, Q2, Q3, Q4, Q5, Q6 and 21 more");
    let mut odd = run("Q", &all);
    odd[20] = "U21".into();
    assert!(few(&odd).ends_with(" and 22 more"));
    odd[20] = "Q021".into();
    assert!(few(&odd).ends_with(" and 22 more"));
    assert_eq!(few(&(1..=12).map(|n| format!("R{n:02}")).collect::<Vec<_>>()), "R01 to R12 (12)");
    assert_eq!(few(&(1..=9).map(|n| format!("U{n}A")).collect::<Vec<_>>()), "U1A, U2A, U3A, U4A, U5A, U6A and 3 more");
}

#[test]
fn a_range_of_designators_counts_only_when_it_is_sure() {
    let list = |q: &str, d: &str| format!("Qty,Reference,Value\n{q},{d},10k\n2,\"R1 R2\",1k\n1,C1,1u\n2,C2;C3,2u\n");
    // Four parts, by their number or written out: the same four.
    for (q, d) in [("4", "R12-R15"), ("4", "R12-15"), ("", "R12-R15")] {
        let w = csv(&list("4", "\"R12, R13, R14, R15\""), &list(q, d));
        assert!(parts_told(&w).iter().all(|l| l.contains("another row")), "{q} {d}: {:#?}", parts_told(&w));
        assert!(report(&w, "").summary.contains("By designator: 0 changed, 0 added, 0 removed"), "{}", report(&w, "").summary);
    }
    // One thing that is called so.
    let w = csv(&list("1", "J1-2"), &list("1", "J1-3"));
    assert!(parts_told(&w).iter().any(|l| l.contains("added") && l.contains("J1-3")) && parts_told(&w).len() == 2, "{:#?}", parts_told(&w));
    // Three of four, or nothing said of a short form: both readings are told, and none is taken.
    for (q, d) in [("3", "R12-R15"), ("", "J1-2")] {
        let w = csv(&list("4", "\"R12, R13, R14, R15\""), &list(q, d));
        assert!(parts_told(&w).iter().any(|l| l.contains("not checked") && l.contains(d)), "{q} {d}: {:#?}", parts_told(&w));
    }
}

#[test]
fn designators_are_held_against_the_quantity_and_stand_only_once() {
    let w = csv(BOARD, &BOARD_48.replace("4,\"R6", "3,\"R6"));
    assert!(words(&w).contains("Row 3 of the new list: quantity is 3, but 4 designators are listed."), "{}", words(&w));
    // For ten boards the quantity is ten times as many, in every row: no mistake.
    let ten = BOARD.replace("\n7,", "\n70,").replace("\n1,", "\n10,").replace("\n3,", "\n30,").replace("\n2,", "\n20,");
    let w = csv(BOARD, &ten);
    assert!(!words(&w).contains(", but ") && words(&w).contains("the quantity is 10 times"), "{}", words(&w));
    // Where nothing differs, a name that stands twice in both lists leaves nothing open.
    let odd = format!("{BOARD}1,Ref**,Logo,,\n1,Ref**,Logo,,\n");
    let w = csv(&odd, &odd);
    assert!(passes(&w) && report(&w, "").not_read.is_empty() && parts_told(&w).is_empty(), "{}", words(&w));
    // R6 stands in two rows: which of them it is, nobody can say.
    let w = csv(BOARD, &BOARD_48.replace("\"R1, R2\"", "\"R1, R2, R6\""));
    assert!(parts_told(&w).iter().any(|l| l.contains("not checked") && l.contains("R6")), "{:#?}", parts_told(&w));
    assert!(!parts_told(&w).iter().any(|l| l.contains("changed] R6")), "{:#?}", parts_told(&w));
}

#[test]
fn no_other_list_is_taken_for_one_of_designators() {
    for (head, cells) in [("Reference", ["DIN 933", "ISO 4762, A2", "DIN 125"]), ("Pins", ["A1, A2", "B1, B2", "C3"]), ("Cables", ["W1, W2", "W3", "W4"]), ("Designator", ["R1", "R2", "R3"]), ("Reference", ["EN 1, EN 2", "see note", "page 12"]), ("Designators", ["X1, X2", "X1, X2, X3", "X3, W1"])] {
        let list = |q: i32| format!("{head},Qty,Maker\n\"{}\",{q},Foo\n\"{}\",2,Bar\n\"{}\",3,Baz\n", cells[0], cells[1], cells[2]);
        let w = csv(&list(1), &list(5));
        assert!(parts_told(&w).is_empty() && !report(&w, "").summary.contains("By designator"), "{head}: {}", words(&w));
    }
}

#[test]
fn the_same_formula_without_a_result_is_one_line_for_each_column() {
    let sheet = |first: &str| xlsx(&[("S", "", &format!("<sheetData><row><c t=\"str\"><v>Part number</v></c><c t=\"str\"><v>Qty</v></c><c t=\"str\"><v>Total</v></c></row>{first}{}</sheetData>", (0..26).map(|i| { let r = i + 2 + usize::from(!first.is_empty()); format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"str\"><v>E{i}</v></c><c r=\"B{r}\"><v>{i}</v></c><c r=\"C{r}\"><f>B{r}*2</f></c></row>") }).collect::<String>()))], "");
    // Also when a row was put in above, and every formula moved down.
    for b in [sheet(""), sheet("<row r=\"2\"><c r=\"A2\" t=\"str\"><v>NEW</v></c><c r=\"B2\"><v>1</v></c></row>")] {
        let w = work(&sheet(""), &b);
        let t = words(&w);
        let lines: Vec<&str> = t.lines().filter(|l| l.contains("no usable saved result for it")).collect();
        assert!(lines.len() == 1 && lines[0].contains("Total: 26 cells, such as E0, E1 and E2"), "{t}");
        // Nothing is passed over: all 26 are open, for the headline and for a program.
        assert_eq!((sum(&w).open_cells, json(&w)["sheets"][0]["not_checked"].as_array().unwrap().len()), (26, 26));
        assert!(!passes(&w));
        let r = report(&w, "");
        assert_eq!(page::page(&r).matches("no usable saved result for it").count(), 1);
        let b = Book::read("out", &book::book(&r).unwrap()).unwrap();
        let rows: usize = b.pages.iter().filter(|p| p.name != "About").map(|p| p.rows.iter().filter(|r| r.cells.iter().any(|c| c.1.to_string().contains("no usable saved result for it"))).count()).sum();
        assert_eq!(rows, 1);
    }
}

#[test]
fn sheets_that_differ_stand_first_and_the_others_in_one_line() {
    let sheet = |q: &str| rows(&[&["Part number", "Qty"], &["A1", q], &["A2", "n:2"], &["DNP", "n:3"], &["DNP", "n:3"]]);
    let names: Vec<String> = (1..=20).map(|i| format!("S{i}")).collect();
    let book = |other: &[(usize, &str)]| xlsx(&names.iter().enumerate().map(|(i, n)| (n.as_str(), "", sheet(other.iter().find(|o| o.0 == i + 1).map_or("n:1", |o| o.1)))).collect::<Vec<_>>().iter().map(|(a, b, c)| (*a, *b, c.as_str())).collect::<Vec<_>>(), "");
    // S7 and S15 changed. In S3 a formula has no result: nothing differs there, and not all was checked.
    let w = work(&book(&[(3, "f:")]), &book(&[(3, "f:"), (7, "n:9"), (15, "n:8")]));
    let t = words(&w);
    let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}: {t}"));
    assert!(at("\nS7: 1 cell changed") < at("\nS15: 1 cell changed") && at("\nS15:") < at("\nS3: No difference was found in what was compared."), "{t}");
    let last = t.lines().find(|l| l.starts_with("17 sheets were compared completely and have no differences: ")).unwrap_or_else(|| panic!("{t}"));
    assert!(last.ends_with("S1, S2, S4, S5, S6, S8, S9, S10, S11, S12, S13, S14, S16, S17, S18, S19, S20."), "{last}");
    assert!(at("17 sheets were") > at("\nS3:"));
    // Their notes are in the workbook, and not between the changes.
    assert_eq!(t.matches("compared as groups").count(), 3, "{t}");
    let p = page::page(&report(&w, ""));
    assert!(p.matches("compared as groups").count() == 3 && p.contains("17 sheets were compared completely") && p.find("S15").unwrap() < p.find("17 sheets were").unwrap());
    let b = Book::read("out", &book::book(&report(&w, "")).unwrap()).unwrap();
    let quiet = b.pages.iter().find(|p| p.name == "Sheets without differences").unwrap();
    assert!(quiet.rows.len() == 18 && quiet.rows[1].cells.iter().any(|c| c.1.to_string().contains("compared as groups")));
    // One pair of sheets is told as before.
    assert!(!words(&csv(OLD, OLD)).contains("compared completely"));
}

/// Writes what tools/check/lists.py holds against its own sums, without building the whole program: for each folder in
/// ENTROPY_PAIRS with old.* and new.* in it the answer, the page and the workbook.
#[test]
#[ignore = "needs ENTROPY_PAIRS, a folder of tools/check/lists.py"]
fn the_pairs_of_the_check() {
    let dir = std::env::var_os("ENTROPY_PAIRS").expect("ENTROPY_PAIRS is a folder");
    for d in std::fs::read_dir(dir).unwrap().flatten().map(|d| d.path()) {
        let find = |n: &str| std::fs::read_dir(&d).ok()?.flatten().map(|f| f.path()).find(|f| f.file_stem().is_some_and(|s| s == n));
        let (Some(a), Some(b)) = (find("old"), find("new")) else { continue };
        let t = std::time::Instant::now();
        let w = Work::new([a, b].map(|f| Arc::new(Book::open(&f).unwrap())));
        println!("{}: {:?}. {}", d.display(), t.elapsed(), sum(&w).line());
        let r = report(&w, "");
        std::fs::write(d.join("entropy.json"), json(&w).to_string()).unwrap();
        std::fs::write(d.join("entropy.xlsx"), book::book(&r).unwrap()).unwrap();
        std::fs::write(d.join("entropy.html"), page::page(&r)).unwrap();
    }
}

/// 200,000 rows with 10 columns. Not a limit of time, which other work on the computer would cross: it prints it.
#[test]
#[ignore = "half a minute; run it alone, with --release"]
fn a_long_list() {
    let list = |new: bool| (0..200_000u32).filter(|i| !(new && i % 50_000 == 7)).fold("Tag,Cabinet,Signal,Unit,Low,High,Address,Wire,Note,Rev\n".to_string(), |a, i| a + &format!("T{i:06},K{},S{},V,{},{},%I{}.{},W{i},note {},{}\n", i % 90, i % 977, i % 10, if new && i % 1000 == 3 { -1 } else { (i % 100) as i32 }, i / 8, i % 8, i % 13, i % 3));
    let (a, b) = (list(false), list(true));
    let t = std::time::Instant::now();
    let w = csv(&a, &b);
    println!("read and compared in {:?}: {}", t.elapsed(), sum(&w).line());
    assert_eq!((key_is(&w), sum(&w).cells, sum(&w).removed, sum(&w).open_rows), (vec!["Tag"], 200, 4, [0, 0]));
}

#[test]
fn a_column_that_was_left_out_is_not_called_a_file_that_was_not_read() {
    // The quantity: two equal lists have Item as their key, and a key is always compared.
    let w = again(&csv(OLD, OLD), |c| _ = c.modes.insert(3, Mode::Out));
    let open = report(&w, "").not_checked();
    assert!(open.iter().any(|o| o.kind == "Not read or compared" && o.what == "Columns excluded by the user") && open.iter().all(|o| o.kind != "File not read"), "{open:#?}");
}
