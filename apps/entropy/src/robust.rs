//! Points that do not belong to the curve that the rest make, and the rule by which they are found. They are never fitted
//! in silently: the fit leaves them out, says how many, and a person can put them back.

use crate::fit::{Fit, Model};

/// The rule, in words, for the page and the window.
pub const RULE: &str = "A point is left out of the fit when its distance from the curve is more than 3.5 robust deviations from the middle of all the distances (1.4826 times their median absolute deviation). At most one point in ten is left out.";

/// A fit without the points that stand far from it.
#[derive(Debug, Clone)]
pub struct Robust {
    pub fit: Fit,
    /// Their places in the data, counted from 0. Empty when nothing stands out.
    pub left_out: Vec<usize>,
}

/// Fits the curve, finds the points far from it, and fits again without them.
pub fn without_outliers(m: &Model, x: &[f64], y: &[f64]) -> Result<Robust, String> {
    let fit = crate::fit::fit(m, x, y, None)?;
    // Only points that are numbers take part, as in the fit itself; `at` keeps their places in the data.
    let at: Vec<usize> = (0..x.len().min(y.len())).filter(|i| x[*i].is_finite() && y[*i].is_finite()).collect();
    let dist: Vec<f64> = at.iter().map(|i| y[*i] - m.value(&fit.numbers, x[*i])).collect();
    let middle = |v: &[f64]| { let mut s = v.to_vec(); s.sort_by(f64::total_cmp); let n = s.len(); if n == 0 { 0. } else if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2. } };
    let centre = middle(&dist);
    let spread = 1.4826 * middle(&dist.iter().map(|d| (d - centre).abs()).collect::<Vec<_>>());
    if !(spread > 0.) {
        return Ok(Robust { fit, left_out: vec![] });
    }
    let out: Vec<usize> = at.iter().zip(&dist).filter(|(_, d)| (**d - centre).abs() > 3.5 * spread).map(|(i, _)| *i).collect();
    // One point in ten at most: when more stand out, it is the curve that is wrong, not the points.
    if out.is_empty() || out.len() * 10 > at.len() {
        return Ok(Robust { fit, left_out: vec![] });
    }
    let kept: Vec<usize> = at.iter().copied().filter(|i| !out.contains(i)).collect();
    let (kx, ky): (Vec<f64>, Vec<f64>) = kept.iter().map(|i| (x[*i], y[*i])).unzip();
    match crate::fit::fit(m, &kx, &ky, Some(&fit.numbers)) {
        Ok(f) => Ok(Robust { fit: f, left_out: out }),
        Err(_) => Ok(Robust { fit, left_out: vec![] }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::MODELS;

    fn data() -> (Vec<f64>, Vec<f64>) {
        let x: Vec<f64> = (0..21).map(f64::from).collect();
        let mut y: Vec<f64> = x.iter().map(|x| 20. + 0.15 * (x * 1.7).sin()).collect();
        y[10] = 40.;
        (x, y)
    }

    #[test]
    fn a_reading_of_40_among_20s_is_left_out_of_the_fit_and_said() {
        let (x, y) = data();
        let line = &MODELS[0];
        let plain = crate::fit::fit(line, &x, &y, None).unwrap();
        let r = without_outliers(line, &x, &y).unwrap();
        assert_eq!(r.left_out, vec![10], "the point at row 11 is the one");
        // With it the line leans; without it the line is flat at 20.
        assert!((plain.numbers[0] - 20.).abs() > 0.5, "{:?}", plain.numbers);
        assert!((r.fit.numbers[0] - 20.).abs() < 0.2 && r.fit.numbers[1].abs() < 0.02, "{:?}", r.fit.numbers);
        // Nothing that belongs is left out.
        let clean: Vec<f64> = y.iter().enumerate().map(|(i, v)| if i == 10 { 20. } else { *v }).collect();
        assert!(without_outliers(line, &x, &clean).unwrap().left_out.is_empty());
    }
}
