//! Sampling plans beyond the single one (job 106): double, multiple, sequential and skip-lot, each with its operating
//! characteristic (the chance to accept a lot over its share of defectives) and the average number inspected. The chances are
//! binomial and added up sample by sample, so nothing is approximated but the lot, taken as large.

use super::Panel;
use crate::cli::{fail, flags};
use crate::groups::ln_gamma;
use crate::quality_cli::share;
use crate::sheet::short;

/// One sample of a plan: its size, accept at or under this many defectives so far (None: no acceptance yet), reject from this many.
#[derive(Clone, Copy)]
struct Stage {
    n: u64,
    accept: Option<u64>,
    reject: u64,
}

/// The accept and reject lines of Wald's sequential plan: accept at or under -h1 + s n, reject from h2 + s n.
#[derive(Clone, Copy)]
struct Lines {
    h1: f64,
    h2: f64,
    s: f64,
}

enum Plan {
    Stages(Vec<Stage>),
    Sequential(Lines),
    /// n, c, consecutive lots that must pass, and the share of lots inspected after that.
    Skip(u64, u64, u64, f64),
}

/// The chance of d defectives among n.
fn chance(n: u64, d: u64, p: f64) -> f64 {
    let (nf, df) = (n as f64, d as f64);
    (ln_gamma(nf + 1.) - ln_gamma(df + 1.) - ln_gamma(nf - df + 1.) + df * p.ln() + (nf - df) * (1. - p).ln()).exp()
}

/// The chance to accept, and the average number inspected.
fn stages(plan: &[Stage], p: f64) -> (f64, f64) {
    // open[d]: the chance that no decision has been made and d defectives have been found.
    let mut open = vec![1.0_f64];
    let (mut pa, mut asn) = (0., 0.);
    for st in plan {
        asn += open.iter().sum::<f64>() * st.n as f64;
        let mut next = vec![0.0_f64; st.reject as usize];
        for (had, w) in open.iter().enumerate() {
            for d in 0..=st.n {
                let now = had + d as usize;
                if now >= next.len() {
                    break;
                }
                next[now] += w * chance(st.n, d, p);
            }
        }
        if let Some(a) = st.accept {
            for w in next.iter_mut().take(a as usize + 1) {
                pa += *w;
                *w = 0.;
            }
        }
        open = next;
    }
    (pa.min(1.), asn)
}

/// The same for the sequential plan, item by item until fewer than one lot in a billion is undecided. None: it takes too long.
fn sequential(l: Lines, p: f64) -> Option<(f64, f64)> {
    let mut open = vec![1.0_f64];
    let (mut pa, mut asn) = (0., 0.);
    for n in 1..=200_000u32 {
        asn += open.iter().sum::<f64>();
        let mut next = vec![0.0_f64; open.len() + 1];
        for (d, w) in open.iter().enumerate() {
            next[d] += w * (1. - p);
            next[d + 1] += w * p;
        }
        let at = l.s * f64::from(n);
        for (d, w) in next.iter_mut().enumerate() {
            if d as f64 <= at - l.h1 {
                pa += *w;
                *w = 0.;
            } else if d as f64 >= at + l.h2 {
                *w = 0.;
            }
        }
        while next.last() == Some(&0.) {
            next.pop();
        }
        open = next;
        if open.iter().sum::<f64>() < 1e-9 {
            return Some((pa.min(1.), asn));
        }
    }
    None
}

impl Plan {
    fn at(&self, p: f64) -> Option<(f64, f64)> {
        match self {
            Plan::Stages(v) => Some(stages(v, p)),
            Plan::Sequential(l) => sequential(*l, p),
            Plan::Skip(n, c, i, f) => {
                let (n, c, i, f) = (*n, *c, *i, *f);
                let pass = stages(&[Stage { n, accept: Some(c), reject: c + 1 }], p).0;
                let run = pass.powf(i as f64);
                let under = f + (1. - f) * run;
                Some(((f * pass + (1. - f) * run) / under, n as f64 * f / under))
            }
        }
    }
}

fn numbers(text: &str, what: &str) -> Vec<u64> {
    text.split(',').map(|x| x.trim().parse::<u64>().ok().filter(|v| *v <= 100_000).unwrap_or_else(|| fail(&format!("{what} needs whole numbers up to 100000, not \"{x}\"")))).collect()
}

