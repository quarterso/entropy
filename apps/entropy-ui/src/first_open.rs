//! What a person meets who opens Entropy for the first time with tables of measurements and limits.

use std::path::{Path, PathBuf};

use gpui::{Entity, TestAppContext, VisualTestContext, px};

use crate::state::{Entropy, Show};

pub fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-first-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn open<'a>(files: Vec<PathBuf>, cx: &'a mut TestAppContext) -> (Entity<Entropy>, &'a mut VisualTestContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(move |window, cx| Entropy::new(files, window, cx));
    cx.run_until_parked();
    (s, cx)
}

/// Save the table as CSV, the way the menu does it, and give back what was written.
pub fn export(s: &Entity<Entropy>, to: &Path, cx: &mut VisualTestContext) -> String {
    s.update_in(cx, |s, w, cx| s.command("file.save-answer", w, cx));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt(), "the export asks CSV or Parquet; said instead: {:?}", s.read_with(cx, |s, _| s.notice.clone()));
    cx.simulate_prompt_answer("CSV");
    cx.run_until_parked();
    let to_given = to.to_path_buf();
    cx.simulate_new_path_selection(move |_| Some(to_given));
    cx.run_until_parked();
    std::fs::read_to_string(to).unwrap_or_else(|e| panic!("{e}; said: {:?}", s.read_with(cx, |s, _| s.notice.clone())))
}

/// Forty diameters around 10 mm that lie well inside 9.9 to 10.1.
fn diameters() -> String {
    let mut text = "part,diameter (mm)\n".to_string();
    for i in 0..40 {
        let p = (f64::from((i * 17) % 40) + 0.5) / 40.;
        text += &format!("P{i},{:.4}\n", 10. + 0.01 * (p / (1. - p)).ln());
    }
    text
}

/// What the window says about the diameter: capability, mean on target, values outside, checks that hold.
fn verdicts(s: &Entity<Entropy>, cx: &mut VisualTestContext) -> (bool, bool, usize, bool) {
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        let cap = t.cap.as_ref().expect("on").as_ref().expect("worked out").judge(entropy::capability::REQUIRED);
        let mean = t.mean.as_ref().expect("on").as_ref().expect("worked out").judge();
        let outside = t.hist.as_ref().expect("on").as_ref().expect("worked out").outside();
        // The target is judged by the mean above. The checks of the table say so, as Not checked.
        let checks = &t.checks.as_ref().expect("checks").as_ref().expect("read").1;
        (matches!(cap, entropy::capability::Judgement::Pass { .. }), matches!(mean, entropy::mean::Judgement::Pass { .. }), outside, checks.iter().filter(|f| !f.rule.contains("is on target")).all(|f| f.holds))
    })
}

#[gpui::test]
fn another_unit_on_the_screen_changes_no_verdict(cx: &mut TestAppContext) {
    let dir = dir("units");
    let file = dir.join("lot.csv");
    std::fs::write(&file, diameters()).unwrap();
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"lot.csv\"\n[table.column.diameter]\nleast = 9.9\nmost = 10.1\ntarget = 10.0\n").unwrap();
    let (s, cx) = open(vec![file], cx);
    s.update(cx, |s, cx| s.change(cx, |t| { t.picked = 1; t.cap_on = true; t.mean_on = true; t.hist_on = true; }));
    cx.run_until_parked();
    let before = verdicts(&s, cx);
    assert_eq!(before, (true, true, 0, true), "in mm everything holds");
    let mm = s.read_with(cx, |s, _| s.tables[0].sheet.columns[1].numbers().unwrap().to_vec());
    for unit in ["cm", "in"] {
        s.update(cx, |s, cx| s.convert(1, unit, cx));
        cx.run_until_parked();
        assert_eq!(verdicts(&s, cx), before, "shown in {unit}, against limits written in mm");
    }
    s.update(cx, |s, cx| s.convert(1, "mm", cx));
    cx.run_until_parked();
    assert_eq!(s.read_with(cx, |s, _| s.tables[0].sheet.columns[1].numbers().unwrap().to_vec()), mm, "back in mm the values are those of the file");
    let _ = std::fs::remove_dir_all(dir);
}

