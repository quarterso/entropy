//! Rows 103, 76, 110, 115, 45, 116, 118, 91, 93 and 94. Each test starts at a file and runs the command a person runs. The expected
//! numbers were worked out by hand where the comment shows how, and else apart from Entropy with python3.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The line of the output that begins with `label`.
#[allow(dead_code)]
fn line<'a>(o: &'a str, label: &str) -> &'a str {
    o.lines().map(str::trim_start).find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no line {label:?} in:\n{o}"))
}

/// Fifty values 10 + x / 10 with x = -2, -1, 0, 1, 2 for 4, 12, 18, 12 and 4 of them, in a mixed order: the squares of x add up to 56,
/// so the standard deviation is sqrt(56 / 49) / 10 = 0.1069045, and Cm = 1.2 / 0.641427 = 1.870829 in 9.4 to 10.6. B is A moved by
/// 0.1: Cmk = 0.5 / 0.3207135 = 1.559024. The two together reach from 9.679287 to 10.420713, so Cm = 1.2 / 0.741427 = 1.618501.
#[test]
fn row_103_machine_performance_of_one_and_of_several_states() {
    let d = folder("r103");
    let steps: Vec<f64> = [(-2., 4), (-1., 12), (0., 18), (1., 12), (2., 4)].iter().flat_map(|(x, n)| vec![*x; *n]).collect();
    let mixed: Vec<f64> = (0..50).map(|i| 10. + 0.1 * steps[i * 23 % 50]).collect();
    let one = |v: &[f64]| v.iter().map(|x| format!("{x:.1}\n")).collect::<String>();
    let f = put(&d, "a.csv", &format!("mm\n{}", one(&mixed)));
    let (code, o, e) = entropy(&d, &["machine", &f, "mm", "--least", "9.4", "--most", "10.6"]);
    assert_eq!(code, 0, "{o}{e}");
    let l = line(&o, "all values");
    near(after(l, "standard deviation "), 0.1069045, 1e-6, "sd");
    near(after(l, "Cm = "), 1.870829, 1e-5, "Cm");
    near(after(l, "Cmk = "), 1.870829, 1e-5, "Cmk");
    near(after(l, "(at least "), 1.550456, 1e-5, "bound");
    assert!(o.contains("PASS: the smallest Cmk"), "{o}");
    // Only one limit: no Cm.
    let (code, o, _) = entropy(&d, &["machine", &f, "mm", "--most", "10.6"]);
    assert!(code == 0 && !o.contains("Cm = "), "{code} {o}");
    let both: String = mixed.iter().map(|x| format!("A,{x:.1}\nB,{:.1}\n", x + 0.1)).collect();
    let f = put(&d, "ab.csv", &format!("spindle,mm\n{both}"));
    let ask: [&str; 9] = ["machine", &f, "mm", "--least", "9.4", "--most", "10.6", "--by", "spindle"];
    let (code, o, e) = entropy(&d, &ask);
    assert_eq!(code, 1, "{o}{e}");
    near(after(line(&o, "spindle A"), "Cmk = "), 1.870829, 1e-5, "A");
    near(after(line(&o, "spindle B"), "Cmk = "), 1.559024, 1e-5, "B");
    near(after(&o, "Cm of the machine = "), 1.618501, 1e-5, "machine");
    assert!(o.contains("FAIL: Cmk is below 1.67 for spindle B."), "{o}");
    let (code, o, e) = entropy(&d, &[&ask[..], &["--required", "1.5"]].concat());
    assert!(code == 0 && o.contains("PASS: the smallest Cmk is 1.559024 (spindle B)"), "{code} {o}{e}");
    // The same values sorted are a drift, and 49 are too few. Neither is passed.
    let sorted: Vec<f64> = steps.iter().map(|x| 10. + 0.1 * x).collect();
    for (name, v, why) in [("drift.csv", &sorted[..], "drift or jump"), ("few.csv", &mixed[..49], "49 values")] {
        let f = put(&d, name, &format!("mm\n{}", one(v)));
        let (code, o, e) = entropy(&d, &["machine", &f, "mm", "--least", "9.4", "--most", "10.6"]);
        assert!(code == 5 && o.contains(why) && !o.contains("PASS"), "{name}: {code} {o}{e}");
    }
}

