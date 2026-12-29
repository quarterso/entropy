//! Job 98, round 4: `entropy attribute`, the p, np, c and u charts. Numbers are worked by hand below (3-sigma limits as in the
//! usual textbooks: p = pbar +- 3 sqrt(pbar (1 - pbar) / n), np = n pbar +- 3 sqrt(n pbar (1 - pbar)), c = cbar +- 3 sqrt(cbar),
//! u = ubar +- 3 sqrt(ubar / n)); no web page was used.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const D: [u32; 20] = [4, 5, 6, 3, 5, 4, 7, 5, 4, 6, 5, 5, 3, 4, 6, 5, 5, 4, 6, 12];
const C: [u32; 20] = [3, 5, 4, 6, 2, 4, 5, 3, 4, 7, 3, 5, 4, 4, 6, 3, 5, 4, 4, 15];

fn table(counts: &[u32], size: impl Fn(usize) -> u32) -> String {
    let mut s = String::from("sample,defects,n\n");
    for (i, c) in counts.iter().enumerate() {
        s += &format!("{},{c},{}\n", i + 1, size(i));
    }
    s
}

/// The numbers on the table line of a row: row, count, size, value, lower, upper.
fn line(o: &str, row: usize) -> Vec<f64> {
    let key = row.to_string();
    let l = o.lines().find(|l| l.split_whitespace().next() == Some(key.as_str()) && l.split_whitespace().count() >= 6).unwrap_or_else(|| panic!("no row {row} in\n{o}"));
    l.split_whitespace().take(6).map(|w| w.parse().unwrap()).collect()
}

/// p chart, 20 samples of 100, the counts D: sum 104 (4+5+6+3+5+4+7+5+4+6 = 49, +5+5+3+4+6+5+5+4+6+12 = 55), pbar = 104 / 2000 = 0.052,
/// sigma = sqrt(0.052 * 0.948 / 100) = 0.022203, 3 sigma = 0.066609: upper 0.118609, lower 0.052 - 0.066609 < 0, so 0.
/// The last point is 12 / 100 = 0.12, above the upper limit; no other is (7 / 100 = 0.07 is the next).
#[test]
fn row_98_p_chart_with_a_point_outside_named() {
    let d = folder("98a");
    let f = put(&d, "p.csv", &table(&D, |_| 100));
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "p", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Centre line"), 0.052, 1e-9, "centre");
    let r = line(&o, 20);
    near(r[3], 0.12, 1e-9, "value");
    near(r[4], 0.0, 0., "lower is 0, not negative");
    near(r[5], 0.118609, 1e-5, "upper");
    assert!(o.contains("Outside the limits: row 20 (0.12 above its limit 0.1186") && o.contains("ABOVE") && o.matches("ABOVE").count() == 1, "{o}");
    assert!(o.contains("a lower limit under 0 is 0") && o.contains("Only the limits are checked"), "{o}");
}

/// Sample sizes that change: row 1 has 50, the others 100. Counts as before (sum 104), sizes sum 1950, pbar = 104 / 1950 = 0.0533333.
/// For n = 100: sigma = sqrt(0.0533333 * 0.9466667 / 100) = 0.022469, upper 0.0533333 + 0.067407 = 0.120740. For n = 50:
/// sigma = 0.031777, upper 0.0533333 + 0.095331 = 0.148664. The last point 0.12 is now INSIDE its own limit 0.12074, which it was not
/// with the constant limit above: each point has its own limits.
#[test]
fn row_98_p_chart_limits_follow_the_sample_size_of_each_point() {
    let d = folder("98b");
    let f = put(&d, "p.csv", &table(&D, |i| if i == 0 { 50 } else { 100 }));
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "p", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Centre line"), 104. / 1950., 1e-6, "centre");
    near(line(&o, 1)[5], 0.148664, 2e-5, "upper n=50");
    near(line(&o, 2)[5], 0.120740, 2e-5, "upper n=100");
    near(line(&o, 20)[5], 0.120740, 2e-5, "upper of the last");
    assert!(o.contains("No point is outside the limits"), "{o}");
}

