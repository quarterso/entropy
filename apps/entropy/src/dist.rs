//! Curves of chance that the quality jobs need besides those of `groups` (t, F, normal): the gamma family for chi-square, the
//! normal quantile, and the non-central t for the exact one-sided tolerance factor.

use crate::groups::{bell, ln_gamma};

/// The normal curve up to x.
pub fn norm_cdf(x: f64) -> f64 {
    let tail = bell(x) / 2.;
    if x < 0. { tail } else { 1. - tail }
}

/// The x below which a share p (0 to 1, not the ends) of a normal curve lies.
pub fn norm_q(p: f64) -> f64 {
    let (mut a, mut b) = (-40., 40.);
    for _ in 0..200 {
        let m = (a + b) / 2.;
        if norm_cdf(m) < p { a = m } else { b = m }
    }
    (a + b) / 2.
}

/// The regularised incomplete gamma function: (lower, upper).
pub fn gamma_parts(a: f64, x: f64) -> (f64, f64) {
    if x <= 0. {
        return (0., 1.);
    }
    // Far up, the sums below need more steps than they get. Wilson and Hilferty's cube root is within 1e-5 there.
    if a > 5000. {
        let v = 1. / (9. * a);
        let z = ((x / a).cbrt() - 1. + v) / v.sqrt();
        return (norm_cdf(z), norm_cdf(-z));
    }
    let g = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1. {
        let (mut sum, mut term, mut n) = (1. / a, 1. / a, a);
        for _ in 0..2000 {
            n += 1.;
            term *= x / n;
            sum += term;
            if term.abs() < sum.abs() * 1e-16 {
                break;
            }
        }
        let p = (sum * g).min(1.);
        (p, 1. - p)
    } else {
        let tiny = 1e-300;
        let mut b = x + 1. - a;
        let mut c = 1. / tiny;
        let mut d = 1. / b;
        let mut h = d;
        for i in 1..2000 {
            let i = f64::from(i);
            let an = -i * (i - a);
            b += 2.;
            d = an * d + b;
            if d.abs() < tiny { d = tiny }
            c = b + an / c;
            if c.abs() < tiny { c = tiny }
            d = 1. / d;
            let del = d * c;
            h *= del;
            if (del - 1.).abs() < 1e-15 {
                break;
            }
        }
        let q = (g * h).min(1.);
        (1. - q, q)
    }
}

/// How often a chi-square with `df` degrees of freedom is `x` or more.
pub fn chi2_upper(x: f64, df: f64) -> f64 {
    gamma_parts(df / 2., x / 2.).1
}

/// The chi-square value below which a share `prob` of the cases lie.
pub fn chi2_q(prob: f64, df: f64) -> f64 {
    let (mut a, mut b) = (0., df.max(1.));
    while gamma_parts(df / 2., b / 2.).0 < prob && b < 1e12 {
        b *= 2.;
    }
    for _ in 0..200 {
        let m = (a + b) / 2.;
        if gamma_parts(df / 2., m / 2.).0 < prob { a = m } else { b = m }
    }
    (a + b) / 2.
}

/// The non-central t with `nu` degrees of freedom and shift `delta`: how often it is at most `t` (t above 0). It is
/// P(Z + delta <= t * sqrt(V / nu)) with Z normal and V chi-square, taken as an integral over Z by Simpson's rule (4000 steps), from 12 below 0 to 12 above: there is nothing beyond.
pub fn nct_cdf(t: f64, nu: f64, delta: f64) -> f64 {
    let below = norm_cdf(-delta);
    let top = (delta + 12.).max(1.);
    let bottom = (delta - 12.).max(0.);
    let steps = 4000;
    let h = (top - bottom) / f64::from(steps);
    let f = |u: f64| {
        let z = u - delta;
        (-z * z / 2.).exp() / (2. * std::f64::consts::PI).sqrt() * gamma_parts(nu / 2., nu * u * u / (2. * t * t)).1
    };
    let mut s = f(bottom) + f(top);
    for i in 1..steps {
        s += f(bottom + f64::from(i) * h) * if i % 2 == 1 { 4. } else { 2. };
    }
    (below + s * h / 3.).min(1.)
}

/// The exact one-sided tolerance factor for n values: the share `coverage` of a normal population lies below mean + k * sd
/// with confidence `conf`. It is the `conf` quantile of the non-central t (shift z * sqrt(n)), over sqrt(n).
pub fn k_one_sided(n: usize, coverage: f64, conf: f64) -> f64 {
    let nu = n as f64 - 1.;
    let delta = norm_q(coverage) * (n as f64).sqrt();
    let (mut a, mut b) = (0., 1.);
    let mut grown = 0;
    while nct_cdf(b, nu, delta) < conf && grown < 80 {
        a = b;
        b *= 2.;
        grown += 1;
    }
    for _ in 0..60 {
        let m = (a + b) / 2.;
        if nct_cdf(m, nu, delta) < conf { a = m } else { b = m }
    }
    (a + b) / 2. / (n as f64).sqrt()
}

/// Howe's approximation of the two-sided tolerance factor: z of (1 + coverage) / 2 times sqrt(nu (1 + 1/n) / chi-square), with
/// the chi-square value that only a share 1 - conf of the cases fall below.
pub fn k_two_sided_howe(n: usize, coverage: f64, conf: f64) -> f64 {
    let nu = n as f64 - 1.;
    let z = norm_q((1. + coverage) / 2.);
    z * (nu * (1. + 1. / n as f64) / chi2_q(1. - conf, nu)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At the change from the sums to the cube root nothing jumps, and far above it the factor goes on to z, slowly: with a million
    /// values a side the two-sided 95 % / 95 % factor is 1.959964 * sqrt(n / chi-square(0.05)), and chi-square(0.05) is about
    /// n - 1.644854 * sqrt(2 n) = 997 674, so k = 1.959964 * 1.001165 = 1.96225.
    #[test]
    fn large_tables_keep_their_curves() {
        for z in [-3., -1., 0., 0.5, 2.] {
            let x = |a: f64| a + z * a.sqrt();
            let (below, above) = (gamma_parts(4999.9, x(4999.9)).0, gamma_parts(5000.1, x(5000.1)).0);
            assert!((below - above).abs() < 2e-5, "{z}: {below} {above}");
        }
        let k = k_two_sided_howe(1_000_000, 0.95, 0.95);
        assert!((k - 1.96225).abs() < 2e-5, "{k}");
        let one = k_one_sided(1_000_000, 0.95, 0.95);
        // z + 1.644854 * sqrt((1 + z^2 / 2) / n) = 1.644854 + 1.644854 * sqrt(2.352772e-6) = 1.647377.
        assert!((one - 1.647377).abs() < 2e-5, "{one}");
    }
}
