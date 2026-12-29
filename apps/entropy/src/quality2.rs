//! The numbers of the quality jobs of round 5: S, EWMA, CUSUM and zone charts (99), tests on counts and rates (60), an A/B test of two
//! conversion rates (61), one process against a nominal mean or spread (54), bias and linearity of a gauge (111), the stability of a
//! gauge over time (112), attribute agreement (113) and measurement uncertainty (117). The command line is in `quality2_cli`.
//! Every function takes values that are all numbers; what to do with blanks and words is decided by the caller, who says them.
//! The curves of chance are those of `groups` and `dist`: no second t, F or chi-square is written here.

use crate::dist::{chi2_q, chi2_upper, norm_cdf, norm_q};
use crate::groups::{beta, f_luck, ln_gamma, t_for, t_luck};
use crate::quality::{mean_sd, no_spread};

/// d2 of a moving range of two, as `control` and `capability` use it.
const D2_TWO: f64 = 1.128;

/// ln of n factorial.
fn lf(n: f64) -> f64 {
    ln_gamma(n + 1.)
}

/// Equal but for rounding, in the log of a probability.
const LOG_TIE: f64 = 1e-7;

// ================================================================ 99 S, EWMA, CUSUM and zone charts

/// c4(n): the mean of the standard deviation of n normal values, in units of sigma. n of 2 or more.
pub fn c4(n: usize) -> f64 {
    let n = n as f64;
    (2. / (n - 1.)).sqrt() * (ln_gamma(n / 2.) - ln_gamma((n - 1.) / 2.)).exp()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SPoint {
    pub name: String,
    pub s: f64,
    /// 1 above the upper limit, -1 below the lower one.
    pub out: i8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SChart {
    /// Values in each subgroup.
    pub size: usize,
    pub centre: f64,
    pub lcl: f64,
    pub ucl: f64,
    pub b3: f64,
    pub b4: f64,
    pub points: Vec<SPoint>,
}

/// The chart of the standard deviations of subgroups of one size: centre the mean of them, limits B3 and B4 times it, with
/// B3 = 1 - 3 sqrt(1 - c4^2) / c4 (not below 0) and B4 = 1 + 3 sqrt(1 - c4^2) / c4.
pub fn s_chart(groups: &[(String, Vec<f64>)]) -> Result<SChart, String> {
    if groups.len() < 2 {
        return Err(format!("an S chart needs at least 2 subgroups, and there {}", if groups.len() == 1 { "is 1".to_string() } else { "are none".to_string() }));
    }
    let size = groups[0].1.len();
    if groups.iter().any(|g| g.1.len() != size) {
        let (lo, hi) = groups.iter().fold((usize::MAX, 0), |(l, h), g| (l.min(g.1.len()), h.max(g.1.len())));
        return Err(format!("an S chart here needs the same number of values in every subgroup, and they run from {lo} to {hi}"));
    }
    if size < 2 {
        return Err("an S chart needs at least 2 values in every subgroup: one value has no standard deviation".into());
    }
    let s: Vec<f64> = groups.iter().map(|g| mean_sd(&g.1).1).collect();
    let centre = s.iter().sum::<f64>() / s.len() as f64;
    if !(centre > 0.) {
        return Err("no subgroup varies, so every limit is 0 and the chart says nothing".into());
    }
    let c = c4(size);
    let w = 3. * (1. - c * c).sqrt() / c;
    let (b3, b4) = ((1. - w).max(0.), 1. + w);
    let (lcl, ucl) = (b3 * centre, b4 * centre);
    // A value that is the limit but for rounding is on it, not outside.
    let tol = 1e-9 * centre;
    let points = groups.iter().zip(&s).map(|(g, s)| SPoint { name: g.0.clone(), s: *s, out: if *s > ucl + tol { 1 } else if *s < lcl - tol { -1 } else { 0 } }).collect();
    Ok(SChart { size, centre, lcl, ucl, b3, b4, points })
}

/// The standard deviation of single readings from the moving range: its mean over d2 (1.128), as `control` does.
pub fn moving_range_sigma(x: &[f64]) -> f64 {
    if x.len() < 2 {
        return 0.;
    }
    x.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (x.len() - 1) as f64 / D2_TWO
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ewma {
    pub z: Vec<f64>,
    pub lcl: Vec<f64>,
    pub ucl: Vec<f64>,
    /// Rows (from 0) outside their limits.
    pub out: Vec<usize>,
}

/// z(i) = lambda x(i) + (1 - lambda) z(i-1), z(0) the target; the limits at point i are target +- L sigma sqrt(lambda / (2 - lambda)
/// (1 - (1 - lambda)^(2i))), wider at first and settling.
pub fn ewma(x: &[f64], target: f64, sigma: f64, lambda: f64, l: f64) -> Ewma {
    let (mut z, mut lcl, mut ucl, mut out) = (Vec::with_capacity(x.len()), vec![], vec![], vec![]);
    let mut prev = target;
    let tol = 1e-9 * sigma;
    for (i, v) in x.iter().enumerate() {
        let zi = lambda * v + (1. - lambda) * prev;
        let steps = (2 * (i + 1)).min(i32::MAX as usize) as i32;
        let half = l * sigma * (lambda / (2. - lambda) * (1. - (1. - lambda).powi(steps))).sqrt();
        z.push(zi);
        lcl.push(target - half);
        ucl.push(target + half);
        if zi > target + half + tol || zi < target - half - tol {
            out.push(i);
        }
        prev = zi;
    }
    Ewma { z, lcl, ucl, out }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cusum {
    pub hi: Vec<f64>,
    pub lo: Vec<f64>,
    /// The decision interval H = h sigma.
    pub limit: f64,
    /// Rows (from 0) where the upper sum is above H, and where the lower one is.
    pub up: Vec<usize>,
    pub down: Vec<usize>,
    /// For the first signal on each side, the row (from 0) after which its sum was last 0: the shift began there or after.
    pub up_from: Option<usize>,
    pub down_from: Option<usize>,
}

/// The tabular CUSUM: C+(i) = max(0, x(i) - (target + K) + C+(i-1)) and C-(i) = max(0, (target - K) - x(i) + C-(i-1)), with
/// K = k sigma, and a signal when a sum is above H = h sigma.
pub fn cusum(x: &[f64], target: f64, sigma: f64, k: f64, h: f64) -> Cusum {
    let (kk, limit) = (k * sigma, h * sigma);
    let tol = 1e-9 * sigma;
    let (mut hi, mut lo) = (Vec::with_capacity(x.len()), Vec::with_capacity(x.len()));
    let (mut a, mut b) = (0., 0.);
    for v in x {
        a = (v - (target + kk) + a).max(0.);
        b = ((target - kk) - v + b).max(0.);
        // A sum that is 0 but for the rounding of its steps is 0.
        if a < tol { a = 0. }
        if b < tol { b = 0. }
        hi.push(a);
        lo.push(b);
    }
    let up: Vec<usize> = (0..x.len()).filter(|i| hi[*i] > limit + tol).collect();
    let down: Vec<usize> = (0..x.len()).filter(|i| lo[*i] > limit + tol).collect();
    let from = |sums: &[f64], first: Option<&usize>| first.map(|f| (0..*f).rev().find(|j| sums[*j] == 0.).map_or(0, |j| j + 1));
    Cusum { up_from: from(&hi, up.first()), down_from: from(&lo, down.first()), hi, lo, limit, up, down }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub score: Vec<u32>,
    pub cumulative: Vec<u32>,
    /// Rows (from 0) where the cumulative score is at the limit or above it.
    pub signals: Vec<usize>,
}

/// Jaehn's zone chart: a point scores 0, 2, 4 or 8 by its distance from the target (within 1 sigma, 1 to 2, 2 to 3, beyond 3). The
/// scores add up while the points stay on one side of the target; a point on the other side (or on it) starts again from its own
/// score. A total of 8 or more is a signal.
pub fn zone(x: &[f64], target: f64, sigma: f64, weights: [u32; 4], at: u32) -> Zone {
    let (mut score, mut cumulative, mut signals) = (vec![], vec![], vec![]);
    let (mut cum, mut side) = (0u32, 0i8);
    for (i, v) in x.iter().enumerate() {
        let d = (v - target) / sigma;
        let s = if d.abs() <= 1e-9 { 0 } else if d > 0. { 1 } else { -1 };
        // The edge of a zone is in the zone inside it, whatever the last digit of the division says.
        let a = d.abs();
        let w = if a <= 1. + 1e-9 { weights[0] } else if a <= 2. + 1e-9 { weights[1] } else if a <= 3. + 1e-9 { weights[2] } else { weights[3] };
        if s != side {
            cum = 0;
        }
        side = s;
        cum += w;
        score.push(w);
        cumulative.push(cum);
        if cum >= at {
            signals.push(i);
        }
    }
    Zone { score, cumulative, signals }
}

// ================================================================ 60 tests on counts and rates

#[derive(Debug, Clone, PartialEq)]
pub struct Chi {
    pub n: f64,
    pub chi2: f64,
    pub df: f64,
    pub p: f64,
    pub expected: Vec<Vec<f64>>,
    /// The smallest expected count, and how many cells are under 5.
    pub smallest: f64,
    pub under_five: usize,
    /// Cochran's rule: the chi-square curve does not hold when an expected count is under 1, or more than 1 cell in 5 is under 5.
    pub holds: bool,
}

/// Pearson's chi-square test of independence of a table of counts, with no continuity correction.
pub fn chi_square(t: &[Vec<f64>]) -> Result<Chi, String> {
    let (r, c) = (t.len(), t.first().map_or(0, Vec::len));
    if r < 2 || c < 2 {
        return Err(format!("a chi-square test needs at least 2 rows and 2 columns of counts, and there are {r} and {c}"));
    }
    let rows: Vec<f64> = t.iter().map(|x| x.iter().sum()).collect();
    let cols: Vec<f64> = (0..c).map(|j| t.iter().map(|x| x[j]).sum()).collect();
    let n: f64 = rows.iter().sum();
    if let Some(i) = rows.iter().position(|x| *x == 0.) {
        return Err(format!("row {} of the table has no count at all, so nothing is expected there. Leave it out", i + 1));
    }
    if let Some(j) = cols.iter().position(|x| *x == 0.) {
        return Err(format!("column {} of the table has no count at all, so nothing is expected there. Leave it out", j + 1));
    }
    let expected: Vec<Vec<f64>> = rows.iter().map(|ri| cols.iter().map(|cj| ri * cj / n).collect()).collect();
    let chi2: f64 = t.iter().zip(&expected).map(|(o, e)| o.iter().zip(e).map(|(o, e)| (o - e) * (o - e) / e).sum::<f64>()).sum();
    let df = (r as f64 - 1.) * (c as f64 - 1.);
    let flat: Vec<f64> = expected.iter().flatten().copied().collect();
    let smallest = flat.iter().copied().fold(f64::INFINITY, f64::min);
    let under_five = flat.iter().filter(|e| **e < 5.).count();
    let holds = smallest >= 1. && under_five * 5 <= flat.len();
    Ok(Chi { n, chi2, df, p: chi2_upper(chi2, df), expected, smallest, under_five, holds })
}

/// Fisher's exact test (Freeman and Halton for more than 2 x 2): the share of tables with the same row and column totals that are
/// no more likely than this one. A table that needs more than 20 million to be walked is refused.
pub fn fisher_exact(t: &[Vec<u64>]) -> Result<f64, String> {
    const MOST: u64 = 20_000_000;
    let (r, c) = (t.len(), t.first().map_or(0, Vec::len));
    if r < 2 || c < 2 {
        return Err("an exact test needs at least 2 rows and 2 columns".into());
    }
    let rows: Vec<u64> = t.iter().map(|x| x.iter().sum()).collect();
    let cols: Vec<u64> = (0..c).map(|j| t.iter().map(|x| x[j]).sum()).collect();
    let n: u64 = rows.iter().sum();
    let k0 = rows.iter().map(|x| lf(*x as f64)).sum::<f64>() + cols.iter().map(|x| lf(*x as f64)).sum::<f64>() - lf(n as f64);
    let seen = k0 - t.iter().flatten().map(|x| lf(*x as f64)).sum::<f64>();
    if r == 2 && c == 2 {
        let (r1, c1) = (rows[0], cols[0]);
        let (lo, hi) = ((r1 + c1).saturating_sub(n), r1.min(c1));
        let mut p = 0.;
        for a in lo..=hi {
            let cells = [a, r1 - a, c1 - a, n + a - r1 - c1];
            let lp = k0 - cells.iter().map(|x| lf(*x as f64)).sum::<f64>();
            if lp <= seen + LOG_TIE {
                p += lp.exp();
            }
        }
        return Ok(p.min(1.));
    }
    if n > 2000 {
        return Err(format!("{n} items in a table of {r} x {c} are too many to walk every table with these totals, and the exact test is not done"));
    }
    struct Walk<'a> {
        cols: &'a [u64],
        fact: Vec<f64>,
        k0: f64,
        seen: f64,
        sum: f64,
        visited: u64,
    }
    impl Walk<'_> {
        fn column(&mut self, j: usize, left: &mut Vec<u64>, acc: f64) -> Result<(), ()> {
            if j + 1 == self.cols.len() {
                let a = acc - left.iter().map(|x| self.fact[*x as usize]).sum::<f64>();
                self.visited += 1;
                if self.visited > MOST {
                    return Err(());
                }
                let lp = self.k0 + a;
                if lp <= self.seen + LOG_TIE {
                    self.sum += lp.exp();
                }
                return Ok(());
            }
            self.cell(j, 0, self.cols[j], left, acc)
        }
        fn cell(&mut self, j: usize, i: usize, rest: u64, left: &mut Vec<u64>, acc: f64) -> Result<(), ()> {
            if i + 1 == left.len() {
                if rest > left[i] {
                    return Ok(());
                }
                left[i] -= rest;
                let r = self.column(j + 1, left, acc - self.fact[rest as usize]);
                left[i] += rest;
                return r;
            }
            for x in 0..=rest.min(left[i]) {
                left[i] -= x;
                let r = self.cell(j, i + 1, rest - x, left, acc - self.fact[x as usize]);
                left[i] += x;
                r?;
            }
            Ok(())
        }
    }
    let fact: Vec<f64> = (0..=n).map(|x| lf(x as f64)).collect();
    let mut w = Walk { cols: &cols, fact, k0, seen, sum: 0., visited: 0 };
    let mut left = rows.clone();
    w.column(0, &mut left, 0.).map_err(|()| format!("a table of {r} x {c} with {n} items has more than 20 million tables with these totals, and the exact test is not done"))?;
    Ok(w.sum.min(1.))
}

/// The Wilson score interval of x events in n at `level`: it keeps its ends inside 0 and 1 and is not 0 wide for 0 events.
pub fn wilson(x: f64, n: f64, level: f64) -> (f64, f64) {
    let z = norm_q((1. + level) / 2.);
    let p = x / n;
    let d = 1. + z * z / n;
    let centre = (p + z * z / (2. * n)) / d;
    let half = z * (p * (1. - p) / n + z * z / (4. * n * n)).sqrt() / d;
    (if x == 0. { 0. } else { (centre - half).max(0.) }, if x == n { 1. } else { (centre + half).min(1.) })
}

/// The Clopper-Pearson (exact) interval of x events in n at `level`.
pub fn clopper_pearson(x: f64, n: f64, level: f64) -> (f64, f64) {
    let tail = (1. - level) / 2.;
    // P(X >= x) = I_p(x, n - x + 1) rises with p; P(X <= x) = I_(1-p)(n - x, x + 1) falls with p.
    let solve = |f: &dyn Fn(f64) -> f64, rising: bool| {
        let (mut a, mut b) = (0., 1.);
        for _ in 0..200 {
            let m = (a + b) / 2.;
            if (f(m) < tail) == rising { a = m } else { b = m }
        }
        (a + b) / 2.
    };
    let lo = if x == 0. { 0. } else { solve(&|p| beta(x, n - x + 1., p), true) };
    let hi = if x == n { 1. } else { solve(&|p| beta(n - x, x + 1., 1. - p), false) };
    (lo, hi)
}

/// The exact two-sided binomial test of x events in n against a share p0 (above 0, under 1): the chance of all outcomes that
/// are no more likely than x. Outcomes equal but for rounding count as equal.
pub fn binomial_two_sided(x: u64, n: u64, p0: f64) -> f64 {
    let (nf, q) = (n as f64, 1. - p0);
    let lp = |k: u64| lf(nf) - lf(k as f64) - lf(nf - k as f64) + k as f64 * p0.ln() + (nf - k as f64) * q.ln();
    let seen = lp(x);
    let mut p = 0.;
    for k in 0..=n {
        let l = lp(k);
        if l <= seen + LOG_TIE {
            p += l.exp();
        }
    }
    p.min(1.)
}

// ================================================================ 61 A/B test of two rates

#[derive(Debug, Clone, PartialEq)]
pub struct Ab {
    pub x: [f64; 2],
    pub n: [f64; 2],
    pub p: [f64; 2],
    /// Group two minus group one.
    pub diff: f64,
    /// Newcombe's hybrid score interval of the difference.
    pub low: f64,
    pub high: f64,
    pub z: Option<f64>,
    /// Which test the p is of, and the p: the z test of two shares when the expected counts allow it, else Fisher's exact test.
    pub test: &'static str,
    pub luck: Option<f64>,
    /// A difference smaller than this is probably missed (80 % power, 5 %), by the normal approximation.
    pub detectable: Option<f64>,
}

pub fn ab(x: [f64; 2], n: [f64; 2], level: f64) -> Result<Ab, String> {
    for i in 0..2 {
        if !(n[i] >= 1.) || x[i] < 0. || x[i] > n[i] || x[i] != x[i].trunc() || n[i] != n[i].trunc() {
            return Err(format!("group {}: {} events out of {} is not possible", i + 1, x[i], n[i]));
        }
    }
    let p = [x[0] / n[0], x[1] / n[1]];
    let w = [wilson(x[0], n[0], level), wilson(x[1], n[1], level)];
    let diff = p[1] - p[0];
    let low = diff - ((p[1] - w[1].0).powi(2) + (w[0].1 - p[0]).powi(2)).sqrt();
    let high = diff + ((w[1].1 - p[1]).powi(2) + (p[0] - w[0].0).powi(2)).sqrt();
    let (tx, tn) = (x[0] + x[1], n[0] + n[1]);
    let pool = tx / tn;
    if tx == 0. || tx == tn {
        return Ok(Ab { x, n, p, diff, low, high, z: None, test: "none", luck: None, detectable: None });
    }
    let se = (pool * (1. - pool) * (1. / n[0] + 1. / n[1])).sqrt();
    let z = diff / se;
    // The z test is the chi-square test of the 2 x 2 table, so the same rule says when it does not hold.
    let table = vec![vec![x[0], n[0] - x[0]], vec![x[1], n[1] - x[1]]];
    let c = chi_square(&table)?;
    let (test, luck) = if c.holds {
        ("z test of two shares (pooled)", 2. * (1. - norm_cdf(z.abs())))
    } else {
        let ints: Vec<Vec<u64>> = table.iter().map(|r| r.iter().map(|v| *v as u64).collect()).collect();
        ("Fisher's exact test", fisher_exact(&ints)?)
    };
    let detectable = (norm_q(0.975) + norm_q(0.8)) * se;
    Ok(Ab { x, n, p, diff, low, high, z: Some(z), test, luck: Some(luck.clamp(0., 1.)), detectable: Some(detectable) })
}

// ================================================================ 54 one process against a nominal mean or spread

#[derive(Debug, Clone, PartialEq)]
pub struct Nominal {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub df: f64,
    pub level: f64,
    /// Nominal mean, t, p, interval of the mean.
    pub mean_test: Option<(f64, f64, f64, f64, f64)>,
    /// Nominal spread, chi-square, p (two-sided), interval of the standard deviation.
    pub sd_test: Option<(f64, f64, f64, f64, f64)>,
}

pub fn nominal(v: &[f64], mean0: Option<f64>, sd0: Option<f64>, level: f64) -> Result<Nominal, String> {
    if v.len() < 2 {
        return Err(format!("a comparison with a nominal value needs at least 2 values, and there {}", if v.len() == 1 { "is 1".to_string() } else { "are none".to_string() }));
    }
    let (mean, sd) = mean_sd(v);
    if no_spread(v, sd) {
        return Err("the values do not vary, so there is no t and no chi-square to work out".into());
    }
    let n = v.len() as f64;
    let df = n - 1.;
    let mean_test = mean0.map(|m0| {
        let se = sd / n.sqrt();
        let t = (mean - m0) / se;
        let w = t_for(1. - level, df) * se;
        (m0, t, t_luck(t, df), mean - w, mean + w)
    });
    let sd_test = sd0.map(|s0| {
        let chi = df * sd * sd / (s0 * s0);
        let upper = chi2_upper(chi, df);
        let tail = (1. - level) / 2.;
        (s0, chi, (2. * upper.min(1. - upper)).min(1.), sd * (df / chi2_q(1. - tail, df)).sqrt(), sd * (df / chi2_q(tail, df)).sqrt())
    });
    Ok(Nominal { n: v.len(), mean, sd, df, level, mean_test, sd_test })
}

// ================================================================ regression, for 111 and 112

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub n: usize,
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    pub se_slope: f64,
    pub t: f64,
    pub p: f64,
    pub df: f64,
}

/// The straight line through the points by least squares, with a t test of its slope against 0.
pub fn line(x: &[f64], y: &[f64]) -> Result<Line, String> {
    let n = x.len();
    if n < 3 {
        return Err(format!("a straight line with a test of its slope needs at least 3 points, and there are {n}"));
    }
    let (mx, _) = mean_sd(x);
    let (my, _) = mean_sd(y);
    let sxx: f64 = x.iter().map(|a| (a - mx).powi(2)).sum();
    if sxx == 0. {
        return Err("every point is at the same x, so there is no line".into());
    }
    let sxy: f64 = x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum();
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let sse: f64 = x.iter().zip(y).map(|(a, b)| (b - (intercept + slope * a)).powi(2)).sum();
    let sst: f64 = y.iter().map(|b| (b - my).powi(2)).sum();
    let df = n as f64 - 2.;
    let se = (sse / df / sxx).sqrt();
    // A line that fits to the rounding of the numbers has no scatter for a t to be made of.
    let scale = y.iter().fold(0., |m: f64, v| m.max(v.abs())).max(slope.abs() * x.iter().fold(0., |m: f64, v| m.max(v.abs())));
    let exact = se <= 1e-12 * scale / sxx.sqrt();
    let (t, p) = if exact {
        if slope.abs() <= 1e-12 * scale { (0., 1.) } else { (f64::INFINITY, 0.) }
    } else {
        let t = slope / se;
        (t, t_luck(t, df))
    };
    Ok(Line { n, slope, intercept, r2: if sst > 0. { 1. - sse / sst } else { 0. }, se_slope: if exact { 0. } else { se }, t, p, df })
}

// ================================================================ 111 bias and linearity

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub reference: f64,
    pub n: usize,
    pub mean: f64,
    pub bias: f64,
    pub sd: f64,
    pub t: Option<f64>,
    pub p: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Linearity {
    pub levels: Vec<Level>,
    pub points: usize,
    /// The line of bias (reading less reference) over the reference.
    pub line: Line,
    pub overall_bias: f64,
    pub overall_t: Option<f64>,
    pub overall_p: Option<f64>,
}

/// `data` is (reference value, reading), one pair for each reading. Readings of one reference value are those whose written value is equal.
pub fn linearity(data: &[(f64, f64)]) -> Result<Linearity, String> {
    let mut refs: Vec<f64> = data.iter().map(|d| d.0).collect();
    refs.sort_unstable_by(f64::total_cmp);
    refs.dedup_by(|a, b| a.to_bits() == b.to_bits());
    if refs.len() < 3 {
        return Err(format!("a linearity study needs at least 3 different reference values, and there {}", if refs.len() == 1 { "is 1".to_string() } else { format!("are {}", refs.len()) }));
    }
    // A bias that is 0 but for the rounding of numbers of the size of the readings is 0, and is shown as 0.
    let scale = data.iter().fold(0., |m: f64, d| m.max(d.0.abs()).max(d.1.abs()));
    let snap = |b: f64| if b.abs() <= 1e-12 * scale { 0. } else { b };
    let mut levels = vec![];
    for r in &refs {
        let bias: Vec<f64> = data.iter().filter(|d| d.0.to_bits() == r.to_bits()).map(|d| d.1 - d.0).collect();
        let (mb, sd) = mean_sd(&bias);
        let n = bias.len();
        let (t, p) = if n >= 2 && !no_spread(&bias, sd) {
            let t = mb / (sd / (n as f64).sqrt());
            (Some(t), Some(t_luck(t, n as f64 - 1.)))
        } else {
            (None, None)
        };
        levels.push(Level { reference: *r, n, mean: mb + r, bias: snap(mb), sd, t, p });
    }
    let x: Vec<f64> = data.iter().map(|d| d.0).collect();
    let y: Vec<f64> = data.iter().map(|d| d.1 - d.0).collect();
    let line = line(&x, &y)?;
    let (ob, osd) = mean_sd(&y);
    let (ot, op) = if !no_spread(&y, osd) { let t = ob / (osd / (y.len() as f64).sqrt()); (Some(t), Some(t_luck(t, y.len() as f64 - 1.))) } else { (None, None) };
    Ok(Linearity { levels, points: data.len(), line, overall_bias: snap(ob), overall_t: ot, overall_p: op })
}

/// The largest step of 1, 2 or 5 times a power of ten that every reading is a whole number of. 0 when there is none.
fn step_of(v: &[f64]) -> f64 {
    for k in (-30..=12).rev() {
        for m in [5., 2., 1.] {
            let step = m * 10f64.powi(k);
            if v.iter().all(|x| { let q: f64 = x / step; (q - q.round()).abs() <= 1e-12 * q.abs() }) {
                return step;
            }
        }
    }
    0.
}

/// The place of the one reading that lies far from all the others, and how far it lies from their mean: over 6 standard deviations of the
/// others. The standard deviation is not taken as smaller than that of rounding to the step the readings are written in. None with fewer than
/// 5 readings. With 5 good readings chance alone names one in about 6 files of 100, so whoever asks also has to see whether the others alone
/// give another answer. Two such readings can hide each other.
pub fn lone(v: &[f64]) -> Option<(usize, f64)> {
    if v.len() < 5 {
        return None;
    }
    let (all, _) = mean_sd(v);
    let at = (0..v.len()).max_by(|a, b| (v[*a] - all).abs().total_cmp(&(v[*b] - all).abs()))?;
    let (mean, sd) = mean_sd(&without(v, at));
    let gap = (v[at] - mean).abs();
    if !(gap > 6. * sd) {
        return None;
    }
    let sd = sd.max(step_of(v) / 12f64.sqrt());
    (gap > 6. * sd).then_some((at, gap))
}

/// The readings without the one at this place.
pub fn without(v: &[f64], at: usize) -> Vec<f64> {
    [&v[..at], &v[at + 1..]].concat()
}

/// A reading that may be wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Wild {
    pub reference: f64,
    pub reading: f64,
    /// How far it lies from the mean of the other readings at its reference.
    pub gap: f64,
}

