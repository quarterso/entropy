//! Single acceptance sampling plan by attributes (job 105): the smallest sample and acceptance number that accept a lot
//! at the AQL with at least 1 - alpha and at the LTPD with at most beta (binomial, NIST e-Handbook 6.2.3).

use crate::cli::{fail, flags};
use crate::groups::ln_gamma;
use crate::quality_cli::share;

/// The chance of at most c defectives in n drawn from a large lot with a share p defective.
fn accept(n: u64, c: u64, p: f64) -> f64 {
    (0..=c.min(n)).map(|d| (ln_gamma(n as f64 + 1.) - ln_gamma(d as f64 + 1.) - ln_gamma((n - d) as f64 + 1.) + d as f64 * p.ln() + (n - d) as f64 * (1. - p).ln()).exp()).sum::<f64>().min(1.)
}

fn plan(aql: f64, ltpd: f64, alpha: f64, beta: f64) -> Option<(u64, u64)> {
    const MOST: u64 = 100_000;
    for c in 0..=500 {
        if accept(MOST, c, ltpd) > beta {
            return None;
        }
        // The smallest n that holds the consumer's risk for this c.
        let (mut a, mut b) = (c, MOST);
        while b - a > 1 {
            let m = (a + b) / 2;
            if accept(m, c, ltpd) <= beta { b = m } else { a = m }
        }
        if accept(b, c, aql) >= 1. - alpha {
            return Some((b, c));
        }
    }
    None
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy sampling --aql 1% --ltpd 5% [--alpha 5%] [--beta 10%] [--inspected N --found D]";
    let (set, plain) = flags(args, &["--aql", "--ltpd", "--alpha", "--beta", "--inspected", "--found"]);
    if !plain.is_empty() {
        fail(U);
    }
    let (aql, ltpd) = (share(&set, "--aql"), share(&set, "--ltpd"));
    let alpha = if set.contains_key("--alpha") { share(&set, "--alpha") } else { 0.05 };
    let beta = if set.contains_key("--beta") { share(&set, "--beta") } else { 0.10 };
    if aql >= ltpd {
        fail("--aql must be below --ltpd");
    }
    let (inspected, found) = (super::whole(&set, "--inspected"), super::whole(&set, "--found"));
    if inspected.is_some() != found.is_some() {
        fail("--inspected and --found go together");
    }
    let Some((n, c)) = plan(aql, ltpd, alpha, beta) else {
        println!("Not checked: no plan up to 100000 items and an acceptance number of 500 holds both risks. Set the AQL and LTPD further apart.");
        return 5;
    };
    println!("Plan: inspect {n} items drawn at random; accept the lot with {c} or fewer defectives, reject with {} or more.", c + 1);
    println!("  chance of accepting at the AQL  {:.4} (at least {:.4} asked)", accept(n, c, aql), 1. - alpha);
    println!("  chance of accepting at the LTPD {:.4} (at most {:.4} asked)", accept(n, c, ltpd), beta);
    println!("Binomial: the lot is taken as at least 10 times the sample. This is not the ISO 2859 table.");
    match (inspected, found) {
        (Some(m), Some(d)) if m != n || d > m => {
            println!("Not checked: the plan is for exactly {n} items, and {m} were inspected with {d} defectives.");
            5
        }
        (Some(_), Some(d)) if d <= c => {
            println!("ACCEPT: {d} defectives, {c} allowed.");
            0
        }
        (Some(_), Some(d)) => {
            println!("REJECT: {d} defectives, {c} allowed.");
            1
        }
        _ => 0,
    }
}
