//! Is the mean on target (job 50)? The 95 % confidence interval of the mean (Student's t, n - 1 degrees of freedom), and
//! the target held against it: PASS when the target lies inside the interval, FAIL with how far outside, Not checked
//! with the reason. It is the two-sided one-sample t-test at 0.05 read as an interval, so both say the same.
//!
//! PASS means only "the mean is not shown to be off target". An interval that is wide passes a target far away, and
//! the page says how wide it is. Nothing is judged with fewer than 5 values, with a row that is not a number, with no
//! spread, or without a target. Nor is a target passed that is inside only because of one reading far from all the
//! others. A few empty cells, or rows that a person left out with a reason, are counted and named instead (see `leftout`).

use crate::sheet::short;

/// The share of cases in which the interval misses the true mean.
pub const ALPHA: f64 = 0.05;
/// The fewest values from which the mean is judged against a target.
pub const ENOUGH: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Mean {
    pub count: usize,
    /// Rows that were not numbers.
    pub left_out: usize,
    /// Why those rows are left out, once a person said it, or that they are a few empty cells. Without it nothing is judged.
    pub excused: Option<String>,
    pub mean: f64,
    pub sd: f64,
    /// Standard error of the mean, sd / sqrt(n).
    pub se: f64,
    /// The t of the 95 % interval.
    pub t: f64,
    pub low: f64,
    pub high: f64,
    pub target: Option<f64>,
    /// p-value of the one-sample t-test against the target.
    pub p: Option<f64>,
    /// The target is inside only because of one reading that lies far from all the others: that reading, how far it lies from their mean,
    /// and their mean, which is off the target.
    pub hidden_by: Option<(f64, f64, f64)>,
    pub notes: Vec<String>,
}

/// The interval of the numbers among `values`, and the test against `target`. Values that are not numbers are left out and counted.
pub fn mean(values: &[f64], target: Option<f64>) -> Result<Mean, String> {
    let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.len() < 2 {
        return Err(format!("A mean with an interval needs at least 2 values, and there {}", if v.len() == 1 { "is 1".to_string() } else { format!("are {}", v.len()) }));
    }
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    // The second sum takes away what rounding left in the first.
    let m = m + v.iter().map(|x| x - m).sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.)).sqrt();
    let se = sd / n.sqrt();
    let t = crate::groups::t_for(ALPHA, n - 1.);
    let p = target.filter(|_| se > 0.).map(|g| crate::groups::t_luck((m - g) / se, n - 1.));
    let (low, high) = (m - t * se, m + t * se);
    let hidden_by = target.filter(|g| low < *g && *g < high).and_then(|g| {
        let (at, gap) = crate::quality2::lone(&v)?;
        let rest = mean(&crate::quality2::without(&v, at), None).ok()?;
        (g < rest.low || g > rest.high).then_some((v[at], gap, rest.mean))
    });
    let mut notes = vec![];
    if v.len() < 30 {
        notes.push(format!("With {} values the interval assumes that the values are roughly normal, and that cannot be tested here.", v.len()));
    } else if let Some((_, _, _, pn)) = crate::normality::jarque_bera(&v)
        && pn < 0.01
    {
        notes.push(format!("The values are clearly not normal (Jarque-Bera, {}). The interval of the mean still holds roughly with this many values, but a skewed set is better judged by its median.", crate::groups::p_value(pn)));
    }
    Ok(Mean { count: v.len(), left_out: values.len() - v.len(), excused: None, mean: m, sd, se, t, low, high, target, p, hidden_by, notes })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Judgement {
    /// The target is inside the interval, this far from the nearer end.
    Pass { margin: f64 },
    /// The target is outside the interval (the margin is negative: how far).
    Fail { margin: f64 },
    /// Why nothing is said.
    NotChecked(String),
}

impl Judgement {
    pub fn word(&self) -> &'static str {
        match self { Judgement::Pass { .. } => "PASS", Judgement::Fail { .. } => "FAIL", Judgement::NotChecked(_) => "Not checked" }
    }
}

