//! Where a number came from (job 140). `derive` answers a question into a new table and writes beside it what it was made of: the question,
//! and each file with its SHA-256. `origin` follows that from a table down to the files that nobody made here, holds every SHA-256, and
//! asks every question again.

use std::path::{Path, PathBuf};

use quarter_query::{Lake, db::Named};

use crate::cli::{asked, fail, flags};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Origin {
    entropy: String,
    made: String,
    question: String,
    /// The table that was made, as it was then.
    sha256: String,
    files: Vec<Source>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    /// From the folder of the table that was made, or a whole path.
    path: String,
    sha256: String,
}

/// The file that says it stands beside the table: sum.csv.origin.json.
fn beside(table: &Path) -> PathBuf {
    let mut n = table.as_os_str().to_os_string();
    n.push(".origin.json");
    n.into()
}

/// The way from a folder to a file, also when it lies above or beside: ../raw/a.csv.
fn way(dir: &Path, file: &Path) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (dir.components().collect(), file.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    // On another drive there is no way.
    if same == 0 {
        return file.to_string_lossy().into_owned();
    }
    let up = std::iter::repeat_n("..".to_string(), a.len() - same);
    up.chain(b[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect::<Vec<_>>().join("/")
}

fn sum(p: &Path) -> Result<String, String> {
    super::sum_of(p)
}

pub(super) fn derive(args: &[String]) -> i32 {
    const U: &str = "usage: entropy derive \"select ...\" FILE [FILE ...] --to NEW.csv";
    let (set, plain) = flags(args, &["--to"]);
    let ([sql, files @ ..], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    if files.is_empty() || !to.to_lowercase().ends_with(".csv") {
        fail(U);
    }
    if let Some(s) = files.iter().find(|f| quarter_query::db::is_server(f)) {
        fail(&format!("{} is a server, whose rows can be others tomorrow, so nothing can be held against it later. Write its table to a file first (entropy sql ... --to)", quarter_query::db::without_password(s)));
    }
    let out = std::path::absolute(to).unwrap_or_else(|e| fail(&e.to_string()));
    let note = beside(&out);
    crate::tidy_cli::free(Some(*to), "");
    crate::tidy_cli::free(note.to_str(), "");
    let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
    let dir = out.parent().unwrap_or(Path::new("."));
    let whole = |f: &String| std::path::absolute(f).unwrap_or_else(|e| fail(&format!("{f}: {e}")));
    let before: Vec<String> = files.iter().map(|f| sum(&whole(f)).unwrap_or_else(|e| fail(&format!("{f}: {e}")))).collect();
    let code = asked(Lake::new().unwrap_or_else(|e| fail(&e)).only_reads(), Named::ByPerson, sql, &files, Some(*to));
    if code != 0 {
        return code;
    }
    for (f, was) in files.iter().zip(&before) {
        if sum(&whole(f)).ok().as_ref() != Some(was) {
            let _ = std::fs::remove_file(&out);
            fail(&format!("{f} changed while it was read. Nothing was kept"));
        }
    }
    let o = Origin {
        entropy: env!("CARGO_PKG_VERSION").into(),
        made: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        question: sql.to_string(),
        sha256: sum(&out).unwrap_or_else(|e| fail(&format!("{to}: {e}"))),
        files: files.iter().zip(before).map(|(f, sha256)| Source { path: way(dir, &whole(f)), sha256 }).collect(),
    };
    let text = serde_json::to_string_pretty(&o).expect("serializes") + "\n";
    crate::lists_out::write_new(&note, text.as_bytes()).unwrap_or_else(|e| fail(&format!("{}: {e}", note.display())));
    println!("Where it came from stands in {}. Ask for it with: entropy origin {to}", note.display());
    0
}

/// Asks the question again into a file of its own, and says whether the same comes out.
fn again(o: &Origin, dir: &Path, table: &Path) -> Result<&'static str, String> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let files: Vec<PathBuf> = o.files.iter().map(|f| quarter_engine::reach::beside(dir, &f.path)).collect();
    let lake = Lake::new()?.only_reads();
    for f in &files {
        let made = crate::flow::open_as_read(&lake, f, Named::ByFile)?;
        crate::flow::tell_marks(&lake, f, &o.question, &made);
    }
    // In a new folder of its own: a link that somebody else put into the shared one is not written through.
    let room = std::env::temp_dir().join(format!("entropy-origin-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&room);
    std::fs::create_dir(&room).map_err(|e| format!("{}: {e}", room.display()))?;
    let new = room.join("again.csv");
    let done = crate::xlsx_out::answer(&lake, &o.question, &new).and_then(|_| crate::tidy::carry(&files, &new)).and_then(|_| {
        let read = |p: &Path| quarter_report::read_file(p, crate::LARGEST_FILE).map_err(|e| e.to_string());
        let (a, b) = (read(table)?, read(&new)?);
        if a == b {
            return Ok("asked again, the same comes out");
        }
        let sorted = |v: &[u8]| { let mut l: Vec<Vec<u8>> = v.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect(); l.sort_unstable(); l };
        if sorted(&a) == sorted(&b) { Ok("asked again, the same rows come out in another order") } else { Err("asked again, something else comes out".into()) }
    });
    let _ = std::fs::remove_dir_all(&room);
    done
}

struct Walk {
    /// What does not hold.
    wrong: usize,
    /// Files that nobody made here.
    raw: usize,
    /// Steps that were not followed.
    open: usize,
    seen: Vec<PathBuf>,
    /// The tables from the first one down to this one.
    way: Vec<PathBuf>,
}

fn follow(table: &Path, name: &str, deep: usize, w: &mut Walk) {
    let pad = "  ".repeat(deep + 1);
    // Each step of a ring comes out again, and none of them says where the numbers are from.
    if w.way.iter().any(|s| s == table) {
        w.wrong += 1;
        println!("{pad}{name}: is said to be made of itself");
        return;
    }
    if deep > 50 {
        w.open += 1;
        println!("{pad}{name}: lies more than 50 steps down and is not followed");
        return;
    }
    if w.seen.iter().any(|s| s == table) {
        println!("{pad}{name}: see above");
        return;
    }
    w.seen.push(table.to_path_buf());
    let note = beside(table);
    if note.symlink_metadata().is_err() {
        w.raw += 1;
        println!("{pad}{name}: a file that was not made by entropy derive. The chain ends here");
        return;
    }
    let o: Origin = match quarter_report::read_text(&note, 16 << 20).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(o) => o,
        Err(e) => {
            w.wrong += 1;
            println!("{pad}{name}: what stands beside it cannot be read: {e}");
            return;
        }
    };
    println!("{pad}{name}: made {} by Entropy {} with", o.made, o.entropy);
    println!("{pad}    {}", o.question.split_whitespace().collect::<Vec<_>>().join(" "));
    if sum(table).ok().as_ref() != Some(&o.sha256) {
        w.wrong += 1;
        println!("{pad}    CHANGED: the table is not the one that was made then");
    }
    let dir = table.parent().unwrap_or(Path::new("."));
    let mut good = true;
    for f in &o.files {
        match sum(&quarter_engine::reach::beside(dir, &f.path)) {
            Ok(s) if s == f.sha256 => println!("{pad}    from {} (SHA-256 {}, the same)", f.path, f.sha256),
            Ok(s) => { good = false; w.wrong += 1; println!("{pad}    from {} CHANGED: SHA-256 {} then, {s} now", f.path, f.sha256); }
            Err(e) => { good = false; w.wrong += 1; println!("{pad}    from {} NOT THERE: {e}", f.path); }
        }
    }
    if good {
        match again(&o, dir, table) {
            Ok(words) => println!("{pad}    {words}"),
            Err(e) => { w.wrong += 1; println!("{pad}    NOT THE SAME: {e}"); }
        }
    } else {
        println!("{pad}    not asked again, because its files are others now");
    }
    w.way.push(table.to_path_buf());
    for f in &o.files {
        // The way as a person reads it, without the steps up and down again.
        let at = std::path::absolute(quarter_engine::reach::beside(dir, &f.path)).unwrap_or_else(|_| quarter_engine::reach::beside(dir, &f.path));
        follow(&at.canonicalize().unwrap_or(at), &f.path, deep + 1, w);
    }
    w.way.pop();
}

pub(super) fn origin(args: &[String]) -> i32 {
    const U: &str = "usage: entropy origin TABLE.csv [--row N --column NAME]";
    let (set, plain) = flags(args, &["--row", "--column"]);
    let [file] = plain.as_slice() else { fail(U) };
    if set.contains_key("--row") != set.contains_key("--column") {
        fail(U);
    }
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let bytes = quarter_report::read_file(&at, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if let (Some(n), Some(c)) = (super::whole(&set, "--row"), set.get("--column")) {
        let raw = crate::tidy::Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        let i = raw.col(c).unwrap_or_else(|e| fail(&e));
        let row = (n as usize).checked_sub(1).and_then(|r| raw.rows.get(r)).unwrap_or_else(|| fail(&format!("{file} has rows 1 to {}", raw.rows.len())));
        println!("{} = {} in row {n} of {file} ({}).", raw.names[i], if row[i].is_empty() { "(blank)" } else { &row[i] }, raw.names.iter().zip(row).filter(|x| x.0 != &raw.names[i]).take(6).map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
    }
    let mut w = Walk { wrong: 0, raw: 0, open: 0, seen: vec![], way: vec![] };
    let real = at.canonicalize().unwrap_or(at);
    if beside(&real).symlink_metadata().is_err() {
        println!("Not checked: {file} was not made by entropy derive, so nothing here says where it came from.");
        return 5;
    }
    follow(&real, file, 0, &mut w);
    if w.wrong > 0 {
        println!("FAIL: {} in this chain {} not hold, so these numbers cannot be traced to the files as they are now.", if w.wrong == 1 { "1 thing".to_string() } else { format!("{} things", w.wrong) }, if w.wrong == 1 { "does" } else { "do" });
        return 1;
    }
    if w.open > 0 || w.raw == 0 {
        println!("Not checked: {}.", if w.open > 0 { "a part of this chain was not followed to its end" } else { "this chain names no file that the numbers are from" });
        return 5;
    }
    println!("PASS: every step comes out again, down to {} that nobody made here. Where those came from, a person has to know.", if w.raw == 1 { "1 file".to_string() } else { format!("{} files", w.raw) });
    0
}