/// Three columns of -1 and 1 in all 8 ways, and y = 10 + 3 a + 2 b + 0.5 a b c. The columns are at right angles, so a takes 8 * 9 = 72
/// off the sum of squares and b 32, c nothing, and 8 * 0.25 = 2 is left of 106. For a and b: R2 = 104 / 106, adjusted
/// 1 - (2 / 5) / (106 / 7), each row pulls 3 / 8 so PRESS = 2 / (5 / 8)^2 = 5.12, Cp = 2 / (2 / 4) - 8 + 6 = 2, BIC = 8 ln(1 / 4) + 3 ln 8.
#[test]
fn row_76_best_subsets_by_hand() {
    let d = folder("r76");
    let table = |third: &dyn Fn(f64, f64, f64) -> f64| {
        let mut t = String::from("a,b,c,y\n");
        for i in 0..8 {
            let at = |k: i32| if i >> k & 1 == 1 { 1. } else { -1. };
            let (a, b, c) = (at(0), at(1), at(2));
            t += &format!("{a},{b},{},{}\n", third(a, b, c), 10. + 3. * a + 2. * b + 0.5 * a * b * c);
        }
        t
    };
    let f = put(&d, "f.csv", &table(&|_, _, c| c));
    let (code, o, e) = entropy(&d, &["subsets", &f, "y", "--on", "a,b,c"]);
    assert_eq!(code, 0, "{o}{e}");
    let l = line(&o, "2: a, b:");
    near(after(l, "R2 "), 104. / 106., 1e-5, "R2");
    near(after(l, "adjusted "), 0.973585, 1e-5, "adjusted");
    near(after(l, "predicted "), 1. - 5.12 / 106., 1e-5, "predicted");
    near(after(l, "Cp "), 2., 1e-5, "Cp");
    near(after(l, "BIC "), -4.852030, 1e-5, "BIC");
    near(after(line(&o, "1: a:"), "R2 "), 72. / 106., 1e-5, "one column");
    near(after(line(&o, "0: no column"), "R2 "), 0., 1e-9, "the mean");
    // All three have a BIC higher by ln 8 = 2.08, so they are not as good.
    assert!(o.contains("8 models") && o.contains("Lowest BIC: a, b\n") && !o.contains("As good within"), "{o}");
    // A column that is the sum of two others cannot be told from them.
    let f = put(&d, "sum.csv", &table(&|a, b, _| a + b));
    let (code, o, e) = entropy(&d, &["subsets", &f, "y", "--on", "a,b,c"]);
    assert!(code == 5 && o.contains("Not checked: c is a sum"), "{code} {o}{e}");
}

/// Two parts, operators, gauges and readings: 100 +- 10 +- 2 +- 1 +- 0.5. The mean squares are 1600, 64 and 16, every interaction 0, and
/// the error 16 * 0.25 / 8 = 0.5. So the variances are 1600 / 8 = 200, 64 / 8 = 8, 16 / 8 = 2 and 0.5, and that of all three
/// together (0 - 0.5) / 2 = -0.25, which is cut. The gauge has 10.5 of 210.5: 4.99 % of the variance, 22.33 % of the study.
#[test]
fn row_110_expanded_study_by_hand() {
    let d = folder("r110");
    let mut t = String::from("part,who,gauge,mm\n");
    let side = |on: i32| f64::from(2 * on - 1);
    for i in 0..16 {
        let (p, o, g, r) = (i & 1, i >> 1 & 1, i >> 2 & 1, i >> 3 & 1);
        t += &format!("P{p},O{o},G{g},{}\n", 100. + 10. * side(p) + 2. * side(o) + side(g) + 0.5 * side(r));
    }
    let f = put(&d, "x.csv", &t);
    let ask = ["grrx", f.as_str(), "--value", "mm", "--part", "part", "--by", "who,gauge"];
    let (code, o, e) = entropy(&d, &ask);
    assert_eq!(code, 5, "{o}{e}");
    for (label, v) in [("part:", 200.), ("who:", 8.), ("gauge:", 2.), ("Repeatability:", 0.5), ("Gauge R&R: ", 10.5)] {
        near(after(line(&o, label), "variance "), v, 1e-5, label);
    }
    near(after(line(&o, "part x who x gauge:"), "variance "), 0., 1e-9, "all three");
    near(after(&o, "part x who x gauge came out negative ("), -0.25, 1e-5, "cut");
    near(after(line(&o, "Gauge R&R: "), "share "), 4.99, 0.0051, "share");
    near(after(line(&o, "Parts: "), "share "), 95.01, 0.0051, "parts");
    assert!(o.contains("add up): 22.33 %") && o.contains("Not a PASS") && o.contains("First Class"), "{o}");
    // Six sigmas of the gauge are 19.442, which is 97.21 % of a tolerance of 20.
    let (code, o, _) = entropy(&d, &[&ask[..], &["--tolerance", "20"]].concat());
    assert!(code == 1 && o.contains("tolerance: 97.21 %") && o.contains("FAIL"), "{code} {o}");
    // One reading short.
    let f = put(&d, "short.csv", &(t.lines().take(16).collect::<Vec<_>>().join("\n") + "\n"));
    let (code, o, _) = entropy(&d, &["grrx", &f, "--value", "mm", "--part", "part", "--by", "who,gauge"]);
    assert!(code == 5 && o.contains("not balanced"), "{code} {o}");
}

