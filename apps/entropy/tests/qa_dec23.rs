//! The findings of the QA pass of 23 December 2026. Every expected value is worked out beside the test.

use entropy::rules::{self, Rules};
use entropy::sheet::Sheet;

mod close_common;

fn held(rules: &str, csv: &str) -> Vec<rules::Finding> {
    let r = Rules::read(&format!("[[table]]\nfiles = \"*\"\n{rules}")).unwrap();
    rules::check(&r.tables[0], &Sheet::read(csv.as_bytes()).unwrap())
}

/// The shipped example fill-off.csv is 0.9 g over its target, and its checks name the target alone. `check` judges no
/// target, so it made no finding at all, and the sum of none was "All 0 checks passed".
#[test]
fn checks_that_judge_nothing_are_never_passed() {
    let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mean/fill-off.csv");
    let (_, all) = rules::file(&f, rules::read).unwrap();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!((all[0].rule.as_str(), all[0].holds, all[0].not_checked), ("fill is on target 500", false, true));
    assert_eq!(rules::sum(&all), "Not everything was checked: 0 of 1 checks passed, 1 not checked");
    // Fits are judged elsewhere too.
    let all = held("[table.column.x]\nfit_r2 = 0.9\nfit_residual = 1.0\n", "x\n1\n2\n");
    assert_eq!(rules::sum(&all), "Not everything was checked: 0 of 2 checks passed, 2 not checked");
    // Only a column that may be absent, and is: nothing was looked at.
    let all = held("[table.column.gone]\noptional = true\nmost = 1\n", "x\n1\n2\n");
    assert_eq!(rules::sum(&all), "Not everything was checked: 0 of 1 checks passed, 1 not checked");
    // A column that is only named is asked to be there, and it is.
    let all = held("[table.column.x]\n", "x\n1\n2\n");
    assert_eq!(rules::sum(&all), "All 1 checks passed");
}

/// A column of numbers with a word in it: `one_of` and `unique` skipped the word as if the cell were empty.
#[test]
fn one_of_and_unique_look_at_cells_that_are_no_numbers() {
    // Four numbers and ERR, the fifth row.
    let all = held("[table.column.state]\none_of = [\"1\", \"2\"]\n", "state\n1\n2\n1\n2\nERR\n");
    assert_eq!(rules::told(&all), "state is one of 1, 2: no. Row 5 has ERR.");
    assert_eq!(all[0].rows, [4]);
    // Eight serials and A9 twice, in rows 9 and 10.
    let all = held("[table.column.serial]\nunique = true\n", "serial\n1\n2\n3\n4\n5\n6\n7\n8\nA9\nA9\n");
    assert_eq!(rules::told(&all), "serial has no duplicates: no. Row 10 has A9.");
    // 007 and 7 are two serials as they are written, and one twice is one twice.
    let all = held("[table.column.serial]\nunique = true\n", "serial\n007\n7\n8\n");
    assert_eq!(rules::sum(&all), "All 1 checks passed");
}

/// Two columns of one name: the first alone was held against the rule, and 100 in the second passed `most = 40`.
#[test]
fn a_name_that_stands_twice_is_not_checked() {
    let all = held("[table.column.amps]\nmost = 40\n", "amps (A),amps (mA)\n1,100\n");
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].not_checked && !all[0].holds && all[0].detail.contains("\"amps (A)\", \"amps (mA)\""), "{all:?}");
}

