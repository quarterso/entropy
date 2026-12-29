//! The capability study of one measured dimension, whole: is the process stable, are the values normal, and is it good enough for
//! its limits. In this order, because an index of a process that is not stable says nothing about the parts of tomorrow.
//!
//! - Stable: no point beyond 3 sigma on the control chart of the values, and with subgroups on the chart of the ranges. Such a point
//!   gives no PASS until a named person says why it stays, and `points_stay` says when that is not accepted. The other run rules, and
//!   the moving ranges of single readings, are said and stop nothing: on a good process they are broken too often.
//! - Normal: Jarque and Bera as in `capability`, and Anderson and Darling where the values are fine enough for it.
//! - The 95 % limits of Cp and Pp come from the chi-square curve, those of Cpk and Ppk from Bissell's formula.
//! - Values that are not normal can be judged by a fitted curve (`curves`), by the percentile or the Z-score method.

use serde_json::{Value, json};

use crate::capability::{Capability, Judgement};
use crate::control::{Control, Kind};
use crate::curves::{Found, Held, How, Picked, WHEN};
use crate::dist::{chi2_q, norm_cdf, norm_q};
use crate::histogram::{Histogram, histogram};
use crate::johnson::anderson_darling;
use crate::points_stay::{self, Marked, Signed, marked};
use crate::sheet::short;
use crate::subgroups::Taken;

/// The fewest points of a control chart from which a process is called stable.
pub const ENOUGH_POINTS: usize = 10;

/// The share of the limits of an index: 95 %.
pub const LEVEL: f64 = 0.95;

/// The limits of Cp or Pp at `level`, from the degrees of freedom of its spread.
pub fn limits_of_cp(cp: f64, free: f64, level: f64) -> (f64, f64) {
    let a = (1. - level) / 2.;
    (cp * (chi2_q(a, free) / free).sqrt(), cp * (chi2_q(1. - a, free) / free).sqrt())
}

/// The limits of Cpk or Ppk at `level`, by Bissell: from the number of values and the degrees of freedom of its spread.
pub fn limits_of_cpk(cpk: f64, n: usize, free: f64, level: f64) -> (f64, f64) {
    let half = norm_q(1. - (1. - level) / 2.) * (1. / (9. * n as f64) + cpk * cpk / (2. * free)).sqrt();
    (cpk - half, cpk + half)
}

/// An index with its limits. The limits are missing where an index has none.
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    pub name: &'static str,
    pub value: f64,
    pub limits: Option<(f64, f64)>,
}

impl Index {
    /// The method of the limits. None where there are none.
    pub fn by(&self) -> Option<&'static str> {
        self.limits?;
        Some(if self.name.ends_with('k') { "Bissell" } else { "chi-square" })
    }

    /// "Cpk 1.700, 95 % limits 1.440 to 1.960 (Bissell)"
    pub fn words(&self) -> String {
        format!("{} {:.3}{}", self.name, self.value, self.limits.zip(self.by()).map(|((a, b), by)| format!(", {:.0} % limits {a:.3} to {b:.3} ({by})", LEVEL * 100.)).unwrap_or_default())
    }
}

/// A curve that somebody asked for in the place of the normal one, and the method for Pp and Ppk.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub found: Found,
    pub how: How,
}

/// The curve that a study is judged by.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub picked: Picked,
    pub held: Held,
    pub how: How,
}

/// Parts per million beyond the limits: below the lower one and above the upper one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beyond {
    pub below: Option<f64>,
    pub above: Option<f64>,
}

impl Beyond {
    pub fn total(&self) -> f64 {
        self.below.unwrap_or(0.) + self.above.unwrap_or(0.)
    }

    fn normal(mean: f64, sd: f64, least: Option<f64>, most: Option<f64>) -> Beyond {
        let of = |z: f64| 1e6 * norm_cdf(z);
        Beyond { below: least.map(|l| of((l - mean) / sd)), above: most.map(|u| of((mean - u) / sd)) }
    }
}

