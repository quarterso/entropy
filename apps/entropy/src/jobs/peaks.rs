//! Peaks of a signal: where they are, how high they stand above their surroundings, how wide they are and their area.
//! Prominence and the width at half of it are the definitions of SciPy (find_peaks, peak_widths).

use crate::cli::{fail, flags};
use crate::quality_cli::{label, num, open, positive};
use crate::sheet::short;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Peak {
    pub at: usize,
    pub x: f64,
    pub y: f64,
    pub prominence: f64,
    pub width: f64,
    /// Above the straight line between the two feet.
    pub area: f64,
}

/// Every top of `y` over a rising `x`. A flat top counts once, in its middle.
pub(super) fn find(x: &[f64], y: &[f64]) -> Vec<Peak> {
    let n = y.len();
    let mut out = vec![];
    let mut i = 1;
    while i + 1 < n {
        if y[i - 1] >= y[i] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < n && y[j + 1] == y[i] {
            j += 1;
        }
        if j + 1 < n && y[j + 1] < y[i] {
            let at = (i + j) / 2;
            out.push(measure(x, y, at));
        }
        i = j + 1;
    }
    out
}

/// The lowest point from `at` towards `step` before the signal rises above the peak.
fn foot(y: &[f64], at: usize, step: isize) -> usize {
    let (mut low, mut k) = (at, at as isize + step);
    while k >= 0 && (k as usize) < y.len() && y[k as usize] <= y[at] {
        if y[k as usize] < y[low] {
            low = k as usize;
        }
        k += step;
    }
    low
}

fn measure(x: &[f64], y: &[f64], at: usize) -> Peak {
    let (left, right) = (foot(y, at, -1), foot(y, at, 1));
    let prominence = y[at] - y[left].max(y[right]);
    let half = y[at] - prominence / 2.;
    // Where the signal comes down to half the prominence, between two points.
    let cross = |step: isize, end: usize| {
        let mut k = at;
        while k != end && y[k] > half {
            k = (k as isize + step) as usize;
        }
        if y[k] < half {
            let before = (k as isize - step) as usize;
            x[k] + (x[before] - x[k]) * (half - y[k]) / (y[before] - y[k])
        } else {
            x[k]
        }
    };
    let width = cross(1, right) - cross(-1, left);
    let base = |k: usize| y[left] + (y[right] - y[left]) * (x[k] - x[left]) / (x[right] - x[left]);
    let area = (left..right).map(|k| ((y[k] - base(k)) + (y[k + 1] - base(k + 1))) / 2. * (x[k + 1] - x[k])).sum();
    Peak { at, x: x[at], y: y[at], prominence, width, area }
}

/// The peaks with at least this prominence, and of two that are closer than `gap` in x only the higher one, in the order of x.
pub(super) fn chosen(all: Vec<Peak>, least: f64, gap: f64) -> Vec<Peak> {
    let mut tall: Vec<Peak> = all.into_iter().filter(|p| p.prominence >= least).collect();
    tall.sort_by(|a, b| b.y.total_cmp(&a.y));
    let mut kept: Vec<Peak> = vec![];
    for p in tall {
        if kept.iter().all(|k| (k.x - p.x).abs() >= gap) {
            kept.push(p);
        }
    }
    kept.sort_by_key(|p| p.at);
    kept
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy peaks FILE XCOLUMN YCOLUMN [--min-prominence P] [--min-gap D] [--valleys] [--to NEW.csv]";
    let valleys = args.iter().any(|a| a == "--valleys");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--valleys").cloned().collect();
    let (set, plain) = flags(&rest, &["--min-prominence", "--min-gap", "--to"]);
    let [file, xc, yc] = plain.as_slice() else { fail(U) };
    let to = set.get("--to").copied();
    crate::tidy_cli::free(to, file);
    let least = positive(&set, "--min-prominence");
    let gap = num(&set, "--min-gap").unwrap_or(0.);
    let Some((s, ix)) = open(file, &[xc.as_str(), yc.as_str()]) else { return 5 };
    let (Some(x), Some(y)) = (super::all_numbers(&s, ix[0]), super::all_numbers(&s, ix[1])) else { return 5 };
    if y.len() < 3 {
        println!("Not checked: {} rows. At least 3 are needed.", y.len());
        return 5;
    }
    if let Some(i) = x.windows(2).position(|w| w[1] <= w[0]) {
        println!("Not checked: {} does not rise at row {}. Sort by it first.", label(&s.columns[ix[0]]), i + 2);
        return 5;
    }
    let signed: Vec<f64> = if valleys { y.iter().map(|v| -v).collect() } else { y.clone() };
    let range = signed.iter().copied().fold(f64::MIN, f64::max) - signed.iter().copied().fold(f64::MAX, f64::min);
    let least = least.unwrap_or(range / 20.);
    let found = chosen(find(&x, &signed), least, gap);
    let what = if valleys { "valley" } else { "peak" };
    println!("{} {what}{} of {} with a prominence of at least {}{}.", found.len(), if found.len() == 1 { "" } else { "s" }, label(&s.columns[ix[1]]), short(least), if set.contains_key("--min-prominence") { "" } else { " (5 % of the range, since none was given)" });
    let shown: Vec<[String; 5]> = found.iter().map(|p| [short(p.x), short(if valleys { -p.y } else { p.y }), short(p.prominence), short(p.width), short(p.area)]).collect();
    if !shown.is_empty() {
        println!("  {:>12}  {:>12}  {:>12}  {:>12}  {:>12}", "at", "value", "prominence", "half width", "area");
        for r in &shown {
            println!("  {:>12}  {:>12}  {:>12}  {:>12}  {:>12}", r[0], r[1], r[2], r[3], r[4]);
        }
    }
    println!("Prominence: the height above the higher of the two feet. Width: at half the prominence. Area: above the straight line between the feet.");
    if let Some(to) = to {
        let unit = |i: usize| if s.columns[i].unit.is_empty() { String::new() } else { format!(" ({})", s.columns[i].unit) };
        let mut out = format!("at{x},value{y},prominence{y},half width{x},area\n", x = unit(ix[0]), y = unit(ix[1]));
        for r in &shown {
            out += &format!("{}\n", r.join(","));
        }
        crate::lists_out::write_new(std::path::Path::new(to), out.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}.");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_triangles_are_two_peaks_with_their_widths_and_areas() {
        let x: Vec<f64> = (0..9).map(f64::from).collect();
        let y = [0., 1., 2., 1., 0., 2., 4., 2., 0.];
        let p = chosen(find(&x, &y), 0.5, 0.);
        assert_eq!(p.iter().map(|p| (p.at, p.prominence, p.width, p.area)).collect::<Vec<_>>(), [(2, 2., 2., 4.), (6, 4., 2., 8.)]);
        assert_eq!(chosen(find(&x, &y), 3., 0.).len(), 1);
    }
}
