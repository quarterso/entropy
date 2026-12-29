//! A sheet of Excel is read as a person sees it there, and as its CSV is read: percentages, a row of units, hidden rows, a sheet with a
//! chart. Findings of 25 December.

use std::io::{Cursor, Write};
use std::sync::Arc;

use entropy::groups;
use entropy::lists::{Say, Work, table};
use entropy::lists_out::sum;
use entropy::rules::{self, Finding, Rules};
use entropy::sheet::{Column, Sheet};
use entropy::workbook::{Book, Page, Row, Value};

fn words(s: &str) -> Value {
    Value::Text(s.into())
}

/// A sheet of these rows, the first in row 1. An empty text is an empty cell, which the reader of workbooks leaves out.
fn page(rows: Vec<Vec<Value>>) -> Page {
    let row = |(i, cells): (usize, Vec<Value>)| Row { at: i as u32 + 1, hidden: false, formulas: vec![], cells: cells.into_iter().enumerate().filter(|(_, v)| *v != words("")).map(|(k, v)| (k as u16, v)).collect() };
    Page { rows: rows.into_iter().enumerate().map(row).collect(), ..Page::default() }
}

/// A column of samples S1, S2 and so on, and beside it the column with this heading and these cells.
fn samples(heading: &str, cells: Vec<Value>) -> Sheet {
    let mut rows = vec![vec![words("Sample"), words(heading)]];
    rows.extend(cells.into_iter().enumerate().map(|(i, v)| vec![words(&format!("S{}", i + 1)), v]));
    table(&page(rows))
}

fn held(s: &Sheet, column: &str, rule: &str) -> Vec<Finding> {
    let r = Rules::read(&format!("[[table]]\nfiles = \"*\"\n[table.column.{column}]\n{rule}\n")).unwrap();
    rules::check(&r.tables[0], s)
}

/// The finding of the limit alone, without the one that the column contains numbers.
fn limit(s: &Sheet, column: &str, rule: &str) -> Finding {
    let mut f: Vec<Finding> = held(s, column, rule).into_iter().filter(|f| f.rule != format!("{column} contains numbers")).collect();
    assert_eq!(f.len(), 1, "{f:?}");
    f.remove(0)
}

fn column<'a>(s: &'a Sheet, name: &str) -> &'a Column {
    s.columns.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no {name}"))
}

fn has_note(s: &Sheet, part: &str) -> bool {
    s.notes.iter().any(|n| n.contains(part))
}

/// A workbook of one sheet named Data, with this XML in it, and of the chart sheets with these names. Style 1 is 0.00%, style 2 is 0.0%.
fn xlsx(data: &str, charts: &[&str]) -> Vec<u8> {
    let rels = |b: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let mut put = |n: &str, t: String| {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    };
    let sheets: String = charts.iter().enumerate().map(|(i, n)| format!("<sheet name=\"{n}\" sheetId=\"{}\" r:id=\"c{i}\"/>", i + 2)).collect();
    let targets: String = (0..charts.len()).map(|i| format!("<Relationship Id=\"c{i}\" Type=\"http://x/chartsheet\" Target=\"chartsheets/sheet{i}.xml\"/>")).collect();
    put("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>".into()));
    put("xl/workbook.xml", format!("<workbook xmlns:r=\"r\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"d\"/>{sheets}</sheets></workbook>"));
    put("xl/_rels/workbook.xml.rels", rels(format!("<Relationship Id=\"d\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/>{targets}<Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"styles.xml\"/>")));
    put("xl/styles.xml", "<styleSheet><numFmts><numFmt numFmtId=\"170\" formatCode=\"0.0%\"/></numFmts><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"10\"/><xf numFmtId=\"170\"/></cellXfs></styleSheet>".into());
    put("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{data}</sheetData></worksheet>"));
    for i in 0..charts.len() {
        put(&format!("xl/chartsheets/sheet{i}.xml"), "<chartsheet/>".into());
    }
    z.finish().unwrap().into_inner()
}

fn moisture(heading: &str) -> String {
    let text = |at: &str, s: &str| format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{s}</t></is></c>");
    let head = format!("<row r=\"1\">{}{}</row>", text("A1", "Sample"), text("B1", heading));
    head + &[(2, 1, "0.045"), (3, 2, "0.06"), (4, 1, "0.048")].iter().map(|(r, style, v)| format!("<row r=\"{r}\">{}<c r=\"B{r}\" s=\"{style}\"><v>{v}</v></c></row>", text(&format!("A{r}"), &format!("S{r}")))).collect::<String>()
}

