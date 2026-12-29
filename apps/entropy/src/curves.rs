//! Curves that are fitted to values which are not normal, and the capability by them. The parameters are those of greatest
//! likelihood. Whether a curve fits is tested with the Kolmogorov-Smirnov distance. The parameters come from the same data, so the
//! usual table of that distance does not apply: its p value is found by drawing samples from the fitted curve and fitting each again
//! (a seeded bootstrap).
//!
//! Two methods turn a curve into Pp and Ppk. They give different numbers for one file, so the one that was used is always named.
//!
//! - Percentiles, as ISO 22514-2 has them: the distance from the median to a limit over the distance from the median to the point
//!   with 0.135 % of the curve beyond it.
//! - Z-scores: the share of the curve beyond a limit, turned into the standard deviations of a normal curve with the same share
//!   beyond, over 3. Ppl = -z(share below the lower limit) / 3, Ppu = z(share below the upper limit) / 3 and Pp = (zu - zl) / 6.

use crate::dist::{norm_cdf, norm_q};
use crate::groups::p_value;
use crate::johnson::anderson_darling;
use crate::sheet::short;

/// The fewest values that a curve is judged by, and the most that it is tested with (this program's own choice). The outer points lie
/// beyond most of the data, and with fewer values they say little.
pub const LEAST: usize = 50;
pub const MOST: usize = 5000;
/// The samples that are drawn for the test of a curve.
pub const DRAWS: usize = 499;

