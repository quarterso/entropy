//! The command line of the quality jobs of round 5: `chart` (S, EWMA, CUSUM and zone charts), `counts` (chi-square and Fisher),
//! `rate` (a fraction defective or a share), `ab` (two conversion rates), `nominal` (one process against a nominal mean or spread),
//! `linearity` (bias and linearity of a gauge), `stability` (a gauge over time), `agreement` (attribute agreement) and `uncertainty`
//! (a budget of Type A and B sources). The numbers are in `quality2`. Exit codes: 0 answered (or PASS), 1 FAIL or a difference
//! shown, 2 bad input, 5 not checked. A blank, a word among numbers, a file cut inside its last number or a table that Entropy
//! changed is never read as a zero: the answer is Not checked. Where an answer rests on too few values, the least is said, and
//! is said to be this program's own choice.

use std::collections::HashMap;

use crate::chart_svg::{Pane, draw};
use crate::cli::{fail, flags, stopped_by_doubt, stopped_by_gap};
use crate::groups::p_value;
use crate::quality2 as q;
use crate::quality_cli::{label, num, nums, open, plural, positive, share};
use crate::sheet::{Sheet, short};
use crate::tidy_cli::{base, free};

pub fn run(cmd: &str, args: &[String]) -> i32 {
    match cmd {
        "chart" => chart(args),
        "counts" => counts(args),
        "rate" => rate(args),
        "ab" => ab(args),
        "nominal" => nominal(args),
        "linearity" => linearity(args),
        "stability" => stability(args),
        "agreement" => agreement(args),
        _ => uncertainty(args),
    }
}

fn level(set: &HashMap<&str, &str>) -> f64 {
    if set.contains_key("--level") { share(set, "--level") } else { 0.95 }
}

fn pct(x: f64) -> String {
    format!("{} %", short(x * 100.))
}

/// Two words that differ only in capitals or in the spaces round them: one thing spelled twice, or two things. Nobody but the person knows.
pub(crate) fn spelled_twice(words: &[String]) -> Option<(&str, &str)> {
    let mut seen: HashMap<String, &str> = HashMap::new();
    words.iter().find_map(|w| seen.insert(w.trim().to_lowercase(), w).map(|o| (o, w.as_str())))
}

/// The first row (from 1) whose number is blank or no number.
fn first_bad(v: &[f64]) -> Option<usize> {
    v.iter().position(|x| !x.is_finite()).map(|i| i + 1)
}

// ---------------------------------------------------------------- 99