/// Five parts, two operators, two gauges, two readings, with interactions. The variances were found apart in python3 by solving the
/// equations of the expected mean squares.
#[test]
fn row_110_expanded_study_that_passes() {
    let d = folder("r110p");
    let mut t = String::from("part,who,gauge,mm\n");
    for i in 0..40 {
        let (r, g, o, p) = (i & 1, i >> 1 & 1, i >> 2 & 1, i >> 3);
        let mix = p * (o + 1) * (2 * g + 1) % 3 - 1;
        t += &format!("P{p},O{o},G{g},{:.3}\n", 50. + 10. * f64::from(p) + 0.2 * f64::from(o) + 0.1 * f64::from(g) + 0.3 * f64::from(mix) + 0.1 * f64::from(2 * r - 1));
    }
    let f = put(&d, "p.csv", &t);
    let (code, o, e) = entropy(&d, &["grrx", &f, "--value", "mm", "--part", "part", "--by", "who,gauge"]);
    assert_eq!(code, 0, "{o}{e}");
    for (label, v) in [("part:", 251.125), ("who:", 0.026), ("gauge:", 0.0095), ("part x gauge:", 0.0225), ("part x who x gauge:", 0.00575), ("Repeatability:", 0.02), ("Gauge R&R: ", 0.08375)] {
        near(after(line(&o, label), "variance "), v, 1e-5, label);
    }
    assert!(o.contains("PASS. 1.83 % is under 10 %."), "{o}");
}

/// Every reading written down twice. The total less the sum of squares of the cells is then 3e-12 of rounding and not 0, which
/// looked like a very good gauge.
#[test]
fn row_110_copied_readings_never_pass() {
    let d = folder("r110c");
    let mut t = String::from("part,who,gauge,mm\n");
    for i in 0..40 {
        let (p, o, g) = (i % 5, i / 5 % 2, i / 10 % 2);
        t += &format!("P{p},O{o},G{g},{:.2}\n", 10.03 + 10. * f64::from(p) + 0.13 * f64::from(o) + 0.07 * f64::from(g));
    }
    let f = put(&d, "c.csv", &t);
    let (code, o, e) = entropy(&d, &["grrx", &f, "--value", "mm", "--part", "part", "--by", "who,gauge"]);
    assert!(code == 5 && o.contains("repeated readings are identical") && !o.contains("PASS"), "{code} {o}{e}");
}

/// Each of two operators has five parts of their own at -4, -2, 0, 2 and 4 about 50, read twice at +- 0.1. The error is 0.02. Inside the operators the
/// sum of squares is 2 * 80 = 160 on 8 degrees of freedom, so the parts have (20 - 0.02) / 2 = 9.99. The operators do not differ:
/// (0 - 20) / 10 = -2 is cut. The gauge has 0.02 of 10.01: 4.47 % of the study. Ten more for the second operator
/// give a mean square of 500, and (500 - 20) / 10 = 48.
#[test]
fn row_110_nested_study_by_hand() {
    let d = folder("r110n");
    let table = |more: i32, same: bool| {
        let mut t = String::from("part,who,mm\n");
        for o in 0..2 {
            for p in 0..5 {
                for r in 0..2 {
                    t += &format!("{},{},{:.1}\n", if same { format!("p{p}") } else { format!("p{o}{p}") }, ["ann", "bob"][o as usize], f64::from(46 + 2 * p + o * more) + 0.1 * f64::from(2 * r - 1));
                }
            }
        }
        t
    };
    let run = |name: &str, t: String| {
        let f = put(&d, name, &t);
        entropy(&d, &["grrx", &f, "--value", "mm", "--part", "part", "--by", "who", "--nested"])
    };
    let (code, o, e) = run("n.csv", table(0, false));
    assert_eq!(code, 0, "{o}{e}");
    near(after(line(&o, "part inside who:"), "variance "), 9.99, 1e-5, "parts");
    near(after(line(&o, "Repeatability:"), "variance "), 0.02, 1e-5, "error");
    near(after(&o, "variance of who came out negative ("), -2., 1e-5, "operators");
    assert!(o.contains("PASS. 4.47 % is under 10 %."), "{o}");
    let (code, o, e) = run("m.csv", table(10, false));
    assert_eq!(code, 1, "{o}{e}");
    near(after(line(&o, "who:"), "variance "), 48., 1e-5, "operators");
    // The same names under both operators: nobody can say whether these are the same parts.
    let (code, o, _) = run("s.csv", table(0, true));
    assert!(code == 5 && o.contains("stands under two of who"), "{code} {o}");
}

