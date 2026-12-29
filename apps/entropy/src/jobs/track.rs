//! A record of runs (jobs 91, 93 and 94): one line of JSON for each run, with its settings, its results and the SHA-256 of its
//! files. `track` adds a run, lists, searches and sorts; `sweep` runs a program for every combination of settings and records each.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::cli::fail;
use crate::sheet::short;
use crate::tidy::Raw;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    run: u64,
    at: String,
    name: String,
    settings: BTreeMap<String, String>,
    results: BTreeMap<String, f64>,
    /// Each file with the SHA-256 that it had.
    files: BTreeMap<String, String>,
    note: String,
    /// Why the run gave no whole result. Empty for a good one.
    failed: String,
}

fn store(file: &str) -> Result<Vec<Run>, String> {
    if Path::new(file).symlink_metadata().is_err() {
        return Ok(vec![]);
    }
    let bytes = quarter_report::read_file(Path::new(file), crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "it is not UTF-8 text".to_string())?;
    if !text.is_empty() && !text.ends_with('\n') {
        return Err("it ends without a line end, so its last run may be cut".into());
    }
    text.lines().enumerate().map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("line {} is no run: {e}", i + 1))).collect()
}

fn append(file: &str, r: &Run) {
    use std::io::Write;
    let line = serde_json::to_string(r).expect("serializes") + "\n";
    std::fs::OpenOptions::new().append(true).create(true).open(file).and_then(|mut f| f.write_all(line.as_bytes()).and_then(|()| f.sync_all())).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
}

fn pair<'a>(s: &'a str, k: &str) -> (&'a str, &'a str) {
    s.split_once('=').map(|(a, b)| (a.trim(), b.trim())).filter(|(a, b)| !a.is_empty() && !b.is_empty()).unwrap_or_else(|| fail(&format!("{k} needs NAME=VALUE, not \"{s}\"")))
}

fn finite(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A condition of a search: a name, how it is held, and what against.
struct Where<'a> {
    name: &'a str,
    how: &'a str,
    what: &'a str,
}

