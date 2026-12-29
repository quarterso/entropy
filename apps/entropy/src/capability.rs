//! Is the process good enough for its limits (job 3)? Cp and Cpk from the spread within subgroups, Pp and Ppk from the
//! spread of all values, as the NIST handbook and Minitab define them.
//!
//! - Within, with subgroups: the pooled standard deviation, divided by the unbiasing constant c4 of its degrees of
//!   freedom plus one (Minitab's default).
//! - Within, with subgroups, when it is asked for by name: the average range over d2, or the average standard deviation over c4.
//!   With subgroups of different sizes each one counts by how well it tells the spread.
//! - Within, single readings: the average moving range of two, divided by d2 = 1.128.
//! - Overall: the sample standard deviation.
//!
//! A limit that is not given gives no index on its side, and Cp and Pp need both.

use crate::sheet::short;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    PooledSd,
    RangeBar,
    SdBar,
    MovingRange,
}

/// How a person wants the spread within subgroups worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Within {
    /// The pooled standard deviation, and the moving range for single readings.
    #[default]
    Usual,
    RangeBar,
    SdBar,
}

impl Within {
    /// By its name on the command line. Pooled is the usual one.
    pub fn named(name: &str) -> Result<Within, String> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "pooled" => Ok(Within::Usual),
            "rbar" => Ok(Within::RangeBar),
            "sbar" => Ok(Within::SdBar),
            _ => Err(format!("{name} is no way to work out the spread within subgroups. Use pooled, rbar or sbar")),
        }
    }
}

