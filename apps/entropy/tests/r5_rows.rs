//! Round 5: rows 99, 60, 61, 54, 111, 112, 113 and 117. Every test starts at a file, runs the command that a person types, and reads
//! the words and the exit code. The numbers are worked by hand in the comments. Where a number came from a book or a table that
//! was not opened here, the comment says so ("from memory of the table, not opened"). Python 3 on the Mac was used only to
//! cross-check arithmetic (never to compile): it is named where it was used.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The two numbers of the line that has `label`, split at " to ".
fn two(o: &str, label: &str) -> (f64, f64) {
    let line = o.lines().find(|l| l.contains(label)).unwrap_or_else(|| panic!("no line with {label:?} in:\n{o}"));
    let rest = line.split(label).nth(1).unwrap();
    let mut it = rest.split(" to ");
    let num = |s: &str| -> f64 { s.trim().split_whitespace().next().unwrap().parse().unwrap_or_else(|_| panic!("{s:?} in {line:?}")) };
    (num(it.next().unwrap()), num(it.next().unwrap_or_else(|| panic!("no 'to' in {line:?}"))))
}

fn column(values: &[f64], name: &str) -> String {
    let mut s = format!("{name}\n");
    for v in values {
        s += &format!("{v}\n");
    }
    s
}

// ================================================================ 99

/// Eleven subgroups of 3. Ten are 1, 2, 3 (s = 1); the eleventh is 10, 14, 18 (s = 4). The mean of the s is 14 / 11 = 1.272727.
/// c4(3) = sqrt(pi) / 2 = 0.886227, sqrt(1 - c4^2) = sqrt(1 - 0.785398) = 0.463252, B4 = 1 + 3 * 0.463252 / 0.886227 = 2.568171 (the
/// handbook table says 2.568; from memory, not opened), B3 = 1 - 1.568171 < 0, so 0. Upper limit 2.568171 * 1.272727 = 3.268581. The
/// eleventh has s = 4, above it.
fn s_file(extra: &str, groups: usize) -> String {
    let mut s = "g,v\n".to_string();
    for g in 1..=groups {
        s += &format!("G{g},1\nG{g},2\nG{g},3\n");
    }
    s + extra
}

