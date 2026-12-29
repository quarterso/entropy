//! Analysis of a two-level experiment (job 89): the effect of each factor and of each pair, with their errors, the curvature
//! when there are centre runs, and new runs held against what the model says of them.

use crate::cli::{fail, flags};
use crate::groups::{p_value, t_for, t_luck};
use crate::quality_cli::open;
use crate::sheet::short;

/// A factor by its two settings.
struct Ends {
    low: f64,
    high: f64,
}

impl Ends {
    /// -1 at the low setting, 1 at the high one, 0 in the middle.
    fn code(&self, v: f64) -> Option<f64> {
        let half = (self.high - self.low) / 2.;
        if v == self.low {
            Some(-1.)
        } else if v == self.high {
            Some(1.)
        } else if (v - (self.low + half)).abs() <= 1e-9 * half {
            Some(0.)
        } else {
            None
        }
    }
}

/// The codes of a run, and whether it stands at the centre. None: neither a corner nor the centre.
fn place(ends: &[Ends], v: &[f64]) -> Option<(Vec<f64>, bool)> {
    let c = ends.iter().zip(v).map(|(e, v)| e.code(*v)).collect::<Option<Vec<f64>>>()?;
    let zeros = c.iter().filter(|x| **x == 0.).count();
    if zeros == 0 { Some((c, false)) } else if zeros == c.len() { Some((c, true)) } else { None }
}

/// What stands in the column of a term for one run.
#[derive(Clone, Copy)]
enum Term {
    Mean,
    One(usize),
    Pair(usize, usize),
    Curve,
}

