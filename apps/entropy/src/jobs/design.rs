//! Choosing a designed experiment (job 88): a full factorial, a fraction of it, a central composite or a Box-Behnken design. The
//! designs that fit the factors are listed with their runs, the one that answers the question with the fewest runs is taken,
//! and its run sheet is written in a random order.

use crate::cli::{fail, flags};
use crate::tidy::Raw;

struct Factor {
    name: String,
    low: (String, f64),
    high: (String, f64),
}

impl Factor {
    /// The setting at -1, 0 or 1.
    fn at(&self, code: i8) -> String {
        match code {
            -1 => self.low.0.clone(),
            1 => self.high.0.clone(),
            _ => {
                let m = self.low.1 + (self.high.1 - self.low.1) / 2.;
                // 0.15 and not 0.15000000000000002.
                format!("{m:.12e}").parse::<f64>().unwrap_or(m).to_string()
            }
        }
    }
}

/// A two-level design of 2^base runs. Column j is the product of the base factors in the bits of `made[j]`.
#[derive(Clone)]
struct Fraction {
    base: usize,
    made: Vec<u32>,
    /// The length of the shortest word of the defining relation. None: nothing is mixed up, a full factorial.
    resolution: Option<u32>,
}

impl Fraction {
    /// The best fraction of k factors in 2^base runs: the highest resolution, then the fewest words of that length.
    fn best(k: usize, base: usize) -> Option<Fraction> {
        let mut made: Vec<u32> = (0..base.min(k)).map(|j| 1 << j).collect();
        if k <= base {
            return (k == base).then_some(Fraction { base, made, resolution: None });
        }
        let extra = k - base;
        let pool: Vec<u32> = (1u32..1 << base).filter(|m| m.count_ones() >= 2).rev().collect();
        if extra > pool.len() {
            return None;
        }
        let mut pick: Vec<usize> = (0..extra).collect();
        let mut best: Option<(u32, usize, Vec<u32>)> = None;
        loop {
            let (mut shortest, mut count) = (u32::MAX, 0usize);
            for w in 1u32..1 << extra {
                let product = (0..extra).filter(|g| w >> g & 1 == 1).fold(0u32, |m, g| m ^ pool[pick[g]]);
                let long = product.count_ones() + w.count_ones();
                if long < shortest {
                    (shortest, count) = (long, 1);
                } else if long == shortest {
                    count += 1;
                }
            }
            if best.as_ref().is_none_or(|b| shortest > b.0 || shortest == b.0 && count < b.1) {
                best = Some((shortest, count, pick.iter().map(|i| pool[*i]).collect()));
            }
            let Some(i) = (0..extra).rev().find(|i| pick[*i] < pool.len() - extra + i) else { break };
            pick[i] += 1;
            for j in i + 1..extra {
                pick[j] = pick[j - 1] + 1;
            }
        }
        let (resolution, _, more) = best?;
        made.extend(more);
        Some(Fraction { base, made, resolution: Some(resolution) })
    }

    fn runs(&self) -> Vec<Vec<i8>> {
        (0..1u32 << self.base).map(|r| self.made.iter().map(|m| if (0..self.base).filter(|b| m >> b & 1 == 1 && r >> b & 1 == 0).count() % 2 == 1 { -1 } else { 1 }).collect()).collect()
    }

    /// The factors and pairs that this design cannot tell apart, in groups.
    fn mixed(&self, f: &[Factor]) -> Vec<String> {
        let k = f.len();
        let mut seen: Vec<(u32, Vec<String>)> = vec![];
        let singles = (0..k).map(|i| (self.made[i], f[i].name.clone()));
        let pairs = (0..k).flat_map(|i| (i + 1..k).map(move |j| (i, j))).map(|(i, j)| (self.made[i] ^ self.made[j], format!("{}:{}", f[i].name, f[j].name)));
        for (m, name) in singles.chain(pairs) {
            match seen.iter().position(|s| s.0 == m) {
                Some(i) => seen[i].1.push(name),
                None => seen.push((m, vec![name])),
            }
        }
        seen.into_iter().filter(|s| s.1.len() > 1).map(|s| s.1.join(" = ")).collect()
    }
}

