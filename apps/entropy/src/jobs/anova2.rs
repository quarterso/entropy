//! Two-way analysis of variance of a balanced, crossed table, with variance components (job 65). The F tests take both factors
//! as fixed; the components, by the method of moments, take both as random.

use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value};
use crate::quality_cli::open;
use crate::sheet::{nothing, short};

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy anova2 FILE VALUECOLUMN --by A,B";
    let (set, plain) = flags(args, &["--by"]);
    let ([file, value], Some(by)) = (plain.as_slice(), set.get("--by")) else { fail(U) };
    let Some((fa, fb)) = by.split_once(',') else { fail(U) };
    let Some((s, ix)) = open(file, &[value.as_str(), fa.trim(), fb.trim()]) else { return 5 };
    let Some(y) = super::all_numbers(&s, ix[0]) else { return 5 };
    let names: Vec<&str> = ix.iter().map(|i| s.columns[*i].name.as_str()).collect();
    let mut levels: [Vec<String>; 2] = [vec![], vec![]];
    let mut rows: Vec<(usize, usize, f64)> = vec![];
    for (r, v) in y.iter().enumerate() {
        let mut at = [0usize; 2];
        for k in 0..2 {
            let w = s.group(&s.columns[ix[k + 1]], r).trim().to_string();
            if nothing(&w) {
                println!("Not checked: row {} has no {}.", r + 1, names[k + 1]);
                return 5;
            }
            at[k] = levels[k].iter().position(|l| *l == w).unwrap_or_else(|| {
                levels[k].push(w.clone());
                levels[k].len() - 1
            });
        }
        rows.push((at[0], at[1], *v));
    }
    let (a, b) = (levels[0].len(), levels[1].len());
    if a < 2 || b < 2 {
        println!("Not checked: each factor needs at least 2 levels. {} has {a}, {} has {b}.", names[1], names[2]);
        return 5;
    }
    if a.saturating_mul(b) > rows.len() {
        println!("Not checked: {a} x {b} combinations and {} rows, so some combinations have no value.", rows.len());
        return 5;
    }
    let mut cells: Vec<Vec<f64>> = vec![vec![]; a * b];
    for (i, j, v) in &rows {
        cells[i * b + j].push(*v);
    }
    let r = cells[0].len();
    if let Some(k) = cells.iter().position(|c| c.len() != r) {
        println!("Not checked: the table is not balanced. {} {} with {} {} has {} rows, and {} {} with {} {} has {r}. Every combination needs the same number of rows.", names[1], levels[0][k / b], names[2], levels[1][k % b], cells[k].len(), names[1], levels[0][0], names[2], levels[1][0]);
        return 5;
    }
    if super::flat(&y) {
        println!("Not checked: {} does not vary.", names[0]);
        return 5;
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let grand = mean(&y);
    let cell: Vec<f64> = cells.iter().map(|c| mean(c)).collect();
    let ma: Vec<f64> = (0..a).map(|i| (0..b).map(|j| cell[i * b + j]).sum::<f64>() / b as f64).collect();
    let mb: Vec<f64> = (0..b).map(|j| (0..a).map(|i| cell[i * b + j]).sum::<f64>() / a as f64).collect();
    let ssa = (b * r) as f64 * ma.iter().map(|m| (m - grand).powi(2)).sum::<f64>();
    let ssb = (a * r) as f64 * mb.iter().map(|m| (m - grand).powi(2)).sum::<f64>();
    let ssab = r as f64 * (0..a * b).map(|k| (cell[k] - ma[k / b] - mb[k % b] + grand).powi(2)).sum::<f64>();
    let within: f64 = cells.iter().zip(&cell).map(|(c, m)| c.iter().map(|v| (v - m).powi(2)).sum::<f64>()).sum();
    let total: f64 = y.iter().map(|v| (v - grand).powi(2)).sum();
    let (dfa, dfb) = ((a - 1) as f64, (b - 1) as f64);
    let dfab = dfa * dfb;
    // With one value in each cell the interaction cannot be told from the scatter, and stands as the error.
    let repeated = r > 1;
    let (sse, dfe) = if repeated { (within, (a * b * (r - 1)) as f64) } else { (ssab, dfab) };
    if !total.is_finite() {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    if sse <= 1e-20 * total {
        println!("Not checked: nothing is left over as error ({}), so no F test can be made.", if repeated { "the repeats in each combination are identical" } else { "the two factors add up exactly" });
        return 5;
    }
    let (msa, msb, msab, mse) = (ssa / dfa, ssb / dfb, ssab / dfab, sse / dfe);
    println!("{} by {} ({a} levels) and {} ({b} levels), {r} {} in each combination.", names[0], names[1], names[2], if r == 1 { "value" } else { "values" });
    let mut differs = false;
    let mut test = |name: String, ss: f64, df: f64, ms: f64| {
        let p = f_luck(ms / mse, df, dfe);
        differs |= p < 0.05;
        println!("  {name}: SS {}, df {}, MS {}, F = {}, {}", short(ss), short(df), short(ms), short(ms / mse), p_value(p));
    };
    test(names[1].to_string(), ssa, dfa, msa);
    test(names[2].to_string(), ssb, dfb, msb);
    if repeated {
        test("interaction".to_string(), ssab, dfab, msab);
    }
    println!("  error: SS {}, df {}, MS {}", short(sse), short(dfe), short(mse));
    if !repeated {
        println!("note: one value in each combination, so an interaction cannot be tested and is counted in the error.");
    }
    // Under each mean square: the error, and r times the interaction, and r times the other factor's levels times its own.
    let under = if repeated { msab } else { mse };
    let mut parts = vec![(names[1].to_string(), (msa - under) / (b * r) as f64), (names[2].to_string(), (msb - under) / (a * r) as f64)];
    if repeated {
        parts.push(("interaction".to_string(), (msab - mse) / r as f64));
    }
    parts.push(("error".to_string(), mse));
    let sum: f64 = parts.iter().map(|p| p.1.max(0.)).sum();
    println!("Variance components (both factors taken as random):");
    for (name, v) in &parts {
        println!("  component {name}: {}, {:.1} %{}", short(v.max(0.)), 100. * v.max(0.) / sum, if *v < 0. { " (the estimate is below 0 and is taken as 0)" } else { "" });
    }
    println!("The F tests take both factors as fixed levels and need errors that are independent, normal and of one size.");
    i32::from(differs)
}
