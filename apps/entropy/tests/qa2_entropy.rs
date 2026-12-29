//! Second hostile review, 24 December 2026: inputs that gave a wrong answer without a word. Every expected value is worked by hand.

use entropy::rules::{self, Rules};
use entropy::sheet::Sheet;

fn sheet(t: &str) -> Sheet {
    Sheet::read(t.as_bytes()).unwrap()
}

/// Three rows as `%4.1f %4.1f` writes them. The spaces before 9.0 and 8.5 made a column of their own, so the first column was
/// 10.0 alone and the other values stood one column too far to the right.
#[test]
fn numbers_of_a_fixed_width_stay_in_their_columns() {
    for text in ["10.0  5.0\n 9.0 10.0\n 8.5 11.0\n", "   t    v\n10.0  5.0\n 9.0 10.0\n 8.5 11.0\n"] {
        let s = sheet(text);
        assert_eq!((s.rows, s.columns.len(), s.skipped), (3, 2, 0), "{s:?}");
        assert_eq!(s.columns[0].numbers().unwrap(), [10., 9., 8.5]);
        assert_eq!(s.columns[1].numbers().unwrap(), [5., 10., 11.]);
    }
}

/// Four rows half a second apart, with the milliseconds behind a colon. They were read as 0, 0, 1 and 1 s. What the last part is
/// cannot be told from the file, so the cells stay the words that they are.
#[test]
fn a_time_with_a_fourth_part_is_not_cut_to_the_second() {
    let s = sheet("time,v\n2026-12-14 10:20:30:000,1\n2026-12-14 10:20:30:500,2\n2026-12-14 10:20:31:000,3\n2026-12-14 10:20:31:500,4\n");
    assert!(!s.columns[0].dates && s.columns[0].numbers().is_none(), "{s:?}");
    assert_eq!(s.columns[0].text(1), "2026-12-14 10:20:30:500");
    // Three parts are a time as before.
    assert_eq!(sheet("time,v\n2026-12-14 10:20:30.5,1\n2026-12-14 10:20:31,2\n").columns[0].numbers().unwrap(), [0., 0.5]);
}

/// The first two points are beyond 2 sigma on one side, which is two of any three that hold them. The rule was only asked from the
/// third point on, and only where that point itself is out, so a process that began off centre broke no rule.
#[test]
fn a_run_rule_holds_from_the_first_points() {
    use entropy::control::rules_at;
    assert_eq!(rules_at(&[2.5, 2.5, 0., 0.]), [vec![], vec![2], vec![], vec![]]);
    assert_eq!(rules_at(&[-1.5, -1.5, -1.5, -1.5, 0.]), [vec![], vec![], vec![], vec![3], vec![]]);
    assert!(rules_at(&[2.5, -2.5, 0.]).iter().all(Vec::is_empty));
}

/// Ten subgroups of three equal readings, 0.1 to 0.103. Nothing varies within a subgroup, so there is no Cpk. Rounding gave a spread
/// of about 1E-17 and a Cpk of about 1E15.
#[test]
fn equal_readings_in_every_subgroup_have_no_spread_within() {
    let v: Vec<f64> = (0..30).map(|i| 0.1 + f64::from(i / 3 % 4) * 0.001).collect();
    let g: Vec<u32> = (0..30).map(|i| i / 3 + 1).collect();
    let c = entropy::capability::capability(&v, Some(&g), Some(0.), Some(1.)).unwrap();
    assert_eq!((c.within, c.cpk), (0., None));
    assert_eq!(c.judge(1.33).word(), "Not checked");
    let c = entropy::capability::capability(&[0.1; 40], None, Some(0.), Some(1.)).unwrap();
    assert_eq!((c.mean, c.overall, c.ppk), (0.1, 0., None));
}

/// `most = nan` is TOML, and no value is above it: every check on it passed.
#[test]
fn a_limit_that_is_no_number_is_refused() {
    for key in ["least", "most", "gap", "target"] {
        let e = Rules::read(&format!("[[table]]\nfiles = \"*\"\n[table.column.amps]\n{key} = nan\n")).unwrap_err();
        assert!(e.contains("amps") && e.contains("not nan"), "{e}");
    }
}