impl Term {
    fn at(self, codes: &[f64], centre: bool) -> f64 {
        match self {
            Term::Mean => 1.,
            Term::One(i) => codes[i],
            Term::Pair(i, j) => codes[i] * codes[j],
            Term::Curve => f64::from(u8::from(centre)),
        }
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy effects FILE YCOLUMN --on A,B[,C...] [--confirm NEWRUNS.csv]";
    let (set, plain) = flags(args, &["--on", "--confirm"]);
    let ([file, y], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let on = super::listed(on, U);
    let k = on.len();
    if k > 8 {
        fail("at most 8 factors");
    }
    let wanted: Vec<&str> = std::iter::once(y.as_str()).chain(on.iter().copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let mut cols: Vec<Vec<f64>> = vec![];
    for i in &ix {
        let Some(v) = super::all_numbers(&s, *i) else { return 5 };
        cols.push(v);
    }
    let names: Vec<String> = ix.iter().map(|i| s.columns[*i].name.clone()).collect();
    let n = cols[0].len();
    if let Some(j) = cols.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", names[j]);
        return 5;
    }
    let ends: Vec<Ends> = cols[1..].iter().map(|c| Ends { low: c.iter().copied().fold(f64::INFINITY, f64::min), high: c.iter().copied().fold(f64::NEG_INFINITY, f64::max) }).collect();
    let mut runs: Vec<(Vec<f64>, bool)> = vec![];
    for r in 0..n {
        let v: Vec<f64> = cols[1..].iter().map(|c| c[r]).collect();
        let Some(p) = place(&ends, &v) else {
            println!("Not checked: row {} is neither at the ends of all factors nor at the centre of all. This is for two levels with centre runs; for three levels use entropy optimum.", r + 1);
            return 5;
        };
        runs.push(p);
    }
    let centres = runs.iter().filter(|r| r.1).count();
    let label = |t: Term| match t {
        Term::Mean => "mean of the corners".to_string(),
        Term::One(i) => names[i + 1].clone(),
        Term::Pair(i, j) => format!("{}:{}", names[i + 1], names[j + 1]),
        Term::Curve => "curvature (centre less corners)".to_string(),
    };
    let mut asked = vec![Term::Mean];
    asked.extend((0..k).map(Term::One));
    asked.extend((0..k).flat_map(|i| (i + 1..k).map(move |j| Term::Pair(i, j))));
    if centres > 0 {
        asked.push(Term::Curve);
    }
    // A pair whose column is that of an earlier term, or its mirror, cannot be told from it.
    let mut terms: Vec<Term> = vec![];
    let mut x: Vec<Vec<f64>> = vec![];
    let mut mixed: Vec<String> = vec![];
    // The term that was kept, the one that is mixed up with it, and whether it is its mirror.
    let mut twins: Vec<(usize, Term, f64)> = vec![];
    for t in asked {
        let c: Vec<f64> = runs.iter().map(|r| t.at(&r.0, r.1)).collect();
        let twin = x.iter().position(|e| e.iter().zip(&c).all(|(a, b)| a == b) || e.iter().zip(&c).all(|(a, b)| *a == -b));
        match twin {
            Some(i) => {
                if matches!(t, Term::One(_)) || matches!(terms[i], Term::Mean) {
                    println!("Not checked: in these runs {} cannot be told from {}, so neither has an effect of its own.", label(t), label(terms[i]));
                    return 5;
                }
                twins.push((i, t, if x[i] == c { 1. } else { -1. }));
                mixed.push(format!("{} = {}", label(terms[i]), label(t)));
            }
            None => {
                terms.push(t);
                x.push(c);
            }
        }
    }
    let q = terms.len();
    let fit = match super::lsq::solve(&x, &cols[0]) {
        Ok(f) if n >= q => f,
        Ok(_) => {
            println!("Not checked: {n} runs cannot give {q} numbers.");
            return 5;
        }
        Err(j) => {
            println!("Not checked: the runs do not tell {} from the terms before it. Runs may be missing from the design.", label(terms[j]));
            return 5;
        }
    };
    let says = |codes: &[f64], centre: bool| -> f64 { terms.iter().zip(&fit.b).map(|(t, b)| t.at(codes, centre) * b).sum() };
    let sse: f64 = runs.iter().zip(&cols[0]).map(|(r, y)| (y - says(&r.0, r.1)).powi(2)).sum();
    let middle = cols[0].iter().sum::<f64>() / n as f64;
    let sst: f64 = cols[0].iter().map(|y| (y - middle).powi(2)).sum();
    if !sst.is_finite() || !sse.is_finite() {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    // From low to high is two steps of the code.
    let steps = |i: usize| if matches!(terms[i], Term::One(_) | Term::Pair(..)) { 2.0_f64 } else { 1. };
    let effect = |i: usize| steps(i) * fit.b[i];
    let df = (n - q) as f64;
    let exact = sse <= 1e-20 * sst;
    println!("{}: {n} runs, {centres} at the centre. An effect is the change of {} from the low to the high setting.", names[0], names[0]);
    mixed.iter().for_each(|m| println!("  cannot be told apart in these runs: {m}"));
    if !mixed.is_empty() {
        println!("Each of those effects is the sum (or the difference) of the terms named with it.");
    }
    println!("  {} {}", label(Term::Mean), short(fit.b[0]));
    let mut var = None;
    if n > q && !exact {
        let v = sse / df;
        var = Some(v);
        for i in 1..q {
            let e = effect(i);
            let se = steps(i) * (v * fit.inv[i][i]).sqrt();
            println!("  {}: effect {}, std error {}, t = {}, {}", label(terms[i]), short(e), short(se), short(e / se), p_value(t_luck(e / se, df)));
        }
        println!("Residual standard deviation {} on {} degrees of freedom.", short(v.sqrt()), short(df));
    } else {
        if let Some(i) = (1..q).find(|i| matches!(terms[*i], Term::Curve)) {
            println!("  {}: {}, not tested", label(terms[i]), short(fit.b[i]));
        }
        // No run is left over to measure the scatter. Lenth: most effects are nothing, and their middle size is the scatter.
        let at: Vec<usize> = (1..q).filter(|i| !matches!(terms[*i], Term::Curve)).collect();
        let mut sizes: Vec<f64> = at.iter().map(|i| effect(*i).abs()).collect();
        sizes.sort_by(f64::total_cmp);
        let first = 1.5 * crate::tidy::median(&sizes);
        let small: Vec<f64> = sizes.iter().copied().filter(|e| *e < 2.5 * first).collect();
        let error = if small.is_empty() { 0. } else { 1.5 * crate::tidy::median(&small) };
        let largest = sizes.last().copied().unwrap_or(0.);
        if n > q || at.len() < 7 || !(error > 1e-9 * largest) {
            at.iter().for_each(|i| println!("  {}: effect {}", label(terms[*i]), short(effect(*i))));
            println!("Not checked: {}, so it is not known which effects are more than scatter. Repeat some runs.", if n > q { "the repeated runs are identical" } else { "no run is left over to measure the scatter" });
            return 5;
        }
        let d = at.len() as f64 / 3.;
        for i in &at {
            let t = effect(*i) / error;
            println!("  {}: effect {}, t = {}, {}", label(terms[*i]), short(effect(*i)), short(t), p_value(t_luck(t, d)));
        }
        println!("No run is left over, so the scatter is Lenth's pseudo standard error {}: it holds when most effects are nothing.", short(error));
    }
    println!("Products of three or more factors are taken as nothing. The errors need runs that were made in a random order and scatter alike.");
    let Some(new) = set.get("--confirm") else { return 0 };
    let Some(var) = var else {
        println!("Not checked: the new runs, because the experiment gives no measure of scatter to hold them against. Repeat some runs.");
        return 5;
    };
    let Some((c, cx)) = open(new, &wanted) else { return 5 };
    let mut fresh: Vec<Vec<f64>> = vec![];
    for (i, was) in cx.iter().zip(&ix) {
        if crate::mixed::in_brackets(&c.columns[*i]) != crate::mixed::in_brackets(&s.columns[*was]) {
            println!("Not checked: {} is in another unit in {new}.", c.columns[*i].name);
            return 5;
        }
        let Some(v) = super::all_numbers(&c, *i) else { return 5 };
        fresh.push(v);
    }
    if fresh[0].is_empty() {
        println!("Not checked: {new} has no runs.");
        return 5;
    }
    // The model was made of these runs, so they agree with it whatever the parts do. In another order they are the same runs.
    let sorted = |c: &[Vec<f64>]| {
        let mut rows: Vec<Vec<f64>> = (0..c[0].len()).map(|r| c.iter().map(|v| v[r]).collect()).collect();
        rows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        rows
    };
    if sorted(&fresh) == sorted(&cols) {
        println!("Not checked: {new} holds the runs of the experiment itself. A confirmation needs runs that were made after it.");
        return 5;
    }
    let t95 = t_for(0.05, df);
    let (mut outside, mut open_rows) = (0usize, 0usize);
    println!("New runs against the model (95 % prediction interval of one run):");
    for r in 0..fresh[0].len() {
        let v: Vec<f64> = fresh[1..].iter().map(|c| c[r]).collect();
        let Some((codes, centre)) = place(&ends, &v).filter(|p| !p.1 || centres > 0) else {
            println!("  row {}: Not checked, it is at no corner{} of the experiment", r + 1, if centres > 0 { " and not at the centre" } else { "" });
            open_rows += 1;
            continue;
        };
        // Which of two terms that are mixed up has the effect makes no difference only where they go together as in the experiment.
        if let Some((i, t, _)) = twins.iter().find(|(i, t, sign)| t.at(&codes, centre) != sign * terms[*i].at(&codes, centre)) {
            println!("  row {}: Not checked, the experiment cannot tell {} from {}, and here they part", r + 1, label(terms[*i]), label(*t));
            open_rows += 1;
            continue;
        }
        let z: Vec<f64> = terms.iter().map(|t| t.at(&codes, centre)).collect();
        let lean: f64 = (0..q).map(|i| (0..q).map(|j| z[i] * fit.inv[i][j] * z[j]).sum::<f64>()).sum();
        let (f, half) = (says(&codes, centre), t95 * (var * (1. + lean)).sqrt());
        let inside = (fresh[0][r] - f).abs() <= half;
        outside += usize::from(!inside);
        println!("  row {}: {} measured, {} expected, interval {} to {}: {}", r + 1, short(fresh[0][r]), short(f), short(f - half), short(f + half), if inside { "inside" } else { "OUTSIDE" });
    }
    if outside > 0 {
        println!("The model is not confirmed: {outside} of {} new runs outside. One in twenty falls outside by chance.", fresh[0].len());
        1
    } else if open_rows > 0 {
        5
    } else {
        println!("The new runs agree with the model.");
        0
    }
}