/// Parts at 46, 48, 50, 52 and 54, read twice at +- s by two operators, the second 0.5 higher. With s = 0.1 the squares inside the cells add up to 0.2 on
/// 10 degrees of freedom, and the interaction is 0 on 4, so the error is 0.2 / 14 = 0.0142857. The parts have a mean square of
/// 160 / 4 = 40 and a variance of (40 - 0.0142857) / 4 = 9.996429, the operators (1.25 - 0.0142857) / 10 = 0.1235714.
/// F with 4 and 14 degrees of freedom has a closed tail, x^7 (1 + 7 (1 - x)) with x = 14 / (14 + 4 F): 3.891914 and 0.115157 at
/// 2.5 and 97.5 %, which gives the interval.
#[test]
fn row_115_evaluating_the_measurement_process() {
    let d = folder("r115");
    let table = |s: f64, wild: f64| {
        let mut t = String::from("part,who,mm\n");
        for i in 0..20 {
            let (r, o, p) = (i & 1, i >> 1 & 1, i >> 2);
            let more = if i == 7 { wild } else { 0. };
            t += &format!("P{p},O{o},{:.2}\n", 46. + 2. * f64::from(p) + 0.5 * f64::from(o) + s * f64::from(2 * r - 1) + more);
        }
        t
    };
    let run = |name: &str, t: String, more: &[&str]| {
        let f = put(&d, name, &t);
        entropy(&d, &[&["emp", f.as_str(), "--value", "mm", "--part", "part", "--operator", "who"][..], more].concat())
    };
    let (code, o, e) = run("good.csv", table(0.1, 0.), &["--increment", "0.1", "--tolerance", "6"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "test-retest error "), 0.1195229, 1e-6, "error");
    near(after(&o, "probable error "), 0.0806170, 1e-6, "probable error");
    near(after(&o, "Intraclass correlation "), 0.998573, 6e-5, "rho");
    near(after(&o, "(95 % interval "), 0.994463, 6e-5, "low");
    near(after(&o, "with the operators' bias "), 0.986397, 6e-5, "with bias");
    // 6 / (6 * 0.1195229) * sqrt(0.2)
    near(after(&o, "First Class up to a Cp of "), 3.741657, 1e-5, "Cp80");
    assert!(o.contains("First Class monitor") && o.contains("O0 50, O1 50.5") && o.contains("they read differently"), "{o}");
    // Without --increment the step is the smallest difference between two readings, 0.2, which is more than two probable errors.
    let (code, o, _) = run("step.csv", table(0.1, 0.), &[]);
    assert!(code == 5 && o.contains("the step is 0.2 ") && o.contains("larger than twice"), "{code} {o}");
    // Readings at +- 2: the error is 80 / 14 = 5.714286 and rho 0.6, but five parts leave it anywhere from 0.166 to 0.937.
    let (code, o, _) = run("weak.csv", table(2., 0.), &[]);
    near(after(&o, "Intraclass correlation "), 0.6, 1e-9, "rho");
    near(after(&o, "(95 % interval "), 0.166424, 6e-5, "low");
    assert!(code == 5 && o.contains("Second Class monitor") && o.contains("not settled: the interval reaches from Fourth Class to First Class"), "{code} {o}");
    // The second operator reads 1 more on one part and 1 less on the next: no one number, and no interval for it.
    let mut t = String::from("part,who,mm\n");
    for i in 0..20 {
        let (r, o, p) = (i & 1, i >> 1 & 1, i >> 2);
        t += &format!("P{p},O{o},{:.1}\n", 46. + 2. * f64::from(p) + f64::from(o * (2 * (p & 1) - 1)) + 0.1 * f64::from(2 * r - 1));
    }
    let (code, o, _) = run("mixed.csv", t, &["--increment", "0.1"]);
    assert!(code == 5 && o.contains("(no interval, as the operators differ") && !o.contains("95 % interval") && o.contains("do not differ by the same amount"), "{code} {o}");
    // One reading that is 3 off: its range is 3.2, and the limit 3.267 times the mean (9 * 0.2 + 3.2) / 10 = 0.5.
    let (code, o, _) = run("wild.csv", table(0.1, 3.), &["--increment", "0.1"]);
    assert!(code == 5 && o.contains("the range of part P1 by O1 is 3.2, above the limit"), "{code} {o}");
}