#[test]
fn row_99_s_chart_limits_and_the_subgroup_above_them() {
    let d = folder("99s");
    let f = put(&d, "s.csv", &s_file("G11,10\nG11,14\nG11,18\n", 10));
    let (code, o, e) = entropy(&d, &["chart", &f, "v", "--type", "s", "--by", "g"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Centre line"), 1.272727, 1e-4, "centre");
    near(field(&o, "Upper limit"), 3.268581, 1e-4, "upper");
    near(field(&o, "Lower limit"), 0., 1e-12, "lower");
    assert!(o.contains("Outside the limits: subgroup G11 (4 above its limit 3.2685"), "{o}");
    // Eleven subgroups and none outside are too few to pass (the least is 20, said as the program's own choice).
    let g = put(&d, "g.csv", &s_file("", 11));
    let (code, o, _) = entropy(&d, &["chart", &g, "v", "--type", "s", "--by", "g"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("11 subgroups") && o.contains("from 20 (its own choice)"), "{o}");
    // Twenty subgroups, all s = 1: centre 1, upper 2.568171, none outside.
    let h = put(&d, "h.csv", &s_file("", 20));
    let (code, o, _) = entropy(&d, &["chart", &h, "v", "--type", "s", "--by", "g"]);
    assert_eq!(code, 0, "{o}");
    near(field(&o, "Upper limit"), 2.568171, 1e-4, "upper 20");
    assert!(o.contains("No subgroup is outside the limits"), "{o}");
    // Unequal subgroups, a blank and a missing --by are not charted.
    let u = put(&d, "u.csv", &s_file("G11,5\nG11,6\n", 10));
    let (code, o, _) = entropy(&d, &["chart", &u, "v", "--type", "s", "--by", "g"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("same number of values"), "{o}");
    let b = put(&d, "b.csv", &s_file("G11,5\nG11,\nG11,7\n", 10));
    let (code, o, _) = entropy(&d, &["chart", &b, "v", "--type", "s", "--by", "g"]);
    assert_eq!(code, 5, "{o}");
    let (code, _, e) = entropy(&d, &["chart", &h, "v", "--type", "s"]);
    assert_eq!(code, 2, "{e}");
}

/// Ten readings of 10, then ten of 12, with the target 10 and sigma 1 given. lambda 0.2: z(i) = 12 - 2 * 0.8^(i-10) after row 10, so z(13) = 10.976,
/// z(14) = 11.1808. The limit at point i is 10 + 3 * sqrt(0.2 / 1.8 * (1 - 0.8^(2i))): at i = 13, 0.8^26 = 0.00302, 1 - that = 0.99698, the root
/// of 0.111111 * 0.99698 is 0.332827, times 3 is 0.99848, so 10.99848 (z(13) is under it); at i = 14, 0.8^28 = 0.001935, the limit is 10.99903
/// (z(14) is over it). First signal at row 14, then every row to 20: 7 points.
fn shift_file() -> String {
    let mut v = vec![10.; 10];
    v.extend(vec![12.; 10]);
    column(&v, "v")
}

#[test]
fn row_99_ewma_first_signal_where_the_hand_says() {
    let d = folder("99e");
    let f = put(&d, "e.csv", &shift_file());
    let (code, o, e) = entropy(&d, &["chart", &f, "v", "--type", "ewma", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "row 14: EWMA "), 11.1808, 1e-3, "z14");
    assert!(!o.contains("row 13: EWMA") && o.contains("(7 points)"), "{o}");
    assert!(o.contains("Weight lambda         0.2 (default)") && o.contains("settling at +-1"), "{o}");
    // Target and sigma not given: taken from the values, and said so. The shift pulls them, and the note says that.
    let (code, o, _) = entropy(&d, &["chart", &f, "v", "--type", "ewma"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("(the mean of these values)") && o.contains("comes from these same values"), "{o}");
    // Ten values on the target give no signal and are too few to pass; twenty give No signal.
    let g = put(&d, "g.csv", &column(&[10.; 10], "v"));
    let (code, o, _) = entropy(&d, &["chart", &g, "v", "--type", "ewma", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("from 20 (its own choice)"), "{o}");
    let h = put(&d, "h.csv", &column(&[10.; 20], "v"));
    let (code, o, _) = entropy(&d, &["chart", &h, "v", "--type", "ewma", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("No signal."), "{o}");
    // A blank, a bad type, --by on this chart and a flat series are not charted.
    let b = put(&d, "b.csv", "v\n10\n10\nNA\n10\n");
    let (code, _, _) = entropy(&d, &["chart", &b, "v", "--type", "ewma", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 5);
    let (code, _, _) = entropy(&d, &["chart", &f, "v", "--type", "nope"]);
    assert_eq!(code, 2);
    let (code, _, _) = entropy(&d, &["chart", &f, "v", "--type", "ewma", "--by", "v"]);
    assert_eq!(code, 2);
    let (code, o, _) = entropy(&d, &["chart", &h, "v", "--type", "ewma"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("do not vary"), "{o}");
}

/// The same series, target 10, sigma 1, K = 0.5, H = 5. After row 10 the upper sum grows by 12 - 10.5 = 1.5: 1.5, 3, 4.5 (row 13), 6 (row 14). The
/// first row above H = 5 is row 14. The sum was last 0 at row 10, so the shift began at row 11 or after. The lower sum stays 0.
/// With H = 4.5 (h = 4.5) the sum at row 13 is exactly 4.5, at the limit and not over it: the first signal is still row 14.
/// With the target 1.1 and sigma 0.1 (K = 0.05, H = 0.3): ten rows of 1.1, then 1.3, 1.3, ...: each step adds 1.3 - 1.15 = 0.15, so the sums are
/// 0.15, 0.30 (at H by hand, though the last digit may not say so), 0.45 (row 13): the first signal is row 13, never row 12.
#[test]
fn row_99_cusum_signal_start_of_the_shift_and_a_sum_at_its_limit() {
    let d = folder("99c");
    let f = put(&d, "c.csv", &shift_file());
    let (code, o, e) = entropy(&d, &["chart", &f, "v", "--type", "cusum", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("row 14: the upper sum is 6, above 5."), "{o}");
    assert!(o.contains("last 0 at row 10, so a shift began at row 11 or after"), "{o}");
    assert!(!o.contains("the lower sum"), "{o}");
    let (code, o, _) = entropy(&d, &["chart", &f, "v", "--type", "cusum", "--target", "10", "--sigma", "1", "--h", "4.5"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("row 14: the upper sum is 6, above 4.5."), "{o}");
    let mut v = vec![1.1; 10];
    v.extend(vec![1.3; 10]);
    let g = put(&d, "g.csv", &column(&v, "v"));
    let (code, o, _) = entropy(&d, &["chart", &g, "v", "--type", "cusum", "--target", "1.1", "--sigma", "0.1", "--h", "3"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("row 13: the upper sum is 0.45"), "{o}");
    // The other side: a fall of 2 sigma gives the lower sum.
    let mut w = vec![10.; 10];
    w.extend(vec![8.; 10]);
    let h = put(&d, "h.csv", &column(&w, "v"));
    let (code, o, _) = entropy(&d, &["chart", &h, "v", "--type", "cusum", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("row 14: the lower sum is 6, above 5.") && !o.contains("the upper sum"), "{o}");
}

/// Jaehn's zone chart with target 10 and sigma 1, scores 0, 2, 4, 8 for within 1 sigma, 1 to 2, 2 to 3, beyond: 11.5 scores 2 (total 2), 11.5 scores
/// 2 (total 4), 10.8 scores 0 (total 4), 12.5 scores 4 (total 8, a signal at row 4); 9.5 is on the other side, so the total starts again (0), and the
/// rest are 10, on the target, which also starts again. One signal, row 4. (The scores 0, 2, 4, 8 and the reset are from Minitab's help for the zone
/// chart and from Jaehn's article as the search result gave them; the pages were not opened.)
/// Edge of a zone: target 1.1, sigma 0.1: 1.2 is 1 sigma from it, but (1.2 - 1.1) / 0.1 may come out as 0.9999999999999991 or 1.0000000000000009. Twenty
/// of them score 0 each and never signal; four 1.3 (2 sigma, edge of the next zone) score 2 each, so total 8 at row 4, not row 2.
#[test]
fn row_99_zone_chart_scores_resets_and_zone_edges() {
    let d = folder("99z");
    let mut v = vec![11.5, 11.5, 10.8, 12.5, 9.5];
    v.extend(vec![10.; 15]);
    let f = put(&d, "z.csv", &column(&v, "v"));
    let (code, o, e) = entropy(&d, &["chart", &f, "v", "--type", "zone", "--target", "10", "--sigma", "1"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("row 4: score 4, total 8") && o.contains("(1 point)"), "{o}");
    assert!(!o.contains("row 5: score") && !o.contains("row 3: score"), "{o}");
    let g = put(&d, "g.csv", &column(&[1.2; 20], "v"));
    let (code, o, _) = entropy(&d, &["chart", &g, "v", "--type", "zone", "--target", "1.1", "--sigma", "0.1"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("No signal."), "{o}");
    let mut w = vec![1.3; 4];
    w.extend(vec![1.1; 16]);
    let h = put(&d, "h.csv", &column(&w, "v"));
    let (code, o, _) = entropy(&d, &["chart", &h, "v", "--type", "zone", "--target", "1.1", "--sigma", "0.1"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("row 4: score 2, total 8") && !o.contains("row 2: score"), "{o}");
}

#[test]
fn row_99_cut_files_are_never_answered() {
    let d = folder("99cut");
    cut_everywhere(&d, "c.csv", &column(&[10., 10., 10., 12.5, 12., 12.25, 10.], "v"), &["chart", "@", "v", "--type", "cusum", "--target", "10", "--sigma", "1"]);
    cut_everywhere(&d, "z.csv", &column(&[10., 10., 10., 12.5, 12., 12.25, 10.], "v"), &["chart", "@", "v", "--type", "zone", "--target", "10", "--sigma", "1"]);
}

// ================================================================ 60

fn pairs(spec: &[(&str, &str, usize)]) -> String {
    let mut s = "arm,result\n".to_string();
    for (a, r, n) in spec {
        for _ in 0..*n {
            s += &format!("{a},{r}\n");
        }
    }
    s
}

/// A 2 x 2 table of 20 / 30 / 30 / 20: N = 100, rows 50 and 50, columns 50 and 50, every expected count 25. Chi-square = 4 * (5^2 / 25) = 4 on 1 degree
/// of freedom. For 1 degree of freedom p = 2 * (1 - Phi(2)) = 0.0455 (the normal curve at 2: 0.97725).
#[test]
fn row_60_chi_square_of_two_words_columns_and_of_a_count_column() {
    let d = folder("60a");
    let f = put(&d, "r.csv", &pairs(&[("A", "pass", 20), ("A", "fail", 30), ("B", "pass", 30), ("B", "fail", 20)]));
    let (code, o, e) = entropy(&d, &["counts", &f, "--row", "arm", "--col", "result"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "Chi-square "), 4., 1e-9, "chi2");
    near(after(&o, "p = "), 0.0455, 1e-3, "p");
    assert!(o.contains("on 1 degrees of freedom") && o.contains("100 items"), "{o}");
    // The same table as counts.
    let g = put(&d, "c.csv", "arm,result,n\nA,pass,20\nA,fail,30\nB,pass,30\nB,fail,20\n");
    let (code, o2, e) = entropy(&d, &["counts", &g, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 1, "{o2}{e}");
    near(after(&o2, "Chi-square "), 4., 1e-9, "chi2 counts");
    // 2 x 3: [10 20 30 / 20 20 20]: N = 120, rows 60 and 60, columns 30, 40, 50; expected 15, 20, 25 in both rows; chi-square = 2 * ((10-15)^2/15 + 0 +
    // (30-25)^2/25) = 2 * (1.666667 + 1) = 5.333333 on 2 degrees of freedom. For 2 the tail is exp(-chi/2) = exp(-2.666667) = 0.069483.
    let h = put(&d, "h.csv", "arm,result,n\nA,x,10\nA,y,20\nA,z,30\nB,x,20\nB,y,20\nB,z,20\n");
    let (code, o, e) = entropy(&d, &["counts", &h, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "Chi-square "), 5.333333, 1e-4, "chi2 2x3");
    near(after(&o, "p = "), 0.069483, 1e-3, "p 2x3");
    assert!(o.contains("on 2 degrees of freedom") && o.contains("No dependence is shown. That is not the same as none"), "{o}");
}

/// The tea tasting, 3 1 / 1 3: the chance of a table with these margins is C(4,a)^2 / 70 for a = 0..4: 1, 16, 36, 16, 1 over 70. This table has 16/70; the
/// tables no more likely than it are a = 0, 1, 3, 4: (1 + 16 + 16 + 1) / 70 = 34/70 = 0.485714 (R's fisher.test gives 0.4857 for it, from memory, not
/// opened). Every expected count is 2, so chi-square does not hold.
/// For 2 x 3, [0 0 2 / 1 1 0]: see the unit test in quality2.rs: p = 1/3.
#[test]
fn row_60_small_expected_counts_say_chi_square_does_not_hold_and_use_the_exact_test() {
    let d = folder("60b");
    let f = put(&d, "tea.csv", &pairs(&[("milk first", "right", 3), ("milk first", "wrong", 1), ("tea first", "right", 1), ("tea first", "wrong", 3)]));
    let (code, o, e) = entropy(&d, &["counts", &f, "--row", "arm", "--col", "result"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Chi-square does not hold here: the smallest expected count is 2 and 4 of 4 cells are under 5"), "{o}");
    let line = o.lines().find(|l| l.contains("Fisher's exact test")).unwrap_or_else(|| panic!("{o}"));
    let p: f64 = line.split("p = ").nth(1).unwrap().trim().parse().unwrap();
    near(p, 0.4857, 6e-3, "fisher");
    assert!(o.contains("8 items, and this program passes a test from 20 (its own choice)"), "{o}");
    // More than 2 x 2.
    let g = put(&d, "g.csv", "a,b,n\nu,x,0\nu,y,0\nu,z,2\nv,x,1\nv,y,1\nv,z,0\n");
    let (code, o, e) = entropy(&d, &["counts", &g, "--row", "a", "--col", "b", "--count", "n"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Freeman and Halton"), "{o}");
    let p: f64 = o.lines().find(|l| l.contains("Fisher's exact test")).unwrap().split("p = ").nth(1).unwrap().trim().parse().unwrap();
    near(p, 1. / 3., 6e-3, "fisher 2x3");
    // A clear difference in a small table is shown, whatever the size: 0 10 / 10 0 has p = 2 / C(20,10) = 1.08e-5.
    let h = put(&d, "h.csv", &pairs(&[("A", "x", 10), ("B", "y", 10)]));
    let (code, o, _) = entropy(&d, &["counts", &h, "--row", "arm", "--col", "result"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("p < 0.001"), "{o}");
}

#[test]
fn row_60_blank_negative_whole_and_empty_rows_are_not_counted_as_zero() {
    let d = folder("60c");
    let zero = put(&d, "z.csv", "arm,result,n\nA,pass,0\nA,fail,0\nB,pass,5\nB,fail,5\n");
    let (code, o, _) = entropy(&d, &["counts", &zero, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("row 1 of the table has no count at all"), "{o}");
    let blank = put(&d, "b.csv", "arm,result,n\nA,pass,5\nA,fail,\nB,pass,5\nB,fail,5\n");
    let (code, o, _) = entropy(&d, &["counts", &blank, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 5, "{o}");
    let neg = put(&d, "n.csv", "arm,result,n\nA,pass,5\nA,fail,-1\nB,pass,5\nB,fail,5\n");
    let (code, _, e) = entropy(&d, &["counts", &neg, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 2, "{e}");
    let frac = put(&d, "f.csv", "arm,result,n\nA,pass,5\nA,fail,2.5\nB,pass,5\nB,fail,5\n");
    let (code, _, e) = entropy(&d, &["counts", &frac, "--row", "arm", "--col", "result", "--count", "n"]);
    assert_eq!(code, 2, "{e}");
    let blank_word = put(&d, "w.csv", "arm,result\nA,pass\nA,\nB,fail\nB,pass\n");
    let (code, o, _) = entropy(&d, &["counts", &blank_word, "--row", "arm", "--col", "result"]);
    assert_eq!(code, 5, "{o}");
    // One word in a column is one row or one column: a table needs two.
    let one = put(&d, "o.csv", &pairs(&[("A", "x", 5), ("A", "y", 5)]));
    let (code, o, _) = entropy(&d, &["counts", &one, "--row", "arm", "--col", "result"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("at least 2 rows and 2 columns"), "{o}");
}

#[test]
fn row_60_cut_files_are_never_answered() {
    let d = folder("60cut");
    cut_everywhere(&d, "t.csv", &pairs(&[("A", "x", 3), ("A", "y", 2), ("B", "x", 1), ("B", "y", 4)]), &["counts", "@", "--row", "arm", "--col", "result"]);
}

// ---- fraction defective

/// 0 defects in 20 items, target 10 %. The chance of k events is C(20,k) 0.1^k 0.9^(20-k): 0.9^20 = 0.121577, 20 * 0.1 * 0.9^19 = 0.270170,
/// 190 * 0.01 * 0.9^18 = 0.285180, 1140 * 0.001 * 0.9^17 = 0.190121; their sum is 0.867048. The outcomes no more likely than k = 0 (0.121577) are k = 0 and
/// k >= 4 (k = 4 has 0.0898), so p = 0.121577 + (1 - 0.867048) = 0.254529. The exact upper end for 0 of 20: 1 - 0.025^(1/20) = 1 - exp(-3.688879 / 20) = 1 - exp(-0.184444) =
/// 1 - 0.831567 = 0.168433 (R's binom.test(0, 20) gives 0.1684335, from memory, not opened). The Wilson upper end: z^2 / n over 1 + z^2 / n with z^2 = 3.841459: 0.192073 / 1.192073 = 0.161126.
#[test]
fn row_60_fraction_defective_intervals_and_the_exact_test_against_a_target() {
    let d = folder("60d");
    let f = put(&d, "l.csv", "lot,defects,size\nL1,0,20\n");
    let (code, o, e) = entropy(&d, &["rate", &f, "--defects", "defects", "--size", "size", "--target", "0.1"]);
    assert_eq!(code, 5, "{o}{e}");
    let (wl, wh) = two(&o, "(Wilson)");
    near(wl, 0., 1e-12, "wilson low");
    near(wh, 0.161126, 1e-5, "wilson high");
    let (cl, ch) = two(&o, "Clopper-Pearson)");
    near(cl, 0., 1e-12, "cp low");
    near(ch, 0.168433, 1e-5, "cp high");
    near(after(&o, "exact binomial test, p = "), 0.25, 6e-3, "p");
    assert!(o.contains("20 items, and this program passes a share from 30 (its own choice)"), "{o}");
    // Items in rows: 2 of 40 are FAIL (0.05). Target 0.05: no difference shown, 40 items is enough to say so. The interval says how far it may be.
    let mut t = "id,result\n".to_string();
    for i in 0..40 {
        t += &format!("{i},{}\n", if i < 2 { "FAIL" } else { "PASS" });
    }
    let g = put(&d, "items.csv", &t);
    let (code, o, e) = entropy(&d, &["rate", &g, "--result", "result", "--event", "fail", "--target", "5%"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("2 of 40 items: 0.05 (5 %)") && o.contains("is not the same as on target"), "{o}");
    // A word that is spelled differently would count as no event: refused, with the words that are there.
    let (code, o, _) = entropy(&d, &["rate", &g, "--result", "result", "--event", "FAILED"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("no row says FAILED") && o.contains("PASS"), "{o}");
    // Without a target it answers with the intervals.
    let (code, o, _) = entropy(&d, &["rate", &g, "--result", "result", "--event", "FAIL"]);
    assert_eq!(code, 0, "{o}");
    // A difference: 8 of 40 against 5 %.
    let mut u = "id,result\n".to_string();
    for i in 0..40 {
        u += &format!("{i},{}\n", if i < 8 { "FAIL" } else { "PASS" });
    }
    let h = put(&d, "u.csv", &u);
    let (code, o, _) = entropy(&d, &["rate", &h, "--result", "result", "--event", "FAIL", "--target", "0.05"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("The share differs from the target 0.05"), "{o}");
    // More defects than items, a target that is no share, and a blank are refused or not counted.
    let bad = put(&d, "bad.csv", "lot,defects,size\nL1,5,3\n");
    assert_eq!(entropy(&d, &["rate", &bad, "--defects", "defects", "--size", "size"]).0, 2);
    assert_eq!(entropy(&d, &["rate", &f, "--defects", "defects", "--size", "size", "--target", "0"]).0, 2);
    let blank = put(&d, "blank.csv", "lot,defects,size\nL1,1,20\nL2,,20\n");
    assert_eq!(entropy(&d, &["rate", &blank, "--defects", "defects", "--size", "size"]).0, 5);
}

/// 300 000 rows: 40 FAIL and the rest PASS, against 0.00005 (15 expected). The exact interval is that of 40 events: for a count of 40 the Poisson limits
/// are half the chi-square values: 0.5 * 57.153 = 28.58 and 0.5 * 108.94 = 54.47 (from memory of the table of exact limits, not opened), which over 300 000
/// are 9.527e-5 and 1.8157e-4. The binomial differs from the Poisson by a factor of 1 - 1e-4, under the tolerance here. 40 against 15 expected is far out:
/// p under 0.001.
#[test]
fn row_60_three_hundred_thousand_rows() {
    let d = folder("60big");
    let mut t = String::with_capacity(2_000_000);
    t += "id,result\n";
    for i in 0..300_000 {
        t += &format!("{i},{}\n", if i % 7_500 == 0 { "FAIL" } else { "PASS" });
    }
    assert_eq!(t.matches("FAIL").count(), 40);
    let f = put(&d, "big.csv", &t);
    let (code, o, e) = entropy(&d, &["rate", &f, "--result", "result", "--event", "FAIL", "--target", "0.00005"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("40 of 300000 items"), "{o}");
    let (cl, ch) = two(&o, "Clopper-Pearson)");
    near(cl, 9.527e-5, 2e-6, "cp low big");
    near(ch, 1.8157e-4, 2e-6, "cp high big");
    assert!(o.contains("p < 0.001"), "{o}");
}

// ================================================================ 61

fn arms(a: (usize, usize), b: (usize, usize)) -> String {
    let mut s = "arm,result\n".to_string();
    for (name, (bad, all)) in [("A", a), ("B", b)] {
        for i in 0..all {
            s += &format!("{name},{}\n", if i < bad { "fail" } else { "ok" });
        }
    }
    s
}

/// 10 of 100 against 30 of 100. Wilson (z = 1.959964, z^2 = 3.841459): for 10/100 the centre is (0.1 + 0.019207) / 1.038415 = 0.114796 and the half width
/// 1.959964 * sqrt(0.0009 + 0.0000960) / 1.038415 = 0.059567, so 0.055229 to 0.174363. For 30/100: centre 0.307392, half 0.088446, so 0.218946 to 0.395838.
/// Newcombe: the difference 0.2, lower 0.2 - sqrt((0.3 - 0.218946)^2 + (0.174363 - 0.1)^2) = 0.2 - sqrt(0.0065697 + 0.0055299) = 0.2 - 0.110000 = 0.0900,
/// upper 0.2 + sqrt((0.395838 - 0.3)^2 + (0.1 - 0.055229)^2) = 0.2 + sqrt(0.009185 + 0.002004) = 0.2 + 0.10578 = 0.30578. The pooled share is 0.2, the
/// standard error sqrt(0.2 * 0.8 * 0.02) = 0.056569, z = 3.5355, p = 0.0004.
#[test]
fn row_61_a_difference_with_its_interval() {
    let d = folder("61a");
    let f = put(&d, "ab.csv", &arms((10, 100), (30, 100)));
    let (code, o, e) = entropy(&d, &["ab", &f, "--group", "arm", "--result", "result", "--event", "fail"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Difference (B minus A)"), 0.2, 1e-12, "diff");
    let (lo, hi) = two(&o, "(Newcombe)");
    near(lo, 0.0900, 2e-3, "low");
    near(hi, 0.30578, 2e-3, "high");
    assert!(o.contains("z test of two shares (pooled): p < 0.001") && o.contains("A difference is shown: B is 20 points higher than A"), "{o}");
    // The same numbers as lots.
    let g = put(&d, "lots.csv", "arm,defects,size\nA,4,40\nA,6,60\nB,30,100\n");
    let (code, o2, e) = entropy(&d, &["ab", &g, "--group", "arm", "--defects", "defects", "--size", "size"]);
    assert_eq!(code, 1, "{o2}{e}");
    let (lo2, hi2) = two(&o2, "(Newcombe)");
    near(lo2, lo, 1e-12, "lots low");
    near(hi2, hi, 1e-12, "lots high");
}

/// 10 of 100 against 15 of 100. Wilson for 15/100: centre 0.162950, half 0.069890, so 0.093060 to 0.232840. Newcombe: 0.05 - sqrt((0.15 - 0.093060)^2 +
/// (0.174363 - 0.1)^2) = 0.05 - sqrt(0.003242 + 0.005530) = 0.05 - 0.09366 = -0.04366; upper 0.05 + sqrt(0.08284^2 + 0.044771^2) = 0.05 + 0.094164 = 0.144164.
/// Pooled share 0.125, standard error sqrt(0.125 * 0.875 * 0.02) = 0.046771, z = 1.06904, p = 0.2851. A difference under 2.801585 * 0.046771 = 0.1310
/// (80 % power, 5 %) would probably be missed: 13.1 points.
#[test]
fn row_61_no_difference_shown_is_not_the_same_and_says_what_would_be_missed() {
    let d = folder("61b");
    let f = put(&d, "ab.csv", &arms((10, 100), (15, 100)));
    let (code, o, e) = entropy(&d, &["ab", &f, "--group", "arm", "--result", "result", "--event", "fail"]);
    assert_eq!(code, 0, "{o}{e}");
    let (lo, hi) = two(&o, "(Newcombe)");
    near(lo, -0.04366, 3e-3, "low");
    near(hi, 0.144164, 3e-3, "high");
    near(after(&o, "(pooled): p = "), 0.2851, 8e-3, "p");
    assert!(o.contains("No difference is shown. That is not the same as the two being the same"), "{o}");
    near(after(&o, "a difference under about "), 13.1031, 0.05, "detectable");
    // 90 % level: a narrower interval: z = 1.644854.
    let (_, o9, _) = entropy(&d, &["ab", &f, "--group", "arm", "--result", "result", "--event", "fail", "--level", "90%"]);
    let (lo9, hi9) = two(&o9, "(Newcombe)");
    assert!(lo9 > lo && hi9 < hi, "{o9}");
}

#[test]
fn row_61_small_groups_use_the_exact_test_and_are_too_few_to_pass() {
    let d = folder("61c");
    // 1 of 10 against 0 of 10: the expected counts are 0.5 and 9.5, so the z test does not hold. Fisher: the margins give a = 0 or 1 with chance 1/2 each, so p = 1.
    let f = put(&d, "s.csv", &arms((1, 10), (0, 10)));
    let (code, o, e) = entropy(&d, &["ab", &f, "--group", "arm", "--result", "result", "--event", "fail"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Fisher's exact test: p = 1") && o.contains("from 20 in each (its own choice)"), "{o}");
    // No event at all in either group: nothing to compare.
    let g = put(&d, "none.csv", "arm,defects,size\nA,0,50\nB,0,50\n");
    let (code, o, _) = entropy(&d, &["ab", &g, "--group", "arm", "--defects", "defects", "--size", "size"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("no item in either group has the event"), "{o}");
    // Three groups, a blank group, a blank count.
    let three = put(&d, "three.csv", "arm,result\nA,x\nB,y\nC,x\n");
    assert_eq!(entropy(&d, &["ab", &three, "--group", "arm", "--result", "result", "--event", "x"]).0, 2);
    let blank = put(&d, "blank.csv", "arm,result\nA,x\n,y\nB,x\nB,y\n");
    assert_eq!(entropy(&d, &["ab", &blank, "--group", "arm", "--result", "result", "--event", "x"]).0, 5);
    let lots = put(&d, "lots.csv", "arm,defects,size\nA,1,10\nA,,10\nB,2,20\n");
    assert_eq!(entropy(&d, &["ab", &lots, "--group", "arm", "--defects", "defects", "--size", "size"]).0, 5);
}

/// 300 000 rows, 150 000 a group: 15 000 (0.100) against 15 750 (0.105). Difference 0.005. Pooled share 0.1025, standard error
/// sqrt(0.1025 * 0.8975 * 2 / 150000) = 0.0011075, z = 4.514, p = 6.4e-6. The Newcombe interval is the difference +- 1.96 * 0.0011075 =
/// 0.0028 to 0.0072 (the shares are near, so the two standard errors are near).
#[test]
fn row_61_three_hundred_thousand_rows() {
    let d = folder("61big");
    let f = put(&d, "big.csv", &arms((15_000, 150_000), (15_750, 150_000)));
    let (code, o, e) = entropy(&d, &["ab", &f, "--group", "arm", "--result", "result", "--event", "fail"]);
    assert_eq!(code, 1, "{o}{e}");
    let (lo, hi) = two(&o, "(Newcombe)");
    near(lo, 0.00283, 1.5e-4, "low big");
    near(hi, 0.00717, 1.5e-4, "high big");
    assert!(o.contains("p < 0.001") && o.contains("B is 0.5 points higher than A"), "{o}");
}

#[test]
fn row_61_cut_files_are_never_answered() {
    let d = folder("61cut");
    cut_everywhere(&d, "t.csv", &arms((2, 12), (6, 12)), &["ab", "@", "--group", "arm", "--result", "result", "--event", "fail"]);
}

// ================================================================ 54

/// 12, 14, 11, 13, 15 against a nominal mean 12 and spread 1. Mean 13, deviations -1, 1, -2, 0, 2: the sum of squares 10, variance 2.5, sd 1.581139.
/// t = (13 - 12) / (1.581139 / sqrt 5) = 1 / 0.707107 = 1.414214 on 4 degrees of freedom. For 4 the curve has F(t) = 1/2 + 3/8 * t / sqrt(1 + t^2/4) *
/// (1 - t^2 / (12 (1 + t^2/4))): with t^2 = 2 it is 0.5 + 0.375 * 1.154701 * 0.888889 = 0.8849, so p = 0.2302. The interval 13 +- 2.776445 * 0.707107 =
/// 11.036809 to 14.963191 (t(0.975, 4) = 2.776445, from the tables, not opened). Chi-square = 4 * 2.5 / 1 = 10 on 4; for 4 degrees the upper tail is
/// exp(-5) (1 + 5) = 0.040428, two-sided 0.080856. The interval of the sd: 1.581139 * sqrt(4 / 11.1433) = 0.9473 to 1.581139 * sqrt(4 / 0.484419) = 4.5434
/// (chi-square(0.975, 4) = 11.1433 and chi-square(0.025, 4) = 0.4844, from the tables, not opened).
/// Against 10: t = 3 / 0.707107 = 4.242641, t^2 = 18: F = 0.5 + 0.375 * (4.242641 / 2.345208) * (1 - 18 / 66) = 0.5 + 0.375 * 1.809068 * 0.727273 = 0.993382,
/// so p = 0.013236.
#[test]
fn row_54_a_process_against_a_nominal_mean_and_spread() {
    let d = folder("54a");
    let f = put(&d, "v.csv", &column(&[12., 14., 11., 13., 15.], "v"));
    let (code, o, e) = entropy(&d, &["nominal", &f, "v", "--mean", "12", "--sd", "1"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Mean "), 13., 1e-9, "mean");
    near(field(&o, "Standard deviation"), 1.581139, 1e-5, "sd");
    near(after(&o, "t = "), 1.414214, 1e-5, "t");
    near(after(&o, "interval of the mean"), 11.036809, 1e-3, "low");
    let (lo, hi) = two(&o, "interval of the mean");
    near(lo, 11.036809, 1e-3, "low");
    near(hi, 14.963191, 1e-3, "high");
    near(after(&o, "p = "), 0.2302, 6e-3, "p mean");
    near(after(&o, "chi-square = "), 10., 1e-9, "chi");
    let (slo, shi) = two(&o, "interval of the standard deviation");
    near(slo, 0.9473, 2e-3, "sd low");
    near(shi, 4.5434, 1e-2, "sd high");
    assert!(o.contains("0.081 (two-sided)") && o.contains("That is not the same as equal"), "{o}");
    assert!(o.contains("leans on the values being normal"), "{o}");
    let (code, o, _) = entropy(&d, &["nominal", &f, "v", "--mean", "10"]);
    assert_eq!(code, 1, "{o}");
    near(after(&o, "p = "), 0.0132, 2e-3, "p 10");
    assert!(o.contains("The mean differs from the nominal 10"), "{o}");
    // Four values are too few to pass, five are enough (the least is 5, said as the program's own choice).
    let g = put(&d, "four.csv", &column(&[12., 14., 11., 13.], "v"));
    let (code, o, _) = entropy(&d, &["nominal", &g, "v", "--mean", "12"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("4 values, and this program passes a process from 5 (its own choice)"), "{o}");
    // Nothing to compare with, blank values and values that do not vary are not answered.
    assert_eq!(entropy(&d, &["nominal", &f, "v"]).0, 2);
    let blank = put(&d, "blank.csv", "v\n12\nNA\n11\n13\n15\n");
    assert_eq!(entropy(&d, &["nominal", &blank, "v", "--mean", "12"]).0, 5);
    let flat = put(&d, "flat.csv", &column(&[12.; 6], "v"));
    let (code, o, _) = entropy(&d, &["nominal", &flat, "v", "--mean", "12"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("do not vary"), "{o}");
}

/// 1.1, 2.3, 1.1, 2.3, ... (100 values): the mean is 1.7 by hand, but the sum of floating point numbers may be off in the last digit. Against 1.7 the t is
/// about 0, never a difference. And 300 000 values 9.9, 10.1, ...: the mean is 10 and the sd sqrt(0.01 * 300000 / 299999) = 0.1000002.
#[test]
fn row_54_rounding_is_not_a_difference_and_a_large_table_is_read_whole() {
    let d = folder("54b");
    let v: Vec<f64> = (0..100).map(|i| if i % 2 == 0 { 1.1 } else { 2.3 }).collect();
    let f = put(&d, "r.csv", &column(&v, "v"));
    let (code, o, e) = entropy(&d, &["nominal", &f, "v", "--mean", "1.7"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("No difference of the mean from 1.7 is shown"), "{o}");
    let big: Vec<f64> = (0..300_000).map(|i| if i % 2 == 0 { 9.9 } else { 10.1 }).collect();
    let g = put(&d, "big.csv", &column(&big, "v"));
    let (code, o, e) = entropy(&d, &["nominal", &g, "v", "--mean", "10", "--sd", "0.1"]);
    assert!(code == 0 || code == 1, "{o}{e}");
    near(field(&o, "Standard deviation"), 0.1000002, 1e-6, "sd big");
    near(field(&o, "Values"), 300_000., 0., "values");
}

#[test]
fn row_54_cut_files_are_never_answered() {
    let d = folder("54cut");
    cut_everywhere(&d, "v.csv", &column(&[12.5, 14.25, 11.5, 13.75, 15.5, 12.25], "v"), &["nominal", "@", "v", "--mean", "12", "--sd", "1"]);
}

// ================================================================ 111

fn pairs_csv(p: &[(&str, &str)]) -> String {
    let mut s = "ref,reading\n".to_string();
    for (a, b) in p {
        s += &format!("{a},{b}\n");
    }
    s
}

/// Five reference values, two readings each. x: 2 2 4 4 6 6 8 8 10 10, bias (reading - reference): -0.3 -0.1 -0.2 0 -0.1 0.1 0 0.2 0.1 0.3. The mean x is 6,
/// the mean bias 0. Sxx = 2 * (16 + 4 + 0 + 4 + 16) = 80, Sxy = 2: (-4)(-0.4) + 4: (-2)(-0.2) + 6: 0 + 8: (2)(0.2) + 10: (4)(0.4) = 1.6 + 0.4 + 0.4 + 1.6 = 4,
/// so the slope is 0.05 and the intercept -0.3. The fitted biases at 2, 4, 6, 8, 10 are -0.2, -0.1, 0, 0.1, 0.2 and every reading is 0.1 off its fit, so
/// SSE = 10 * 0.01 = 0.1 on 8 degrees of freedom, MSE 0.0125, the standard error of the slope sqrt(0.0125 / 80) = 0.0125, t = 4. For t = 4 on 8 degrees of
/// freedom p = 0.0040 (the tables give t(0.9975, 8) = 3.833 and t(0.9995, 8) = 5.041, so p lies between 0.005 and 0.001; from memory, not opened). SST = 0.30,
/// R^2 = 1 - 0.1 / 0.3 = 0.6667. At the reference 2 the biases -0.3 and -0.1 have mean -0.2, sd 0.141421, t = -0.2 / 0.1 = -2 on 1 degree: p = 1 - (2/pi)
/// atan(2) = 0.2952 (the Cauchy curve). %Linearity is the slope times 100: 5 %.
#[test]
fn row_111_bias_at_each_reference_and_the_line_of_bias() {
    let d = folder("111a");
    let f = put(&d, "g.csv", &pairs_csv(&[("2", "1.7"), ("2", "1.9"), ("4", "3.8"), ("4", "4.0"), ("6", "5.9"), ("6", "6.1"), ("8", "8.0"), ("8", "8.2"), ("10", "10.1"), ("10", "10.3")]));
    let (code, o, e) = entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading", "--variation", "2"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "slope "), 0.05, 1e-9, "slope");
    near(after(&o, "standard error "), 0.0125, 1e-9, "se");
    near(after(&o, "t = 4 on "), 8., 0., "df");
    near(after(&o, "R-squared "), 0.666667, 1e-5, "r2");
    near(after(&o, "(the slope times 100, as the AIAG manual has it) "), 5., 1e-9, "percent");
    near(after(&o, "x process variation 2) "), 0.1, 1e-9, "linearity");
    let level2 = o.lines().find(|l| l.split_whitespace().next() == Some("2")).unwrap();
    let t: Vec<&str> = level2.split_whitespace().collect();
    near(t[2].parse().unwrap(), -0.2, 1e-9, "bias at 2");
    near(t[3].parse().unwrap(), 0.141421, 1e-5, "sd at 2");
    near(t[4].parse().unwrap(), -2., 1e-9, "t at 2");
    near(t[5].parse().unwrap(), 0.2952, 1e-4, "p at 2");
    assert!(o.contains("FAIL. The bias changes with the size of the part: 0.05 per unit of reference"), "{o}");
    let p: f64 = o.lines().find(|l| l.contains("Bias =")).unwrap().split("p = ").nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
    near(p, 0.004, 1.5e-3, "p slope");
    // The average bias is 0, and is shown as 0 (not 1e-17).
    assert!(o.contains("Average bias 0:"), "{o}");
}

/// Biases +0.1 and -0.1 at every one of five reference values, written 1.1, 2.3, 3.7, 4.1, 5.9 (values whose sums are not exact in floating point). Every
/// level has mean bias 0, the slope is 0 (the sum of x * bias is 0 by hand), the average bias 0: nothing is shown, and five levels with two readings each are
/// enough to say so.
#[test]
fn row_111_no_bias_and_no_linearity_only_from_five_levels_with_two_readings() {
    let d = folder("111b");
    let all = [("1.1", "1.2"), ("1.1", "1.0"), ("2.3", "2.4"), ("2.3", "2.2"), ("3.7", "3.8"), ("3.7", "3.6"), ("4.1", "4.2"), ("4.1", "4.0"), ("5.9", "6.0"), ("5.9", "5.8")];
    let f = put(&d, "g.csv", &pairs_csv(&all));
    let (code, o, e) = entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("No bias and no linearity is shown. That is not the same as none"), "{o}");
    assert!(o.contains("10 readings at 5 reference values"), "{o}");
    // Four levels: too few to pass.
    let g = put(&d, "four.csv", &pairs_csv(&all[..8]));
    let (code, o, _) = entropy(&d, &["linearity", &g, "--reference", "ref", "--value", "reading"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("4 reference values") && o.contains("from 5 reference values with 2 readings or more at each (its own choice"), "{o}");
    // A level with one reading.
    let h = put(&d, "one.csv", &pairs_csv(&all[..9]));
    let (code, o, _) = entropy(&d, &["linearity", &h, "--reference", "ref", "--value", "reading"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("a single reading at 5.9"), "{o}");
    // One or two reference values, a blank reading.
    let two_levels = put(&d, "two.csv", &pairs_csv(&all[..4]));
    assert_eq!(entropy(&d, &["linearity", &two_levels, "--reference", "ref", "--value", "reading"]).0, 5);
    let blank = put(&d, "blank.csv", "ref,reading\n1,1.1\n2,\n3,3.1\n");
    assert_eq!(entropy(&d, &["linearity", &blank, "--reference", "ref", "--value", "reading"]).0, 5);
}

#[test]
fn row_111_cut_files_are_never_answered() {
    let d = folder("111cut");
    cut_everywhere(&d, "g.csv", &pairs_csv(&[("2", "1.7"), ("2", "1.9"), ("4", "3.8"), ("4", "4.5"), ("6", "5.9"), ("6", "6.25")]), &["linearity", "@", "--reference", "ref", "--value", "reading"]);
}

// ================================================================ 112

/// 20 readings v(i) = 10 + 0.1 (i - 1) + e(i), with e = +0.05 for odd i and -0.05 for even i. The slope over i is the sum of (i - 10.5) v(i) over
/// Sxx = 20 * 399 / 12 = 665. The part with 0.1 (i - 1) gives 0.1 * 665; the noise: each pair (odd i, even i + 1) gives 0.05 * ((i - 10.5) - (i + 1 - 10.5)) = -0.05,
/// ten pairs -0.5. So the slope is 0.1 - 0.5 / 665 = 0.0992481, a steady drift of 0.1 per reading.
#[test]
fn row_112_a_drifting_gauge_is_not_stable_and_the_drift_is_named() {
    let d = folder("112a");
    let v: Vec<f64> = (1..=20).map(|i| 10. + 0.1 * (i as f64 - 1.) + if i % 2 == 1 { 0.05 } else { -0.05 }).collect();
    let f = put(&d, "d.csv", &column(&v, "v"));
    let (code, o, e) = entropy(&d, &["stability", &f, "v"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "Trend: "), 0.0992481, 2e-6, "slope");
    assert!(o.contains("The readings drift: they move 0.0992") && o.contains("NOT STABLE"), "{o}");
    // With the time of each reading (every 10 minutes), the slope is per unit of time: 0.00992481.
    let mut t = "min,v\n".to_string();
    for (i, x) in v.iter().enumerate() {
        t += &format!("{},{x}\n", i * 10);
    }
    let g = put(&d, "t.csv", &t);
    let (code, o, e) = entropy(&d, &["stability", &g, "v", "--time", "min"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "Trend: "), 0.00992481, 2e-7, "slope per minute");
    assert!(o.contains("per unit of min"), "{o}");
    // A time that does not rise is not in the order the readings were taken.
    let back = put(&d, "back.csv", "min,v\n0,10\n10,10.1\n5,10\n");
    let (code, o, _) = entropy(&d, &["stability", &back, "v", "--time", "min"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("time does not rise"), "{o}");
}

/// 10.0, 10.1 alternating, 20 readings: the median is 10.05, ten above and ten below, 20 runs where 2 * 10 * 10 / 20 + 1 = 11 are expected. The variance is
/// 2 * 100 * (200 - 20) / (400 * 19) = 4.736842, sd 2.176429, z = 9 / 2.176429 = 4.1352: far too many runs. A mean of 10.05 against a reference 10: the
/// standard deviation of the readings is 0.051299, the standard error 0.011471, t = 4.36.
#[test]
fn row_112_a_gauge_that_swings_and_one_that_reads_off_the_reference() {
    let d = folder("112b");
    let v: Vec<f64> = (0..20).map(|i| if i % 2 == 0 { 10.0 } else { 10.1 }).collect();
    let f = put(&d, "o.csv", &column(&v, "v"));
    let (code, o, e) = entropy(&d, &["stability", &f, "v", "--reference", "10"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "z = "), 4.1352, 1e-3, "z");
    assert!(o.contains("10 above, 10 below, 20 runs where 11 are expected") && o.contains("Too many runs"), "{o}");
    assert!(o.contains("The gauge reads off the reference"), "{o}");
}

/// Twenty readings of one master part, as rounded 10 + 0.05 * a standard normal (made with Python's random module, seed 6; the checks below were worked out
/// with a second implementation in Python, not by hand): 10.02, 9.91, 9.96, 10.0, 10.07, 10.0, 9.92, 10.02, 9.94, 10.06, 9.99, 10.09, 9.99, 9.95, 9.93, 9.98,
/// 10.02, 10.06, 10.01, 9.96. No run rule fires on the readings or on the moving ranges, the slope has t = 0.4211 on 18 degrees of freedom, and there are 12 runs
/// about the median where 11 are expected (10 above, 10 below), z = 0.4595. Nothing shows instability, and 20 readings are enough to say STABLE. The first 15
/// have no sign of it either (t = 0.021, z = 0.314) and are too few to pass.
#[test]
fn row_112_a_steady_gauge_passes_from_twenty_readings_and_not_from_fewer() {
    let d = folder("112c");
    let v = [10.02, 9.91, 9.96, 10.0, 10.07, 10.0, 9.92, 10.02, 9.94, 10.06, 9.99, 10.09, 9.99, 9.95, 9.93, 9.98, 10.02, 10.06, 10.01, 9.96];
    let f = put(&d, "s.csv", &column(&v, "v"));
    let (code, o, e) = entropy(&d, &["stability", &f, "v"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "t = "), 0.4211, 2e-3, "t");
    near(after(&o, "z = "), 0.4595, 2e-3, "z runs");
    assert!(o.contains("10 above, 10 below, 12 runs where 11 are expected") && o.contains("STABLE:"), "{o}");
    let g = put(&d, "few.csv", &column(&v[..15], "v"));
    let (code, o, _) = entropy(&d, &["stability", &g, "v"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("15 readings, and this program passes a gauge from 20 (its own choice)"), "{o}");
    let blank = put(&d, "blank.csv", "v\n10\nNA\n10.1\n");
    assert_eq!(entropy(&d, &["stability", &blank, "v"]).0, 5);
}

#[test]
fn row_112_cut_files_are_never_answered() {
    let d = folder("112cut");
    cut_everywhere(&d, "s.csv", &column(&[10.5, 9.75, 10.25, 10.0, 9.5, 10.25, 9.75, 10.5], "v"), &["stability", "@", "v"]);
}

// ================================================================ 113

/// 20 items: 1 to 10 are G by the standard, 11 to 20 are B. Two appraisers, two trials each. A's first trial is the standard but for item 15 (G); A's second
/// is the standard but for item 5 (B). B's first is the standard but for item 5 (B); B's second is the standard.
/// Within A: two trials differ for items 5 and 15: 18 of 20 = 90 %. Fleiss: P(i) = 1 for 18 items and 0 for 2, mean 0.9; the ratings of A are G in 19 + 1 = 20 of 40,
/// so the chance agreement is 0.5^2 + 0.5^2 = 0.5, and kappa = (0.9 - 0.5) / (1 - 0.5) = 0.8. Within B: item 5 only: 19 of 20 = 95 %, mean 0.95; G in 19 of 40
/// (0.475), chance 0.475^2 + 0.525^2 = 0.50125, kappa = (0.95 - 0.50125) / 0.49875 = 0.8997.
/// Between: all four ratings equal except items 5 (G, B, B, G: P = (8 - 4) / 12 = 1/3) and 15 (G, B, B, B: P = (10 - 4) / 12 = 0.5): 18 of 20 = 90 %, mean
/// (18 + 1/3 + 1/2) / 20 = 0.941667; G in 39 of 80 (0.4875), chance 0.4875^2 + 0.5125^2 = 0.5003125, kappa = 0.441354 / 0.4996875 = 0.8833.
/// Against the standard (Cohen): A: 38 of 40 ratings agree (0.95), the marginals are 0.5 and 0.5, chance 0.5, kappa 0.9, items right in both trials 18 of 20. B: 39 of
/// 40 (0.975), B says G in 19 of 40 (0.475): chance 0.475 * 0.5 + 0.525 * 0.5 = 0.5, kappa 0.95; items 19 of 20. All together: 77 of 80 (0.9625), chance 0.5,
/// kappa 0.925; items right in all four ratings 18 of 20.
fn agree_rows(spec: impl Fn(usize, &str, usize) -> String, with_standard: bool) -> String {
    agree_some(spec, with_standard, 1..=20)
}

fn agree_some(spec: impl Fn(usize, &str, usize) -> String, with_standard: bool, items: std::ops::RangeInclusive<usize>) -> String {
    let mut s = if with_standard { "item,appraiser,rating,standard\n".to_string() } else { "item,appraiser,rating\n".to_string() };
    for i in items {
        let std = if i <= 10 { "G" } else { "B" };
        for a in ["A", "B"] {
            for t in 1..=2 {
                let r = spec(i, a, t);
                let r = if r.is_empty() { std.to_string() } else { r };
                s += &if with_standard { format!("{i},{a},{r},{std}\n") } else { format!("{i},{a},{r}\n") };
            }
        }
    }
    s
}

fn flipped(i: usize, a: &str, t: usize) -> String {
    match (i, a, t) {
        (15, "A", 1) => "G".into(),
        (5, "A", 2) => "B".into(),
        (5, "B", 1) => "B".into(),
        _ => String::new(),
    }
}

#[test]
fn row_113_within_between_and_against_the_standard_with_kappa() {
    let d = folder("113a");
    let f = put(&d, "a.csv", &agree_rows(flipped, true));
    let (code, o, e) = entropy(&d, &["agreement", &f, "--item", "item", "--appraiser", "appraiser", "--rating", "rating", "--standard", "standard"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("20 items, 2 appraisers (A, B), 2 ratings of each item by each"), "{o}");
    let within: Vec<&str> = o.lines().skip_while(|l| !l.starts_with("Within")).skip(1).take(2).collect();
    assert!(within[0].contains("18 of 20 (90 %), kappa 0.8") && within[0].trim_start().starts_with("A "), "{within:?}");
    assert!(within[1].contains("19 of 20 (95 %), kappa 0.8997"), "{within:?}");
    assert!(o.contains("Between appraisers (every rating of an item the same): 18 of 20 (90 %), kappa 0.8833"), "{o}");
    let versus: Vec<&str> = o.lines().skip_while(|l| !l.starts_with("Each appraiser against")).skip(1).take(2).collect();
    assert!(versus[0].contains("18 of 20 (90 %), kappa 0.9") && !versus[0].contains("kappa 0.95"), "{versus:?}");
    assert!(versus[1].contains("19 of 20 (95 %), kappa 0.95"), "{versus:?}");
    assert!(o.contains("All appraisers against the standard: 18 of 20 (90 %), kappa 0.925"), "{o}");
    assert!(o.contains("MAYBE. The lowest kappa is 0.8 (within A): marginal (0.7 to 0.9). Your decision."), "{o}");
    // Without a standard the same numbers, and the words that agreement is not correctness.
    let g = put(&d, "b.csv", &agree_rows(flipped, false));
    let (code, o, _) = entropy(&d, &["agreement", &g, "--item", "item", "--appraiser", "appraiser", "--rating", "rating"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("agreement is not correctness") && !o.contains("against the standard"), "{o}");
    assert!(o.contains("kappa 0.8833"), "{o}");
}

/// Everything equal to the standard: every kappa is 1, 20 items: PASS. A first appraiser whose second trial flips 8 items (1 to 4 and 11 to 14): matched 12 of
/// 20, mean P 0.6; the ratings of A are G in 10 + 6 + 0 + 4 = 20 of 40, chance 0.5, kappa (0.6 - 0.5) / 0.5 = 0.2: under 0.7, FAIL.
#[test]
fn row_113_pass_fail_and_what_is_not_checked() {
    let d = folder("113b");
    let ok_text = agree_rows(|_, _, _| String::new(), true);
    let ok = put(&d, "ok.csv", &ok_text);
    let args = ["--item", "item", "--appraiser", "appraiser", "--rating", "rating", "--standard", "standard"];
    let run = |f: &str| { let mut a = vec!["agreement", f]; a.extend(args); let (c, o, e) = entropy(&d, &a); (c, format!("{o}{e}"), String::new()) };
    let (code, o, e) = run(&ok);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("PASS. Every kappa is 0.9 or over; the lowest is 1"), "{o}");
    let bad = put(&d, "bad.csv", &agree_rows(|i, a, t| if a == "A" && t == 2 && (i <= 4 || (11..=14).contains(&i)) { if i <= 10 { "B".into() } else { "G".into() } } else { String::new() }, true));
    let (code, o, _) = run(&bad);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("12 of 20 (60 %), kappa 0.2") && o.contains("FAIL. The lowest kappa is 0.2 (within A), under 0.7."), "{o}");
    // Ten items are too few to pass, though every kappa is 1.
    let few = put(&d, "few.csv", &agree_some(|_, _, _| String::new(), true, 6..=15));
    let (code, o, _) = run(&few);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("10 items, and this program passes an agreement study from 20 (its own choice"), "{o}");
    // Everything called G while half the items are B: within an appraiser kappa is not defined, and against the standard it is 0, a FAIL.
    let same_text = agree_rows(|_, _, _| "G".to_string(), true);
    let (code, o, _) = run(&put(&d, "same.csv", &same_text));
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("not defined") && o.contains("FAIL. The lowest kappa is 0 ("), "{o}");
    // With no standard to hold it against, nothing can be said: Not checked, not a pass.
    let f = put(&d, "same2.csv", &same_text);
    let (code, o, _) = entropy(&d, &["agreement", &f, "--item", "item", "--appraiser", "appraiser", "--rating", "rating"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: kappa is not defined"), "{o}");
    // An appraiser who rated an item once where the others rated it twice, a blank rating, and two standards for one item.
    let extra = ok_text.replacen("\n1,A,G,G\n", "\n", 1);
    assert_eq!(extra.lines().count(), ok_text.lines().count() - 1);
    let (code, o, _) = run(&put(&d, "short.csv", &extra));
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("every appraiser must rate every item the same number of times"), "{o}");
    let blank = ok_text.replacen("\n1,A,G,G", "\n1,A,,G", 1);
    assert_eq!(run(&put(&d, "blank.csv", &blank)).0, 5);
    let two = ok_text.replacen("\n2,B,G,G", "\n2,B,G,B", 1);
    let (code, o, _) = run(&put(&d, "two.csv", &two));
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("two different standards"), "{o}");
}

#[test]
fn row_113_cut_files_are_never_answered() {
    let d = folder("113cut");
    let full: String = agree_rows(flipped, true).lines().take(1 + 3 * 4).map(|l| format!("{l}\n")).collect();
    cut_everywhere(&d, "a.csv", &full, &["agreement", "@", "--item", "item", "--appraiser", "appraiser", "--rating", "rating", "--standard", "standard"]);
}

// ================================================================ 117

/// Type A: the standard deviation of 5 readings 0.02, so u = 0.02 / sqrt 5 = 0.0089443 on 4 degrees of freedom. Calibration: U = 0.010 at k = 2, u = 0.005.
/// Resolution 0.01, a half width 0.005, rectangular: 0.005 / sqrt 3 = 0.0028868. Temperature: half width 0.3 K, rectangular, 0.173205, with the sensitivity 0.01
/// per K: 0.0017321. u_c^2 = 0.00008 + 0.000025 + 0.0000083333 + 0.000003 = 0.0001163333, u_c = 0.0107858. Welch and Satterthwaite: u_c^4 = 1.353344e-8 over
/// (0.00008)^2 / 4 = 1.6e-9 is 8.4584, cut to 8; t(0.975, 8) = 2.306004 (the tables, not opened), so U = 2.306004 * 0.0107858 = 0.024872. The shares of the
/// variance: 0.00008 / 0.0001163333 = 68.77 %, 21.49 %, 7.163 %, 2.579 %.
const BUDGET: &str = "source,type,value,distribution,n,sensitivity,df,k\nrepeatability,A,0.02,,5,1,,\ncalibration,B,0.010,expanded,,1,,2\nresolution,B,0.005,rectangular,,1,,\ntemperature,B,0.3,rectangular,,0.01,,\n";

fn share_of(o: &str, name: &str) -> f64 {
    let line = o.lines().find(|l| l.trim_start().starts_with(name)).unwrap_or_else(|| panic!("no line {name}:\n{o}"));
    let t: Vec<&str> = line.split_whitespace().collect();
    t[t.len() - 2].parse().unwrap()
}

#[test]
fn row_117_type_a_and_b_propagation_budget_degrees_of_freedom_and_coverage() {
    let d = folder("117a");
    let f = put(&d, "b.csv", BUDGET);
    let (code, o, e) = entropy(&d, &["uncertainty", &f]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "u_c = "), 0.0107858, 1e-7, "u_c");
    near(after(&o, "Effective degrees of freedom "), 8.4584, 2e-3, "nu");
    assert!(o.contains("cut to 8 as the GUM says"), "{o}");
    near(after(&o, "Coverage factor k = "), 2.306004, 1e-4, "k");
    assert!(o.contains("for 95 % (Student's t at those degrees of freedom)"), "{o}");
    near(after(&o, "Expanded uncertainty U = k x u_c = "), 0.024872, 1e-5, "U");
    near(share_of(&o, "repeatability"), 68.7679, 2e-3, "share A");
    near(share_of(&o, "calibration"), 21.49, 2e-3, "share cal");
    near(share_of(&o, "resolution"), 7.1633, 2e-3, "share res");
    near(share_of(&o, "temperature"), 2.5788, 2e-3, "share temp");
    assert!(o.contains("not correlated, and correlation is not done") && o.contains("calibration, resolution, temperature have no degrees of freedom written, so they are taken as infinite"), "{o}");
    // The 99 % level uses the same degrees of freedom: t(0.995, 8) = 3.355387.
    let (_, o99, _) = entropy(&d, &["uncertainty", &f, "--level", "99%"]);
    near(after(&o99, "Coverage factor k = "), 3.355387, 1e-3, "k 99");
}

/// A series of 5 readings 10.1, 9.9, 10.2, 9.8, 10.0 has the mean 10, the sum of squares 0.01 + 0.01 + 0.04 + 0.04 + 0 = 0.10, the variance 0.025, the sd 0.158114,
/// u = 0.158114 / sqrt 5 = 0.0707107 (u^2 = 0.005), on 4 degrees of freedom. With a standard uncertainty of 0.05 (u^2 = 0.0025) as the only type B source: u_c^2 = 0.0075,
/// u_c = 0.0866025, and the effective degrees of freedom u_c^4 / (0.005^2 / 4) = 5.625e-5 / 6.25e-6 = 9 exactly (a floating point 8.999999999999998 must not be cut to 8).
/// t(0.975, 9) = 2.262157 (the tables, not opened), U = 2.262157 * 0.0866025 = 0.195909.
#[test]
fn row_117_type_a_from_readings_and_degrees_of_freedom_that_are_a_whole_number() {
    let d = folder("117b");
    let b = put(&d, "b.csv", "source,type,value,distribution,sensitivity\ncertificate,B,0.05,standard,1\n");
    let r = put(&d, "r.csv", "v\n10.1\n9.9\n10.2\n9.8\n10.0\n");
    let (code, o, e) = entropy(&d, &["uncertainty", &b, "--readings", &r, "--column", "v"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "u_c = "), 0.0866025, 1e-7, "u_c");
    near(after(&o, "Effective degrees of freedom "), 9., 1e-6, "nu");
    assert!(o.contains("cut to 9 as the GUM says"), "{o}");
    near(after(&o, "Coverage factor k = "), 2.262157, 1e-4, "k");
    near(after(&o, "Expanded uncertainty U = k x u_c = "), 0.195909, 3e-5, "U");
    assert!(o.contains("Readings of v: 5 readings, mean 10, standard deviation 0.1581139"), "{o}");
    // Only type B with infinite degrees of freedom: the normal curve, k = 1.96.
    let c = put(&d, "c.csv", "source,type,value,distribution,sensitivity\ncertificate,B,0.05,standard,1\n");
    let (_, o, _) = entropy(&d, &["uncertainty", &c]);
    near(after(&o, "Coverage factor k = "), 1.959964, 1e-5, "k inf");
    assert!(o.contains("Effective degrees of freedom: infinite"), "{o}");
}

#[test]
fn row_117_a_blank_line_of_the_budget_is_not_zero() {
    let d = folder("117c");
    let head = "source,type,value,distribution,n,sensitivity,df,k\n";
    let cases: Vec<(&str, String, &str)> = vec![
        ("blank sensitivity", format!("{head}cal,B,0.01,standard,,,,\n"), "the sensitivity is blank"),
        ("blank value", format!("{head}cal,B,,standard,,1,,\n"), "the value is blank"),
        ("zero value", format!("{head}cal,B,0,standard,,1,,\nres,B,0.01,standard,,1,,\n"), "the value is 0, and nobody may have filled it in"),
        ("word value", format!("{head}cal,B,tbd,standard,,1,,\n"), "the value \"tbd\" is no number"),
        ("nameless blank", format!("{head}cal,B,0.01,standard,,1,,\n,B,,,,,,\n"), "the value is blank"),
        ("type A without n", format!("{head}rep,A,0.02,,,1,,\n"), "needs n, the number of readings"),
        ("type A with one reading", format!("{head}rep,A,0.02,,1,1,,\n"), "2 or more"),
        ("no distribution", format!("{head}cal,B,0.01,,,1,,\n"), "the distribution is blank"),
        ("unknown distribution", format!("{head}cal,B,0.01,gaussian,,1,,\n"), "is not one of standard, expanded"),
        ("expanded without k", format!("{head}cal,B,0.01,expanded,,1,,\n"), "needs its coverage factor k"),
        ("unknown type", format!("{head}cal,C,0.01,standard,,1,,\n"), "is not A or B"),
        ("negative", format!("{head}cal,B,-0.01,standard,,1,,\n"), "negative"),
    ];
    for (what, text, why) in cases {
        let f = put(&d, "x.csv", &text);
        let (code, o, e) = entropy(&d, &["uncertainty", &f]);
        assert_eq!(code, 5, "{what}: {o}{e}");
        assert!(o.contains(why) && o.contains("A blank is not 0, so nothing was combined"), "{what}: {o}");
        assert!(!o.contains("Combined standard uncertainty"), "{what}: {o}");
    }
    // A sensitivity of 0 would make the source count for nothing.
    let z = put(&d, "z.csv", &format!("{head}cal,B,0.01,standard,,0,,\n"));
    let (code, o, _) = entropy(&d, &["uncertainty", &z]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("the sensitivity is 0"), "{o}");
    // A budget file without its value column is refused.
    let no = put(&d, "no.csv", "source,type,size\ncal,B,0.01\n");
    assert_eq!(entropy(&d, &["uncertainty", &no]).0, 2);
}

#[test]
fn row_117_cut_files_are_never_answered() {
    let d = folder("117cut");
    cut_everywhere(&d, "b.csv", BUDGET, &["uncertainty", "@"]);
}

// ================================================================ found in review

fn pairs_of(f: impl Fn(f64) -> [f64; 2]) -> String {
    [2., 4., 6., 8., 10.].iter().map(|r| { let [a, b] = f(*r); format!("{r},{a}\n{r},{b}\n") }).fold("ref,reading\n".to_string(), |s, l| s + &l)
}

/// A gauge that reads 0.5 too much everywhere has no scatter and so no t, and is off all the same. One that is 1 high at the ends and in the
/// middle low by enough has an average bias and a slope of 0: 1, -1, 0, -1, 1 at 2, 4, 6, 8, 10 has sum 0 and sum of (x - 6) b = -4 + 2 + 0 - 2 + 4 = 0.
/// Readings +-0.01 about each: sd 0.0141421, t = 1 / 0.01 = 100 on 1 degree of freedom, p = 2 / (pi 100) = 0.00637, times 5 is 0.0318, under 0.05.
#[test]
fn row_111_a_constant_bias_and_biases_that_cancel_are_not_a_pass() {
    let d = folder("111r");
    let run = |n: &str, t: &str| { let f = put(&d, n, t); entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"]) };
    let (code, o, _) = run("const.csv", &pairs_of(|r| [r + 0.5, r + 0.5]));
    assert!(code == 1 && o.contains("The average bias 0.5 differs from 0"), "{code} {o}");
    let (code, o, _) = run("cancel.csv", &pairs_of(|r| { let b = [1., -1., 0., -1., 1.][(r / 2.) as usize - 1]; [r + b - 0.01, r + b + 0.01] }));
    assert!(code == 1 && o.contains("The gauge is off at the reference 2 (by 1), 4 (by -1), 8 (by -1), 10 (by 1)"), "{code} {o}");
    assert!(!o.contains("The average bias"), "{o}");
    // Perfect readings have no bias at all.
    let (code, o, _) = run("exact.csv", &pairs_of(|r| [r, r]));
    assert!(code == 0, "{code} {o}");
}

/// A word that says how the reference is known is no unit, so nothing says that the two columns are apart. um beside mm is.
#[test]
fn row_111_a_word_for_how_the_reference_is_known_is_no_unit() {
    let d = folder("111w");
    let run = |word: &str| {
        let f = put(&d, "g.csv", &pairs_of(|r| [r + 0.1, r - 0.1]).replace("ref,reading", &format!("reference ({word}),reading (mm)")));
        entropy(&d, &["linearity", &f, "--reference", "reference", "--value", "reading"])
    };
    for word in ["certified", "Master", "true value", "known", "reference", "ref.", "nominal"] {
        let (code, o, e) = run(word);
        assert!(code == 0 && o.contains("No bias and no linearity is shown"), "{word}: {code} {o}{e}");
    }
    let (code, o, _) = run("um");
    assert!(code == 5 && o.contains("not in one unit"), "{code} {o}");
}

#[test]
fn row_113_and_60_one_word_spelled_two_ways_is_said() {
    let d = folder("113r");
    let mut t = "part,who,call\n".to_string();
    for i in 0..24 {
        let w = if i % 2 == 0 { "good" } else { "bad" };
        t += &format!("{i},Ann,{w}\n{i},Bob,{}\n", if w == "good" { "Good" } else { "bad" });
    }
    let f = put(&d, "a.csv", &t);
    let (code, o, _) = entropy(&d, &["agreement", &f, "--item", "part", "--appraiser", "who", "--rating", "call"]);
    assert!(code == 5 && o.contains("differ only in capitals"), "{code} {o}");
    let (code, o, _) = entropy(&d, &["counts", &f, "--row", "who", "--col", "call"]);
    assert!(code == 5 && o.contains("differ only in capitals"), "{code} {o}");
}

#[test]
fn row_117_a_sensitivity_of_zero_and_readings_that_never_vary_are_not_a_small_uncertainty() {
    let d = folder("117r");
    let f = put(&d, "zero.csv", "source,type,value,distribution,sensitivity\nscale,B,0.01,standard,1\ntemperature,B,0.3,rectangular,0\n");
    let (code, o, _) = entropy(&d, &["uncertainty", &f]);
    assert!(code == 5 && o.contains("the sensitivity is 0"), "{code} {o}");
    let b = put(&d, "b.csv", "source,type,value,distribution,sensitivity\nscale,B,0.01,standard,1\n");
    let r = put(&d, "r.csv", &column(&[5.1; 10], "x"));
    let (code, o, _) = entropy(&d, &["uncertainty", &b, "--readings", &r, "--column", "x"]);
    assert!(code == 5 && o.contains("are all the same"), "{code} {o}");
}

// ================================================================ 99 and 112: the picture

/// The heights (y) of the points of a polyline or of the rings in one drawing.
fn ys(svg: &str, class: &str) -> Vec<Vec<f64>> {
    svg.lines().filter(|l| l.contains(&format!("class=\"{class}\""))).map(|l| {
        if let Some(p) = l.split("points=\"").nth(1) {
            p.split('"').next().unwrap().split(' ').map(|xy| xy.split(',').nth(1).unwrap().parse().unwrap()).collect()
        } else {
            vec![l.split("cy=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap()]
        }
    }).collect()
}

/// The picture holds one point for each value, the limits, and a ring for each signal, and the rings lie beyond the limit (a smaller y is higher up).
#[test]
fn row_99_and_112_the_chart_is_drawn_with_its_limits_and_signals() {
    let d = folder("svg");
    let f = put(&d, "e.csv", &shift_file());
    let read = |name: &str| std::fs::read_to_string(d.join(name)).unwrap();
    let to = |name: &str| d.join(name).to_string_lossy().into_owned();
    // EWMA: values and target, then the average, the target and two limits; seven signals, as in the text.
    let (code, o, e) = entropy(&d, &["chart", &f, "v", "--type", "ewma", "--target", "10", "--sigma", "1", "--svg", &to("e.svg")]);
    assert!(code == 1 && o.contains("Wrote "), "{o}{e}");
    let s = read("e.svg");
    let (v, l, m) = (ys(&s, "values"), ys(&s, "line"), ys(&s, "signal"));
    assert!(v.len() == 2 && v.iter().all(|v| v.len() == 20) && l.len() == 4 && m.len() == 7, "{} {} {}", v.len(), l.len(), m.len());
    assert!(m.iter().all(|y| y[0] < l[2][19]) && v[1][12] > l[2][12] && v[1][13] < l[2][13], "{s}");
    // CUSUM: two sums; the upper one passes H at row 14.
    assert_eq!(entropy(&d, &["chart", &f, "v", "--type", "cusum", "--target", "10", "--sigma", "1", "--svg", &to("c.svg")]).0, 1);
    let s = read("c.svg");
    assert!(ys(&s, "values").len() == 3 && ys(&s, "signal").len() == 7, "{s}");
    assert_eq!(entropy(&d, &["chart", &f, "v", "--type", "zone", "--target", "10", "--sigma", "1", "--svg", &to("z.svg")]).0, 1);
    assert!(!ys(&read("z.svg"), "signal").is_empty());
    // S chart: eleven subgroups and one above. A name with < and & stays text.
    let g = put(&d, "s.csv", &s_file("a<b&c,10\na<b&c,14\na<b&c,18\n", 10));
    assert_eq!(entropy(&d, &["chart", &g, "v", "--type", "s", "--by", "g", "--svg", &to("s.svg")]).0, 1);
    let s = read("s.svg");
    assert!(ys(&s, "values")[0].len() == 11 && ys(&s, "signal").len() == 1 && s.contains("a&lt;b&amp;c") && !s.contains("a<b"), "{s}");
    // The gauge: readings and moving ranges.
    let v = [10.02, 9.91, 9.96, 10.0, 10.07, 10.0, 9.92, 10.02, 9.94, 10.06, 9.99, 10.09, 9.99, 9.95, 9.93, 9.98, 10.02, 10.06, 10.01, 9.96];
    let h = put(&d, "g.csv", &column(&v, "v"));
    assert_eq!(entropy(&d, &["stability", &h, "v", "--svg", &to("g.svg")]).0, 0);
    let s = read("g.svg");
    assert!(ys(&s, "values").len() == 2 && ys(&s, "line").len() == 6 && ys(&s, "signal").is_empty() && !s.contains("NaN") && !s.contains("inf"), "{s}");
    // A file that is there is never written over, and nothing that was not charted leaves a picture.
    let (code, o, e) = entropy(&d, &["stability", &h, "v", "--svg", &h]);
    assert!(code == 2 && e.contains("already exists"), "{o}{e}");
    let b = put(&d, "b.csv", "v\n10\nNA\n10.1\n");
    assert_eq!(entropy(&d, &["stability", &b, "v", "--svg", &to("none.svg")]).0, 5);
    assert!(!d.join("none.svg").exists());
}
