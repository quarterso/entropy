//! The command line of six quality jobs: `paired`, `spreads`, `tolerance`, `gauge1`, `attribute` and `grr`. The numbers are
//! in `quality`. Exit codes: 0 answered (or PASS), 1 FAIL or a difference found, 2 bad input, 5 not checked, or not everything
//! was read or compared. A blank, a word among numbers, a file cut inside its last number or a table that Entropy changed is
//! never skipped in silence.

use std::collections::HashMap;

use crate::cli::{column_at, fail, flags, say_doubt, stopped_by_cleaning, stopped_by_doubt, stopped_by_gap, stopped_by_units};
use crate::groups::p_value;
use crate::mixed::in_brackets;
use crate::quality as q;
use crate::quality2::{lone, without};
use crate::sheet::{Column, Sheet, short};

/// The table and the places of the named columns, or None when the table was not read whole (said, exit 5).
pub(crate) fn open(file: &str, wanted: &[&str]) -> Option<(Sheet, Vec<usize>)> {
    open_as(file, wanted, true)
}

/// [`open`]. A table that Entropy changed is not judged; with `judged` false (a picture, a description) it is read all the same.
pub(crate) fn open_as(file: &str, wanted: &[&str], judged: bool) -> Option<(Sheet, Vec<usize>)> {
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = crate::cli::read_judged(file, &at)?;
    // A text file that ends right after a separator, with no line end, may be cut before its last cell: that cell was blank or a number
    // that is gone, and nothing says which.
    if !matches!(at.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("xlsx" | "xlsm" | "xls" | "ods" | "parquet" | "db" | "sqlite")) && quarter_report::read_file(&at, crate::LARGEST_FILE).is_ok_and(|b| matches!(b.last(), Some(b',' | b';' | b'\t' | b'|'))) {
        println!("Not checked: the file ends right after a separator, with no line end, so its last cell may be cut. To fix it, add a line end at the end of the file, or export it again.");
        return None;
    }
    let idx: Vec<usize> = wanted.iter().map(|w| column_at(&s, file, w)).collect();
    for (a, i) in idx.iter().enumerate() {
        if idx[..a].contains(i) {
            fail(&format!("{} is the same column as another one that was named. Name different columns", wanted[a]));
        }
    }
    let stopped = {
        let names: Vec<&str> = idx.iter().map(|i| s.columns[*i].name.as_str()).collect();
        if !judged && !names.is_empty() {
            say_doubt(&s, &names);
        }
        stopped_by_gap(&s, &names) || judged && (stopped_by_doubt(&s, &names) || stopped_by_cleaning(&s) || stopped_by_units(&s, &names))
    };
    if stopped { None } else { Some((s, idx)) }
}

pub(crate) fn nums(s: &Sheet, i: usize) -> &[f64] {
    s.columns[i].numbers().unwrap_or_else(|| fail(&format!("{} holds no numbers", s.columns[i].name)))
}

pub(crate) fn num(set: &HashMap<&str, &str>, k: &str) -> Option<f64> {
    set.get(k).map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail(&format!("{k} needs a number"))))
}

pub(crate) fn positive(set: &HashMap<&str, &str>, k: &str) -> Option<f64> {
    num(set, k).map(|x| if x > 0. { x } else { fail(&format!("{k} must be above 0")) })
}

/// A share written as 0.95 or 95%. A bare 95 is not guessed.
pub(crate) fn share(set: &HashMap<&str, &str>, k: &str) -> f64 {
    let v = set.get(k).unwrap_or_else(|| fail(&format!("{k} is needed: the share, such as 0.95 or 95%")));
    let x = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok().map(|x| x / 100.),
        None => v.parse::<f64>().ok(),
    };
    match x {
        Some(x) if x > 0. && x < 1. => x,
        _ => fail(&format!("{k} must be a share between 0 and 1 (0.95), or a percentage with a % sign (95%), not {v}")),
    }
}

