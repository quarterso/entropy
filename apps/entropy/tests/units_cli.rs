//! `entropy units FILE...`: words, exit codes and the page, seen through the program itself.

mod units_common;

use std::path::PathBuf;
use std::process::{Command, Output};

use quarter_link::handover::Verdict;
use units_common::{board, mean, row, three, Root};

fn units(files: &[PathBuf], more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_entropy")).arg("units").args(files).args(more).output().unwrap()
}

#[test]
fn three_boards_in_words() {
    let r = Root::new("cli-words");
    let out = units(&three(&r.0), &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "\
Revision B, 25 C: 3 units. 3 passed, 0 crossed, 0 not checked. Yield 100.0 % (3 of 3 passed); every board was checked.
[PASS]        board-01
[PASS]        board-02
[PASS]        board-03
CH1 mean, limit 3.2 to 3.4 V: 3 values, mean 3.32 V, s 36.1 mV, lowest 3.29 V, highest 3.36 V. Worst board-03, 40.0 mV from the limit, 20.0 % of the tolerance. Units: 3 held, 0 crossed, 0 not checked. Capability not checked: 3 values, about 50 needed.
Verdicts as Voltage 0.0.5 gave them. Entropy does not work them out again.
"
    );
}

#[test]
fn the_exit_codes_are_those_of_every_quarter_command() {
    let r = Root::new("cli-exit");
    let crossed = [board(&r.0, "a", vec![mean(3.3)]), board(&r.0, "b", vec![row("mean", 3.45, Verdict::Crossed)])];
    let out = units(&crossed, &[]);
    assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stdout));
    assert!(String::from_utf8_lossy(&out.stdout).contains("[FAIL]        b"));
    let open = [board(&r.0, "c", vec![row("mean", 3.395, Verdict::NotChecked)])];
    let out = units(&open, &[]);
    assert_eq!(out.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&out.stdout).contains("[not checked] c: CH1 mean: Too close to the limit to call."), "{}", String::from_utf8_lossy(&out.stdout));
    // Nothing to read is no answer at all.
    assert_eq!(units(&[], &[]).status.code(), Some(2));
    let out = units(&[r.0.join("nothing.quarter.txt")], &[]);
    assert_eq!(out.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&out.stdout).contains("[not read]"));
}

#[test]
fn the_page_names_every_source_by_its_sum() {
    let r = Root::new("cli-page");
    let files = three(&r.0);
    let page = r.0.join("units.html");
    let out = units(&files, &["--page", page.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let html = std::fs::read_to_string(&page).unwrap();
    for f in &files {
        let h = quarter_link::handover::read(f).unwrap().handover;
        for s in &h.sources {
            assert!(html.contains(&s.sha256), "{} of {} is not on the page", s.path, f.display());
        }
        assert!(html.contains(&quarter_link::handover::file_sums(f).unwrap().0), "the handover file itself");
    }
    assert!(html.contains("board-03") && html.contains("does not work them out again"));
    // A page that is there already is not written over.
    assert_eq!(units(&files, &["--page", page.to_str().unwrap()]).status.code(), Some(2));
    // JSON, for a program.
    let out = units(&files, &["--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((v["exit_code"].as_i64(), v["pools"][0]["groups"][0]["values"].as_array().map(Vec::len)), (Some(0), Some(3)));
}

/// Four boards of 3.29, 3.31, 3.36 and 3.45 V against 3.2 to 3.4 V, from the files that Voltage writes. By hand: the mean is 13.41 / 4 = 3.3525,
/// the squares of the distances add up to 0.0152750, so s = sqrt(0.0152750 / 3) = 0.0713559. The worst is the one that is 0.05 over, and 3 of 4
/// passed, 75 %.
#[test]
fn row_122_boards_from_voltage_are_pooled_with_the_worst_the_spread_and_the_yield() {
    let r = Root::new("row-122");
    let mut files: Vec<PathBuf> = [("b1", 3.29), ("b2", 3.31), ("b3", 3.36)].iter().map(|(n, v)| board(&r.0, n, vec![mean(*v)])).collect();
    files.push(board(&r.0, "b4", vec![row("mean", 3.45, Verdict::Crossed)]));
    let page = r.0.join("lot.html");
    let out = units(&files, &["--page", page.to_str().unwrap()]);
    let words = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(3), "{words}");
    assert!(words.contains("4 units. 3 passed, 1 crossed, 0 not checked. Yield 75.0 % (3 of 4 passed)") && words.contains("Worst b4"), "{words}");
    let out = units(&files, &["--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let g = &v["pools"][0]["groups"][0];
    let number = |k: &str| g[k].as_f64().unwrap_or_else(|| panic!("no {k} in {g}"));
    for (k, want) in [("mean", 3.3525), ("s", 0.0713559), ("lowest", 3.29), ("highest", 3.45)] {
        assert!((number(k) - want).abs() < 1e-6, "{k}: {}", number(k));
    }
    assert_eq!((g["worst"]["unit"].as_str(), g["crossed"].as_u64(), g["held"].as_u64()), (Some("b4"), Some(1), Some(3)));
    let html = std::fs::read_to_string(&page).unwrap();
    assert!(html.contains("b4") && html.contains("75.0 %"), "the page has the worst unit and the yield");
    // A board that Voltage did not check is no pass: 3 of 5, and 75 % of those that were checked.
    files.push(board(&r.0, "b5", vec![row("mean", 3.395, Verdict::NotChecked)]));
    let words = String::from_utf8_lossy(&units(&files, &[]).stdout).into_owned();
    assert!(words.contains("Yield 60.0 % (3 of 5 passed); 75.0 % of the 4 checked"), "{words}");
}
