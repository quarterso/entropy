//! Which distribution fits (job 107): normal, lognormal, exponential and Weibull by maximum likelihood, ranked by AIC, each
//! tested with the Kolmogorov-Smirnov distance. The parameters come from the same data, so the usual table of that distance does
//! not apply: its p value is found by drawing samples from the fitted curve and fitting each again (a seeded bootstrap).

use crate::cli::{fail, flags};
use crate::curves::{DRAWS, Family};
use crate::groups::p_value;
use crate::quality_cli::{label, open};

const LEAST: usize = 20;
const MOST_DRAWN: usize = 5000;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy distfit FILE COLUMN [--seed N]";
    let (set, plain) = flags(args, &["--seed"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let seed = super::whole(&set, "--seed").unwrap_or(1);
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let Some(mut v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = v.len();
    if n < LEAST {
        println!("Not checked: {n} values. At least {LEAST} are needed to tell one shape from another.");
        return 5;
    }
    if super::flat(&v) {
        println!("Not checked: the values do not vary.");
        return 5;
    }
    v.sort_by(f64::total_cmp);
    let mut found: Vec<(Family, (f64, f64), f64, f64)> = vec![];
    for f in [Family::Normal, Family::Lognormal, Family::Exponential, Family::Weibull] {
        let Some(p) = f.fit(&v) else { continue };
        let k = if matches!(f, Family::Exponential) { 1. } else { 2. };
        let aic = 2. * k - 2. * f.log_likelihood(p, &v);
        if aic.is_finite() {
            found.push((f, p, aic, f.distance(p, &v)));
        }
    }
    found.sort_by(|a, b| a.2.total_cmp(&b.2));
    let Some(lowest) = found.first().map(|f| f.2) else {
        println!("Not checked: no distribution could be fitted to these numbers.");
        return 5;
    };
    println!("{}: {n} values, by AIC (lower is closer).", label(&s.columns[ix[0]]));
    if v[0] <= 0. {
        println!("note: there are values at or below 0, so lognormal, exponential and Weibull are not tried.");
    }
    let drawn = n <= MOST_DRAWN;
    let mut best: Option<&str> = None;
    for (f, p, aic, d) in &found {
        let what = f.said(*p);
        let test = if drawn {
            let chance = f.chance(*p, n, *d, seed);
            if chance >= 0.05 && best.is_none() {
                best = Some(f.name());
            }
            format!(", {}", p_value(chance))
        } else {
            String::new()
        };
        println!("  {}: {what}. AIC {:.2} (+{:.2}), distance {d:.4}{test}", f.name(), aic, aic - lowest);
    }
    let mut seen = v.clone();
    seen.dedup();
    if seen.len() < n / 2 {
        println!("note: many values repeat, as rounded readings do, and that alone can reject every smooth curve.");
    }
    if !drawn {
        println!("Not checked: whether any of them fits is tested for up to {MOST_DRAWN} values. Take a sample with entropy sample.");
        return 5;
    }
    println!("p is the share of {DRAWS} samples of the fitted curve that lie at least as far from it (seed {seed}). A distribution with p below 0.05 is rejected.");
    match best {
        Some(name) => {
            println!("Closest distribution that is not rejected: {name}. That is no proof that the values come from it.");
            0
        }
        None => {
            println!("None of these fits: each is rejected at 5 %.");
            1
        }
    }
}
