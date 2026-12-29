//! A catalogue of the data sets of a team (job 142): one text file in a shared folder or in Git that says of each data set what it is, whose
//! it is, what its columns are and what it was when it was entered. It is searched, and held against the files as they are now.

use std::collections::BTreeMap;
use std::path::Path;

use crate::cli::{fail, flags};
use crate::sheet::{Cells, Sheet};

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Catalog {
    #[serde(default)]
    dataset: Vec<Set>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Set {
    name: String,
    /// From the folder of the catalogue.
    file: String,
    about: String,
    owner: String,
    #[serde(default)]
    tags: Vec<String>,
    entered: String,
    by: String,
    rows: usize,
    sha256: String,
    /// Each column with its unit and kind.
    columns: BTreeMap<String, String>,
}

fn columns(s: &Sheet) -> BTreeMap<String, String> {
    s.columns.iter().map(|c| {
        let kind = match &c.cells { _ if c.dates => "date", Cells::Numbers(_) => "number", Cells::Words { .. } => "text" };
        (c.name.clone(), if c.unit.is_empty() { kind.to_string() } else { format!("{kind}, {}", c.unit) })
    }).collect()
}

fn read(at: &Path) -> Catalog {
    if at.symlink_metadata().is_err() {
        return Catalog::default();
    }
    let text = quarter_report::read_text(at, 256 << 20).unwrap_or_else(|e| fail(&format!("{}: {e}", at.display())));
    let c: Catalog = toml::from_str(&text).unwrap_or_else(|e| fail(&format!("{} is no catalogue: {}", at.display(), e.message())));
    if let Some(i) = (1..c.dataset.len()).find(|i| c.dataset[..*i].iter().any(|d| d.name.eq_ignore_ascii_case(&c.dataset[*i].name))) {
        fail(&format!("{} has {} twice", at.display(), c.dataset[i].name));
    }
    c
}

/// Reads the catalogue again under a lock, changes it, and writes it whole: two people may enter something at once.
fn change<T>(at: &Path, f: impl FnOnce(&mut Catalog) -> T) -> T {
    let lock = at.with_extension("lock");
    let began = std::time::Instant::now();
    let mut going = 0;
    while let Err(e) = std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
        // While the lock of someone else is being removed, Windows denies the access instead of saying that it is there.
        going = if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) { going + 1 } else { 0 };
        if e.kind() != std::io::ErrorKind::AlreadyExists && !(1..40).contains(&going) {
            fail(&format!("{}: {e}", lock.display()));
        }
        if began.elapsed().as_secs() >= 20 {
            fail(&format!("somebody else is writing the catalogue. If nobody is, remove {}", lock.display()));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // A refusal inside ends the program, and must not leave the lock behind.
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<T, String> {
        let text = if at.symlink_metadata().is_err() { String::new() } else { quarter_report::read_text(at, 256 << 20).map_err(|e| e.to_string())? };
        let mut c: Catalog = toml::from_str(&text).map_err(|e| e.message().to_string())?;
        let out = f(&mut c);
        let text = toml::to_string_pretty(&c).map_err(|e| e.to_string())?;
        quarter_link::whole(at, text).map_err(|e| e.to_string())?;
        Ok(out)
    }));
    // On Windows something that looks at the file, such as a virus scanner, can keep it for a moment.
    let mut tries = if cfg!(windows) { 40 } else { 1 };
    while std::fs::remove_file(&lock).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) && tries > 1 {
        tries -= 1;
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    match done {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => fail(&format!("{}: {e}", at.display())),
        Err(_) => fail(&format!("{} could not be written", at.display())),
    }
}