#[derive(Debug, Clone)]
pub struct Study {
    pub name: String,
    pub unit: String,
    pub control: Control,
    pub cap: Capability,
    /// The values that were used, in the order of the file.
    pub used: Vec<f64>,
    pub hist: Histogram,
    pub target: Option<f64>,
    pub required: f64,
    /// The statistic of Anderson and Darling, with the factor for small samples, and its p. None with fewer than 8 values.
    pub normal: Option<(f64, f64)>,
    pub indices: Vec<Index>,
    pub seen: Beyond,
    /// Expected of a normal process with the spread of all values, and with the spread within.
    pub overall: Option<Beyond>,
    pub within: Option<Beyond>,
    /// Why the process is not shown to be stable. None when it is.
    pub unstable: Option<String>,
    pub rows_left_out: Option<String>,
    /// The curve in the place of the normal one. With it the control chart holds the normal scores of the values, and the indices
    /// and the expected ppm come from the curve.
    pub curve: Option<Curve>,
    /// Why a curve that was asked for is not used.
    pub no_curve: Option<String>,
    /// The points beyond 3 sigma on the chart of the values themselves, when the chart holds normal scores.
    pub raw_beyond: usize,
    /// The chart of the values themselves, when `control` holds normal scores.
    pub raw: Option<Control>,
    /// What a person wrote about the points beyond 3 sigma, and what those points mean for the answer.
    pub signed: Option<Signed>,
    pub marked: Marked,
    /// PASS, FAIL or Not checked, and the whole sentence.
    pub word: &'static str,
    pub said: String,
}

/// The points beyond 3 sigma that show a process is not stable, in words: those of the values, and with subgroups those of the ranges.
pub fn beyond(c: &Control) -> Vec<String> {
    points_stay::hits(c).into_iter().map(|h| c.where_is(h)).collect()
}

/// The share of subgroups of 2 to 10 normal values whose range lies beyond its limits, d2 less or more three d3. Worked out from the
/// curve of the range with python3 (Simpson's rule).
pub(crate) const RANGES_BEYOND: [f64; 9] = [0.00913, 0.00585, 0.00494, 0.00461, 0.00445, 0.00439, 0.00435, 0.00435, 0.00436];

/// How often a stable process of normal values has a point where [`beyond`] looks, so that its study gives no PASS until somebody
/// signs. The limits are taken as known, and that is a little too high: 100 single readings give 0.237, and 0.234 of 40,000 drawn
/// studies did it. For 25 subgroups of 5 it is 0.167, and 0.147 of the drawn ones.
pub fn false_alarms(c: &Control) -> f64 {
    let value = 2. * norm_cdf(-3.);
    let none: f64 = if c.kind == Kind::Subgroups {
        let ranges = c.panels.len() > 1;
        c.size.iter().map(|k| (1. - value) * if ranges && *k > 1 { 1. - RANGES_BEYOND[(*k).min(10) - 2] } else { 1. }).product()
    } else {
        (1. - value).powf(c.points.len() as f64)
    };
    1. - none
}

/// Why the chart does not show a stable process. None when it does, or when a named person said why its points beyond 3 sigma stay.
pub fn unstable(c: &Control, signed: Option<&Signed>) -> Option<String> {
    not_shown(c, &marked(c, signed))
}

/// [`unstable`] where it is known what the points beyond 3 sigma mean.
fn not_shown(c: &Control, points: &Marked) -> Option<String> {
    match points {
        Marked::None | Marked::Stay => {}
        Marked::Open => return Some(points_stay::open_words(c)),
        Marked::Other(why) => return Some(why.clone()),
        Marked::Refused(why) => {
            let out = beyond(c);
            let more = if out.len() > 3 { format!(" and {} more", out.len() - 3) } else { String::new() };
            return Some(format!("the process is not stable: {}{more}. Find the cause first, then measure again. {why}", out[..out.len().min(3)].join("; ")));
        }
    }
    if c.left > 0 && c.excused.is_none() {
        return Some(format!("{} of {} readings {} not on the control chart, and nobody said why", c.left, c.rows, if c.left == 1 { "is" } else { "are" }));
    }
    if c.sigma == 0. {
        return Some("the values do not vary within the subgroups or from one to the next, so there are no control limits to show a stable process".into());
    }
    if c.kind == Kind::Subgroups && c.panels.len() < 2 {
        return Some(format!("the subgroups have more than {} values, so there is no chart of their ranges to show that the spread is stable. Take smaller ones, such as every 5 rows", crate::control::MOST));
    }
    (c.points.len() < ENOUGH_POINTS).then(|| format!("the control chart has {} points, and {ENOUGH_POINTS} are the least from which a process is called stable", c.points.len()))
}

