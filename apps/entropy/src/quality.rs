//! The numbers of six quality jobs: paired comparison (56), equal spreads (59), tolerance interval (63), attribute charts (98),
//! gauge R&R (109) and the type 1 gauge study (114). The command line is in `quality_cli`. Every function takes values that are
//! all numbers; what to do with blanks and text is decided by the caller, who says them.

use crate::dist::{chi2_upper, k_one_sided, k_two_sided_howe};
use crate::groups::{f_luck, t_for, t_luck};

const EPS: f64 = f64::EPSILON;

/// Mean and sample standard deviation, the mean taken in two passes so that nearly equal large numbers keep their digits.
pub fn mean_sd(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let m = m + v.iter().map(|x| x - m).sum::<f64>() / n;
    let sd = if v.len() > 1 { (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.)).sqrt() } else { 0. };
    (m, sd)
}

fn biggest(v: &[f64]) -> f64 {
    v.iter().fold(0., |m: f64, x| m.max(x.abs()))
}

/// No spread: the values are equal, or differ by no more than the rounding of numbers of their size.
pub(crate) fn no_spread(v: &[f64], sd: f64) -> bool {
    let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(*x), h.max(*x)));
    hi == lo || sd <= 8. * EPS * biggest(v)
}

// ---------------------------------------------------------------- 56 paired comparison

#[derive(Debug, Clone, PartialEq)]
pub struct Paired {
    pub pairs: usize,
    /// Mean of after minus before.
    pub mean: f64,
    pub sd: f64,
    pub df: f64,
    pub level: f64,
    /// None when the differences are all equal: no spread, no t.
    pub t: Option<f64>,
    pub p: Option<f64>,
    pub low: f64,
    pub high: f64,
}

/// `before` and `after` are complete pairs, all numbers.
pub fn paired(before: &[f64], after: &[f64], level: f64) -> Result<Paired, String> {
    let n = before.len();
    if n < 2 {
        return Err(format!("a paired comparison needs at least 2 pairs, and there {}", if n == 1 { "is 1".to_string() } else { format!("are {n}") }));
    }
    let d: Vec<f64> = after.iter().zip(before).map(|(a, b)| a - b).collect();
    let (mean, sd) = mean_sd(&d);
    let big = biggest(before).max(biggest(after));
    let df = n as f64 - 1.;
    if d.iter().all(|x| *x == d[0]) || sd <= 8. * EPS * big {
        return Ok(Paired { pairs: n, mean, sd: 0., df, level, t: None, p: None, low: mean, high: mean });
    }
    let se = sd / (n as f64).sqrt();
    let t = mean / se;
    let w = t_for(1. - level, df) * se;
    Ok(Paired { pairs: n, mean, sd, df, level, t: Some(t), p: Some(t_luck(t, df)), low: mean - w, high: mean + w })
}

// ---------------------------------------------------------------- 59 equal spreads

#[derive(Debug, Clone, PartialEq)]
pub struct Spreads {
    pub counts: Vec<usize>,
    pub sds: Vec<f64>,
    /// F, degrees of freedom of the first and the second group, two-sided p. Two groups only.
    pub f: Option<(f64, f64, f64, f64)>,
    /// T, degrees of freedom, p.
    pub bartlett: Option<(f64, f64, f64)>,
    /// W, the two degrees of freedom, p. The median version.
    pub levene: Option<(f64, f64, f64, f64)>,
    /// Why a test was not done.
    pub why: Vec<String>,
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_unstable_by(f64::total_cmp);
    (s[(s.len() - 1) / 2] + s[s.len() / 2]) / 2.
}

