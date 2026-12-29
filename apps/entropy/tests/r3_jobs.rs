//! Rows 64, 100, 102, 106, 88, 89, 73, 87, 78, 80, 44 and 43. Each test starts at a file and runs the command a person runs. The
//! expected numbers were worked out by hand where the comment shows how, and else apart from Entropy with python3.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The line of the output that begins with `label`.
#[allow(dead_code)]
fn line<'a>(o: &'a str, label: &str) -> &'a str {
    o.lines().map(str::trim_start).find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no line {label:?} in:\n{o}"))
}

/// Eight values dealt 4 and 4 go 70 ways. 1 to 4 against 5 to 8 is the farthest, with its mirror: 2 / 70 = 0.029. For 1, 2, 3, 6
/// the first group adds up to 12; the sets of four with 12 or less are 1234, 1235, 1236 and 1245, so 8 / 70 = 0.11.
#[test]
fn row_64_randomisation_test_and_bootstrap_interval() {
    let d = folder("r64");
    let f = put(&d, "far.csv", "v,g\n1,a\n2,a\n3,a\n4,a\n5,b\n6,b\n7,b\n8,b\n");
    let (code, o, e) = entropy(&d, &["resample", &f, "v", "--by", "g"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("less that of a (4 values): 4") && o.contains("all 70 ways to deal the values: p = 0.029"), "{o}");
    let f = put(&d, "near.csv", "v,g\n1,a\n2,a\n3,a\n6,a\n4,b\n5,b\n7,b\n8,b\n");
    let (code, o, e) = entropy(&d, &["resample", &f, "v", "--by", "g"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("p = 0.11") && o.contains("does not show that they are the same"), "{o}");
    // 12 and 12 values go 2704156 ways, so they are shuffled. The same draws in python3 give 31 of 9999 as far.
    let body: String = (0..12).map(|i| format!("{i},a\n")).chain((0..12).map(|i| format!("{},b\n", i + 5))).collect();
    let f = put(&d, "many.csv", &format!("v,g\n{body}"));
    let (code, o, e) = entropy(&d, &["resample", &f, "v", "--by", "g"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("9999 shuffles (seed 1): p = 0.0032"), "{o}");
    // The mean of 1 to 20 is 10.5, and its bootstrap error by theory sqrt(33.25 / 20) = 1.28938. The draws give 1.29518.
    let body: String = (1..=20).map(|i| format!("{i}\n")).collect();
    let f = put(&d, "one.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["resample", &f, "v"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("v: mean 10.5, 20 values."), "{o}");
    near(after(&o, "standard error "), 1.28938, 0.02, "theory");
    near(after(&o, "standard error "), 1.295183, 1e-5, "draws");
    assert!(o.contains("95 % interval 7.95 to 13"), "{o}");
    // Nineteen 5s and one 6: a median of 6 needs ten 6s or more among twenty draws, so the interval would be 5 to 5.
    let f = put(&d, "ties.csv", &format!("v\n6\n{}", "5\n".repeat(19)));
    let (code, o, e) = entropy(&d, &["resample", &f, "v", "--stat", "median"]);
    assert!(code == 5 && o.contains("Not checked") && !o.contains("interval"), "{code} {o}{e}");
    // Three and three go 20 ways: no result could be below 5 %. A blank and a third group are not judged.
    for (name, text) in [("few.csv", "v,g\n1,a\n2,a\n3,a\n7,b\n8,b\n9,b\n"), ("blank.csv", "v,g\n1,a\n2,a\n,a\n4,a\n7,b\n8,b\n9,b\n6,b\n"), ("three.csv", "v,g\n1,a\n2,a\n3,b\n4,b\n5,c\n6,c\n")] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["resample", &f, "v", "--by", "g"]);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}{e}");
    }
}

/// Two columns that rise together, and row 13 against that: neither value of it is unusual alone (0.93 and 0.45 standard
/// deviations). With two columns the beta limit has a closed form: 19^2 / 20 * (1 - 0.0027^(1 / 8.5)) = 9.049125.
#[test]
fn row_100_t_squared_finds_a_point_that_no_single_column_shows() {
    let d = folder("r100");
    let f = put(&d, "t.csv", "a,b\n8.1,15.72\n9.5,19.18\n10.9,21.62\n8.3,17.08\n9.7,19.52\n11.1,21.97\n8.5,17.43\n9.9,19.88\n11.3,22.33\n8.7,17.77\n10.1,20.22\n11.5,22.68\n8.9,21.12\n10.3,20.58\n11.7,23.02\n9.1,18.47\n10.5,20.93\n11.9,23.38\n9.3,18.83\n10.7,21.27\n");
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--svg", "t.svg"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "upper limit"), 9.049125, 1e-5, "limit");
    near(after(line(&o, "above the limit: row 13"), "T squared = "), 16.62251, 1e-4, "T2");
    assert!(o.contains("1 of 20 points above the limit."), "{o}");
    assert_eq!(std::fs::read_to_string(d.join("t.svg")).unwrap().matches("<circle").count(), 20);
    // A column that is twice another has no covariance to turn round.
    let body: String = (0..20).map(|i| format!("{},{}\n", i * 7 % 20, 2 * (i * 7 % 20))).collect();
    let f = put(&d, "twice.csv", &format!("a,b\n{body}"));
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}{e}");
}

