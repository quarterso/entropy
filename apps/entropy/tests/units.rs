//! Measurements of several units, handed over by Voltage. Entropy reports Voltage's verdicts and never decides them again.

mod units_common;

use std::path::PathBuf;

use entropy::units::{pool, Status, Units, ENOUGH};
use quarter_link::handover::{Row, Verdict};
use units_common::{board, board_with, mean, row, three, Root};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs().max(1e-300)
}

fn only(u: &Units) -> &entropy::units::Pool {
    assert_eq!(u.pools.len(), 1, "{:?}", u.pools);
    &u.pools[0]
}

/// NIST/SEMATECH e-Handbook 6.1.6: USL 20, LSL 8, mean 16, s 2 give Cp 1.0 and Cpk 0.6667. From the overall spread of 50
/// made values that is Pp and Ppk.
#[test]
fn nist_6_1_6_gives_pp_one_and_ppk_two_thirds() {
    let r = Root::new("nist");
    let a = 2. * (49f64 / 50.).sqrt();
    let files: Vec<PathBuf> = (0..ENOUGH).map(|i| {
        let v = if i % 2 == 0 { 16. + a } else { 16. - a };
        let mut x = row("mean", v, Verdict::Held);
        (x.low, x.high) = (Some(8.), Some(20.));
        board(&r.0, &format!("u{i:02}"), vec![x])
    }).collect();
    let u = pool(&files);
    let g = &only(&u).groups[0];
    assert_eq!(g.values.len(), 50);
    assert!(near(g.mean.unwrap(), 16.) && near(g.s.unwrap(), 2.), "{:?} {:?}", g.mean, g.s);
    let c = g.capability.as_ref().unwrap();
    assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), ["Pp", "Ppk"]);
    assert!(near(c[0].1, 1.) && near(c[1].1, 2. / 3.), "{c:?}");
    assert_eq!((u.count(Status::Passed), u.exit()), (50, 0));
}

#[test]
fn three_boards_give_the_worst_unit_and_the_spread_and_no_capability() {
    let r = Root::new("three");
    let u = pool(&three(&r.0));
    let p = only(&u);
    assert_eq!((p.revision.as_deref(), p.condition.as_deref()), (Some("B"), Some("25 C")));
    let g = &p.groups[0];
    assert_eq!((g.signal.as_str(), g.quantity.as_str(), g.unit.as_str(), g.values.len()), ("CH1", "mean", "V", 3));
    assert!(near(g.mean.unwrap(), 3.32) && near(g.s.unwrap(), 0.0013f64.sqrt()) && g.min == Some(3.29) && g.max == Some(3.36), "{g:?}");
    let w = g.worst.as_ref().unwrap();
    assert!(w.unit == "board-03" && (w.margin - 0.04).abs() < 1e-12 && (w.percent.unwrap() - 20.).abs() < 1e-9, "{w:?}");
    assert!(g.capability.as_ref().unwrap_err().contains("3 values, about 50 needed"), "{:?}", g.capability);
    assert_eq!((g.held, g.crossed, g.open), (3, 0, 0));
    assert_eq!((p.count(Status::Passed), u.exit()), (3, 0));
}

#[test]
fn a_board_over_its_limit_exits_3() {
    let r = Root::new("over");
    let files = vec![board(&r.0, "board-01", vec![mean(3.3)]), board(&r.0, "board-02", vec![row("mean", 3.45, Verdict::Crossed)])];
    let u = pool(&files);
    assert_eq!((u.count(Status::Passed), u.count(Status::Crossed), u.exit()), (1, 1, 3));
    assert_eq!(only(&u).groups[0].crossed, 1);
}