/// The shape and scale of greatest likelihood. None with fewer than 2 different failure times, or when the shape lies outside
/// 0.01 to 1000. Every time is above 0.
pub(crate) fn weibull(t: &[f64], failed: &[bool]) -> Option<(f64, f64)> {
    let mut at = t.iter().zip(failed).filter(|p| *p.1).map(|p| *p.0);
    let one = at.next()?;
    if !at.any(|x| x != one) {
        return None;
    }
    let top = t.iter().copied().fold(0.0_f64, f64::max);
    let r = failed.iter().filter(|f| **f).count() as f64;
    // Times over the longest one, so that no power overflows.
    let ln: Vec<f64> = t.iter().map(|x| (x / top).ln()).collect();
    let mean_failed = ln.iter().zip(failed).filter(|p| *p.1).map(|p| *p.0).sum::<f64>() / r;
    let slope = |b: f64| {
        let (mut s, mut sl) = (0.0_f64, 0.0_f64);
        for l in &ln {
            let w = (b * l).exp();
            s += w;
            sl += w * l;
        }
        sl / s - 1. / b - mean_failed
    };
    let (mut low, mut high) = (0.01_f64, 1000.0_f64);
    if !(slope(low) < 0. && slope(high) > 0.) {
        return None;
    }
    for _ in 0..100 {
        let m = (low + high) / 2.;
        if slope(m) < 0. { low = m } else { high = m }
    }
    let shape = (low + high) / 2.;
    let scale = top * (ln.iter().map(|l| (shape * l).exp()).sum::<f64>() / r).powf(1. / shape);
    Some((shape, scale))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Normal,
    Lognormal,
    Exponential,
    Weibull,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Normal => "normal",
            Family::Lognormal => "lognormal",
            Family::Exponential => "exponential",
            Family::Weibull => "Weibull",
        }
    }

    /// The two parameters of greatest likelihood (the second is not used by the exponential). None when the values do not vary,
    /// or for a family of values above 0 when one is not.
    pub fn fit(self, v: &[f64]) -> Option<(f64, f64)> {
        if !matches!(self, Family::Normal) && v.iter().any(|x| *x <= 0.) {
            return None;
        }
        let spread = |v: &[f64]| {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let s = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
            (s > 0. && s.is_finite()).then_some((m, s))
        };
        match self {
            Family::Normal => spread(v),
            Family::Lognormal => spread(&v.iter().map(|x| x.ln()).collect::<Vec<_>>()),
            Family::Exponential => Some((v.iter().sum::<f64>() / v.len() as f64, 0.)),
            Family::Weibull => weibull(v, &vec![true; v.len()]),
        }
    }

    fn below(self, (a, b): (f64, f64), x: f64) -> f64 {
        match self {
            Family::Normal => norm_cdf((x - a) / b),
            Family::Lognormal => norm_cdf((x.ln() - a) / b),
            Family::Exponential => -(-x / a).exp_m1(),
            Family::Weibull => -(-(x / b).powf(a)).exp_m1(),
        }
    }

    /// The same for any x: a family of values above 0 has none at or below 0.
    pub fn below_or_none(self, p: (f64, f64), x: f64) -> f64 {
        if x <= 0. && !matches!(self, Family::Normal) { 0. } else { self.below(p, x) }
    }

    /// The share of the curve above x, which keeps its digits at the upper end.
    pub fn above(self, (a, b): (f64, f64), x: f64) -> f64 {
        if x <= 0. && self.positive() {
            return 1.;
        }
        match self {
            Family::Normal => norm_cdf(-(x - a) / b),
            Family::Lognormal => norm_cdf(-(x.ln() - a) / b),
            Family::Exponential => (-x / a).exp(),
            Family::Weibull => (-(x / b).powf(a)).exp(),
        }
    }

    /// How many standard deviations from the middle of a normal curve the point lies that has the same share below it as x has on
    /// this curve: the normal score of x. The way back is [`Family::at_sigma`]. It ends at 40 either way.
    pub fn score(self, p: (f64, f64), x: f64) -> f64 {
        if x.is_nan() {
            return x;
        }
        if x <= 0. && self.positive() {
            return -40.;
        }
        match self {
            // These two are normal curves themselves, so nothing is rounded on the way.
            Family::Normal => (x - p.0) / p.1,
            Family::Lognormal => (x.ln() - p.0) / p.1,
            _ => {
                let above = self.above(p, x);
                if above < 0.5 { -norm_q(above) } else { norm_q(self.below(p, x)) }
            }
        }
    }

    /// Whether every value of the family is above 0.
    pub fn positive(self) -> bool {
        self != Family::Normal
    }

    /// The parameters in words.
    pub fn said(self, p: (f64, f64)) -> String {
        match self {
            Family::Normal => format!("mean {}, standard deviation {}", short(p.0), short(p.1)),
            Family::Lognormal => format!("mean of ln {}, standard deviation of ln {}", short(p.0), short(p.1)),
            Family::Exponential => format!("mean {}", short(p.0)),
            Family::Weibull => format!("shape {}, scale {}", short(p.0), short(p.1)),
        }
    }

    pub fn named(name: &str) -> Option<Family> {
        [Family::Normal, Family::Lognormal, Family::Exponential, Family::Weibull].into_iter().find(|f| f.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The point of the curve with the same share below it as a normal curve has at z standard deviations.
    pub fn at_sigma(self, (a, b): (f64, f64), z: f64) -> f64 {
        // The share above, which keeps its digits at the upper end.
        let above = norm_cdf(-z);
        match self {
            Family::Normal => a + b * z,
            Family::Lognormal => (a + b * z).exp(),
            Family::Exponential => -a * above.ln(),
            Family::Weibull => b * (-above.ln()).powf(1. / a),
        }
    }

    pub fn log_likelihood(self, (a, b): (f64, f64), v: &[f64]) -> f64 {
        let normal = |z: f64, sd: f64| -0.5 * (2. * std::f64::consts::PI).ln() - sd.ln() - z * z / 2.;
        v.iter()
            .map(|&x| match self {
                Family::Normal => normal((x - a) / b, b),
                Family::Lognormal => normal((x.ln() - a) / b, b) - x.ln(),
                Family::Exponential => -a.ln() - x / a,
                Family::Weibull => (a / b).ln() + (a - 1.) * (x / b).ln() - (x / b).powf(a),
            })
            .sum()
    }

    /// One value from the curve, from two even draws above 0 and below 1.
    fn draw(self, (a, b): (f64, f64), u: f64, w: f64) -> f64 {
        let bell = || (-2. * u.ln()).sqrt() * (std::f64::consts::TAU * w).cos();
        match self {
            Family::Normal => a + b * bell(),
            Family::Lognormal => (a + b * bell()).exp(),
            Family::Exponential => -a * u.ln(),
            Family::Weibull => b * (-u.ln()).powf(1. / a),
        }
    }

    /// The largest distance between the share of the values at or below a point and the share the curve puts there.
    pub fn distance(self, p: (f64, f64), sorted: &[f64]) -> f64 {
        let n = sorted.len() as f64;
        sorted.iter().enumerate().fold(0.0_f64, |d, (i, x)| {
            let f = self.below(p, *x);
            d.max((i + 1) as f64 / n - f).max(f - i as f64 / n)
        })
    }

    /// How often a sample from the fitted curve, fitted again, lies as far from its own curve as the data do from theirs.
    pub fn chance(self, p: (f64, f64), n: usize, distance: f64, seed: u64) -> f64 {
        let mut state = seed;
        // splitmix64: the same seed gives the same draws on every machine.
        let mut even = move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            ((z >> 12) as f64 + 0.5) / (1u64 << 52) as f64
        };
        let (mut far, mut made) = (0usize, 0usize);
        for _ in 0..DRAWS {
            let mut v: Vec<f64> = (0..n).map(|_| { let (u, w) = (even(), even()); self.draw(p, u, w) }).collect();
            let Some(q) = self.fit(&v) else { continue };
            v.sort_by(f64::total_cmp);
            made += 1;
            if self.distance(q, &v) >= distance {
                far += 1;
            }
        }
        (far + 1) as f64 / (made + 1) as f64
    }
}

