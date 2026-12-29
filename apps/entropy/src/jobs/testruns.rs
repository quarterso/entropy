//! A folder of test runs on one page (job 123): the spread of each column in each run, held against limits, and whether the runs drift
//! from the first to the last. Runs are tables, TDMS or STDF files.

use std::path::{Path, PathBuf};

use super::{dash, figure};
use quarter_report::gaps;

use crate::cli::{fail, flags};
use crate::groups::p_value;
use crate::mixed::Given;
use crate::quality_cli::num;
use crate::sheet::{Column, Sheet, short};

const MOST: usize = 2000;
const MOST_COLUMNS: usize = 24;
/// A drift is called one when chance makes such a slope in less than one case of a hundred, and it is more than twice the noise.
const ALPHA: f64 = 0.01;

struct Run {
    name: String,
    sha256: String,
    /// For each column: how many numbers, their mean, spread, least and most.
    columns: Vec<(String, Stats)>,
    /// The unit that the file gives each of these.
    units: Vec<Vec<Given>>,
}

#[derive(Clone, Copy)]
struct Stats {
    n: usize,
    mean: f64,
    sd: f64,
    least: f64,
    most: f64,
    /// Every cell of the column has a number.
    whole: bool,
    /// The run is held against no limit: Entropy changed its table, or the rows of the column, or the runs, are in different units.
    held: bool,
}

fn stats(v: &[f64]) -> Option<Stats> {
    let cells = v.len();
    let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    let (mean, sd) = crate::quality::mean_sd(&v);
    let (least, most) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    Some(Stats { n: v.len(), mean, sd: if v.len() > 1 { sd } else { 0. }, least, most, whole: v.len() == cells, held: false })
}

/// run2 before run10.
fn natural(s: &str) -> Vec<(u128, String)> {
    let (mut out, mut rest) = (vec![], s);
    while !rest.is_empty() {
        let words = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let digits = rest[words..].find(|c: char| !c.is_ascii_digit()).map_or(rest.len(), |i| words + i);
        out.push((rest[words..digits].parse().unwrap_or(0), rest[..words].to_lowercase()));
        rest = &rest[digits..];
    }
    // The words count before the number behind them.
    out.into_iter().flat_map(|(n, w)| [(0, w), (n, String::new())]).collect()
}

/// What a file of a run has.
struct Got {
    /// The columns of numbers.
    columns: Vec<(String, Vec<f64>)>,
    /// Why the file may not be whole.
    open: Option<String>,
    /// The columns that are held against no limit, and why.
    held: Vec<(String, String)>,
    /// The unit that the file gives each column.
    units: Vec<(String, Vec<Given>)>,
}