impl Method {
    pub fn words(self) -> &'static str {
        match self {
            Method::PooledSd => "pooled standard deviation of the subgroups, with the unbiasing constant c4",
            Method::RangeBar => "average range of the subgroups (R-bar), divided by d2",
            Method::SdBar => "average standard deviation of the subgroups (S-bar), divided by c4",
            Method::MovingRange => "average moving range of two readings, divided by d2 = 1.128",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capability {
    pub count: usize,
    pub mean: f64,
    /// The standard deviation within subgroups, and how it was worked out.
    pub within: f64,
    pub method: Method,
    /// The degrees of freedom of the spread within: exact for the pooled one, close for the others.
    pub free: f64,
    /// The standard deviation of all values.
    pub overall: f64,
    pub least: Option<f64>,
    pub most: Option<f64>,
    /// The values that lie beyond a limit. A value on a limit is inside.
    pub outside: usize,
    pub cp: Option<f64>,
    pub cpl: Option<f64>,
    pub cpu: Option<f64>,
    pub cpk: Option<f64>,
    pub pp: Option<f64>,
    pub ppl: Option<f64>,
    pub ppu: Option<f64>,
    pub ppk: Option<f64>,
    /// Rows that were not numbers (or in no subgroup), and whether the values are clearly not normal.
    pub left_out: usize,
    /// Why those rows are left out, once a person said it, or that they are a few empty cells. Without it nothing is judged.
    pub excused: Option<String>,
    /// Of those rows, the ones that have a value and are in no subgroup.
    pub no_subgroup: usize,
    pub not_normal: bool,
    /// What a person should know: the method, values left out, a doubt about normality.
    pub notes: Vec<String>,
}

/// The indices from a mean, the two standard deviations and the limits.
pub fn indices(mean: f64, within: f64, overall: f64, least: Option<f64>, most: Option<f64>) -> [Option<f64>; 8] {
    let both = |sd: f64| least.zip(most).filter(|_| sd > 0.).map(|(l, u)| (u - l) / (6. * sd));
    let low = |sd: f64| least.filter(|_| sd > 0.).map(|l| (mean - l) / (3. * sd));
    let high = |sd: f64| most.filter(|_| sd > 0.).map(|u| (u - mean) / (3. * sd));
    let k = |a: Option<f64>, b: Option<f64>| match (a, b) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
    [both(within), low(within), high(within), k(low(within), high(within)), both(overall), low(overall), high(overall), k(low(overall), high(overall))]
}

/// c4(n): the mean of the sample standard deviation of n normal values is c4 σ.
fn c4(n: f64) -> f64 {
    use crate::groups::ln_gamma;
    (2. / (n - 1.)).sqrt() * (ln_gamma(n / 2.) - ln_gamma((n - 1.) / 2.)).exp()
}

/// The mean and the two spreads of `values`, which the capability and the control chart share: the spread within
/// subgroups (or between neighbours) is worked out here once and nowhere else.
#[derive(Debug, Clone)]
pub struct Spread {
    /// Each value that was used, with its subgroup (0 without subgroups) and its row, counted from 0.
    pub kept: Vec<(f64, u32, usize)>,
    pub mean: f64,
    pub within: f64,
    pub overall: f64,
    pub method: Method,
    pub free: f64,
    pub notes: Vec<String>,
}

/// The spread of `values`. `groups` gives each value its subgroup, as a word number of a column of words (0 is no
/// group); without it the values are single readings in time order. Values that are not numbers, and with subgroups
/// those in no group, are left out and counted.
pub fn spread(values: &[f64], groups: Option<&[u32]>, what: &str) -> Result<Spread, String> {
    spread_with(values, groups, what, Within::Usual)
}

/// The average range over d2, or the average standard deviation over c4, of the subgroups with two values or more, and its
/// degrees of freedom. Each subgroup counts by d2 squared over d3 squared, or c4 squared over 1 - c4 squared: with one size this
/// is the plain average, and with several a larger subgroup counts more.
fn by_average(groups: &[&Vec<f64>], within: Within) -> Result<(f64, f64), String> {
    use crate::control::{D2, D3, MOST};
    let (mut sum, mut weight) = (0., 0.);
    for v in groups {
        let n = v.len();
        let (one, w) = if within == Within::RangeBar {
            if n > MOST {
                return Err(format!("A subgroup has {n} values, and the average range (R-bar) is used up to {MOST}. Use the pooled standard deviation or S-bar"));
            }
            let (d2, d3) = (D2[n - 2], D3[n - 2]);
            let range = v.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b)) - v.iter().fold(f64::INFINITY, |a, b| a.min(*b));
            (range / d2, (d2 / d3).powi(2))
        } else {
            let (m, c) = (v.iter().sum::<f64>() / n as f64, c4(n as f64));
            // Equal values have no spread, also where their sum is rounded.
            let s = if v.iter().all(|x| *x == v[0]) { 0. } else { (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt() };
            (s / c, c * c / (1. - c * c))
        };
        sum += w * one;
        weight += w;
    }
    Ok((sum / weight, weight / 2.))
}

/// [`spread`] with the way that the spread within subgroups is worked out.
pub fn spread_with(values: &[f64], groups: Option<&[u32]>, what: &str, how: Within) -> Result<Spread, String> {
    if groups.is_none() && how != Within::Usual {
        return Err("R-bar and S-bar need subgroups, and these are single readings".into());
    }
    let kept: Vec<(f64, u32, usize)> = values.iter().enumerate().filter(|(i, v)| v.is_finite() && groups.is_none_or(|g| g.get(*i).is_some_and(|g| *g > 0))).map(|(i, v)| (*v, groups.map_or(0, |g| g[i]), i)).collect();
    let n = kept.len();
    if n < 2 {
        return Err(format!("{what} needs at least 2 values, and there {}", if n == 1 { "is 1".to_string() } else { format!("are {n}") }));
    }
    let mut notes = vec![];
    if n < values.len() {
        notes.push(format!("{} of {} rows were left out: their value is not a number{}.", values.len() - n, values.len(), if groups.is_some() { ", or they are in no subgroup" } else { "" }));
    }
    // Values that are all equal have themselves for a mean. By their sum, three times 0.1 have 0.10000000000000002 and a spread,
    // and then a Cpk of 1E15.
    let mean_of = |v: &[f64]| if v.iter().all(|x| *x == v[0]) { v[0] } else { v.iter().sum::<f64>() / v.len() as f64 };
    let mean = mean_of(&kept.iter().map(|x| x.0).collect::<Vec<f64>>());
    let overall = (kept.iter().map(|x| (x.0 - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
    let (within, method, free) = match groups {
        Some(_) => {
            let mut by: std::collections::BTreeMap<u32, Vec<f64>> = Default::default();
            kept.iter().for_each(|(v, g, _)| by.entry(*g).or_default().push(*v));
            let (mut squares, mut free) = (0., 0usize);
            for v in by.values() {
                let m = mean_of(v);
                squares += v.iter().map(|x| (x - m).powi(2)).sum::<f64>();
                free += v.len() - 1;
            }
            if free == 0 {
                return Err("Every subgroup has one value, so there is no spread within subgroups. Leave out the subgroups to use the moving range".into());
            }
            let alone = by.values().filter(|v| v.len() == 1).count();
            if alone > 0 {
                notes.push(format!("{alone} {} one value and add nothing to the spread within.", if alone == 1 { "subgroup has" } else { "subgroups have" }));
            }
            if how == Within::Usual {
                ((squares / free as f64).sqrt() / c4(free as f64 + 1.), Method::PooledSd, free as f64)
            } else {
                let more: Vec<&Vec<f64>> = by.values().filter(|v| v.len() > 1).collect();
                let (sd, near) = by_average(&more, how)?;
                (sd, if how == Within::RangeBar { Method::RangeBar } else { Method::SdBar }, near)
            }
        }
        None => {
            // Only of readings that follow each other: a range over a row that was left out is no moving range of two.
            let near: Vec<f64> = kept.windows(2).filter(|w| w[1].2 == w[0].2 + 1).map(|w| (w[1].0 - w[0].0).abs()).collect();
            if near.is_empty() {
                return Err("No two readings follow each other, because the rows between them have no value, so there is no moving range".into());
            }
            if near.len() < n - 1 {
                notes.push(format!("{} moving ranges were used. None was taken over a row that has no value.", near.len()));
            }
            let mr = near.iter().sum::<f64>() / near.len() as f64;
            // The average moving range tells the spread about as well as 0.61 of its readings would.
            (mr / 1.128, Method::MovingRange, 0.61 * near.len() as f64)
        }
    };
    notes.insert(0, format!("Within: {}. Overall: the sample standard deviation of all {n} values.", method.words()));
    Ok(Spread { kept, mean, within, overall, method, free, notes })
}

/// The capability of `values` against the limits; see `spread` for the subgroups.
pub fn capability(values: &[f64], groups: Option<&[u32]>, least: Option<f64>, most: Option<f64>) -> Result<Capability, String> {
    capability_with(values, groups, least, most, Within::Usual)
}

/// [`capability`] with the way that the spread within subgroups is worked out.
pub fn capability_with(values: &[f64], groups: Option<&[u32]>, least: Option<f64>, most: Option<f64>, how: Within) -> Result<Capability, String> {
    if least.is_none() && most.is_none() {
        return Err("Capability needs at least one limit".into());
    }
    if let (Some(l), Some(u)) = (least, most) && !(l < u) {
        return Err(format!("The lower limit {} is not below the upper limit {}", short(l), short(u)));
    }
    let Spread { kept, mean, within, overall, method, free, mut notes } = spread_with(values, groups, "Capability", how)?;
    let n = kept.len();
    if within == 0. || overall == 0. {
        notes.push("The values do not vary, so no index can be worked out. Measure with more digits.".into());
    }
    // Cpk holds for normal values. Jarque and Bera: from skewness and kurtosis, a chi-square with 2 degrees of freedom.
    let mut not_normal = false;
    if n >= 20 && overall > 0. {
        let xs: Vec<f64> = kept.iter().map(|x| x.0).collect();
        if let Some((_, _, _, p)) = crate::normality::jarque_bera(&xs) && p < 0.01 {
            not_normal = true;
            notes.push(format!("The values are clearly not normal (Jarque-Bera, {}). Cp and Cpk assume normal values, so the share outside the limits can be quite different.", crate::groups::p_value(p)));
        }
    }
    if least.is_none() || most.is_none() {
        notes.push(format!("Only {} limit is given, so only that side is worked out, and Cp and Pp are not.", if least.is_some() { "a lower" } else { "an upper" }));
    }
    let outside = kept.iter().filter(|x| least.is_some_and(|l| x.0 < l) || most.is_some_and(|u| x.0 > u)).count();
    let no_subgroup = groups.map_or(0, |g| values.iter().enumerate().filter(|(i, v)| v.is_finite() && g.get(*i).is_none_or(|g| *g == 0)).count());
    let [cp, cpl, cpu, cpk, pp, ppl, ppu, ppk] = indices(mean, within, overall, least, most);
    Ok(Capability { count: n, mean, within, method, free, overall, least, most, outside, cp, cpl, cpu, cpk, pp, ppl, ppu, ppk, left_out: values.len() - n, excused: None, no_subgroup, not_normal, notes })
}

impl Capability {
    /// The indices as names and values, in the order of a report.
    pub fn facts(&self) -> Vec<(String, String)> {
        let mut out = vec![("Values".to_string(), self.count.to_string()), ("Mean".into(), short(self.mean)), ("SD within".into(), short(self.within)), ("SD overall".into(), short(self.overall))];
        let three = |v: f64| format!("{:.3}", v).parse::<f64>().map_or(short(v), short);
        for (name, v) in [("Cp", self.cp), ("Cpk", self.cpk), ("CPL", self.cpl), ("CPU", self.cpu), ("Pp", self.pp), ("Ppk", self.ppk), ("PPL", self.ppl), ("PPU", self.ppu)] {
            if let Some(v) = v {
                out.push((name.to_string(), three(v)));
            }
        }
        out
    }
}

/// The least Cpk that is usually asked for a process to be good enough.
pub const REQUIRED: f64 = 1.33;
/// The fewest values from which a capability is called good or bad. With fewer, the indices are shown and nothing is judged.
pub const ENOUGH: usize = 30;

/// The answer to "is the process good enough?": pass, fail, or not checked, with the margin to the requirement.
#[derive(Debug, Clone, PartialEq)]
pub enum Judgement {
    /// The smaller of Cpk and Ppk, and by how much it is above the requirement.
    Pass { index: f64, margin: f64 },
    /// The smaller of Cpk and Ppk, and by how much it is below the requirement (the margin is negative). Or a value was seen beyond a
    /// limit: `outside` of `count` values. Then it fails whatever the index is, and the index is not a number where none could be
    /// worked out.
    Fail { index: f64, margin: f64, outside: usize, count: usize },
    /// Why nothing is said. A pass is never given when any of these is so.
    NotChecked(String),
}

/// The judgement from the numbers alone. The smaller of Cpk and Ppk is held against `required`: a process that is good
/// within its subgroups but drifts between them does not pass. Whatever makes the indices unsure comes first, so a process
/// is neither passed nor failed on values that are too few, partly unread, not normal, or without spread.
pub fn judge_numbers(cpk: Option<f64>, ppk: Option<f64>, count: usize, left_out: usize, not_normal: bool, required: f64) -> Judgement {
    judge_rows(cpk, ppk, count, (left_out, 0), not_normal, required)
}

/// Why a process is not judged when rows are left out without a reason, and what to do. Of the `left_out` rows, `no_subgroup` have a value.
pub(crate) fn not_whole(left_out: usize, no_subgroup: usize) -> String {
    if no_subgroup == 0 {
        return format!("{left_out} {} not a number and left out, so the process was not seen whole", if left_out == 1 { "row was" } else { "rows were" });
    }
    let what = match (left_out, no_subgroup) {
        (1, _) => "1 row has a value and no subgroup".to_string(),
        (l, n) if l == n => format!("{n} rows have a value and no subgroup"),
        (l, n) => format!("{l} rows are not used, and {n} of them {} a value and no subgroup", if n == 1 { "has" } else { "have" }),
    };
    format!("{what}. Enter the subgroup in the file, or give a reason for the rows that are left out (--leave-out REASON, or the box Rows left out)")
}

/// [`judge_numbers`] where it is known how many of the rows that are left out have a value and are in no subgroup.
fn judge_rows(cpk: Option<f64>, ppk: Option<f64>, count: usize, (left_out, no_subgroup): (usize, usize), not_normal: bool, required: f64) -> Judgement {
    let (Some(cpk), Some(ppk)) = (cpk, ppk) else { return Judgement::NotChecked("the values do not vary, or there is no limit, so no index can be worked out".into()) };
    if !cpk.is_finite() || !ppk.is_finite() {
        return Judgement::NotChecked("an index could not be worked out".into());
    }
    if count < ENOUGH {
        return Judgement::NotChecked(format!("{count} values, and {ENOUGH} are the least from which a capability is judged"));
    }
    if left_out > 0 {
        return Judgement::NotChecked(not_whole(left_out, no_subgroup));
    }
    if not_normal {
        return Judgement::NotChecked("the values are clearly not normal, and Cpk assumes normal values".into());
    }
    let index = cpk.min(ppk);
    let margin = index - required;
    if margin >= 0. { Judgement::Pass { index, margin } } else { Judgement::Fail { index, margin, outside: 0, count } }
}

/// "1 of 40 values is beyond the limits. Cpk is 1.41, and 1.33 is asked for."
fn beyond_words(outside: usize, count: usize, name: &str, index: f64, required: f64) -> String {
    let index = if index.is_finite() { format!(" {name} is {index:.2}, and {required:.2} is asked for.") } else { String::new() };
    format!("FAIL. {outside} of {count} values {} beyond the limits.{index}", if outside == 1 { "is" } else { "are" })
}

impl Judgement {
    pub fn word(&self) -> &'static str {
        match self { Judgement::Pass { .. } => "PASS", Judgement::Fail { .. } => "FAIL", Judgement::NotChecked(_) => "Not checked" }
    }

    /// In plain words, never cut off.
    pub fn words(&self, required: f64) -> String {
        match self {
            Judgement::Pass { index, margin } => format!("PASS. The smaller of Cpk and Ppk is {index:.2}, {margin:.2} above the {required:.2} asked for."),
            Judgement::Fail { index, outside, count, .. } if *outside > 0 => beyond_words(*outside, *count, "The smaller of Cpk and Ppk", *index, required),
            Judgement::Fail { index, margin, .. } => format!("FAIL. The smaller of Cpk and Ppk is {index:.2}, {:.2} below the {required:.2} asked for.", -margin),
            Judgement::NotChecked(why) => format!("Not checked: {why}. The indices are shown, and nothing is called good or bad."),
        }
    }
}

/// Which index is held against the requirement. A requirement can name one of them: "Ppk of at least 1.33".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Index {
    #[default]
    Smaller,
    Cpk,
    Ppk,
}

impl Index {
    pub fn named(s: &str) -> Option<Index> {
        [("smaller", Index::Smaller), ("cpk", Index::Cpk), ("ppk", Index::Ppk)].into_iter().find(|x| x.0.eq_ignore_ascii_case(s.trim())).map(|x| x.1)
    }

    pub fn words(self) -> &'static str {
        match self { Index::Smaller => "the smaller of Cpk and Ppk", Index::Cpk => "Cpk alone", Index::Ppk => "Ppk alone" }
    }
}

impl Capability {
    /// [`Capability::judge`] with the index that the requirement names. What makes both unsure makes one of them unsure too.
    pub fn judge_by(&self, required: f64, which: Index) -> Judgement {
        let both = self.judge(required);
        let one = match which { Index::Smaller => return both, Index::Cpk => self.cpk, Index::Ppk => self.ppk };
        match (both, one) {
            (Judgement::Pass { .. } | Judgement::Fail { .. }, Some(index)) => {
                let margin = index - required;
                if margin >= 0. && self.outside == 0 { Judgement::Pass { index, margin } } else { Judgement::Fail { index, margin, outside: self.outside, count: self.count } }
            }
            (why, _) => why,
        }
    }

