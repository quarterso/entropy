//! Equivalence test (job 62): two one-sided t tests (TOST) at 5 %. Two groups (Welch), or one column against a target.

use crate::cli::{fail, flags};
use crate::groups::{p_value, t_for, t_luck};
use crate::quality_cli::{num, open, positive};
use crate::sheet::short;

/// How often a t of `t` or more comes by luck.
fn above(t: f64, df: f64) -> f64 {
    let tail = t_luck(t, df) / 2.;
    if t >= 0. { tail } else { 1. - tail }
}

fn mean_var(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    (m, v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.))
}

pub(super) fn run(args: &[String]) -> i32 {
    /// The fewest values of each group for a PASS, as `nominal` has it.
    const LEAST: usize = 5;
    const U: &str = "usage: entropy equivalence FILE COLUMN --margin D (--by GROUP | --target X)";
    let (set, plain) = flags(args, &["--margin", "--by", "--target"]);
    let ([file, column], Some(margin)) = (plain.as_slice(), positive(&set, "--margin")) else { fail(U) };
    let (by, target) = (set.get("--by").copied(), num(&set, "--target"));
    if by.is_some() == target.is_some() {
        fail(U);
    }
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(by).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let (diff, se, df, what, fewest) = if let Some(target) = target {
        if v.len() < 2 {
            println!("Not checked: fewer than 2 values.");
            return 5;
        }
        if super::flat(&v) {
            println!("Not checked: the values do not vary.");
            return 5;
        }
        let (m, var) = mean_var(&v);
        let n = v.len() as f64;
        (m - target, (var / n).sqrt(), n - 1., format!("mean of {column} minus the target {}", short(target)), v.len())
    } else {
        let mut names: Vec<String> = vec![];
        let mut groups: Vec<Vec<f64>> = vec![];
        for (r, x) in v.iter().enumerate() {
            let w = s.group(&s.columns[ix[1]], r).trim().to_string();
            if crate::sheet::nothing(&w) {
                println!("Not checked: row {} has no group.", r + 1);
                return 5;
            }
            let k = names.iter().position(|n| *n == w).unwrap_or_else(|| {
                names.push(w.clone());
                groups.push(vec![]);
                names.len() - 1
            });
            groups[k].push(*x);
        }
        if names.len() != 2 || names[0].eq_ignore_ascii_case(&names[1]) || groups.iter().any(|g| g.len() < 2) {
            println!("Not checked: two groups with 2 or more values each are needed. Found: {}.", names.join(", "));
            return 5;
        }
        if groups.iter().all(|g| super::flat(g)) {
            println!("Not checked: the values do not vary.");
            return 5;
        }
        let ((m1, v1), (m2, v2)) = (mean_var(&groups[0]), mean_var(&groups[1]));
        let (a, b) = (v1 / groups[0].len() as f64, v2 / groups[1].len() as f64);
        let df = (a + b).powi(2) / (a * a / (groups[0].len() as f64 - 1.) + b * b / (groups[1].len() as f64 - 1.));
        (m2 - m1, (a + b).sqrt(), df, format!("mean of {} minus mean of {}", names[1], names[0]), groups[0].len().min(groups[1].len()))
    };
    if !(se > 0.) || !se.is_finite() {
        println!("Not checked: the values do not vary.");
        return 5;
    }
    let low = above((diff + margin) / se, df);
    let high = above((margin - diff) / se, df);
    let half = t_for(0.10, df) * se;
    println!("{what}: {}", short(diff));
    println!("  90 % interval {} to {}, margin -{} to {}, df {}", short(diff - half), short(diff + half), short(margin), short(margin), short(df));
    println!("  above -margin: {}. below +margin: {}.", p_value(low), p_value(high));
    if low < 0.05 && high < 0.05 && fewest < LEAST {
        println!("Not checked: {fewest} values{}, and this program passes from {LEAST} (its own choice). So few can lie close together by luck.", if by.is_some() { " in a group" } else { "" });
        5
    } else if low < 0.05 && high < 0.05 {
        println!("PASS: equivalent within the margin (both one-sided tests at 5 %).");
        0
    } else {
        println!("FAIL: equivalence within the margin is not shown.");
        1
    }
}
