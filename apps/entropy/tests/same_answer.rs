//! Two kinds of tests of what decides a PASS. The expected numbers are worked out here by another way than the program goes: variances
//! from the differences of all pairs, sums of squares from totals in whole numbers, Student's t from its closed form. And the same
//! readings in another unit, as a German Excel writes them, or in another order must give the same answer.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use entropy::capability::{Judgement, capability};
use entropy::control::Hit;
use entropy::fit::{Fit, MODELS, fit};
use entropy::fitcheck;
use entropy::quality::{Grr, grr, grr_verdict, paired};
use entropy::quality2::{line, nominal};
use entropy::rules::{Finding, Rules, check};
use entropy::sheet::Sheet;
use entropy::subgroups::{By, Taken, take};

// ---------------------------------------------------------------- the files

type Rows = Vec<Vec<String>>;

/// Commas between the cells, a decimal point and \n.
fn plain(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.join(",") + "\n").collect()
}

/// The same table with semicolons, decimal commas, \r\n and its columns from last to first.
fn german(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.iter().rev().map(|c| c.replace('.', ",")).collect::<Vec<_>>().join(";") + "\r\n").collect()
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

/// The column `name`, with subgroups by the column `by` where there is one.
fn taken(text: &str, name: &str, by: Option<&str>) -> Taken {
    let s = Sheet::read(text.as_bytes()).unwrap();
    let at = |n: &str| s.column(n).unwrap().unwrap();
    take(&s, at(name), &by.map_or(By::Single, |b| By::Column(at(b)))).unwrap()
}

/// Within `part` of the expected number. The two ways round differently: by some 1e-13 of the result here, as readings near 1000 with a
/// spread near 3 lose three digits of the sixteen. 1e-8 is far above that and far below anything that a verdict turns on.
fn close(a: f64, b: f64, part: f64, what: &str) {
    assert!((a - b).abs() <= part * b.abs(), "{what}: {a} is not {b}");
}

// ---------------------------------------------------------------- sums by another way

/// The sample variance without a mean: the squared differences of all pairs over n (n - 1).
fn variance(v: &[f64]) -> f64 {
    let n = v.len() as f64;
    let pairs: f64 = (0..v.len()).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| (v[i] - v[j]).powi(2)).sum();
    pairs / (n * (n - 1.))
}

/// c4 from c4(2) = sqrt(2 / pi) and c4(n) c4(n + 1) = sqrt((n - 1) / n), which follows from Gamma(x + 1) = x Gamma(x) in its definition
/// sqrt(2 / (n - 1)) Gamma(n / 2) / Gamma((n - 1) / 2) (NIST/SEMATECH e-Handbook, 6.3.2). No Gamma function is needed.
fn c4(n: u32) -> f64 {
    (2..n).fold((2. / std::f64::consts::PI).sqrt(), |c, k| (f64::from(k - 1) / f64::from(k)).sqrt() / c)
}

/// The two-sided p of Student's t with 4 degrees of freedom, in closed form (Abramowitz and Stegun, 26.7.4).
fn p_of_t4(t: f64) -> f64 {
    let angle = (t.abs() / 2.).atan();
    1. - angle.sin() * (1. + angle.cos().powi(2) / 2.)
}

// ---------------------------------------------------------------- capability

/// 40 diameters in hundredths of a millimetre from 10.00, in 8 lots of 5. They are the 40 middle quantiles of a normal curve with a
/// deviation of 3, rounded and mixed, so they are symmetrical and add up to 0.
const OFF: [i32; 40] = [-3, -1, 1, 5, -2, 0, 2, -5, -1, 1, 4, -3, 0, 2, 7, -2, 0, 3, -4, -1, 1, 4, -3, 0, 2, -7, -2, 0, 3, -4, -1, 1, 5, -2, 0, 2, -5, -1, 1, 3];

