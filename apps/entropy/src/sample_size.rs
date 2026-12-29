//! The power of a two-sided test, and the number of values it needs: a mean against a target (or paired differences), two
//! means, or two rates. The means use the exact noncentral t; the rates use the normal approximation with the pooled rate
//! under no difference. The command line is in `jobs/power`.

use crate::dist::{nct_cdf, norm_cdf, norm_q};
use crate::groups::t_for;

/// More values than this are not looked for.
pub const MOST: u64 = 10_000_000;

/// The power of a t test with `n` values (in each group when there are two) for a true difference of `effect` standard deviations.
pub fn mean_power(n: u64, effect: f64, alpha: f64, two: bool) -> f64 {
    let n = n as f64;
    let (df, shift) = if two { (2. * n - 2., effect * (n / 2.).sqrt()) } else { (n - 1., effect * n.sqrt()) };
    let t = t_for(alpha, df);
    // So far beyond the limit of t every test finds it. With 2 values and a strict alpha that limit can be over 40 itself.
    if shift > 40. && shift > 40. * t {
        return 1.;
    }
    (1. - nct_cdf(t, df, shift)) + (1. - nct_cdf(t, df, -shift))
}

/// The power of the test of two rates with `n` items in each group.
pub fn rate_power(n: u64, p1: f64, p2: f64, alpha: f64) -> f64 {
    let n = n as f64;
    let mean = (p1 + p2) / 2.;
    let z = norm_q(1. - alpha / 2.) * (2. * mean * (1. - mean)).sqrt();
    let sd = (p1 * (1. - p1) + p2 * (1. - p2)).sqrt();
    let gap = (p1 - p2).abs() * n.sqrt();
    norm_cdf((gap - z) / sd) + norm_cdf((-gap - z) / sd)
}

/// The smallest n from 2 that reaches the power wanted. None when that is more than `MOST`.
pub fn need(power: &dyn Fn(u64) -> f64, wanted: f64) -> Option<u64> {
    let (mut low, mut high) = (1u64, 2u64);
    while power(high) < wanted {
        if high >= MOST {
            return None;
        }
        low = high;
        high = (high * 2).min(MOST);
    }
    while high - low > 1 {
        let m = low + (high - low) / 2;
        if power(m) < wanted { low = m } else { high = m }
    }
    Some(high)
}