fn read(at: &Path) -> Result<Got, String> {
    let ext = at.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if ext == "stdf" || ext == "std" {
        // Each test is a column of its own: the file has them one below the other.
        let got = super::testfile::read(at, None)?;
        let col = |n: &str| got.raw.col(n);
        let (test, name, value, unit) = (col("test")?, col("name")?, col("value")?, col("unit")?);
        let (mut out, mut bare): (Vec<(String, Vec<f64>)>, usize) = (vec![], 0);
        for r in &got.raw.rows {
            let Ok(v) = r[value].parse::<f64>() else { bare += 1; continue };
            let k = format!("{} {}{}", r[test], r[name], if r[unit].is_empty() { String::new() } else { format!(" ({})", r[unit]) });
            match out.iter_mut().find(|o| o.0 == k) {
                Some(o) => o.1.push(v),
                None => out.push((k, vec![v])),
            }
        }
        // Functional tests, and values that the tester itself did not trust.
        let bare = (bare > 0).then(|| format!("{bare} results have no value and are in no number here"));
        let units = out.iter().map(|o| (o.0.clone(), crate::tidy::split_unit(&o.0).1.and_then(|u| Given::heading(u.1)).into_iter().collect())).collect();
        return Ok(Got { columns: out, open: got.open.first().cloned().or(bare), held: vec![], units });
    }
    let (s, open): (Sheet, Option<String>) = if ext == "tdms" {
        let got = super::testfile::read(at, None)?;
        (Sheet::read(got.raw.write(None).as_bytes())?, got.open.first().cloned())
    } else {
        let s = crate::cli::read_said(&at.file_name().unwrap_or_default().to_string_lossy(), at)?;
        let open = s.gap_words(&[]).or_else(|| s.columns.iter().find_map(|c| s.doubt_words(&[&c.name])));
        (s, open)
    };
    let odd: Vec<String> = s.columns.iter().filter(|c| c.odd > 0).map(|c| format!("{} cells of {} are no numbers", c.odd, c.name)).collect();
    let open = open.or_else(|| odd.first().cloned());
    // The least and the most of a run speak of all of it, and nobody saw what happened where samples are missing.
    let open = open.or_else(|| hole(&s));
    // A short channel of a TDMS file ends with empty cells that nobody measured. In a table each blank is a value that is missing, and so is
    // a reading that went wrong: its cell is blank and not empty.
    let end = |c: &Column, v: &[f64]| if ext == "tdms" { (0..v.len()).rfind(|i| !v[*i].is_nan() || s.blank_words(&c.name, *i).is_some()).map_or(0, |i| i + 1) } else { v.len() };
    // The time and the number of a row go up in every run, and are no result. Any other column that only rises is one.
    let along = s.along().filter(|i| { let n = s.columns[*i].name.trim().to_lowercase(); n.starts_with("time") || matches!(n.as_str(), "t" | "timestamp" | "id" | "index" | "row" | "sample" | "no" | "nr" | "#") });
    // A clock that goes back is still the clock: `hole` says what is wrong with it, and it is no result. "T" can be a temperature.
    let columns: Vec<_> = s.columns.iter().enumerate().filter(|(i, c)| Some(*i) != along && !c.dates && !clock(&c.name)).filter_map(|(_, c)| c.numbers().map(|v| (crate::quality_cli::label(c), v[..end(c, v)].to_vec()))).collect();
    let held = s.columns.iter().filter_map(|c| Some((crate::quality_cli::label(c), s.changed_words().or_else(|| s.mixed_units(c))?))).collect();
    let units = s.columns.iter().map(|c| (crate::quality_cli::label(c), s.units_given(c))).collect();
    Ok(Got { columns, open, held, units })
}

/// Why samples of a run may be missing: its column of time shows a stretch without one, or cannot show it. "Time to peak" is a
/// result, unless it rises like a clock.
fn hole(s: &Sheet) -> Option<String> {
    hole_in(s, time_of(s, &[])?)
}

/// The column of time of a table, that is none of the columns `used`.
fn time_of(s: &Sheet, used: &[usize]) -> Option<usize> {
    let name = |i: usize| s.columns[i].name.trim().to_lowercase();
    let named = (0..s.columns.len()).find(|i| !used.contains(i) && (clock(&s.columns[*i].name) || name(*i) == "t"));
    named.or_else(|| s.along().filter(|i| !used.contains(i) && (s.columns[*i].dates || name(*i).starts_with("time"))))
}

/// The same as [`hole`] for a command that takes the rows of the columns `used` as equally spaced. A column that it works on is no clock,
/// and neither is a "time" that goes up and down from row to row (how long each part took) or a "T" that ever falls (a temperature).
pub(super) fn uneven(s: &Sheet, used: &[usize]) -> Option<String> {
    let i = time_of(s, used)?;
    if let Some(v) = s.columns[i].numbers() {
        let back = v.windows(2).filter(|w| w[1] < w[0]).count();
        if back * 4 > v.len() || back > 0 && s.columns[i].name.trim() == "T" {
            return None;
        }
    }
    hole_in(s, i)
}

fn hole_in(s: &Sheet, i: usize) -> Option<String> {
    let c = &s.columns[i];
    let time: Result<Vec<f64>, usize> = match c.numbers() {
        Some(t) => match (0..t.len()).find(|k| !t[*k].is_finite() || *k > 0 && t[*k] < t[*k - 1]) {
            Some(k) => Err(k),
            None => Ok(t.to_vec()),
        },
        // Times of the day are words to the reader.
        None => {
            let cells: Vec<String> = (0..s.rows).map(|r| c.text(r)).collect();
            gaps::times(&cells.iter().map(String::as_str).collect::<Vec<&str>>())
        }
    };
    match time {
        Ok(t) if gaps::by_hand(&t) => None,
        Ok(t) => gaps::first(&t).map(|h| h.words(if c.unit == "s" { "s" } else { "" })),
        Err(k) => Some(format!("{} is blank, goes back or is no time in row {} of the data, so samples that are missing would not be seen", c.name, k + 1)),
    }
}

