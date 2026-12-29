//! A randomised run sheet (job 90): every combination of the levels of the factors, as often as asked, in a random order.

use crate::cli::{fail, flags};
use crate::tidy::Raw;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy runsheet NAME=LEVEL,LEVEL[,..] [NAME=..] --seed N [--replicates N] --to NEW.csv";
    let (set, plain) = flags(args, &["--seed", "--replicates", "--to"]);
    let (Some(seed), Some(to)) = (super::whole(&set, "--seed"), set.get("--to")) else { fail(U) };
    let reps = super::whole(&set, "--replicates").unwrap_or(1);
    if plain.is_empty() || !(1..=1000).contains(&reps) {
        fail(U);
    }
    let mut factors: Vec<(String, Vec<String>)> = vec![];
    for p in &plain {
        let Some((name, levels)) = p.split_once('=') else { fail(&format!("a factor is NAME=LEVEL,LEVEL, not \"{p}\"")) };
        let name = name.trim().to_string();
        let levels: Vec<String> = levels.split(',').map(|l| l.trim().to_string()).collect();
        if name.is_empty() || ["run", "standard_order", "replicate"].iter().any(|r| name.eq_ignore_ascii_case(r)) || factors.iter().any(|f| f.0.eq_ignore_ascii_case(&name)) {
            fail(&format!("the factor name \"{name}\" is empty, taken by the sheet, or said twice"));
        }
        if levels.len() < 2 || levels.iter().any(String::is_empty) || (1..levels.len()).any(|i| levels[..i].contains(&levels[i])) {
            fail(&format!("{name} needs two or more different levels, none of them empty"));
        }
        factors.push((name, levels));
    }
    let mut combos: usize = 1;
    for f in &factors {
        combos = combos.checked_mul(f.1.len()).filter(|c| *c <= 10_000).unwrap_or_else(|| fail("more than 10000 combinations"));
    }
    let total = combos * reps as usize;
    if total > 10_000 {
        fail("more than 10000 runs");
    }
    let order = super::shuffle(total, seed);
    let mut rows = vec![];
    for (run, k) in order.iter().enumerate() {
        // Standard order: the first factor changes fastest.
        let mut left = k % combos;
        let mut row = vec![(run + 1).to_string(), (k % combos + 1).to_string(), (k / combos + 1).to_string()];
        for f in &factors {
            row.push(f.1[left % f.1.len()].clone());
            left /= f.1.len();
        }
        rows.push(row);
    }
    let mut names: Vec<String> = ["run", "standard_order", "replicate"].map(String::from).to_vec();
    names.extend(factors.iter().map(|f| f.0.clone()));
    let text = Raw { names, rows, delim: ',', history: vec![], unended: false }.write(None);
    crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {total} runs, {combos} combinations x {reps} replicates, full factorial, randomised with seed {seed}.");
    0
}
