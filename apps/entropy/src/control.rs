//! Control charts with run rules (job 36): individuals and moving range for single readings, X-bar and range for
//! subgroups. The spread within is the one that `capability` works out (`capability::spread`): the average moving range
//! over d2 for single readings, the pooled standard deviation over c4 for subgroups. The limits are the centre line
//! plus and minus three of it, and for X-bar three over the root of the subgroup size.
//!
//! The run rules are the four of Western Electric (1956), on the chart of the values. Nelson's own list (1984) numbers them another
//! way: his 1, 5 and 6 are rules 1, 2 and 3 here, and his rule 2 wants 9 in a row where rule 4 here wants 8. On the chart
//! of the ranges only rule 1 is checked. Which rules were checked is part of the answer.

use crate::capability::{Method, Within, spread_with};
use crate::held::Limits;
use serde_json::{Value, json};

/// d2 and d3 for subgroups of 2 to 10: the mean and the standard deviation of the range of normal values, in units of σ.
pub(crate) const D2: [f64; 9] = [1.128, 1.693, 2.059, 2.326, 2.534, 2.704, 2.847, 2.970, 3.078];
pub(crate) const D3: [f64; 9] = [0.853, 0.888, 0.880, 0.864, 0.848, 0.833, 0.820, 0.808, 0.797];
/// The largest subgroup that gets a range chart (the NIST handbook: the range works well up to about 10).
pub const MOST: usize = 10;
/// The fewest single readings that a chart is passed from: rule 4 looks at eight in a row, so fewer can never break it.
pub const FEWEST: usize = 8;

pub const RULES: [(u8, &str); 4] = [
    (1, "beyond 3 sigma"),
    (2, "2 of 3 beyond 2 sigma on one side"),
    (3, "4 of 5 beyond 1 sigma on one side"),
    (4, "8 in a row on one side of the centre line"),
];

pub fn rule_words(n: u8) -> &'static str {
    RULES.iter().find(|r| r.0 == n).map_or("", |r| r.1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Single readings in time order.
    Individuals,
    /// Subgroups.
    Subgroups,
}

#[derive(Debug, Clone)]
pub struct Panel {
    pub name: &'static str,
    pub y: Vec<f64>,
    pub center: Vec<f64>,
    pub ucl: Vec<f64>,
    pub lcl: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct Point {
    /// "row 41" or "subgroup B".
    pub label: String,
    /// The first row of the point, counted from 1.
    pub row: usize,
}

/// A point that breaks rules, on a panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub panel: usize,
    pub point: usize,
    pub rules: Vec<u8>,
}

/// Limits that do not come from the points that they judge.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub limits: Limits,
    /// The first point that is judged. Those before it gave the limits.
    pub start: usize,
}

#[derive(Debug, Clone)]
pub struct Control {
    pub kind: Kind,
    pub panels: Vec<Panel>,
    pub points: Vec<Point>,
    /// In the order of the points. With limits that are held, only those of the points that are judged.
    pub hits: Vec<Hit>,
    pub sigma: f64,
    pub method: Method,
    pub notes: Vec<String>,
    /// The rows of the column that are on no point of the chart, and the rows there are.
    pub left: usize,
    /// Why those rows are left out, once a person said it, or that they are a few empty cells ([`crate::leftout::FEW`]).
    pub excused: Option<String>,
    pub rows: usize,
    /// The values in each subgroup, in the order of the points. Empty for single readings.
    pub size: Vec<usize>,
    /// The values of each subgroup, in the order of the points. Empty for single readings.
    pub inside: Vec<Vec<f64>>,
    /// None when the limits come from all the points of the chart.
    pub held: Option<Held>,
}

