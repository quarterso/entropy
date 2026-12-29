//! Are the values normal (job 53)? The Jarque-Bera test, from the skewness and the kurtosis of the values: a chi-square
//! with 2 degrees of freedom, whose tail is exactly exp(-JB / 2). The answer is PASS, FAIL with the margin, or Not checked.
//!
//! A test cannot prove that values are normal. PASS here means only "no sign that they are not": the p-value is above
//! 0.05, and the margin says by how much. It is never given when the test is unsure (too few values, a row that is not a
//! number, no spread), because the chi-square tail is only a fair guide from about 30 values.

use crate::sheet::short;

/// The p-value at or under which the values are called not normal.
pub const ALPHA: f64 = 0.05;
/// The fewest values from which normality is judged.
pub const ENOUGH: usize = 30;

/// Skewness, excess kurtosis (0 for a normal), the statistic and its p-value. None without spread.
pub fn jarque_bera(x: &[f64]) -> Option<(f64, f64, f64, f64)> {
    let n = x.len() as f64;
    if x.len() < 4 {
        return None;
    }
    // Work on values scaled by the largest, so that powers of 1e77 cannot overflow, and take the mean in two passes.
    let big = x.iter().fold(0., |m: f64, v| m.max(v.abs()));
    if !(big > 0.) || !big.is_finite() || x.iter().all(|v| *v == x[0]) {
        return None;
    }
    let y: Vec<f64> = x.iter().map(|v| v / big).collect();
    let rough = y.iter().sum::<f64>() / n;
    let mean = rough + y.iter().map(|v| v - rough).sum::<f64>() / n;
    let spread = y.iter().fold(0., |m: f64, v| m.max((v - mean).abs()));
    // No spread: what is left of the deviations is the rounding of the mean, not the values.
    if !(spread > 1e-14 * mean.abs().max(1e-300)) {
        return None;
    }
    let d: Vec<f64> = y.iter().map(|v| (v - mean) / spread).collect();
    let m = |k: i32| d.iter().map(|v| v.powi(k)).sum::<f64>() / n;
    let m2 = m(2);
    if !(m2 > 0.) || !m2.is_finite() {
        return None;
    }
    let (skew, excess) = (m(3) / m2.powf(1.5), m(4) / (m2 * m2) - 3.);
    let jb = n / 6. * (skew * skew + excess * excess / 4.);
    Some((skew, excess, jb, (-jb / 2.).exp()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Normality {
    pub count: usize,
    /// Rows that were not numbers.
    pub left_out: usize,
    /// Why those rows are left out, once a person said it, or that they are a few empty cells. Without it nothing is judged.
    pub excused: Option<String>,
    pub skew: Option<f64>,
    pub excess: Option<f64>,
    pub jb: Option<f64>,
    pub p: Option<f64>,
    /// The rows that are not used.
    pub notes: Vec<String>,
}

/// The test on the numbers among `values`. Values that are not numbers are left out and counted.
pub fn normality(values: &[f64]) -> Result<Normality, String> {
    let kept: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if kept.len() < 4 {
        return Err(format!("Normality needs at least 4 values, and there {}", if kept.len() == 1 { "is 1".to_string() } else { format!("are {}", kept.len()) }));
    }
    let r = jarque_bera(&kept);
    Ok(Normality { count: kept.len(), left_out: values.len() - kept.len(), excused: None, skew: r.map(|r| r.0), excess: r.map(|r| r.1), jb: r.map(|r| r.2), p: r.map(|r| r.3), notes: vec![] })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Judgement {
    /// The p-value, and by how much it is above 0.05. No sign of non-normal values.
    Pass { p: f64, margin: f64 },
    /// The p-value, and by how much it is below 0.05 (the margin is negative).
    Fail { p: f64, margin: f64 },
    /// Why nothing is said.
    NotChecked(String),
}

/// The judgement from the numbers alone. Whatever makes the test unsure comes first. A p-value exactly at 0.05 is not
/// a pass: the doubtful side is taken.
pub fn judge_numbers(p: Option<f64>, count: usize, left_out: usize) -> Judgement {
    if count < ENOUGH {
        return Judgement::NotChecked(format!("{count} values, and {ENOUGH} are the least from which normality is judged"));
    }
    if left_out > 0 {
        return Judgement::NotChecked(format!("{left_out} {} not a number and left out, so the values were not seen whole", if left_out == 1 { "row was" } else { "rows were" }));
    }
    let Some(p) = p.filter(|p| p.is_finite()) else { return Judgement::NotChecked("the values do not vary, so there is nothing to test".into()) };
    let margin = p - ALPHA;
    if p > ALPHA { Judgement::Pass { p, margin } } else { Judgement::Fail { p, margin } }
}

impl Judgement {
    pub fn word(&self) -> &'static str {
        match self { Judgement::Pass { .. } => "PASS", Judgement::Fail { .. } => "FAIL", Judgement::NotChecked(_) => "Not checked" }
    }

    pub fn words(&self) -> String {
        match self {
            Judgement::Pass { p, margin } => format!("PASS. No sign that the values are not normal: {} is {:.4} above the {ALPHA} limit. A test cannot prove it, it found nothing.", crate::groups::p_value(*p), margin),
            Judgement::Fail { p, margin } => format!("FAIL. The values are not normal: {} is {:.4} below the {ALPHA} limit.", crate::groups::p_value(*p), -margin),
            Judgement::NotChecked(why) => format!("Not checked: {why}. The skewness and kurtosis are shown, and nothing is called normal or not."),
        }
    }
}

impl Normality {
    pub fn judge(&self) -> Judgement {
        judge_numbers(self.p, self.count, if self.excused.is_some() { 0 } else { self.left_out })
    }

    /// The answer in words, with the number of cells that have no value.
    pub fn words(&self) -> String {
        let j = self.judge();
        let left = if matches!(j, Judgement::NotChecked(_)) { String::new() } else { crate::leftout::missing_words(self.left_out, self.count + self.left_out, self.excused.as_deref()) };
        format!("{}{left}", j.words())
    }

    pub fn facts(&self) -> Vec<(String, String)> {
        let f = |v: Option<f64>| v.map_or("none".to_string(), short);
        vec![
            ("Values".into(), self.count.to_string()),
            ("Skewness".into(), f(self.skew)),
            ("Excess kurtosis".into(), f(self.excess)),
            ("Jarque-Bera".into(), f(self.jb)),
            ("p-value".into(), f(self.p)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p_of(v: &[f64]) -> f64 {
        normality(v).unwrap().p.unwrap()
    }

    /// The whole numbers 1 to n have skewness 0 and excess kurtosis -6 (n² + 1) / (5 (n² - 1)), so the statistic is worked
    /// out by hand: n = 30 gives JB 1.80802 and p 0.40494; n = 100 gives JB 6.00240 and p 0.04973.
    #[test]
    fn huge_values_do_not_overflow() {
        let v: Vec<f64> = (1..=30).map(|i| f64::from(i) * 1e77).collect();
        let r = normality(&v).unwrap();
        assert!((r.p.unwrap() - 0.404_943).abs() < 1e-6, "{r:?}");
    }

    #[test]
    fn the_whole_numbers_have_the_worked_answers() {
        let v: Vec<f64> = (1..=30).map(f64::from).collect();
        let r = normality(&v).unwrap();
        assert!(r.skew.unwrap().abs() < 1e-12 && (r.excess.unwrap() + 1.202_669_6).abs() < 1e-6, "{r:?}");
        assert!((r.jb.unwrap() - 1.808_018).abs() < 1e-6 && (r.p.unwrap() - 0.404_943).abs() < 1e-6, "{r:?}");
        match r.judge() {
            Judgement::Pass { margin, .. } => assert!((margin - 0.354_943).abs() < 1e-6, "{margin}"),
            j => panic!("{j:?}"),
        }
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        assert!((p_of(&v) - 0.049_727).abs() < 1e-6);
        match normality(&v).unwrap().judge() {
            Judgement::Fail { margin, .. } => assert!((margin + 0.000_273).abs() < 1e-6, "{margin}"),
            j => panic!("{j:?}"),
        }
    }

    /// NIST StRD NumAcc4 (1001 values: 10000000.2 once, and 10000000.1 and .3 five hundred times each): skewness 0 and
    /// kurtosis 1001/1000, so JB = 1001/6 · (1.999² / 4) = 166.67 and p is about 1e-36. Two lumps are not normal.
    #[test]
    fn nist_numacc4_is_two_lumps_and_fails() {
        let mut v = vec![10_000_000.2];
        for _ in 0..500 {
            v.extend([10_000_000.1, 10_000_000.3]);
        }
        let r = normality(&v).unwrap();
        assert!((r.excess.unwrap() + 1.999).abs() < 1e-6, "{:?}", r.excess);
        assert!((r.jb.unwrap() - 1001. / 6. * (1.999f64 * 1.999 / 4.)).abs() < 1e-3, "{:?}", r.jb);
        assert!(r.p.unwrap() < 1e-30);
        assert_eq!(r.judge().word(), "FAIL");
    }

    /// Fifty values at the quantiles of the exponential, -ln(1 - (i - 0.5) / 50): skewness 1.6356, excess kurtosis
    /// 2.8133, JB 38.78, p 3.8e-9. Forty normal scores (inverse normal of (i - 0.5) / 40): excess -0.3151, JB 0.1654.
    #[test]
    fn a_skewed_set_fails_and_normal_scores_pass() {
        let e: Vec<f64> = (1..=50).map(|i| -(1. - (f64::from(i) - 0.5) / 50.).ln()).collect();
        let r = normality(&e).unwrap();
        assert!((r.skew.unwrap() - 1.635_609).abs() < 1e-5 && (r.excess.unwrap() - 2.813_344).abs() < 1e-5 && (r.jb.unwrap() - 38.782_866).abs() < 1e-4, "{r:?}");
        assert_eq!(r.judge().word(), "FAIL");
        // The normal scores: the inverse normal of the 40 plotting positions (i - 0.5) / 40.
        let half: Vec<f64> = (21..=40).map(|i| inv_normal((f64::from(i) - 0.5) / 40.)).collect();
        let v: Vec<f64> = half.iter().rev().map(|x| -x).chain(half.iter().copied()).collect();
        let r = normality(&v).unwrap();
        assert!(r.skew.unwrap().abs() < 1e-9 && (r.excess.unwrap() + 0.315_059).abs() < 1e-3 && (r.p.unwrap() - 0.920_6).abs() < 2e-3, "{r:?}");
        assert_eq!(r.judge().word(), "PASS");
    }

    /// The inverse of the standard normal distribution (Acklam, relative error under 1.2e-9), for the worked answer above.
    fn inv_normal(p: f64) -> f64 {
        let a = [-3.969_683_028_665_376e1, 2.209_460_984_245_205e2, -2.759_285_104_469_687e2, 1.383_577_518_672_690e2, -3.066_479_806_614_716e1, 2.506_628_277_459_239];
        let b = [-5.447_609_879_822_406e1, 1.615_858_368_580_409e2, -1.556_989_798_598_866e2, 6.680_131_188_771_972e1, -1.328_068_155_288_572e1];
        let c = [-7.784_894_002_430_293e-3, -3.223_964_580_411_365e-1, -2.400_758_277_161_838, -2.549_732_539_343_734, 4.374_664_141_464_968, 2.938_163_982_698_783];
        let d = [7.784_695_709_041_462e-3, 3.224_671_290_700_398e-1, 2.445_134_137_142_996, 3.754_408_661_907_416];
        if p < 0.02425 {
            let q = (-2. * p.ln()).sqrt();
            (((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1.)
        } else if p <= 1. - 0.02425 {
            let q = p - 0.5;
            let r = q * q;
            (((((a[0] * r + a[1]) * r + a[2]) * r + a[3]) * r + a[4]) * r + a[5]) * q / (((((b[0] * r + b[1]) * r + b[2]) * r + b[3]) * r + b[4]) * r + 1.)
        } else {
            -inv_normal(1. - p)
        }
    }

    #[test]
    fn the_edge_is_taken_on_the_doubtful_side() {
        assert_eq!(judge_numbers(Some(0.0501), 30, 0).word(), "PASS");
        assert_eq!(judge_numbers(Some(ALPHA), 30, 0).word(), "FAIL", "exactly at the limit is not a pass");
        assert_eq!(judge_numbers(Some(0.0499), 30, 0).word(), "FAIL");
        assert_eq!(judge_numbers(Some(0.0501), 30, 0).words().matches("0.0501").count(), 1);
    }

    #[test]
    fn what_makes_it_unsure_is_never_a_pass_or_a_fail() {
        // 29 values of the whole numbers: p 0.417 would pass, and does not.
        let v: Vec<f64> = (1..=29).map(f64::from).collect();
        assert!(matches!(normality(&v).unwrap().judge(), Judgement::NotChecked(w) if w.contains("29 values")));
        // 30 values with a gap in the data.
        let mut v: Vec<f64> = (1..=30).map(f64::from).collect();
        v.push(f64::NAN);
        assert!(matches!(normality(&v).unwrap().judge(), Judgement::NotChecked(w) if w.contains("1 row was not a number")), "{:?}", normality(&v).unwrap().judge());
        // No spread.
        let r = normality(&[5.; 40]).unwrap();
        assert!(r.p.is_none());
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("do not vary")));
        // Too few to work out at all.
        assert!(normality(&[1., 2., 3.]).is_err());
        assert!(normality(&[f64::NAN, 1.]).is_err());
        assert!(Judgement::NotChecked("x".into()).words().contains("nothing is called normal"));
    }
}