impl Mean {
    /// The judgement. Whatever makes it unsure comes first. A target exactly at an end of the interval is not a pass:
    /// the doubtful side is taken.
    pub fn judge(&self) -> Judgement {
        if self.count < ENOUGH {
            return Judgement::NotChecked(format!("{} values, and {ENOUGH} are the least from which the mean is judged", self.count));
        }
        if self.left_out > 0 && self.excused.is_none() {
            return Judgement::NotChecked(format!("{} {} not a number and left out, so the values were not seen whole", self.left_out, if self.left_out == 1 { "row was" } else { "rows were" }));
        }
        if !(self.sd > 0.) || !self.sd.is_finite() {
            return Judgement::NotChecked("the values do not vary, so there is no interval to hold a target against".into());
        }
        let Some(g) = self.target.filter(|g| g.is_finite()) else {
            return Judgement::NotChecked("there is no target for this column. Give one with --target, or as target = in checks.toml".into());
        };
        let margin = (g - self.low).min(self.high - g);
        if !(margin > 0.) {
            return Judgement::Fail { margin };
        }
        if let Some((reading, gap, rest)) = self.hidden_by {
            return Judgement::NotChecked(format!("the reading {} lies {} from the mean of the others and may be wrong. Without it the mean is {}, and that is off target {}. Look at that reading first", short(reading), short(gap), short(rest), short(g)));
        }
        Judgement::Pass { margin }
    }

    pub fn interval_text(&self) -> String {
        format!("{} to {}", short(self.low), short(self.high))
    }

    pub fn words(&self) -> String {
        let (iv, g) = (self.interval_text(), self.target.map_or(String::new(), short));
        let p = self.p.map_or(String::new(), |p| format!(", {}", crate::groups::p_value(p)));
        let left = crate::leftout::missing_words(self.left_out, self.count + self.left_out, self.excused.as_deref());
        match self.judge() {
            Judgement::Pass { margin } => format!("PASS. The mean {} is not shown to be off target {g}: the target is inside the 95 % interval {iv}, {} from the nearer end{p}. A wide interval passes a target far away, so look at its width.{left}", short(self.mean), short(margin)),
            Judgement::Fail { margin } => format!("FAIL. The mean {} is off target {g}: the target is {} outside the 95 % interval {iv}{p}.{left}", short(self.mean), short((-margin).abs())),
            Judgement::NotChecked(why) => format!("Not checked: {why}. The mean and its 95 % interval {iv} are shown, and nothing is said of a target."),
        }
    }

    pub fn facts(&self) -> Vec<(String, String)> {
        vec![
            ("Values".into(), self.count.to_string()),
            ("Mean".into(), short(self.mean)),
            ("Standard deviation".into(), short(self.sd)),
            ("Standard error".into(), short(self.se)),
            ("95 % interval".into(), self.interval_text()),
            ("Target".into(), self.target.map_or("none".into(), short)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, e: f64) {
        assert!((a - b).abs() <= e, "{a} is not {b} (within {e})");
    }

    /// The whole numbers 1 to 10: mean 5.5, standard deviation sqrt(55/6) = 3.0276504, t(0.975, 9) = 2.2621572 from the
    /// tables, so the interval is 5.5 +- 2.1658506 = 3.3341494 to 7.6658506.
    #[test]
    fn one_to_ten_has_the_interval_of_the_tables() {
        let v: Vec<f64> = (1..=10).map(f64::from).collect();
        let r = mean(&v, Some(5.)).unwrap();
        near(r.mean, 5.5, 1e-12);
        near(r.sd, 3.027_650_4, 1e-7);
        near(r.t, 2.262_157_2, 1e-6);
        near(r.low, 3.334_149_4, 1e-6);
        near(r.high, 7.665_850_6, 1e-6);
        assert_eq!(r.judge().word(), "PASS");
    }

    /// NIST StRD NumAcc1: 10003, 10001, 10002, certified mean 10002 and standard deviation 1. With t(0.975, 2) = 4.3026527
    /// and 1 / sqrt(3), the interval is 10002 +- 2.4841377 = 9999.5158623 to 10004.4841377.
    #[test]
    fn nist_numacc1_has_its_certified_mean_and_deviation() {
        let r = mean(&[10003., 10001., 10002.], Some(10002.)).unwrap();
        near(r.mean, 10002., 1e-12);
        near(r.sd, 1., 1e-12);
        near(r.low, 10002. - 2.484_137_7, 1e-6);
        near(r.high, 10002. + 2.484_137_7, 1e-6);
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("3 values")), "three values are shown and not judged");
    }