// ---------- percentages

/// 6.00% is over a limit of 5 under the heading Moisture (%). It passed: the cell holds 0.06.
#[test]
fn a_percentage_over_its_limit_does_not_pass() {
    let b = Book::read("lot.xlsx", &xlsx(&moisture("Moisture (%)"), &[])).unwrap();
    assert_eq!(b.pages[0].rows[2].cell(1), &Value::Percent(0.06));
    let s = table(&b.pages[0]);
    let c = column(&s, "Moisture");
    assert_eq!((c.unit.as_str(), c.numbers().unwrap()), ("%", &[4.5, 6., 4.8][..]));
    assert_eq!(s.heading(c), "Moisture (%)");
    let f = limit(&s, "Moisture", "most = 5");
    assert!(!f.holds && !f.not_checked && f.rows == [1], "{f:?}");
    assert!(held(&s, "Moisture", "most = 6").iter().all(|f| f.holds));
    // The heading says %, so there is nothing to explain.
    assert!(!has_note(&s, "percentages") && s.doubts.is_empty(), "{:?}", s.notes);
}

/// The heading does not say %. The numbers are shown in %, and a limit without a unit may be 0.05 or 5.
#[test]
fn percentages_without_a_unit_in_the_heading_are_in_percent_and_a_bare_limit_is_not_checked() {
    let s = samples("Yield", [0.85, 0.96, 0.97].map(Value::Percent).to_vec());
    let c = column(&s, "Yield");
    assert_eq!((c.unit.as_str(), c.numbers().unwrap(), s.heading(c)), ("%", &[85., 96., 97.][..], "Yield (%)".to_string()));
    assert!(s.percent_by_cells(c) && has_note(&s, "Yield: the cells are percentages and the heading does not say so."), "{:?}", s.notes);
    // 85 is over 0.9, so this must never be a pass.
    for rule in ["least = 0.9", "least = 90"] {
        let f = limit(&s, "Yield", rule);
        assert!(f.not_checked && !f.holds && f.detail.contains("unit = \"%\""), "{f:?}");
    }
    let f = held(&s, "Yield", "least = 90\nunit = \"%\"");
    let least = f.iter().find(|f| f.rule.contains("90")).unwrap();
    assert!(!least.holds && !least.not_checked && least.rows == [0], "{f:?}");
    assert!(held(&s, "Yield", "least = 80\nunit = \"%\"").iter().all(|f| f.holds));
    // A rule that asks for no size is as before.
    assert!(held(&s, "Yield", "empty = 0").iter().all(|f| f.holds));
}

