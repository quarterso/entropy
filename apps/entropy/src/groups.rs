//! Is the difference between groups real, or is it luck? Two groups are held against each other without asking that
//! they spread alike (Welch), and by their order alone (Mann and Whitney). More than two are asked together first, and
//! then pair by pair, with a harder test for each pair the more pairs there are (Holm).

use crate::sheet::{Cells, Sheet, short};

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub count: usize,
    pub mean: f64,
    pub spread: f64,
    pub middle: f64,
    /// The 95 % confidence interval of the mean.
    pub within: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    /// The mean of b less the mean of a, and the 95 % confidence interval of that, for this pair alone.
    pub apart: f64,
    pub within: (f64, f64),
    /// How often luck alone makes a difference this large, when there is none.
    pub luck: f64,
    /// The same from the order of the values, which a few wild ones cannot spoil.
    pub luck_by_order: f64,
    /// Whether `luck_by_order` was counted exactly. If not, it comes from the normal curve.
    pub order_exact: bool,
    /// `luck`, made harder because several pairs were asked.
    pub luck_of_all: f64,
    /// The difference in units of the spread: 0.2 is small, 0.8 is large.
    pub size: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub groups: Vec<Group>,
    pub pairs: Vec<Pair>,
    /// For three and more groups: how often luck alone makes them differ this much.
    pub luck: Option<f64>,
    pub words: Vec<String>,
}

// ---------- the curves of chance

/// The logarithm of the gamma function, by Lanczos.
pub(crate) fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 9] = [0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7];
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1. - x);
    }
    let x = x - 1.;
    let t = x + 7.5;
    let s = C.iter().enumerate().skip(1).fold(C[0], |s, (i, c)| s + c / (x + i as f64));
    0.5 * (2. * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + s.ln()
}

/// The regularised incomplete beta function, by its continued fraction (Lentz).
pub(crate) fn beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0. {
        return 0.;
    }
    if x >= 1. {
        return 1.;
    }
    if x > (a + 1.) / (a + b + 2.) {
        return 1. - beta(b, a, 1. - x);
    }
    let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1. - x).ln()).exp() / a;
    let keep = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let mut d = 1. / keep(1. - (a + b) * x / (a + 1.));
    let (mut c, mut f) = (1., d);
    // The number of steps grows with the root of the degrees of freedom: 500 were too few for some hundred thousand rows.
    for m in 1..50_000 {
        let m = f64::from(m);
        for n in [m * (b - m) * x / ((a + 2. * m - 1.) * (a + 2. * m)), -(a + m) * (a + b + m) * x / ((a + 2. * m) * (a + 2. * m + 1.))] {
            d = 1. / keep(1. + n * d);
            c = keep(1. + n / c);
            f *= d * c;
        }
        if (d * c - 1.).abs() < 1e-15 {
            break;
        }
    }
    front * f
}

/// How often a t of this size or more comes by luck, to either side.
pub fn t_luck(t: f64, df: f64) -> f64 {
    beta(df / 2., 0.5, df / (df + t * t))
}

/// The t that is passed by luck in one of so many cases, to either side.
pub(crate) fn t_for(luck: f64, df: f64) -> f64 {
    let (mut a, mut b) = (0., 1e3);
    // Two pairs at a level of 99.99 % need a t of 6366.
    while t_luck(b, df) > luck && b < 1e15 {
        b *= 2.;
    }
    for _ in 0..200 {
        let m = (a + b) / 2.;
        if t_luck(m, df) > luck { a = m } else { b = m }
    }
    (a + b) / 2.
}

pub(crate) fn f_luck(f: f64, d1: f64, d2: f64) -> f64 {
    beta(d2 / 2., d1 / 2., d2 / (d2 + d1 * f))
}

