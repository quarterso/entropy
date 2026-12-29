//! The parts of a lot in the window: the list, the click, the column that is chosen for a tab, and the saved report.

use std::path::PathBuf;

use entropy::by_part::Answer;
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use quarter_report::Cell;

use crate::first_open::{dir, open};
use crate::state::Show;

/// The bore lies between 9.98 and 10.02, a band of 0.04. A2 is 0.01 over: 25 %. A4 is 0.03 over: 75 %. A3 has no reading.
const LOT: &str = "serial,bore\nA1,10.00\nA2,10.03\nA3,\nA4,10.05\nA5,10.02\n";

fn lot(name: &str, part: &str) -> (PathBuf, PathBuf) {
    let d = dir(name);
    std::fs::write(d.join("lot.csv"), LOT).unwrap();
    std::fs::write(d.join("checks.toml"), format!("[[table]]\nfiles = \"lot.csv\"\n{part}[table.column.bore]\nleast = 9.98\nmost = 10.02\n")).unwrap();
    let f = d.join("lot.csv");
    (d, f)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    cx.run_until_parked();
}

/// The worst part is the first of the list, and a click on it shows its row, which is the fourth.
#[gpui::test]
fn the_window_lists_the_bad_parts_and_a_click_goes_to_the_row(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-parts", "part = \"serial\"\n");
    let (s, cx) = open(vec![f], cx);
    let (line, names, row) = s.read_with(cx, |s, _| {
        let p = s.tables[0].parts.as_ref().expect("the checks name a part column");
        (p.line(), p.list.iter().map(|x| x.part.clone()).collect::<Vec<_>>(), p.list[0].row)
    });
    assert_eq!((line.as_str(), row), ("2 of 5 parts good, 2 bad, 1 not checked.", 3));
    assert_eq!(names, ["A4", "A2", "A3", "A1", "A5"]);
    s.update(cx, |s, cx| {
        s.show = Show::Plot;
        cx.notify();
    });
    cx.run_until_parked();
    click("part-0", cx);
    assert!(s.read_with(cx, |s, _| s.show == Show::Rows), "the rows are in front");
    let _ = std::fs::remove_dir_all(d);
}

/// The checks name no part column. One is chosen in the window: it is for this tab, the page says so, and checks.toml stays as it was.
#[gpui::test]
fn a_part_column_is_chosen_in_the_window_for_this_tab(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-choose", "");
    let before = std::fs::read(d.join("checks.toml")).unwrap();
    let (s, cx) = open(vec![f.clone()], cx);
    assert!(s.read_with(cx, |s, _| s.tables[0].parts.is_none()));
    click("part-column", cx);
    click("part-by-serial", cx);
    let (count, own, said) = s.read_with(cx, |s, _| {
        let p = s.tables[0].parts.as_ref().expect("the parts are listed");
        (p.count(Answer::Bad), p.own, p.notes().join(" "))
    });
    assert!(count == 2 && own && said.contains("chosen in the window for this tab"), "{count} {own} {said}");
    assert_eq!(std::fs::read(d.join("checks.toml")).unwrap(), before);
    // The file is another one now: what was good is not known to be, and what is bad stays bad.
    std::fs::write(&f, LOT.replace("10.00", "10.01")).unwrap();
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    let now = s.read_with(cx, |s, _| { let p = s.tables[0].parts.as_ref().unwrap(); (p.count(Answer::Good), p.count(Answer::Bad), p.count(Answer::NotChecked), p.for_every_part.join(" ")) });
    assert!((now.0, now.1, now.2) == (0, 2, 3) && now.3.contains("changed on disk"), "{now:?}");
    let _ = std::fs::remove_dir_all(d);
}

/// The table Parts of a saved report: a row for each limit that was broken, with how far, and on the page and in the workbook.
#[gpui::test]
fn the_report_names_each_bad_serial(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-report", "part = \"serial\"\nlearned = true\n");
    let (s, cx) = open(vec![f], cx);
    let r = s.read_with(cx, |s, _| crate::table_out::table_report(&s.tables[0]));
    let parts = r.parts.iter().find_map(|p| match p { quarter_report::Part::Table(t) if t.title == "Parts" => Some(t.clone()), _ => None }).expect("a table Parts");
    assert_eq!(parts.head, ["serial", "Result", "Characteristic", "Value", "Limit", "Over", "Percent of the band", "Reason"]);
    assert_eq!(parts.rows[0], [Cell::from("A4"), Cell::from("FAIL"), Cell::from("bore"), Cell::Shown(10.05, "10.05".into()), Cell::Shown(10.02, "10.02".into()), Cell::Shown(0.03, "0.03".into()), Cell::Shown(75., "75".into()), Cell::from("Upper limit. Row 4.")]);
    assert_eq!(parts.rows.iter().map(|r| r[..2].to_vec()).collect::<Vec<_>>(), [["A4", "FAIL"], ["A2", "FAIL"], ["A3", "Not checked"], ["A1", "PASS"], ["A5", "PASS"]].map(|r| r.map(Cell::from).to_vec()));
    let page = quarter_report::page::page(&r);
    assert!(page.contains("A2") && page.contains("A4") && page.contains("2 of 5 parts good, 2 bad, 1 not checked.") && page.contains(entropy::rules::LEARNED), "{page}");
    assert!(quarter_report::book::book(&r).is_ok());
    let _ = std::fs::remove_dir_all(d);
}

