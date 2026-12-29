//! Answers that are known from somewhere else: closed forms, the certified regression of NIST, and data that were made so that the sums come out
//! in whole numbers. Beside them, changes that must not matter (another unit, a German file, another order of columns, a workbook), and
//! changes that must: a limit just inside and just outside, one bad reading, a missing one, two units.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::capability::{Within, capability_with};
use entropy::groups::of_sheet;
use entropy::quality::{Kind, Side, attribute, tolerance};
use entropy::quality2::linearity;
use entropy::sample_size::{mean_power, need};
use entropy::sheet::Sheet;
use std::f64::consts::{LN_2, PI};

type Rows = Vec<Vec<String>>;

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

fn plain(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.join(",") + "\n").collect()
}

/// The same table as a German program writes it: the columns the other way round, semicolons, commas before the decimals, CR LF.
fn german(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.iter().rev().map(|c| c.replace('.', ",")).collect::<Vec<_>>().join(";") + "\r\n").collect()
}

/// The numbers of one column, as the reader has them.
fn numbers(text: &str, name: &str) -> Vec<f64> {
    let s = Sheet::read(text.as_bytes()).unwrap();
    let at = s.column(name).unwrap().unwrap();
    s.columns[at].numbers().unwrap().to_vec()
}

/// The share of a normal curve below x, for x from 0: a half and the area from 0 to x, in 20 000 slices.
fn below(x: f64) -> f64 {
    let h = x / 20_000.;
    0.5 + (0..20_000).map(|i| (f64::from(i) + 0.5) * h).map(|u| (-u * u / 2.).exp()).sum::<f64>() * h / (2. * PI).sqrt()
}

// ---------- tolerance interval

/// With three values there are 2 degrees of freedom, and chi-square on 2 is an exponential curve: the value that 5 % fall below is
/// -2 ln 0.95 = 0.102587. So Howe's factor for 95 % of the parts at 95 % confidence is 1.959964 * sqrt(2 * (4 / 3) / 0.102587) = 9.9926.
/// 9.98, 10.00 and 10.02 have the mean 10 and the standard deviation 0.02, and the interval is 10 -+ 0.19985.
#[test]
fn a_tolerance_interval_of_three_parts_by_a_closed_form() {
    let k = 1.959964 * (8. / 3. / (-2. * 0.95f64.ln())).sqrt();
    let rows = |a: &str, b: &str, c: &str| vec![row(&["piece", "bore"]), row(&["1", a]), row(&["2", b]), row(&["3", c])];
    let mm = rows("9.98", "10.00", "10.02");
    for v in [numbers(&plain(&mm), "bore"), numbers(&german(&mm), "bore")] {
        let t = tolerance(&v, 0.95, 0.95, Side::Two).unwrap();
        near(t.k, k, 1e-5, "k");
        near(t.low.unwrap(), 10. - 0.02 * k, 1e-6, "low");
        near(t.high.unwrap(), 10. + 0.02 * k, 1e-6, "high");
        // It lies just inside 9.80 to 10.20. The mean and three standard deviations would be 9.94 to 10.06.
        assert!(t.low.unwrap() > 9.80 && t.high.unwrap() < 10.20 && t.low.unwrap() < 9.801, "{t:?}");
    }
    // In micrometres.
    let t = tolerance(&numbers(&plain(&rows("9980", "10000", "10020")), "bore"), 0.95, 0.95, Side::Two).unwrap();
    near(t.low.unwrap(), 10_000. - 20. * k, 1e-3, "low in um");
}

// ---------- regression

/// Longley's table, from the Statistical Reference Datasets of NIST: y and then x1 to x6. The six columns are nearly sums of each other, and
/// many programs lost their digits on them.
const LONGLEY: [&str; 16] = [
    "60323 83.0 234289 2356 1590 107608 1947",
    "61122 88.5 259426 2325 1456 108632 1948",
    "60171 88.2 258054 3682 1616 109773 1949",
    "61187 89.5 284599 3351 1650 110929 1950",
    "63221 96.2 328975 2099 3099 112075 1951",
    "63639 98.1 346999 1932 3594 113270 1952",
    "64989 99.0 365385 1870 3547 115094 1953",
    "63761 100.0 363112 3578 3350 116219 1954",
    "66019 101.2 397469 2904 3048 117388 1955",
    "67857 104.6 419180 2822 2857 118734 1956",
    "68169 108.4 442769 2936 2798 120445 1957",
    "66513 110.8 444546 4681 2637 121950 1958",
    "68655 112.6 482704 3813 2552 123366 1959",
    "69564 114.2 502601 3931 2514 125368 1960",
    "69331 115.7 518173 4806 2572 127852 1961",
    "70551 116.9 554894 4007 2827 130081 1962",
];

