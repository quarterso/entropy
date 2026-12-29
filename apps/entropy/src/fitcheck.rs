//! Is the fit good enough (job 70)? A curve fitted to a column is held against the limits that the check file gives:
//! R² at least `fit_r2` and the residual standard deviation at most `fit_residual`. Each limit says PASS, FAIL with how
//! far, or Not checked with the reason.
//!
//! PASS means only "the fit is within the limit". Nothing is passed with fewer than 8 points, with points left out of the
//! fit (the fit of what was kept says nothing of the points that were not), or when the residuals keep one side over long
//! stretches (the curve is then the wrong kind, and a high R² is not worth much). A FAIL stands in all these cases.

use crate::mean::Judgement;
use crate::sheet::short;
use quarter_fit::Fit;

/// The fewest points from which a fit is judged.
pub const ENOUGH: usize = 8;

/// The limits, from `fit_r2` and `fit_residual` of the column in checks.toml.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limits {
    /// R² must be at least this.
    pub r2: Option<f64>,
    /// The residual standard deviation must be at most this.
    pub residual: Option<f64>,
}

/// One limit held against the fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub what: &'static str,
    /// What the fit has: R², or the residual standard deviation.
    pub value: Option<f64>,
    pub limit: Option<f64>,
    /// True when the limit is a least (R²), false when a most.
    pub least: bool,
    pub judgement: Judgement,
}

/// Why nothing may be passed, or None. The fit is judged on what it was shown, so what makes that doubtful is said.
fn unsure(f: &Fit, left_out: usize) -> Option<String> {
    if f.points < ENOUGH {
        return Some(format!("{} points, and {ENOUGH} are the least from which a fit is judged", f.points));
    }
    if !(f.explained.is_finite() && f.off.is_finite()) {
        return Some("the fit has no finite R² or residual".into());
    }
    if left_out > 0 {
        return Some(format!("{left_out} {} left out of the fit as far from the curve, so the fit was not judged on all the points. Fit them all to judge the fit of the data", if left_out == 1 { "point was" } else { "points were" }));
    }
    if f.doubts.iter().any(|d| d.contains("keep one sign")) {
        return Some("the residuals keep one side over long stretches, so this curve does not describe the data and a good R² would mislead".into());
    }
    None
}

/// The fit against its limits, one line for each limit given. With no limit there is one line that says so.
pub fn judge(f: &Fit, left_out: usize, lim: &Limits) -> Vec<Line> {
    let doubt = unsure(f, left_out);
    let mut out = vec![];
    let mut one = |what: &'static str, value: f64, limit: f64, least: bool| {
        let margin = if least { value - limit } else { limit - value };
        let judgement = if !limit.is_finite() {
            Judgement::NotChecked("the limit is not a number".into())
        } else if margin <= 0. {
            // A fit that fails fails whatever else is doubtful about it. Exactly at the limit is the doubtful side.
            Judgement::Fail { margin }
        } else if let Some(d) = &doubt {
            Judgement::NotChecked(d.clone())
        } else {
            Judgement::Pass { margin }
        };
        out.push(Line { what, value: Some(value), limit: Some(limit), least, judgement });
    };
    if let Some(l) = lim.r2 {
        one("R²", f.explained, l, true);
    }
    if let Some(l) = lim.residual {
        one("Residual standard deviation", f.off, l, false);
    }
    if out.is_empty() {
        out.push(Line { what: "Fit", value: None, limit: None, least: true, judgement: Judgement::NotChecked("there is no limit for this column. Give fit_r2 or fit_residual in checks.toml".into()) });
    }
    out
}

/// The residual limit is in another unit than the values: its line says neither PASS nor FAIL.
pub fn hold_residual(lines: &mut [Line], why: &str) {
    lines.iter_mut().filter(|l| !l.least).for_each(|l| l.judgement = Judgement::NotChecked(why.to_string()));
}

/// The rows, counted from 0, without a number in x or in y: blank, or a word such as OVLD. The fit never sees them. With no
/// x the rows are counted against their place, which is always a number.
pub fn unread(x: Option<&[f64]>, y: &[f64]) -> Vec<usize> {
    (0..y.len()).filter(|i| !y[*i].is_finite() || x.is_some_and(|x| !x.get(*i).is_some_and(|v| v.is_finite()))).collect()
}

