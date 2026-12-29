//! Box plots of one column of numbers: one box for all of it, or one box for each group of another column (job 38).
//!
//! - The quartiles are type 7, the same as `entropy percentile`, the histogram and the IQR rule of `entropy outliers`.
//! - A whisker reaches the farthest value that is still within 1.5 x IQR of the box (Tukey's fences). A value beyond the
//!   fences is an outlier and is drawn on its own. These are the outliers that `entropy outliers` finds by default.
//! - Cells that are not numbers are left out and counted, and so are rows with a number and no group. None is taken for zero.

use crate::sheet::{Sheet, short};

/// How the box is made, said in the window, in the copied text, on the command line and in the report.
pub const METHOD: &str = "The quartiles are type 7: linear interpolation between the closest ranks, as R, NumPy and Excel's QUARTILE.INC have them, and as entropy percentile does. The box runs from Q1 to Q3 with the median in it. Each whisker reaches the farthest value within 1.5 x IQR of the box (Tukey's fences), and a value beyond them is an outlier, drawn on its own: the outliers of entropy outliers with its default rule. Tukey's hinges are not used, so with few values a box can differ a little from a drawing that uses them";

/// The most boxes of one plot.
pub const MOST_BOXES: usize = 40;

/// How far the fences stand from the box, in IQRs.
pub const FENCE: f64 = 1.5;

#[derive(Debug, Clone, PartialEq)]
pub struct Box {
    pub name: String,
    pub n: usize,
    pub min: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub max: f64,
    /// Where the whiskers end: the least and the most value within the fences.
    pub low: f64,
    pub high: f64,
    /// Values beyond the fences, from the least.
    pub outliers: Vec<f64>,
    pub mean: f64,
}

impl Box {
    pub fn iqr(&self) -> f64 {
        self.q3 - self.q1
    }
}

