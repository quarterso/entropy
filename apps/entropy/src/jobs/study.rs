//! Gauge studies beside the crossed one of `grr`: with more factors (expanded), with parts that only one operator can read (nested,
//! for tests that destroy the part), and with shares that add up (job 110). And the gauge as a monitor of the process, after
//! Wheeler's Evaluating the Measurement Process (job 115).

use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value};
use crate::quality_cli::{label, open, positive};
use crate::sheet::{nothing, short};

/// A column that names things: the number of the thing in each row, and the names.
struct Factor {
    name: String,
    at: Vec<usize>,
    names: Vec<String>,
}

/// The readings and the factors of a study. None when something is missing (said).
fn read(file: &str, value: &str, factors: &[&str]) -> Option<(String, Vec<f64>, Vec<Factor>)> {
    let wanted: Vec<&str> = std::iter::once(value).chain(factors.iter().copied()).collect();
    let (s, ix) = open(file, &wanted)?;
    let v = super::all_numbers(&s, ix[0])?;
    let mut out = vec![];
    for i in &ix[1..] {
        let c = &s.columns[*i];
        if let Some(why) = s.merged(c) {
            println!("Not checked: {why}.");
            return None;
        }
        let (mut at, mut names) = (vec![], Vec::<String>::new());
        for r in 0..v.len() {
            let w = s.written(c, r).trim().to_string();
            if nothing(&w) {
                println!("Not checked: row {} has no {}.", r + 1, c.name);
                return None;
            }
            at.push(names.iter().position(|n| *n == w).unwrap_or_else(|| {
                names.push(w);
                names.len() - 1
            }));
        }
        if names.len() < 2 {
            println!("Not checked: {} has one value, {}. A study needs 2 or more.", c.name, names.first().map_or("", String::as_str));
            return None;
        }
        // A row Range or Average under the table is no part and no operator, as for grr. The parts come first.
        let hit = if out.is_empty() { crate::summary::among_parts(&names) } else { crate::summary::among_operators(&names) };
        if let Some(k) = hit {
            let row = at.iter().position(|a| *a == k).unwrap_or(0) + 1;
            println!("Not checked: {}.", crate::summary::said(row, &names[k], &c.name, if out.is_empty() { "a part" } else { "an operator" }));
            return None;
        }
        // One operator written as Ann and ann is no second operator, as for grr.
        if let Some((x, y)) = crate::quality2_cli::spelled_twice(&names) {
            println!("Not checked: \"{x}\" and \"{y}\" in {} differ only in capitals. Write them one way if they are the same.", c.name);
            return None;
        }
        out.push(Factor { name: c.name.clone(), at, names });
    }
    Some((label(&s.columns[ix[0]]), v, out))
}