    fn lumps(centre: f64, step: f64) -> Vec<f64> {
        // 1001 values: the centre once, and centre -+ step 500 times each (NIST NumAcc2, 3 and 4 are this with centre 1.2,
        // 1000000.2 and 10000000.2, and step 0.1). Mean = centre, standard deviation = step.
        let mut v = vec![centre];
        for _ in 0..500 {
            v.extend([centre - step, centre + step]);
        }
        v
    }

    /// NIST StRD NumAcc2, 3 and 4: certified mean 1.2, 1000000.2 and 10000000.2, standard deviation 0.1, so with n = 1001
    /// the interval is the mean +- 1.9623 * 0.1 / sqrt(1001) = +- 0.0062024. The big offsets are where a plain sum loses digits.
    #[test]
    fn nist_numacc2_3_4_keep_their_digits() {
        for centre in [1.2, 1_000_000.2, 10_000_000.2] {
            let r = mean(&lumps(centre, 0.1), Some(centre)).unwrap();
            near(r.mean, centre, 1e-8);
            near(r.sd, 0.1, 1e-6);
            near(r.high - r.mean, 0.006_202_4, 2e-6);
            near(r.mean - r.low, 0.006_202_4, 2e-6);
            assert_eq!(r.judge().word(), "PASS");
        }
    }

    /// The whole numbers 1 to 30: mean 15.5, sd 8.8034084, t(0.975, 29) = 2.0452296, so the interval is 15.5 +- 3.2872467 =
    /// 12.2127533 to 18.7872467. The margin of a target of 12 is -0.2127533 (FAIL), of 13 it is 0.7872467 (PASS), of 15.5 it is 3.2872467.
    #[test]
    fn the_margin_is_the_distance_to_the_nearer_end() {
        let v: Vec<f64> = (1..=30).map(f64::from).collect();
        let at = |g: f64| mean(&v, Some(g)).unwrap().judge();
        match at(13.) { Judgement::Pass { margin } => near(margin, 0.787_246_7, 1e-6), j => panic!("{j:?}") }
        match at(12.) { Judgement::Fail { margin } => near(margin, -0.212_753_3, 1e-6), j => panic!("{j:?}") }
        match at(19.) { Judgement::Fail { margin } => near(margin, -0.212_753_3, 1e-6), j => panic!("{j:?}") }
        match at(15.5) { Judgement::Pass { margin } => near(margin, 3.287_246_7, 1e-6), j => panic!("{j:?}") }
        let r = mean(&v, Some(13.)).unwrap();
        assert!(r.p.unwrap() > 0.05 && mean(&v, Some(12.)).unwrap().p.unwrap() < 0.05, "the interval and the t-test say the same");
        // t = (15.5 - 12) / (8.8034084 / sqrt(30)) = 2.17760 on 29 degrees of freedom: p = 0.03772 (numerical integration of the t density).
        near(mean(&v, Some(12.)).unwrap().p.unwrap(), 0.037_715, 1e-5);
    }

    /// A target exactly at an end of the interval is not a pass. The interval of 1 to 5 is built from its own ends.
    #[test]
    fn the_edge_is_taken_on_the_doubtful_side() {
        let v = [1., 2., 3., 4., 5.];
        let r = mean(&v, None).unwrap();
        let edge = Mean { target: Some(r.high), ..r.clone() };
        assert!(matches!(edge.judge(), Judgement::Fail { margin } if margin == 0.), "{:?}", edge.judge());
        let inside = Mean { target: Some(r.high - 1e-9), ..r.clone() };
        assert_eq!(inside.judge().word(), "PASS");
        assert!(edge.words().starts_with("FAIL") && edge.words().contains("0 outside"));
    }

