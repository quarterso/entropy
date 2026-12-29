//! What a model learns may not hang on the unit that a column is written in.

use std::sync::atomic::AtomicBool;

use quarter_learn::{Column, Contest, Kind, Split, Values, contest};

fn numbers(name: &str, v: &[f64]) -> Column {
    Column { name: name.into(), values: Values::Numbers(v.to_vec()) }
}

/// Numbers by chance that are the same each time (xorshift64, Marsaglia 2003, https://doi.org/10.18637/jss.v008.i14).
struct Chance(u64);

impl Chance {
    fn part(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn good(c: &Contest, kind: Kind) -> f64 {
    c.trials.iter().find(|t| t.kind == kind).unwrap().score.good
}

/// R² is 1 - Σ(y - told)² / Σ(y - mean)². With y and told both in another unit, both sums change by the same
/// factor, so R² stays. Here the unit changes by a power of two, which changes no digit of any number: a charge in
/// coulombs, and the same in units of 2^-30 C (about a nanocoulomb).
#[test]
fn the_unit_of_what_is_told_does_not_change_how_good_a_model_is() {
    let n = 600;
    let mut d = Chance(0x9e37_79b9_7f4a_7c15);
    let volts: Vec<f64> = (0..n).map(|_| d.part() * 10.).collect();
    let farads: Vec<f64> = (0..n).map(|_| 1. + d.part() * 3.).collect();
    // q = C V, with a little that nothing explains.
    let large: Vec<f64> = (0..n).map(|i| farads[i] * volts[i] + 0.3 * (d.part() - 0.5)).collect();
    let small: Vec<f64> = large.iter().map(|q| q * 2f64.powi(-30)).collect();
    let from = ["volts".to_string(), "farads".to_string()];
    let go = |q: &[f64]| contest(&[numbers("volts", &volts), numbers("farads", &farads), numbers("charge", q)], "charge", &from, &Split::Mixed, &AtomicBool::new(false), &|_| {}).unwrap().unwrap();
    let (a, b) = (go(&large), go(&small));
    for kind in [Kind::Line, Kind::Tree, Kind::Forest, Kind::Boosted, Kind::Net] {
        assert!(good(&a, kind) > 0.9, "{kind:?} learns the large one: {}", good(&a, kind));
        assert!((good(&a, kind) - good(&b, kind)).abs() < 1e-9, "{kind:?}: R² is {} in coulombs and {} in small units", good(&a, kind), good(&b, kind));
    }
}