/// How Pp and Ppk come out of a curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    #[default]
    Percentile,
    ZScore,
}

impl How {
    pub fn named(name: &str) -> Result<How, String> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "percentile" => Ok(How::Percentile),
            "zscore" => Ok(How::ZScore),
            _ => Err(format!("{name} is no method for a fitted curve. Use percentile or zscore")),
        }
    }

    pub fn words(self) -> &'static str {
        match self { How::Percentile => "percentile method (ISO 22514-2)", How::ZScore => "Z-score method" }
    }

    pub fn other(self) -> How {
        match self { How::Percentile => How::ZScore, How::ZScore => How::Percentile }
    }
}

/// Which method to use when, for the page, the window and the command line.
pub const WHEN: &str = "Use the method that your customer or your procedure names. The percentile method compares distances: from the median to the limit, and from the median to the point with 0.135 % beyond it. The Z-score method compares shares: its Ppk always agrees with the expected parts per million beyond the nearer limit, also for a skewed curve. If neither is named, take the Z-score method when the share of bad parts matters, and write down which one you used.";

/// Pp, Ppl, Ppu and Ppk by one method. A limit that is not given has none.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Four {
    pub pp: Option<f64>,
    pub ppl: Option<f64>,
    pub ppu: Option<f64>,
    pub ppk: Option<f64>,
}

impl Four {
    fn of(pp: Option<f64>, ppl: Option<f64>, ppu: Option<f64>) -> Four {
        Four { pp, ppl, ppu, ppk: [ppl, ppu].into_iter().flatten().reduce(f64::min) }
    }

    /// "Pp 1.29, Ppl 1.42, Ppu 1.16, Ppk 1.16"
    pub fn words(&self) -> String {
        [("Pp", self.pp), ("Ppl", self.ppl), ("Ppu", self.ppu), ("Ppk", self.ppk)].into_iter().filter_map(|(n, v)| Some(format!("{n} {}", short(v?)))).collect::<Vec<_>>().join(", ")
    }
}

/// What a fitted curve says of the limits.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub family: Family,
    pub params: (f64, f64),
    /// The points of the curve with 0.135 %, 50 % and 99.865 % below them.
    pub low: f64,
    pub mid: f64,
    pub high: f64,
    pub percentile: Four,
    pub zscore: Four,
    /// The share of the curve below the lower limit and above the upper one.
    pub below: Option<f64>,
    pub above: Option<f64>,
    /// The lower limit is 0 or less, and the curve has no values there. That side is not judged by it.
    pub bound: bool,
}

impl Held {
    pub fn by(&self, how: How) -> &Four {
        match how { How::Percentile => &self.percentile, How::ZScore => &self.zscore }
    }
}

/// The capability of a curve against the limits, by both methods.
pub fn held(family: Family, p: (f64, f64), least: Option<f64>, most: Option<f64>) -> Result<Held, String> {
    let (low, mid, high) = (family.at_sigma(p, -3.), family.at_sigma(p, 0.), family.at_sigma(p, 3.));
    if ![low, mid, high].iter().all(|x| x.is_finite()) || !(low < mid && mid < high) {
        return Err("the percentiles of the fitted curve cannot be worked out".into());
    }
    // Values above 0 cannot cross a lower limit of 0 or less, however close the curve comes to it.
    let bound = least.is_some_and(|l| l <= 0.) && family.positive();
    let lower = least.filter(|_| !bound);
    let percentile = Four::of(lower.zip(most).map(|(l, u)| (u - l) / (high - low)), lower.map(|l| (mid - l) / (mid - low)), most.map(|u| (u - mid) / (high - mid)));
    let (zl, zu) = (lower.map(|l| family.score(p, l)), most.map(|u| family.score(p, u)));
    let zscore = Four::of(zl.zip(zu).map(|(l, u)| (u - l) / 6.), zl.map(|z| -z / 3.), zu.map(|z| z / 3.));
    Ok(Held { family, params: p, low, mid, high, percentile, zscore, below: least.map(|l| family.below_or_none(p, l)), above: most.map(|u| family.above(p, u)), bound })
}

