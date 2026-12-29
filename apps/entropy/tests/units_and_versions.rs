//! What a file means and a question or a report did not say: a row of units under the names, a revision 1.10 that is not 1.1, and a part
//! that was not checked. Each test also holds a good file that is read as before.
#![cfg(feature = "sql")]

mod gaps_common;
use gaps_common::{entropy, folder, put};

use std::path::Path;

use entropy::sheet::Sheet;

/// The rows of an answer of `entropy sql`, cut at the spaces, with its exit code and what it said beside them.
fn ask(d: &Path, q: &str, files: &[&str]) -> (i32, Vec<Vec<String>>, String) {
    let args: Vec<&str> = ["sql", q].iter().chain(files).copied().collect();
    let (code, out, err) = entropy(d, &args);
    (code, out.lines().map(|l| l.split_whitespace().map(String::from).collect()).collect(), err)
}

/// Runs a flow of one check over the files, and gives whether it passed and what was said.
fn flow(d: &Path, from: &str, check: &str) -> (bool, String) {
    put(d, "f.flow", &format!("name = \"units\"\n[[step]]\nname = \"limit\"\nfrom = [{from}]\ncheck = \"{check}\"\n"));
    let (code, out, err) = entropy(d, &["flow", "f.flow"]);
    (code == 0, format!("{out}{err}"))
}

/// The export of a scope: the names, the units written out, and four readings. By hand the largest of -1.36, 4.48, 0.5 and -1.04 is 4.48,
/// the smallest is -1.36, there are 4, and their sum is 2.58.
const SCOPE: &str = "X,CH1\nSecond,Volt\n-2.0e-03,-1.36\n-1.0e-03,4.48\n0,0.5\n1.0e-03,-1.04\n";

#[test]
fn a_row_of_units_is_no_data_in_a_question() {
    let d = folder("units-sql");
    // As it is, with a comma at the end of each line as the scope writes it, and with the short names of the units.
    for (name, text) in [("e.csv", SCOPE.to_string()), ("comma.csv", SCOPE.replace('\n', ",\n")), ("short.csv", SCOPE.replace("Second,Volt", "s,V"))] {
        put(&d, name, &text);
        let q = format!("select max(\"CH1\") mx, min(\"CH1\") mn, count(*) n, round(sum(\"CH1\"), 2) s from {}", name.trim_end_matches(".csv"));
        let (code, rows, err) = ask(&d, &q, &[name]);
        assert_eq!((code, rows), (0, vec![vec!["mx".to_string(), "mn".into(), "n".into(), "s".into()], vec!["4.48".into(), "-1.36".into(), "4".into(), "2.58".into()]]), "{name}: {err}");
        // The answer says that a row of the file was not taken as data.
        assert!(err.contains("units") && err.contains("CH1 in V"), "{name}: {err}");
    }
    // A new table has the four rows and no row of units.
    let (code, out, err) = entropy(&d, &["sql", "select \"CH1\" from e", "e.csv", "--to", "out.csv"]);
    let made = std::fs::read_to_string(d.join("out.csv")).unwrap();
    assert!(code == 0 && made.lines().count() == 5 && !made.contains("Volt") && err.contains("units"), "{code} {out}{err}{made}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The same table in a pipeline, on a dashboard and in a written report: 4.48 is under 5 and over 4. That a row holds units is no doubt.
#[test]
fn a_row_of_units_holds_no_check_back() {
    let d = folder("units-check");
    put(&d, "scope.csv", &SCOPE.replace("X,CH1", "x,ch"));
    let (done, said) = flow(&d, "\"scope.csv\"", "select max(ch) < 5 from scope");
    assert!(done, "{said}");
    let (done, said) = flow(&d, "\"scope.csv\"", "select max(ch) < 4 from scope");
    assert!(!done, "{said}");
    put(&d, "dash.toml", "title = \"T\"\nfiles = [\"scope.csv\"]\n[[tile]]\ntitle = \"Highest\"\nsql = \"select max(ch) from scope\"\nmost = 5\n");
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "dash.html"]);
    let page = std::fs::read_to_string(d.join("dash.html")).unwrap();
    assert!(code == 0 && page.contains("PASS, at most 5") && page.contains("units"), "{code} {o}{e}{page}");
    put(&d, "r.md", "files: scope.csv\nThe highest is {{ select max(ch) from scope | 2 }} V.\n");
    let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "r-made.md"]);
    let text = std::fs::read_to_string(d.join("r-made.md")).unwrap();
    assert!(code == 0 && text.contains("The highest is 4.48 V.") && o.contains("units"), "{code} {o}{e}{text}");
    let _ = std::fs::remove_dir_all(&d);
}

