//! Questions that are kept and asked again (job 14), and answers that go back into a database (job 15).
//!
//! A book of questions is a text file, `questions.toml`, that Git can follow and that a colleague can read. The files of a question are
//! named from the folder of the book, so the folder can be moved.

use std::path::{Path, PathBuf};

use quarter_query::{Lake, Value, db::Named, put::{How, postgres, sqlite}};

use crate::cli::{asked, fail, flags, opened};

const BOOK: &str = "questions.toml";

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Book {
    #[serde(default)]
    question: Vec<Question>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Question {
    name: String,
    sql: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    about: String,
    #[serde(default)]
    saved: String,
}

fn book(at: &Path) -> Book {
    if at.symlink_metadata().is_err() {
        return Book::default();
    }
    let text = quarter_report::read_text(at, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{}: {e}", at.display())));
    toml::from_str(&text).unwrap_or_else(|e| fail(&format!("{} is no book of questions: {}", at.display(), e.message())))
}

fn keep(at: &Path, b: &Book) {
    let text = toml::to_string_pretty(b).unwrap_or_else(|e| fail(&e.to_string()));
    quarter_link::whole(at, text).unwrap_or_else(|e| fail(&format!("{}: {e}", at.display())));
}

/// A file as the book names it: from its folder where it lies in it, else by its whole path. A server stays as it is.
fn named(file: &str, dir: &Path) -> String {
    if quarter_query::db::is_server(file) {
        return quarter_query::db::without_password(file);
    }
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    at.strip_prefix(dir).map_or_else(|_| at.to_string_lossy().into_owned(), |p| p.to_string_lossy().replace('\\', "/"))
}

pub(super) fn ask(args: &[String]) -> i32 {
    const U: &str = "usage: entropy ask NAME [--to NEW.csv] [--trust]   or   entropy ask --save NAME \"select ...\" FILE [FILE ...] [--about WORDS]   or   entropy ask --list   or   entropy ask --drop NAME   (all with [--book questions.toml])";
    let list = args.iter().any(|a| a == "--list");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--list").cloned().collect();
    let (set, plain) = flags(&rest, &["--save", "--about", "--book", "--to", "--drop"]);
    let at = std::path::absolute(set.get("--book").copied().unwrap_or(BOOK)).unwrap_or_else(|e| fail(&e.to_string()));
    let dir: PathBuf = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut b = book(&at);
    let find = |b: &Book, name: &str| b.question.iter().position(|q| q.name.eq_ignore_ascii_case(name));
    let known = |b: &Book| if b.question.is_empty() { "The book has no questions yet".to_string() } else { format!("The questions are {}", b.question.iter().map(|q| q.name.as_str()).collect::<Vec<_>>().join(", ")) };
    if let Some(name) = set.get("--save") {
        let [sql, files @ ..] = plain.as_slice() else { fail(U) };
        if name.trim().is_empty() || files.is_empty() || list || set.contains_key("--drop") || set.contains_key("--to") {
            fail(U);
        }
        if find(&b, name).is_some() {
            fail(&format!("{} has a question {name} already. Drop it first with --drop, or take another name", at.display()));
        }
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        // One that cannot be asked is not kept.
        let lake = Lake::new().unwrap_or_else(|e| fail(&e)).only_reads();
        opened(&lake, Named::ByPerson, &files, None);
        let a = lake.ask(sql, 1).unwrap_or_else(|e| fail(&e));
        let q = Question { name: name.trim().into(), sql: sql.to_string(), files: files.iter().map(|f| named(f, &dir)).collect(), about: set.get("--about").copied().unwrap_or("").into(), saved: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string() };
        b.question.push(q);
        // The person typed the address of the server here, which is the yes to it for the next time.
        let servers: Vec<String> = files.iter().filter(|f| quarter_query::db::is_server(f)).filter_map(|f| quarter_query::db::host_of(f).ok()).collect();
        if !servers.is_empty() && let Some(kept) = crate::flow::Kept::mine() {
            kept.allow(&servers).unwrap_or_else(|e| eprintln!("entropy: that you said yes to {} was not kept: {e}", servers.join(", ")));
        }
        keep(&at, &b);
        println!("Saved {name} in {}. Its answer has the columns {}. Ask it again with: entropy ask {name}", at.display(), a.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "));
        return 0;
    }
    if set.contains_key("--about") {
        fail(U);
    }
    if let Some(name) = set.get("--drop") {
        if list || !plain.is_empty() || set.contains_key("--to") {
            fail(U);
        }
        let i = find(&b, name).unwrap_or_else(|| fail(&format!("there is no question {name}. {}", known(&b))));
        let q = b.question.remove(i);
        keep(&at, &b);
        println!("Dropped {}. It was: {}", q.name, q.sql);
        return 0;
    }
    if list {
        if !plain.is_empty() || set.contains_key("--to") {
            fail(U);
        }
        println!("{}: {} questions", at.display(), b.question.len());
        for q in &b.question {
            println!("  {}{}\n    {}\n    of {}{}", q.name, if q.about.is_empty() { String::new() } else { format!(": {}", q.about) }, q.sql, q.files.join(", "), if q.saved.is_empty() { String::new() } else { format!(", saved {}", q.saved) });
        }
        return 0;
    }
    let [name] = plain.as_slice() else { fail(U) };
    let q = &b.question[find(&b, name).unwrap_or_else(|| fail(&format!("there is no question {name}. {}", known(&b))))];
    let files: Vec<String> = q.files.iter().map(|f| crate::flow::named_in(&dir, f, super::trust()).unwrap_or_else(|e| fail(&format!("{name}: {e}"))).to_string_lossy().into_owned()).collect();
    // On the second output, so that the answer can be passed on.
    eprintln!("{}: {}", q.name, q.sql);
    // The book may come from somebody else: its questions only read, and no password goes to a server that it names.
    asked(Lake::new().unwrap_or_else(|e| fail(&e)).only_reads(), Named::ByFile, &q.sql, &files, set.get("--to").copied())
}

pub(super) fn put(args: &[String]) -> i32 {
    const U: &str = "usage: entropy put \"select ...\" FILE [FILE ...] --into BASE.sqlite|postgres://you@host/database --table NAME [--append | --replace]";
    const MOST: usize = 5_000_000;
    let (append, replace) = (args.iter().any(|a| a == "--append"), args.iter().any(|a| a == "--replace"));
    let rest: Vec<String> = args.iter().filter(|a| *a != "--append" && *a != "--replace").cloned().collect();
    let (set, plain) = flags(&rest, &["--into", "--table"]);
    let ([sql, files @ ..], Some(into), Some(table)) = (plain.as_slice(), set.get("--into"), set.get("--table")) else { fail(U) };
    if append && replace {
        fail(U);
    }
    let server = quarter_query::db::is_server(into);
    let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
    let lake = Lake::new().unwrap_or_else(|e| fail(&e)).only_reads();
    opened(&lake, Named::ByPerson, &files, Some(sql));
    // A note above a table cannot go along into a database.
    let changed: Vec<String> = files.iter().flat_map(|f| crate::tidy::notes_raw(Path::new(f))).map(|l| crate::tidy::note_words(&l)).collect();
    let mut kinds: Vec<(String, String)> = lake.ask(sql, 0).unwrap_or_else(|e| fail(&e)).columns.into_iter().map(|c| (c.name, c.kind)).collect();
    let mut a = lake.rows(sql, MOST).unwrap_or_else(|e| fail(&e));
    if a.more {
        fail(&format!("the answer has more than {MOST} rows, which are not written in one go. Nothing was written"));
    }
    // SQLite has no exact decimals, and a server has them. One whose cells all fit into a number is one there, and one with more digits stays its text.
    for (i, k) in kinds.iter_mut().enumerate() {
        if !server && k.1.starts_with("Decimal") && !a.rows.iter().any(|r| matches!(r[i], Value::Text(_))) {
            k.1 = "Float64".into();
        }
    }
    // SQLite has no dates: they are written as ISO 8601, which it can sort and count with. A server reads them so.
    for v in a.rows.iter_mut().flatten() {
        let seconds = |days: f64| (days - 25_569.) * 86_400.;
        match v {
            Value::Day(d) => *v = Value::Text(crate::tidy::iso(seconds(*d), false, false)),
            Value::Moment(d) => *v = Value::Text(crate::tidy::iso(seconds(*d), true, false)),
            _ => {}
        }
    }
    // A database has the same NULL for a cell that says that a reading went wrong and for an empty one, so the mark is written where the
    // column can hold it.
    if crate::xlsx_out::marked(&lake, sql).unwrap_or_else(|e| fail(&e)) {
        for (i, (name, kind)) in kinds.iter().enumerate() {
            if !a.rows.iter().any(|r| r[i] == Value::Empty) {
                continue;
            }
            let number = ["Int", "UInt", "Float", "Decimal", "Boolean"].iter().any(|k| kind.starts_with(*k)) && !kind.starts_with("Interval");
            let word = if server && kind.starts_with("Float") { "NaN" } else if kind.starts_with("Utf8") || kind == "LargeUtf8" || !server && !number { "null" } else {
                fail(&format!("a table that was read has a cell such as null, NaN or a dash, which says that a reading went wrong. {name} has an empty cell for it, and a column of {} in {} cannot keep the word. Nothing was written. Leave these rows out (where {name} is not null), or write the column as text: coalesce(cast({name} as varchar), 'null')", if number { "numbers" } else { "dates" }, if server { "this database" } else { "SQLite" }));
            };
            a.rows.iter_mut().filter(|r| r[i] == Value::Empty).for_each(|r| r[i] = Value::Text(word.into()));
        }
    }
    let how = if append { How::Append } else if replace { How::Replace } else { How::New };
    // The address can hold a password, which is never printed.
    let shown = quarter_query::db::without_password(into);
    let into = shown.as_str();
    let (before, after) = if server {
        postgres(set["--into"], table, &kinds, &a.rows, how).unwrap_or_else(|e| {
            fail(&if e.unsure { format!("{into}: {}. The line broke while the server was told to keep the rows, so look into the table {table} before you write again", e.why) } else { format!("{into}: {}. Nothing was changed in it", e.why) })
        })
    } else {
        sqlite(Path::new(into), table, &kinds, &a.rows, how).unwrap_or_else(|e| fail(&format!("{into}: {e}. Nothing was changed in it")))
    };
    println!("{} rows written to the table {table} in {into}, which has {} rows now{}.", a.rows.len(), after, match how { How::New => " and is new".to_string(), How::Append => format!(" and had {before} before"), How::Replace => format!(". The {before} rows that it had are gone") });
    println!("Columns: {}.", kinds.iter().map(|k| k.0.as_str()).collect::<Vec<_>>().join(", "));
    a.notes.iter().for_each(|n| println!("note: {n}."));
    changed.iter().for_each(|c| println!("note: a table that was read had been changed by Entropy ({c}), and the database does not say so."));
    0
}