/// What is said of those rows.
pub fn unread_words(rows: &[usize]) -> String {
    let first = rows.iter().take(10).map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", ");
    let one = rows.len() == 1;
    format!("{} {} not in the fit, because x or y is blank or no number ({} {first}{})", rows.len(), if one { "row is" } else { "rows are" }, if one { "row" } else { "rows" }, if rows.len() > 10 { " and more" } else { "" })
}

/// Nothing is passed over rows that the fit never saw. A FAIL stands.
pub fn hold_unread(lines: &mut [Line], rows: &[usize]) {
    if !rows.is_empty() {
        lines.iter_mut().filter(|l| matches!(l.judgement, Judgement::Pass { .. })).for_each(|l| l.judgement = Judgement::NotChecked(unread_words(rows)));
    }
}

/// The worst of the lines: a FAIL first, then Not checked, then the PASS with the least margin. Used for the exit code.
pub fn overall(lines: &[Line]) -> &'static str {
    if lines.iter().any(|l| matches!(l.judgement, Judgement::Fail { .. })) {
        "FAIL"
    } else if lines.iter().any(|l| matches!(l.judgement, Judgement::NotChecked(_))) {
        "Not checked"
    } else {
        "PASS"
    }
}

impl Line {
    pub fn words(&self) -> String {
        let (v, l) = (self.value.map_or(String::new(), short), self.limit.map_or(String::new(), short));
        let (dir, over) = if self.least { ("at least", "under") } else { ("at most", "over") };
        match &self.judgement {
            Judgement::Pass { margin } => format!("PASS. {} {v} is within the limit ({dir} {l}), {} to spare.", self.what, short(*margin)),
            Judgement::Fail { margin } => format!("FAIL. {} {v} is {} {over} the limit ({dir} {l}).", self.what, short(margin.abs())),
            Judgement::NotChecked(why) => format!("Not checked: {why}. {}", if self.value.is_some() { format!("{} {v} is shown, and nothing is said of the limit {l}.", self.what) } else { String::new() }).trim_end().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quarter_fit::{fit, MODELS};

    /// NIST's reference datasets for statistical programs: the points, from its files (y then x).
    fn nist(text: &str) -> (Vec<f64>, Vec<f64>) {
        let at = text.lines().position(|l| l.starts_with("Data:") && l.split_whitespace().nth(1) == Some("y")).unwrap();
        text.lines().skip(at + 1).filter_map(|l| { let v: Vec<f64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect(); (v.len() == 2).then(|| (v[1], v[0])) }).unzip()
    }

    fn near(a: f64, b: f64, e: f64) {
        assert!((a - b).abs() <= e, "{a} is not {b} (within {e})");
    }

    fn norris() -> Fit {
        let (x, y) = nist(include_str!("../../../crates/fit/tests/nist/Norris.dat"));
        fit(&MODELS[0], &x, &y, None).unwrap()
    }

    /// NIST StRD Norris certifies R² 0.999993745883712 and residual standard deviation 0.884796396144373. Against
    /// R² >= 0.9999 the margin is 0.999993745883712 - 0.9999 = 0.000093745883712, and against a residual of at most 1 it is
    /// 1 - 0.884796396144373 = 0.115203603855627.
    #[test]
    fn nist_norris_margins_come_from_its_certified_numbers() {
        let l = judge(&norris(), 0, &Limits { r2: Some(0.9999), residual: Some(1.) });
        assert_eq!(l.len(), 2);
        match &l[0].judgement { Judgement::Pass { margin } => near(*margin, 0.000_093_745_883_712, 1e-11), j => panic!("{j:?}") }
        match &l[1].judgement { Judgement::Pass { margin } => near(*margin, 0.115_203_603_855_627, 1e-9), j => panic!("{j:?}") }
        assert_eq!(overall(&l), "PASS");
    }

    /// The same fit against R² >= 0.999995 (it is 0.00000125412 short) and a residual of at most 0.8 (0.0848 over) fails twice.
    #[test]
    fn nist_norris_fails_by_how_far_it_is_short() {
        let l = judge(&norris(), 0, &Limits { r2: Some(0.999_995), residual: Some(0.8) });
        match &l[0].judgement { Judgement::Fail { margin } => near(*margin, 0.999_993_745_883_712 - 0.999_995, 1e-11), j => panic!("{j:?}") }
        match &l[1].judgement { Judgement::Fail { margin } => near(*margin, 0.8 - 0.884_796_396_144_373, 1e-9), j => panic!("{j:?}") }
        assert_eq!(overall(&l), "FAIL");
        assert!(l[0].words().starts_with("FAIL. R² 0.9999937 is 1.25412e-6 under the limit (at least 0.999995)"), "{}", l[0].words());
        assert!(l[1].words().starts_with("FAIL. Residual standard deviation 0.8847964 is 0.0847964 over the limit (at most 0.8)"), "{}", l[1].words());
    }

    /// NIST StRD Pontius (a parabola of 40 points) certifies a residual standard deviation of 0.205177424076185E-03 and
    /// R² 0.999999900178537. Its margin against 0.0003 is 0.0003 - 0.000205177424076185.
    #[test]
    fn nist_pontius_parabola_is_judged_by_its_certified_residual() {
        let (x, y) = nist(include_str!("../../../crates/fit/tests/nist/Pontius.dat"));
        let f = fit(&MODELS[1], &x, &y, None).unwrap();
        let l = judge(&f, 0, &Limits { r2: Some(0.999999), residual: Some(0.0003) });
        match &l[0].judgement { Judgement::Pass { margin } => near(*margin, 0.999_999_900_178_537 - 0.999_999, 1e-10), j => panic!("{j:?}") }
        match &l[1].judgement { Judgement::Pass { margin } => near(*margin, 0.0003 - 0.205_177_424_076_185e-3, 1e-8), j => panic!("{j:?}") }
    }

    /// NIST StRD Misra1a (an exponential saturation, 14 points) certifies a residual standard deviation of 1.0187876330E-01.
    /// A limit of 0.1 is missed by 0.0018787633.
    #[test]
    fn nist_misra1a_misses_a_residual_limit_by_its_certified_amount() {
        let (x, y) = nist(include_str!("../../../crates/fit/tests/nist/Misra1a.dat"));
        let m = MODELS.iter().find(|m| m.name == "Saturation").unwrap();
        let f = fit(m, &x, &y, None).unwrap();
        near(f.off, 1.0187876330e-1, 1e-8);
        let miss = judge(&f, 0, &Limits { r2: None, residual: Some(0.1) });
        match &miss[0].judgement { Judgement::Fail { margin } => near(*margin, -0.001_878_763_3, 1e-8), j => panic!("{j:?}") }
        // Within 0.11 it would pass, but the 14 residuals keep one side over long stretches (the curve is the right kind
        // for the data, and still the runs say otherwise), so it is not passed.
        let keep = judge(&f, 0, &Limits { r2: None, residual: Some(0.11) });
        assert!(matches!(&keep[0].judgement, Judgement::NotChecked(w) if w.contains("one side")), "{:?}", keep[0].judgement);
    }

    /// NIST StRD DanWood has 6 points and certifies a residual standard deviation of 3.2853114039E-02. A limit of 0.05 would
    /// pass, and 6 points are fewer than the 8 from which a fit is judged: Not checked, with the number still shown.
    #[test]
    fn nist_danwood_has_too_few_points_to_pass() {
        let (x, y) = nist(include_str!("../../../crates/fit/tests/nist/DanWood.dat"));
        let m = MODELS.iter().find(|m| m.name == "Power").unwrap();
        let f = fit(m, &x, &y, None).unwrap();
        near(f.off, 3.2853114039e-2, 1e-8);
        let l = judge(&f, 0, &Limits { r2: None, residual: Some(0.05) });
        assert!(matches!(&l[0].judgement, Judgement::NotChecked(w) if w.contains("6 points")), "{:?}", l[0].judgement);
        assert!(l[0].words().contains("Residual standard deviation 0.03285311 is shown"), "{}", l[0].words());
    }

    /// A line through eight points that lie exactly on it: R² is 1 and the residual is 0, the least that is judged.
    #[test]
    fn a_perfect_line_of_eight_points_passes_with_the_margin_of_the_limit_itself() {
        let x: Vec<f64> = (0..8).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|x| 3. + 2. * x).collect();
        let f = fit(&MODELS[0], &x, &y, None).unwrap();
        let l = judge(&f, 0, &Limits { r2: Some(0.99), residual: Some(0.5) });
        match &l[0].judgement { Judgement::Pass { margin } => near(*margin, 0.01, 1e-9), j => panic!("{j:?}") }
        match &l[1].judgement { Judgement::Pass { margin } => near(*margin, 0.5, 1e-6), j => panic!("{j:?}") }
    }

    #[test]
    fn what_makes_it_unsure_is_never_a_pass_but_a_fail_stands() {
        let (x, y) = nist(include_str!("../../../crates/fit/tests/nist/Norris.dat"));
        let lim = Limits { r2: Some(0.9), residual: None };
        // Too few points: the first seven, still a fine line.
        let f = fit(&MODELS[0], &x[..7], &y[..7], None).unwrap();
        assert!(matches!(&judge(&f, 0, &lim)[0].judgement, Judgement::NotChecked(w) if w.contains("7 points")));
        // Points left out.
        let f = norris();
        assert!(matches!(&judge(&f, 2, &lim)[0].judgement, Judgement::NotChecked(w) if w.contains("2 points were left out")));
        // ... but a FAIL stands with them out.
        let fail = Limits { r2: Some(0.999_995), residual: None };
        assert!(matches!(judge(&f, 2, &fail)[0].judgement, Judgement::Fail { .. }));
        // No limit.
        let l = judge(&f, 0, &Limits::default());
        assert!(matches!(&l[0].judgement, Judgement::NotChecked(w) if w.contains("no limit")) && overall(&l) == "Not checked");
        // A limit that is not a number.
        assert!(matches!(&judge(&f, 0, &Limits { r2: Some(f64::NAN), residual: None })[0].judgement, Judgement::NotChecked(_)));
        // Exactly on the limit is the doubtful side.
        let edge = Limits { r2: Some(f.explained), residual: None };
        assert!(matches!(judge(&f, 0, &edge)[0].judgement, Judgement::Fail { margin } if margin == 0.));
    }

    /// A curve of the wrong kind: a line through a parabola keeps one side over long stretches. It has a high R², and still
    /// is not passed.
    #[test]
    fn a_line_through_a_curve_is_not_passed_for_its_r_squared() {
        let x: Vec<f64> = (0..30).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|x| 0.05 * x * x).collect();
        let f = fit(&MODELS[0], &x, &y, None).unwrap();
        assert!(f.explained > 0.9 && f.doubts.iter().any(|d| d.contains("keep one sign")), "{:?}", f.doubts);
        let l = judge(&f, 0, &Limits { r2: Some(0.9), residual: None });
        assert!(matches!(&l[0].judgement, Judgement::NotChecked(w) if w.contains("one side")), "{:?}", l[0].judgement);
        assert!(l[0].words().starts_with("Not checked:") && l[0].words().contains("R² 0.9") , "{}", l[0].words());
    }