/// The critic's first point. Voltage did not call 3.395 V against 3.4 V, because it is within the doubt of the scope:
/// it is not checked here too, not passed. And a verdict is never worked out again from value and limits.
#[test]
fn voltages_verdict_is_reported_and_never_decided_again() {
    let r = Root::new("verdict");
    let files = vec![board(&r.0, "board-01", vec![mean(3.3)]), board(&r.0, "board-02", vec![row("mean", 3.395, Verdict::NotChecked)])];
    let u = pool(&files);
    let p = only(&u);
    assert_eq!((p.count(Status::Passed), p.count(Status::Open), u.exit()), (1, 1, 5));
    assert_eq!((p.groups[0].held, p.groups[0].open, p.groups[0].values.len()), (1, 1, 2), "the value counts in the spread");
    // Held by Voltage, over the limit by its own numbers: Voltage knew why. Entropy does not say FAIL.
    let s = Root::new("verdict-held");
    let u = pool(&[board(&s.0, "board-01", vec![mean(3.45)])]);
    assert_eq!((u.count(Status::Passed), u.exit()), (1, 0));
    assert!(only(&u).groups[0].worst.as_ref().unwrap().margin < 0., "the margin is still shown as it is");
}

/// A unit that lacks a signal the others have is not checked: never passed, and never left out of the count.
#[test]
fn a_unit_without_a_signal_the_others_have_is_not_checked() {
    let r = Root::new("lacks");
    let files = vec![
        board(&r.0, "board-01", vec![mean(3.3), row("peak_to_peak", 0.04, Verdict::Held)]),
        board(&r.0, "board-02", vec![mean(3.31), row("peak_to_peak", 0.05, Verdict::Held)]),
        board(&r.0, "board-03", vec![mean(3.32)]),
    ];
    let u = pool(&files);
    let p = only(&u);
    let three = p.units.iter().find(|x| x.label == "board-03").unwrap();
    assert_eq!(three.status, Status::Open);
    assert!(three.why.iter().any(|w| w.contains("no row for CH1 peak_to_peak")), "{:?}", three.why);
    assert_eq!((p.count(Status::Passed), p.units.len(), u.exit()), (2, 3, 5));
    let g = p.groups.iter().find(|g| g.quantity == "peak_to_peak").unwrap();
    assert_eq!((g.held, g.open), (2, 1));
    // A unit with no row at all is not checked either.
    let s = Root::new("lacks-all");
    assert_eq!(pool(&[board(&s.0, "board-01", vec![])]).count(Status::Open), 1);
}

#[test]
fn units_held_against_different_limits_are_not_checked() {
    let r = Root::new("limits");
    let mut other = mean(3.31);
    other.low = Some(3.1);
    let files = vec![board(&r.0, "board-01", vec![mean(3.3)]), board(&r.0, "board-02", vec![other])];
    let u = pool(&files);
    let g = &only(&u).groups[0];
    assert!(g.why.as_ref().unwrap().contains("different limits"), "{:?}", g.why);
    assert_eq!((u.count(Status::Open), u.exit()), (2, 5));
}

#[test]
fn an_old_source_exits_5_and_names_the_board() {
    let r = Root::new("old");
    let files = vec![board(&r.0, "board-01", vec![mean(3.3)]), board(&r.0, "board-02", vec![row("mean", 3.45, Verdict::Crossed)])];
    std::fs::write(r.0.join("board-02/rail.csv"), "Time (s),CH1 (V)\n0,3.31\n").unwrap();
    let u = pool(&files);
    let two = only(&u).units.iter().find(|x| x.label == "board-02").unwrap();
    assert!(!two.trusted && two.status == Status::Open && two.why.iter().any(|w| w.contains("rail.csv changed")), "{:?}", two.why);
    // An old file gives no crossed and no pass, and its value is not in the spread.
    assert_eq!((u.count(Status::Crossed), u.exit(), only(&u).groups[0].values.len()), (0, 5, 1));
    // Sent alone, it cannot be checked at all.
    let s = Root::new("old-alone");
    std::fs::copy(&files[0], s.0.join("board-01.quarter.txt")).unwrap();
    let u = pool(&[s.0.join("board-01.quarter.txt")]);
    assert!(only(&u).units[0].why.iter().any(|w| w.contains("not beside")), "{:?}", only(&u).units[0].why);
    assert_eq!(u.exit(), 5);
}

