//! Subgroups that are numbered, that are so many rows, and that stand across a row.
#![cfg(feature = "sql")]

mod gaps_common;

use entropy::capability::capability;
use gaps_common::{entropy, field, folder, long, numbers, put, wide};

/// Worked out by hand from the 105 gaps (python3): pooled 12.21454, Cp 0.40935, Cpk 0.28200, Pp 0.35603, Ppk 0.24527. The mean
/// 259.667 is the one that is published at
/// https://support.sas.com/documentation/cdl/en/qcug/63922/HTML/default/qcug_shewhart_a0000003824.htm
#[test]
fn the_gaps_by_the_pooled_deviation() {
    let (v, g) = numbers();
    let c = capability(&v, Some(&g), Some(240.), Some(270.)).unwrap();
    for (a, b) in [(c.mean, 259.667), (c.within, 12.21454), (c.cp.unwrap(), 0.40935), (c.cpk.unwrap(), 0.28200), (c.pp.unwrap(), 0.35603), (c.ppk.unwrap(), 0.24527)] {
        assert!((a - b).abs() < 5e-4, "{a} {b}");
    }
}

/// Samples numbered 1 to 21, every 5 rows, and one sample in each row are the same subgroups, and give one answer.
#[test]
fn three_ways_to_say_the_same_subgroups_give_one_answer() {
    let d = folder("lead-ways");
    let (l, w) = (put(&d, "long.csv", &long()), put(&d, "wide.csv", &wide()));
    let runs: [&[&str]; 3] = [&["capability", &l, "gap", "--by", "sample"], &["capability", &l, "gap", "--size", "5"], &["capability", &w, "--across", "g1,g2,g3,g4,g5"]];
    for run in runs {
        let (code, out, err) = entropy(&d, &[run, &["--least", "240", "--most", "270"]].concat());
        assert_eq!(code, 1, "{run:?}: {out}{err}");
        assert_eq!((field(&out, "Cp"), field(&out, "Cpk"), field(&out, "Ppk")), (0.409, 0.282, 0.245), "{run:?}: {out}");
        assert!(out.contains("pooled standard deviation"), "{out}");
    }
    // As single readings the numbers are others, so the subgroups were really used.
    let (_, out, _) = entropy(&d, &["capability", &l, "gap", "--least", "240", "--most", "270"]);
    assert_eq!(field(&out, "Cp"), 0.369, "{out}");
    let runs: [&[&str]; 3] = [&["control", &l, "gap", "--by", "sample"], &["control", &l, "gap", "--size", "5"], &["control", &w, "--across", "g1,g2,g3,g4,g5"]];
    for run in runs {
        let (code, out, err) = entropy(&d, run);
        assert!(code == 0 || code == 1, "{run:?}: {out}{err}");
        assert!(out.contains("X-bar: upper limit") && out.lines().any(|l| l.trim_start().starts_with("Points") && l.trim_end().ends_with("21")), "{run:?}: {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// What names no subgroups is refused with the reason. It never becomes single readings.
#[test]
fn what_names_no_subgroups_is_refused() {
    let d = folder("lead-refused");
    let rows: String = (0..40).map(|i| format!("{i},{}.5,{}\n", i % 7, 10 + i % 3)).collect();
    let f = put(&d, "t.csv", &format!("id,load,x\n{rows}"));
    let limits = ["--least", "0", "--most", "20"];
    for (how, why) in [(["--by", "id"], "hardly repeat"), (["--by", "load"], "decimals"), (["--by", "x"], "the measurement itself"), (["--size", "1"], "at least 2 rows"), (["--size", "40"], "fewer than two"), (["--size", "five"], "whole number")] {
        let (code, out, err) = entropy(&d, &[&["capability", f.as_str(), "x"][..], &how, &limits].concat());
        assert_eq!(code, 2, "{how:?}: {out}{err}");
        assert!(err.contains(why) && !out.contains("Cpk"), "{how:?}: {out}{err}");
    }
    let (code, _, err) = entropy(&d, &["control", &f, "x", "--by", "id", "--size", "5"]);
    assert!(code == 2 && err.contains("use one of"), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// Pieces numbered 1 to 5 in every sample are not subgroups of parts that were made together. It is said.
#[test]
fn numbers_that_start_again_are_said() {
    let d = folder("lead-again");
    let rows: String = numbers().0.iter().enumerate().map(|(i, v)| format!("{},{v}\n", i % 5 + 1)).collect();
    let f = put(&d, "t.csv", &format!("piece,gap\n{rows}"));
    let (_, out, err) = entropy(&d, &["capability", &f, "gap", "--by", "piece", "--least", "240", "--most", "270"]);
    assert!(out.contains("do not stand together") && out.contains("row 1 and again in row 6"), "{out}{err}");
    let _ = std::fs::remove_dir_all(d);
}
