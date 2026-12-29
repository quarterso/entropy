//! Regression of one column on several others (job 69): coefficients with standard errors, t, p and 95 % intervals.

use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value, t_for, t_luck};
use crate::quality_cli::open;
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy regress FILE YCOLUMN --on X1[,X2,...]";
    let (set, plain) = flags(args, &["--on"]);
    let ([file, y], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let xs: Vec<&str> = on.split(',').map(str::trim).collect();
    if xs.iter().any(|x| x.is_empty()) {
        fail(U);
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
    if n < k + 2 {
        println!("Not checked: {n} rows. A fit on {k} columns needs at least {}.", k + 2);
        return 5;
    }
    if let Some(j) = cols.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", names[j]);
        return 5;
    }
    let means: Vec<f64> = cols.iter().map(|c| c.iter().sum::<f64>() / n as f64).collect();
    let centred: Vec<Vec<f64>> = cols.iter().zip(&means).map(|(c, m)| c.iter().map(|v| v - m).collect()).collect();
    let (yc, xc) = (&centred[0], &centred[1..]);
    let fit = match super::lsq::solve(xc, yc) {
        Ok(f) => f,
        Err(j) => {
            println!("Not checked: {} is a sum of the columns named before it (or nearly), so their effects cannot be told apart. Leave one out.", names[j + 1]);
            return 5;
        }
    };
    let sst: f64 = yc.iter().map(|v| v * v).sum();
    let sse: f64 = (0..n).map(|r| (yc[r] - (0..k).map(|j| fit.b[j] * xc[j][r]).sum::<f64>()).powi(2)).sum();
    let intercept = means[0] - (0..k).map(|j| fit.b[j] * means[j + 1]).sum::<f64>();
    if !sst.is_finite() || !sse.is_finite() {
        println!("Not checked: the numbers are too large to be fitted.");
        return 5;
    }
    println!("{} = intercept + the sum of coefficient times column, {n} rows.", names[0]);
    if sse <= 1e-20 * sst {
        println!("  intercept: coefficient {}", short(intercept));
        (0..k).for_each(|j| println!("  {}: coefficient {}", names[j + 1], short(fit.b[j])));
        println!("Not checked: the fit leaves nothing over, so no standard errors or p values can be given. Is {} calculated from these columns?", names[0]);
        return 5;
    }
    let df = (n - k - 1) as f64;
    let var = sse / df;
    let t95 = t_for(0.05, df);
    let line = |name: &str, b: f64, se: f64, more: String| {
        let t = b / se;
        println!("  {name}: coefficient {}, std error {}, t = {}, {}, 95 % interval {} to {}{more}", short(b), short(se), short(t), p_value(t_luck(t, df)), short(b - t95 * se), short(b + t95 * se));
    };
    let lean: f64 = (0..k).map(|i| (0..k).map(|j| means[i + 1] * fit.inv[i][j] * means[j + 1]).sum::<f64>()).sum();
    line("intercept", intercept, (var * (1. / n as f64 + lean)).sqrt(), String::new());
    for j in 0..k {
        // How much the other columns widen the error of this one (the variance inflation factor).
        let vif = fit.inv[j][j] * xc[j].iter().map(|v| v * v).sum::<f64>();
        line(names[j + 1], fit.b[j], (var * fit.inv[j][j]).sqrt(), if k > 1 { format!(", VIF {}", short(vif)) } else { String::new() });
    }
    let r2 = 1. - sse / sst;
    let adjusted = 1. - var / (sst / (n - 1) as f64);
    let f = (sst - sse).max(0.) / k as f64 / var;
    println!("R squared {r2:.5}, adjusted {adjusted:.5}, residual standard deviation {} on {} degrees of freedom.", short(var.sqrt()), short(df));
    println!("F = {} with {k} and {} degrees of freedom, {}.", short(f), short(df), p_value(f_luck(f, k as f64, df)));
    println!("The errors and p values hold when the residuals are independent, normal and of one size, which is not checked here.");
    0
}
