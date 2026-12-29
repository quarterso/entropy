//! Multivariate control chart, Hotelling's T squared (job 100): single rows, or subgroups with --by. The limits are those for
//! the same data that the mean and the covariance come from (phase 1): a beta curve for single rows, an F curve for subgroups. With subgroups the scatter inside them is judged too.

use super::Panel;
use crate::cli::{fail, flags};
use crate::groups::{beta, f_luck};
use crate::quality_cli::share;
use crate::sheet::{nothing, short};

/// The place where `luck`, which falls from 1 to 0, comes down to alpha.
pub(super) fn limit(luck: &dyn Fn(f64) -> f64, alpha: f64, mut b: f64) -> f64 {
    let mut a = 0.;
    while luck(b) > alpha && b < 1e15 {
        b *= 2.;
    }
    for _ in 0..200 {
        let m = (a + b) / 2.;
        if luck(m) > alpha { a = m } else { b = m }
    }
    (a + b) / 2.
}

/// The lower triangle L with L L' = a. None when a column of `a` is (nearly) a sum of those before it.
fn root(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let p = a.len();
    let mut l = vec![vec![0.; p]; p];
    for i in 0..p {
        for j in 0..=i {
            let rest = a[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>();
            if i == j {
                if !(rest > 1e-12 * a[i][i]) {
                    return None;
                }
                l[i][i] = rest.sqrt();
            } else {
                l[i][j] = rest / l[j][j];
            }
        }
    }
    Some(l)
}

/// The scatter of each subgroup against the pooled one, from the sums of squares and products inside each: the trace of
/// S^-1 A, which is large when a subgroup scatters more in some direction, and |A / v| / |S| (the generalised variance over the
/// pooled one), which is small when it scatters less in some direction. NaN where a subgroup has no determinant.
fn scatter(sums: &[Vec<Vec<f64>>], v: usize) -> Option<Vec<(f64, f64)>> {
    let p = sums.first()?.len();
    let free = (sums.len() * v) as f64;
    let pooled: Vec<Vec<f64>> = (0..p).map(|i| (0..p).map(|j| sums.iter().map(|a| a[i][j]).sum::<f64>() / free).collect()).collect();
    let l = root(&pooled)?;
    let size = |l: &[Vec<f64>]| (0..p).map(|i| 2. * l[i][i].ln()).sum::<f64>();
    let whole = size(&l);
    // The columns of the inverse of L: the trace of S^-1 A is the sum of c' A c over its rows.
    let mut inv = vec![vec![0.; p]; p];
    for c in 0..p {
        for i in c..p {
            let e = if i == c { 1. } else { 0. };
            inv[i][c] = (e - (c..i).map(|k| l[i][k] * inv[k][c]).sum::<f64>()) / l[i][i];
        }
    }
    Some(sums.iter().map(|a| {
        let trace = inv.iter().map(|w| (0..p).map(|i| (0..p).map(|j| w[i] * a[i][j] * w[j]).sum::<f64>()).sum::<f64>()).sum::<f64>();
        let det = root(a).map_or(f64::NAN, |r| (size(&r) - p as f64 * (v as f64).ln() - whole).exp());
        (trace, det)
    }).collect())
}

/// The most of the trace and the least of the generalised variance that a steady process passes, each in a share `each` of
/// subgroups. Neither depends on the true mean or covariance, so both are read off 400000 subgroups of drawn normal values,
/// pooled m at a time as the data are. None when so few would lie beyond that the limit is not known.
fn scatter_limits(p: usize, m: usize, v: usize, each: f64) -> Option<(f64, f64)> {
    let runs = 400_000usize.div_ceil(m);
    let beyond = (each * (runs * m) as f64).round() as usize;
    if beyond < 100 {
        return None;
    }
    let mut draws = super::Draws(1);
    let (mut traces, mut dets) = (Vec::with_capacity(runs * m), Vec::with_capacity(runs * m));
    let mut row = vec![0.; p];
    for _ in 0..runs {
        let mut sums = vec![vec![vec![0.; p]; p]; m];
        for a in &mut sums {
            for _ in 0..v {
                // Box and Muller: two even draws give one normal value.
                row.iter_mut().for_each(|x| *x = (-2. * draws.even().ln()).sqrt() * (2. * std::f64::consts::PI * draws.even()).cos());
                for i in 0..p {
                    for j in 0..p {
                        a[i][j] += row[i] * row[j];
                    }
                }
            }
        }
        for (t, d) in scatter(&sums, v)? {
            traces.push(t);
            dets.push(d);
        }
    }
    traces.sort_unstable_by(f64::total_cmp);
    dets.sort_unstable_by(f64::total_cmp);
    Some((traces[traces.len() - 1 - beyond], dets[beyond]))
}

/// What the subgroups say of the scatter inside them.
struct Inside {
    traces: Vec<f64>,
    limit: f64,
    /// The points with more scatter than the limit, and those with less.
    more: Vec<usize>,
    less: Vec<usize>,
    /// Why less scatter could not be judged.
    open: Option<String>,
}

/// Judges the scatter inside subgroups of `n` rows. Err: why it cannot be judged at all.
fn inside(off: &[Vec<f64>], points: &[(String, Vec<usize>)], n: usize, alpha: f64) -> Result<Inside, String> {
    let (p, m, v) = (off.len(), points.len(), n - 1);
    if p > 12 || v * p * p > 20_000 {
        return Err("so many columns and rows in a subgroup are too many for it here".into());
    }
    let sums: Vec<Vec<Vec<f64>>> = points.iter().map(|q| (0..p).map(|i| (0..p).map(|j| q.1.iter().map(|r| off[i][*r] * off[j][*r]).sum::<f64>()).collect()).collect()).collect();
    let found = scatter(&sums, v).ok_or("the columns are (nearly) sums of one another inside the subgroups")?;
    let Some((limit, least)) = scatter_limits(p, m, v, alpha / 2.) else { return Err(format!("a false alarm in {} % of points is too rare for the limits that are drawn here", short(alpha * 100.))) };
    if found.iter().any(|f| !f.0.is_finite()) {
        return Err("the numbers are too large or too small".into());
    }
    let more = (0..m).filter(|k| found[*k].0 > limit).collect();
    let (mut less, mut open) = (vec![], None);
    if v < p {
        open = Some(format!("whether a subgroup scatters less than the others needs subgroups of {} rows or more", p + 1));
    } else {
        less = (0..m).filter(|k| found[*k].1 < least).collect();
        if let Some(k) = (0..m).find(|k| !found[*k].1.is_finite()) {
            open = Some(format!("the rows of {} are all the same in a column, or lie on one line, so its scatter cannot be compared. Were the values rounded or copied?", points[k].0));
        }
    }
    Ok(Inside { traces: found.iter().map(|f| f.0).collect(), limit, more, less, open })
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy t2 FILE --on A,B[,C...] [--by SUBGROUP] [--alpha 0.27%] [--svg NEW.svg]";
    let (set, plain) = flags(args, &["--on", "--by", "--alpha", "--svg"]);
    let ([file], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let on = super::listed(on, U);
    let p = on.len();
    if p < 2 {
        fail("--on needs two or more columns. For one column use entropy control");
    }
    let alpha = if set.contains_key("--alpha") { share(&set, "--alpha") } else { 0.0027 };
    let wanted: Vec<&str> = on.iter().copied().chain(set.get("--by").copied()).collect();
    let Some((s, ix)) = crate::quality_cli::open(file, &wanted) else { return 5 };
    let mut cols: Vec<Vec<f64>> = vec![];
    for i in &ix[..p] {
        let Some(v) = super::all_numbers(&s, *i) else { return 5 };
        cols.push(v);
    }
    let names: Vec<&str> = ix[..p].iter().map(|i| s.columns[*i].name.as_str()).collect();
    let rows = cols[0].len();
    if let Some(j) = cols.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", names[j]);
        return 5;
    }
    // The rows of each point, and what it is called.
    let mut points: Vec<(String, Vec<usize>)> = vec![];
    if let Some(g) = ix.get(p) {
        for r in 0..rows {
            let w = s.group(&s.columns[*g], r).trim().to_string();
            if nothing(&w) {
                println!("Not checked: row {} has no {}.", r + 1, s.columns[*g].name);
                return 5;
            }
            match points.iter().position(|q| q.0 == w) {
                Some(i) => points[i].1.push(r),
                None => points.push((w, vec![r])),
            }
        }
    } else {
        points = (0..rows).map(|r| (format!("row {}", r + 1), vec![r])).collect();
    }
    let grouped = ix.len() > p;
    let (m, n) = (points.len(), points.first().map_or(0, |q| q.1.len()));
    if grouped && (n < 2 || points.iter().any(|q| q.1.len() != n)) {
        println!("Not checked: every subgroup needs the same number of rows, 2 or more.");
        return 5;
    }
    let least = if grouped { 10 } else { (5 * p).max(20) };
    if m < least {
        println!("Not checked: {m} {}. At least {least} are needed (this program's own choice).", if grouped { "subgroups" } else { "rows" });
        return 5;
    }
    let mean = |v: &[f64], at: &[usize]| at.iter().map(|r| v[*r]).sum::<f64>() / at.len() as f64;
    let every: Vec<usize> = (0..rows).collect();
    let middle: Vec<f64> = cols.iter().map(|c| mean(c, &every)).collect();
    // What scatters: single rows about the mean of all, or rows of a subgroup about its own mean.
    let mut off = cols.clone();
    for (c, col) in cols.iter().enumerate() {
        for q in &points {
            let centre = if grouped { mean(col, &q.1) } else { middle[c] };
            q.1.iter().for_each(|r| off[c][*r] = col[*r] - centre);
        }
    }
    let free = if grouped { m * (n - 1) } else { m - 1 };
    if free < p + 1 {
        println!("Not checked: too few rows for {p} columns.");
        return 5;
    }
    let inv = match super::lsq::solve(&off, &off[0]) {
        Ok(f) => f.inv,
        Err(j) => {
            println!("Not checked: {} is a sum of the columns named before it (or nearly), or does not vary inside the subgroups. Leave it out.", names[j]);
            return 5;
        }
    };
    let (pf, mf, nf) = (p as f64, m as f64, n as f64);
    let (top, basis) = if grouped {
        let d2 = free as f64 - pf + 1.;
        (pf * (mf - 1.) * (nf - 1.) / d2 * limit(&|f| f_luck(f, pf, d2), alpha, 1.), format!("F with {p} and {} degrees of freedom", short(d2)))
    } else {
        let b = (mf - pf - 1.) / 2.;
        ((mf - 1.).powi(2) / mf * limit(&|x| 1. - beta(pf / 2., b, x), alpha, 1.), format!("beta with {} and {}", short(pf / 2.), short(b)))
    };
    let mut t2 = vec![];
    let mut out: Vec<(usize, usize)> = vec![];
    for (k, q) in points.iter().enumerate() {
        let z: Vec<f64> = (0..p).map(|c| mean(&cols[c], &q.1) - middle[c]).collect();
        // The inverse of the covariance times z, without the number of rows in the subgroup.
        let pull: Vec<f64> = (0..p).map(|i| free as f64 * (0..p).map(|j| inv[i][j] * z[j]).sum::<f64>()).collect();
        let t = nf * z.iter().zip(&pull).map(|(a, b)| a * b).sum::<f64>();
        if t > top {
            // How much T squared falls when a column is left out: the column that says most.
            let part = |c: usize| pull[c].powi(2) / inv[c][c];
            let most = (1..p).fold(0, |a, c| if part(c) > part(a) { c } else { a });
            out.push((k, most));
        }
        t2.push(t);
    }
    if !top.is_finite() || t2.iter().any(|t| !t.is_finite()) {
        println!("Not checked: the numbers are too large or too small.");
        return 5;
    }
    let within = grouped.then(|| inside(&off, &points, n, alpha));
    println!("T squared chart of {}: {m} {}.", names.join(", "), if grouped { format!("subgroups of {n}") } else { "single rows".to_string() });
    println!("  upper limit {} ({basis}, a false alarm in {} % of points)", short(top), short(alpha * 100.));
    println!("  largest T squared {}", short(t2.iter().copied().fold(0., f64::max)));
    if let Some(svg) = set.get("--svg") {
        let line: Vec<(f64, f64)> = t2.iter().enumerate().map(|(i, t)| ((i + 1) as f64, *t)).collect();
        let mut panels = vec![Panel { title: format!("T squared of {}, limit {}", names.join(", "), short(top)), x: "point".into(), y: "T squared".into(), dots: line.clone(), lines: vec![line, vec![(1., 0.), (1., top), (mf, top)]] }];
        if let Some(Ok(w)) = &within {
            let line: Vec<(f64, f64)> = w.traces.iter().enumerate().map(|(i, t)| ((i + 1) as f64, *t)).collect();
            panels.push(Panel { title: format!("Scatter inside the subgroups (trace), limit {}", short(w.limit)), x: "point".into(), y: "trace".into(), dots: line.clone(), lines: vec![line, vec![(1., 0.), (1., w.limit), (mf, w.limit)]] });
        }
        super::picture(svg, &panels);
    }
    for (k, c) in &out {
        println!("  above the limit: {}, T squared = {}, most by {}", points[*k].0, short(t2[*k]), names[*c]);
    }
    println!("The limit is for looking back at these points, from which the mean and covariance come. New points need a limit of their own. The values are taken as jointly normal and independent, which is not checked here.");
    let (mut changed, mut open) = (0, None);
    match &within {
        None => {}
        Some(Err(why)) => open = Some(why.clone()),
        Some(Ok(w)) => {
            println!("Scatter inside the subgroups: trace of S^-1 A, upper limit {} (from drawn normal values; more or less scatter than the limits is a false alarm in {} % of points).", short(w.limit), short(alpha * 100.));
            let sd = |c: usize, at: &[usize], free: usize| (at.iter().map(|r| off[c][*r].powi(2)).sum::<f64>() / free as f64).sqrt();
            let told = |k: usize| (0..p).map(|c| format!("{} {} (all: {})", names[c], short(sd(c, &points[k].1, n - 1)), short(sd(c, &every, free)))).collect::<Vec<_>>().join(", ");
            for k in &w.more {
                println!("  more scatter: {}, trace = {}. Standard deviations inside it: {}", points[*k].0, short(w.traces[*k]), told(*k));
            }
            for k in &w.less {
                println!("  less scatter: {}. Standard deviations inside it: {}", points[*k].0, told(*k));
            }
            changed = (0..m).filter(|k| w.more.contains(k) || w.less.contains(k)).count();
            if changed > 0 {
                println!("The limit of the means comes from the scatter inside all subgroups, so look for the cause of the changed scatter first.");
            }
            open = w.open.clone();
        }
    }
    if let Some(why) = &open {
        println!("Not checked: the scatter inside the subgroups was not judged whole: {why}.");
    }
    if out.is_empty() {
        println!("No point is above the limit.");
    } else {
        println!("{} of {m} points above the limit.", out.len());
    }
    if grouped && within.as_ref().is_some_and(Result::is_ok) {
        println!("{changed} of {m} subgroups with a changed scatter.");
    }
    if !out.is_empty() || changed > 0 {
        1
    } else if open.is_some() {
        5
    } else {
        0
    }
}
