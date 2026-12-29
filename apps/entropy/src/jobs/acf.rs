//! Lag plot and autocorrelation plot of one column (job 42).

use super::Panel;
use crate::cli::{fail, flags};
use crate::quality_cli::open;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy acf FILE COLUMN --svg NEW.svg [--max-lag K]";
    let (set, plain) = flags(args, &["--max-lag", "--svg"]);
    let ([file, column], Some(svg)) = (plain.as_slice(), set.get("--svg")) else { fail(U) };
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = v.len();
    if n < 8 {
        println!("Not checked: {n} values. At least 8 are needed.");
        return 5;
    }
    if let Some(w) = super::testruns::uneven(&s, &ix) {
        println!("Not checked: {w}. The rows are taken as equally spaced, and these are not.");
        return 5;
    }
    let most = super::whole(&set, "--max-lag").map_or((n / 4).min(40), |k| k as usize);
    if most == 0 || most > n / 2 {
        fail(&format!("--max-lag is from 1 to {}", n / 2));
    }
    let m = v.iter().sum::<f64>() / n as f64;
    let all: f64 = v.iter().map(|x| (x - m).powi(2)).sum();
    if super::flat(&v) || !(all > 0.) {
        println!("Not checked: the values do not vary.");
        return 5;
    }
    let r: Vec<f64> = (1..=most).map(|k| (0..n - k).map(|t| (v[t] - m) * (v[t + k] - m)).sum::<f64>() / all).collect();
    let band = 1.959964 / (n as f64).sqrt();
    println!("  lag     r");
    r.iter().enumerate().for_each(|(k, r)| println!("  {:>4}  {r:.4}{}", k + 1, if r.abs() > band { "  outside the band" } else { "" }));
    println!("95 % band for random values: +-{band:.4}. Rows are taken in the order of the file, equally spaced.");
    let end = most as f64 + 0.5;
    let mut lines = vec![vec![(0.5, 0.), (end, 0.)], vec![(0.5, band), (end, band)], vec![(0.5, -band), (end, -band)]];
    lines.extend(r.iter().enumerate().map(|(k, r)| vec![((k + 1) as f64, 0.), ((k + 1) as f64, *r)]));
    super::picture(svg, &[
        Panel { title: format!("Lag plot of {column}"), x: "value".into(), y: "next".into(), dots: v.windows(2).map(|w| (w[0], w[1])).collect(), lines: vec![] },
        Panel { title: format!("Autocorrelation of {column}, 95 % band"), x: "lag".into(), y: "r".into(), dots: r.iter().enumerate().map(|(k, r)| ((k + 1) as f64, *r)).collect(), lines },
    ]);
    0
}