/// The spread within the lots and the spread of all, in hundredths of a millimetre. Every lot has 4 degrees of freedom, so the pooled variance
/// is the plain average of the variances of the lots, and its root is divided by c4 of 32 + 1.
fn spreads_by_hand() -> (f64, f64) {
    let v = OFF.map(f64::from);
    let pooled = v.chunks(5).map(variance).sum::<f64>() / 8.;
    (pooled.sqrt() / c4(33), variance(&v).sqrt())
}

/// The lots and their diameters, a millimetre being `per` and with so many decimals.
fn lots(unit: &str, per: f64, places: usize) -> Rows {
    let head = vec!["lot".to_string(), format!("d ({unit})")];
    std::iter::once(head).chain(OFF.iter().enumerate().map(|(i, k)| vec![format!("L{}", i / 5 + 1), format!("{:.places$}", f64::from(1000 + k) / 100. * per)])).collect()
}

/// Limits 9.85 and 10.15 mm. The mean is 10.00, so all four indices follow from 15 hundredths to each side.
#[test]
fn capability_is_the_sum_by_hand_in_each_unit_and_kind_of_file() {
    let (within, overall) = spreads_by_hand();
    let files = [
        ("mm", plain(&lots("mm", 1., 2)), 1.),
        ("German, mm", german(&lots("mm", 1., 2)), 1.),
        ("um", plain(&lots("um", 1000., 0)), 1000.),
        ("German, um", german(&lots("um", 1000., 1)), 1000.),
    ];
    for (what, text, per) in files {
        let c = taken(&text, "d", Some("lot")).capability(Some(9.85 * per), Some(10.15 * per)).unwrap();
        assert_eq!((c.count, c.outside, c.left_out), (40, 0, 0), "{what}");
        for (name, got, sd) in [("Cp", c.cp, within), ("Cpk", c.cpk, within), ("Pp", c.pp, overall), ("Ppk", c.ppk, overall)] {
            close(got.unwrap(), 15. / (3. * sd), 1e-8, &format!("{what}, {name}"));
        }
        assert_eq!(c.judge(1.33).word(), "PASS", "{what}");
    }
}

/// The verdict turns at the index that is worked out by hand, from both sides, and at the limit that gives an index of 1.33. One reading
/// beyond a limit fails, and one reading that is a word or three that are empty (more than 1 in 20) are no PASS.
#[test]
fn capability_turns_at_the_index_by_hand_and_at_one_bad_reading() {
    let (within, overall) = spreads_by_hand();
    let index = 15. / (3. * within.max(overall));
    let rows = lots("mm", 1., 2);
    let t = taken(&plain(&rows), "d", Some("lot"));
    let c = t.capability(Some(9.85), Some(10.15)).unwrap();
    assert_eq!((c.judge(index * (1. - 1e-7)).word(), c.judge(index * (1. + 1e-7)).word()), ("PASS", "FAIL"));
    let most = |k: f64| 10. + 3. * 1.33 * within.max(overall) / 100. * k;
    let at = |k: f64| t.capability(Some(9.5), Some(most(k))).unwrap().judge(1.33).word();
    assert_eq!((at(1. + 1e-6), at(1. - 1e-6)), ("PASS", "FAIL"));

    let judged = |cells: &[(usize, &str)]| {
        let mut r = rows.clone();
        cells.iter().for_each(|(i, x)| r[*i][1] = x.to_string());
        taken(&german(&r), "d", Some("lot")).capability(Some(9.85), Some(10.15)).unwrap().judge(1.33)
    };
    assert!(matches!(judged(&[(20, "10.16")]), Judgement::Fail { outside: 1, count: 40, .. }));
    assert!(matches!(judged(&[(20, "9.84")]), Judgement::Fail { outside: 1, count: 40, .. }));
    for cells in [&[(20, "OVLD")][..], &[(3, ""), (20, ""), (33, "")]] {
        assert_eq!(judged(cells).word(), "Not checked", "{cells:?}");
    }
}