/// Whether Anderson and Darling's test speaks against normal values. Values that were rounded to a few numbers fail it for the
/// rounding alone, so it counts only where at least half of the values differ from one another.
fn far_from_normal(used: &[f64], p: f64) -> bool {
    let mut v = used.to_vec();
    v.sort_by(f64::total_cmp);
    v.dedup();
    p < 0.01 && v.len() * 2 >= used.len()
}

/// Why a study gives no PASS although its index is good enough: the process is not shown to be stable, or the values are not normal by
/// Anderson and Darling. None when nothing holds the PASS back.
pub fn held_back(control: &Control, signed: Option<&Signed>, normal: Option<(f64, f64)>, used: &[f64]) -> Option<String> {
    unstable(control, signed).or_else(|| {
        let (_, p) = normal.filter(|x| far_from_normal(used, x.1))?;
        Some(format!("the values are not normal (Anderson-Darling, {}), and Cpk assumes normal values", crate::groups::p_value(p)))
    })
}

/// The judgement of the capability, held back when the process is not stable or the values are not normal. A FAIL stays. A tool that has
/// no person who looked at the part has no `signed`.
pub fn judge(cap: &Capability, control: &Control, signed: Option<&Signed>, normal: Option<(f64, f64)>, used: &[f64], required: f64) -> Judgement {
    let j = cap.judge(required);
    if matches!(j, Judgement::Fail { .. }) {
        return j;
    }
    // Rows without a value come before all else: with them the chart was not seen whole.
    if cap.left_out > 0 && cap.excused.is_none() {
        return j;
    }
    // A point beyond 3 sigma was seen, so that is said first. After it comes what the indices lack, and then what the chart lacks.
    if matches!(j, Judgement::NotChecked(_)) && beyond(control).is_empty() {
        return j;
    }
    held_back(control, signed, normal, used).map_or(j, Judgement::NotChecked)
}

/// The values that a study uses: numbers that are in a subgroup.
pub fn used(t: &Taken) -> Vec<f64> {
    t.values.iter().enumerate().filter(|(i, v)| v.is_finite() && t.groups().is_none_or(|g| g.get(*i).is_some_and(|g| *g > 0))).map(|x| *x.1).collect()
}

/// The whole study.
pub fn study(t: &Taken, least: Option<f64>, most: Option<f64>, target: Option<f64>, required: f64) -> Result<Study, String> {
    crate::study_kept::sensible((least, most, target))?;
    let cap = t.capability(least, most)?;
    let control = t.control()?;
    let used = used(t);
    let hist = histogram(&used, 0, None, least, most)?;
    let normal = anderson_darling(&used);
    let n = used.len();
    let free = (n - 1) as f64;
    let mut indices = vec![];
    let mut put = |name: &'static str, value: Option<f64>, limits: &dyn Fn(f64) -> Option<(f64, f64)>| {
        if let Some(v) = value {
            indices.push(Index { name, value: v, limits: limits(v) });
        }
    };
    put("Cp", cap.cp, &|v| Some(limits_of_cp(v, cap.free, LEVEL)));
    put("CPL", cap.cpl, &|_| None);
    put("CPU", cap.cpu, &|_| None);
    put("Cpk", cap.cpk, &|v| Some(limits_of_cpk(v, n, cap.free, LEVEL)));
    put("Pp", cap.pp, &|v| Some(limits_of_cp(v, free, LEVEL)));
    put("PPL", cap.ppl, &|_| None);
    put("PPU", cap.ppu, &|_| None);
    put("Ppk", cap.ppk, &|v| Some(limits_of_cpk(v, n, free, LEVEL)));
    let share = |k: usize| 1e6 * k as f64 / n as f64;
    let seen = Beyond { below: least.map(|_| share(hist.below)), above: most.map(|_| share(hist.above)) };
    let expected = |sd: f64| (sd > 0.).then(|| Beyond::normal(cap.mean, sd, least, most));
    let signed = t.signed.clone();
    let points = marked(&control, signed.as_ref());
    let j = judge(&cap, &control, signed.as_ref(), normal, &used, required);
    // A part beyond a limit was seen: [`Capability::judge`] fails for it, and nothing else on the page makes that a pass, or leaves it open.
    let (word, said) = (j.word(), j.words(required));
    // A Range under the readings can lie beyond a limit too, so without the row a FAIL does not stand either.
    let (word, said) = match &t.summary {
        Some(why) => ("Not checked", format!("Not checked: {why}. The indices are shown, and nothing is called good or bad.")),
        None => (word, with_left(word, with_points(word, said, &control, &points, signed.as_ref()), &cap, t)),
    };
    Ok(Study { name: t.name.clone(), unit: t.unit.clone(), unstable: not_shown(&control, &points), seen, overall: expected(cap.overall), within: expected(cap.within), rows_left_out: t.left_words(), curve: None, no_curve: None, raw_beyond: 0, raw: None, signed, marked: points, control, cap, used, hist, target, required, normal, indices, word, said })
}