impl<'a> Where<'a> {
    fn parse(s: &'a str) -> Where<'a> {
        let at = s.find(['<', '>', '=', '!']).unwrap_or_else(|| fail(&format!("--where needs NAME<VALUE, <=, >, >=, = or !=, not \"{s}\"")));
        let long = if s[at + 1..].starts_with('=') { 2 } else { 1 };
        let w = Where { name: s[..at].trim(), how: &s[at..at + long], what: s[at + long..].trim() };
        if w.name.is_empty() || w.what.is_empty() || w.what.starts_with(['<', '>', '=', '!']) || !matches!(w.how, "<" | "<=" | ">" | ">=" | "=" | "==" | "!=") {
            fail(&format!("--where needs NAME<VALUE, <=, >, >=, = or !=, not \"{s}\""));
        }
        if matches!(w.how, "<" | "<=" | ">" | ">=") && finite(w.what).is_none() {
            fail(&format!("--where {s}: only numbers are larger or smaller"));
        }
        w
    }

    /// Whether a run fits. None: it does not have the name, or a word where a number is needed.
    fn fits(&self, r: &Run) -> Option<bool> {
        let (number, word) = value(r, self.name)?;
        let same = match (number, finite(self.what)) {
            // The last digit may change on the way through the file.
            (Some(a), Some(b)) => (a - b).abs() <= 4. * f64::EPSILON * a.abs(),
            _ => word == self.what,
        };
        match self.how {
            "=" | "==" => return Some(same),
            "!=" => return Some(!same),
            _ => {}
        }
        let (a, b) = (number?, finite(self.what)?);
        Some(match self.how {
            "<" => a < b,
            "<=" => a <= b,
            ">" => a > b,
            _ => a >= b,
        })
    }
}

/// A result, a setting, or the number or name of a run: as a number where it is one, and as it is written.
fn value(r: &Run, name: &str) -> Option<(Option<f64>, String)> {
    if let Some(x) = r.results.get(name) {
        return Some((Some(*x), x.to_string()));
    }
    if let Some(s) = r.settings.get(name) {
        return Some((finite(s), s.clone()));
    }
    match name {
        "run" => Some((Some(r.run as f64), r.run.to_string())),
        "name" => Some((None, r.name.clone())),
        _ => None,
    }
}

/// The runs as a table: one column for each setting and each result that any of them has.
fn table(runs: &[&Run]) -> Raw {
    let settings: BTreeSet<&String> = runs.iter().flat_map(|r| r.settings.keys()).collect();
    let results: BTreeSet<&String> = runs.iter().flat_map(|r| r.results.keys()).collect();
    let names = ["run", "at", "name"].into_iter().map(String::from).chain(settings.iter().chain(&results).map(|n| n.to_string())).chain(["failed".to_string()]).collect();
    let rows = runs.iter().map(|r| {
        let mut row = vec![r.run.to_string(), r.at.clone(), r.name.clone()];
        row.extend(settings.iter().map(|n| r.settings.get(*n).cloned().unwrap_or_default()));
        row.extend(results.iter().map(|n| r.results.get(*n).map(f64::to_string).unwrap_or_default()));
        row.push(r.failed.clone());
        row
    }).collect();
    Raw { names, rows, delim: ',', history: vec![], unended: false }
}

fn show(runs: &[&Run]) {
    for r in runs {
        let list = |m: Vec<String>| if m.is_empty() { "none".to_string() } else { m.join(", ") };
        println!("  run {} ({}){}: settings {}; results {}{}", r.run, r.at, if r.name.is_empty() { String::new() } else { format!(" {}", r.name) }, list(r.settings.iter().map(|(k, v)| format!("{k}={v}")).collect()), list(r.results.iter().map(|(k, v)| format!("{k}={}", short(*v))).collect()), if r.failed.is_empty() { String::new() } else { format!("; FAILED: {}", r.failed) });
    }
}

fn write_table(to: &str, runs: &[&Run]) {
    crate::lists_out::write_new(Path::new(to), table(runs).write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}.");
}

/// Settings and results share one table and one search, so a name stands for one of them.
fn clash(settings: &BTreeMap<String, String>, results: &BTreeMap<String, f64>) -> Option<String> {
    const OWN: [&str; 4] = ["run", "at", "name", "failed"];
    settings.keys().chain(results.keys()).find(|k| OWN.contains(&k.as_str())).map(|k| format!("{k} is a name that the record uses itself"))
        .or_else(|| results.keys().find(|k| settings.contains_key(*k)).map(|k| format!("{k} is a setting and a result, and can be only one of them")))
}

pub(super) fn track(args: &[String]) -> i32 {
    const U: &str = "usage: entropy track RUNS.jsonl --add [--name WORDS] [--set NAME=VALUE ...] [--result NAME=NUMBER ...] [--file FILE ...] [--note WORDS]   or   entropy track RUNS.jsonl [--where NAME<VALUE ...] [--sort NAME [--down]] [--to NEW.csv]   or   entropy track RUNS.jsonl --files RUN";
    let (mut plain, mut set, mut adding, mut down) = (vec![], Vec::<(&str, &str)>::new(), false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--add" => adding = true,
            "--down" => down = true,
            "--name" | "--set" | "--result" | "--file" | "--note" | "--where" | "--sort" | "--to" | "--files" => set.push((a.as_str(), it.next().map(String::as_str).unwrap_or_else(|| fail(&format!("{a} needs a value"))))),
            x if x.starts_with("--") => fail(U),
            _ => plain.push(a.as_str()),
        }
    }
    let [file] = plain.as_slice() else { fail(U) };
    let many = |k: &str| set.iter().filter(|s| s.0 == k).map(|s| s.1).collect::<Vec<&str>>();
    let one = |k: &str| {
        let v = many(k);
        if v.len() > 1 { fail(&format!("{k} is given twice")) } else { v.first().copied() }
    };
    let of_add = ["--name", "--set", "--result", "--file", "--note"];
    if set.iter().any(|s| of_add.contains(&s.0) != adding) || adding && down {
        fail(U);
    }
    let runs = match store(file) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {file}: {e}.");
            return 5;
        }
    };
    if adding {
        let (mut settings, mut results, mut files) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        for (k, v) in many("--set").into_iter().map(|s| pair(s, "--set")) {
            if settings.insert(k.to_string(), v.to_string()).is_some() {
                fail(&format!("the setting {k} is given twice"));
            }
        }
        for (k, v) in many("--result").into_iter().map(|s| pair(s, "--result")) {
            let x = finite(v).unwrap_or_else(|| fail(&format!("the result {k} is no number: {v}")));
            if results.insert(k.to_string(), x).is_some() {
                fail(&format!("the result {k} is given twice"));
            }
        }
        if let Some(why) = clash(&settings, &results) {
            fail(&why);
        }
        for f in many("--file") {
            files.insert(f.to_string(), quarter_report::sha256_file(Path::new(f)).unwrap_or_else(|e| fail(&format!("{f}: {e}"))));
        }
        if settings.is_empty() && results.is_empty() && files.is_empty() {
            fail("a run needs a --set, a --result or a --file");
        }
        let r = Run { run: runs.iter().map(|r| r.run).max().unwrap_or(0) + 1, at: now(), name: one("--name").unwrap_or("").into(), settings, results, files, note: one("--note").unwrap_or("").into(), failed: String::new() };
        append(file, &r);
        println!("Recorded run {} in {file}.", r.run);
        return 0;
    }
    if runs.is_empty() {
        fail(&format!("{file} has no runs"));
    }
    if let Some(n) = one("--files") {
        let Some(r) = runs.iter().find(|r| r.run.to_string() == n) else { fail(&format!("{file} has no run {n}")) };
        show(&[r]);
        if !r.note.is_empty() {
            println!("  note: {}", r.note);
        }
        if r.files.is_empty() {
            println!("Not checked: run {n} named no files.");
            return 5;
        }
        let mut changed = 0;
        for (f, sum) in &r.files {
            let word = match super::sum_of(Path::new(f)) {
                Ok(s) if s == *sum => "the same as in the run".to_string(),
                Ok(_) => { changed += 1; "CHANGED since the run".to_string() }
                Err(e) => { changed += 1; format!("cannot be read: {e}") }
            };
            println!("  {f}: {word}");
        }
        return i32::from(changed > 0);
    }
    let conditions: Vec<Where> = many("--where").into_iter().map(Where::parse).collect();
    // A name that no run has is a slip of the pen, and no empty answer.
    for name in conditions.iter().map(|w| w.name).chain(one("--sort")) {
        if !runs.iter().any(|r| value(r, name).is_some()) {
            let known: BTreeSet<&String> = runs.iter().flat_map(|r| r.settings.keys().chain(r.results.keys())).collect();
            fail(&format!("no run has {name}. The names are {}", known.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", ")));
        }
    }
    let (mut found, mut unsaid) = (vec![], 0);
    for r in &runs {
        let fits: Vec<Option<bool>> = conditions.iter().map(|w| w.fits(r)).collect();
        if fits.iter().all(|f| *f == Some(true)) {
            found.push(r);
        } else if !fits.contains(&Some(false)) {
            unsaid += 1;
        }
    }
    if let Some(name) = one("--sort") {
        // Numbers first, then words, and the runs without the name at the end, in both directions.
        found.sort_by(|a, b| {
            let key = |r: &Run| value(r, name).map_or((2, 0., String::new()), |(x, w)| x.map_or((1, 0., w), |x| (0, x, String::new())));
            let (a, b) = (key(a), key(b));
            let inside = a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2));
            a.0.cmp(&b.0).then(if down { inside.reverse() } else { inside })
        });
    }
    println!("{} of {} runs{}.", found.len(), runs.len(), if conditions.is_empty() { "" } else { " fit" });
    show(&found);
    if unsaid > 0 {
        println!("note: {unsaid} more could not be held against the search, as they do not have every name in it (or a word where a number is asked).");
    }
    if let Some(to) = one("--to") {
        write_table(to, &found);
    }
    0
}