/// The rules that each point breaks, from its distance to the centre line in sigmas. A point is marked where a pattern
/// is completed, and only when that point itself is in the zone, so one pattern is not marked twice.
pub fn rules_at(z: &[f64]) -> Vec<Vec<u8>> {
    let mut out = vec![vec![]; z.len()];
    for i in 0..z.len() {
        let s = if z[i] > 0. { 1. } else { -1. };
        // At the start of the chart fewer points stand there: two of the first two beyond 2 sigma are two of three already.
        let beyond = |k: usize, by: f64| (0..k.min(i + 1)).filter(|j| z[i - j] * s > by).count();
        if z[i].abs() > 3. {
            out[i].push(1);
        }
        if z[i].abs() > 2. && beyond(3, 2.) >= 2 {
            out[i].push(2);
        }
        if z[i].abs() > 1. && beyond(5, 1.) >= 4 {
            out[i].push(3);
        }
        if beyond(8, 0.) == 8 {
            out[i].push(4);
        }
    }
    out
}

/// The control chart of `values`. `groups` and `words` are as in `capability`: the word number of each row, and the words.
pub fn control(values: &[f64], groups: Option<&[u32]>, words: &[String]) -> Result<Control, String> {
    control_with(values, groups, words, Within::Usual)
}

/// [`control`] with the way that the spread within subgroups is worked out.
pub fn control_with(values: &[f64], groups: Option<&[u32]>, words: &[String], how: Within) -> Result<Control, String> {
    let sp = spread_with(values, groups, "A control chart", how)?;
    let mut notes = sp.notes;
    if sp.within == 0. {
        notes.push("The values do not vary, so the limits sit on the centre line. Measure with more digits.".into());
    }
    Ok(build(&sp.kept, groups.is_some(), words, (sp.mean, sp.within, sp.method), notes, values.len()))
}

/// The control chart of `values` against `limits` that come from elsewhere: from the values before the place `start` (counted from
/// 0), or from another file with `start` at 0. The points before it are drawn and not judged. The run rules go on over the place, so
/// that a run which began before it is seen.
pub fn control_against(values: &[f64], groups: Option<&[u32]>, words: &[String], limits: Limits, start: usize) -> Result<Control, String> {
    let group = |i: usize| groups.map_or(0, |g| g.get(i).copied().unwrap_or(0));
    let kept: Vec<(f64, u32, usize)> = values.iter().enumerate().filter(|(i, v)| v.is_finite() && (groups.is_none() || group(*i) > 0)).map(|(i, v)| (*v, group(i), i)).collect();
    if kept.is_empty() {
        return Err("no row has a value, so there is nothing to judge".into());
    }
    // A subgroup on both sides would be judged by limits that it helped to make.
    let before: std::collections::HashSet<u32> = kept.iter().filter(|x| x.2 < start).map(|x| x.1).collect();
    if groups.is_some() && let Some((_, g, _)) = kept.iter().find(|x| x.2 >= start && before.contains(&x.1)) {
        let name = words.get(*g as usize).cloned().unwrap_or_else(|| g.to_string());
        return Err(format!("subgroup {name} has rows among those that give the limits and rows after them. Choose the rows so that every subgroup stands on one side"));
    }
    let mut notes = limits.notes();
    if kept.len() < values.len() {
        notes.push(format!("{} of {} rows were left out: their value is not a number{}.", values.len() - kept.len(), values.len(), if groups.is_some() { ", or they are in no subgroup" } else { "" }));
    }
    if start > 0 {
        notes.push("The rows that give the limits are drawn and not judged. A run of the run rules may begin in them.".into());
    }
    let mut c = build(&kept, groups.is_some(), words, (limits.center, limits.sigma, limits.method), notes, values.len());
    let first = c.points.iter().position(|p| p.row > start).unwrap_or(c.points.len());
    // Limits without a spread are no limits: every reading would lie beyond them.
    if limits.sigma > 0. { c.hits.retain(|h| h.point >= first) } else { c.hits.clear() }
    c.held = Some(Held { limits, start: first });
    Ok(c)
}

