//! How one numeric column is spread: counts in bins, the summary under them, and the number of values outside the limits.
//!
//! - The bin rule is Freedman-Diaconis: a width of 2 x IQR / cube root of n, where the IQR is the distance between the
//!   quartiles (linear interpolation between the sorted values, type 7 of Hyndman and Fan, which is what Excel's
//!   `QUARTILE.INC` and numpy do). The number of bins is the range over that width, rounded up, and held between 5 and 60.
//!   The width that is drawn is the range over the number of bins, so the bins fill the range exactly.
//! - Bins are left-closed and right-open: a value on an edge is in the bin that starts there. The last bin also holds the
//!   maximum, so it is closed on both sides.
//! - A value outside a limit is strictly below the lower or strictly above the upper limit. A value on a limit is inside.
//! - Cells that are not numbers are never dropped quietly and never counted as zero: they are counted and named.
//! - Not done: a distribution is not fitted, limits are not guessed, and a column of words is not binned.

use crate::capability::{self, Capability};
use crate::sheet::short;

/// The fewest and the most bins that the rule may give.
pub const LEAST_BINS: usize = 5;
pub const MOST_BINS: usize = 60;
/// What `--bins` may ask for.
pub const BINS_CEILING: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Held,
    Crossed,
    NotChecked,
}

