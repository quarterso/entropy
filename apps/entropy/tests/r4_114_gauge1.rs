//! Job 114, round 4: `entropy gauge1`, the type 1 gauge study (Cg, Cgk). Numbers are worked by hand below; no web page was used.
//! Definition used and said by the command: Cg = (share/100 * T) / (sigmas * s), Cgk = (share/200 * T - |bias|) / (sigmas/2 * s),
//! bias = mean - reference, t = bias / (s / sqrt(n)) on n - 1 degrees of freedom.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// 25 readings of the reference part, 9.99 10.00 10.01 10.02 10.03 five times each (as a column). Reference 10.00.
/// Mean 10.01, bias 0.01, deviations -0.02 -0.01 0 0.01 0.02, sum of squares 5 * (4+1+0+1+4) e-4 = 0.005, variance 0.005 / 24 =
/// 2.083333e-4, s = 0.01443376. t = 0.01 / (0.01443376 / 5) = 3.464102 on 24 degrees of freedom; the one-sided 0.001 point of t(24)
/// is 3.467, so the two-sided p is about 0.002.
fn readings() -> String {
    let mut s = String::from("n,reading\n");
    let mut i = 0;
    for _ in 0..5 {
        for v in ["9.99", "10.00", "10.01", "10.02", "10.03"] {
            i += 1;
            s += &format!("{i},{v}\n");
        }
    }
    s
}

/// Tolerance 0.4: Cg = (0.2 * 0.4) / (6 * 0.01443376) = 0.08 / 0.0866025 = 0.923760; Cgk = (0.1 * 0.4 - 0.01) / (3 * 0.01443376) =
/// 0.03 / 0.0433013 = 0.692820. Both are under 1.33: FAIL, exit 1. The defaults are said.
#[test]
fn row_114_cg_cgk_bias_and_the_defaults_said() {
    let d = folder("114a");
    let f = put(&d, "r.csv", &readings());
    let (code, o, e) = entropy(&d, &["gauge1", &f, "reading", "--reference", "10.00", "--tolerance", "0.4"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Readings"), 25., 0., "n");
    near(field(&o, "Mean"), 10.01, 1e-9, "mean");
    near(field(&o, "Standard deviation"), 0.01443376, 1e-7, "sd");
    near(field(&o, "Cg"), 0.923760, 1e-5, "Cg");
    near(field(&o, "Cgk"), 0.692820, 1e-5, "Cgk");
    near(after(&o, "t = "), 3.464102, 1e-4, "t");
    assert!(o.contains("24 degrees of freedom"), "{o}");
    let p = after(&o, "degrees of freedom, p = ");
    assert!(p > 0.001 && p < 0.004, "{p}");
    for said in ["Share of tolerance    20 % (default)", "Sigmas                6 (default)", "Limit for Cg and Cgk  1.33 (default)"] {
        assert!(o.contains(said), "{said:?} in {o}");
    }
    assert!(o.contains("FAIL. Cg 0.92376") && o.contains("is below 1.33; Cgk 0.69282") && o.contains("The bias differs from 0"), "{o}");
    assert!(o.contains("Resolution            not given, so it is not judged"), "{o}");
}

/// Tolerance 4: Cg = 0.8 / 0.0866025 = 9.237604, Cgk = (0.4 - 0.01) / 0.0433013 = 9.006664. PASS at 1.33, and a limit that the person
/// gives (9.5) is held: 9.2376 < 9.5, FAIL. A share of 10 % halves Cg: 4.618802. Sigmas 8: Cg = 0.8 / (8 * 0.01443376) = 6.928203.
#[test]
fn row_114_pass_and_what_the_person_changes_is_used_and_said() {
    let d = folder("114b");
    let f = put(&d, "r.csv", &readings());
    let base = ["gauge1", f.as_str(), "reading", "--reference", "10.00", "--tolerance", "4"];
    let (code, o, e) = entropy(&d, &base);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Cg"), 9.237604, 1e-4, "Cg");
    near(field(&o, "Cgk"), 9.006664, 1e-4, "Cgk");
    assert!(o.contains("PASS. Cg and Cgk are at least 1.33"), "{o}");
    let with = |extra: &[&str]| { let mut a = base.to_vec(); a.extend_from_slice(extra); entropy(&d, &a) };
    let (code, o, _) = with(&["--limit", "9.5"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("Limit for Cg and Cgk  9.5\n") && !o.contains("(default)\n  Readings") && o.contains("FAIL"), "{o}");
    let (code, o, _) = with(&["--share", "10"]);
    assert_eq!(code, 0, "{o}");
    near(field(&o, "Cg"), 4.618802, 1e-4, "Cg 10 %");
    assert!(o.contains("Share of tolerance    10 %\n"), "{o}");
    let (_, o, _) = with(&["--sigmas", "8"]);
    near(field(&o, "Cg"), 6.928203, 1e-4, "Cg 8 sigmas");
    assert!(o.contains("Sigmas                8\n"), "{o}");
}

/// The resolution against the tolerance: 0.01 of 4 is 0.25 % (fine); 0.4 of 4 is 10 %, above the 5 % rule, and the verdict is FAIL
/// even though Cg and Cgk are high.
#[test]
fn row_114_the_resolution_is_held_against_the_tolerance_when_given() {
    let d = folder("114c");
    let f = put(&d, "r.csv", &readings());
    let base = ["gauge1", f.as_str(), "reading", "--reference", "10.00", "--tolerance", "4"];
    let (code, o, _) = entropy(&d, &[&base[..], &["--resolution", "0.01"]].concat());
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("Resolution            0.01 = 0.25 % of the tolerance"), "{o}");
    let (code, o, _) = entropy(&d, &[&base[..], &["--resolution", "0.4"]].concat());
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("the resolution is 10 % of the tolerance, above 5 %") && o.contains("FAIL"), "{o}");
}

#[test]
fn row_114_too_few_readings_no_spread_and_gaps_are_not_checked_and_never_a_pass() {
    let d = folder("114d");
    let full = readings();
    let run = |name: &str, text: &str| { let f = put(&d, name, text); entropy(&d, &["gauge1", &f, "reading", "--reference", "10", "--tolerance", "4"]) };
    // 24 readings: the numbers are shown and nothing is said of them.
    let few: String = full.lines().take(25).map(|l| format!("{l}\n")).collect();
    let (code, o, _) = run("few.csv", &few);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 24 readings, and this program judges from 25") && o.contains("Cg") && !o.contains("PASS"), "{o}");
    // All equal: Cg would be infinite.
    let (code, o, _) = run("eq.csv", &format!("reading\n{}", "10\n".repeat(30)));
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("all readings are equal") && !o.contains("PASS"), "{o}");
    let (code, o, _) = run("eqbig.csv", &format!("reading\n{}", "1000000.001\n".repeat(30)));
    assert_eq!(code, 5, "{o}");
    // A blank, a word.
    let (code, o, _) = run("blank2.csv", &full.replacen(",10.01\n", ",\n", 1));
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("1 cell is blank or no number") && !o.contains("PASS"), "{o}");
    let (code, o, _) = run("word.csv", &full.replacen(",10.01\n", ",oops\n", 1));
    assert_eq!(code, 5, "{o}");
    // One reading, none.
    let (code, o, _) = run("one.csv", "reading\n10\n");
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("needs at least 2 readings"), "{o}");
}