fn show(d: &Set) {
    println!("  {}: {}", d.name, d.about);
    println!("      {}, {} rows, of {}{}. Entered {} by {}", d.file, d.rows, d.owner, if d.tags.is_empty() { String::new() } else { format!(", tags {}", d.tags.join(", ")) }, d.entered, d.by);
    println!("      {}", d.columns.iter().map(|(k, v)| format!("{k} ({v})")).collect::<Vec<_>>().join(", "));
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy catalog CATALOG.toml [--find WORDS]   or   entropy catalog CATALOG.toml --add FILE --name NAME --about WORDS --owner WHO [--tags A,B]   or   entropy catalog CATALOG.toml --check   or   entropy catalog CATALOG.toml --renew NAME   or   entropy catalog CATALOG.toml --drop NAME";
    let check = args.iter().any(|a| a == "--check");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--check").cloned().collect();
    let (set, plain) = flags(&rest, &["--find", "--add", "--name", "--about", "--owner", "--tags", "--renew", "--drop"]);
    let [file] = plain.as_slice() else { fail(U) };
    let ways = ["--find", "--add", "--renew", "--drop"].iter().filter(|k| set.contains_key(**k)).count() + usize::from(check);
    let of_add = ["--name", "--about", "--owner", "--tags"].iter().any(|k| set.contains_key(*k));
    if ways > 1 || of_add != set.contains_key("--add") {
        fail(U);
    }
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let dir = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    let c = read(&at);
    let who = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "unknown".into());
    // What a file is now. A file that may be cut is not entered as the data set. The catalogue can come from somebody else: a file
    // that it names outside of its folder, also by a link, is not read, or its columns would go into the shared text.
    let look = |path: &Path| -> Result<(usize, String, BTreeMap<String, String>), String> {
        let real = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
        if !real(path)?.starts_with(real(&dir)?) {
            return Err("it lies outside of the folder of the catalogue, and is not read".into());
        }
        let before = super::sum_of(path)?;
        let s = crate::rules::read_words(path)?;
        crate::cli::say_table(&path.file_name().unwrap_or_default().to_string_lossy(), &s);
        if let Some(g) = s.gap_words(&[]) {
            return Err(g);
        }
        if quarter_report::sha256_file(path).ok().as_ref() != Some(&before) {
            return Err("it changed while it was read".into());
        }
        Ok((s.rows, before, columns(&s)))
    };
    let today = quarter_report::today();
    if let Some(new) = set.get("--add") {
        let (Some(name), Some(about), Some(owner)) = (set.get("--name"), set.get("--about"), set.get("--owner")) else { fail(U) };
        if [name, about, owner].iter().any(|x| x.trim().is_empty()) {
            fail("a data set needs a name, what it is about, and an owner to ask");
        }
        let path = std::path::absolute(new).unwrap_or_else(|e| fail(&e.to_string()));
        // A place on one person's computer says nothing to the others.
        let Ok(place) = path.strip_prefix(&dir) else { fail(&format!("{new} does not lie in the folder of the catalogue or below it, so others may not find it. Put the catalogue at the top of the shared folder")) };
        let (rows, sha256, columns) = look(&path).unwrap_or_else(|e| fail(&format!("{new}: {e}. It was not entered")));
        let d = Set { name: name.trim().into(), file: place.to_string_lossy().replace('\\', "/"), about: about.trim().into(), owner: owner.trim().into(), tags: set.get("--tags").map_or(vec![], |t| super::listed(t, U).into_iter().map(String::from).collect()), entered: today, by: who, rows, sha256, columns };
        let done = change(&at, |c| match c.dataset.iter().find(|x| x.name.eq_ignore_ascii_case(&d.name) || x.file == d.file || x.sha256 == d.sha256) {
            Some(x) => Err(format!("{} is in the catalogue already{}. To enter a new state of it, use --renew", x.name, if x.sha256 == d.sha256 { format!(", with the same content, as {}", x.file) } else { format!(", as {}", x.file) })),
            None => { c.dataset.push(d.clone()); Ok(c.dataset.len()) }
        });
        match done {
            Ok(n) => println!("Entered {} in {file}, which has {n} data sets now.", d.name),
            Err(e) => fail(&e),
        }
        show(&d);
        return 0;
    }
    let find = |n: &str| c.dataset.iter().find(|d| d.name.eq_ignore_ascii_case(n)).cloned().unwrap_or_else(|| fail(&format!("the catalogue has no {n}")));
    if let Some(n) = set.get("--renew") {
        let old = find(n);
        let (rows, sha256, columns) = look(&quarter_engine::reach::beside(&dir, &old.file)).unwrap_or_else(|e| fail(&format!("{}: {e}. Nothing was changed", old.file)));
        if sha256 == old.sha256 {
            println!("{} is as it was entered on {}.", old.name, old.entered);
            return 0;
        }
        let d = Set { rows, sha256, columns, entered: today, by: who, ..old.clone() };
        change(&at, |c| c.dataset.iter_mut().filter(|x| x.name == old.name).for_each(|x| *x = d.clone()));
        println!("Renewed {}: {} rows before and {} now.", d.name, old.rows, d.rows);
        differences(&old.columns, &d.columns).iter().for_each(|l| println!("  {l}"));
        return 0;
    }
    if let Some(n) = set.get("--drop") {
        let old = find(n);
        change(&at, |c| c.dataset.retain(|x| x.name != old.name));
        println!("Taken out of the catalogue: {}. Its file {} is still there.", old.name, old.file);
        return 0;
    }
    if c.dataset.is_empty() {
        fail(&format!("{file} has no data sets. Enter one with --add"));
    }
    if check {
        let (mut wrong, mut open) = (0, 0);
        for d in &c.dataset {
            let path = quarter_engine::reach::beside(&dir, &d.file);
            if path.symlink_metadata().is_err() {
                wrong += 1;
                println!("  {}: GONE, there is no {} (ask {})", d.name, d.file, d.owner);
                continue;
            }
            match look(&path) {
                Ok((_, sha256, _)) if sha256 == d.sha256 => println!("  {}: as it was entered on {}", d.name, d.entered),
                Ok((rows, _, now)) => {
                    wrong += 1;
                    println!("  {}: CHANGED since {}, {} rows then and {rows} now (ask {})", d.name, d.entered, d.rows, d.owner);
                    differences(&d.columns, &now).iter().for_each(|l| println!("      {l}"));
                }
                Err(e) => {
                    open += 1;
                    println!("  {}: Not checked, {e}", d.name);
                }
            }
        }
        println!("{} of {} data sets are as they were entered.", c.dataset.len() - wrong - open, c.dataset.len());
        return if wrong > 0 { 1 } else if open > 0 { 5 } else { 0 };
    }
    let words: Vec<String> = set.get("--find").map_or(vec![], |w| w.split_whitespace().map(str::to_lowercase).collect());
    let hits: Vec<&Set> = c.dataset.iter().filter(|d| {
        let all = [&d.name, &d.file, &d.about, &d.owner].into_iter().chain(&d.tags).chain(d.columns.keys()).chain(d.columns.values()).map(|s| s.to_lowercase()).collect::<Vec<_>>().join(" ");
        words.iter().all(|w| all.contains(w))
    }).collect();
    println!("{} of {} data sets{}.", hits.len(), c.dataset.len(), if words.is_empty() { "" } else { " fit" });
    hits.iter().for_each(|d| show(d));
    0
}

fn differences(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = old.iter().filter_map(|(k, v)| match new.get(k) { None => Some(format!("the column {k} is gone")), Some(n) if n != v => Some(format!("the column {k} was {v} and is {n}")), _ => None }).collect();
    out.extend(new.iter().filter(|(k, _)| !old.contains_key(*k)).map(|(k, v)| format!("the column {k} ({v}) is new")));
    out
}
