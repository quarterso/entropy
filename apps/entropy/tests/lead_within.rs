//! The spread within subgroups by the average range (R-bar) and by the average standard deviation (S-bar), beside the pooled one.
#![cfg(feature = "sql")]

mod gaps_common;

use entropy::capability::{Method, Within, capability_with};
use entropy::control::control_with;
use gaps_common::{entropy, field, folder, long, numbers, put};

/// The 105 part gaps by the average range, as published at
/// https://support.sas.com/documentation/cdl/en/qcug/63922/HTML/default/qcug_shewhart_a0000003824.htm: mean 259.667, sigma 13.1028,
/// Cp 0.38160, CPL 0.50032, CPU 0.26288, Cpk 0.26288, X-bar limits 242.087 and 277.246, upper limit of the ranges 64.4419. Our d2 has
/// three decimals (2.326), so the indices agree to 1e-4, the X-bar limits to 0.002 and the limit of the ranges to 0.005.
#[test]
fn the_published_numbers_by_r_bar() {
    let (v, g) = numbers();
    let c = capability_with(&v, Some(&g), Some(240.), Some(270.), Within::RangeBar).unwrap();
    let near = |a: f64, b: f64, by: f64| assert!((a - b).abs() < by, "{a} is not {b}");
    assert_eq!(c.method, Method::RangeBar);
    near(c.mean, 259.667, 5e-4);
    near(c.within, 13.1028, 5e-4);
    near(c.cp.unwrap(), 0.38160, 1e-4);
    near(c.cpl.unwrap(), 0.50032, 1e-4);
    near(c.cpu.unwrap(), 0.26288, 1e-4);
    near(c.cpk.unwrap(), 0.26288, 1e-4);
    let k = control_with(&v, Some(&g), &[], Within::RangeBar).unwrap();
    near(k.panels[0].lcl[0], 242.087, 2e-3);
    near(k.panels[0].ucl[0], 277.246, 2e-3);
    near(k.panels[1].center[0], 30.4762, 1e-3);
    near(k.panels[1].ucl[0], 64.4419, 5e-3);
    assert_eq!(k.panels[1].lcl[0], 0.);
}

/// By S-bar the same gaps give 12.71203, Cp 0.39333 and Cpk 0.27096, worked out with python3 (not published).
#[test]
fn the_same_gaps_by_s_bar() {
    let (v, g) = numbers();
    let c = capability_with(&v, Some(&g), Some(240.), Some(270.), Within::SdBar).unwrap();
    assert!((c.within - 12.71203).abs() < 1e-4 && (c.cp.unwrap() - 0.39333).abs() < 1e-4 && (c.cpk.unwrap() - 0.27096).abs() < 1e-4, "{c:?}");
}

/// The way is chosen by name and printed. What has no subgroups, or a name that is none, is refused.
#[test]
fn the_way_is_chosen_by_name_and_printed() {
    let d = folder("lead-within");
    let f = put(&d, "gaps.csv", &long());
    let ask = |more: &[&str]| entropy(&d, &[&["capability", f.as_str(), "gap", "--least", "240", "--most", "270"][..], more].concat());
    for (name, cpk, said) in [("pooled", 0.282, "pooled standard deviation"), ("rbar", 0.263, "R-bar"), ("sbar", 0.271, "S-bar")] {
        let (code, out, err) = ask(&["--by", "sample", "--within", name]);
        assert_eq!(code, 1, "{name}: {out}{err}");
        assert!(field(&out, "Cpk") == cpk && out.contains(said), "{name}: {out}");
    }
    for bad in [&["--within", "rbar"][..], &["--by", "sample", "--within", "median"]] {
        let (code, out, err) = ask(bad);
        assert!(code == 2 && !out.contains("Cpk"), "{bad:?}: {out}{err}");
    }
    let (_, out, _) = entropy(&d, &["control", &f, "gap", "--by", "sample", "--within", "rbar"]);
    assert!(out.contains("R-bar") && out.contains("277.245"), "{out}");
    let _ = std::fs::remove_dir_all(d);
}