/// The classic mistake: board-02's folder holds a copy of board-01's capture.
#[test]
fn one_capture_under_two_units_is_caught_by_its_sum() {
    let r = Root::new("twin");
    let same = "Time (s),CH1 (V)\n0,3.3\n1e-5,3.3\n";
    let files = vec![board_with(&r.0, "board-01", same, vec![mean(3.3)], |_| {}), board_with(&r.0, "board-02", same, vec![mean(3.3)], |_| {}), board(&r.0, "board-03", vec![mean(3.31)])];
    let u = pool(&files);
    let p = only(&u);
    for (me, other) in [("board-01", "board-02"), ("board-02", "board-01")] {
        let x = p.units.iter().find(|x| x.label == me).unwrap();
        assert_eq!(x.status, Status::Open);
        assert!(x.lines[0].open.as_ref().is_some_and(|w| w.contains("same capture") && w.contains(other)), "{:?}", x.lines[0].open);
    }
    assert_eq!((p.count(Status::Passed), p.groups[0].values.len(), u.exit()), (1, 1, 5));
}

/// A retest of the same board is the same unit, and not a second one in the yield.
#[test]
fn a_retest_is_not_a_second_unit() {
    let r = Root::new("retest");
    let serial = |h: &mut quarter_link::handover::Handover| h.serial = Some("SN-3".into());
    let files = vec![
        board_with(&r.0, "board-03", "Time (s),CH1 (V)\n0,3.3\n", vec![mean(3.3)], serial),
        board_with(&r.0, "board-03-rework", "Time (s),CH1 (V)\n0,3.31\n", vec![mean(3.31)], serial),
        board(&r.0, "board-04", vec![mean(3.32)]),
    ];
    let u = pool(&files);
    let p = only(&u);
    assert_eq!(p.units.len(), 2);
    let three = p.units.iter().find(|x| x.label == "SN-3").unwrap();
    assert!(three.status == Status::Open && three.files.len() == 2 && three.why.iter().any(|w| w.contains("handed over 2 times")), "{three:?}");
    // The same board under another condition is another pool, never mixed with this one.
    let s = Root::new("retest-hot");
    let files = vec![
        board_with(&s.0, "cold", "Time (s),CH1 (V)\n0,3.3\n", vec![mean(3.3)], |h| { h.serial = Some("SN-3".into()); h.condition = Some("25 C".into()) }),
        board_with(&s.0, "hot", "Time (s),CH1 (V)\n0,3.25\n", vec![mean(3.25)], |h| { h.serial = Some("SN-3".into()); h.condition = Some("85 C".into()) }),
    ];
    let u = pool(&files);
    assert_eq!((u.pools.len(), u.count(Status::Passed), u.exit()), (2, 2, 0));
}

/// Two rows of one signal in one unit are two probe points or a mistake: nobody can tell which is the signal.
#[test]
fn a_signal_twice_in_one_unit_is_not_pooled() {
    let r = Root::new("twice");
    let mut b = mean(3.31);
    b.from = "clk.csv".into();
    let u = pool(&[board(&r.0, "board-01", vec![mean(3.3), b])]);
    let x = &only(&u).units[0];
    assert!(x.lines.iter().all(|l| l.open.as_ref().is_some_and(|w| w.contains("twice"))), "{:?}", x.lines);
    assert_eq!((x.status, u.exit()), (Status::Open, 5));
}

#[test]
fn an_unknown_flag_is_not_checked_and_a_value_only_seen_in_part_is_no_sample() {
    let r = Root::new("flags");
    let mut odd = mean(3.3);
    odd.flags = vec!["derated".into()];
    let mut part = row("mean", 3.9, Verdict::Crossed);
    part.flags = vec!["seen-part".into()];
    let u = pool(&[board(&r.0, "board-01", vec![odd]), board(&r.0, "board-02", vec![part]), board(&r.0, "board-03", vec![mean(3.31)])]);
    let p = only(&u);
    assert!(p.units[0].lines[0].open.as_ref().is_some_and(|w| w.contains("derated")));
    assert_eq!((p.units[0].status, p.units[1].status, p.units[2].status), (Status::Open, Status::Crossed, Status::Passed));
    assert_eq!(p.groups[0].values.len(), 1, "{:?}", p.groups[0].values);
}

