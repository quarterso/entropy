//! Survival with units still running: the Kaplan-Meier estimate with Greenwood's variance, its interval on the scale of
//! log(-log), the median life, and for two groups the log-rank test.

use crate::cli::{fail, flags};
use crate::dist::chi2_upper;
use crate::groups::p_value;
use crate::quality_cli::{label, open};
use crate::sheet::short;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Step {
    pub time: f64,
    pub at_risk: usize,
    pub failed: usize,
    pub survive: f64,
    pub low: f64,
    pub high: f64,
}

/// One step for each time at which something failed. `units`: the time, and whether it failed then.
pub(super) fn estimate(units: &[(f64, bool)]) -> Vec<Step> {
    let mut times: Vec<f64> = units.iter().filter(|u| u.1).map(|u| u.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let (mut s, mut sum, mut out) = (1.0f64, 0.0f64, vec![]);
    for t in times {
        let at_risk = units.iter().filter(|u| u.0 >= t).count();
        let failed = units.iter().filter(|u| u.1 && u.0 == t).count();
        let (n, d) = (at_risk as f64, failed as f64);
        s *= 1. - d / n;
        if n > d {
            sum += d / (n * (n - d));
        }
        let (low, high) = if s > 0. && s < 1. {
            let k = (1.959_964 * sum.sqrt() / s.ln().abs()).exp();
            (s.powf(k), s.powf(1. / k))
        } else {
            (s, s)
        };
        out.push(Step { time: t, at_risk, failed, survive: s, low, high });
    }
    out
}

/// The log-rank test of two groups: its chi-square, with one degree of freedom. None when nothing can be told apart.
pub(super) fn log_rank(a: &[(f64, bool)], b: &[(f64, bool)]) -> Option<f64> {
    let mut times: Vec<f64> = a.iter().chain(b).filter(|u| u.1).map(|u| u.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let (mut excess, mut var) = (0.0f64, 0.0f64);
    for t in times {
        let risk = |g: &[(f64, bool)]| g.iter().filter(|u| u.0 >= t).count() as f64;
        let failed = |g: &[(f64, bool)]| g.iter().filter(|u| u.1 && u.0 == t).count() as f64;
        let (na, nb, da, db) = (risk(a), risk(b), failed(a), failed(b));
        let (n, d) = (na + nb, da + db);
        excess += da - d * na / n;
        if n > 1. {
            var += d * (na / n) * (nb / n) * (n - d) / (n - 1.);
        }
    }
    (var > 0.).then(|| excess * excess / var)
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy survival FILE TIMECOLUMN [--status COLUMN --failed WORD --running WORD] [--by GROUP]";
    let (set, plain) = flags(args, &["--status", "--failed", "--running", "--by"]);
    let [file, time] = plain.as_slice() else { fail(U) };
    let status = set.get("--status").copied();
    let words = (set.get("--failed").copied(), set.get("--running").copied());
    if status.is_some() != words.0.is_some() || status.is_some() != words.1.is_some() {
        fail("--status COLUMN, --failed WORD and --running WORD go together");
    }
    let by = set.get("--by").copied();
    let wanted: Vec<&str> = std::iter::once(time.as_str()).chain(status).chain(by).collect();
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
    let group_at = by.map(|_| ix[ix.len() - 1]);
    let mut groups: Vec<(String, Vec<(f64, bool)>)> = vec![];
    for i in 0..t.len() {
        let name = group_at.map_or_else(|| "All units".to_string(), |g| s.columns[g].text(i).trim().to_string());
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push((t[i], failed[i])),
            None => groups.push((name, vec![(t[i], failed[i])])),
        }
    }
    if groups.len() > 12 {
        println!("Not checked: {} groups. At most 12 are shown.", groups.len());
        return 5;
    }
    println!("Kaplan-Meier survival of {}.", label(&s.columns[ix[0]]));
    if status.is_none() {
        println!("note: every row is taken as a failure. When some units had not failed, give --status COLUMN --failed WORD --running WORD.");
    }
    let mut code = 0;
    for (name, units) in &groups {
        let steps = estimate(units);
        let n_failed = units.iter().filter(|u| u.1).count();
        println!("\n{name}: {} units, {n_failed} failed, {} still running.", units.len(), units.len() - n_failed);
        if steps.is_empty() {
            println!("Not checked: nothing failed, so no curve can be given.");
            code = 5;
            continue;
        }
        println!("  {:>12}  {:>8}  {:>7}  {:>9}  95 % interval", "time", "at risk", "failed", "surviving");
        for p in &steps {
            println!("  {:>12}  {:>8}  {:>7}  {:>9.4}  {:.4} to {:.4}", short(p.time), p.at_risk, p.failed, p.survive, p.low, p.high);
        }
        match steps.iter().find(|p| p.survive <= 0.5) {
            Some(p) => println!("Median life: {}", short(p.time)),
            None => println!("Median life: not reached, more than half are still surviving."),
        }
    }
    if let [a, b] = groups.as_slice() {
        match log_rank(&a.1, &b.1) {
            Some(x) => {
                let p = chi2_upper(x, 1.);
                println!("\nLog-rank test of {} against {}: chi-square {}, {}. {}", a.0, b.0, short(x), p_value(p), if p < 0.05 { "A difference is shown." } else { "No difference is shown." });
                if p < 0.05 {
                    code = code.max(1);
                }
            }
            None => println!("\nNot checked: the log-rank test has nothing to compare."),
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_still_running_leaves_the_group_at_risk_without_a_step() {
        let s = estimate(&[(1., true), (2., false), (3., true), (4., false)]);
        assert_eq!(s.iter().map(|p| (p.time, p.at_risk, p.failed, p.survive)).collect::<Vec<_>>(), [(1., 4, 1, 0.75), (3., 2, 1, 0.375)]);
    }
}
