//! Job 63, round 4: `entropy tolerance`, a normal tolerance interval, one-sided and two-sided, with the coverage and the
//! confidence given by the person. The factors are held against the NIST/SEMATECH e-Handbook of Statistical Methods, section
//! 7.2.6.3 "Tolerance intervals for a normal distribution" (page prc263.htm, opened on 22 December 2026 through a web fetch tool;
//! only its numbers are used): coverage 0.90, confidence 0.99, N = 43: two-sided factor 2.217 (Howe), one-sided 1.8740 (non-central
//! t); N = 6: one-sided 4.4111 (non-central t). The page's Natrella formula for N = 6 gives 5.2808, which the test also works from
//! the formula, as a check that the coverage and the confidence of the N = 6 line are the same 0.90 and 0.99.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

#[test]
fn row_63_the_factors_are_those_of_nist() {
    near(entropy::dist::k_one_sided(43, 0.90, 0.99), 1.8740, 6e-5, "k1 N=43");
    near(entropy::dist::k_one_sided(6, 0.90, 0.99), 4.4111, 6e-5, "k1 N=6");
    near(entropy::dist::k_two_sided_howe(43, 0.90, 0.99), 2.217, 6e-4, "k2 N=43");
    // The formula of Natrella for N = 6: a = 1 - zg^2 / (2 (n - 1)), b = zp^2 - zg^2 / n, k = (zp + sqrt(zp^2 - a b)) / a, which
    // is 5.2808 on the page with zp = 1.28155 and zg = 2.32635.
    let (zp, zg, n) = (entropy::dist::norm_q(0.90), entropy::dist::norm_q(0.99), 6.0_f64);
    let a = 1. - zg * zg / (2. * (n - 1.));
    let b = zp * zp - zg * zg / n;
    near((zp + (zp * zp - a * b).sqrt()) / a, 5.2808, 5e-4, "Natrella N=6");
    near(zp, 1.281552, 1e-5, "z 0.90");
    near(zg, 2.326348, 1e-5, "z 0.99");
}

