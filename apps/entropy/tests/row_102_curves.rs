//! Row 102, capability of values that are not normal: the exponential and the Weibull curve, whose points and indices no test
//! looked at. `curve_study.rs` has the lognormal one.
//!
//! The values are 100 quantiles of each curve at (i - 0.5) / 100, rounded to four decimals: -10 ln(1 - p) for the exponential one, and
//! 10 (-ln(1 - p))^(1 / shape) for the Weibull ones. Every expected number is worked out by python3 -I with its standard library alone:
//! - The mean of the exponential values is 9.965384. It is the parameter of greatest likelihood.
//! - The shape and scale come from the largest likelihood itself, searched by golden section and then by Newton's steps: 1.5107636 and
//!   9.9968208 for the shape 1.5, and 3.0215276 and 9.9984120 for the shape 3. Entropy halves the interval of the slope, another way.
//! - The points are the closed forms: -m ln(q) and scale (-ln q)^(1 / shape), with q = 0.9986501, 0.5 and 0.0013499 above.
//! - The indices are by hand from these: Ppu = (U - median) / (high - median), Ppl = (median - L) / (median - low) and
//!   Pp = (U - L) / (high - low). By Z-scores, z has the share of the curve beyond the limit (math.erfc), over 3 and over 6.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::curves::Family;

fn quantiles(at: impl Fn(f64) -> f64) -> Vec<f64> {
    (1..=100).map(|i| (at((f64::from(i) - 0.5) / 100.) * 1e4).round() / 1e4).collect()
}

fn exponential() -> Vec<f64> {
    quantiles(|p| -10. * (1. - p).ln())
}

fn weibull(shape: f64) -> Vec<f64> {
    quantiles(|p| 10. * (-(1. - p).ln()).powf(1. / shape))
}

/// The values in an order without a drift: every 37th of the sorted ones.
fn file(v: &[f64]) -> String {
    let rows: String = (0..100).map(|i| format!("{},{}\n", i + 1, v[i * 37 % 100])).collect();
    format!("id,gap\n{rows}")
}

/// What one method gives for the limits.
struct Want {
    method: &'static str,
    pp: f64,
    ppl: f64,
    ppu: f64,
}

