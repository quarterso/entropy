//! Points beyond 3 sigma that a named person lets stay. A large study of a good process often has one by chance alone, and the chart
//! cannot show whether it is chance. So the person who looked at the part says what was checked, and that name and reason are in the
//! first line of the answer. Nothing passes on its own for it.
//!
//! The reason is refused when the chart shows more than chance explains. Each check is set so that chance trips it in about 1 good study
//! in 20. The mean has two checks, so chance trips one of them in up to 1 in 10:
//! - a point, or with subgroups also a single reading, that is too far out ([`farthest`]),
//! - too many points beyond 3 sigma ([`too_many`]),
//! - a mean that moves: von Neumann's successive differences for single readings, an F test between and within the subgroups, and for
//!   both an F test over equal stretches of the study in file order,
//! - a spread that changes: Bartlett's test over the same stretches.

use crate::capstudy::{ENOUGH_POINTS, RANGES_BEYOND, false_alarms};
use crate::control::{Control, Hit, Kind, MOST};
use crate::dist::{chi2_upper, norm_cdf, norm_q};
use crate::groups::{f_luck, ln_gamma, p_value};
use crate::sheet::short;

/// How often chance alone may trip a check.
const LUCK: f64 = 0.05;

/// What is missing when a reason for points that stay cannot be used.
pub const NEEDS: &str = "--points-stay needs --because with a few words on what was checked, and --who with the name of the person who looked";

/// A reason was given, and no point is beyond 3 sigma.
pub const UNUSED: &str = "no point is beyond 3 sigma, so the reason for points that stay was not used.";

/// What a named person wrote about points beyond 3 sigma.
#[derive(Debug, Clone, PartialEq)]
pub struct Signed {
    /// The rows or subgroups that the person looked at: "2" or "row 2".
    pub points: Vec<String>,
    /// The values of those points, as [`values`] gives them. The window keeps them, so that a new file with the same row out needs a new
    /// reason. Empty: not compared.
    pub values: Vec<String>,
    pub reason: String,
    pub who: String,
    /// The day on which the reason was given.
    pub date: String,
}

impl Signed {
    /// A reason of a few words and a name, or what is missing.
    pub fn new(points: Vec<String>, reason: &str, who: &str, date: String) -> Result<Signed, String> {
        // Both are in one line of the answer.
        let line = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let reason = crate::leftout::reason(reason).map_err(|_| NEEDS.to_string())?;
        let who = line(who);
        if who.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            return Err(NEEDS.into());
        }
        if points.is_empty() {
            return Err("--points-stay needs the rows or subgroups that were looked at, such as --points-stay \"2, 41\"".into());
        }
        Ok(Signed { points, values: vec![], reason: line(&reason).trim_end_matches(['.', ' ']).to_string(), who, date })
    }

    /// Whether these are exactly the points beyond 3 sigma: none missing and none more.
    fn same_points(&self, c: &Control) -> bool {
        let names = names(c);
        let is = |typed: &String, name: &String| typed == name || plain(c.kind, typed) == *name;
        let each = self.points.iter().all(|t| names.iter().any(|n| is(t, n))) && names.iter().all(|n| self.points.iter().any(|t| is(t, n)));
        // The name of a subgroup can have a comma in it, and the command line splits at commas.
        let flat = |all: &[String]| {
            let mut v: Vec<String> = all.iter().flat_map(|x| x.split(',')).map(|x| x.trim().to_string()).collect();
            v.sort();
            v.dedup();
            v
        };
        each || (names.iter().any(|n| n.contains(',')) && flat(&self.points) == flat(&names))
    }

    /// Why this reason is not for the points of the chart. None when it is.
    fn other(&self, c: &Control) -> Option<String> {
        let one = names(c).len() == 1;
        if !self.same_points(c) {
            let foreign = |t: &String| t.starts_with("row ") || t.starts_with("subgroup ");
            let plain: Vec<String> = self.points.iter().map(|t| plain(c.kind, t)).collect();
            let given = if plain.iter().any(foreign) { list(&self.points) } else { noun(c.kind, &plain) };
            return Some(format!("the reason was given for {given}, and the {} beyond 3 sigma {} {}. Look at {}", if one { "point" } else { "points" }, if one { "is" } else { "are" }, named(c), if one { "it and name it" } else { "each of them and name them all" }));
        }
        (!self.values.is_empty() && self.values != values(c)).then(|| format!("the reason was given for {} with a different value. Look at {} again and give the reason again", named(c), if one { "it" } else { "them" }))
    }
}