/// A column that is the time of the samples by its name alone.
fn clock(name: &str) -> bool {
    matches!(name.trim().to_lowercase().as_str(), "time" | "timestamp" | "datetime" | "date time" | "time_s" | "time_ms" | "time_us")
}

fn bare(s: &str) -> &str {
    crate::tidy::split_unit(s).0
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy testruns FOLDER --to PAGE.html [--columns A,B] [--least X] [--most Y] [--order name|changed]   (limits go with one column)";
    let (set, plain) = flags(args, &["--to", "--columns", "--least", "--most", "--order"]);
    let ([folder], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    crate::tidy_cli::free(Some(*to), folder);
    let wanted: Option<Vec<&str>> = set.get("--columns").map(|c| super::listed(c, U));
    let (least, most) = (num(&set, "--least"), num(&set, "--most"));
    let limits = least.is_some() || most.is_some();
    if limits && wanted.as_ref().is_some_and(|w| w.len() != 1) {
        fail("--least and --most go with one column, named by --columns");
    }
    let by_name = match set.get("--order").copied() { None | Some("name") => true, Some("changed") => false, _ => fail(U) };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder.as_str()).unwrap_or_else(|e| fail(&format!("{folder}: {e}"))).flatten().map(|e| e.path()).filter(|p| p.is_file() && matches!(p.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str(), "csv" | "tsv" | "txt" | "xlsx" | "xlsm" | "xls" | "ods" | "parquet" | "tdms" | "stdf" | "std")).collect();
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if by_name { files.sort_by_cached_key(|p| natural(&name(p))) } else { files.sort_by_cached_key(|p| (p.metadata().and_then(|m| m.modified()).ok(), name(p))) }
    if files.is_empty() || files.len() > MOST {
        fail(&format!("{folder} has {} files of test runs, and 1 to {MOST} are read", files.len()));
    }
    let (mut runs, mut open): (Vec<Run>, Vec<String>) = (vec![], vec![]);
    for f in &files {
        match read(f) {
            Ok(Got { columns, open: why, held, units }) => {
                if let Some(w) = why {
                    open.push(format!("{}: {}", name(f), w.trim_end_matches('.')));
                }
                let (mut kept, mut given) = (vec![], vec![]);
                for (n, v) in columns.into_iter().filter(|c| wanted.as_ref().is_none_or(|w| w.iter().any(|w| w.eq_ignore_ascii_case(&c.0) || w.eq_ignore_ascii_case(bare(&c.0))))) {
                    let Some(mut s) = stats(&v) else {
                        // Every reading of a channel went wrong. An empty column of a table is none.
                        if !v.is_empty() && name(f).to_lowercase().ends_with(".tdms") {
                            open.push(format!("{}: no reading of {n} has a number", name(f)));
                        }
                        continue;
                    };
                    // The least and the most of the others say nothing about a value that is missing.
                    if s.n < v.len() {
                        open.push(format!("{}: {} of {} cells of {n} have no number, so its least and most are not known", name(f), v.len() - s.n, v.len()));
                    }
                    if let Some((_, why)) = held.iter().find(|h| limits && h.0 == n) {
                        s.held = true;
                        open.push(format!("{}: {why}", name(f)));
                    }
                    given.push(units.iter().find(|u| u.0 == n).map_or(vec![], |u| u.1.clone()));
                    kept.push((n, s));
                }
                runs.push(Run { name: name(f), sha256: quarter_report::sha256_file(f).unwrap_or_default(), columns: kept, units: given });
            }
            Err(e) => open.push(format!("{} was not read: {e}", name(f))),
        }
    }
    let mut names: Vec<String> = vec![];
    runs.iter().flat_map(|r| &r.columns).for_each(|c| if !names.contains(&c.0) { names.push(c.0.clone()) });
    if let Some(w) = wanted.as_ref().and_then(|w| w.iter().find(|w| !names.iter().any(|n| w.eq_ignore_ascii_case(n) || w.eq_ignore_ascii_case(bare(n))))) {
        fail(&format!("no run has a column {w} with numbers"));
    }
    if names.is_empty() {
        fail("no run has a column with numbers");
    }
    // Runs with one column of numbers need no name for it.
    if limits && wanted.is_none() && names.len() > 1 {
        fail(&format!("--least and --most go with one column. Name it, such as --columns \"{}\". The runs have {}", bare(&names[0]), names.join(", ")));
    }
    if names.len() > MOST_COLUMNS {
        fail(&format!("the runs have {} columns of numbers, and {MOST_COLUMNS} go on a page. Choose with --columns", names.len()));
    }
    // One limit for all: 1.1 (mA) of one run is under 1000 (uA), and it is 1100 uA. Which of the units the limit is in is not known.
    if limits {
        let given: Vec<(&str, &[Given])> = runs.iter().flat_map(|r| r.units.iter().map(move |u| (r.name.as_str(), u.as_slice()))).collect();
        if let Some(said) = crate::mixed::between(&given) {
            open.push(format!("{} is not in one unit in all runs: {said}. A limit cannot be compared with these numbers. Convert them to one unit first", bare(&names[0])));
            runs.iter_mut().flat_map(|r| &mut r.columns).for_each(|c| c.1.held = true);
        }
    }
    let e = super::esc;
    let (mut body, mut drifts, mut outside) = (String::new(), 0, 0);
    println!("{} runs in {folder}, {}.", runs.len(), if by_name { "in the order of their names" } else { "in the order in which the files were last changed" });
    for n in &names {
        // The place of a run stays its own, also where another run lacks the column.
        let has: Vec<(usize, &Run, Stats)> = runs.iter().enumerate().filter_map(|(i, r)| r.columns.iter().find(|c| c.0 == *n).map(|c| (i + 1, r, c.1))).collect();
        let lack: Vec<&str> = runs.iter().filter(|r| !r.columns.iter().any(|c| c.0 == *n)).map(|r| r.name.as_str()).collect();
        if !lack.is_empty() {
            open.push(format!("{n} is not in {}", lack.join(", ")));
        }
        let (x, y): (Vec<f64>, Vec<f64>) = has.iter().map(|h| (h.0 as f64, h.2.mean)).unzip();
        let words = if has.len() < 5 {
            open.push(format!("{n}: {} runs are too few to see a drift, 5 are needed", has.len()));
            "drift not checked".to_string()
        } else {
            match crate::quality2::line(&x, &y) {
                Err(why) => { open.push(format!("{n}: {why}")); "drift not checked".to_string() }
                Ok(l) => {
                    let noise = (x.iter().zip(&y).map(|(x, y)| (y - l.intercept - l.slope * x).powi(2)).sum::<f64>() / l.df).sqrt();
                    let moved = l.slope * (x[x.len() - 1] - x[0]);
                    if l.p < ALPHA && moved.abs() > 2. * noise {
                        drifts += 1;
                        format!("DRIFT: the mean moves by {} from the first run to the last ({} for each run, {})", short(moved), short(l.slope), p_value(l.p))
                    } else {
                        format!("no drift seen ({} for each run, {})", short(l.slope), p_value(l.p))
                    }
                }
            }
        };
        println!("  {n}: means from {} to {}. {words}", short(y.iter().copied().fold(f64::INFINITY, f64::min)), short(y.iter().copied().fold(f64::NEG_INFINITY, f64::max)));
        body += &format!("<h2>{}</h2>\n<p class=\"{}\">{}.</p>\n", e(n), if words.starts_with("DRIFT") { "bad" } else { "q" }, e(&words));
        body += &chart(&has, least, most);
        body += &format!("<table><tr><th>Run</th><th class=\"n\">n</th><th class=\"n\">mean</th><th class=\"n\">s</th><th class=\"n\">least</th><th class=\"n\">most</th>{}</tr>\n", if limits { "<th>Limits</th>" } else { "" });
        for (_, r, s) in &has {
            let bad = !s.held && (least.is_some_and(|l| s.least < l) || most.is_some_and(|m| s.most > m));
            if bad {
                outside += 1;
                println!("    {}: {} to {}, outside of the limits", r.name, short(s.least), short(s.most));
            }
            body += &format!("<tr><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td>{}</tr>\n", e(&r.name), s.n, short(s.mean), if s.n > 1 { short(s.sd) } else { "-".into() }, short(s.least), short(s.most), if !limits { "" } else if bad { "<td class=\"bad\">FAIL</td>" } else if s.whole && !s.held { "<td class=\"good\">inside</td>" } else { "<td class=\"open\">Not checked</td>" });
        }
        body += "</table>\n";
    }
    let head = format!("{} runs. {drifts} of {} columns drift.{}{}", runs.len(), names.len(), if limits { format!(" {outside} runs are outside of the limits.") } else { String::new() }, if open.is_empty() { String::new() } else { format!(" Not checked: {}.", open.len()) });
    let list = if open.is_empty() { "<p>Nothing was left unchecked.</p>".to_string() } else { format!("<ul>{}</ul>", open.iter().map(|o| format!("<li>{}</li>", e(o))).collect::<String>()) };
    let sources: String = runs.iter().map(|r| format!("<tr><td>{}</td><td>{}</td></tr>", e(&r.name), r.sha256)).collect();
    let page = format!("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Test runs</title><style>{}</style></head><body><h1>Test runs in {}</h1><p>{}</p>\n<h2>Not checked</h2>{list}\n{body}<h2>Files</h2><table>{sources}</table><footer>The bars show the mean of each run and one standard deviation of its values. A drift is a straight line through the means that chance makes in less than 1 % of the cases and that is more than twice the scatter about it. Made {} by Entropy {}.</footer></body></html>\n", dash::LOOK, e(&crate::tidy_cli::base(folder)), e(&head), quarter_report::today(), env!("CARGO_PKG_VERSION"));
    crate::lists_out::write_new(Path::new(to), page.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("{head}\nWrote {to}.");
    open.iter().for_each(|o| println!("Not checked: {o}."));
    if drifts + outside > 0 { 1 } else if open.is_empty() { 0 } else { 5 }
}

/// The means of the runs with their spread, and the limits as dashed lines.
fn chart(has: &[(usize, &Run, Stats)], least: Option<f64>, most: Option<f64>) -> String {
    use figure::{Page, Shape};
    let (w, h, l, t, r, b) = (560., 150., 60., 8., 552., 128.);
    let ends = has.iter().flat_map(|x| [x.2.mean - x.2.sd, x.2.mean + x.2.sd]).chain(least).chain(most);
    let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let (low, high) = if high > low { (low, high) } else { (low - 0.5, high + 0.5) };
    let (first, last) = (has[0].0 as f64, has[has.len() - 1].0 as f64);
    let px = |i: usize| if last > first { l + 6. + (i as f64 - first) / (last - first) * (r - l - 12.) } else { (l + r) / 2. };
    let py = |v: f64| b - (v - low) / (high - low) * (b - t);
    let (black, blue, red) = ((0, 0, 0), (0, 114, 178), (213, 94, 0));
    let text = |x: f64, y: f64, at: f64, words: String| Shape::Text { x, y, at, size: 8., up: false, words };
    let mut shapes = vec![Shape::Line { points: vec![(l, t), (l, b), (r, b)], wide: 0.6, ink: black, dash: false }, text(l - 4., t + 6., 1., short(high)), text(l - 4., b, 1., short(low)), text(l, b + 12., 0., has[0].1.name.clone()), text(r, b + 12., 1., has[has.len() - 1].1.name.clone())];
    shapes.extend(least.iter().chain(&most).map(|v| Shape::Line { points: vec![(l, py(*v)), (r, py(*v))], wide: 0.8, ink: red, dash: true }));
    for (i, _, s) in has {
        shapes.push(Shape::Line { points: vec![(px(*i), py(s.mean - s.sd)), (px(*i), py(s.mean + s.sd))], wide: 0.8, ink: blue, dash: false });
        shapes.push(Shape::Dot { x: px(*i), y: py(s.mean), r: 2., ink: blue, full: true });
    }
    figure::drawn(&Page { w, h, shapes })
}
