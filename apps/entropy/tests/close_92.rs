//! Row 92: compare runs and say if the gap is luck, in `entropy runs`. With two runs or more on each side a moved metric is
//! held against the spread of the runs (Welch's t-test), and the answer is said in words with the p. With one run on a side
//! nothing can be said about luck, and the answer says so.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

fn side(d: &std::path::Path, tag: &str, values: &[f64]) -> Vec<String> {
    values.iter().enumerate().map(|(i, v)| put(d, &format!("{tag}{i}.json"), &format!("{{\"acc\": {v}}}"))).collect()
}

fn runs(d: &std::path::Path, a: &[f64], b: &[f64], more: &[&str]) -> (i32, String, String) {
    let (fa, fb) = (side(d, "a", a), side(d, "b", b));
    let mut args = vec!["runs"];
    fa.iter().for_each(|f| args.extend(["--a", f.as_str()]));
    fb.iter().for_each(|f| args.extend(["--b", f.as_str()]));
    args.extend_from_slice(more);
    entropy(d, &args)
}

/// A: 0.90 0.92 0.91, mean 0.91, standard deviation 0.01. B: 0.95 0.96 0.94, mean 0.95, standard deviation 0.01.
/// Welch: t = 0.04 / sqrt(0.0001 / 3 + 0.0001 / 3) = 4.899, 4 degrees of freedom, two-sided p = 0.00805 (numerical
/// integration of the t density, by hand in Python). Far from luck.
#[test]
fn a_gap_far_beyond_the_spread_is_unlikely_to_be_luck() {
    let d = folder("92-real");
    let (code, out, err) = runs(&d, &[0.90, 0.92, 0.91], &[0.95, 0.96, 0.94], &[]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("moved    acc: 0.91 -> 0.95") && out.contains("unlikely to be luck (p = 0.008, Welch's t-test)"), "{out}");
    assert!(out.contains("note: Luck is asked with Welch's t-test on the values of the runs of each side"), "{out}");
}

/// A: 0.90 0.92 0.91. B: 0.91 0.93 0.92, mean 0.92. t = 0.01 / 0.008165 = 1.2247, 4 degrees of freedom, p = 0.2879: that
/// much happens by chance in about 3 of 10 pairs of sets, so luck is not ruled out.
#[test]
fn a_gap_inside_the_spread_may_be_luck() {
    let d = folder("92-luck");
    let (code, out, err) = runs(&d, &[0.90, 0.92, 0.91], &[0.91, 0.93, 0.92], &[]);
    assert_eq!(code, 1, "{out}{err}");
    let line = out.lines().find(|l| l.contains("moved    acc")).expect(&out);
    assert!(line.ends_with("luck cannot be ruled out (p = 0.29, Welch's t-test)"), "{out}");
    assert!(!line.contains("unlikely to be luck"), "{out}");
}

/// One run on a side cannot show how much a result varies by chance: it is said, for the metric and for the whole.
#[test]
fn one_run_on_a_side_cannot_say_if_it_is_luck() {
    let d = folder("92-one");
    let (code, out, _) = runs(&d, &[0.90], &[0.95], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cannot say if it is luck: side A has one run") && out.contains("note: one run each side: may be noise"), "{out}");
    assert!(!out.lines().any(|l| l.contains("moved") && (l.contains("unlikely to be luck") || l.contains("cannot be ruled out"))), "{out}");
    let (_, out, _) = runs(&d, &[0.90, 0.92, 0.91], &[0.95], &[]);
    assert!(out.contains("cannot say if it is luck: side B has one run"), "{out}");
}

/// Runs of a side that all gave one value leave no spread to test against: said, not guessed.
#[test]
fn runs_that_never_vary_give_no_verdict_on_luck() {
    let d = folder("92-flat");
    let (code, out, _) = runs(&d, &[0.9, 0.9], &[0.95, 0.95], &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cannot say if it is luck: the runs of a side all gave the same value"), "{out}");
}

/// Nothing is said about luck for what did not move, and the same words are in the JSON.
#[test]
fn what_did_not_move_has_no_verdict_and_the_json_has_the_p() {
    let d = folder("92-json");
    let (code, out, _) = runs(&d, &[0.9, 0.9], &[0.9, 0.9], &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("luck"), "{out}");
    let (_, out, _) = runs(&d, &[0.90, 0.92, 0.91], &[0.95, 0.96, 0.94], &["--json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let m = &v["metrics"][0];
    assert!((m["luck"].as_f64().unwrap() - 0.008_049_89).abs() < 1e-6, "{out}");
    assert!(m["luck_words"].as_str().unwrap().starts_with("unlikely to be luck"), "{out}");
}