/// The same 40 readings four times over. The variance within the lots stays, and its correction is c4(129) for c4(33). The sum of squares of
/// all is four times as large over 159 instead of 39.
#[test]
fn a_longer_record_of_the_same_readings_keeps_the_capability() {
    let (within, overall) = spreads_by_hand();
    let v: Vec<f64> = OFF.iter().cycle().take(160).map(|k| f64::from(1000 + k)).collect();
    let groups: Vec<u32> = (0..160).map(|i| i / 5 + 1).collect();
    let c = capability(&v, Some(&groups), Some(985.), Some(1015.)).unwrap();
    close(c.cpk.unwrap(), 5. / within * c4(129) / c4(33), 1e-8, "Cpk");
    close(c.ppk.unwrap(), 5. / overall * (159f64 / 156.).sqrt(), 1e-8, "Ppk");
    assert_eq!(c.judge(1.33).word(), "PASS");
}

// ---------------------------------------------------------------- control chart with limits that are held

/// 20 readings in hundredths from 10.00. They add up to 0, and their 19 steps add up to 60.
const FIRST: [i32; 20] = [2, -1, 1, -2, 3, -3, 1, -1, 2, -2, 1, -1, 3, -2, 0, -1, 2, -1, 1, -2];

/// The first 20 readings give the centre 10.00 and a sigma of 60 / 19 / 1.128 = 2.80 hundredths. After them come readings one hundredth
/// above the centre, 0.36 sigma, which only the rule of 8 in a row can see: 7 of them and one below pass, and 8 of them do not. It stays
/// so in another unit, turned upside down and in a German file.
#[test]
fn seven_in_a_row_pass_and_eight_do_not_in_each_unit_and_upside_down() {
    let rows = |high: usize, sign: i32, unit: &str, per: f64, places: usize| -> Rows {
        let after = (0..8).map(|i| if i < high { 1 } else { -1 });
        let head = vec!["nr".to_string(), format!("d ({unit})")];
        std::iter::once(head).chain(FIRST.into_iter().chain(after).enumerate().map(|(i, k)| vec![(i + 1).to_string(), format!("{:.places$}", f64::from(1000 + sign * k) / 100. * per)])).collect()
    };
    let chart = |text: &str| taken(text, "d", None).control_held(20, "the first 20 rows".into()).unwrap();
    for high in [7, 8] {
        let files = [
            (plain(&rows(high, 1, "mm", 1., 2)), 1.),
            (german(&rows(high, 1, "mm", 1., 2)), 1.),
            (plain(&rows(high, -1, "mm", 1., 2)), 1.),
            (german(&rows(high, -1, "um", 1000., 1)), 1000.),
        ];
        for (text, per) in files {
            let c = chart(&text);
            close(c.panels[0].center[0], 10. * per, 1e-12, "centre");
            // Differences of readings near 10 lose three digits more than the readings do.
            close(c.sigma, 60. / 19. / 1.128 / 100. * per, 1e-10, "sigma");
            let hits: Vec<Hit> = if high == 8 { vec![Hit { panel: 0, point: 27, rules: vec![4] }] } else { vec![] };
            assert_eq!((c.word(), &c.hits), (Some(if high == 8 { "FAIL" } else { "PASS" }), &hits), "{text}");
        }
    }
    // A lost decimal point fails, and an empty cell is no PASS.
    let with = |cell: &str| {
        let mut r = rows(7, 1, "mm", 1., 2);
        r[24][1] = cell.to_string();
        chart(&german(&r)).word()
    };
    assert_eq!((with("100.1"), with("")), (Some("FAIL"), Some("Not checked")));
}

// ---------------------------------------------------------------- equivalence of two groups