/// 1,250 in a file with semicolons is read as 1.25, and it may be 1250: 1300 rpm passed `most = 1000` without a word.
#[test]
fn a_number_that_may_be_a_thousand_times_as_large_is_not_checked() {
    for (head, csv) in [("half steps", "t;rpm\n0.5;1,250\n1.0;1,300\n"), ("whole numbers", "n;rpm\n1;1,250\n2;1,300\n"), ("commas between cells", "n,rpm\n1,\"1,250\"\n2,\"1,300\"\n"), ("another column decides", "t;rpm\n0,5;1.250\n0,6;1.300\n")] {
        // The five rules on the values, and that the column holds numbers.
        let all = held("[table.column.rpm]\nleast = 0\nmost = 1000000\nrises = true\ngap = 100000\nunique = true\n", csv);
        let open: Vec<&str> = all.iter().filter(|f| f.not_checked).map(|f| f.rule.as_str()).collect();
        assert_eq!(open, ["rpm ≥ 0", "rpm ≤ 1000000", "rpm rises", "rpm has no gap larger than 100000", "rpm has no duplicates"], "{head}: {all:?}");
        assert!(all.iter().all(|f| f.holds != f.not_checked), "{head}: {all:?}");
        assert!(all.iter().filter(|f| f.not_checked).all(|f| f.detail.contains("No cell of the column shows")), "{head}: {all:?}");
    }
    // A cell that can only have a decimal comma settles its column: 1.3 is judged.
    let all = held("[table.column.rpm]\nmost = 1000\n", "t;rpm\n0.5;1,25\n1.0;1,300\n");
    assert_eq!(rules::sum(&all), "All 2 checks passed", "{all:?}");
    // The other column of the same file is judged as before.
    let all = held("[table.column.n]\nmost = 2\n", "n;rpm\n1;1,250\n2;1,300\n");
    assert_eq!(rules::sum(&all), "All 2 checks passed", "{all:?}");
}

/// 3,451 V is over 3.45 V as 3.451 and as 3451: that row fails whichever way it is read. The least passes either way, and still
/// nothing passes on a number that is in doubt.
#[test]
fn a_number_that_breaks_its_limit_both_ways_fails() {
    let csv = "board;rail (V)\n1;3,328\n2;3,451\n3;3,290\n";
    let all = held("[table.column.rail]\nleast = 3.15\nmost = 3.45\n", csv);
    let of = |rule: &str| all.iter().find(|f| f.rule == rule).unwrap_or_else(|| panic!("no {rule}: {all:?}"));
    let most = of("rail ≤ 3.45");
    assert!(!most.holds && !most.not_checked && most.rows == [1] && most.detail.contains("Row 2 has"), "{most:?}");
    assert!(of("rail ≥ 3.15").not_checked, "{all:?}");
    // Read as 3451 it would be over, and as 3.451 it is not: nobody can say.
    let all = held("[table.column.rail]\nmost = 4\n", csv);
    assert!(all.iter().any(|f| f.rule == "rail ≤ 4" && f.not_checked), "{all:?}");
}

/// The same on the command line: `check` and the commands that judge one column end with 5 and say both readings.
#[test]
fn the_commands_do_not_judge_a_number_that_may_be_a_thousand_times_as_large() {
    use close_common::{entropy, folder, put};
    let d = folder("doubt");
    let rows: String = (0..30).map(|i| format!("{i};1,2{:02}\n", 10 + i * 7 % 30)).collect();
    let f = put(&d, "run.csv", &format!("n;rpm\n{rows}"));
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.rpm]\nmost = 1000\n");
    let f = f.as_str();
    for args in [vec!["check", f], vec!["capability", f, "rpm", "--least", "0", "--most", "1000"], vec!["mean", f, "rpm", "--target", "1.2"], vec!["hist", f, "rpm", "--usl", "1000"], vec!["percentile", f, "rpm"]] {
        let (code, out, err) = entropy(&d, &args);
        assert_eq!(code, 5, "{args:?}: {out}{err}");
        assert!(out.contains("The other way, 1,210 is 1210") && !out.contains("PASS"), "{args:?}: {out}{err}");
    }
}

/// Lot 007 passed 20 times and lot 7 failed 20 times. As one lot "7" there was nothing to compare.
#[test]
fn counts_and_ab_keep_the_lots_007_and_7_apart() {
    use close_common::{entropy, folder, put};
    let d = folder("lots");
    let f = put(&d, "lots.csv", &format!("lot,result\n{}{}", "007,pass\n".repeat(20), "7,fail\n".repeat(20)));
    for args in [&["counts", f.as_str(), "--row", "lot", "--col", "result"][..], &["ab", f.as_str(), "--group", "lot", "--result", "result", "--event", "fail"][..]] {
        let (code, out, err) = entropy(&d, args);
        assert!(code == 1 && out.contains("007"), "{args:?}: {code} {out}{err}");
    }
}