/// The double plan with two samples of one size that holds both risks and inspects fewest on average at the AQL.
fn double(aql: f64, ltpd: f64, alpha: f64, beta: f64) -> Option<Vec<Stage>> {
    const MOST: u64 = 5000;
    let mut best: Option<(f64, Vec<Stage>)> = None;
    for c2 in 1..=20u64 {
        for c1 in 0..c2 {
            let plan = |n: u64| vec![Stage { n, accept: Some(c1), reject: c2 + 1 }, Stage { n, accept: Some(c2), reject: c2 + 1 }];
            if stages(&plan(MOST), ltpd).0 > beta {
                continue;
            }
            let (mut a, mut b) = (0, MOST);
            while b - a > 1 {
                let m = (a + b) / 2;
                if stages(&plan(m), ltpd).0 <= beta { b = m } else { a = m }
            }
            let (pa, asn) = stages(&plan(b), aql);
            if pa >= 1. - alpha && best.as_ref().is_none_or(|x| asn < x.0) {
                best = Some((asn, plan(b)));
            }
        }
    }
    best.map(|b| b.1)
}

fn show(plan: &Plan) {
    match plan {
        Plan::Stages(v) => {
            for (i, s) in v.iter().enumerate() {
                let yes = s.accept.map_or("no acceptance yet".to_string(), |a| format!("accept at {a} or fewer"));
                println!("  sample {}: {} items; defectives so far: {yes}, reject at {} or more", i + 1, s.n, s.reject);
            }
        }
        Plan::Sequential(l) => {
            println!("  after n items: accept at or under -{} + {} n defectives, reject at or over {} + {} n", short(l.h1), short(l.s), short(l.h2), short(l.s));
            println!("  first acceptance: 0 defectives in {} items", short((l.h1 / l.s).ceil()));
        }
        Plan::Skip(n, c, i, f) => println!("  inspect {n} items of a lot, accept at {c} or fewer. After {i} lots accepted in a row inspect only {} % of the lots, at random; after a rejected lot inspect every lot again", short(*f * 100.)),
    }
}