pub(crate) fn label(c: &Column) -> String {
    if c.unit.is_empty() { c.name.clone() } else { format!("{} ({})", c.name, c.unit) }
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn run(cmd: &str, args: &[String]) -> i32 {
    match cmd {
        "paired" => paired(args),
        "spreads" => spreads(args),
        "tolerance" => tolerance(args),
        "gauge1" => gauge1(args),
        "attribute" => attribute(args),
        _ => grr(args),
    }
}

// ---------------------------------------------------------------- 56

fn paired(args: &[String]) -> i32 {
    const USE: &str = "usage: entropy paired FILE BEFORE AFTER [--level 0.95]   or   entropy paired FILE --unit COLUMN --when COLUMN --value COLUMN [--before NAME --after NAME]";
    let (set, plain) = flags(args, &["--level", "--unit", "--when", "--value", "--before", "--after"]);
    let level = num(&set, "--level").unwrap_or(0.95);
    if !(level > 0. && level < 1.) {
        fail("--level is a share between 0 and 1, such as 0.95");
    }
    let (mut before, mut after) = (vec![], vec![]);
    let (mut left, mut why) = (0usize, vec![]);
    let bname: String;
    let aname: String;
    if let (Some(u), Some(w), Some(v)) = (set.get("--unit"), set.get("--when"), set.get("--value")) {
        let [file] = plain.as_slice() else { fail(USE) };
        let Some((s, ix)) = open(file, &[*u, *w, *v]) else { return 5 };
        let (uc, wc, vals) = (&s.columns[ix[0]], &s.columns[ix[1]], nums(&s, ix[2]));
        if let Some(why) = s.merged(uc) {
            println!("Not checked: {why}.");
            return 5;
        }
        let mut levels: Vec<String> = vec![];
        for r in 0..s.rows {
            let l = wc.text(r);
            if !l.is_empty() && !levels.contains(&l) {
                levels.push(l);
            }
        }
        let pick = |k: &str| set.get(k).map(|n| levels.iter().find(|l| l.as_str() == *n).cloned().unwrap_or_else(|| fail(&format!("{file}: {w} has no value {n}. It has: {}", levels.join(", ")))));
        let (b, a) = match (pick("--before"), pick("--after")) {
            (Some(b), Some(a)) => (b, a),
            (None, None) => {
                let find = |x: &str| levels.iter().find(|l| l.eq_ignore_ascii_case(x)).cloned();
                match (levels.len(), find("before"), find("after")) {
                    (2, Some(b), Some(a)) => (b, a),
                    _ => fail(&format!("{file}: name the two values of {w} with --before and --after. It has: {}", levels.join(", "))),
                }
            }
            _ => fail("give both --before and --after, or neither"),
        };
        if b == a {
            fail("--before and --after name the same value");
        }
        bname = format!("{} = {b}", wc.name);
        aname = format!("{} = {a}", wc.name);
        let mut seen: Vec<String> = vec![];
        let mut at: HashMap<String, usize> = HashMap::new();
        let mut cells: Vec<[Option<f64>; 2]> = vec![];
        let (mut other, mut blank_unit) = (0usize, 0usize);
        for r in 0..s.rows {
            let (unit, l) = (s.written(uc, r), wc.text(r));
            if unit.is_empty() {
                blank_unit += 1;
                continue;
            }
            let side = if l == b { 0 } else if l == a { 1 } else { other += 1; continue };
            let i = *at.entry(unit.clone()).or_insert_with(|| { seen.push(unit.clone()); cells.push([None, None]); cells.len() - 1 });
            if cells[i][side].is_some() {
                println!("Not checked: the unit {unit} has more than one row for {} (the second is row {}), so it is not clear which is its value.", if side == 0 { &b } else { &a }, r + 1);
                return 5;
            }
            let x = vals.get(r).copied().unwrap_or(f64::NAN);
            if x.is_finite() {
                cells[i][side] = Some(x);
            } else {
                // A blank or a word: the place is taken, the value is not there.
                cells[i][side] = Some(f64::NAN);
            }
        }
        for c in &cells {
            match (c[0], c[1]) {
                (Some(x), Some(y)) if x.is_finite() && y.is_finite() => {
                    before.push(x);
                    after.push(y);
                }
                _ => left += 1,
            }
        }
        if left > 0 {
            why.push(format!("{} had a side missing, blank or not a number", plural(left, "unit", "units")));
        }
        if other > 0 {
            left += other;
            why.push(format!("{} had another value than {b} or {a} in {w}", plural(other, "row", "rows")));
        }
        if blank_unit > 0 {
            left += blank_unit;
            why.push(format!("{} had no unit", plural(blank_unit, "row", "rows")));
        }
    } else {
        let [file, b, a] = plain.as_slice() else { fail(USE) };
        let Some((s, ix)) = open(file, &[b.as_str(), a.as_str()]) else { return 5 };
        let (bv, av) = (nums(&s, ix[0]), nums(&s, ix[1]));
        bname = label(&s.columns[ix[0]]);
        aname = label(&s.columns[ix[1]]);
        // mV taken from V is a number of nothing.
        if in_brackets(&s.columns[ix[0]]) != in_brackets(&s.columns[ix[1]]) {
            println!("Not checked: {bname} and {aname} are not in one unit, so their difference says nothing. Write both in one unit (entropy convert does it).");
            return 5;
        }
        for (x, y) in bv.iter().zip(av) {
            if x.is_finite() && y.is_finite() {
                before.push(*x);
                after.push(*y);
            } else {
                left += 1;
            }
        }
        if left > 0 {
            why.push(format!("{} had a number missing, blank or not a number, on one or both sides", plural(left, "row", "rows")));
        }
    }
    println!("Paired comparison: {aname} minus {bname}");
    if left > 0 {
        println!("Not pairs, left out: {left}. {}.", why.join("; "));
    }
    let r = match q::paired(&before, &after, level) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  Pairs                 {}", r.pairs);
    println!("  Mean difference       {}", short(r.mean));
    if r.t.is_none() {
        println!("Not checked: all the differences are equal, so there is no spread and no t or p. The mean difference is {}.", short(r.mean));
        return 5;
    }
    println!("  Standard deviation    {}", short(r.sd));
    println!("  {} % interval        {} to {}", short(r.level * 100.), short(r.low), short(r.high));
    println!("  t                     {} on {} degrees of freedom, {}", short(r.t.unwrap_or(0.)), short(r.df), p_value(r.p.unwrap_or(1.)));
    println!("The differences are taken as after minus before. The interval and the test assume the differences are roughly normal.");
    if left > 0 {
        println!("Not everything was compared: {left} left out, as said above. Exit code 5.");
        return 5;
    }
    0
}

// ---------------------------------------------------------------- 59

fn spreads(args: &[String]) -> i32 {
    let (set, plain) = flags(args, &["--by"]);
    let [file, value] = plain.as_slice() else { fail("usage: entropy spreads FILE VALUECOLUMN --by GROUPCOLUMN") };
    let by = set.get("--by").unwrap_or_else(|| fail("--by GROUPCOLUMN is needed"));
    let Some((s, ix)) = open(file, &[value.as_str(), *by]) else { return 5 };
    let (vals, gc) = (nums(&s, ix[0]), &s.columns[ix[1]]);
    let mut groups: Vec<(String, Vec<f64>)> = vec![];
    let (mut left, mut first) = (0usize, 0usize);
    for r in 0..s.rows {
        let (g, x) = (s.group(gc, r), vals.get(r).copied().unwrap_or(f64::NAN));
        if g.is_empty() || !x.is_finite() {
            if left == 0 { first = r + 1 }
            left += 1;
            continue;
        }
        match groups.iter_mut().find(|(n, _)| *n == g) {
            Some((_, v)) => v.push(x),
            None => groups.push((g, vec![x])),
        }
    }
    println!("Spreads of {} by {}", label(&s.columns[ix[0]]), gc.name);
    if left > 0 {
        println!("Left out: {} with a blank group or a value that is blank or no number (the first is row {first}).", plural(left, "row", "rows"));
    }
    // Lot A written as A and a is one lot held against itself.
    let names: Vec<String> = groups.iter().map(|g| g.0.clone()).collect();
    if let Some((x, y)) = crate::quality2_cli::spelled_twice(&names) {
        println!("Not checked: \"{x}\" and \"{y}\" in {} differ only in capitals. Write them one way if they are the same.", gc.name);
        return 5;
    }
    let r = match q::spreads(&groups) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    for (i, (n, _)) in groups.iter().enumerate() {
        println!("  {n:<14} {} values, standard deviation {}", r.counts[i], short(r.sds[i]));
    }
    if let Some((f, d1, d2, p)) = r.f {
        println!("F test (two groups, variance of {} over {}): F = {} on {} and {} degrees of freedom, {} (two-sided)", groups[0].0, groups[1].0, short(f), short(d1), short(d2), p_value(p));
    }
    if let Some((t, df, p)) = r.bartlett {
        println!("Bartlett: T = {} on {} degrees of freedom, {}", short(t), short(df), p_value(p));
    }
    if let Some((w, d1, d2, p)) = r.levene {
        println!("Levene (median version, as Brown and Forsythe): W = {} on {} and {} degrees of freedom, {}", short(w), short(d1), short(d2), p_value(p));
    }
    r.why.iter().for_each(|w| println!("note: {w}."));
    println!("F and Bartlett lean on the values being normal: with values that are not, they call equal spreads different too often. Levene, in the median version, does not lean on it, and the answer below is Levene's, at p = 0.05.");
    if left > 0 {
        println!("Not everything was read: the rows left out are said above. Exit code 5.");
        return 5;
    }
    match r.levene {
        None => {
            println!("Not checked: Levene could not be worked out.");
            5
        }
        Some((_, _, _, p)) if p < 0.05 => {
            println!("The spreads differ (Levene, {}).", p_value(p));
            1
        }
        Some((_, _, _, p)) => {
            // One wrong reading makes the test miss a difference that all the others show.
            let wild: Vec<(usize, usize, f64)> = groups.iter().enumerate().filter_map(|(g, (_, v))| lone(v).map(|(at, gap)| (g, at, gap))).collect();
            if !wild.is_empty() {
                let mut rest = groups.clone();
                for (g, at, _) in &wild {
                    rest[*g].1 = without(&rest[*g].1, *at);
                }
                // Without Levene the others show no difference only when no group has any spread.
                let same = q::spreads(&rest).is_ok_and(|r| r.levene.map_or(r.sds.iter().all(|s| *s == 0.), |l| l.3 >= 0.05));
                if !same {
                    let said: Vec<String> = wild.iter().map(|(g, at, gap)| format!("the reading {} lies {} from the mean of the others in {} and may be wrong", short(groups[*g].1[*at]), short(*gap), groups[*g].0)).collect();
                    println!("Not checked: {}. Without {} the answer is not the same. Look at {} first.", said.join(", and "), if wild.len() == 1 { "it" } else { "them" }, if wild.len() == 1 { "that reading" } else { "those readings" });
                    return 5;
                }
            }
            println!("No difference of spreads is shown ({}). That does not prove them equal, and with few values the test sees only large differences.", p_value(p));
            0
        }
    }
}

// ---------------------------------------------------------------- 63

fn tolerance(args: &[String]) -> i32 {
    let (set, plain) = flags(args, &["--coverage", "--confidence", "--side"]);
    let [file, column] = plain.as_slice() else { fail("usage: entropy tolerance FILE COLUMN --coverage P --confidence C [--side two|upper|lower]") };
    let (coverage, conf) = (share(&set, "--coverage"), share(&set, "--confidence"));
    let side = match set.get("--side").copied().unwrap_or("two") {
        "two" => q::Side::Two,
        "upper" => q::Side::Upper,
        "lower" => q::Side::Lower,
        o => fail(&format!("--side is two, upper or lower, not {o}")),
    };
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let v = nums(&s, ix[0]);
    let bad = v.iter().filter(|x| !x.is_finite()).count();
    println!("Tolerance interval of {}: {} of the population, with confidence {}", label(&s.columns[ix[0]]), short(coverage * 100.) + " %", short(conf * 100.) + " %");
    if bad > 0 {
        println!("Not checked: {} blank or no number, so the values were not seen whole and no interval is given.", plural(bad, "cell is", "cells are"));
        return 5;
    }
    match q::tolerance(v, coverage, conf, side) {
        Err(e) => {
            println!("Not checked: {e}.");
            5
        }
        Ok(t) => {
            println!("  Values                {}", t.n);
            println!("  Mean                  {}", short(t.mean));
            println!("  Standard deviation    {}", short(t.sd));
            println!("  Factor k              {}", short(t.k));
            match (t.low, t.high) {
                (Some(l), Some(h)) => println!("  Interval              {} to {}", short(l), short(h)),
                (Some(l), None) => println!("  Interval              {} and above", short(l)),
                (None, Some(h)) => println!("  Interval              up to {}", short(h)),
                _ => {}
            }
            println!("Method: {}.", t.method);
            println!("The interval assumes the values are normal, and that is not tested here (see `entropy normality`).");
            0
        }
    }
}

// ---------------------------------------------------------------- 114

fn gauge1(args: &[String]) -> i32 {
    const LEAST: usize = 25;
    let (set, plain) = flags(args, &["--reference", "--tolerance", "--share", "--sigmas", "--limit", "--resolution"]);
    let [file, column] = plain.as_slice() else { fail("usage: entropy gauge1 FILE COLUMN --reference X --tolerance T [--share 20] [--sigmas 6] [--limit 1.33] [--resolution R]") };
    let reference = num(&set, "--reference").unwrap_or_else(|| fail("--reference X is needed: the value of the reference part"));
    let tol = positive(&set, "--tolerance").unwrap_or_else(|| fail("--tolerance T is needed: the width of the tolerance (upper limit less lower limit)"));
    let sh = positive(&set, "--share");
    let sg = positive(&set, "--sigmas");
    let lim = positive(&set, "--limit");
    let res = positive(&set, "--resolution");
    if sh.is_some_and(|s| s > 100.) {
        fail("--share is a percentage of the tolerance, up to 100");
    }
    let (share, sigmas, limit) = (sh.unwrap_or(20.), sg.unwrap_or(6.), lim.unwrap_or(1.33));
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let v = nums(&s, ix[0]);
    println!("Type 1 gauge study of {}", label(&s.columns[ix[0]]));
    println!("  Reference value       {}", short(reference));
    println!("  Tolerance             {}", short(tol));
    println!("  Share of tolerance    {} %{}", short(share), if sh.is_some() { "" } else { " (default)" });
    println!("  Sigmas                {}{}", short(sigmas), if sg.is_some() { "" } else { " (default)" });
    println!("  Limit for Cg and Cgk  {}{}", short(limit), if lim.is_some() { "" } else { " (default)" });
    let bad = v.iter().filter(|x| !x.is_finite()).count();
    if bad > 0 {
        println!("Not checked: {} blank or no number, so the readings were not seen whole.", plural(bad, "cell is", "cells are"));
        return 5;
    }
    let g = match q::gauge1(v, reference, tol, share, sigmas) {
        Ok(g) => g,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  Readings              {}", g.n);
    println!("  Mean                  {}", short(g.mean));
    println!("  Standard deviation    {}", short(g.sd));
    println!("  Bias (mean - reference) {}: t = {} on {} degrees of freedom, {}", short(g.bias), short(g.t), g.n - 1, p_value(g.p));
    println!("  Cg                    {}   = ({} % of the tolerance) / ({} standard deviations)", short(g.cg), short(share), short(sigmas));
    println!("  Cgk                   {}   = (half of that share less the bias) / (half the standard deviations)", short(g.cgk));
    if g.p < 0.05 {
        println!("The bias differs from 0 (p < 0.05): the gauge reads off the reference part. Cgk already holds the bias against the limit.");
    }
    let mut fails = vec![];
    if let Some(r) = res {
        let pct = r / tol * 100.;
        println!("  Resolution            {} = {} % of the tolerance (the common rule is at most 5 %)", short(r), short(pct));
        if pct > 5. {
            fails.push(format!("the resolution is {} % of the tolerance, above 5 %", short(pct)));
        }
    } else {
        println!("  Resolution            not given, so it is not judged");
    }
    if g.n < LEAST {
        println!("Not checked: {} readings, and this program judges from {LEAST}. The numbers above are shown and nothing is said of them.", g.n);
        return 5;
    }
    if g.cg < limit {
        fails.push(format!("Cg {} is below {}", short(g.cg), short(limit)));
    }
    if g.cgk < limit {
        fails.push(format!("Cgk {} is below {}", short(g.cgk), short(limit)));
    }
    if fails.is_empty() {
        println!("PASS. Cg and Cgk are at least {}.", short(limit));
        0
    } else {
        println!("FAIL. {}.", fails.join("; "));
        1
    }
}

// ---------------------------------------------------------------- 98

fn attribute(args: &[String]) -> i32 {
    const LEAST: usize = 20;
    let (set, plain) = flags(args, &["--chart", "--count", "--size", "--n"]);
    let [file] = plain.as_slice() else { fail("usage: entropy attribute FILE --chart p|np|c|u --count COLUMN [--size COLUMN | --n N]") };
    let kind = match set.get("--chart").copied() {
        Some("p") => q::Kind::P,
        Some("np") => q::Kind::Np,
        Some("c") => q::Kind::C,
        Some("u") => q::Kind::U,
        _ => fail("--chart is p, np, c or u"),
    };
    let count = set.get("--count").unwrap_or_else(|| fail("--count COLUMN is needed"));
    let fixed = positive(&set, "--n");
    if fixed.is_some() && set.contains_key("--size") {
        fail("give --size or --n, not both");
    }
    let mut cols = vec![*count];
    if let Some(sz) = set.get("--size") {
        cols.push(*sz);
    }
    let Some((s, ix)) = open(file, &cols) else { return 5 };
    let counts = nums(&s, ix[0]);
    let sizes: Option<Vec<f64>> = match (ix.get(1), fixed) {
        (Some(i), _) => Some(nums(&s, *i).to_vec()),
        (None, Some(n)) => Some(vec![n; counts.len()]),
        _ => None,
    };
    let odd = |v: &[f64]| v.iter().position(|x| !x.is_finite());
    let bad = odd(counts).map(|r| (r, "count")).or_else(|| sizes.as_deref().and_then(odd).map(|r| (r, "size")));
    println!("{}-chart of {}", ["p", "np", "c", "u"][kind as usize], s.columns[ix[0]].name);
    if let Some((r, what)) = bad {
        println!("Not checked: the {what} in row {} is blank or no number, and may be a sample nobody entered. Nothing was charted.", r + 1);
        return 5;
    }
    if counts.is_empty() {
        println!("Not checked: no rows.");
        return 5;
    }
    let chart = match q::attribute(kind, counts, sizes.as_deref()) {
        Ok(c) => c,
        Err(e) => fail(&e),
    };
    println!("  Points                {}", chart.points.len());
    println!("  Centre line           {}", short(chart.centre));
    println!("  Limits                3 standard deviations from the centre, for each point; a lower limit under 0 is 0{}", if matches!(kind, q::Kind::P) { ", an upper limit over 1 is 1" } else { "" });
    if let Some(d) = &chart.degenerate {
        println!("Not checked: {d}.");
        return 5;
    }
    println!("  {:>5} {:>9} {:>9} {:>11} {:>11} {:>11}", "row", "count", "size", "value", "lower", "upper");
    for p in &chart.points {
        println!("  {:>5} {:>9} {:>9} {:>11} {:>11} {:>11}{}", p.row, short(p.count), short(p.size), short(p.value), short(p.lcl), short(p.ucl), match p.out { 1 => "  ABOVE", -1 => "  BELOW", _ => "" });
    }
    let out: Vec<&q::Point> = chart.points.iter().filter(|p| p.out != 0).collect();
    println!("Only the limits are checked, not the run rules.");
    if !out.is_empty() {
        let words: Vec<String> = out.iter().map(|p| format!("row {} ({} {} its limit {})", p.row, short(p.value), if p.out > 0 { "above" } else { "below" }, short(if p.out > 0 { p.ucl } else { p.lcl }))).collect();
        println!("Outside the limits: {}.", words.join("; "));
        return 1;
    }
    if chart.points.len() < LEAST {
        println!("Not checked: {} points, and {LEAST} are the least from which limits are trusted. None is outside, and that is not a statement that the process is steady.", chart.points.len());
        return 5;
    }
    println!("No point is outside the limits.");
    0
}

// ---------------------------------------------------------------- 109

/// What was measured, its unit, what is said of the reading, the parts, the operators, and each reading with the places of both.
type Read = (String, String, Vec<String>, Vec<String>, Vec<String>, Vec<(usize, usize, f64)>);

/// A gauge table with one reading in each row. None when it cannot be used (said, exit 5).
fn grr_long(file: &str, part: &str, operator: &str, value: &str) -> Option<Read> {
    let (s, ix) = open(file, &[part, operator, value])?;
    let (pc, oc, vals) = (&s.columns[ix[0]], &s.columns[ix[1]], nums(&s, ix[2]));
    if let Some(why) = s.merged(pc).or_else(|| s.merged(oc)) {
        println!("Not checked: {why}.");
        return None;
    }
    println!("Gauge R&R (crossed, ANOVA) of {} by {} and {}", label(&s.columns[ix[2]]), pc.name, oc.name);
    let (mut parts, mut ops): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut seen: Vec<(usize, usize, f64)> = vec![];
    for r in 0..s.rows {
        let (p, o, x) = (s.written(pc, r), s.written(oc, r), vals.get(r).copied().unwrap_or(f64::NAN));
        if p.is_empty() || o.is_empty() || !x.is_finite() {
            println!("Not checked: row {} has a blank part or operator, or a reading that is blank or no number, and may be a reading nobody took.", r + 1);
            return None;
        }
        let at = |v: &mut Vec<String>, k: String| v.iter().position(|e| *e == k).unwrap_or_else(|| { v.push(k); v.len() - 1 });
        seen.push((at(&mut parts, p), at(&mut ops, o), x));
    }
    let c = &s.columns[ix[2]];
    Some((c.name.clone(), c.unit.clone(), vec![], parts, ops, seen))
}

/// A gauge table with one row for each part, and one column for each operator and trial. None when it cannot be used (said, exit 5).
fn grr_wide(file: &str, part: &str, named: Option<&str>) -> Option<Read> {
    let names: Vec<String> = match named {
        Some(l) => l.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect(),
        None => {
            let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
            let s = crate::rules::read_table(&at, crate::cli::sheet_asked()).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
            let p = column_at(&s, file, part);
            s.columns.iter().enumerate().filter(|c| c.0 != p).map(|c| c.1.name.clone()).collect()
        }
    };
    let no = |why: String| {
        println!("Not checked: {why}.");
        None
    };
    // "A1 (mm)" is trial 1 of operator A.
    let places = match crate::gauge_out::places(&names.iter().map(|n| crate::sheet::unit_apart(n).0.to_string()).collect::<Vec<_>>()) {
        Ok(p) => p,
        Err(why) => return no(why),
    };
    let wanted: Vec<&str> = std::iter::once(part).chain(names.iter().map(String::as_str)).collect();
    let (s, ix) = open(file, &wanted)?;
    let pc = &s.columns[ix[0]];
    if let Some(why) = s.merged(pc) {
        return no(why);
    }
    let Some(first) = ix.get(1).map(|i| &s.columns[*i]) else { return no("there is no column with readings".into()) };
    for i in &ix[1..] {
        let c = &s.columns[*i];
        if c.numbers().is_none() || c.dates {
            return no(format!("the column {} holds {}, and no readings", c.name, if c.dates { "dates" } else { "words" }));
        }
        let (one, other) = (in_brackets(first), in_brackets(c));
        if one != other {
            return no(format!("the column {} is in {} and the column {} in {}. All readings need one unit", first.name, if one.is_empty() { "no unit" } else { one }, c.name, if other.is_empty() { "no unit" } else { other }));
        }
    }
    // The headings say nothing where a column of units does: A1 with A1_unit in uA, and B1 with B1_unit in mA.
    if let Some(said) = s.columns_apart(&ix[1..]) {
        return no(format!("the readings are not in one unit: {said}. Convert them to one unit first"));
    }
    let mut ops: Vec<String> = vec![];
    for p in &places {
        if !ops.contains(&p.operator) {
            ops.push(p.operator.clone());
        }
    }
    println!("Gauge R&R (crossed, ANOVA) of the readings{} by {} and operator", if first.unit.is_empty() { String::new() } else { format!(" ({})", first.unit) }, pc.name);
    let mut notes = vec!["The table has one column for each operator and trial.".to_string()];
    notes.extend(ops.iter().map(|o| format!("Operator {o}: {}", places.iter().zip(&names).filter(|x| x.0.operator == *o).map(|x| format!("{} is trial {}", x.1, x.0.trial)).collect::<Vec<_>>().join(", "))));
    notes.iter().for_each(|n| println!("  {n}"));
    let (mut parts, mut seen): (Vec<String>, Vec<(usize, usize, f64)>) = (vec![], vec![]);
    for r in 0..s.rows {
        let p = s.written(pc, r);
        if p.is_empty() {
            return no(format!("row {} has no part", r + 1));
        }
        if let Some(k) = parts.iter().position(|q| *q == p) {
            return no(format!("part {p} stands in row {} and in row {}. This table has one row for each part", k + 1, r + 1));
        }
        for (place, i) in places.iter().zip(&ix[1..]) {
            let x = nums(&s, *i).get(r).copied().unwrap_or(f64::NAN);
            if !x.is_finite() {
                return no(format!("row {} (part {p}) has a reading in {} that is blank or no number, and may be a reading nobody took", r + 1, s.columns[*i].name));
            }
            seen.push((parts.len(), ops.iter().position(|o| *o == place.operator).unwrap_or(0), x));
        }
        parts.push(p);
    }
    Some(("the readings".into(), first.unit.clone(), notes, parts, ops, seen))
}

fn grr(args: &[String]) -> i32 {
    const PARTS: usize = 5;
    const READINGS: usize = 20;
    let (set, plain) = flags(args, &["--part", "--operator", "--value", "--tolerance", "--sigmas", "--judge", "--operators-min", "--parts-min", "--trials-min", "--readings", "--to"]);
    let [file] = plain.as_slice() else { fail("usage: entropy grr FILE --part COLUMN --operator COLUMN --value COLUMN [--tolerance T] [--sigmas 6] [--judge larger|tolerance|study] [--operators-min N] [--parts-min N] [--trials-min N] [--to NEW.html|NEW.xlsx]   or, with one column for each operator and trial (A1, A2, B1, B2):   entropy grr FILE --part COLUMN [--readings A1,A2,B1,B2] ...") };
    let need = |k: &str| set.get(k).copied().unwrap_or_else(|| fail(&format!("{k} COLUMN is needed")));
    let tol = positive(&set, "--tolerance");
    let sg = positive(&set, "--sigmas");
    let sigmas = sg.unwrap_or(6.);
    let share = match set.get("--judge").copied().unwrap_or("larger") {
        "larger" => q::Share::Larger,
        "tolerance" if tol.is_none() => fail("--judge tolerance needs --tolerance T"),
        "tolerance" => q::Share::Tolerance,
        "study" => q::Share::Study,
        o => fail(&format!("--judge is larger, tolerance or study, not {o}")),
    };
    let least = |k: &str| set.get(k).map(|v| v.parse::<usize>().ok().filter(|n| *n > 0).unwrap_or_else(|| fail(&format!("{k} needs a whole number above 0"))));
    let asked = [("operators", least("--operators-min")), ("parts", least("--parts-min")), ("trials", least("--trials-min"))];
    let to = set.get("--to").copied();
    let kind = to.map(|t| std::path::Path::new(t).extension().unwrap_or_default().to_string_lossy().to_lowercase());
    if kind.as_deref().is_some_and(|k| !matches!(k, "html" | "xlsx")) {
        fail("--to needs a name that ends in .html or .xlsx");
    }
    crate::tidy_cli::free(to, file);
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let sum = || quarter_report::sha256_file(&at).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let before = to.map(|_| sum());
    // One column for each operator and trial, when neither column of a long table is named.
    let wide = !set.contains_key("--operator") && !set.contains_key("--value");
    if !wide && set.contains_key("--readings") {
        fail("--readings is for a table with one column for each operator and trial. It does not go with --operator and --value");
    }
    let Some((what, unit, mut notes, parts, ops, seen)) = (if wide { grr_wide(file, need("--part"), set.get("--readings").copied()) } else { grr_long(file, need("--part"), need("--operator"), need("--value")) }) else { return 5 };
    // A row Range or Average under the table is no part. A Range near 0 makes the parts look far apart, and a bad gauge passed by it.
    let summed = crate::summary::among_parts(&parts).map(|i| {
        let row = if wide { i } else { seen.iter().position(|x| x.0 == i).unwrap_or(0) };
        crate::summary::said(row + 1, &parts[i], need("--part"), "a part")
    });
    let summed = summed.or_else(|| crate::summary::among_operators(&ops).map(|i| {
        if wide {
            return format!("the columns of operator {} are named like a summary of the readings, and not like an operator. Name the columns with readings in --readings, or give these another name", ops[i]);
        }
        crate::summary::said(seen.iter().position(|x| x.1 == i).unwrap_or(0) + 1, &ops[i], need("--operator"), "an operator")
    }));
    if let Some(why) = summed {
        println!("Not checked: {why}.");
        return 5;
    }
    // One operator written as Ann and ann is a study of one operator, and says nothing of the difference between two.
    if let Some((x, y)) = crate::quality2_cli::spelled_twice(&ops).or_else(|| crate::quality2_cli::spelled_twice(&parts)) {
        println!("Not checked: \"{x}\" and \"{y}\" differ only in capitals. Write them one way if they are the same.");
        return 5;
    }
    let mut cells: Vec<Vec<Vec<f64>>> = vec![vec![vec![]; ops.len()]; parts.len()];
    for (p, o, x) in seen {
        cells[p][o].push(x);
    }
    let r = cells.iter().flatten().map(Vec::len).max().unwrap_or(0);
    let short_cells: Vec<String> = (0..parts.len()).flat_map(|p| (0..ops.len()).map(move |o| (p, o))).filter(|(p, o)| cells[*p][*o].len() != r).map(|(p, o)| format!("part {} by operator {} has {} of {r} readings", parts[p], ops[o], cells[p][o].len())).collect();
    if !short_cells.is_empty() {
        println!("Not checked: the study is not balanced, and only a balanced one (the same number of readings for every part and operator) is judged. {} cells are short: {}{}.", short_cells.len(), short_cells.iter().take(6).cloned().collect::<Vec<_>>().join("; "), if short_cells.len() > 6 { "; and more" } else { "" });
        return 5;
    }
    let g = match q::grr(&cells, tol, sigmas) {
        Ok(g) => g,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  {} parts, {} operators, {} readings each (balanced)", g.parts, g.operators, g.reps);
    println!("  {:<24} {:>4} {:>14} {:>14}", "Source", "df", "SS", "MS");
    for t in &g.table {
        println!("  {:<24} {:>4} {:>14} {:>14}", t.source, short(t.df), short(t.ss), short(t.ms));
    }
    println!("  Part x operator: F = {}, {}", short(g.f_int), p_value(g.p_int));
    if g.pooled {
        println!("Rule: the interaction is pooled into repeatability when its p-value is above {}. It is here, so the interaction is pooled (its sum of squares goes into repeatability) and its component is 0.", short(q::KEEP_AT));
    } else {
        println!("Rule: the interaction is pooled into repeatability when its p-value is above {}. It is not here, so the interaction is kept as a component.", short(q::KEEP_AT));
    }
    println!("  Variance components");
    for (n, v) in [("Repeatability", g.repeat), ("Operator", g.operator), ("Interaction", g.interaction)] {
        println!("    {n:<16} {}", short(v));
    }
    println!("    {:<16} {}", "Gauge R&R", short(g.grr));
    println!("    {:<16} {}", "Part to part", short(g.part));
    println!("    {:<16} {}", "Total", short(g.total));
    for (n, v) in &g.negative {
        println!("note: the {n} component came out negative ({}) and is set to 0.", short(*v));
    }
    println!("  %GRR of the study variation   {:.2} %", g.pct_study);
    match g.pct_tol {
        Some(t) => println!("  %GRR of the tolerance         {t:.2} %   ({} sigmas{} of the gauge over a tolerance of {})", short(sigmas), if sg.is_some() { "" } else { ", the default" }, short(tol.unwrap_or(0.))),
        None => println!("  %GRR of the tolerance         not given (no --tolerance)"),
    }
    println!("  Distinct categories (ndc)     {} (1.41 x part sigma over gauge sigma, cut to a whole number; 5 or more is the usual wish)", g.ndc.floor());
    println!("  Read                          {} operators, {} parts and {} trials ({} readings)", g.operators, g.parts, g.reps, g.parts * g.operators * g.reps);
    if let Some(w) = crate::gauge_out::range_words(&cells, &parts, &ops) {
        println!("note: {w}.");
        notes.push(format!("Note: {w}."));
    }
    let few: Vec<String> = asked.iter().zip([g.operators, g.parts, g.reps]).filter_map(|((what, least), n)| least.filter(|l| n < *l).map(|l| format!("{n} {what}, and --{what}-min asks for {l}"))).collect();
    let Some((word, pct, of)) = q::grr_verdict_by(&g, share) else { fail("--judge tolerance needs --tolerance T") };
    let how = match (share, g.pct_tol) {
        (q::Share::Tolerance, _) => format!("The verdict uses the percentage of the tolerance alone (--judge tolerance). The one of the study variation is {:.2} % and was not judged", g.pct_study),
        (q::Share::Study, Some(t)) => format!("The verdict uses the percentage of the study variation alone (--judge study). The one of the tolerance is {t:.2} % and was not judged"),
        (_, Some(_)) => "The verdict uses the larger of the two percentages".to_string(),
        (_, None) => "The verdict uses the percentage of the study variation, the only one there is".to_string(),
    };
    let (code, said) = if !few.is_empty() {
        (5, format!("Not checked: the study has {}. The percentages are shown, and nothing is called good or bad.", few.join("; ")))
    } else {
        match word {
            // Two or three parts say little of the parts that will be measured, and few repeats little of the gauge.
            "PASS" if g.parts < PARTS || g.parts * g.operators * g.reps < READINGS => (5, format!("Not checked: {pct:.2} % of {of} is under 10 %, but {} parts and {} readings are too few to pass a gauge. This program passes one from {PARTS} parts and {READINGS} readings; the usual study has 10 parts, 3 operators and 2 or 3 readings.", g.parts, g.parts * g.operators * g.reps)),
            "PASS" => (0, format!("PASS. {pct:.2} % of {of} is under 10 %. {how}.")),
            "MAYBE" => (5, format!("Not a PASS: {pct:.2} % of {of} is between 10 % and 30 %: may be acceptable, your decision. {how}.")),
            _ => (1, format!("FAIL. {pct:.2} % of {of} is over 30 %. {how}.")),
        }
    };
    println!("{said}");
    if let (Some(to), Some(before)) = (to, before) {
        use quarter_report::Answer;
        let answer = match code { 0 => Answer::Held, 1 => Answer::Crossed, _ => Answer::NotChecked(said.trim_start_matches("Not checked: ").to_string()) };
        let mut r = crate::gauge_out::report(&crate::gauge_out::Study { g: &g, cells: &cells, parts: &parts, operators: &ops, what: &what, unit: &unit, tolerance: tol, sigmas, judged: (pct, of), answer, said: &said });
        let name = crate::tidy_cli::base(file);
        r.title = format!("Gauge study of {name}");
        r.made_by = format!("Entropy {}", env!("CARGO_PKG_VERSION"));
        r.date = quarter_report::today();
        r.how.extend(notes);
        r.settings = vec![("Tolerance".into(), tol.map_or("none".into(), short)), ("Standard deviations for the tolerance".into(), short(sigmas)), ("Unit of the readings".into(), if unit.is_empty() { "not given".into() } else { unit.clone() })];
        r.settings.extend(asked.iter().filter_map(|(what, least)| least.map(|l| (format!("Fewest {what} asked for"), l.to_string()))));
        let quoted = |a: &str| if a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./,=:".contains(c)) { a.to_string() } else { format!("\"{a}\"") };
        let sheet = if crate::cli::sheet_asked().is_empty() { String::new() } else { format!(" --sheet {}", quoted(crate::cli::sheet_asked())) };
        r.settings.push(("Command".into(), format!("entropy grr {}{sheet}", args.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" "))));
        if matches!(at.extension().and_then(|e| e.to_str()), Some("parquet" | "sqlite" | "db")) {
            r.unproven = crate::unproven();
        }
        // The file that was summed is the file that was read.
        if sum() != before {
            fail(&format!("{file} changed while the page was made. Nothing was written"));
        }
        r.sources = vec![quarter_report::Source { name, sha256: before }];
        let bytes = if kind.as_deref() == Some("html") { quarter_report::page::page(&r).into_bytes() } else { quarter_report::book::book(&r).unwrap_or_else(|e| fail(&e)) };
        crate::lists_out::write_new(std::path::Path::new(to), &bytes).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}.");
    }
    code
}
