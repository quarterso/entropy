//! Trend, season and forecast (job 80): a straight trend and one level for each place in the season, by least squares, with the
//! 95 % prediction interval of each forecast. When the residuals still follow one another there is no forecast.

use super::Panel;
use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value, t_for, t_luck};
use crate::quality_cli::{label, open};
use crate::sheet::short;

/// The columns for step t (from 0): 1, the time about its middle, and the season with levels that add up to 0.
fn terms(t: usize, mid: f64, season: usize) -> Vec<f64> {
    let mut x = vec![1., t as f64 - mid];
    let at = t % season;
    x.extend((0..season - 1).map(|j| if at == season - 1 { -1. } else if at == j { 1. } else { 0. }));
    x
}

fn left_over(x: &[Vec<f64>], b: &[f64], y: &[f64]) -> Vec<f64> {
    (0..y.len()).map(|r| y[r] - x.iter().zip(b).map(|(c, b)| c[r] * b).sum::<f64>()).collect()
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy forecast FILE COLUMN --season N --ahead N [--time COLUMN] [--svg NEW.svg]   (--season 1: no season)";
    let (set, plain) = flags(args, &["--season", "--ahead", "--time", "--svg"]);
    let ([file, column], Some(season), Some(ahead)) = (plain.as_slice(), super::whole(&set, "--season"), super::whole(&set, "--ahead")) else { fail(U) };
    if !(1..=400).contains(&season) || !(1..=1000).contains(&ahead) {
        fail("--season is from 1 to 400 rows, and --ahead from 1 to 1000");
    }
    let (m, ahead) = (season as usize, ahead as usize);
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(set.get("--time").copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(y) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = y.len();
    if n < 3 * m || n < m + 11 {
        println!("Not checked: {n} rows. At least {} are needed: three seasons, and 10 rows more than there are numbers to fit.", (3 * m).max(m + 11));
        return 5;
    }
    if n > 100_000 || n * m * m > 2_000_000_000 {
        println!("Not checked: {n} rows with a season of {m} are more than is fitted here. Average the rows into longer steps first (entropy align --every).");
        return 5;
    }
    if let Some(i) = ix.get(1) {
        let Some(t) = super::all_numbers(&s, *i) else { return 5 };
        let step = (t[n - 1] - t[0]) / (n - 1) as f64;
        if !(step > 0.) || t.windows(2).any(|w| !(w[1] > w[0]) || (w[1] - w[0]) > 1.5 * step || (w[1] - w[0]) < 0.5 * step) {
            println!("Not checked: {} does not go up in even steps, so a row is missing, doubled or out of order.", s.columns[*i].name);
            return 5;
        }
    } else if let Some(w) = super::testruns::uneven(&s, &ix) {
        // Nobody named the column of time, and the rows are taken as equally spaced.
        println!("Not checked: {w}. The rows are taken as equally spaced, and these are not.");
        return 5;
    }
    if super::flat(&y) {
        println!("Not checked: {} does not vary.", s.columns[ix[0]].name);
        return 5;
    }
    let mid = (n - 1) as f64 / 2.;
    let rows: Vec<Vec<f64>> = (0..n).map(|t| terms(t, mid, m)).collect();
    let k = m + 1;
    let x: Vec<Vec<f64>> = (0..k).map(|j| rows.iter().map(|r| r[j]).collect()).collect();
    let Ok(fit) = super::lsq::solve(&x, &y) else {
        println!("Not checked: the trend and the season cannot be told apart in these rows.");
        return 5;
    };
    let rest = left_over(&x, &fit.b, &y);
    let sse: f64 = rest.iter().map(|e| e * e).sum();
    let mean = y.iter().sum::<f64>() / n as f64;
    let sst: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    if !sst.is_finite() || !sse.is_finite() {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    let df = (n - k) as f64;
    println!("{}: {n} rows, a straight trend{}.", label(&s.columns[ix[0]]), if m > 1 { format!(" and a season of {m} rows") } else { String::new() });
    let exact = sse <= 1e-20 * sst;
    if exact {
        println!("  trend: {} for each row", short(fit.b[1]));
        println!("Not checked: the rows lie exactly on the trend and season, so they give no measure of scatter for a forecast.");
        return 5;
    }
    let var = sse / df;
    let se = (var * fit.inv[1][1]).sqrt();
    println!("  trend: {} for each row, std error {}, {}", short(fit.b[1]), short(se), p_value(t_luck(fit.b[1] / se, df)));
    if m > 1 {
        let mut levels: Vec<f64> = fit.b[2..].to_vec();
        levels.push(-fit.b[2..].iter().sum::<f64>());
        levels.iter().enumerate().for_each(|(j, l)| println!("  season, place {}: {}", j + 1, short(*l)));
        if let Ok(bare) = super::lsq::solve(&x[..2], &y) {
            let without: f64 = left_over(&x[..2], &bare.b, &y).iter().map(|e| e * e).sum();
            let f = (without - sse).max(0.) / (m - 1) as f64 / var;
            println!("  season as a whole: F = {}, {}", short(f), p_value(f_luck(f, (m - 1) as f64, df)));
        }
    }
    println!("  residual standard deviation {} on {} degrees of freedom", short(var.sqrt()), short(df));
    let next = rest.windows(2).map(|w| w[0] * w[1]).sum::<f64>() / sse;
    println!("  residuals one row apart: r = {}", short(next));
    if next.abs() > 1.959964 / (n as f64).sqrt() {
        println!("Not checked: the residuals follow one another (r beyond +-{}), so a straight trend with a fixed season does not describe these rows, and the interval of a forecast would be wrong.", short(1.959964 / (n as f64).sqrt()));
        return 5;
    }
    // A season that grows or fades leaves residuals that come back one season later. With a fixed season they lean below 0.
    if m > 1 {
        let back = rest.windows(m + 1).map(|w| w[0] * w[m]).sum::<f64>() / sse;
        println!("  residuals one season apart: r = {}", short(back));
        if back > 1.959964 / (n as f64).sqrt() {
            println!("Not checked: the residuals come back after a season (r above {}), so the season grows, fades or changes, and a fixed one gives a wrong forecast.", short(1.959964 / (n as f64).sqrt()));
            return 5;
        }
    }
    let t95 = t_for(0.05, df);
    let mut line: Vec<(f64, f64)> = vec![];
    let (mut low, mut high) = (vec![], vec![]);
    println!("Forecast, with the 95 % prediction interval of each row:");
    for h in 1..=ahead {
        let z = terms(n + h - 1, mid, m);
        let f: f64 = z.iter().zip(&fit.b).map(|(z, b)| z * b).sum();
        let lean: f64 = (0..k).map(|i| (0..k).map(|j| z[i] * fit.inv[i][j] * z[j]).sum::<f64>()).sum();
        let half = t95 * (var * (1. + lean)).sqrt();
        println!("  row {}: {}, {} to {}", n + h, short(f), short(f - half), short(f + half));
        let at = (n + h) as f64;
        line.push((at, f));
        low.push((at, f - half));
        high.push((at, f + half));
    }
    if ahead > n / 2 {
        println!("note: this looks ahead over more than half the length of the record. Nothing in the data says that the trend goes on that long.");
    }
    println!("It holds only while the trend and the season stay as they were.");
    if let Some(svg) = set.get("--svg") {
        let seen: Vec<(f64, f64)> = y.iter().enumerate().map(|(i, v)| ((i + 1) as f64, *v)).collect();
        super::picture(svg, &[Panel { title: format!("{}, forecast of {ahead} rows", label(&s.columns[ix[0]])), x: "row".into(), y: s.columns[ix[0]].name.clone(), dots: vec![], lines: vec![seen, line, low, high] }]);
    }
    0
}