    #[test]
    fn what_makes_it_unsure_is_never_a_pass_or_a_fail() {
        // Four values with the target at the mean: would pass, and does not.
        assert!(matches!(mean(&[1., 2., 3., 4.], Some(2.5)).unwrap().judge(), Judgement::NotChecked(w) if w.contains("4 values")));
        // A gap in the data.
        let r = mean(&[1., 2., 3., 4., 5., f64::NAN], Some(3.)).unwrap();
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("1 row was not a number")), "{:?}", r.judge());
        assert_eq!(r.count, 5);
        // No spread.
        let r = mean(&[7.; 8], Some(7.)).unwrap();
        assert!(r.p.is_none());
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("do not vary")));
        // No target: the interval is there, nothing is said of a target.
        let r = mean(&[1., 2., 3., 4., 5.], None).unwrap();
        let w = r.words();
        assert!(w.starts_with("Not checked: there is no target"));
        assert!(w.contains("95 % interval 1.036757 to 4.963243"), "{w}");
        assert!(w.contains("95 % interval"), "{w}");
        // Too few to work out at all.
        assert!(mean(&[1.], Some(1.)).is_err());
        assert!(mean(&[f64::NAN, 1.], None).is_err());
    }

    /// Nine readings of mean 10.5 and standard deviation 0.087 are off a target of 10, and 105 typed for 10.5 widens the interval to -1.4 to 41.3.
    /// On a target of 10.5 the nine say the same as the ten, and the answer stays.
    #[test]
    fn one_wild_reading_does_not_bring_the_target_inside() {
        let v = [10.4, 10.5, 10.6, 10.4, 10.5, 10.6, 10.4, 10.5, 10.6, 105.];
        let r = mean(&v, Some(10.)).unwrap();
        assert!(r.low < 10. && r.high > 10.);
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("the reading 105 lies 94.5 from the mean of the others") && w.contains("the mean is 10.5")), "{:?}", r.judge());
        assert_eq!(mean(&v, Some(10.5)).unwrap().judge().word(), "PASS");
        // 11.2 typed for 10.2 among 5 readings. The other four are 10.2 -+ 3.182 * 0.0816 / 2 = 10.07 to 10.33, and all five 9.84 to 10.96. The
        // 11.2 lies 12 standard deviations out.
        let five = [10.1, 10.2, 10.3, 10.2, 11.2];
        let r = mean(&five, Some(9.9)).unwrap();
        assert!(r.low < 9.9 && r.high > 9.9);
        assert!(matches!(r.judge(), Judgement::NotChecked(w) if w.contains("the reading 11.2 lies 1 from the mean of the others")), "{:?}", r.judge());
        assert_eq!(mean(&five, Some(10.2)).unwrap().judge().word(), "PASS");
        // Nine readings that are all equal, and one of them a step higher, which is no wild reading.
        assert_eq!(mean(&[10., 10., 10., 10., 10., 10., 10., 10., 10., 10.1], Some(10.)).unwrap().judge().word(), "PASS");
    }

    #[test]
    fn a_skewed_set_is_told_and_few_values_say_the_normal_assumption() {
        let few = mean(&(1..=10).map(f64::from).collect::<Vec<_>>(), None).unwrap();
        assert!(few.notes[0].contains("roughly normal"));
        let e: Vec<f64> = (1..=50).map(|i| -(1. - (f64::from(i) - 0.5) / 50.).ln()).collect();
        assert!(mean(&e, None).unwrap().notes[0].contains("clearly not normal"));
        let w: Vec<f64> = (1..=30).map(f64::from).collect();
        assert!(mean(&w, None).unwrap().notes.is_empty());
    }
}