/// The box of some values. What is not finite is left out. None when no value is left.
pub fn one(name: &str, values: &[f64]) -> Option<Box> {
    let (s, _) = crate::quantiles::sorted(values);
    let q = |p: f64| crate::quantiles::percentile(&s, p);
    let (q1, median, q3) = (q(25.)?, q(50.)?, q(75.)?);
    let iqr = q3 - q1;
    let (fence_low, fence_high) = (q1 - FENCE * iqr, q3 + FENCE * iqr);
    let mut inside = s.iter().copied().filter(|v| *v >= fence_low && *v <= fence_high);
    // There is always a value inside: the one at or below the median is at least Q1 less half the IQR.
    let low = inside.next().unwrap_or(q1);
    let high = inside.next_back().unwrap_or(low.max(q3));
    let outliers = s.iter().copied().filter(|v| *v < fence_low || *v > fence_high).collect();
    let mean = s.iter().sum::<f64>() / s.len() as f64;
    Some(Box { name: name.to_string(), n: s.len(), min: s[0], q1, median, q3, max: s[s.len() - 1], low, high, outliers, mean })
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoxPlot {
    pub column: String,
    pub unit: String,
    /// The column whose groups get a box each.
    pub by: Option<String>,
    pub boxes: Vec<Box>,
    pub rows: usize,
    /// Cells of the column with something in them that is no number, and empty ones. Left out.
    pub not_read: usize,
    pub empty: usize,
    /// Rows with a number and no group, an empty cell. Left out.
    pub no_group: usize,
    /// Groups that have rows and no number, so no box.
    pub empty_groups: Vec<String>,
    /// What a person should know: a group of one value, a file that was not read whole.
    pub notes: Vec<String>,
    /// The file was not read whole, or its numbers can be read in two ways.
    pub not_whole: bool,
}

/// The box plot of the column at `column`, with one box for each group of the column at `by`.
pub fn boxplot(s: &Sheet, column: usize, by: Option<usize>) -> Result<BoxPlot, String> {
    let c = s.columns.get(column).ok_or("There is no such column")?;
    let v = c.numbers().ok_or_else(|| format!("{} holds words, so there is no box plot. Pick a column of numbers", c.name))?;
    let numbers = v.iter().filter(|x| x.is_finite()).count();
    if numbers == 0 {
        return Err(format!("{} has no numbers: all {} cells are empty or not numbers, so there is no box plot", c.name, v.len()));
    }
    if numbers == 1 {
        let row = v.iter().position(|x| x.is_finite()).unwrap_or(0) + 1;
        return Err(format!("{} has only one number (row {row}), so there is no spread to draw. A box plot needs at least two", c.name));
    }
    let missing = v.len() - numbers;
    let not_read = c.odd.min(missing);
    let mut notes = vec![];
    let (boxes, by_name, no_group, empty_groups) = match by {
        None => (one(&c.name, v).into_iter().collect::<Vec<_>>(), None, 0, vec![]),
        Some(g) if g == column => return Err(format!("{} cannot be grouped by itself. Choose another column for the groups", c.name)),
        Some(g) => {
            let gc = s.columns.get(g).ok_or("There is no such column")?;
            let cats = crate::bars::categories(s, g, MOST_BOXES, "box plot")?;
            let (mut values, mut rows_of) = (vec![vec![]; cats.names.len()], vec![0usize; cats.names.len()]);
            for (r, at) in cats.rows.iter().enumerate() {
                rows_of[*at as usize] += 1;
                if let Some(x) = v.get(r).filter(|x| x.is_finite()) {
                    values[*at as usize].push(*x);
                }
            }
            let (mut boxes, mut empty) = (vec![], vec![]);
            for i in 1..cats.names.len() {
                match one(&cats.names[i], &values[i]) {
                    Some(b) => {
                        if b.n == 1 {
                            notes.push(format!("{} has one value, so its box is a line.", b.name));
                        }
                        boxes.push(b);
                    }
                    None if rows_of[i] > 0 => empty.push(cats.names[i].clone()),
                    None => {}
                }
            }
            if boxes.is_empty() {
                return Err(format!("No {} has a number in {}, so there is no box", gc.name, c.name));
            }
            if !empty.is_empty() {
                let names: Vec<&str> = empty.iter().map(String::as_str).collect();
                let single = names.len() == 1;
                notes.push(format!("{} {} no number, so {} no box.", crate::bars::list(&names), if single { "has" } else { "have" }, if single { "it has" } else { "they have" }));
            }
            notes.extend(crate::bars::kept_words(&cats.like_none));
            (boxes, Some(gc.name.clone()), values[0].len(), empty)
        }
    };
    let mut names = vec![c.name.as_str()];
    names.extend(by_name.as_deref());
    let gap = crate::bars::not_whole(s, &names);
    // 1,250 may be a thousand times as large: a box of such numbers is not sure either.
    let doubt = s.doubts.get(&c.name).cloned();
    let not_whole = gap.is_some() || doubt.is_some();
    notes.extend(gap);
    notes.extend(doubt);
    Ok(BoxPlot { column: c.name.clone(), unit: c.unit.clone(), by: by_name, boxes, rows: s.rows, not_read, empty: missing - not_read, no_group, empty_groups, notes, not_whole })
}

/// How wide a box is drawn in signs.
const WIDE: usize = 48;

impl BoxPlot {
    /// The least and the most value of all boxes: what the drawing spans.
    pub fn span(&self) -> (f64, f64) {
        self.boxes.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x.min), b.max(x.max)))
    }

    /// The name of the column with its unit: "thickness (mm)".
    fn named(&self) -> String {
        if self.unit.is_empty() { self.column.clone() } else { format!("{} ({})", self.column, self.unit) }
    }

    /// One box drawn in signs over the span of the plot: | the ends of the whiskers, [ and ] the quartiles, # the median,
    /// o an outlier. A box is at least three signs wide, so the quartiles and the median can be seen.
    pub fn signs(&self, b: &Box) -> String {
        let (lo, hi) = self.span();
        let at = |v: f64| if hi > lo { (((v - lo) / (hi - lo)) * (WIDE - 1) as f64).round() as usize } else { WIDE / 2 };
        let mut line = vec![' '; WIDE];
        // With an outlier on a side, the sign at that end of the line is kept for it, so the box is never in its way.
        let below = usize::from(b.outliers.iter().any(|v| *v < b.q1));
        let above = usize::from(b.outliers.iter().any(|v| *v > b.q3));
        let p1 = at(b.q1).clamp(below, WIDE - 3 - above);
        let p3 = at(b.q3).clamp(p1 + 2, WIDE - 1 - above);
        let (pl, ph) = (at(b.low).clamp(below, p1), at(b.high).clamp(p3, WIDE - 1 - above));
        line[pl..p1].iter_mut().for_each(|x| *x = '-');
        line[p3 + 1..=ph].iter_mut().for_each(|x| *x = '-');
        if pl < p1 {
            line[pl] = '|';
        }
        if ph > p3 {
            line[ph] = '|';
        }
        line[p1 + 1..p3].iter_mut().for_each(|x| *x = '=');
        line[at(b.median).clamp(p1 + 1, p3 - 1)] = '#';
        (line[p1], line[p3]) = ('[', ']');
        // An outlier that lands on the box or a whisker moves out beside it, away from the box, to the first free sign.
        // Outliers that land on one sign share its o.
        for v in &b.outliers {
            let i = at(*v).min(WIDE - 1);
            let free = |c: char| c == ' ' || c == 'o';
            let spot = if *v < b.q1 { (0..=i).rev().find(|j| free(line[*j])) } else { (i..WIDE).find(|j| free(line[*j])) };
            if let Some(j) = spot {
                line[j] = 'o';
            }
        }
        line.into_iter().collect::<String>().trim_end().to_string()
    }

    /// Cells and rows that are in no box.
    pub fn left_out(&self) -> usize {
        self.not_read + self.empty + self.no_group
    }

    /// The first line: what is drawn.
    pub fn headline(&self) -> String {
        let n: usize = self.boxes.iter().map(|b| b.n).sum();
        match &self.by {
            Some(by) => format!("Box plot of {} by {by}: {} {}, {n} numbers of {} rows.", self.named(), self.boxes.len(), if self.boxes.len() == 1 { "box" } else { "boxes" }, self.rows),
            None => format!("Box plot of {}: {n} numbers of {} rows.", self.named(), self.rows),
        }
    }

    /// One box in words: n, the five numbers, the whiskers and the outliers.
    pub fn box_line(&self, b: &Box) -> String {
        // Past twenty, the ten lowest and the ten highest are named, so that the high ones are never the ones left unsaid.
        let named = |v: &[f64]| v.iter().map(|v| short(*v)).collect::<Vec<_>>().join(", ");
        let outliers = match b.outliers.len() {
            0 => "no outliers".to_string(),
            k if k <= 20 => format!("{} {}", if k == 1 { "outlier" } else { "outliers" }, named(&b.outliers)),
            k => format!("{k} outliers: the lowest {}, then {} more, then the highest {}", named(&b.outliers[..10]), k - 20, named(&b.outliers[k - 10..])),
        };
        format!("{}: n {}, min {}, Q1 {}, median {}, Q3 {}, max {}, mean {}, whiskers {} to {}, {outliers}", b.name, b.n, short(b.min), short(b.q1), short(b.median), short(b.q3), short(b.max), short(b.mean), short(b.low), short(b.high))
    }

    /// What was left out, in words. Empty when nothing was.
    pub fn left_out_words(&self) -> String {
        let mut out = vec![];
        if self.not_read > 0 {
            out.push(format!("{} {} not a number and {} not read", self.not_read, if self.not_read == 1 { "cell was" } else { "cells were" }, if self.not_read == 1 { "was" } else { "were" }));
        }
        if self.empty > 0 {
            out.push(format!("{} {} empty", self.empty, if self.empty == 1 { "cell was" } else { "cells were" }));
        }
        if let Some(by) = &self.by && self.no_group > 0 {
            out.push(format!("{} {} a number and no {by}", self.no_group, if self.no_group == 1 { "row has" } else { "rows have" }));
        }
        if out.is_empty() { String::new() } else { format!("Left out: {}. None of them is taken for zero.", out.join("; ")) }
    }

    /// The plot as text, to paste: the headline, the method, each box drawn in signs and in words, and what was left out.
    pub fn text(&self) -> String {
        let mut out = vec![self.headline(), format!("{METHOD}.")];
        let wide = self.boxes.iter().map(|b| b.name.chars().count()).max().unwrap_or(0).min(30);
        for b in &self.boxes {
            let name: String = b.name.chars().take(30).collect();
            out.push(format!("  {name:<wide$}  {:<width$}  n {}", self.signs(b), b.n, width = WIDE));
        }
        let (lo, hi) = self.span();
        out.push(format!("Drawn from {} to {}{}: | the end of a whisker, [ and ] the quartiles, # the median, o an outlier. The signs are near to one place; the numbers are below.", short(lo), short(hi), if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) }));
        out.extend(self.boxes.iter().map(|b| self.box_line(b)));
        let left = self.left_out_words();
        if !left.is_empty() {
            out.push(left);
        }
        out.extend(self.notes.iter().cloned());
        out.join("\n")
    }

    /// 0 when every cell is in a box and the file was read whole, 5 when cells were left out or the file was not read whole.
    pub fn exit(&self) -> i32 {
        if self.left_out() > 0 || self.not_whole { 5 } else { 0 }
    }

    pub fn to_json(&self) -> serde_json::Value {
        let boxes: Vec<_> = self.boxes.iter().map(|b| serde_json::json!({ "name": b.name, "n": b.n, "min": b.min, "q1": b.q1, "median": b.median, "q3": b.q3, "max": b.max, "iqr": b.iqr(), "whisker_low": b.low, "whisker_high": b.high, "outliers": b.outliers, "mean": b.mean })).collect();
        serde_json::json!({
            "column": self.column,
            "unit": self.unit,
            "by": self.by,
            "method": METHOD,
            "rows": self.rows,
            "not_read": self.not_read,
            "empty": self.empty,
            "no_group": self.no_group,
            "empty_groups": self.empty_groups,
            "not_whole": self.not_whole,
            "boxes": boxes,
            "notes": self.notes,
        })
    }
}