/// Ten subgroups of three, the seventh moved by 3 in a. F with 2 and 19 degrees of freedom has a closed form for its limit,
/// 19 / 2 * (0.0027^(-2 / 19) - 1), and the factor is 2 * 9 * 2 / 19: 15.54712.
#[test]
fn row_100_t_squared_of_subgroups() {
    let d = folder("r100g");
    let mut body = String::new();
    for g in 0..10 {
        let b = (f64::from(g * 3 % 10) - 4.5) / 10.;
        for (u, w) in [(-1., -0.5), (0., 1.), (1., -0.5)] {
            body += &format!("s{g},{:.2},{:.2}\n", 5. + b + u * 0.6 + if g == 6 { 3. } else { 0. }, 8. - b + w * 0.8);
        }
    }
    let f = put(&d, "g.csv", &format!("lot,a,b\n{body}"));
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--by", "lot"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "upper limit"), 15.54712, 1e-4, "limit");
    let l = line(&o, "above the limit: s6");
    near(after(l, "T squared = "), 78.2865, 1e-3, "T2");
    assert!(l.contains("most by a") && o.contains("0 of 10 subgroups with a changed scatter") && o.contains("1 of 10 points"), "{o}");
}

/// Ten subgroups of three whose means are steady. In every one the sums of squares inside are 0.72 k^2 for a and 0.96 for b, and
/// the products add up to 0. With k = 6 in s3 the pooled variances are 0.72 * (9 + 36) / 20 and 0.48, so its trace is
/// 2 * (36 * 10 / 45 + 1) = 18 and that of the others 2 * (10 / 45 + 1) = 2.44. The limit was drawn apart in python3 (20 million
/// subgroups): 14.050. For less scatter the root of |A| / |all A| is a beta(1, 18), so the limit has a closed form, 5.6e-7:
/// s3 at a hundredth of the others has 1.2e-8 and lies below it.
#[test]
fn row_100_scatter_inside_the_subgroups() {
    let d = folder("r100s");
    let table = |ka: f64, kb: f64| {
        let mut body = String::from("lot,a,b\n");
        for g in 0..10 {
            let b = (f64::from(g * 3 % 10) - 4.5) / 10.;
            let (ka, kb) = if g == 3 { (ka, kb) } else { (1., 1.) };
            for (u, w) in [(-1., -0.5), (0., 1.), (1., -0.5)] {
                body += &format!("s{g},{:.4},{:.4}\n", 5. + b + u * 0.6 * ka, 8. - b + w * 0.8 * kb);
            }
        }
        body
    };
    let f = put(&d, "more.csv", &table(6., 1.));
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--by", "lot", "--svg", "s.svg"]);
    assert_eq!(code, 1, "{o}{e}");
    near(after(&o, "trace of S^-1 A, upper limit "), 14.050, 0.4, "limit");
    let l = line(&o, "more scatter: s3");
    near(after(l, "trace = "), 18., 1e-4, "trace");
    // 0.6 * 6 and the root of 1.62.
    near(after(l, "inside it: a "), 3.6, 1e-5, "sd");
    near(after(l, "(all: "), 1.272792, 1e-5, "pooled sd");
    assert!(o.contains("No point is above the limit.") && o.contains("1 of 10 subgroups with a changed scatter"), "{o}");
    assert_eq!(std::fs::read_to_string(d.join("s.svg")).unwrap().matches("<circle").count(), 20);
    let f = put(&d, "less.csv", &table(0.01, 0.01));
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--by", "lot"]);
    assert!(code == 1 && o.contains("less scatter: s3") && o.contains("1 of 10 subgroups"), "{code} {o}{e}");
    let f = put(&d, "same.csv", &table(1., 1.));
    let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--by", "lot"]);
    assert!(code == 0 && o.contains("0 of 10 subgroups") && !o.contains("Not checked"), "{code} {o}{e}");
    // A subgroup that was copied three times has no scatter to compare, and subgroups of two rows cannot show less of it.
    let copied: String = table(1., 1.).lines().map(|l| if l.starts_with("s3") { "s3,5.0,8.0\n".to_string() } else { format!("{l}\n") }).collect();
    let two = |g: i32| { let w = if g % 2 == 0 { 0.4 } else { -0.4 }; format!("s{g},4.4,{:.1}\ns{g},5.6,{:.1}\n", 8. - w, 8. + w) };
    let pairs = format!("lot,a,b\n{}", (0..10).map(two).collect::<String>());
    for (name, text) in [("copied.csv", copied), ("pairs.csv", pairs)] {
        let f = put(&d, name, &text);
        let (code, o, e) = entropy(&d, &["t2", &f, "--on", "a,b", "--by", "lot"]);
        assert!(code == 5 && o.contains("Not checked: the scatter inside the subgroups"), "{name}: {code} {o}{e}");
    }
}