/// The chart of the values that are `kept` (each with its subgroup and its row, from 0), with this centre line and spread.
fn build(kept: &[(f64, u32, usize)], grouped: bool, words: &[String], (center, sigma, method): (f64, f64, Method), mut notes: Vec<String>, rows: usize) -> Control {
    let (mut points, mut main, mut range, mut z) = (vec![], vec![], vec![], vec![]);
    let kind = if grouped { Kind::Subgroups } else { Kind::Individuals };
    let mut panels = vec![];
    let (mut size, mut inside): (Vec<usize>, Vec<Vec<f64>>) = (vec![], vec![]);
    match kind {
        Kind::Individuals => {
            for (v, _, row) in kept {
                points.push(Point { label: format!("row {}", row + 1), row: row + 1 });
                main.push(*v);
            }
            // No range goes over a row that has no value.
            range = std::iter::once(f64::NAN).chain(kept.windows(2).map(|w| if w[1].2 == w[0].2 + 1 { (w[1].0 - w[0].0).abs() } else { f64::NAN })).collect();
            let n = main.len();
            z = main.iter().map(|v| if sigma > 0. { (v - center) / sigma } else { 0. }).collect();
            panels.push(Panel { name: "Individuals", y: main, center: vec![center; n], ucl: vec![center + 3. * sigma; n], lcl: vec![center - 3. * sigma; n] });
            let (d2, d3) = (D2[0], D3[0]);
            panels.push(Panel { name: "Moving range", y: range, center: vec![d2 * sigma; n], ucl: vec![(d2 + 3. * d3) * sigma; n], lcl: vec![((d2 - 3. * d3) * sigma).max(0.); n] });
        }
        Kind::Subgroups => {
            // The subgroups in the order in which they first appear.
            let mut by: Vec<(u32, Vec<f64>, usize)> = vec![];
            let mut at: std::collections::HashMap<u32, usize> = Default::default();
            for (v, g, row) in kept {
                let place = *at.entry(*g).or_insert(by.len());
                if place == by.len() {
                    by.push((*g, vec![], *row));
                }
                by[place].1.push(*v);
            }
            let mut mean = vec![];
            for (g, v, row) in &by {
                let name = words.get(*g as usize).cloned().unwrap_or_else(|| g.to_string());
                points.push(Point { label: format!("subgroup {name}"), row: row + 1 });
                mean.push(v.iter().sum::<f64>() / v.len() as f64);
                size.push(v.len());
                range.push(if v.len() > 1 { v.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b)) - v.iter().fold(f64::INFINITY, |a, b| a.min(*b)) } else { f64::NAN });
            }
            inside = by.into_iter().map(|x| x.1).collect();
            let n = mean.len();
            let root = |k: usize| sigma / (k as f64).sqrt();
            z = mean.iter().zip(&size).map(|(m, k)| if sigma > 0. { (m - center) / root(*k) } else { 0. }).collect();
            panels.push(Panel { name: "X-bar", center: vec![center; n], ucl: size.iter().map(|k| center + 3. * root(*k)).collect(), lcl: size.iter().map(|k| center - 3. * root(*k)).collect(), y: mean });
            let alone = size.iter().filter(|k| **k == 1).count();
            if alone > 0 {
                notes.push(format!("{alone} {} one value and {} no range.", if alone == 1 { "subgroup has" } else { "subgroups have" }, if alone == 1 { "has" } else { "have" }));
            }
            if let (Some(a), Some(b)) = (size.iter().min(), size.iter().max()) && a != b {
                notes.push(format!("The subgroups differ in size, from {a} to {b} values, so the limits differ: each point is held against the limits for its own size."));
            }
            if size.iter().any(|k| *k > MOST) {
                notes.push(format!("A subgroup has more than {MOST} values, so there is no range chart. A chart of standard deviations would be needed, and it is not made here."));
            } else {
                let at = |k: usize| k.clamp(2, MOST) - 2;
                let side = |sign: f64| size.iter().map(|k| (D2[at(*k)] + sign * 3. * D3[at(*k)]) * sigma).collect::<Vec<f64>>();
                panels.push(Panel { name: "Range", y: range, center: size.iter().map(|k| D2[at(*k)] * sigma).collect(), ucl: side(1.), lcl: side(-1.).into_iter().map(|v| v.max(0.)).collect() });
            }
        }
    }
    let mut hits = vec![];
    for (i, r) in rules_at(&z).into_iter().enumerate() {
        if !r.is_empty() {
            hits.push(Hit { panel: 0, point: i, rules: r });
        }
    }
    if let Some(p) = panels.get(1) {
        for (i, v) in p.y.iter().enumerate() {
            // A limit that sits on zero is not crossed from above by a range of nothing.
            if v.is_finite() && (*v > p.ucl[i] || *v < p.lcl[i]) {
                hits.push(Hit { panel: 1, point: i, rules: vec![1] });
            }
        }
    }
    hits.sort_by_key(|h| (h.point, h.panel));
    Control { kind, panels, points, hits, sigma, method, notes, left: rows - kept.len(), excused: None, rows, size, inside, held: None }
}

