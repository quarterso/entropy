//! Rank tests for several groups (job 58): Kruskal-Wallis, Friedman and the sign test. Two groups get the test of
//! Mann and Whitney, whose p is exact for small groups without equal values.

use crate::cli::{fail, flags};
use crate::dist::chi2_upper;
use crate::groups::{by_order, ln_gamma, order_words, p_value};
use crate::quality_cli::open;
use crate::sheet::{Sheet, nothing, short};

/// The rank of each value (from 1, ties share the mean rank), and the sum of t^3 - t over the tied sets.
fn ranks(v: &[f64]) -> (Vec<f64>, f64) {
    let mut at: Vec<usize> = (0..v.len()).collect();
    at.sort_by(|a, b| v[*a].total_cmp(&v[*b]));
    let (mut out, mut ties, mut i) = (vec![0.; v.len()], 0., 0);
    while i < at.len() {
        let e = i + at[i..].iter().take_while(|k| v[**k] == v[at[i]]).count();
        let t = (e - i) as f64;
        at[i..e].iter().for_each(|k| out[*k] = i as f64 + (t + 1.) / 2.);
        ties += t * t * t - t;
        i = e;
    }
    (out, ties)
}

fn verdict(p: f64) -> i32 {
    if p < 0.05 {
        println!("{}: a difference is shown.", p_value(p));
        1
    } else {
        println!("{}: no difference is shown (that is not the same as no difference).", p_value(p));
        0
    }
}

/// Whether an Average or the like under the table stands among the values, which is said. It is no reading, no pair and no block.
fn summed(s: &Sheet, values: &[usize]) -> bool {
    let why = crate::summary::row(s, values);
    if let Some(why) = &why {
        println!("Not checked: {why}.");
    }
    why.is_some()
}

/// Whether the numbers of one row are in different units by their headings or their columns of units, which is said. Their order then says nothing.
fn units_apart(s: &Sheet, values: &[usize]) -> bool {
    let said = s.columns_apart(values);
    if let Some(said) = &said {
        println!("Not checked: the columns are not in one unit: {said}. Convert them to one unit first.");
    }
    said.is_some()
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy ranks FILE VALUECOLUMN --by GROUP   or   entropy ranks FILE --friedman A,B,C   or   entropy ranks FILE --sign BEFORE,AFTER";
    let (set, plain) = flags(args, &["--by", "--friedman", "--sign"]);
    match (plain.as_slice(), set.get("--by"), set.get("--friedman"), set.get("--sign")) {
        ([file, column], Some(by), None, None) => kruskal(file, column, by),
        ([file], None, Some(list), None) => friedman(file, &list.split(',').map(str::trim).collect::<Vec<_>>()),
        ([file], None, None, Some(list)) => sign(file, &list.split(',').map(str::trim).collect::<Vec<_>>()),
        _ => fail(U),
    }
}

fn kruskal(file: &str, column: &str, by: &str) -> i32 {
    let Some((s, ix)) = open(file, &[column, by]) else { return 5 };
    if summed(&s, &ix[..1]) {
        return 5;
    }
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let mut names: Vec<String> = vec![];
    let mut group = vec![];
    for r in 0..v.len() {
        let w = s.group(&s.columns[ix[1]], r).trim().to_string();
        if nothing(&w) {
            println!("Not checked: row {} has no group.", r + 1);
            return 5;
        }
        group.push(names.iter().position(|n| *n == w).unwrap_or_else(|| {
            names.push(w.clone());
            names.len() - 1
        }));
    }
    let size: Vec<usize> = (0..names.len()).map(|k| group.iter().filter(|g| **g == k).count()).collect();
    if names.len() == 2 {
        return mann_whitney(&names, &v, &group);
    }
    if names.len() < 2 || size.iter().any(|n| *n < 5) {
        println!("Not checked: two or more groups with 5 or more values each are needed (this program's own choice, for the chi-square approximation).");
        return 5;
    }
    let (rank, ties) = ranks(&v);
    let n = v.len() as f64;
    let mut sum = 0.;
    for (k, name) in names.iter().enumerate() {
        let total: f64 = rank.iter().zip(&group).filter(|x| *x.1 == k).map(|x| *x.0).sum();
        sum += total * total / size[k] as f64;
        println!("  {name:<16} n {}, mean rank {}", size[k], short(total / size[k] as f64));
    }
    let correct = 1. - ties / (n * n * n - n);
    if !(correct > 0.) {
        println!("Not checked: all values are the same.");
        return 5;
    }
    let h = (12. / (n * (n + 1.)) * sum - 3. * (n + 1.)) / correct;
    println!("Kruskal-Wallis H = {} with {} degrees of freedom.", short(h), names.len() - 1);
    verdict(chi2_upper(h, names.len() as f64 - 1.))
}