/// Howe by hand for n = 10, coverage 0.95, confidence 0.95: z(0.975) = 1.959964, chi-square lower 5 % point of 9 degrees of freedom =
/// 3.325113 (the tables), nu (1 + 1/n) = 9.9, 9.9 / 3.325113 = 2.977317, sqrt = 1.725490, k = 3.38196. Values 1..10: mean 5.5, sd
/// 3.0276504, so the interval is 5.5 +- 3.38196 * 3.0276504 = 5.5 +- 10.2394 = -4.7394 to 15.7394.
#[test]
fn row_63_two_sided_from_a_file_with_the_method_said() {
    let d = folder("63a");
    let f = put(&d, "x.csv", "x\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n");
    let (code, o, e) = entropy(&d, &["tolerance", &f, "x", "--coverage", "0.95", "--confidence", "95%"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Factor k"), 3.38196, 2e-4, "k");
    near(field(&o, "Mean"), 5.5, 1e-9, "mean");
    near(field(&o, "Standard deviation"), 3.0276504, 1e-6, "sd");
    let line = o.lines().find(|l| l.trim_start().starts_with("Interval")).unwrap();
    let to: Vec<&str> = line.trim_start().strip_prefix("Interval").unwrap().split(" to ").collect();
    near(to[0].trim().parse().unwrap(), -4.7394, 2e-3, "low");
    near(to[1].trim().parse().unwrap(), 15.7394, 2e-3, "high");
    assert!(o.contains("Method: Howe's approximation of the two-sided factor") && o.contains("not the exact factor") && o.contains("its error is not measured here"), "{o}");
    assert!(o.contains("95 % of the population, with confidence 95 %"), "{o}");
}

/// Six values 10 12 11 13 9 11: mean 11, deviations -1 1 0 2 -2 0, sum of squares 10, variance 2, sd 1.4142136. One-sided upper
/// with coverage 0.90 and confidence 0.99 and N = 6: k = 4.4111 (NIST), so the limit is 11 + 4.4111 * 1.4142136 = 17.2384, and the
/// lower one is 11 - 6.2384 = 4.7616.
#[test]
fn row_63_one_sided_from_a_file_uses_the_exact_factor() {
    let d = folder("63b");
    let f = put(&d, "x.csv", "x\n10\n12\n11\n13\n9\n11\n");
    let (code, o, e) = entropy(&d, &["tolerance", &f, "x", "--coverage", "0.9", "--confidence", "0.99", "--side", "upper"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Factor k"), 4.4111, 1e-4, "k");
    near(after(&o, "up to "), 17.2384, 1e-3, "upper");
    assert!(o.contains("the exact one-sided factor") && o.contains("error in k under 0.0001"), "{o}");
    let (code, o, _) = entropy(&d, &["tolerance", &f, "x", "--coverage", "0.9", "--confidence", "0.99", "--side", "lower"]);
    assert_eq!(code, 0, "{o}");
    let l = o.lines().find(|l| l.contains("and above")).unwrap();
    near(l.trim_start().strip_prefix("Interval").unwrap().trim().split(' ').next().unwrap().parse().unwrap(), 4.7616, 1e-3, "lower");
    assert!(o.contains("and above"), "{o}");
}

#[test]
fn row_63_what_the_person_gives_is_needed_and_never_guessed() {
    let d = folder("63c");
    let f = put(&d, "x.csv", "x\n10\n12\n11\n13\n9\n11\n");
    for a in [
        vec!["tolerance", f.as_str(), "x", "--confidence", "0.95"],
        vec!["tolerance", f.as_str(), "x", "--coverage", "0.95"],
        vec!["tolerance", f.as_str(), "x", "--coverage", "95", "--confidence", "0.95"],
        vec!["tolerance", f.as_str(), "x", "--coverage", "1", "--confidence", "0.95"],
        vec!["tolerance", f.as_str(), "x", "--coverage", "0.9", "--confidence", "0"],
        vec!["tolerance", f.as_str(), "x", "--coverage", "0.9", "--confidence", "0.9", "--side", "both"],
        vec!["tolerance", f.as_str(), "y", "--coverage", "0.9", "--confidence", "0.9"],
    ] {
        let (code, o, e) = entropy(&d, &a);
        assert_eq!(code, 2, "{a:?}: {o}{e}");
    }
}

#[test]
fn row_63_blanks_one_value_no_spread_and_other_gaps_are_not_checked() {
    let d = folder("63d");
    let run = |name: &str, text: &str| {
        let f = put(&d, name, text);
        entropy(&d, &["tolerance", &f, "x", "--coverage", "0.9", "--confidence", "0.9"])
    };
    for (name, text, says) in [
        ("blank.csv", "id,x\n1,1\n2,2\n3,\n4,4\n5,5\n", "1 cell is blank or no number"),
        ("word.csv", "x\n1\n2\noops\n4\n5\n6\n", "1 cell is blank or no number"),
        ("one.csv", "x\n1\n", "needs at least 2 values, and there is 1"),
        ("none.csv", "x\n", "needs at least 2 values"),
        ("equal.csv", "x\n5\n5\n5\n5\n", "the values do not vary"),
        ("equal_big.csv", "x\n1000000.001\n1000000.001\n1000000.001\n", "the values do not vary"),
    ] {
        let (code, o, e) = run(name, text);
        assert!(code == 5 || (name == "none.csv" && code == 2), "{name}: {code} {o}{e}");
        if code == 5 {
            assert!(o.contains("Not checked") && o.contains(says) && !o.contains("Interval"), "{name}: {o}");
        }
    }
}

/// Values 1000000.001 .002 .003 .004 .005: sd 0.001581139, which needs the digits after the point.
#[test]
fn row_63_nearly_equal_large_numbers_keep_their_digits() {
    let d = folder("63e");
    let f = put(&d, "x.csv", "x\n1000000.001\n1000000.002\n1000000.003\n1000000.004\n1000000.005\n");
    let (code, o, e) = entropy(&d, &["tolerance", &f, "x", "--coverage", "0.9", "--confidence", "0.9"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Standard deviation"), 0.001581139, 1e-7, "sd");
}

#[test]
fn row_63_a_cut_file_is_never_answered() {
    let d = folder("63f");
    cut_everywhere(&d, "x.csv", "x\n10\n12\n11\n13\n9\n11.5\n", &["tolerance", "@", "x", "--coverage", "0.9", "--confidence", "0.9"]);
}