impl Linearity {
    /// The readings that may be wrong, at most one for each reference: the one that lies furthest from the others there. With 2 readings that is
    /// the one further from the reference. It counts when it is about 10 times the mean of the others, or a tenth of it: a slipped decimal point.
    /// It counts too when the readings there scatter over 3 times as much as at the other references together, and an F test shared among the
    /// references says so at 10 %. That has to hold for the scatter as it is and for the scatter over the size of the reference, so that a
    /// gauge whose scatter is the same everywhere, or grows with the size of the part, is left alone. No scatter is taken as smaller than that of
    /// rounding to the step the readings are written in. `data` is what [`linearity`] had.
    pub fn wild(&self, data: &[(f64, f64)]) -> Vec<Wild> {
        let readings: Vec<f64> = data.iter().map(|d| d.1).collect();
        let least = step_of(&readings).powi(2) / 12.;
        let square = |l: &Level| (l.sd * l.sd).max(least);
        self.levels.iter().filter(|v| v.n >= 2).filter_map(|v| {
            let from = if v.n == 2 { v.reference } else { v.mean };
            let there = data.iter().filter(|d| d.0.to_bits() == v.reference.to_bits()).map(|d| d.1);
            let far = there.max_by(|a, b| (*a - from).abs().total_cmp(&(*b - from).abs()))?;
            let free = v.n as f64 - 1.;
            let gap = (far - v.mean) * v.n as f64 / free;
            let times = far / (far - gap);
            let slipped = v.reference != 0. && [times, 1. / times].iter().any(|q| (8. ..=12.5).contains(q));
            let wide = |by_size: bool| {
                let size = |l: &Level| if by_size { l.reference.abs() } else { 1. };
                let (mut squares, mut df) = (0f64, 0f64);
                for o in self.levels.iter().filter(|o| !std::ptr::eq(*o, v) && size(o) > 0.) {
                    squares += (o.n as f64 - 1.) * square(o) / size(o).powi(2);
                    df += o.n as f64 - 1.;
                }
                let f = square(v) / size(v).powi(2) / (squares / df);
                df > 0. && f > 9. && f_luck(f, free, df) * (self.levels.len() as f64) < 0.1
            };
            (slipped || (wide(false) && (v.reference == 0. || wide(true)))).then_some(Wild { reference: v.reference, reading: far, gap: gap.abs() })
        }).collect()
    }
}

