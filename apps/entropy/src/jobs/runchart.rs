//! Run chart with runs tests (job 36): runs about the median (clusters, mixtures) and runs up or down (trends,
//! oscillation), with the normal approximation that Minitab uses.

use super::Panel;
use crate::cli::{fail, flags};
use crate::dist::norm_cdf;
use crate::groups::p_value;
use crate::quality_cli::open;
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy runchart FILE COLUMN [--time COLUMN] [--svg NEW.svg]";
    let (set, plain) = flags(args, &["--time", "--svg"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(set.get("--time").copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(mut v) = super::all_numbers(&s, ix[0]) else { return 5 };
    if let Some(t) = ix.get(1) {
        let Some(t) = super::all_numbers(&s, *t) else { return 5 };
        let mut order: Vec<usize> = (0..v.len()).collect();
        order.sort_by(|a, b| t[*a].total_cmp(&t[*b]));
        v = order.iter().map(|i| v[*i]).collect();
    }
    let n = v.len();
    if n < 10 {
        println!("Not checked: {n} values. At least 10 are needed (this program's own choice).");
        return 5;
    }
    let mut sorted = v.clone();
    sorted.sort_by(f64::total_cmp);
    let median = crate::tidy::median(&sorted);
    let above: Vec<bool> = v.iter().map(|x| *x > median).collect();
    let m = above.iter().filter(|a| **a).count();
    if m == 0 || m == n {
        println!("Not checked: all values are on one side of the median.");
        return 5;
    }
    let runs = 1 + above.windows(2).filter(|w| w[0] != w[1]).count();
    let (nf, two) = (n as f64, 2. * m as f64 * (n - m) as f64);
    let expect = 1. + two / nf;
    let spread = (two * (two - nf) / (nf * nf * (nf - 1.))).sqrt();
    // A value that repeats the one before it goes neither up nor down: it is left out of the second test.
    let mut moved = v.clone();
    moved.dedup();
    let k = moved.len();
    if k < 10 || !(spread > 0.) {
        println!("Not checked: too few values differ from the one before.");
        return 5;
    }
    let up: Vec<bool> = moved.windows(2).map(|w| w[1] > w[0]).collect();
    let turns = 1 + up.windows(2).filter(|w| w[0] != w[1]).count();
    let expect2 = (2. * k as f64 - 1.) / 3.;
    let spread2 = ((16. * k as f64 - 29.) / 90.).sqrt();
    let z1 = (runs as f64 - expect) / spread;
    let z2 = (turns as f64 - expect2) / spread2;
    println!("{n} values, median {}.", short(median));
    println!("Runs about the median: {runs}, expected {}.", short(expect));
    println!("  clustering {}, mixtures {}", p_value(norm_cdf(z1)), p_value(norm_cdf(-z1)));
    println!("Runs up or down: {turns}, expected {} ({} repeats left out).", short(expect2), n - k);
    println!("  trend {}, oscillation {}", p_value(norm_cdf(z2)), p_value(norm_cdf(-z2)));
    if let Some(svg) = set.get("--svg") {
        let line: Vec<(f64, f64)> = v.iter().enumerate().map(|(i, x)| ((i + 1) as f64, *x)).collect();
        super::picture(svg, &[Panel { title: format!("Run chart of {column}, median {}", short(median)), x: "order".into(), y: column.to_string(), dots: line.clone(), lines: vec![line, vec![(1., median), (nf, median)]] }]);
    }
    let found: Vec<&str> = [("clustering", norm_cdf(z1)), ("mixtures", norm_cdf(-z1)), ("trend", norm_cdf(z2)), ("oscillation", norm_cdf(-z2))].iter().filter(|x| x.1 < 0.05).map(|x| x.0).collect();
    if found.is_empty() {
        println!("No pattern shown at 5 %.");
        0
    } else {
        println!("Pattern at 5 %: {}.", found.join(", "));
        1
    }
}
