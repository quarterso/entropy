//! The best settings from a fitted model (job 73): a full quadratic in all factors, and its highest or lowest point inside the
//! limits of the experiment. There is an answer only when the model explains the data and fits the repeated runs.

use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value, t_for};
use crate::quality_cli::{label, open};
use crate::sheet::short;

/// 1, each factor, each square and each pair, for codes from -1 to 1.
fn terms(c: &[f64]) -> Vec<f64> {
    let k = c.len();
    let mut x = vec![1.];
    x.extend(c);
    x.extend(c.iter().map(|c| c * c));
    x.extend((0..k).flat_map(|i| (i + 1..k).map(move |j| c[i] * c[j])));
    x
}

/// Solves a x = b by elimination. None when it has no single answer.
fn linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let size = a.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    for i in 0..n {
        let p = (i..n).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        if !(a[p][i].abs() > 1e-12 * size) {
            return None;
        }
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..n {
            let m = a[r][i] / a[i][i];
            for c in i..n {
                a[r][c] -= m * a[i][c];
            }
            b[r] -= m * b[i];
        }
    }
    for i in (0..n).rev() {
        b[i] = (b[i] - (i + 1..n).map(|c| a[i][c] * b[c]).sum::<f64>()) / a[i][i];
    }
    Some(b)
}