/// A flight log is no lot: its checks name no part column, so there is one button in the line of the checks and no box. The box comes
/// when a person asks for it, and the button is in it then.
#[gpui::test]
fn a_table_that_is_no_lot_has_no_box_of_parts(cx: &mut TestAppContext) {
    let d = dir("lot-none");
    let f = d.join("flight.csv");
    std::fs::write(&f, "time,amps\n0,10\n1,12\n2,11\n").unwrap();
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"flight.csv\"\n[table.column.amps]\nmost = 40\n").unwrap();
    let (s, cx) = open(vec![f], cx);
    assert!(s.read_with(cx, |s, _| matches!(s.tables[0].checks, Some(Ok(_))) && s.tables[0].parts.is_none()));
    assert!(cx.debug_bounds("parts-box").is_none() && cx.debug_bounds("part-column").is_some());
    click("part-column", cx);
    assert!(cx.debug_bounds("parts-box").is_some() && cx.debug_bounds("part-by-amps").is_some());
    let _ = std::fs::remove_dir_all(d);
}

/// Row 2 has nothing in it, and Max is 0.03 over 10.02. The window shows the first line and the first four notes, and the page has them too.
#[gpui::test]
fn the_window_names_an_empty_row_and_a_result_past_a_limit(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-named", "part = \"serial\"\n");
    std::fs::write(&f, "serial,bore\nA1,10.00\n,\nA2,10.01\nMax,10.05\n").unwrap();
    let (s, cx) = open(vec![f], cx);
    let (line, notes, page) = s.read_with(cx, |s, _| {
        let p = s.tables[0].parts.as_ref().expect("the checks name a part column");
        (p.line(), p.notes(), quarter_report::page::page(&crate::table_out::table_report(&s.tables[0])))
    });
    assert_eq!(line, "The table fails its checks. 2 of 2 parts good, 0 bad, 0 not checked. Row 4 (Max) does not meet a rule and is not counted as a part.");
    assert!(notes.len() <= 4 && notes.iter().any(|n| n.contains("Row 2 has no reading, so one may be missing there.")), "{notes:?}");
    assert!(page.contains("The table fails its checks.") && page.contains("Row 2 has no reading, so one may be missing there."), "{page}");
    let _ = std::fs::remove_dir_all(d);
}

/// A table of words. A1 has two rows, and row 4 is empty, so a reading of A2 may be missing. The window left the row out and called A2 good.
#[gpui::test]
fn the_window_keeps_an_empty_row_of_a_table_of_words(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-words", "");
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"lot.csv\"\npart = \"serial\"\n[table.column.result]\none_of = [\"PASS\"]\nempty = 100\n").unwrap();
    std::fs::write(&f, "serial,result\nA1,PASS\n,PASS\nA2,PASS\n,\nA3,PASS\n").unwrap();
    let (s, cx) = open(vec![f], cx);
    let line = s.read_with(cx, |s, _| s.tables[0].parts.as_ref().expect("the checks name a part column").line());
    assert_eq!(line, "2 of 3 parts good, 0 bad, 1 not checked.");
    let _ = std::fs::remove_dir_all(d);
}

/// Every check of the table passes, because it may have blank cells. A3 has no reading, so the report has a line that is not checked.
#[gpui::test]
fn a_report_is_no_pass_while_a_part_is_open(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-open", "part = \"serial\"\n");
    std::fs::write(&f, "serial,bore\nA1,10.00\nA2,10.01\nA3,\n").unwrap();
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"lot.csv\"\npart = \"serial\"\n[table.column.bore]\nleast = 9.98\nmost = 10.02\nempty = 100\n").unwrap();
    let (s, cx) = open(vec![f], cx);
    let r = s.read_with(cx, |s, _| crate::table_out::table_report(&s.tables[0]));
    let open: Vec<&str> = r.verdicts.iter().filter(|v| v.answer != quarter_report::Answer::Held).map(|v| v.what.as_str()).collect();
    assert_eq!(open, ["every part was checked"]);
    // The list of what is not checked names the part that is open.
    assert!(r.skipped.iter().any(|x| x.0 == "A3"), "{:?}", r.skipped);
    let _ = std::fs::remove_dir_all(d);
}

/// 0001 to 0020 without 0007 are 19 boards, and 0003 is there once more in row 20. Every check holds, and the note stands under that line
/// and in the saved report. A list of five gets none.
#[gpui::test]
fn the_window_names_serials_that_are_twice_or_missing(cx: &mut TestAppContext) {
    let (d, f) = lot("lot-twice", "");
    let rows: String = (1..=20).filter(|n| *n != 7).chain([3]).map(|n| format!("{n:04},10.0{}\n", n % 2)).collect();
    std::fs::write(&f, format!("serial,bore\n{rows}")).unwrap();
    let (s, cx) = open(vec![f.clone()], cx);
    let (holds, note, page) = s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        (t.checks.as_ref().unwrap().as_ref().unwrap().1.iter().all(|f| f.holds), t.listed.clone().unwrap_or_default(), quarter_report::page::page(&crate::table_out::table_report(t)))
    });
    assert!(holds && note.contains("1 value is in more than one row: 0003 (rows 3 and 20).") && note.contains("1 of them is not in the column: 0007."), "{note}");
    assert!(page.contains("1 of them is not in the column: 0007."), "{page}");
    assert!(cx.debug_bounds("serials-note").is_some(), "the note is drawn");
    // The rows are as they were read, and the checks ask for it now: there is nothing more to say.
    std::fs::write(d.join("checks.toml"), "[[table]]\nfiles = \"lot.csv\"\nrows = 20\n[table.column.serial]\nunique = true\n").unwrap();
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    assert!(s.read_with(cx, |s, _| s.tables[0].listed.is_none()));
    let _ = std::fs::remove_dir_all(d);
}
