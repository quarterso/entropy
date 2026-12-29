//! Which columns to keep in a model (job 76): every subset of the columns is fitted by least squares, and the best of each size
//! stands in one table with R squared, adjusted and predicted R squared, Mallows' Cp and BIC.

use crate::cli::{fail, flags};
use crate::quality_cli::open;
use crate::sheet::short;

struct Subset {
    /// The places of its columns.
    on: Vec<usize>,
    sse: f64,
    /// The sum of the squared errors of each row told by a fit on the others.
    press: f64,
    bic: f64,
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy subsets FILE YCOLUMN --on X1,X2[,...]";
    const MOST: usize = 12;
    let (set, plain) = flags(args, &["--on"]);
    let ([file, y], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let xs = super::listed(on, U);
    if !(2..=MOST).contains(&xs.len()) {
        fail(&format!("--on needs from 2 to {MOST} columns"));
    }
    let wanted: Vec<&str> = std::iter::once(y.as_str()).chain(xs.iter().copied()).collect();
    let Some((s, ix)) = open(file, &wanted) else { return 5 };
    let mut cols: Vec<Vec<f64>> = vec![];
    for i in &ix {
        let Some(v) = super::all_numbers(&s, *i) else { return 5 };
        cols.push(v);
    }
    let names: Vec<&str> = ix.iter().map(|i| s.columns[*i].name.as_str()).collect();
    let (n, k) = (cols[0].len(), xs.len());
    if n < k + 4 {
        println!("Not checked: {n} rows. Choosing among {k} columns needs at least {}, and many more to be sure.", k + 4);
        return 5;
    }
    if let Some(j) = cols.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", names[j]);
        return 5;
    }
    let nf = n as f64;
    let centred: Vec<Vec<f64>> = cols.iter().map(|c| { let m = c.iter().sum::<f64>() / nf; c.iter().map(|v| v - m).collect() }).collect();
    let (yc, xc) = (&centred[0], &centred[1..]);
    let sst: f64 = yc.iter().map(|v| v * v).sum();
    let bic = |sse: f64, q: usize| nf * (sse / nf).ln() + (q + 1) as f64 * nf.ln();
    // The model without any column: the mean.
    let mut all = vec![Subset { on: vec![], sse: sst, press: sst * (nf / (nf - 1.)).powi(2), bic: bic(sst, 0) }];
    for mask in 1..1usize << k {
        let on: Vec<usize> = (0..k).filter(|j| mask >> j & 1 == 1).collect();
        let x: Vec<Vec<f64>> = on.iter().map(|j| xc[*j].clone()).collect();
        let fit = match super::lsq::solve(&x, yc) {
            Ok(f) => f,
            Err(j) => {
                println!("Not checked: {} is a sum of the columns named before it (or nearly), so they cannot be told apart. Leave one out.", names[on[j] + 1]);
                return 5;
            }
        };
        let (mut sse, mut press) = (0.0_f64, 0.0_f64);
        for r in 0..n {
            let e = yc[r] - x.iter().zip(&fit.b).map(|(c, b)| b * c[r]).sum::<f64>();
            let pull = 1. / nf + (0..on.len()).map(|i| (0..on.len()).map(|j| x[i][r] * fit.inv[i][j] * x[j][r]).sum::<f64>()).sum::<f64>();
            sse += e * e;
            // A row that a fit passes through by itself has no error that the others could tell.
            press += if pull < 1. - 1e-9 { (e / (1. - pull)).powi(2) } else { f64::INFINITY };
        }
        if !sse.is_finite() || !sst.is_finite() {
            println!("Not checked: the numbers are too large to be fitted.");
            return 5;
        }
        if sse <= 1e-20 * sst {
            println!("Not checked: {} give {} with nothing left over. Is it calculated from them?", on.iter().map(|j| names[j + 1]).collect::<Vec<_>>().join(", "), names[0]);
            return 5;
        }
        all.push(Subset { bic: bic(sse, on.len()), on, sse, press });
    }
    let words = |m: &Subset| if m.on.is_empty() { "no column (the mean)".to_string() } else { m.on.iter().map(|j| names[j + 1]).collect::<Vec<_>>().join(", ") };
    let full = all.iter().find(|m| m.on.len() == k).map_or(f64::NAN, |m| m.sse) / (n - k - 1) as f64;
    let told = |m: &Subset| {
        let q = m.on.len();
        format!("R2 {:.5}, adjusted {:.5}, predicted {:.5}, Cp {}, BIC {}", 1. - m.sse / sst, 1. - m.sse / (n - q - 1) as f64 / (sst / (nf - 1.)), 1. - m.press / sst, short(m.sse / full - nf + 2. * (q + 1) as f64), short(m.bic))
    };
    println!("{} from {k} columns, {n} rows: {} models. The best of each size:", names[0], all.len());
    for q in 0..=k {
        if let Some(m) = all.iter().filter(|m| m.on.len() == q).min_by(|a, b| a.sse.total_cmp(&b.sse)) {
            println!("  {q}: {}: {}", words(m), told(m));
        }
    }
    all.sort_by(|a, b| a.bic.total_cmp(&b.bic));
    let best = &all[0];
    println!("Lowest BIC: {}", words(best));
    // A difference under 2 says next to nothing (Kass and Raftery).
    let near: Vec<String> = all[1..].iter().take_while(|m| m.bic - best.bic < 2.).map(words).collect();
    if !near.is_empty() {
        println!("As good within 2 of BIC: {}{}. The rows do not tell these apart.", near.iter().take(8).cloned().collect::<Vec<_>>().join("; "), if near.len() > 8 { "; and more" } else { "" });
    }
    println!("The choice was made on these rows, so R2 and any p values of the chosen model look better than they are. Straight lines only, without products of columns. Hold the model against new rows.");
    if !best.on.is_empty() && !(best.press < sst) {
        println!("Not checked: the chosen model tells a row that it has not seen no better than the mean does.");
        return 5;
    }
    0
}