/// What the points beyond 3 sigma mean for the answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Marked {
    /// There are none.
    None,
    /// The chart shows more than chance explains, and no reason changes that. Why.
    Refused(String),
    /// Nobody has said why they stay.
    Open,
    /// The reason that was given is for different points. Why.
    Other(String),
    /// A named person said why they stay.
    Stay,
}

/// What the points beyond 3 sigma of this chart mean, with what a person wrote about them.
pub fn marked(c: &Control, signed: Option<&Signed>) -> Marked {
    if hits(c).is_empty() {
        return Marked::None;
    }
    if let Some(why) = refused(c) {
        return Marked::Refused(why);
    }
    match signed.map(|s| s.other(c)) {
        None => Marked::Open,
        Some(Some(why)) => Marked::Other(why),
        Some(None) => Marked::Stay,
    }
}

/// The marks beyond 3 sigma on the chart of the values, and with subgroups on the chart of the ranges.
pub(crate) fn hits(c: &Control) -> Vec<&Hit> {
    c.hits.iter().filter(|h| h.rules.contains(&1) && (h.panel == 0 || c.kind == Kind::Subgroups)).collect()
}

/// The points that have such a mark, each of them once.
fn out(c: &Control) -> Vec<usize> {
    let mut all: Vec<usize> = hits(c).iter().map(|h| h.point).collect();
    all.dedup();
    all
}

/// How far a mark is from the centre line, in the sigmas of its chart.
fn away(c: &Control, h: &Hit) -> f64 {
    let p = &c.panels[h.panel];
    ((p.y[h.point] - p.center[h.point]) / (p.ucl[h.point] - p.center[h.point]) * 3.).abs()
}

/// Two numbers with as many digits as show which one is larger, two or more.
fn apart(v: f64, limit: f64) -> (String, String) {
    (2..8usize).map(|d| (format!("{v:.d$}"), format!("{limit:.d$}"))).find(|x| x.0 != x.1).unwrap_or_else(|| (short(v), short(limit)))
}

// ---------- the names of the points

/// "2" for "row 2", and "B" for "subgroup B". A name of the wrong kind stays whole.
fn plain(kind: Kind, text: &str) -> String {
    let t = text.trim();
    let before = if kind == Kind::Individuals { ["rows ", "row "] } else { ["subgroups ", "subgroup "] };
    before.iter().find_map(|b| t.strip_prefix(*b)).unwrap_or(t).trim().to_string()
}