/// One OVER in another column does not hold the good one back: the largest of 1.5, 4.48 and 2 is 4.48. The column with the OVER is no
/// column of numbers, and a question that compares it with one is not answered.
#[test]
fn a_cell_over_the_range_does_not_make_data_of_the_units() {
    let d = folder("units-over");
    put(&d, "t.csv", "x,ch,amp\nSecond,Volt,Ampere\n0,1.5,0.1\n1,4.48,OVER\n2,2.0,0.3\n");
    let (code, rows, err) = ask(&d, "select max(ch) mx, count(*) n from t", &["t.csv"]);
    assert_eq!((code, rows), (0, vec![vec!["mx".to_string(), "n".into()], vec!["4.48".into(), "3".into()]]), "{err}");
    let (code, rows, err) = ask(&d, "select count(*) n from t where amp > 0.2", &["t.csv"]);
    assert!(code != 0 && err.contains("amp"), "{code} {rows:?} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A first row that only looks like units: every row holds words, or the column has words further down. No row is lost: 3, 3 and 2.
#[test]
fn a_first_row_of_words_stays_a_row() {
    let d = folder("units-none");
    put(&d, "grades.csv", "part,grade\nA,C\nB,V\nC,N\n");
    put(&d, "kinds.csv", "name,kind\nVolt,Ampere\nOhm,Watt\nSecond,Meter\n");
    put(&d, "meters.csv", "meter,reading\nVolt,5\nOhm,7\n");
    for (t, n) in [("grades", "3"), ("kinds", "3"), ("meters", "2")] {
        let (code, rows, err) = ask(&d, &format!("select count(*) n from {t}"), &[format!("{t}.csv").as_str()]);
        assert!(code == 0 && rows[1] == [n] && !err.contains("units"), "{t}: {code} {rows:?} {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The window and the commands beside `sql` read the same names. The channel was called Volt there.
#[test]
fn units_that_are_written_out_are_units_to_the_window() {
    let s = Sheet::read(SCOPE.as_bytes()).unwrap();
    assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("X", "Second"), ("CH1", "Volt")]);
    assert_eq!((s.rows, s.columns[1].numbers().unwrap()), (4, [-1.36, 4.48, 0.5, -1.04].as_slice()));
    let d = folder("units-percentile");
    put(&d, "e.csv", SCOPE);
    let (code, o, e) = entropy(&d, &["percentile", "e.csv", "CH1", "--p", "50"]);
    assert!(code == 0, "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A comma at the end of each line makes a column without a name. It holds nothing, and no check is held back for it: 1 + 2 = 3.
#[test]
fn a_comma_at_the_end_of_each_line_holds_no_check_back() {
    let d = folder("units-comma");
    put(&d, "t.csv", "n,x,\n1,5,\n2,6,\n");
    let (done, said) = flow(&d, "\"t.csv\"", "select sum(n) = 3 from t");
    assert!(done, "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Where only the engine reads the file, it takes the row of units for a row of data: 5 rows for 4 readings. So no question over it is answered.
#[test]
fn a_row_of_units_that_is_counted_is_not_answered() {
    let d = folder("units-engine");
    put(&d, "e.csv", SCOPE);
    let l = quarter_query::Lake::new().unwrap();
    let t = l.add(&d.join("e.csv")).unwrap();
    entropy::flow::doubt_units(&l, &t, &Sheet::read(SCOPE.as_bytes()).unwrap());
    let why = l.ask("select count(*) as n from e", 1).unwrap_err();
    assert!(why.contains("line 2 of e holds units"), "{why}");
    let why = l.write("select * from e", &d.join("out.csv")).unwrap_err();
    assert!(why.contains("line 2 of e holds units") && !d.join("out.csv").exists(), "{why}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A drawing at 1.10 and a part built to 1.1 are two revisions, so no row comes out, in either order of the files. A part built to 1.10 is
/// one row, and the new table has 1.10 as the file has it.
#[test]
fn revision_1_10_does_not_join_1_1() {
    let d = folder("rev-join");
    put(&d, "draw.csv", "pn,rev,len\nX1,1.10,5\n");
    put(&d, "built.csv", "pn,rev,len\nX1,1.1,7\n");
    put(&d, "twin.csv", "pn,rev,len\nX1,1.10,7\n");
    let q = "select d.pn, d.rev, b.rev as built_rev from draw d join built b on d.pn = b.pn and d.rev = b.rev";
    for files in [["draw.csv", "built.csv"], ["built.csv", "draw.csv"]] {
        let (code, rows, err) = ask(&d, q, &files);
        assert_eq!((code, rows), (0, vec![vec!["pn".to_string(), "rev".into(), "built_rev".into()]]), "{files:?}: {err}");
    }
    let (code, rows, err) = ask(&d, &q.replace("join built", "join twin"), &["draw.csv", "twin.csv"]);
    assert!(code == 0 && rows.len() == 2 && rows[1] == ["X1", "1.10", "1.10"], "{code} {rows:?} {err}");
    let (code, o, e) = entropy(&d, &["sql", "select * from draw", "draw.csv", "--to", "out.csv"]);
    assert_eq!((code, std::fs::read_to_string(d.join("out.csv")).unwrap().as_str()), (0, "pn,rev,len\nX1,1.10,5\n"), "{o}{e}");
    // A pipeline can hold the two lists against each other: no part is built to the drawing.
    let (done, said) = flow(&d, "\"draw.csv\", \"built.csv\"", "select count(*) = 0 from draw d join built b on d.pn = b.pn and d.rev = b.rev");
    assert!(done, "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

/// 1.1, 1.10 and 2.0 are three. A question has the whole one as 2, since other lists write it so, and a new table has 2.0 as the file does.
#[test]
fn versions_with_a_zero_at_the_end_stay_apart() {
    let d = folder("rev-groups");
    for name in ["rev", "fw_version"] {
        put(&d, "t.csv", &format!("{name},n\n1.1,1\n1.10,2\n2.0,4\n1.1,8\n"));
        let (code, rows, err) = ask(&d, &format!("select {name}, sum(n) as k from t group by {name} order by k"), &["t.csv"]);
        // 1 + 8 = 9 of 1.1, 2 of 1.10 and 4 of 2.
        assert_eq!((code, rows[1..].to_vec()), (0, vec![vec!["1.10".to_string(), "2".into()], vec!["2".into(), "4".into()], vec!["1.1".into(), "9".into()]]), "{name}: {err}");
        // The table that the window hands over, and what it writes into a new file.
        let s = Sheet::read(format!("{name},n\n1.1,1\n1.10,2\n2.0,4\n").as_bytes()).unwrap();
        for columns in [s.query_columns(), s.export_columns().0] {
            assert_eq!(columns[0].cells, quarter_query::Cells::Words(vec!["1.1".into(), "1.10".into(), "2.0".into()]), "{name}");
        }
    }
    // Bars and boxes by revision have one for each.
    let s = Sheet::read(b"rev,x\n1.1,1\n1.10,2\n2.0,3\n").unwrap();
    assert_eq!(entropy::bars::categories(&s, 0, 9, "chart").unwrap().names, ["", "1.1", "1.10", "2.0"]);
    let _ = std::fs::remove_dir_all(&d);
}

/// Measured values stay numbers: 1.10 + 2.50 + 3.00 = 6.6 and the largest is 3. So do those with a unit in the heading, those that go below
/// zero and those of a name that is measured, where 20.5 and 20.50 are one temperature: 20.5 + 20.50 + 21 = 62.
#[test]
fn measured_values_with_a_zero_at_the_end_are_numbers() {
    let d = folder("rev-measured");
    put(&d, "a.csv", "v\n1.10\n2.50\n3.00\n");
    let (code, rows, err) = ask(&d, "select round(sum(v), 6) s, max(v) m from a where v > 1", &["a.csv"]);
    assert!(code == 0 && rows[1] == ["6.6", "3"] && err.is_empty(), "{code} {rows:?} {err}");
    for head in ["x (mm)", "temp"] {
        put(&d, "b.csv", &format!("{head}\n20.5\n20.50\n21.0\n"));
        let (code, rows, err) = ask(&d, &format!("select sum(\"{head}\") s from b where \"{head}\" > 20"), &["b.csv"]);
        assert!(code == 0 && rows[1] == ["62"], "{head}: {code} {rows:?} {err}");
    }
    put(&d, "c.csv", "offs\n-0.5\n0.5\n0.50\n");
    let (code, rows, err) = ask(&d, "select sum(offs) s from c", &["c.csv"]);
    assert!(code == 0 && rows[1] == ["0.5"], "{code} {rows:?} {err}");
    // Revisions without a zero at the end lose nothing as numbers, and are asked for as before.
    put(&d, "r.csv", "rev,n\n1.1,1\n1.2,2\n");
    let (done, said) = flow(&d, "\"r.csv\"", "select sum(n) = 2 from r where rev > 1.1");
    assert!(done, "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A program that writes whole numbers with a point writes serial 1 as 1.0: they are the units 1 and 2 of the other list, so both rows join.
#[test]
fn whole_numbers_with_a_point_are_still_whole_numbers() {
    let d = folder("rev-whole");
    put(&d, "a.csv", "serial,ra\n1.0,0.8\n2.0,0.9\n");
    put(&d, "b.csv", "serial,station\n1,S1\n2,S2\n");
    let (code, rows, err) = ask(&d, "select count(*) n from a join b on a.serial = b.serial where a.serial > 0", &["a.csv", "b.csv"]);
    assert!(code == 0 && rows[1] == ["2"], "{code} {rows:?} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A check of the revisions that are allowed: 1.10 is not among 1.1 and 2, and it is among 1.1, 1.10 and 2. That 2.0 is written for 2 is
/// no fault.
#[test]
fn an_allowed_revision_1_1_does_not_allow_1_10() {
    let d = folder("rev-allowed");
    put(&d, "t.csv", "rev,ra\n1.1,0.8\n1.10,0.9\n2.0,0.7\n");
    for (list, code) in [("\"1.1\", \"2\"", 1), ("\"1.1\", \"1.10\", \"2\"", 0)] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"t.csv\"\n[table.column.rev]\none_of = [{list}]\n[table.column.ra]\nmost = 1.6\n"));
        let (got, o, e) = entropy(&d, &["report", "t.csv", "--to", &format!("t{code}.html")]);
        assert_eq!(got, code, "{list}: {o}{e}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The text between a heading of the page and the next one.
fn section<'a>(page: &'a str, head: &str) -> &'a str {
    let from = page.find(&format!("<h2>{head}</h2>")).unwrap_or_else(|| panic!("no {head} in {page}")) + 4;
    &page[from..from + page[from..].find("<h2>").unwrap_or(page.len() - from)]
}

/// A lot of 40 parts, and S40 was not measured. One blank of 40 is 2.5 %, under the 5 % that the checks allow, so only the part is open.
#[test]
fn a_report_names_the_part_that_was_not_checked() {
    let d = folder("lot-unchecked");
    put(&d, "checks.toml", "[[table]]\nfiles = \"lot_*.csv\"\npart = \"serial\"\n[table.column.ra]\nmost = 1.6\nempty = 5\n");
    let lot = |last: &str, first: &str| (1..=40).fold("serial,ra\n".to_string(), |s, i| s + &format!("S{i},{}\n", match i { 1 => first, 40 => last, _ => "0.8" }));
    // The whole book as text, one cell after another.
    let book = |name: &str| entropy::workbook::Book::open(&d.join(name)).unwrap().pages.iter().flat_map(|p| p.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.1.to_string()))).collect::<Vec<_>>().join("\n");
    // One that is open, and one where a part is bad too: 2.0 is over 1.6.
    for (name, first, code) in [("lot_1", "0.8", 5), ("lot_2", "2.0", 1)] {
        put(&d, &format!("{name}.csv"), &lot("", first));
        let (got, o, e) = entropy(&d, &["report", &format!("{name}.csv"), "--to", &format!("{name}.html")]);
        let page = std::fs::read_to_string(d.join(format!("{name}.html"))).unwrap();
        assert_eq!(got, code, "{name}: {o}{e}");
        assert!(section(&page, "Not checked").contains("S40") && section(&page, "Not checked").contains("ra has no value"), "{name}: {page}");
        assert!(!page.to_lowercase().contains("nothing was left unchecked") && o.contains("Not checked: S40"), "{name}: {o}{page}");
        let (got, o, e) = entropy(&d, &["report", &format!("{name}.csv"), "--to", &format!("{name}.xlsx")]);
        let text = book(&format!("{name}.xlsx"));
        assert!(got == code && !text.to_lowercase().contains("nothing was left unchecked"), "{name}: {got} {o}{e}{text}");
    }
    // All 40 are measured: nothing is open, and the page says so.
    put(&d, "lot_3.csv", &lot("0.9", "0.8"));
    let (code, o, e) = entropy(&d, &["report", "lot_3.csv", "--to", "lot_3.html"]);
    let page = std::fs::read_to_string(d.join("lot_3.html")).unwrap();
    assert!(code == 0 && section(&page, "Not checked").contains("Nothing was left unchecked."), "{code} {o}{e}{page}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A complaint with one step done and the others not. The page lists them as open, and it said that nothing was left unchecked.
#[test]
fn the_page_of_a_record_names_its_open_steps() {
    let d = folder("record-unchecked");
    put(&d, "c.toml", "number = \"C-1\"\ncustomer = \"K\"\npart = \"P\"\nreceived = \"2026-11-01\"\nproblem = \"open joints\"\nextent = \"9 parts\"\nteam = [\"Ada\"]\n");
    let (code, o, e) = entropy(&d, &["capa", "c.toml", "--on", "2026-12-20", "--to", "c.html"]);
    let page = std::fs::read_to_string(d.join("c.html")).unwrap_or_default();
    assert!(code != 0 && o.contains("open  D7 prevention"), "{code} {o}{e}");
    assert!(section(&page, "Not checked").contains("D7 prevention") && !page.to_lowercase().contains("nothing was left unchecked"), "{page}");
    let _ = std::fs::remove_dir_all(&d);
}

/// What a question of one number gives: the exit code, the number, and what was said beside it.
fn one(d: &Path, q: &str, files: &[&str]) -> (i32, String, String) {
    let (code, rows, err) = ask(d, q, files);
    (code, rows.get(1).and_then(|r| r.first()).cloned().unwrap_or_default(), err)
}

/// Rigol writes Sequence over the count of the readings, and Keysight calls the channels 1 and 2. There are three readings, so 3 * 1000 = 3000.
/// With the row of units it was 4000. The largest of 1.0, 1.1 and 1.2 is 1.2.
#[test]
fn a_scope_that_counts_or_numbers_its_channels_has_units_too() {
    let d = folder("units-scopes");
    for (name, text, column) in [
        ("e.csv", "X,CH1\nSequence,Volt\n0,1.0\n1,1.1\n2,1.2\n", "CH1"),
        ("rigol.csv", "X,CH1,Start,Increment,\nSequence,Volt,-6.0e-03,2.0e-06,\n0,1.0,,,\n1,1.1,,,\n2,1.2,,,\n", "CH1"),
        ("keysight.csv", "x-axis,1\nsecond,Volt\n-0.001,1.0\n0,1.1\n0.001,1.2\n", "1"),
        ("two.csv", "x-axis,1,2\nsecond,Volt,Volt\n-0.001,1.0,5.0\n0,1.1,5.1\n0.001,1.2,5.2\n", "1"),
    ] {
        put(&d, name, text);
        let t = name.trim_end_matches(".csv");
        let (code, n, err) = one(&d, &format!("select count(*) * 1000 as rows_x1000 from {t}"), &[name]);
        assert!(code == 0 && n == "3000" && err.contains("line 2") && err.contains("units"), "{name}: {code} {n} {err}");
        let (code, n, err) = one(&d, &format!("select max(\"{column}\") as m from {t}"), &[name]);
        assert!(code == 0 && n == "1.2", "{name}: {code} {n} {err}");
        let s = Sheet::read(text.as_bytes()).unwrap();
        let c = s.columns.iter().find(|c| c.name == column).unwrap_or_else(|| panic!("{name}: {:?}", s.columns.iter().map(|c| &c.name).collect::<Vec<_>>()));
        assert!(s.rows == 3 && c.unit == "Volt" && s.unit_line == Some(2), "{name}: {} {}", s.rows, c.unit);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Rows that only look like units stay rows: a grade A over a blank, a column of ports, and a count beside a word. 3, 2 and 2 rows.
#[test]
fn a_row_with_a_letter_that_is_a_unit_stays_a_row() {
    let d = folder("units-look");
    put(&d, "grades.csv", "grade,score\nA,\nB,5\nC,6\n");
    put(&d, "ports.csv", "port,level\nCOM1,3\nCOM2,5\n");
    put(&d, "kinds.csv", "kind,n\nSequence,3\nVolt,5\n");
    for (t, n) in [("grades", "3"), ("ports", "2"), ("kinds", "2")] {
        let (code, got, err) = one(&d, &format!("select count(*) as n from {t}"), &[format!("{t}.csv").as_str()]);
        assert!(code == 0 && got == n && !err.contains("units"), "{t}: {code} {got} {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A drawing at 1.10 and a part built to 1.1 are two revisions whatever word stands before rev: 0 * 1000 + 5000 = 5000. A new table keeps 1.10.
#[test]
fn a_name_that_ends_in_rev_is_a_revision() {
    let d = folder("rev-names");
    for head in ["current_rev", "Current Rev", "power_rev", "load_rev", "flow_version", "Force Revision", "sum_ver"] {
        put(&d, "draw.csv", &format!("pn,{head}\nX1,1.10\n"));
        put(&d, "built.csv", &format!("pn,{head}\nX1,1.1\n"));
        let q = format!("select count(*) * 1000 + 5000 as hits from draw d join built b on d.pn = b.pn and d.\"{head}\" = b.\"{head}\"");
        for files in [["draw.csv", "built.csv"], ["built.csv", "draw.csv"]] {
            let (code, n, err) = one(&d, &q, &files);
            assert!(code == 0 && n == "5000", "{head} {files:?}: {code} {n} {err}");
        }
        let (code, o, e) = entropy(&d, &["sql", "select * from draw", "draw.csv", "--to", "out.csv"]);
        assert_eq!((code, std::fs::read_to_string(d.join("out.csv")).unwrap()), (0, format!("pn,{head}\nX1,1.10\n")), "{head}: {o}{e}");
        std::fs::remove_file(d.join("out.csv")).unwrap();
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Part A is built to 2.0, and the list of obsolete revisions says 2. It is one row: 1 * 1000 + 5000 = 6000, in IN, in INTERSECT and in a
/// join, however the list writes it and in either order of the files. The check that no obsolete revision is built does not pass.
#[test]
fn a_whole_revision_is_found_as_2_and_as_2_0() {
    let d = folder("rev-obsolete");
    put(&d, "built.csv", "pn,rev\nA,2.0\nB,1.10\n");
    for old in ["pn,rev\nA,2\n", "pn,rev\nA,2.0\n", "pn,rev\nA,2\nC,B\nD,C\n", "pn,rev\nA,2.0\nC,3.10\n"] {
        put(&d, "obsolete.csv", old);
        for q in [
            "select count(*) * 1000 + 5000 as hits from built where rev in (select rev from obsolete)",
            "select count(*) * 1000 + 5000 as hits from (select rev from built intersect select rev from obsolete) x",
            "select count(*) * 1000 + 5000 as hits from built b join obsolete o on b.rev = o.rev",
        ] {
            for files in [["built.csv", "obsolete.csv"], ["obsolete.csv", "built.csv"]] {
                let (code, n, err) = one(&d, q, &files);
                assert!(code == 0 && n == "6000", "{old:?} {q} {files:?}: {code} {n} {err}");
            }
        }
        let (done, said) = flow(&d, "\"built.csv\", \"obsolete.csv\"", "select count(*) = 0 from built where rev in (select rev from obsolete)");
        assert!(!done && said.contains("false"), "{old:?}: {said}");
    }
    // The types are the same in either order of the files.
    put(&d, "plain.csv", "pn,rev\nA,2\n");
    for files in [["built.csv", "plain.csv"], ["plain.csv", "built.csv"]] {
        for t in ["built", "plain"] {
            let (code, kind, err) = one(&d, &format!("select arrow_typeof(rev) as k from {t} limit 1"), &files);
            assert!(code == 0 && kind == "Utf8", "{t} {files:?}: {code} {kind} {err}");
        }
    }
    // It is written 2 in a question. Asked for as '2.0' it would not be found, and that is said in place of a count of 0.
    let (code, n, err) = one(&d, "select count(*) as n from built where rev = '2'", &["built.csv"]);
    assert!(code == 0 && n == "1", "{code} {n} {err}");
    let (code, n, err) = one(&d, "select count(*) as n from built where rev = '2.0'", &["built.csv"]);
    assert!(code == 2 && n.is_empty() && err.contains("Write '2'"), "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A Parquet file has its own types, so its numbers are not made text. The answer over a text and a number says so, and a check is not passed.
#[test]
fn a_text_in_a_list_of_numbers_is_said() {
    let d = folder("rev-parquet");
    put(&d, "built.csv", "pn,rev\nA,2.0\nB,1.10\n");
    put(&d, "o.csv", "pn,rev\nA,1.1\nC,1.2\n");
    let (code, o, e) = entropy(&d, &["sql", "select pn, rev from o", "o.csv", "--to", "old.parquet"]);
    assert!(code == 0, "{o}{e}");
    let (code, _, err) = one(&d, "select count(*) as n from built where rev in (select rev from old)", &["built.csv", "old.parquet"]);
    assert!(code != 0 || err.contains("rev is text here and is compared with a number"), "{code} {err}");
    let (done, said) = flow(&d, "\"built.csv\", \"old.parquet\"", "select count(*) = 0 from built where rev in (select rev from old)");
    assert!(!done && said.contains("rev"), "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A table of parts without one measured number is read by another reader. A101 is at 1.10, which is not among the allowed 1.1.
#[test]
fn a_revision_in_a_table_of_words_is_checked_as_written() {
    let d = folder("rev-words");
    put(&d, "parts.csv", "serial,station,operator,result,rev\nA100,S1,ann,pass,1.1\nA101,S2,bob,pass,1.10\n");
    for (list, code) in [("\"1.1\"", 1), ("\"1.1\", \"1.10\"", 0)] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"parts.csv\"\n[table.column.rev]\none_of = [{list}]\n"));
        let (got, o, e) = entropy(&d, &["report", "parts.csv", "--to", &format!("p{code}.html")]);
        assert!(got == code && (code == 0 || o.contains("A check does not hold")), "{list}: {got} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Measured values under names that only look like versions: a release time in ms, tin in percent, a forward voltage and a ratio of signal to
/// noise. They stay numbers, and the largest is found: 12.25 is more than 3.50, 96.50 than 3.5, 0.70 than 0.65 and 45.20 than 9.80.
#[test]
fn measured_values_under_a_doubtful_name_are_numbers() {
    let d = folder("rev-doubtful");
    for (head, cells, most, least) in [("release_ms", ["3.50", "12.25"], "12.25", "3.5"), ("Sn", ["96.50", "3.5"], "96.5", "3.5"), ("fw_v", ["0.70", "0.65"], "0.7", "0.65"), ("S/N", ["9.80", "45.20"], "45.2", "9.8"), ("release", ["3.50", "12.25"], "12.25", "3.5")] {
        put(&d, "r.csv", &format!("relay,{head}\nK1,{}\nK2,{}\n", cells[0], cells[1]));
        let (code, rows, err) = ask(&d, &format!("select max(\"{head}\") as m, min(\"{head}\") as k from r"), &["r.csv"]);
        assert!(code == 0 && rows[1] == [most, least], "{head}: {code} {rows:?} {err}");
        let (done, said) = flow(&d, "\"r.csv\"", &format!("select max(\\\"{head}\\\") = {most} from r"));
        assert!(done, "{head}: {said}");
    }
    // Readings and a column with a unit stay numbers without a word: 21.0 with 3.00 and 20.50 with 2.50 are over 20 and 1, and so is 20.5 with
    // 1.10. 3 * 1000 + 5000 = 8000.
    put(&d, "x.csv", "x (mm),v\n20.5,1.10\n20.50,2.50\n21.0,3.00\n");
    let (code, n, err) = one(&d, "select count(*) * 1000 + 5000 as hits from x where \"x (mm)\" > 20 and v > 1", &["x.csv"]);
    assert!(code == 0 && n == "8000" && err.is_empty(), "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// 1.1 and 1.10 under a name that says nothing are one number, and the answer says so: 1 + 2 + 8 = 11 of 1.1, and 4 of 2.
#[test]
fn versions_under_a_name_that_says_nothing_are_numbers_with_a_note() {
    let d = folder("rev-clause");
    put(&d, "t.csv", "clause,n\n1.1,1\n1.10,2\n2.0,4\n1.1,8\n");
    let (code, rows, err) = ask(&d, "select clause, sum(n) as k from t group by clause order by k", &["t.csv"]);
    assert_eq!((code, rows[1..].to_vec()), (0, vec![vec!["2".to_string(), "4".into()], vec!["1.1".into(), "11".into()]]), "{err}");
    assert!(err.contains("clause of t is read as numbers, so 1.10 and 1.1 are one"), "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Versions of one kind say nothing of another: rev and serial beside a firmware 1.10 are asked for as numbers. 1.2 is over 1.1, once.
#[test]
fn a_firmware_does_not_make_text_of_a_revision() {
    let d = folder("rev-kinds");
    put(&d, "t.csv", "serial,rev,fw_version\n1,1.1,1.10\n2,1.2,1.1\n");
    let (code, n, err) = one(&d, "select count(*) as n from t where rev > 1.1 and serial > 1", &["t.csv"]);
    assert!(code == 0 && n == "1", "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A line with a title stands above the names, and commas make it as wide as the table. The engine took it for the names and counted the
/// names and the units as rows. There are four readings, and the largest is 4.48.
#[test]
fn a_title_above_the_names_and_the_units_is_no_heading() {
    let d = folder("units-title");
    put(&d, "e.csv", &format!("\"Scope A\",\n{SCOPE}"));
    let (code, rows, err) = ask(&d, "select count(*) as n, max(\"CH1\") as m from e", &["e.csv"]);
    assert!(code == 0 && rows[1] == ["4", "4.48"] && err.contains("line 3 of e"), "{code} {rows:?} {err}");
    // A line of another width is left out by one reader, so none of the two is trusted.
    put(&d, "torn.csv", &format!("{SCOPE}5,6,7\n"));
    let (code, _, err) = one(&d, "select count(*) as n from torn", &["torn.csv"]);
    assert!(code == 2, "{code} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Siglent writes Source over the time. The column is Second, as it was called before, and the names of the units still find their columns: the
/// largest of 1.0 and 2.0 is 2, under a limit of 5.
#[test]
fn a_column_is_still_found_by_its_unit() {
    let d = folder("units-source");
    let text = "Source,CH1\nSecond,Volt\n0,1.0\n1,2.0\n";
    put(&d, "s.csv", text);
    let s = Sheet::read(text.as_bytes()).unwrap();
    assert_eq!(s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Second", "CH1"]);
    assert_eq!((s.column("Volt"), s.column("CH1"), s.column("Second"), s.column("Ampere")), (Ok(Some(1)), Ok(Some(1)), Ok(Some(0)), Ok(None)));
    for (most, code) in [("5", 0), ("1.5", 1)] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"s.csv\"\n[table.column.Volt]\nmost = {most}\n"));
        let (got, o, e) = entropy(&d, &["report", "s.csv", "--to", &format!("s{code}.html")]);
        assert_eq!(got, code, "{most}: {o}{e}");
    }
    let (code, rows, err) = ask(&d, "select max(\"CH1\") as m, max(\"Second\") as t from s", &["s.csv"]);
    assert!(code == 0 && rows[1] == ["2", "1"], "{code} {rows:?} {err}");
    // Two channels in volts: the word fits both, so none is taken.
    let s = Sheet::read(b"X,CH1,CH2\nSecond,Volt,Volt\n0,1.0,3.0\n1,2.0,4.0\n").unwrap();
    assert!(s.column("Volt").is_err_and(|e| e.contains("CH1") && e.contains("CH2")));
    let _ = std::fs::remove_dir_all(&d);
}

/// The hint for the values is a command that can be run as it stands: it has the key, and a name with a space is in quotes.
#[test]
fn the_hint_for_the_values_has_the_key() {
    let d = folder("values-hint");
    put(&d, "a b.csv", "id,x\n1,2\n");
    put(&d, "c.csv", "id,x\n1,3\n");
    let (_, o, e) = entropy(&d, &["tables", "a b.csv", "c.csv", "--key", "id", "--values"]);
    assert!(e.contains("quarter diff \"a b.csv\" c.csv --key id --format json"), "{o}{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The questions that hold the revisions of built against those of obsolete. A hit is 1 * 1000 + 5000 = 6000, and none is 5000.
const HELD: [&str; 3] = [
    "select count(*) * 1000 + 5000 as hits from built where rev in (select rev from obsolete)",
    "select count(*) * 1000 + 5000 as hits from (select rev from built intersect select rev from obsolete) x",
    "select count(*) * 1000 + 5000 as hits from built b join obsolete o on b.rev = o.rev",
];

/// Part A is built to 2.0, and the list of obsolete revisions has "2.0" as text in a file of JSON or Parquet. That is one hit, so 6000, in either
/// order of the files, and the check that there is none does not pass. A list with 3.0 has no hit, so that check passes.
#[test]
fn a_whole_revision_is_found_in_json_and_parquet() {
    let d = folder("rev-other-files");
    put(&d, "built.csv", "pn,rev\nA,2.0\nB,1.10\n");
    put(&d, "o.csv", "pn,rev\nA,2.0\nC,B\nD,C\n");
    let (code, o, e) = entropy(&d, &["sql", "select pn, rev from o", "o.csv", "--to", "obsolete.parquet"]);
    assert!(code == 0, "{o}{e}");
    put(&d, "obsolete.jsonl", "{\"pn\":\"A\",\"rev\":\"2.0\"}\n");
    let none = "select count(*) = 0 from built where rev in (select rev from obsolete)";
    for list in ["obsolete.jsonl", "obsolete.parquet"] {
        for q in HELD {
            for files in [["built.csv", list], [list, "built.csv"]] {
                let (code, n, err) = one(&d, q, &files);
                assert!(code == 0 && n == "6000", "{q} {files:?}: {code} {n} {err}");
            }
        }
        let (done, said) = flow(&d, &format!("\"built.csv\", \"{list}\""), none);
        assert!(!done && said.contains("false"), "{list}: {said}");
    }
    put(&d, "obsolete.jsonl", "{\"pn\":\"A\",\"rev\":\"3.0\"}\n");
    let (done, said) = flow(&d, "\"built.csv\", \"obsolete.jsonl\"", none);
    assert!(done, "{said}");
    // A list that is asked alone keeps what it has: one row with 3.0.
    let (code, n, err) = one(&d, "select count(*) as n from obsolete where rev = '3.0'", &["obsolete.jsonl"]);
    assert!(code == 0 && n == "1", "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A table of a database, a column whose name says nothing of versions, and numbers that the question makes text of keep their 2.0. Part A is a
/// hit in each and would not be found, so the answer says so and the check that there is none does not pass. With 3.0 there is no hit, and it passes.
#[test]
fn a_whole_revision_that_stays_2_0_is_said() {
    let d = folder("rev-two-ways");
    put(&d, "built.csv", "pn,rev\nA,2.0\nB,1.10\n");
    put(&d, "o.csv", "pn,rev\nA,2.0\nC,B\nD,C\n");
    let (code, o, e) = entropy(&d, &["put", "select pn, rev from o", "o.csv", "--into", "lab.sqlite", "--table", "old"]);
    assert!(code == 0, "{o}{e}");
    put(&d, "n.csv", "pn,rev\nA,2.0\nC,1.2\n");
    let (code, o, e) = entropy(&d, &["sql", "select pn, rev from n", "n.csv", "--to", "numbers.parquet"]);
    assert!(code == 0, "{o}{e}");
    put(&d, "olds.csv", "item,obsolete\nA,2.0\nC,B\nD,C\n");
    for (file, q) in [
        ("lab.sqlite", "select count(*) = 0 from built where rev in (select rev from old)"),
        ("lab.sqlite", "select count(*) = 0 from built b join old o on b.pn || b.rev = o.pn || o.rev"),
        ("olds.csv", "select count(*) = 0 from built where rev in (select obsolete from olds)"),
        ("olds.csv", "select count(*) = 0 from (select rev from built intersect select obsolete from olds) x"),
        ("olds.csv", "select count(*) = 0 from built b join olds o on b.rev = o.obsolete"),
        ("numbers.parquet", "select count(*) = 0 from built where rev in (select cast(rev as varchar) from numbers)"),
    ] {
        let (_, _, err) = one(&d, q, &["built.csv", file]);
        assert!(err.contains("written in two ways"), "{q}: {err}");
        let (done, said) = flow(&d, &format!("\"built.csv\", \"{file}\""), q);
        assert!(!done && said.contains("written in two ways"), "{q}: {said}");
    }
    put(&d, "olds.csv", "item,obsolete\nA,3.0\nC,B\nD,C\n");
    let (done, said) = flow(&d, "\"built.csv\", \"olds.csv\"", "select count(*) = 0 from built where rev in (select obsolete from olds)");
    assert!(done, "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

/// V_fw and I_fw are a forward voltage and a forward current. They stay numbers with a note: 10.20 is more than 9.80, and 1.20 than 1.10. The
/// firmware of a board is one of versions: 1.10 there is not 1.1, so 0 * 1000 + 5000 = 5000.
#[test]
fn a_forward_voltage_is_no_firmware() {
    let d = folder("rev-forward");
    put(&d, "v.csv", "led,V_fw,I_fw\nD1,9.80,1.10\nD2,10.20,1.20\n");
    for (head, most) in [("V_fw", "10.2"), ("I_fw", "1.2")] {
        let (code, n, err) = one(&d, &format!("select max(\"{head}\") as m from v"), &["v.csv"]);
        assert!(code == 0 && n == most && err.contains(&format!("{head} of v is read as numbers")), "{head}: {code} {n} {err}");
    }
    for head in ["board_fw", "fw"] {
        put(&d, "draw.csv", &format!("pn,{head}\nX1,1.10\n"));
        put(&d, "built.csv", &format!("pn,{head}\nX1,1.1\n"));
        let (code, n, err) = one(&d, &format!("select count(*) * 1000 + 5000 as hits from draw d join built b on d.pn = b.pn and d.{head} = b.{head}"), &["draw.csv", "built.csv"]);
        assert!(code == 0 && n == "5000", "{head}: {code} {n} {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// degC, Vdc and dBV are units as well, also beside one that is written out. There are three readings, so 3 * 1000 = 3000, and the largest is 21.5.
/// MA over a state TX is a row with a blank, and Vdc beside a number is one too: 2 rows in both.
#[test]
fn a_row_with_deg_c_or_vdc_is_one_of_units() {
    let d = folder("units-known");
    for (time, unit) in [("Second", "degC"), ("s", "degC"), ("Second", "Vdc"), ("s", "Vdc"), ("Second", "dBV")] {
        let text = format!("Time,T1\n{time},{unit}\n0,20.5\n1,21.0\n2,21.5\n");
        put(&d, "t.csv", &text);
        let (code, rows, err) = ask(&d, "select count(*) * 1000 as n, max(\"T1\") as m from t", &["t.csv"]);
        assert!(code == 0 && rows.get(1).is_some_and(|r| *r == ["3000", "21.5"]) && err.contains("units"), "{time},{unit}: {code} {rows:?} {err}");
        let s = Sheet::read(text.as_bytes()).unwrap();
        assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("Time", time), ("T1", unit)]);
    }
    put(&d, "states.csv", "state,qty\nMA,\nTX,5\n");
    put(&d, "kinds.csv", "kind,n\nVdc,3\ndegC,5\n");
    for t in ["states", "kinds"] {
        let (code, n, err) = one(&d, &format!("select count(*) as n from {t}"), &[format!("{t}.csv").as_str()]);
        assert!(code == 0 && n == "2" && !err.contains("units"), "{t}: {code} {n} {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The brackets of Rev (PCB) say which revision is meant, and hold no unit. A drawing at 1.10 and a part built to 1.1 are two: 0 * 1000 + 5000 =
/// 5000, and a new table keeps 1.10. The revolutions of rev (rpm) are measured: 10.20 is more than 9.80, and nothing is said of them.
#[test]
fn a_word_in_brackets_behind_rev_is_no_unit() {
    let d = folder("rev-brackets");
    for head in ["Rev (PCB)", "Revision [HW]"] {
        put(&d, "draw.csv", &format!("pn,{head}\nX1,1.10\n"));
        put(&d, "built.csv", &format!("pn,{head}\nX1,1.1\n"));
        let q = format!("select count(*) * 1000 + 5000 as hits from draw d join built b on d.pn = b.pn and d.\"{head}\" = b.\"{head}\"");
        for files in [["draw.csv", "built.csv"], ["built.csv", "draw.csv"]] {
            let (code, n, err) = one(&d, &q, &files);
            assert!(code == 0 && n == "5000", "{head} {files:?}: {code} {n} {err}");
        }
        let (code, o, e) = entropy(&d, &["sql", "select * from draw", "draw.csv", "--to", "out.csv"]);
        assert_eq!((code, std::fs::read_to_string(d.join("out.csv")).unwrap()), (0, format!("pn,{head}\nX1,1.10\n")), "{head}: {o}{e}");
        std::fs::remove_file(d.join("out.csv")).unwrap();
    }
    put(&d, "t.csv", "run,rev (rpm)\n1,9.80\n2,10.20\n");
    let (code, n, err) = one(&d, "select max(\"rev (rpm)\") as m from t", &["t.csv"]);
    assert!(code == 0 && n == "10.2" && err.is_empty(), "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A first reading that says NA, N/A or a dash is a row and no unit, in any spelling. There are four, so 4 * 1000 = 4000, and with NA or a dash
/// the capability is not checked and names the cell. nA is a unit: three readings are under it, so 3000.
#[test]
fn a_first_reading_of_na_is_no_unit() {
    let d = folder("units-na");
    let rows: String = (1..=39).map(|i| format!("{}\n", 9 + i % 3)).collect();
    for cell in ["NA", "-"] {
        put(&d, "r.csv", &format!("x\n{cell}\n{rows}"));
        let (code, o, e) = entropy(&d, &["capability", "r.csv", "x", "--least", "4", "--most", "16"]);
        let said = o + &e;
        assert!(code == 5 && said.contains("Not checked") && said.contains(&format!("(\"{cell}\")")), "{cell}: {code} {said}");
    }
    for cell in ["NA", "N/A", "n/a", "nan", "null", "None", "-", "NA,NA", "N/A,N/A"] {
        let two = cell.contains(',');
        put(&d, "v.csv", &if two { format!("v,w\n{cell}\n12,1\n11,2\n13,3\n") } else { format!("v\n{cell}\n12\n11\n13\n") });
        let (code, n, err) = one(&d, "select count(*) * 1000 as n from v", &["v.csv"]);
        assert!(code == 0 && n == "4000" && !err.contains("units"), "{cell}: {code} {n} {err}");
    }
    for cell in ["na", "none", "NONE", "Null", "--", "\u{2013}"] {
        let s = Sheet::read(format!("v\n{cell}\n12\n11\n13\n").as_bytes()).unwrap();
        assert_eq!((s.rows, s.columns[0].name.as_str(), s.columns[0].unit.as_str()), (4, "v", ""), "{cell}");
    }
    put(&d, "v.csv", "v\nnA\n12\n11\n13\n");
    let (code, n, err) = one(&d, "select count(*) * 1000 as n from v", &["v.csv"]);
    assert!(code == 0 && n == "3000" && err.contains("v in nA"), "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The case of a unit counts in a row of units. KPA is a site here with nothing measured, so there are 4 rows and 4000. Beside a unit, N/A or a
/// dash says that a column has none: three readings are under degC and N/A, under s and N/A, and under s and a dash.
#[test]
fn a_unit_in_a_row_of_units_has_its_case() {
    let d = folder("units-case");
    for site in ["KPA", "NA"] {
        put(&d, "sites.csv", &format!("site,lot,qty\n{site},,\nA7,1,5\nB7,2,6\n9C,3,7\n"));
        let (code, n, err) = one(&d, "select count(*) * 1000 as n from sites", &["sites.csv"]);
        assert!(code == 0 && n == "4000" && !err.contains("units"), "{site}: {code} {n} {err}");
    }
    for (row, unit) in [("degC,N/A", "degC"), ("Second,NA", "Second"), ("s,N/A", "s"), ("s,-", "s"), ("VDC,-", "VDC"), ("VOLT,", "VOLT")] {
        let text = format!("T1,count\n{row}\n20.5,1\n21.0,2\n21.5,3\n");
        put(&d, "t.csv", &text);
        let (code, rows, err) = ask(&d, "select count(*) * 1000 as n, max(\"T1\") as m from t", &["t.csv"]);
        assert!(code == 0 && rows.get(1).is_some_and(|r| *r == ["3000", "21.5"]) && err.contains("units"), "{row}: {code} {rows:?} {err}");
        let s = Sheet::read(text.as_bytes()).unwrap();
        assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("T1", unit), ("count", "")], "{row}");
    }
    // A heading may have its unit in other letters: the revolutions of rev (RPM) are measured, and 10.20 is more than 9.80.
    put(&d, "t.csv", "run,rev (RPM)\n1,9.80\n2,10.20\n");
    let (code, n, err) = one(&d, "select max(\"rev (RPM)\") as m from t", &["t.csv"]);
    assert!(code == 0 && n == "10.2" && err.is_empty(), "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Only V, I, Vf or If alone before fw make a forward voltage or current of it. Every other name that ends in fw is firmware, in which 1.10 is
/// not 1.1: 0 * 1000 + 5000 = 5000. vf_fw and If_fw stay numbers with a note: 10.20 is more than 9.80, and 1.20 than 1.10.
#[test]
fn only_v_or_i_before_fw_is_forward() {
    let d = folder("rev-forward-only");
    for head in ["uC_fw", "slot_a_fw", "bank_b_fw", "IoT_fw", "a_fw", "slot_v_fw", "load_fw"] {
        put(&d, "draw.csv", &format!("pn,{head}\nX1,1.10\n"));
        put(&d, "built.csv", &format!("pn,{head}\nX1,1.1\n"));
        let (code, n, err) = one(&d, &format!("select count(*) * 1000 + 5000 as hits from draw d join built b on d.pn = b.pn and d.\"{head}\" = b.\"{head}\""), &["draw.csv", "built.csv"]);
        assert!(code == 0 && n == "5000", "{head}: {code} {n} {err}");
    }
    put(&d, "v.csv", "led,vf_fw,If_fw\nD1,9.80,1.10\nD2,10.20,1.20\n");
    for (head, most) in [("vf_fw", "10.2"), ("If_fw", "1.2")] {
        let (code, n, err) = one(&d, &format!("select max(\"{head}\") as m from v"), &["v.csv"]);
        assert!(code == 0 && n == most && err.contains(&format!("{head} of v is read as numbers")), "{head}: {code} {n} {err}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A name that begins with V_fw or I_fw is a forward voltage or current too, whatever stands behind it: 10.20 is over 3.5 and 3.40 is not, so
/// one row holds, and the largest is 10.2. With rev at its end it counts versions, and 1.10 is not 1.1: 0 * 1000 + 5000 = 5000.
#[test]
fn a_forward_voltage_with_words_behind_it_stays_a_number() {
    let d = folder("rev-forward-max");
    for head in ["V_fw_max", "V_fw_typ", "I_fw_avg", "V_fw_1", "Vf_fw_max"] {
        put(&d, "led.csv", &format!("part,{head}\nD1,3.40\nD2,10.20\n"));
        let (code, n, err) = one(&d, &format!("select count(*) * 1000 + 5000 as over from led where \"{head}\" > 3.5"), &["led.csv"]);
        assert!(code == 0 && n == "6000", "{head}: {code} {n} {err}");
        let (code, n, err) = one(&d, &format!("select max(\"{head}\") as m from led"), &["led.csv"]);
        assert!(code == 0 && n == "10.2", "{head}: {code} {n} {err}");
    }
    put(&d, "draw.csv", "pn,V_fw_rev\nX1,1.10\n");
    put(&d, "built.csv", "pn,V_fw_rev\nX1,1.1\n");
    let (code, n, err) = one(&d, "select count(*) * 1000 + 5000 as hits from draw d join built b on d.pn = b.pn and d.\"V_fw_rev\" = b.\"V_fw_rev\"", &["draw.csv", "built.csv"]);
    assert!(code == 0 && n == "5000", "{code} {n} {err}");
    let _ = std::fs::remove_dir_all(&d);
}