fn fifty(r: &Root, quantity: &str, low: Option<f64>, high: Option<f64>) -> Units {
    let files: Vec<PathBuf> = (0..ENOUGH).map(|i| {
        let mut x: Row = row(quantity, 3.3 + 0.001 * (i % 7) as f64, Verdict::Held);
        (x.low, x.high) = (low, high);
        board(&r.0, &format!("u{i:02}"), vec![x])
    }).collect();
    pool(&files)
}

/// The highest value of a capture is an extreme of one capture, not a sample of a process.
#[test]
fn capability_is_not_given_for_an_extreme() {
    let r = Root::new("extreme");
    let u = fifty(&r, "highest", Some(3.2), Some(3.4));
    assert!(only(&u).groups[0].capability.as_ref().unwrap_err().contains("extreme"));
}

#[test]
fn one_limit_gives_one_index() {
    let r = Root::new("one-sided");
    let u = fifty(&r, "mean", None, Some(3.4));
    let c = only(&u).groups[0].capability.clone().unwrap();
    assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), ["Ppu"]);
    let s = Root::new("lower");
    let c = only(&fifty(&s, "mean", Some(3.2), None)).groups[0].capability.clone().unwrap();
    assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), ["Ppl"]);
}

#[test]
fn units_measured_by_two_versions_of_voltage_are_named() {
    let r = Root::new("versions");
    let files = vec![board(&r.0, "board-01", vec![mean(3.3)]), board_with(&r.0, "board-02", "Time (s),CH1 (V)\n0,3.31\n", vec![mean(3.31)], |h| h.by = "Voltage 0.0.6".into())];
    let p = &pool(&files).pools[0];
    assert!(p.notes.iter().any(|n| n.contains("Voltage 0.0.5") && n.contains("Voltage 0.0.6")), "{:?}", p.notes);
}

/// Voltage passed a flat top that may be cut off, and says what to look at. That is said here too, and changes no status. Its other
/// notes stay in the file.
#[test]
fn a_warning_of_voltage_is_beside_the_boards_and_changes_no_status() {
    let r = Root::new("warning");
    let file = board_with(&r.0, "board-01", "Time (s),CH1 (V)\n0,3.3\n", vec![mean(3.3)], |h| {
        h.notes = vec![("rail.csv".into(), format!("{}look at CH1.", quarter_link::handover::WARNING)), ("rail.csv".into(), "The last row has no line break.".into())];
    });
    let u = pool(&[file]);
    assert_eq!(only(&u).notes, ["board-01, rail.csv: look at CH1."]);
    assert_eq!((only(&u).count(Status::Passed), u.exit()), (1, 0));
    assert!(entropy::units_out::words(&u).contains("[note]        board-01, rail.csv: look at CH1.\n"));
    assert!(quarter_report::page::page(&entropy::units_out::report(&u)).contains("board-01, rail.csv: look at CH1."));
}

#[test]
fn a_file_that_is_no_handover_for_entropy_is_refused_by_name() {
    let r = Root::new("refused");
    let good = board(&r.0, "board-01", vec![mean(3.3)]);
    std::fs::write(r.0.join("new.quarter.txt"), "quarter handover 2\nwhat\tmeasured\n").unwrap();
    let kernel = board_with(&r.0, "board-02", "Time (s),CH1 (V)\n0,3.31\n", vec![mean(3.31)], |h| h.for_app = "Kernel".into());
    let u = pool(&[good, r.0.join("new.quarter.txt"), kernel]);
    assert_eq!(u.refused.len(), 2);
    assert!(u.refused[0].1.contains("newer Quarter") && u.refused[1].1.contains("for Kernel"), "{:?}", u.refused);
    assert_eq!((u.count(Status::Passed), u.exit()), (1, 5));
}