/// The first line is what a customer reads, so a PASS over points beyond 3 sigma says who let them stay, and why.
fn with_points(word: &str, said: String, c: &Control, points: &Marked, signed: Option<&Signed>) -> String {
    match (word, points, signed) {
        ("PASS", Marked::Stay, Some(s)) => format!("{said} {}", points_stay::stay_words(c, s)),
        _ => said,
    }
}

/// The first line is what a customer reads, so it says that readings are missing.
fn with_left(word: &str, said: String, cap: &Capability, t: &Taken) -> String {
    let all = t.values.len();
    match word {
        "PASS" | "FAIL" if t.excused.is_none() && t.few => format!("{said} {} of {all} readings {} no value (empty or n/a) and {} not used.", cap.left_out, if cap.left_out == 1 { "has" } else { "have" }, if cap.left_out == 1 { "is" } else { "are" }),
        "PASS" | "FAIL" if t.excused.is_some() => format!("{said} {} of {all} readings {} left out by the person who made this study.", cap.left_out, if cap.left_out == 1 { "was" } else { "were" }),
        _ => said,
    }
}

/// [`study`] with a curve in the place of the normal one, when somebody asked for one.
///
/// The control limits of a chart hold for normal values, and a skewed process has points beyond them by its shape alone. So the
/// chart holds the normal score of each value: its place on the fitted curve, in standard deviations of a normal one.
pub fn study_with(t: &Taken, least: Option<f64>, most: Option<f64>, target: Option<f64>, required: f64, shape: Option<&Shape>) -> Result<Study, String> {
    let mut s = study(t, least, most, target, required)?;
    let Some(shape) = shape else { return Ok(s) };
    if let Some(why) = &t.summary {
        s.no_curve = Some(format!("No curve was used: {why}."));
        return Ok(s);
    }
    let made = match &shape.found {
        Found::Normal(why) => {
            s.no_curve = Some(why.clone());
            return Ok(s);
        }
        Found::None(why) => Err(why.clone()),
        Found::Curve(p) => crate::curves::held(p.family, p.params, least, most).map(|h| (p.clone(), h)),
    };
    let (picked, held) = match made {
        Ok(x) => x,
        Err(why) => {
            // A value beyond a limit was seen, and that stays a FAIL.
            if s.hist.outside() == 0 {
                (s.word, s.said) = ("Not checked", format!("Not checked: the curve that was asked for cannot be used: {why}."));
            }
            s.no_curve = Some(format!("The curve that was asked for cannot be used: {why}."));
            return Ok(s);
        }
    };
    let mut scores = t.clone();
    scores.values.iter_mut().for_each(|v| *v = picked.family.score(picked.params, *v));
    // A value that has no score was measured, and is no empty cell.
    scores.few &= scores.empty() == t.empty();
    s.raw_beyond = beyond(&s.control).len();
    // The points that count are those of the scores, and so is what a person wrote about them.
    s.raw = Some(std::mem::replace(&mut s.control, scores.control()?));
    s.marked = marked(&s.control, s.signed.as_ref());
    s.unstable = not_shown(&s.control, &s.marked);
    let four = *held.by(shape.how);
    s.indices = [("Pp", four.pp), ("PPL", four.ppl), ("PPU", four.ppu), ("Ppk", four.ppk)].into_iter().filter_map(|(name, v)| Some(Index { name, value: v?, limits: None })).collect();
    s.overall = Some(Beyond { below: held.below.map(|x| 1e6 * x), above: held.above.map(|x| 1e6 * x) });
    s.within = None;
    let curve = Curve { picked, held, how: shape.how };
    let (word, said) = judge_curve(&s, &curve);
    s.word = word;
    s.said = with_left(word, with_points(word, said, &s.control, &s.marked, s.signed.as_ref()), &s.cap, t);
    s.curve = Some(curve);
    Ok(s)
}

