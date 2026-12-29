//! Principal components and clusters (job 78). `pca` turns columns into the few directions along which the rows differ most, by
//! Jacobi rotations; `cluster` puts the rows into k groups by k-means from many seeded starts, and says how well they stand apart.

use super::Draws;
use crate::cli::{fail, flags};
use crate::quality_cli::label;
use crate::sheet::{Sheet, short};
use crate::tidy::Raw;

/// The columns as they are used: about their mean, and over their standard deviation unless they are taken raw.
struct Used {
    s: Sheet,
    ix: Vec<usize>,
    raw: Vec<Vec<f64>>,
    mean: Vec<f64>,
    size: Vec<f64>,
    cols: Vec<Vec<f64>>,
}

fn used(file: &str, on: &[&str], as_is: bool) -> Option<Used> {
    let (s, ix) = crate::quality_cli::open(file, on)?;
    let mut raw = vec![];
    for i in &ix {
        raw.push(super::all_numbers(&s, *i)?);
    }
    if let Some(j) = raw.iter().position(|c| super::flat(c)) {
        println!("Not checked: {} does not vary.", s.columns[ix[j]].name);
        return None;
    }
    let n = raw[0].len() as f64;
    let mean: Vec<f64> = raw.iter().map(|c| c.iter().sum::<f64>() / n).collect();
    let size: Vec<f64> = raw.iter().zip(&mean).map(|(c, m)| if as_is { 1. } else { (c.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.)).sqrt() }).collect();
    if mean.iter().chain(&size).any(|x| !x.is_finite()) || size.contains(&0.) {
        println!("Not checked: the numbers are too large or too small.");
        return None;
    }
    let cols = (0..raw.len()).map(|j| raw[j].iter().map(|x| (x - mean[j]) / size[j]).collect()).collect();
    Some(Used { s, ix, raw, mean, size, cols })
}

/// The eigenvalues of a symmetric matrix, largest first, each with its vector of length 1.
fn eigen(mut a: Vec<Vec<f64>>) -> Vec<(f64, Vec<f64>)> {
    let k = a.len();
    let mut v: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| if i == j { 1. } else { 0. }).collect()).collect();
    let all: f64 = a.iter().flatten().map(|x| x * x).sum();
    for _ in 0..100 {
        let off: f64 = (0..k).map(|i| (0..k).filter(|j| *j != i).map(|j| a[i][j] * a[i][j]).sum::<f64>()).sum();
        if off <= 1e-28 * all {
            break;
        }
        for p in 0..k {
            for q in p + 1..k {
                if a[p][q] == 0. {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2. * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
                let c = 1. / (t * t + 1.).sqrt();
                let s = t * c;
                for r in a.iter_mut() {
                    let (x, y) = (r[p], r[q]);
                    r[p] = c * x - s * y;
                    r[q] = s * x + c * y;
                }
                for j in 0..k {
                    let (x, y) = (a[p][j], a[q][j]);
                    a[p][j] = c * x - s * y;
                    a[q][j] = s * x + c * y;
                }
                for r in v.iter_mut() {
                    let (x, y) = (r[p], r[q]);
                    r[p] = c * x - s * y;
                    r[q] = s * x + c * y;
                }
            }
        }
    }
    let mut out: Vec<(f64, Vec<f64>)> = (0..k).map(|j| (a[j][j], v.iter().map(|r| r[j]).collect())).collect();
    out.sort_by(|x, y| y.0.total_cmp(&x.0));
    out
}

fn write(to: &str, names: Vec<String>, rows: Vec<Vec<String>>, note: &str) {
    let text = Raw { names, rows, delim: ',', history: vec![], unended: false }.write(Some((note, false)));
    crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {note}.");
}