/// The number of readings in each cell of the crossed factors, when all have the same. None is said.
fn balanced(f: &[Factor], rows: usize) -> Option<usize> {
    let cells: usize = f.iter().map(|f| f.names.len()).product();
    let mut seen = std::collections::HashMap::<Vec<usize>, usize>::new();
    (0..rows).for_each(|r| *seen.entry(f.iter().map(|f| f.at[r]).collect()).or_default() += 1);
    let most = seen.values().copied().max().unwrap_or(0);
    if seen.len() != cells || seen.values().any(|n| *n != most) {
        println!("Not checked: the study is not balanced. Every combination of {} needs the same number of readings, and {} of {cells} combinations have {most}.", f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "), seen.values().filter(|n| **n == most).count());
        return None;
    }
    if most < 2 {
        println!("Not checked: every combination was read once. The repeatability needs 2 readings or more of each.");
        return None;
    }
    Some(most)
}

fn mean(v: &[f64]) -> f64 {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    m + v.iter().map(|x| x - m).sum::<f64>() / v.len() as f64
}

/// A source of variation: its name, degrees of freedom, sum of squares, and its variance component before a negative one is cut.
struct Source {
    name: String,
    df: f64,
    ss: f64,
    part: bool,
    component: f64,
}

/// The analysis of variance of crossed random factors, `r` readings in each cell. The first factor is the part. The last source
/// is the repeatability. No interaction is pooled.
fn crossed(v: &[f64], f: &[Factor], r: usize) -> Vec<Source> {
    let k = f.len();
    let m = mean(v);
    let bits = |t: usize| t.count_ones();
    let within = |a: usize, b: usize| a & b == a;
    // For each set of factors, the sum of squares of its means about the mean of all.
    let raw: Vec<f64> = (0..1usize << k).map(|t| {
        if t == 0 {
            return 0.0_f64;
        }
        let mut sums = std::collections::BTreeMap::<Vec<usize>, (f64, f64)>::new();
        for (i, x) in v.iter().enumerate() {
            let e = sums.entry((0..k).filter(|j| t >> j & 1 == 1).map(|j| f[j].at[i]).collect()).or_default();
            e.0 += x - m;
            e.1 += 1.;
        }
        sums.values().map(|(s, n)| s * s / n).sum()
    }).collect();
    let last = (1usize << k) - 1;
    // From the readings of each cell about their own mean. As the total less the rest it would be the rounding of large sums where
    // every reading was copied, and a gauge without any repeatability would pass.
    let mut cells = std::collections::BTreeMap::<Vec<usize>, Vec<f64>>::new();
    for (i, x) in v.iter().enumerate() {
        cells.entry(f.iter().map(|f| f.at[i]).collect()).or_default().push(*x);
    }
    let error: f64 = cells.values().map(|c| { let own = mean(c); c.iter().map(|x| (x - own).powi(2)).sum::<f64>() }).sum();
    let sign = |a: usize, b: usize| -> f64 { if (bits(a) + bits(b)) % 2 == 0 { 1. } else { -1. } };
    let ss: Vec<f64> = (0..=last).map(|t| (0..=t).filter(|u| within(*u, t)).map(|u| sign(u, t) * raw[u]).sum::<f64>().max(0.)).collect();
    let df: Vec<f64> = (0..=last).map(|t| (0..k).filter(|j| t >> j & 1 == 1).map(|j| f[j].names.len() as f64 - 1.).product()).collect();
    let free = v.len() as f64 - f.iter().map(|f| f.names.len() as f64).product::<f64>();
    let ms: Vec<f64> = ss.iter().zip(&df).map(|(s, d)| s / d).collect();
    let mut out: Vec<Source> = vec![];
    let mut order: Vec<usize> = (1..=last).collect();
    order.sort_by_key(|t| (bits(*t), *t));
    for t in order {
        // The readings behind one mean of this set. The mean squares of the sets that hold it, with signs in turn, leave
        // its own part. The error falls out of that sum by itself, but for the set of all factors, where it is taken off.
        let behind = r as f64 * (0..k).filter(|j| t >> j & 1 == 0).map(|j| f[j].names.len() as f64).product::<f64>();
        let own: f64 = (t..=last).filter(|u| within(t, *u)).map(|u| sign(t, u) * ms[u]).sum::<f64>() - if t == last { error / free } else { 0. };
        out.push(Source { name: (0..k).filter(|j| t >> j & 1 == 1).map(|j| f[j].name.as_str()).collect::<Vec<_>>().join(" x "), df: df[t], ss: ss[t], part: t == 1, component: own / behind });
    }
    out.push(Source { name: "Repeatability".into(), df: free, ss: error, part: false, component: error / free });
    out
}

/// Parts that belong to one operator each. Err: why it is no such study.
fn nested(v: &[f64], part: &Factor, by: &Factor) -> Result<(Vec<Source>, usize), String> {
    let parts = part.names.len();
    let mut owner = vec![usize::MAX; parts];
    let mut cells: Vec<Vec<f64>> = vec![vec![]; parts];
    for (i, x) in v.iter().enumerate() {
        let (p, o) = (part.at[i], by.at[i]);
        if owner[p] != usize::MAX && owner[p] != o {
            return Err(format!("{} {} stands under two of {}. In a nested study every part belongs to one: give each part a name of its own, or leave out --nested when both read the same part", part.name, part.names[p], by.name));
        }
        owner[p] = o;
        cells[p].push(*x);
    }
    let ops = by.names.len();
    let r = cells[0].len();
    let each = parts / ops;
    if cells.iter().any(|c| c.len() != r) || (0..ops).any(|o| owner.iter().filter(|w| **w == o).count() != each) {
        return Err(format!("the study is not balanced. Every one of {} needs the same number of parts, and every part the same number of readings", by.name));
    }
    if r < 2 || each < 2 {
        return Err("a nested study needs 2 parts or more for each operator, and 2 readings or more of each part".into());
    }
    let m = mean(v);
    let pm: Vec<f64> = cells.iter().map(|c| mean(c) - m).collect();
    let om: Vec<f64> = (0..ops).map(|o| pm.iter().zip(&owner).filter(|x| *x.1 == o).map(|x| x.0).sum::<f64>() / each as f64).collect();
    let (pf, of, rf) = (each as f64, ops as f64, r as f64);
    let ss_o = pf * rf * om.iter().map(|x| x * x).sum::<f64>();
    let ss_p = rf * pm.iter().zip(&owner).map(|(x, o)| (x - om[*o]).powi(2)).sum::<f64>();
    let ss_e: f64 = cells.iter().zip(&pm).map(|(c, p)| c.iter().map(|x| (x - m - p).powi(2)).sum::<f64>()).sum();
    let (df_o, df_p, df_e) = (of - 1., of * (pf - 1.), of * pf * (rf - 1.));
    let (ms_o, ms_p, ms_e) = (ss_o / df_o, ss_p / df_p, ss_e / df_e);
    Ok((vec![
        Source { name: by.name.clone(), df: df_o, ss: ss_o, part: false, component: (ms_o - ms_p) / (pf * rf) },
        Source { name: format!("{} inside {}", part.name, by.name), df: df_p, ss: ss_p, part: true, component: (ms_p - ms_e) / rf },
        Source { name: "Repeatability".into(), df: df_e, ss: ss_e, part: false, component: ms_e },
    ], r))
}

/// Wheeler's four classes by the share of the variance that is the parts.
fn class(rho: f64) -> usize {
    [0.8, 0.5, 0.2].iter().position(|c| rho >= *c).unwrap_or(3)
}

const CLASS: [&str; 4] = ["First Class", "Second Class", "Third Class", "Fourth Class"];

pub(super) fn grrx(args: &[String]) -> i32 {
    const U: &str = "usage: entropy grrx FILE --value COLUMN --part COLUMN --by OPERATOR[,GAUGE[,LAB]] [--nested] [--tolerance T] [--sigmas 6]";
    let nest = args.iter().any(|a| a == "--nested");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--nested").cloned().collect();
    let (set, plain) = flags(&rest, &["--value", "--part", "--by", "--tolerance", "--sigmas"]);
    let ([file], Some(value), Some(part), Some(by)) = (plain.as_slice(), set.get("--value"), set.get("--part"), set.get("--by")) else { fail(U) };
    let others = super::listed(by, U);
    if others.len() > 3 || nest && others.len() != 1 {
        fail(if nest { "--nested takes one column in --by" } else { "--by takes up to 3 columns" });
    }
    let (tol, sigmas) = (positive(&set, "--tolerance"), positive(&set, "--sigmas").unwrap_or(6.));
    let factors: Vec<&str> = std::iter::once(*part).chain(others).collect();
    let Some((title, v, f)) = read(file, value, &factors) else { return 5 };
    let (table, r) = if nest {
        match nested(&v, &f[0], &f[1]) {
            Ok(t) => t,
            Err(why) => {
                println!("Not checked: {why}.");
                return 5;
            }
        }
    } else {
        let Some(r) = balanced(&f, v.len()) else { return 5 };
        (crossed(&v, &f, r), r)
    };
    let total_ss: f64 = table.iter().map(|t| t.ss).sum();
    let error = table.last().map_or(0., |t| t.ss);
    let big = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if !total_ss.is_finite() || !(error > 1e-24 * big * big * v.len() as f64) {
        println!("Not checked: the repeated readings are identical (or the numbers are too large), so the repeatability cannot be trusted. The gauge may be too coarse, or the readings were copied.");
        return 5;
    }
    println!("Gauge R&R ({}) of {title}: {} parts, {} readings, {r} of each.", if nest { "nested".to_string() } else { format!("{} crossed factors, every interaction kept", f.len()) }, f[0].names.len(), v.len());
    let cut = |c: f64| c.max(0.);
    let total: f64 = table.iter().map(|t| cut(t.component)).sum();
    let parts: f64 = table.iter().filter(|t| t.part).map(|t| cut(t.component)).sum();
    let gauge = total - parts;
    for t in &table {
        println!("  {}: SS {}, df {}, MS {}, variance {}, share {:.2} %", t.name, short(t.ss), short(t.df), short(t.ss / t.df), short(cut(t.component)), 100. * cut(t.component) / total);
    }
    for t in table.iter().filter(|t| t.component < 0.) {
        println!("note: the variance of {} came out negative ({}) and is set to 0.", t.name, short(t.component));
    }
    println!("  Gauge R&R: variance {}, share {:.2} %", short(gauge), 100. * gauge / total);
    println!("  Parts: variance {}, share {:.2} %", short(parts), 100. * parts / total);
    println!("The shares are of the variance and add up to 100 % (Wheeler's honest study). By the share of the parts the gauge is a {} monitor of these parts.", CLASS[class(parts / total)]);
    let study = 100. * (gauge / total).sqrt();
    println!("  %GRR of the study variation (a ratio of standard deviations, which do not add up): {study:.2} %");
    let of_tol = tol.map(|t| 100. * sigmas * gauge.sqrt() / t);
    if let Some(p) = of_tol {
        println!("  %GRR of the tolerance: {p:.2} % ({} sigmas)", short(sigmas));
    }
    if nest {
        println!("No part was read by two operators, so parts that are given to one operator and differ from the others count as the operator's. Deal them out at random from one even batch. A part that is destroyed by the test cannot be read again: its readings are of pieces taken as the same.");
    }
    let pct = of_tol.map_or(study, |t| t.max(study));
    let each = if nest { f[0].names.len() / f[1].names.len() } else { f[0].names.len() };
    if pct > 30. {
        println!("FAIL. {pct:.2} % is over 30 %.");
        1
    } else if pct >= 10. {
        println!("Not a PASS: {pct:.2} % is between 10 % and 30 %: may be acceptable, your decision.");
        5
    } else if each < 5 || v.len() < 20 {
        println!("Not checked: {pct:.2} % is under 10 %, but {each} parts{} and {} readings are too few to pass a gauge. This program passes one from 5 parts and 20 readings.", if nest { " for each operator" } else { "" }, v.len());
        5
    } else {
        println!("PASS. {pct:.2} % is under 10 %.");
        0
    }
}

/// The smallest step between two different readings.
fn step(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_unstable_by(f64::total_cmp);
    let big = s.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    s.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 1e-9 * big).fold(f64::INFINITY, f64::min)
}

