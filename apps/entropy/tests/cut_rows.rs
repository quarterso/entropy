//! Round 3: the commands of rows 23, 20, 26, 27, 85, 32 and 29 (`stack`, `columns`, `text`, `time`, `align`, `transform`,
//! `convert`) on a file that is cut at every byte, through the same door as a user (the table reader of `entropy::tidy`, then
//! the command). A cut must never panic and never hang, and a cut in the middle of a line must never give exit 0: either the
//! file is refused, or the answer says that it may be cut (5). `stack` and `align` take two files, and the cut is tried in the
//! first and in the second. A cut that ends where a line ends is a shorter table that is whole, and may be answered.
//!
//! The smallest table of the repository (examples/mean/fill-few.csv) is used wherever the command takes numbers. The
//! repository has no file with dates, so `time` and `align` use a table of three rows that is written here, and say so.
#![cfg(feature = "sql")]

mod close_common;

use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use entropy::reshape::{self, Side, Tf};
use entropy::tidy::{Raw, Report};

fn points(len: usize) -> Vec<usize> {
    if len <= 20_000 {
        (0..len).collect()
    } else {
        let mut v: Vec<usize> = (0..400).map(|i| i * len / 400).collect();
        v.extend([len - 3, len - 2, len - 1]);
        v
    }
}

fn guarded<T: Send + 'static>(what: &str, cut: usize, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(v) => v,
        Err(RecvTimeoutError::Timeout) => panic!("{what} cut at byte {cut}: no answer in 20 seconds"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} cut at byte {cut}: it panicked"),
    }
}

fn example(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(rel)).unwrap()
}

const DATES: &str = "ts,v\n2026-12-21 08:15:30,1\n2026-12-21 08:15:40,2\n2026-12-21 08:15:50,3\n";
const DATES_B: &str = "ts,w\n2026-12-21 08:15:40,7\n2026-12-21 08:15:50,8\n2026-12-21 08:16:00,9\n";

/// For every cut of `full`: `run` is the command on the cut text. A cut mid-line is refused or said to be maybe cut.
fn every_cut(name: &str, full: &str, run: impl Fn(&str) -> Result<Report, String> + Send + Sync + Clone + 'static) {
    let mut whole_answers = 0usize;
    for k in points(full.len()) {
        let cut = full[..k].to_string();
        let mid_line = !(cut.is_empty() || cut.ends_with('\n'));
        let (c, r) = (cut.clone(), run.clone());
        let got = guarded(name, k, move || r(&c).map(|rep| (rep.code, rep.out.is_some())));
        if mid_line {
            if let Ok((code, _)) = got {
                assert!(code != 0, "{name} cut at byte {k} ({cut:?}): exit 0 for a file that may be cut");
            }
        } else if got.is_ok() {
            whole_answers += 1;
        }
    }
    // The whole file is answered, so the test is not passing on refusals alone.
    let whole = run(full);
    assert!(whole.is_ok(), "{name}: the whole file is refused: {:?}", whole.err());
    assert!(whole_answers > 0 || full.lines().count() <= 1, "{name}: no cut that ends at a line end was answered");
}

fn read(text: &str) -> Result<Raw, String> {
    Raw::read(text.as_bytes())
}

#[test]
fn the_single_table_commands_on_a_cut_table_of_the_repository() {
    let full = example("mean/fill-few.csv");
    every_cut("columns", &full, |t| reshape::columns(&read(t)?, &[("fill (g)".into(), "f".into())], None, None, false, "x"));
    every_cut("columns order", &full, |t| reshape::columns(&read(t)?, &[], Some("fill (g)"), None, false, "x"));
    every_cut("text", &full, |t| reshape::text(&read(t)?, "fill (g)", true, Some("lower"), None, "", None, None, &[], "x"));
    every_cut("text extract", &full, |t| reshape::text(&read(t)?, "fill (g)", false, None, None, "", Some("(\\d+)\\."), None, &[], "x"));
    every_cut("transform ln", &full, |t| reshape::transform(&read(t)?, "fill (g)", Tf::Ln, "x"));
    every_cut("transform boxcox", &full, |t| reshape::transform(&read(t)?, "fill (g)", Tf::BoxCox(None), "x"));
    every_cut("transform power", &full, |t| reshape::transform(&read(t)?, "fill (g)", Tf::Power(2.), "x"));
    every_cut("convert", &full, |t| reshape::convert(&read(t)?, "fill (g)", "kg", None, "x"));
}

#[test]
fn time_on_a_cut_table_of_dates() {
    every_cut("time", DATES, |t| reshape::time(&read(t)?, "ts", None, Some("hour"), &["weekday".to_string(), "week".to_string()], "x"));
}

#[test]
fn stack_on_a_whole_table_and_a_cut_one_in_either_place() {
    let full = example("mean/fill-few.csv");
    let whole = read(&full).unwrap();
    let w = whole.clone();
    every_cut("stack second", &full, move |t| reshape::stack(&[("whole.csv".to_string(), w.clone()), ("cut.csv".to_string(), read(t)?)], "source"));
    let w = whole.clone();
    every_cut("stack first", &full, move |t| reshape::stack(&[("cut.csv".to_string(), read(t)?), ("whole.csv".to_string(), w.clone())], "source"));
}

#[test]
fn align_on_a_whole_series_and_a_cut_one_in_either_place() {
    let whole_a = read(DATES).unwrap();
    let whole_b = read(DATES_B).unwrap();
    let wb = whole_b.clone();
    every_cut("align second cut", DATES, move |t| {
        let a = read(t)?;
        reshape::align(&Side { label: "a.csv", raw: &a, time: "ts" }, &Side { label: "b.csv", raw: &wb, time: "ts" }, None, None, None)
    });
    let wa = whole_a.clone();
    every_cut("align first cut", DATES_B, move |t| {
        let b = read(t)?;
        reshape::align(&Side { label: "a.csv", raw: &wa, time: "ts" }, &Side { label: "b.csv", raw: &b, time: "ts" }, Some("10s"), None, None)
    });
}

/// The same through the command line, for a few cuts: two files on the command line, one of them cut.
#[test]
fn the_command_line_on_a_cut_second_file() {
    let d = close_common::folder("cutrows");
    let full = example("mean/fill-few.csv");
    let whole = close_common::put(&d, "whole.csv", &full);
    let to = d.join("o.csv").to_string_lossy().into_owned();
    for k in [0, 3, full.len() / 3, full.len() / 2, full.len() - 1] {
        let cut = close_common::put(&d, "cut.csv", &full[..k]);
        let _ = std::fs::remove_file(&to);
        let (code, o, e) = close_common::entropy(&d, &["stack", &whole, &cut, "--to", &to]);
        assert!(code >= 0 && code != 101 && !e.contains("panicked"), "cut at {k}: {code} {o}{e}");
        let at_line_end = full[..k].is_empty() || full[..k].ends_with('\n');
        if !at_line_end {
            assert!(code != 0, "stack cut at byte {k}: said 0 for a file that may be cut: {o}{e}");
        }
    }
}
