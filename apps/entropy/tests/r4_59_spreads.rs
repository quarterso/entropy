//! Job 59, round 4: `entropy spreads`, the test that spreads are equal: F (two groups only), Bartlett and Levene (median
//! version). Numbers are worked by hand below; no web page was used for them.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const TWO: &str = "g,x\nA,1\nA,2\nA,3\nA,4\nA,5\nB,2\nB,4\nB,6\nB,8\nB,10\n";

/// A = 1..5 (variance 2.5), B = 2 4 6 8 10 (variance 10), both with 5 values.
/// F = 2.5 / 10 = 0.25 on 4 and 4 degrees of freedom. For d1 = d2 = 4 the beta with a = b = 2 gives P(F <= f) = 3x^2 - 2x^3 with
/// x = f / (1 + f) = 0.2: 0.12 - 0.016 = 0.104, so the two-sided p is 0.208.
/// Bartlett: pooled variance 6.25, N - k = 8, numerator 8 ln 6.25 - 4 ln 2.5 - 4 ln 10 = 14.660652 - 12.875503 = 1.785149, correction
/// 1 + (1/4 + 1/4 - 1/8) / 3 = 1.125, T = 1.586799 on 1 degree of freedom; p = 2 (1 - Phi(sqrt(T) = 1.259682)) = 0.2079.
/// Levene, median version: medians 3 and 6, distances A 2 1 0 1 2 (mean 1.2), B 4 2 0 2 4 (mean 2.4), mean of all 1.8;
/// numerator 5 (0.6)^2 + 5 (0.6)^2 = 3.6, denominator (0.64+0.04+1.44+0.04+0.64) + (2.56+0.16+5.76+0.16+2.56) = 2.8 + 11.2 = 14,
/// W = 8 / 1 * 3.6 / 14 = 2.057143 on 1 and 8 degrees of freedom; F(1, 8) is t(8) squared, t = 1.434268, p = 0.19 (t(0.90, 8) =
/// 1.397 and t(0.95, 8) = 1.860 are the neighbours, so p lies between 0.1 and 0.2).
#[test]
fn row_59_all_three_tests_against_hand_values() {
    let d = folder("59a");
    let f = put(&d, "t.csv", TWO);
    let (code, o, e) = entropy(&d, &["spreads", &f, "x", "--by", "g"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "F = "), 0.25, 1e-6, "F");
    let fl = o.lines().find(|l| l.starts_with("F test")).unwrap();
    assert!(fl.contains("on 4 and 4 degrees"), "{fl}");
    // p is printed with two digits (0.21), so the hand value 0.208 is held to 0.006.
    near(after(fl, "p = "), 0.208, 6e-3, "F p");
    let bl = o.lines().find(|l| l.starts_with("Bartlett")).unwrap();
    near(after(bl, "T = "), 1.586799, 1e-4, "T");
    near(after(bl, "p = "), 0.2079, 6e-3, "Bartlett p");
    let ll = o.lines().find(|l| l.starts_with("Levene")).unwrap();
    near(after(ll, "W = "), 2.057143, 1e-4, "W");
    assert!(ll.contains("on 1 and 8 degrees") && ll.contains("median version"), "{ll}");
    let p = after(ll, "p = ");
    assert!(p > 0.1 && p < 0.2, "{p}");
    assert!(o.contains("F and Bartlett lean on the values being normal") && o.contains("Levene, in the median version, does not lean on it"), "{o}");
    assert!(o.contains("No difference of spreads is shown"), "{o}");
}

/// Three groups: F is for two only and says so; Bartlett and Levene are done. A 1 2 3 (sd 1), B 2 4 6 (sd 2), C 10 20 30 25 15 (sd 7.9).
#[test]
fn row_59_three_groups_have_no_f_and_say_why() {
    let d = folder("59b");
    let f = put(&d, "t.csv", "g,x\nA,1\nA,2\nA,3\nB,2\nB,4\nB,6\nC,10\nC,20\nC,30\nC,25\nC,15\n");
    let (code, o, e) = entropy(&d, &["spreads", &f, "x", "--by", "g"]);
    assert!(code == 1 || code == 0, "{o}{e}");
    assert!(o.contains("F was not done: it is for two groups only") && !o.contains("F test"), "{o}");
    let bl = o.lines().find(|l| l.starts_with("Bartlett")).unwrap();
    assert!(bl.contains("on 2 degrees"), "{bl}");
    let ll = o.lines().find(|l| l.starts_with("Levene")).unwrap();
    assert!(ll.contains("on 2 and 8 degrees"), "{ll}");
    // Bartlett's T is 7.19 here (p = 0.027) (the spreads are 1, 2 and 7.9), and Levene's W = 4 * 68.9 / 73.3 = 3.76 by hand (medians 2, 4, 20).
    assert!(after(bl, "T = ") > 5., "{bl}");
    near(after(ll, "W = "), 3.76, 0.05, "W");
}

