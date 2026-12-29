//! What a fit says besides its numbers: each number's unit, and for a decay the time it takes to fall by a factor e.

use crate::sheet::short;

/// The unit of the number `i` of a model, from the units of the x and the y column. Empty when it is not known.
pub fn unit_of(model: &str, i: usize, x: &str, y: &str) -> String {
    match (model, i) {
        ("Exponential", 0 | 2) | ("Line", 0) => y.to_string(),
        ("Exponential", 1) if !x.is_empty() => format!("1/{x}"),
        ("Line", 1) if !x.is_empty() && !y.is_empty() => format!("{y}/{x}"),
        _ => String::new(),
    }
}

/// "Time constant τ = −1/b" and its value, for an exponential that decays or grows: 14.2 min when b is −0.0704 per min.
pub fn time_constant(model: &str, numbers: &[f64], x: &str) -> Option<(&'static str, String)> {
    let b = *numbers.get(1).filter(|b| model == "Exponential" && **b != 0. && b.is_finite())?;
    let tau = -1. / b;
    // Three digits say all that a fit knows.
    let tau = format!("{:.2e}", tau).parse::<f64>().unwrap_or(tau);
    Some(("Time constant τ = −1/b", if x.is_empty() { short(tau) } else { format!("{} {x}", short(tau)) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cooling_curve_says_its_time_constant_and_the_unit_of_each_number() {
        assert_eq!(unit_of("Exponential", 0, "min", "°C"), "°C");
        assert_eq!(unit_of("Exponential", 1, "min", "°C"), "1/min");
        assert_eq!(unit_of("Exponential", 2, "min", "°C"), "°C");
        assert_eq!(unit_of("Exponential", 1, "", "°C"), "", "no unit on x, none for b");
        assert_eq!(unit_of("Line", 1, "mm", "N"), "N/mm");
        let (label, v) = time_constant("Exponential", &[68., -1. / 14.2, 21.5], "min").unwrap();
        assert_eq!(label, "Time constant τ = −1/b");
        assert_eq!(v, "14.2 min");
        assert_eq!(time_constant("Exponential", &[68., 0., 21.5], "min"), None, "b = 0 is no decay");
        assert_eq!(time_constant("Line", &[1., 2.], "min"), None);
        assert_eq!(time_constant("Exponential", &[68., -2., 1.], "").unwrap().1, "0.5");
    }
}
