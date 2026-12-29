//! Faults that a read-through of the window found, each with the input that showed it.

use std::path::PathBuf;

use entropy::mean::Judgement;
use entropy::sheet::Sheet;
use gpui::TestAppContext;
use quarter_report::{Cell, Part, Report, Table as ReportTable};

use crate::state::{Entropy, Page, Show, Table};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Forty readings around 105, spread as a bell: 103 to 107.
fn around_105() -> Vec<f64> {
    [103., 104., 104., 105., 105., 105., 105., 106., 106., 107.].repeat(4)
}

/// checks.toml says most = 40 in the unit of the file, mA. Shown in A the readings are 0.105, and 105 mA is still over
/// 40 mA: nothing may turn into a pass.
#[gpui::test]
fn hunt_a_converted_column_is_held_against_converted_limits(cx: &mut TestAppContext) {
    let dir = folder("units");
    let file = dir.join("data.csv");
    std::fs::write(&file, format!("amps (mA)\n{}", around_105().iter().map(|v| format!("{v}\n")).collect::<String>())).unwrap();
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"data.csv\"\n[table.column.amps]\nmost = 40\ntarget = 105\nfit_residual = 0.5\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    s.update(cx, |s, cx| s.change(cx, |t| (t.cap_on, t.hist_on, t.mean_on, t.model) = (true, true, true, Some(0))));
    s.update(cx, |s, cx| s.convert(0, "A", cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert!((t.sheet.columns[0].numbers().unwrap()[0] - 0.103).abs() < 1e-12);
        // 0.105 A against an upper limit of 0.040 A: Cpk is below zero.
        let cap = t.cap.as_ref().unwrap().as_ref().unwrap();
        assert!((cap.most.unwrap() - 0.04).abs() < 1e-12, "{:?}", cap.most);
        assert_eq!(cap.judge(entropy::capability::REQUIRED).word(), "FAIL");
        assert_eq!(t.hist.as_ref().unwrap().as_ref().unwrap().above, 40);
        // The target of 105 mA is 0.105 A, the mean of the readings.
        let mean = t.mean.as_ref().unwrap().as_ref().unwrap();
        assert!(matches!(mean.judge(), Judgement::Pass { .. }), "{:?}", mean.judge());
        // A residual of about 1.1 mA against at most 0.5 mA.
        let lines = Entropy::fit_judged(t).expect("a fit");
        let residual = lines.iter().find(|l| !l.least).unwrap();
        assert!((residual.limit.unwrap() - 0.0005).abs() < 1e-12, "{:?}", residual.limit);
        assert!(matches!(residual.judgement, Judgement::Fail { .. }), "{:?}", residual.judgement);
    });
    // Run the checks again: all 40 rows are still over the limit.
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    let all = s.read_with(cx, |s, _| s.tables[0].checks.clone()).unwrap().unwrap().1;
    let most = all.iter().find(|f| f.rule == "amps ≤ 40").unwrap_or_else(|| panic!("{all:?}"));
    assert!(!most.holds && most.rows.len() == 40, "{most:?}");
    // Back in mA the numbers are those of the file, to the last digit.
    s.update(cx, |s, cx| s.convert(0, "mA", cx));
    assert_eq!(s.read_with(cx, |s, _| s.tables[0].sheet.columns[0].numbers().unwrap().to_vec()), around_105());
    let _ = std::fs::remove_dir_all(&dir);
}