/// A hundred lognormal quantiles, exp(1 + 0.4 z). ln of them has mean 1 and standard deviation 0.397454, so the outer points are
/// exp(1 -+ 3 * 0.397454) = 0.825009 and 8.956345, the median e = 2.718283, and Ppu for 14 is (14 - e) / (8.956345 - e) = 1.80853.
#[test]
fn row_102_capability_of_a_lognormal_process() {
    let d = folder("r102");
    let z: [f64; 50] = [0.012533, 0.037608, 0.062707, 0.087845, 0.113039, 0.138304, 0.163658, 0.189118, 0.214702, 0.240426, 0.266311, 0.292375, 0.318639, 0.345126, 0.371856, 0.398855, 0.426148, 0.453762, 0.481727, 0.510073, 0.538836, 0.568051, 0.597760, 0.628006, 0.658838, 0.690309, 0.722479, 0.755415, 0.789192, 0.823894, 0.859617, 0.896473, 0.934589, 0.974114, 1.015222, 1.058122, 1.103063, 1.150349, 1.200359, 1.253565, 1.310579, 1.372204, 1.439531, 1.514102, 1.598193, 1.695398, 1.811911, 1.959964, 2.170090, 2.575829];
    let body: String = z.iter().flat_map(|z| [(1. + 0.4 * z).exp(), (1. - 0.4 * z).exp()]).map(|v| format!("{v:.4}\n")).collect();
    let f = put(&d, "l.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "v", "--most", "14"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("100 values, lognormal curve.") && o.contains("PASS: Ppk"), "{o}");
    near(field(&o, "Ppu"), 1.80853, 2e-4, "Ppu");
    near(after(&o, "0.135 % point "), 0.825009, 2e-4, "low");
    near(after(&o, "99.865 % point "), 8.956345, 2e-3, "high");
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "v", "--least", "0.5", "--most", "8"]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Ppu"), 0.846692, 2e-4, "Ppu");
    // (e - 0.5) / (e - 0.825009)
    near(field(&o, "Ppl"), 1.171672, 2e-4, "Ppl");
    near(field(&o, "outside the limits by the curve:"), 0.3305 + 0.0010, 2e-3, "share");
    assert!(o.contains("FAIL: Ppk"), "{o}");
    // A lower limit of 0 cannot be crossed by a lognormal value, and does not make the process fail.
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "v", "--least", "0", "--most", "14"]);
    assert!(code == 0 && o.contains("the lower limit is not judged by it"), "{code} {o}{e}");
    // Two clumps fit no curve, and there is no index for them.
    let body: String = (0..30).map(|i| format!("{:.2}\n{:.2}\n", 1. + 0.01 * f64::from(i), 90. + 0.01 * f64::from(i))).collect();
    let f = put(&d, "two.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "v", "--most", "200"]);
    assert!(code == 5 && o.contains("Not checked") && !o.contains("Ppk"), "{code} {o}{e}");
}

/// Half of the items defective. Double, 2 items each: accepted at 0 (1/4), rejected at 2 (1/4), else (1/2) accepted when the
/// second sample has none (1/4): 1/4 + 1/8 = 0.375, and 2 + 2 / 2 = 3 items. Multiple, one item each, no acceptance at first:
/// 1/4 at the second, and 1/2 * 1/2 at the third: 0.5, with 1 + 1 + 1/2 items. Skip-lot, P = 1/2, i = 2, f = 1/2:
/// (0.25 + 0.5 * 0.25) / (0.5 + 0.5 * 0.25) = 0.6, and 0.5 / 0.625 = 0.8 items.
#[test]
fn row_106_plans_by_hand_and_their_decisions() {
    let d = folder("r106");
    for (args, want) in [
        (vec!["plans", "single", "2,0"], "at 50 %: 0.2500, 2.00"),
        (vec!["plans", "double", "2,0,2,2,1"], "at 50 %: 0.3750, 3.00"),
        (vec!["plans", "multiple", "1,#,2/1,0,2/1,1,2"], "at 50 %: 0.5000, 2.50"),
        (vec!["plans", "skiplot", "1,0,2,1/2"], "at 50 %: 0.6000, 0.80"),
    ] {
        let mut args = args;
        args.extend(["--at", "50%"]);
        let (code, o, e) = entropy(&d, &args);
        assert_eq!(code, 0, "{o}{e}");
        assert!(o.contains(want), "{want}: {o}");
    }
    for (found, code, want) in [("0", 0, "ACCEPT: 0"), ("2", 1, "REJECT: 2"), ("1", 5, "Inspect sample 2"), ("1,0", 0, "ACCEPT: 1"), ("1,1", 1, "REJECT: 2")] {
        let (c, o, e) = entropy(&d, &["plans", "double", "2,0,2,2,1", "--found", found]);
        assert!(c == code && o.contains(want), "{found}: {c} {o}{e}");
    }
    // A last sample that does not decide, and a sample with more defectives than items.
    assert_eq!(entropy(&d, &["plans", "double", "2,1,1,2,1"]).0, 2);
    assert_eq!(entropy(&d, &["plans", "double", "2,0,2,2,1", "--found", "3"]).0, 2);
}

