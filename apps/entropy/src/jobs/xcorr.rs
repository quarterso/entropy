//! Cross-correlation of two signals (job 86). At lag k, X now is held against Y k rows later.

use crate::cli::{fail, flags};
use crate::quality_cli::open;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy xcorr FILE XCOLUMN YCOLUMN [--max-lag K]";
    let (set, plain) = flags(args, &["--max-lag"]);
    let [file, xc, yc] = plain.as_slice() else { fail(U) };
    let Some((s, ix)) = open(file, &[xc.as_str(), yc.as_str()]) else { return 5 };
    let (Some(x), Some(y)) = (super::all_numbers(&s, ix[0]), super::all_numbers(&s, ix[1])) else { return 5 };
    let n = x.len();
    if n < 8 {
        println!("Not checked: {n} rows. At least 8 are needed.");
        return 5;
    }
    if let Some(w) = super::testruns::uneven(&s, &ix) {
        println!("Not checked: {w}. The rows are taken as equally spaced, and these are not.");
        return 5;
    }
    let most = super::whole(&set, "--max-lag").map_or((n / 4).min(20), |k| k as usize);
    if most == 0 || most > n / 2 {
        fail(&format!("--max-lag is from 1 to {}", n / 2));
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (mx, my) = (mean(&x), mean(&y));
    let sxx: f64 = x.iter().map(|a| (a - mx).powi(2)).sum();
    let syy: f64 = y.iter().map(|a| (a - my).powi(2)).sum();
    if super::flat(&x) || super::flat(&y) || !(sxx > 0. && syy > 0.) {
        println!("Not checked: a signal does not vary.");
        return 5;
    }
    let at = |k: i64| -> f64 {
        (0..n).filter_map(|t| usize::try_from(t as i64 + k).ok().filter(|u| *u < n).map(|u| (x[t] - mx) * (y[u] - my))).sum::<f64>() / (sxx * syy).sqrt()
    };
    let mut best = (0i64, at(0));
    println!("  lag     r");
    for k in -(most as i64)..=most as i64 {
        let r = at(k);
        println!("  {k:>4}  {r:.4}");
        if r.abs() > best.1.abs() {
            best = (k, r);
        }
    }
    let way = match best.0 {
        0 => "the two move together with no delay".to_string(),
        k if k > 0 => format!("{yc} follows {xc} by {k} rows"),
        k => format!("{xc} follows {yc} by {} rows", -k),
    };
    println!("Largest: r = {:.4} at lag {}: {way}.", best.1, best.0);
    println!("About 95 % of unrelated, random signals stay within +-{:.4} at one lag. Rows are taken as equally spaced in time.", 1.959964 / (n as f64).sqrt());
    0
}
