//! Bootstrap interval of a mean, median or standard deviation, and a randomisation test of two groups (job 64). The test
//! goes through every way to deal the values into the two groups when there are few enough, and else through seeded shuffles.

use super::Draws;
use crate::cli::{fail, flags};
use crate::groups::p_value;
use crate::quality_cli::{label, open, share};
use crate::sheet::{nothing, short};

const DRAWN: usize = 9999;
/// The most ways to deal that are all gone through.
const EVERY: f64 = 200_000.;
const MOST: usize = 20_000;

#[derive(Clone, Copy, PartialEq)]
enum Stat {
    Mean,
    Median,
    Sd,
}

impl Stat {
    fn name(self) -> &'static str {
        match self {
            Stat::Mean => "mean",
            Stat::Median => "median",
            Stat::Sd => "standard deviation",
        }
    }

    /// The statistic of the values, which may be put in another order.
    fn of(self, v: &mut [f64]) -> f64 {
        let n = v.len() as f64;
        let mean = |v: &[f64]| v.iter().sum::<f64>() / n;
        match self {
            Stat::Mean => mean(&*v),
            Stat::Median => {
                v.sort_by(f64::total_cmp);
                crate::tidy::median(v)
            }
            Stat::Sd => {
                let m = mean(&*v);
                (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.)).sqrt()
            }
        }
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy resample FILE COLUMN [--stat mean|median|sd] [--level 95%] [--by GROUP] [--seed N]";
    let (set, plain) = flags(args, &["--stat", "--level", "--by", "--seed"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let stat = match set.get("--stat").copied().unwrap_or("mean") {
        "mean" => Stat::Mean,
        "median" => Stat::Median,
        "sd" => Stat::Sd,
        _ => fail("--stat is mean, median or sd"),
    };
    let seed = super::whole(&set, "--seed").unwrap_or(1);
    let by = set.get("--by").copied();
    if by.is_some() && set.contains_key("--level") {
        fail("--level is for the interval of one column, and is not used with --by");
    }
    let level = if set.contains_key("--level") { share(&set, "--level") } else { 0.95 };
    if !(0.5..=0.999).contains(&level) {
        fail("--level is from 50% to 99.9%");
    }
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(by).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let name = label(&s.columns[ix[0]]);
    if v.len() > MOST {
        println!("Not checked: {} values, and {MOST} are the most here. Take a sample with entropy sample.", v.len());
        return 5;
    }
    if super::flat(&v) {
        println!("Not checked: {name} does not vary.");
        return 5;
    }
    let Some(g) = ix.get(1) else { return interval(&name, v, stat, level, seed) };
    let mut groups: Vec<(String, Vec<f64>)> = vec![];
    for (r, x) in v.iter().enumerate() {
        let w = s.group(&s.columns[*g], r).trim().to_string();
        if nothing(&w) {
            println!("Not checked: row {} has no {}.", r + 1, s.columns[*g].name);
            return 5;
        }
        match groups.iter().position(|q| q.0 == w) {
            Some(i) => groups[i].1.push(*x),
            None if groups.len() == 2 => {
                println!("Not checked: {} has more than two groups, and this test compares two.", s.columns[*g].name);
                return 5;
            }
            None => groups.push((w, vec![*x])),
        }
    }
    let [a, b] = groups.as_slice() else {
        println!("Not checked: {} has one group, and this test compares two.", s.columns[*g].name);
        return 5;
    };
    test(&name, a, b, stat, seed)
}

fn interval(name: &str, mut v: Vec<f64>, stat: Stat, level: f64, seed: u64) -> i32 {
    let n = v.len();
    if n < 10 {
        println!("Not checked: {n} values. At least 10 are needed (this program's own choice): fewer do not show the shape that is drawn from.");
        return 5;
    }
    let seen = stat.of(&mut v);
    let mut draws = Draws(seed);
    let mut again: Vec<f64> = vec![];
    let mut one = vec![0.; n];
    for _ in 0..DRAWN {
        for x in one.iter_mut() {
            *x = v[draws.below(n)];
        }
        again.push(stat.of(&mut one));
    }
    again.sort_by(f64::total_cmp);
    let mean = again.iter().sum::<f64>() / DRAWN as f64;
    let error = (again.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (DRAWN - 1) as f64).sqrt();
    // The k-th smallest of 9999, with k = 10000 times the share below.
    let place = |p: f64| again[((p * (DRAWN + 1) as f64).round() as usize).clamp(1, DRAWN) - 1];
    let tail = (1. - level) / 2.;
    println!("{name}: {} {}, {n} values.", stat.name(), short(seen));
    if !(place(1. - tail) > place(tail)) {
        println!("Not checked: nearly every sample gives the same {}, because many values repeat, so the bootstrap cannot say how uncertain it is.", stat.name());
        return 5;
    }
    println!("  bootstrap standard error {}", short(error));
    println!("  {} % interval {} to {}", short(level * 100.), short(place(tail)), short(place(1. - tail)));
    println!("Percentile bootstrap, {DRAWN} samples with replacement (seed {seed}). With few values it is somewhat too narrow, and it needs values that are independent.");
    0
}

fn test(name: &str, a: &(String, Vec<f64>), b: &(String, Vec<f64>), stat: Stat, seed: u64) -> i32 {
    let (na, nb) = (a.1.len(), b.1.len());
    let n = na + nb;
    if na < 2 || nb < 2 {
        println!("Not checked: a group with one value. Each needs at least 2.");
        return 5;
    }
    // The ways to choose which values stand in the first group.
    let ways = (0..na.min(nb)).fold(1.0_f64, |w, i| if w > 1e15 { w } else { w * (n - i) as f64 / (i + 1) as f64 }).round();
    // Of two groups of one size every deal has its mirror, so the smallest chance is two ways.
    let fewest = if na == nb { 2. } else { 1. };
    if fewest / ways >= 0.05 {
        println!("Not checked: {na} and {nb} values can be dealt in only {} ways, so no result could reach 5 %.", short(ways));
        return 5;
    }
    let pool: Vec<f64> = a.1.iter().chain(&b.1).copied().collect();
    let size = pool.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    let apart = |x: &mut [f64], y: &mut [f64]| stat.of(y) - stat.of(x);
    let seen = apart(&mut a.1.clone(), &mut b.1.clone());
    // Equal differences that were summed in another order count as equal.
    let as_far = |d: f64| d.abs() >= seen.abs() - 1e-9 * size;
    let (mut x, mut y): (Vec<f64>, Vec<f64>) = (Vec::with_capacity(na), Vec::with_capacity(nb));
    let exact = ways <= EVERY;
    let p = if exact {
        let mut far = 0usize;
        let mut pick: Vec<usize> = (0..na).collect();
        loop {
            x.clear();
            y.clear();
            let mut next = 0;
            for (i, v) in pool.iter().enumerate() {
                if next < na && pick[next] == i {
                    x.push(*v);
                    next += 1;
                } else {
                    y.push(*v);
                }
            }
            far += usize::from(as_far(apart(&mut x, &mut y)));
            // The next choice in the order of a dictionary.
            let Some(i) = (0..na).rev().find(|i| pick[*i] < nb + i) else { break };
            pick[i] += 1;
            for j in i + 1..na {
                pick[j] = pick[j - 1] + 1;
            }
        }
        far as f64 / ways
    } else {
        let mut draws = Draws(seed);
        let mut order = pool.clone();
        let mut far = 0usize;
        for _ in 0..DRAWN {
            for i in (1..n).rev() {
                order.swap(i, draws.below(i + 1));
            }
            x.clear();
            y.clear();
            x.extend_from_slice(&order[..na]);
            y.extend_from_slice(&order[na..]);
            far += usize::from(as_far(apart(&mut x, &mut y)));
        }
        (far + 1) as f64 / (DRAWN + 1) as f64
    };
    println!("{name}: {} of {} ({nb} values) less that of {} ({na} values): {}", stat.name(), b.0, a.0, short(seen));
    if exact {
        println!("Randomisation test over all {} ways to deal the values: {}", short(ways), p_value(p));
    } else {
        println!("Randomisation test over {DRAWN} shuffles (seed {seed}): {}", p_value(p));
    }
    println!("p is the share of the deals whose difference is at least as large, to either side. It asks whether the groups could be one, and needs values that are independent.");
    if p < 0.05 {
        println!("A difference is shown at 5 %.");
        1
    } else {
        println!("No difference is shown at 5 %. That does not show that they are the same.");
        0
    }
}