pub fn spreads(groups: &[(String, Vec<f64>)]) -> Result<Spreads, String> {
    if groups.len() < 2 {
        return Err(format!("equal spreads need at least 2 groups, and there {}", if groups.len() == 1 { "is 1".to_string() } else { "are none".to_string() }));
    }
    if let Some((name, v)) = groups.iter().find(|(_, v)| v.len() < 2) {
        return Err(format!("group {name} has {} value, and a spread needs at least 2 in every group", v.len()));
    }
    let k = groups.len() as f64;
    let stats: Vec<(f64, f64)> = groups.iter().map(|(_, v)| mean_sd(v)).collect();
    let flat: Vec<bool> = groups.iter().zip(&stats).map(|((_, v), (_, sd))| no_spread(v, *sd)).collect();
    let sds: Vec<f64> = stats.iter().zip(&flat).map(|((_, sd), f)| if *f { 0. } else { *sd }).collect();
    let counts: Vec<usize> = groups.iter().map(|(_, v)| v.len()).collect();
    let big = groups.iter().fold(0., |m: f64, (_, v)| m.max(biggest(v)));
    let mut why = vec![];
    let flat_names: Vec<&str> = groups.iter().zip(&flat).filter(|(_, f)| **f).map(|((n, _), _)| n.as_str()).collect();
    // F
    let mut f = None;
    if groups.len() == 2 {
        if flat_names.is_empty() {
            let (d1, d2) = (counts[0] as f64 - 1., counts[1] as f64 - 1.);
            let ratio = sds[0] * sds[0] / (sds[1] * sds[1]);
            let upper = f_luck(ratio, d1, d2);
            f = Some((ratio, d1, d2, (2. * upper.min(1. - upper)).min(1.)));
        } else {
            why.push(format!("F was not done: the values of {} do not vary", flat_names.join(", ")));
        }
    } else {
        why.push("F was not done: it is for two groups only".into());
    }
    // Bartlett
    let mut bartlett = None;
    if flat_names.is_empty() {
        let nn: f64 = counts.iter().map(|c| *c as f64).sum();
        let df_all = nn - k;
        let pooled = sds.iter().zip(&counts).map(|(s, c)| (*c as f64 - 1.) * s * s).sum::<f64>() / df_all;
        let top = df_all * pooled.ln() - sds.iter().zip(&counts).map(|(s, c)| (*c as f64 - 1.) * (s * s).ln()).sum::<f64>();
        let bottom = 1. + (counts.iter().map(|c| 1. / (*c as f64 - 1.)).sum::<f64>() - 1. / df_all) / (3. * (k - 1.));
        let t = (top / bottom).max(0.);
        bartlett = Some((t, k - 1., chi2_upper(t, k - 1.)));
    } else {
        why.push(format!("Bartlett was not done: the values of {} do not vary", flat_names.join(", ")));
    }
    // Levene, with the median of each group (Brown and Forsythe)
    let z: Vec<Vec<f64>> = groups.iter().map(|(_, v)| { let m = median(v); v.iter().map(|x| (x - m).abs()).collect() }).collect();
    let zm: Vec<f64> = z.iter().map(|z| z.iter().sum::<f64>() / z.len() as f64).collect();
    let nn: f64 = counts.iter().map(|c| *c as f64).sum();
    let all = z.iter().flatten().sum::<f64>() / nn;
    let top: f64 = zm.iter().zip(&counts).map(|(m, c)| *c as f64 * (m - all).powi(2)).sum();
    let bottom: f64 = z.iter().zip(&zm).map(|(z, m)| z.iter().map(|x| (x - m).powi(2)).sum::<f64>()).sum();
    let mut levene = None;
    // Distances that are equal but for the rounding of the values, as in groups of two, have no spread of their own.
    if bottom > nn * (8. * EPS * big).powi(2) && bottom.is_finite() {
        let w = (nn - k) / (k - 1.) * top / bottom;
        levene = Some((w, k - 1., nn - k, f_luck(w, k - 1., nn - k)));
    } else {
        why.push("Levene was not done: within every group the distances from the median are all equal".into());
    }
    Ok(Spreads { counts, sds, f, bartlett, levene, why })
}

// ---------------------------------------------------------------- 63 tolerance interval

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Two,
    Upper,
    Lower,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tolerance {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub k: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub method: String,
}

