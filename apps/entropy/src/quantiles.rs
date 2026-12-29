//! Percentiles and quantiles of one column (job 51). One definition is used, and it is always said: type 7, the linear
//! interpolation between the closest ranks. It is the default of R and NumPy and what Excel's PERCENTILE.INC does, so a
//! number here can be held against those. Other definitions (type 6, type 1, ...) give other numbers for few values.

/// What is computed, for the answer and the page.
pub const DEFINITION: &str = "Type 7: linear interpolation between the closest ranks. For n sorted values the p-th percentile sits at rank 1 + (n - 1) p / 100, and between two ranks it is the lower value plus the fraction of the rank beyond it times the step to the next value. This is the default of R and NumPy and Excel's PERCENTILE.INC";

/// The p-th percentile (p from 0 to 100) of values that are sorted, type 7. Empty values or a p outside 0 to 100: None.
pub fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() || !(0. ..=100.).contains(&p) {
        return None;
    }
    let at = (sorted.len() - 1) as f64 * p / 100.;
    let (lo, hi) = (at.floor() as usize, at.ceil() as usize);
    Some(sorted[lo] + (sorted[hi] - sorted[lo]) * (at - lo as f64))
}

/// The numbers of a column in order, and how many cells were not numbers or were blank.
pub fn sorted(v: &[f64]) -> (Vec<f64>, usize) {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    let left = v.len() - s.len();
    (s, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By hand with h = (n - 1) p / 100 + 1: for 15 20 35 40 50 the 25th is rank 2 (20), the 40th rank 2.6 (20 + 0.6 · 15 = 29,
    /// the value Wikipedia gives for PERCENTILE.INC), the 90th rank 4.6 (40 + 0.6 · 10 = 46). For 1 2 3 4 the median is rank 2.5.
    #[test]
    fn type_seven_by_hand() {
        let v = [15., 20., 35., 40., 50.];
        let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-12, "{a:?} {b}");
        near(percentile(&v, 0.), 15.);
        near(percentile(&v, 25.), 20.);
        near(percentile(&v, 40.), 29.);
        near(percentile(&v, 50.), 35.);
        near(percentile(&v, 75.), 40.);
        near(percentile(&v, 90.), 46.);
        near(percentile(&v, 100.), 50.);
        let w = [1., 2., 3., 4.];
        near(percentile(&w, 50.), 2.5);
        near(percentile(&w, 25.), 1.75);
        near(percentile(&w, 90.), 3.7);
        near(percentile(&[7.], 33.), 7.);
        assert_eq!(percentile(&[], 50.), None);
        assert_eq!(percentile(&v, 101.), None);
        assert_eq!(percentile(&v, f64::NAN), None);
    }

    #[test]
    fn sorting_leaves_out_what_is_no_number_and_counts_it() {
        assert_eq!(sorted(&[3., f64::NAN, 1., f64::INFINITY, 2.]), (vec![1., 2., 3.], 2));
    }
}