    /// The judgement in words. For one index alone they also give the one that was not judged.
    pub fn judged_words(&self, required: f64, which: Index) -> String {
        let j = self.judge_by(required, which);
        let (name, other, v) = match which { Index::Smaller => return j.words(required), Index::Cpk => ("Cpk", "Ppk", self.ppk), Index::Ppk => ("Ppk", "Cpk", self.cpk) };
        if let Judgement::Fail { index, outside, count, .. } = j && outside > 0 {
            return beyond_words(outside, count, name, index, required);
        }
        let (Judgement::Pass { index, margin } | Judgement::Fail { index, margin, .. }) = j else { return j.words(required) };
        let rest = v.map_or(String::new(), |v| format!(" {other} is {v:.2}{} and was not judged.", if v < required && margin >= 0. { format!(", below {required:.2},") } else { String::new() }));
        format!("{}. {name} is {index:.2}, {:.2} {} the {required:.2} asked for.{rest}", j.word(), margin.abs(), if margin >= 0. { "above" } else { "below" })
    }

    /// Is the process good enough: the smaller of Cpk and Ppk against `required` (1.33 is the usual). A value beyond a limit was
    /// seen, so nothing that makes the indices unsure and no good index comes before it. The study, the command, the window and the
    /// report all ask here.
    pub fn judge(&self, required: f64) -> Judgement {
        if self.outside > 0 {
            let index = self.cpk.zip(self.ppk).map_or(f64::NAN, |(a, b)| a.min(b));
            return Judgement::Fail { index, margin: index - required, outside: self.outside, count: self.count };
        }
        judge_rows(self.cpk, self.ppk, self.count, if self.excused.is_some() { (0, 0) } else { (self.left_out, self.no_subgroup) }, self.not_normal, required)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NIST/SEMATECH e-Handbook of Statistical Methods, 6.1.6 "What is Process Capability?": USL 20, LSL 8, mean 16,
    /// σ 2 give Cp 1.0 and Cpk 0.6667. https://www.itl.nist.gov/div898/handbook/pmc/section1/pmc16.htm
    #[test]
    fn the_numbers_of_nist() {
        let [cp, cpl, cpu, cpk, ..] = indices(16., 2., 2., Some(8.), Some(20.));
        assert_eq!(cp, Some(1.));
        assert!((cpk.unwrap() - 0.6667).abs() < 1e-4 && (cpu.unwrap() - 0.6667).abs() < 1e-4 && (cpl.unwrap() - 4. / 3.).abs() < 1e-12);
        // One limit gives one side.
        let [cp, cpl, cpu, cpk, ..] = indices(16., 2., 2., None, Some(20.));
        assert_eq!((cp, cpl), (None, None));
        assert_eq!(cpk, cpu);
    }

    #[test]
    fn one_index_alone_is_judged_only_when_it_is_named() {
        // Mean 10, one limit at 14: 4 / (3 x 0.8) = 1.67 within and 4 / (3 x 1.2) = 1.11 overall, against 1.33.
        let mut c = capability(&[1., 3., 2., 4., 3.], None, Some(0.), Some(6.)).unwrap();
        (c.cpk, c.ppk, c.count, c.not_normal, c.left_out) = (Some(4. / 2.4), Some(4. / 3.6), 40, false, 0);
        assert_eq!(c.judge_by(1.33, Index::Smaller), c.judge(1.33));
        assert_eq!((c.judge(1.33).word(), c.judge_by(1.33, Index::Ppk).word(), c.judge_by(1.33, Index::Cpk).word()), ("FAIL", "FAIL", "PASS"));
        assert_eq!(c.judged_words(1.33, Index::Ppk), "FAIL. Ppk is 1.11, 0.22 below the 1.33 asked for. Cpk is 1.67 and was not judged.");
        assert_eq!(c.judged_words(1.33, Index::Cpk), "PASS. Cpk is 1.67, 0.34 above the 1.33 asked for. Ppk is 1.11, below 1.33, and was not judged.");
        // Too few values are not judged by one index either.
        c.count = ENOUGH - 1;
        for which in [Index::Smaller, Index::Cpk, Index::Ppk] {
            assert_eq!(c.judge_by(1.33, which).word(), "Not checked");
            assert!(c.judged_words(1.33, which).starts_with("Not checked: 29 values"));
        }
        assert_eq!((Index::named("Ppk"), Index::named("cpk"), Index::named("smaller"), Index::named("Cp"), Index::named("")), (Some(Index::Ppk), Some(Index::Cpk), Some(Index::Smaller), None, None));
    }

    #[test]
    fn single_readings_use_the_moving_range() {
        // Moving ranges 2, 1, 2, 1: their mean 1.5 over d2 = 1.128.
        let c = capability(&[1., 3., 2., 4., 3., f64::NAN], None, Some(0.), Some(6.)).unwrap();
        assert_eq!((c.count, c.method), (5, Method::MovingRange));
        assert!((c.within - 1.5 / 1.128).abs() < 1e-12);
        assert!((c.cp.unwrap() - 6. / (6. * 1.5 / 1.128)).abs() < 1e-12);
        assert!((c.overall - 1.140_175_425_099_138).abs() < 1e-12, "the sample standard deviation of 1, 3, 2, 4, 3");
        assert!(c.notes.iter().any(|n| n.contains("1 of 6 rows were left out")), "{:?}", c.notes);
        assert!(c.notes[0].contains("moving range"));
    }

    /// 1, 3, nothing, 9, 10: the moving ranges are 2 and 1. The step from 3 to 9 goes over a row without a value and is none.
    #[test]
    fn no_moving_range_goes_over_a_gap() {
        let c = capability(&[1., 3., f64::NAN, 9., 10.], None, Some(0.), Some(20.)).unwrap();
        assert!((c.within - 1.5 / 1.128).abs() < 1e-12, "{}", c.within);
        assert!(c.notes.iter().any(|n| n.contains("2 moving ranges")), "{:?}", c.notes);
        assert!(capability(&[1., f64::NAN, 3., f64::NAN], None, Some(0.), None).unwrap_err().contains("follow each other"));
    }

    #[test]
    fn subgroups_use_the_pooled_deviation_with_c4() {
        // Two subgroups of three: 1, 2, 3 and 4, 6, 8. Sum of squares 2 + 8 = 10 over 4 degrees of freedom.
        let v = [1., 2., 3., 4., 6., 8.];
        let g = [1, 1, 1, 2, 2, 2];
        let c = capability(&v, Some(&g), Some(0.), Some(10.)).unwrap();
        // c4(5) = Γ(5/2) / Γ(2) · √(2/4) = 0.9399856030.
        assert!((c4(5.) - 0.939_985_602_99).abs() < 1e-9, "{}", c4(5.));
        assert!((c.within - (10f64 / 4.).sqrt() / c4(5.)).abs() < 1e-12);
        assert_eq!(c.method, Method::PooledSd);
        assert!(capability(&[1., 2.], Some(&[1, 2]), Some(0.), None).unwrap_err().contains("one value"));
    }

    /// Two subgroups, 1 2 3 and 4 6 8 10: ranges 2 and 6. R-bar with weights (d2/d3)^2 of 1.693/0.888 and 2.059/0.880, and S-bar with
    /// c4(3) = 0.886227 and c4(4) = 0.921318. Worked out with python3: 2.22265 and 2.14189.
    #[test]
    fn subgroups_of_two_sizes_count_by_what_they_tell() {
        let (v, g) = ([1., 2., 3., 4., 6., 8., 10.], [1, 1, 1, 2, 2, 2, 2]);
        let of = |how| spread_with(&v, Some(&g), "x", how).unwrap().within;
        assert!((of(Within::RangeBar) - 2.22265).abs() < 1e-4 && (of(Within::SdBar) - 2.14189).abs() < 1e-4, "{} {}", of(Within::RangeBar), of(Within::SdBar));
        assert!(spread_with(&v, None, "x", Within::RangeBar).unwrap_err().contains("need subgroups"));
        let big: Vec<f64> = (0..22).map(|i| f64::from(i % 5)).collect();
        let two: Vec<u32> = (0..22).map(|i| 1 + i / 11).collect();
        assert!(spread_with(&big, Some(&two), "x", Within::RangeBar).unwrap_err().contains("11 values"));
        assert!(spread_with(&big, Some(&two), "x", Within::SdBar).is_ok());
        assert!(Within::named("median").is_err() && Within::named("RBAR") == Ok(Within::RangeBar));
    }

    #[test]
    fn what_cannot_be_said_is_refused_or_told() {
        assert!(capability(&[1., 2., 3.], None, None, None).is_err());
        assert!(capability(&[1., 2., 3.], None, Some(5.), Some(1.)).is_err());
        assert!(capability(&[1.], None, Some(0.), None).is_err());
        // Values that are far from normal: a doubt, not silence.
        let skewed: Vec<f64> = (1..200).map(|i| (f64::from(i) / 20.).exp()).collect();
        let c = capability(&skewed, None, None, Some(1e5)).unwrap();
        assert!(c.notes.iter().any(|n| n.contains("clearly not normal")), "{:?}", c.notes);
        assert!(c.notes.iter().any(|n| n.contains("Only an upper limit")), "{:?}", c.notes);
        assert!(c.cp.is_none() && c.cpk.is_some());
        // Normal-looking values have no such doubt.
        let even: Vec<f64> = (0..200).map(|i| 10. + (f64::from(i) * 2.399).sin() + (f64::from(i) * 0.917).cos()).collect();
        assert!(!capability(&even, None, Some(0.), Some(20.)).unwrap().notes.iter().any(|n| n.contains("normal")));
    }

    /// 30 values, 9 10 11 ten times: mean 10, sum of squares 20, so s = sqrt(20/29) = 0.830455. Moving ranges 1 1 2 repeat,
    /// 29 of them sum to 38, so the mean is 38/29 and the spread within is that over 1.128 = 1.161654.
    fn nines() -> Vec<f64> {
        (0..30).map(|i| 9. + f64::from(i % 3)).collect()
    }

    #[test]
    fn a_good_process_passes_with_its_margin() {
        // Limits 4 and 16: Cpk = 6 / (3 · 1.161654) = 1.7216, Ppk = 6 / (3 · 0.830455) = 2.4083.
        let c = capability(&nines(), None, Some(4.), Some(16.)).unwrap();
        assert!((c.cpk.unwrap() - 1.7216).abs() < 1e-3 && (c.ppk.unwrap() - 2.4083).abs() < 1e-3, "{c:?}");
        match c.judge(REQUIRED) {
            Judgement::Pass { index, margin } => assert!((index - 1.7216).abs() < 1e-3 && (margin - 0.3916).abs() < 1e-3),
            j => panic!("{j:?}"),
        }
    }

    #[test]
    fn a_poor_process_fails_with_its_margin() {
        // Limits 7 and 13: Cpk = 3 / (3 · 1.161654) = 0.8608, Ppk = 1.2041.
        let c = capability(&nines(), None, Some(7.), Some(13.)).unwrap();
        match c.judge(REQUIRED) {
            Judgement::Fail { index, margin, .. } => assert!((index - 0.8608).abs() < 1e-3 && (margin + 0.4692).abs() < 1e-3, "{index} {margin}"),
            j => panic!("{j:?}"),
        }
        assert!(c.judge(REQUIRED).words(REQUIRED).starts_with("FAIL. The smaller of Cpk and Ppk is 0.86, 0.47 below the 1.33"));
        // One limit gives a judgement on that side.
        let one = capability(&nines(), None, None, Some(13.)).unwrap();
        assert_eq!(one.judge(REQUIRED).word(), "FAIL");
    }

    /// 9, 10 and 11 thirteen times and one 14.5 against 0 and 14: Cpk = (14 - 10.1125) / (3 x 1.21613) = 1.07, above a requirement
    /// of 0.1. The value of 14.5 is a bad part all the same.
    #[test]
    fn a_value_beyond_a_limit_fails_whatever_the_index_is() {
        let mut v: Vec<f64> = (0..39).map(|i| 9. + f64::from(i % 3)).collect();
        v.push(14.5);
        let mut c = capability(&v, None, Some(0.), Some(14.)).unwrap();
        assert_eq!((c.outside, c.count), (1, 40));
        for unsure in [false, true] {
            // Also where the indices are held to be unsure.
            c.not_normal = unsure;
            assert_eq!(c.judge(0.1).word(), "FAIL");
            assert!(c.judge(0.1).words(0.1).starts_with("FAIL. 1 of 40 values is beyond the limits. The smaller of Cpk and Ppk is "), "{}", c.judge(0.1).words(0.1));
            for (which, name) in [(Index::Cpk, "Cpk is "), (Index::Ppk, "Ppk is ")] {
                assert_eq!(c.judge_by(0.1, which).word(), "FAIL");
                let said = c.judged_words(0.1, which);
                assert!(said.starts_with(&format!("FAIL. 1 of 40 values is beyond the limits. {name}")) && said.ends_with("and 0.10 is asked for."), "{said}");
            }
        }
        // Without a spread there is no index, and the values are beyond the limit all the same.
        let flat = capability(&[5.; 40], None, None, Some(4.)).unwrap();
        assert_eq!(flat.judge(1.33).words(1.33), "FAIL. 40 of 40 values are beyond the limits.");
        // A value on a limit is inside.
        let on = capability(&nines(), None, Some(9.), Some(11.)).unwrap();
        assert_eq!(on.outside, 0);
    }

    /// NIST StRD NumAcc4: 1001 values of 10000000.2 and 10000000.2 plus or minus 0.1; certified mean 10000000.2 and
    /// standard deviation 0.1. With limits 0.6 either side Ppk = 0.6 / (3 · 0.1) = 2 (to the digits the file has).
    #[test]
    fn the_certified_spread_of_numacc4_gives_ppk_2_and_no_verdict() {
        let mut v = vec![10_000_000.2];
        for _ in 0..500 {
            v.extend([10_000_000.1, 10_000_000.3]);
        }
        let c = capability(&v, None, Some(10_000_000.2 - 0.6), Some(10_000_000.2 + 0.6)).unwrap();
        assert!((c.mean - 10_000_000.2).abs() < 1e-6 && (c.overall - 0.1).abs() < 1e-6, "{} {}", c.mean, c.overall);
        assert!((c.ppk.unwrap() - 2.).abs() < 1e-4 && (c.pp.unwrap() - 2.).abs() < 1e-4, "{:?}", c.ppk);
        // The file is three values in two lumps, which Jarque-Bera calls clearly not normal: the indices stand, and
        // nothing is called good or bad.
        assert!(matches!(c.judge(REQUIRED), Judgement::NotChecked(w) if w.contains("not normal")), "{:?}", c.judge(REQUIRED));
    }

    /// NIST e-Handbook 6.1.6: Cpk 0.6667 is far under 1.33, and with enough values it fails by 0.6633.
    #[test]
    fn the_nist_example_fails_against_1_33() {
        let [_, _, _, cpk, ..] = indices(16., 2., 2., Some(8.), Some(20.));
        match judge_numbers(cpk, cpk, 100, 0, false, REQUIRED) {
            Judgement::Fail { margin, .. } => assert!((margin + 0.6633).abs() < 1e-4, "{margin}"),
            j => panic!("{j:?}"),
        }
    }

    #[test]
    fn the_edge_is_a_pass_and_just_under_it_a_fail() {
        assert_eq!(judge_numbers(Some(1.33), Some(1.5), 30, 0, false, 1.33).word(), "PASS", "equal to the requirement holds");
        assert_eq!(judge_numbers(Some(1.5), Some(1.3299), 30, 0, false, 1.33).word(), "FAIL", "Ppk is the smaller");
        assert_eq!(judge_numbers(Some(-0.2), Some(-0.1), 30, 0, false, 1.33).word(), "FAIL", "a mean outside the limits fails");
    }

    #[test]
    fn what_makes_it_unsure_is_never_a_pass_or_a_fail() {
        let good = (Some(3.), Some(3.));
        // Too few values: 27 of the pattern, even though the indices say fail and pass.
        let few: Vec<f64> = nines().into_iter().take(27).collect();
        let c = capability(&few, None, Some(4.), Some(16.)).unwrap();
        assert!(matches!(c.judge(REQUIRED), Judgement::NotChecked(w) if w.contains("27 values")));
        assert_eq!(capability(&few, None, Some(7.), Some(13.)).unwrap().judge(REQUIRED).word(), "Not checked");
        // A row that is not a number.
        let mut v = nines();
        v.push(f64::NAN);
        let c = capability(&v, None, Some(4.), Some(16.)).unwrap();
        assert!(matches!(c.judge(REQUIRED), Judgement::NotChecked(w) if w.contains("1 row was not a number")), "{:?}", c.judge(REQUIRED));
        // Not normal.
        let skewed: Vec<f64> = (1..200).map(|i| (f64::from(i) / 20.).exp()).collect();
        assert_eq!(capability(&skewed, None, Some(0.), Some(1e9)).unwrap().judge(REQUIRED).word(), "Not checked");
        // No spread, and no index.
        let flat = capability(&[5.; 40], None, Some(0.), Some(10.)).unwrap();
        assert_eq!(flat.judge(REQUIRED).word(), "Not checked");
        assert_eq!(judge_numbers(good.0, None, 99, 0, false, REQUIRED).word(), "Not checked");
        assert_eq!(judge_numbers(Some(f64::NAN), good.1, 99, 0, false, REQUIRED).word(), "Not checked");
        assert!(Judgement::NotChecked("x".into()).words(1.33).contains("nothing is called good or bad"));
    }
}
