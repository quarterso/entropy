//! Logistic regression for pass or fail (job 72): maximum likelihood by Newton's method on centred and scaled columns, with
//! Wald errors, odds ratios and the likelihood ratio test. When the two results can be split apart by the columns there is no
//! finite best fit, and that is said.

use crate::cli::{fail, flags};
use crate::dist::chi2_upper;
use crate::groups::{bell, p_value};
use crate::quality_cli::open;
use crate::sheet::{nothing, short};

const Z: f64 = 1.959_964;

fn logistic(eta: f64) -> f64 {
    1. / (1. + (-eta).exp())
}

/// ln p of the result that was seen, without loss when p is near 0 or 1.
fn log_of(eta: f64, hit: bool) -> f64 {
    let e = if hit { -eta } else { eta };
    if e > 0. { -(e + (-e).exp().ln_1p()) } else { -e.exp().ln_1p() }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy logistic FILE RESULTCOLUMN --event WORD --on X1[,X2,...] [--at V1[,V2,...]]";
    let (set, plain) = flags(args, &["--event", "--on", "--at"]);
    let ([file, result], Some(event), Some(on)) = (plain.as_slice(), set.get("--event"), set.get("--on")) else { fail(U) };
    let event = event.trim();
    let xs: Vec<&str> = on.split(',').map(str::trim).collect();
    if xs.iter().any(|x| x.is_empty()) || event.is_empty() {
        fail(U);
    }
    let at: Option<Vec<f64>> = set.get("--at").map(|v| v.split(',').map(|x| x.trim().parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail("--at needs a number for each column of --on"))).collect());
    if at.as_ref().is_some_and(|a| a.len() != xs.len()) {
        fail("--at needs a number for each column of --on, in that order");
    }
    let wanted: Vec<&str> = std::iter::once(result.as_str()).chain(xs.iter().copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let mut hit: Vec<bool> = vec![];
    let mut other: Option<String> = None;
    for row in 0..s.rows {
        let w = s.columns[ix[0]].text(row).trim().to_string();
        if nothing(&w) {
            println!("Not checked: row {} has no result.", row + 1);
            return 5;
        }
        let is = w.eq_ignore_ascii_case(event);
        if !is {
            let first = other.get_or_insert_with(|| w.clone());
            if !first.eq_ignore_ascii_case(&w) {
                println!("Not checked: row {} has the result \"{w}\". There are to be two results, and {event} and {first} are there already.", row + 1);
                return 5;
            }
        }
        hit.push(is);
    }
    let n = hit.len();
    let events = hit.iter().filter(|h| **h).count();
    let Some(other) = other else {
        println!("Not checked: every row is {event}. Both results are needed.");
        return 5;
    };
    if events == 0 {
        println!("Not checked: no row is {event}. The other result is {other}.");
        return 5;
    }
    let mut x: Vec<Vec<f64>> = vec![];
    for i in &ix[1..] {
        let Some(v) = super::all_numbers(&s, *i) else { return 5 };
        x.push(v);
    }
    let names: Vec<&str> = ix[1..].iter().map(|i| s.columns[*i].name.as_str()).collect();
    let k = x.len();
    if n < k + 3 {
        println!("Not checked: {n} rows are too few for {k} columns.");
        return 5;
    }
    if let Some(j) = x.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", names[j]);
        return 5;
    }
    let mean: Vec<f64> = x.iter().map(|c| c.iter().sum::<f64>() / n as f64).collect();
    let sd: Vec<f64> = x.iter().zip(&mean).map(|(c, m)| (c.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n as f64).sqrt()).collect();
    let mut cols: Vec<Vec<f64>> = vec![vec![1.; n]];
    cols.extend((0..k).map(|j| x[j].iter().map(|v| (v - mean[j]) / sd[j]).collect::<Vec<f64>>()));
    let mut beta = vec![0.0_f64; k + 1];
    let split = "the columns split the two results apart, so no finite best fit exists and no coefficients can be given";
    let mut inverse: Option<Vec<Vec<f64>>> = None;
    for round in 0..100 {
        let eta: Vec<f64> = (0..n).map(|r| (0..=k).map(|j| beta[j] * cols[j][r]).sum::<f64>()).collect();
        // A fit that already puts every row on its side shows that the results are apart.
        if (0..n).all(|r| if hit[r] { eta[r] > 0. } else { eta[r] < 0. }) || beta.iter().any(|b| !(b.abs() <= 30.)) {
            println!("Not checked: {split}.");
            return 5;
        }
        let root: Vec<f64> = eta.iter().map(|e| (logistic(*e) * logistic(-*e)).max(1e-300).sqrt()).collect();
        let weighted: Vec<Vec<f64>> = cols.iter().map(|c| c.iter().zip(&root).map(|(v, w)| v * w).collect()).collect();
        let target: Vec<f64> = (0..n).map(|r| (if hit[r] { logistic(-eta[r]) } else { -logistic(eta[r]) }) / root[r]).collect();
        let step = match super::lsq::solve(&weighted, &target) {
            Ok(step) => step,
            Err(j) if round == 0 && j > 0 => {
                println!("Not checked: {} is a sum of the columns named before it (or nearly). Leave one out.", names[j - 1]);
                return 5;
            }
            Err(_) => {
                println!("Not checked: {split}.");
                return 5;
            }
        };
        beta.iter_mut().zip(&step.b).for_each(|(b, d)| *b += d);
        if step.b.iter().all(|d| d.abs() < 1e-9) {
            inverse = Some(step.inv);
            break;
        }
    }
    let Some(inv) = inverse else {
        println!("Not checked: {split} (the fit did not settle).");
        return 5;
    };
    // Back to the columns as they are: b = c' beta.
    let form = |c: &[f64]| {
        let value: f64 = c.iter().zip(&beta).map(|(c, b)| c * b).sum();
        let var: f64 = (0..=k).map(|i| (0..=k).map(|j| c[i] * inv[i][j] * c[j]).sum::<f64>()).sum();
        (value, var.max(0.).sqrt())
    };
    println!("Chance of {event} (against {other}): {events} of {n} rows are {event}.");
    println!("ln(p / (1 - p)) = intercept + the sum of coefficient times column.");
    let mut zero = vec![1.];
    zero.extend((0..k).map(|j| -mean[j] / sd[j]));
    let (b0, se0) = form(&zero);
    println!("  intercept: coefficient {}, std error {}, {}", short(b0), short(se0), p_value(bell(b0 / se0)));
    for j in 0..k {
        let mut c = vec![0.; k + 1];
        c[j + 1] = 1. / sd[j];
        let (b, se) = form(&c);
        println!("  {}: coefficient {}, std error {}, {}, odds ratio {} per 1 unit, 95 % interval {} to {}", names[j], short(b), short(se), p_value(bell(b / se)), short(b.exp()), short((b - Z * se).exp()), short((b + Z * se).exp()));
    }
    let eta: Vec<f64> = (0..n).map(|r| (0..=k).map(|j| beta[j] * cols[j][r]).sum::<f64>()).collect();
    let full: f64 = (0..n).map(|r| log_of(eta[r], hit[r])).sum();
    let share = events as f64 / n as f64;
    let none = events as f64 * share.ln() + (n - events) as f64 * (1. - share).ln();
    let ratio = (2. * (full - none)).max(0.);
    println!("All columns together: chi-square {} with {k} degrees of freedom, {}.", short(ratio), p_value(chi2_upper(ratio, k as f64)));
    let right = (0..n).filter(|r| (eta[*r] >= 0.) == hit[*r]).count();
    println!("At a chance of 0.5 the fit gives the right result for {right} of the {n} rows it was made from. Always giving the commoner result is right for {}.", events.max(n - events));
    if let Some(at) = at {
        let mut c = vec![1.];
        c.extend((0..k).map(|j| (at[j] - mean[j]) / sd[j]));
        let (e, se) = form(&c);
        println!("At {}: chance of {event} {:.4}, 95 % interval {:.4} to {:.4}", (0..k).map(|j| format!("{} = {}", names[j], short(at[j]))).collect::<Vec<_>>().join(", "), logistic(e), logistic(e - Z * se), logistic(e + Z * se));
        let outside = (0..k).any(|j| at[j] < x[j].iter().copied().fold(f64::INFINITY, f64::min) || at[j] > x[j].iter().copied().fold(f64::NEG_INFINITY, f64::max));
        if outside {
            println!("Not checked: that is outside the data, so the chance is an extrapolation.");
            return 5;
        }
    }
    0
}