/// Two groups. The p of the smallest groups is counted, so there is no least number of values but the one from which a difference can
/// show at all: three against three have p = 0.1 at the best.
fn mann_whitney(names: &[String], v: &[f64], group: &[usize]) -> i32 {
    let of = |k: usize| v.iter().zip(group).filter(|x| *x.1 == k).map(|x| *x.0).collect::<Vec<f64>>();
    let (a, b) = (of(0), of(1));
    if v.iter().all(|x| *x == v[0]) {
        println!("Not checked: all values are the same.");
        return 5;
    }
    let (rank, _) = ranks(v);
    let total: f64 = rank.iter().zip(group).filter(|x| *x.1 == 0).map(|x| *x.0).sum();
    let n = a.len() as f64;
    println!("  {:<16} n {}, mean rank {}", names[0], a.len(), short(total / n));
    println!("  {:<16} n {}, mean rank {}", names[1], b.len(), short((rank.iter().sum::<f64>() - total) / b.len() as f64));
    let (p, exact) = by_order(&a, &b);
    println!("Mann-Whitney U = {} for {}. The p-value is {}.", short(total - n * (n + 1.) / 2.), names[0], if exact { "exact" } else { "a normal approximation: it is exact only if both groups have fewer than 50 values and no value occurs twice" });
    if !exact && a.len().min(b.len()) < 5 {
        println!("Not checked: {} ({}). With equal values both groups need 5 or more (this program's own choice, for the normal approximation).", p_value(p), order_words(exact));
        return 5;
    }
    // The most that these numbers of values can show: every value of one group below every value of the other.
    let up = |from: usize, many: usize| (from..from + many).map(|i| i as f64).collect::<Vec<f64>>();
    let best = by_order(&up(0, a.len()), &up(a.len(), b.len())).0;
    if best >= 0.05 {
        println!("Not checked: {}. With {} and {} values even groups that lie fully apart have {}, so no difference can be shown. Measure more.", p_value(p), a.len(), b.len(), p_value(best));
        return 5;
    }
    verdict(p)
}

fn friedman(file: &str, cols: &[&str]) -> i32 {
    if cols.len() < 3 {
        fail("--friedman needs three or more columns; for two use --sign");
    }
    let Some((s, ix)) = open(file, cols) else { return 5 };
    if summed(&s, &ix) || units_apart(&s, &ix) {
        return 5;
    }
    let mut v = vec![];
    for i in &ix {
        let Some(c) = super::all_numbers(&s, *i) else { return 5 };
        v.push(c);
    }
    let (n, k) = (v[0].len(), v.len());
    if n < 5 {
        println!("Not checked: {n} rows. At least 5 are needed (this program's own choice).");
        return 5;
    }
    let (mut sums, mut ties) = (vec![0.; k], 0.);
    for r in 0..n {
        let row: Vec<f64> = v.iter().map(|c| c[r]).collect();
        let (rank, t) = ranks(&row);
        rank.iter().enumerate().for_each(|(j, x)| sums[j] += x);
        ties += t;
    }
    let (n, k) = (n as f64, k as f64);
    let correct = 1. - ties / (n * (k * k * k - k));
    if !(correct > 0.) {
        println!("Not checked: in every row all values are the same.");
        return 5;
    }
    let q = (12. / (n * k * (k + 1.)) * sums.iter().map(|x| x * x).sum::<f64>() - 3. * n * (k + 1.)) / correct;
    cols.iter().zip(&sums).for_each(|(c, x)| println!("  {c:<16} rank sum {}", short(*x)));
    println!("Friedman Q = {} with {} degrees of freedom.", short(q), k - 1.);
    verdict(chi2_upper(q, k - 1.))
}

fn sign(file: &str, cols: &[&str]) -> i32 {
    let [a, b] = cols else { fail("--sign needs two columns, BEFORE,AFTER") };
    let Some((s, ix)) = open(file, &[*a, *b]) else { return 5 };
    if summed(&s, &ix) || units_apart(&s, &ix) {
        return 5;
    }
    let (Some(x), Some(y)) = (super::all_numbers(&s, ix[0]), super::all_numbers(&s, ix[1])) else { return 5 };
    let up = x.iter().zip(&y).filter(|(x, y)| y > x).count();
    let down = x.iter().zip(&y).filter(|(x, y)| y < x).count();
    let n = up + down;
    println!("{b} above {a} in {up} rows, below in {down}, equal in {} (left out of the test).", x.len() - n);
    if n < 6 {
        println!("Not checked: {n} rows differ. With fewer than 6 the sign test can never reach 5 %.");
        return 5;
    }
    let half = |i: usize| (ln_gamma(n as f64 + 1.) - ln_gamma(i as f64 + 1.) - ln_gamma((n - i) as f64 + 1.) - n as f64 * std::f64::consts::LN_2).exp();
    let p = (2. * (0..=up.min(down)).map(half).sum::<f64>()).min(1.);
    println!("Sign test, exact, two-sided.");
    verdict(p)
}