/// Three units, of which two have N/A for a serial: one failed and one passed. They were one unit that passed its retest, so the final
/// yield was 100 %.
#[test]
fn n_a_is_no_serial() {
    let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let y = entropy::yields::yields(&v(&["SN1", "N/A", "N/A"]), &v(&["pass", "fail", "pass"]), None, None, None, 0.);
    assert_eq!((y.all.units, y.retests, y.not_checked.len()), (1, 0, 2), "{y:?}");
}

#[cfg(feature = "sql")]
mod close_common;

/// The same for the yield of steps, and for a group of rows that say NA, which was held against group A and could pass as equal.
#[cfg(feature = "sql")]
#[test]
fn n_a_is_no_serial_of_a_step_and_no_group() {
    use close_common::*;
    let d = folder("qa2-na");
    let f = put(&d, "r.csv", "step,serial,result\nweld,SN1,pass\nweld,N/A,pass\nweld,N/A,fail\n");
    let (code, o, e) = entropy(&d, &["rty", &f, "--step", "step", "--serial", "serial", "--result", "result"]);
    assert!(code == 5 && o.contains("Not checked: row 2"), "{code} {o}{e}");
    let f = put(&d, "g.csv", "v,g\n1,A\n1.1,A\n1.2,A\n1,NA\n1.1,NA\n1.2,NA\n");
    let (code, o, e) = entropy(&d, &["equivalence", &f, "v", "--by", "g", "--margin", "5"]);
    assert!(code == 5 && o.contains("Not checked: row 4 has no group"), "{code} {o}{e}");
}

/// A length of time from the engine has the kind "Interval(...)", which begins like "Int64". Its cells were read as whole numbers, and
/// every one of them was blank.
#[cfg(feature = "sql")]
#[test]
fn a_length_of_time_is_not_blank() {
    let a = quarter_query::Answer { columns: vec![quarter_query::Column { name: "took".into(), kind: "Interval(MonthDayNano)".into(), cells: quarter_query::Cells::Words(vec!["1 hours".into(), String::new()]) }], rows: 2, ..Default::default() };
    let s = entropy::sheet::answer(&a);
    assert_eq!((s.columns[0].text(0).as_str(), s.columns[0].text(1).as_str()), ("1 hours", ""));
    assert!(s.columns[0].numbers().is_none());
}

