//! The Johnson transformation (job 32): of the three families of curves that Johnson named, the one that makes the values the most
//! normal. The four percentiles of Slifker and Shapiro (1980) give the curve for one spacing z; every z from 0.25 to 1.25 in steps of
//! 0.01 is tried, and the curve whose values have the largest p of the Anderson-Darling test is taken.

use crate::dist::norm_cdf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Family {
    /// Without ends.
    Su,
    /// With two ends.
    Sb,
    /// With one end: a logarithm.
    Sl,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    pub family: Family,
    pub gamma: f64,
    pub eta: f64,
    pub lambda: f64,
    pub epsilon: f64,
}

impl Curve {
    /// The value on the normal scale. NaN outside of the ends of the curve.
    pub fn at(&self, x: f64) -> f64 {
        let u = x - self.epsilon;
        self.gamma + self.eta * match self.family {
            Family::Su => (u / self.lambda).asinh(),
            Family::Sb => (u / (self.lambda - u)).ln(),
            Family::Sl => u.ln(),
        }
    }

    pub fn words(&self) -> String {
        let n = crate::tidy::num;
        match self.family {
            Family::Su => format!("SU (no ends): y = {} + {} asinh((x - {}) / {})", n(self.gamma), n(self.eta), n(self.epsilon), n(self.lambda)),
            Family::Sb => format!("SB (ends at {} and {}): y = {} + {} ln((x - {}) / ({} - x))", n(self.epsilon), n(self.epsilon + self.lambda), n(self.gamma), n(self.eta), n(self.epsilon), n(self.epsilon + self.lambda)),
            Family::Sl => format!("SL (one end at {}): y = {} + {} ln(x - {})", n(self.epsilon), n(self.gamma), n(self.eta), n(self.epsilon)),
        }
    }
}

/// The Anderson-Darling test of a normal curve with the mean and spread of the values: the statistic with its correction for the
/// number of values, and its p (D'Agostino and Stephens 1986). None without spread.
pub fn anderson_darling(v: &[f64]) -> Option<(f64, f64)> {
    let n = v.len();
    if n < 8 || v.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let mean = v.iter().sum::<f64>() / n as f64;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
    if !(sd > 0.) || !sd.is_finite() {
        return None;
    }
    let mut z: Vec<f64> = v.iter().map(|x| (x - mean) / sd).collect();
    z.sort_by(f64::total_cmp);
    let ln = |p: f64| p.max(1e-300).ln();
    let sum: f64 = (0..n).map(|i| (2 * i + 1) as f64 * (ln(norm_cdf(z[i])) + ln(norm_cdf(-z[n - 1 - i])))).sum();
    let m = n as f64;
    let a = (-m - sum / m) * (1. + 0.75 / m + 2.25 / (m * m));
    let p = if a >= 0.6 {
        (1.2937 - 5.709 * a + 0.0186 * a * a).exp()
    } else if a > 0.34 {
        (0.9177 - 4.279 * a - 1.38 * a * a).exp()
    } else if a > 0.2 {
        1. - (-8.318 + 42.796 * a - 59.938 * a * a).exp()
    } else {
        1. - (-13.436 + 101.14 * a - 223.73 * a * a).exp()
    };
    // The formula turns up again far out, where the test has long said no.
    Some((a, if a > 13. { 0. } else { p.clamp(0., 1.) }))
}

/// The value at place n p + 1/2 of the sorted values, between two of them on a straight line.
fn place(x: &[f64], p: f64) -> f64 {
    let n = x.len();
    let k = (n as f64 * p + 0.5).clamp(1., n as f64);
    let i = k as usize;
    if i >= n { x[n - 1] } else { x[i - 1] + (k - i as f64) * (x[i] - x[i - 1]) }
}

/// The curves for one z that hold every value inside their ends. `x` is sorted.
fn curves(x: &[f64], z: f64) -> Vec<Curve> {
    let [a, b, c, d] = [-3. * z, -z, z, 3. * z].map(|t| place(x, norm_cdf(t)));
    let (m, n, p) = (d - c, b - a, c - b);
    if !(m > 0. && n > 0. && p > 0.) {
        return vec![];
    }
    let (first, last) = (x[0], x[x.len() - 1]);
    let (r, u, w, mid) = (m / p * (n / p), m / p, n / p, (b + c) / 2.);
    let mut out = vec![];
    if r > 1. {
        let eta = 2. * z / ((u + w) / 2.).acosh();
        out.push(Curve { family: Family::Su, gamma: eta * ((w - u) / (2. * (r - 1.).sqrt())).asinh(), eta, lambda: 2. * p * (r - 1.).sqrt() / ((u + w - 2.) * (u + w + 2.).sqrt()), epsilon: mid + p * (w - u) / (2. * (u + w - 2.)) });
    }
    if r < 1. {
        let (q, over) = ((1. + 1. / u) * (1. + 1. / w), 1. / r - 1.);
        let eta = z / (q.sqrt() / 2.).acosh();
        let lambda = p * ((q - 2.).powi(2) - 4.).sqrt() / over;
        let lean = (1. / w - 1. / u) / (2. * over);
        out.push(Curve { family: Family::Sb, gamma: eta * (lean * (q - 4.).sqrt()).asinh(), eta, lambda, epsilon: mid - lambda / 2. + p * lean });
    }
    if u > 1. {
        let eta = 2. * z / u.ln();
        out.push(Curve { family: Family::Sl, gamma: eta * ((u - 1.) / (p * u.sqrt())).ln(), eta, lambda: 1., epsilon: mid - p / 2. * (u + 1.) / (u - 1.) });
    }
    out.retain(|c| {
        let inside = match c.family { Family::Su => true, Family::Sb => first > c.epsilon && last < c.epsilon + c.lambda, Family::Sl => first > c.epsilon };
        inside && c.eta > 0. && c.lambda > 0. && [c.gamma, c.eta, c.lambda, c.epsilon].iter().all(|v| v.is_finite())
    });
    out
}

/// The best curve for the values, its z, and the p of the test on the values that it makes. None when no curve holds them.
pub fn best(v: &[f64]) -> Option<(Curve, f64, f64)> {
    let mut x = v.to_vec();
    x.sort_by(f64::total_cmp);
    let mut best: Option<(Curve, f64, f64)> = None;
    for k in 25..=125 {
        let z = f64::from(k) / 100.;
        for c in curves(&x, z) {
            let y: Vec<f64> = x.iter().map(|x| c.at(*x)).collect();
            if let Some((_, p)) = anderson_darling(&y) && best.as_ref().is_none_or(|b| p > b.2) {
                best = Some((c, z, p));
            }
        }
    }
    best
}
