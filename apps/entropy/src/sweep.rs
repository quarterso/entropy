//! A table that is sorted by its time, frequency or position, with one step far larger than the usual one. Rows that are not in the
//! file break no limit, so such a table passes when no gap rule was given. What is said from here changes no result.

use crate::rules::beyond;
use crate::sheet::short;

/// A step of more than this many usual ones is far larger.
const FAR: f64 = 5.;
/// With fewer steps there is no usual one.
const LEAST: usize = 4;

/// From one row that has a value to the next one. Rows are counted from 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub from: usize,
    pub to: usize,
    pub size: f64,
}

impl Step {
    /// "1050 s, between row 434 (4330) and row 435 (5380)"
    pub fn words(&self, unit: &str, value: impl Fn(usize) -> String) -> String {
        let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
        format!("{}{unit}, between row {} ({}) and row {} ({})", short(self.size), self.from + 1, value(self.from), self.to + 1, value(self.to))
    }
}

/// The steps of a sorted column that are far larger than the usual one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Holes {
    pub count: usize,
    pub largest: Step,
    /// The step in the middle of all of them. With `ratio` it is a share of the value: 0.06 for steps of 6 %.
    pub usual: f64,
    pub ratio: bool,
    /// A gap rule that every other step keeps and that each of these breaks. None where one number cannot do both.
    pub allow: Option<f64>,
}

fn middle(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    let n = s.len();
    *s.select_nth_unstable_by(n / 2, f64::total_cmp).1
}

/// How far the steps usually are from the one in the middle, as a share of it.
fn uneven(v: &[f64]) -> f64 {
    let m = middle(v);
    middle(&v.iter().map(|x| (x - m).abs()).collect::<Vec<_>>()) / m
}

/// The holes of a column that only rises or only falls. None for one that is not sorted, or where no step is far larger. Rows at
/// one value are one point of the sweep. A sweep whose steps grow with the value (10, 20, 50, 100) is judged by ratios.
pub fn holes(v: &[f64]) -> Option<Holes> {
    let there: Vec<(usize, f64)> = v.iter().copied().enumerate().filter(|x| x.1.is_finite()).collect();
    if !there.windows(2).all(|w| w[0].1 <= w[1].1) && !there.windows(2).all(|w| w[0].1 >= w[1].1) {
        return None;
    }
    let steps: Vec<(Step, f64)> = there.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| (Step { from: w[0].0, to: w[1].0, size: (w[1].1 - w[0].1).abs() }, (w[1].1 / w[0].1).ln().abs())).collect();
    if steps.len() < LEAST {
        return None;
    }
    let (sizes, ratios): (Vec<f64>, Vec<f64>) = steps.iter().map(|s| (s.0.size, s.1)).unzip();
    let ratio = there.iter().all(|x| x.1 > 0.) && uneven(&ratios) < uneven(&sizes);
    let of = if ratio { &ratios } else { &sizes };
    let usual = middle(of);
    if !(usual > 0.) {
        return None;
    }
    let far = |i: &usize| of[*i] > FAR * usual;
    let all = 0..steps.len();
    let largest = all.clone().filter(far).max_by(|a, b| of[*a].total_cmp(&of[*b]))?;
    let smallest = all.clone().filter(far).map(|i| sizes[i]).fold(f64::INFINITY, f64::min);
    let allow = beyond(all.clone().filter(|i| !far(i)).map(|i| sizes[i]).fold(0., f64::max), true);
    Some(Holes { count: all.filter(far).count(), largest: steps[largest].0, usual: if ratio { usual.exp_m1() } else { usual }, ratio, allow: (allow < smallest).then_some(allow) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 30, 34, 38 ... 990 in steps of 4, then 1405, 1409, 1413. 990 is row 241 (960 / 4 + 1), the step is 415, and no other one is over 4.
    #[test]
    fn a_hole_in_an_even_sweep_is_found_both_ways() {
        let mut v: Vec<f64> = (0..=240).map(|i| 30. + 4. * f64::from(i)).collect();
        assert_eq!(holes(&v), None, "an even sweep has none");
        v.extend([1405., 1409., 1413.]);
        let h = holes(&v).unwrap();
        assert_eq!((h.count, h.largest, h.usual, h.ratio, h.allow), (1, Step { from: 240, to: 241, size: 415. }, 4., false, Some(4.)));
        assert_eq!(h.largest.words("MHz", |i| short(v[i])), "415 MHz, between row 241 (990) and row 242 (1405)");
        // From the top to the bottom: 1413, 1409, 1405, 990.
        v.reverse();
        assert_eq!(holes(&v).unwrap().largest, Step { from: 2, to: 3, size: 415. });
    }

    /// 1, 3, 10, 30 ... 30000 has steps of 2, 7, 20, 70 ... 20000. The one in the middle is 200 and the last 100 times that, and
    /// nothing is missing: each value is about 3 times the one before.
    /// Steps of 10 %: 100 x 1.1^k. Without k = 11 to 20 the step from k = 10 to 21 is 11 usual ones, and later steps are larger than it is.
    #[test]
    fn steps_that_grow_with_the_value_are_no_holes() {
        assert_eq!(holes(&[1., 3., 10., 30., 100., 300., 1000., 3000., 10_000., 30_000.]), None);
        let at = |k: i32| 100. * 1.1f64.powi(k);
        let v: Vec<f64> = (0..=10).chain(21..=60).map(at).collect();
        let h = holes(&v).unwrap();
        assert!(h.ratio && (h.usual - 0.1).abs() < 1e-9 && h.count == 1, "{h:?}");
        assert_eq!((h.largest.from, h.largest.to), (10, 11));
        // 100 x 1.1^21 - 100 x 1.1^10 is 480.6, and the last step, 100 x (1.1^60 - 1.1^59), is 2768: no one gap rule tells them apart.
        assert_eq!(h.allow, None);
    }

    /// Three readings at each temperature are one step. A blank row is passed over, and a column that goes back is no sweep.
    #[test]
    fn repeats_blanks_and_unsorted_columns() {
        let v: Vec<f64> = [-40., -20., 0., 20., 40., 160., 180.].iter().flat_map(|t| [*t; 3]).collect();
        // 40 is in rows 13 to 15 and 160 from row 16 on. The step is 120, and the usual one 20.
        let h = holes(&v).unwrap();
        assert_eq!((h.largest, h.usual, h.allow), (Step { from: 14, to: 15, size: 120. }, 20., Some(20.)));
        assert_eq!(holes(&[0., 1., f64::NAN, 2., 3., 9., 10.]).unwrap().largest, Step { from: 4, to: 5, size: 6. });
        assert_eq!(holes(&[0., 1., 2., 3., 9., 8.]), None);
        assert_eq!(holes(&[0., 1., 2., 9.]), None, "three steps have no usual one");
        assert_eq!(holes(&[5., 5., 5.]), None);
        assert_eq!(holes(&[]), None);
    }
}