/// Both ends of the bell together, beyond z.
pub(crate) fn bell(z: f64) -> f64 {
    // The bell is a t with no end of freedom; its own series keeps more digits.
    let z = z.abs();
    if z > 38. {
        return 0.;
    }
    if z < 3. {
        let (mut s, mut term, mut k) = (z, z, 1.);
        while term.abs() > 1e-17 * s.abs() && k < 400. {
            term *= z * z / (2. * k + 1.);
            s += term;
            k += 1.;
        }
        return (1. - 2. * s * (-z * z / 2.).exp() / (2. * std::f64::consts::PI).sqrt()).max(0.);
    }
    let f = (1..=60).rev().fold(0., |f, k| f64::from(k) / (z + f));
    2. * (-z * z / 2.).exp() / (2. * std::f64::consts::PI).sqrt() / (z + f)
}

// ---------- the tests

fn group(name: &str, v: &[f64]) -> Group {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    // The second sum takes away what rounding left in the first.
    let mean = mean + v.iter().map(|x| x - mean).sum::<f64>() / n;
    let spread = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.)).sqrt();
    let mut s = v.to_vec();
    s.sort_unstable_by(f64::total_cmp);
    let middle = (s[(s.len() - 1) / 2] + s[s.len() / 2]) / 2.;
    let w = t_for(0.05, n - 1.) * spread / n.sqrt();
    Group { name: name.into(), count: v.len(), mean, spread, middle, within: (mean - w, mean + w) }
}

/// Why a p by order is not exact.
const NOT_EXACT: &str = "The Mann-Whitney p-value is exact only if both groups have fewer than 50 values and no value occurs twice.";

/// By order alone (Mann and Whitney), two-sided, and whether the p was counted exactly. Exact when both groups have fewer than 50
/// values and none occurs twice: how many of the orders of all values give a U as far out (Mann and Whitney 1947; R's wilcox.test has
/// the same limits). Otherwise by the normal curve, with the correction for values that are alike, and for steps.
pub fn by_order(a: &[f64], b: &[f64]) -> (f64, bool) {
    if a.is_empty() || b.is_empty() {
        return (1., false);
    }
    let mut all: Vec<(f64, bool)> = a.iter().map(|v| (*v, true)).chain(b.iter().map(|v| (*v, false))).collect();
    all.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let (n, m, all_n) = (a.len() as f64, b.len() as f64, all.len() as f64);
    let (mut rank, mut ties, mut i) = (0., 0., 0);
    while i < all.len() {
        let e = i + all[i..].iter().take_while(|x| x.0 == all[i].0).count();
        let k = (e - i) as f64;
        rank += (i as f64 + (k + 1.) / 2.) * all[i..e].iter().filter(|x| x.1).count() as f64;
        ties += k * k * k - k;
        i = e;
    }
    let u = rank - n * (n + 1.) / 2.;
    // Going up through the values: item i, taken as the k-th of a (both from 0), has i - k values of b below it, and adds them to U.
    // ways[k][v] is in how many orders the first k of a have U = v.
    if ties == 0. && a.len() < 50 && b.len() < 50 {
        let (na, nb) = (a.len(), b.len());
        let mut ways = vec![vec![0f64; na * nb + 1]; na + 1];
        ways[0][0] = 1.;
        for i in 0..na + nb {
            for k in (i.saturating_sub(nb)..=i.min(na - 1)).rev() {
                for v in 0..=(k * nb).min(na * nb - (i - k)) {
                    let w = ways[k][v];
                    ways[k + 1][v + i - k] += w;
                }
            }
        }
        let (every, u) = (ways[na].iter().sum::<f64>(), u.round() as usize);
        // The tail on the side of U. The orders are the same seen from both ends.
        let u = u.min(na * nb - u);
        let tail = ways[na][..=u].iter().sum::<f64>() / every;
        return ((2. * tail).min(1.), true);
    }
    let s = (n * m / 12. * (all_n + 1. - ties / (all_n * (all_n - 1.)))).sqrt();
    let z = u - n * m / 2.;
    (if s == 0. { 1. } else { bell((z.abs() - 0.5).max(0.) / s).min(1.) }, false)
}

/// "exact" or "normal approximation", for the words beside a p by order.
pub fn order_words(exact: bool) -> &'static str {
    if exact { "exact" } else { "normal approximation" }
}

