//! Capability of values that are not normal: the curve, the percentile and the Z-score method, and the study with its page.
//!
//! The values are 100 lognormal quantiles exp(1 + 0.4 z), rounded to four decimals. Their logarithms have the mean 1.0000003 and the
//! standard deviation 0.3974540 (n in the denominator), worked out with python3. By hand from these two:
//! - Z-score: Ppu = (ln U - 1) / (3 x 0.397454). For U = 14 it is 1.374630. A lognormal curve is a normal one of the logarithms, so
//!   this is exact and needs no curve of chance.
//! - Percentiles: Ppu = (14 - e) / (exp(1 + 3 x 0.397454) - e) = 1.808529.
//! - The share above 14 is that of a normal curve above 4.12389 standard deviations: 18.63 parts per million.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::capstudy::{limits_of_cp, limits_of_cpk};
use entropy::curves::{Ask, Family, Found, How, find, held};

const Z: [f64; 50] = [
    0.012533, 0.037608, 0.062707, 0.087845, 0.113039, 0.138304, 0.163658, 0.189118, 0.214702, 0.240426, 0.266311, 0.292375, 0.318639, 0.345126, 0.371856, 0.398855, 0.426148, 0.453762, 0.481727, 0.510073, 0.538836, 0.568051, 0.597760, 0.628006, 0.658838,
    0.690309, 0.722479, 0.755415, 0.789192, 0.823894, 0.859617, 0.896473, 0.934589, 0.974114, 1.015222, 1.058122, 1.103063, 1.150349, 1.200359, 1.253565, 1.310579, 1.372204, 1.439531, 1.514102, 1.598193, 1.695398, 1.811911, 1.959964, 2.170090, 2.575829,
];

fn lognormal() -> Vec<f64> {
    Z.iter().flat_map(|z| [(1. + 0.4 * z).exp(), (1. - 0.4 * z).exp()]).map(|v| (v * 1e4).round() / 1e4).collect()
}

fn file(v: &[f64]) -> String {
    std::iter::once("id,runout\n".to_string()).chain(v.iter().enumerate().map(|(i, x)| if x.is_finite() { format!("{},{x}\n", i + 1) } else { format!("{},\n", i + 1) })).collect()
}

fn run(d: &std::path::Path, v: &[f64], extra: &[&str]) -> (i32, String, String) {
    let f = put(d, "r.csv", &file(v));
    entropy(d, &[&["study", f.as_str(), "runout"][..], extra].concat())
}

/// Two published answers for one set of 100 warped tiles, with a Weibull curve of shape 1.69: with the upper limit 6 Ppk is 0.51, by
/// Z-scores (https://support.minitab.com/minitab/help-and-how-to/quality-and-process-improvement/capability-analysis/how-to/capability-analysis/nonnormal-capability-analysis/before-you-start/example),
/// and with the limits 2 and 8 it is 0.25, by percentiles
/// (https://blog.minitab.com/en/understanding-statistics/weibull-wobble-process-capability-analysis-with-nonnormal-data). The scale
/// 3.278 is not printed on either page. It is the one that gives both answers, so this shows that the two methods are the published
/// ones, and it does not prove the fit.
#[test]
fn both_methods_give_the_published_index_of_the_tiles() {
    let p = (1.69, 3.278);
    let six = held(Family::Weibull, p, None, Some(6.)).unwrap();
    near(six.by(How::ZScore).ppk.unwrap(), 0.51, 5e-3, "Z-score, upper limit 6");
    near(six.zscore.ppk.unwrap(), 0.512251, 1e-5, "the same by python3");
    let two = held(Family::Weibull, p, Some(2.), Some(8.)).unwrap();
    near(two.by(How::Percentile).ppk.unwrap(), 0.25, 5e-3, "percentiles, limits 2 and 8");
    near(two.percentile.pp.unwrap(), 0.602785, 1e-5, "Pp by python3");
    // The other method gives another number for the same tiles, so the name of the method has to be said.
    near(two.zscore.ppk.unwrap(), 0.126638, 1e-5, "Z-score by python3");
}

/// On a normal curve the two methods are one: (U - mean) / 3 sd = 2 / 3, and Pp = 4 / 6.
#[test]
fn on_a_normal_curve_both_methods_agree() {
    let h = held(Family::Normal, (10., 1.), Some(8.), Some(12.)).unwrap();
    for f in [h.percentile, h.zscore] {
        for (v, want) in [(f.pp, 2. / 3.), (f.ppl, 2. / 3.), (f.ppu, 2. / 3.), (f.ppk, 2. / 3.)] {
            near(v.unwrap(), want, 1e-9, "normal");
        }
    }
    // A share so small that 1 less it is 1: the score still counts it.
    near(Family::Exponential.score((1., 0.), 40.), 8.592676, 1e-4, "exp(-40) of a normal curve lies beyond 8.592676, by erfc in python3");
}