pub(super) fn pca(args: &[String]) -> i32 {
    const U: &str = "usage: entropy pca FILE --on A,B[,C...] [--raw] [--to NEW.csv]";
    let as_is = args.iter().any(|a| a == "--raw");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--raw").cloned().collect();
    let (set, plain) = flags(&rest, &["--on", "--to"]);
    let ([file], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let on = super::listed(on, U);
    let k = on.len();
    if !(2..=50).contains(&k) {
        fail("--on needs from 2 to 50 columns");
    }
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let Some(u) = used(file, &on, as_is) else { return 5 };
    let n = u.cols[0].len();
    if n < k + 2 {
        println!("Not checked: {n} rows. {k} columns need at least {}.", k + 2);
        return 5;
    }
    let cov: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| u.cols[i].iter().zip(&u.cols[j]).map(|(a, b)| a * b).sum::<f64>() / (n - 1) as f64).collect()).collect();
    let total: f64 = (0..k).map(|i| cov[i][i]).sum();
    if !total.is_finite() {
        println!("Not checked: the numbers are too large.");
        return 5;
    }
    let mut found = eigen(cov);
    // A direction and its opposite are the same: the largest weight is shown as positive.
    for (_, v) in found.iter_mut() {
        let most = v.iter().copied().fold(0.0_f64, |m, x| if x.abs() > m.abs() + 1e-9 { x } else { m });
        if most < 0. {
            v.iter_mut().for_each(|x| *x = -*x);
        }
    }
    println!("Principal components of {n} rows, {}.", if as_is { "columns as they are (covariance): the column with the largest numbers weighs most" } else { "each column over its standard deviation (correlation)" });
    let mut sum = 0.;
    for (i, (e, v)) in found.iter().enumerate() {
        let e = e.max(0.);
        sum += e;
        println!("  component {}: variance {}, {:.2} % of all, {:.2} % so far", i + 1, short(e), 100. * e / total, 100. * sum / total);
        println!("    weights: {}", v.iter().zip(&u.ix).map(|(x, i)| format!("{} {x:.4}", u.s.columns[*i].name)).collect::<Vec<_>>().join(", "));
    }
    if found.windows(2).any(|w| (w[0].0 - w[1].0).abs() < 1e-6 * total) {
        println!("note: two components have the same variance, so their weights are one choice of many.");
    }
    if let Some(to) = set.get("--to") {
        let mut names = vec!["row".to_string()];
        names.extend((1..=k).map(|i| format!("component {i}")));
        let rows = (0..n).map(|r| {
            let mut row = vec![(r + 1).to_string()];
            row.extend(found.iter().map(|(_, v)| (0..k).map(|j| v[j] * u.cols[j][r]).sum::<f64>().to_string()));
            row
        }).collect();
        write(to, names, rows, &format!("principal components of {}", crate::tidy_cli::base(file)));
    }
    0
}

