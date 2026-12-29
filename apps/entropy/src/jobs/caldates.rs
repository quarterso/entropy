//! Calibration of gauges (job 118): which are due on a day, and which readings a gauge that was found out of tolerance may have
//! decided wrongly.

use super::standard::{column, date, numbers, table};
use crate::cli::{fail, flags};
use crate::quality_cli::num;
use crate::sheet::{nothing, short, year_first};

const DAY: f64 = 86_400.;

/// The year, month and day of a day since 1970 (Howard Hinnant's way), and back.
fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

fn since(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn shown(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y}-{m:02}-{d:02}")
}

/// So many months later, on the same day of the month, or on its last day where the month is shorter.
fn months_later(day: i64, n: i64) -> i64 {
    let (y, m, d) = civil(day);
    let at = y * 12 + m - 1 + n;
    let first = |at: i64| since(at.div_euclid(12), at.rem_euclid(12) + 1, 1);
    first(at) + (d - 1).min(first(at + 1) - first(at) - 1)
}

/// How long a calibration holds.
#[derive(Clone, Copy)]
enum Every {
    Days(i64),
    Months(i64),
}

/// "12 months", "90 days", "1 year", or a number in a column whose name has the unit.
fn every(cell: &str, unit: Option<&str>) -> Option<Every> {
    let t = cell.trim();
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let n = t[..end].parse::<i64>().ok().filter(|n| (1..=36_500).contains(n))?;
    let own = t[end..].trim();
    match (if own.is_empty() { unit? } else { own }).to_ascii_lowercase().as_str() {
        "d" | "day" | "days" => Some(Every::Days(n)),
        "w" | "week" | "weeks" => Some(Every::Days(7 * n)),
        "month" | "months" => Some(Every::Months(n)),
        "y" | "year" | "years" => Some(Every::Months(12 * n)),
        _ => None,
    }
}

fn day_of(set: &std::collections::HashMap<&str, &str>, k: &str) -> Option<i64> {
    set.get(k).map(|v| year_first(v).map(|t| (t / DAY).floor() as i64).unwrap_or_else(|| fail(&format!("{k} needs a date with the year first, such as 2026-12-24"))))
}

pub(super) fn due(args: &[String]) -> i32 {
    const U: &str = "usage: entropy caldue REGISTER.csv [--on DATE] [--soon 30] [--gauge COLUMN] [--last COLUMN] [--every COLUMN]";
    let (set, plain) = flags(args, &["--on", "--soon", "--gauge", "--last", "--every"]);
    let [file] = plain.as_slice() else { fail(U) };
    let on = day_of(&set, "--on").unwrap_or_else(|| {
        let now = chrono::Local::now().format("%Y-%m-%d").to_string();
        year_first(&now).map_or(0, |t| (t / DAY).floor() as i64)
    });
    let soon = super::whole(&set, "--soon").unwrap_or(30).min(100_000) as i64;
    let Some(raw) = table(file) else { return 5 };
    let [gauge, last, each] = [("--gauge", "gauge"), ("--last", "last"), ("--every", "every")].map(|(k, n)| column(&raw, file, set.get(k).copied().unwrap_or(n)));
    let unit = crate::tidy::split_unit(&raw.names[each]).1.map(|u| u.1);
    if raw.rows.is_empty() {
        println!("Not checked: the register has no gauges.");
        return 5;
    }
    let mut names = std::collections::HashMap::<&str, usize>::new();
    let (mut list, mut open): (Vec<(i64, String)>, Vec<String>) = (vec![], vec![]);
    let (mut late, mut near) = (0, 0);
    for (r, row) in raw.rows.iter().enumerate() {
        let name = row[gauge].trim();
        if nothing(name) {
            open.push(format!("row {} has no gauge", r + 1));
            continue;
        }
        if let Some(b) = names.insert(name, r) {
            open.push(format!("{name} stands in rows {} and {}, so it is not clear which holds", b + 1, r + 1));
            continue;
        }
        if nothing(row[last].trim()) {
            late += 1;
            list.push((i64::MIN, format!("  NEVER CALIBRATED: {name}")));
            continue;
        }
        let Some(done) = year_first(&row[last]).map(|t| (t / DAY).floor() as i64) else {
            open.push(format!("{name}: \"{}\" is no date with the year first (2026-12-24)", row[last].trim()));
            continue;
        };
        let Some(e) = every(&row[each], unit) else {
            open.push(format!("{name}: \"{}\" does not say how long a calibration holds. Write 12 months, 90 days or 1 year", row[each].trim()));
            continue;
        };
        if done > on {
            open.push(format!("{name}: its last calibration, {}, lies after {}", shown(done), shown(on)));
            continue;
        }
        let end = match e { Every::Days(n) => done + n, Every::Months(n) => months_later(done, n) };
        let left = end - on;
        let word = if left < 0 {
            late += 1;
            format!("OVERDUE by {}", days(-left))
        } else if left <= soon {
            near += 1;
            format!("due in {}", days(left))
        } else {
            format!("good for {}", days(left))
        };
        list.push((end, format!("  {}: {name}, {word} (last {})", shown(end), shown(done))));
    }
    list.sort_by_key(|l| l.0);
    println!("Calibration on {}: {} gauges, {late} overdue, {near} due in the next {}.", shown(on), raw.rows.len(), days(soon));
    list.iter().for_each(|l| println!("{}", l.1));
    open.iter().for_each(|o| println!("Not checked: {o}."));
    if late > 0 { 1 } else if !open.is_empty() { 5 } else { 0 }
}