/// Ten forces of an old fixture, 10.0 N and 0.1 to each side, and ten of a new one that is 0.1 N higher. Equal counts and equal variances give
/// Welch's test 2 (10 - 1) = 18 degrees of freedom. Both one-sided tests pass where the margin is more than 0.1 + t(0.95, 18) times the
/// standard error, with t = 1.734 from the table of NIST (e-Handbook, 1.3.6.7.2). Its last digit is worth 0.00003 N here, and the margins
/// stand 0.0002 N to each side.
#[test]
fn two_groups_are_equivalent_from_the_margin_by_hand_on() {
    let d = folder("same-equivalence");
    let rows = |per: f64, unit: &str| -> Rows {
        let one = |i: usize| {
            let (group, middle) = if i < 10 { ("old", 10.) } else { ("new", 10.1) };
            let side = if i % 2 == 0 { 0.1 } else { -0.1 };
            row(&[group, &format!("{:.1}", (middle + side) * per)])
        };
        std::iter::once(row(&["fixture", &format!("force ({unit})")])).chain((0..20).map(one)).collect()
    };
    // The squares of each group add up to ten times 0.01.
    let error = (2. * (0.1f64 / 9.) / 10.).sqrt();
    let bound = 0.1 + 1.734 * error;
    let (inside, outside) = (bound + 0.0002, bound - 0.0002);
    let run = |name: &str, text: &str, margin: f64| {
        let f = put(&d, name, text);
        entropy(&d, &["equivalence", &f, "force", "--margin", &format!("{margin:.4}"), "--by", "fixture"])
    };
    let n = rows(1., "N");
    // The last reading first, so that the new fixture is the first group.
    let mut turned = rows(1000., "mN");
    turned[1..].reverse();
    for (code, word, margin) in [(0, "PASS", inside), (1, "FAIL", outside)] {
        for (name, text, per) in [("n.csv", plain(&n), 1.), ("mn.csv", german(&turned), 1000.)] {
            let (got, o, e) = run(name, &text, margin * per);
            assert!(got == code && o.contains(word), "{name}, margin {margin}: code {got}\n{o}{e}");
        }
    }
    // One reading with its decimal point lost, and one that nobody took under a margin that any pair of means would keep.
    for (cell, margin, code) in [("101", inside, 1), ("", 5., 5)] {
        let mut r = n.clone();
        r[15][1] = cell.to_string();
        let (got, o, e) = run("bad.csv", &plain(&r), margin);
        assert!(got == code && !o.contains("PASS"), "{cell:?}: code {got}\n{o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

// ---------------------------------------------------------------- gauge R&R

/// 5 parts, 2 operators and 3 readings each, in hundredths of a millimetre above the part. The parts are 20 apart.
const NOISE: [[[i64; 3]; 2]; 5] = [[[0, 1, -1], [1, 0, 1]], [[1, -1, 0], [0, 1, 2]], [[0, 0, 1], [2, 1, 0]], [[-1, 0, 1], [1, 1, 0]], [[1, 0, 0], [1, 2, 1]]];

fn reading(part: usize, operator: usize, trial: usize) -> i64 {
    1000 + 20 * part as i64 + NOISE[part][operator][trial]
}

/// The variance of the gauge and of the parts from the totals: each sum of squares is the squares of the totals over the readings in each,
/// less the square of the grand total over 30. All of it is in whole numbers, times 30. Also the F of the interaction and its p, which
/// for 4 and d degrees of freedom is y^(d/2) (1 + d/2 (1 - y)) with y = d / (d + 4 F) (Abramowitz and Stegun, 26.6.4).
fn gauge_by_hand() -> (f64, f64, f64, f64) {
    let all = || (0..5).flat_map(|p| (0..2).flat_map(move |o| (0..3).map(move |t| (p, o, reading(p, o, t)))));
    let total = |keep: &dyn Fn(usize, usize) -> bool| all().filter(|x| keep(x.0, x.1)).map(|x| x.2).sum::<i64>().pow(2);
    let grand = total(&|_, _| true);
    let parts = 5 * (0..5).map(|p| total(&|a, _| a == p)).sum::<i64>() - grand;
    let operators = 2 * (0..2).map(|o| total(&|_, b| b == o)).sum::<i64>() - grand;
    let cells = 10 * (0..5).flat_map(|p| (0..2).map(move |o| (p, o))).map(|(p, o)| total(&|a, b| (a, b) == (p, o))).sum::<i64>() - grand;
    let every = 30 * all().map(|x| x.2 * x.2).sum::<i64>() - grand;
    let of = |v: i64| v as f64 / 30.;
    let (both, inner) = (of(cells - parts - operators), of(every - cells));
    let f = (both / 4.) / (inner / 20.);
    let y = 20. / (20. + 4. * f);
    let p = y.powi(10) * (1. + 10. * (1. - y));
    // The interaction is no larger than the noise, so the two are one pool of 24 degrees of freedom.
    assert!(p > 0.25, "{p}");
    let noise = (both + inner) / 24.;
    let gauge = noise + (of(operators) - noise) / 15.;
    (gauge, (of(parts) / 4. - noise) / 6., f, p)
}

/// The gauge against the spread of the study and against the tolerance, where the verdict turns at 10 % and at 30 %, and the same in millimetres.
#[test]
fn gauge_study_is_the_sum_from_the_totals_and_turns_at_ten_and_thirty_percent() {
    let (gauge, part, f, p) = gauge_by_hand();
    let study = |per: f64, tolerance: f64| -> Grr {
        let cells: Vec<Vec<Vec<f64>>> = (0..5).map(|p| (0..2).map(|o| (0..3).map(|t| reading(p, o, t) as f64 / per).collect()).collect()).collect();
        grr(&cells, Some(tolerance / per), 6.).unwrap()
    };
    // 6 sigma of the gauge are 10 % of ten times that, and 30 % of a third of it.
    let ten = 60. * gauge.sqrt();
    for per in [1., 100.] {
        let g = study(per, ten);
        assert!(g.pooled);
        // The interaction, 0.2 of 24,000, is what is left of the larger sums, so it keeps five digits less.
        close(g.f_int, f, 1e-6, "F of the interaction");
        close(g.p_int, p, 1e-6, "p of the interaction");
        close(g.grr * per * per, gauge, 1e-8, "variance of the gauge");
        close(g.part * per * per, part, 1e-8, "variance of the parts");
        close(g.pct_study, 100. * (gauge / (gauge + part)).sqrt(), 1e-8, "share of the study variation");
        close(g.pct_tol.unwrap(), 10., 1e-8, "share of the tolerance");
        let word = |k: f64| grr_verdict(&study(per, ten * k)).0;
        assert_eq!([word(1.0001), word(0.9999), word(1.0001 / 3.), word(0.9999 / 3.)], ["PASS", "MAYBE", "MAYBE", "FAIL"]);
    }
}

/// The same study through the command: a tolerance of 0.60 mm in a plain file and of 600 um in a German one give the same two percentages, and
/// one lost decimal point fails the gauge.
#[test]
fn gauge_study_of_a_german_file_in_another_unit_is_the_same() {
    let d = folder("same-grr");
    let (gauge, part, _, _) = gauge_by_hand();
    let rows = |unit: &str, per: f64, places: usize| -> Rows {
        let mut r = vec![row(&["part", "operator", &format!("d ({unit})")])];
        for t in 0..3 {
            for p in 0..5 {
                for (o, name) in ["Ann", "Bob"].iter().enumerate() {
                    r.push(row(&[&(p + 1).to_string(), name, &format!("{:.places$}", reading(p, o, t) as f64 / 100. * per)]));
                }
            }
        }
        r
    };
    let run = |name: &str, text: &str, tolerance: &str| {
        let f = put(&d, name, text);
        entropy(&d, &["grr", &f, "--part", "part", "--operator", "operator", "--value", "d", "--tolerance", tolerance])
    };
    for (name, text, tolerance) in [("mm.csv", plain(&rows("mm", 1., 2)), "0.6"), ("um.csv", german(&rows("um", 1000., 1)), "600")] {
        let (code, o, e) = run(name, &text, tolerance);
        assert!(code == 0 && o.contains("PASS"), "{name}: code {code}\n{o}{e}");
        // The command prints two decimals.
        near(after(&o, "%GRR of the study variation"), 100. * (gauge / (gauge + part)).sqrt(), 0.0051, "study variation");
        near(after(&o, "%GRR of the tolerance"), 600. * gauge.sqrt() / 60., 0.0051, "tolerance");
    }
    let mut bad = rows("mm", 1., 2);
    bad[17][2] = bad[17][2].replace('.', "");
    let (code, o, e) = run("bad.csv", &plain(&bad), "0.6");
    assert!(code == 1 && !o.contains("PASS"), "code {code}\n{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// 30 readings of a reference of 10 mm. Cgk = (0.1 T - |bias|) / (3 s) is the smaller of the two, so the tolerance from which it is 1.33 is
/// 10 (1.33 x 3 s + |bias|). One part in a thousand more passes and one less fails, and the German file in um passes too.
#[test]
fn type_1_gauge_study_turns_at_the_tolerance_by_hand() {
    let d = folder("same-gauge1");
    let off: Vec<f64> = (0..30).map(|i| f64::from((i * 7) % 11 - 4)).collect();
    let (bias, sd) = (off.iter().sum::<f64>() / 30., variance(&off).sqrt());
    let least = 10. * (1.33 * 3. * sd + bias.abs()) / 100.;
    assert!(0.2 * least * 100. / (6. * sd) > 1.4, "Cg must not be what decides");
    let rows = |unit: &str, per: f64, places: usize| -> Rows {
        std::iter::once(row(&["nr", &format!("d ({unit})")])).chain(off.iter().enumerate().map(|(i, k)| row(&[&(i + 1).to_string(), &format!("{:.places$}", (10. + k / 100.) * per)]))).collect()
    };
    let (mm, um) = (plain(&rows("mm", 1., 2)), german(&rows("um", 1000., 1)));
    for (name, text, reference, tolerance, code, word) in [
        ("mm.csv", &mm, "10", least * 1.001, 0, "PASS"),
        ("mm.csv", &mm, "10", least * 0.999, 1, "FAIL"),
        ("um.csv", &um, "10000", least * 1001., 0, "PASS"),
    ] {
        let f = put(&d, name, text);
        let (got, o, e) = entropy(&d, &["gauge1", &f, "d", "--reference", reference, "--tolerance", &format!("{tolerance:.6}")]);
        assert!(got == code && o.contains(word), "{name}, tolerance {tolerance}: code {got}\n{o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

// ---------------------------------------------------------------- mean, nominal, paired, regression

/// Five values have 4 degrees of freedom, where Student's t has a closed form. The t that leaves 5 % is found from it by halving, and a target
/// just inside m +- t s / sqrt(5) passes and one just outside fails. `nominal` and `paired` ask the same question and give the same p.
#[test]
fn a_mean_on_target_turns_at_the_t_of_the_closed_form() {
    let v = [4.1, 4.4, 3.9, 4.6, 4.5];
    let (m, error) = (21.5 / 5., (variance(&v) / 5.).sqrt());
    let (mut low, mut high) = (0., 100.);
    for _ in 0..100 {
        let t = (low + high) / 2.;
        if p_of_t4(t) > 0.05 { low = t } else { high = t }
    }
    // 2.776 in every table of t.
    near(low, 2.776, 0.0005, "t(0.975, 4)");
    let before = [10., 20., 30., 40., 50.];
    let after: Vec<f64> = v.iter().zip(before).map(|(a, b)| a + b).collect();
    for sign in [1., -1.] {
        for (k, word) in [(1. - 1e-6, "PASS"), (1. + 1e-6, "FAIL")] {
            let target = m + sign * low * error * k;
            let a = entropy::mean::mean(&v, Some(target)).unwrap();
            assert_eq!(a.judge().word(), word, "target {target}");
            close(a.p.unwrap(), p_of_t4(low * k), 1e-8, "p of mean");
            let n = nominal(&v, Some(target), None, 0.95).unwrap().mean_test.unwrap();
            close(n.2, p_of_t4(low * k), 1e-8, "p of nominal");
        }
    }
    // The differences are those of numbers up to 54, so they keep 14 digits.
    let p = paired(&before, &after, 0.95).unwrap();
    close(p.p.unwrap(), p_of_t4(m / error), 1e-6, "p of paired");
    close(p.low, m - low * error, 1e-8, "lower end of paired");
    close(p.high, m + low * error, 1e-8, "upper end of paired");
}

/// Six points have 4 degrees of freedom for their line. With the raw sums in whole numbers r is 11.5 / 17.5 and t = r sqrt(4 / (1 - r r)). The
/// t and p of a trend do not know in which unit x and y are, nor that x counts seconds since 1970, nor the order of the points.
#[test]
fn a_trend_has_the_same_t_and_p_in_each_unit_and_order() {
    let (x, y) = ([1., 2., 3., 4., 5., 6.], [3., 1., 4., 2., 6., 5.]);
    // Sum of xy 85, of x and of y 21, of the squares 91 each: 85 - 73.5 = 11.5 and 91 - 73.5 = 17.5.
    let r: f64 = 11.5 / 17.5;
    let t = r * (4. / (1. - r * r)).sqrt();
    for (a, b, k) in [(1., 0., 1.), (1e9, 0., 1e-3), (1e-9, 0., 1e6), (1., 1.7e9, 1.)] {
        let mut points: Vec<(f64, f64)> = x.iter().zip(y).map(|(x, y)| (x * a + b, y * k)).collect();
        for _ in 0..2 {
            let (px, py): (Vec<f64>, Vec<f64>) = points.iter().copied().unzip();
            let l = line(&px, &py).unwrap();
            // At 1.7e9 seconds the height at x = 0 is near 1e9, which leaves seven digits for what lies near 1.
            close(l.slope, r * k / a, 1e-9, "slope");
            close(l.r2, r * r, 1e-5, "R squared");
            close(l.t, t, 1e-5, "t");
            close(l.p, p_of_t4(t), 1e-5, "p");
            points.reverse();
        }
    }
}

// ---------------------------------------------------------------- limits in checks.toml

const CURRENTS: [&str; 12] = ["1.25", "1.05", "1.30", "1.45", "1.20", "1.10", "1.35", "1.25", "1.15", "1.40", "1.30", "1.20"];

fn currents() -> Rows {
    std::iter::once(row(&["time (s)", "current (A)"])).chain(CURRENTS.iter().enumerate().map(|(i, c)| row(&[&format!("{:.1}", i as f64 * 0.5), c]))).collect()
}

fn held(text: &str, least: f64, most: f64) -> Vec<Finding> {
    let rules = format!("[[table]]\nfiles = \"*\"\n[table.column.time]\nunit = \"s\"\nrises = true\ngap = 0.5\n[table.column.current]\nunit = \"A\"\nleast = {least:?}\nmost = {most:?}\n");
    check(&Rules::read(&rules).unwrap().tables[0], &Sheet::read(text.as_bytes()).unwrap())
}

/// The least and the greatest of the currents are 1.05 and 1.45 A. Limits on them hold, and each limit a thousandth further in fails and
/// names the one row that breaks it. The rows are counted from 0.
#[test]
fn limits_on_the_ends_of_a_german_file_hold_and_a_thousandth_further_in_fail() {
    for text in [plain(&currents()), german(&currents())] {
        assert!(held(&text, 1.05, 1.45).iter().all(|f| f.holds), "{text}");
        for (least, most, bad) in [(1.051, 1.45, 1), (1.05, 1.449, 3)] {
            let all = held(&text, least, most);
            let broken: Vec<&Finding> = all.iter().filter(|f| !f.holds).collect();
            assert!(broken.len() == 1 && !broken[0].not_checked && broken[0].rows == [bad], "{broken:?}");
        }
    }
}

/// What must not hold in a German file, under limits that all its whole readings keep: a lost decimal point, a cell that is empty or a word,
/// a row that is not there (a gap of 1.0 s where 0.5 is allowed), no unit, another unit, and a file that was cut in its last number.
#[test]
fn a_german_file_with_something_missing_never_holds() {
    let text = |change: &dyn Fn(&mut Rows)| { let mut r = currents(); change(&mut r); german(&r) };
    let whole = german(&currents());
    // With the current as the last column, so that the cut goes through a current.
    let turned = german(&currents().into_iter().map(|r| r.into_iter().rev().collect()).collect::<Rows>());
    let files = [
        ("a lost point", text(&|r| r[6][1] = "110".into())),
        ("an empty cell", text(&|r| r[6][1] = String::new())),
        ("a word", text(&|r| r[6][1] = "OVLD".into())),
        ("a row that is not there", text(&|r| { r.remove(6); })),
        ("no unit", text(&|r| r[0][1] = "current".into())),
        ("another unit", text(&|r| r[0][1] = "current (mA)".into())),
    ];
    assert!([&whole, &turned].iter().all(|t| held(t, 1.05, 1.45).iter().all(|f| f.holds)));
    for (what, text) in files {
        assert!(held(&text, 1.05, 1.45).iter().any(|f| !f.holds), "{what} was passed");
    }
    // Only the line end is gone, or 1,20 A is cut to 1,2 A. Every number still keeps its limits, so only the cut itself can be seen.
    for (cut, name) in [(&whole[..whole.len() - 2], "time"), (&turned[..turned.len() - 3], "current")] {
        let all = held(cut, 1.05, 1.45);
        let broken: Vec<&Finding> = all.iter().filter(|f| !f.holds).collect();
        assert!(broken.len() == 1 && broken[0].not_checked && broken[0].rule == format!("the last number of {name} is whole"), "{broken:?}");
    }
}

// ---------------------------------------------------------------- the fit of a curve

/// A decay 10 e^(-0.2 t) + 2 at t = 1 to 24 s, with a little noise, and the root of its squares over 24 - 3. A least squares fit has no
/// more squares than any other numbers of the same curve, so no more than those with which the data was made.
fn decay() -> (Vec<f64>, Vec<f64>, f64) {
    const NOISE: [f64; 6] = [0.02, -0.01, 0.03, -0.03, 0.01, -0.02];
    let t: Vec<f64> = (1..=24).map(f64::from).collect();
    let curve = |t: f64| 10. * (-0.2 * t).exp() + 2.;
    // Three decimals, as a logger writes them.
    let y: Vec<f64> = t.iter().enumerate().map(|(i, t)| ((curve(*t) + NOISE[i * i % 6]) * 1000.).round() / 1000.).collect();
    let squares: f64 = t.iter().zip(&y).map(|(t, y)| (y - curve(*t)).powi(2)).sum();
    (t, y, (squares / 21.).sqrt())
}

/// The fit of the decay with its time in a unit of which a second has `per`, held against a residual a hundredth above that of the true curve.
fn decay_in(per: f64) -> (Fit, &'static str) {
    let (t, y, off) = decay();
    let x: Vec<f64> = t.iter().map(|t| t * per).collect();
    let f = fit(MODELS.iter().find(|m| m.name == "Exponential").unwrap(), &x, &y, None).unwrap();
    let word = fitcheck::overall(&fitcheck::judge(&f, 0, &fitcheck::Limits { r2: Some(0.999), residual: Some(off * 1.01) }));
    (f, word)
}

fn holds_the_decay(per: f64) {
    let (f, word) = decay_in(per);
    let (_, _, off) = decay();
    assert!(f.off <= off * (1. + 1e-9), "with {per} to a second the residual is {}, and the true curve leaves {off}", f.off);
    // The standard error of the rate is 0.0008 per second, so the true 0.2 lies within five of them.
    near(f.numbers[1] * per, -0.2, 0.004, "rate per second");
    // The search ends where a step gains nothing more, which leaves the rate some 1e-6 from its place.
    near(f.errors[1] * per, decay_in(1.).0.errors[1], 1e-6, "standard error of the rate");
    assert_eq!(word, "PASS", "with {per} to a second");
}

#[test]
fn a_decay_is_fitted_as_well_in_milliseconds_and_microseconds() {
    [1., 1e3, 1e6].into_iter().for_each(holds_the_decay);
}

/// A scope writes nanoseconds, and a decay of seconds in them is 1e9 times as long. The curve and the noise are the same.
#[test]
fn a_decay_is_fitted_as_well_in_nanoseconds() {
    holds_the_decay(1e9);
}