pub fn tolerance(v: &[f64], coverage: f64, conf: f64, side: Side) -> Result<Tolerance, String> {
    if v.len() < 2 {
        return Err(format!("a tolerance interval needs at least 2 values, and there {}", if v.len() == 1 { "is 1".to_string() } else { format!("are {}", v.len()) }));
    }
    let (mean, sd) = mean_sd(v);
    if no_spread(v, sd) {
        return Err("the values do not vary, so there is nothing to build an interval from".into());
    }
    let n = v.len();
    let (k, method) = match side {
        Side::Two => (k_two_sided_howe(n, coverage, conf), "Howe's approximation of the two-sided factor: k = z * sqrt(nu (1 + 1/n) / chi-square) with nu = n - 1. It is not the exact factor, and its error is not measured here; it is larger for few values, so read an interval from under 10 values as rough".to_string()),
        _ => (k_one_sided(n, coverage, conf), "the exact one-sided factor, the non-central t quantile over sqrt(n), by numerical integration (error in k under 0.0001)".to_string()),
    };
    let (low, high) = match side {
        Side::Two => (Some(mean - k * sd), Some(mean + k * sd)),
        Side::Upper => (None, Some(mean + k * sd)),
        Side::Lower => (Some(mean - k * sd), None),
    };
    Ok(Tolerance { n, mean, sd, k, low, high, method })
}

// ---------------------------------------------------------------- 114 type 1 gauge study

#[derive(Debug, Clone, PartialEq)]
pub struct Gauge1 {
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub bias: f64,
    pub t: f64,
    pub p: f64,
    pub cg: f64,
    pub cgk: f64,
}

pub fn gauge1(v: &[f64], reference: f64, tol: f64, share: f64, sigmas: f64) -> Result<Gauge1, String> {
    if v.len() < 2 {
        return Err(format!("a gauge study needs at least 2 readings, and there {}", if v.len() == 1 { "is 1".to_string() } else { format!("are {}", v.len()) }));
    }
    let (mean, sd) = mean_sd(v);
    if no_spread(v, sd) {
        return Err("all readings are equal: the gauge shows no spread (a display too coarse for this part, or a stuck one), and Cg would be infinite".into());
    }
    let n = v.len() as f64;
    let bias = mean - reference;
    let t = bias / (sd / n.sqrt());
    Ok(Gauge1 { n: v.len(), mean, sd, bias, t, p: t_luck(t, n - 1.), cg: (share / 100. * tol) / (sigmas * sd), cgk: (share / 200. * tol - bias.abs()) / (sigmas / 2. * sd) })
}

// ---------------------------------------------------------------- 98 attribute charts

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    P,
    Np,
    C,
    U,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub row: usize,
    pub count: f64,
    pub size: f64,
    pub value: f64,
    pub lcl: f64,
    pub ucl: f64,
    /// 1 above the upper limit, -1 below the lower one.
    pub out: i8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub centre: f64,
    pub points: Vec<Point>,
    /// Said when the limits could not mean anything.
    pub degenerate: Option<String>,
}

/// `counts` and `sizes` are all numbers. A bad input is an error that names the row (counted from 1).
pub fn attribute(kind: Kind, counts: &[f64], sizes: Option<&[f64]>) -> Result<Chart, String> {
    let whole = |x: f64| x == x.trunc();
    for (i, c) in counts.iter().enumerate() {
        if *c < 0. {
            return Err(format!("row {}: the count {} is negative", i + 1, c));
        }
        if !whole(*c) {
            return Err(format!("row {}: the count {} is not a whole number", i + 1, c));
        }
    }
    let ones = vec![1.; counts.len()];
    let size: &[f64] = match (kind, sizes) {
        (Kind::C, None) => &ones,
        (_, Some(s)) => s,
        (_, None) => return Err("this chart needs the sample size: --size COLUMN, or --n N".into()),
    };
    if size.len() != counts.len() {
        return Err("the counts and the sizes are not the same number of rows".into());
    }
    for (i, s) in size.iter().enumerate() {
        if !(*s > 0.) {
            return Err(format!("row {}: the size {} is not above 0", i + 1, s));
        }
        if matches!(kind, Kind::P | Kind::Np) {
            if !whole(*s) {
                return Err(format!("row {}: the sample size {} is not a whole number", i + 1, s));
            }
            if counts[i] > *s {
                return Err(format!("row {}: the count {} is above its sample size {}", i + 1, counts[i], s));
            }
        }
    }
    let same = size.iter().all(|s| *s == size[0]);
    if matches!(kind, Kind::Np | Kind::C) && !same {
        let (lo, hi) = size.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(*x), h.max(*x)));
        return Err(format!("{} needs the same size in every row, and the sizes run from {lo} to {hi}. {}", if kind == Kind::Np { "an np chart" } else { "a c chart" }, if kind == Kind::Np { "Use a p chart when the sample size changes" } else { "Use a u chart when the size of what is counted changes" }));
    }
    let total: f64 = counts.iter().sum();
    let total_size: f64 = size.iter().sum();
    let k = counts.len() as f64;
    let mut degenerate = None;
    let centre = match kind {
        Kind::P | Kind::U => total / total_size,
        Kind::Np => total / k,
        Kind::C => total / k,
    };
    if total == 0. {
        degenerate = Some("no event was counted in any sample, so every limit is 0 and the chart says nothing".to_string());
    } else if matches!(kind, Kind::P | Kind::Np) && total == total_size {
        degenerate = Some("every item of every sample was counted, so the limits say nothing".to_string());
    }
    let points = counts.iter().zip(size).enumerate().map(|(i, (c, s))| {
        let (value, half, hi_cap) = match kind {
            Kind::P => (c / s, 3. * (centre * (1. - centre) / s).sqrt(), 1.),
            Kind::Np => (*c, 3. * (centre * (1. - centre / s)).sqrt(), *s),
            Kind::C => (*c, 3. * centre.sqrt(), f64::INFINITY),
            Kind::U => (c / s, 3. * (centre / s).sqrt(), f64::INFINITY),
        };
        let lcl = (centre - half).max(0.);
        let ucl = (centre + half).min(hi_cap);
        // A value that is the limit but for rounding is on it, not outside.
        let tol = 1e-9 * centre;
        let out = if value > ucl + tol { 1 } else if value < lcl - tol { -1 } else { 0 };
        Point { row: i + 1, count: *c, size: *s, value, lcl, ucl, out }
    }).collect();
    Ok(Chart { centre, points, degenerate })
}