/// Wald's lines for 1 % and 10 % with risks of 5 % and 10 %: k = ln 11, h1 = ln 9.5 / k = 0.938862, h2 = ln 18 / k = 1.205379,
/// s = ln 1.1 / k = 0.0397474, so 0 defectives are accepted from 0.938862 / 0.0397474 = 23.6, that is 24 items. The chances were
/// added up item by item in python3, and so were those of the double plan.
#[test]
fn row_106_sequential_and_double_plans_from_the_risks() {
    let d = folder("r106b");
    let (code, o, e) = entropy(&d, &["plans", "sequential", "--aql", "1%", "--ltpd", "10%", "--svg", "oc.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("at or under -0.9388616 + 0.03974743 n") && o.contains("at or over 1.205379 + 0.03974743 n"), "{o}");
    assert!(o.contains("0 defectives in 24 items") && o.contains("at 1 %: 0.9780, 30.21") && o.contains("at 10 %: 0.0996, 22.37"), "{o}");
    assert!(std::fs::read_to_string(d.join("oc.svg")).unwrap().contains("<polyline"));
    for (n, found, code) in [("24", "0", 0), ("23", "0", 5), ("2", "2", 1)] {
        let (c, o, e) = entropy(&d, &["plans", "sequential", "--aql", "1%", "--ltpd", "10%", "--inspected", n, "--found", found]);
        assert_eq!(c, code, "{n} {found}: {o}{e}");
    }
    // Two in 80 are under the acceptance line (2.24), but as items 1 and 2 they crossed the rejection line (1.28) first. As items
    // 10 and 40 they are accepted from (2 + 0.938862) / 0.0397474 = 73.9, that is item 74. Three in 30 may come after item 24.
    let base = ["plans", "sequential", "--aql", "1%", "--ltpd", "10%", "--inspected"];
    for (more, code, want) in [
        (&["80", "--found", "2"][..], 5, "Not checked: 2 defectives in 80 items"),
        (&["80", "--found", "2", "--which", "1,2"][..], 1, "REJECT: 2 defectives after item 2,"),
        (&["80", "--found", "2", "--which", "10,40"][..], 0, "ACCEPT: 2 defectives after item 74,"),
        (&["30", "--found", "3"][..], 5, "Not checked: 3 defectives in 30 items"),
    ] {
        let args: Vec<&str> = base.iter().chain(more).copied().collect();
        let (c, o, e) = entropy(&d, &args);
        assert!(c == code && o.contains(want), "{more:?}: {c} {o}{e}");
    }
    let (code, o, e) = entropy(&d, &["plans", "double", "--aql", "1%", "--ltpd", "5%"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("sample 1: 69 items; defectives so far: accept at 0 or fewer, reject at 4 or more"), "{o}");
    assert!(o.contains("at 1 %: 0.9520, 103.16") && o.contains("at 5 %: 0.0949"), "{o}");
}

/// The rows of a run sheet without its first four columns, as numbers.
fn settings(d: &std::path::Path, name: &str) -> Vec<Vec<f64>> {
    std::fs::read_to_string(d.join(name)).unwrap().lines().filter(|l| !l.starts_with('#')).skip(1).map(|l| l.split(',').skip(4).map(|x| x.parse().unwrap()).collect()).collect()
}

/// Four factors in 8 runs: the fourth is the product of the others, so a:b = c:d, a:c = b:d and a:d = b:c (the textbook
/// 2^(4-1) of resolution IV). Five factors in 16 runs with e = abcd have resolution V.
#[test]
fn row_88_a_design_is_chosen_and_written() {
    let d = folder("r88");
    let (code, o, e) = entropy(&d, &["design", "a=10,20", "b=1,3", "c=5,9", "d=0,2", "--goal", "screen", "--seed", "3", "--to", "s.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Taken: 8 runs, resolution IV") && o.contains("d is set as the product of a, b, c"), "{o}");
    for m in ["a:b = c:d", "a:c = b:d", "a:d = b:c"] {
        assert!(o.contains(&format!("cannot be told apart: {m}")), "{m}: {o}");
    }
    let rows = settings(&d, "s.csv");
    assert_eq!(rows.len(), 8);
    let sign = |v: f64, mid: f64| if v > mid { 1 } else { -1 };
    for r in &rows {
        assert_eq!(sign(r[0], 15.) * sign(r[1], 2.) * sign(r[2], 7.), sign(r[3], 1.), "{r:?}");
    }
    for c in 0..4 {
        assert_eq!(rows.iter().filter(|r| r[c] == [10., 1., 5., 0.][c]).count(), 4, "column {c} is balanced");
    }
    let five = ["a=0,1", "b=0,1", "c=0,1", "d=0,1", "e=0,1"];
    let mut args = vec!["design"];
    args.extend(five);
    args.extend(["--goal", "effects", "--seed", "3", "--to", "e.csv"]);
    let (code, o, e) = entropy(&d, &args);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Taken: 16 runs, resolution V ") && o.contains("factors and pairs are all told apart"), "{o}");
    // For an optimum: 4 corners, 4 faces and 3 centre runs; or the 12 edges of a cube and its centre.
    let (code, o, e) = entropy(&d, &["design", "a=10,20", "b=1,3", "--goal", "optimum", "--seed", "3", "--to", "o.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let rows = settings(&d, "o.csv");
    assert_eq!((rows.len(), rows.iter().filter(|r| r[0] == 15. && r[1] == 2.).count()), (11, 3), "{rows:?}");
    let (code, o, e) = entropy(&d, &["design", "a=0,2", "b=0,2", "c=0,2", "--goal", "optimum", "--type", "box-behnken", "--seed", "3", "--to", "b.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let rows = settings(&d, "b.csv");
    assert_eq!((rows.len(), rows.iter().filter(|r| r.iter().filter(|x| **x == 1.).count() == 1).count()), (15, 12), "{rows:?}");
    // Three factors have no fraction that keeps pairs apart, and two levels cannot show an optimum.
    let three = ["design", "a=0,1", "b=0,1", "c=0,1", "--seed", "3", "--to", "n.csv", "--goal"];
    let with = |more: &[&'static str]| three.iter().copied().chain(more.iter().copied()).collect::<Vec<&str>>();
    assert_eq!(entropy(&d, &with(&["effects", "--type", "fraction"])).0, 5);
    assert_eq!(entropy(&d, &with(&["optimum", "--type", "factorial"])).0, 2);
    assert!(!d.join("n.csv").exists());
}

/// Two factors, twice each. The means are 11, 21, 15 and 31, so a = (21 + 31 - 11 - 15) / 2 = 13, b = 7 and a:b = 3. Each pair
/// differs by 2, so the variance is 2 on 4 degrees of freedom and the error of an effect sqrt(4 * 2 / 8) = 1. A new run at both
/// high settings is expected at 31 +- 2.776445 * sqrt(2 * 1.5) = 4.808944.
#[test]
fn row_89_effects_interaction_and_confirmation_by_hand() {
    let d = folder("r89");
    let f = put(&d, "x.csv", "y,a,b\n10,5,1\n12,5,1\n20,9,1\n22,9,1\n14,5,2\n16,5,2\n30,9,2\n32,9,2\n");
    let new = put(&d, "new.csv", "y,a,b\n34,9,2\n");
    let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b", "--confirm", &new]);
    assert_eq!(code, 0, "{o}{e}");
    for (l, effect, p) in [("a: effect", 13., "p < 0.001"), ("b: effect", 7., "p = 0.0022"), ("a:b: effect", 3., "p = 0.04")] {
        near(field(&o, l), effect, 1e-6, l);
        near(after(line(&o, l), "std error "), 1., 1e-6, "se");
        assert!(line(&o, l).contains(p), "{p}: {o}");
    }
    let l = line(&o, "row 1:");
    near(after(l, "interval "), 26.19106, 1e-4, "low");
    near(after(l, " to "), 35.80894, 1e-4, "high");
    assert!(l.ends_with("inside") && o.contains("agree with the model"), "{o}");
    let new = put(&d, "off.csv", "y,a,b\n37,9,2\n");
    let (code, o, _) = entropy(&d, &["effects", &f, "y", "--on", "a,b", "--confirm", &new]);
    assert!(code == 1 && o.contains("OUTSIDE") && o.contains("not confirmed"), "{code} {o}");
    // A setting between the ends is no corner: the model is not used there.
    let new = put(&d, "mid.csv", "y,a,b\n21,7,1.5\n");
    let (code, o, _) = entropy(&d, &["effects", &f, "y", "--on", "a,b", "--confirm", &new]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}

/// Three factors in four runs, twice each, with c = ab. At a = b = c = 1 the model says 14 +- 4.8. At a = b = 1 and c = -1 the
/// effect named c could be that of a:b, and then 14 is right, or that of c, and then it is not: so nothing is said there.
#[test]
fn row_89_a_new_run_outside_the_fraction_is_not_judged() {
    let d = folder("r89c");
    let f = put(&d, "x.csv", "y,a,b,c\n1,-1,-1,1\n3,-1,-1,1\n9,1,-1,-1\n11,1,-1,-1\n5,-1,1,-1\n7,-1,1,-1\n13,1,1,1\n15,1,1,1\n");
    for (name, row, want) in [("in.csv", "14,1,1,1", 0), ("out.csv", "14,1,1,-1", 5)] {
        let new = put(&d, name, &format!("y,a,b,c\n{row}\n"));
        let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b,c", "--confirm", &new]);
        assert_eq!(code, want, "{name}: {o}{e}");
        assert_eq!(o.contains("and here they part"), want == 5, "{name}: {o}");
    }
}

/// Eight runs of four factors (d = abc) with the effects 20, 1, -1, 2 and, for the pairs, 1, -2, 1: no run is left over. The middle
/// size is 1, so 1.5 at first; the sizes below 3.75 have the middle 1 again, and Lenth's error is 1.5. t of a = 20 / 1.5.
#[test]
fn row_89_a_fraction_without_repeats_uses_lenth_and_names_what_is_mixed() {
    let d = folder("r89b");
    let mut body = String::new();
    for r in 0..8 {
        let s = |b: i32| if r >> b & 1 == 1 { 1. } else { -1. };
        let (a, b, c) = (s(0), s(1), s(2));
        let q = a * b * c;
        let y: f64 = 50. + 10. * a + 0.5 * b - 0.5 * c + q + 0.5 * a * b - a * c + 0.5 * a * q;
        body += &format!("{y},{a},{b},{c},{q}\n");
    }
    let f = put(&d, "f.csv", &format!("y,a,b,c,d\n{body}"));
    let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b,c,d"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "a: effect"), 20., 1e-6, "a");
    near(after(line(&o, "a: effect"), "t = "), 13.33333, 1e-4, "t");
    near(after(&o, "pseudo standard error "), 1.5, 1e-6, "Lenth");
    assert!(o.contains("a:b = c:d") && o.contains("a:c = b:d") && o.contains("a:d = b:c"), "{o}");
    // Four runs of three factors leave nothing for an error, and too few effects for Lenth.
    let f = put(&d, "few.csv", "y,a,b,c\n1,-1,-1,1\n4,1,-1,-1\n3,-1,1,-1\n9,1,1,1\n");
    let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b,c"]);
    assert!(code == 5 && o.contains("Not checked") && !o.contains("p = "), "{code} {o}{e}");
}

/// One factor at 10, 20 and 30, twice each, with means 2, 10 and 6. In codes: slope (6 - 2) / 2 = 2, square (6 + 2) / 2 - 10 = -6, so
/// the top is at 2 / 12 = 0.166667, that is 21.66667, with 10 + 1 / 6 = 10.16667. Variance 6 / 3 = 2 on 3 degrees of freedom; the
/// weights of the three means there are -0.069444, 0.972222 and 0.097222, so the half width is
/// 3.182446 * sqrt(2 * (1 + 0.959491 / 2)) = 5.474817.
#[test]
fn row_73_best_setting_of_one_factor_by_hand() {
    let d = folder("r73");
    let f = put(&d, "x.csv", "y,temp\n1,10\n3,10\n9,20\n11,20\n5,30\n7,30\n");
    let (code, o, e) = entropy(&d, &["optimum", &f, "y", "--on", "temp", "--want", "max"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "temp ="), 21.66667, 1e-4, "temp");
    near(field(&o, "y ="), 10.16667, 1e-4, "y");
    near(after(line(&o, "y ="), "one run "), 4.691850, 1e-3, "low");
    near(after(line(&o, "y ="), " to "), 15.641483, 1e-3, "high");
    // Scatter alone, a curve that is no parabola, and two settings only have no best setting to give.
    for (name, text) in [
        ("noise.csv", "y,temp\n1,10\n3,10\n3,20\n1,20\n1.5,30\n2.6,30\n"),
        ("flat-top.csv", "y,temp\n-0.05,1\n0.05,1\n7.95,2\n8.05,2\n9.95,3\n10.05,3\n7.95,4\n8.05,4\n-0.05,5\n0.05,5\n"),
        ("two.csv", "y,temp\n1,10\n3,10\n9,20\n11,20\n10,20\n"),
    ] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["optimum", &f, "y", "--on", "temp", "--want", "max"]);
        assert!(code == 5 && o.contains("Not checked") && !o.contains("Highest point"), "{name}: {code} {o}{e}");
    }
}

/// A composite design in two factors. Normal equations and the point of no slope with numpy; the lowest point, at a corner, from
/// a grid of 201 x 201.
#[test]
fn row_73_best_settings_of_two_factors() {
    let d = folder("r73b");
    let f = put(&d, "c.csv", "yield,temp,conc\n66.2,130,3\n71.9,170,3\n68.1,130,7\n77.8,170,7\n70.9,130,5\n79.2,170,5\n74.1,150,3\n77.9,150,7\n80.15,150,5\n79.8,150,5\n80.1,150,5\n");
    let (code, o, e) = entropy(&d, &["optimum", &f, "yield", "--on", "temp,conc", "--want", "max"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "temp ="), 158.51161, 1e-3, "temp");
    near(field(&o, "conc ="), 5.584727, 1e-4, "conc");
    near(field(&o, "yield ="), 81.14682, 1e-4, "yield");
    near(after(line(&o, "yield ="), "one run "), 80.58055, 1e-3, "low");
    near(after(line(&o, "yield ="), " to "), 81.71310, 1e-3, "high");
    let (code, o, e) = entropy(&d, &["optimum", &f, "yield", "--on", "temp,conc", "--want", "min"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "yield ="), 66.12193, 1e-4, "yield");
    assert!(o.contains("temp = 130") && o.contains("conc = 3") && o.contains("temp, conc are at the end of the range"), "{o}");
}

/// 10 Hz and 200 Hz together, sampled at 1000 Hz. A low-pass at 50 Hz leaves the 10 Hz wave (0.99877 of it by the sum of the
/// weights) and at most 0.002 of the other, a high-pass leaves the 200 Hz wave, and nothing is delayed.
#[test]
fn row_87_low_high_and_band_pass_keep_what_they_should() {
    let d = folder("r87");
    let slow = |i: usize| (std::f64::consts::TAU * 10. * i as f64 / 1000.).sin();
    let fast = |i: usize| (std::f64::consts::TAU * 200. * i as f64 / 1000.).sin();
    let body: String = (0..2000).map(|i| format!("{:.3},{:.6}\n", i as f64 / 1000., slow(i) + fast(i))).collect();
    let f = put(&d, "w.csv", &format!("t (s),v (V)\n{body}"));
    let read = |name: &str| -> Vec<Option<f64>> { std::fs::read_to_string(d.join(name)).unwrap().lines().filter(|l| !l.starts_with('#')).skip(1).map(|l| l.rsplit(',').next().unwrap().parse().ok()).collect() };
    for (how, at, to) in [("--low-pass", "50", "low.csv"), ("--high-pass", "50", "high.csv"), ("--band-pass", "150,250", "band.csv")] {
        let (code, o, e) = entropy(&d, &["filter", &f, "v", "--time", "t", how, at, "--to", to]);
        assert_eq!(code, 0, "{o}{e}");
        let got = read(to);
        assert_eq!(got.len(), 2000);
        let half = got.iter().position(Option::is_some).unwrap();
        assert!(o.contains(&format!("first and last {half} rows are blank")), "{o}");
        assert!(got[half..2000 - half].iter().all(Option::is_some) && got[2000 - half..].iter().all(Option::is_none));
        for (i, x) in got.iter().enumerate() {
            let want = if to == "low.csv" { slow(i) } else { fast(i) };
            if let Some(x) = x {
                near(*x, want, 0.01, &format!("{to} row {i}"));
            }
        }
    }
    // 133 weights: 3.3 * 1000 / 25 = 132, made odd.
    assert_eq!(read("low.csv").iter().position(Option::is_some), Some(66));
    // Above half the sample rate, too short, and with a gap in time.
    let (code, o, _) = entropy(&d, &["filter", &f, "v", "--time", "t", "--low-pass", "600", "--to", "x.csv"]);
    assert!(code == 5 && o.contains("half the sample rate"), "{code} {o}");
    let (code, o, _) = entropy(&d, &["filter", &f, "v", "--time", "t", "--low-pass", "1", "--to", "x.csv"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
    let body: String = (0..100).map(|i| format!("{},{}\n", if i < 50 { i } else { i + 5 }, i % 7)).collect();
    let g = put(&d, "gap.csv", &format!("t,v\n{body}"));
    let (code, o, _) = entropy(&d, &["filter", &g, "v", "--time", "t", "--low-pass", "0.2", "--to", "x.csv"]);
    assert!(code == 5 && o.contains("not evenly spaced"), "{code} {o}");
    assert!(!d.join("x.csv").exists());
}

/// x = 1 to 5 and y = 2, 4, 5, 4, 5 have r = 6 / sqrt(60) = 0.774597. Of two columns the components have the variances 1 + r and
/// 1 - r and the weights 1 / sqrt(2).
#[test]
fn row_78_principal_components_by_hand() {
    let d = folder("r78");
    let f = put(&d, "p.csv", "x,y\n1,2\n2,4\n3,5\n4,4\n5,5\n");
    let (code, o, e) = entropy(&d, &["pca", &f, "--on", "x,y", "--to", "s.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "component 1: variance"), 1.774597, 1e-5, "first");
    near(field(&o, "component 2: variance"), 0.225403, 1e-5, "second");
    assert!(o.contains("88.73 % of all") && o.contains("100.00 % so far"), "{o}");
    assert!(o.contains("weights: x 0.7071, y 0.7071") && o.contains("weights: x 0.7071, y -0.7071"), "{o}");
    let text = std::fs::read_to_string(d.join("s.csv")).unwrap();
    // Row 1: (-2 / sqrt(2.5) - 2 / sqrt(1.5)) / sqrt(2) = -2.049128.
    let row: Vec<f64> = text.lines().filter(|l| !l.starts_with('#')).nth(1).unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    near(row[1], -2.049128, 1e-5, "score");
}

/// Two clumps of three points. The centre of the first is (1/3, 1/3), and the squared distances add up to 4 / 3 in each. The
/// silhouette is the mean over the six points, in python3.
#[test]
fn row_78_clusters_of_two_clumps() {
    let d = folder("r78b");
    let f = put(&d, "c.csv", "x,y\n0,0\n10,10\n0,1\n10,11\n1,0\n11,10\n");
    let (code, o, e) = entropy(&d, &["cluster", &f, "--on", "x,y", "--k", "2", "--raw", "--to", "g.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("group 1: 3 rows, centre x 0.3333333, y 0.3333333") && o.contains("group 2: 3 rows, centre x 10.33333, y 10.33333"), "{o}");
    near(after(&o, "distances to the centres "), 2.666667, 1e-5, "sum");
    near(field(&o, "silhouette"), 0.9196, 1e-4, "silhouette");
    let text = std::fs::read_to_string(d.join("g.csv")).unwrap();
    let groups: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).skip(1).map(|l| l.rsplit(' ').next().unwrap()).collect();
    assert_eq!(groups, ["1", "2", "1", "2", "1", "2"]);
    // Without a number of groups the one with the clearest silhouette is taken.
    let (code, o, e) = entropy(&d, &["cluster", &f, "--on", "x,y"]);
    assert!(code == 0 && o.contains("2 groups of 6 rows"), "{code} {o}{e}");
    // Sixty rows without groups: the clearest silhouette is 0.4104, and evenly spread rows reach 0.4965 (both in python3).
    let body: String = (0..60).map(|i| format!("{},{}\n", i * 37 % 60, i * i * 7 % 61)).collect();
    let f = put(&d, "noise.csv", &format!("x,y\n{body}"));
    let (code, o, _) = entropy(&d, &["cluster", &f, "--on", "x,y"]);
    assert!(code == 5 && o.contains("silhouette 0.41") && o.contains("Not checked: whether there are groups at all"), "{code} {o}");
    let f = put(&d, "same.csv", "x,y\n0,0\n1,1\n0,0\n1,1\n0,0\n");
    let (code, o, _) = entropy(&d, &["cluster", &f, "--on", "x,y", "--k", "2"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}

/// 24 rows made as 50 + t / 2 + (3, -1, -4, 2) and a small scatter. The normal equations with numpy, t by Simpson's rule.
#[test]
fn row_80_trend_season_and_forecast() {
    let d = folder("r80");
    let y = "53.3,49.3,47.1,53.1,55.2,51.8,48.7,55.6,56.8,53.9,50.9,57.2,59.2,55.6,53.3,59.3,60.6,57.7,55.1,61.8,62.9,59.2,57.2,63.4";
    let f = put(&d, "s.csv", &format!("sales\n{}\n", y.replace(',', "\n")));
    let (code, o, e) = entropy(&d, &["forecast", &f, "sales", "--season", "4", "--ahead", "4", "--svg", "f.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "trend:"), 0.4996429, 1e-6, "trend");
    near(after(line(&o, "trend:"), "std error "), 0.00794480, 1e-6, "se");
    for (place, level) in [(1, 2.991131), (2, -0.925179), (3, -3.958155), (4, 1.892202)] {
        near(field(&o, &format!("season, place {place}:")), level, 1e-5, "season");
    }
    near(after(&o, "as a whole: F = "), 820.3775, 1e-2, "F");
    near(field(&o, "residuals one row apart: r ="), -0.3675285, 1e-5, "r");
    for (row, at, low, high) in [(25, 64.995, 64.350403, 65.639597), (28, 65.395, 64.750403, 66.039597)] {
        let l = format!("row {row}:");
        near(field(&o, &l), at, 1e-4, "forecast");
        near(after(line(&o, &l), ", "), low, 1e-4, "low");
        near(after(line(&o, &l), " to "), high, 1e-4, "high");
    }
    assert!(std::fs::read_to_string(d.join("f.svg")).unwrap().contains("<polyline"));
    // The season grows with every round, so its residuals come back four rows later (r = 0.496, limit 0.400; one row apart -0.138).
    let y = "53.3,49.3,47.1,53.1,58.2,51,44.7,57.4,63.4,51,43.2,61.6,67.8,52.8,40.6,66,72.9,53.2,39.4,69.7,77.5,54.6,37.3,73.3";
    let f = put(&d, "grows.csv", &format!("v\n{}\n", y.replace(',', "\n")));
    let (code, o, _) = entropy(&d, &["forecast", &f, "v", "--season", "4", "--ahead", "4"]);
    assert!(code == 5 && o.contains("come back after a season") && !o.contains("Forecast,"), "{code} {o}");
    // A curve that a straight trend does not follow gives no forecast, and neither does a missing row.
    let body: String = (0..30).map(|t| format!("{}\n", t * t)).collect();
    let f = put(&d, "bent.csv", &format!("v\n{body}"));
    let (code, o, _) = entropy(&d, &["forecast", &f, "v", "--season", "1", "--ahead", "3"]);
    assert!(code == 5 && o.contains("follow one another") && !o.contains("Forecast,"), "{code} {o}");
    let body: String = (0..30).filter(|t| *t != 12).map(|t| format!("{t},{}\n", t * 7 % 10)).collect();
    let f = put(&d, "gap.csv", &format!("t,v\n{body}"));
    let (code, o, _) = entropy(&d, &["forecast", &f, "v", "--season", "1", "--ahead", "3", "--time", "t"]);
    assert!(code == 5 && o.contains("a row is missing"), "{code} {o}");
}

/// Two groups on the same axes, 1 to 2 and 1 to 4. A chart is 190 wide and 140 high, the first at 60, 50 and the second at 300, 50:
/// so (2, 2) of the first stands at 250 and 50 + 140 * 2 / 3 = 143.3.
#[test]
fn row_44_one_chart_for_each_group_with_the_same_axes() {
    let d = folder("r44");
    let f = put(&d, "g.csv", "m,x,y\na,1,1\na,2,2\nb,1,3\nb,2,4\n");
    let (code, o, e) = entropy(&d, &["multiples", &f, "x", "y", "--by", "m", "--svg", "p.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    let svg = std::fs::read_to_string(d.join("p.svg")).unwrap();
    assert_eq!(svg.matches("<circle").count(), 4, "{svg}");
    for at in ["cx=\"60.0\" cy=\"190.0\"", "cx=\"250.0\" cy=\"143.3\"", "cx=\"300.0\" cy=\"96.7\"", "cx=\"490.0\" cy=\"50.0\""] {
        assert!(svg.contains(at), "{at}: {svg}");
    }
    assert!(svg.contains("a (n = 2)") && svg.contains("b (n = 2)") && o.contains("2 charts with the same axes, 4 points."), "{o}{svg}");
    let (code, o, e) = entropy(&d, &["multiples", &f, "y", "--by", "m", "--line", "--svg", "l.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(std::fs::read_to_string(d.join("l.svg")).unwrap().matches("<polyline").count(), 2);
    // A row without a number is said, and a picture that is there is not written over.
    let g = put(&d, "h.csv", "m,x,y\na,1,1\na,2,\nb,1,3\nb,2,4\n");
    let (code, o, _) = entropy(&d, &["multiples", &g, "x", "y", "--by", "m", "--svg", "q.svg"]);
    assert!(code == 5 && o.contains("1 row has no group or no number"), "{code} {o}");
    assert_eq!(entropy(&d, &["multiples", &f, "x", "y", "--by", "m", "--svg", "p.svg"]).0, 2);
}

/// x = 1 to 5, y = 2, 4, 5, 4, 5 (r = 6 / sqrt(60) = 0.7746) and z = 6 - x, which has r = -1 with x and -0.7746 with y.
#[test]
fn row_43_scatter_matrix_and_heat_map() {
    let d = folder("r43");
    let f = put(&d, "m.csv", "x,y,z\n1,2,5\n2,4,4\n3,5,3\n4,4,2\n5,5,1\n");
    let (code, o, e) = entropy(&d, &["matrix", &f, "--on", "x,y,z", "--svg", "m.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("x and y: r = 0.7746") && o.contains("x and z: r = -1.0000") && o.contains("y and z: r = -0.7746"), "{o}");
    let svg = std::fs::read_to_string(d.join("m.svg")).unwrap();
    // Five points in each of the six pictures off the diagonal; full blue three times on it, and full red twice.
    assert_eq!(svg.matches("<circle").count(), 30, "{svg}");
    assert_eq!((svg.matches("#2864c8").count(), svg.matches("#c83c28").count()), (3, 2), "{svg}");
    assert_eq!((svg.matches(">0.775<").count(), svg.matches(">-1.000<").count(), svg.matches(">-0.775<").count()), (2, 2, 2), "{svg}");
    // A column that does not vary has no correlation, and a blank is said.
    let f = put(&d, "n.csv", "x,y,z\n1,2,7\n2,4,7\n3,5,7\n4,,7\n5,5,7\n");
    let (code, o, _) = entropy(&d, &["matrix", &f, "--on", "x,y,z", "--svg", "n.svg"]);
    assert!(code == 5 && o.contains("z does not vary") && o.contains("1 row has no number"), "{code} {o}");
}