#[test]
fn row_59_one_group_one_value_or_no_spread_is_not_checked() {
    let d = folder("59c");
    let (code, o, _) = entropy(&d, &["spreads", &put(&d, "one.csv", "g,x\nA,1\nA,2\nA,3\n"), "x", "--by", "g"]);
    assert_eq!((code, o.contains("Not checked: equal spreads need at least 2 groups, and there is 1")), (5, true), "{o}");
    let (code, o, _) = entropy(&d, &["spreads", &put(&d, "single.csv", "g,x\nA,1\nA,2\nA,3\nB,7\n"), "x", "--by", "g"]);
    assert_eq!((code, o.contains("group B has 1 value")), (5, true), "{o}");
    // Every value equal, in every group: no spread to compare, never a verdict.
    let (code, o, _) = entropy(&d, &["spreads", &put(&d, "eq.csv", "g,x\nA,5\nA,5\nB,5\nB,5\n"), "x", "--by", "g"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Levene was not done") && o.contains("Bartlett was not done") && o.contains("F was not done") && o.contains("Not checked") && !o.contains("No difference"), "{o}");
    // One group does not vary: F and Bartlett (a logarithm of 0) are not done, Levene is, and finds the spread.
    let (code, o, _) = entropy(&d, &["spreads", &put(&d, "flat.csv", "g,x\nA,1\nA,2\nA,3\nA,4\nB,5\nB,5\nB,5\nB,5\n"), "x", "--by", "g"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("F was not done: the values of B do not vary") && o.contains("Bartlett was not done: the values of B do not vary") && !o.contains("Bartlett:"), "{o}");
}

/// A blank or a word among the values, a blank group, are left out and said, and the exit is 5.
#[test]
fn row_59_blanks_and_words_are_counted_and_the_answer_is_not_whole() {
    let d = folder("59d");
    for (name, text) in [("blank.csv", format!("{TWO}A,\n")), ("word.csv", format!("{TWO}A,oops\n")), ("nogroup.csv", format!("{TWO},7\n"))] {
        let (code, o, e) = entropy(&d, &["spreads", &put(&d, name, &text), "x", "--by", "g"]);
        assert_eq!(code, 5, "{name}: {o}{e}");
        assert!(o.contains("Left out: 1 row") && o.contains("Not everything was read"), "{name}: {o}");
        // The other rows were still compared.
        near(after(&o, "F = "), 0.25, 1e-6, name);
    }
}

/// Values like 1000000.001: the spread keeps its digits. A = 1000000.001 .002 .003 (sd 0.001), B = 1000000.001 .003 .005 (sd 0.002):
/// F = 0.25 on 2 and 2, and for d1 = d2 = 2 P(F > f) = 1 / (1 + f) = 0.8, so P(F <= 0.25) = 0.2 and the two-sided p is 0.4.
#[test]
fn row_59_nearly_equal_large_numbers_keep_their_digits() {
    let d = folder("59e");
    let f = put(&d, "big.csv", "g,x\nA,1000000.001\nA,1000000.002\nA,1000000.003\nB,1000000.001\nB,1000000.003\nB,1000000.005\n");
    let (code, o, e) = entropy(&d, &["spreads", &f, "x", "--by", "g"]);
    assert_eq!(code, 0, "{o}{e}");
    let sd = |g: &str| after(o.lines().find(|l| l.trim_start().starts_with(g)).unwrap(), "standard deviation ");
    near(sd("A "), 0.001, 1e-7, "sd A");
    near(sd("B "), 0.002, 1e-7, "sd B");
    near(after(&o, "F = "), 0.25, 1e-3, "F");
    near(after(o.lines().find(|l| l.starts_with("F test")).unwrap(), "p = "), 0.4, 2e-3, "F p");
}

#[test]
fn row_59_names_that_do_not_exist_or_stand_twice() {
    let d = folder("59f");
    let f = put(&d, "t.csv", TWO);
    for a in [vec!["spreads", f.as_str(), "y", "--by", "g"], vec!["spreads", f.as_str(), "x", "--by", "h"], vec!["spreads", f.as_str(), "x"], vec!["spreads", f.as_str(), "x", "--by", "x"]] {
        let (code, _, e) = entropy(&d, &a);
        assert_eq!(code, 2, "{a:?}: {e}");
    }
    let g = put(&d, "twice.csv", "g,g\nA,1\nB,2\n");
    let (code, _, e) = entropy(&d, &["spreads", &g, "g", "--by", "g"]);
    assert_eq!(code, 2, "{e}");
    let h = put(&d, "twice2.csv", "g,x,x\nA,1,2\nB,2,3\nA,3,4\n");
    let (code, _, e) = entropy(&d, &["spreads", &h, "x", "--by", "g"]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("a column x and a column x 2"), "{e}");
}

#[test]
fn row_59_a_cut_file_is_never_answered() {
    let d = folder("59g");
    cut_everywhere(&d, "t.csv", "g,x\nA,1\nA,2\nA,3\nB,2\nB,4\nB,6.5\n", &["spreads", "@", "x", "--by", "g"]);
}

/// In a group of two values both are as far from the median, so Levene has nothing to compare. Rounding (1.1 and 2.3 lie
/// 0.6000000000000001 and 0.5999999999999999 from 1.7) must not turn that into a huge W and "the spreads differ".
#[test]
fn row_59_groups_of_two_are_not_told_to_differ_by_rounding() {
    let d = folder("59two");
    for text in ["g,x\nA,1.1\nA,2.3\nB,5.1\nB,5.4\n", "g,x\nA,0.1\nA,0.7\nB,100.3\nB,101.9\nC,3.3\nC,9.6\n"] {
        let f = put(&d, "two.csv", text);
        let (code, o, e) = entropy(&d, &["spreads", &f, "x", "--by", "g"]);
        assert_eq!(code, 5, "{o}{e}");
        assert!(o.contains("Levene was not done") && !o.contains("The spreads differ"), "{o}");
    }
}