/// Twenty readings of 10 +- 0.1, five times (+, +, -, -): the mean is 10, the standard deviation 0.1 sqrt(20 / 19) = 0.1025978 and the
/// limits 9.692207 and 10.307793. Then 10.1, 9.9 and 10.35: the last is outside, and the EWMA (10.02, 9.996, 10.0668 with a
/// limit of 10.0881) is not. Eight readings of 10.15 are each inside, and the EWMA 10 + 0.15 (1 - 0.8^n) passes its limit
/// 10 + 0.1025978 sqrt(1 - 0.8^(2n)) at the fifth: 10.1008 over 10.0969.
#[test]
fn row_116_the_record_of_a_check_standard_and_its_chart() {
    let d = folder("r116");
    let put_all = |name: &str, v: &[f64]| {
        let rows: String = v.iter().enumerate().map(|(i, x)| format!("2026-{:02}-{:02},block,{x:.2},ann\n", 1 + i / 28, 1 + i % 28)).collect();
        put(&d, name, &format!("at,standard,value,by\n{rows}"))
    };
    let base: Vec<f64> = (0..20).map(|i| if i % 4 < 2 { 10.1 } else { 9.9 }).collect();
    let with = |more: &[f64]| [&base[..], more].concat();
    let f = put_all("jump.csv", &with(&[10.1, 9.9]));
    let (code, o, e) = entropy(&d, &["checkstd", &f, "--baseline", "20"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(&o, "standard deviation "), 0.1025978, 1e-6, "sd");
    near(after(&o, "limits "), 9.692207, 1e-5, "low");
    assert!(o.contains("In control: 2 readings"), "{o}");
    // The next reading goes into the record, and out of control.
    let (code, o, e) = entropy(&d, &["checkstd", &f, "--add", "10.35", "--standard", "block", "--at", "2026-02-01", "--by", "bob"]);
    assert!(code == 0 && o.contains("reading 23"), "{code} {o}{e}");
    assert!(std::fs::read_to_string(&f).unwrap().ends_with("\n2026-02-01,block,10.35,bob\n"));
    let (code, o, _) = entropy(&d, &["checkstd", &f, "--baseline", "20", "--svg", "c.svg"]);
    assert!(code == 1 && o.contains("outside: reading 23 (2026-02-01), 10.35") && !o.contains("drift:"), "{code} {o}");
    assert_eq!(std::fs::read_to_string(d.join("c.svg")).unwrap().matches("<circle").count(), 23);
    // Earlier than the last one, without a name, or on a day that may be two: refused, and the record stays as it is.
    let kept = std::fs::read_to_string(&f).unwrap();
    for more in [["--at", "2026-01-31", "--by", "bob"], ["--at", "2026-02-02", "--by", " "], ["--at", "03/04/2026", "--by", "bob"]] {
        let (code, o, _) = entropy(&d, &[&["checkstd", f.as_str(), "--add", "10", "--standard", "block"][..], &more].concat());
        assert_eq!(code, 2, "{more:?} {o}");
    }
    assert_eq!(std::fs::read_to_string(&f).unwrap(), kept);
    let f = put_all("drift.csv", &with(&[10.15; 8]));
    let (code, o, _) = entropy(&d, &["checkstd", &f, "--baseline", "20"]);
    assert!(code == 1 && !o.contains("outside: ") && o.contains("outside from reading 25 "), "{code} {o}");
    near(after(line(&o, "drift:"), "), at "), 10.100848, 1e-5, "ewma");
    // A baseline that climbs is no baseline, and one without a reading after it judges nothing.
    let climb: Vec<f64> = (0..22).map(|i| 10. + 0.01 * f64::from(i)).collect();
    for (name, v) in [("climb.csv", climb), ("none.csv", base.clone())] {
        let f = put_all(name, &v);
        let (code, o, _) = entropy(&d, &["checkstd", &f, "--baseline", "20"]);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}");
    }
    // The first reading begins a record.
    let (code, o, e) = entropy(&d, &["checkstd", "new.csv", "--add", "5.012", "--standard", "ring", "--at", "2026-01-05", "--by", "ann"]);
    assert!(code == 0, "{o}{e}");
    assert_eq!(std::fs::read_to_string(d.join("new.csv")).unwrap(), "at,standard,value,by\n2026-01-05,ring,5.012,ann\n");
}

/// On 24 December 2026: six months from 31 August 2025 are 28 February 2026, 299 days ago; 90 days from 1 October 2026 are 30 December, in 6 days; a year from 2 November 2026 is 2 November 2027, in 313 days.
#[test]
fn row_118_what_is_due_for_calibration() {
    let d = folder("r118");
    let f = put(&d, "reg.csv", "gauge,last,every\nmicrometer 1,2026-11-02,1 year\ncaliper,2025-08-31,6 months\nring,2026-10-01,90 days\n");
    let (code, o, e) = entropy(&d, &["caldue", &f, "--on", "2026-12-24"]);
    assert_eq!(code, 1, "{o}{e}");
    let rows: Vec<&str> = o.lines().skip(1).collect();
    assert_eq!(rows, ["  2026-02-28: caliper, OVERDUE by 299 days (last 2025-08-31)", "  2026-12-30: ring, due in 6 days (last 2026-10-01)", "  2027-11-02: micrometer 1, good for 313 days (last 2026-11-02)"], "{o}");
    assert!(o.contains("3 gauges, 1 overdue, 1 due in the next 30 days."), "{o}");
    // The day itself is still good, and the unit may stand in the name. The leap day of 2024 plus 12 months is 28 February 2025.
    let f = put(&d, "unit.csv", "gauge,last,every (months)\na,2024-02-29,12\n");
    let (code, o, _) = entropy(&d, &["caldue", &f, "--on", "2025-02-28"]);
    assert!(code == 0 && o.contains("2025-02-28: a, due in 0 days"), "{code} {o}");
    let (code, o, _) = entropy(&d, &["caldue", &f, "--on", "2025-03-01"]);
    assert!(code == 1 && o.contains("OVERDUE by 1 day (last 2024-02-29)"), "{code} {o}");
    // A gauge without any calibration is overdue. What cannot be read is never good.
    let f = put(&d, "never.csv", "gauge,last,every\na,,1 year\n");
    let (code, o, _) = entropy(&d, &["caldue", &f, "--on", "2025-03-01"]);
    assert!(code == 1 && o.contains("NEVER CALIBRATED: a"), "{code} {o}");
    for row in ["a,2025-01-01,12", "a,03/04/2025,1 year", "a,2025-04-01,1 year", "a,2025-01-01,1 year\na,2024-01-01,1 year"] {
        let f = put(&d, "odd.csv", &format!("gauge,last,every\n{row}\n"));
        let (code, o, _) = entropy(&d, &["caldue", &f, "--on", "2025-03-01"]);
        assert!(code == 5 && o.contains("Not checked"), "{row}: {code} {o}");
    }
}

