//! Normal probability plot (job 41): the sorted values against the normal quantiles of Filliben's plotting positions,
//! as in the NIST e-Handbook 1.3.3.21.

use super::Panel;
use crate::cli::{fail, flags};
use crate::dist::norm_q;
use crate::quality_cli::open;
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy probplot FILE COLUMN --svg NEW.svg";
    let (set, plain) = flags(args, &["--svg"]);
    let ([file, column], Some(svg)) = (plain.as_slice(), set.get("--svg")) else { fail(U) };
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let Some(mut v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = v.len();
    if n < 5 {
        println!("Not checked: {n} values. At least 5 are needed.");
        return 5;
    }
    v.sort_by(f64::total_cmp);
    if !(v[n - 1] > v[0]) {
        println!("Not checked: the values do not vary.");
        return 5;
    }
    let last = 0.5f64.powf(1. / n as f64);
    let q: Vec<f64> = (1..=n)
        .map(|i| norm_q(if i == 1 { 1. - last } else if i == n { last } else { (i as f64 - 0.3175) / (n as f64 + 0.365) }))
        .collect();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (mq, mv) = (mean(&q), mean(&v));
    let sqq: f64 = q.iter().map(|a| (a - mq).powi(2)).sum();
    let svv: f64 = v.iter().map(|a| (a - mv).powi(2)).sum();
    let sqv: f64 = q.iter().zip(&v).map(|(a, b)| (a - mq) * (b - mv)).sum();
    let (slope, r) = (sqv / sqq, sqv / (sqq * svv).sqrt());
    let cut = mv - slope * mq;
    println!("{n} values. Line through the plot: value = {} + {} x normal quantile. Correlation of the plot r = {r:.4}.", short(cut), short(slope));
    println!("Judge it by eye: points that bend away from the line are not normal. For a verdict: entropy normality.");
    super::picture(svg, &[Panel {
        title: format!("Normal probability plot of {column}"),
        x: "normal quantile".into(),
        y: column.to_string(),
        dots: q.iter().copied().zip(v.iter().copied()).collect(),
        lines: vec![vec![(q[0], cut + slope * q[0]), (q[n - 1], cut + slope * q[n - 1])]],
    }]);
    0
}