fn limits(curve: &str, v: &[f64], least: &str, most: &str, points: [f64; 3], share: f64, wants: [Want; 2]) {
    let d = folder("102-limits");
    let f = put(&d, "g.csv", &file(v));
    for w in wants {
        let ppk = w.ppl.min(w.ppu);
        // Just under the index that comes out it is a PASS, and just above it a FAIL.
        for (required, code) in [(ppk - 1e-4, 0), (ppk + 1e-4, 1)] {
            let (got, o, e) = entropy(&d, &["nonnormal", &f, "gap", "--least", least, "--most", most, "--dist", curve, "--method", w.method, "--required", &required.to_string()]);
            assert_eq!(got, code, "{curve} {}: {o}{e}", w.method);
            for (label, want) in [("Pp ", w.pp), ("Ppl", w.ppl), ("Ppu", w.ppu), ("Ppk", ppk)] {
                near(field(&o, label), want, 2e-6, label);
            }
            for (label, want) in ["0.135 % point ", "median ", "99.865 % point "].into_iter().zip(points) {
                near(after(&o, label), want, 1e-5, label);
            }
            near(field(&o, "outside the limits by the curve:"), share, 1e-5, "share beyond, in percent");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_exponential_curve_gives_the_points_and_indices_worked_out_outside() {
    limits("exponential", &exponential(), "0.02", "60", [0.013461340, 6.907477823, 65.848529164], 0.443255997, [
        Want { method: "percentile", pp: 0.911064604, ppl: 0.999051546, ppu: 0.900773247 },
        Want { method: "zscore", pp: 0.948978000, ppl: 0.959128098, ppu: 0.938827902 },
    ]);
}

#[test]
fn the_weibull_curve_gives_the_points_and_indices_worked_out_outside() {
    let (shape, scale) = Family::Weibull.fit(&weibull(1.5)).unwrap();
    near(shape, 1.5107635878, 1e-7, "shape");
    near(scale, 9.9968207733, 1e-7, "scale");
    limits("weibull", &weibull(1.5), "0.2", "45", [0.126053137, 7.843349785, 34.887370487], 0.277032026, [
        Want { method: "percentile", pp: 1.288788901, ppl: 0.990418035, ppu: 1.373932176 },
        Want { method: "zscore", pp: 1.103920742, ppl: 0.927006349, ppu: 1.280835136 },
    ]);
    // A curve that is nearly even on both sides.
    limits("weibull", &weibull(3.), "1.2", "30", [1.122734413, 8.856270553, 18.678162882], 0.165032895, [
        Want { method: "percentile", pp: 1.640518205, ppl: 0.990009022, ppu: 2.152714440 },
        Want { method: "zscore", pp: 1.662783437, ppl: 0.979418217, ppu: 2.346148656 },
    ]);
}

/// Without --dist the closest curve is taken, by the smallest AIC. For the exponential values it is 661.82 with one parameter, and 663.82
/// for the Weibull curve with two. For the Weibull values it is 621.01, and 637.60 lognormal, 641.79 exponential and 648.64 normal.
#[test]
fn the_closest_curve_is_found_and_the_study_gives_the_same_index() {
    let d = folder("102-closest");
    for (name, v, most, ppu, high) in [("exponential", exponential(), "100", 1.579417402, 65.848529164), ("Weibull", weibull(1.5), "60", 1.928583430, 34.887370487)] {
        let f = put(&d, &format!("{name}.csv"), &file(&v));
        let (code, o, e) = entropy(&d, &["nonnormal", &f, "gap", "--most", most]);
        assert!(code == 0 && o.contains(&format!("100 values, {name} curve.")) && o.contains("PASS: Ppk"), "{code} {o}{e}");
        near(field(&o, "Ppk"), ppu, 2e-6, name);
        let (code, o, e) = entropy(&d, &["study", &f, "gap", "--most", most, "--curve", "closest", "--json"]);
        let j: serde_json::Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o}{e}"));
        assert_eq!((code, j["result"].as_str(), j["curve"]["name"].as_str()), (0, Some("PASS"), Some(name)), "{o}{e}");
        near(j["curve"]["percentile"]["ppk"].as_f64().unwrap(), ppu, 1e-7, name);
        near(j["curve"]["point_99_865"].as_f64().unwrap(), high, 1e-6, name);
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The largest of the Weibull values is 30.392, over a limit of 30, and Ppk is (30 - 7.84335) / (34.88737 - 7.84335) = 0.81928. A part
/// beyond its limit was seen, so it is a FAIL also where 0.5 is asked for. `entropy nonnormal` said Not checked there, and `entropy
/// study` FAIL.
#[test]
fn a_value_beyond_a_limit_is_a_fail_whatever_the_curve_says() {
    let d = folder("102-beyond");
    let f = put(&d, "g.csv", &file(&weibull(1.5)));
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "gap", "--most", "30", "--required", "0.5"]);
    assert!(code == 1 && o.contains("FAIL: 1 of 100 values is beyond the limits. Ppk is 0.81928"), "{code} {o}{e}");
    let (code, o, e) = entropy(&d, &["study", &f, "gap", "--most", "30", "--required", "0.5", "--curve", "weibull"]);
    assert!(code == 1 && o.starts_with("FAIL. 1 of 100 values is beyond the limits."), "{code} {o}{e}");
    // The same without a curve: an exponential one is rejected by values around 10 with a shape of 3.
    let f = put(&d, "h.csv", &file(&weibull(3.)));
    let (code, o, e) = entropy(&d, &["nonnormal", &f, "gap", "--most", "17", "--dist", "exponential"]);
    assert!(code == 1 && o.contains("FAIL: 1 of 100 values is beyond the limits. No curve gives an index"), "{code} {o}{e}");
    let (code, o, _) = entropy(&d, &["nonnormal", &f, "gap", "--most", "18", "--dist", "exponential"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
    let _ = std::fs::remove_dir_all(d);
}