/// A zip with nothing packed, enough for a workbook.
fn zip(parts: &[(&str, String)]) -> Vec<u8> {
    let crc = |b: &[u8]| !b.iter().fold(!0u32, |c, x| (0..8).fold(c ^ u32::from(*x), |c, _| (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))));
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, text) in parts {
        let at = out.len() as u32;
        let (sum, len, name_len) = (crc(text.as_bytes()), text.len() as u32, name.len() as u16);
        let mut shared = Vec::new();
        shared.extend([20u16, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
        shared.extend([sum, len, len].iter().flat_map(|v| v.to_le_bytes()));
        shared.extend([name_len, 0].iter().flat_map(|v| v.to_le_bytes()));
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(&shared);
        out.extend(name.bytes());
        out.extend(text.bytes());
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(&shared);
        central.extend([0u16, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
        central.extend([0u32, at].iter().flat_map(|v| v.to_le_bytes()));
        central.extend(name.bytes());
    }
    let (start, size, n) = (out.len() as u32, central.len() as u32, parts.len() as u16);
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u16, 0, n, n].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([size, start].iter().flat_map(|v| v.to_le_bytes()));
    out.extend(0u16.to_le_bytes());
    out
}

/// A workbook of one sheet. "n:5" is a number, anything else is words.
fn workbook(rows: &[&[&str]]) -> Vec<u8> {
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let data: String = rows.iter().enumerate().map(|(y, r)| format!("<row r=\"{}\">{}</row>", y + 1, r.iter().enumerate().map(|(x, s)| {
        let at = format!("{}{}", entropy::workbook::letters(x), y + 1);
        match s.strip_prefix("n:") {
            Some(v) => format!("<c r=\"{at}\"><v>{v}</v></c>"),
            None => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{s}</t></is></c>"),
        }
    }).collect::<String>())).collect();
    zip(&[
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"s1\"/></sheets></workbook>".into()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/>")),
        ("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{data}</sheetData></worksheet>")),
    ])
}

#[gpui::test]
fn an_excel_file_is_held_against_its_checks_when_it_opens(cx: &mut TestAppContext) {
    let dir = dir("excel");
    let file = dir.join("lot.xlsx");
    std::fs::write(&file, workbook(&[&["part", "diameter (mm)"], &["A", "n:10"], &["B", "n:10.02"], &["C", "n:10.3"]])).unwrap();
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"lot.xlsx\"\n[table.column.diameter]\nmost = 10.1\n").unwrap();
    let (s, cx) = open(vec![file.clone()], cx);
    let (rows, checks, hash) = s.read_with(cx, |s, _| (s.tables[0].sheet.rows, s.tables[0].checks.clone(), s.tables[0].hash.clone()));
    assert_eq!(rows, 3, "the workbook is read");
    let all = checks.expect("the checks of its folder are run").expect("and read").1;
    assert!(all.iter().any(|f| !f.holds && !f.not_checked && f.rows == [2]), "row 3 is over the limit: {all:?}");
    assert_eq!(hash, Some(quarter_report::sha256(&std::fs::read(&file).unwrap())), "a report cites the bytes that were read");
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn an_example_and_an_excel_sheet_can_be_exported(cx: &mut TestAppContext) {
    let dir = dir("export");
    let file = dir.join("lot.xlsx");
    std::fs::write(&file, workbook(&[&["part", "diameter (mm)"], &["A", "n:10"], &["B", "n:10.02"]])).unwrap();
    let (s, cx) = open(vec![file], cx);
    let text = export(&s, &dir.join("sheet.csv"), cx);
    assert!(text.lines().next().is_some_and(|l| l.contains("part") && l.contains("diameter (mm)")), "{text}");
    assert!(text.contains("10.02"), "{text}");
    s.update(cx, |s, cx| s.open_sample(entropy::sample::SAMPLES.iter().find(|x| x.id == "spring").unwrap(), cx));
    cx.run_until_parked();
    let text = export(&s, &dir.join("spring.csv"), cx);
    assert!(text.lines().next().is_some_and(|l| l.contains("length (mm)") && l.contains("force (N)")), "{text}");
    assert_eq!(text.lines().count(), 26, "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn dates_stay_dates_in_the_rows_and_in_an_export(cx: &mut TestAppContext) {
    let dir = dir("dates");
    let file = dir.join("log.csv");
    std::fs::write(&file, "time,load (N)\n2026-12-01 08:00:00,1.5\n2026-12-01 08:00:10,2.5\n2026-12-02 09:30:00,3.5\n").unwrap();
    let (s, cx) = open(vec![file], cx);
    let shown = s.read_with(cx, |s, _| (0..3).map(|r| { let t = &s.tables[0].sheet; t.shown(&t.columns[0], r) }).collect::<Vec<_>>());
    assert_eq!(shown, ["2026-12-01 08:00:00", "2026-12-01 08:00:10", "2026-12-02 09:30:00"]);
    // A file has a T between the day and the time, as ISO 8601 writes it.
    let text = export(&s, &dir.join("out.csv"), cx);
    assert!(text.contains("2026-12-01T08:00:10,") && text.contains("2026-12-02T09:30:00,"), "{text}");
    assert!(text.lines().next().is_some_and(|l| l.contains("load (N)")), "the unit stays: {text}");
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn a_menu_offers_only_what_does_something(cx: &mut TestAppContext) {
    let (s, cx) = open(vec![], cx);
    let dead = |s: &Entity<Entropy>, ids: &[&'static str], cx: &mut VisualTestContext| s.read_with(cx, |s, _| ids.iter().copied().filter(|id| s.in_menu(id)).collect::<Vec<_>>());
    assert_eq!(dead(&s, &["run.ask", "run.all", "run.flow", "run.stop", "view.curves", "view.rows", "view.spectrum", "view.models", "view.fit", "file.close", "file.checks", "file.save-answer"], cx), Vec::<&str>::new(), "on the start page");
    s.update(cx, |s, cx| s.open_sample(entropy::sample::SAMPLES.iter().find(|x| x.id == "spring").unwrap(), cx));
    cx.run_until_parked();
    // An example is no file, so no checks can be kept beside it. Stop ends a query here.
    assert_eq!(dead(&s, &["run.all", "run.flow", "file.checks"], cx), Vec::<&str>::new(), "on a table");
    let live = ["file.open", "run.ask", "run.stop", "view.rows", "view.fit", "file.close", "file.save-answer", "app.settings", "help.about"];
    assert_eq!(dead(&s, &live, cx), live, "what works on a table is offered");
    s.update(cx, |s, cx| s.change(cx, |t| { t.picked = 1; t.cap_on = true; }));
    cx.run_until_parked();
    let said = s.read_with(cx, |s, _| s.tables[0].cap.clone().expect("on").expect_err("no limits"));
    assert!(!said.contains("Create checks"), "there is no such button for an example: {said}");
}

#[gpui::test]
fn at_the_smallest_window_nothing_is_cut_off(cx: &mut TestAppContext) {
    let dir = dir("narrow");
    let file = dir.join("lot.csv");
    std::fs::write(&file, diameters()).unwrap();
    let (s, cx) = open(vec![file], cx);
    cx.simulate_resize(gpui::size(px(960.), px(600.)));
    cx.run_until_parked();
    let tabs = cx.debug_bounds("show-tabs").expect("Curves, Rows, Spectrum, Models");
    let middle = cx.debug_bounds("work-middle").expect("the region of the table");
    assert!(tabs.right() <= middle.right(), "Models is cut off: the tabs end at {:?}, the region at {:?}", tabs.right(), middle.right());
    s.update(cx, |s, cx| { s.show = Show::Models; s.draw(cx); cx.notify(); });
    cx.run_until_parked();
    let out = cx.debug_bounds("models-out").expect("where the models are told");
    assert!(out.size.width >= px(330.), "the models have {:?}", out.size.width);
    let _ = std::fs::remove_dir_all(dir);
}
