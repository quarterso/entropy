//! Control limits that are held: they come from rows that a person chose (the first ones, those before a date, or a chart that was
//! saved), and later readings are judged against them. A chart that takes its limits from all its readings lets a drift widen its own
//! limits. The handbooks part the two uses the same way: first the limits from a stable stretch (Phase I), then the new points
//! against them (Phase II). See Montgomery, Introduction to Statistical Quality Control, on Phase I and Phase II of a control chart.
//!
//! The rows that give the limits have to be sound themselves. When they are not, nothing passes on them, and the reason is said.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::capability::Method;
use crate::control::{Control, Kind};
use crate::mixed::RowUnits;
use crate::sheet::Sheet;
use crate::subgroups::Taken;

/// The fewest readings that give limits which are held. Montgomery asks for 20 to 25 samples, and here a single reading is a sample.
pub const LEAST_READINGS: usize = 20;
/// The fewest subgroups. Fewer than [`USUAL`] of them is said beside the answer.
pub const LEAST_SUBGROUPS: usize = 5;
/// The points that a handbook asks for before limits are held.
pub const USUAL: usize = 20;

/// A centre line and a spread, and where they come from.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub kind: Kind,
    pub center: f64,
    pub sigma: f64,
    pub method: Method,
    /// The readings and the points that they were worked out from.
    pub readings: usize,
    pub points: usize,
    /// "the first 25 rows"
    pub from: String,
    /// Why nothing passes on them. None when they are sound.
    pub doubt: Option<String>,
}

impl Limits {
    /// The limits of a chart whose points are all of the rows that give them.
    pub fn of(c: &Control, from: String) -> Limits {
        let points = c.points.len();
        let readings = if c.kind == Kind::Subgroups { c.size.iter().sum::<usize>() } else { points };
        let out = crate::capstudy::beyond(c);
        let doubt = if c.sigma == 0. {
            Some("the readings that give the limits do not vary, so there are no limits to hold others against. Measure with more digits".to_string())
        } else if readings < LEAST_READINGS {
            Some(format!("the limits come from {readings} readings, and {LEAST_READINGS} are the least"))
        } else if c.kind == Kind::Subgroups && points < LEAST_SUBGROUPS {
            Some(format!("the limits come from {points} subgroups, and {LEAST_SUBGROUPS} are the least"))
        } else if !out.is_empty() {
            let more = if out.len() > 3 { format!(" and {} more", out.len() - 3) } else { String::new() };
            Some(format!("the rows that give the limits are not stable themselves: {}{more}. Find the cause, and take the limits from rows without it", out[..out.len().min(3)].join("; ")))
        } else {
            None
        };
        Limits { kind: c.kind, center: c.panels[0].center[0], sigma: c.sigma, method: c.method, readings, points, from, doubt }
    }

    /// What a person should know of these limits.
    pub fn notes(&self) -> Vec<String> {
        let mut out = vec![format!("The limits come from {}: {} readings{}. Spread within: {}.", self.from, self.readings, if self.kind == Kind::Subgroups { format!(" in {} subgroups", self.points) } else { String::new() }, self.method.words())];
        if self.points < USUAL {
            out.push(format!("Handbooks ask for {USUAL} to 25 points before limits are held, and these come from {}. The true limits can lie some way off.", self.points));
        }
        out
    }
}

/// How many rows a text means, and the words for them: a whole number is so many rows, and anything else is a date, for the rows
/// before it. `dates` is the column of dates; None takes the only one of the table.
pub fn first_rows(s: &Sheet, text: &str, dates: Option<usize>) -> Result<(usize, String), String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("say which rows give the limits: a number of rows, or a date for the rows before it".into());
    }
    let (n, words) = match t.parse::<usize>() {
        Ok(n) => (n, format!("the first {n} rows")),
        Err(_) => rows_before(s, t, dates)?,
    };
    if n == 0 {
        return Err(format!("no row stands before {t}, so nothing gives the limits"));
    }
    if n >= s.rows {
        return Err(format!("{words} give the limits, and the table has {} rows, so no row is left to judge", s.rows));
    }
    Ok((n, words))
}