/// The published 90 % limits of 75 amplifiers: Cp 0.508962 lies in 0.439538 to 0.576922, and Cpk 0.411920 in 0.327599 to 0.496241
/// (https://support.sas.com/documentation/cdl/en/qcug/63922/HTML/default/qcug_capability_sect011.htm names the two methods).
#[test]
fn the_confidence_limits_are_the_published_ones() {
    let (a, b) = limits_of_cp(0.508962, 74., 0.9);
    near(a, 0.439538, 1e-5, "lower of Cp");
    near(b, 0.576922, 1e-5, "upper of Cp");
    let (a, b) = limits_of_cpk(0.411920, 75, 74., 0.9);
    near(a, 0.327599, 1e-5, "lower of Cpk");
    near(b, 0.496241, 1e-5, "upper of Cpk");
}

#[test]
fn a_skewed_process_passes_by_its_curve_and_the_page_names_the_method() {
    let d = folder("curve-good");
    // As normal values it is Not checked.
    let (code, o, e) = run(&d, &lognormal(), &["--most", "14"]);
    assert!(code == 5 && o.contains("not normal"), "{o}{e}");
    let (code, o, e) = run(&d, &lognormal(), &["--most", "14", "--curve", "closest", "--to", "study.html"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.starts_with("PASS. Ppk is 1.81 by the percentile method (ISO 22514-2) on a lognormal curve, 0.48 above the 1.33 asked for."), "{o}");
    near(field(&o, "Ppk"), 1.808529, 1e-3, "Ppk by percentiles");
    near(after(&o, "expected overall  above "), 18.63, 0.05, "ppm");
    assert!(o.contains("By the Z-score method: Ppu 1.37") && o.contains("Use the method that your customer"), "{o}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    for want in ["Probability plot, lognormal curve", "percentile method (ISO 22514-2)", "Z-score method, not judged", "Use the method that your customer", "normal scores of the fitted curve", "Expected, fitted curve"] {
        assert!(page.contains(want), "no {want} on the page");
    }
    assert_eq!((page.matches("<svg").count(), page.matches("class=\"value\"").count()), (3, 100));
    assert!(!page.contains("NaN"), "{page}");
    let (_, o, _) = run(&d, &lognormal(), &["--most", "14", "--curve", "lognormal", "--method", "zscore", "--json"]);
    let j: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!((j["result"].as_str(), j["curve"]["name"].as_str(), j["curve"]["method_judged"].as_str()), (Some("PASS"), Some("lognormal"), Some("Z-score method")));
    near(j["curve"]["z_score"]["ppk"].as_f64().unwrap(), 1.374630, 1e-4, "Ppk by Z-scores");
    let _ = std::fs::remove_dir_all(d);
}

/// The example that ships holds the same 100 values, so that a person can try both methods.
#[test]
fn the_example_that_ships_gives_these_numbers() {
    let d = folder("curve-example");
    let f = example("capability/runout.csv");
    let (code, o, e) = entropy(&d, &["study", &f, "runout", "--most", "14", "--curve", "closest"]);
    assert!(code == 0 && o.starts_with("PASS. Ppk is 1.81 by the percentile method"), "{o}{e}");
    let (code, o, _) = entropy(&d, &["study", &f, "runout", "--most", "14", "--curve", "closest", "--method", "zscore", "--required", "1.5"]);
    assert!(code == 1 && o.starts_with("FAIL. Ppk is 1.37 by the Z-score method"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// Ppk by Z-scores is 1.3746: it passes 1.37 and fails 1.38. By percentiles 1.8085 passes both, and the answer says that the methods
/// disagree.
#[test]
fn just_under_the_required_index_fails_and_the_other_method_is_said() {
    let d = folder("curve-edge");
    let ask = |required: &str, method: &str| run(&d, &lognormal(), &["--most", "14", "--curve", "lognormal", "--required", required, "--method", method]);
    let (code, o, e) = ask("1.37", "zscore");
    assert!(code == 0 && o.starts_with("PASS. Ppk is 1.37 by the Z-score method"), "{o}{e}");
    let (code, o, _) = ask("1.38", "zscore");
    assert!(code == 1 && o.starts_with("FAIL. Ppk is 1.37 by the Z-score method") && o.contains("The methods disagree here: by the percentile method (ISO 22514-2) it is 1.81, not below the 1.38."), "{o}");
    let (code, o, _) = ask("1.38", "percentile");
    assert!(code == 0 && o.contains("by the Z-score method it is 1.37, below the 1.38."), "{o}");
    // The largest value is 7.6166. One value beyond a limit is a FAIL, whatever the curve says.
    let (code, o, _) = run(&d, &lognormal(), &["--most", "7.6", "--curve", "lognormal", "--required", "0.1"]);
    assert!(code == 1 && o.starts_with("FAIL. 1 of 100 values is beyond the limits."), "{o}");
    // The command without a page judges by the same method.
    let f = put(&d, "r.csv", &file(&lognormal()));
    for (method, required, want) in [("percentile", "1.38", 0), ("zscore", "1.38", 1)] {
        let (code, o, e) = entropy(&d, &["nonnormal", &f, "runout", "--most", "14", "--dist", "lognormal", "--method", method, "--required", required]);
        assert!(code == want && o.contains("Not judged."), "{method}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn what_a_curve_cannot_answer_is_not_checked() {
    let d = folder("curve-not");
    let v = lognormal();
    // A curve that the values reject. An exponential one lies 0.336 away from them, and 100 values allow about 0.11.
    let (code, o, e) = run(&d, &v, &["--most", "14", "--curve", "exponential"]);
    assert!(code == 5 && o.starts_with("Not checked: the curve that was asked for cannot be used"), "{o}{e}");
    // Too few values, a value below 0, and an empty cell.
    let (code, o, _) = run(&d, &v[..40], &["--most", "14", "--curve", "lognormal"]);
    assert!(code == 5 && o.contains("40 values. From 50 to 5000 are needed"), "{o}");
    let mut w = v.clone();
    w[3] = -0.1;
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal"]);
    assert!(code == 5 && o.contains("needs values above 0"), "{o}");
    // One in 20 may be empty, and here it is 6 of 100. A single one is counted and holds nothing back.
    let mut w = v.clone();
    (3..9).for_each(|i| w[i] = f64::NAN);
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal"]);
    assert!(code == 5 && o.starts_with("Not checked: 6 rows were not a number"), "{o}");
    let mut w = v.clone();
    w[3] = f64::NAN;
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal"]);
    assert!(code == 0 && o.lines().next().unwrap().ends_with("1 of 100 readings has no value (empty or n/a) and is not used."), "{o}");
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal", "--leave-out", "gauge not connected"]);
    assert!(code == 0 && o.lines().next().unwrap().ends_with("1 of 100 readings was left out by the person who made this study."), "{o}");
    // The same values in rising order are a drift. The curve fits as well as before, and the process is not stable.
    let mut w = v.clone();
    w.sort_by(f64::total_cmp);
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal"]);
    assert!(code == 5 && o.starts_with("Not checked: the process is not stable"), "{o}");
    // A named person cannot let a drift stay. Row 1 is far out on the chart of the scores.
    let (code, o, _) = run(&d, &w, &["--most", "14", "--curve", "lognormal", "--points-stay", "1", "--because", "part checked again", "--who", "A. Smith"]);
    assert!(code == 5 && o.starts_with("Not checked: the process is not stable") && o.contains("The reason of A. Smith does not change this."), "{o}");
    // A lower limit of 0 cannot be crossed by a lognormal value. With nothing else to judge there is no answer.
    let (code, o, _) = run(&d, &v, &["--least", "0", "--curve", "lognormal"]);
    assert!(code == 5 && o.contains("the lower limit is not judged by it"), "{o}");
    // A wrong call.
    for bad in [&["--most", "14", "--curve", "gamma"][..], &["--most", "14", "--method", "zscore"], &["--most", "14", "--curve", "closest", "--method", "best"]] {
        assert_eq!(run(&d, &v, bad).0, 2, "{bad:?}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Normal values keep the normal curve when the closest one is asked for, with the indices and their limits as before.
#[test]
fn normal_values_keep_the_ordinary_indices() {
    let d = folder("curve-normal");
    let v: Vec<f64> = Z.iter().flat_map(|z| [10. + 0.1 * z, 10. - 0.1 * z]).collect();
    assert!(matches!(find(&v, Ask::Closest), Found::Normal(_)));
    let (code, o, e) = run(&d, &v, &["--least", "9", "--most", "11", "--curve", "closest"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.starts_with("PASS. The smaller of Cpk and Ppk") && o.contains("Nothing speaks against normal values"), "{o}");
    assert!(o.contains("(Bissell)") && o.contains("(chi-square)"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// A curve needs 50 values. With 49 and their Average below them there were 50, and the study passed.
#[test]
fn an_average_does_not_make_the_fiftieth_value() {
    let d = folder("curve-summary");
    let mut v: Vec<f64> = Z.iter().step_by(2).flat_map(|z| [(1. + 0.4 * z).exp(), (1. - 0.4 * z).exp()]).map(|v| (v * 1e4).round() / 1e4).collect();
    assert_eq!(v.len(), 50);
    let ask = |f: &str| [
        entropy(&d, &["study", f, "runout", "--most", "14", "--curve", "lognormal", "--to", "study.html"]),
        entropy(&d, &["nonnormal", f, "runout", "--most", "14", "--dist", "lognormal"]),
    ];
    for (code, o, e) in ask(&put(&d, "whole.csv", &file(&v))) {
        assert!(code == 0 && o.contains("PASS"), "{code} {o}{e}");
    }
    std::fs::remove_file(d.join("study.html")).unwrap();
    v.pop();
    let mean = v.iter().sum::<f64>() / 49.;
    for (code, o, e) in ask(&put(&d, "short.csv", &format!("{}Average,{mean:.4}\n", file(&v)))) {
        assert!(code == 5 && o.contains("Not checked: row 50 is named Average in the column id") && !o.contains("PASS. Ppk") && !o.contains("PASS: Ppk"), "{code} {o}{e}");
    }
    // The page says the same as the command.
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    assert!(page.contains("row 50 is named Average") && !page.contains("PASS. Ppk"), "{page}");
    let _ = std::fs::remove_dir_all(d);
}
