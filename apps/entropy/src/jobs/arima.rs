//! ARIMA models of a series (job 82): the exact likelihood through a Kalman filter, as R's arima works it out, the autocorrelations of
//! what is left over, and a forecast with its interval. A model whose residuals still follow one another gives no forecast.

use super::Panel;
use crate::cli::{fail, flags};
use crate::groups::p_value;
use crate::quality_cli::{label, open};
use crate::sheet::short;

const MOST: usize = 20_000;
const MOST_ORDER: usize = 5;

#[derive(Clone, Debug)]
struct Model {
    ar: Vec<f64>,
    ma: Vec<f64>,
    mean: f64,
}

struct Seen {
    log: f64,
    /// The variance of the shocks, with the divisor n.
    var: f64,
    /// What each value was off its forecast from those before it, in units of the shocks.
    rest: Vec<f64>,
    /// The state behind the last value.
    state: Vec<f64>,
}

/// Partial autocorrelations inside of -1 and 1 into coefficients: every such model is steady (Monahan 1984).
fn steady(raw: &[f64]) -> Vec<f64> {
    let mut a: Vec<f64> = vec![];
    for r in raw.iter().map(|r| r.tanh()) {
        let old = a.clone();
        let k = old.len();
        a = (0..k).map(|i| old[i] - r * old[k - 1 - i]).collect();
        a.push(r);
    }
    a
}

fn times(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = a.len();
    (0..n).map(|i| (0..n).map(|j| (0..n).map(|k| a[i][k] * b[k][j]).sum()).collect()).collect()
}

/// The filter over a series. None when the numbers run away.
fn filter(y: &[f64], m: &Model) -> Option<Seen> {
    let r = m.ar.len().max(m.ma.len() + 1);
    let ar = |i: usize| m.ar.get(i).copied().unwrap_or(0.);
    let shock: Vec<f64> = (0..r).map(|i| if i == 0 { 1. } else { m.ma.get(i - 1).copied().unwrap_or(0.) }).collect();
    let step: Vec<Vec<f64>> = (0..r).map(|i| (0..r).map(|j| if j == 0 { ar(i) } else if j == i + 1 { 1. } else { 0. }).collect()).collect();
    // The spread of the state before the first value: P = T P T' + R R', by doubling.
    let mut p: Vec<Vec<f64>> = (0..r).map(|i| (0..r).map(|j| shock[i] * shock[j]).collect()).collect();
    let mut a = step.clone();
    for _ in 0..64 {
        let turned: Vec<Vec<f64>> = (0..r).map(|i| (0..r).map(|j| a[j][i]).collect()).collect();
        let more = times(&times(&a, &p), &turned);
        let mut grown = 0f64;
        for i in 0..r {
            for j in 0..r {
                grown = grown.max(more[i][j].abs());
                p[i][j] += more[i][j];
            }
        }
        if !grown.is_finite() || p[0][0] > 1e12 {
            return None;
        }
        if grown < 1e-15 * p[0][0] {
            break;
        }
        a = times(&a, &a);
    }
    let mut state = vec![0.; r];
    let (mut sum, mut logs, mut rest, mut gain, mut f, mut settled) = (0f64, 0f64, Vec::with_capacity(y.len()), vec![0f64; r], 0f64, false);
    for y in y {
        if !settled {
            let now = p[0][0];
            if !(now > 0.) {
                return None;
            }
            gain = (0..r).map(|i| (ar(i) * p[0][0] + if i + 1 < r { p[i + 1][0] } else { 0. }) / now).collect();
            // T P T' + R R' - K F K'.
            let half: Vec<Vec<f64>> = (0..r).map(|i| (0..r).map(|j| ar(i) * p[0][j] + if i + 1 < r { p[i + 1][j] } else { 0. }).collect()).collect();
            p = (0..r).map(|i| (0..r).map(|j| half[i][0] * ar(j) + if j + 1 < r { half[i][j + 1] } else { 0. } + shock[i] * shock[j] - gain[i] * gain[j] * now).collect()).collect();
            // It stops changing after a while, and then only the state goes on.
            settled = (p[0][0] - now).abs() < 1e-14 * now && (f - now).abs() < 1e-14 * now;
            f = now;
        }
        let off = y - m.mean - state[0];
        sum += off * off / f;
        logs += f.ln();
        rest.push(off / f.sqrt());
        state = (0..r).map(|i| ar(i) * state[0] + if i + 1 < r { state[i + 1] } else { 0. } + gain[i] * off).collect();
    }
    let n = y.len() as f64;
    let var = sum / n;
    (var > 0. && var.is_finite()).then(|| Seen { log: -n / 2. * ((2. * std::f64::consts::PI * var).ln() + 1.) - logs / 2., var, rest, state })
}