/// The yield both ways, with the line that says which is which: a board not checked is no pass in the first and is
/// left out of the second. As the test computer test of link-try-3 found it: 3 of 5 passed, 1 crossed, 1 not checked.
#[test]
fn the_yield_says_how_not_checked_boards_count() {
    let (y, how) = entropy::units::yield_words(3, 1, 1);
    assert_eq!(y, "Yield 60.0 % (3 of 5 passed); 75.0 % of the 4 checked");
    assert!(how.contains("not checked as not passed") && how.contains("only the boards that were checked"), "{how}");
    assert_eq!(entropy::units::yield_words(3, 0, 0).0, "Yield 100.0 % (3 of 3 passed); every board was checked");
    assert_eq!(entropy::units::yield_words(0, 0, 2).0, "Yield 0.0 % (0 of 2 passed); none was checked");
}

/// A file that was not read may be a failed board. It was "every board was checked" beside "Not read: board-04".
#[test]
fn a_file_that_was_not_read_is_never_every_board_was_checked() {
    use entropy::units::{yield_read, yield_words};
    assert_eq!(yield_read(3, 0, 0, 0), yield_words(3, 0, 0));
    let (y, how) = yield_read(3, 0, 0, 1);
    assert_eq!(y, "Yield 100.0 % (3 of 3 passed) of the boards that were read; 1 file was not read");
    assert!(how.ends_with("A file that was not read counts in neither."), "{how}");
    assert_eq!(yield_read(3, 1, 1, 2).0, "Yield 60.0 % (3 of 5 passed); 75.0 % of the 4 checked; 2 files were not read");
    assert_eq!(yield_read(0, 0, 2, 1).0, "Yield 0.0 % (0 of 2 passed); none was checked; 1 file was not read");
    assert_eq!(yield_read(0, 0, 0, 1).0, "No board was read; 1 file was not read");
    // The words of the command line and the report say the same.
    let r = Root::new("not-read-yield");
    let good = board(&r.0, "board-01", vec![mean(3.3)]);
    let u = pool(&[good, r.0.join("board-02/measured.quarter.txt")]);
    assert_eq!((u.count(Status::Passed), u.refused.len(), u.exit()), (1, 1, 5));
    let words = entropy::units_out::words(&u);
    assert!(words.contains("Yield 100.0 % (1 of 1 passed).") && words.contains("[not read]") && !words.contains("every board was checked"), "{words}");
    assert!(words.contains("[note]        1 file was not read. The yields are of the boards that were read.\n"), "{words}");
    let none = entropy::units_out::words(&pool(&[r.0.join("a/measured.quarter.txt"), r.0.join("b/measured.quarter.txt")]));
    assert!(none.contains("[note]        2 files were not read. No board was read.\n") && !none.contains("The yields"), "{none}");
    let summary = entropy::units_out::report(&u).summary;
    assert!(summary.starts_with("Yield 100.0 % (1 of 1 passed) of the boards that were read; 1 file was not read. "), "{summary}");
}

/// The saved report has the yield, both ways, and the names of the window: board, Voltage's name of the measurement,
/// the limit as Voltage writes it, and no worst board when every board gave the same value.
#[test]
fn the_report_has_the_yield_and_the_names_of_the_window() {
    let r = Root::new("report-names");
    let pp = |v: f64| { let mut x = row("peak_to_peak", v, Verdict::Held); (x.low, x.high) = (None, Some(0.1)); x };
    let files = vec![
        board(&r.0, "board-01", vec![mean(3.3), pp(0.04)]),
        board(&r.0, "board-02", vec![mean(3.31), pp(0.04)]),
        board(&r.0, "board-03", vec![row("mean", 3.45, Verdict::Crossed), pp(0.04)]),
        board(&r.0, "board-04", vec![row("mean", 3.3, Verdict::NotChecked), pp(0.04)]),
    ];
    let u = pool(&files);
    let rep = entropy::units_out::report(&u);
    assert!(rep.summary.starts_with("Yield 50.0 % (2 of 4 passed); 66.7 % of the 3 checked."), "{}", rep.summary);
    let p = only(&u);
    let flat = p.groups.iter().find(|g| g.quantity == "peak_to_peak").unwrap();
    assert!(entropy::units::worst_words(flat).starts_with("all equal"), "{}", entropy::units::worst_words(flat));
    assert_eq!(entropy::units::signal_name(flat), "CH1 Peak to peak");
    let table = rep.parts.iter().find_map(|x| if let quarter_report::Part::Table(t) = x { (t.title == "Signals").then_some(t) } else { None }).unwrap();
    assert_eq!(&table.head[..2], ["Signal", "Limit"]);
    assert!(table.head.contains(&"Worst board".to_string()));
    let words: Vec<String> = table.rows.iter().map(|row| format!("{:?}", row)).collect();
    assert!(words.iter().any(|w| w.contains("CH1 Peak to peak") && w.contains("all equal") && w.contains("≤ 100 mV")), "{words:?}");
}

