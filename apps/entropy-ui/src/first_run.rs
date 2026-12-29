//! The first ten minutes of a new person, with the buttons they press: an example from the start page, a fit, a report. And
//! the places where a first run stopped without a word.

use entropy::sample::SAMPLES;
use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::charts::tests::click;
use crate::state::{Entropy, Page, Show, example_of, next_step};

fn start(cx: &mut TestAppContext) -> (Entity<Entropy>, &mut VisualTestContext) {
    cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
    let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
    cx.run_until_parked();
    (s, cx)
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-first-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Start, Try an example, Exponential, Save report…: four presses to a page with the time constant. The block was made with 14.2 min.
#[gpui::test]
fn an_example_is_opened_fitted_and_reported_with_the_buttons(cx: &mut TestAppContext) {
    let dir = folder("report");
    let (s, cx) = start(cx);
    click("start-example", cx);
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert!(s.page == Page::Table && s.show == Show::Plot && t.sheet.rows == 120 && t.sheet.columns[t.picked].name == "temperature");
        assert!(next_step(t).is_some_and(|w| w.contains("click Exponential")), "{:?}", next_step(t));
    });
    assert!(cx.debug_bounds("next-step").is_some(), "the next step is drawn");
    let exponential = entropy::fit::MODELS.iter().position(|m| m.name == "Exponential").unwrap();
    assert_eq!(exponential, 3, "the chip that is clicked");
    click("model 3", cx);
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        let f = t.fit.as_ref().expect("a fit").as_ref().expect("that worked");
        assert!((-1. / f.numbers[1] - 14.2).abs() < 0.1, "{:?}", f.numbers);
        assert!(next_step(t).is_some_and(|w| w.contains("Save report")), "{:?}", next_step(t));
    });
    click("save-report", cx);
    let to = dir.join("cooling.html");
    cx.simulate_new_path_selection(|_| Some(to.clone()));
    cx.run_until_parked();
    let page = std::fs::read_to_string(&to).unwrap();
    for want in ["Curve fit", "Time constant", "14.2 min", "Example data made by Entropy, not a measurement"] {
        assert!(page.contains(want), "{want}");
    }
    assert!(s.read_with(cx, |s, _| s.notice.clone()).is_some_and(|n| n.1 && n.0.starts_with("Saved")));
    let _ = std::fs::remove_dir_all(dir);
}

/// An example has a name in SQL. Run on its own question keeps its units, and another question is no longer the example.
#[gpui::test]
fn an_example_can_be_asked_in_sql(cx: &mut TestAppContext) {
    let (s, cx) = start(cx);
    let cooling = crate::state::worked();
    s.update(cx, |s, cx| s.open_sample(cooling, cx));
    assert_eq!(s.read_with(cx, |s, _| s.tables[0].question.clone()), "select * from cooling");
    s.update(cx, |s, cx| s.ask(0, cx));
    cx.run_until_parked();
    s.read_with(cx, |s, _| assert!(s.tables[0].said.as_ref().is_ok_and(|w| w.contains("as opened")) && s.tables[0].sheet.columns[1].unit == "°C", "{:?}", s.tables[0].said));
    s.update(cx, |s, cx| {
        let a = s.tables[0].ask.clone().unwrap();
        a.update(cx, |a, cx| a.set("select max(temperature) as hottest from cooling", cx));
        s.ask(0, cx);
    });
    cx.run_until_parked();
    s.read_with(cx, |s, _| {
        let t = &s.tables[0];
        assert!(t.sheet.rows == 1 && t.name == "Query on Cooling curve" && example_of(t).is_none(), "{} {:?}", t.name, t.said);
    });
    // The example opens again beside it, under the same name in SQL.
    s.update(cx, |s, cx| s.open_sample(cooling, cx));
    s.read_with(cx, |s, _| assert!(s.tables.len() == 2 && s.tables[1].question == "select * from cooling" && s.sql.tables.len() == 1));
}

/// A new query tab beside a table offers a query that runs.
#[gpui::test]
fn an_empty_query_tab_offers_a_query_that_runs(cx: &mut TestAppContext) {
    let (s, cx) = start(cx);
    s.update(cx, |s, cx| {
        s.open_sample(crate::state::worked(), cx);
        s.new_question("", cx);
    });
    cx.run_until_parked();
    click("query-first", cx);
    s.read_with(cx, |s, _| assert!(s.tables[1].sheet.rows == 100, "{:?}", s.tables[1].said));
}

/// A command that does nothing on a page is not in its menu.
#[gpui::test]
fn a_menu_offers_only_what_does_something(cx: &mut TestAppContext) {
    let (s, cx) = start(cx);
    let of = |s: &Entropy, ids: &[&'static str]| ids.iter().copied().filter(|id| s.in_menu(id)).collect::<Vec<_>>();
    let on_a_table = ["run.ask", "run.stop", "view.curves", "view.fit", "file.close", "file.save-answer", "file.report"];
    s.read_with(cx, |s, _| assert!(of(s, &on_a_table).is_empty() && s.in_menu("file.open"), "the start page"));
    s.update(cx, |s, cx| s.open_sample(&SAMPLES[0], cx));
    s.read_with(cx, |s, _| {
        assert_eq!(of(s, &on_a_table), on_a_table);
        // An example is no file, so no checks can be kept beside it.
        assert!(of(s, &["file.checks", "run.all", "run.flow"]).is_empty());
    });
}

/// A PDF is not read as a list, and each refusal says what to do. It stays until it is closed.
#[gpui::test]
fn a_file_that_is_no_table_says_what_to_do(cx: &mut TestAppContext) {
    let dir = folder("refused");
    let (s, cx) = start(cx);
    for (name, bytes, want) in [("sheet.pdf", &b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n"[..], "Export the numbers as CSV"), ("old.xls", &b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\x00\x00"[..], "save it as .xlsx"), ("data.bin", &b"\x00\x01\xff\xfe\x00\x00"[..], "Entropy opens tables")] {
        let file = dir.join(name);
        std::fs::write(&file, bytes).unwrap();
        s.update(cx, |s, cx| s.open(file, cx));
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(60));
        cx.run_until_parked();
        let said = s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
        assert!(said.contains(name) && said.contains(want), "{said}");
        assert!(s.read_with(cx, |s, _| s.tables.is_empty()));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The first page leads to a comparison of two lists, also for someone who has no files, and to a workbook of a fit.
#[gpui::test]
fn the_first_page_offers_the_example_comparison(cx: &mut TestAppContext) {
    let dir = folder("boms");
    let (s, cx) = start(cx);
    click("start-compare-example", cx);
    let place = dir.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![place]));
    cx.run_until_parked();
    s.read_with(cx, |s, _| assert!(s.page == Page::Lists && s.lists.is_some() && s.open_files().len() == 2));
    let _ = std::fs::remove_dir_all(dir);
}
