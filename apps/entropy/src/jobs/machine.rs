//! Machine performance (job 103): Cm and Cmk of parts made one after the other in a short run, and of a machine with several
//! states (spindles, cavities, nests) given with --by. Each state is judged on its own, and the machine is as good as its worst.

use crate::cli::{fail, flags};
use crate::dist::norm_cdf;
use crate::groups::p_value;
use crate::quality::mean_sd;
use crate::quality_cli::{label, num, open, positive};
use crate::sheet::{nothing, short};

/// The fewest parts of a state that are judged, and what is usually asked for of a machine.
const ENOUGH: usize = 50;
const REQUIRED: f64 = 1.67;

/// Why the values of a state do not carry an index, if anything does.
fn doubt(v: &[f64]) -> Option<String> {
    if v.len() < ENOUGH {
        return Some(format!("{} values, and {ENOUGH} in a row are the least from which a machine is judged", v.len()));
    }
    let runs = crate::quality2::runs_about_median(v);
    if let Some(p) = runs.p.filter(|p| *p < 0.01) {
        let how = if runs.expected.is_some_and(|e| (runs.runs as f64) < e) { "drift or jump" } else { "go up and down" };
        return Some(format!("the values {how} in the order of the rows ({} runs about the median, {}), and a machine study needs a steady run", runs.runs, p_value(p)));
    }
    match crate::normality::jarque_bera(v) {
        Some((_, _, _, p)) if p < 0.01 => Some(format!("the values are clearly not normal (Jarque-Bera, {}), and Cmk assumes that they are", p_value(p))),
        Some(_) => None,
        None => Some("the values do not vary".into()),
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy machine FILE COLUMN [--least X] [--most Y] [--by STATE] [--required 1.67]";
    let (set, plain) = flags(args, &["--least", "--most", "--by", "--required"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let (least, most) = (num(&set, "--least"), num(&set, "--most"));
    let required = positive(&set, "--required").unwrap_or(REQUIRED);
    if least.is_none() && most.is_none() {
        fail("give --least, --most or both");
    }
    if least.zip(most).is_some_and(|(l, u)| l >= u) {
        fail("--least must be below --most");
    }
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(set.get("--by").copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    // The values of each state, in the order of the rows.
    let mut states: Vec<(String, Vec<f64>)> = vec![];
    match ix.get(1) {
        None => states.push(("all".into(), v)),
        Some(by) => {
            for (r, x) in v.iter().enumerate() {
                let w = s.group(&s.columns[*by], r).trim().to_string();
                if nothing(&w) {
                    println!("Not checked: row {} has no {}.", r + 1, s.columns[*by].name);
                    return 5;
                }
                match states.iter().position(|g| g.0 == w) {
                    Some(i) => states[i].1.push(*x),
                    None => states.push((w, vec![*x])),
                }
            }
        }
    }
    let several = ix.len() > 1;
    println!("Machine performance of {}, limits {} to {}.", label(&s.columns[ix[0]]), least.map_or("none".into(), short), most.map_or("none".into(), short));
    let (mut doubts, mut worst) = (vec![], (f64::INFINITY, String::new()));
    let (mut low, mut high, mut beyond, mut failed) = (f64::INFINITY, f64::NEG_INFINITY, 0., vec![]);
    for (name, v) in &states {
        let n = v.len() as f64;
        let (mean, sd) = mean_sd(v);
        let why = doubt(v);
        let out = v.iter().filter(|x| least.is_some_and(|l| **x < l) || most.is_some_and(|u| **x > u)).count();
        let title = if several { format!("{} {name}", s.columns[*ix.last().unwrap_or(&0)].name) } else { "all values".into() };
        if super::flat(v) || !(sd > 0.) || !sd.is_finite() {
            println!("  {title}: {} values, mean {}. They do not vary, so there is no index.", v.len(), short(mean));
            doubts.push(format!("{title}: the values do not vary"));
            continue;
        }
        let sides = [least.map(|l| (mean - l) / (3. * sd)), most.map(|u| (u - mean) / (3. * sd))];
        let cmk = sides.iter().flatten().copied().fold(f64::INFINITY, f64::min);
        // Bissell's one-sided 95 % bound.
        let bound = cmk - 1.644_854 * (1. / (9. * n) + cmk * cmk / (2. * (n - 1.))).sqrt();
        let cm = least.zip(most).map_or(String::new(), |(l, u)| format!("Cm = {}, ", short((u - l) / (6. * sd))));
        println!("  {title}: {} values, mean {}, standard deviation {}, {cm}Cmk = {} (at least {} with 95 % confidence), {out} outside the limits", v.len(), short(mean), short(sd), short(cmk), short(bound));
        low = low.min(mean - 3. * sd);
        high = high.max(mean + 3. * sd);
        beyond += least.map_or(0., |l| norm_cdf((l - mean) / sd)) + most.map_or(0., |u| norm_cdf((mean - u) / sd));
        if cmk < worst.0 {
            worst = (cmk, title.clone());
        }
        match why {
            Some(w) => doubts.push(format!("{title}: {w}")),
            None if cmk < required => failed.push(title),
            None if out > 0 => doubts.push(format!("{title}: Cmk would be enough, but {out} of the values are outside the limits")),
            None => {}
        }
    }
    if several && low.is_finite() {
        println!("The machine with all its states: from {} to {} (the lowest mean less 3 standard deviations, and the highest plus 3).", short(low), short(high));
        if let Some((l, u)) = least.zip(most) {
            println!("  Cm of the machine = {}", short((u - l) / (high - low)));
        }
        if doubts.is_empty() {
            println!("  outside the limits by the normal curves: {} % of parts, when every state makes as many", short(100. * beyond / states.len() as f64));
        }
    }
    for d in &doubts {
        println!("Not checked: {d}.");
    }
    if !failed.is_empty() {
        println!("FAIL: Cmk is below {} for {}.", short(required), failed.join(", "));
        1
    } else if !doubts.is_empty() {
        5
    } else {
        println!("PASS: the smallest Cmk is {} ({}), at least {}.", short(worst.0), worst.1, short(required));
        println!("This is the machine in one short run. Material, tools, people and days are not in it: use entropy capability for the process.");
        0
    }
}