/// Parts 00123 and 123 are two. In a .csv they were, and in the same file named .log they were one.
#[cfg(feature = "sql")]
#[test]
fn a_log_is_asked_with_the_care_of_a_csv() {
    let d = std::env::temp_dir().join(format!("entropy-qa2-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let over: entropy::flow::Over = std::sync::Arc::new(|| false);
    for name in ["run.csv", "run.log"] {
        std::fs::write(d.join(name), "part,v\n00123,1\n123,2\n").unwrap();
        let said = entropy::flow::ask_files(&[d.join(name)], "select count(distinct part) = 2 from run", None, &over).unwrap();
        assert_eq!(said.lines().next(), Some("true"), "{name}: {said}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A workbook with amps 1 and 2 on "Run 1" and 99 on "Run 2", and a limit of 40. It passed, and nothing said that Run 2 was not looked at.
#[cfg(feature = "sql")]
#[test]
fn a_check_says_which_table_of_a_file_it_did_not_look_at() {
    use close_common::*;
    use std::io::Write;
    let d = folder("qa2-tables");
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let page = |v: &[&str]| format!("<worksheet><sheetData><row><c t=\"inlineStr\"><is><t>amps</t></is></c></row>{}</sheetData></worksheet>", v.iter().map(|v| format!("<row><c><v>{v}</v></c></row>")).collect::<String>());
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"Run 1\" sheetId=\"1\" r:id=\"s1\"/><sheet name=\"Run 2\" sheetId=\"2\" r:id=\"s2\"/></sheets></workbook>".to_string()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"s2\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet2.xml\"/>")),
        ("xl/worksheets/sheet1.xml", page(&["1", "2"])),
        ("xl/worksheets/sheet2.xml", page(&["99", "3"])),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    std::fs::write(d.join("w.xlsx"), z.finish().unwrap().into_inner()).unwrap();
    let limit = |sheet: &str| format!("[[table]]\nfiles = \"w.xlsx\"\n{sheet}[table.column.amps]\nmost = 40\n");
    let run = |checks: &str, file: &str| { put(&d, "checks.toml", checks); entropy(&d, &["check", file]) };
    let (code, o, e) = run(&limit(""), "w.xlsx");
    assert!(code == 5 && o.contains("Only \"Run 1\" was checked") && o.contains("Not checked: \"Run 2\""), "{code} {o}{e}");
    // Named: the one that is meant is checked, and the other is still mentioned.
    let (code, o, e) = run(&limit("sheet = \"Run 1\"\n"), "w.xlsx");
    assert!(code == 0 && o.contains("Checked: \"Run 1\"") && o.contains("do not ask for \"Run 2\""), "{code} {o}{e}");
    let (code, o, e) = run(&limit("sheet = \"Run 2\"\n"), "w.xlsx");
    assert!(code == 1 && o.contains("Row 1 has 99"), "{code} {o}{e}");
    // Both, and the line says of which sheet it is.
    let (code, o, e) = run(&(limit("") + &limit("sheet = \"Run 2\"\n")), "w.xlsx");
    assert!(code == 1 && o.contains("Run 2: amps ≤ 40") && !o.contains("Only \"Run 1\""), "{code} {o}{e}");
    // A name that is not there is an error and no pass.
    assert_eq!(run(&limit("sheet = \"Run 3\"\n"), "w.xlsx").0, 2);
    // A SQLite file: tables a (1, 2) and b (99), made with Python's sqlite3.
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/two-tables.sqlite"), d.join("w.sqlite")).unwrap();
    let limit = |sheet: &str| limit(sheet).replace("w.xlsx", "w.sqlite");
    let (code, o, e) = run(&limit(""), "w.sqlite");
    assert!(code == 5 && o.contains("Only \"a\" was checked") && o.contains("Not checked: \"b\""), "{code} {o}{e}");
    assert_eq!(run(&limit("sheet = \"a\"\n"), "w.sqlite").0, 0);
    assert_eq!(run(&limit("sheet = \"b\"\n"), "w.sqlite").0, 1);
    // A report shows the first table, and a limit that is written for b is not held against a.
    let (code, o, e) = entropy(&d, &["report", "w.sqlite", "--to", "b.html"]);
    assert!(code == 5 && std::fs::read_to_string(d.join("b.html")).unwrap().contains("this table was held against the checks"), "{code} {o}{e}");
    put(&d, "checks.toml", &limit("sheet = \"a\"\n"));
    assert_eq!(entropy(&d, &["report", "w.sqlite", "--to", "a.html"]).0, 0);
    let page = std::fs::read_to_string(d.join("a.html")).unwrap();
    assert!(page.contains("Table of the file") && page.contains("Not read:"), "the page says what is not in it");
    // Every other command answers for the first one, and says so beside its answer.
    std::fs::remove_file(d.join("checks.toml")).unwrap();
    for (file, first, second) in [("w.xlsx", "Run 1", "Run 2"), ("w.sqlite", "a", "b")] {
        for args in [&["percentile", file, "amps"][..], &["hist", file, "amps", "--json"], &["normality", file, "amps"]] {
            let (_, o, e) = entropy(&d, args);
            assert!(e.contains(&format!("note: {file}: only \"{first}\" was read, the first one. Not read: \"{second}\".")), "{args:?}: {o}{e}");
            assert!(!o.contains("was read, the first one"), "the answer itself stays as it is: {o}");
        }
    }
    // A file with one table has nothing to say.
    put(&d, "one.csv", "amps\n1\n2\n");
    let (_, o, e) = entropy(&d, &["percentile", "one.csv", "amps"]);
    assert!(!e.contains("was read, the first one"), "{o}{e}");
}

/// The first sheet of a workbook with these cells below their names: "t:0.25" has the format h:mm, "n:5" is a number, anything else
/// is words.
fn excel(rows: &[&[&str]]) -> Sheet {
    use std::io::Write;
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let cell = |s: &str| match s.split_once(':') {
        Some(("t", v)) => format!("<c s=\"1\"><v>{v}</v></c>"),
        Some(("n", v)) => format!("<c><v>{v}</v></c>"),
        _ => format!("<c t=\"inlineStr\"><is><t>{s}</t></is></c>"),
    };
    let data: String = rows.iter().map(|r| format!("<row>{}</row>", r.iter().map(|s| cell(s)).collect::<String>())).collect();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"s1\"/></sheets></workbook>".to_string()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"styles.xml\"/>")),
        ("xl/styles.xml", "<styleSheet><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"20\"/></cellXfs></styleSheet>".to_string()),
        ("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{data}</sheetData></worksheet>")),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    let book = entropy::workbook::Book::read("w.xlsx", &z.finish().unwrap().into_inner()).unwrap();
    entropy::lists::table(&book.pages[0])
}