/// Writes the picture of a chart, and says so.
fn picture(to: Option<&str>, title: &str, axis: &str, ticks: (&str, &str), panes: &[Pane]) {
    if let Some(to) = to {
        crate::lists_out::write_new(std::path::Path::new(to), draw(title, axis, ticks, panes).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: the chart with its limits, and a red ring on every signal.");
    }
}

fn chart(args: &[String]) -> i32 {
    const LEAST: usize = 20;
    let (set, plain) = flags(args, &["--type", "--by", "--target", "--sigma", "--lambda", "--l", "--k", "--h", "--svg"]);
    let [file, column] = plain.as_slice() else { fail("usage: entropy chart FILE COLUMN --type s --by GROUP   or   --type ewma|cusum|zone [--target X] [--sigma S] [--lambda 0.2] [--l 3] [--k 0.5] [--h 5] [--svg NEW.svg]") };
    let svg = set.get("--svg").copied();
    free(svg, file);
    let kind = set.get("--type").copied().unwrap_or_else(|| fail("--type is needed: s, ewma, cusum or zone"));
    if kind == "s" {
        return s_chart(file, column, &set, LEAST);
    }
    if !matches!(kind, "ewma" | "cusum" | "zone") {
        fail(&format!("--type is s, ewma, cusum or zone, not {kind}"));
    }
    if set.contains_key("--by") {
        fail("an EWMA, CUSUM or zone chart here takes single values, one row each, in time order. --by is for the S chart");
    }
    let given_target = num(&set, "--target");
    let given_sigma = positive(&set, "--sigma");
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let v = nums(&s, ix[0]);
    println!("{}-chart of {}", kind, label(&s.columns[ix[0]]));
    if let Some(r) = first_bad(v) {
        println!("Not checked: the value in row {r} is blank or no number, and may be a reading nobody took. Nothing was charted.");
        return 5;
    }
    if v.len() < 2 {
        println!("Not checked: {}, and a chart needs at least 2.", plural(v.len(), "value", "values"));
        return 5;
    }
    let target = given_target.unwrap_or_else(|| crate::quality::mean_sd(v).0);
    let sigma = given_sigma.unwrap_or_else(|| q::moving_range_sigma(v));
    if !(sigma > 0.) {
        println!("Not checked: the values do not vary, so the limits would sit on the centre line. Measure with more digits, or give --sigma.");
        return 5;
    }
    println!("  Points                {}", v.len());
    println!("  Target                {}{}", short(target), if given_target.is_some() { " (given)" } else { " (the mean of these values)" });
    println!("  Sigma                 {}{}", short(sigma), if given_sigma.is_some() { " (given)" } else { " (average moving range over 1.128)" });
    let estimated = given_target.is_none() || given_sigma.is_none();
    let rows = |at: &[usize]| at.iter().take(10).map(|i| format!("row {}", i + 1)).collect::<Vec<_>>().join(", ");
    let more = |n: usize| if n > 10 { format!(" and {} more", n - 10) } else { String::new() };
    let flat = |name: &str, at: f64| (name.to_string(), vec![at; v.len()]);
    let (found, pane) = match kind {
        "ewma" => {
            let lambda = positive(&set, "--lambda").unwrap_or(0.2);
            let l = positive(&set, "--l").unwrap_or(3.);
            if lambda > 1. {
                fail("--lambda is the weight of the newest value, above 0 and at most 1");
            }
            let e = q::ewma(v, target, sigma, lambda, l);
            println!("  Weight lambda         {}{}", short(lambda), if set.contains_key("--lambda") { "" } else { " (default)" });
            println!("  Limits                {} sigma of the average, wider at first and settling at +-{}", short(l), short(l * sigma * (lambda / (2. - lambda)).sqrt()));
            for i in e.out.iter().take(10) {
                println!("  row {}: EWMA {}, {} its {} limit {}", i + 1, short(e.z[*i]), if e.z[*i] > target { "above" } else { "below" }, if e.z[*i] > target { "upper" } else { "lower" }, short(if e.z[*i] > target { e.ucl[*i] } else { e.lcl[*i] }));
            }
            if !e.out.is_empty() {
                println!("Outside the limits: {}{} ({}).", rows(&e.out), more(e.out.len()), plural(e.out.len(), "point", "points"));
            }
            let marks = e.out.iter().map(|i| (0, *i)).collect();
            (!e.out.is_empty(), Pane { name: "EWMA".into(), lines: vec![flat("target", target), ("upper limit".into(), e.ucl), ("lower limit".into(), e.lcl)], series: vec![e.z], marks })
        }
        "cusum" => {
            let (k, h) = (positive(&set, "--k").unwrap_or(0.5), positive(&set, "--h").unwrap_or(5.));
            let c = q::cusum(v, target, sigma, k, h);
            println!("  Allowance K           {} sigma = {}{}", short(k), short(k * sigma), if set.contains_key("--k") { "" } else { " (default)" });
            println!("  Decision limit H      {} sigma = {}{}", short(h), short(c.limit), if set.contains_key("--h") { "" } else { " (default)" });
            for (side, at, from, sums) in [("upper", &c.up, c.up_from, &c.hi), ("lower", &c.down, c.down_from, &c.lo)] {
                if let Some(first) = at.first() {
                    println!("  row {}: the {side} sum is {}, above {}. It has been above in {}; it was last 0 at row {}, so a shift began at row {} or after.", first + 1, short(sums[*first]), short(c.limit), plural(at.len(), "row", "rows"), from.unwrap_or(0), from.unwrap_or(0) + 1);
                }
            }
            let marks = c.up.iter().map(|i| (0, *i)).chain(c.down.iter().map(|i| (1, *i))).collect();
            let name = "Upper sum (blue) and lower sum (green)".to_string();
            (!c.up.is_empty() || !c.down.is_empty(), Pane { name, lines: vec![flat("limit H", c.limit)], series: vec![c.hi, c.lo], marks })
        }
        _ => {
            let z = q::zone(v, target, sigma, [0, 2, 4, 8], 8);
            println!("  Scores                0 within 1 sigma, 2 from 1 to 2, 4 from 2 to 3, 8 beyond 3 (Jaehn); a total of 8 or more is a signal; a point on the other side of the target starts the total again");
            for i in z.signals.iter().take(10) {
                println!("  row {}: score {}, total {}", i + 1, z.score[*i], z.cumulative[*i]);
            }
            if !z.signals.is_empty() {
                println!("Signals: {}{} ({}).", rows(&z.signals), more(z.signals.len()), plural(z.signals.len(), "point", "points"));
            }
            let marks = z.signals.iter().map(|i| (0, *i)).collect();
            let total = z.cumulative.iter().map(|c| f64::from(*c)).collect();
            (!z.signals.is_empty(), Pane { name: "Total score".into(), lines: vec![flat("signal from", 8.)], series: vec![total], marks })
        }
    };
    // The values stand above the EWMA, the sums or the scores, so that a signal can be found in them.
    let values = Pane { name: s.columns[ix[0]].name.clone(), series: vec![v.to_vec()], lines: vec![flat("target", target)], marks: vec![] };
    picture(svg, &format!("{kind} chart of {} ({})", s.columns[ix[0]].name, base(file)), "row, in time order", ("1", &v.len().to_string()), &[values, pane]);
    if estimated && found {
        println!("note: the target or the sigma comes from these same values, so a shift that lasts pulls them toward itself. Give --target and --sigma from a period that was in control to hold the later values against.");
    }
    if found {
        return 1;
    }
    if v.len() < LEAST {
        println!("Not checked: {} points, and this program passes a chart from {LEAST} (its own choice). No signal is not a statement that the process is steady.", v.len());
        return 5;
    }
    println!("No signal.");
    0
}

fn s_chart(file: &str, column: &str, set: &HashMap<&str, &str>, least: usize) -> i32 {
    let by = set.get("--by").unwrap_or_else(|| fail("--by GROUP is needed: the S chart is of the standard deviations of subgroups"));
    if set.contains_key("--target") || set.contains_key("--sigma") {
        fail("an S chart takes its centre from the subgroups: --target and --sigma are for the EWMA, CUSUM and zone charts");
    }
    let Some((s, ix)) = open(file, &[column, *by]) else { return 5 };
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
    println!("S chart of {} by {}", label(&s.columns[ix[0]]), gc.name);
    if left > 0 {
        println!("Not checked: {} a blank group or a value that is blank or no number (the first is row {first}), so the subgroups are not whole.", plural(left, "row has", "rows have"));
        return 5;
    }
    let c = match q::s_chart(&groups) {
        Ok(c) => c,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  Subgroups             {}, of {} values each", c.points.len(), c.size);
    println!("  Centre line           {} (the mean of the subgroups' standard deviations)", short(c.centre));
    println!("  Upper limit           {} = B4 {} x centre", short(c.ucl), short(c.b4));
    println!("  Lower limit           {} = B3 {} x centre", short(c.lcl), short(c.b3));
    println!("  B3 and B4 are 1 -+ 3 sqrt(1 - c4^2) / c4 with c4 = {} for {} values; B3 is not below 0", short(q::c4(c.size)), c.size);
    let out: Vec<&q::SPoint> = c.points.iter().filter(|p| p.out != 0).collect();
    for p in c.points.iter().take(30) {
        println!("  {:<14} {}{}", p.name, short(p.s), match p.out { 1 => "  ABOVE", -1 => "  BELOW", _ => "" });
    }
    if c.points.len() > 30 {
        println!("  ... {} more subgroups", c.points.len() - 30);
    }
    let n = c.points.len();
    let marks = c.points.iter().enumerate().filter(|(_, p)| p.out != 0).map(|(i, _)| (0, i)).collect();
    let lines = [("centre", c.centre), ("upper limit", c.ucl), ("lower limit", c.lcl)].map(|(name, at)| (name.to_string(), vec![at; n])).to_vec();
    let pane = Pane { name: "Standard deviation of each subgroup".into(), series: vec![c.points.iter().map(|p| p.s).collect()], lines, marks };
    let ends = (c.points.first().map_or("", |p| p.name.as_str()), c.points.last().map_or("", |p| p.name.as_str()));
    picture(set.get("--svg").copied(), &format!("S chart of {} by {} ({})", s.columns[ix[0]].name, gc.name, base(file)), "subgroup", ends, &[pane]);
    println!("Only the limits are checked, not the run rules.");
    if !out.is_empty() {
        let words: Vec<String> = out.iter().take(10).map(|p| format!("subgroup {} ({} {} its limit {})", p.name, short(p.s), if p.out > 0 { "above" } else { "below" }, short(if p.out > 0 { c.ucl } else { c.lcl }))).collect();
        println!("Outside the limits: {}.", words.join("; "));
        return 1;
    }
    if c.points.len() < least {
        println!("Not checked: {} subgroups, and this program passes a chart from {least} (its own choice). None is outside, and that is not a statement that the process is steady.", c.points.len());
        return 5;
    }
    println!("No subgroup is outside the limits.");
    0
}

// ---------------------------------------------------------------- the counts of 60 and 61

/// The columns that give events and items, as words: `(names, event)`.
fn how<'a>(set: &HashMap<&str, &'a str>, lead: &[&'a str]) -> (Vec<&'a str>, Option<&'a str>) {
    let mut names = lead.to_vec();
    match (set.get("--result"), set.get("--event"), set.get("--defects"), set.get("--size")) {
        (Some(r), Some(e), None, None) => {
            names.push(*r);
            (names, Some(*e))
        }
        (None, None, Some(d), Some(z)) => {
            names.push(*d);
            names.push(*z);
            (names, None)
        }
        _ => fail("name the counts one way: --result COLUMN --event WORD (a row for each item; the event is the word that counts, such as FAIL), or --defects COLUMN --size COLUMN (the events and the items of each lot)"),
    }
}

/// Events and items in `rows`, or the reason that the rows cannot be counted.
fn tally(s: &Sheet, ix: &[usize], at: usize, event: Option<&str>, rows: &[usize], guard: bool) -> Result<(f64, f64), String> {
    match event {
        Some(e) => {
            let c = &s.columns[ix[at]];
            let (mut x, mut words) = (0., vec![]);
            for r in rows {
                let t = c.text(*r);
                // N/A, - and the like are no result, unless that is the word that is counted.
                if t.is_empty() || crate::sheet::nothing(&t) && !t.eq_ignore_ascii_case(e) {
                    return Err(format!("row {} has no result in {}, and may be an item nobody tested", r + 1, c.name));
                }
                if t.eq_ignore_ascii_case(e) {
                    x += 1.;
                } else if !words.contains(&t) {
                    words.push(t);
                }
            }
            if guard && x == 0. && !rows.is_empty() {
                return Err(format!("no row says {e}: the words in {} are {}. A word that is spelled differently would count as no event at all. If there truly is none, give the counts with --defects and --size", c.name, words.iter().take(8).cloned().collect::<Vec<_>>().join(", ")));
            }
            Ok((x, rows.len() as f64))
        }
        None => {
            let (d, z) = (nums(s, ix[at]), nums(s, ix[at + 1]));
            let (mut x, mut n) = (0., 0.);
            for r in rows {
                let (a, b) = (d[*r], z[*r]);
                if !a.is_finite() || !b.is_finite() {
                    return Err(format!("row {} has a blank or no number in {} or {}, and may be a lot nobody counted", r + 1, s.columns[ix[at]].name, s.columns[ix[at + 1]].name));
                }
                if a < 0. || b < 1. || a > b || a != a.trunc() || b != b.trunc() {
                    fail(&format!("row {}: {} events out of {} items is not possible (whole numbers, not above the items)", r + 1, short(a), short(b)));
                }
                x += a;
                n += b;
            }
            Ok((x, n))
        }
    }
}

/// Why the items that are no event are not known to be good: the column has more than one other word, and nobody said that each of them is
/// no event. ABORTED, or FIAL for FAIL, would count as good. `--good` names the words that are.
fn others(s: &Sheet, i: usize, event: Option<&str>, good: Option<&str>) -> Option<String> {
    let e = event?;
    let named: Vec<String> = good.map_or_else(Vec::new, |g| g.split(',').map(|w| w.trim().to_lowercase()).collect());
    let c = &s.columns[i];
    let mut words: Vec<String> = vec![];
    for r in 0..s.rows {
        let t = c.text(r).trim().to_string();
        if !t.eq_ignore_ascii_case(e) && !named.contains(&t.to_lowercase()) && !words.iter().any(|w| w.eq_ignore_ascii_case(&t)) {
            words.push(t);
        }
    }
    // One other word is the other result. With --good every word has to be named.
    if words.is_empty() || words.len() == 1 && named.is_empty() {
        return None;
    }
    Some(format!("{} has {} beside {e}, and every one was counted as no event. Name the words that are good with --good, such as --good \"{}\"", c.name, words.iter().take(8).cloned().collect::<Vec<_>>().join(", "), words[0]))
}

fn counts(args: &[String]) -> i32 {
    const LEAST: f64 = 20.;
    let (set, plain) = flags(args, &["--row", "--col", "--count"]);
    let [file] = plain.as_slice() else { fail("usage: entropy counts FILE --row COLUMN --col COLUMN [--count COLUMN]") };
    let (rc, cc) = (*set.get("--row").unwrap_or_else(|| fail("--row COLUMN is needed")), *set.get("--col").unwrap_or_else(|| fail("--col COLUMN is needed")));
    let mut names = vec![rc, cc];
    if let Some(n) = set.get("--count") {
        names.push(n);
    }
    let Some((s, ix)) = open(file, &names) else { return 5 };
    let (rcol, ccol) = (&s.columns[ix[0]], &s.columns[ix[1]]);
    println!("Counts of {} by {}", rcol.name, ccol.name);
    let weight = ix.get(2).map(|i| nums(&s, *i));
    let (mut rows, mut cols): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut seen: Vec<(usize, usize, f64)> = vec![];
    let at = |v: &mut Vec<String>, k: String| v.iter().position(|e| *e == k).unwrap_or_else(|| { v.push(k); v.len() - 1 });
    for r in 0..s.rows {
        let (a, b) = (s.group(rcol, r), s.group(ccol, r));
        let w = weight.map_or(1., |w| w[r]);
        if a.is_empty() || b.is_empty() || !w.is_finite() {
            println!("Not checked: row {} has a blank {}, or a count that is blank or no number, and may be an item nobody entered. Nothing was counted.", r + 1, if a.is_empty() { &rcol.name } else { &ccol.name });
            return 5;
        }
        if w < 0. || w != w.trunc() {
            fail(&format!("row {}: the count {} is not a whole number from 0 up", r + 1, short(w)));
        }
        seen.push((at(&mut rows, a), at(&mut cols, b), w));
    }
    if let Some((a, b)) = spelled_twice(&rows).or_else(|| spelled_twice(&cols)) {
        println!("Not checked: \"{a}\" and \"{b}\" differ only in capitals. Write them one way if they are the same, or the counts are split.");
        return 5;
    }
    let mut table = vec![vec![0.; cols.len()]; rows.len()];
    for (a, b, w) in seen {
        table[a][b] += w;
    }
    println!("  {:<14} {}", "", cols.iter().map(|c| format!("{c:>10}")).collect::<Vec<_>>().join(" "));
    for (i, r) in rows.iter().enumerate() {
        println!("  {:<14} {}", r, table[i].iter().map(|x| format!("{:>10}", short(*x))).collect::<Vec<_>>().join(" "));
    }
    let c = match q::chi_square(&table) {
        Ok(c) => c,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  {} items. Expected counts if the two did not depend on each other: {}", short(c.n), c.expected.iter().map(|r| r.iter().map(|x| short(*x)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" / "));
    println!("  Chi-square {} on {} degrees of freedom, {}", short(c.chi2), short(c.df), p_value(c.p));
    let p = if c.holds {
        c.p
    } else {
        println!("Chi-square does not hold here: the smallest expected count is {} and {} of {} cells are under 5 (Cochran's rule: it needs every expected count at least 1 and no more than 1 cell in 5 under 5). The exact test is used instead.", short(c.smallest), c.under_five, c.expected.len() * c.expected[0].len());
        let ints: Vec<Vec<u64>> = table.iter().map(|r| r.iter().map(|x| *x as u64).collect()).collect();
        match q::fisher_exact(&ints) {
            Ok(p) => {
                println!("  Fisher's exact test{}: {}", if ints.len() == 2 && ints[0].len() == 2 { "" } else { " (Freeman and Halton, for more than 2 x 2)" }, p_value(p));
                p
            }
            Err(e) => {
                println!("Not checked: {e}.");
                return 5;
            }
        }
    };
    if p < 0.05 {
        println!("The two depend on each other (p under 0.05).");
        return 1;
    }
    if c.n < LEAST {
        println!("Not checked: {} items, and this program passes a test from {} (its own choice). No dependence shown is not the same as none.", short(c.n), short(LEAST));
        return 5;
    }
    println!("No dependence is shown. That is not the same as none: with {} items only a clear one is seen.", short(c.n));
    0
}

fn rate(args: &[String]) -> i32 {
    const LEAST: f64 = 30.;
    let (set, plain) = flags(args, &["--result", "--event", "--good", "--defects", "--size", "--target", "--level"]);
    let [file] = plain.as_slice() else { fail("usage: entropy rate FILE (--result COLUMN --event WORD [--good WORD,WORD] | --defects COLUMN --size COLUMN) [--target P] [--level 0.95]") };
    let (names, event) = how(&set, &[]);
    let lv = level(&set);
    let target = set.contains_key("--target").then(|| share(&set, "--target"));
    let Some((s, ix)) = open(file, &names) else { return 5 };
    let all: Vec<usize> = (0..s.rows).collect();
    let (x, n) = match tally(&s, &ix, 0, event, &all, true) {
        Ok(t) => t,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    if n < 1. {
        println!("Not checked: no item.");
        return 5;
    }
    println!("Fraction defective of {}", names.join(" and "));
    println!("  {} of {} items: {} ({})", short(x), short(n), short(x / n), pct(x / n));
    let (wl, wh) = q::wilson(x, n, lv);
    let (cl, ch) = q::clopper_pearson(x, n, lv);
    println!("  {} interval (Wilson)            {} to {}", pct(lv), short(wl), short(wh));
    println!("  {} interval (exact, Clopper-Pearson) {} to {}", pct(lv), short(cl), short(ch));
    let unsure = others(&s, ix[0], event, set.get("--good").copied());
    if let Some(w) = &unsure {
        println!("Not checked: {w}.");
    }
    let Some(p0) = target else { return if unsure.is_some() { 5 } else { 0 } };
    if n > 20_000_000. {
        println!("Not checked: {} items are more than the exact binomial test walks (20 000 000). The intervals above stand.", short(n));
        return 5;
    }
    let p = q::binomial_two_sided(x as u64, n as u64, p0);
    println!("  Against the target {}: exact binomial test, {}", short(p0), p_value(p));
    if p < 0.05 {
        println!("The share differs from the target {} (p under 0.05): it is {}, and the interval is {} to {}.", short(p0), short(x / n), short(cl), short(ch));
        return 1;
    }
    if n < LEAST {
        println!("Not checked: {} items, and this program passes a share from {} (its own choice). No difference shown is not the same as on target: the exact interval runs from {} to {}.", short(n), short(LEAST), short(cl), short(ch));
        return 5;
    }
    println!("No difference from the target {} is shown. That is not the same as on target: the exact interval says the share may be anywhere from {} to {}.", short(p0), short(cl), short(ch));
    if unsure.is_some() { 5 } else { 0 }
}

fn ab(args: &[String]) -> i32 {
    const LEAST: f64 = 20.;
    let (set, plain) = flags(args, &["--group", "--result", "--event", "--good", "--defects", "--size", "--level"]);
    let [file] = plain.as_slice() else { fail("usage: entropy ab FILE --group COLUMN (--result COLUMN --event WORD [--good WORD,WORD] | --defects COLUMN --size COLUMN) [--level 0.95]") };
    let g = *set.get("--group").unwrap_or_else(|| fail("--group COLUMN is needed: the column that says which version a row belongs to"));
    let (names, event) = how(&set, &[g]);
    let lv = level(&set);
    let Some((s, ix)) = open(file, &names) else { return 5 };
    let gc = &s.columns[ix[0]];
    let mut groups: Vec<(String, Vec<usize>)> = vec![];
    for r in 0..s.rows {
        let w = s.group(gc, r);
        if w.is_empty() {
            println!("Not checked: row {} has no group in {}, and may be a row nobody assigned. Nothing was counted.", r + 1, gc.name);
            return 5;
        }
        match groups.iter_mut().find(|(n, _)| *n == w) {
            Some((_, v)) => v.push(r),
            None => groups.push((w, vec![r])),
        }
    }
    if groups.len() != 2 {
        fail(&format!("an A/B test compares two groups, and {} has {}: {}", gc.name, groups.len(), groups.iter().take(6).map(|g| g.0.clone()).collect::<Vec<_>>().join(", ")));
    }
    // The event word has to be somewhere in the column: a group with none is a result, the word spelled wrongly is not.
    let every: Vec<usize> = (0..s.rows).collect();
    if let Err(e) = tally(&s, &ix, 1, event, &every, true) {
        println!("Not checked: {e}.");
        return 5;
    }
    let mut x = [0.; 2];
    let mut n = [0.; 2];
    for (i, (_, rows)) in groups.iter().enumerate() {
        match tally(&s, &ix, 1, event, rows, false) {
            Ok((a, b)) => (x[i], n[i]) = (a, b),
            Err(e) => {
                println!("Not checked: {e} (group {}).", groups[i].0);
                return 5;
            }
        }
    }
    let r = match q::ab(x, n, lv) {
        Ok(r) => r,
        Err(e) => fail(&e),
    };
    println!("A/B test of {} between {} and {}", names[1..].join(" and "), groups[0].0, groups[1].0);
    for i in 0..2 {
        println!("  {:<14} {} of {} = {} ({})", groups[i].0, short(r.x[i]), short(r.n[i]), short(r.p[i]), pct(r.p[i]));
    }
    println!("  Difference ({} minus {})  {} ({} points)", groups[1].0, groups[0].0, short(r.diff), short(r.diff * 100.));
    println!("  {} interval of the difference (Newcombe)  {} to {}", pct(lv), short(r.low), short(r.high));
    let Some(luck) = r.luck else {
        println!("Not checked: no item in either group has the event (or every item has), so there is nothing to compare. The interval above is all there is.");
        return 5;
    };
    println!("  {}: {}", r.test, p_value(luck));
    if r.test.starts_with("Fisher") {
        println!("The z test does not hold here (an expected count is under 1, or more than 1 cell in 5 is under 5), so Fisher's exact test is used.");
    }
    if luck < 0.05 {
        println!("A difference is shown: {} is {} points {} than {}, and the interval of the difference is {} to {}.", groups[1].0, short(r.diff.abs() * 100.), if r.diff > 0. { "higher" } else { "lower" }, groups[0].0, short(r.low), short(r.high));
        return 1;
    }
    println!("No difference is shown. That is not the same as the two being the same: the difference may be anywhere from {} to {}.", short(r.low), short(r.high));
    if let Some(d) = r.detectable {
        println!("With these numbers a difference under about {} points would probably be missed (80 % power at 5 %, normal approximation).", short(d * 100.));
    }
    if r.n[0].min(r.n[1]) < LEAST {
        println!("Not checked: a group has {} items, and this program passes a comparison from {} in each (its own choice).", short(r.n[0].min(r.n[1])), short(LEAST));
        return 5;
    }
    if let Some(w) = others(&s, ix[1], event, set.get("--good").copied()) {
        println!("Not checked: {w}.");
        return 5;
    }
    0
}

// ---------------------------------------------------------------- 54

fn nominal(args: &[String]) -> i32 {
    const LEAST: usize = 5;
    let (set, plain) = flags(args, &["--mean", "--sd", "--level"]);
    let [file, column] = plain.as_slice() else { fail("usage: entropy nominal FILE COLUMN [--mean X] [--sd S] [--level 0.95]") };
    let (m0, s0) = (num(&set, "--mean"), positive(&set, "--sd"));
    if m0.is_none() && s0.is_none() {
        fail("give the nominal value to compare with: --mean X, --sd S, or both");
    }
    let lv = level(&set);
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    let v = nums(&s, ix[0]);
    println!("{} against a nominal {}", label(&s.columns[ix[0]]), [m0.map(|m| format!("mean {}", short(m))), s0.map(|d| format!("standard deviation {}", short(d)))].into_iter().flatten().collect::<Vec<_>>().join(" and "));
    if let Some(r) = first_bad(v) {
        println!("Not checked: the value in row {r} is blank or no number, and may be a reading nobody took.");
        return 5;
    }
    let r = match q::nominal(v, m0, s0, lv) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  Values                {}", r.n);
    println!("  Mean                  {}", short(r.mean));
    println!("  Standard deviation    {}", short(r.sd));
    let mut differs = false;
    if let Some((m, t, p, lo, hi)) = r.mean_test {
        println!("  Mean against {}: t = {} on {} degrees of freedom, {}", short(m), short(t), short(r.df), p_value(p));
        println!("  {} interval of the mean   {} to {}", pct(lv), short(lo), short(hi));
        if p < 0.05 {
            println!("The mean differs from the nominal {} (it is {}).", short(m), short(r.mean));
            differs = true;
        } else {
            println!("No difference of the mean from {} is shown. That is not the same as equal: the mean may be anywhere from {} to {}.", short(m), short(lo), short(hi));
        }
    }
    if let Some((d, chi, p, lo, hi)) = r.sd_test {
        println!("  Spread against {}: chi-square = {} on {} degrees of freedom, {} (two-sided)", short(d), short(chi), short(r.df), p_value(p));
        println!("  {} interval of the standard deviation   {} to {}", pct(lv), short(lo), short(hi));
        println!("note: the test of the spread leans on the values being normal (see `entropy normality`); the test of the mean leans on it much less.");
        if p < 0.05 {
            println!("The spread differs from the nominal {} (it is {}).", short(d), short(r.sd));
            differs = true;
        } else {
            println!("No difference of the spread from {} is shown. That is not the same as equal: it may be anywhere from {} to {}.", short(d), short(lo), short(hi));
        }
    }
    if differs {
        return 1;
    }
    if r.n < LEAST {
        println!("Not checked: {} values, and this program passes a process from {LEAST} (its own choice).", r.n);
        return 5;
    }
    if let Some((at, gap)) = q::lone(v) {
        let rest = q::without(v, at);
        let same = match q::nominal(&rest, m0, s0, lv) {
            Ok(r) => [r.mean_test, r.sd_test].into_iter().flatten().all(|t| t.2 >= 0.05),
            // The others are all equal: they show no difference only when they stand on the nominal mean.
            Err(_) => s0.is_none() && m0.is_some_and(|m| rest.iter().all(|x| *x == m)),
        };
        if !same {
            println!("Not checked: the reading {} lies {} from the mean of the others and may be wrong. Without it the answer is not the same. Look at that reading first.", short(v[at]), short(gap));
            return 5;
        }
    }
    0
}

// ---------------------------------------------------------------- 111

fn linearity(args: &[String]) -> i32 {
    const LEVELS: usize = 5;
    const EACH: usize = 2;
    let (set, plain) = flags(args, &["--reference", "--value", "--variation"]);
    let [file] = plain.as_slice() else { fail("usage: entropy linearity FILE --reference COLUMN --value COLUMN [--variation V]") };
    let rc = *set.get("--reference").unwrap_or_else(|| fail("--reference COLUMN is needed: the known value of the part, in a row for each reading"));
    let vc = *set.get("--value").unwrap_or_else(|| fail("--value COLUMN is needed: the reading"));
    let variation = positive(&set, "--variation");
    let Some((s, ix)) = open(file, &[rc, vc]) else { return 5 };
    let (refs, vals) = (nums(&s, ix[0]), nums(&s, ix[1]));
    println!("Bias and linearity of {} against {}", label(&s.columns[ix[1]]), s.columns[ix[0]].name);
    if let Some(said) = s.columns_apart(&ix) {
        println!("Not checked: the reference and the reading are not in one unit: {said}. Convert them to one unit first.");
        return 5;
    }
    for (what, v) in [("reference", refs), ("reading", vals)] {
        if let Some(r) = first_bad(v) {
            println!("Not checked: the {what} in row {r} is blank or no number, and may be a reading nobody took.");
            return 5;
        }
    }
    let data: Vec<(f64, f64)> = refs.iter().copied().zip(vals.iter().copied()).collect();
    let l = match q::linearity(&data) {
        Ok(l) => l,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  {} readings at {} reference values. Bias is the reading less the reference.", l.points, l.levels.len());
    println!("  {:>12} {:>9} {:>12} {:>12} {:>9} {:>10}", "reference", "readings", "mean bias", "st. dev.", "t", "p");
    for v in &l.levels {
        println!("  {:>12} {:>9} {:>12} {:>12} {:>9} {:>10}", short(v.reference), v.n, short(v.bias), short(v.sd), v.t.map_or("-".to_string(), short), v.p.map_or("-".to_string(), |p| short((p * 10000.).round() / 10000.)));
    }
    match (l.overall_t, l.overall_p) {
        (Some(t), Some(p)) => println!("  Average bias {}: t = {} on {} degrees of freedom, {}", short(l.overall_bias), short(t), l.points - 1, p_value(p)),
        _ => println!("  Average bias {} (every bias is equal, so there is no t)", short(l.overall_bias)),
    }
    let ln = &l.line;
    println!("  Bias = {} + {} x reference: slope {} (standard error {}), t = {} on {} degrees of freedom, {}, R-squared {}", short(ln.intercept), short(ln.slope), short(ln.slope), short(ln.se_slope), short(ln.t), short(ln.df), p_value(ln.p), short(ln.r2));
    println!("  %Linearity (the slope times 100, as the AIAG manual has it) {} %", short(ln.slope.abs() * 100.));
    if let Some(v) = variation {
        println!("  Linearity (|slope| x process variation {}) {}", short(v), short(ln.slope.abs() * v));
    }
    let few: Vec<String> = l.levels.iter().filter(|v| v.n < EACH).map(|v| short(v.reference)).collect();
    // Readings that are all off by the same amount have no t, and are off all the same.
    let shown_bias = l.overall_p.map_or(l.overall_bias != 0., |p| p < 0.05);
    let shown_line = ln.p < 0.05;
    // Biases that cancel over the range (high in the middle, low at the ends) leave the average and the slope at 0. Each reference value
    // is tested on its own, at 5 % shared among them.
    let off: Vec<String> = l.levels.iter().filter(|v| v.n >= EACH && v.p.map_or(v.bias != 0., |p| p * (l.levels.len() as f64) < 0.05)).map(|v| format!("{} (by {})", short(v.reference), short(v.bias))).collect();
    for w in l.wild(&data) {
        println!("note: the reading {} at the reference {} lies {} from the mean of the others there. One of them may be wrong, and a wrong reading can hide a bias. Look at them.", short(w.reading), short(w.reference), short(w.gap));
    }
    if shown_line {
        println!("FAIL. The bias changes with the size of the part: {} per unit of reference (p under 0.05).", short(ln.slope));
    }
    if shown_bias {
        println!("FAIL. The average bias {} differs from 0 (p under 0.05).", short(l.overall_bias));
    }
    if !off.is_empty() {
        println!("FAIL. The gauge is off at the reference {}, tested one by one at 5 % shared among the {} of them.", off.join(", "), l.levels.len());
    }
    if shown_line || shown_bias || !off.is_empty() {
        return 1;
    }
    if l.levels.len() < LEVELS || !few.is_empty() {
        println!("Not checked: {} reference values with {}, and this program passes a gauge from {LEVELS} reference values with {EACH} readings or more at each (its own choice; the usual study has 5 parts and 10 readings of each).{}", l.levels.len(), if few.is_empty() { "enough readings".to_string() } else { format!("a single reading at {}", few.join(", ")) }, if l.levels.len() < LEVELS { "" } else { "" });
        return 5;
    }
    println!("No bias and no linearity is shown. That is not the same as none: the slope may be {} +- {} (one standard error).", short(ln.slope), short(ln.se_slope));
    0
}

// ---------------------------------------------------------------- 112

fn stability(args: &[String]) -> i32 {
    const LEAST: usize = 20;
    let (set, plain) = flags(args, &["--time", "--reference", "--svg"]);
    let [file, column] = plain.as_slice() else { fail("usage: entropy stability FILE COLUMN [--time COLUMN] [--reference X] [--svg NEW.svg]   readings of one master part, in the order they were taken") };
    let svg = set.get("--svg").copied();
    free(svg, file);
    let reference = num(&set, "--reference");
    let mut names = vec![column.as_str()];
    if let Some(t) = set.get("--time") {
        names.push(t);
    }
    let Some((s, ix)) = open(file, &names) else { return 5 };
    let v = nums(&s, ix[0]);
    println!("Stability of {} over time (a gauge run chart)", label(&s.columns[ix[0]]));
    if let Some(r) = first_bad(v) {
        println!("Not checked: the reading in row {r} is blank or no number, and may be a reading nobody took.");
        return 5;
    }
    let t: Vec<f64> = match ix.get(1) {
        Some(i) => {
            let t = nums(&s, *i).to_vec();
            if let Some(r) = first_bad(&t) {
                println!("Not checked: the time in row {r} is blank or no number.");
                return 5;
            }
            if let Some(r) = t.windows(2).position(|w| w[1] <= w[0]) {
                println!("Not checked: the time does not rise from row {} to row {}, so the readings are not in the order they were taken.", r + 1, r + 2);
                return 5;
            }
            t
        }
        None => (1..=v.len()).map(|i| i as f64).collect(),
    };
    let per = if ix.len() > 1 { format!("per unit of {}", s.columns[ix[1]].name) } else { "per reading".to_string() };
    let c = match crate::control::control(v, None, &[]) {
        Ok(c) => c,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  Readings              {}", v.len());
    for (k, x) in c.limits().iter().take(5) {
        println!("  {k:<26} {x}");
    }
    println!("  {}", c.first_line());
    for h in c.hits.iter().take(10) {
        println!("  break: {}", c.where_is(h));
    }
    let panes: Vec<Pane> = c.panels.iter().enumerate().map(|(k, p)| Pane {
        name: p.name.into(),
        series: vec![p.y.clone()],
        lines: vec![("centre".into(), p.center.clone()), ("upper limit".into(), p.ucl.clone()), ("lower limit".into(), p.lcl.clone())],
        marks: c.hits.iter().filter(|h| h.panel == k).map(|h| (0, h.point)).collect(),
    }).collect();
    picture(svg, &format!("Stability of {} ({})", s.columns[ix[0]].name, base(file)), "reading, in time order", ("1", &v.len().to_string()), &panes);
    let mut unstable = !c.hits.is_empty();
    match q::line(&t, v) {
        Ok(ln) => {
            println!("  Trend: {} {per} (standard error {}), t = {} on {} degrees of freedom, {}", short(ln.slope), short(ln.se_slope), short(ln.t), short(ln.df), p_value(ln.p));
            if ln.p < 0.05 {
                println!("  The readings drift: they move {} {per}.", short(ln.slope));
                unstable = true;
            }
        }
        Err(e) => println!("  Trend: not worked out ({e})."),
    }
    let r = q::runs_about_median(v);
    match (r.expected, r.z, r.p) {
        (Some(e), Some(z), Some(p)) => {
            println!("  Runs about the median: {} above, {} below{}, {} runs where {} are expected, z = {}, {}", r.above, r.below, if r.on > 0 { format!(" ({} on it, left out)", r.on) } else { String::new() }, r.runs, short(e), short(z), p_value(p));
            if p < 0.05 {
                println!("  {}", if z < 0. { "Too few runs: the readings cluster (a drift or a step)." } else { "Too many runs: the readings swing up and down." });
                unstable = true;
            }
        }
        _ => println!("  Runs about the median: not worked out (all the readings are on one side of the median or on it)."),
    }
    if let Some(m) = reference {
        match q::nominal(v, Some(m), None, 0.95) {
            Ok(n) => {
                let (_, tt, p, _, _) = n.mean_test.unwrap_or_default();
                println!("  Bias against the reference {}: {} (mean {}), t = {}, {}", short(m), short(n.mean - m), short(n.mean), short(tt), p_value(p));
                if p < 0.05 {
                    println!("  The gauge reads off the reference.");
                    unstable = true;
                }
            }
            Err(e) => println!("  Bias against the reference: not worked out ({e})."),
        }
    }
    println!("note: the chart rules, the trend and the runs are three checks at 5 % each, so a gauge that is steady is called unstable about 1 time in 7.");
    if unstable {
        println!("NOT STABLE. See the lines above.");
        return 1;
    }
    if v.len() < LEAST {
        println!("Not checked: {} readings, and this program passes a gauge from {LEAST} (its own choice). Nothing was found, and that is not a statement that the gauge is stable.", v.len());
        return 5;
    }
    // A gauge that is stuck shows one number for ever. It breaks no rule, has no trend, and its bias has no t.
    if crate::quality::no_spread(v, crate::quality::mean_sd(v).1) {
        println!("Not checked: the readings do not vary, so the chart has no limits{}. The gauge may be stuck, or its display too coarse: read with more digits.", if reference.is_some() { " and the bias against the reference was not worked out" } else { "" });
        return 5;
    }
    println!("STABLE: nothing in the chart, the trend or the runs shows that it is not.");
    0
}

// ---------------------------------------------------------------- 113

fn agreement(args: &[String]) -> i32 {
    const LEAST: usize = 20;
    let (set, plain) = flags(args, &["--item", "--appraiser", "--rating", "--standard"]);
    let [file] = plain.as_slice() else { fail("usage: entropy agreement FILE --item COLUMN --appraiser COLUMN --rating COLUMN [--standard COLUMN]") };
    let need = |k: &str| set.get(k).copied().unwrap_or_else(|| fail(&format!("{k} COLUMN is needed")));
    let mut names = vec![need("--item"), need("--appraiser"), need("--rating")];
    if let Some(st) = set.get("--standard") {
        names.push(st);
    }
    let Some((s, ix)) = open(file, &names) else { return 5 };
    println!("Attribute agreement of {} by {}", s.columns[ix[2]].name, s.columns[ix[1]].name);
    if let Some(why) = s.merged(&s.columns[ix[0]]).or_else(|| s.merged(&s.columns[ix[1]])) {
        println!("Not checked: {why}.");
        return 5;
    }
    // One appraiser written as Ann and ann is two that agree with each other, when it is one who agrees with herself.
    for i in &ix[..2] {
        let mut names: Vec<String> = (0..s.rows).map(|r| s.written(&s.columns[*i], r).trim().to_string()).collect();
        names.sort_unstable();
        names.dedup();
        if let Some((x, y)) = spelled_twice(&names) {
            println!("Not checked: \"{x}\" and \"{y}\" in {} differ only in capitals. Write them one way if they are the same.", s.columns[*i].name);
            return 5;
        }
    }
    let mut rows = vec![];
    for r in 0..s.rows {
        // The item and the appraiser are names, and the ratings are values.
        let t: Vec<String> = ix.iter().enumerate().map(|(k, i)| { let c = &s.columns[*i]; let t = if k < 2 { s.written(c, r) } else { c.text(r) }; t.trim().to_string() }).collect();
        if t.iter().any(String::is_empty) {
            println!("Not checked: row {} has a blank {}, and may be a rating nobody gave. Nothing was compared.", r + 1, ix.iter().zip(&t).find(|x| x.1.is_empty()).map_or(String::new(), |x| s.columns[*x.0].name.clone()));
            return 5;
        }
        rows.push(q::Rating { item: t[0].clone(), appraiser: t[1].clone(), rating: t[2].clone(), standard: t.get(3).cloned() });
    }
    let a = match q::agreement(&rows) {
        Ok(a) => a,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  {} items, {} appraisers ({}), {} {} of each item by each, ratings: {}", a.items, a.appraisers.len(), a.appraisers.join(", "), a.trials, if a.trials == 1 { "rating" } else { "ratings" }, a.categories.join(", "));
    if let Some((x, y)) = spelled_twice(&a.categories) {
        println!("Not checked: the ratings \"{x}\" and \"{y}\" differ only in capitals. Write them one way if they are the same, or every such pair counts as a disagreement.");
        return 5;
    }
    let kap = |k: Option<f64>| k.map_or("not defined (every rating is in one category)".to_string(), |k| format!("kappa {}", short((k * 10000.).round() / 10000.)));
    let of = |m: usize| format!("{m} of {} ({})", a.items, pct(m as f64 / a.items as f64));
    let mut kappas: Vec<(String, Option<f64>)> = vec![];
    match &a.within {
        Some(w) => {
            println!("Within each appraiser (all the appraiser's ratings of an item the same):");
            for (i, (m, k)) in w.iter().enumerate() {
                println!("  {:<14} {}, {}", a.appraisers[i], of(*m), kap(*k));
                kappas.push((format!("within {}", a.appraisers[i]), *k));
            }
        }
        None => println!("Within each appraiser: not worked out, there is one rating of each item by each appraiser."),
    }
    match &a.between {
        Some((m, k)) => {
            println!("Between appraisers (every rating of an item the same): {}, {}", of(*m), kap(*k));
            kappas.push(("between appraisers".into(), *k));
        }
        None => println!("Between appraisers: not worked out, there is one appraiser."),
    }
    if let Some(v) = &a.versus {
        println!("Each appraiser against the standard (every rating equal to it; kappa of all the ratings against it):");
        for (i, (m, k)) in v.iter().enumerate() {
            println!("  {:<14} {}, {}", a.appraisers[i], of(*m), kap(*k));
            kappas.push((format!("{} against the standard", a.appraisers[i]), *k));
        }
    }
    if let Some((m, k)) = &a.all_versus {
        println!("All appraisers against the standard: {}, {}", of(*m), kap(*k));
        kappas.push(("all against the standard".into(), *k));
    }
    if a.versus.is_none() {
        println!("No standard was given: agreement is not correctness. The appraisers may agree with each other and all be wrong. Give --standard COLUMN with the known right answer to see how often they are right.");
    }
    println!("Kappa, as the AIAG manual reads it: 0.9 and over is good, 0.7 to 0.9 is marginal, under 0.7 is not acceptable.");
    if kappas.is_empty() {
        println!("Not checked: there is one appraiser with one rating of each item and no standard, so nothing is compared.");
        return 5;
    }
    let (worst, low) = kappas.iter().filter_map(|k| k.1.map(|x| (k.0.clone(), x))).fold(("".to_string(), f64::INFINITY), |m, k| if k.1 < m.1 { k } else { m });
    if low < 0.7 {
        println!("FAIL. The lowest kappa is {} ({worst}), under 0.7.", short(low));
        return 1;
    }
    if let Some((n, _)) = kappas.iter().find(|k| k.1.is_none()) {
        println!("Not checked: kappa is not defined for {n}, because every rating is in one category.");
        return 5;
    }
    if a.items < LEAST {
        println!("Not checked: {} items, and this program passes an agreement study from {LEAST} (its own choice; the usual study has 30 to 50). The lowest kappa is {} ({worst}).", a.items, short(low));
        return 5;
    }
    if low < 0.9 {
        println!("MAYBE. The lowest kappa is {} ({worst}): marginal (0.7 to 0.9). Your decision.", short(low));
        return 5;
    }
    println!("PASS. Every kappa is 0.9 or over; the lowest is {} ({worst}).", short(low));
    0
}

// ---------------------------------------------------------------- 117

fn uncertainty(args: &[String]) -> i32 {
    let (set, plain) = flags(args, &["--level", "--readings", "--column", "--sensitivity"]);
    let [file] = plain.as_slice() else { fail("usage: entropy uncertainty BUDGET [--level 0.95] [--readings FILE --column COLUMN [--sensitivity C]]") };
    let lv = level(&set);
    let Some((s, ix)) = open(file, &["source", "type", "value"]) else { return 5 };
    if stopped_by_gap(&s, &[]) || stopped_by_doubt(&s, &["n", "sensitivity", "df", "k"]) {
        return 5;
    }
    let opt = |name: &str| -> Option<usize> {
        let i = s.columns.iter().position(|c| c.name.eq_ignore_ascii_case(name))?;
        if let Some(why) = s.clash(i) {
            fail(&format!("{file}: {why}"));
        }
        Some(i)
    };
    let (dist_c, n_c, sens_c, df_c, k_c) = (opt("distribution"), opt("n"), opt("sensitivity"), opt("df"), opt("k"));
    println!("Uncertainty budget from {file}");
    // What stands in a cell: blank, a number, or a word.
    enum Cell {
        Blank,
        Num(f64),
        Word(String),
    }
    let cell = |c: Option<usize>, r: usize| -> Cell {
        let Some(c) = c else { return Cell::Blank };
        let col = &s.columns[c];
        match col.numbers() {
            Some(v) => if v[r].is_finite() { Cell::Num(v[r]) } else { Cell::Blank },
            None => {
                let t = col.text(r).trim().to_string();
                if t.is_empty() { Cell::Blank } else { t.parse::<f64>().map_or(Cell::Word(t), Cell::Num) }
            }
        }
    };
    let words = |c: usize, r: usize| s.columns[c].text(r).trim().to_string();
    let mut list: Vec<(String, char, f64, f64, f64)> = vec![];
    let mut shown: Vec<(String, String, String, String, f64)> = vec![];
    let stop = |line: usize, name: &str, why: &str| -> i32 {
        println!("Not checked: line {line} ({}): {why}. A blank is not 0, so nothing was combined.", if name.is_empty() { "no name" } else { name });
        5
    };
    for r in 0..s.rows {
        let line = r + 2;
        let (name, kind) = (words(ix[0], r), words(ix[1], r).to_uppercase());
        let value = cell(Some(ix[2]), r);
        if name.is_empty() && kind.is_empty() && matches!(value, Cell::Blank) {
            return stop(line, "", "the line is blank");
        }
        let v = match value {
            Cell::Num(v) => v,
            Cell::Blank => return stop(line, &name, "the value is blank"),
            Cell::Word(w) => return stop(line, &name, &format!("the value \"{w}\" is no number")),
        };
        if v == 0. {
            return stop(line, &name, "the value is 0, and nobody may have filled it in. If this source is really 0, take the line out");
        }
        if v < 0. {
            return stop(line, &name, "the value is negative: write the half width or the size of the uncertainty, not its sign");
        }
        let sens = match cell(sens_c, r) {
            Cell::Num(0.) => return stop(line, &name, "the sensitivity is 0, so the source would count for nothing, and nobody may have filled it in. If the result does not move with it, take the line out"),
            Cell::Num(c) => c,
            Cell::Blank => return stop(line, &name, "the sensitivity is blank. Write 1 if the input adds to the result as it is, or how much the result moves for one unit of it"),
            Cell::Word(w) => return stop(line, &name, &format!("the sensitivity \"{w}\" is no number")),
        };
        let (u, df, how) = match kind.as_str() {
            "A" => {
                let n = match cell(n_c, r) {
                    Cell::Num(n) if n >= 2. && n == n.trunc() => n as usize,
                    Cell::Num(n) => return stop(line, &name, &format!("a type A source needs a whole number of readings, 2 or more, and n is {}", short(n))),
                    _ => return stop(line, &name, "a type A source needs n, the number of readings, in the n column"),
                };
                let (u, df) = q::type_a(v, n).unwrap_or_else(|e| fail(&e));
                (u, df, format!("standard deviation of {n} readings / sqrt({n})"))
            }
            "B" => {
                let d = match words(dist_c.unwrap_or(ix[1]), r).to_lowercase().as_str() {
                    _ if dist_c.is_none() => return stop(line, &name, "a type B source needs a distribution column: standard, expanded, rectangular, triangular or u-shaped"),
                    "standard" => q::Dist::Standard,
                    "rectangular" | "uniform" => q::Dist::Rectangular,
                    "triangular" => q::Dist::Triangular,
                    "u-shaped" | "u" => q::Dist::UShaped,
                    "expanded" => match cell(k_c, r) {
                        Cell::Num(k) if k > 0. => q::Dist::Expanded(k),
                        _ => return stop(line, &name, "an expanded uncertainty needs its coverage factor k (above 0) in the k column"),
                    },
                    "" => return stop(line, &name, "the distribution is blank: say standard, expanded, rectangular, triangular or u-shaped"),
                    o => return stop(line, &name, &format!("the distribution \"{o}\" is not one of standard, expanded, rectangular, triangular or u-shaped")),
                };
                let df = match cell(df_c, r) {
                    Cell::Num(d) if d > 0. => d,
                    Cell::Num(_) | Cell::Word(_) => return stop(line, &name, "the degrees of freedom must be a number above 0, or blank for infinite"),
                    Cell::Blank => f64::INFINITY,
                };
                (q::type_b(v, d), df, format!("value / {}", short(d.divisor())))
            }
            o => return stop(line, &name, &format!("the type \"{o}\" is not A or B")),
        };
        shown.push((name.clone(), kind.clone(), short(v), how, df));
        list.push((name, kind.chars().next().unwrap_or('B'), u, sens, df));
    }
    if let Some(f) = set.get("--readings") {
        let col = *set.get("--column").unwrap_or_else(|| fail("--column COLUMN is needed with --readings"));
        let c = positive(&set, "--sensitivity").unwrap_or(1.);
        let Some((rs, rix)) = open(f, &[col]) else { return 5 };
        let rv = nums(&rs, rix[0]);
        if let Some(r) = first_bad(rv) {
            println!("Not checked: the reading in row {r} of {f} is blank or no number.");
            return 5;
        }
        if rv.len() < 2 {
            println!("Not checked: {} in {f}, and a type A uncertainty needs at least 2.", plural(rv.len(), "reading", "readings"));
            return 5;
        }
        let (m, sd) = crate::quality::mean_sd(rv);
        if crate::quality::no_spread(rv, sd) {
            println!("Not checked: the readings in {f} are all the same, so they say nothing about the repeatability. The display may be too coarse: read with more digits, or enter its resolution as a type B source.");
            return 5;
        }
        let (u, df) = q::type_a(sd, rv.len()).unwrap_or_else(|e| fail(&e));
        println!("  Readings of {}: {} readings, mean {}, standard deviation {}", rs.columns[rix[0]].name, rv.len(), short(m), short(sd));
        shown.push((format!("repeatability of {}", rs.columns[rix[0]].name), "A".into(), short(sd), format!("standard deviation of {} readings / sqrt({})", rv.len(), rv.len()), df));
        list.push((format!("repeatability of {}", rs.columns[rix[0]].name), 'A', u, c, df));
    }
    if list.is_empty() {
        println!("Not checked: the budget has no line.");
        return 5;
    }
    let b = match q::combine(&list, lv) {
        Ok(b) => b,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("  {:<24} {:<4} {:>11} {:<36} {:>10} {:>9} {:>11} {:>7} {:>7}", "source", "type", "value", "how", "u", "c", "c x u", "df", "share");
    for (i, x) in b.sources.iter().enumerate() {
        println!("  {:<24} {:<4} {:>11} {:<36} {:>10} {:>9} {:>11} {:>7} {:>7}", x.name, x.kind, shown[i].2, shown[i].3, short(x.u), short(x.c), short(x.part), if x.df.is_finite() { short(x.df) } else { "inf".into() }, pct(x.share));
    }
    println!("  Combined standard uncertainty u_c = {} (the sum of (c x u)^2, then the root; the inputs are taken as not correlated, and correlation is not done)", short(b.uc));
    match b.nu_used {
        Some(v) => println!("  Effective degrees of freedom {} (Welch and Satterthwaite), cut to {} as the GUM says", short(b.nu), short(v)),
        None => println!("  Effective degrees of freedom: infinite, so the factor is the normal curve's"),
    }
    println!("  Coverage factor k = {} for {} ({})", short(b.k), pct(lv), if b.nu_used.is_some() { "Student's t at those degrees of freedom" } else { "normal curve" });
    println!("  Expanded uncertainty U = k x u_c = {}", short(b.expanded));
    let inf: Vec<&str> = b.sources.iter().filter(|x| !x.df.is_finite()).map(|x| x.name.as_str()).collect();
    if !inf.is_empty() {
        println!("note: {} {} no degrees of freedom written, so {} taken as infinite: a claim that the size of the uncertainty is exactly known. Write df where it is not.", inf.join(", "), if inf.len() == 1 { "has" } else { "have" }, if inf.len() == 1 { "it is" } else { "they are" });
    }
    0
}