pub(super) fn sweep(args: &[String]) -> i32 {
    const U: &str = "usage: entropy sweep RUNS.jsonl NAME=V1,V2[,...] [NAME=...] [--name WORDS] [--to NEW.csv] -- PROGRAM ARGUMENT ...   ({NAME} in an argument is replaced; the program prints its results as lines NAME=NUMBER)";
    const MOST: usize = 1000;
    let Some(cut) = args.iter().position(|a| a == "--") else { fail(U) };
    let (set, plain) = crate::cli::flags(&args[..cut], &["--name", "--to"]);
    let [program, rest @ ..] = &args[cut + 1..] else { fail(U) };
    let [file, grid @ ..] = plain.as_slice() else { fail(U) };
    if grid.is_empty() {
        fail(U);
    }
    let mut settings: Vec<(&str, Vec<&str>)> = vec![];
    for g in grid {
        let (k, list) = pair(g, "a setting");
        let v: Vec<&str> = list.split(',').map(str::trim).collect();
        if v.iter().any(|x| x.is_empty()) || (1..v.len()).any(|i| v[..i].contains(&v[i])) {
            fail(&format!("{g}: a value is empty or stands twice"));
        }
        if settings.iter().any(|s| s.0 == k) {
            fail(&format!("the setting {k} is given twice"));
        }
        if !rest.iter().any(|a| a.contains(&format!("{{{k}}}"))) {
            fail(&format!("no argument of the program has {{{k}}}, so {k} would change nothing"));
        }
        settings.push((k, v));
    }
    let total = settings.iter().try_fold(1usize, |n, s| n.checked_mul(s.1.len())).unwrap_or(usize::MAX);
    if total > MOST {
        fail(&format!("these are {total} runs, and the most is {MOST}"));
    }
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let old = match store(file) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {file}: {e}.");
            return 5;
        }
    };
    let first = old.iter().map(|r| r.run).max().unwrap_or(0) + 1;
    let mut done: Vec<Run> = vec![];
    for i in 0..total {
        // The last setting changes fastest.
        let (mut at, mut now_set) = (i, BTreeMap::new());
        for (k, v) in settings.iter().rev() {
            now_set.insert(k.to_string(), v[at % v.len()].to_string());
            at /= v.len();
        }
        let given: Vec<String> = rest.iter().map(|a| filled(a, &now_set)).collect();
        let (mut results, mut failed) = (BTreeMap::new(), String::new());
        match std::process::Command::new(program).args(&given).stdin(std::process::Stdio::null()).output() {
            Err(e) => fail(&format!("{program} cannot be started: {e}. {} runs were recorded before", done.len())),
            Ok(o) => {
                for (k, v) in String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split_once('=')) {
                    let (k, v) = (k.trim(), v.trim());
                    // Only a line of one name and one number is a result. A name with a gap in it is a sentence.
                    if k.is_empty() || k.contains(char::is_whitespace) {
                        continue;
                    }
                    match finite(v) {
                        Some(x) => {
                            if results.insert(k.to_string(), x).is_some_and(|y| y != x) {
                                failed = format!("it printed {k} twice with different numbers");
                            }
                        }
                        None if v.parse::<f64>().is_ok() => failed = format!("{k} is {v}"),
                        None => {}
                    }
                }
                // A program that prints its settings again gives no result by that.
                results.retain(|k, x| now_set.get(k).and_then(|s| finite(s)) != Some(*x));
                if !o.status.success() {
                    let said = String::from_utf8_lossy(&o.stderr).lines().rfind(|l| !l.trim().is_empty()).map(|l| format!(": {}", l.trim().chars().take(200).collect::<String>())).unwrap_or_default();
                    failed = format!("{}{said}", o.status);
                } else if let Some(why) = clash(&now_set, &results) {
                    failed = why;
                    results.clear();
                } else if results.is_empty() && failed.is_empty() {
                    failed = "it printed no line NAME=NUMBER".into();
                }
            }
        }
        let r = Run { run: first + i as u64, at: now(), name: set.get("--name").copied().unwrap_or("").into(), settings: now_set, results, files: BTreeMap::new(), note: format!("{program} {}", given.join(" ")), failed };
        append(file, &r);
        done.push(r);
    }
    let all: Vec<&Run> = done.iter().collect();
    println!("{total} runs of {program}, recorded in {file}:");
    show(&all);
    if let Some(to) = set.get("--to") {
        write_table(to, &all);
    }
    // A result that some runs gave and others did not leaves a hole in the table.
    let names: BTreeSet<&String> = done.iter().flat_map(|r| r.results.keys()).collect();
    let short_of = done.iter().filter(|r| r.failed.is_empty() && r.results.len() < names.len()).count();
    let bad = done.iter().filter(|r| !r.failed.is_empty()).count();
    if bad + short_of > 0 {
        println!("Not checked: {bad} runs failed and {short_of} lack a result that others have.");
        return 5;
    }
    0
}

/// An argument with every {NAME} replaced. What is put in is not looked at again.
fn filled(a: &str, set: &BTreeMap<String, String>) -> String {
    let (mut out, mut rest) = (String::new(), a);
    while let Some(i) = rest.find('{') {
        out += &rest[..i];
        let tail = &rest[i + 1..];
        match tail.find('}').and_then(|e| set.get(&tail[..e]).map(|v| (e, v))) {
            Some((e, v)) => {
                out += v;
                rest = &tail[e + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out + rest
}