pub(super) fn emp(args: &[String]) -> i32 {
    const U: &str = "usage: entropy emp FILE --value COLUMN --part COLUMN --operator COLUMN [--tolerance T] [--increment X]";
    let (set, plain) = flags(args, &["--value", "--part", "--operator", "--tolerance", "--increment"]);
    let ([file], Some(value), Some(part), Some(by)) = (plain.as_slice(), set.get("--value"), set.get("--part"), set.get("--operator")) else { fail(U) };
    let (tol, given) = (positive(&set, "--tolerance"), positive(&set, "--increment"));
    let Some((title, v, f)) = read(file, value, &[part, by]) else { return 5 };
    let Some(r) = balanced(&f, v.len()) else { return 5 };
    if r > crate::control::MOST {
        println!("Not checked: the ranges of {r} readings are not held against a limit here (the most is {}).", crate::control::MOST);
        return 5;
    }
    let (parts, ops) = (f[0].names.len(), f[1].names.len());
    let mut cells = vec![vec![vec![]; ops]; parts];
    for (i, x) in v.iter().enumerate() {
        cells[f[0].at[i]][f[1].at[i]].push(*x);
    }
    let g = match crate::quality::grr(&cells, tol, 6.) {
        Ok(g) => g,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("Evaluating the measurement process, {title}: {parts} parts, {ops} operators, {r} readings of each.");
    let mut doubts: Vec<String> = vec![];
    // The range chart: is the gauge the same for every part and operator?
    let range = |c: &[f64]| c.iter().fold(f64::NEG_INFINITY, |a, x| a.max(*x)) - c.iter().fold(f64::INFINITY, |a, x| a.min(*x));
    let ranges: Vec<Vec<f64>> = cells.iter().map(|p| p.iter().map(|c| range(c)).collect()).collect();
    let middle = ranges.iter().flatten().sum::<f64>() / (parts * ops) as f64;
    let top = middle * (1. + 3. * crate::control::D3[r - 2] / crate::control::D2[r - 2]);
    println!("  ranges: mean {}, upper limit {}", short(middle), short(top));
    for (p, row) in ranges.iter().enumerate() {
        for (o, x) in row.iter().enumerate() {
            if *x > top {
                doubts.push(format!("the range of {} {} by {} is {}, above the limit, so the gauge is not the same all the time", f[0].name, f[0].names[p], f[1].names[o], short(*x)));
            }
        }
    }
    // The error of a reading, and the step in which it is written.
    let sd = g.repeat.sqrt();
    let pe = 0.674_49 * sd;
    let inc = given.unwrap_or_else(|| step(&v));
    println!("  test-retest error {} (a standard deviation), probable error {}: half of the readings are nearer to the true value than that, without the bias", short(sd), short(pe));
    println!("  the readings should be written in steps of {} to {}; the step is {}{}", short(0.2 * pe), short(2. * pe), short(inc), if given.is_some() { "" } else { " (the smallest difference seen)" });
    if inc > 2. * pe * (1. + 1e-9) {
        doubts.push("the step of the readings is larger than twice the probable error, so rounding hides a part of the error. Write one more digit, or give the step with --increment".into());
    } else if inc < 0.2 * pe {
        println!("  the last digit is finer than the gauge can tell");
    }
    // Do the operators read differently?
    let free = if g.pooled { g.table[2].df + g.table[3].df } else { g.table[2].df };
    let under = if g.pooled { g.repeat } else { g.table[2].ms };
    let luck = f_luck(g.table[1].ms / under, g.table[1].df, free);
    let read: Vec<String> = f[1].names.iter().enumerate().map(|(o, n)| format!("{n} {}", short(mean(&cells.iter().flat_map(|p| p[o].iter().copied()).collect::<Vec<f64>>())))).collect();
    println!("  mean of each operator: {}. {}: {}", read.join(", "), p_value(luck), if luck < 0.05 { "they read differently" } else { "no difference is shown" });
    if !g.pooled {
        doubts.push(format!("the operators do not differ by the same amount on every part ({}), so one number for the gauge does not hold for all parts", p_value(g.p_int)));
    }
    // The share of the variance that is the parts: with the error alone, and with what the operators add.
    let rho = g.part / (g.part + g.repeat);
    let all = g.part / g.total;
    let (d1, k) = (g.table[0].df, (ops * r) as f64);
    let ratio = g.table[0].ms / g.repeat;
    let end = |luck: f64| { let x = ratio / super::t2::limit(&|f| f_luck(f, d1, free), luck, 1.); ((x - 1.) / (x - 1. + k)).max(0.) };
    // The interval holds where the parts are held against the error alone, so not with an interaction beside it.
    let ends = g.pooled.then(|| (end(0.025), end(0.975)));
    println!("Intraclass correlation {rho:.4} ({}), with the operators' bias {all:.4}.", ends.map_or("no interval, as the operators differ from part to part".to_string(), |(low, high)| format!("95 % interval {low:.4} to {high:.4}")));
    let words = ["loses less than 11 % of a signal of the process", "loses 11 % to 29 %", "loses 29 % to 55 %", "loses more than 55 %"];
    println!("  {} monitor: a chart of single readings {}.", CLASS[class(rho)], words[class(rho)]);
    if class(all) != class(rho) {
        println!("  With the operators' bias it is only a {} monitor. Take the bias out first.", CLASS[class(all)]);
    }
    if let Some(t) = tol {
        // The capability at which the share of the parts falls to 0.8, 0.5 and 0.2 when the process gets better and the gauge does not.
        let at = |c: f64| t / (6. * sd) * (1. - c).sqrt();
        println!("  It stays First Class up to a Cp of {}, Second up to {} and Third up to {}.", short(at(0.8)), short(at(0.5)), short(at(0.2)));
    }
    if let Some((low, high)) = ends.filter(|(low, high)| class(*low) != class(*high)) {
        doubts.push(format!("the class is not settled: the interval reaches from {} to {}. More parts would narrow it", CLASS[class(low)], CLASS[class(high)]));
    }
    println!("This holds for a process that makes parts like the ones in the study.");
    for d in &doubts {
        println!("Not checked: {d}.");
    }
    if doubts.is_empty() { 0 } else { 5 }
}
