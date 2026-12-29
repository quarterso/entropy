//! Versions of an analysis file (job 130): saved with a word on each, listed, looked at, and one of them put back. They are the versions
//! of the window (File, Versions): the whole folder of the file is kept, under `.quarter/versions` in it.

use std::path::Path;

use quarter_versions::{Store, Version};

use crate::cli::{fail, flags};

fn when(v: &Version) -> String {
    use chrono::TimeZone;
    i64::try_from(v.when).ok().and_then(|s| chrono::Local.timestamp_opt(s, 0).single()).map_or_else(|| "?".into(), |t| t.format("%Y-%m-%d %H:%M:%S").to_string())
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy versions FILE   or   entropy versions FILE --save WORDS   or   entropy versions FILE --back N   or   entropy versions FILE --copy N --to NEW";
    let (set, plain) = flags(args, &["--save", "--back", "--copy", "--to"]);
    let [file] = plain.as_slice() else { fail(U) };
    if ["--save", "--back", "--copy"].iter().filter(|k| set.contains_key(**k)).count() > 1 || set.contains_key("--copy") != set.contains_key("--to") {
        fail(U);
    }
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let (Some(dir), Some(name)) = (at.parent(), at.file_name().and_then(|n| n.to_str())) else { fail(&format!("{file} is no file")) };
    let store = Store::new(dir);
    let who = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    if let Some(words) = set.get("--save") {
        if !at.is_file() {
            fail(&format!("there is no file {file}"));
        }
        if words.trim().is_empty() {
            fail("--save needs a few words that say what this version is");
        }
        return match store.save(words, &who).unwrap_or_else(|e| fail(&e)) {
            Some(v) if v.files.contains_key(name) => {
                println!("Saved: {words}. It holds {} files of the folder of {file}.", v.files.len());
                v.left.iter().for_each(|l| println!("Not checked: {l}, and is not in this version."));
                if v.left.is_empty() { 0 } else { 5 }
            }
            Some(_) => {
                println!("Not checked: {file} is of a kind that is not kept, so this version does not have it.");
                5
            }
            None => {
                println!("Nothing changed since the last version, so there is no new one.");
                0
            }
        };
    }
    // Only the versions that changed this file, each with a number that stays: the oldest is 1.
    let mut all = store.all();
    all.reverse();
    let mut mine: Vec<(&Version, &str)> = vec![];
    for v in &all {
        if let Some(f) = v.files.get(name).filter(|f| mine.last().is_none_or(|m| m.1 != f.sum)) {
            mine.push((v, f.sum.as_str()));
        }
    }
    let damaged = store.unreadable();
    damaged.iter().for_each(|d| println!("Not checked: the version {d} cannot be read."));
    if mine.is_empty() {
        fail(&format!("{file} has no version yet. Save one with --save WORDS"));
    }
    let pick = |k: &str| {
        let n = super::whole(&set, k).unwrap_or(0) as usize;
        if n == 0 || n > mine.len() { fail(&format!("{k} is the number of a version, from 1 to {}", mine.len())) } else { mine[n - 1].0 }
    };
    let now = quarter_report::sha256_file(&at).ok();
    if let Some(to) = set.get("--to") {
        let v = pick("--copy");
        let bytes = store.bytes(v, name).unwrap_or_else(|e| fail(&e));
        crate::lists_out::write_new(Path::new(to), &bytes).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: {name} as it was on {} ({}).", when(v), v.words);
        return 0;
    }
    if set.contains_key("--back") {
        let v = pick("--back");
        // What stands there now is saved first by the store itself.
        let wrong = store.back(v, Some(&[name.to_string()]), &who).unwrap_or_else(|e| fail(&e));
        wrong.iter().for_each(|w| println!("Not done: {w}."));
        let done = quarter_report::sha256_file(&at).ok();
        if !wrong.is_empty() || done.as_deref() != v.files.get(name).map(|f| f.sum.as_str()) {
            println!("Not checked: {file} is not as it was in that version.");
            return 5;
        }
        println!("{file} is as it was on {} ({}). What stood there before is a version of its own, and the other files of the folder are not changed.", when(v), v.words);
        return 0;
    }
    println!("{file}: {} versions.", mine.len());
    for (i, (v, sum)) in mine.iter().enumerate() {
        println!("  {}  {}  {}{}{}", i + 1, when(v), if v.words.is_empty() { "(no words)" } else { &v.words }, if v.who.is_empty() { String::new() } else { format!(", by {}", v.who) }, if now.as_deref() == Some(*sum) { "  <- as the file is now" } else { "" });
    }
    if !mine.iter().any(|m| now.as_deref() == Some(m.1)) {
        println!("The file as it is now is in no version.");
    }
    if damaged.is_empty() { 0 } else { 5 }
}