/// The lowest place of a function by Nelder and Mead's moving triangle.
fn lowest(f: &dyn Fn(&[f64]) -> f64, from: &[f64], step: &[f64]) -> (Vec<f64>, f64) {
    let k = from.len();
    let mut p: Vec<(f64, Vec<f64>)> = (0..=k).map(|i| { let mut x = from.to_vec(); if i > 0 { x[i - 1] += step[i - 1]; } (f(&x), x) }).collect();
    let toward = |a: &[f64], b: &[f64], t: f64| -> Vec<f64> { a.iter().zip(b).map(|(a, b)| a + t * (b - a)).collect() };
    for _ in 0..200 * k.max(1) {
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        if (p[k].0 - p[0].0).abs() < 1e-11 * (1. + p[0].0.abs()) {
            break;
        }
        let middle: Vec<f64> = (0..k).map(|i| p[..k].iter().map(|x| x.1[i]).sum::<f64>() / k as f64).collect();
        let over = toward(&middle, &p[k].1, -1.);
        let at = f(&over);
        if at < p[0].0 {
            let far = toward(&middle, &p[k].1, -2.);
            let there = f(&far);
            p[k] = if there < at { (there, far) } else { (at, over) };
        } else if at < p[k - 1].0 {
            p[k] = (at, over);
        } else {
            let near = if at < p[k].0 { toward(&middle, &over, 0.5) } else { toward(&middle, &p[k].1, 0.5) };
            let there = f(&near);
            if there < at.min(p[k].0) {
                p[k] = (there, near);
            } else {
                let best = p[0].1.clone();
                for x in &mut p[1..] {
                    x.1 = toward(&best, &x.1, 0.5);
                    x.0 = f(&x.1);
                }
            }
        }
    }
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (v, x) = p.swap_remove(0);
    (x, v)
}

struct Fit {
    model: Model,
    seen: Seen,
    /// The partial autocorrelations at which the coefficients stand: near 1 the model is at its edge.
    edge: f64,
    aicc: f64,
}

fn fit(y: &[f64], p: usize, q: usize, mean: bool) -> Option<Fit> {
    let n = y.len() as f64;
    let middle = if mean { y.iter().sum::<f64>() / n } else { 0. };
    let sd = (y.iter().map(|v| (v - middle).powi(2)).sum::<f64>() / n).sqrt();
    // The mean in units of the spread, so that all numbers of the search are of one size.
    let of = |x: &[f64]| Model { ar: steady(&x[..p]), ma: steady(&x[p..p + q]).iter().map(|v| -v).collect(), mean: if mean { middle + x[p + q] * sd } else { 0. } };
    let cost = |x: &[f64]| filter(y, &of(x)).map_or(1e300, |s| -s.log);
    let k = p + q + usize::from(mean);
    let mut best: Option<(Vec<f64>, f64)> = None;
    if k == 0 {
        best = Some((vec![], cost(&[])));
    } else {
        // From three places, since such a likelihood can have more than one hill, and once more from the best.
        for from in [0.1, 0.6, -0.6] {
            let start: Vec<f64> = (0..k).map(|i| if i < p + q { if i == 0 || i == p { from } else { 0. } } else { 0. }).collect();
            let r = lowest(&cost, &start, &vec![0.3; k]);
            if best.as_ref().is_none_or(|b| r.1 < b.1) {
                best = Some(r);
            }
        }
        for step in [0.1, 0.02] {
            let b = best.take()?;
            let r = lowest(&cost, &b.0, &vec![step; k]);
            best = Some(if r.1 < b.1 { r } else { b });
        }
    }
    let (x, _) = best?;
    let model = of(&x);
    let seen = filter(y, &model)?;
    let edge = x[..p + q].iter().map(|v| v.tanh().abs()).fold(0., f64::max);
    let k = k as f64 + 1.;
    let aicc = if n - k - 1. > 0. { -2. * seen.log + 2. * k + 2. * k * (k + 1.) / (n - k - 1.) } else { f64::INFINITY };
    Some(Fit { model, seen, edge, aicc })
}