/// A curve that the values do not reject.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub family: Family,
    pub params: (f64, f64),
    /// The p of its test.
    pub chance: f64,
    /// Every curve that was tested, the closest by AIC first, with its p. The last one is the one that was taken.
    pub tried: Vec<(Family, f64)>,
}

/// The closest of `families` that the values do not reject at 5 %. An error holds the curves that were tried and the reason.
pub fn pick(values: &[f64], families: &[Family], seed: u64) -> Result<Picked, (Vec<(Family, f64)>, String)> {
    let n = values.len();
    if !(LEAST..=MOST).contains(&n) {
        return Err((vec![], format!("{n} values. From {LEAST} to {MOST} are needed (this program's own choice)")));
    }
    if values.windows(2).all(|w| w[0] == w[1]) {
        return Err((vec![], "the values do not vary".into()));
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let mut fits: Vec<(Family, (f64, f64), f64)> = vec![];
    for f in families {
        let Some(p) = f.fit(&v) else { continue };
        let k = if *f == Family::Exponential { 1. } else { 2. };
        let aic = 2. * k - 2. * f.log_likelihood(p, &v);
        if aic.is_finite() {
            fits.push((*f, p, aic));
        }
    }
    fits.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut tried = vec![];
    for (family, params, _) in fits {
        let chance = family.chance(params, n, family.distance(params, &v), seed);
        tried.push((family, chance));
        if chance >= 0.05 {
            return Ok(Picked { family, params, chance, tried });
        }
    }
    Err((tried, "no distribution that was tried fits (each is rejected at 5 %, or needs values above 0)".into()))
}

/// What a person asks for in a study: the closest curve, or one by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Closest,
    One(Family),
}

impl Ask {
    /// None for an empty text: no curve is asked for.
    pub fn named(name: &str) -> Result<Option<Ask>, String> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "normal" => Ok(None),
            "closest" => Ok(Some(Ask::Closest)),
            other => Family::named(other).map(|f| Some(Ask::One(f))).ok_or_else(|| format!("{name} is no curve that is fitted here. Use closest, normal, lognormal, exponential or weibull")),
        }
    }
}

/// The answer to [`Ask`] for the values of a study. It takes a moment, because every curve is tested with samples.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Curve(Picked),
    /// The normal curve stays, and why.
    Normal(String),
    /// Why there is no curve.
    None(String),
}

fn tried_words(all: &[(Family, f64)]) -> String {
    if all.is_empty() { String::new() } else { format!(" Tested: {}.", all.iter().map(|(f, p)| format!("{}, {}", f.name(), p_value(*p))).collect::<Vec<_>>().join("; ")) }
}

/// Finds the curve. For the closest one, the normal curve stays when Anderson and Darling's test does not speak against it, and
/// when no other one fits.
pub fn find(values: &[f64], ask: Ask) -> Found {
    let normal = anderson_darling(values);
    let families: &[Family] = match &ask {
        Ask::Closest => &[Family::Lognormal, Family::Exponential, Family::Weibull],
        Ask::One(f) => std::slice::from_ref(f),
    };
    if ask == Ask::Closest && let Some((_, p)) = normal && p >= 0.05 {
        return Found::Normal(format!("Nothing speaks against normal values (Anderson-Darling, {}), so no other curve was taken, and the indices are the ordinary ones.", p_value(p)));
    }
    match pick(values, families, 1) {
        Ok(p) => Found::Curve(p),
        // Without another curve the ordinary study decides. It holds its PASS back itself when the values are far from normal.
        Err((tried, why)) if ask == Ask::Closest => Found::Normal(format!("No other curve was taken: {why}.{} The indices are the ordinary ones.", tried_words(&tried))),
        Err((tried, why)) => Found::None(format!("{why}.{}", tried_words(&tried)).trim_end_matches('.').to_string()),
    }
}

impl Picked {
    pub fn words(&self) -> String {
        format!("Curve: {} ({}), {} by the Kolmogorov-Smirnov distance with {DRAWS} drawn samples. A curve is rejected below 0.05.{}", self.family.name(), self.family.said(self.params), p_value(self.chance), if self.tried.len() > 1 { tried_words(&self.tried) } else { String::new() })
    }
}