/// The gauge reads 0.05 too much, so a part read as 10.02 may be 9.97. Limits 10 to 10.1: p2 was accepted and may be below, p3 was rejected at
/// 10.12 and may be 10.07, p1 stays good at both ends and p4 stays bad. p5 was read before the last good day, p6 by another gauge.
#[test]
fn row_118_what_a_gauge_out_of_tolerance_touched() {
    let d = folder("r118i");
    let head = "gauge,at,part,value,least,most\n";
    let body = "m1,2026-03-01,p1,10.08,10,10.1\nm1,2026-03-02,p2,10.02,10,10.1\nm1,2026-03-03,p3,10.12,10,10.1\nm1,2026-03-04 14:30,p4,10.30,10,10.1\nm1,2026-02-01,p5,10.02,10,10.1\nm2,2026-03-02,p6,10.02,10,10.1\n";
    let ask = |f: &str, gauge: &str, error: &str| entropy(&d, &["calimpact", f, "--gauge", gauge, "--good", "2026-03-01", "--found", "2026-03-04", "--error", error]);
    let f = put(&d, "log.csv", &format!("{head}{body}"));
    let (code, o, e) = ask(&f, "m1", "0.05");
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("4 readings between") && o.contains("outside the limits (1)") && o.contains("have been good (1)"), "{o}");
    assert!(o.contains("  row 2, part p2 (2026-03-02): read 10.02, may be 9.97, limits 10 to 10.1") && o.contains("part p3 (2026-03-03): read 10.12, may be 10.07"), "{o}");
    assert!(!o.contains("p1") && !o.contains("p4") && !o.contains("p5") && !o.contains("p6"), "{o}");
    // With an error of 0.01 p2 becomes 10.01, and p3 10.11: nothing changes.
    let (code, o, _) = ask(&f, "m1", "0.01");
    assert!(code == 0 && o.contains("No accepted part changes"), "{code} {o}");
    let (code, o, _) = ask(&f, "m9", "0.05");
    assert!(code == 5 && o.contains("no reading by m9"), "{code} {o}");
    // The same gauge written another way is no clean answer.
    let f = put(&d, "case.csv", &format!("{head}m1,2026-03-01,p1,10.08,10,10.1\nM-1,2026-03-02,p2,10.02,10,10.1\n"));
    let (code, o, _) = ask(&f, "m1", "0.05");
    assert!(code == 5 && o.contains("row 2 was read by M-1, which may be m1") && !o.contains("No accepted part changes"), "{code} {o}");
    let f = put(&d, "gap.csv", &format!("{head}m1,2026-03-01,p1,,10,10.1\nm1,2026-03-02,p2,10.06,10,10.1\n"));
    let (code, o, _) = ask(&f, "m1", "0.05");
    assert!(code == 5 && o.contains("part p1, has no value"), "{code} {o}");
}