/// The window writes an export and then carries the notes of its sources into it, as `entropy sql --to` does. Without
/// the note, a cleaned table passes for what was measured. The window's own call is not run here.
#[test]
fn a_note_of_a_source_is_carried_into_an_export_and_stops_a_pass() {
    let d = std::env::temp_dir().join(format!("entropy-qa-carry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (clean, out) = (d.join("clean.csv"), d.join("out.csv"));
    std::fs::write(&clean, "# entropy changed this table: 1 row left out\nx\n10\n11\n12\n").unwrap();
    std::fs::write(&out, "x\n10\n11\n12\n").unwrap();
    assert_eq!(entropy::tidy::carry(std::slice::from_ref(&clean), &out), Ok(None));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "# entropy changed this table: 1 row left out\nx\n10\n11\n12\n");
    let s = Sheet::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(s.changed.as_deref(), Some("1 row left out"));
    // A Parquet file holds no such line, and that is said.
    let lost = entropy::tidy::carry(std::slice::from_ref(&clean), &d.join("out.parquet")).unwrap().unwrap();
    assert!(lost.contains("1 row left out") && lost.contains("lost"), "{lost}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A table without a file, such as one with predictions, says itself what Entropy changed in it. Beside its file it is said once.
#[test]
fn what_a_table_says_that_was_changed_is_carried_without_its_file() {
    let d = std::env::temp_dir().join(format!("entropy-qa-carry-sheet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (clean, out) = (d.join("clean.csv"), d.join("out.csv"));
    let whole = "# entropy changed this table: 1 row left out\nx\n10\n11\n12\n";
    std::fs::write(&clean, whole).unwrap();
    let s = Sheet::read(whole.as_bytes()).unwrap();
    for from in [vec![], vec![clean.clone()], vec![d.join("gone.csv")]] {
        std::fs::write(&out, "x\n10\n11\n12\n").unwrap();
        assert_eq!(entropy::tidy::carry_sheet(&from, s.changed.as_deref(), &out, None), Ok(None));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), whole, "{from:?}");
    }
    let lost = entropy::tidy::carry_sheet(&[], s.changed.as_deref(), &d.join("out.parquet"), None).unwrap().unwrap();
    assert!(lost.contains("1 row left out") && lost.contains("lost"), "{lost}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A file that ends inside its last number (12.5 written, 12 kept) was exported with a line end after the 12, and the
/// copy passed every check. The copy now says on top what was not read, so nothing on it is passed.
#[test]
fn an_export_of_a_cut_table_is_never_judged_as_whole() {
    let d = std::env::temp_dir().join(format!("entropy-qa-gap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (cut, out) = (d.join("cut.csv"), d.join("out.csv"));
    std::fs::write(&cut, "amps\n30\n12").unwrap();
    let gap = entropy::tidy::gap_of(&cut).expect("no line end after the last number");
    assert!(gap.contains("row 2 of amps"), "{gap}");
    std::fs::write(&out, "amps\n30\n12\n").unwrap();
    assert_eq!(entropy::tidy::carry_with(&[], &out, Some(&gap)), Ok(None));
    let s = Sheet::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!((s.rows, s.columns[0].numbers().unwrap()), (2, &[30., 12.][..]));
    assert!(s.changed.as_deref().is_some_and(|c| c.contains("not read whole")), "{:?}", s.changed);
    let r = Rules::read("[[table]]\nfiles = \"*\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let all = rules::check(&r.tables[0], &s);
    assert!(all.iter().all(|f| f.not_checked), "{all:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Export as CSV wrote `time,amps` for `time (s),amps (mA)`, and the units were gone.
#[cfg(feature = "sql")]
#[test]
fn an_export_keeps_the_units_in_the_names() {
    let s = Sheet::read(b"time (s),amps (mA),n\n0,5,1\n1,6,2\n").unwrap();
    let (columns, _, _) = s.export_columns();
    assert_eq!(columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["time (s)", "amps (mA)", "n"]);
    // A column that is written as text keeps its unit too, and a column of dates gets none.
    let s = Sheet::read(b"when,v [V]\n2026-12-13T10:00:00,1\n2026-12-13T10:00:01,<0.5\n2026-12-13T10:00:02,2\n2026-12-13T10:00:03,3\n2026-12-13T10:00:04,4\n").unwrap();
    let (columns, _, as_text) = s.export_columns();
    assert_eq!((columns[0].name.as_str(), columns[1].name.as_str(), as_text), ("when", "v (V)", vec!["v".to_string()]));
}

/// latency (45, high 50) is in a.csv and in one of the two runs of side B. It was "same: 2 metrics".
#[test]
fn a_metric_that_one_run_lost_is_not_checked() {
    use entropy::runs::{MetricStatus, RunMetrics, RunsOptions, compare_runs};
    let run = |n: &str, t: &str| RunMetrics::from_csv(n, t).unwrap();
    let both = "name,value,high\nlatency,45,50\nacc,0.9,\n";
    let r = compare_runs(&[run("a.csv", both)], &[run("b1.csv", both), run("b2.csv", "name,value,high\nacc,0.9,\n")], RunsOptions::default());
    let l = r.get("latency").unwrap();
    assert_eq!((&l.status, l.note.as_deref()), (&MetricStatus::NotChecked, Some("missing in b2.csv")));
    assert_eq!(r.get("acc").unwrap().status, MetricStatus::Same);
    assert_eq!(r.verdict, "same where checked: 0 moved, 0 added, 0 removed, 1 not checked");
    assert_eq!(r.exit_code().code(), 5);
}

/// x goes 0 to 10 and back to 0 in steps of 2: sixteen points. Laid on an even grid that was one point long, and the
/// loop over pieces of one point never moved.
#[test]
fn a_sweep_up_and_down_has_no_spectrum() {
    let t: Vec<f64> = (0..=10).chain([8, 6, 4, 2, 0]).map(f64::from).collect();
    let v: Vec<f64> = (0..16).map(f64::from).collect();
    assert_eq!(entropy::spectrum::spectrum(&t, &v), Err("the time does not increase".to_string()));
    // 0, 1, 1, 2, 2 ... 8: nine places on the grid, too few.
    let t: Vec<f64> = (0..16).map(|i| f64::from((i + 1) / 2)).collect();
    assert!(entropy::spectrum::spectrum(&t, &v).unwrap_err().contains("at least 16"));
}

/// A pipeline with a command needs a folder that the person trusted; one with questions alone does not.
#[test]
fn a_pipeline_with_a_command_needs_a_trusted_folder() {
    use entropy::flow::{Flow, needs_trust_by};
    let run = Flow::read_text("name = \"x\"\n[[step]]\nname = \"a\"\nrun = \"echo x\"\n").unwrap();
    let ask = Flow::read_text("name = \"x\"\n[[step]]\nname = \"a\"\nfrom = [\"a.csv\"]\ncheck = \"select true\"\n").unwrap();
    let here = std::path::Path::new(".");
    assert_eq!(needs_trust_by(&run, here, &|_| false), Some(vec!["echo x".to_string()]));
    assert_eq!(needs_trust_by(&run, here, &|_| true), None);
    assert_eq!(needs_trust_by(&ask, here, &|_| false), None);
}

/// Unit 1001 failed on 03/04/2026 and passed on 02/05/2026. Day first that is 3 April and 2 May: first pass 0, final 1.
/// Month first it is the other way round, and it was said with no word of doubt.
#[test]
fn dates_that_may_be_either_way_round_are_not_checked_in_a_yield() {
    use entropy::yields::{Ask, of_sheet};
    let ask = |time, week| Ask { serial: "serial", result: "result", reason: None, by: None, week, time, other_below: 0. };
    let s = Sheet::read(b"serial,time,result\n1001,03/04/2026,fail\n1001,02/05/2026,pass\n").unwrap();
    for a in [ask(Some("time"), None), ask(None, Some("time"))] {
        let y = of_sheet(&s, &a).unwrap();
        assert!(y.not_checked.iter().any(|n| n.contains("March 4 or April 3")), "{:?}", y.not_checked);
    }
    // A day over 12 settles it.
    let s = Sheet::read(b"serial,time,result\n1001,13/04/2026,fail\n1001,02/05/2026,pass\n").unwrap();
    let y = of_sheet(&s, &ask(Some("time"), None)).unwrap();
    assert_eq!((y.all.first_pass, y.all.final_pass, y.not_checked.len()), (0, 1, 0), "{:?}", y.not_checked);
}

/// `pd.DataFrame(np.array([[5.1,5.2],[5.3,5.4]]))` comes from the notebook as the names "", "0", "1" and two rows. The
/// names were read as a third row of numbers, and the columns were called Column 1 to 3.
#[test]
fn names_that_are_numbers_stay_names_in_a_table_of_a_notebook() {
    let text = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let s = Sheet::of_cells(&text(&["", "0", "1"]), &[text(&["0", "5.1", "5.2"]), text(&["1", "5.3", "5.4"])]).unwrap();
    assert_eq!(s.rows, 2);
    assert_eq!(s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Column 1", "0", "1"]);
    assert_eq!(s.columns[1].numbers().unwrap(), [5.1, 5.3]);
    assert_eq!(s.columns[2].numbers().unwrap(), [5.2, 5.4]);
    // A first row of words is a row, and a unit at the end of a name is its unit.
    let s = Sheet::of_cells(&text(&["serial", "amps (A)"]), &[text(&["OVLD", "x,y"]), text(&["1001", "2.5"])]).unwrap();
    assert_eq!((s.rows, s.columns[1].name.as_str(), s.columns[1].unit.as_str()), (2, "amps", "A"));
    assert_eq!(s.columns[1].text(0), "x,y");
}

/// A log that lost its last bytes (12.5 kept as 12), named .log: the SQL engine read it and judged it. It is read as the
/// window reads it now, which says what it saw. So are .lvm, .asc and .prn.
#[test]
fn a_cut_file_of_another_name_is_seen_to_be_cut() {
    let d = std::env::temp_dir().join(format!("entropy-qa-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for name in ["run.log", "run.lvm", "run.asc", "run.prn"] {
        std::fs::write(d.join(name), "amps\n30\n12").unwrap();
        let s = rules::read(&d.join(name)).unwrap();
        assert_eq!((s.rows, s.torn), (2, Some(("amps".to_string(), 2))), "{name}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A workbook of two columns: amps 1 and 50, and their parts. It went to the SQL engine and ended in an error about CSV.
#[test]
fn a_workbook_is_checked_as_the_window_checks_it() {
    use std::io::Write;
    let d = std::env::temp_dir().join(format!("entropy-qa-xlsx-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"s1\"/></sheets></workbook>".to_string()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/>")),
        ("xl/worksheets/sheet1.xml", "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>amps</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>part</t></is></c></row><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"B2\" t=\"inlineStr\"><is><t>K1</t></is></c></row><row r=\"3\"><c r=\"A3\"><v>50</v></c><c r=\"B3\" t=\"inlineStr\"><is><t>K2</t></is></c></row></sheetData></worksheet>".to_string()),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    std::fs::write(d.join("w.xlsx"), z.finish().unwrap().into_inner()).unwrap();
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"w.xlsx\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let (_, all) = rules::file(&d.join("w.xlsx"), rules::read).unwrap();
    assert!(all.iter().any(|f| f.rule == "amps ≤ 40" && !f.holds && !f.not_checked && f.rows == [1]), "{all:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// `amps` 1 and 45, cut after the 4: the check "no more than 40" passed on it. The engine is stood in for, as it is the
/// table that is refused before it is asked.
#[test]
fn a_pipeline_asks_nothing_of_a_cut_table() {
    use entropy::flow::{self, Ask, Flow, State};
    let d = std::env::temp_dir().join(format!("entropy-qa-flowcut-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = Flow::read_text("name = \"x\"\n[[step]]\nname = \"limit\"\nfrom = [\"log.csv\"]\ncheck = \"select max(amps) <= 40 from log\"\n").unwrap();
    let ask: Ask = std::sync::Arc::new(|_: &[std::path::PathBuf], _: &str, _: Option<&std::path::Path>, _: &flow::Over| Ok::<String, String>("true".to_string()));
    let run = |text: &str| {
        std::fs::write(d.join("log.csv"), text).unwrap();
        flow::run(&f, &d, &ask, &Default::default(), &mut |_| {}).steps.remove(0)
    };
    let cut = run("amps\n1\n4");
    assert!(cut.state == State::Failed && cut.said.contains("may be cut"), "{}", cut.said);
    assert_eq!(run("amps\n1\n4\n").state, State::Done);
    let _ = std::fs::remove_dir_all(&d);
}

/// The first unit failed with OVLD on both readings. Its row was taken for the header: the columns were called 1001,
/// OVLD and OVLD 2, and the failed unit was gone.
#[test]
fn a_first_row_of_mostly_words_is_a_row() {
    for (csv, rows) in [("serial,volts,amps\n1001,OVLD,OVLD\n1002,3.3,0.1\n", 2), ("serial,volts,amps\n1000,OVLD,OVLD\n1001,OVLD,OVLD\n1002,3.3,0.1\n", 3)] {
        let s = Sheet::read(csv.as_bytes()).unwrap();
        assert_eq!(s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["serial", "volts", "amps"]);
        assert_eq!(s.rows, rows);
        assert_eq!(s.columns[1].text(0), "OVLD");
    }
}

/// A tab file: 1.250 alone can be 1250 or 1.25, and 12.5 in another column shows that the point is the decimal sign.
#[test]
fn a_decimal_sign_shown_elsewhere_in_the_file_settles_three_decimals() {
    for by in ['\t', ' ', '|'] {
        let s = Sheet::read(format!("volts{by}temp\n3.300{by}12.5\n3.301{by}12.6\n").as_bytes()).unwrap();
        assert_eq!(s.columns[0].numbers().unwrap(), [3.3, 3.301], "{by:?}");
    }
    // Nothing anywhere shows it: not read, and said. Both signs are shown: the same.
    for text in ["volts\tamps\n3.300\t1.250\n3.301\t1.251\n", "volts\ta\tb\n3.300\t1.5\t2,5\n3.301\t1.5\t2,5\n"] {
        let s = Sheet::read(text.as_bytes()).unwrap();
        assert!(s.columns[0].numbers().unwrap().iter().all(|x| x.is_nan()) && s.columns[0].odd == 2, "{text:?}");
    }
}

/// A command of the built program, in a folder of its own with one file.
#[cfg(feature = "sql")]
fn run(tag: &str, csv: &str, args: &[&str]) -> (i32, String) {
    let d = std::env::temp_dir().join(format!("entropy-qa-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.csv"), csv).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(&d).output().unwrap();
    let _ = std::fs::remove_dir_all(&d);
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

/// One FAIL, one PASS and two N/A: 1 of 2 was tested and failed, and it was said to be 1 of 4.
#[cfg(feature = "sql")]
#[test]
fn a_result_of_na_is_not_counted_as_tested_and_good() {
    for na in ["N/A", "-"] {
        let (code, out) = run("rate", &format!("unit,result\nA,FAIL\nB,PASS\nC,{na}\nD,{na}\n"), &["rate", "a.csv", "--result", "result", "--event", "FAIL"]);
        assert!(code == 5 && out.contains("row 3 has no result"), "{code} {out}");
    }
}

/// 1000 mV before and 1.0 V after is no change, and was a mean difference of -999.
#[cfg(feature = "sql")]
#[test]
fn paired_columns_in_two_units_are_not_compared() {
    let (code, out) = run("paired", "before (mV),after (V)\n1000,1.0\n1001,1.2\n1002,0.9\n", &["paired", "a.csv", "before", "after"]);
    assert!(code == 5 && out.contains("not in one unit") && !out.contains("Mean difference"), "{code} {out}");
}

/// A folder above says `most = 40`. A new checks.toml learned from a table that holds 52 would be nearer, and pass it.
#[test]
fn checks_of_a_folder_above_are_not_hidden_by_new_ones() {
    let d = std::env::temp_dir().join(format!("entropy-qa-parent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("day")).unwrap();
    std::fs::write(d.join("day/a.csv"), "amps\n52\n").unwrap();
    assert_eq!(rules::not_to_write(&d.join("day/a.csv")), None);
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"*.csv\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let why = rules::not_to_write(&d.join("day/a.csv")).expect("the folder above speaks of it");
    assert!(why.contains("already has checks"), "{why}");
    let _ = std::fs::remove_dir_all(&d);
}

/// `unit = "°C"` saved as ANSI is the byte B0, which is no UTF-8. The file was passed by, and a looser one above was used.
#[test]
fn checks_that_are_not_utf8_are_said() {
    let d = std::env::temp_dir().join(format!("entropy-qa-ansi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("day")).unwrap();
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"*.csv\"\n").unwrap();
    std::fs::write(d.join("day/checks.toml"), b"[[table]]\nfiles = \"a.csv\"\n[table.column.t]\nunit = \"\xb0C\"\n").unwrap();
    let e = rules::find(&d.join("day/a.csv")).expect("there are checks").expect_err("that cannot be used");
    assert!(e.contains("not UTF-8"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// `sql ... log.csv --to log.csv` replaced the log by the filtered rows, and `learn --save` wrote over the table too.
#[cfg(feature = "sql")]
#[test]
fn sql_and_learn_do_not_write_over_a_file() {
    let d = std::env::temp_dir().join(format!("entropy-qa-over-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let log = "amps,v\n10,1\n50,2\n";
    std::fs::write(d.join("log.csv"), log).unwrap();
    for args in [
        &["sql", "select * from log where amps < 40", "log.csv", "--to", "log.csv"][..],
        &["learn", "log.csv", "--tell", "v", "--save", "log.csv"][..],
        &["learn", "log.csv", "--tell", "v", "--c", "log.csv"][..],
    ] {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(&d).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&o.stderr).contains("already exists"), "{args:?}");
        assert_eq!(std::fs::read_to_string(d.join("log.csv")).unwrap(), log, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// SN1 failed at 10:00 and passed at 11:00, written below the pass. The serials are words, so the dates stayed words and
/// `--time` refused the file.
#[test]
fn a_tester_file_of_words_is_ordered_by_its_dates() {
    use entropy::yields::{Ask, of_sheet};
    let s = entropy::lists::read_any("t.csv", b"serial,time,result\nSN1,2026-12-01 11:00,PASS\nSN1,2026-12-01 10:00,FAIL\n").unwrap();
    let y = of_sheet(&s, &Ask { serial: "serial", result: "result", reason: None, by: None, week: None, time: Some("time"), other_below: 0. }).unwrap();
    assert_eq!((y.all.units, y.all.first_pass, y.all.final_pass, y.not_checked.len()), (1, 0, 1, 0), "{:?}", y.not_checked);
}

/// `pd.array([1, None], dtype="Int64")` holds pd.NA, which answers `x != x` with a value that is neither yes nor no:
/// the cell failed. A table that answers as pandas does stands in for it, so that no pandas is needed, only Python.
#[test]
fn a_missing_value_of_pandas_is_an_empty_cell_of_the_notebook() {
    let worker = include_str!("../src/worker.py");
    let table = &worker[worker.find("def _table(").unwrap()..worker.find("def _variables(").unwrap()];
    let fake = r#"
class NA:
    def __ne__(self, other): return self
    def __bool__(self): raise TypeError("boolean value of NA is ambiguous")
class Index(list):
    name = None
class Frame:
    columns = ["a"]
    def __init__(self, rows): self.rows, self.index = rows, Index(range(len(rows)))
    def __len__(self): return len(self.rows)
    def head(self, n): return self
    def itertuples(self, index): return iter(self.rows)
    def isna(self): return Frame([tuple(isinstance(x, NA) for x in r) for r in self.rows])
Frame.__module__ = "pandas.fake"
print(_table(Frame([(1,), (NA(),)]))["rows"])
"#;
    let python = if cfg!(windows) { "python" } else { "python3" };
    // On Windows `python` can be a program that gets a Python the first time, and says so where the answer is read.
    std::process::Command::new(python).args(["-I", "-c", "pass"]).output().expect("Python runs");
    let o = std::process::Command::new(python).args(["-I", "-c", &format!("{table}{fake}")]).output().expect("Python runs");
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "[['0', '1'], ['1', '']]", "{}", String::from_utf8_lossy(&o.stderr));
}

/// `select count(*) from log where amps > 40` with one bad row answers 1, and it was "Passed".
#[test]
fn a_check_that_counts_one_bad_row_is_not_passed() {
    use entropy::flow::{self, Ask, Flow, State};
    let f = Flow::read_text("name = \"x\"\n[[step]]\nname = \"limit\"\ncheck = \"select count(*) from log where amps > 40\"\n").unwrap();
    for (answer, want) in [("1", State::Failed), ("true", State::Done), ("false", State::Failed)] {
        let ask: Ask = std::sync::Arc::new(move |_: &[std::path::PathBuf], _: &str, _: Option<&std::path::Path>, _: &flow::Over| Ok::<String, String>(answer.to_string()));
        let r = flow::run(&f, &std::env::temp_dir(), &ask, &Default::default(), &mut |_| {});
        assert_eq!(r.steps[0].state, want, "{answer}");
    }
}