// ================================================================ 112 stability over time

#[derive(Debug, Clone, PartialEq)]
pub struct Runs {
    pub above: usize,
    pub below: usize,
    /// Values equal to the median, which are left out of the runs.
    pub on: usize,
    pub runs: usize,
    pub expected: Option<f64>,
    pub z: Option<f64>,
    pub p: Option<f64>,
}

/// The runs of values above and below the median (Wald and Wolfowitz): too few runs are a drift or a step, too many an oscillation.
pub fn runs_about_median(v: &[f64]) -> Runs {
    let mut s = v.to_vec();
    s.sort_unstable_by(f64::total_cmp);
    let med = if s.is_empty() { 0. } else { (s[(s.len() - 1) / 2] + s[s.len() / 2]) / 2. };
    let tol = 1e-12 * s.iter().fold(0., |m: f64, x| m.max(x.abs()));
    let sides: Vec<bool> = v.iter().filter(|x| (**x - med).abs() > tol).map(|x| *x > med).collect();
    let (above, below) = (sides.iter().filter(|b| **b).count(), sides.iter().filter(|b| !**b).count());
    let runs = if sides.is_empty() { 0 } else { 1 + sides.windows(2).filter(|w| w[0] != w[1]).count() };
    let on = v.len() - sides.len();
    if above == 0 || below == 0 {
        return Runs { above, below, on, runs, expected: None, z: None, p: None };
    }
    let (a, b) = (above as f64, below as f64);
    let n = a + b;
    let mean = 2. * a * b / n + 1.;
    let var = 2. * a * b * (2. * a * b - n) / (n * n * (n - 1.));
    if !(var > 0.) {
        return Runs { above, below, on, runs, expected: Some(mean), z: None, p: None };
    }
    let z = (runs as f64 - mean) / var.sqrt();
    Runs { above, below, on, runs, expected: Some(mean), z: Some(z), p: Some(2. * (1. - norm_cdf(z.abs()))) }
}