/// Readings 1000000.001 and so on: the spread keeps its digits. 25 readings 1000000.001 + 0.001 * {0 1 2 3 4}, five each: sd =
/// 0.001 * sqrt(50 / 24) = 0.001443376 and the mean 1000000.003.
#[test]
fn row_114_nearly_equal_large_numbers_keep_their_digits() {
    let d = folder("114e");
    let mut s = String::from("reading\n");
    for _ in 0..5 {
        for k in 0..5 {
            s += &format!("{:.3}\n", 1_000_000.001 + 0.001 * f64::from(k));
        }
    }
    let f = put(&d, "r.csv", &s);
    let (code, o, e) = entropy(&d, &["gauge1", &f, "reading", "--reference", "1000000.003", "--tolerance", "0.1"]);
    assert!(code == 0 || code == 1, "{o}{e}");
    near(field(&o, "Standard deviation"), 0.001443376, 1e-7, "sd");
    // Cg = (0.02) / (6 * 0.001443376) = 2.309401
    near(field(&o, "Cg"), 2.309401, 1e-3, "Cg");
}

#[test]
fn row_114_input_that_is_wrong_is_refused() {
    let d = folder("114f");
    let f = put(&d, "r.csv", &readings());
    for a in [
        vec!["gauge1", f.as_str(), "reading", "--tolerance", "4"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "10"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "10", "--tolerance", "0"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "10", "--tolerance", "-1"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "nan", "--tolerance", "4"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "10", "--tolerance", "4", "--share", "150"],
        vec!["gauge1", f.as_str(), "reading", "--reference", "10", "--tolerance", "4", "--sigmas", "0"],
        vec!["gauge1", f.as_str(), "nope", "--reference", "10", "--tolerance", "4"],
    ] {
        let (code, _, e) = entropy(&d, &a);
        assert_eq!(code, 2, "{a:?}: {e}");
    }
    let g = put(&d, "twice.csv", "reading,reading\n1,2\n");
    let (code, _, e) = entropy(&d, &["gauge1", &g, "reading", "--reference", "10", "--tolerance", "4"]);
    assert_eq!(code, 2, "{e}");
}

#[test]
fn row_114_a_cut_file_is_never_answered() {
    let d = folder("114g");
    cut_everywhere(&d, "r.csv", &(readings() + "26,10.015\n"), &["gauge1", "@", "reading", "--reference", "10", "--tolerance", "4"]);
}