/// The point from -1 to 1 in every factor where the quadratic is highest (sign 1) or lowest (sign -1). Every factor is at an
/// end or free, and with the free ones the slope is 0: so all such points are worked out and the best is taken.
fn best(b: &[f64], k: usize, sign: f64) -> Vec<f64> {
    let value = |c: &[f64]| sign * terms(c).iter().zip(b).map(|(x, b)| x * b).sum::<f64>();
    // The second slopes: twice the square terms, and the pair terms.
    let mut h = vec![vec![0.; k]; k];
    let mut at = 1 + 2 * k;
    for i in 0..k {
        h[i][i] = 2. * b[1 + k + i];
        for j in i + 1..k {
            h[i][j] = b[at];
            h[j][i] = b[at];
            at += 1;
        }
    }
    let mut top = vec![-1.; k];
    for code in 0..3usize.pow(k as u32) {
        let how: Vec<usize> = (0..k).map(|i| code / 3usize.pow(i as u32) % 3).collect();
        let free: Vec<usize> = (0..k).filter(|i| how[*i] == 2).collect();
        let mut c: Vec<f64> = how.iter().map(|w| match w { 0 => -1., 1 => 1., _ => 0. }).collect();
        if !free.is_empty() {
            let a: Vec<Vec<f64>> = free.iter().map(|i| free.iter().map(|j| h[*i][*j]).collect()).collect();
            // The free ones stand at 0 here, so they add nothing.
            let r: Vec<f64> = free.iter().map(|i| -(b[1 + i] + (0..k).map(|j| h[*i][j] * c[j]).sum::<f64>())).collect();
            let Some(z) = linear(a, r) else { continue };
            if z.iter().any(|z| !(z.abs() <= 1.)) {
                continue;
            }
            free.iter().zip(&z).for_each(|(i, z)| c[*i] = *z);
        }
        if value(&c) > value(&top) {
            top = c;
        }
    }
    top
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy optimum FILE YCOLUMN --on A[,B...] --want max|min";
    let (set, plain) = flags(args, &["--on", "--want"]);
    let ([file, y], Some(on), Some(want)) = (plain.as_slice(), set.get("--on"), set.get("--want").copied()) else { fail(U) };
    let sign = match want {
        "max" => 1.,
        "min" => -1.,
        _ => fail("--want is max or min"),
    };
    let on = super::listed(on, U);
    let k = on.len();
    if k > 8 {
        fail("at most 8 factors");
    }
    let wanted: Vec<&str> = std::iter::once(y.as_str()).chain(on.iter().copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let mut cols: Vec<Vec<f64>> = vec![];
    for i in &ix {
        let Some(v) = super::all_numbers(&s, *i) else { return 5 };
        cols.push(v);
    }
    let name = |i: usize| label(&s.columns[ix[i]]);
    if let Some(j) = cols.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", name(j));
        return 5;
    }
    let y = cols.remove(0);
    let n = y.len();
    let q = terms(&vec![0.; k]).len();
    if n <= q {
        println!("Not checked: {n} runs. A quadratic in {k} factors has {q} numbers and needs at least {}.", q + 1);
        return 5;
    }
    let ends: Vec<(f64, f64)> = cols.iter().map(|c| (c.iter().copied().fold(f64::INFINITY, f64::min), c.iter().copied().fold(f64::NEG_INFINITY, f64::max))).collect();
    let codes: Vec<Vec<f64>> = (0..n).map(|r| cols.iter().zip(&ends).map(|(c, (a, b))| ((c[r] - a) - (b - c[r])) / (b - a)).collect()).collect();
    let x: Vec<Vec<f64>> = codes.iter().map(|c| terms(c)).collect();
    let by_term: Vec<Vec<f64>> = (0..q).map(|j| x.iter().map(|r| r[j]).collect()).collect();
    let Ok(fit) = super::lsq::solve(&by_term, &y) else {
        println!("Not checked: these runs cannot give a full quadratic. Each factor needs three settings or more, and the pairs must be varied together. See entropy design --goal optimum.");
        return 5;
    };
    let says = |x: &[f64]| x.iter().zip(&fit.b).map(|(x, b)| x * b).sum::<f64>();
    let lean = |x: &[f64]| (0..q).map(|i| (0..q).map(|j| x[i] * fit.inv[i][j] * x[j]).sum::<f64>()).sum::<f64>();
    let sse: f64 = x.iter().zip(&y).map(|(x, y)| (y - says(x)).powi(2)).sum();
    let mean = y.iter().sum::<f64>() / n as f64;
    let sst: f64 = y.iter().map(|y| (y - mean).powi(2)).sum();
    if !sst.is_finite() || !sse.is_finite() || fit.b.iter().any(|b| !b.is_finite()) {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    let df = (n - q) as f64;
    let exact = sse <= 1e-20 * sst;
    println!("{}: a full quadratic in {k} {} from {n} runs, R squared {:.4}.", name(0), if k == 1 { "factor" } else { "factors" }, 1. - sse / sst);
    if !exact {
        let f = (sst - sse).max(0.) / (q - 1) as f64 / (sse / df);
        let p = f_luck(f, (q - 1) as f64, df);
        println!("  model: F = {}, {}", short(f), p_value(p));
        if p >= 0.05 {
            println!("Not checked: the model explains no more than scatter would, so it has no best settings to give.");
            return 5;
        }
        // Runs at one setting show the scatter alone. What the model misses beyond that is lack of fit.
        let mut same: Vec<(usize, Vec<f64>)> = vec![];
        for r in 0..n {
            match same.iter().position(|s| cols.iter().all(|c| c[s.0] == c[r])) {
                Some(i) => same[i].1.push(y[r]),
                None => same.push((r, vec![y[r]])),
            }
        }
        let pure: f64 = same.iter().map(|s| { let m = s.1.iter().sum::<f64>() / s.1.len() as f64; s.1.iter().map(|v| (v - m).powi(2)).sum::<f64>() }).sum();
        let (pure_df, miss_df) = ((n - same.len()) as f64, same.len() as f64 - q as f64);
        if pure_df > 0. && miss_df > 0. {
            let missed = (sse - pure).max(0.);
            let p = if pure > 1e-20 * sst { f_luck(missed / miss_df / (pure / pure_df), miss_df, pure_df) } else if missed > 1e-20 * sst { 0. } else { 1. };
            println!("  lack of fit against the repeated runs: {}", p_value(p));
            if p < 0.05 {
                println!("Not checked: the repeated runs show that a quadratic does not fit, so its best point would be wrong. Look at a smaller region.");
                return 5;
            }
        } else {
            println!("  lack of fit: not tested, it needs repeated runs and more settings than the model has numbers");
        }
    }
    let c = best(&fit.b, k, sign);
    let z = terms(&c);
    let far = x.iter().map(|x| lean(x)).fold(0.0_f64, f64::max);
    if lean(&z) > far * (1. + 1e-9) {
        println!("Not checked: the {} point of the model lies in a corner that no run came near, and the model is not used there.", if sign > 0. { "highest" } else { "lowest" });
        return 5;
    }
    let ys = says(&z);
    println!("{} of the model inside the limits of the runs:", if sign > 0. { "Highest point" } else { "Lowest point" });
    let mut edge = vec![];
    for i in 0..k {
        let (a, b) = ends[i];
        let at = if c[i] == -1. { a } else if c[i] == 1. { b } else { a + (b - a) * (c[i] + 1.) / 2. };
        println!("  {} = {}", name(i + 1), short(at));
        if c[i].abs() == 1. {
            edge.push(name(i + 1));
        }
    }
    if exact {
        println!("  {} = {}", name(0), short(ys));
        println!("Not checked: the runs lie exactly on the model, so they give no measure of scatter for an interval.");
        return 5;
    }
    let half = t_for(0.05, df) * (sse / df * (1. + lean(&z))).sqrt();
    println!("  {} = {}, 95 % prediction interval of one run {} to {}", name(0), short(ys), short(ys - half), short(ys + half));
    if !edge.is_empty() {
        println!("note: {} at the end of the range that was run. A better point may lie beyond it, where nothing is known.", if edge.len() == 1 { format!("{} is", edge[0]) } else { format!("{} are", edge.join(", ")) });
    }
    println!("Make some runs at these settings before you rely on them. The errors are taken as independent, normal and of one size.");
    0
}
