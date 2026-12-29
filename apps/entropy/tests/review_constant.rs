//! Review of entropy/most-used-3: a column that does not vary must be Not checked, never FAIL.
//!
//! Jarque-Bera in normality.rs works out the mean with one plain sum. For 30 copies of 0.1 that mean is one ulp off,
//! so every deviation is the same tiny number: skewness 1, excess kurtosis -2, JB = n / 3 = 10, p = exp(-5) = 0.0067.
//! The test then says FAIL "the values are not normal" for a column that does not vary at all. [5.0; 40] in the unit
//! tests sums exactly, which is why they did not see it.

use entropy::normality::{Judgement, normality};

#[test]
fn a_constant_column_of_tenths_is_not_called_not_normal() {
    for c in [0.1, 1.1, 2.54, 9.81, 12.345] {
        let v = vec![c; 30];
        let r = normality(&v).unwrap();
        assert!(matches!(r.judge(), Judgement::NotChecked(ref w) if w.contains("do not vary")), "{c} x 30: {:?} gives {:?}", r, r.judge());
    }
}