/// The answer by the Ppk of a curve, with its method named. What stops the ordinary study stops this one too, and a FAIL stays.
fn judge_curve(s: &Study, c: &Curve) -> (&'static str, String) {
    let (n, outside, asked) = (s.used.len(), s.hist.outside(), s.required);
    let named = |v: f64| format!("Ppk is {v:.2} by the {} on a {} curve", c.how.words(), c.held.family.name());
    let open = |why: String| ("Not checked", format!("Not checked: {why}. The indices are shown, and nothing is called good or bad."));
    let ppk = c.held.by(c.how).ppk.filter(|v| v.is_finite());
    if outside > 0 {
        return ("FAIL", format!("FAIL. {outside} of {n} values {} beyond the limits.{}", if outside == 1 { "is" } else { "are" }, ppk.map(|v| format!(" {}, and {asked:.2} is asked for.", named(v))).unwrap_or_default()));
    }
    let Some(ppk) = ppk else {
        return open(if c.held.bound { format!("a {} curve has no values at 0 or below, so the lower limit is not judged by it, and there is no upper one", c.held.family.name()) } else { "no index can be worked out from the curve".into() });
    };
    if s.cap.left_out > 0 && s.cap.excused.is_none() {
        return open(crate::capability::not_whole(s.cap.left_out, s.cap.no_subgroup));
    }
    // One file, two answers: a person has to know that the method decides it.
    let other = c.held.by(c.how.other()).ppk.filter(|v| (*v < asked) != (ppk < asked)).map(|v| format!(" The methods disagree here: by the {} it is {v:.2}, {} the {asked:.2}.", c.how.other().words(), if v < asked { "below" } else { "not below" })).unwrap_or_default();
    if ppk < asked {
        return ("FAIL", format!("FAIL. {}, {:.2} below the {asked:.2} asked for.{other}", named(ppk), asked - ppk));
    }
    if let Some(why) = &s.unstable {
        return open(why.clone());
    }
    ("PASS", format!("PASS. {}, {:.2} above the {asked:.2} asked for.{other}", named(ppk), ppk - asked))
}

/// The place of the value at `i` (from 0) of `n` sorted ones, in standard deviations of a normal curve: Filliben's medians, as the
/// NIST/SEMATECH e-Handbook has them under "Normal Probability Plot" (1.3.3.21).
pub(crate) fn place(i: usize, n: usize) -> f64 {
    let last = 0.5f64.powf(1. / n as f64);
    norm_q(if i == 0 { 1. - last } else if i + 1 == n { last } else { ((i + 1) as f64 - 0.3175) / (n as f64 + 0.365) })
}

impl Study {
    /// The points of the probability plot: across, the score of each sorted value on the curve that is used (the normal one or
    /// the fitted one), and up, the place that a sample of the curve would have. Values of the curve lie on the line where both are
    /// equal. Of a long column every so many are given, and always both ends.
    pub fn plot(&self) -> Vec<(f64, f64)> {
        let mut v = self.used.clone();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let step = n.div_ceil(1000).max(1);
        let score = |x: f64| match &self.curve {
            Some(c) => c.picked.family.score(c.picked.params, x),
            None => (x - self.cap.mean) / self.cap.overall,
        };
        (0..n).filter(|i| i % step == 0 || i + 1 == n).map(|i| (score(v[i]), place(i, n))).filter(|p| p.0.is_finite() && p.1.is_finite()).collect()
    }

    /// The index that the answer rests on, with its name: the smaller of Cpk and Ppk, or the Ppk of the curve by its method.
    pub fn judged(&self) -> (String, Option<f64>) {
        match &self.curve {
            Some(c) => (format!("Ppk by the {} on a {} curve", c.how.words(), c.held.family.name()), c.held.by(c.how).ppk),
            None => ("smaller of Cpk and Ppk".into(), self.cap.cpk.zip(self.cap.ppk).map(|(a, b)| a.min(b))),
        }
    }

    /// The curve, both methods and which to use, in sentences. Empty when no curve was asked for.
    pub fn curve_words(&self) -> Vec<String> {
        let mut out: Vec<String> = self.no_curve.iter().cloned().collect();
        if let Some(c) = &self.curve {
            out.push(c.picked.words());
            out.push(format!("The curve has 0.135 % below {}, half below {} and 0.135 % above {}.", short(c.held.low), short(c.held.mid), short(c.held.high)));
            for how in [c.how, c.how.other()] {
                out.push(format!("By the {}: {}.{}", how.words(), c.held.by(how).words(), if how == c.how { " This one is judged." } else { " Not judged." }));
            }
            if c.held.bound {
                out.push(format!("A {} curve has no values at 0 or below, so the lower limit is not judged by it.", c.held.family.name()));
            }
            out.push(WHEN.to_string());
            out.push("No confidence limits are given for the indices of a fitted curve. The chi-square and Bissell limits hold for normal values only. The outer points of the curve lie beyond most of the data.".into());
        }
        out
    }