fn rows_before(s: &Sheet, text: &str, dates: Option<usize>) -> Result<(usize, String), String> {
    let at = match dates {
        Some(i) => i,
        None => {
            let all: Vec<usize> = (0..s.columns.len()).filter(|i| s.columns[*i].dates).collect();
            match all.as_slice() {
                [one] => *one,
                [] => return Err(format!("\"{text}\" is no number of rows, and the table has no column of dates to look for it")),
                _ => return Err(format!("the table has several columns of dates ({}), so it is not clear which one {text} is meant for", all.iter().map(|i| s.columns[*i].name.as_str()).collect::<Vec<_>>().join(", "))),
            }
        }
    };
    let c = s.columns.get(at).ok_or("there is no such column")?;
    let (Some(v), Some(from)) = (c.numbers().filter(|_| c.dates), s.start_of(c)) else { return Err(format!("{} holds no dates", c.name)) };
    let when = crate::sheet::year_first(text).ok_or_else(|| format!("\"{text}\" is no date that can be read one way only. Write the year first, such as 2026-12-14 or 2026-12-14 08:30"))?;
    if s.unsure_dates(&c.name) {
        return Err(format!("the dates of {} can be read with the day or the month first, so the rows before {text} are not known", c.name));
    }
    // A time with a zone is held in UTC, and one without a zone is held as it stands: the two are not compared.
    let zoned = s.kept.get(&c.name).is_some_and(|k| k.values().any(|x| crate::tidy::has_zone(x)));
    if zoned != crate::tidy::has_zone(text) {
        return Err(if zoned { format!("the times of {} say their time zone, so write the date with one too, such as 2026-12-14T00:00Z", c.name) } else { format!("the times of {} say no time zone, so write the date without one", c.name) });
    }
    if let Some(row) = v.iter().position(|x| !x.is_finite()) {
        return Err(format!("row {} of {} has no date, so it is not known on which side of {text} it stands", row + 1, c.name));
    }
    if let Some(row) = v.windows(2).position(|w| w[1] < w[0]) {
        return Err(format!("row {} of {} is earlier than the row before it. Sort the file by time first, because a control chart reads the rows in their order", row + 2, c.name));
    }
    let n = v.iter().filter(|x| s.as_meant(from + **x) < when).count();
    Ok((n, format!("the {n} rows before {text}")))
}

const WHAT: &str = "Entropy control limits, version 1";

/// Limits in a file of their own, so that next week's readings are judged against them. The numbers are written as text with every
/// digit, and the last field is the SHA-256 of all the others: a file that was cut or changed by hand is not used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub what: String,
    pub column: String,
    pub unit: String,
    pub chart: String,
    pub centre: String,
    pub sd_within: String,
    pub method: String,
    pub readings: usize,
    pub points: usize,
    pub from: String,
    pub file: String,
    pub sha256: String,
    pub date: String,
    /// The unit that a column of units gave for the rows, which the heading does not say. None in a file from before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_unit: Option<RowUnits>,
    pub check: String,
}

fn chart_name(k: Kind) -> &'static str {
    match k { Kind::Individuals => "individuals", Kind::Subgroups => "subgroups" }
}

fn method_name(m: Method) -> &'static str {
    match m { Method::PooledSd => "pooled", Method::RangeBar => "rbar", Method::SdBar => "sbar", Method::MovingRange => "moving range" }
}

fn method_named(s: &str) -> Option<Method> {
    [Method::PooledSd, Method::RangeBar, Method::SdBar, Method::MovingRange].into_iter().find(|m| method_name(*m) == s)
}