/// What the plan says of the defectives found.
fn judge(plan: &Plan, found: &[u64], inspected: Option<u64>, which: Option<&[u64]>) -> i32 {
    if which.is_some() && !matches!(plan, Plan::Sequential(_)) {
        fail("--which is for a sequential plan");
    }
    match plan {
        Plan::Stages(v) => {
            if inspected.is_some() {
                fail("--inspected is for a sequential plan. Here --found gives the defectives of each sample");
            }
            if found.len() > v.len() {
                fail("--found has more samples than the plan");
            }
            let mut sum = 0u64;
            for (i, (d, s)) in found.iter().zip(v).enumerate() {
                if *d > s.n {
                    fail(&format!("sample {} has {} items and cannot hold {d} defectives", i + 1, s.n));
                }
                sum += *d;
                let word = if s.accept.is_some_and(|a| sum <= a) { "ACCEPT" } else if sum >= s.reject { "REJECT" } else { continue };
                println!("{word}: {sum} defectives after sample {}.", i + 1);
                if i + 1 < found.len() {
                    println!("note: the plan ended there, and the later samples are not used.");
                }
                return i32::from(word == "REJECT");
            }
            println!("Not checked: no decision with {sum} defectives. Inspect sample {}.", found.len() + 1);
            5
        }
        Plan::Sequential(l) => {
            let (Some(n), [d]) = (inspected, found) else { fail("a sequential plan needs --inspected N --found D") };
            let d = *d;
            if d > n || !(1..=100_000).contains(&n) {
                fail("--found cannot be more than --inspected, and --inspected is from 1 to 100000");
            }
            let yes = |d: u64, n: u64| d as f64 <= l.s * n as f64 - l.h1;
            let no = |d: u64, n: u64| d as f64 >= l.s * n as f64 + l.h2;
            if let Some(w) = which {
                if w.len() as u64 != d || w.windows(2).any(|p| p[0] >= p[1]) || w.iter().any(|i| !(1..=n).contains(i)) {
                    fail("--which names the place of each defective among the items inspected, from the first, such as 3,57");
                }
                for m in 1..=n {
                    let so_far = w.iter().filter(|i| **i <= m).count() as u64;
                    if yes(so_far, m) || no(so_far, m) {
                        println!("{}: {so_far} defectives after item {m}, where the first line is crossed.", if yes(so_far, m) { "ACCEPT" } else { "REJECT" });
                        return i32::from(no(so_far, m));
                    }
                }
                println!("Not checked: no decision with {d} defectives in {n} items. Inspect one more.");
                return 5;
            }
            // The first line that is crossed decides. The defectives may all have come first, or all last.
            let hidden = if yes(d, n) { (1..n).any(|m| no(d.min(m), m)) } else { no(d, n) && (1..n).any(|m| yes(d.saturating_sub(n - m), m)) };
            if hidden {
                println!("Not checked: {d} defectives in {n} items are beyond the {} line, but the other line may have been crossed earlier, and the first one decides. Give the places of the defectives with --which.", if yes(d, n) { "acceptance" } else { "rejection" });
                return 5;
            }
            if yes(d, n) {
                println!("ACCEPT: {d} defectives in {n} items.");
                0
            } else if no(d, n) {
                println!("REJECT: {d} defectives in {n} items.");
                1
            } else {
                println!("Not checked: no decision with {d} defectives in {n} items. Inspect one more.");
                5
            }
        }
        Plan::Skip(n, c, _, _) => {
            let ([d], None) = (found, inspected) else { fail("a skip-lot plan takes one number: --found D for the lot that was inspected") };
            if d > n {
                fail(&format!("{n} items cannot hold {d} defectives"));
            }
            println!("{}: {d} defectives, {c} allowed.", if d <= c { "ACCEPT" } else { "REJECT" });
            i32::from(d > c)
        }
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy plans single N,C | double N1,C1,R1,N2,C2 | multiple N,A,R/N,A,R[/...] | skiplot N,C,I,F | (double|sequential) --aql 1% --ltpd 5% [--alpha 5%] [--beta 10%]   and for each [--at 1%,2%,...] [--svg NEW.svg] [--found D[,D2,...] [--inspected N [--which I,J,...]]]. In multiple, A is # where a sample cannot accept yet";
    let (set, plain) = flags(args, &["--aql", "--ltpd", "--alpha", "--beta", "--at", "--svg", "--found", "--inspected", "--which"]);
    let words: Vec<&str> = plain.iter().map(|p| p.as_str()).collect();
    let mut at: Vec<f64> = vec![0.005, 0.01, 0.02, 0.03, 0.05, 0.08, 0.1, 0.15, 0.2];
    let mut risks = false;
    let mut asked = || {
        risks = true;
        let (aql, ltpd) = (share(&set, "--aql"), share(&set, "--ltpd"));
        let alpha = if set.contains_key("--alpha") { share(&set, "--alpha") } else { 0.05 };
        let beta = if set.contains_key("--beta") { share(&set, "--beta") } else { 0.10 };
        if aql >= ltpd {
            fail("--aql must be below --ltpd");
        }
        if alpha + beta >= 1. {
            fail("--alpha and --beta together must be below 100%");
        }
        (aql, ltpd, alpha, beta)
    };
    let plan = match words.as_slice() {
        ["single", x] => {
            let [n, c] = numbers(x, "single")[..] else { fail(U) };
            Plan::Stages(vec![Stage { n, accept: Some(c), reject: c + 1 }])
        }
        ["double"] => {
            let (aql, ltpd, alpha, beta) = asked();
            at = vec![aql, ltpd];
            let Some(v) = double(aql, ltpd, alpha, beta) else {
                println!("Not checked: no double plan with up to 5000 items in each sample and 20 defectives holds both risks. Set the AQL and LTPD further apart.");
                return 5;
            };
            Plan::Stages(v)
        }
        ["double", x] => {
            let [n1, c1, r1, n2, c2] = numbers(x, "double")[..] else { fail(U) };
            Plan::Stages(vec![Stage { n: n1, accept: Some(c1), reject: r1 }, Stage { n: n2, accept: Some(c2), reject: c2 + 1 }])
        }
        ["multiple", x] => Plan::Stages(x.split('/').map(|part| {
            let w: Vec<&str> = part.split(',').map(str::trim).collect();
            let [n, a, r] = w.as_slice() else { fail(U) };
            let one = |t: &str| numbers(t, "multiple")[0];
            Stage { n: one(n), accept: if *a == "#" { None } else { Some(one(a)) }, reject: one(r) }
        }).collect()),
        ["sequential"] => {
            let (aql, ltpd, alpha, beta) = asked();
            at = vec![aql, ltpd];
            let k = (ltpd * (1. - aql) / (aql * (1. - ltpd))).ln();
            Plan::Sequential(Lines { h1: ((1. - alpha) / beta).ln() / k, h2: ((1. - beta) / alpha).ln() / k, s: ((1. - aql) / (1. - ltpd)).ln() / k })
        }
        ["skiplot", x] => {
            let w: Vec<&str> = x.split(',').map(str::trim).collect();
            let [n, c, i, f] = w.as_slice() else { fail(U) };
            let f = match f.split_once('/') {
                Some((a, b)) => a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).map(|(a, b)| a / b),
                None => f.parse::<f64>().ok(),
            };
            let Some(f) = f.filter(|f| *f > 0. && *f < 1.) else { fail("the share of lots inspected, F, is between 0 and 1, such as 0.25 or 1/4") };
            let one = |t: &str| numbers(t, "skiplot")[0];
            Plan::Skip(one(n), one(c), one(i), f)
        }
        _ => fail(U),
    };
    if !risks && ["--aql", "--ltpd", "--alpha", "--beta"].iter().any(|k| set.contains_key(k)) {
        fail("--aql, --ltpd, --alpha and --beta are for a plan that is to be found: double or sequential without numbers");
    }
    match &plan {
        Plan::Stages(v) => {
            let mut before = (0u64, 0u64);
            for (i, s) in v.iter().enumerate() {
                let last = i + 1 == v.len();
                if s.n == 0 || s.reject == 0 || s.reject > 1000 || s.accept.is_some_and(|a| a >= s.reject) || last && s.accept.map(|a| a + 1) != Some(s.reject) || s.accept.unwrap_or(0) < before.0 || s.reject < before.1 {
                    fail("a sample needs 1 item or more, an acceptance number below its rejection number, numbers that do not fall from one sample to the next, and a last sample that decides (R = A + 1). The most is 1000 defectives");
                }
                before = (s.accept.unwrap_or(before.0), s.reject);
            }
        }
        Plan::Skip(n, c, i, _) if *n == 0 || *c > 999 || *i == 0 => fail("a skip-lot plan needs 1 item or more, up to 999 defectives allowed, and 1 lot or more in a row"),
        _ => {}
    }
    if let Some(list) = set.get("--at") {
        at = list.split(',').map(|p| share(&std::collections::HashMap::from([("--at", p.trim())]), "--at")).collect();
    }
    println!("Plan:");
    show(&plan);
    println!("  share defective, chance to accept, average inspected");
    for p in &at {
        let Some((pa, asn)) = plan.at(*p) else {
            println!("Not checked: at {} % this plan takes more than 200000 items to decide.", short(p * 100.));
            return 5;
        };
        println!("  at {} %: {pa:.4}, {asn:.2}", short(p * 100.));
    }
    match &plan {
        Plan::Skip(..) => println!("The average is over all lots, the skipped ones too, once the inspection has gone on for long."),
        Plan::Sequential(_) => println!("The lines are Wald's. The chances above are added up item by item, for a lot that is inspected until a line is crossed."),
        Plan::Stages(_) => println!("The average is for samples that are inspected to their end."),
    }
    println!("Binomial: the lot is taken as at least 10 times what is inspected. These are not the tables of ISO 2859.");
    if let Some(svg) = set.get("--svg") {
        let top = (at.iter().copied().fold(0.0_f64, f64::max) * 1.5).min(0.99);
        let curve: Option<Vec<(f64, f64)>> = (1..=100).map(|i| top * f64::from(i) / 100.).map(|p| plan.at(p).map(|x| (p * 100., x.0))).collect();
        let Some(mut curve) = curve else {
            println!("Not checked: a point of the curve takes more than 200000 items to decide, so it is not drawn.");
            return 5;
        };
        // A lot without defectives is always accepted.
        curve.insert(0, (0., 1.));
        super::picture(svg, &[Panel { title: "Operating characteristic".into(), x: "defective, %".into(), y: "accepted".into(), dots: vec![], lines: vec![curve, vec![(0., 0.), (top * 100., 0.)]] }]);
    }
    let which = set.get("--which").map(|w| numbers(w, "--which"));
    match (set.get("--found"), super::whole(&set, "--inspected")) {
        (Some(f), n) => judge(&plan, &numbers(f, "--found"), n, which.as_deref()),
        (None, None) if which.is_some() => fail("--which goes with --found and --inspected"),
        (None, Some(_)) => fail("--inspected goes with --found"),
        (None, None) => 0,
    }
}