/// np chart, n = 100 for every sample: centre 5.2, sigma = sqrt(100 * 0.052 * 0.948) = 2.22027, 3 sigma = 6.6608: upper 11.8608,
/// lower 5.2 - 6.6608 < 0 = 0. 12 is above. A size that changes is refused.
#[test]
fn row_98_np_chart_and_its_refusal_of_a_changing_size() {
    let d = folder("98c");
    let f = put(&d, "np.csv", &table(&D, |_| 100));
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "np", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Centre line"), 5.2, 1e-9, "centre");
    near(line(&o, 20)[5], 11.8608, 1e-3, "upper");
    near(line(&o, 20)[4], 0., 0., "lower");
    assert!(o.contains("Outside the limits: row 20 (12 above its limit 11.8608"), "{o}");
    // The sample size as a number instead of a column.
    let (code, o, _) = entropy(&d, &["attribute", &f, "--chart", "np", "--count", "defects", "--n", "100"]);
    assert_eq!(code, 1, "{o}");
    // Changing size: refused, and it names the p chart.
    let g = put(&d, "np2.csv", &table(&D, |i| if i == 0 { 50 } else { 100 }));
    let (code, o, e) = entropy(&d, &["attribute", &g, "--chart", "np", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 2, "{o}{e}");
    assert!(e.contains("an np chart needs the same size in every row") && e.contains("50 to 100") && e.contains("Use a p chart"), "{e}");
}

/// c chart: counts C sum 96 (3+5+4+6+2 = 20, +4+5+3+4+7 = 43, +3+5+4+4+6 = 65, +3+5+4+4+15 = 96), cbar = 4.8, sqrt = 2.19089,
/// 3 sigma = 6.57267: upper 11.37267, lower 0 (-1.77). The 15 is above.
#[test]
fn row_98_c_chart_and_its_refusal_of_a_changing_size() {
    let d = folder("98d");
    let mut s = String::from("sample,flaws\n");
    for (i, c) in C.iter().enumerate() {
        s += &format!("{},{c}\n", i + 1);
    }
    let f = put(&d, "c.csv", &s);
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "c", "--count", "flaws"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Centre line"), 4.8, 1e-9, "centre");
    near(line(&o, 20)[5], 11.37267, 1e-4, "upper");
    near(line(&o, 20)[4], 0., 0., "lower");
    assert!(o.contains("Outside the limits: row 20 (15 above its limit 11.372"), "{o}");
    // A size column that is the same everywhere is fine, and one that changes is refused.
    let same = put(&d, "c2.csv", &table(&C, |_| 10));
    let (code, o, _) = entropy(&d, &["attribute", &same, "--chart", "c", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 1, "{o}");
    let varies = put(&d, "c3.csv", &table(&C, |i| 10 + i as u32 % 2));
    let (code, _, e) = entropy(&d, &["attribute", &varies, "--chart", "c", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("a c chart needs the same size in every row") && e.contains("Use a u chart"), "{e}");
}

/// u chart, every area 2: ubar = 96 / 40 = 2.4, sigma = sqrt(2.4 / 2) = 1.095445, 3 sigma = 3.286335: upper 5.686335, lower 0.
/// The last point is 15 / 2 = 7.5, above. With row 5 of area 1 (count 2): sum of areas 39, ubar = 96 / 39 = 2.461538; for area 2 the
/// upper limit is 2.461538 + 3 sqrt(1.230769) = 2.461538 + 3.328201 = 5.789739; for area 1 it is 2.461538 + 3 sqrt(2.461538) =
/// 2.461538 + 4.706787 = 7.168325.
#[test]
fn row_98_u_chart_with_limits_per_point() {
    let d = folder("98e");
    let f = put(&d, "u.csv", &table(&C, |_| 2));
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "u", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Centre line"), 2.4, 1e-9, "centre");
    near(line(&o, 20)[3], 7.5, 1e-9, "value");
    near(line(&o, 20)[5], 5.686335, 1e-5, "upper");
    assert!(o.contains("Outside the limits: row 20 (7.5 above its limit 5.686"), "{o}");
    let g = put(&d, "u2.csv", &table(&C, |i| if i == 4 { 1 } else { 2 }));
    let (code, o, _) = entropy(&d, &["attribute", &g, "--chart", "u", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 1, "{o}");
    near(field(&o, "Centre line"), 96. / 39., 1e-6, "centre");
    near(line(&o, 5)[5], 7.168325, 1e-4, "upper area 1");
    near(line(&o, 1)[5], 5.789739, 1e-4, "upper area 2");
    // A lower limit over 0: large areas. Counts of 30 in areas of 1: ubar 30, 3 sigma = 3 sqrt(30) = 16.43, lower 13.57 > 0.
    let big = put(&d, "u3.csv", &table(&[30; 20], |_| 1));
    let (code, o, _) = entropy(&d, &["attribute", &big, "--chart", "u", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 0, "{o}");
    near(line(&o, 3)[4], 30. - 3. * 30f64.sqrt(), 1e-4, "lower");
}

#[test]
fn row_98_bad_input_is_refused_and_a_gap_is_not_checked() {
    let d = folder("98f");
    let run = |name: &str, text: &str, chart: &str| { let f = put(&d, name, text); entropy(&d, &["attribute", &f, "--chart", chart, "--count", "defects", "--size", "n"]) };
    let ok = table(&D, |_| 100);
    // Bad input: exit 2, with the row.
    for (name, text, says) in [
        ("above.csv", ok.replacen("\n4,3,100\n", "\n4,300,100\n", 1), "row 4: the count 300 is above its sample size 100"),
        ("neg.csv", ok.replacen("\n5,5,100\n", "\n5,-5,100\n", 1), "row 5: the count -5 is negative"),
        ("frac.csv", ok.replacen("\n6,4,100\n", "\n6,2.5,100\n", 1), "row 6: the count 2.5 is not a whole number"),
        ("size0.csv", ok.replacen("\n7,7,100\n", "\n7,7,0\n", 1), "row 7: the size 0 is not above 0"),
        ("sizefrac.csv", ok.replacen("\n8,5,100\n", "\n8,5,99.5\n", 1), "row 8: the sample size 99.5 is not a whole number"),
    ] {
        let (code, o, e) = run(name, &text, "p");
        assert_eq!(code, 2, "{name}: {o}{e}");
        assert!(e.contains(says), "{name}: wanted {says:?} in {e}");
    }
    // Not checked: a blank or a word in a count or a size may be a sample nobody entered.
    for (name, text, says) in [
        ("blank.csv", ok.replacen("\n4,3,100\n", "\n4,,100\n", 1), "the count in row 4 is blank or no number"),
        ("word.csv", ok.replacen("\n4,3,100\n", "\n4,x,100\n", 1), "the count in row 4 is blank or no number"),
        ("blanksize.csv", ok.replacen("\n4,3,100\n", "\n4,3,\n", 1), "the size in row 4 is blank or no number"),
    ] {
        let (code, o, e) = run(name, &text, "p");
        assert_eq!(code, 5, "{name}: {o}{e}");
        assert!(o.contains(says) && !o.contains("No point"), "{name}: {o}");
    }
    // Every count 0, or every item counted: the limits say nothing.
    let (code, o, _) = run("zero.csv", &table(&[0; 20], |_| 100), "p");
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("no event was counted"), "{o}");
    let (code, o, _) = run("all.csv", &table(&[100; 20], |_| 100), "p");
    assert_eq!(code, 5, "{o}");
    // Fewer than 20 points and none outside: not a statement that the process is steady. A point outside is still named.
    let few = table(&D[..10], |_| 100);
    let (code, o, _) = run("few.csv", &few, "p");
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("10 points, and 20 are the least") && !o.contains("No point"), "{o}");
    let few_out = table(&[4, 5, 6, 3, 5, 4, 30, 5], |_| 100);
    let (code, o, _) = run("few_out.csv", &few_out, "p");
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("Outside the limits: row 7"), "{o}");
    // Header only.
    let (code, o, _) = run("none.csv", "sample,defects,n\n", "p");
    assert!(code == 5 || code == 2, "{code} {o}");
}

#[test]
fn row_98_names_that_do_not_exist_or_stand_twice_and_a_wrong_chart() {
    let d = folder("98g");
    let f = put(&d, "p.csv", &table(&D, |_| 100));
    for a in [
        vec!["attribute", f.as_str(), "--chart", "x", "--count", "defects", "--size", "n"],
        vec!["attribute", f.as_str(), "--chart", "p", "--count", "nope", "--size", "n"],
        vec!["attribute", f.as_str(), "--chart", "p", "--count", "defects", "--size", "nope"],
        vec!["attribute", f.as_str(), "--chart", "p", "--count", "defects", "--size", "defects"],
        vec!["attribute", f.as_str(), "--chart", "p", "--count", "defects"],
        vec!["attribute", f.as_str(), "--chart", "p", "--count", "defects", "--size", "n", "--n", "100"],
        vec!["attribute", f.as_str(), "--chart", "p", "--size", "n"],
    ] {
        let (code, _, e) = entropy(&d, &a);
        assert_eq!(code, 2, "{a:?}: {e}");
    }
    let twice = put(&d, "twice.csv", "defects,defects,n\n1,2,100\n2,3,100\n");
    let (code, _, e) = entropy(&d, &["attribute", &twice, "--chart", "p", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 2, "{e}");
    // A table that Entropy changed is not judged.
    let ch = put(&d, "ch.csv", &format!("# entropy changed this table: 3 rows were left out.\n{}", table(&D, |_| 100)));
    let (code, o, _) = entropy(&d, &["attribute", &ch, "--chart", "p", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 5, "{o}");
}

/// Huge counts keep their digits: counts of 1000000 in samples of 2000000 (p = 0.5 each), one of 1000001: the limits are 0.5 +- 3 *
/// sqrt(0.25 / 2000000) = 0.5 +- 0.0010607 and the odd one is inside.
#[test]
fn row_98_huge_numbers_keep_their_digits() {
    let d = folder("98h");
    let mut counts = vec![1_000_000u32; 19];
    counts.push(1_000_001);
    let f = put(&d, "p.csv", &table(&counts, |_| 2_000_000));
    let (code, o, e) = entropy(&d, &["attribute", &f, "--chart", "p", "--count", "defects", "--size", "n"]);
    assert_eq!(code, 0, "{o}{e}");
    near(line(&o, 1)[5], 0.5 + 3. * (0.25f64 / 2_000_000.).sqrt(), 1e-5, "upper");
}

#[test]
fn row_98_a_cut_file_is_never_answered() {
    let d = folder("98i");
    cut_everywhere(&d, "p.csv", &table(&[4, 5, 6, 3, 5, 4, 30], |_| 100), &["attribute", "@", "--chart", "p", "--count", "defects", "--size", "n"]);
    cut_everywhere(&d, "c.csv", "sample,flaws\n1,3\n2,5\n3,4\n4,6.5\n", &["attribute", "@", "--chart", "c", "--count", "flaws"]);
}