impl Status {
    /// The shared words.
    pub fn word(self) -> &'static str {
        match self {
            Status::Held => "PASS",
            Status::Crossed => "FAIL",
            Status::NotChecked => "Not checked",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Histogram {
    /// Values that are numbers.
    pub n: usize,
    /// Cells with something in them that is no number, and so were not read.
    pub unreadable: usize,
    /// Cells with nothing in them.
    pub empty: usize,
    pub mean: f64,
    pub median: f64,
    /// None for a single value.
    pub sd: Option<f64>,
    pub min: f64,
    pub max: f64,
    /// One more than the bins. The first is the minimum and the last is the maximum.
    pub edges: Vec<f64>,
    pub counts: Vec<usize>,
    /// The width of a bin: 0 when all values are equal.
    pub width: f64,
    /// Which rule gave the bins, and the width that it gave, in words.
    pub rule: String,
    pub least: Option<f64>,
    pub most: Option<f64>,
    pub below: usize,
    pub above: usize,
    pub cp: Option<f64>,
    pub cpk: Option<f64>,
    pub notes: Vec<String>,
    /// Cells or lines that are gone: lines with another number of cells than the names, and blank cells in a limited column
    /// (a measurement that is missing). Set by the caller; the library's own count of empty cells is unchanged.
    pub dropped: usize,
    /// Cells without a value that a person left out with a reason, or that are a few empty cells. They no longer stop the answer for the
    /// limits. See [`Histogram::leave_out`].
    pub excused: usize,
    /// They are a few empty cells, and no person gave a reason for them.
    pub few: bool,
    /// Where cells went missing or were damaged, named by row or line, first few. Set by the caller.
    pub gaps: Vec<String>,
    /// The last cell of the file may be cut: the file ends without a line end after a number (the row). Set by the caller.
    pub torn: Option<usize>,
    /// Why no limit is judged on these values at all: rows in different units, or a table that Entropy changed. See [`Histogram::hold`].
    pub held: Option<String>,
}

/// The p-quantile of sorted values, with linear interpolation between neighbours.
fn quantile(sorted: &[f64], p: f64) -> f64 {
    let at = p * (sorted.len() - 1) as f64;
    let (i, f) = (at.floor() as usize, at - at.floor());
    if i + 1 >= sorted.len() { sorted[sorted.len() - 1] } else { sorted[i] + f * (sorted[i + 1] - sorted[i]) }
}

/// The histogram of `values`, where a value that is not finite is a cell that was not a number. `unreadable` says how many of
/// those cells had something in them (the reader counts them), the rest were empty. `bins` overrides the rule.
pub fn histogram(values: &[f64], unreadable: usize, bins: Option<usize>, least: Option<f64>, most: Option<f64>) -> Result<Histogram, String> {
    if let (Some(l), Some(u)) = (least, most) && !(l < u) {
        return Err(format!("The lower limit {} is not below the upper limit {}", short(l), short(u)));
    }
    if let Some(b) = bins && !(1..=BINS_CEILING).contains(&b) {
        return Err(format!("The number of bins must be from 1 to {BINS_CEILING}, not {b}"));
    }
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let n = sorted.len();
    if n == 0 {
        return Err("The column holds no numbers, so there is nothing to bin".into());
    }
    sorted.sort_by(f64::total_cmp);
    let not_numbers = values.len() - n;
    let unreadable = unreadable.min(not_numbers);
    let empty = not_numbers - unreadable;
    let (min, max) = (sorted[0], sorted[n - 1]);
    let mean = sorted.iter().sum::<f64>() / n as f64;
    let median = quantile(&sorted, 0.5);
    let sd = (n > 1).then(|| (sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt());
    let mut notes = vec![];
    let (edges, rule) = if max == min {
        // Zero spread: one bin, and no width to divide by.
        notes.push("All values are equal, so there is one bin and no spread.".to_string());
        (vec![min, max], "All values are equal: one bin".to_string())
    } else {
        let range = max - min;
        let (k, rule) = match bins {
            Some(b) => (b, format!("Bins asked for: {b}. Bin width {}", short(range / b as f64))),
            None => {
                let iqr = quantile(&sorted, 0.75) - quantile(&sorted, 0.25);
                if iqr > 0. {
                    let h = 2. * iqr / (n as f64).cbrt();
                    let raw = (range / h).ceil();
                    let k = (raw as usize).clamp(LEAST_BINS, MOST_BINS);
                    let held = if k as f64 != raw { format!(", held to {k} (the least is {LEAST_BINS}, the most {MOST_BINS})") } else { String::new() };
                    (k, format!("Freedman-Diaconis rule: 2 x IQR / cube root of n = {} gives {} bins{held}. Bin width {}", short(h), short(raw), short(range / k as f64)))
                } else {
                    notes.push("The quartiles are equal, so the Freedman-Diaconis rule gives no width.".into());
                    (LEAST_BINS, format!("The quartiles are equal, so the Freedman-Diaconis rule gives no width: {LEAST_BINS} bins. Bin width {}", short(range / LEAST_BINS as f64)))
                }
            }
        };
        let w = range / k as f64;
        let mut e: Vec<f64> = (0..=k).map(|i| min + w * i as f64).collect();
        e[k] = max;
        (e, rule)
    };
    let k = edges.len() - 1;
    let mut counts = vec![0usize; k];
    for v in &sorted {
        // The bin that starts at or before the value. Only the maximum can stand on the last edge, and it belongs to the last bin.
        let at = edges.partition_point(|e| *e <= *v).saturating_sub(1);
        counts[at.min(k - 1)] += 1;
    }
    let below = least.map_or(0, |l| sorted.iter().filter(|v| **v < l).count());
    let above = most.map_or(0, |u| sorted.iter().filter(|v| **v > u).count());
    let (mut cp, mut cpk) = (None, None);
    if least.is_some() && most.is_some() {
        match capability::capability(values, None, least, most) {
            Ok(Capability { cp: a, cpk: b, .. }) => (cp, cpk) = (a, b),
            Err(e) => notes.push(format!("Cp and Cpk were not worked out: {e}.")),
        }
        if cp.is_none() && n >= 2 {
            notes.push("Cp and Cpk were not worked out: the values do not vary.".into());
        }
    }
    if not_numbers > 0 {
        notes.push(not_numbers_words(unreadable, empty));
    }
    let width = if k == 1 && max == min { 0. } else { (max - min) / k as f64 };
    Ok(Histogram { n, unreadable, empty, mean, median, sd, min, max, width, edges, counts, rule, least, most, below, above, cp, cpk, notes, dropped: 0, excused: 0, few: false, gaps: vec![], torn: None, held: None })
}

fn not_numbers_words(unreadable: usize, empty: usize) -> String {
    let mut parts = vec![];
    if unreadable > 0 {
        parts.push(format!("{unreadable} {} no number and {} not read", if unreadable == 1 { "cell holds something that is" } else { "cells hold something that is" }, if unreadable == 1 { "was" } else { "were" }));
    }
    if empty > 0 {
        parts.push(format!("{empty} {} empty", if empty == 1 { "cell is" } else { "cells are" }));
    }
    format!("{}. None of them is counted in a bin, and none was taken for zero.", parts.join(", "))
}

/// The histogram of a column of a table, with what the reader left out: lines that were not read, a last number that the
/// file may have cut, blank cells, rows past the most that is read. With any of these no limit is passed. In a table that
/// Entropy changed, and in a column with rows in different units, no limit is judged at all.
pub fn of_sheet(s: &crate::sheet::Sheet, c: &crate::sheet::Column, bins: Option<usize>, least: Option<f64>, most: Option<f64>) -> Result<Histogram, String> {
    let v = c.numbers().ok_or("This column holds words, so there is no histogram")?;
    let mut h = histogram(v, c.odd, bins, least, most)?;
    h.dropped = s.skipped;
    if s.skipped > 0 {
        h.gaps.push(format!("{} {} dropped for a different number of cells than the names, the first is line {}", s.skipped, if s.skipped == 1 { "line was" } else { "lines were" }, s.first_skipped));
    }
    if s.cut {
        h.dropped += 1;
        h.gaps.push(format!("only the first {} rows were read", s.rows));
    }
    if !s.damage.is_empty() {
        h.dropped += 1;
        h.gaps.push(format!("the file may not be whole. {}", s.damage.join(" ").trim_end_matches('.')));
    }
    if let Some((name, row)) = &s.torn && name == &c.name {
        h.torn = Some(*row);
        h.gaps.push(format!("row {row} is the end of the file with no line end after its number, so it may be cut and was not vouched for. To fix it, add a line end at the end of the file, or export it again"));
    }
    if let Some(note) = s.doubts.get(&c.name) {
        h.dropped += usize::from(h.has_limits());
        h.gaps.push(note.trim_end_matches('.').to_string());
    }
    let blank: Vec<String> = v.iter().enumerate().filter(|(_, x)| !x.is_finite()).take(3).map(|(i, _)| (i + 1).to_string()).collect();
    if h.has_limits() {
        h.dropped += h.empty;
    }
    if !blank.is_empty() {
        h.gaps.push(format!("blank or unreadable cells in rows {}{}", blank.join(", "), if h.not_numbers() > blank.len() { " and more" } else { "" }));
    }
    if let Some(why) = s.changed_words().or_else(|| s.mixed_units(c)) {
        h.hold(why);
    }
    Ok(h)
}

impl Histogram {
    /// The cells that were not numbers.
    pub fn not_numbers(&self) -> usize {
        self.unreadable + self.empty
    }

    /// Cells whose value is unknown and sit in a limited column: not read, dropped lines, a cut last number, and blank cells that the caller counted in `dropped`.
    pub fn unknown(&self) -> usize {
        (self.unreadable + self.dropped).saturating_sub(self.excused) + usize::from(self.torn.is_some())
    }

    pub fn has_limits(&self) -> bool {
        self.least.is_some() || self.most.is_some()
    }

    pub fn outside(&self) -> usize {
        self.below + self.above
    }

    /// Judges no limit on these values, for this reason, and takes the Cp and Cpk away, which would come from the same values.
    /// Without a limit there is nothing to judge, and the picture stays as it is.
    pub fn hold(&mut self, why: String) {
        if self.has_limits() {
            (self.cp, self.cpk) = (None, None);
            self.held = Some(why);
        }
    }

    /// Names the cells without a value, and lets them stop nothing where the values that were taken say why: they are a few empty cells, or a
    /// person gave a reason. It is the rule of the capability. Lines that were not read are no such cells, and still stop the answer.
    pub fn leave_out(&mut self, t: &crate::subgroups::Taken) {
        if self.has_limits() || self.unreadable > 0 {
            self.notes.extend(t.left_words());
        }
        if t.excuse().is_some() {
            self.excused = self.unreadable + if self.has_limits() { self.empty } else { 0 };
            self.few = t.excused.is_none();
        }
    }

    /// None without limits. Where no limit is judged at all, that comes first. A value outside a limit fails, whatever else
    /// was not read. Cells that were not read, and none outside, is not checked.
    pub fn status(&self) -> Option<Status> {
        self.has_limits().then(|| {
            if self.held.is_some() {
                Status::NotChecked
            } else if self.outside() > 0 {
                Status::Crossed
            } else if self.unknown() > 0 {
                Status::NotChecked
            } else {
                Status::Held
            }
        })
    }

    /// 0, 3 when values are outside a limit, 5 when cells were not read or no limit is judged.
    pub fn exit(&self) -> i32 {
        if self.held.is_some() {
            5
        } else if self.outside() > 0 {
            3
        } else if self.unknown() > 0 {
            5
        } else {
            0
        }
    }

    /// Count and share of the values, as "3 of 40 (7.5 %)".
    fn share(&self, c: usize) -> String {
        format!("{c} of {} ({:.1} %)", self.n, 100. * c as f64 / self.n as f64)
    }

    /// The words of a report for the limits: the answer, the count outside and the share, in the shared words.
    pub fn limits_words(&self) -> Option<String> {
        let s = self.status()?;
        if let Some(why) = &self.held {
            return Some(format!("{}. {why}.", s.word()));
        }
        let mut out = vec![];
        if let Some(l) = self.least {
            out.push(format!("below the lower limit {}: {}", short(l), self.share(self.below)));
        }
        if let Some(u) = self.most {
            out.push(format!("above the upper limit {}: {}", short(u), self.share(self.above)));
        }
        let all = self.n + self.not_numbers();
        let left = match self.excused {
            0 => String::new(),
            k if self.few => crate::leftout::missing_words(k, all, Some(crate::leftout::FEW)),
            k => format!(" {k} of {all} readings {} left out with a reason.", if k == 1 { "was" } else { "were" }),
        };
        let tail = match s {
            Status::Held => left,
            Status::Crossed => format!(" {} outside.{left}", self.outside()),
            Status::NotChecked => format!(" {} not read or not whole, so nothing is passed.{}", if self.unknown() == 1 { "1 cell was".to_string() } else { format!("{} cells were", self.unknown()) }, if self.gaps.is_empty() { String::new() } else { format!(" {}.", self.gaps.join("; ")) }),
        };
        Some(format!("{}. {}.{tail}", s.word(), out.join("; ")))
    }

    /// The summary line under the picture.
    pub fn summary_line(&self) -> String {
        let nn = self.not_numbers();
        format!(
            "n {}, mean {}, median {}, standard deviation {}, min {}, max {}. {}",
            self.n,
            short(self.mean),
            short(self.median),
            self.sd.map_or("not defined for 1 value".to_string(), short),
            short(self.min),
            short(self.max),
            if nn == 0 && self.dropped == 0 && self.torn.is_none() { "No cell was left out.".to_string() } else if nn == 0 { format!("Cells were left out: {}.", self.gaps.join("; ")) } else { format!("{nn} {} not {}: {} not read, {} empty.", if nn == 1 { "cell was" } else { "cells were" }, if nn == 1 { "a number" } else { "numbers" }, self.unreadable, self.empty) }
        )
    }

    /// The summary as names and values, for a report.
    pub fn facts(&self) -> Vec<(String, String)> {
        let mut v = vec![
            ("n".to_string(), self.n.to_string()),
            ("Mean".into(), short(self.mean)),
            ("Median".into(), short(self.median)),
            ("Standard deviation".into(), self.sd.map_or("not defined".into(), short)),
            ("Min".into(), short(self.min)),
            ("Max".into(), short(self.max)),
            ("Cells not read (no number)".into(), self.unreadable.to_string()),
            ("Cells empty".into(), self.empty.to_string()),
            ("Bins".into(), self.counts.len().to_string()),
            ("Bin width".into(), short(self.width)),
        ];
        if let Some(l) = self.least {
            v.push(("Lower limit".into(), short(l)));
            if self.held.is_none() {
                v.push(("Below the lower limit".into(), self.share(self.below)));
            }
        }
        if let Some(u) = self.most {
            v.push(("Upper limit".into(), short(u)));
            if self.held.is_none() {
                v.push(("Above the upper limit".into(), self.share(self.above)));
            }
        }
        let three = |x: f64| format!("{x:.3}");
        if let Some(c) = self.cp {
            v.push(("Cp".into(), three(c)));
        }
        if let Some(c) = self.cpk {
            v.push(("Cpk".into(), three(c)));
        }
        v
    }

    /// The bins as text: the interval and the count.
    pub fn bin_label(&self, i: usize) -> String {
        let close = if i + 1 == self.counts.len() { ']' } else { ')' };
        format!("[{}, {}{close}", short(self.edges[i]), short(self.edges[i + 1]))
    }

    pub fn to_json(&self, column: &str) -> serde_json::Value {
        let bins: Vec<_> = (0..self.counts.len()).map(|i| serde_json::json!({ "from": self.edges[i], "to": self.edges[i + 1], "count": self.counts[i], "includes_upper_edge": i + 1 == self.counts.len() })).collect();
        serde_json::json!({
            "column": column,
            "n": self.n,
            "not_read": self.unreadable,
            "empty": self.empty,
            "dropped_lines": self.dropped,
            "left_out_with_a_reason": if self.few { 0 } else { self.excused },
            "few_empty_not_used": if self.few { self.excused } else { 0 },
            "gaps": self.gaps,
            "rule": self.rule,
            "bin_width": self.width,
            "bins": bins,
            "summary": { "mean": self.mean, "median": self.median, "standard_deviation": self.sd, "min": self.min, "max": self.max },
            "limits": self.has_limits().then(|| serde_json::json!({ "least": self.least, "most": self.most, "below": self.below, "above": self.above, "outside": self.outside(), "cp": self.cp, "cpk": self.cpk })),
            "result": self.status().map(Status::word),
            "not_judged": self.held,
            "notes": self.notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_column_by_hand() {
        let h = histogram(&[1., 2., 2., 3., 4.], 0, Some(3), None, None).unwrap();
        // Range 3 over 3 bins: edges 1, 2, 3, 4. [1,2) holds 1; [2,3) holds 2, 2; [3,4] holds 3, 4.
        assert_eq!((h.edges.as_slice(), h.counts.as_slice()), (&[1., 2., 3., 4.][..], &[1, 2, 2][..]));
    }

    /// The window asks here, and the command `hist` stops before it: both say Not checked for rows in different units and for a
    /// table that Entropy changed. A column in one unit still gets its answer.
    #[test]
    fn rows_in_different_units_and_a_changed_table_are_held() {
        let ask = |text: &str, least: Option<f64>, most: Option<f64>| {
            let s = crate::sheet::Sheet::read(text.as_bytes()).unwrap();
            let c = s.columns.iter().find(|c| c.name == "Iq").unwrap();
            of_sheet(&s, c, None, least, most).unwrap()
        };
        let mixed = "board,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n";
        let h = ask(mixed, None, Some(2000.));
        assert_eq!((h.status(), h.exit()), (Some(Status::NotChecked), 5));
        assert!(h.limits_words().unwrap().starts_with("Not checked. ") && h.limits_words().unwrap().contains("Iq_unit"), "{:?}", h.limits_words());
        assert!(h.to_json("Iq")["not_judged"].is_string());
        // Also where a value seems to lie outside, and with both limits no Cp and Cpk are shown.
        let h = ask(mixed, Some(1.), Some(880.));
        assert_eq!((h.status(), h.cp, h.cpk), (Some(Status::NotChecked), None, None));
        // Without a limit there is nothing to judge.
        assert_eq!((ask(mixed, None, None).status(), ask(mixed, None, None).held), (None, None));
        let changed = format!("{} 1 row was left out\nboard,Iq\n1,900\n2,850\n", crate::tidy::CHANGED);
        assert_eq!(ask(&changed, None, Some(2000.)).status(), Some(Status::NotChecked));
        let one = "board,Iq,Iq_unit\n1,900,uA\n2,910,uA\n3,850,uA\n";
        assert_eq!((ask(one, None, Some(2000.)).status(), ask(one, None, Some(2000.)).exit()), (Some(Status::Held), 0));
        assert_eq!(ask(one, None, Some(880.)).status(), Some(Status::Crossed));
    }
}
