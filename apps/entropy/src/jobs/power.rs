//! Power and sample size (job 66) for a two-sided test: a mean against a target (or paired differences), two means, or two
//! rates. The means use the exact noncentral t; the rates use the normal approximation with the pooled rate under no difference.

use crate::cli::{fail, flags};
use crate::quality_cli::{num, positive, share};
use crate::sample_size::{MOST, mean_power, need, rate_power};
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy power (one|two) --diff D --sd S | proportions --p1 P --p2 P   [--alpha 5%] [--power 80%] [--n N]";
    let (set, plain) = flags(args, &["--diff", "--sd", "--p1", "--p2", "--alpha", "--power", "--n"]);
    let [kind] = plain.as_slice() else { fail(U) };
    let alpha = if set.contains_key("--alpha") { share(&set, "--alpha") } else { 0.05 };
    let wanted = if set.contains_key("--power") { share(&set, "--power") } else { 0.8 };
    if set.contains_key("--power") && set.contains_key("--n") {
        fail("give --power to find n, or --n to find the power, not both");
    }
    if !(0.0001..=0.5).contains(&alpha) || !(0.5..=0.9999).contains(&wanted) {
        fail("--alpha is from 0.01% to 50%, and --power from 50% to 99.99%");
    }
    let n = super::whole(&set, "--n");
    if n.is_some_and(|n| !(2..=MOST).contains(&n)) {
        fail(&format!("--n is from 2 to {MOST}"));
    }
    let (power, what, each): (Box<dyn Fn(u64) -> f64>, String, &str) = match kind.as_str() {
        "one" | "two" => {
            let (Some(diff), Some(sd)) = (num(&set, "--diff"), positive(&set, "--sd")) else { fail(U) };
            if set.contains_key("--p1") || set.contains_key("--p2") {
                fail(U);
            }
            let effect = (diff / sd).abs();
            if !(effect > 0.) || !effect.is_finite() {
                fail("--diff is the difference to be found, and is not 0");
            }
            let two = kind.as_str() == "two";
            let what = format!("{} t test, two sided, difference {} with standard deviation {}", if two { "Two-sample" } else { "One-sample (or paired)" }, short(diff), short(sd));
            (Box::new(move |n| mean_power(n, effect, alpha, two)), what, if two { " in each group" } else { "" })
        }
        "proportions" => {
            if !set.contains_key("--p1") || !set.contains_key("--p2") || set.contains_key("--diff") || set.contains_key("--sd") {
                fail(U);
            }
            let (p1, p2) = (share(&set, "--p1"), share(&set, "--p2"));
            if p1 == p2 {
                fail("--p1 and --p2 are the same, so there is no difference to find");
            }
            let what = format!("Two rates, two sided, {} against {} (normal approximation)", short(p1), short(p2));
            (Box::new(move |n| rate_power(n, p1, p2, alpha)), what, " in each group")
        }
        _ => fail(U),
    };
    println!("{what}, alpha {}.", short(alpha));
    let n = match n {
        Some(n) => {
            println!("With n = {n}{each}: power {:.2} %.", 100. * power(n));
            n
        }
        None => {
            let Some(n) = need(&*power, wanted) else {
                println!("Not checked: more than {MOST}{each} would be needed.");
                return 5;
            };
            println!("Needed for power {} %: n = {n}{each} (power {:.2} %).", short(100. * wanted), 100. * power(n));
            n
        }
    };
    if kind.as_str() == "proportions" {
        let (p1, p2) = (share(&set, "--p1"), share(&set, "--p2"));
        if (n as f64) * p1.min(p2).min(1. - p1).min(1. - p2) < 5. {
            println!("note: fewer than 5 events (or non-events) are expected in a group, where this approximation is poor.");
        }
    }
    println!("This assumes independent values{}. Plan for losses: n counts usable results.", if kind.as_str() == "proportions" { "" } else { ", normal data and, for two groups, equal standard deviations" });
    0
}