/// The limits that capability, the study and the histogram take from checks.toml go through the same question.
#[test]
fn the_limits_for_a_study_are_not_taken_without_a_unit() {
    let d = std::env::temp_dir().join(format!("entropy-shown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("y.xlsx");
    let s = samples("Yield", [0.85, 0.96, 0.97].map(Value::Percent).to_vec());
    let limits = |rule: &str| {
        std::fs::write(d.join("checks.toml"), format!("[[table]]\nfiles = \"*\"\n[table.column.Yield]\n{rule}\n")).unwrap();
        rules::limits(Some(&f), &s, column(&s, "Yield"), None, None).map(|l| (l.0, l.1))
    };
    assert!(limits("least = 0.9").unwrap_err().contains("whether 5 % is 5 or 0.05"));
    assert_eq!(limits("least = 90\nunit = \"%\""), Ok((Some(90.), None)));
    let _ = std::fs::remove_dir_all(&d);
}

/// A few cells with the sign and the others without: some of the numbers are a hundred times too small, and nobody can say which.
#[test]
fn a_column_with_only_some_percentages_is_not_judged() {
    for heading in ["Yield", "Yield (%)"] {
        let mut cells: Vec<Value> = (0..27).map(|i| Value::Number(90. + f64::from(i) * 0.1)).collect();
        cells.extend([0.91, 0.92, 0.93].map(Value::Percent));
        let s = samples(heading, cells);
        let c = column(&s, "Yield");
        assert_eq!((c.numbers().unwrap()[0], c.numbers().unwrap()[29]), (90., 0.93), "the numbers are left as the file has them");
        let why = s.doubt_words(&["Yield"]).unwrap();
        assert!(why.starts_with("Yield: 3 of its numbers are percentages") && why.contains("27 have no %") && why.contains("nothing was judged"), "{why}");
        assert!(has_note(&s, "3 of its numbers are percentages"));
        for rule in ["most = 100", "least = 50", "most = 100\nunit = \"%\""] {
            let f = held(&s, "Yield", rule);
            assert!(f.iter().any(|f| f.not_checked) && f.iter().filter(|f| f.rule.contains("100") || f.rule.contains("50")).all(|f| !f.holds), "{rule}: {f:?}");
        }
    }
}

/// A percentage under mm is one or the other.
#[test]
fn percentages_under_another_unit_are_not_judged() {
    let s = samples("Gap (mm)", [0.05, 0.06, 0.07].map(Value::Percent).to_vec());
    assert_eq!((column(&s, "Gap").unit.as_str(), column(&s, "Gap").numbers().unwrap()), ("mm", &[0.05, 0.06, 0.07][..]));
    assert!(s.doubt_words(&["Gap"]).is_some_and(|w| w.contains("the heading gives the unit mm")));
    let f = limit(&s, "Gap", "most = 1");
    assert!(!f.holds && f.not_checked, "{f:?}");
}

/// Empty cells and words beside percentages change nothing: they are counted as in any other column.
#[test]
fn an_empty_cell_among_percentages_is_an_empty_cell() {
    let s = samples("Yield (%)", vec![Value::Percent(0.9), words(""), words("n/a"), Value::Percent(0.07), Value::Percent(0.29)]);
    let c = column(&s, "Yield");
    let v = c.numbers().unwrap();
    assert!(v[0] == 90. && v[1].is_nan() && v[2].is_nan() && v[3] == 7. && v[4] == 29. && s.doubts.is_empty(), "{v:?}");
}

/// In the comparison of two lists a percentage is its number, whether it is typed or formatted: 4.5% is 0.045, and never 4.5.
#[test]
fn a_comparison_holds_a_percentage_by_its_number() {
    let new = Arc::new(Book::read("new.xlsx", &xlsx(&moisture("Moisture"), &[])).unwrap());
    let work = |cells: [&str; 3]| {
        let text = format!("Sample,Moisture\nS2,{}\nS3,{}\nS4,{}\n", cells[0], cells[1], cells[2]);
        let w = Work::new([Arc::new(Book::read("old.csv", text.as_bytes()).unwrap()), new.clone()]);
        // The samples are the key, also with this few rows.
        let mut ch = w.pairs[0].choice.clone();
        ch.key = Some(vec![0]);
        Work { books: w.books.clone(), pairs: vec![w.run(w.pairs[0].at, ch)] }
    };
    let cells = |w: &Work| { let f = w.pairs[0].found.as_ref().unwrap(); (f.changed.len(), f.open.len()) };
    let w = work(["4.5%", "6%", "4.8%"]);
    assert_eq!(cells(&w), (0, 0));
    let w = work(["0.045", "0.06", "0.048"]);
    assert_eq!(cells(&w), (0, 0));
    assert!(w.pairs[0].found.as_ref().unwrap().equal.iter().all(|c| c.say == Say::AsNumber));
    let w = work(["4.5%", "7%", "4.8%"]);
    assert_eq!((cells(&w), sum(&w).cells), ((1, 0), 1));
    let w = work(["4.5", "6", "4.8"]);
    assert_eq!(cells(&w).0, 3, "4.5 is a hundred times 4.5%");
    // A workbook against itself.
    let w = Work::new([new.clone(), new.clone()]);
    assert_eq!(cells(&w), (0, 0));
}

// ---------- two columns of one name

/// The second x of a sheet had the unit 2, because the list calls it "x (2)". It is x 2 now, as in the CSV of the sheet, and neither has a unit
/// that the file does not give. A name that stands twice cannot be asked for.
#[test]
fn two_columns_of_one_name_are_named_as_in_the_csv() {
    for (heads, units, want) in [
        (&["x", "x", "x"][..], &[][..], &["x|", "x 2|", "x 3|"][..]),
        (&["x (mm)", "x (mm)", "y"], &[], &["x|mm", "x 2|mm", "y|"]),
        (&["x (mm)", "x (in)", "x (mm) "], &[], &["x|mm", "x (in)|", "x 2|mm"]),
        // A heading of the file that looks like the number of a repeated one.
        (&["x", "x (2)", "y"], &[], &["x|", "x (2)|", "y|"]),
        (&["x", "x", "y"], &["mm", "mm", "s"], &["x|mm", "x 2|mm", "y|s"]),
        (&["x", "x", "y"], &["mm", "in", "s"], &["x (mm)|", "x (in)|", "y|s"]),
    ] {
        let mut rows: Vec<Vec<Value>> = vec![heads.iter().map(|h| words(h)).collect()];
        rows.extend((!units.is_empty()).then(|| units.iter().map(|u| words(u)).collect::<Vec<_>>()));
        rows.extend((0..12).map(|i| (0..heads.len()).map(|c| Value::Number(f64::from(i) + c as f64 * 100.)).collect()));
        let csv = rows.iter().map(|r| r.iter().map(Value::to_string).collect::<Vec<_>>().join(",") + "\n").collect::<String>();
        let named = |s: &Sheet| s.columns.iter().map(|c| format!("{}|{}", c.name, c.unit)).collect::<Vec<_>>();
        let (sheet, text) = (table(&page(rows)), Sheet::read(csv.as_bytes()).unwrap());
        assert_eq!(named(&sheet), want, "{heads:?} {units:?}");
        assert_eq!(named(&sheet), named(&text), "{heads:?} {units:?}: the CSV");
        assert_eq!(sheet.renamed, text.renamed, "{heads:?} {units:?}");
        for c in 0..heads.len() {
            assert_eq!(sheet.clash(c), text.clash(c), "{heads:?} {units:?}");
        }
    }
    let mut rows = vec![vec![words("n"), words("x"), words("x")]];
    rows.extend((1..13).map(|i| vec![Value::Number(f64::from(i)), Value::Number(5.), Value::Number(9.)]));
    let s = table(&page(rows));
    assert!(s.clash(2).is_some_and(|w| w.contains("a column x and a column x 2")), "{:?}", s.clash(2));
    let f = held(&s, "x", "most = 7");
    assert!(f.iter().any(|f| f.not_checked) && f.iter().all(|f| !f.holds), "nobody can say which x is meant: {f:?}");
}

/// Before and After stand over two columns each, in cells that are not merged. The names are the row under them, and were read as data.
#[test]
fn a_row_of_groups_over_the_names_is_not_the_names() {
    let named = |s: &Sheet| s.columns.iter().map(|c| format!("{}|{}", c.name, c.unit)).collect::<Vec<_>>();
    for (heads, units) in [(["D1", "D2", "D3", "D4"], false), (["x", "y", "x", "y"], false), (["D1", "D2", "D3", "D4"], true)] {
        let mut rows: Vec<Vec<Value>> = vec![["Before", "Before", "After", "After"].map(words).to_vec(), heads.map(words).to_vec()];
        rows.extend(units.then(|| ["V", "A", "V", "A"].map(words).to_vec()));
        rows.extend((0..12).map(|i| (0..4).map(|c| Value::Number(f64::from(i * 10 + c))).collect()));
        let (with, without) = (table(&page(rows.clone())), table(&page(rows[1..].to_vec())));
        assert_eq!((named(&with), with.rows), (named(&without), 12), "{heads:?} {units}");
        assert!(with.columns.iter().all(|c| c.numbers().is_some() && !c.name.starts_with("Column")), "{:?}", named(&with));
    }
    // Units right under a name that stands twice are still units.
    let mut rows: Vec<Vec<Value>> = vec![["Before", "Before", "After", "After"].map(words).to_vec(), ["V", "A", "V", "A"].map(words).to_vec()];
    rows.extend((0..12).map(|i| (0..4).map(|c| Value::Number(f64::from(i * 10 + c))).collect()));
    let s = table(&page(rows));
    assert_eq!((s.rows, s.unit_line), (12, Some(2)), "{:?}", named(&s));
}

// ---------- a row of units under the names

fn bores(units: &[&str]) -> Vec<Vec<Value>> {
    let mut rows = vec![vec![words("Sample"), words("Diameter")]];
    rows.extend((!units.is_empty()).then(|| units.iter().map(|u| words(u)).collect()));
    rows.extend((0..30).map(|i| vec![words(&format!("P{i}")), Value::Number(10. + f64::from(i) * 0.01)]));
    rows
}

/// The CSV of a sheet had 30 rows in mm, and the sheet itself 31 without a unit and one cell that is no number.
#[test]
fn a_row_of_units_in_a_sheet_is_read_as_in_its_csv() {
    let s = table(&page(bores(&["", "mm"])));
    let csv = bores(&["", "mm"]).iter().map(|r| r.iter().map(Value::to_string).collect::<Vec<_>>().join(",") + "\n").collect::<String>();
    let t = Sheet::read(csv.as_bytes()).unwrap();
    for (s, from) in [(&s, "sheet"), (&t, "CSV")] {
        let c = column(s, "Diameter");
        assert_eq!((s.rows, c.unit.as_str(), c.odd, s.unit_line), (30, "mm", 0, Some(2)), "{from}");
    }
    assert_eq!(column(&s, "Diameter").numbers(), column(&t, "Diameter").numbers());
    assert!(has_note(&s, "Row 2, right under the names, was taken as units"), "{:?}", s.notes);
    assert!(s.empty_lines.is_empty(), "the row of units is no empty row");
    assert!(held(&s, "Diameter", "kind = \"number\"\nmost = 10.5\nunit = \"mm\"").iter().all(|f| f.holds));
}

/// Only what is a row of units is one. A row of words, of values, or one that stands further down is data.
#[test]
fn a_row_that_is_no_row_of_units_stays_a_row() {
    for (under, rows) in [(vec![], 30), (vec!["mm", ""], 31), (vec!["", "n/a"], 31)] {
        let s = table(&page(bores(&under)));
        assert_eq!((s.rows, s.unit_line, column(&s, "Diameter").unit.as_str()), (rows, None, ""), "{under:?}");
    }
    // An empty row between the names and the units.
    let mut p = page(bores(&["", "mm"]));
    p.rows.iter_mut().skip(1).for_each(|r| r.at += 1);
    assert_eq!((table(&p).rows, table(&p).unit_line), (31, None));
}

/// A row of units is a row of both lists, so a change in it is a change. Without a key it cannot be held against the other one, and then
/// the lists are not called the same.
#[test]
fn the_comparison_keeps_the_row_of_units() {
    let text = |key: &str, u: &str| format!("Sample,Diameter\n{key},{u}\nP1,10\nP2,11\nP3,12\n");
    let work = |key: &str| Work::new([Arc::new(Book::read("old", text(key, "mm").as_bytes()).unwrap()), Arc::new(Book::read("new", text(key, "in").as_bytes()).unwrap())]);
    assert_eq!([sum(&work("unit")).exit_code(), sum(&work("")).exit_code()], [1, 5]);
}

// ---------- hidden rows, and what is missing from a workbook

#[test]
fn hidden_rows_are_counted_and_named() {
    let mut p = page(bores(&[]));
    assert!(!has_note(&table(&p), "hidden"));
    p.rows[4].hidden = true;
    assert!(has_note(&table(&p), "1 row is hidden in Excel (row 5). It is counted here."), "{:?}", table(&p).notes);
    p.rows[9].hidden = true;
    let s = table(&p);
    assert!(has_note(&s, "2 rows are hidden in Excel (row 5 and 10). They are counted here."), "{:?}", s.notes);
    assert_eq!((s.rows, column(&s, "Diameter").numbers().unwrap().len()), (30, 30));
    p.rows.iter_mut().skip(1).for_each(|r| r.hidden = true);
    assert!(has_note(&table(&p), "30 rows are hidden in Excel (row 2, 3, 4, 5 and 6 and others)."), "{:?}", table(&p).notes);
}

/// The window and the command line take what is missing from one place. A sheet with a chart is no table that was not read.
#[test]
fn what_is_missing_from_a_workbook_is_said_once_for_window_and_command_line() {
    let mut b = Book::read("lot.xlsx", &xlsx(&moisture("Moisture (%)"), &["Trend"])).unwrap();
    assert_eq!(b.missing.len(), 1, "{:?}", b.missing);
    let read = |b: &Book| {
        let mut s = table(&b.pages[0]);
        rules::say_missing(&mut s, b, &b.pages[0]);
        s
    };
    let s = read(&b);
    assert!(s.damage.is_empty() && s.gap_words(&["Moisture"]).is_none() && has_note(&s, "\"Trend\" is a chart or dialog sheet. It has no table."), "{:?} {:?}", s.damage, s.notes);
    b.missing.push("The file was not read to its end.".into());
    b.pages[0].unsaved = 2;
    let s = read(&b);
    assert_eq!(s.damage, ["The file was not read to its end.", "2 formulas have no usable saved result, so their cells were not read."]);
    assert!(held(&s, "Moisture", "most = 100").iter().any(|f| f.not_checked));
}

// ---------- groups

/// Lot B lost 5 of 20 readings to OVER, and the comparison said nothing of it.
#[test]
fn a_comparison_of_groups_says_which_readings_it_left_out() {
    let text = |lost: usize| (0..40).fold("lot,x\n".to_string(), |t, i| t + &if i < 20 { format!("A,{}\n", 10. + f64::from(i % 5) * 0.1) } else if i < 20 + lost as i32 { "B,OVER\n".to_string() } else { format!("B,{}\n", 12. + f64::from(i % 5) * 0.1) });
    let a = groups::of_sheet(&Sheet::read(text(5).as_bytes()).unwrap(), 0, 1).unwrap();
    assert_eq!(a.groups.iter().map(|g| g.count).collect::<Vec<_>>(), [20, 15]);
    assert_eq!(a.words.last().unwrap(), "Left out of B: 5 of 20 readings (not a number or empty).");
    // With nothing left out the words are those of the comparison alone.
    let s = Sheet::read(text(0).as_bytes()).unwrap();
    assert_eq!(groups::of_sheet(&s, 0, 1), groups::compare(&groups::split(&s, 0, 1)));
}

/// A group without any number is not among the groups, so it is named.
#[test]
fn a_group_that_lost_every_reading_is_named() {
    let s = Sheet::read(b"lot,x\nA,1\nA,2\nA,3\nB,4\nB,5\nB,6\nC,\nC,\n,7\n,\n").unwrap();
    let a = groups::of_sheet(&s, 0, 1).unwrap();
    assert_eq!((a.groups.len(), a.words.last().unwrap().as_str()), (2, "Left out of C: 2 of 2 readings (not a number or empty)."));
    let e = groups::of_sheet(&Sheet::read(b"lot,x\nA,1\nA,2\nA,3\nB,\nB,\n").unwrap(), 0, 1).unwrap_err();
    assert!(e.ends_with("Left out of B: 2 of 2 readings (not a number or empty)"), "{e}");
}

/// Rows in mm and rows in um under one heading: the difference between two such groups is one of units.
#[test]
fn groups_with_readings_in_two_units_are_not_compared() {
    let rows = |second: &str| (0..10).fold("n,lot,x,unit\n".to_string(), |t, i| t + &if i < 5 { format!("{i},A,{},mm\n", 10 + i) } else { format!("{i},B,{},{second}\n", 10 + i) });
    let e = groups::of_sheet(&Sheet::read(rows("um").as_bytes()).unwrap(), 1, 2).unwrap_err();
    assert!(e.starts_with("Not checked: ") && e.contains("um"), "{e}");
    assert!(groups::of_sheet(&Sheet::read(rows("mm").as_bytes()).unwrap(), 1, 2).is_ok());
}

/// A table that was not read whole, or whose numbers are in doubt, gives no comparison, as it gives no capability.
#[test]
fn a_table_that_may_not_be_whole_gives_no_comparison() {
    let s = Sheet::read(b"lot,x\nA,1\nA,2\nA,3\nB,4\nB,5\nB,12").unwrap();
    assert!(groups::of_sheet(&s, 0, 1).unwrap_err().contains("no line end"));
    let mut cells: Vec<Value> = [0.1, 0.2, 0.3].map(Value::Percent).to_vec();
    cells.extend([10., 11., 12.].map(Value::Number));
    let s = samples("Yield", cells);
    assert!(groups::of_sheet(&s, 0, 1).unwrap_err().contains("percentages"));
}