// ---------------------------------------------------------------- 109 gauge R and R

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub source: &'static str,
    pub df: f64,
    pub ss: f64,
    pub ms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grr {
    pub parts: usize,
    pub operators: usize,
    pub reps: usize,
    pub table: Vec<Row>,
    pub f_int: f64,
    pub p_int: f64,
    pub pooled: bool,
    pub repeat: f64,
    pub operator: f64,
    pub interaction: f64,
    pub part: f64,
    /// Components that came out negative: name and the value before it was set to 0.
    pub negative: Vec<(&'static str, f64)>,
    pub grr: f64,
    pub total: f64,
    pub pct_study: f64,
    pub pct_tol: Option<f64>,
    pub ndc: f64,
}

/// The interaction is pooled into repeatability when its p-value is above this.
pub const KEEP_AT: f64 = 0.25;

/// `cells[part][operator]` holds the repeated readings. Balanced: every cell has the same number of readings.
pub fn grr(cells: &[Vec<Vec<f64>>], tol: Option<f64>, sigmas: f64) -> Result<Grr, String> {
    let (p, o) = (cells.len(), cells.first().map_or(0, Vec::len));
    if p < 2 || o < 2 {
        return Err(format!("a gauge R&R needs at least 2 parts and 2 operators, and there are {p} parts and {o} operators"));
    }
    let r = cells[0][0].len();
    if r < 2 {
        return Err(format!("a gauge R&R needs at least 2 readings of each part by each operator, and there {}", if r == 1 { "is 1".to_string() } else { "are none".to_string() }));
    }
    let all: Vec<f64> = cells.iter().flatten().flatten().copied().collect();
    let (pf, of, rf) = (p as f64, o as f64, r as f64);
    let gm = { let m = all.iter().sum::<f64>() / all.len() as f64; m + all.iter().map(|x| x - m).sum::<f64>() / all.len() as f64 };
    let cm: Vec<Vec<f64>> = cells.iter().map(|row| row.iter().map(|c| c.iter().map(|x| x - gm).sum::<f64>() / rf).collect()).collect();
    let pm: Vec<f64> = cm.iter().map(|row| row.iter().sum::<f64>() / of).collect();
    let om: Vec<f64> = (0..o).map(|j| cm.iter().map(|row| row[j]).sum::<f64>() / pf).collect();
    let ss_part = of * rf * pm.iter().map(|x| x * x).sum::<f64>();
    let ss_op = pf * rf * om.iter().map(|x| x * x).sum::<f64>();
    let ss_cells = rf * cm.iter().flatten().map(|x| x * x).sum::<f64>();
    let ss_int = (ss_cells - ss_part - ss_op).max(0.);
    let ss_rep: f64 = cells.iter().enumerate().flat_map(|(i, row)| row.iter().enumerate().flat_map(move |(j, c)| c.iter().map(move |x| (i, j, *x)))).map(|(i, j, x)| (x - gm - cm[i][j]).powi(2)).sum();
    let (df_part, df_op, df_int, df_rep) = (pf - 1., of - 1., (pf - 1.) * (of - 1.), pf * of * (rf - 1.));
    let total_ss = ss_part + ss_op + ss_int + ss_rep;
    if !(total_ss > 8. * EPS * EPS * biggest(&all).powi(2)) {
        return Err("all readings are equal, so there is nothing to measure".into());
    }
    if cells.iter().flatten().all(|c| c.iter().all(|x| *x == c[0])) || ss_rep <= 8. * EPS * EPS * biggest(&all).powi(2) {
        return Err("the repeated readings of every part by every operator are identical, so the repeatability is 0 and cannot be trusted: the gauge may be too coarse, or the readings were copied".into());
    }
    let (ms_part, ms_op, ms_int, ms_rep) = (ss_part / df_part, ss_op / df_op, ss_int / df_int, ss_rep / df_rep);
    let f_int = ms_int / ms_rep;
    let p_int = if f_int == 0. { 1. } else { f_luck(f_int, df_int, df_rep) };
    let pooled = p_int > KEEP_AT;
    let ms_e = if pooled { (ss_int + ss_rep) / (df_int + df_rep) } else { ms_rep };
    let ms_i = if pooled { ms_e } else { ms_int };
    let mut negative = vec![];
    let mut clip = |name: &'static str, v: f64| { if v < 0. { negative.push((name, v)); 0. } else { v } };
    let interaction = if pooled { 0. } else { clip("interaction", (ms_int - ms_rep) / rf) };
    let operator = clip("operator", (ms_op - ms_i) / (pf * rf));
    let part = clip("part", (ms_part - ms_i) / (of * rf));
    let repeat = ms_e;
    let grr = repeat + operator + interaction;
    let total = grr + part;
    let ndc = 1.41 * (part / grr).sqrt();
    let table = vec![
        Row { source: "Part", df: df_part, ss: ss_part, ms: ms_part },
        Row { source: "Operator", df: df_op, ss: ss_op, ms: ms_op },
        Row { source: "Part x operator", df: df_int, ss: ss_int, ms: ms_int },
        Row { source: "Repeatability (within)", df: df_rep, ss: ss_rep, ms: ms_rep },
    ];
    Ok(Grr { parts: p, operators: o, reps: r, table, f_int, p_int, pooled, repeat, operator, interaction, part, negative, grr, total, pct_study: 100. * (grr / total).sqrt(), pct_tol: tol.map(|t| 100. * sigmas * grr.sqrt() / t), ndc })
}

/// Which percentage of a gauge study is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Share {
    #[default]
    Larger,
    Tolerance,
    Study,
}

/// [`grr_verdict`] on the percentage that was asked for. None for the tolerance when no tolerance was given.
pub fn grr_verdict_by(g: &Grr, share: Share) -> Option<(&'static str, f64, &'static str)> {
    let one = match share {
        Share::Larger => g.clone(),
        Share::Study => Grr { pct_tol: None, ..g.clone() },
        Share::Tolerance => Grr { pct_study: g.pct_tol?, ..g.clone() },
    };
    let (word, pct, of) = grr_verdict(&one);
    Some((word, pct, if share == Share::Tolerance { "the tolerance" } else { of }))
}

/// The usual rule: under 10 % is good, over 30 % is not, between is for the person to decide. The larger of the two
/// percentages is used when the tolerance was given. Returns the word, the percentage used and what it is a percentage of.
pub fn grr_verdict(g: &Grr) -> (&'static str, f64, &'static str) {
    let (pct, of) = match g.pct_tol {
        Some(t) if t > g.pct_study => (t, "the tolerance"),
        Some(_) => (g.pct_study, "the study variation"),
        None => (g.pct_study, "the study variation"),
    };
    (if pct < 10. { "PASS" } else if pct <= 30. { "MAYBE" } else { "FAIL" }, pct, of)
}