/// Standard errors from how the likelihood bends about its top. None where it does not bend.
fn errors(y: &[f64], m: &Model, mean: bool) -> Option<Vec<f64>> {
    let (p, q) = (m.ar.len(), m.ma.len());
    let mut x: Vec<f64> = m.ar.iter().chain(&m.ma).copied().collect();
    if mean {
        x.push(m.mean);
    }
    let k = x.len();
    let h: Vec<f64> = x.iter().enumerate().map(|(i, v)| if i < p + q { 1e-3 } else { 1e-3 * v.abs().max(1e-3) }).collect();
    let at = |x: &[f64]| filter(y, &Model { ar: x[..p].to_vec(), ma: x[p..p + q].to_vec(), mean: if mean { x[k - 1] } else { 0. } }).map(|s| s.log);
    let moved = |i: usize, a: f64, j: usize, b: f64| { let mut z = x.clone(); z[i] += a * h[i]; z[j] += b * h[j]; at(&z) };
    let mut bend = vec![vec![0.; k]; k];
    for i in 0..k {
        for j in 0..=i {
            let v = -(moved(i, 1., j, 1.)? - moved(i, 1., j, -1.)? - moved(i, -1., j, 1.)? + moved(i, -1., j, -1.)?) / (4. * h[i] * h[j]);
            bend[i][j] = v;
            bend[j][i] = v;
        }
    }
    // The inverse, by Gauss and Jordan.
    let mut inv: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| if i == j { 1. } else { 0. }).collect()).collect();
    for c in 0..k {
        let top = (c..k).max_by(|a, b| bend[*a][c].abs().total_cmp(&bend[*b][c].abs()))?;
        bend.swap(c, top);
        inv.swap(c, top);
        let d = bend[c][c];
        if !(d.abs() > 0.) {
            return None;
        }
        for j in 0..k {
            bend[c][j] /= d;
            inv[c][j] /= d;
        }
        for r in (0..k).filter(|r| *r != c) {
            let by = bend[r][c];
            for j in 0..k {
                let (a, b) = (bend[c][j], inv[c][j]);
                bend[r][j] -= by * a;
                inv[r][j] -= by * b;
            }
        }
    }
    (0..k).map(|i| (inv[i][i] > 0.).then(|| inv[i][i].sqrt())).collect()
}

fn autocorrelation(v: &[f64], lags: usize) -> Vec<f64> {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    let all: f64 = v.iter().map(|x| (x - m).powi(2)).sum();
    (1..=lags).map(|k| v.iter().zip(&v[k..]).map(|(a, b)| (a - m) * (b - m)).sum::<f64>() / all).collect()
}

/// The partial autocorrelations, by Durbin and Levinson.
fn partial(r: &[f64]) -> Vec<f64> {
    let (mut a, mut out) = (Vec::<f64>::new(), vec![]);
    for k in 0..r.len() {
        let up = r[k] - (0..k).map(|i| a[i] * r[k - 1 - i]).sum::<f64>();
        let down = 1. - (0..k).map(|i| a[i] * r[i]).sum::<f64>();
        let v = up / down;
        let old = a.clone();
        a = (0..k).map(|i| old[i] - v * old[k - 1 - i]).collect();
        a.push(v);
        out.push(v);
    }
    out
}

fn differences(y: &[f64], d: usize) -> Vec<f64> {
    (0..d).fold(y.to_vec(), |v, _| v.windows(2).map(|w| w[1] - w[0]).collect())
}

