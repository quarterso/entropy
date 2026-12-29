//! What a column is like, and what is odd about it.

use crate::sheet::{Cells, Column, nothing, short};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub count: usize,
    pub missing: usize,
    pub least: f64,
    pub most: f64,
    pub mean: f64,
    /// The spread of the values, as of a sample.
    pub spread: f64,
    pub middle: f64,
    /// How many values lie in each of 32 equal steps from the least to the most.
    pub bars: Vec<u32>,
    /// How many different words, for a column of words.
    pub words: usize,
    /// How many different values, for a column of numbers, counted up to 101. A column of a few codes (-1 and 1 for pass and
    /// fail) can be the groups of a chart.
    pub values: usize,
    /// What a person should look at, in words.
    pub odd: Vec<String>,
}

pub fn summary(c: &Column) -> Summary {
    let v = match &c.cells {
        Cells::Numbers(v) => v,
        Cells::Words { rows, words } => {
            // N/A and the other words for nothing are missing here too, as `entropy missing` counts them.
            let none: Vec<bool> = words.iter().map(|w| nothing(w.trim())).collect();
            let missing = rows.iter().filter(|r| none[**r as usize]).count();
            return Summary { count: rows.len() - missing, missing, words: none.iter().filter(|n| !**n).count(), ..Summary::default() };
        }
    };
    let mut s = Summary { least: f64::INFINITY, most: f64::NEG_INFINITY, ..Summary::default() };
    // Welford's way keeps the digits that a plain sum of squares loses.
    let (mut mean, mut m2) = (0., 0.);
    for x in v.iter().copied().filter(|x| !x.is_nan()) {
        s.count += 1;
        (s.least, s.most) = (s.least.min(x), s.most.max(x));
        let d = x - mean;
        mean += d / s.count as f64;
        m2 += d * (x - mean);
    }
    // A cell that holds something that is no number is not empty. It is counted on its own below.
    s.missing = (v.len() - s.count).saturating_sub(c.odd);
    let mut seen = std::collections::HashSet::new();
    for x in v.iter().filter(|x| x.is_finite()) {
        seen.insert(if *x == 0. { 0f64.to_bits() } else { x.to_bits() });
        if seen.len() > 100 {
            break;
        }
    }
    s.values = seen.len();
    if s.count == 0 {
        return Summary { missing: s.missing, odd: vec![if c.odd > 0 { format!("No cell is a number: {} hold something else.", c.odd) } else { "The column is empty.".into() }], ..Summary::default() };
    }
    (s.mean, s.spread) = (mean, if s.count > 1 { (m2 / (s.count - 1) as f64).sqrt() } else { 0. });
    let mut sorted: Vec<f64> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    let half = |v: &mut Vec<f64>| { let n = v.len(); let (low, m, _) = v.select_nth_unstable_by(n / 2, f64::total_cmp); if n % 2 == 0 { (low.iter().copied().fold(f64::NEG_INFINITY, f64::max) + *m) / 2. } else { *m } };
    s.middle = half(&mut sorted);
    s.bars = vec![0; 32];
    let wide = s.most - s.least;
    if wide > 0. {
        v.iter().filter(|x| !x.is_nan()).for_each(|x| s.bars[(((x - s.least) / wide * 32.) as usize).min(31)] += 1);
    }
    let plural = |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    if s.missing > 0 {
        s.odd.push(format!("{} of {} cells {} empty.", s.missing, v.len(), if s.missing == 1 { "is" } else { "are" }));
    }
    if c.odd > 0 {
        s.odd.push(format!("{}.", plural(c.odd, "cell is not a number", "cells are not numbers")));
    }
    // The standard deviation of a sample needs two values. With one it is not known, and the 0 shown is no measured 0.
    if s.count == 1 {
        s.odd.push("Only 1 value, so the standard deviation is not known: it needs at least 2.".into());
    }
    if wide == 0. && s.count > 1 {
        s.odd.push(format!("All values are {}.", short(s.least)));
    } else {
        // Values that follow a trend, such as a cooling curve, are not held against all others: the first of a falling curve
        // lie far above the rest and are no fault. Each is held against a running median of five instead.
        let pts: Vec<(usize, f64)> = v.iter().copied().enumerate().filter(|x| !x.1.is_nan()).collect();
        let trend = trended(&pts);
        if trend {
            let n = pts.len();
            // The first and the last value have no neighbours on one side, and are not judged.
            let res: Vec<(usize, f64)> = (1..n - 1).map(|i| { let h = 2.min(i).min(n - 1 - i); let mut w: Vec<f64> = pts[i - h..=i + h].iter().map(|p| p.1).collect(); w.sort_by(f64::total_cmp); (pts[i].0, pts[i].1 - w[h]) }).collect();
            // The noise from second differences: a smooth trend leaves almost nothing in them, and noise of deviation σ leaves
            // a deviation of √6 σ. The steep part of a curve, where the median is the value itself, does not shrink it.
            let mut d2: Vec<f64> = pts.windows(3).map(|w| (w[0].1 - 2. * w[1].1 + w[2].1).abs()).collect();
            let robust = 1.4826 * half(&mut d2) / 6f64.sqrt();
            if robust > 0. {
                let out: Vec<&(usize, f64)> = res.iter().filter(|x| x.1.abs() > 5. * robust).collect();
                if let Some(first) = out.first().filter(|_| out.len() * 20 < res.len()) {
                    s.odd.push(format!("The values follow a trend, so each is held against the median of it and its neighbours. {} apart from it by more than 5 times the noise, the first at row {}: {}.", plural(out.len(), "value stands", "values stand"), first.0 + 1, short(v[first.0])));
                }
            }
        }
        // Far out: more than 12 times the usual distance from the middle. That is rare even for long tails.
        let mut said_far = trend;
        let m = s.middle;
        let mut off: Vec<f64> = sorted.iter().map(|x| (x - m).abs()).collect();
        let usual = half(&mut off);
        if usual > 0. {
            let far = v.iter().filter(|x| (*x - m).abs() > 12. * usual).count();
            if far > 0 && far * 50 < s.count {
                said_far = true;
                s.odd.push(format!("{} far from all others (more than 12 times the median deviation).", plural(far, "value is", "values are")));
            }
        }
        // Outside the fences of Tukey: more than 1.5 times the interquartile range below the lower or above the upper quartile.
        // The same values are not named twice: what is far from all others by the first rule is said by that rule.
        if sorted.len() >= 8 && !said_far {
            sorted.sort_by(f64::total_cmp);
            let at = |p: f64| { let k = p * (sorted.len() - 1) as f64; let (lo, hi) = (k.floor() as usize, k.ceil() as usize); sorted[lo] + (sorted[hi] - sorted[lo]) * (k - lo as f64) };
            let (q1, q3) = (at(0.25), at(0.75));
            let (low, high) = (q1 - 1.5 * (q3 - q1), q3 + 1.5 * (q3 - q1));
            let out: Vec<usize> = v.iter().enumerate().filter(|(_, x)| !x.is_nan() && (**x < low || **x > high)).map(|(i, _)| i).collect();
            if !out.is_empty() && out.len() * 4 < s.count {
                let first = out[0];
                s.odd.push(format!("{} outside 1.5 × the interquartile range from the quartiles ({} to {}), the first at row {}: {}.", plural(out.len(), "value is", "values are"), short(low), short(high), first + 1, short(v[first])));
            }
        }
        // A sensor that hangs gives the same number for a long time, and other numbers before or after.
        let (mut run, mut best, mut at) = (1usize, 1usize, 0usize);
        for i in 1..v.len() {
            run = if v[i] == v[i - 1] { run + 1 } else { 1 };
            if run > best {
                (best, at) = (run, i + 1 - run);
            }
        }
        // Where it does not stand still it has to move all the time, or it is only a value that is set in steps.
        let same = v.windows(2).filter(|w| w[0] == w[1]).count() + 1 - best;
        if best >= 50 && best * 20 > v.len() && best * 10 < v.len() * 9 && same * 4 < v.len() - best {
            s.odd.push(format!("The value did not change from {} for {best} rows, starting at row {}. The sensor may have stopped.", short(v[at]), at + 1));
        }
    }
    s
}