impl Control {
    /// Too few single readings for every rule to be seen. A handful, however wild, lies inside limits made of their own ranges.
    fn few(&self) -> bool {
        self.kind == Kind::Individuals && self.points.len() < FEWEST
    }

    /// The rows that are not on the chart are a few empty cells, and no person gave a reason for them.
    pub fn only_empty(&self) -> bool {
        self.excused.as_deref() == Some(crate::leftout::FEW)
    }

    /// Without a break this chart is Not checked, and no pass.
    pub fn unsettled(&self) -> bool {
        self.left > 0 && self.excused.is_none() || match &self.held {
            Some(h) => self.open(h).is_some(),
            None => self.sigma == 0. || self.few(),
        }
    }

    /// Why nothing passes on limits that are held. None when the points can pass.
    fn open(&self, h: &Held) -> Option<String> {
        if h.start >= self.points.len() {
            return Some("no reading stands after the rows that give the limits".into());
        }
        if let Some(why) = &h.limits.doubt {
            return Some(why.clone());
        }
        (self.kind == Kind::Subgroups && self.panels.len() < 2).then(|| format!("a subgroup has more than {MOST} values, so there is no chart of the ranges to judge the spread by"))
    }

    /// PASS, FAIL or Not checked for the points after the rows that gave the limits. None when the limits are the chart's own: such
    /// a chart says whether a point breaks a rule, and is no test of new readings. When the limits are in doubt, only a point beyond
    /// them fails.
    pub fn word(&self) -> Option<&'static str> {
        let h = self.held.as_ref()?;
        let fails = if self.open(h).is_some() { self.hits.iter().any(|x| x.rules.contains(&1)) } else { !self.hits.is_empty() };
        Some(if fails { "FAIL" } else if self.unsettled() { "Not checked" } else { "PASS" })
    }

    /// The exit code of the command line: 0 for no break, 1 for a break, 5 for not checked.
    pub fn exit(&self) -> i32 {
        match self.word() {
            Some("PASS") => 0,
            Some("FAIL") => 1,
            Some(_) => 5,
            None if !self.hits.is_empty() => 1,
            None if self.unsettled() => 5,
            None => 0,
        }
    }

    /// The first line of a chart with limits that are held.
    fn held_line(&self, h: &Held) -> String {
        let n = self.points.len() - h.start.min(self.points.len());
        let what = match (self.kind, n) { (Kind::Individuals, 1) => "reading", (Kind::Individuals, _) => "readings", (Kind::Subgroups, 1) => "subgroup", (Kind::Subgroups, _) => "subgroups" };
        let judged = self.points.get(h.start).map_or(String::new(), |p| if n == 1 { format!("the 1 {what} from row {} on", p.row) } else { format!("{n} {what} from row {} on", p.row) });
        let broken = self.hits.iter().map(|h| h.point).collect::<std::collections::BTreeSet<_>>().len();
        let breaks = self.hits.first().map(|x| format!("{broken} of {judged} {} a run rule of the limits from {}. First: {}", if broken == 1 { "breaks" } else { "break" }, h.limits.from, self.where_is(x)));
        let left = if self.left > 0 && self.excused.is_some() { format!(" {} of {} rows were left out by the person who made this chart.", self.left, self.rows) } else { String::new() };
        let open = self.open(h);
        match self.word() {
            Some("FAIL") => format!("FAIL. {}.{}{left}", breaks.unwrap_or_default(), open.map(|w| format!(" The limits are in doubt too: {w}.")).unwrap_or_default()),
            Some("PASS") => {
                // Rule 4 looks at eight points. Without the rows that gave the limits in the chart, fewer can never break it.
                let short = if self.points.len() < FEWEST { format!(" Rule 4 needs {FEWEST} points, so it could not be broken yet.") } else { String::new() };
                format!("PASS. None of {judged} breaks a run rule of the limits from {}.{short}{left}", h.limits.from)
            }
            _ => match open {
                Some(why) => format!("Not checked: {why}.{}", breaks.map(|b| format!(" {b}.")).unwrap_or_default()),
                None => format!("Not checked: {} of {} rows are not on the chart, and none of {judged} breaks a run rule of the limits from {}.", self.left, self.rows, h.limits.from),
            },
        }
    }

    /// The rules that were checked, and what was not.
    pub fn checked(&self) -> String {
        let on = match self.panels.get(1) {
            Some(p) => format!(" On the {} chart: rule 1.", p.name.to_lowercase()),
            None => " There is no range chart.".into(),
        };
        format!(
            "Western Electric rules checked on the {} chart: rule 1, {}; rule 2, {}; rule 3, {}; rule 4, {}.{on} Not checked: Nelson's rules 3, 4, 7 and 8 (a trend of 6, 14 points alternating, 15 within 1 sigma, 8 beyond 1 sigma on both sides).",
            self.panels[0].name.to_lowercase(), RULES[0].1, RULES[1].1, RULES[2].1, RULES[3].1
        )
    }

    /// Where a point stands and which rules it breaks, in words.
    pub fn where_is(&self, h: &Hit) -> String {
        let name = if h.panel == 0 { String::new() } else { format!(" of the {} chart", self.panels[1].name.to_lowercase()) };
        format!("{}{}, {}", self.points[h.point].label, name, h.rules.iter().map(|r| rule_words(*r)).collect::<Vec<_>>().join(" and "))
    }

    /// The first line, in the words that every Quarter app uses: how many, and the first.
    pub fn first_line(&self) -> String {
        if let Some(h) = &self.held {
            return self.held_line(h);
        }
        match self.hits.first() {
            // Cells that were left out are often the readings out of range: no break on the rest is not a pass.
            None if self.left > 0 && self.excused.is_none() => format!("Not checked: {} of {} rows are not on the chart, and no point on it breaks a run rule.", self.left, self.rows),
            // With no spread inside, every limit is the centre line and no rule can be broken, also when the subgroups lie far apart.
            None if self.sigma == 0. => format!("Not checked: the values do not vary{}, so there are no limits to hold them against. Measure with more digits.", if self.kind == Kind::Subgroups { " within the subgroups" } else { "" }),
            None if self.few() => format!("Not checked: {} readings, and the run rules need {FEWEST} or more. None of these breaks one, and that does not say that the process is steady.", self.points.len()),
            None if self.left > 0 && self.only_empty() => format!("No point breaks a run rule. {} of {} rows {} no value and {} not on the chart.", self.left, self.rows, if self.left == 1 { "has" } else { "have" }, if self.left == 1 { "is" } else { "are" }),
            None if self.left > 0 => format!("No point breaks a run rule. {} of {} rows were left out by the person who made this chart.", self.left, self.rows),
            None => "No point breaks a run rule.".into(),
            Some(h) => {
                let n = self.hits.iter().map(|h| h.point).collect::<std::collections::BTreeSet<_>>().len();
                format!("{n} {} a run rule. First: {}", if n == 1 { "point breaks" } else { "points break" }, self.where_is(h))
            }
        }
    }

    /// The limits as lines: the centre line and both limits of each chart. Subgroups of different sizes have different
    /// limits, and then the size stands beside each.
    pub fn limits(&self) -> Vec<(String, String)> {
        let short = crate::sheet::short;
        let last = self.points.len() - 1;
        // Each size once, with the first point of that size.
        let mut sizes = std::collections::BTreeMap::<usize, usize>::new();
        self.size.iter().enumerate().for_each(|(i, k)| { sizes.entry(*k).or_insert(i); });
        let mut out = vec![("Points".to_string(), self.points.len().to_string()), ("SD within".into(), short(self.sigma))];
        if let Some(h) = &self.held {
            out.insert(0, ("Limits from".to_string(), h.limits.from.clone()));
            out.insert(2, ("Points judged".to_string(), (self.points.len() - h.start).to_string()));
        }
        for p in &self.panels {
            // A subgroup of one value has no range, so no range limits are said for it.
            let at: Vec<(usize, usize)> = sizes.iter().map(|(k, i)| (*k, *i)).filter(|(k, _)| p.name != "Range" || *k > 1).collect();
            let say = |v: &[f64]| match (at.first(), at.last()) {
                (Some(first), Some(end)) if at.iter().any(|x| v[x.1] != v[first.1]) => {
                    let one = |x: &(usize, usize)| format!("{} (n = {})", short(v[x.1]), x.0);
                    if at.len() <= 6 { at.iter().map(one).collect::<Vec<_>>().join(", ") } else { format!("{} to {}", one(first), one(end)) }
                }
                (Some(first), _) => short(v[first.1]),
                _ => short(v[last]),
            };
            out.push((format!("{}: centre", p.name), say(&p.center)));
            out.push((format!("{}: upper limit", p.name), say(&p.ucl)));
            out.push((format!("{}: lower limit", p.name), say(&p.lcl)));
        }
        out
    }

    pub fn to_json(&self) -> Value {
        let num = |v: f64| if v.is_finite() { json!(v) } else { Value::Null };
        json!({
            "chart": if self.kind == Kind::Individuals { "individuals and moving range" } else { "x-bar and range" },
            "sigma_within": self.sigma,
            "sigma_method": self.method.words(),
            "first_line": self.first_line(),
            "result": self.word(),
            "limits_from": self.held.as_ref().map(|h| h.limits.from.clone()),
            "points_judged": self.held.as_ref().map(|h| self.points.len() - h.start),
            "rules_checked": self.checked(),
            "breaks": self.hits.iter().map(|h| json!({ "chart": self.panels[h.panel].name, "point": self.points[h.point].label, "row": self.points[h.point].row, "rules": h.rules, "words": h.rules.iter().map(|r| rule_words(*r)).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "panels": self.panels.iter().map(|p| json!({ "name": p.name, "values": p.y.iter().map(|v| num(*v)).collect::<Vec<_>>(), "centre": p.center, "upper": p.ucl, "lower": p.lcl })).collect::<Vec<_>>(),
            "points": self.points.iter().map(|p| json!({ "label": p.label, "row": p.row })).collect::<Vec<_>>(),
            "rows_not_used": self.left,
            "rows_left_out_because": self.excused,
            "notes": self.notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The constants of NIST/SEMATECH e-Handbook of Statistical Methods, 6.3.2.1 "Shewhart X-bar and R and S control
    /// charts": A2, D3 and D4 for subgroups of 2 to 10, to three places. They follow from d2 and d3 as A2 = 3 / (d2 √n),
    /// D3 = 1 - 3 d3 / d2 and D4 = 1 + 3 d3 / d2, so this holds our d2 and d3 to the handbook.
    /// https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc321.htm
    #[test]
    fn the_constants_of_the_nist_handbook() {
        let nist: [(f64, f64, f64); 9] = [(1.880, 0., 3.267), (1.023, 0., 2.575), (0.729, 0., 2.282), (0.577, 0., 2.115), (0.483, 0., 2.004), (0.419, 0.076, 1.924), (0.373, 0.136, 1.864), (0.337, 0.184, 1.816), (0.308, 0.223, 1.777)];
        for (i, (a2, d3, d4)) in nist.iter().enumerate() {
            let n = (i + 2) as f64;
            let (ours_a2, ours_d3, ours_d4) = (3. / (D2[i] * n.sqrt()), (1. - 3. * D3[i] / D2[i]).max(0.), 1. + 3. * D3[i] / D2[i]);
            assert!((ours_a2 - a2).abs() < 2e-3 && (ours_d3 - d3).abs() < 2e-3 && (ours_d4 - d4).abs() < 2e-3, "n = {n}: {ours_a2} {ours_d3} {ours_d4}");
        }
    }

    /// By hand. Ten single readings 10, 12, 10, 12, 10, 12, 10, 12, 10, 30. The moving ranges are
    /// 2, 2, 2, 2, 2, 2, 2, 2, 20, whose sum is 36 and mean 4, so σ = 4 / 1.128 = 3.5461. The mean of
    /// the readings is 128 / 10 = 12.8, so the upper limit is 12.8 + 3 · 3.5461 = 23.438 and the lower 2.162. The 30 is beyond it. The first eight
    /// readings are all below the mean, so rule 4 marks rows 8 and 9 too. The upper limit of the moving range is 3.267 · 4 = 13.07, and the 20 is above.
    #[test]
    fn single_readings_by_hand() {
        let v = [10., 12., 10., 12., 10., 12., 10., 12., 10., 30.];
        let c = control(&v, None, &[]).unwrap();
        assert!((c.sigma - 4. / 1.128).abs() < 1e-12);
        let p = &c.panels[0];
        assert!((p.center[0] - 12.8).abs() < 1e-12 && (p.ucl[0] - 23.438).abs() < 1e-3 && (p.lcl[0] - 2.162).abs() < 1e-3, "{:?}", p);
        let m = &c.panels[1];
        assert!(m.y[0].is_nan() && (m.center[1] - 4.).abs() < 1e-12 && (m.ucl[1] - 13.07).abs() < 0.01 && m.lcl[1] == 0.);
        assert_eq!(c.hits, vec![Hit { panel: 0, point: 7, rules: vec![4] }, Hit { panel: 0, point: 8, rules: vec![4] }, Hit { panel: 0, point: 9, rules: vec![1] }, Hit { panel: 1, point: 9, rules: vec![1] }]);
        assert_eq!(c.first_line(), "3 points break a run rule. First: row 8, 8 in a row on one side of the centre line");
    }

    #[test]
    fn each_run_rule_fires_on_its_own_pattern() {
        let h = |z: &[f64]| rules_at(z);
        // Rule 1.
        assert_eq!(h(&[0., 3.1, -3.1, 0.5]), vec![vec![], vec![1], vec![1], vec![]]);
        // Rule 2: two of three beyond 2 sigma on one side, marked where it completes; on both sides it does not fire.
        assert_eq!(h(&[2.5, 0., 2.5])[2], vec![2]);
        assert_eq!(h(&[-2.5, 0., -2.5])[2], vec![2]);
        assert!(h(&[2.5, 0., -2.5])[2].is_empty());
        // Rule 3: four of five beyond 1 sigma, the current point one of them.
        assert_eq!(h(&[1.5, 1.5, 0., 1.5, 1.5])[4], vec![3]);
        assert!(h(&[1.5, 1.5, 0., 1.5, -1.5])[4].is_empty());
        assert!(h(&[1.5, 1.5, 1.5, 0., 0.])[4].is_empty());
        // Rule 4: eight in a row on one side; a point on the centre line breaks the run.
        let eight = [0.1; 8];
        assert_eq!(h(&eight)[7], vec![4]);
        assert!(h(&eight)[6].is_empty());
        assert!(h(&[0.1, 0.1, 0.1, 0.1, 0., 0.1, 0.1, 0.1])[7].is_empty());
        assert!(h(&[-0.1, -0.1, -0.1, -0.1, 0.1, -0.1, -0.1, -0.1])[7].is_empty());
        assert_eq!(h(&[-0.1; 9])[8], vec![4]);
    }

    /// Subgroups 1, 2, 3 and 4, 6, 8 (as in the capability test): σ = √(10/4) / c4(5) = 1.6820, grand mean 4, so the
    /// limits of X-bar are 4 ± 3 · 1.6820 / √3 = 4 ± 2.9135. The ranges are 2 and 4; the centre of the range chart is
    /// d2 σ = 1.693 · 1.6820 = 2.8476 and its upper limit (1.693 + 3 · 0.888) σ = 7.3295.
    #[test]
    fn subgroups_by_hand() {
        let words = ["".to_string(), "A".to_string(), "B".to_string()];
        let c = control(&[1., 2., 3., 4., 6., 8.], Some(&[1, 1, 1, 2, 2, 2]), &words).unwrap();
        assert_eq!((c.kind, c.method), (Kind::Subgroups, Method::PooledSd));
        assert!((c.sigma - 1.6820).abs() < 1e-3, "{}", c.sigma);
        let x = &c.panels[0];
        assert_eq!(x.y, vec![2., 6.]);
        assert!((x.center[0] - 4.).abs() < 1e-12 && (x.ucl[0] - 6.9135).abs() < 1e-3 && (x.lcl[0] - 1.0865).abs() < 1e-3, "{x:?}");
        let r = &c.panels[1];
        assert_eq!(r.y, vec![2., 4.]);
        assert!((r.center[0] - 2.8476).abs() < 1e-3 && (r.ucl[0] - 7.3295).abs() < 1e-3 && r.lcl[0] == 0., "{r:?}");
        assert!(c.hits.is_empty());
        assert_eq!(c.points[1].label, "subgroup B");
        assert_eq!(c.first_line(), "No point breaks a run rule.");
        assert!(c.checked().contains("Not checked: Nelson's rules 3, 4, 7 and 8"));
    }

    #[test]
    fn what_cannot_be_charted_is_refused_or_told() {
        assert!(control(&[1.], None, &[]).is_err());
        assert!(control(&[1., 2.], Some(&[1, 2]), &[]).unwrap_err().contains("one value"));
        // Rows that are not numbers are left out and said, and the rows keep their own numbers.
        let c = control(&[1., f64::NAN, 3., 2., 4., 3.], None, &[]).unwrap();
        assert_eq!(c.points[1].label, "row 3");
        assert!(c.notes.iter().any(|n| n.contains("1 of 6 rows were left out")));
        // A subgroup of 11 has no range chart, and it is said.
        let big: Vec<f64> = (0..22).map(|i| f64::from(i % 5)).collect();
        let g: Vec<u32> = (0..22).map(|i| 1 + i / 11).collect();
        let c = control(&big, Some(&g), &[]).unwrap();
        assert_eq!(c.panels.len(), 1);
        assert!(c.notes.iter().any(|n| n.contains("no range chart")));
        assert!(c.to_json()["rules_checked"].as_str().unwrap().contains("Nelson's rules 3, 4, 7 and 8"));
    }
}