fn pair(g: &[Group], v: &[Vec<f64>], a: usize, b: usize) -> Pair {
    let (x, y) = (&g[a], &g[b]);
    let (sx, sy) = (x.spread.powi(2) / x.count as f64, y.spread.powi(2) / y.count as f64);
    let s = (sx + sy).sqrt();
    let apart = y.mean - x.mean;
    let df = if s > 0. { (sx + sy).powi(2) / (sx * sx / (x.count as f64 - 1.) + sy * sy / (y.count as f64 - 1.)) } else { 1. };
    // Two groups that never vary and are not the same: no test can say anything, and R refuses them too.
    let luck = if s > 0. { t_luck(apart / s, df) } else if apart == 0. { 1. } else { f64::NAN };
    let w = if s > 0. { t_for(0.05, df) * s } else { 0. };
    let n = (x.count + y.count) as f64;
    let both = (((x.count as f64 - 1.) * x.spread.powi(2) + (y.count as f64 - 1.) * y.spread.powi(2)) / (n - 2.)).sqrt();
    // Hedges: a little less for few values.
    let size = if both > 0. { apart / both * (1. - 3. / (4. * (n - 2.) - 1.)) } else { 0. };
    let (luck_by_order, order_exact) = by_order(&v[a], &v[b]);
    Pair { a, b, apart, within: (apart - w, apart + w), luck, luck_by_order, order_exact, luck_of_all: luck, size }
}

/// All groups at once, without asking that they spread alike (Welch, 1951).
fn together(g: &[Group]) -> Option<f64> {
    if g.iter().any(|g| g.spread == 0.) {
        return None;
    }
    let k = g.len() as f64;
    let w: Vec<f64> = g.iter().map(|g| g.count as f64 / g.spread.powi(2)).collect();
    let sum: f64 = w.iter().sum();
    let mean = w.iter().zip(g).map(|(w, g)| w * g.mean).sum::<f64>() / sum;
    let top = w.iter().zip(g).map(|(w, g)| w * (g.mean - mean).powi(2)).sum::<f64>() / (k - 1.);
    let l: f64 = w.iter().zip(g).map(|(w, g)| (1. - w / sum).powi(2) / (g.count as f64 - 1.)).sum();
    let f = top / (1. + 2. * (k - 2.) / (k * k - 1.) * l);
    Some(f_luck(f, k - 1., (k * k - 1.) / (3. * l)))
}

/// "p = 0.017". It never rounds over the limit of 0.05, and a tiny one is "p < 0.001".
pub fn p_value(p: f64) -> String {
    if p < 0.001 {
        return "p < 0.001".into();
    }
    let to = |digits: i32| { let k = 10f64.powi(digits - 1 - p.log10().floor() as i32); (p * k).round() / k };
    let shown = (2..8).map(to).find(|r| *r != 0.05 && (*r < 0.05) == (p < 0.05)).unwrap_or(p);
    format!("p = {}", short(shown))
}

/// Both ends of an interval with as many digits as its width deserves, and never 0 for an end that is not 0.
fn interval(a: f64, b: f64) -> (String, String) {
    if !(b > a) {
        return (short(a), short(b));
    }
    let to = |digits: i32| { let k = 10f64.powi(digits - (b - a).log10().floor() as i32); [a, b].map(|v| (v * k).round() / k) };
    let [x, y] = (2..9).map(to).find(|r| (r[0] == 0.) == (a == 0.) && (r[1] == 0.) == (b == 0.)).unwrap_or([a, b]);
    (short(x), short(y))
}

/// The group of each row by the column `by`, and the names of the groups. The first name is the empty one: rows that belong to no group.
fn rows_of(s: &Sheet, by: usize) -> Option<(Vec<u32>, Vec<String>)> {
    // Every word of a column of words is a group, also None, NA or -: here such a word is often a level of its own, an
    // additive of None or a polarity of + and -. A column of numbers gives a group for each value, a code or a date.
    match &s.columns.get(by)?.cells {
        Cells::Words { rows, words } => Some((rows.clone(), words.clone())),
        Cells::Numbers(_) => crate::bars::categories(s, by, usize::MAX, "comparison").ok().map(|cats| (cats.rows, cats.names)),
    }
}