// ================================================================ 113 attribute agreement

#[derive(Debug, Clone, PartialEq)]
pub struct Rating {
    pub item: String,
    pub appraiser: String,
    pub rating: String,
    pub standard: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Agreement {
    pub items: usize,
    pub appraisers: Vec<String>,
    pub trials: usize,
    pub categories: Vec<String>,
    /// For each appraiser: items where all trials agree, and Fleiss' kappa of the trials. None when there is one trial.
    pub within: Option<Vec<(usize, Option<f64>)>>,
    /// Items where every rating of every appraiser agrees, and Fleiss' kappa of all the ratings. None when there is one appraiser.
    pub between: Option<(usize, Option<f64>)>,
    /// With a standard: for each appraiser the items where all trials equal the standard, and Cohen's kappa of the ratings against it.
    pub versus: Option<Vec<(usize, Option<f64>)>>,
    /// With a standard: items where every rating of every appraiser equals it, and Cohen's kappa of all ratings against it.
    pub all_versus: Option<(usize, Option<f64>)>,
}

/// Fleiss' kappa of items rated n times each: `counts[item][category]`. None when every rating is in one category (the chance
/// agreement is 1 and kappa is not defined).
pub fn fleiss(counts: &[Vec<f64>], n: f64) -> Option<f64> {
    let big_n = counts.len() as f64;
    let pi: f64 = counts.iter().map(|c| (c.iter().map(|x| x * x).sum::<f64>() - n) / (n * (n - 1.))).sum::<f64>() / big_n;
    let k = counts.first().map_or(0, Vec::len);
    let pe: f64 = (0..k).map(|j| (counts.iter().map(|c| c[j]).sum::<f64>() / (big_n * n)).powi(2)).sum();
    if pe >= 1. - 1e-12 { None } else { Some((pi - pe) / (1. - pe)) }
}

/// Cohen's kappa of pairs (rating, standard) as category numbers.
pub fn cohen(pairs: &[(usize, usize)], k: usize) -> Option<f64> {
    let n = pairs.len() as f64;
    let po = pairs.iter().filter(|p| p.0 == p.1).count() as f64 / n;
    let pe: f64 = (0..k).map(|j| (pairs.iter().filter(|p| p.0 == j).count() as f64 / n) * (pairs.iter().filter(|p| p.1 == j).count() as f64 / n)).sum();
    if pe >= 1. - 1e-12 { None } else { Some((po - pe) / (1. - pe)) }
}

pub fn agreement(rows: &[Rating]) -> Result<Agreement, String> {
    if rows.is_empty() {
        return Err("there is no rating".into());
    }
    let (mut items, mut apps, mut cats): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    let pos = |v: &mut Vec<String>, s: &str| match v.iter().position(|x| x == s) {
        Some(i) => i,
        None => {
            v.push(s.to_string());
            v.len() - 1
        }
    };
    let mut at: Vec<(usize, usize, usize)> = vec![];
    for r in rows {
        let (i, a, c) = (pos(&mut items, &r.item), pos(&mut apps, &r.appraiser), pos(&mut cats, &r.rating));
        at.push((i, a, c));
    }
    let std_has = rows.iter().any(|r| r.standard.is_some());
    let mut known: Vec<Option<usize>> = vec![None; items.len()];
    if std_has {
        for (r, (i, _, _)) in rows.iter().zip(&at) {
            let s = r.standard.as_ref().ok_or_else(|| format!("item {} has no standard in one of its rows, and a standard is not given for some items only", r.item))?;
            let c = pos(&mut cats, s);
            match known[*i] {
                None => known[*i] = Some(c),
                Some(o) if o != c => return Err(format!("item {} has two different standards, {} and {}", r.item, cats[o], s)),
                _ => {}
            }
        }
    }
    let mut cell: Vec<Vec<Vec<usize>>> = vec![vec![vec![]; apps.len()]; items.len()];
    for (i, a, c) in &at {
        cell[*i][*a].push(*c);
    }
    let trials = cell[0][0].len();
    for (i, row) in cell.iter().enumerate() {
        for (a, c) in row.iter().enumerate() {
            if c.len() != trials {
                return Err(format!("item {} has {} ratings by {}, and item {} by {} has {}: every appraiser must rate every item the same number of times", items[i], c.len(), apps[a], items[0], apps[0], trials));
            }
        }
    }
    let k = cats.len();
    let tally = |ratings: &[usize]| { let mut c = vec![0.; k]; ratings.iter().for_each(|r| c[*r] += 1.); c };
    let same = |v: &[usize]| v.iter().all(|x| *x == v[0]);
    let within = (trials >= 2).then(|| {
        (0..apps.len()).map(|a| {
            let m = (0..items.len()).filter(|i| same(&cell[*i][a])).count();
            let counts: Vec<Vec<f64>> = (0..items.len()).map(|i| tally(&cell[i][a])).collect();
            (m, fleiss(&counts, trials as f64))
        }).collect()
    });
    let all: Vec<Vec<usize>> = cell.iter().map(|row| row.iter().flatten().copied().collect()).collect();
    let between = (apps.len() >= 2).then(|| {
        let m = all.iter().filter(|v| same(v)).count();
        let counts: Vec<Vec<f64>> = all.iter().map(|v| tally(v)).collect();
        (m, fleiss(&counts, (apps.len() * trials) as f64))
    });
    let (versus, all_versus) = if std_has {
        let sd = |i: usize| known[i].unwrap_or(0);
        let v: Vec<(usize, Option<f64>)> = (0..apps.len()).map(|a| {
            let m = (0..items.len()).filter(|i| cell[*i][a].iter().all(|c| *c == sd(*i))).count();
            let pairs: Vec<(usize, usize)> = (0..items.len()).flat_map(|i| cell[i][a].iter().map(move |c| (*c, i)).collect::<Vec<_>>()).map(|(c, i)| (c, sd(i))).collect();
            (m, cohen(&pairs, k))
        }).collect();
        let m = (0..items.len()).filter(|i| all[*i].iter().all(|c| *c == sd(*i))).count();
        let pairs: Vec<(usize, usize)> = (0..items.len()).flat_map(|i| all[i].iter().map(move |c| (*c, i)).collect::<Vec<_>>()).map(|(c, i)| (c, sd(i))).collect();
        (Some(v), Some((m, cohen(&pairs, k))))
    } else {
        (None, None)
    };
    Ok(Agreement { items: items.len(), appraisers: apps, trials, categories: cats, within, between, versus, all_versus })
}

// ================================================================ 117 measurement uncertainty

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dist {
    /// The value is a standard uncertainty already.
    Standard,
    /// The value is an expanded uncertainty with a coverage factor k: divide by k.
    Expanded(f64),
    /// A half width a with every value in it equally likely: a / sqrt(3).
    Rectangular,
    /// A half width a with the middle likeliest: a / sqrt(6).
    Triangular,
    /// A half width a with the ends likeliest (a swing, such as a temperature that cycles): a / sqrt(2).
    UShaped,
}

impl Dist {
    pub fn divisor(self) -> f64 {
        match self {
            Dist::Standard => 1.,
            Dist::Expanded(k) => k,
            Dist::Rectangular => 3f64.sqrt(),
            Dist::Triangular => 6f64.sqrt(),
            Dist::UShaped => 2f64.sqrt(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub name: String,
    /// 'A' (from readings) or 'B' (from anything else).
    pub kind: char,
    pub u: f64,
    /// Sensitivity coefficient: how much the result moves for one unit of this input.
    pub c: f64,
    /// Degrees of freedom; infinity when nothing says how well the value is known.
    pub df: f64,
    /// What it adds to the combined uncertainty, c times u.
    pub part: f64,
    /// Its share of the combined variance, 0 to 1.
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    pub sources: Vec<Source>,
    pub uc: f64,
    /// Effective degrees of freedom by Welch and Satterthwaite, and the whole number below it that the factor is read at. Infinity when every source has infinite.
    pub nu: f64,
    pub nu_used: Option<f64>,
    pub level: f64,
    pub k: f64,
    pub expanded: f64,
}

/// Type A: the standard uncertainty of a mean of n readings with standard deviation s is s / sqrt(n), on n - 1 degrees of freedom.
pub fn type_a(sd: f64, n: usize) -> Result<(f64, f64), String> {
    if n < 2 {
        return Err("a type A uncertainty needs at least 2 readings".into());
    }
    Ok((sd / (n as f64).sqrt(), n as f64 - 1.))
}

/// Type B from a value and its distribution.
pub fn type_b(value: f64, d: Dist) -> f64 {
    value / d.divisor()
}

/// The law of propagation for inputs that are not correlated: u_c^2 is the sum of (c u)^2. The factor k is the t of the effective
/// degrees of freedom (Welch and Satterthwaite, cut to a whole number as the GUM says) at `level`, or the normal curve's when it is infinite.
pub fn combine(list: &[(String, char, f64, f64, f64)], level: f64) -> Result<Budget, String> {
    if list.is_empty() {
        return Err("the budget has no source".into());
    }
    let var: f64 = list.iter().map(|s| (s.3 * s.2).powi(2)).sum();
    if !(var > 0.) {
        return Err("every source adds 0, so there is no uncertainty to combine. A source that nobody filled in is not a source of 0".into());
    }
    let uc = var.sqrt();
    let denom: f64 = list.iter().filter(|s| s.4.is_finite()).map(|s| (s.3 * s.2).powi(4) / s.4).sum();
    let nu = if denom > 0. { uc.powi(4) / denom } else { f64::INFINITY };
    // Cut to a whole number as the GUM says; 9 that came out as 8.999999999999998 is 9.
    let nu_used = (nu.is_finite() && nu < 1e6).then(|| (nu * (1. + 1e-9)).floor().max(1.));
    let k = match nu_used {
        Some(v) => t_for(1. - level, v),
        None => norm_q((1. + level) / 2.),
    };
    let sources = list.iter().map(|s| Source { name: s.0.clone(), kind: s.1, u: s.2, c: s.3, df: s.4, part: (s.3 * s.2).abs(), share: (s.3 * s.2).powi(2) / var }).collect();
    Ok(Budget { sources, uc, nu, nu_used, level, k, expanded: k * uc })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, e: f64) {
        assert!((a - b).abs() <= e, "{a} is not {b} (within {e})");
    }

    /// c4(2) = sqrt(2) gamma(1) / gamma(1/2) = sqrt(2 / pi) = 0.7978846; c4(3) = gamma(3/2) / gamma(1) = sqrt(pi) / 2 = 0.8862269.
    /// For n = 3, w = 3 sqrt(1 - c4^2) / c4 = 3 * 0.4632525 / 0.8862269 = 1.568171, so B4 = 2.568171 (the handbook table says 2.568) and B3 = 0.
    #[test]
    fn c4_and_the_limits_of_an_s_chart() {
        near(c4(2), 0.7978846, 1e-6);
        near(c4(3), 0.8862269, 1e-6);
        let g: Vec<(String, Vec<f64>)> = (0..2).map(|i| (format!("g{i}"), vec![1., 2., 3. + f64::from(i)])).collect();
        let c = s_chart(&g).unwrap();
        near(c.b4, 2.568171, 1e-5);
        assert_eq!(c.b3, 0.);
    }

    /// Margins rows (2, 2), columns (1, 1, 2), 4 items. The row-one cells (a, b, c) with a + b + c = 2: (0,0,2), (1,1,0), (1,0,1), (0,1,1). The chance of a
    /// table is (2! 2!)(1! 1! 2!) / 4! over the product of its cells' factorials: 8 / 24 = 1/3 over 2 for the first two and over 1 for the last two:
    /// 1/6, 1/6, 1/3, 1/3, which add to 1. The table (0,0,2 / 1,1,0) has 1/6; the tables no more likely are the first two: p = 1/3.
    #[test]
    fn fisher_for_more_than_two_by_two_by_hand() {
        near(fisher_exact(&[vec![0, 0, 2], vec![1, 1, 0]]).unwrap(), 1. / 3., 1e-9);
        // The tea tasting: 3 1 / 1 3 has 34/70.
        near(fisher_exact(&[vec![3, 1], vec![1, 3]]).unwrap(), 34. / 70., 1e-9);
        // A table too big to walk is refused, not guessed: 3 x 3 with 3000 items.
        assert!(fisher_exact(&[vec![1000, 0, 0], vec![0, 1000, 0], vec![0, 0, 1000]]).is_err());
    }

    /// Fleiss: 4 items, 2 ratings each: PP, FF, PF, PP. P_i = 1, 1, 0, 1, so 3/4; shares P 5/8, F 3/8; chance 25/64 + 9/64 = 34/64 = 0.53125;
    /// kappa = (0.75 - 0.53125) / 0.46875 = 7/15.
    #[test]
    fn fleiss_by_hand() {
        let counts = vec![vec![2., 0.], vec![0., 2.], vec![1., 1.], vec![2., 0.]];
        near(fleiss(&counts, 2.).unwrap(), 7. / 15., 1e-12);
        assert!(fleiss(&[vec![2., 0.], vec![2., 0.]], 2.).is_none());
    }

    /// A rectangular half width 0.005 is 0.005 / sqrt(3) = 0.0028868. Type A: 0.02 / sqrt(5) = 0.0089443 on 4 degrees of freedom. With a sensitivity of 1
    /// for these and 0.01 on a temperature of half width 0.3 (0.173205 * 0.01 = 0.0017321), a calibration of U = 0.010 at k = 2 (0.005):
    /// u_c^2 = 0.00008 + 0.000025 + 0.0000083333 + 0.000003 = 0.0001163333, u_c = 0.0107858. Welch and Satterthwaite: u_c^4 = 1.353344e-8 over
    /// (0.00008)^2 / 4 = 1.6e-9 gives 8.458, cut to 8; t(0.975, 8) = 2.306004, so U = 2.306004 * 0.0107858 = 0.024872.
    #[test]
    fn a_budget_by_hand() {
        let (ua, dfa) = type_a(0.02, 5).unwrap();
        near(ua, 0.0089443, 1e-7);
        assert_eq!(dfa, 4.);
        let list = vec![
            ("repeat".to_string(), 'A', ua, 1., dfa),
            ("calibration".to_string(), 'B', type_b(0.010, Dist::Expanded(2.)), 1., f64::INFINITY),
            ("resolution".to_string(), 'B', type_b(0.005, Dist::Rectangular), 1., f64::INFINITY),
            ("temperature".to_string(), 'B', type_b(0.3, Dist::Rectangular), 0.01, f64::INFINITY),
        ];
        let b = combine(&list, 0.95).unwrap();
        near(b.uc, 0.0107858, 1e-7);
        near(b.nu, 8.4584, 1e-3);
        assert_eq!(b.nu_used, Some(8.));
        near(b.k, 2.306004, 1e-4);
        near(b.expanded, 0.024872, 1e-5);
        near(b.sources[0].share, 0.687679, 1e-5);
        near(b.sources.iter().map(|s| s.share).sum::<f64>(), 1., 1e-12);
    }
}
