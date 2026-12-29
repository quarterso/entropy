//! Life data (job 95): a two-parameter Weibull fitted by maximum likelihood, with units that had not failed counted as still
//! running (right censored). The intervals come from the observed information, on the logarithm of each parameter.

use crate::cli::{fail, flags};
use crate::curves::weibull;
use crate::groups::ln_gamma;
use crate::quality_cli::{label, num, open, positive};
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy life FILE TIMECOLUMN [--status COLUMN --failed WORD --running WORD] [--b 10] [--at TIME]";
    let (set, plain) = flags(args, &["--status", "--failed", "--running", "--b", "--at"]);
    let [file, time] = plain.as_slice() else { fail(U) };
    let status = set.get("--status").copied();
    let words = (set.get("--failed").copied(), set.get("--running").copied());
    if status.is_some() != words.0.is_some() || status.is_some() != words.1.is_some() {
        fail("--status COLUMN, --failed WORD and --running WORD go together");
    }
    if words.0.zip(words.1).is_some_and(|(f, r)| f.trim().eq_ignore_ascii_case(r.trim())) {
        fail("--failed and --running need different words");
    }
    let share = num(&set, "--b").unwrap_or(10.);
    if !(share > 0. && share < 100.) {
        fail("--b is a percentage of units failed, above 0 and below 100 (10 for B10)");
    }
    let asked = positive(&set, "--at");
    let wanted: Vec<&str> = std::iter::once(time.as_str()).chain(status).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(t) = super::all_numbers(&s, ix[0]) else { return 5 };
    if let Some(i) = t.iter().position(|x| *x <= 0.) {
        println!("Not checked: row {} has a time of {}. Every time is above 0.", i + 1, short(t[i]));
        return 5;
    }
    let mut failed = vec![true; t.len()];
    if let (Some(_), (Some(f), Some(r))) = (status, words) {
        for (i, state) in failed.iter_mut().enumerate() {
            let w = s.columns[ix[1]].text(i).trim().to_string();
            if w.eq_ignore_ascii_case(r.trim()) {
                *state = false;
            } else if !w.eq_ignore_ascii_case(f.trim()) {
                println!("Not checked: row {} has the status \"{w}\", which is neither {f} nor {r}.", i + 1);
                return 5;
            }
        }
    }
    let (n, r) = (t.len(), failed.iter().filter(|f| **f).count());
    println!("{}: {n} units, {r} failed, {} still running.", label(&s.columns[ix[0]]), n - r);
    if status.is_none() {
        println!("note: every row is taken as a failure. When some units had not failed, give --status COLUMN --failed WORD --running WORD.");
    }
    let Some((shape, scale)) = weibull(&t, &failed) else {
        println!("Not checked: a Weibull needs at least 2 failures at different times.");
        return 5;
    };
    // The observed information of the scale (e) and the shape (b) at the best fit.
    let (mut zl, mut zll) = (0.0_f64, 0.0_f64);
    for x in &t {
        let l = (x / scale).ln();
        let z = (shape * l).exp();
        zl += z * l;
        zll += z * l * l;
    }
    let rf = r as f64;
    let (ee, bb, eb) = (rf * shape * shape / (scale * scale), rf / (shape * shape) + zll, -(shape / scale) * zl);
    let det = ee * bb - eb * eb;
    let range = |v: f64, var: f64| {
        let k = (1.959_964 * var.sqrt() / v).exp();
        format!("95 % interval {} to {}", short(v / k), short(v * k))
    };
    if det > 0. {
        println!("Weibull shape {}, {}", short(shape), range(shape, ee / det));
        println!("Weibull scale {}, {}", short(scale), range(scale, bb / det));
    } else {
        println!("Weibull shape {}, scale {}. No intervals can be given.", short(shape), short(scale));
    }
    let longest = t.iter().copied().fold(0.0_f64, f64::max);
    let past = |x: f64| if x > longest { " (past the longest time in the file, so an extrapolation)" } else { "" };
    let b = scale * (-(1. - share / 100.).ln()).powf(1. / shape);
    println!("B{} life: {} ({} % of units have failed by then){}", short(share), short(b), short(share), past(b));
    println!("Mean life: {}", short(scale * ln_gamma(1. + 1. / shape).exp()));
    if let Some(a) = asked {
        println!("Reliability at {}: {:.4} (the share still working){}", short(a), (-(a / scale).powf(shape)).exp(), past(a));
    }
    println!("Shape below 1: the failure rate falls with age. Above 1: it rises. The intervals are large-sample ones, and too narrow with few failures.");
    // What was asked for by name lies where nobody watched a unit.
    if asked.is_some_and(|a| a > longest) || set.contains_key("--b") && b > longest {
        println!("Not checked: that is past the longest time in the file, {}, and nothing shows that the units go on failing in the same way.", short(longest));
        return 5;
    }
    0
}