/// The numbers of one column for each group of another, in the order in which the groups come.
pub fn split(s: &Sheet, by: usize, what: usize) -> Vec<(String, Vec<f64>)> {
    let Some(v) = s.columns.get(what).filter(|_| by != what).and_then(|c| c.numbers()) else { return vec![] };
    let Some((rows, names)) = rows_of(s, by) else { return vec![] };
    let mut out: Vec<(String, Vec<f64>)> = names.into_iter().map(|w| (w, vec![])).collect();
    rows.iter().zip(v).filter(|x| x.1.is_finite()).for_each(|(w, v)| out[*w as usize].1.push(*v));
    out.into_iter().skip(1).filter(|g| !g.1.is_empty()).collect()
}

/// "Left out of B: 5 of 20 readings (not a number or empty)." for each group of [`split`] that lost a reading, also for one that lost all.
fn left_out(s: &Sheet, by: usize, what: usize) -> Vec<String> {
    const FEW: usize = 12;
    let Some(v) = s.columns.get(what).filter(|_| by != what).and_then(|c| c.numbers()) else { return vec![] };
    let Some((rows, names)) = rows_of(s, by) else { return vec![] };
    let mut counts = vec![(0usize, 0usize); names.len()];
    for (w, x) in rows.iter().zip(v) {
        let g = &mut counts[*w as usize];
        g.0 += usize::from(!x.is_finite());
        g.1 += 1;
    }
    let mut said: Vec<String> = names.iter().zip(&counts).skip(1).filter(|(_, n)| n.0 > 0).map(|(name, (left, all))| format!("Left out of {name}: {left} of {all} {} (not a number or empty).", if *all == 1 { "reading" } else { "readings" })).collect();
    let more = said.len().saturating_sub(FEW);
    if more > 0 {
        said.truncate(FEW);
        said.push(format!("Readings of {more} more {} left out too.", if more == 1 { "group are" } else { "groups are" }));
    }
    said
}

/// Holds the groups of the column `by` against each other in the numbers of `what`, and says which readings had no number. Err: why there is
/// no comparison. A table that was not read whole, and rows in several units, give none, as they give no capability.
pub fn of_sheet(s: &Sheet, by: usize, what: usize) -> Result<Answer, String> {
    let picked = s.columns.get(what);
    let names: Vec<&str> = [picked, s.columns.get(by)].into_iter().flatten().map(|c| c.name.as_str()).collect();
    if let Some(why) = s.gap_words(&names).or_else(|| s.doubt_words(&names)).or_else(|| picked.and_then(|c| s.mixed_units(c))) {
        return Err(format!("Not checked: {why}"));
    }
    let left = left_out(s, by, what);
    match compare(&split(s, by, what)) {
        Ok(mut a) => {
            a.words.extend(left);
            Ok(a)
        }
        Err(e) if left.is_empty() => Err(e),
        Err(e) => Err(format!("{e}. {}", left.join(" ").trim_end_matches('.'))),
    }
}