/// Two times of two pieces read twice: 9, 11 and 11, 13, then 19, 21 and 21, 23. Inside the pieces the squares add up to 4 * 2 = 8, the means
/// 10, 12, 20, 22 lie 1 from those of their time (2 readings each: 8), and the times 5 from 16 (4 readings each: 200). Of 216 that
/// is 3.7, 3.7 and 92.6 %. The picture is 300 high from 9 to 23, so the first line runs from 340 to 40 + 300 * 12 / 14 = 297.1.
#[test]
fn row_45_multi_vari_chart() {
    let d = folder("r45");
    // The piece numbers begin again at each time, and are other pieces.
    let f = put(&d, "m.csv", "piece,hour,mm\n1,8,9\n1,8,11\n2,8,11\n2,8,13\n1,9,19\n1,9,21\n2,9,21\n2,9,23\n");
    let (code, o, e) = entropy(&d, &["multivari", &f, "mm", "--by", "piece,hour", "--svg", "m.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("4 pieces, 8 readings, mean 16."), "{o}");
    near(after(line(&o, "inside one piece:"), "piece:"), 3.7, 1e-9, "inside");
    near(after(line(&o, "between one piece and another in the same hour:"), "hour:"), 3.7, 1e-9, "pieces");
    near(after(line(&o, "between one hour and another:"), "another:"), 92.6, 1e-9, "hours");
    assert!(o.contains("a cause that acts between one hour and another."), "{o}");
    let svg = std::fs::read_to_string(d.join("m.svg")).unwrap();
    assert_eq!((svg.matches("class=\"piece\"").count(), svg.matches("<circle").count(), svg.matches("class=\"join\"").count(), svg.matches("class=\"family\"").count(), svg.matches("class=\"families\"").count()), (4, 4, 2, 2, 1), "{svg}");
    assert!(svg.contains("y1=\"340.0\" x2=\"85.0\" y2=\"297.1\""), "{svg}");
    // Three families: the same numbers under one machine, and again 4 higher under another. The machines lie 2 from the mean of all:
    // 16 * 4 = 64 beside 16, 16 and 400, of 496 together.
    let body: String = [("A", 0), ("B", 4)].iter().flat_map(|(m, more)| [(1, 8, 9), (1, 8, 11), (2, 8, 11), (2, 8, 13), (1, 9, 19), (1, 9, 21), (2, 9, 21), (2, 9, 23)].map(|(p, h, x)| format!("{m},{p},{h},{}\n", x + more))).collect();
    let g = put(&d, "three.csv", &format!("machine,piece,hour,mm\n{body}"));
    let (code, o, e) = entropy(&d, &["multivari", &g, "mm", "--by", "piece,hour,machine", "--svg", "t.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    near(after(line(&o, "between one hour and another in the same machine:"), "machine:"), 80.6, 1e-9, "hours");
    near(after(line(&o, "between one machine and another:"), "another:"), 12.9, 1e-9, "machines");
    // Days stand under the picture as days.
    let f = put(&d, "days.csv", "piece,day,mm\n1,2026-12-01,9\n1,2026-12-01,11\n2,2026-12-01,11\n2,2026-12-01,13\n1,2026-12-02,19\n1,2026-12-02,21\n");
    let (code, o, e) = entropy(&d, &["multivari", &f, "mm", "--by", "piece,day", "--svg", "days.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    let svg = std::fs::read_to_string(d.join("days.svg")).unwrap();
    assert!(svg.contains(">2026-12-01<") && svg.contains(">2026-12-02<") && !svg.contains(">86400<"), "{svg}");
    // One reading of each piece says nothing of the inside, and a blank is said.
    for (name, text) in [("one.csv", "piece,hour,mm\n1,8,9\n2,8,11\n1,9,19\n2,9,21\n"), ("gap.csv", "piece,hour,mm\n1,8,9\n1,8,\n1,8,10\n2,8,11\n2,9,21\n2,9,22\n")] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["multivari", &f, "mm", "--by", "piece,hour", "--svg", &format!("{name}.svg")]);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}{e}");
    }
}

#[test]
fn row_45_cause_and_effect_diagram() {
    let d = folder("r45f");
    let f = put(&d, "c.csv", "category,cause,why\nMachine,worn tool,no change interval\nMachine,loose <chuck>,\nMethod,feed too high,\nPeople,new on shift,\n");
    let (code, o, e) = entropy(&d, &["fishbone", &f, "--effect", "Bore & taper", "--svg", "f.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("3 categories and 4 causes of: Bore & taper."), "{o}");
    let svg = std::fs::read_to_string(d.join("f.svg")).unwrap();
    assert_eq!((svg.matches("class=\"bone\"").count(), svg.matches("class=\"cause\"").count(), svg.matches("class=\"spine\"").count()), (3, 4, 1), "{svg}");
    for words in [">Machine<", ">Method<", ">People<", ">worn tool<", ">because: no change interval<", ">loose &lt;chuck&gt;<", ">feed too high<", ">new on shift<", ">Bore &amp; taper<"] {
        assert_eq!(svg.matches(words).count(), 1, "{words}: {svg}");
    }
    let f = put(&d, "gap.csv", "category,cause\nMachine,worn tool\n,loose chuck\n");
    let (code, o, _) = entropy(&d, &["fishbone", &f, "--effect", "Bore", "--svg", "g.svg"]);
    assert!(code == 5 && o.contains("row 2 has no category"), "{code} {o}");
}

/// Four runs with their settings and results, and a file whose content changes after the first.
fn four_runs(d: &std::path::Path) {
    put(d, "data.csv", "x\n1\n2\n");
    for (more, want) in [
        (&["--name", "base", "--set", "lr=0.1", "--set", "opt=adam", "--result", "loss=0.40", "--file", "data.csv", "--note", "first try"][..], "run 1"),
        (&["--set", "lr=0.01", "--set", "opt=sgd", "--result", "loss=0.25"][..], "run 2"),
        (&["--set", "lr=0.2", "--set", "opt=adam", "--result", "loss=0.05"][..], "run 3"),
        (&["--set", "opt=adam", "--result", "accuracy=0.9"][..], "run 4"),
    ] {
        let (code, o, e) = entropy(d, &[&["track", "runs.jsonl", "--add"][..], more].concat());
        assert!(code == 0 && o.contains(want), "{code} {o}{e}");
    }
}

#[test]
fn row_91_a_record_of_each_run() {
    let d = folder("r91");
    four_runs(&d);
    let (code, o, e) = entropy(&d, &["track", "runs.jsonl"]);
    assert!(code == 0 && o.contains("4 of 4 runs."), "{code} {o}{e}");
    assert!(line(&o, "run 1 (").contains("base: settings lr=0.1, opt=adam; results loss=0.4"), "{o}");
    let (code, o, _) = entropy(&d, &["track", "runs.jsonl", "--files", "1"]);
    assert!(code == 0 && o.contains("note: first try") && o.contains("data.csv: the same as in the run"), "{code} {o}");
    put(&d, "data.csv", "x\n1\n3\n");
    let (code, o, _) = entropy(&d, &["track", "runs.jsonl", "--files", "1"]);
    assert!(code == 1 && o.contains("data.csv: CHANGED since the run"), "{code} {o}");
    assert_eq!(entropy(&d, &["track", "runs.jsonl", "--files", "2"]).0, 5);
    // What is no number, stands twice or is a setting and a result at once is not recorded.
    let kept = std::fs::read_to_string(d.join("runs.jsonl")).unwrap();
    for more in [["--result", "loss=low", "--set", "a=1"], ["--set", "a=1", "--set", "a=2"], ["--set", "a=1", "--result", "a=1"], ["--set", "a=1", "--file", "gone.csv"]] {
        assert_eq!(entropy(&d, &[&["track", "runs.jsonl", "--add"][..], &more].concat()).0, 2, "{more:?}");
    }
    assert_eq!(std::fs::read_to_string(d.join("runs.jsonl")).unwrap(), kept);
    // A record that was cut is not searched and not added to.
    put(&d, "cut.jsonl", &kept[..kept.len() - 9]);
    let (code, o, _) = entropy(&d, &["track", "cut.jsonl", "--add", "--set", "a=1"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}

/// Of losses 0.40, 0.25 and 0.05 two lie under 0.3, and one of these used adam. The fourth run has no loss, which is said.
#[test]
fn row_93_runs_are_searched_by_setting_and_result() {
    let d = folder("r93");
    four_runs(&d);
    let ask = |more: &[&str]| entropy(&d, &[&["track", "runs.jsonl"][..], more].concat());
    let order = |o: &str| o.lines().filter_map(|l| l.strip_prefix("  run ")).map(|l| l[..1].to_string()).collect::<String>();
    let (code, o, e) = ask(&["--where", "loss<0.3", "--sort", "loss", "--to", "found.csv"]);
    assert!(code == 0 && o.contains("2 of 4 runs fit.") && order(&o) == "32" && o.contains("1 more could not"), "{code} {o}{e}");
    let csv = std::fs::read_to_string(d.join("found.csv")).unwrap();
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows[0], "run,at,name,lr,opt,loss,failed", "{csv}");
    assert!(rows.len() == 3 && rows[1].starts_with("3,") && rows[1].ends_with(",,0.2,adam,0.05,"), "{csv}");
    for (more, want) in [
        (&["--where", "loss<0.3", "--where", "opt=adam"][..], "3"),
        (&["--where", "opt!=adam"][..], "2"),
        (&["--where", "lr>=0.1", "--sort", "lr", "--down"][..], "31"),
        (&["--where", "loss=0.25"][..], "2"),
        (&["--where", "lr=1e-2"][..], "2"),
        // The run without a loss stands at the end both ways.
        (&["--sort", "loss"][..], "3214"),
        (&["--sort", "loss", "--down"][..], "1234"),
    ] {
        let (code, o, e) = ask(more);
        assert!(code == 0 && order(&o) == want, "{more:?}: {code} {o}{e}");
    }
    // A name that no run has is a slip, and words are not larger than one another.
    assert_eq!(ask(&["--where", "los<0.3"]).0, 2);
    assert_eq!(ask(&["--where", "opt<adam"]).0, 2);
}

/// (x - 3)^2 + y for x of 1 and 3 and y of 0 and 2: 4, 6, 0 and 2. The program fails for x = 9.
#[cfg(unix)]
#[test]
fn row_94_a_grid_of_settings_runs_into_one_table() {
    let d = folder("r94");
    let sum = "test $1 = 9 && { echo no nine >&2; exit 3; }; echo starting x=$1 now; echo x=$1; echo loss=$((($1-3)*($1-3)+$2))";
    let (code, o, e) = entropy(&d, &["sweep", "runs.jsonl", "x=1,3", "y=0,2", "--name", "grid", "--to", "t.csv", "--", "sh", "-c", sum, "sh", "{x}", "{y}"]);
    assert!(code == 0 && o.contains("4 runs of sh"), "{code} {o}{e}");
    let csv = std::fs::read_to_string(d.join("t.csv")).unwrap();
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows[0], "run,at,name,x,y,loss,failed", "{csv}");
    for (row, end) in rows[1..].iter().zip([",grid,1,0,4,", ",grid,1,2,6,", ",grid,3,0,0,", ",grid,3,2,2,"]) {
        assert!(row.ends_with(end), "{end}: {csv}");
    }
    assert_eq!(rows.len(), 5, "{csv}");
    // The runs are in the record, where the best one is found.
    let (_, o, _) = entropy(&d, &["track", "runs.jsonl", "--where", "loss<1"]);
    assert!(o.contains("1 of 4 runs fit.") && o.contains("run 3 (") && o.contains("x=3, y=0"), "{o}");
    // A run that fails is kept, named and not passed over.
    let (code, o, e) = entropy(&d, &["sweep", "runs.jsonl", "x=1,9", "--", "sh", "-c", sum, "sh", "{x}", "0"]);
    assert!(code == 5 && o.contains("Not checked: 1 runs failed") && o.contains("no nine") && o.contains("run 6 ("), "{code} {o}{e}");
    // A program that prints no result, and a setting that no argument uses.
    let (code, o, _) = entropy(&d, &["sweep", "other.jsonl", "x=1", "--", "echo", "done {x}"]);
    assert!(code == 5 && o.contains("it printed no line NAME=NUMBER"), "{code} {o}");
    assert_eq!(entropy(&d, &["sweep", "third.jsonl", "x=1", "z=2", "--", "echo", "a={x}"]).0, 2);
    assert!(!d.join("third.jsonl").exists());
}