/// Nine rows, and one of them says ERR. In a CSV the check named it, and in a workbook "state is one of 1, 2" passed.
#[test]
fn a_word_among_the_numbers_of_a_workbook_is_checked() {
    let s = excel(&[&["state", "volts"], &["n:1", "n:5"], &["n:2", "n:5"], &["n:1", "n:5"], &["n:2", "n:5"], &["n:1", "n:5"], &["n:2", "n:5"], &["n:1", "n:5"], &["n:2", "n:5"], &["ERR", "n:5"]]);
    assert_eq!((s.rows, s.columns[0].odd), (9, 1), "{s:?}");
    let r = Rules::read("[[table]]\nfiles = \"*\"\n[table.column.state]\none_of = [\"1\", \"2\"]\n").unwrap();
    let f = rules::check(&r.tables[0], &s);
    assert!(f.iter().any(|f| !f.holds && !f.not_checked && f.rows == [8] && f.detail.contains("ERR")), "{f:?}");
    // N/A is a blank cell, as in a CSV: how much may be empty is not said, so it is Not checked.
    let s = excel(&[&["state", "volts"], &["n:1", "n:5"], &["n:2", "n:5"], &["n:1", "n:5"], &["n:2", "n:5"], &["N/A", "n:5"]]);
    assert_eq!(s.columns[0].odd, 0);
    let f = rules::check(&r.tables[0], &s);
    assert!(f.iter().any(|f| f.not_checked && f.rows == [4]), "{f:?}");
}

/// 0.25 with the format h:mm is six hours, which is 21600 s and no volts. A column of such cells is in seconds, whatever its name says.
#[test]
fn a_time_of_day_among_plain_numbers_is_none_of_them() {
    let s = excel(&[&["volts", "burn (h)"], &["n:0.5", "t:0.25"], &["n:0.6", "t:0.5"], &["n:0.5", "t:0.25"], &["n:0.6", "t:0.25"], &["n:0.5", "t:0.25"], &["t:0.25", "t:0.25"]]);
    let v = s.columns[0].numbers().unwrap();
    assert!(v[..5] == [0.5, 0.6, 0.5, 0.6, 0.5] && v[5].is_nan() && s.columns[0].odd == 1, "{s:?}");
    assert_eq!((s.columns[1].unit.as_str(), &s.columns[1].numbers().unwrap()[..2]), ("s", &[21_600., 43_200.][..]));
}

/// A tester file of mostly words goes to the reader of lists. Unit 1.1 failed and unit 1.10 passed: they were one unit that passed
/// its retest.
#[test]
fn serials_with_a_zero_at_the_end_are_apart_in_a_list_too() {
    let s = entropy::lists::read_any("t.csv", b"serial,station,operator,result\n1.1,S1,ann,fail\n1.10,S1,ann,pass\n").unwrap();
    let ask = entropy::yields::Ask { serial: "serial", result: "result", reason: None, by: None, week: None, time: None, other_below: 0. };
    let y = entropy::yields::of_sheet(&s, &ask).unwrap();
    assert_eq!((y.all.units, y.all.final_pass, y.retests), (2, 1, 0), "{s:?}");
}
