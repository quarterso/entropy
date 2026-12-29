//! `entropy study`: the capability study of one measured dimension, as text, as JSON, or as a page to hand in.

use crate::capstudy::{Shape, study_with, used};
use crate::capstudy_page::{Head, page};
use crate::cli::{fail, flags, read_judged, stopped_by_cleaning, stopped_by_doubt, stopped_by_gap, stopped_by_units};
use crate::points_stay::UNUSED;
use crate::sheet::short;
use crate::study_kept::{Kept, number};

const USAGE: &str = "usage: entropy study FILE COLUMN --least X --most Y [--target T] [--required 1.33] [--by COLUMN | --size N | --across A,B,C] [--within pooled|rbar|sbar] [--leave-out REASON] [--points-stay ROWS --because REASON --who NAME] [--curve closest|lognormal|exponential|weibull [--method percentile|zscore]] [--to NEW.html] [--part NAME] [--gauge NAME] [--who NAME] [--json]";

pub(crate) fn run(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let known = [&["--least", "--most", "--target", "--required", "--to", "--part", "--gauge", "--who", "--curve", "--method"][..], &crate::taken::FLAGS, &crate::taken::STAY].concat();
    let (set, plain) = flags(&rest, &known);
    let (file, column) = match plain.as_slice() {
        [file, column] => (*file, Some(column.as_str())),
        [file] => (*file, None),
        _ => fail(USAGE),
    };
    let to = set.get("--to").copied();
    if let Some(t) = to && !t.to_ascii_lowercase().ends_with(".html") {
        fail(&format!("{t}: the page is a file of HTML, so its name ends in .html"));
    }
    crate::tidy_cli::free(to, file);
    let num = |k: &str, what: &str| set.get(k).and_then(|v| number(v, what).unwrap_or_else(|e| fail(&format!("{k}: {e}"))));
    let (typed_least, typed_most, target) = (num("--least", "lower limit"), num("--most", "upper limit"), num("--target", "target"));
    let required = Kept { required: set.get("--required").map(|v| v.to_string()).unwrap_or_default(), ..Default::default() }.required().unwrap_or_else(|e| fail(&format!("--required: {e}")));
    let ask = set.get("--curve").and_then(|v| crate::curves::Ask::named(v).unwrap_or_else(|e| fail(&format!("--curve: {e}"))));
    let how = crate::curves::How::named(set.get("--method").copied().unwrap_or_default()).unwrap_or_else(|e| fail(&format!("--method: {e}")));
    if set.contains_key("--method") && ask.is_none() {
        fail("--method is for a fitted curve, so --curve goes with it: closest, lognormal, exponential or weibull");
    }
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let mut t = crate::taken::take(&s, file, column, &set);
    crate::taken::sign(&mut t, &set);
    let names = t.names(&s);
    if stopped_by_gap(&s, &names) || stopped_by_doubt(&s, &names) || stopped_by_cleaning(&s) || stopped_by_units(&s, &names) {
        return 5;
    }
    // Several columns can have several limits in the checks of the file, so for them the limits are typed.
    let (least, most, from) = if t.across.is_some() {
        (typed_least, typed_most, None)
    } else {
        match crate::rules::limits(Some(&at), &s, &s.columns[t.columns[0]], typed_least, typed_most) {
            Ok(l) => l,
            Err(why) => {
                println!("Not checked: {why}.");
                return 5;
            }
        }
    };
    if least.is_none() && most.is_none() {
        fail(if t.across.is_some() { "type the limits with --least, --most or both. With --across, checks.toml is not used" } else { "there is no limit. Type --least, --most or both, or put least and most in checks.toml" });
    }
    let shape = ask.map(|a| Shape { found: crate::curves::find(&used(&t), a), how });
    let r = study_with(&t, least, most, target, required, shape.as_ref()).unwrap_or_else(|e| fail(&e));
    let source = |typed: bool| if typed { "typed".to_string() } else { from.as_ref().map_or("typed".to_string(), |p| format!("from {}", p.file_name().unwrap_or_default().to_string_lossy())) };
    let mut limits = vec![];
    if let Some(v) = least {
        limits.push(format!("lower limit {} ({})", short(v), source(typed_least.is_some())));
    }
    if let Some(v) = most {
        limits.push(format!("upper limit {} ({})", short(v), source(typed_most.is_some())));
    }
    let limits = limits.join(", ");
    if json {
        println!("{}", serde_json::to_string_pretty(&r.to_json()).expect("serializes"));
    } else {
        r.lines().iter().for_each(|l| println!("{l}"));
        println!("Limits: {limits}");
        r.control.hits.iter().take(20).for_each(|h| println!("  break: {}", r.control.where_is(h)));
        r.cap.notes.iter().for_each(|n| println!("note: {n}"));
        if r.unused() {
            println!("note: {UNUSED}");
        }
    }
    if let Some(to) = to {
        let word = |k: &str| set.get(k).map(|v| v.to_string()).unwrap_or_default();
        let head = Head {
            file: crate::tidy_cli::base(file),
            sha256: quarter_report::sha256_file(&at).unwrap_or_else(|e| fail(&format!("{file}: {e}"))),
            limits,
            part: word("--part"),
            gauge: word("--gauge"),
            who: word("--who"),
            date: quarter_report::today(),
            made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
        };
        crate::lists_out::write_new(std::path::Path::new(to), page(&r, &head).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        eprintln!("Wrote {to}.");
    }
    r.exit()
}