/// Whether the values move with the row order: Spearman's rank correlation with the row number is over 0.5 in size.
fn trended(pts: &[(usize, f64)]) -> bool {
    let n = pts.len();
    if n < 8 {
        return false;
    }
    let mut at: Vec<usize> = (0..n).collect();
    at.sort_by(|a, b| pts[*a].1.total_cmp(&pts[*b].1));
    // Values that are alike share the mean of their ranks.
    let mut rank = vec![0.; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && pts[at[j + 1]].1 == pts[at[i]].1 {
            j += 1;
        }
        at[i..=j].iter().for_each(|k| rank[*k] = (i + j) as f64 / 2.);
        i = j + 1;
    }
    let m = (n - 1) as f64 / 2.;
    let (mut xy, mut xx, mut yy) = (0., 0., 0.);
    for (k, r) in rank.iter().enumerate() {
        let (a, b) = (k as f64 - m, r - m);
        (xy, xx, yy) = (xy + a * b, xx + a * a, yy + b * b);
    }
    yy > 0. && (xy / (xx * yy).sqrt()).abs() > 0.5
}

/// What is odd about a column that should only rise, such as the time.
pub fn steps(v: &[f64]) -> Vec<String> {
    let d: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).filter(|d| !d.is_nan()).collect();
    if d.len() < 3 {
        return vec![];
    }
    let mut out = vec![];
    let back = d.iter().filter(|d| **d < 0.).count();
    if back > 0 {
        out.push(format!("The value goes backward {back} {}.", if back == 1 { "time" } else { "times" }));
    }
    let still = d.iter().filter(|d| **d == 0.).count();
    if still > 0 {
        out.push(format!("{still} {} the same value as the row before.", if still == 1 { "row has" } else { "rows have" }));
    }
    let mut s = d.clone();
    let n = s.len();
    let usual = *s.select_nth_unstable_by(n / 2, f64::total_cmp).1;
    let gaps: Vec<(usize, f64)> = v.windows(2).enumerate().filter(|(_, w)| usual > 0. && w[1] - w[0] > usual * 5.).map(|(i, w)| (i, w[1] - w[0])).collect();
    if let Some(g) = gaps.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
        out.push(format!("{} {} in the data. The longest is {} at {}.", gaps.len(), if gaps.len() == 1 { "gap" } else { "gaps" }, short(g.1), short(v[g.0])));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(v: Vec<f64>) -> Column {
        Column { name: "x".into(), unit: String::new(), cells: Cells::Numbers(v), odd: 0, dates: false }
    }

    #[test]
    fn a_reading_of_40_among_20s_is_named_as_an_outlier_with_its_rule() {
        let mut v: Vec<f64> = (0..20).map(|i| 20. + 0.15 * (f64::from(i) * 1.7).sin()).collect();
        v[10] = 40.;
        let s = summary(&col(v));
        assert!(s.odd.iter().any(|o| o.contains("outside 1.5 × the interquartile range") && o.contains("row 11")), "{:?}", s.odd);
        // A column that is whole has none.
        let whole: Vec<f64> = (0..20).map(|i| 20. + 0.15 * (f64::from(i) * 1.7).sin()).collect();
        assert!(!summary(&col(whole)).odd.iter().any(|o| o.contains("interquartile")));
    }

    #[test]
    fn the_numbers_are_those_of_nist() {
        // NIST's NumAcc4: large numbers with a small spread, certified mean 10000000.2 and deviation 0.1.
        let mut v = vec![10_000_000.2];
        v.extend((0..1000).map(|i| if i % 2 == 0 { 10_000_000.1 } else { 10_000_000.3 }));
        let s = summary(&col(v));
        assert!((s.mean - 10_000_000.2).abs() < 1e-6 && (s.spread - 0.1).abs() < 1e-7, "{s:?}");
        assert_eq!((s.count, s.bars.iter().sum::<u32>()), (1001, 1001));
    }

    #[test]
    fn odd_things_are_said() {
        let mut v: Vec<f64> = (0..1000).map(|i| (f64::from(i) * 0.1).sin()).collect();
        v[500] = 1e6;
        v[3] = f64::NAN;
        assert_eq!(summary(&col(v)).odd, ["1 of 1000 cells is empty.", "1 value is far from all others (more than 12 times the median deviation)."]);
        let mut v: Vec<f64> = (0..1000).map(|i| (f64::from(i) * 0.1).sin()).collect();
        v[200..400].fill(0.5);
        assert_eq!(summary(&col(v)).odd, ["The value did not change from 0.5 for 200 rows, starting at row 201. The sensor may have stopped."]);
        assert_eq!(summary(&col(vec![2.; 9])).odd, ["All values are 2."]);
        assert!(summary(&col((0..700).map(|i| f64::from(i / 100)).collect())).odd.is_empty(), "steps are no fault");
        assert!(summary(&col((0..500).map(f64::from).collect())).odd.is_empty());
        let mut t: Vec<f64> = (0..100).map(|i| f64::from(i) * 0.01).collect();
        t[50..].iter_mut().for_each(|x| *x += 1.);
        assert_eq!(steps(&t), ["1 gap in the data. The longest is 1.01 at 0.49."]);
        assert!(steps(&(0..100).map(f64::from).collect::<Vec<_>>()).is_empty());
    }

    #[test]
    fn the_middle_of_an_even_count_lies_between_the_two_in_the_middle() {
        // NIST, Engineering Statistics Handbook 1.3.5.1: for an even number of values the median is the mean of the
        // two middle ones. https://www.itl.nist.gov/div898/handbook/eda/section3/eda351.htm
        assert_eq!(summary(&col(vec![1., 2., 3., 4.])).middle, 2.5);
        assert_eq!(summary(&col(vec![4., f64::NAN, 1., 10., 2.])).middle, 3.);
        assert_eq!(summary(&col(vec![7., 1.])).middle, 4.);
        assert_eq!(summary(&col(vec![3., 1., 2.])).middle, 2.);
        assert_eq!(summary(&col(vec![5.])).middle, 5.);
    }

    #[test]
    fn a_cell_that_is_no_number_is_not_empty_and_n_a_is() {
        // 12 numbers, 2 blanks and 3 times OVLD: 2 empty and 3 no number. It said 5 empty and 3 no number.
        let sheet = |t: &str| crate::sheet::Sheet::read(t.as_bytes()).unwrap();
        let s = summary(&sheet("t,v\n1,1\n2,2\n3,3\n4,4\n5,5\n6,6\n7,7\n8,8\n9,9\n10,10\n11,11\n12,12\n13,\n14,\n15,OVLD\n16,OVLD\n17,OVLD\n").columns[1]);
        assert_eq!((s.count, s.missing), (12, 2));
        assert_eq!(s.odd, ["2 of 17 cells are empty.", "3 cells are not numbers."]);
        // Three words, of which N/A says that there is none.
        let s = summary(&sheet("n,r\n1,pass\n2,N/A\n3,fail\n4,\n5,pass\n").columns[1]);
        assert_eq!((s.count, s.missing, s.words), (3, 2, 2));
    }

    #[test]
    fn a_cooling_curve_is_no_outlier_and_a_spike_on_it_is() {
        // The tester's finding: the first readings of the cooling example lie far above the rest, which is the curve and no
        // fault. Tukey's fences over all values called six of them outliers.
        let sheet = |t: &str| crate::sheet::Sheet::read(t.as_bytes()).unwrap();
        let text = crate::sample::SAMPLES.iter().find(|s| s.id == "cooling").unwrap().text();
        let s = summary(&sheet(&text).columns[1]);
        assert!(s.odd.is_empty(), "{:?}", s.odd);
        // A reading of 60 in the middle of it, where the curve is at about 30, is named.
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        lines[61] = format!("{},60", lines[61].split(',').next().unwrap());
        let s = summary(&sheet(&lines.join("\n")).columns[1]);
        assert!(s.odd.iter().any(|o| o.contains("follow a trend") && o.contains("1 value stands apart") && o.contains("row 61: 60")), "{:?}", s.odd);
        // A falling line is a trend with nothing odd.
        assert!(summary(&col((0..200).map(|i| 100. - f64::from(i) * 0.3).collect())).odd.is_empty());
    }

    #[test]
    fn one_value_has_no_standard_deviation_and_says_so() {
        // The sample standard deviation divides by n - 1: of one value it is not known. It was shown as 0, as if the
        // value had been measured many times alike.
        let s = summary(&col(vec![f64::NAN, 5., f64::NAN]));
        assert_eq!(s.count, 1);
        assert!(s.odd.iter().any(|o| o.contains("standard deviation is not known")), "{:?}", s.odd);
        // Two values that are alike do have a measured 0.
        let s = summary(&col(vec![5., 5.]));
        assert_eq!(s.spread, 0.);
        assert!(!s.odd.iter().any(|o| o.contains("standard deviation")), "{:?}", s.odd);
        // The sample deviation, not that of the population: of 2, 4, 4, 4, 5, 5, 7, 9 it is √(32/7), not 2.
        assert!((summary(&col(vec![2., 4., 4., 4., 5., 5., 7., 9.])).spread - (32f64 / 7.).sqrt()).abs() < 1e-12);
    }
}
