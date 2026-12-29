//! The levels of a column of categories (job 28): count them, put them in an order, merge the rare ones.

use crate::cli::{fail, flags};
use crate::tidy::Raw;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy levels FILE COLUMN [--merge-under N [--into NAME]] [--order A,B,C] [--to NEW.csv]";
    let (set, plain) = flags(args, &["--merge-under", "--into", "--order", "--to"]);
    let [file, column] = plain.as_slice() else { fail(U) };
    let under = super::whole(&set, "--merge-under");
    let into = set.get("--into").copied().unwrap_or("Other").trim().to_string();
    if into.is_empty() || set.contains_key("--into") && under.is_none() {
        fail("--into NAME goes with --merge-under N");
    }
    let bytes = quarter_report::read_file(file.as_str(), crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let mut raw = Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if let Some(t) = raw.torn() {
        println!("Not checked: {t}.");
        return 5;
    }
    let c = raw.col(column).unwrap_or_else(|e| fail(&e));
    if raw.rows.is_empty() {
        println!("Not checked: the table has no rows.");
        return 5;
    }
    let mut found: Vec<(String, u64)> = vec![];
    let mut blank = 0usize;
    for r in &raw.rows {
        let w = r[c].trim();
        if crate::sheet::nothing(w) {
            blank += 1;
        } else if let Some(f) = found.iter_mut().find(|f| f.0 == w) {
            f.1 += 1;
        } else {
            found.push((w.to_string(), 1));
        }
    }
    let rare: Vec<String> = under.map_or_else(Vec::new, |u| found.iter().filter(|f| f.1 < u).map(|f| f.0.clone()).collect());
    if !rare.is_empty() {
        if found.iter().any(|f| f.0 == into && !rare.contains(&f.0)) {
            fail(&format!("{into} is already a level that is not rare. Name another with --into"));
        }
        let moved: u64 = found.iter().filter(|f| rare.contains(&f.0)).map(|f| f.1).sum();
        found.retain(|f| !rare.contains(&f.0));
        found.push((into.clone(), moved));
        for r in &mut raw.rows {
            if rare.iter().any(|x| x == r[c].trim()) {
                r[c] = into.clone();
            }
        }
    }
    if let Some(order) = set.get("--order") {
        let order: Vec<&str> = order.split(',').map(str::trim).collect();
        let fits = order.len() == found.len() && found.iter().all(|f| order.contains(&f.0.as_str()));
        if !fits {
            fail(&format!("--order must name each level once: {}", found.iter().map(|f| f.0.clone()).collect::<Vec<_>>().join(", ")));
        }
        found.sort_by_key(|f| order.iter().position(|o| *o == f.0));
    } else {
        found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
    if found.is_empty() {
        println!("Not checked: no row has a category.");
        return 5;
    }
    let all: u64 = found.iter().map(|f| f.1).sum();
    for f in &found {
        println!("  {:<20} {:>7}  {:.1} %", f.0, f.1, 100. * f.1 as f64 / all as f64);
    }
    if !rare.is_empty() {
        println!("Merged into {into}: {}.", rare.join(", "));
    }
    if (1..found.len()).any(|i| found[..i].iter().any(|f| f.0.eq_ignore_ascii_case(&found[i].0))) {
        println!("note: some levels differ only in capitals. They are counted apart.");
    }
    if let Some(to) = set.get("--to") {
        if set.contains_key("--order") {
            let name = format!("{}_order", raw.names[c]);
            if raw.names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                fail(&format!("the table has a column {name} already"));
            }
            for r in &mut raw.rows {
                let at = found.iter().position(|f| f.0 == r[c].trim()).map_or_else(|| crate::tidy::marked(&r[c]).unwrap_or_default(), |i| (i + 1).to_string());
                r.push(at);
            }
            raw.names.push(name);
            // The rows are put in that order too, so that `entropy bars --sort file` draws the levels as asked. Rows with no
            // category come last.
            let at = raw.names.len() - 1;
            raw.rows.sort_by_key(|r| r[at].parse::<usize>().unwrap_or(usize::MAX));
        }
        let sorted = if set.contains_key("--order") { ". Rows sorted by the level order" } else { "" };
        let note = format!("levels of {} in {}: {} rare levels merged into {into}{sorted}", raw.names[c], crate::tidy_cli::base(file), rare.len());
        let text = raw.write(Some((&note, !rare.is_empty())));
        crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}. The file that was read is not changed.");
    }
    if blank > 0 {
        println!("Not checked: {blank} rows have no category (blank, or a word such as NA, null, None or -). They are in no level.");
        return 5;
    }
    0
}