    /// 0 passed, 1 failed, 5 not checked.
    pub fn exit(&self) -> i32 {
        match self.word { "PASS" => 0, "FAIL" => 1, _ => 5 }
    }

    /// Whether the process is stable. None when the chart does not show it, one way or the other. It does not when a person let a point
    /// beyond 3 sigma stay either.
    pub fn stable(&self) -> Option<bool> {
        match &self.marked {
            Marked::Refused(_) => Some(false),
            Marked::Open | Marked::Other(_) | Marked::Stay => None,
            Marked::None => self.unstable.is_none().then_some(true),
        }
    }

    /// The points beyond 3 sigma, with their values, whether a person let them stay or not.
    pub fn far(&self) -> Vec<points_stay::Far> {
        points_stay::far(&self.control, self.raw.as_ref().unwrap_or(&self.control))
    }

    /// What the person wrote who let the points beyond 3 sigma stay. None when nobody did, or when it does not count.
    pub fn stays(&self) -> Option<&Signed> {
        self.signed.as_ref().filter(|_| self.marked == Marked::Stay)
    }

    /// A reason was given for points beyond 3 sigma, and there are none.
    pub fn unused(&self) -> bool {
        self.signed.is_some() && self.marked == Marked::None
    }

    /// The answer to the first question.
    pub fn stable_words(&self) -> String {
        let mut out = self.stable_line();
        if self.curve.is_some() {
            out += " The chart holds the normal scores of the values on the fitted curve, because the limits of a chart hold for normal values.";
            if self.raw_beyond > 0 {
                out += &format!(" On a chart of the values themselves {} beyond 3 sigma.", if self.raw_beyond == 1 { "1 point is".to_string() } else { format!("{} points are", self.raw_beyond) });
            }
        }
        out
    }

    fn stable_line(&self) -> String {
        match (&self.unstable, &self.signed) {
            // A point or two can be there by chance. A person has to know how often before looking for a cause.
            (Some(_), _) if self.marked == Marked::Open => points_stay::open_line(&self.control),
            (Some(why), signed) => {
                // How often chance does it is not said here: that would excuse a point that chance does not explain.
                let no = self.stable() == Some(false);
                let still = signed.as_ref().filter(|_| no).map(|s| format!(" The reason of {} does not change this.", s.who)).unwrap_or_default();
                format!("Stable: {}. {}{}.{still}", if no { "no" } else { "not shown" }, why[..1].to_uppercase(), &why[1..])
            }
            (None, Some(s)) if self.marked == Marked::Stay => points_stay::stay_line(&self.control, s),
            (None, _) => {
                let other = self.control.hits.len();
                let more = if other > 0 { format!(" {other} other {} listed and {} not hold back a PASS.", if other == 1 { "sign is" } else { "signs are" }, if other == 1 { "does" } else { "do" }) } else { String::new() };
                format!("Stable: yes. No point is beyond 3 sigma on the control chart of {} points.{more}", self.control.points.len())
            }
        }
    }

    /// What the test for normal values says.
    pub fn normal_words(&self) -> String {
        match self.normal {
            None => "Anderson-Darling needs 8 values that vary, so it was not worked out.".into(),
            Some((a, p)) => {
                let said = if p >= 0.05 {
                    "no sign that the values are not normal"
                } else if self.curve.is_some() {
                    "the values are not normal, and the fitted curve is used in place of the normal one"
                } else if far_from_normal(&self.used, p) {
                    "the values are not normal, so the indices and the expected ppm can be far off"
                } else {
                    "a doubt that the values are normal. When many values are equal, the rounding of the gauge alone can cause it"
                };
                format!("Anderson-Darling {a:.3} (with the factor for small samples), {}: {said}.", crate::groups::p_value(p))
            }
        }
    }

