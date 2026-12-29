//! Capability of values that are not normal (job 102), by the percentiles or by the Z-scores of a fitted curve (see `curves`). The
//! curve is the closest one that the data do not reject; when all are rejected there is no answer.

use crate::cli::{fail, flags};
use crate::curves::{Family, How, WHEN, held, pick};
use crate::groups::p_value;
use crate::quality_cli::{label, num, open, positive};
use crate::sheet::short;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy nonnormal FILE COLUMN [--least X] [--most Y] [--dist normal|lognormal|exponential|weibull] [--method percentile|zscore] [--required 1.33] [--seed N]";
    let (set, plain) = flags(args, &["--least", "--most", "--dist", "--method", "--required", "--seed"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let (least, most) = (num(&set, "--least"), num(&set, "--most"));
    if least.is_none() && most.is_none() {
        fail("a limit is needed: --least, --most or both");
    }
    if let (Some(l), Some(u)) = (least, most) {
        if l >= u {
            fail("--least must be below --most");
        }
    }
    let required = positive(&set, "--required").unwrap_or(1.33);
    let how = How::named(set.get("--method").copied().unwrap_or_default()).unwrap_or_else(|e| fail(&format!("--method: {e}")));
    let seed = super::whole(&set, "--seed").unwrap_or(1);
    let families: Vec<Family> = match set.get("--dist").copied() {
        None => vec![Family::Normal, Family::Lognormal, Family::Exponential, Family::Weibull],
        Some("normal") => vec![Family::Normal],
        Some("lognormal") => vec![Family::Lognormal],
        Some("exponential") => vec![Family::Exponential],
        Some("weibull") => vec![Family::Weibull],
        Some(_) => fail("--dist is normal, lognormal, exponential or weibull"),
    };
    let Some((s, ix)) = open(file, &[column.as_str()]) else { return 5 };
    if let Some(why) = crate::summary::row(&s, &ix[..1]) {
        println!("Not checked: {why}.");
        return 5;
    }
    let Some(v) = super::all_numbers(&s, ix[0]) else { return 5 };
    let n = v.len();
    // A value beyond a limit was seen. That is a FAIL whatever a curve says, as in `entropy study`.
    let out = v.iter().filter(|x| least.is_some_and(|l| **x < l) || most.is_some_and(|u| **x > u)).count();
    let beyond = || format!("FAIL: {out} of {n} values {} beyond the limits.", if out == 1 { "is" } else { "are" });
    let (found, why) = match pick(&v, &families, seed) {
        Ok(p) => (Ok((p.family, p.params)), p.tried),
        Err((tried, why)) => (Err(why), tried),
    };
    for (f, chance) in &why {
        println!("  {}: {}{}", f.name(), p_value(*chance), if *chance < 0.05 { ", rejected" } else { ", not rejected" });
    }
    let h = match found.and_then(|(f, p)| held(f, p, least, most)) {
        Ok(h) => h,
        Err(why) if out > 0 => {
            println!("{} No curve gives an index: {why}.", beyond());
            return 1;
        }
        Err(why) => {
            println!("Not checked: {why}.");
            return 5;
        }
    };
    let f = h.family;
    println!("{}: {n} values, {} curve.", label(&s.columns[ix[0]]), f.name());
    println!("  0.135 % point {}, median {}, 99.865 % point {}", short(h.low), short(h.mid), short(h.high));
    if h.bound {
        println!("note: a {} curve has no values at or below 0, so the lower limit is not judged by it.", f.name());
    }
    println!("  Method: {}", how.words());
    let four = h.by(how);
    for (name, x) in [("Pp", four.pp), ("Ppl", four.ppl), ("Ppu", four.ppu)] {
        if let Some(x) = x {
            println!("  {name} {}", short(x));
        }
    }
    let Some(ppk) = four.ppk else {
        if out > 0 {
            println!("{}", beyond());
            return 1;
        }
        println!("Not checked: no limit is left to judge.");
        return 5;
    };
    println!("  Ppk {}", short(ppk));
    println!("  By the {}: {}. Not judged.", how.other().words(), h.by(how.other()).words());
    println!("  outside the limits by the curve: {} %", short((h.below.unwrap_or(0.) + h.above.unwrap_or(0.)) * 100.));
    println!("  outside the limits in the data: {out} of {n}");
    println!("The outer points lie beyond most of the data and rest on the curve. The values are taken as coming from one stable process: look at a control chart first.");
    println!("{WHEN}");
    if out > 0 {
        println!("{} Ppk is {} ({}), and {} is asked for.", beyond(), short(ppk), how.words(), short(required));
        1
    } else if ppk < required {
        println!("FAIL: Ppk {} ({}) is below {} by {}.", short(ppk), how.words(), short(required), short(required - ppk));
        1
    } else {
        println!("PASS: Ppk {} ({}) is at least {}, by {}.", short(ppk), how.words(), short(required), short(ppk - required));
        0
    }
}