impl Saved {
    /// The limits of a chart of the values `t`, to keep: those that it holds, or its own. Limits that nothing would pass on are not
    /// saved.
    pub fn of(c: &Control, t: &Taken, file: &str, sha256: &str, date: &str) -> Result<Saved, String> {
        let l = match &c.held {
            Some(h) => h.limits.clone(),
            None => Limits::of(c, format!("all {} rows", c.rows)),
        };
        if let Some(why) = l.doubt {
            return Err(why);
        }
        if c.left > 0 && (c.excused.is_none() || c.only_empty()) {
            return Err(format!("{} of {} rows have no value, and nobody said why they are left out", c.left, c.rows));
        }
        let mut s = Saved {
            what: WHAT.into(),
            column: t.name.clone(),
            unit: t.unit.clone(),
            chart: chart_name(l.kind).into(),
            centre: l.center.to_string(),
            sd_within: l.sigma.to_string(),
            method: method_name(l.method).into(),
            readings: l.readings,
            points: l.points,
            from: l.from,
            file: file.into(),
            sha256: sha256.into(),
            date: date.into(),
            rows_unit: Some(t.rows_unit.clone()),
            check: String::new(),
        };
        s.check = s.sum();
        Ok(s)
    }

    /// The SHA-256 of every field but the last, each with its length, so that no two sets of fields give one text.
    fn sum(&self) -> String {
        let (readings, points) = (self.readings.to_string(), self.points.to_string());
        let all = [&self.what, &self.column, &self.unit, &self.chart, &self.centre, &self.sd_within, &self.method, &readings, &points, &self.from, &self.file, &self.sha256, &self.date];
        let mut text: String = all.iter().map(|x| format!("{}:{x}\n", x.len())).collect();
        // A file from before it was kept has the sum that it always had.
        if let Some(u) = &self.rows_unit {
            text += if u.own { "own\n" } else { "any\n" };
            text.extend(u.words.iter().map(|w| format!("{}:{w}\n", w.len())));
        }
        quarter_report::sha256(text.as_bytes())
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).expect("serializes") + "\n"
    }

    pub fn read(at: &Path) -> Result<Saved, String> {
        let name = at.file_name().unwrap_or_default().to_string_lossy();
        let text = std::fs::read_to_string(at).map_err(|e| format!("the saved limits in {name} cannot be read: {e}"))?;
        let s: Saved = serde_json::from_str(&text).map_err(|e| format!("{name} holds no saved limits that are whole: {e}"))?;
        if s.what != WHAT {
            return Err(format!("{name} holds \"{}\", and not {WHAT}", s.what));
        }
        if s.check != s.sum() {
            return Err(format!("{name} was changed after it was saved, so its limits are not used. Save the limits again"));
        }
        Ok(s)
    }

    /// The limits, for these values: the same column, the same unit in the heading and in the rows, and subgroups or none.
    pub fn limits(&self, t: &Taken) -> Result<Limits, String> {
        let (column, unit) = (t.name.as_str(), t.unit.as_str());
        let kind = if t.split.is_some() { Kind::Subgroups } else { Kind::Individuals };
        let said = |u: &str| if u.is_empty() { "no unit".to_string() } else { u.to_string() };
        if !self.column.eq_ignore_ascii_case(column) {
            return Err(format!("the saved limits are those of {}, and this column is {column}", self.column));
        }
        if self.unit != unit {
            return Err(format!("the saved limits are in {} and {column} is in {}, so they are not compared", said(&self.unit), said(unit)));
        }
        if let Some(why) = t.rows_unit.apart_from(self.rows_unit.as_ref(), column, unit) {
            return Err(why);
        }
        if self.chart != chart_name(kind) {
            return Err(format!("the saved limits are those of a chart of {}, and this one is a chart of {}. Choose the same subgroups", self.chart, chart_name(kind)));
        }
        let number = |t: &str| t.parse::<f64>().ok().filter(|v| v.is_finite());
        let (Some(center), Some(sigma), Some(method)) = (number(&self.centre), number(&self.sd_within).filter(|v| *v > 0.), method_named(&self.method)) else {
            return Err("the saved limits hold no centre line and spread that can be used".into());
        };
        Ok(Limits { kind, center, sigma, method, readings: self.readings, points: self.points, from: format!("{} of {}, saved on {}", self.from, self.file, self.date), doubt: None })
    }

    /// What cannot be compared, because these limits were saved before the unit of the rows was kept.
    pub fn note(&self) -> Option<String> {
        if self.rows_unit.is_some() { None } else { crate::mixed::not_kept(&self.column, &self.unit) }
    }
}
