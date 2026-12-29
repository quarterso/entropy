//! Filter a signal (job 87): low-pass, high-pass or band-pass, by a windowed sinc (Hamming). The filter is symmetric, so nothing
//! is delayed. Where it does not fit, at both ends of the recording, the cells are left blank.

use crate::cli::{fail, flags};
use crate::quality_cli::{label, open, positive};
use crate::sheet::short;
use crate::tidy::Raw;

/// A low-pass at `cut` (a share of the sample rate, below 0.5), with an odd number of weights whose sum is 1.
fn weights(cut: f64, taps: usize) -> Vec<f64> {
    let half = (taps / 2) as f64;
    let mut w: Vec<f64> = (0..taps).map(|i| {
        let x = i as f64 - half;
        let sinc = if x == 0. { 2. * cut } else { (std::f64::consts::TAU * cut * x).sin() / (std::f64::consts::PI * x) };
        sinc * (0.54 + 0.46 * (std::f64::consts::PI * x / half).cos())
    }).collect();
    let sum: f64 = w.iter().sum();
    w.iter_mut().for_each(|w| *w /= sum);
    w
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy filter FILE COLUMN (--time COLUMN | --rate R) (--low-pass F | --high-pass F | --band-pass F1,F2) --to NEW.csv";
    let (set, plain) = flags(args, &["--time", "--rate", "--low-pass", "--high-pass", "--band-pass", "--to"]);
    let ([file, column], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    crate::tidy_cli::free(Some(*to), file);
    let given = positive(&set, "--rate");
    let time = set.get("--time").copied();
    if given.is_some() == time.is_some() {
        fail(U);
    }
    let band = set.get("--band-pass").map(|b| {
        let ends: Vec<f64> = b.split(',').filter_map(|x| x.trim().parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.)).collect();
        match ends.as_slice() {
            [a, z] if a < z && b.split(',').count() == 2 => (*a, *z),
            _ => fail("--band-pass needs two frequencies, the lower one first, such as 10,50"),
        }
    });
    let (from, upto) = match (positive(&set, "--low-pass"), positive(&set, "--high-pass"), band) {
        (Some(f), None, None) => (None, Some(f)),
        (None, Some(f), None) => (Some(f), None),
        (None, None, Some((a, z))) => (Some(a), Some(z)),
        _ => fail(U),
    };
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(time).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = v.len();
    if n < 16 {
        println!("Not checked: {n} rows. At least 16 are needed.");
        return 5;
    }
    let mut times = None;
    let rate = match (ix.get(1), given) {
        (Some(i), _) => {
            let Some(t) = super::all_numbers(&s, *i) else { return 5 };
            let step = (t[n - 1] - t[0]) / (n - 1) as f64;
            if !(step > 0.) {
                println!("Not checked: {} does not increase.", s.columns[*i].name);
                return 5;
            }
            // Times that were written with few digits are up to a tenth of a step beside their place.
            if let Some(r) = (0..n).find(|r| (t[*r] - t[0] - *r as f64 * step).abs() > 0.1 * step) {
                println!("Not checked: the rows are not evenly spaced in time (row {} is more than a tenth of a step beside its place). Line them up with entropy align first.", r + 1);
                return 5;
            }
            times = Some(t);
            1. / step
        }
        (None, Some(r)) => r,
        _ => fail(U),
    };
    let top = rate / 2.;
    if from.into_iter().chain(upto).any(|f| f >= top) {
        println!("Not checked: a frequency is at or above half the sample rate ({}), and the recording holds nothing there.", short(top));
        return 5;
    }
    // The change from passed to stopped takes half of the narrowest part that has to be told apart, centred on the frequency.
    let room = [from, upto.map(|f| top - f), from.map(|f| top - f), upto, from.zip(upto).map(|(a, z)| z - a)].into_iter().flatten().fold(f64::INFINITY, f64::min);
    let need = 3.3 * rate / (0.5 * room);
    if !(need < n as f64 / 2.) {
        println!("Not checked: this filter needs {} rows for each value, and the recording has {n}. Take a longer recording, or a frequency farther from 0, from half the sample rate and from the other one.", short(need.ceil()));
        return 5;
    }
    let taps = (need.ceil() as usize) | 1;
    let half = taps / 2;
    if n.saturating_mul(taps) > 5_000_000_000 {
        println!("Not checked: {n} rows with {taps} weights are too much work here. Average the rows into longer steps first (entropy align --every).");
        return 5;
    }
    let mut w = match upto {
        Some(f) => weights(f / rate, taps),
        None => {
            // Everything as it is, less what a low-pass keeps.
            let mut all = vec![0.; taps];
            all[half] = 1.;
            all
        }
    };
    if let Some(f) = from {
        w.iter_mut().zip(weights(f / rate, taps)).for_each(|(w, l)| *w -= l);
    }
    let out: Vec<Option<f64>> = (0..n).map(|r| (r >= half && r + half < n).then(|| w.iter().zip(&v[r - half..]).map(|(w, x)| w * x).sum::<f64>())).collect();
    if out.iter().flatten().any(|x| !x.is_finite()) {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    let what = match (from, upto) {
        (None, Some(f)) => format!("low-pass {}", short(f)),
        (Some(f), None) => format!("high-pass {}", short(f)),
        (a, z) => format!("band-pass {} to {}", short(a.unwrap_or(0.)), short(z.unwrap_or(top))),
    };
    let c = &s.columns[ix[0]];
    let filtered = if c.unit.is_empty() { format!("{} filtered", c.name) } else { format!("{} filtered ({})", c.name, c.unit) };
    let first = match ix.get(1) {
        Some(i) if s.columns[*i].dates => format!("{} seconds since first", s.columns[*i].name),
        Some(i) => label(&s.columns[*i]),
        None => "row".to_string(),
    };
    let rows: Vec<Vec<String>> = (0..n).map(|r| {
        let at = times.as_ref().map_or_else(|| (r + 1).to_string(), |t| t[r].to_string());
        vec![at, v[r].to_string(), out[r].map(|x| x.to_string()).unwrap_or_default()]
    }).collect();
    let note = format!("{} of {} through a {what} filter ({taps} weights, sample rate {})", c.name, crate::tidy_cli::base(file), short(rate));
    let text = Raw { names: vec![first, label(c), filtered], rows, delim: ',', history: vec![], unended: false }.write(Some((&note, true)));
    crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    let per = ix.get(1).map_or("in the unit of --rate".to_string(), |i| {
        let t = &s.columns[*i];
        if t.dates { "in Hz".to_string() } else if t.unit.is_empty() { format!("per unit of {}", t.name) } else { format!("per {}", t.unit) }
    });
    println!("Wrote {to}: {note}.");
    println!("Frequencies are {per}. The change from passed to stopped is {} wide, centred on each frequency, where half the height is left. Beyond it a wave is passed or stopped to within about 0.5 %.", short(0.5 * room));
    println!("Nothing is delayed. The first and last {half} rows are blank, because the filter reaches past the ends there.");
    0
}