/// The saved report is named for boards, as the window is.
#[test]
fn the_report_is_named_for_boards() {
    let r = Root::new("report-title");
    let u = pool(&[board(&r.0, "board-01", vec![mean(3.3)])]);
    assert_eq!(entropy::units_out::report(&u).title, "Measurements of several boards");
}

/// Every row was held, and the file has a line that this Entropy does not know. What it says may be a limit, and the unit was a pass with a
/// note. A limit that was crossed stays crossed.
#[test]
fn a_unit_with_a_line_that_is_not_known_is_not_passed() {
    use quarter_link::handover::file_sums;
    let r = Root::new("unknown-line");
    // The same file with one more line, and with the sum that fits it.
    let more = |f: &PathBuf| {
        let t = std::fs::read_to_string(f).unwrap().replacen("columns\t", "derate\t0.8\ncolumns\t", 1);
        let at = t.rfind("\nend\t").unwrap() + 1;
        let (body, end) = t.split_at(at);
        std::fs::write(r.0.join("body"), body).unwrap();
        let sum = file_sums(&r.0.join("body")).unwrap().0;
        let end = &end[..end.rfind("body ").unwrap()];
        std::fs::write(f, format!("{body}{end}body {sum}\n")).unwrap();
    };
    let (held, over) = (board(&r.0, "board-01", vec![mean(3.3)]), board(&r.0, "board-02", vec![row("mean", 3.45, Verdict::Crossed)]));
    assert_eq!(pool(std::slice::from_ref(&held)).exit(), 0);
    more(&held);
    more(&over);
    let u = pool(std::slice::from_ref(&held));
    let x = &only(&u).units[0];
    assert!(x.trusted && x.status == Status::Open && x.why[0].contains("does not read: derate"), "{x:?}");
    assert_eq!(u.exit(), 5);
    assert_eq!(pool(&[over]).exit(), 3);
}

/// Voltage hands over a capture that it could not read as skipped. The limits were held by the other capture alone. A picture beside
/// them is no measurement.
#[test]
fn a_unit_with_a_capture_that_was_not_read_is_not_passed() {
    use quarter_link::handover::{file_sums, Skipped};
    let r = Root::new("skipped-capture");
    let with = |board: &str, name: &str, why: &str| {
        board_with(&r.0, board, &format!("Time (s),CH1 (V)\n0,3.3\n1e-5,3.3\n# {board}\n"), vec![mean(3.3)], |h| {
            let at = r.0.join(board).join(name);
            std::fs::write(&at, "hello\n").unwrap();
            h.skipped.push(Skipped { path: name.into(), sha256: Some(file_sums(&at).unwrap().0), why: why.into() });
        })
    };
    let u = pool(&[with("board-01", "rail2.csv", "It has no numbers.")]);
    assert!(u.exit() == 5 && only(&u).units[0].why == ["rail2.csv was not measured: It has no numbers."], "{:?}", only(&u).units);
    assert_eq!(pool(&[with("board-02", "scope.png", "not a CSV or TSV file")]).exit(), 0);
}