/// "2", "2 and 41", "2, 41 and 60"
fn list(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn noun(kind: Kind, all: &[String]) -> String {
    format!("{}{} {}", if kind == Kind::Individuals { "row" } else { "subgroup" }, if all.len() == 1 { "" } else { "s" }, list(all))
}

/// The points beyond 3 sigma as a person names them: "2" for row 2.
pub fn names(c: &Control) -> Vec<String> {
    out(c).into_iter().map(|i| plain(c.kind, &c.points[i].label)).collect()
}

/// The same points as they are kept in the window: "row 2".
pub fn labels(c: &Control) -> Vec<String> {
    out(c).into_iter().map(|i| c.points[i].label.clone()).collect()
}

/// The values of those points: the reading, or the mean and the range of a subgroup.
pub fn values(c: &Control) -> Vec<String> {
    out(c).into_iter().map(|i| {
        let range = c.panels.get(1).filter(|_| c.kind == Kind::Subgroups).map(|p| format!(", range {}", short(p.y[i]))).unwrap_or_default();
        format!("{}{range}", short(c.panels[0].y[i]))
    }).collect()
}

/// "rows 2 and 41"
pub fn named(c: &Control) -> String {
    noun(c.kind, &names(c))
}

/// "row 2 (3.25 sigma), row 41 (3.10 sigma)", and of many the first three.
fn distances(c: &Control) -> String {
    let (all, marks) = (out(c), hits(c));
    let one = |i: &usize| {
        let far: Vec<String> = marks.iter().filter(|h| h.point == *i).map(|h| format!("{}{} sigma", if h.panel == 0 { "" } else { "range " }, apart(away(c, h), 3.).0)).collect();
        format!("{} ({})", c.points[*i].label, far.join(", "))
    };
    let more = if all.len() > 3 { format!(" and {} more", all.len() - 3) } else { String::new() };
    format!("{}{more}", all.iter().take(3).map(one).collect::<Vec<_>>().join(", "))
}

/// "1 of 100 points is beyond 3 sigma"
fn count(c: &Control) -> String {
    let k = out(c).len();
    format!("{k} of {} points {} beyond 3 sigma", c.points.len(), if k == 1 { "is" } else { "are" })
}

/// One mark beyond 3 sigma: which point, on which chart, and how far out.
#[derive(Debug, Clone, PartialEq)]
pub struct Far {
    pub point: String,
    pub row: usize,
    pub chart: &'static str,
    pub value: f64,
    pub sigma: f64,
}

impl Far {
    /// "3.25 sigma", with more digits where two would say 3.00.
    pub fn distance(&self) -> String {
        format!("{} sigma", apart(self.sigma, 3.).0)
    }
}

/// All of them. `raw` is the chart of the values themselves, where `c` has their normal scores.
pub fn far(c: &Control, raw: &Control) -> Vec<Far> {
    hits(c).into_iter().map(|h| {
        let p = &c.points[h.point];
        let value = raw.points.iter().position(|x| x.label == p.label).and_then(|i| raw.panels.get(h.panel).map(|x| x.y[i])).unwrap_or(c.panels[h.panel].y[h.point]);
        Far { point: p.label.clone(), row: p.row, chart: c.panels[h.panel].name, value, sigma: away(c, h) }
    }).collect()
}

// ---------- the sentences

/// Why there is no PASS while nobody has signed.
pub fn open_words(c: &Control) -> String {
    format!("{}, and nobody has said why {}: {}", count(c), if out(c).len() == 1 { "it stays" } else { "they stay" }, distances(c))
}

/// The note of `entropy capability` for the same case.
pub fn open_note(c: &Control) -> String {
    format!("{}: {}. There is no PASS then, here or in the study (entropy study), until a named person says why {}.", count(c), named(c), if out(c).len() == 1 { "it stays" } else { "they stay" })
}

/// The end of a PASS over points that stay.
pub fn stay_words(c: &Control, s: &Signed) -> String {
    let one = out(c).len() == 1;
    format!("{} and {}: {}. {} looked at {}: {}.", count(c), if one { "stays" } else { "stay" }, named(c), s.who, if one { "it" } else { "them" }, s.reason)
}

/// The other marks on the chart, also a run that ends in a point beyond 3 sigma. The run rules hold nothing back, and they are not left
/// unsaid.
fn others(c: &Control) -> Option<String> {
    let n = c.hits.iter().filter(|h| h.rules != [1] || !(h.panel == 0 || c.kind == Kind::Subgroups)).count();
    (n > 0).then(|| format!("The tests for too many points, a mean that moves and a spread that changes show no more than chance. {n} other {} listed and {} not hold back a PASS.", if n == 1 { "sign is" } else { "signs are" }, if n == 1 { "does" } else { "do" }))
}

/// The answer to "is the process stable?" while nobody has signed: how often chance does this, and what to do.
pub fn open_line(c: &Control) -> String {
    let one = out(c).len() == 1;
    let ranges = if c.kind == Kind::Subgroups { ", and a range more often" } else { "" };
    let these = match (c.kind, one) { (Kind::Individuals, true) => "this row", (Kind::Individuals, false) => "these rows", (Kind::Subgroups, true) => "this subgroup", (Kind::Subgroups, false) => "these subgroups" };
    let rest = others(c).unwrap_or_else(|| "Nothing else on the chart speaks against a stable process.".into());
    format!(
        "Stable: not shown. {}: {}. By chance alone about 1 point in 370 of a stable process is there{ranges}, so up to about {:.0} % of the studies of a stable process with as many points have one. {rest} Look at the part, the gauge and the log for {these}. If you find a cause, remove it and measure again. If you find none, write what you checked and your name (--points-stay \"{}\" --because REASON --who NAME, or the box Points beyond 3 sigma).",
        count(c), named(c), 100. * false_alarms(c), names(c).join(", ")
    )
}

/// The same answer over points that stay.
pub fn stay_line(c: &Control, s: &Signed) -> String {
    let rest = others(c).unwrap_or_else(|| "The chart shows no other sign beyond chance.".into());
    format!("Stable: accepted by {}, not shown by the chart alone. {}: {}. Reason: {}. {rest} That is no proof that there is none.", s.who, count(c), distances(c), s.reason)
}

// ---------- the checks

/// The points of the charts that can be beyond 3 sigma: how often chance puts one there, and how many there are.
fn chances(c: &Control) -> Vec<(f64, usize)> {
    let mut all = vec![(2. * norm_cdf(-3.), c.points.len())];
    if c.kind == Kind::Subgroups && c.panels.len() > 1 {
        all.extend((2..=MOST).map(|k| (RANGES_BEYOND[k - 2], c.size.iter().filter(|n| **n == k).count())).filter(|x| x.1 > 0));
    }
    all
}

/// The distance in sigma that the farthest of `n` normal values passes in only 1 study in 20. Never under 3.
pub fn farthest(n: usize) -> f64 {
    let each = 1. - (1. - LUCK).powf(1. / n as f64);
    norm_q(1. - each / 2.).max(3.)
}

/// How often 0, 1, 2 ... up to `top` of `n` points are beyond, each by the chance `p`.
fn binomial(n: usize, p: f64, top: usize) -> Vec<f64> {
    let all = n as f64;
    (0..=top.min(n)).map(|j| {
        let j = j as f64;
        (ln_gamma(all + 1.) - ln_gamma(j + 1.) - ln_gamma(all - j + 1.) + j * p.ln() + (all - j) * (-p).ln_1p()).exp()
    }).collect()
}

/// The fewest marks beyond 3 sigma that chance reaches in less than 1 study in 20.
pub fn too_many(c: &Control) -> usize {
    let all = chances(c);
    let mean: f64 = all.iter().map(|(p, n)| p * *n as f64).sum();
    // Far above the count that is looked for.
    let top = (mean + 5. * mean.sqrt()) as usize + 10;
    let mut each = vec![1.];
    for (p, n) in all {
        let more = binomial(n, p, top);
        let mut both = vec![0.; (each.len() + more.len() - 1).min(top + 1)];
        for (i, a) in each.iter().enumerate() {
            for (j, b) in more.iter().enumerate().take(both.len().saturating_sub(i)) {
                both[i + j] += a * b;
            }
        }
        each = both;
    }
    let mut left = 1.;
    for (k, p) in each.iter().enumerate() {
        if k > 0 && left < LUCK {
            return k;
        }
        left -= p;
    }
    each.len()
}

/// How many values there are, their mean and their sum of squares. Equal values have no spread, also where their sum is rounded.
fn squares(v: &[f64]) -> (f64, f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    (n, mean, if v.iter().all(|x| *x == v[0]) { 0. } else { v.iter().map(|x| (x - mean).powi(2)).sum() })
}

/// How often chance moves the means of these groups as far apart: the F test.
fn means_luck(groups: &[(f64, f64, f64)]) -> f64 {
    let (n, k) = (groups.iter().map(|g| g.0).sum::<f64>(), groups.len() as f64);
    let mean = groups.iter().map(|g| g.0 * g.1).sum::<f64>() / n;
    let between = groups.iter().map(|g| g.0 * (g.1 - mean).powi(2)).sum::<f64>();
    let within = groups.iter().map(|g| g.2).sum::<f64>();
    if within > 0. { f_luck(between / (k - 1.) / (within / (n - k)), k - 1., n - k) } else { 0. }
}

/// How often chance makes the spreads of these groups differ as much: Bartlett's test. None when a group has no spread.
fn spreads_luck(groups: &[(f64, f64, f64)]) -> Option<f64> {
    if groups.iter().any(|g| g.0 < 2. || g.2 <= 0.) {
        return None;
    }
    let (n, k) = (groups.iter().map(|g| g.0).sum::<f64>(), groups.len() as f64);
    let within = groups.iter().map(|g| g.2).sum::<f64>();
    let x = (n - k) * (within / (n - k)).ln() - groups.iter().map(|g| (g.0 - 1.) * (g.2 / (g.0 - 1.)).ln()).sum::<f64>();
    let by = 1. + (groups.iter().map(|g| 1. / (g.0 - 1.)).sum::<f64>() - 1. / (n - k)) / (3. * (k - 1.));
    Some(chi2_upper((x / by).max(0.), k - 1.))
}

/// The study in equal stretches, in the order of the file: 10, or 5 with fewer than 50 points.
fn stretches(c: &Control) -> Vec<(f64, f64, f64)> {
    let (m, k) = (c.points.len(), if c.points.len() < 50 { 5 } else { 10 });
    (0..k).map(|i| {
        let at = i * m / k..(i + 1) * m / k;
        if c.kind == Kind::Individuals { squares(&c.panels[0].y[at]) } else { squares(&c.inside[at].concat()) }
    }).collect()
}

/// How often chance makes neighbours as alike as this: von Neumann's ratio of the successive differences to the spread. A difference
/// over a row without a value is none, as for the moving range.
fn neighbours_luck(c: &Control) -> f64 {
    let (n, _, all) = squares(&c.panels[0].y);
    let (many, near) = c.panels[1].y.iter().filter(|r| r.is_finite()).fold((0., 0.), |(k, s), r| (k + 1., s + r * r));
    let t = (1. - near * (n - 1.) / many / all / 2.) * ((n * n - 1.) / (n - 2.)).sqrt() * (many / (n - 1.)).sqrt();
    norm_cdf(-t)
}

/// Why no reason is accepted for the points beyond 3 sigma: the chart shows more than chance explains, or too little to check it. None
/// when a named person can say why they stay.
pub fn refused(c: &Control) -> Option<String> {
    let marks = hits(c);
    let n: usize = chances(c).iter().map(|x| x.1).sum();
    let largest = |a: &(f64, usize), b: &(f64, usize)| a.0.total_cmp(&b.0);
    // 1. Too far.
    if let Some((z, i)) = marks.iter().filter(|h| h.panel == 0).map(|h| (away(c, h), h.point)).max_by(largest).filter(|x| x.0 > farthest(n)) {
        let (z, limit) = apart(z, farthest(n));
        let label = &c.points[i].label;
        return Some(if c.kind == Kind::Individuals {
            format!("{}{} is {z} sigma from the mean, and with {n} points chance goes beyond {limit} in only 1 study in 20", label[..1].to_uppercase(), &label[1..])
        } else {
            format!("The mean of {label} is {z} sigma from the mean of all values, and with {n} means and ranges chance goes beyond {limit} in only 1 study in 20")
        });
    }
    let (values, center) = (c.inside.iter().map(Vec::len).sum::<usize>(), c.panels[0].center[0]);
    let readings = c.inside.iter().enumerate().flat_map(|(i, v)| v.iter().map(move |x| ((x - center).abs() / c.sigma, i)));
    if let Some((z, i)) = readings.max_by(largest).filter(|x| x.0 > farthest(values)) {
        let (z, limit) = apart(z, farthest(values));
        return Some(format!("A reading in {} is {z} sigma from the mean, and with {values} readings chance goes beyond {limit} in only 1 study in 20", c.points[i].label));
    }
    // 2. Too many.
    let many = too_many(c);
    if marks.len() >= many {
        let what = if c.kind == Kind::Individuals { format!("{} of {n} points", marks.len()) } else { format!("{} of {n} means and ranges", marks.len()) };
        return Some(format!("{what} {} beyond 3 sigma, and chance gives {many} or more in less than 1 study in 20", if marks.len() == 1 { "is" } else { "are" }));
    }
    // Without these two the rest cannot be checked.
    if c.kind == Kind::Subgroups && c.panels.len() < 2 {
        return Some(format!("The subgroups have more than {MOST} values, so there is no chart of their ranges, and no reason is accepted for a point that stays"));
    }
    if c.points.len() < ENOUGH_POINTS {
        return Some(format!("The control chart has {} points, and with fewer than {ENOUGH_POINTS} no reason is accepted for a point that stays", c.points.len()));
    }
    // 3. The mean moves.
    let parts = stretches(c);
    let first = if c.kind == Kind::Individuals { neighbours_luck(c) } else { means_luck(&c.inside.iter().map(|v| squares(v)).collect::<Vec<_>>()) };
    let p = first.min(means_luck(&parts));
    if p < LUCK {
        return Some(format!("The mean moves during the study ({})", p_value(p)));
    }
    // 4. The spread changes.
    match spreads_luck(&parts) {
        None => Some(format!("The spread changes during the study: in one of its {} equal stretches the values do not vary", parts.len())),
        Some(p) if p < LUCK => Some(format!("The spread changes during the study ({})", p_value(p))),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capstudy::beyond;
    use crate::control::control;

    fn signed(points: &[&str]) -> Signed {
        Signed::new(points.iter().map(|p| p.to_string()).collect(), "part and gauge checked again, same value", "A. Smith", "2026-12-25".into()).unwrap()
    }

    /// By python3 (statistics.NormalDist): z = norm_q(1 - a / 2) with a = 1 - 0.95^(1 / n) is 3.137, 3.283, 3.474, 3.758, 3.884 and 4.050.
    /// Of n points with 0.0027 each, 2, 2, 2, 3, 4 and 7 or more come in less than 1 study in 20. The last n with 2 is 125 or more:
    /// 1 - 0.9973^125 - 125 x 0.0027 x 0.9973^124 = 0.0454.
    #[test]
    fn the_limits_of_chance() {
        for (n, z, many) in [(30, 3.137, 2), (50, 3.283, 2), (100, 3.474, 2), (300, 3.758, 3), (500, 3.884, 4), (1000, 4.050, 7)] {
            let v: Vec<f64> = (0..n).map(|i| f64::from(i as u32 % 7)).collect();
            let c = control(&v, None, &[]).unwrap();
            assert!((farthest(n) - z).abs() < 1e-3, "{n}: {}", farthest(n));
            assert_eq!(too_many(&c), many, "{n}");
        }
        assert!(farthest(1) == 3., "never under 3");
        // 25 subgroups of 5: 50 means and ranges, 25 with 0.0027 and 25 with 0.00461. 2 or more come in 0.0146 of the studies.
        let v: Vec<f64> = (0..125).map(|i| f64::from(i as u32 % 7)).collect();
        let g: Vec<u32> = (0..125).map(|i| i / 5 + 1).collect();
        assert_eq!(too_many(&control(&v, Some(&g), &[]).unwrap()), 2);
        // A very long chart is counted too: 270 of 100,000 on average, with a deviation of 16.4.
        let v: Vec<f64> = (0..100_000).map(|i| f64::from(i % 7)).collect();
        assert_eq!(too_many(&control(&v, None, &[]).unwrap()), 298);
    }

    /// Without a reason there is a PASS only when no point is beyond 3 sigma, as before. 9, 10, 11 ten times has none. With 14.9 in row 15
    /// one is out: the mean is 10.13 and the average moving range 45.8 / 29, so 1.4000 is one sigma and the point is 3.407 of them out,
    /// beyond the 3.137 of 30 points.
    #[test]
    fn without_a_reason_only_a_chart_without_such_a_point_passes() {
        let mut v: Vec<f64> = (0..30).map(|i| f64::from(9 + i % 3)).collect();
        let c = control(&v, None, &[]).unwrap();
        assert!(beyond(&c).is_empty() && marked(&c, None) == Marked::None && marked(&c, Some(&signed(&["2"]))) == Marked::None);
        v[14] = 14.9;
        let c = control(&v, None, &[]).unwrap();
        assert_eq!(beyond(&c).len(), 1);
        assert!(matches!(marked(&c, None), Marked::Refused(_)) && matches!(marked(&c, Some(&signed(&["15"]))), Marked::Refused(_)));
    }

    #[test]
    fn a_reason_and_a_name_are_needed() {
        let of = |points: &[&str], reason: &str, who: &str| Signed::new(points.iter().map(|p| p.to_string()).collect(), reason, who, String::new());
        assert_eq!(of(&["2"], ".", "A. Smith"), Err(NEEDS.to_string()));
        assert_eq!(of(&["2"], "part checked", " . "), Err(NEEDS.to_string()));
        assert!(of(&[], "part checked", "A. Smith").unwrap_err().contains("--points-stay \"2, 41\""));
        // One line, and one dot at its end.
        let s = of(&["2"], " part\nchecked. ", " A.  Smith ").unwrap();
        assert_eq!((s.reason.as_str(), s.who.as_str()), ("part checked", "A. Smith"));
    }

    #[test]
    fn points_are_named_with_and_without_their_kind() {
        assert_eq!((plain(Kind::Individuals, " row 2"), plain(Kind::Individuals, "2"), plain(Kind::Individuals, "subgroup 2")), ("2".into(), "2".into(), "subgroup 2".into()));
        assert_eq!((plain(Kind::Subgroups, "subgroup B"), plain(Kind::Subgroups, "row 3")), ("B".into(), "row 3".into()));
        let all = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!((noun(Kind::Individuals, &all(&["2"])), noun(Kind::Individuals, &all(&["2", "41"])), noun(Kind::Subgroups, &all(&["A", "B", "C"]))), ("row 2".into(), "rows 2 and 41".into(), "subgroups A, B and C".into()));
        assert_eq!((apart(3.254, 3.).0, apart(3.0041, 3.).0), ("3.25".to_string(), "3.004".to_string()));
    }
}