fn days(n: i64) -> String {
    format!("{n} {}", if n == 1 { "day" } else { "days" })
}

pub(super) fn impact(args: &[String]) -> i32 {
    const U: &str = "usage: entropy calimpact LOG.csv --gauge NAME --good DATE --found DATE --error E   (the log has the columns gauge, at, part, value, least and most; E is what the gauge reads less the true value)";
    let (set, plain) = flags(args, &["--gauge", "--good", "--found", "--error"]);
    let ([file], Some(gauge)) = (plain.as_slice(), set.get("--gauge")) else { fail(U) };
    let (Some(good), Some(found), Some(error)) = (day_of(&set, "--good"), day_of(&set, "--found"), num(&set, "--error")) else { fail(U) };
    if good > found {
        fail("--good, the last calibration that was in tolerance, is not after --found");
    }
    let gauge = gauge.trim();
    let Some(raw) = table(file) else { return 5 };
    let [who, at, part, value, least, most] = ["gauge", "at", "part", "value", "least", "most"].map(|n| column(&raw, file, n));
    // A value in mm is not held against a limit in inches, nor against one that does not say its unit.
    let unit = |c: usize| crate::tidy::split_unit(&raw.names[c]).1.map(|u| u.1);
    if let Some(c) = [least, most].into_iter().find(|c| unit(*c) != unit(value)) {
        println!("Not checked: {} and {} do not have the same unit in their names, so no value was held against a limit.", raw.names[value], raw.names[c]);
        return 5;
    }
    let (v, low, high) = (numbers(&raw, value), numbers(&raw, least), numbers(&raw, most));
    let (mut open, mut seen, mut known) = (0, 0, false);
    let (mut recall, mut again) = (vec![], vec![]);
    for (r, row) in raw.rows.iter().enumerate() {
        if nothing(row[who].trim()) {
            println!("Not checked: row {} does not say which gauge was used.", r + 1);
            open += 1;
            continue;
        }
        if row[who].trim() != gauge {
            // "M1" beside "m1" may be the same gauge, and a part left out of a recall is not left out in silence.
            let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            if !bare(gauge).is_empty() && bare(row[who].trim()) == bare(gauge) {
                println!("Not checked: row {} was read by {}, which may be {gauge} written another way.", r + 1, row[who].trim());
                open += 1;
            }
            continue;
        }
        known = true;
        let Some(t) = date(&raw, r, at) else {
            open += 1;
            continue;
        };
        let day = (t / DAY).floor() as i64;
        if day < good || day > found {
            continue;
        }
        seen += 1;
        // A limit that is left blank is no limit. One that cannot be read is not taken for none.
        let unread = |c: usize, x: f64| !x.is_finite() && !nothing(row[c].trim());
        if !v[r].is_finite() || unread(least, low[r]) || unread(most, high[r]) || !low[r].is_finite() && !high[r].is_finite() {
            println!("Not checked: row {}, part {}, has no value or no limits that can be read.", r + 1, row[part].trim());
            open += 1;
            continue;
        }
        let inside = |x: f64| !(x < low[r]) && !(x > high[r]);
        let truth = v[r] - error;
        let line = format!("  row {}, part {} ({}): read {}, may be {}, limits {} to {}", r + 1, row[part].trim(), row[at].trim(), short(v[r]), short(truth), if low[r].is_finite() { short(low[r]) } else { "none".into() }, if high[r].is_finite() { short(high[r]) } else { "none".into() });
        if inside(v[r]) && !inside(truth) {
            recall.push(line);
        } else if !inside(v[r]) && (inside(truth) || (v[r] < low[r]) != (truth < low[r])) {
            again.push(line);
        }
    }
    println!("Gauge {gauge}, good on {} and found {} off on {}: {seen} readings between, both days counted.", shown(good), short(error), shown(found));
    if !known {
        println!("Not checked: the log has no reading by {gauge}. Is the name written the same way?");
        return 5;
    }
    if seen == 0 && open == 0 {
        println!("Not checked: the log has no reading by {gauge} between the two days, so there is no part to judge. Is this the log of these days?");
        return 5;
    }
    if !recall.is_empty() {
        println!("Accepted, and may be outside the limits ({}): hold or recall, and measure again.", recall.len());
        recall.iter().for_each(|l| println!("{l}"));
    }
    if !again.is_empty() {
        println!("Rejected, and may have been good ({}):", again.len());
        again.iter().for_each(|l| println!("{l}"));
    }
    println!("The error is taken as the same over the whole range and never larger than on the day it was found. When it began is not known, so every reading since the last good calibration counts.");
    if open > 0 {
        println!("Not checked: {open} rows could not be judged.");
    }
    if !recall.is_empty() {
        1
    } else if open > 0 {
        5
    } else {
        println!("No accepted part changes its result.");
        0
    }
}