/// The model with its order as words: ARIMA(1,1,0).
fn name(p: usize, d: usize, q: usize) -> String {
    format!("ARIMA({p},{d},{q})")
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy arima FILE COLUMN (--order P,D,Q | --difference D) [--ahead N] [--time COLUMN] [--svg NEW.svg]   (without --order every P and Q up to 2 is tried)";
    let (set, plain) = flags(args, &["--order", "--difference", "--ahead", "--time", "--svg"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let order = set.get("--order").map(|o| {
        let v: Vec<usize> = o.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        match v.as_slice() {
            [p, d, q] if *p <= MOST_ORDER && *d <= 2 && *q <= MOST_ORDER && o.split(',').count() == 3 => (*p, *d, *q),
            _ => fail(&format!("--order is P,D,Q with P and Q up to {MOST_ORDER} and D up to 2, such as 1,0,0")),
        }
    });
    let d = match (order, super::whole(&set, "--difference")) {
        (Some(o), None) => o.1,
        (None, Some(d)) if d <= 2 => d as usize,
        (None, Some(_)) => fail("--difference is 0, 1 or 2"),
        _ => fail(U),
    };
    let ahead = super::whole(&set, "--ahead").unwrap_or(0) as usize;
    if ahead > 1000 {
        fail("--ahead is up to 1000");
    }
    crate::tidy_cli::free(set.get("--svg").copied(), file);
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(set.get("--time").copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(y) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = y.len();
    if !(30..=MOST).contains(&n) {
        println!("Not checked: {n} rows. An ARIMA model needs 30 here, and at most {MOST} are fitted.");
        return 5;
    }
    if let Some(i) = ix.get(1) {
        let Some(t) = super::all_numbers(&s, *i) else { return 5 };
        let step = (t[n - 1] - t[0]) / (n - 1) as f64;
        if !(step > 0.) || t.windows(2).any(|w| (w[1] - w[0]) > 1.5 * step || (w[1] - w[0]) < 0.5 * step) {
            println!("Not checked: {} does not go up in even steps, so a row is missing, doubled or out of order.", s.columns[*i].name);
            return 5;
        }
    } else if let Some(w) = super::testruns::uneven(&s, &ix) {
        // Nobody named the column of time, and the rows are taken as equally spaced.
        println!("Not checked: {w}. The rows are taken as equally spaced, and these are not.");
        return 5;
    }
    let w = differences(&y, d);
    if super::flat(&w) {
        println!("Not checked: {} does not vary{}.", s.columns[ix[0]].name, if d > 0 { " after the differences" } else { "" });
        return 5;
    }
    let what = label(&s.columns[ix[0]]);
    println!("{what}: {n} rows, in the order of the file, equally spaced{}.", if d > 0 { format!(", {d} times the difference from row to row") } else { String::new() });
    let lags = (w.len() / 4).min(12);
    let (r, band) = (autocorrelation(&w, lags), 1.959964 / (w.len() as f64).sqrt());
    println!("  lag  autocorrelation  partial   (95 % band for random values: +-{band:.4})");
    r.iter().zip(partial(&r)).enumerate().for_each(|(k, (a, b))| println!("  {:>3}  {a:>15.4}  {b:>7.4}", k + 1));
    // A mean goes with a series that has none taken away. After a difference it would be a drift, which nobody asked for.
    let mean = d == 0;
    let (p, q, best) = match order {
        Some((p, _, q)) => (p, q, fit(&w, p, q, mean)),
        None => {
            let mut all: Vec<(usize, usize, Fit)> = vec![];
            for p in 0..=2 {
                for q in 0..=2 {
                    all.extend(fit(&w, p, q, mean).map(|f| (p, q, f)));
                }
            }
            all.sort_by(|a, b| a.2.aicc.total_cmp(&b.2.aicc));
            println!("Tried, the smallest AICc first:");
            all.iter().for_each(|(p, q, f)| println!("  {}  AICc {:.3}", name(*p, d, *q), f.aicc));
            if all.is_empty() { (0, 0, None) } else { let b = all.remove(0); (b.0, b.1, Some(b.2)) }
        }
    };
    let Some(f) = best else {
        println!("Not checked: no such model could be fitted.");
        return 5;
    };
    println!("{}, by exact maximum likelihood:", name(p, d, q));
    let names: Vec<String> = (1..=p).map(|i| format!("ar{i}")).chain((1..=q).map(|i| format!("ma{i}"))).chain(mean.then(|| "mean".to_string())).collect();
    let values: Vec<f64> = f.model.ar.iter().chain(&f.model.ma).copied().chain(mean.then_some(f.model.mean)).collect();
    let se = errors(&w, &f.model, mean);
    for (i, (n, v)) in names.iter().zip(&values).enumerate() {
        println!("  {n:<5} {}{}", short(*v), se.as_ref().map_or(", std error not found".into(), |s| format!(", std error {}", short(s[i]))));
    }
    println!("  variance of the shocks {}, log likelihood {:.4}, AICc {:.3}", short(f.seen.var), f.seen.log, f.aicc);
    if f.edge > 0.99 {
        println!("Not checked: the model stands at its edge, where its numbers mean nothing. {}", if d < 2 { "Take one more difference, or a smaller order." } else { "Take a smaller order." });
        return 5;
    }
    // Ljung and Box: whether what is left over still follows itself.
    let m = f.seen.rest.len();
    let h = (m / 5).min(10).max(p + q + 1);
    let left = autocorrelation(&f.seen.rest, h);
    let stat = m as f64 * (m as f64 + 2.) * left.iter().enumerate().map(|(i, r)| r * r / (m - i - 1) as f64).sum::<f64>();
    let chance = crate::dist::chi2_upper(stat, (h - p - q) as f64);
    println!("  what is left over: Ljung-Box {} over {h} lags, {}", short(stat), p_value(chance));
    if chance < 0.05 {
        println!("Not checked: what is left over still follows itself, so this model does not describe the series, and there is no forecast. Try another order.");
        return 5;
    }
    if ahead == 0 {
        return 0;
    }
    // The shocks to come are 0. The state holds what those before still do.
    let r = f.seen.state.len();
    let mut state = f.seen.state.clone();
    let mut last: Vec<f64> = (0..d).map(|k| { let v = differences(&y, k); v[v.len() - 1] }).collect();
    // How a shock of 1 goes on in the series itself, with the differences summed up again.
    let mut echo: Vec<f64> = vec![];
    for j in 0..ahead {
        let own = if j == 0 { 1. } else { f.model.ma.get(j - 1).copied().unwrap_or(0.) };
        echo.push(own + (0..p.min(j)).map(|i| f.model.ar[i] * echo[j - 1 - i]).sum::<f64>());
    }
    for _ in 0..d {
        for j in 1..ahead {
            echo[j] += echo[j - 1];
        }
    }
    println!("Forecast, with the 95 % prediction interval of each row:");
    let (mut line, mut low, mut high, mut sum) = (vec![], vec![], vec![], 0f64);
    for (j, e) in echo.iter().enumerate() {
        let mut v = f.model.mean + state[0];
        state = (0..r).map(|i| f.model.ar.get(i).copied().unwrap_or(0.) * state[0] + if i + 1 < r { state[i + 1] } else { 0. }).collect();
        for k in (0..d).rev() {
            last[k] += v;
            v = last[k];
        }
        sum += e * e;
        let half = 1.959964 * (f.seen.var * sum).sqrt();
        println!("  row {}: {}, {} to {}", n + j + 1, short(v), short(v - half), short(v + half));
        let at = (n + j + 1) as f64;
        line.push((at, v));
        low.push((at, v - half));
        high.push((at, v + half));
    }
    println!("The interval takes the coefficients as known, so with few rows it is a little too narrow. It holds only while the series goes on as it did.");
    if ahead > n / 2 {
        println!("note: this looks ahead over more than half the length of the record.");
    }
    if let Some(svg) = set.get("--svg") {
        let seen: Vec<(f64, f64)> = y.iter().enumerate().map(|(i, v)| ((i + 1) as f64, *v)).collect();
        super::picture(svg, &[Panel { title: format!("{what}, {} and its forecast", name(p, d, q)), x: "row".into(), y: s.columns[ix[0]].name.clone(), dots: vec![], lines: vec![seen, line, low, high] }]);
    }
    0
}