/// The certified coefficients and their standard deviations, the residual standard deviation, R squared and F of NIST. The same six
/// coefficients have to come from a German file, and with the columns named in another order.
#[test]
fn a_regression_on_six_columns_gives_the_certified_numbers_of_nist() {
    const CERTIFIED: [(&str, f64, f64); 7] = [
        ("intercept", -3482258.63459582, 890420.383607373),
        ("x1", 15.0618722713733, 84.9149257747669),
        ("x2", -0.0358191792925910, 0.0334910077722432),
        ("x3", -2.02022980381683, 0.488399681651699),
        ("x4", -1.03322686717359, 0.214274163161675),
        ("x5", -0.0511041056535807, 0.226073200069370),
        ("x6", 1829.15146461355, 455.478499142212),
    ];
    let d = folder("big6-longley");
    let mut rows: Rows = vec![row(&["y", "x1", "x2", "x3", "x4", "x5", "x6"])];
    rows.extend(LONGLEY.iter().map(|l| l.split_whitespace().map(String::from).collect::<Vec<String>>()));
    for (name, text, on) in [("plain.csv", plain(&rows), "x1,x2,x3,x4,x5,x6"), ("german.csv", german(&rows), "x6,x5,x4,x3,x2,x1")] {
        let f = put(&d, name, &text);
        let (code, o, e) = entropy(&d, &["regress", &f, "y", "--on", on]);
        assert_eq!(code, 0, "{o}{e}");
        for (column, b, sd) in CERTIFIED {
            let start = format!("{column}: coefficient");
            let line = o.lines().map(str::trim_start).find(|l| l.starts_with(start.as_str())).unwrap_or_else(|| panic!("no {column} in {o}"));
            near(after(line, "coefficient "), b, 1e-6 * b.abs(), column);
            near(after(line, "std error "), sd, 1e-6 * sd, column);
        }
        near(after(&o, "residual standard deviation "), 304.854073561965, 1e-3, "residual sd");
        near(after(&o, "R squared "), 0.995479004577296, 6e-6, "R squared");
        near(field(&o, "F = "), 330.285339234588, 1e-3, "F");
        assert!(o.contains("on 9 degrees of freedom"), "{o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

// ---------- R-bar and S-bar

/// 13 lots, six with the three values m - 0.2, m, m + 0.2 and seven with m - 0.1, m + 0.1, where m is 9.98 and 10.02 in turn.
fn lots() -> Vec<(String, Vec<f64>)> {
    (0..13).map(|i| {
        let m = if i % 2 == 0 { 9.98 } else { 10.02 };
        (format!("L{}", i + 1), if i % 2 == 0 && i < 12 { vec![m - 0.2, m, m + 0.2] } else { vec![m - 0.1, m + 0.1] })
    }).collect()
}

fn lot_rows(lots: &[(String, Vec<f64>)]) -> Rows {
    let mut rows = vec![row(&["lot", "bore (mm)"])];
    rows.extend(lots.iter().flat_map(|(l, v)| v.iter().map(move |x| vec![l.clone(), format!("{x:.2}")])));
    rows
}

/// The range R of n normal values has a mean d2 and a variance d3 squared, both in closed form for two and three values: d2 = 2 / sqrt(pi) and
/// d3^2 = 2 - 4 / pi, and d2 = 3 / sqrt(pi) and d3^2 = 2 + 3 sqrt(3) / pi - 9 / pi. The same for the standard deviation, with c4 = sqrt(2 / pi)
/// and sqrt(pi) / 2, and the variance 1 - c4^2. Each lot tells sigma as R / d2, and lots of two sizes are weighted by one over the variance of
/// that, d2^2 / d3^2. (Burr 1969, and the minimum variance estimate of the SAS and Minitab manuals.)
#[test]
fn r_bar_and_s_bar_of_lots_of_two_sizes_and_a_limit_on_both_sides() {
    // d2 and d3^2, then c4 and 1 - c4^2, for two and for three values.
    let by_range = [(2. / PI.sqrt(), 2. - 4. / PI), (3. / PI.sqrt(), 2. + 3. * 3f64.sqrt() / PI - 9. / PI)];
    let by_sd = [((2. / PI).sqrt(), 1. - 2. / PI), (PI.sqrt() / 2., 1. - PI / 4.)];
    // The ranges are 0.2 and 0.4, the standard deviations 0.1 sqrt(2) and 0.2. Seven lots of two, six of three.
    let mixed = |c: [(f64, f64); 2], two: f64, three: f64| {
        let w = c.map(|(mean, var)| mean * mean / var);
        (7. * w[0] * two / c[0].0 + 6. * w[1] * three / c[1].0) / (7. * w[0] + 6. * w[1])
    };
    let d = folder("big6-bars");
    let lots = lots();
    let rows = lot_rows(&lots);
    let v: Vec<f64> = lots.iter().flat_map(|l| l.1.clone()).collect();
    let groups: Vec<u32> = lots.iter().enumerate().flat_map(|(i, l)| vec![i as u32 + 1; l.1.len()]).collect();
    let mean = v.iter().sum::<f64>() / 32.;
    let f = put(&d, "lots.csv", &plain(&rows));
    let g = put(&d, "german.csv", &german(&rows));
    for (name, how, sigma) in [("rbar", Within::RangeBar, mixed(by_range, 0.2, 0.4)), ("sbar", Within::SdBar, mixed(by_sd, 0.1 * 2f64.sqrt(), 0.2))] {
        let c = capability_with(&v, Some(&groups), Some(9.), None, how).unwrap();
        // The usual tables give d2 and d3 with three decimals.
        near(c.within, sigma, 3e-4 * sigma, name);
        // Cpk is asked to be 1.33, so the lower limit may be 3 * 1.33 sigma under the mean. 1 % further away passes, 1 % nearer fails.
        for (file, part, want) in [(&f, 1.01, 0), (&g, 1.01, 0), (&f, 0.99, 1)] {
            let least = format!("{:.5}", mean - 3. * 1.33 * sigma * part);
            let (code, o, e) = entropy(&d, &["capability", file.as_str(), "bore", "--by", "lot", "--within", name, "--least", &least]);
            assert_eq!(code, want, "{name} {part}: {o}{e}");
        }
    }
    // One reading a millimetre too high, far away from the only limit.
    let mut bad = lots.clone();
    bad[4].1[2] += 1.;
    let f = put(&d, "bad.csv", &plain(&lot_rows(&bad)));
    let (code, o, e) = entropy(&d, &["capability", &f, "bore", "--by", "lot", "--within", "rbar", "--least", "9.1"]);
    assert!(code == 1 || code == 5, "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

// ---------- attribute charts

fn counts(list: &[(usize, u32)]) -> Vec<u32> {
    list.iter().flat_map(|(n, c)| vec![*c; *n]).collect()
}

/// Ten samples of 100 and ten of 400, 500 bad parts in 5000, so the centre is 0.1. sqrt(0.1 * 0.9) = 0.3, so the limits are
/// 0.1 -+ 0.9 / 10 for the small samples (0.01 and 0.19) and 0.1 -+ 0.9 / 20 for the large ones (0.055 and 0.145). In parts: 18 of 100 is
/// inside and 20 outside, 57 of 400 inside and 59 outside, 23 inside and 21 outside. Limits for the average size of 250 (0.157) would let
/// 59 of 400, 0.1475, pass.
#[test]
fn a_p_chart_holds_each_sample_against_the_limits_for_its_own_size() {
    let d = folder("big6-p");
    let even = (vec![(10, 10)], vec![(10, 40)]);
    let table = |small: &[(usize, u32)], large: &[(usize, u32)]| {
        let (a, b) = (counts(small), counts(large));
        assert_eq!((a.len(), b.len(), a.iter().chain(&b).sum::<u32>()), (10, 10, 500));
        let mut rows = vec![row(&["bad", "made"])];
        rows.extend(a.iter().map(|c| vec![c.to_string(), "100".into()]));
        rows.extend(b.iter().map(|c| vec![c.to_string(), "400".into()]));
        rows
    };
    let ask = |rows: &str| {
        let f = put(&d, "p.csv", rows);
        entropy(&d, &["attribute", &f, "--chart", "p", "--count", "bad", "--size", "made"])
    };
    let inside = table(&[(1, 18), (8, 9), (1, 10)], &[(1, 57), (1, 23), (8, 40)]);
    for text in [plain(&inside), german(&inside)] {
        let (code, o, e) = ask(&text);
        assert!(code == 0 && o.contains("No point is outside the limits."), "{code} {o}{e}");
        near(field(&o, "Centre line"), 0.1, 1e-9, "centre");
    }
    for (rows, row, word) in [
        (table(&even.0, &[(1, 59), (8, 38), (1, 37)]), 11, "0.1475 above its limit 0.145"),
        (table(&[(1, 20), (8, 9), (1, 8)], &even.1), 1, "0.2 above its limit 0.19"),
        (table(&even.0, &[(1, 21), (8, 42), (1, 43)]), 11, "0.0525 below its limit 0.055"),
    ] {
        let (code, o, e) = ask(&plain(&rows));
        assert!(code == 1 && o.contains(&format!("Outside the limits: row {row} ({word}).")), "{code} {o}{e}");
    }
    // The size of one sample is not known.
    let mut gap = inside;
    gap[12][1].clear();
    let (code, o, e) = ask(&plain(&gap));
    assert_eq!(code, 5, "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// A u chart of samples that all have 5 units is the c chart with every number divided by 5, and a p chart of samples of 100 is the np
/// chart divided by 100. So each pair has to give one answer. 180 faults in 20 samples: c = 9, the upper limit is 9 + 3 * 3 = 18, and 18 is
/// on it and not outside. 400 bad parts in 20 samples of 100: np = 20, the lower limit is 20 - 3 * sqrt(20 * 0.8) = 8, and 8 is on it.
#[test]
fn a_count_that_is_on_its_limit_is_inside_on_every_chart() {
    let out = |kind: Kind, list: &[(usize, u32)], size: Option<f64>| {
        let v: Vec<f64> = counts(list).into_iter().map(f64::from).collect();
        let sizes = size.map(|s| vec![s; v.len()]);
        attribute(kind, &v, sizes.as_deref()).unwrap().points.iter().filter(|p| p.out != 0).map(|p| p.row).collect::<Vec<usize>>()
    };
    // One more, or one less, is outside on both charts of a pair.
    let (faults, bad) = ([(1, 19), (9, 9), (10, 8)], [(1, 7), (13, 21), (6, 20)]);
    assert_eq!((out(Kind::C, &faults, None), out(Kind::U, &faults, Some(5.))), (vec![1], vec![1]));
    assert_eq!((out(Kind::Np, &bad, Some(100.)), out(Kind::P, &bad, Some(100.))), (vec![1], vec![1]));
    let (faults, bad) = ([(1, 18), (10, 9), (9, 8)], [(1, 8), (12, 21), (7, 20)]);
    assert_eq!((out(Kind::C, &faults, None), out(Kind::Np, &bad, Some(100.))), (vec![], vec![]));
    assert_eq!((out(Kind::U, &faults, Some(5.)), out(Kind::P, &bad, Some(100.))), (vec![], vec![]), "on the limit, as on the c and the np chart");
}

// ---------- gauge studies

const REFS: [f64; 5] = [2.5, 4.5, 6.5, 8.5, 10.5];

/// Two readings at each of five references: the reference and `bias`, 0.1 more and 0.1 less. All of it times `unit`.
fn gauge(bias: f64, unit: f64, heads: [&str; 2]) -> Rows {
    let mut rows = vec![row(&heads)];
    rows.extend(REFS.iter().flat_map(|r| [0.1, -0.1].map(|e| [r * unit, (r + bias + e) * unit].map(|x| format!("{:.3}", x).trim_end_matches('0').trim_end_matches('.').to_string()).to_vec())));
    rows
}

/// The bias is the same at every reference, so the slope is 0. The ten biases have a standard deviation of sqrt(10 * 0.01 / 9) = 0.105409, the
/// standard error is a thirtieth, 0.033333, and t = 30 * bias on 9 degrees of freedom. The tables have 2.262 for 5 %, so a bias of 0.075
/// (t = 2.25) is not shown and one of 0.076 (t = 2.28) is.
#[test]
fn a_gauge_with_a_steady_bias_turns_from_good_to_bad_at_the_t_of_the_tables() {
    let d = folder("big6-linearity");
    let (mm, um) = (["ref (mm)", "reading (mm)"], ["ref (um)", "reading (um)"]);
    for (name, text, t, want) in [
        ("in.csv", plain(&gauge(0.075, 1., mm)), 2.25, 0),
        ("german.csv", german(&gauge(0.075, 1., mm)), 2.25, 0),
        ("um.csv", plain(&gauge(0.075, 1000., um)), 2.25, 0),
        ("out.csv", plain(&gauge(0.076, 1., mm)), 2.28, 1),
        ("um-out.csv", plain(&gauge(0.076, 1000., um)), 2.28, 1),
    ] {
        let f = put(&d, name, &text);
        let (code, o, e) = entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"]);
        assert_eq!(code, want, "{name}: {o}{e}");
        near(after(o.lines().find(|l| l.contains("Average bias")).unwrap(), "t = "), t, 1e-5, name);
        assert!(!o.contains("may be wrong"), "{name}: {o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The same numbers under "ref (mm)" and "reading (um)": 2.5 mm that is read as 2.5 um. Taken away from each other the bias is 0, and it is
/// 2.4975 mm. A gauge like that was not checked. `entropy paired` says so for two columns in two units.
#[test]
fn a_reference_and_a_reading_in_two_units_are_no_good_gauge() {
    let d = folder("big6-units");
    let ask = |name: &str, heads: [&str; 2]| {
        let f = put(&d, name, &plain(&gauge(0., 1., heads)));
        entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"])
    };
    let (code, o, e) = ask("one.csv", ["ref (mm)", "reading (mm)"]);
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = ask("two.csv", ["ref (mm)", "reading (um)"]);
    assert!(code == 5 || code == 2, "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// The note of `entropy linearity` about one reading.
fn may_be_wrong(reading: &str, reference: &str, gap: &str) -> String {
    format!("note: the reading {reading} at the reference {reference} lies {gap} from the mean of the others there. One of them may be wrong, and a wrong reading can hide a bias.")
}

/// 6.6 typed as 66 at the third reference. The two biases there, 59.5 and -0.1, have a variance of 59.6^2 / 2 = 1776, and at each other
/// reference it is 0.2^2 / 2 = 0.02. Cochran's test (ISO 5725-2) has the largest variance over their sum, 0.99995, and for five pairs
/// anything over 0.841 is an outlier at 5 %. No bias is shown (t is 1), and a note names the reading: 66 is 59.6 from 6.4. 0.66 is 5.74 from it.
#[test]
fn one_reading_with_a_slipped_decimal_point_is_named_beside_the_answer() {
    let d = folder("big6-slip");
    for (typed, gap) in [("66", "59.6"), ("0.66", "5.74")] {
        let mut rows = gauge(0., 1., ["ref (mm)", "reading (mm)"]);
        assert_eq!(rows[5], ["6.5", "6.6"]);
        rows[5][1] = typed.into();
        let f = put(&d, "slip.csv", &plain(&rows));
        let (code, o, e) = entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"]);
        assert_eq!(code, 0, "{o}{e}");
        assert!(o.contains(&may_be_wrong(typed, "6.5", gap)), "{o}");
        assert_eq!(o.matches("may be wrong").count(), 1, "{o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A steady bias of 0.1 is a FAIL: t = 30 * 0.1 = 3 on 9 degrees of freedom. One wrong digit, 7.7 for 6.7, brings t to 1.732 and hides it. The
/// variance is 1.2^2 / 2 = 0.72 there and 0.02 at the four others: F = 36 on 1 and 4 degrees of freedom, p = 0.00388, and 0.0194 shared among
/// five. Over the square of the reference it is 0.01704, and 0.00116 on average at the others: F = 14.7, p = 0.0186, and 0.093 shared among
/// five. Two slipped decimal points, 67 and 87, bring t to 1.493. Each makes the other look usual: 3081 / ((1830 + 0.06) / 4) = 6.7. But each is
/// about 10 times the other reading at its reference.
#[test]
fn one_wrong_digit_or_two_slipped_points_that_hide_a_bias_are_named() {
    let d = folder("big6-digit");
    let ask = |name: &str, wrong: &[(usize, &str, &str)]| {
        let mut rows = gauge(0.1, 1., ["ref (mm)", "reading (mm)"]);
        for (i, right, typed) in wrong {
            assert_eq!(rows[*i][1], *right);
            rows[*i][1] = typed.to_string();
        }
        let f = put(&d, name, &plain(&rows));
        entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"])
    };
    for (name, wrong, want, notes) in [
        ("right.csv", vec![], 1, vec![]),
        ("digit.csv", vec![(5, "6.7", "7.7")], 0, vec![may_be_wrong("7.7", "6.5", "1.2")]),
        ("two.csv", vec![(5, "6.7", "67"), (7, "8.7", "87")], 0, vec![may_be_wrong("67", "6.5", "60.5"), may_be_wrong("87", "8.5", "78.5")]),
    ] {
        let (code, o, e) = ask(name, &wrong);
        assert_eq!(code, want, "{name}: {o}{e}");
        assert!(notes.iter().all(|n| o.contains(n.as_str())), "{name}: {o}");
        assert_eq!(o.matches("may be wrong").count(), notes.len(), "{name}: {o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Five readings at each reference, all 0.012 too high. With the scatter of the smallest part everywhere, a variance of 0.0000625, t is 8.3 and
/// the gauge fails. When the scatter grows with the part, 0.1 % of it, t is 0.81 and the same bias is hidden: a limit of these tests, and the
/// guide says so. No reading is wrong, so there is no note. With 20.012 typed as 200.12 there is one: the others there are 19.992,
/// 20.002, 20.022 and 20.032 with the mean 20.012, and 200.12 is 180.108 from it.
#[test]
fn a_scatter_that_grows_with_the_part_is_no_wrong_reading() {
    let d = folder("big6-grows");
    let ask = |name: &str, grows: bool, slip: bool| {
        let mut rows = vec![row(&["ref (g)", "reading (g)"])];
        for r in [10., 20., 50., 100., 200.] {
            for e in [-0.001, -0.0005, 0., 0.0005, 0.001] {
                rows.push(vec![format!("{r}"), format!("{:.3}", r + 0.012 + e * if grows { r } else { 10. })]);
            }
        }
        if slip {
            assert_eq!(rows[8], ["20", "20.012"]);
            rows[8][1] = "200.12".into();
        }
        let f = put(&d, name, &plain(&rows));
        entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"])
    };
    for (name, grows, slip, want) in [("equal.csv", false, false, 1), ("grows.csv", true, false, 0), ("slip.csv", true, true, 0)] {
        let (code, o, e) = ask(name, grows, slip);
        assert_eq!(code, want, "{name}: {o}{e}");
        assert_eq!(o.matches("may be wrong").count(), usize::from(slip), "{name}: {o}");
        assert!(!slip || o.contains("the reading 200.12 at the reference 20 lies 180.108 from"), "{name}: {o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Two readings at 1, 2, 5, 10 and 20, 5 % above and 5 % below. The scatter grows with the part and nothing is wrong. A decimal point that
/// slips at 1 or at 5, to either side, is named. At 1 the reading 0.105 is only 0.845 from the other one, and the good readings at 20 are 2 apart.
#[test]
fn a_slipped_decimal_point_is_named_also_with_two_readings_and_a_scatter_that_grows() {
    let d = folder("big6-slip-grows");
    let ask = |wrong: Option<(usize, &str)>| {
        let mut rows = vec![row(&["ref (g)", "reading (g)"])];
        rows.extend([1f64, 2., 5., 10., 20.].iter().flat_map(|r| [1.05, 0.95].map(|k| vec![format!("{r}"), format!("{:.2}", r * k)])));
        assert_eq!((rows[1][1].as_str(), rows[5][1].as_str()), ("1.05", "5.25"));
        if let Some((i, typed)) = wrong {
            rows[i][1] = typed.into();
        }
        let f = put(&d, "g.csv", &plain(&rows));
        entropy(&d, &["linearity", &f, "--reference", "ref", "--value", "reading"])
    };
    let (code, o, e) = ask(None);
    assert!(code == 0 && !o.contains("may be wrong"), "{code} {o}{e}");
    for (i, typed, reference, gap) in [(1, "10.5", "1", "9.55"), (1, "0.105", "1", "0.845"), (5, "52.5", "5", "47.75"), (5, "0.525", "5", "4.225")] {
        let (code, o, e) = ask(Some((i, typed)));
        assert_eq!(code, 0, "{typed}: {o}{e}");
        assert!(o.contains(&may_be_wrong(typed, reference, gap)), "{typed}: {o}");
        assert_eq!(o.matches("may be wrong").count(), 1, "{typed}: {o}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 2000 good studies with 2 normal readings at each of 1, 2, 5, 10 and 20, half of them with one scatter everywhere and half with a scatter
/// that grows with the part. The numbers come from a fixed sequence. The note is for a wrong reading, so at most 1 in 20 of them may have it.
#[test]
fn few_good_studies_have_the_note_about_a_wrong_reading() {
    let mut seed = 20_261_227u64;
    let mut next = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as f64 + 0.5) / 2f64.powi(31)
    };
    for grows in [false, true] {
        let mut noted = 0;
        for _ in 0..1000 {
            let mut data = vec![];
            for r in [1f64, 2., 5., 10., 20.] {
                for _ in 0..2 {
                    let bell = (-2. * next().ln()).sqrt() * (2. * PI * next()).cos();
                    data.push((r, r + 0.01 * bell * if grows { r } else { 1. }));
                }
            }
            noted += usize::from(!linearity(&data).unwrap().wild(&data).is_empty());
        }
        assert!(noted <= 50, "grows: {grows}, {noted} of 1000");
    }
}

/// Five parts, two operators, two readings of each. In units of e = 0.01: the parts are at -2, -1, 0, 1 and 2 times `r`, the second reading is
/// 2 lower than the first, and the first operator reads parts 1 and 3 one higher and parts 2 and 4 one lower, the second one the other way.
fn study(r: f64) -> Rows {
    let mut rows = vec![row(&["part", "operator", "bore (mm)"])];
    for (i, turn) in [1., -1., 1., -1., 0.].into_iter().enumerate() {
        for (who, side) in [("Ann", 1.), ("Bob", -1.)] {
            for e in [1., -1.] {
                rows.push(vec![format!("P{}", i + 1), who.into(), format!("{:.4}", 10. + 0.01 * ((i as f64 - 2.) * r + turn * side + e))]);
            }
        }
    }
    rows
}

/// The squares of [`study`], in units of e^2: parts 4 * 10 r^2 = 40 r^2 on 4 degrees of freedom, operators 0, the interaction 2 * 8 = 16 on 4,
/// and the readings 20 on 10. So F = 4 / 2 = 2, and p = 6 x^5 - 5 x^6 with x = 10 / 18 is 0.1705: under 0.25, so the interaction stays. The
/// variances are 2 for the readings, (4 - 2) / 2 = 1 for the interaction and none for the operators, 3 for the gauge, and
/// (10 r^2 - 4) / 4 for the parts. The gauge has the share sqrt(3 / (2 + 2.5 r^2)) of the study: 9.93 % for r = 11, 10.11 % for 10.8,
/// 29.53 % for 3.6 and 30.32 % for 3.5. Without the interaction 10.8 would give 9.36 % and pass.
#[test]
fn a_gauge_study_that_keeps_its_interaction_turns_at_10_and_at_30_percent() {
    let d = folder("big6-grr");
    let ask = |name: &str, text: &str| {
        let f = put(&d, name, text);
        entropy(&d, &["grr", &f, "--part", "part", "--operator", "operator", "--value", "bore"])
    };
    for (r, want) in [(11., 0), (10.8, 5), (3.6, 5), (3.5, 1)] {
        let (code, o, e) = ask("study.csv", &plain(&study(r)));
        assert_eq!(code, want, "{r}: {o}{e}");
        near(field(&o, "%GRR of the study variation"), 100. * (3. / (2. + 2.5 * r * r)).sqrt(), 0.0051, "share");
        near(field(&o, "Part x operator: F ="), 2., 1e-6, "F");
        assert!(o.contains("the interaction is kept as a component"), "{o}");
    }
    let (code, o, e) = ask("german.csv", &german(&study(11.)));
    assert!(code == 0 && o.contains("PASS. 9.93 %"), "{code} {o}{e}");
    // One reading a millimetre off.
    let mut bad = study(11.);
    bad[10][2] = "11.0000".into();
    let (code, o, e) = ask("bad.csv", &plain(&bad));
    assert_eq!(code, 1, "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

// ---------- the same data as a workbook

/// A workbook with one sheet. As Excel does it, each cell has its place, an empty one is not written, and an error has its own kind.
fn workbook(rows: &[Vec<String>]) -> Vec<u8> {
    use std::io::Write;
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let cell = |at: String, s: &str| match s {
        "" => String::new(),
        s if s.starts_with('#') => format!("<c r=\"{at}\" t=\"e\"><v>{s}</v></c>"),
        s if s.parse::<f64>().is_ok() => format!("<c r=\"{at}\"><v>{s}</v></c>"),
        s => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{s}</t></is></c>"),
    };
    let body: String = rows.iter().enumerate().map(|(i, r)| {
        let cells: String = r.iter().zip(["A", "B", "C"]).map(|(s, c)| cell(format!("{c}{}", i + 1), s)).collect();
        format!("<row r=\"{}\">{cells}</row>", i + 1)
    }).collect();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"Study\" sheetId=\"1\" r:id=\"s1\"/></sheets></workbook>".to_string()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/>")),
        ("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{body}</sheetData></worksheet>")),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// The study of 9.93 % passes as a workbook too, with the same last line. With one reading gone, or one that is an error of Excel, 19 readings
/// are left and nothing passes.
#[test]
fn a_gauge_study_in_a_workbook_gives_the_answer_of_the_text_file() {
    let d = folder("big6-book");
    let args = |f: &str| {
        let (code, o, e) = entropy(&d, &["grr", f, "--part", "part", "--operator", "operator", "--value", "bore"]);
        (code, o.lines().last().unwrap_or_default().to_string(), format!("{o}{e}"))
    };
    let rows = study(11.);
    std::fs::write(d.join("s.xlsx"), workbook(&rows)).unwrap();
    let (text, book) = (args(&put(&d, "s.csv", &plain(&rows))), args("s.xlsx"));
    assert_eq!((text.0, book.0), (0, 0), "{}{}", text.2, book.2);
    assert!(text.1 == book.1 && book.1.starts_with("PASS. 9.93 %"), "{} {}", text.1, book.1);
    for cell in ["", "#DIV/0!"] {
        let mut gap = rows.clone();
        gap[7][2] = cell.into();
        std::fs::write(d.join("gap.xlsx"), workbook(&gap)).unwrap();
        let (code, _, all) = args("gap.xlsx");
        assert!(code == 5 || code == 2, "{cell:?}: {code} {all}");
    }
    let _ = std::fs::remove_dir_all(d);
}

// ---------- power

/// Two closed forms. On 1 degree of freedom t is Z over the size of another normal value, so for a shift c the test finds the difference in
/// 2 P(Z < c / sqrt(1 + t^2)) - 1 of all cases, and t = tan(0.95 * 90 degrees) = 12.706. On 2 degrees the scatter is an exponential curve,
/// which gives 1 - exp(-c^2 / (t^2 + 2)) / sqrt(1 + 2 / t^2), and t = 0.95 * sqrt(2 / (4 * 0.975 * 0.025)) = 4.3027. For two groups of two the
/// shift is the difference in standard deviations. 80 % then needs one of 5.67: with 5.7 two in each group are enough, with 5.6 three
/// are needed.
#[test]
fn the_power_of_the_smallest_tests_has_a_closed_form() {
    let t = (0.95 * PI / 2.).tan();
    for effect in [5., 10.] {
        let shift = effect * 2f64.sqrt();
        near(mean_power(2, effect, 0.05, false), 2. * below(shift / (1. + t * t).sqrt()) - 1., 1e-5, "one group of two");
    }
    let t2 = 0.95 * 0.95 * 2. / (4. * 0.975 * 0.025);
    let two = |c: f64| 1. - (-c * c / (t2 + 2.)).exp() / (1. + 2. / t2).sqrt();
    near(mean_power(2, 5.6, 0.05, true), two(5.6), 1e-5, "two groups of two");
    assert!(two(5.6) < 0.8 && two(5.7) > 0.8);
    assert_eq!(need(&|n| mean_power(n, 5.7, 0.05, true), 0.8), Some(2));
    assert_eq!(need(&|n| mean_power(n, 5.6, 0.05, true), 0.8), Some(3));
}

/// The same closed form for a difference of 30 standard deviations at 1 %: t = tan(0.99 * 90 degrees) = 63.66, larger than the shift of
/// 30 * sqrt(2) = 42.43, so two values find it in 2 P(Z < 0.6664) - 1 = 49.5 % of all cases and not in all. With three values t is 9.92, the shift
/// 51.96, and the closed form for 2 degrees gives 1.
#[test]
fn two_values_do_not_find_every_large_difference_at_a_strict_level() {
    let t = (0.99 * PI / 2.).tan();
    let right = 2. * below(30. * 2f64.sqrt() / (1. + t * t).sqrt()) - 1.;
    near(right, 0.4948, 1e-4, "the sum of this test");
    assert_eq!(need(&|n| mean_power(n, 30., 0.01, false), 0.8), Some(3));
    near(mean_power(2, 30., 0.01, false), right, 1e-3, "n = 2");
}

// ---------- two means with unequal variances

/// Six values each: 9 and 11 in turn (variance 6 / 5), and `m` four times with `m` - 3 and `m` + 3 (variance 18 / 5). The squared standard error is
/// 0.2 + 0.6 = 0.8, and Welch's degrees of freedom are 0.64 / (0.04 / 5 + 0.36 / 5) = 8 and not 10. For 8 degrees the curve has a closed form.
/// Means 2 apart give t = 2.236 and p = 0.0558, and 2.1 apart t = 2.348 and p = 0.0468. With equal variances and 10 degrees the first would be
/// 0.049 and look like a difference.
#[test]
fn two_means_with_unequal_variances_turn_where_welch_says() {
    let table = |m: f64| {
        let mut rows = vec![row(&["line", "bore"])];
        rows.extend([9., 11., 9., 11., 9., 11.].iter().map(|x| vec!["old".to_string(), format!("{x:.1}")]));
        rows.extend([-3., 0., 0., 0., 0., 3.].iter().map(|x| vec!["new".to_string(), format!("{:.1}", m + x)]));
        rows
    };
    let ask = |text: &str| {
        let s = Sheet::read(text.as_bytes()).unwrap();
        let at = |n: &str| s.column(n).unwrap().unwrap();
        of_sheet(&s, at("line"), at("bore")).unwrap()
    };
    let p = |t: f64| {
        let (sin, c) = (t / (8. + t * t).sqrt(), 8. / (8. + t * t));
        1. - sin * (1. + c / 2. + 3. * c * c / 8. + 5. * c * c * c / 16.)
    };
    for (apart, shown) in [(2., false), (2.1, true)] {
        let rows = table(10. + apart);
        for text in [plain(&rows), german(&rows)] {
            let a = ask(&text);
            let pair = &a.pairs[0];
            near(pair.apart, apart, 1e-9, "apart");
            near(pair.luck, p(apart / 0.8f64.sqrt()), 1e-6, "p");
            assert_eq!((pair.luck < 0.05, pair.within.0 > 0.), (shown, shown), "{pair:?}");
            // t for 5 % on 8 degrees is 2.306004 in the tables.
            near(pair.within.1 - pair.within.0, 2. * 2.306004 * 0.8f64.sqrt(), 1e-5, "interval");
        }
    }
    let mut gap = table(12.);
    gap[8][1].clear();
    let a = ask(&plain(&gap));
    assert!(a.words.iter().any(|w| w.contains("Left out of new: 1 of 6")), "{:?}", a.words);
}

// ---------- capability of values that are not normal

/// 50 points of an exponential curve, 2 ln(50 / (50.5 - i)). Its median is the mean times ln 2, and the point with 0.00134990 above it, as a normal
/// curve has above 3 sigma, is the mean times 6.607726. The upper limit for Ppk = 1.33 is 1.33 of the way from the first to the second and on: a
/// limit 0.1 % higher passes, one 0.1 % lower fails, and so does one value beyond it.
#[test]
fn an_exponential_process_turns_at_the_limit_of_its_closed_form() {
    let d = folder("big6-exponential");
    let v: Vec<f64> = (1..=50).map(|i| 2. * (50. / (50.5 - f64::from(i))).ln()).map(|x| (x * 1e4).round() / 1e4).collect();
    let mean = v.iter().sum::<f64>() / 50.;
    let (middle, high) = (mean * LN_2, mean * 6.607726);
    let edge = middle + 1.33 * (high - middle);
    let ask = |v: &[f64], most: f64| {
        let f = put(&d, "v.csv", &format!("runout\n{}", v.iter().map(|x| format!("{x:.4}\n")).collect::<String>()));
        entropy(&d, &["nonnormal", &f, "runout", "--most", &format!("{most:.4}"), "--dist", "exponential"])
    };
    for (part, want) in [(1.001, 0), (0.999, 1)] {
        let (code, o, e) = ask(&v, edge * part);
        assert_eq!(code, want, "{part}: {o}{e}");
        near(field(&o, "Ppk"), (edge * part - middle) / (high - middle), 1e-4, "Ppk");
    }
    let mut bad = v.clone();
    bad[20] = 17.5;
    let (code, o, e) = ask(&bad, edge * 1.001);
    assert!(code == 1 && o.contains("1 of 50 values is beyond the limits"), "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}