fn apart(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

/// k-means from one start: the group of each row, the centres, and the sum of the squared distances. None when a group runs empty.
fn settle(rows: &[Vec<f64>], mut centres: Vec<Vec<f64>>) -> Option<(Vec<usize>, Vec<Vec<f64>>, f64)> {
    let mut at = vec![usize::MAX; rows.len()];
    for _ in 0..1000 {
        let mut moved = false;
        for (r, row) in rows.iter().enumerate() {
            let near = (0..centres.len()).min_by(|a, b| apart(row, &centres[*a]).total_cmp(&apart(row, &centres[*b])))?;
            moved |= at[r] != near;
            at[r] = near;
        }
        if !moved {
            let sum = rows.iter().zip(&at).map(|(r, c)| apart(r, &centres[*c])).sum();
            return Some((at, centres, sum));
        }
        for (c, centre) in centres.iter_mut().enumerate() {
            let of: Vec<&Vec<f64>> = rows.iter().zip(&at).filter(|x| *x.1 == c).map(|x| x.0).collect();
            if of.is_empty() {
                return None;
            }
            for (j, x) in centre.iter_mut().enumerate() {
                *x = of.iter().map(|r| r[j]).sum::<f64>() / of.len() as f64;
            }
        }
    }
    None
}

/// The mean silhouette: 1 when every row is far nearer to its own group than to the next, 0 when it lies between two.
fn silhouette(rows: &[Vec<f64>], at: &[usize], k: usize) -> f64 {
    let count: Vec<usize> = (0..k).map(|c| at.iter().filter(|a| **a == c).count()).collect();
    let mut sum = 0.;
    for (r, row) in rows.iter().enumerate() {
        // A group of one row counts as 0.
        if count[at[r]] < 2 {
            continue;
        }
        let mut far = vec![0.; k];
        for (q, other) in rows.iter().enumerate() {
            far[at[q]] += apart(row, other).sqrt();
        }
        let own = far[at[r]] / (count[at[r]] - 1) as f64;
        let next = (0..k).filter(|c| *c != at[r]).map(|c| far[c] / count[c] as f64).fold(f64::INFINITY, f64::min);
        if own.max(next) > 0. {
            sum += (next - own) / own.max(next);
        }
    }
    sum / rows.len() as f64
}

struct Found {
    clear: f64,
    k: usize,
    at: Vec<usize>,
    centres: Vec<Vec<f64>>,
    sum: f64,
}

/// For each k the start that ends nearest to its centres, and of all k the one with the clearest silhouette.
fn search(rows: &[Vec<f64>], tried: std::ops::RangeInclusive<usize>, starts: usize, draws: &mut Draws, say: bool) -> Option<Found> {
    let n = rows.len();
    let mut best: Option<Found> = None;
    for k in tried {
        let mut lowest: Option<(Vec<usize>, Vec<Vec<f64>>, f64)> = None;
        for _ in 0..starts {
            // Starts far from each other: each next one is drawn with a chance that grows with the squared distance.
            let mut centres = vec![rows[draws.below(n)].clone()];
            while centres.len() < k {
                let far: Vec<f64> = rows.iter().map(|r| centres.iter().map(|c| apart(r, c)).fold(f64::INFINITY, f64::min)).collect();
                let mut left = draws.even() * far.iter().sum::<f64>();
                let next = far.iter().position(|d| {
                    left -= d;
                    *d > 0. && left <= 0.
                });
                // Rounding can leave a little at the end: then the farthest row is taken.
                let next = next.unwrap_or_else(|| (0..n).fold(0, |a, r| if far[r] > far[a] { r } else { a }));
                centres.push(rows[next].clone());
            }
            if let Some(got) = settle(rows, centres) {
                if lowest.as_ref().is_none_or(|l| got.2 < l.2) {
                    lowest = Some(got);
                }
            }
        }
        let Some((at, centres, sum)) = lowest else { continue };
        let clear = silhouette(rows, &at, k);
        if say {
            println!("  {k} groups: silhouette {clear:.4}");
        }
        if best.as_ref().is_none_or(|b| clear > b.clear) {
            best = Some(Found { clear, k, at, centres, sum });
        }
    }
    best
}

/// The clearest silhouette that k-means finds in 19 sets of rows without groups: spread evenly, as wide as the data along each
/// of their principal components. Data without groups come above all 19 in about one case of twenty. Large tables are compared
/// with sets of 300 rows, which scatter more and so ask for more.
fn without_groups(rows: &[Vec<f64>], tried: std::ops::RangeInclusive<usize>, draws: &mut Draws) -> f64 {
    let (n, p) = (rows.len(), rows[0].len());
    let mean: Vec<f64> = (0..p).map(|j| rows.iter().map(|r| r[j]).sum::<f64>() / n as f64).collect();
    let cov: Vec<Vec<f64>> = (0..p).map(|i| (0..p).map(|j| rows.iter().map(|r| (r[i] - mean[i]) * (r[j] - mean[j])).sum::<f64>() / (n - 1) as f64).collect()).collect();
    // An even spread of width w has the variance w * w / 12.
    let wide: Vec<f64> = eigen(cov).iter().map(|(e, _)| (12. * e.max(0.)).sqrt()).collect();
    let mut top = 0.0_f64;
    for _ in 0..19 {
        let even: Vec<Vec<f64>> = (0..n.min(300)).map(|_| wide.iter().map(|w| (draws.even() - 0.5) * w).collect()).collect();
        top = top.max(search(&even, tried.clone(), 10, draws, false).map_or(0., |f| f.clear));
    }
    top
}

pub(super) fn cluster(args: &[String]) -> i32 {
    const U: &str = "usage: entropy cluster FILE --on A,B[,C...] [--k N] [--raw] [--seed N] [--to NEW.csv]";
    let as_is = args.iter().any(|a| a == "--raw");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--raw").cloned().collect();
    let (set, plain) = flags(&rest, &["--on", "--k", "--seed", "--to"]);
    let ([file], Some(on)) = (plain.as_slice(), set.get("--on")) else { fail(U) };
    let on = super::listed(on, U);
    let asked = super::whole(&set, "--k").map(|k| k as usize);
    if asked.is_some_and(|k| !(2..=20).contains(&k)) {
        fail("--k is from 2 to 20");
    }
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let seed = super::whole(&set, "--seed").unwrap_or(1);
    let Some(u) = used(file, &on, as_is) else { return 5 };
    let n = u.cols[0].len();
    if n > 5000 {
        println!("Not checked: {n} rows, and 5000 are the most here. Take a sample with entropy sample.");
        return 5;
    }
    let rows: Vec<Vec<f64>> = (0..n).map(|r| u.cols.iter().map(|c| c[r]).collect()).collect();
    let mut kinds: Vec<&Vec<f64>> = vec![];
    for r in &rows {
        if kinds.len() > 20 {
            break;
        }
        if !kinds.contains(&r) {
            kinds.push(r);
        }
    }
    let least = asked.unwrap_or(2);
    if kinds.len() <= least || n < least + 2 {
        println!("Not checked: {n} rows with {} different points are too few for {least} groups.", kinds.len());
        return 5;
    }
    let mut draws = Draws(seed);
    let tried = asked.map_or_else(|| 2..=(kinds.len() - 1).min(8).min(n - 2), |k| k..=k);
    let best = search(&rows, tried.clone(), 50, &mut draws, asked.is_none());
    let Some(Found { clear, k, at, centres, sum }) = best else {
        println!("Not checked: k-means did not settle.");
        return 5;
    };
    // Groups are numbered by the first row that is in them.
    let mut order: Vec<usize> = vec![];
    for a in &at {
        if !order.contains(a) {
            order.push(*a);
        }
    }
    println!("{k} groups of {n} rows by k-means, {}, best of 50 starts (seed {seed}).", if as_is { "columns as they are" } else { "each column over its standard deviation" });
    for (i, c) in order.iter().enumerate() {
        let middle: Vec<String> = (0..on.len()).map(|j| format!("{} {}", label(&u.s.columns[u.ix[j]]), short(centres[*c][j] * u.size[j] + u.mean[j]))).collect();
        println!("  group {}: {} rows, centre {}", i + 1, at.iter().filter(|a| *a == c).count(), middle.join(", "));
    }
    println!("  sum of squared distances to the centres {}", short(sum));
    println!("  silhouette {clear:.4} (1: far apart, 0: no groups)");
    if let Some(to) = set.get("--to") {
        let mut names = vec!["row".to_string()];
        names.extend(u.ix.iter().map(|i| label(&u.s.columns[*i])));
        names.push("group".to_string());
        let lines = (0..n).map(|r| {
            let mut row = vec![(r + 1).to_string()];
            row.extend(u.raw.iter().map(|c| c[r].to_string()));
            row.push(format!("group {}", order.iter().position(|c| *c == at[r]).map_or(0, |i| i + 1)));
            row
        }).collect();
        write(to, names, lines, &format!("{k} groups of the rows of {}", crate::tidy_cli::base(file)));
    }
    let chance = without_groups(&rows, tried, &mut Draws(seed.wrapping_add(1)));
    println!("  rows without groups, spread evenly over the same widths, reach a silhouette of {chance:.4} (the highest of 19 sets)");
    if clear <= chance.max(0.25) {
        println!("Not checked: whether there are groups at all. k-means always gives some, and these stand apart no more than those of rows without groups can.");
        return 5;
    }
    println!("These groups stand apart more than those of evenly spread rows. A long tail or a few far rows can do that too: look at the points.");
    0
}