/// Holds groups of values against each other. What is no number is left out.
pub fn compare(named: &[(String, Vec<f64>)]) -> Result<Answer, String> {
    let named: Vec<(String, Vec<f64>)> = named.iter().map(|(n, v)| (n.clone(), v.iter().copied().filter(|x| x.is_finite()).collect())).collect();
    if named.len() < 2 {
        return Err("At least two groups are needed".into());
    }
    if named.len() > 40 {
        return Err(format!("{} groups are too many. Up to 40 can be compared", named.len()));
    }
    if let Some((n, v)) = named.iter().find(|g| g.1.len() < 2) {
        return Err(format!("{n} has {}. Each group needs at least 2", if v.len() == 1 { "1 value".to_string() } else { format!("{} values", v.len()) }));
    }
    let values: Vec<Vec<f64>> = named.iter().map(|g| g.1.clone()).collect();
    let groups: Vec<Group> = named.iter().map(|(n, v)| group(n, v)).collect();
    let mut pairs: Vec<Pair> = (0..groups.len()).flat_map(|a| (a + 1..groups.len()).map(move |b| (a, b))).map(|(a, b)| pair(&groups, &values, a, b)).collect();
    let luck = if groups.len() > 2 { together(&groups) } else { None };
    // Holm: the surest pair has to stand against all, the next against one less.
    let mut order: Vec<usize> = (0..pairs.len()).filter(|i| pairs[*i].luck.is_finite()).collect();
    order.sort_unstable_by(|a, b| pairs[*a].luck.total_cmp(&pairs[*b].luck));
    let (many, mut most) = (order.len(), 0f64);
    for (i, p) in order.into_iter().enumerate() {
        most = most.max(pairs[p].luck * (many - i) as f64).min(1.);
        pairs[p].luck_of_all = most;
    }
    let mut words = vec![];
    let real = |p: &&Pair| p.luck_of_all < 0.05;
    // The interval is that of the pair alone, and p is made harder for all pairs, so with three groups both say so.
    let two = groups.len() == 2;
    if let Some(l) = luck {
        words.push(format!("{} ({}, Welch's ANOVA).", if l < 0.05 { "Significant difference between the group means" } else { "No significant difference between the group means" }, p_value(l)));
    }
    // The surest first. There can be more than a person reads, and then that is said.
    let mut sure: Vec<&Pair> = pairs.iter().filter(real).collect();
    sure.sort_by(|a, b| a.luck_of_all.total_cmp(&b.luck_of_all));
    for p in sure.iter().take(12) {
        let (x, y) = (&groups[p.a], &groups[p.b]);
        let (from, to) = interval(p.within.0.abs().min(p.within.1.abs()), p.within.0.abs().max(p.within.1.abs()));
        let under = if two { format!("{}, Welch's t-test", p_value(p.luck)) } else { format!("{} corrected for all pairs, Holm", p_value(p.luck_of_all)) };
        words.push(format!("Mean of {} is {} {} than mean of {} (95 % confidence interval {} to {}{}, {under}).", y.name, short(p.apart.abs()), if p.apart > 0. { "higher" } else { "lower" }, x.name, from, to, if two { "" } else { " for this pair alone" }));
    }
    if sure.len() > 12 {
        words.push(format!("{} more {} significantly.", sure.len() - 12, if sure.len() == 13 { "pair differs" } else { "pairs differ" }));
    }
    if !two && sure.is_empty() && pairs.iter().all(|p| p.luck.is_finite()) {
        words.push("No single pair of groups differs significantly (corrected for all pairs, Holm).".into());
    }
    if let Some(p) = pairs.iter().find(|p| p.luck.is_nan()) {
        words.push(format!("The values of {} and {} do not vary, so no test is possible. Use values with more digits, or measure more samples.", groups[p.a].name, groups[p.b].name));
    } else if let (Some(g), true) = (groups.iter().find(|g| g.spread == 0.), !two) {
        words.push(format!("The values of {} do not vary. A test of all groups together is not possible, only of each pair.", g.name));
    }
    if two && pairs[0].luck.is_finite() && sure.is_empty() {
        let p = &pairs[0];
        let (from, to) = interval(p.within.0, p.within.1);
        words.push(format!("No significant difference ({}, Welch's t-test). 95 % confidence interval of the difference: {} to {}. If that range is too wide for your purpose, measure more samples.", p_value(p.luck), from, to));
    }
    if let Some(p) = pairs.iter().find(|p| (p.luck_of_all < 0.05) != (p.luck_by_order < 0.05) && (p.luck / p.luck_by_order.max(1e-12)).ln().abs() > 1.5) {
        words.push(format!("For {} and {} the rank test disagrees with the t-test ({}, Mann-Whitney, {}{}). Outliers can cause this. Check the curves.", groups[p.a].name, groups[p.b].name, p_value(p.luck_by_order), order_words(p.order_exact), if two { "" } else { ", not corrected" }));
        if !p.order_exact {
            words.push(NOT_EXACT.into());
        }
    } else if two && pairs[0].luck.is_finite() {
        words.push(format!("By the order of the values alone: {} (Mann-Whitney, {}).", p_value(pairs[0].luck_by_order), order_words(pairs[0].order_exact)));
    }
    if let Some(g) = groups.iter().find(|g| g.count < 5) {
        words.push(format!("{} has only {} values. With so few values the result is uncertain.", g.name, g.count));
    }
    Ok(Answer { groups, pairs, luck, words })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a / b - 1.).abs() <= part, "{a} is not {b}");
    }

    fn of(v: &[(&str, &[f64])]) -> Answer {
        compare(&v.iter().map(|(n, v)| (n.to_string(), v.to_vec())).collect::<Vec<_>>()).unwrap()
    }

    const ONE: &[f64] = &[0.7, -1.6, -0.2, -1.2, -0.1, 3.4, 3.7, 0.8, 0.0, 2.0];
    const TWO: &[f64] = &[1.9, 0.8, 1.1, 0.1, -0.1, 4.4, 5.5, 1.6, 4.6, 3.4];

    #[test]
    fn a_table_is_cut_into_groups() {
        let s = Sheet::read(b"motor,amps\nM1,1\nM2,2\n,9\nM1,3\nM2,\n").unwrap();
        assert_eq!(split(&s, 0, 1), [("M1".to_string(), vec![1., 3.]), ("M2".into(), vec![2.])]);
        assert!(split(&s, 1, 0).is_empty() && split(&s, 9, 9).is_empty());
    }

    #[test]
    fn what_never_varies_proves_nothing() {
        let a = of(&[("a", &[1., 1.]), ("b", &[2., 2.])]);
        assert!(a.words[0].contains("do not vary") && !a.words.iter().any(|w| w.contains("p =") || w.contains("p <") || w.contains("No significant")), "{:?}", a.words);
        let a = of(&[("a", &[1., 1., 1.]), ("b", &[2., 2.1, 1.9]), ("c", &[7., 7.2, 7.1])]);
        assert!(a.luck.is_none() && a.words.iter().any(|w| w.starts_with("The values of a do not vary")), "{:?}", a.words);
    }

    #[test]
    fn the_surest_pairs_come_first_and_the_others_are_counted() {
        let v: Vec<(String, Vec<f64>)> = (0..7).map(|g| (format!("g{g}"), (0..6).map(|i| f64::from(g * g) + f64::from(i) * 0.01).collect())).collect();
        let a = compare(&v).unwrap();
        let told: Vec<&String> = a.words.iter().filter(|w| w.contains("higher than")).collect();
        assert_eq!(told.len(), 12);
        assert!(told[0].starts_with("Mean of g6 is") && told[0].contains("than mean of g0"), "{told:?}");
        assert!(a.words.iter().any(|w| w == "9 more pairs differ significantly."), "{:?}", a.words);
    }

    /// Student's own data on sleep, with what R says of it: t.test and wilcox.test.
    #[test]
    fn two_groups_agree_with_r() {
        let a = of(&[("one", ONE), ("two", TWO)]);
        let p = &a.pairs[0];
        near(p.luck, 0.079_39, 1e-3);
        near(p.within.0, -0.205_483_2, 1e-4);
        near(p.within.1, 3.365_483_2, 1e-5);
        near(p.luck_by_order, 0.069_33, 1e-3);
        assert!(a.luck.is_none());
        assert_eq!(a.words[0], "No significant difference (p = 0.079, Welch's t-test). 95 % confidence interval of the difference: -0.21 to 3.37. If that range is too wide for your purpose, measure more samples.");
        // One that differs, up and down: the same numbers without their sign.
        let more: Vec<f64> = TWO.iter().map(|v| v + 2.).collect();
        for (a, word) in [(of(&[("one", ONE), ("two", &more)]), "Mean of two is 3.58 higher than mean of one"), (of(&[("two", &more), ("one", ONE)]), "Mean of one is 3.58 lower than mean of two")] {
            assert_eq!(a.words[0], format!("{word} (95 % confidence interval 1.79 to 5.37, p < 0.001, Welch's t-test)."));
        }
    }

    /// R's PlantGrowth: oneway.test gives F = 5.181 on 2 and 17.128, p = 0.01739.
    #[test]
    fn three_groups_agree_with_r() {
        let a = of(&[
            ("ctrl", &[4.17, 5.58, 5.18, 6.11, 4.50, 4.61, 5.17, 4.53, 5.33, 5.14]),
            ("trt1", &[4.81, 4.17, 4.41, 3.59, 5.87, 3.83, 6.03, 4.89, 4.32, 4.69]),
            ("trt2", &[6.31, 5.12, 5.54, 5.50, 5.37, 5.29, 4.92, 6.15, 5.80, 5.26]),
        ]);
        near(a.luck.unwrap(), 0.017_39, 1e-3);
        let p = a.pairs.iter().find(|p| (p.a, p.b) == (1, 2)).unwrap();
        near(p.apart, 0.865, 1e-9);
        assert!(p.luck_of_all < 0.05 && (p.luck_of_all / p.luck - 3.).abs() < 1e-9);
        assert_eq!(a.pairs.iter().filter(|p| p.luck_of_all < 0.05).count(), 1);
        // The interval is not corrected and p is, so the sentence says of both what they are.
        assert_eq!(a.words[0], "Significant difference between the group means (p = 0.017, Welch's ANOVA).");
        assert!(a.words[1].starts_with("Mean of trt2 is 0.865 higher than mean of trt1 (95 % confidence interval ") && a.words[1].ends_with(" for this pair alone, p = 0.028 corrected for all pairs, Holm)."), "{:?}", a.words);
    }

    #[test]
    fn the_curves_of_chance_are_those_of_the_tables() {
        near(t_luck(2.228_139, 10.), 0.05, 1e-6);
        near(t_luck(12.706_205, 1.), 0.05, 1e-6);
        near(t_for(0.05, 30.), 2.042_272, 1e-6);
        near(bell(1.959_963_984_540), 0.05, 1e-11);
        near(bell(3.290_526_731_492), 0.001, 1e-10);
        near(bell(6.), 1.973_175_290_075_396e-9, 1e-9);
        near(f_luck(3.354_131, 2., 27.), 0.05, 1e-5);
        near(ln_gamma(10.), 362_880f64.ln(), 1e-13);
    }

    /// Groups that are alike are called different in about one of twenty cases, and not more.
    #[test]
    fn luck_is_called_luck() {
        let mut s = 88_172_645_463_325_252u64;
        let mut dice = move || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 11) as f64 / (1u64 << 53) as f64 };
        let mut draw = |n: usize, k: f64| -> Vec<f64> { (0..n).map(|_| k * (-2. * dice().max(1e-300).ln()).sqrt() * (2. * std::f64::consts::PI * dice()).cos()).collect() };
        let (mut two, mut three) = (0, 0);
        for _ in 0..4000 {
            // Of other size and other spread, where the plain test goes wrong.
            two += i32::from(of(&[("a", &draw(8, 1.)), ("b", &draw(30, 4.))]).pairs[0].luck_of_all < 0.05);
            three += i32::from(of(&[("a", &draw(12, 1.)), ("b", &draw(12, 2.)), ("c", &draw(12, 3.))]).pairs.iter().any(|p| p.luck_of_all < 0.05));
        }
        assert!((150..250).contains(&two), "{two}");
        assert!((110..230).contains(&three), "{three}");
    }

    #[test]
    fn odd_groups_are_refused_or_told() {
        assert!(compare(&[("a".into(), vec![1., 2.])]).is_err());
        assert!(compare(&[("a".into(), vec![1., f64::NAN]), ("b".into(), vec![1., 2.])]).unwrap_err().contains("a has 1 value."));
        let a = of(&[("a", &[1., 1., 1.]), ("b", &[1., 1., 1.])]);
        assert_eq!((a.pairs[0].luck, a.pairs[0].luck_by_order, a.pairs[0].size), (1., 1., 0.));
        assert!(a.words.iter().any(|w| w.contains("only 3 values")));
        assert_eq!([0.0166, 0.7, 1., 0.000_08, 0.0496, 0.0504, 0.049_99].map(p_value), ["p = 0.017", "p = 0.7", "p = 1", "p < 0.001", "p = 0.0496", "p = 0.0504", "p = 0.04999"]);
        assert_eq!(interval(0.0004, 3.2), ("0.0004".into(), "3.2".into()), "an end that is not 0 is not shown as 0");
        // Nothing here claims the truth: what is told is an estimate with its interval.
        assert!(!a.words.iter().any(|w| w.contains("truly") || w.contains("true") || w.contains("Luck")), "{:?}", a.words);
    }
}