fn roman(r: Option<u32>) -> String {
    match r {
        None => "full".into(),
        Some(r) => format!("resolution {}", ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII"].get(r as usize).copied().unwrap_or("above VIII")),
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy design NAME=LOW,HIGH NAME=LOW,HIGH [...] --goal screen|effects|optimum [--type factorial|fraction|composite|box-behnken] [--center N] [--replicates N] --seed N --to NEW.csv";
    let (set, plain) = flags(args, &["--goal", "--type", "--center", "--replicates", "--seed", "--to"]);
    let (Some(goal), Some(seed), Some(to)) = (set.get("--goal").copied(), super::whole(&set, "--seed"), set.get("--to")) else { fail(U) };
    let mut f: Vec<Factor> = vec![];
    for p in &plain {
        let Some((name, levels)) = p.split_once('=') else { fail(&format!("a factor is NAME=LOW,HIGH, not \"{p}\"")) };
        let name = name.trim().to_string();
        if name.is_empty() || ["run", "standard_order", "replicate", "point"].iter().any(|r| name.eq_ignore_ascii_case(r)) || f.iter().any(|g| g.name.eq_ignore_ascii_case(&name)) {
            fail(&format!("the factor name \"{name}\" is empty, taken by the sheet, or said twice"));
        }
        let ends: Vec<(String, f64)> = levels.split(',').filter_map(|l| l.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| (l.trim().to_string(), x))).collect();
        match (ends.as_slice(), levels.split(',').count()) {
            ([a, b], 2) if a.1 < b.1 => f.push(Factor { name, low: a.clone(), high: b.clone() }),
            _ => fail(&format!("{name} needs a low and a higher number, such as {name}=20,80. For words use entropy runsheet")),
        }
    }
    let k = f.len();
    if !(2..=8).contains(&k) {
        fail("from 2 to 8 factors can be planned here");
    }
    // Every two-level design of these factors, from the smallest.
    let two: Vec<Fraction> = (2..=k).filter_map(|base| Fraction::best(k, base)).collect();
    let clear = |least: u32| two.iter().find(|t| t.resolution.is_none_or(|r| r >= least));
    let Some(full) = two.last() else { fail(U) };
    let Some(pairs) = clear(5) else { fail(U) };
    let Some(alone) = clear(4) else { fail(U) };
    let behnken = (3..=5).contains(&k);
    let kind = match (set.get("--type").copied(), goal) {
        (None, "screen" | "effects") => "",
        (None, "optimum") => "composite",
        (Some("composite"), "optimum") => "composite",
        (Some("box-behnken"), "optimum") => {
            if !behnken {
                fail("a Box-Behnken design is made here for 3 to 5 factors");
            }
            "box-behnken"
        }
        (Some("factorial"), "screen" | "effects") => "factorial",
        (Some("fraction"), "screen" | "effects") => "fraction",
        (Some("factorial" | "fraction"), "optimum") => fail("two levels of each factor cannot show where a curve turns. For an optimum take composite or box-behnken"),
        (Some("composite" | "box-behnken"), "screen" | "effects") => fail("composite and box-behnken are for --goal optimum"),
        (Some(_), _) if ["screen", "effects", "optimum"].contains(&goal) => fail("--type is factorial, fraction, composite or box-behnken"),
        _ => fail("--goal is screen (which factors matter), effects (factors and their pairs) or optimum (where the best setting lies)"),
    };
    let surface = goal == "optimum";
    let centre = super::whole(&set, "--center").unwrap_or(if surface { 3 } else { 0 });
    let reps = super::whole(&set, "--replicates").unwrap_or(1);
    if centre > 100 || !(1..=100).contains(&reps) {
        fail("--center is up to 100, and --replicates from 1 to 100");
    }
    if surface && centre == 0 {
        fail("a design for an optimum needs --center 1 or more");
    }
    println!("Designs for {k} factors:");
    for t in &two {
        println!("  {} runs, two levels, {}", 1 << t.base, roman(t.resolution));
    }
    println!("  {} runs + centre, central composite", (1 << pairs.base) + 2 * k);
    if behnken {
        println!("  {} runs + centre, Box-Behnken", 2 * k * (k - 1));
    }
    let chosen = match (kind, goal) {
        ("factorial", _) => full,
        ("fraction", g) => {
            let least = if g == "screen" { 4 } else { 5 };
            // A fraction was asked for, so the full design does not count.
            let Some(t) = two.iter().find(|t| t.resolution.is_some_and(|r| r >= least)) else {
                println!("Not checked: no fraction of {k} factors keeps {} apart. Use the full factorial.", if g == "screen" { "single factors from pairs" } else { "pairs from pairs" });
                return 5;
            };
            t
        }
        (_, "screen") => alone,
        _ => pairs,
    };
    let why = match goal {
        "screen" => "the fewest runs in which no factor is mixed up with another factor or a pair",
        "effects" => "the fewest runs in which factors and pairs are all told apart",
        _ => "corners that tell pairs apart, and three levels of each factor for the curve",
    };
    let mut points: Vec<(&str, Vec<i8>)> = vec![];
    if kind == "box-behnken" {
        for i in 0..k {
            for j in i + 1..k {
                for (a, b) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    let mut p = vec![0; k];
                    (p[i], p[j]) = (a, b);
                    points.push(("edge", p));
                }
            }
        }
        println!("Taken: Box-Behnken. No run has all factors at an end, and the corners are not covered.");
    } else {
        points.extend(chosen.runs().into_iter().map(|p| ("corner", p)));
        if kind == "composite" {
            for i in 0..k {
                for a in [-1, 1] {
                    let mut p = vec![0; k];
                    p[i] = a;
                    points.push(("face", p));
                }
            }
            println!("Taken: central composite with points on the faces, so no run leaves the limits given ({why}).");
        } else {
            println!("Taken: {} runs, {}{}.", 1 << chosen.base, roman(chosen.resolution), if kind.is_empty() { format!(" ({why})") } else { String::new() });
        }
        for j in chosen.base..k {
            let of: Vec<&str> = (0..chosen.base).filter(|b| chosen.made[j] >> b & 1 == 1).map(|b| f[b].name.as_str()).collect();
            println!("  {} is set as the product of {}", f[j].name, of.join(", "));
        }
        let mixed = chosen.mixed(&f);
        mixed.iter().for_each(|m| println!("  cannot be told apart: {m}"));
        if mixed.is_empty() {
            println!("  factors and pairs are all told apart");
        }
    }
    let single = points.len();
    let mut rows: Vec<(usize, u64, &str, Vec<i8>)> = vec![];
    for r in 0..reps {
        rows.extend(points.iter().enumerate().map(|(i, p)| (i + 1, r + 1, p.0, p.1.clone())));
    }
    rows.extend((0..centre).map(|i| (single + 1, i + 1, "centre", vec![0; k])));
    let order = super::shuffle(rows.len(), seed);
    let mut names: Vec<String> = ["run", "standard_order", "replicate", "point"].map(String::from).to_vec();
    names.extend(f.iter().map(|f| f.name.clone()));
    let sheet: Vec<Vec<String>> = order.iter().enumerate().map(|(run, at)| {
        let (standard, replicate, point, codes) = &rows[*at];
        let mut row = vec![(run + 1).to_string(), standard.to_string(), replicate.to_string(), point.to_string()];
        row.extend(f.iter().zip(codes).map(|(f, c)| f.at(*c)));
        row
    }).collect();
    let text = Raw { names, rows: sheet, delim: ',', history: vec![], unended: false }.write(None);
    crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {} runs ({single} points x {reps}, {centre} at the centre), in a random order with seed {seed}.", rows.len());
    println!("Read the results with {}.", if surface { "entropy optimum" } else { "entropy effects" });
    0
}
