//! Whether what a method takes for granted holds in a table (job 67): that the readings do not follow one another, that what is left over
//! is normal, that the spreads are equal, that a line is straight, and that no single row carries the answer. Each with its test, its
//! number, and what to do when it does not hold. A test that finds nothing in few rows says so: that is no proof.

use super::lsq;
use crate::cli::{fail, flags};
use crate::groups::{f_luck, p_value};
use crate::quality::spreads;
use crate::quality2::runs_about_median;
use crate::quality_cli::{label, nums, open};
use crate::sheet::{nothing, short};

const ALPHA: f64 = 0.05;
/// Under this many rows a test seldom finds what is there.
const ENOUGH: usize = 20;

enum Found {
    Holds(String),
    Broken(String, &'static str),
    Open(String),
}

struct Line {
    what: &'static str,
    found: Found,
}

/// By the p of a test whose small values speak against the assumption.
fn by(p: f64, n: usize, said: String, instead: &'static str) -> Found {
    if p < ALPHA {
        Found::Broken(said, instead)
    } else if n < ENOUGH {
        Found::Open(format!("{said}. With {n} rows the test finds only gross faults"))
    } else {
        Found::Holds(said)
    }
}

fn normal(e: &[f64], what: &'static str, instead: &'static str) -> Line {
    let found = match crate::johnson::anderson_darling(e) {
        Some((a, p)) => by(p, e.len(), format!("Anderson-Darling A2 = {}, {}", short(a), p_value(p)), instead),
        None => Found::Open(format!("the test needs at least 8 values that vary, and there are {}", e.len())),
    };
    Line { what, found }
}

fn apart(e: &[f64], instead: &'static str) -> Line {
    let r = runs_about_median(e);
    let found = match r.p {
        Some(p) => by(p, r.above + r.below, format!("{} runs about the median where {} are expected, {}", r.runs, r.expected.map_or("-".into(), short), p_value(p)), instead),
        None => Found::Open("there are too few values above and below the median to count runs".into()),
    };
    Line { what: "the rows, in the order of the file, do not follow one another", found }
}

fn left_over(x: &[Vec<f64>], b: &[f64], y: &[f64]) -> Vec<f64> {
    (0..y.len()).map(|r| y[r] - x.iter().zip(b).map(|(c, b)| c[r] * b).sum::<f64>()).collect()
}

fn squares(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum()
}

/// The part of the ups and downs of y that the columns explain.
fn explained(x: &[Vec<f64>], y: &[f64]) -> Option<f64> {
    let fit = lsq::solve(x, y).ok()?;
    let mean = y.iter().sum::<f64>() / y.len() as f64;
    let all: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    (all > 0.).then(|| 1. - squares(&left_over(x, &fit.b, y)) / all)
}

fn regression(x: &[Vec<f64>], names: &[String], y: &[f64]) -> Result<Vec<Line>, String> {
    let (n, k) = (y.len(), x.len());
    if n < k + 5 {
        return Err(format!("{n} rows are too few for {} columns", k - 1));
    }
    let fit = lsq::solve(x, y).map_err(|i| if i == 0 { "the numbers cannot be fitted".to_string() } else { format!("{} is a sum of the columns before it, or does not vary", names[i - 1]) })?;
    let e = left_over(x, &fit.b, y);
    let sse = squares(&e);
    let mean = y.iter().sum::<f64>() / n as f64;
    if sse <= 1e-20 * y.iter().map(|v| (v - mean).powi(2)).sum::<f64>() {
        return Err("the rows lie exactly on the line, so nothing is left over to look at".into());
    }
    let mut out = vec![];
    // Ramsey: when the fitted values, squared and cubed, explain more, the line is no line. About their middle, or they are nearly one column.
    let fitted: Vec<f64> = y.iter().zip(&e).map(|(y, e)| y - e).collect();
    let (low, high) = fitted.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let unit: Vec<f64> = fitted.iter().map(|v| (2. * v - low - high) / (high - low).max(f64::MIN_POSITIVE)).collect();
    let more: Vec<Vec<f64>> = x.iter().cloned().chain([unit.iter().map(|u| u * u).collect(), unit.iter().map(|u| u * u * u).collect()]).collect();
    let df = n as f64 - k as f64 - 2.;
    out.push(Line { what: "the relation is a straight line", found: match lsq::solve(&more, y) {
        Ok(f2) if df > 0. => {
            let rest = squares(&left_over(&more, &f2.b, y));
            let f = ((sse - rest).max(0.) / 2.) / (rest / df);
            by(f_luck(f, 2., df), n, format!("Ramsey's RESET F = {}, {}", short(f), p_value(f_luck(f, 2., df))), "add a square of the column (entropy fitcheck --model Parabola, entropy optimum), or transform it (entropy transform)")
        }
        _ => Found::Open("the squares of the fitted values cannot be told apart from the columns, so the test was not done".into()),
    } });
    // Koenker's form of Breusch and Pagan, which does not need normal values.
    let e2: Vec<f64> = e.iter().map(|e| e * e).collect();
    out.push(Line { what: "the scatter is the same along the line", found: match explained(x, &e2) {
        Some(r2) => {
            let lm = n as f64 * r2;
            let p = crate::dist::chi2_upper(lm, k as f64 - 1.);
            by(p, n, format!("Breusch-Pagan (Koenker) {} on {} degrees of freedom, {}", short(lm), k - 1, p_value(p)), "transform y (entropy transform --boxcox): standard errors and intervals are wrong as they are")
        }
        None => Found::Open("what is left over does not vary".into()),
    } });
    out.push(normal(&e, "what is left over is normal", "with many rows the coefficients still hold, but not the prediction intervals. Transform y (entropy transform)"));
    out.push(apart(&e, "standard errors are too small as they are. Add what the rows follow, such as the time, or use entropy arima"));
    // How far each row pulls the line, and how far it lies from the line that the others make.
    let s2 = sse / (n - k) as f64;
    let mut far = vec![];
    for r in 0..n {
        let h: f64 = (0..k).map(|i| (0..k).map(|j| x[i][r] * fit.inv[i][j] * x[j][r]).sum::<f64>()).sum();
        // The line goes through such a row whatever stands in it, so nothing is left over there and Cook's distance says 0 / 0.
        if h > 1. - 1e-9 {
            far.push(format!("row {} (it alone decides a coefficient, so the line goes right through it)", r + 1));
            continue;
        }
        let cook = e[r] * e[r] * h / (k as f64 * s2 * (1. - h).powi(2));
        if cook > 1. {
            far.push(format!("row {} (Cook's distance {})", r + 1, short(cook)));
        }
    }
    out.push(Line { what: "no single row carries the line", found: if far.is_empty() { Found::Holds("no row has a Cook's distance over 1".into()) } else { Found::Broken(far.join(", "), "look at these rows, and give the result with and without them") } });
    if k > 2 {
        let mut same = vec![];
        for i in 1..k {
            let others: Vec<Vec<f64>> = (0..k).filter(|j| *j != i).map(|j| x[j].clone()).collect();
            if let Some(r2) = explained(&others, &x[i]) {
                let vif = 1. / (1. - r2).max(1e-300);
                if vif > 10. {
                    same.push(format!("{} (VIF {})", names[i - 1], short(vif)));
                }
            }
        }
        out.push(Line { what: "the columns do not say the same", found: if same.is_empty() { Found::Holds("every variance inflation factor is at most 10".into()) } else { Found::Broken(same.join(", "), "leave one of them out: their coefficients cannot be told apart (entropy subsets)") } });
    }
    Ok(out)
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy assume FILE YCOLUMN --for mean | --for groups --by COLUMN | --for regression --on X1[,X2...]";
    let (set, plain) = flags(args, &["--for", "--by", "--on"]);
    let ([file, column], Some(what)) = (plain.as_slice(), set.get("--for").copied()) else { fail(U) };
    let lines: Vec<Line> = match (what, set.get("--by").copied(), set.get("--on").copied()) {
        ("mean", None, None) => {
            let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
            let Some(y) = super::all_numbers(&s, ix[0]) else { return 5 };
            if super::flat(&y) {
                println!("Not checked: {} does not vary.", s.columns[ix[0]].name);
                return 5;
            }
            println!("What a t test or an interval of the mean of {} takes for granted, {} rows:", label(&s.columns[ix[0]]), y.len());
            vec![
                normal(&y, "the values are normal", "from about 30 rows the mean still holds. Under that take entropy ranks --sign, or a bootstrap interval (entropy resample)"),
                apart(&y, "the interval is too narrow as it is. Take means over a time in which they settle, or use entropy arima"),
            ]
        }
        ("groups", Some(by_column), None) => {
            let Some((s, ix)) = open(file, &[column.as_str(), by_column]) else { return 5 };
            let y = nums(&s, ix[0]);
            let mut groups: Vec<(String, Vec<f64>)> = vec![];
            let mut order: Vec<(usize, f64)> = vec![];
            for (r, v) in y.iter().enumerate() {
                let g = s.group(&s.columns[ix[1]], r).trim().to_string();
                if nothing(&g) || !v.is_finite() {
                    println!("Not checked: row {} has no group or no number.", r + 1);
                    return 5;
                }
                let at = groups.iter().position(|x| x.0 == g).unwrap_or_else(|| { groups.push((g.clone(), vec![])); groups.len() - 1 });
                groups[at].1.push(*v);
                order.push((at, *v));
            }
            if groups.len() < 2 || groups.iter().any(|g| g.1.len() < 2) {
                println!("Not checked: at least 2 groups with 2 rows each are needed.");
                return 5;
            }
            println!("What a t test or an ANOVA of {} by {} takes for granted, {} rows in {} groups:", label(&s.columns[ix[0]]), s.columns[ix[1]].name, y.len(), groups.len());
            let means: Vec<f64> = groups.iter().map(|g| g.1.iter().sum::<f64>() / g.1.len() as f64).collect();
            let e: Vec<f64> = order.iter().map(|(g, v)| v - means[*g]).collect();
            if super::flat(&e) {
                println!("Not checked: the values do not vary inside of the groups.");
                return 5;
            }
            let least = groups.iter().map(|g| g.1.len()).min().unwrap_or(0);
            let spread = match spreads(&groups) {
                Ok(s) => match s.levene {
                    Some((f, d1, d2, p)) => by(p, y.len(), format!("Levene (about the medians) F = {} on {} and {}, {}", short(f), short(d1), short(d2), p_value(p)), "take Welch's test (Compare in the window), or the rank tests (entropy ranks)"),
                    None => Found::Open(s.why.join("; ")),
                },
                Err(e) => Found::Open(e),
            };
            let mut all = vec![
                normal(&e, "what is left over inside of the groups is normal", "take the rank tests (entropy ranks), or a randomisation test (entropy resample --by)"),
                Line { what: "the groups have the same spread", found: spread },
                apart(&e, "the test finds differences that are not there. Mix the order of the runs next time (entropy runsheet)"),
            ];
            if least < 5 {
                all.push(Line { what: "every group is large enough", found: Found::Open(format!("the smallest group has {least} rows, and under 5 nothing can be said of one group")) });
            }
            all
        }
        ("regression", None, Some(on)) => {
            let on = super::listed(on, U);
            let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(on.iter().copied()).collect();
            let Some((s, ix)) = open(file, &wanted) else { return 5 };
            let mut cols = vec![];
            for i in &ix {
                let Some(v) = super::all_numbers(&s, *i) else { return 5 };
                cols.push(v);
            }
            let y = cols.remove(0);
            let mut x = vec![vec![1.; y.len()]];
            // About their means, so that a column far from 0 does not look like the constant.
            x.extend(cols.iter().map(|c| { let m = c.iter().sum::<f64>() / c.len() as f64; c.iter().map(|v| v - m).collect::<Vec<f64>>() }));
            let names: Vec<String> = ix[1..].iter().map(|i| s.columns[*i].name.clone()).collect();
            println!("What a regression of {} on {} takes for granted, {} rows:", label(&s.columns[ix[0]]), names.join(", "), y.len());
            match regression(&x, &names, &y) {
                Ok(l) => l,
                Err(why) => {
                    println!("Not checked: {why}.");
                    return 5;
                }
            }
        }
        _ => fail(U),
    };
    let (mut broken, mut open) = (0, 0);
    for l in &lines {
        match &l.found {
            Found::Holds(s) => println!("  no sign against it: {}. {s}", l.what),
            Found::Broken(s, instead) => {
                broken += 1;
                println!("  DOES NOT HOLD: {}. {s}\n    instead: {instead}", l.what);
            }
            Found::Open(s) => {
                open += 1;
                println!("  Not checked: {}. {s}", l.what);
            }
        }
    }
    println!("{broken} of {} do not hold, {open} not checked. Not seen in any table: that the rows are a fair sample of what the answer is meant for.", lines.len());
    if broken > 0 { 1 } else if open > 0 { 5 } else { 0 }
}