    /// The same with few points, where the runs of one side say nothing: 8 and 12 points of a parabola. A line with scatter
    /// around it stays passed, and so do curves that are the right ones.
    #[test]
    fn a_line_through_a_few_points_of_a_curve_is_not_passed() {
        for n in [8, 12] {
            let x: Vec<f64> = (1..=n).map(f64::from).collect();
            let y: Vec<f64> = x.iter().map(|x| x * x).collect();
            let f = fit(&MODELS[0], &x, &y, None).unwrap();
            assert!(f.explained > 0.9);
            let l = judge(&f, 0, &Limits { r2: Some(0.9), residual: None });
            assert!(matches!(&l[0].judgement, Judgement::NotChecked(w) if w.contains("one side")), "{n}: {:?}", l[0].judgement);
        }
        let x: Vec<f64> = (1..=10).map(f64::from).collect();
        let f = fit(&MODELS[0], &x, &[3.1, 4.9, 7.2, 8.8, 11.1, 12.9, 15.2, 16.8, 19.1, 20.9], None).unwrap();
        assert_eq!(overall(&judge(&f, 0, &Limits { r2: Some(0.99), residual: None })), "PASS");
    }

    /// Lines with scatter that nobody chose: about 1 in 100 is doubted, and not many more.
    #[test]
    fn a_good_line_is_seldom_doubted() {
        let mut seed = 20261222u64;
        let mut chance = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f64 / 2f64.powi(31) };
        let mut doubted = 0;
        for _ in 0..2000 {
            let x: Vec<f64> = (0..15).map(f64::from).collect();
            let y: Vec<f64> = x.iter().map(|x| 2. + 3. * x + (0..12).map(|_| chance()).sum::<f64>() - 6.).collect();
            let f = fit(&MODELS[0], &x, &y, None).unwrap();
            doubted += usize::from(f.doubts.iter().any(|d| d.contains("keep one sign")));
        }
        assert!((8..=50).contains(&doubted), "{doubted} of 2000");
    }
}