/// An Excel workbook is held against the checks of its folder, as a CSV file is.
#[gpui::test]
fn hunt_a_workbook_is_held_against_its_checks(cx: &mut TestAppContext) {
    let dir = folder("workbook");
    let file = dir.join("bench.xlsx");
    let amps = ReportTable { title: "bench".into(), head: vec!["amps".into()], rows: [12., 52., 15.].iter().map(|v| vec![Cell::Value(*v, "")]).collect() };
    let book = quarter_report::book::book(&Report { title: "bench".into(), parts: vec![Part::Sheet(amps)], ..Report::default() }).unwrap();
    std::fs::write(&file, book).unwrap();
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"*.xlsx\"\n[table.column.amps]\nmost = 40\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let all = s.tables[0].checks.clone().expect("the workbook was checked").expect("the checks were read").1;
        let most = all.iter().find(|f| f.rule == "amps ≤ 40").unwrap_or_else(|| panic!("{all:?}"));
        // 52 stands in the second row of the table.
        assert!(!most.holds && !most.not_checked && most.rows == [1], "{most:?}");
        // The other sheets are not held against them, and that is said: never a pass.
        assert!(s.tables.len() > 1);
        for other in &s.tables[1..] {
            let all = other.checks.clone().expect("said").expect("said").1;
            assert!(!all.is_empty() && all.iter().all(|f| f.not_checked && !f.holds), "{}: {all:?}", other.name);
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same question asked again on a Parquet file reads the file again: its checks are run again on what was read, and
/// the report cites those bytes.
#[gpui::test]
fn hunt_asking_again_keeps_the_checks_and_the_hash(cx: &mut TestAppContext) {
    let dir = folder("again");
    let file = dir.join("run.parquet");
    let write = |amps: &[f64]| {
        let l = quarter_query::Lake::new().unwrap();
        let t = l.add_cells(&dir.join("made.csv"), &[quarter_query::Column { name: "amps".into(), kind: "Float64".into(), cells: quarter_query::Cells::Numbers(amps.to_vec()) }]).unwrap();
        l.write(&format!("select * from {}", t.name), &file).unwrap();
    };
    write(&[52., 12.]);
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"run.parquet\"\n[table.column.amps]\nmost = 40\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    let failed = |s: &Entropy| s.tables[0].checks.as_ref().is_some_and(|c| c.as_ref().is_ok_and(|c| c.1.iter().any(|f| f.rule == "amps ≤ 40" && !f.holds)));
    assert!(s.read_with(cx, |s, _| failed(s)), "it fails when it is opened");
    s.update(cx, |s, cx| s.ask(0, cx));
    cx.run_until_parked();
    assert!(s.read_with(cx, |s, _| failed(s)), "and it still fails when the question is asked again");
    // The file is written anew: the answer is of the new bytes, and so are the hash and the checks.
    write(&[10., 12., 14.]);
    s.update(cx, |s, cx| s.ask(0, cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert_eq!(t.sheet.rows, 3);
        assert_eq!(t.hash.as_deref(), Some(quarter_report::sha256(&std::fs::read(&file).unwrap()).as_str()));
        let all = t.checks.clone().expect("checked").unwrap().1;
        assert!(all.iter().all(|f| f.holds), "{all:?}");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The answer to a question over a text file that is open is saved with the word null where the file has a dash. As an empty cell it would pass
/// a check.
#[gpui::test]
fn hunt_a_saved_answer_keeps_the_mark_of_the_file(cx: &mut TestAppContext) {
    let dir = folder("marks");
    let file = dir.join("runs.csv");
    std::fs::write(&file, "id,x\n1,10\n2,-\n3,11\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    let lake = s.update(cx, |s, _| s.sql.lake().unwrap());
    let to = dir.join("saved.csv");
    let (n, notes) = entropy::xlsx_out::answer(&lake, "select * from runs", &to).unwrap();
    assert!(n == 3 && notes.iter().any(|n| n == entropy::xlsx_out::MARKED), "{notes:?}");
    let text = std::fs::read_to_string(&to).unwrap();
    assert!(text.lines().nth(2).unwrap().ends_with(",null"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 1200 readings around 10 against 4 and 16, spread as a bell, and 1 in 40 of them is empty (NULL). `entropy capability` reads the whole table of
/// a SQLite file and says PASS. The window asked for the first 1000 rows as a query, so it said Not checked. A query that a person wrote, and
/// a text file with the word OVER asked as a whole, still need a reason: in the answer of the engine OVER looks like an empty cell.
#[gpui::test]
fn hunt_a_sqlite_table_has_the_answer_of_the_command_line(cx: &mut TestAppContext) {
    use quarter_query::{Value, put::{How, sqlite}};
    let dir = folder("sqlite");
    let file = dir.join("lab.sqlite");
    let columns = [("id".to_string(), "Int64".to_string()), ("x".to_string(), "Float64".to_string())];
    // 9, 10 and 11 equally often are clearly not normal in 1170 readings (Jarque-Bera 110), and no capability is judged on them. These are near
    // the normal curve (Jarque-Bera 1.5, p 0.47), with Cpk 1.62 and Ppk 1.64. The NaN is the empty cell.
    let bell = [10., 10., 10., 9., 12., 8., 10., 9., f64::NAN, 10., 13., 12., 10., 10., 10., 10., 11., 9., 9., 10., 10., 9., 11., 9., 11., 10., 10., 7., 11., 11., 11., 8., 10., 9., 11., 12., 10., 9., 8., 11.];
    let rows: Vec<Vec<Value>> = (1..=1200u32).map(|i| vec![Value::Number(f64::from(i)), Some(bell[i as usize % 40]).filter(|x| !x.is_nan()).map_or(Value::Empty, Value::Number)]).collect();
    sqlite(&file, "runs", &columns, &rows, How::New).unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    let answers = |cx: &mut gpui::VisualTestContext| {
        s.update(cx, |s, cx| {
            s.show = Show::Plot;
            s.change(cx, |t| t.picked = 1);
            s.change(cx, |t| {
                (t.cap_on, t.hist_on) = (true, true);
                (t.typed.least, t.typed.most) = ("4".into(), "16".into());
            });
        });
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            let cap = t.cap.as_ref().unwrap().as_ref().unwrap();
            let word = cap.judge(1.33).word();
            assert_eq!(Entropy::cap_said(t, cap, 1.33).0, word, "the word on screen");
            (word, t.hist.as_ref().unwrap().as_ref().unwrap().status().unwrap().word())
        })
    };
    let ask = |text: &str, cx: &mut gpui::VisualTestContext| {
        s.update(cx, |s, cx| {
            let a = s.tables[0].ask.clone().unwrap();
            a.update(cx, |a, cx| a.set(text, cx));
            s.ask(0, cx);
        });
        cx.run_until_parked();
    };
    let read = entropy::rules::read(&file).unwrap();
    // What `entropy capability lab.sqlite x --least 4 --most 16` works out and judges.
    let line = entropy::subgroups::take(&read, 1, &entropy::subgroups::By::Single).unwrap().capability(Some(4.), Some(16.)).unwrap();
    assert_eq!((line.count, line.left_out, line.judge(1.33).word()), (1170, 30, "PASS"), "{:?}", line.judge(1.33));
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert_eq!((t.question.as_str(), t.sheet.rows, &t.sheet.blanks), ("select * from runs", read.rows, &read.blanks), "{:?}", t.said);
    });
    assert_eq!(answers(cx), ("PASS", "PASS"));
    ask("select id, x from runs", cx);
    assert_eq!(answers(cx), ("Not checked", "Not checked"), "a query of a person");
    ask("select * from runs;", cx);
    assert_eq!(answers(cx), ("PASS", "PASS"), "the whole table again");
    let text = dir.join("gauge.csv");
    std::fs::write(&text, std::iter::once("id,x\n".to_string()).chain((1..=40).map(|i| if i == 8 { "8,OVER\n".to_string() } else { format!("{i},{}\n", 9 + i % 3) })).collect::<String>()).unwrap();
    s.update(cx, |s, cx| s.open(text, cx));
    cx.run_until_parked();
    s.update(cx, |s, cx| s.new_question("select * from gauge", cx));
    cx.run_until_parked();
    assert_eq!(s.read_with(cx, |s, _| (s.front, s.tables[2].sheet.rows)), (2, 40));
    assert_eq!(answers(cx), ("Not checked", "Not checked"), "OVER is no empty cell");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An export of a text file has its times, its leading zeros and the cell that says "<0.5".
#[gpui::test]
fn hunt_an_export_keeps_what_the_file_wrote(cx: &mut TestAppContext) {
    let dir = folder("export");
    let file = dir.join("runs.csv");
    let text: String = ["00123,1", "00124,<0.5", "00125,3", "00126,4", "00127,5", "00128,6"].iter().enumerate().map(|(i, r)| format!("2026-12-13 10:00:0{i},{r}\n")).collect();
    std::fs::write(&file, format!("time,serial,v\n{text}")).unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    let to = dir.join("out.csv");
    let export = |cx: &mut gpui::VisualTestContext| {
        s.update_in(cx, |s, w, cx| s.command("file.save-answer", w, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("CSV");
        cx.run_until_parked();
        cx.simulate_new_path_selection(|_| Some(to.clone()));
        cx.run_until_parked();
        std::fs::read_to_string(&to).unwrap_or_default()
    };
    let out = export(cx);
    assert!(out.starts_with("time,serial,v\n2026-12-13T10:00:00,00123,1\n2026-12-13T10:00:01,00124,<0.5\n2026-12-13T10:00:02,00125,3\n"), "{out}");
    // Another question is answered from the table of numbers. What that table lost is said.
    s.update(cx, |s, cx| {
        let a = s.tables[0].ask.clone().unwrap();
        let q = s.tables[0].question.replace("select *", "select serial, v");
        a.update(cx, |a, cx| a.set(&q, cx));
        s.ask(0, cx);
    });
    cx.run_until_parked();
    let out = export(cx);
    assert!(out.contains("00123,") && out.contains("00128,"), "a code keeps its zeros in every question: {out}");
    let said = s.read_with(cx, |s, _| s.notice.clone()).unwrap().0;
    assert!(!said.contains("leading zeros") && said.contains("1 cell of v"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A notebook sends the first 200 rows of a table of 10000. The table that is opened from them says so, and nothing is
/// judged on it.
#[gpui::test]
fn hunt_a_cut_table_of_a_notebook_says_that_it_is_cut(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    let body: Vec<Vec<String>> = (0..200).map(|i| vec![(i % 7).to_string()]).collect();
    s.update(cx, |s, cx| s.open_result(&["amps".to_string()], &body, 10_000, cx));
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert!(t.sheet.cut && t.sheet.notes.iter().any(|n| n.starts_with("Only the first 200 of 10000 rows")), "{} {:?}", t.sheet.cut, t.sheet.notes);
        let e = Entropy::cap_with(t, None, Some(40.)).unwrap_err();
        assert!(e.contains("only the first 200 rows"), "{e}");
    });
    // All of them there: nothing is cut.
    s.update(cx, |s, cx| s.open_result(&["amps".to_string()], &body, 200, cx));
    assert!(s.read_with(cx, |s, _| !s.tables[1].sheet.cut));
    // Nor is its last number taken for one that may be cut.
    s.read_with(cx, |s, _| assert!(Entropy::cap_with(&s.tables[1], None, Some(40.)).is_ok(), "{:?}", s.tables[1].sheet.notes));
}

/// A file that was written again while it was open: the window says so, and the old values are no pass. After the tab is
/// closed, the file is read again under its own name.
#[gpui::test]
fn hunt_a_file_that_changed_on_disk_is_not_shown_as_current(cx: &mut TestAppContext) {
    let dir = folder("changed");
    let file = dir.join("log.csv");
    std::fs::write(&file, "amps\n10\n12\n14\n").unwrap();
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"log.csv\"\n[table.column.amps]\nmost = 40\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    std::fs::write(&file, "amps\n10\n12\n60\n").unwrap();
    s.update(cx, |s, cx| s.open(file.clone(), cx));
    cx.run_until_parked();
    let said = s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
    assert!(said.contains("changed on disk"), "{said}");
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    let all = s.read_with(cx, |s, _| s.tables[0].checks.clone()).unwrap().unwrap().1;
    assert!(!all.is_empty() && all.iter().all(|f| !f.holds), "old values are no pass: {all:?}");
    s.update(cx, |s, cx| s.close(0, cx));
    s.update(cx, |s, cx| s.open(file.clone(), cx));
    cx.run_until_parked();
    let question = s.read_with(cx, |s, _| s.tables[0].question.clone());
    assert!(!question.contains("log_2"), "{question}");
    let lake = s.update(cx, |s, _| s.sql.lake()).unwrap();
    assert_eq!(lake.ask("select max(amps) from log", 1).unwrap().columns[0].cells, quarter_query::Cells::Numbers(vec![60.]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A JSON lines file that grew: the question that it was opened with reads the new numbers as they are written.
#[gpui::test]
fn hunt_asking_a_grown_file_again_types_it_anew(cx: &mut TestAppContext) {
    let dir = folder("grown");
    let file = dir.join("log.jsonl");
    std::fs::write(&file, "{\"v\":12}\n{\"v\":11}\n").unwrap();
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
    cx.run_until_parked();
    std::fs::write(&file, "{\"v\":12}\n{\"v\":11}\n{\"v\":12.9}\n").unwrap();
    s.update(cx, |s, cx| s.ask(0, cx));
    cx.run_until_parked();
    assert_eq!(s.read_with(cx, |s, _| s.tables[0].sheet.columns[0].numbers().unwrap().to_vec()), [12., 11., 12.9]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Stop ends a query that would run for a very long time (a hundred thousand million numbers added up), says so, and
/// leaves the tab able to ask again. 1 + 1 is 2.
#[gpui::test]
fn a_running_query_is_stopped(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    s.update(cx, |s, cx| s.new_question("", cx));
    s.update_in(cx, |s, w, cx| {
        let a = s.tables[0].ask.clone().unwrap();
        a.update(cx, |a, cx| a.set("select sum(value) from generate_series(1, 100000000000)", cx));
        s.ask(0, cx);
        assert!(s.tables[0].running);
        s.command("run.stop", w, cx);
    });
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert!(!t.running && t.said.as_ref().is_err_and(|e| e.contains("stopped")), "{:?}", t.said);
    });
    s.update(cx, |s, cx| {
        let a = s.tables[0].ask.clone().unwrap();
        a.update(cx, |a, cx| a.set("select 1 + 1 as two", cx));
        s.ask(0, cx);
    });
    cx.run_until_parked();
    s.read_with(cx, |s, _| assert_eq!(s.tables[0].sheet.columns[0].numbers().unwrap(), [2.]));
}

/// Closing a tab left of the one in front put another table in front. A new query took the name of a tab that was open.
#[gpui::test]
fn hunt_closing_another_tab_keeps_the_one_in_front(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    s.update(cx, |s, cx| {
        for _ in 0..3 {
            s.new_question("", cx);
        }
        s.front = 1;
        s.close(0, cx);
    });
    s.read_with(cx, |s, _| assert_eq!((s.front, s.tables[s.front].name.as_str()), (0, "Query 2")));
    s.update(cx, |s, cx| s.new_question("", cx));
    s.read_with(cx, |s, _| assert_eq!(s.tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Query 2", "Query 3", "Query 1"]));
}

/// A fit that was still being worked out when its tab was closed landed on the tab that took its place.
#[gpui::test]
fn hunt_a_late_fit_does_not_land_on_another_table(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    let table = |name: &str, slope: i32| {
        let text = format!("t,v\n{}", (1..=6).map(|i| format!("{i},{}\n", slope * i)).collect::<String>());
        Table { model: Some(0), ..Table::new(name.into(), None, Sheet::read(text.as_bytes()).unwrap()) }
    };
    s.update(cx, |s, cx| {
        s.put(table("one", 1), cx);
        s.close(0, cx);
        s.put(table("ten", 10), cx);
    });
    cx.run_until_parked();
    let slope = s.read_with(cx, |s, _| s.tables[0].fit.as_ref().unwrap().as_ref().unwrap().numbers[1]);
    assert!((slope - 10.).abs() < 1e-9, "{slope}");
}

/// With a box plot on, the result saved or copied from the view of the rows left it out without a word.
#[gpui::test]
fn hunt_a_result_copied_from_the_rows_has_what_is_switched_on(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    s.update(cx, |s, cx| {
        s.put(Table::new("lots.csv".into(), None, Sheet::read(b"x\n1\n2\n3\n5\n8\n13\n").unwrap()), cx);
        s.change(cx, |t| (t.picked, t.over, t.box_on) = (0, None, true));
    });
    s.update_in(cx, |s, w, cx| {
        s.command("view.rows", w, cx);
        s.command("file.copy-result", w, cx);
    });
    cx.run_until_parked();
    let text = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
    assert!(text.contains(entropy::boxplot::METHOD), "{text}");
}

/// Closing the tab of the notebook from the start page jumped to a table.
#[gpui::test]
fn hunt_closing_a_tab_behind_does_not_change_the_page(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    s.update(cx, |s, cx| {
        s.new_book(cx);
        s.new_question("", cx);
        s.page = Page::Home;
        s.close_book(cx);
    });
    assert!(s.read_with(cx, |s, _| s.book.is_none() && s.page == Page::Home && s.tables.len() == 1));
}

/// A chart that was zoomed kept its zoom for another table with the same names, and showed nothing of it.
#[gpui::test]
fn hunt_a_zoom_is_not_kept_for_other_data(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    let table = |name: &str, from: i32| {
        let text = format!("t,v\n{}", (from..from + 6).map(|i| format!("{i},{}\n", i % 3)).collect::<String>());
        Table::new(name.into(), None, Sheet::read(text.as_bytes()).unwrap())
    };
    s.update(cx, |s, cx| {
        s.put(table("early", 0), cx);
        s.chart.update(cx, |h, cx| h.look_at(2., 1., cx));
        s.put(table("late", 1000), cx);
    });
    let (from, to) = s.read_with(cx, |s, cx| s.chart.read(cx).range());
    assert!(from <= 1000. && to >= 1005., "{from} to {to}");
}

/// Connect to Postgres on the page of two lists did nothing that could be seen.
#[gpui::test]
fn hunt_connect_shows_the_address_from_the_page_of_two_lists(cx: &mut TestAppContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    s.update(cx, |s, cx| {
        s.begin_lists(cx);
        s.ask_server(cx);
    });
    assert!(s.read_with(cx, |s, _| s.page == Page::Table && s.sql.address.is_some()));
}

/// Run the checks again looked only at the checks of the tab in front: its capability, and every tab behind it, kept the limits from before.
#[gpui::test]
fn hunt_new_limits_reach_every_answer_on_every_tab(cx: &mut TestAppContext) {
    let dir = folder("limits");
    let files: Vec<PathBuf> = ["a.csv", "b.csv"].iter().map(|n| dir.join(n)).collect();
    for f in &files {
        std::fs::write(f, format!("amps\n{}", around_105().iter().map(|v| format!("{v}\n")).collect::<String>())).unwrap();
    }
    let limit = |most: u32| std::fs::write(dir.join("checks.toml"), format!("[[table]]\nfiles = \"*.csv\"\n[table.column.amps]\nmost = {most}\n")).unwrap();
    limit(200);
    // One after the other: two lists at once are a comparison.
    let (s, cx) = crate::first_open::open(vec![], cx);
    for f in files {
        s.update(cx, |s, cx| s.open(f, cx));
        cx.run_until_parked();
    }
    for i in 0..2 {
        s.update(cx, |s, cx| {
            s.front = i;
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on) = (0, true, true));
        });
    }
    cx.run_until_parked();
    let most = |s: &Entropy, i: usize| s.tables[i].cap.as_ref().map(|c| c.as_ref().unwrap().most);
    let holds = |s: &Entropy, i: usize| s.tables[i].checks.as_ref().unwrap().as_ref().unwrap().1.iter().filter(|f| f.rule.starts_with("amps ≤")).all(|f| f.holds);
    assert_eq!(s.read_with(cx, |s, _| (most(s, 0), most(s, 1), holds(s, 0), holds(s, 1))), (Some(Some(200.)), Some(Some(200.)), true, true));
    limit(40);
    s.update(cx, |s, cx| s.check_again(cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        assert_eq!(most(s, 1), Some(Some(40.)), "the tab in front has the new limit");
        assert_eq!(s.tables[1].hist.as_ref().unwrap().as_ref().unwrap().above, 40);
        assert!(most(s, 0).is_none() && s.tables[0].hist.is_none(), "the tab behind has no answer of the old limit");
        assert!(!holds(s, 0) && !holds(s, 1));
    });
    s.update(cx, |s, cx| {
        s.front = 0;
        s.draw(cx);
    });
    assert_eq!(s.read_with(cx, |s, _| most(s, 0)), Some(Some(40.)));
    // The words under the boxes come from the reading of the answer above them, whatever stands in the file by now.
    limit(300);
    s.read_with(cx, |s, _| {
        let words = Entropy::limits_said(&s.tables[0]).unwrap();
        assert!(words.contains("40") && !words.contains("300"), "{words}");
    });
    // Any change works the answers out again. The checks beside them are run again too.
    s.update(cx, |s, cx| s.change(cx, |t| t.mean_on = true));
    cx.run_until_parked();
    assert_eq!(s.read_with(cx, |s, _| (most(s, 0), holds(s, 0))), (Some(Some(300.)), true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Asking the question of a Parquet file again emptied the boxes, and the next limit that was typed took the others off the disk.
#[gpui::test]
fn hunt_asking_again_keeps_the_typed_limits(cx: &mut TestAppContext) {
    let dir = folder("typed-again");
    let file = dir.join("lot.parquet");
    let l = quarter_query::Lake::new().unwrap();
    let t = l.add_cells(&dir.join("made.csv"), &[quarter_query::Column { name: "amps".into(), kind: "Float64".into(), cells: quarter_query::Cells::Numbers(around_105()) }]).unwrap();
    l.write(&format!("select * from {}", t.name), &file).unwrap();
    let (s, cx) = crate::first_open::open(vec![file.clone()], cx);
    let typed = |s: &Entropy| (s.tables[0].typed.least.clone(), s.tables[0].typed.most.clone());
    s.update(cx, |s, cx| s.boxes.most.update(cx, |b, cx| b.set_by_automation("120", cx)));
    cx.run_until_parked();
    s.update(cx, |s, cx| s.ask(0, cx));
    cx.run_until_parked();
    assert_eq!(s.read_with(cx, |s, _| typed(s)), (String::new(), "120".to_string()));
    s.update(cx, |s, cx| s.boxes.least.update(cx, |b, cx| b.set_by_automation("90", cx)));
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        assert_eq!(typed(s), ("90".to_string(), "120".to_string()));
        let disk = crate::study::kept(Some(file.as_path()), &s.tables[0].sheet, 0);
        assert_eq!((disk.least, disk.most), ("90".to_string(), "120".to_string()));
    });
    // Another question makes a table that is no file. Its limits stay while its tab is open, as the panel says.
    let ask = |q: String, cx: &mut gpui::VisualTestContext| {
        s.update(cx, |s, cx| {
            let a = s.tables[0].ask.clone().unwrap();
            a.update(cx, |a, cx| a.set(&q, cx));
            s.ask(0, cx);
        });
        cx.run_until_parked();
    };
    let q = s.read_with(cx, |s, _| s.tables[0].question.clone());
    ask(format!("{q} where amps > 103"), cx);
    s.update(cx, |s, cx| s.boxes.most.update(cx, |b, cx| b.set_by_automation("111", cx)));
    cx.run_until_parked();
    ask(format!("{q} where amps > 104"), cx);
    s.read_with(cx, |s, _| assert!(s.tables[0].path.is_none() && typed(s).1 == "111", "{:?} {:?}", typed(s), s.tables[0].said));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A workbook with a sheet for each name, and one column of amps in it.
pub fn sheets(file: &std::path::Path, all: &[(&str, &[f64])]) {
    let parts = all.iter().map(|(name, v)| Part::Sheet(ReportTable { title: name.to_string(), head: vec!["amps".into()], rows: v.iter().map(|x| vec![Cell::Value(*x, "")]).collect() })).collect();
    std::fs::write(file, quarter_report::book::book(&Report { title: "bench".into(), parts, ..Report::default() }).unwrap()).unwrap();
}

/// A workbook that was opened again left the tabs of its other sheets as they were, with old values beside the new ones under one name.
#[gpui::test]
fn hunt_a_workbook_opened_again_takes_the_place_of_its_sheets(cx: &mut TestAppContext) {
    let dir = folder("sheets");
    let file = dir.join("bench.xlsx");
    std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"*.xlsx\"\nsheet = \"two\"\n[table.column.amps]\nmost = 40\n").unwrap();
    sheets(&file, &[("one", &[1., 2., 3.]), ("two", &[10., 11., 12.])]);
    let (s, cx) = crate::first_open::open(vec![file.clone()], cx);
    let two = |s: &Entropy| {
        let all: Vec<usize> = (0..s.tables.len()).filter(|i| s.tables[*i].sheet.table == "two").collect();
        assert_eq!(all.len(), 1, "one tab for one sheet: {:?}", s.tables.iter().map(|t| t.name.clone()).collect::<Vec<_>>());
        all[0]
    };
    let count = s.read_with(cx, |s, _| s.tables.len());
    s.update(cx, |s, cx| {
        s.front = two(s);
        s.draw(cx);
        s.boxes.most.update(cx, |b, cx| b.set_by_automation("50", cx));
    });
    cx.run_until_parked();
    let again = |cx: &mut gpui::VisualTestContext| {
        s.update(cx, |s, cx| {
            let first = s.tables.iter().position(|t| t.path.is_some()).unwrap();
            s.close(first, cx);
            s.open(file.clone(), cx);
        });
        cx.run_until_parked();
    };
    sheets(&file, &[("one", &[1., 2., 3.]), ("two", &[10., 11., 60.])]);
    again(cx);
    s.read_with(cx, |s, _| {
        let t = &s.tables[two(s)];
        assert_eq!((s.tables.len(), t.sheet.columns[0].numbers().unwrap()[2], t.typed.most.as_str()), (count, 60., "50"));
        let all = &t.checks.as_ref().unwrap().as_ref().unwrap().1;
        assert!(all.iter().any(|f| f.rule == "amps ≤ 40" && !f.holds && !f.not_checked), "{all:?}");
        // A report of this sheet cites the workbook, which also keeps it from being saved over it.
        assert_eq!(crate::table_out::table_report(t).sources[0].sha256, quarter_report::sha256(&std::fs::read(&file).unwrap()));
    });
    // A sheet that is gone from the file: its tab stays, and that is said. No check of it is a pass.
    sheets(&file, &[("one", &[1., 2., 3.])]);
    again(cx);
    s.read_with(cx, |s, _| {
        let all = &s.tables[two(s)].checks.as_ref().unwrap().as_ref().unwrap().1;
        assert!(!all.is_empty() && all.iter().all(|f| !f.holds), "{all:?}");
        let said = s.notice.clone().map(|n| n.0).unwrap_or_default();
        assert!(said.contains("Not in the file any more") && said.contains("two"), "{said}");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// Export table wrote over the file that was open, and from a later sheet over its whole workbook.
#[gpui::test]
fn hunt_an_export_never_writes_over_an_open_file(cx: &mut TestAppContext) {
    let dir = folder("over");
    let (csv, book) = (dir.join("runs.csv"), dir.join("bench.xlsx"));
    std::fs::write(&csv, "time,v\n2026-12-13 10:00:00,1\n2026-12-13 10:00:01,2\n").unwrap();
    sheets(&book, &[("one", &[1., 2., 3.]), ("two", &[10., 11., 12.])]);
    let before = (std::fs::read(&csv).unwrap(), std::fs::read(&book).unwrap());
    // One after the other: two lists at once are a comparison.
    let (s, cx) = crate::first_open::open(vec![], cx);
    for f in [&csv, &book] {
        s.update(cx, |s, cx| s.open(f.clone(), cx));
        cx.run_until_parked();
    }
    let front = |cx: &mut gpui::VisualTestContext, f: &dyn Fn(&Table) -> bool| s.update(cx, |s, cx| {
        s.front = s.tables.iter().position(f).unwrap();
        s.draw(cx);
    });
    // The whole file name is given, so its ending is the type.
    let over = |to: &PathBuf, cx: &mut gpui::VisualTestContext| {
        s.update_in(cx, |s, w, cx| s.command("file.save-answer", w, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("CSV");
        cx.run_until_parked();
        let to = to.clone();
        cx.simulate_new_path_selection(move |_| Some(to));
        cx.run_until_parked();
        let said = s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
        assert!(said.starts_with("Not saved: ") && said.contains("Choose another name"), "{said}");
    };
    front(cx, &|t: &Table| t.path.as_ref() == Some(&csv));
    over(&csv, cx);
    front(cx, &|t: &Table| t.sheet.table == "two");
    over(&book, cx);
    over(&csv, cx);
    assert!(before == (std::fs::read(&csv).unwrap(), std::fs::read(&book).unwrap()), "both files are as they were");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A table that is no file has a report that names no file, and it could be saved over the workbook that is open.
#[gpui::test]
fn hunt_a_report_never_writes_over_an_open_workbook(cx: &mut TestAppContext) {
    let dir = folder("report-over");
    let (book, new) = (dir.join("bench.xlsx"), dir.join("report.xlsx"));
    sheets(&book, &[("one", &[1., 2., 3.])]);
    let before = std::fs::read(&book).unwrap();
    let (s, cx) = crate::first_open::open(vec![book.clone()], cx);
    let body: Vec<Vec<String>> = (0..5).map(|i| vec![i.to_string()]).collect();
    s.update(cx, |s, cx| s.open_result(&["amps".to_string()], &body, 5, cx));
    let save = |to: &PathBuf, cx: &mut gpui::VisualTestContext| {
        s.update(cx, |s, cx| s.write_table(quarter_kit::report::As::Excel, cx));
        cx.run_until_parked();
        let to = to.clone();
        cx.simulate_new_path_selection(move |_| Some(to));
        cx.run_until_parked();
        s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default()
    };
    let said = save(&book, cx);
    assert!(said.starts_with("Not saved: ") && said.contains("Choose another name"), "{said}");
    assert!(before == std::fs::read(&book).unwrap(), "the workbook is as it was");
    let said = save(&new, cx);
    assert!(said.starts_with("Saved ") && new.is_file(), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SQL of a crash waited behind a new notebook that is saved by now. The next start looked for it under the name that it had while
/// it waited, so it did not come back, and nothing was said.
#[gpui::test]
fn hunt_sql_that_waited_behind_a_notebook_comes_back(cx: &mut TestAppContext) {
    use quarter_kit::drafts::{Keeper, Work, unfiled};
    let dir = folder("sql-behind");
    let window = || {
        let mut k = Keeper::default();
        k.dir = Some(dir.clone());
        k
    };
    let work = |name: &str, text: &str| vec![Work { file: unfiled(name), text: text.into(), was: String::new() }];
    window().put(work("sql:0", "select 7 as kept"));
    let mut second = window();
    second.put(work("notebook", "a new notebook"));
    second.done(&unfiled("notebook"));
    assert_eq!(second.left(), [unfiled("sql:0#1")]);
    let (s, cx) = crate::first_open::open(vec![], cx);
    s.update(cx, |s, cx| {
        s.drafts.dir = Some(dir.clone());
        s.restore_left(cx);
    });
    cx.run_until_parked();
    let texts = s.read_with(cx, |s, cx| s.tables.iter().filter_map(|t| Some(t.ask.as_ref()?.read(cx).text().to_string())).collect::<Vec<_>>());
    assert_eq!(texts, ["select 7 as kept"]);
    assert!(s.read_with(cx, |s, _| s.notice.as_ref().is_some_and(|n| n.0.contains("the SQL query"))));
    let _ = std::fs::remove_dir_all(&dir);
}