    pub fn to_json(&self) -> Value {
        let two = |b: &Beyond| json!({ "below": b.below, "above": b.above, "total": b.total() });
        json!({
            "column": self.name,
            "unit": self.unit,
            "result": self.word,
            "words": self.said,
            "stable": self.stable(),
            "stable_words": self.stable_words(),
            "points_beyond_3_sigma": self.far().iter().map(|f| f.point.clone()).collect::<Vec<_>>(),
            "points_stay": self.stays().map(|s| {
                let far = self.far();
                json!({
                    "points": far.iter().map(|f| f.point.clone()).collect::<Vec<_>>(),
                    "rows": far.iter().map(|f| f.row).collect::<Vec<_>>(),
                    "charts": far.iter().map(|f| f.chart).collect::<Vec<_>>(),
                    "values": far.iter().map(|f| f.value).collect::<Vec<_>>(),
                    "sigmas": far.iter().map(|f| f.sigma).collect::<Vec<_>>(),
                    "reason": s.reason, "who": s.who, "date": s.date
                })
            }),
            "values": self.used.len(),
            "mean": self.cap.mean,
            "sd_within": self.cap.within,
            "sd_within_method": self.cap.method.words(),
            "sd_within_degrees_of_freedom": self.cap.free,
            "sd_overall": self.cap.overall,
            "lower_limit": self.cap.least,
            "upper_limit": self.cap.most,
            "target": self.target,
            "required": self.required,
            "indices": self.indices.iter().map(|i| json!({ "name": i.name, "value": i.value, "lower_95": i.limits.map(|l| l.0), "upper_95": i.limits.map(|l| l.1), "limits_method": i.by() })).collect::<Vec<_>>(),
            "curve": self.curve.as_ref().map(|c| {
                let four = |h: How| { let f = c.held.by(h); json!({ "pp": f.pp, "ppl": f.ppl, "ppu": f.ppu, "ppk": f.ppk }) };
                json!({ "name": c.held.family.name(), "parameters": c.held.family.said(c.held.params), "p": c.picked.chance, "method_judged": c.how.words(), "percentile": four(How::Percentile), "z_score": four(How::ZScore), "point_0_135": c.held.low, "median": c.held.mid, "point_99_865": c.held.high })
            }),
            "no_curve": self.no_curve,
            "anderson_darling": self.normal.map(|x| x.0),
            "anderson_darling_p": self.normal.map(|x| x.1),
            "ppm_seen": two(&self.seen),
            "ppm_expected_overall": self.overall.as_ref().map(two),
            "ppm_expected_within": self.within.as_ref().map(two),
            "rows_left_out": self.rows_left_out,
            "control_chart": self.control.to_json(),
            "notes": self.cap.notes.iter().map(String::as_str).chain(self.unused().then_some(points_stay::UNUSED)).collect::<Vec<_>>(),
        })
    }

    /// The study as lines of text.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![self.said.clone(), self.stable_words(), format!("{}{}", self.name, if self.unit.is_empty() { String::new() } else { format!(" ({})", self.unit) })];
        for (k, v) in [("Values", self.used.len().to_string()), ("Mean", short(self.cap.mean)), ("SD within", short(self.cap.within)), ("SD overall", short(self.cap.overall))] {
            out.push(format!("  {k:<11} {v}"));
        }
        for i in &self.indices {
            out.push(format!("  {:<11} {:.3}{}", i.name, i.value, i.limits.zip(i.by()).map(|((a, b), by)| format!("   95 % limits {a:.3} to {b:.3} ({by})")).unwrap_or_default()));
        }
        out.push(self.normal_words());
        out.extend(self.curve_words());
        for (name, b) in [("seen", Some(self.seen)), ("expected overall", self.overall), ("expected within", self.within)] {
            if let Some(b) = b {
                out.push(format!("  ppm {name:<17} {}", ppm_words(&b)));
            }
        }
        out
    }
}

/// "below 80698, above 230926, together 311624"
pub fn ppm_words(b: &Beyond) -> String {
    let mut all = vec![];
    if let Some(v) = b.below {
        all.push(format!("below {}", ppm(v)));
    }
    if let Some(v) = b.above {
        all.push(format!("above {}", ppm(v)));
    }
    if all.len() == 2 {
        all.push(format!("together {}", ppm(b.total())));
    }
    all.join(", ")
}

/// A share in parts per million, with digits only where they say something.
pub fn ppm(v: f64) -> String {
    if v >= 100. || v == 0. { format!("{v:.0}") } else if v >= 0.01 { format!("{v:.2}") } else { "under 0.01".into() }
}
