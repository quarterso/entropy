//! Pipelines: steps that wait for each other, in one text file that Git can follow. No server and no database: a run
//! is a folder with what each step said, and the next run knows the last.
//!
//! ```toml
//! name = "Flights of the day"
//! every = "day 06:30"          # or "15 min", "2 h", or left out: only by hand
//!
//! [[step]]
//! name = "fetch"
//! run = "python fetch.py"
//! retry = 2
//! limit = "10 min"
//!
//! [[step]]
//! name = "clean"
//! needs = ["fetch"]
//! sql = "select * from raw where amps > 0"
//! from = ["raw.csv"]
//! to = "clean.parquet"
//!
//! [[step]]
//! name = "no gaps"
//! needs = ["clean"]
//! check = "select count(*) = 0 from clean where rpm is null"
//! from = ["clean.parquet"]
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    #[serde(default)]
    pub needs: Vec<String>,
    /// A command, as it would be typed in this folder.
    #[serde(default)]
    pub run: String,
    /// A question whose answer is written to `to`.
    #[serde(default)]
    pub sql: String,
    /// A question that has to answer yes in its first cell.
    #[serde(default)]
    pub check: String,
    /// A file whose table has to hold to its checks, see `rules`.
    #[serde(default)]
    pub holds: String,
    /// Files that are tables in the question.
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub to: String,
    /// How often it is tried again.
    #[serde(default)]
    pub retry: u32,
    /// "10 min". Left out: an hour.
    #[serde(default)]
    pub limit: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub name: String,
    #[serde(default)]
    pub every: String,
    #[serde(rename = "step")]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed,
    /// One that it needs was not completed.
    Skipped,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub name: String,
    pub state: State,
    pub tries: u32,
    pub seconds: f64,
    /// The end of what it said.
    pub said: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// Seconds since 1970.
    pub began: u64,
    pub seconds: f64,
    pub ok: bool,
    pub steps: Vec<Record>,
}

/// "90 s", "15 min", "2 h" in seconds.
pub fn span(s: &str) -> Option<u64> {
    let s = s.trim();
    let at = s.find(|c: char| !c.is_ascii_digit())?;
    let n: u64 = s[..at].parse().ok().filter(|n| *n > 0)?;
    Some(n * match s[at..].trim() { "s" => 1, "min" | "m" => 60, "h" => 3600, "day" | "days" | "d" => 86_400, _ => return None })
}

/// When it runs next: seconds since 1970, from a moment and the minutes that the local clock is ahead.
pub fn next(every: &str, last: Option<u64>, now: u64, ahead: i64) -> Option<u64> {
    if let Some(t) = every.trim().strip_prefix("day ") {
        let (h, m) = t.trim().split_once(':')?;
        let (h, m): (i64, i64) = (h.parse().ok().filter(|h| (0..24).contains(h))?, m.parse().ok().filter(|m| (0..60).contains(m))?);
        let local = now as i64 + ahead * 60;
        let today = local - local.rem_euclid(86_400) + h * 3600 + m * 60;
        return Some((if today > local { today } else { today + 86_400 } - ahead * 60) as u64);
    }
    let s = span(every)?;
    Some(last.map_or(now, |l| (l + s).max(now)))
}

impl Flow {
    /// A flow file as it stands on disk: it has to end with a line end. A file that ends in the middle of a line may be cut in
    /// a number (`retry = 12` kept as `retry = 1`), and nothing can tell, so it is not run.
    pub fn read_text(text: &str) -> Result<Flow, String> {
        if !text.is_empty() && !text.ends_with('\n') {
            return Err("the file ends without a line end, so its last line may be cut. Add the line end if the file is whole".into());
        }
        Flow::read(text)
    }

    pub fn read(text: &str) -> Result<Flow, String> {
        let f: Flow = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            format!("{}{}", line.map_or(String::new(), |l| format!("line {l}: ")), e.message())
        })?;
        if !f.every.is_empty() && next(&f.every, None, 0, 0).is_none() {
            return Err(format!("every = \"{}\" is not recognized. Use \"15 min\", \"2 h\" or \"day 06:30\"", f.every));
        }
        for (i, s) in f.steps.iter().enumerate() {
            if f.steps[..i].iter().any(|o| o.name == s.name) {
                return Err(format!("two steps are named {}", s.name));
            }
            if [&s.run, &s.sql, &s.check, &s.holds].iter().filter(|x| !x.is_empty()).count() != 1 {
                return Err(format!("{} needs exactly one of run, sql, check and holds", s.name));
            }
            if !s.sql.is_empty() && s.to.is_empty() {
                return Err(format!("{} has no output file. Add \"to\"", s.name));
            }
            if !s.to.is_empty() && !stays(&s.to) {
                return Err(format!("{} writes to \"{}\". An output file lies in the folder of the pipeline and is named from there, like \"clean.csv\" or \"out/clean.csv\", with no \"..\" and no hidden folder", s.name, s.to));
            }
            if !s.limit.is_empty() && span(&s.limit).is_none() {
                return Err(format!("the limit of {} is not recognized: \"{}\"", s.name, s.limit));
            }
            if let Some(n) = s.needs.iter().find(|n| !f.steps.iter().any(|o| o.name == **n)) {
                return Err(format!("{} needs {n}, but there is no such step", s.name));
            }
        }
        f.order()?;
        Ok(f)
    }

    /// The steps in columns: each stands right of all that it needs.
    pub fn order(&self) -> Result<Vec<usize>, String> {
        let at = |n: &str| self.steps.iter().position(|s| s.name == n).unwrap_or(0);
        let mut col: Vec<Option<usize>> = vec![None; self.steps.len()];
        for _ in 0..=self.steps.len() {
            for i in 0..self.steps.len() {
                if col[i].is_none() && self.steps[i].needs.iter().all(|n| col[at(n)].is_some()) {
                    col[i] = Some(self.steps[i].needs.iter().filter_map(|n| col[at(n)]).map(|c| c + 1).max().unwrap_or(0));
                }
            }
        }
        match col.iter().position(Option::is_none) {
            Some(i) => Err(format!("{} depends on itself through other steps", self.steps[i].name)),
            None => Ok(col.into_iter().flatten().collect()),
        }
    }
}

/// Whether an output is named from the folder of the pipeline and stays in it, by its name alone: no whole path, no "..",
/// no drive, and nothing hidden, such as `.git` or `.zshrc`. The same on every system.
fn stays(to: &str) -> bool {
    let to = to.replace('\\', "/");
    !to.starts_with('/') && !to.ends_with('/') && !to.contains(':') && to.split('/').all(|p| p == "." || !p.trim_start().starts_with('.'))
}

/// The place of an output. A link in the folder can lead out of it although the name does not, so the disk is asked too.
fn output(dir: &Path, to: &str) -> Result<PathBuf, String> {
    let out = || format!("{to} is not in the folder of the pipeline. Nothing was written.");
    if !stays(to) {
        return Err(out());
    }
    let at = here(dir).join(to);
    let top = here(dir).canonicalize().map_err(|e| format!("{}: {e}", here(dir).display()))?;
    let real = at.ancestors().skip(1).find_map(|a| a.canonicalize().ok()).ok_or_else(out)?;
    if !real.starts_with(&top) || at.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(out());
    }
    Ok(at)
}

/// A file that a step reads. A network path or another drive is refused before the disk is asked: on Windows only looking
/// at one signs in there.
fn input(dir: &Path, f: &str) -> Result<PathBuf, String> {
    quarter_engine::reach::near(here(dir), f).ok_or_else(|| format!("{f} is on another computer or another drive. Copy it into the folder of the pipeline."))
}

/// What a dashboard, a report, a record or a book of questions names as a table. Somebody else may have written it, so a
/// server is only connected to when the person said yes to it before, and a file on another computer is not looked for.
/// `once`: the person said yes to all of it, for this run.
#[cfg(feature = "sql")]
pub(crate) fn named_in(dir: &Path, name: &str, once: bool) -> Result<PathBuf, String> {
    named_by(dir, name, once, &|to| Kept::mine().is_some_and(|k| k.connects(to)))
}

/// [`named_in`], with the answer about a server given, for tests.
#[cfg(feature = "sql")]
fn named_by(dir: &Path, name: &str, once: bool, connects: &dyn Fn(&str) -> bool) -> Result<PathBuf, String> {
    if !server(name) {
        return if once { Ok(dir.join(name)) } else { input(dir, name) };
    }
    let to = host(name)?;
    if once || connects(&to) {
        return Ok(name.into());
    }
    Err(format!("nothing was sent to {to}, because you have not said yes to that server before. It would learn that you ran this, and what is asked of it. If that is right, add --trust for this run only"))
}

/// What a run does to this person's things beyond its own files: what they are asked about before, once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leave {
    /// Outputs that are there already, and are written over.
    pub over: Vec<PathBuf>,
    /// Database servers that it connects to, as [`host`] gives them.
    pub servers: Vec<String>,
}

/// The server that an address leads to, with its port: "db.example:5432".
#[cfg(feature = "sql")]
fn host(address: &str) -> Result<String, String> {
    quarter_query::db::host_of(address)
}

/// Without the SQL engine nothing here connects to a server.
#[cfg(not(feature = "sql"))]
fn host(_: &str) -> Result<String, String> {
    Err("there is no SQL engine here".into())
}

impl Leave {
    /// All that this pipeline would do now. It goes to [`run_with`] once what is [`Leave::open`] was answered.
    pub fn all(f: &Flow, file: &Path) -> Leave {
        let dir = file.parent().unwrap_or(Path::new(""));
        let mut over: Vec<PathBuf> = f.steps.iter().filter(|s| !s.sql.is_empty()).filter_map(|s| output(dir, &s.to).ok()).filter(|p| p.symlink_metadata().is_ok()).collect();
        over.sort();
        over.dedup();
        let mut servers: Vec<String> = f.steps.iter().flat_map(|s| &s.from).filter(|a| server(a)).filter_map(|a| host(a).ok()).collect();
        servers.sort();
        servers.dedup();
        Leave { over, servers }
    }

    /// The part that nobody said yes to yet.
    pub fn open(&self, file: &Path, kept: Option<&Kept>) -> Leave {
        Leave {
            over: self.over.iter().filter(|p| !kept.is_some_and(|k| k.made(p, file))).cloned().collect(),
            servers: self.servers.iter().filter(|s| !kept.is_some_and(|k| k.connects(s))).cloned().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.over.is_empty() && self.servers.is_empty()
    }

    /// The question, or the reason why nothing was run.
    pub fn words(&self) -> String {
        let mut all = vec![];
        if !self.servers.is_empty() {
            all.push(format!("It connects to {}, and you have not said yes to that before. A server learns that you ran this, and what the pipeline asks it.", self.servers.join(", ")));
        }
        if !self.over.is_empty() {
            let names: Vec<String> = self.over.iter().map(|p| p.display().to_string()).collect();
            all.push(format!("It writes over {}, which {} there already and not made by this pipeline.", names.join(", "), if names.len() == 1 { "is" } else { "are" }));
        }
        all.join(" ")
    }
}

/// What this person's own settings know of pipelines: which files each one made, and the servers that the person let one
/// connect to. Never kept beside the pipeline, where
/// whoever sent the folder could have written it.
#[derive(Debug, Clone)]
pub struct Kept {
    file: PathBuf,
}

impl Kept {
    /// Nothing when the settings folder is not known.
    pub fn mine() -> Option<Kept> {
        Some(Kept { file: quarter_engine::git::settings_dir()?.join("entropy-pipelines.json") })
    }

    /// Kept in another file. For tests.
    pub fn at(file: &Path) -> Kept {
        Kept { file: file.into() }
    }

    fn all(&self) -> Result<serde_json::Map<String, serde_json::Value>, String> {
        match quarter_report::read_file(&self.file, crate::LARGEST_FILE) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(format!("{}: {e}", self.file.display())),
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", self.file.display())),
        }
    }

    fn write(&self, all: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", self.file.display());
        if let Some(d) = self.file.parent() {
            fs::create_dir_all(d).map_err(failed)?;
        }
        quarter_link::whole(&self.file, format!("{:#}\n", serde_json::Value::Object(all))).map_err(failed)
    }

    /// Whether this pipeline made the file that is there.
    pub fn made(&self, out: &Path, flow: &Path) -> bool {
        let (Some(out), Some(flow)) = (real(out), real(flow)) else { return false };
        self.all().is_ok_and(|a| a.get("made").and_then(|m| m.get(&out)).and_then(|f| f.as_str()) == Some(flow.as_str()))
    }

    /// Whether the person said yes to this server before, for any pipeline.
    pub fn connects(&self, host: &str) -> bool {
        self.all().is_ok_and(|a| a.get("servers").and_then(|s| s.as_array()).is_some_and(|s| s.iter().any(|x| x.as_str() == Some(host))))
    }

    /// Keeps the yes to these servers.
    pub fn allow(&self, hosts: &[String]) -> Result<(), String> {
        let mut all = self.all()?;
        let mut servers = all.get("servers").and_then(|s| s.as_array()).cloned().unwrap_or_default();
        for h in hosts.iter().filter(|h| !self.connects(h)) {
            servers.push(h.as_str().into());
        }
        all.insert("servers".into(), servers.into());
        self.write(all)
    }

    /// Notes what a run has written, so that the next one may write over it. A file that is gone is forgotten: what comes
    /// in its place is somebody else's.
    pub fn note(&self, flow: &Path, f: &Flow, r: &Run) -> Result<(), String> {
        let dir = flow.parent().unwrap_or(Path::new(""));
        let done = f.steps.iter().filter(|s| !s.sql.is_empty() && r.steps.iter().any(|x| x.name == s.name && x.state == State::Done));
        let new: Vec<String> = done.filter_map(|s| real(&output(dir, &s.to).ok()?)).collect();
        let Some(flow) = real(flow).filter(|_| !new.is_empty()) else { return Ok(()) };
        let mut all = self.all()?;
        let mut made = all.get("made").and_then(|m| m.as_object()).cloned().unwrap_or_default();
        made.retain(|out, _| Path::new(out).exists());
        made.extend(new.into_iter().map(|out| (out, flow.clone().into())));
        all.insert("made".into(), made.into());
        self.write(all)
    }
}

/// The whole path of a file, with the links in its folder followed.
fn real(p: &Path) -> Option<String> {
    let dir = here(p.parent()?).canonicalize().ok()?;
    dir.join(p.file_name()?).to_str().map(String::from)
}

/// The commands of a pipeline that may not run yet: nobody said yes to it. `text` is what stands in `file`, and `f` is read
/// from it. None when it has no command, or it is trusted, see [`trusted`].
pub fn needs_trust(f: &Flow, file: &Path, text: &str) -> Option<Vec<String>> {
    needs_trust_by(f, file.parent().unwrap_or(Path::new("")), &|_| trusted(file, text))
}

/// [`needs_trust`], with the answer about the folder given, for tests.
pub fn needs_trust_by(f: &Flow, dir: &Path, trusted: &dyn Fn(&Path) -> bool) -> Option<Vec<String>> {
    (!may_run_with(f, dir, trusted)).then(|| f.steps.iter().filter(|s| !s.run.is_empty()).map(|s| s.run.clone()).collect())
}

/// Asks a question for a step: the files that are tables, the question, and where the answer goes. Without a file it
/// gives the first cell, and in the lines after it what a person should know. With one, the number of rows, and in the lines after it what has to be known about them; the
/// file is written whole or not at all. The question ends when the last one says that it is over. The engine for it is
/// brought by whoever runs the flow, since it is large.
pub type Ask = Arc<dyn Fn(&[PathBuf], &str, Option<&Path>, &Over) -> Result<String, String> + Send + Sync>;
pub type Over = Arc<dyn Fn() -> bool + Send + Sync>;

/// The `Ask` of the command line and of the window: the SQL engine, with text tables whose numbers it would take for text
/// read as the window reads them.
#[cfg(feature = "sql")]
pub fn ask_files(files: &[PathBuf], q: &str, to: Option<&Path>, over: &Over) -> Result<String, String> {
    if let Some(to) = to {
        let lake = quarter_query::Lake::new()?.only_reads().until(over.clone());
        for f in files {
            let made = open_as_read(&lake, f, quarter_query::db::Named::ByFile)?;
            tell_marks(&lake, f, q, &made);
        }
        return crate::xlsx_out::answer(&lake, q, to).map(|(n, notes)| std::iter::once(n.to_string()).chain(notes).collect::<Vec<_>>().join("\n"));
    }
    // The blank cells are looked for once all tables are there.
    let holes = std::cell::RefCell::new(Vec::<String>::new());
    let tables = std::cell::RefCell::new(Vec::<(String, String)>::new());
    let said = quarter_query::once_by(files, q, None, over, |l, f| {
        let made = open_as_read(l, f, quarter_query::db::Named::ByFile)?;
        let at = f.to_string_lossy();
        let shown = if quarter_query::db::is_server(&at) { quarter_query::db::without_password(&at) } else { f.file_name().unwrap_or_default().to_string_lossy().into_owned() };
        tables.borrow_mut().extend(made.into_iter().map(|t| (shown.clone(), t.name)));
        if files.last().is_some_and(|x| x.as_path() == f) {
            // `one` has asked the text tables this already.
            if let Some(why) = tables.borrow().iter().find_map(|(file, t)| Some(format!("Not checked. {file}: {}.", unjudged_in(l, t, q)?))) {
                return Err(why);
            }
            *holes.borrow_mut() = crate::blanks::blanks(l, q);
        }
        Ok(())
    })?;
    let holes = holes.into_inner();
    if !holes.is_empty() && matches!(said.lines().next().map(str::trim), Some("true" | "yes")) {
        return Err(format!("Not checked: {}.", holes.join(".\n")));
    }
    Ok(said)
}

/// Reads the cells of a text table for what the engine loses without a word where it takes a column for numbers. A column with
/// 00123 in it is text from then on, so that it is not the same as 123. 007.250 is a number that was written with a fixed width. One with 3.301 in a file without commas between its
/// cells, where nothing shows that the point is the decimal sign, is not trusted: it may be 3301. A line at a time, so a large
/// file is not held.
#[cfg(feature = "sql")]
/// Where a cell is a mark such as null or a dash, that is told of the table, see [`crate::xlsx_out::MARKED`].
pub fn keep_codes(l: &quarter_query::Lake, t: quarter_query::Table, f: &Path) -> Result<quarter_query::Table, String> {
    let (t, marked) = codes_of(l, t, f)?;
    if marked {
        l.tell(&t.name, crate::xlsx_out::MARKED.into());
    }
    Ok(t)
}

/// For a table that only the engine reads, such as one that is too large to be held twice. A row of units under the names is a row of data
/// to it, so no question over the table is answered. `s` is what the window's reader read.
#[cfg(feature = "sql")]
pub fn doubt_units(l: &quarter_query::Lake, t: &quarter_query::Table, s: &crate::sheet::Sheet) {
    if let Some(line) = s.unit_line {
        l.doubt(&t.name, quarter_query::ANY, format!("line {line} of {} holds units, and the SQL engine reads it here as a row of data. It is counted as one, and columns of numbers under it are text. Take that line out of the file", t.name));
    }
}

/// For a table that the window's reader made: says beside each answer which line of it was taken as units and which columns are versions, and
/// puts those in one way of writing, see [`one_way`].
#[cfg(feature = "sql")]
pub fn say_read(l: &quarter_query::Lake, table: &str, s: &crate::sheet::Sheet) {
    if let Some(words) = s.how_read(table) {
        l.remark(table, "", words);
    }
    say_versions(l, table, &s.versions, &s.unsure_versions);
    if let Err(e) = one_way(l, table, &s.versions, &OF_A_TEXT_FILE) {
        l.doubt(table, quarter_query::ANY, format!("the versions in {table} could not be made text: {e}"));
    }
}

/// Says beside each answer that names such a column why it is text, or that it is numbers though its cells may be versions.
#[cfg(feature = "sql")]
fn say_versions(l: &quarter_query::Lake, table: &str, text: &[String], unsure: &[String]) {
    for name in text {
        l.remark(table, name, format!("{name} of {table} is text, since 1.10 there is not 1.1. A whole version such as 2.0 is written 2 here. Write a version in quotes, and try_cast({} as double) for its number", crate::offers::quoted(name)));
    }
    for name in unsure {
        l.remark(table, name, format!("{name} of {table} is read as numbers, so 1.10 and 1.1 are one. If they are versions, call the column rev or version in the file"));
    }
}

/// How the types begin that a column of versions can have in a text file.
#[cfg(feature = "sql")]
const OF_A_TEXT_FILE: [&str; 4] = ["Int", "UInt", "Float", "Utf8"];

/// Puts the versions of all tables in one way of writing, see [`quarter_query::Lake::alike`]. `text` are the columns of this table in which 1.10
/// is not 1.1, and `kinds` are the types of column that are taken.
#[cfg(feature = "sql")]
fn one_way(l: &quarter_query::Lake, table: &str, text: &[String], kinds: &[&str]) -> Result<quarter_query::Table, String> {
    let columns: Vec<(String, String)> = l.table(table)?.columns.into_iter().filter(|c| kinds.iter().any(|k| c.1.starts_with(*k))).filter_map(|(name, _)| {
        let (bare, unit) = crate::sheet::unit_apart(&name);
        Some((crate::lists::version_word(bare, unit)?.to_string(), name))
    }).collect();
    // The engine keeps a space or a mark of the file before a name, and the brackets behind it: "Rev (PCB)" is Rev to the window's reader.
    let is = |name: &String| { let bare = name.trim_start_matches('\u{feff}').trim(); text.iter().any(|t| t == name || t == bare || t == crate::sheet::unit_apart(bare).0) };
    let text: Vec<String> = columns.iter().map(|c| &c.1).filter(|n| is(n)).cloned().collect();
    l.alike(table, &columns, &text)?;
    l.table(table)
}

/// [`one_way`] for a table of JSON or Parquet. Its texts are written as those of the text files, so that "2.0" is found beside 2. Its numbers
/// stay numbers, and a question that holds them against a text says so.
#[cfg(feature = "sql")]
fn texts_one_way(l: &quarter_query::Lake, t: &quarter_query::Table) -> Result<quarter_query::Table, String> {
    one_way(l, &t.name, &[], &["Utf8", "LargeUtf8"])
}

/// [`keep_codes`] with nothing told: the second says whether any cell is a mark.
#[cfg(feature = "sql")]
fn codes_of(l: &quarter_query::Lake, t: quarter_query::Table, f: &Path) -> Result<(quarter_query::Table, bool), String> {
    codes_in(l, t, f, &mut std::io::BufReader::new(fs::File::open(f).map_err(|e| format!("{}: {e}", f.display()))?))
}

/// [`codes_of`], with where the cells are read from.
#[cfg(feature = "sql")]
fn codes_in(l: &quarter_query::Lake, t: quarter_query::Table, f: &Path, file: &mut dyn std::io::BufRead) -> Result<(quarter_query::Table, bool), String> {
    use crate::sheet::{Reading, Versions, clean, decimal, mark, nothing, padded, places, reading, split, unit_apart};
    let wide = t.columns.len();
    // Only a column with a decimal in it can hold versions.
    let mut versions: Vec<Option<Versions>> = t.columns.iter().map(|(name, kind)| { let (name, unit) = unit_apart(name); kind.starts_with("Float").then(|| Versions::of(name, unit)) }).collect();
    // For each column: whether a cell is a code such as 00123, how many cells show a comma and a point before their decimals, and the
    // first cell that can be read two ways.
    let mut seen: Vec<(bool, (usize, usize), Option<String>)> = vec![(false, (0, 0), None); wide];
    let (mut line, mut sign, mut marked) = (vec![], None, false);
    loop {
        line.clear();
        if file.read_until(b'\n', &mut line).map_err(|e| format!("{}: {e}", f.display()))? == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\n', '\r']);
        // The names, below what Entropy wrote on top. They show what stands between the cells, as they do to the engine.
        let Some(by) = sign else {
            if !text.starts_with("# entropy ") {
                sign = [b',', b';', b'\t', b'|'].into_iter().max_by_key(|b| text.bytes().filter(|c| c == b).count());
            }
            continue;
        };
        let mut cells = vec![];
        split(text, by, &mut cells);
        if cells.len() != wide {
            continue;
        }
        for ((cell, s), v) in cells.iter().zip(&mut seen).zip(&mut versions) {
            let cell = clean(cell);
            marked |= mark(cell) != 0;
            if nothing(cell) || !cell.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',')) {
                continue;
            }
            let read = reading(cell);
            if let Some(v) = v {
                let (x, dec) = match &read {
                    Reading::No => continue,
                    Reading::Plain(x) => (*x, '.'),
                    Reading::Settled(x, dec) | Reading::Unsure(dec, _, x) => (*x, *dec),
                };
                v.add(x, places(cell, dec));
            }
            match read {
                Reading::No => continue,
                Reading::Settled(_, ',') => s.1.0 += 1,
                Reading::Settled(..) => s.1.1 += 1,
                Reading::Unsure('.', ..) if s.2.is_none() => s.2 = Some(cell.to_string()),
                _ => {}
            }
            s.0 |= padded(cell);
        }
    }
    let Some(by) = sign else { return Ok((t, marked)) };
    let number = |kind: &str| kind.starts_with("Int") || kind.starts_with("UInt") || kind.starts_with("Float");
    let all = seen.iter().fold((0, 0), |a, s| (a.0 + s.1.0, a.1 + s.1.1));
    let mut codes = vec![];
    for ((name, _), s) in t.columns.iter().zip(&seen).filter(|(c, _)| number(&c.1)) {
        if s.0 {
            codes.push(name.clone());
        }
        if let Some(cell) = &s.2 && !matches!(decimal(s.1, all, by, '.'), Some(('.', _))) {
            l.doubt(&t.name, name, format!("{name} holds cells such as {cell}, and nothing in the file settles whether the point groups the digits or is the decimal sign. It is read here as the decimal sign"));
        }
    }
    let of = |is: &dyn Fn(&Versions) -> bool| t.columns.iter().zip(&versions).filter(|(_, v)| v.as_ref().is_some_and(is)).map(|(c, _)| c.0.clone()).collect::<Vec<String>>();
    let own = of(&|v| v.text());
    say_versions(l, &t.name, &own, &of(&|v| v.unsure()));
    let more: Vec<String> = own.iter().filter(|n| !codes.contains(*n)).cloned().collect();
    codes.extend(more);
    let t = if codes.is_empty() { t } else { l.keep_text(&t.name, f, &codes)? };
    let t = one_way(l, &t.name, &own, &OF_A_TEXT_FILE)?;
    Ok((t, marked))
}

/// Makes a table of a file. The engine reads "100,5", "-" and "OVL" as text, and then compares a column letter by letter:
/// 100,5 was not more than 40. Where the window's reader reads the whole table as numbers, its reading is the table.
/// Where it cannot, a question that names such a column is not trusted. `named` says who wrote the name of the file. Gives the tables
/// that no other reader here looks at, so that [`stand`] says nothing of their units: [`unjudged_in`] does.
#[cfg(feature = "sql")]
pub(crate) fn open_as_read(l: &quarter_query::Lake, f: &Path, named: quarter_query::db::Named) -> Result<Vec<quarter_query::Table>, String> {
    let made = l.open_named(f.to_str().ok_or("its path has letters that cannot be used here")?, named)?;
    // Whatever its ending, a text table has part numbers and decimal commas that need care.
    if !is_text(f) {
        // The types of a database can change while it is read, so its tables stay as they are.
        if quarter_query::db::is_server(&f.to_string_lossy()) || quarter_query::db::is_sqlite(f) {
            return Ok(made);
        }
        return made.iter().map(|t| texts_one_way(l, t)).collect();
    }
    let Ok([t]) = <[quarter_query::Table; 1]>::try_from(made) else { return Ok(vec![]) };
    let was = t.columns.clone();
    let (t, marked) = codes_of(l, t, f)?;
    if with_care(l, f, &was, &t, || quarter_report::read_file(f, crate::LARGEST_FILE).map_err(|e| e.to_string()))?.unwrap_or(marked) {
        l.tell(&t.name, crate::xlsx_out::MARKED.into());
    }
    Ok(if f.metadata().is_ok_and(|m| m.len() > crate::LARGEST_FILE) { vec![t] } else { vec![] })
}

/// [`open_as_read`] for a text table, or a file of [`json_lines`], that is these bytes to the engine from now on, whatever is written
/// to the file.
#[cfg(feature = "sql")]
pub(crate) fn open_held(l: &quarter_query::Lake, f: &Path, bytes: &[u8]) -> Result<Vec<quarter_query::Table>, String> {
    l.hold(f, bytes.to_vec())?;
    let t = l.add(f)?;
    if json_lines(f) {
        return Ok(vec![texts_one_way(l, &t)?]);
    }
    let was = t.columns.clone();
    let (t, marked) = codes_in(l, t, f, &mut &*bytes)?;
    if with_care(l, f, &was, &t, || Ok(bytes.to_vec()))?.unwrap_or(marked) {
        l.tell(&t.name, crate::xlsx_out::MARKED.into());
    }
    Ok(vec![])
}

/// Looks for a mark such as NaN, null or a dash in tables that only the engine reads (Parquet, JSON, SQLite), before the answer to `q` is
/// written to a file: that is then told of the table, see [`crate::xlsx_out::MARKED`]. `made` are the tables of `f`. A text file has told it when it was
/// opened. The tables of a server are not looked through, since all of their rows would have to come here.
#[cfg(feature = "sql")]
pub fn tell_marks(l: &quarter_query::Lake, f: &Path, q: &str, made: &[quarter_query::Table]) {
    if is_text(f) || quarter_query::db::is_server(&f.to_string_lossy()) {
        return;
    }
    let q = q.to_lowercase();
    for t in made.iter().filter(|t| q.contains(&t.name.to_lowercase())) {
        let any: Vec<String> = t.columns.iter().filter_map(|(name, kind)| {
            let c = format!("\"{}\"", name.replace('"', "\"\""));
            match kind.as_str() {
                "Float32" | "Float64" => Some(format!("isnan({c})")),
                // Also a column of categories, as pandas writes it to Parquet: a dictionary of texts.
                k if k.starts_with("Utf8") || k == "LargeUtf8" || k.starts_with("Dictionary(") && k.contains("Utf8") => {
                    let t = format!("trim(cast({c} as varchar))");
                    Some(format!("{t} in ('-', '--', 'NA', 'null', 'NULL', 'None') or lower({t}) = 'nan'"))
                }
                _ => None,
            }
        }).collect();
        if any.is_empty() {
            continue;
        }
        // One that cannot be looked through may have one.
        if l.ask(&format!("select 1 as x from {} where {} limit 1", crate::offers::quoted(&t.name), any.join(" or ")), 1).map_or(true, |a| a.rows > 0) {
            l.tell(&t.name, crate::xlsx_out::MARKED.into());
        }
    }
}

/// The second part of [`open_as_read`]: `was` are the columns as the engine took them, and `t` is the table with its codes as text.
/// Says whether a cell of the table is a mark such as null or a dash, or is no number in a column of numbers. None where that was not seen.
#[cfg(feature = "sql")]
fn with_care(l: &quarter_query::Lake, f: &Path, was: &[(String, String)], t: &quarter_query::Table, bytes: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<Option<bool>, String> {
    use crate::sheet::{Cells, Reading, nothing, reading};
    let text = |kind: &str| kind.starts_with("Utf8");
    // Numbers to the engine, and text here because of a code such as 00123: every cell of it was a number, and it is text on
    // purpose. Nothing is wrong with it. A question that compares it with a number is still doubted by the engine's side.
    let on_purpose = |name: &str| was.iter().any(|w| w.0 == name && !text(&w.1)) && t.columns.iter().any(|c| c.0 == name && text(&c.1));
    // A table of numbers and times is compared as such. Only one with a column of text is read a second time.
    if !t.columns.iter().any(|c| text(&c.1) && !on_purpose(&c.0)) {
        return Ok(None);
    }
    let read = bytes().and_then(|b| crate::lists::read_any(&f.file_name().unwrap_or_default().to_string_lossy(), &b));
    // "amps (mA)" of the engine is "amps" with a unit here.
    let same = |engine: &str, read: &str| { let engine = engine.trim_start_matches('\u{feff}').trim(); engine == read || engine.strip_prefix(read).is_some_and(|r| r.trim_start().starts_with(['(', '['])) };
    // A column of text that the window's reader has no column for (it took another line for the names, or could not read
    // the file) may hold numbers, and nothing tells.
    let unknown = |name: &str| format!("{name} is read here as text, and it could not be checked whether it holds numbers, which would be compared letter by letter. Put the names in the first line of the file and a value in each cell of the first row");
    let Ok(s) = read else {
        t.columns.iter().filter(|c| text(&c.1) && !on_purpose(&c.0)).for_each(|(name, _)| l.doubt(&t.name, name, unknown(name)));
        return Ok(None);
    };
    // Rows that this reader did not read can have one too.
    let marked = if s.holds_marks() { Some(true) } else if s.skipped > 0 || s.cut || !s.damage.is_empty() { None } else { Some(false) };
    // What is said of a question that names this column, where the engine has it as text and it may hold numbers.
    let why = |name: &str, odd: usize, one: Option<String>| {
        let why = if odd > 0 {
            format!("{odd} of its cells {} no number{}. Correct {} in the file", if odd == 1 { "is" } else { "are" }, one.map_or(String::new(), |x| format!(", such as \"{x}\"")), if odd == 1 { "it" } else { "them" })
        } else {
            "Write its numbers with a decimal point, and take out what is not a number".into()
        };
        format!("{name} holds numbers and is read here as text, so it would be compared letter by letter. {why}")
    };
    let suspect = |name: &str, c: &crate::sheet::Column| match &c.cells {
        // Also a column in which no cell could be read, as when every comma can be taken two ways.
        Cells::Numbers(v) if !c.dates && (c.odd > 0 || v.iter().any(|x| x.is_finite())) => {
            let one = s.kept.get(&c.name).and_then(|k| k.iter().filter(|x| !matches!(reading(x.1), Reading::Plain(_))).min_by_key(|x| x.0)).map(|x| x.1.clone());
            Some(why(name, c.odd, one))
        }
        // A short column with one "OVL" is words to the reader, and half of it is numbers.
        Cells::Words { rows, words } => {
            let cells = move || rows.iter().map(move |w| words[*w as usize].as_str()).filter(|w| !nothing(w));
            let odd = cells().filter(|w| reading(w) == Reading::No).count();
            (odd > 0 && odd * 2 <= cells().count()).then(|| why(name, odd, cells().find(|w| reading(w) == Reading::No).map(String::from)))
        }
        Cells::Numbers(_) => None,
    };
    let suspects: Vec<(&str, String)> = t.columns.iter().filter(|c| text(&c.1) && !on_purpose(&c.0)).filter_map(|(name, _)| match s.columns.iter().find(|c| same(name, &c.name)) {
        Some(c) => Some((name.as_str(), suspect(name, c)?)),
        None => Some((name.as_str(), unknown(name))),
    }).collect();
    let units = s.unit_line.is_some();
    if suspects.is_empty() && !units {
        return Ok(marked);
    }
    // The whole table from one reader, and only where nothing of it is lost on the way. A comma at the end of each line makes a column
    // without a name and with nothing in it, which the other reader leaves out.
    let sound = s.skipped == 0 && !s.cut && s.damage.is_empty() && s.renamed.is_empty();
    let ended = units && t.columns.len() == s.columns.len() + 1 && t.columns.last().is_some_and(|c| c.0.trim().is_empty());
    let alike = sound && (ended || s.columns.len() == t.columns.len()) && t.columns.iter().zip(&s.columns).all(|((name, _), c)| same(name, &c.name));
    let whole = alike && t.columns.iter().zip(&s.columns).all(|((_, kind), c)| c.odd == 0 && (c.numbers().is_some() || text(kind)))
        // A column of words with a number in it ("12,5" and "-OVL") is still text in that table.
        && suspects.iter().all(|x| s.columns.iter().any(|c| same(x.0, &c.name) && c.numbers().is_some()));
    // A row of units under the names made text of every column, and is no row. So the table is that of the other reader also where a column of
    // it holds something that is no number: that column alone stays text, as the file has it, and is doubted. And also where the engine took a
    // title above the names for them: then the names are those of the other reader, too.
    if whole || units && sound && !s.columns.iter().any(|c| c.dates && c.odd > 0) {
        let names: Vec<String> = if alike { t.columns.iter().map(|c| c.0.clone()).take(s.columns.len()).collect() } else { s.columns.iter().map(|c| c.name.clone()).collect() };
        let mut columns = s.query_columns();
        for ((c, read), name) in columns.iter_mut().zip(&s.columns).zip(&names) {
            c.name.clone_from(name);
            // What was made text above for its codes stays text. Versions are for `say_read`.
            if read.odd > 0 || on_purpose(name) && read.numbers().is_some() && crate::lists::version_word(name, "").is_none() {
                (c.kind, c.cells) = ("Utf8".into(), quarter_query::Cells::Words((0..s.rows).map(|row| s.written(read, row)).collect()));
            }
        }
        let times: Vec<(usize, f64)> = s.columns.iter().enumerate().filter(|x| x.1.dates).filter_map(|(i, c)| Some((i, s.starts.iter().find(|x| x.0 == c.name)?.1))).collect();
        l.remove(&t.name);
        let made = l.add_timed(f, &columns, &times)?;
        for (c, name) in s.columns.iter().zip(&names) {
            // "1,250" is one and a quarter or twelve hundred and fifty, and no cell told which: the numbers are not trusted.
            if let Some((_, note)) = s.doubts.iter().find(|d| same(name, d.0)) {
                l.doubt(&made.name, name, note.clone());
            }
            if c.odd > 0 || c.numbers().is_none() {
                suspect(name, c).into_iter().for_each(|words| l.doubt(&made.name, name, words));
            }
        }
        say_read(l, &made.name, &s);
        return Ok(marked);
    }
    suspects.into_iter().for_each(|(name, words)| l.doubt(&t.name, name, words));
    doubt_units(l, t, &s);
    Ok(marked)
}

/// Whether the person said yes to this pipeline or notebook. In a Git repository that is the yes to the project, which all
/// Quarter apps share. Without one it is for this file with this text: another file that lands beside it asks, and so does
/// this one once it changed.
pub fn trusted(file: &Path, text: &str) -> bool {
    quarter_engine::git::Answers::mine().is_some_and(|a| a.answer_file(file, text.as_bytes()) == Some(true))
}

/// Whether this pipeline may run in its folder. A `run` step is a program that the file brings, so it needs the person's
/// yes, see [`trusted`]. One that only asks and checks tables starts nothing.
pub fn may_run(f: &Flow, file: &Path, text: &str) -> bool {
    needs_trust(f, file, text).is_none()
}

/// The same, with the answer to "may this folder run its own programs?" given.
pub fn may_run_with(f: &Flow, dir: &Path, trusted: &dyn Fn(&Path) -> bool) -> bool {
    f.steps.iter().all(|s| s.run.is_empty()) || trusted(here(dir))
}

/// The folder of a file that was named without one is "", which is the current folder.
fn here(dir: &Path) -> &Path {
    if dir.as_os_str().is_empty() { Path::new(".") } else { dir }
}

/// Keeps the person's yes to this file, see [`trusted`]. False when it lies in home, Downloads, Desktop or the temporary
/// folder: there no yes is kept, and it holds for this one time.
pub fn trust(file: &Path, text: &str) -> Result<bool, String> {
    quarter_engine::git::Answers::mine().ok_or("Your settings folder is not known, so trust cannot be kept. Nothing was run.")?.trust_file(file, text.as_bytes())
}

/// What a yes to this file is a yes to, for the question.
pub fn trust_words(file: &Path) -> String {
    let dir = here(file.parent().unwrap_or(Path::new("")));
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    match quarter_engine::git::Answers::project(dir).filter(|p| p.join(".git").exists() && !quarter_engine::git::never_kept(p)) {
        Some(p) => format!("Your yes is for the whole project in {}: its pipelines, notebooks, Git hooks and builds, in all Quarter apps.", quarter_report::place::plain(p).display()),
        None if quarter_engine::git::never_kept(dir) => format!("Your yes is for this one time, since anything can land in {}. In a folder of its own you are asked once.", dir.display()),
        None => format!("Your yes is for {name} as it is now. When it changes you are asked again. In a Git repository you are asked once."),
    }
}

/// What is kept of what a command says.
const KEPT: usize = 20_000;

fn command(line: &str, dir: &Path, limit: Duration, stop: &AtomicBool) -> Result<String, String> {
    #[cfg(windows)]
    let mut c = {
        // As it is written: cmd does not know the quotes that a list of arguments would put in.
        let mut c = Command::new("cmd");
        std::os::windows::process::CommandExt::raw_arg(&mut c, format!("/D /S /C \"{line}\""));
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = Command::new("sh");
        c.args(["-c", line]);
        c
    };
    c.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    // Its own group on Unix, so that stopping it stops what it began.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let said = Arc::new(Mutex::new(Vec::<u8>::new()));
    let pipes: Vec<Box<dyn Read + Send>> = vec![Box::new(child.stdout.take().ok_or("no output")?), Box::new(child.stderr.take().ok_or("no output")?)];
    let readers: Vec<_> = pipes.into_iter().map(|mut p| {
        let said = said.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 8192];
            while let Ok(n) = p.read(&mut b) {
                if n == 0 { break }
                if let Ok(mut s) = said.lock() {
                    s.extend_from_slice(&b[..n]);
                    let over = s.len().saturating_sub(KEPT);
                    s.drain(..over);
                }
            }
        })
    }).collect();
    let began = Instant::now();
    let end = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break if s.success() { Ok(()) } else { Err(s.code().map_or("Ended by a signal.".into(), |c| format!("Failed with exit code {c}."))) },
            None if stop.load(Ordering::Relaxed) || began.elapsed() > limit => {
                #[cfg(unix)]
                let _ = Command::new("kill").args(["-KILL", &format!("-{}", child.id())]).status();
                #[cfg(windows)]
                let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
                let _ = child.kill();
                let _ = child.wait();
                break Err(if stop.load(Ordering::Relaxed) { "Stopped by the user.".into() } else { format!("Stopped after the time limit of {} s.", limit.as_secs()) });
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    // A program that the step left running holds the pipes for as long as it lives. What was said until now is enough.
    let left = Instant::now();
    while readers.iter().any(|r| !r.is_finished()) && left.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let text = said.lock().map(|s| String::from_utf8_lossy(&s).into_owned()).unwrap_or_default();
    match end {
        Ok(()) => Ok(text),
        Err(e) => Err(format!("{}{}{e}", text.trim_end(), if text.trim().is_empty() { "" } else { "\n" })),
    }
}

/// What has to be known of a text table before a limit is judged on an answer over it: the engine that answers reads a cut table,
/// a table that Entropy changed and rows in different units without a word.
#[derive(Debug, Default)]
pub(crate) struct Stand {
    /// Why it was not read whole.
    pub gap: Option<String>,
    /// Why no limit is judged on it: Entropy left out or filled in rows.
    pub changed: Option<String>,
    /// The columns whose rows are in different units: the column, its column of units, and why no limit is judged on it.
    pub units: Vec<(String, String, String)>,
}

/// Whether a question names a table or a column: the name stands in it as a word of its own. In another place than behind `from` it
/// counts too, which is the careful side.
#[cfg_attr(not(feature = "sql"), allow(dead_code))]
pub(crate) fn names(sql: &str, name: &str) -> bool {
    let (sql, name) = (sql.to_lowercase(), name.to_lowercase());
    let part = |c: char| c.is_alphanumeric() || c == '_';
    !name.is_empty() && sql.match_indices(&name).any(|(at, _)| !sql[..at].ends_with(part) && !sql[at + name.len()..].starts_with(part))
}

/// [`names`] for a column. The name right behind `from` or `join`, or before a point, is that of a table: `iq` in "from iq" is not
/// the column Iq. Behind "is distinct from" stands a value.
fn names_column(sql: &str, name: &str) -> bool {
    let (sql, name) = (sql.to_lowercase(), name.to_lowercase());
    let part = |c: char| c.is_alphanumeric() || c == '_';
    !name.is_empty() && sql.match_indices(&name).any(|(at, _)| {
        let (before, after) = (&sql[..at], &sql[at + name.len()..]);
        let mut words = before.trim_end_matches('"').split_whitespace().rev();
        let (last, one_before) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let table = before.trim_end_matches('"').ends_with(char::is_whitespace) && (last == "join" || last == "from" && one_before != "distinct") || after.trim_start_matches('"').starts_with('.');
        !before.ends_with(part) && !after.starts_with(part) && !table
    })
}

/// What [`Stand::unjudged`] says for a text table, for a table that the engine alone reads: Parquet, JSON, a database. The names of the
/// columns tell which column of units is about which column, as in every other table, and the engine counts its words beside the
/// values. So nothing of a large file is read into text, and a question that names no such column costs nothing.
#[cfg(feature = "sql")]
pub(crate) fn unjudged_in(l: &quarter_query::Lake, table: &str, sql: &str) -> Option<String> {
    use crate::sheet::{Cells, Column, Sheet};
    // As a name with a quote in it stands in a question.
    let inside = |n: &str| n.replace('"', "\"\"");
    if !names(sql, &inside(table)) {
        return None;
    }
    let t = match l.table(table) {
        Ok(t) => t,
        Err(e) => return Some(format!("whether its columns are in one unit could not be asked: {e}")),
    };
    if !t.columns.iter().any(|c| crate::mixed::may_give_units(&c.0)) {
        return None;
    }
    let head = Sheet { columns: t.columns.iter().map(|(name, _)| Column { name: name.clone(), unit: String::new(), cells: Cells::Numbers(vec![]), odd: 0, dates: false }).collect(), ..Sheet::default() };
    let kind = |c: &Column| t.columns.iter().find(|x| x.0 == c.name).map_or("", |x| x.1.as_str());
    head.columns.iter().filter(|c| names_column(sql, &inside(&c.name))).find_map(|c| {
        let value = counts(&format!("\"{}\"", inside(&c.name)), kind(c))?;
        // The column of units that was asked last, and the first one that could not be asked.
        let (mut last, mut open) = ("", None);
        let mixed = head.mixed_by(c, |u| {
            last = u.name.as_str();
            // The number of a unit under test is no unit, as for the other readers.
            if !is_words(kind(u)) {
                return None;
            }
            match words_in(l, &inside(table), &inside(&u.name), &value) {
                Ok(words) => Some(words),
                Err(e) => {
                    open.get_or_insert((u.name.as_str(), format!("whether {} is in one unit could not be asked of the column {}: {e}", c.name, u.name)));
                    None
                }
            }
        });
        let (of, why) = match open {
            Some(x) => x,
            None => (last, mixed?),
        };
        (!names_column(sql, &inside(of))).then_some(why)
    })
}

/// Whether the engine keeps a column as words. Some writers of Parquet do not say that their bytes are text.
#[cfg(feature = "sql")]
fn is_words(kind: &str) -> bool {
    ["Utf8", "LargeUtf8", "Binary", "LargeBinary"].iter().any(|k| kind.starts_with(k)) || kind.starts_with("Dictionary(") && kind.contains("Utf8")
}

/// The rows in which a column has a number, in SQL. None for a column that holds none, such as a time. Text counts where it is a number,
/// also with a decimal comma: a question can make numbers of it.
#[cfg(feature = "sql")]
fn counts(column: &str, kind: &str) -> Option<String> {
    let whole = ["Int", "UInt", "Decimal"].iter().any(|k| kind.starts_with(k)) && !kind.starts_with("Interval");
    let number = if is_words(kind) { format!("try_cast(replace(cast({column} as varchar), ',', '.') as double)") } else { column.to_string() };
    // NaN is a number to the engine.
    let nan = if whole { String::new() } else { format!(" and not isnan({number})") };
    (whole || is_words(kind) || kind.starts_with("Float")).then(|| format!("{number} is not null{nan}"))
}

/// The words in a column of units in the rows that `rows` picks, and in how many of these each one stands, the most first.
#[cfg(feature = "sql")]
fn words_in(l: &quarter_query::Lake, table: &str, units: &str, rows: &str) -> Result<Vec<(String, usize)>, String> {
    use quarter_query::Cells;
    /// As many as `rules::read_table` takes rows.
    const MOST: usize = 5_000_000;
    let word = format!("cast(\"{units}\" as varchar)");
    let a = l.ask(&format!("select {word}, count(*) from \"{table}\" where {rows} group by {word}"), MOST)?;
    if a.more {
        return Err(format!("it has more than {MOST} different words"));
    }
    let [words, n] = a.columns.as_slice() else { return Err("the engine gave no answer".into()) };
    let (Cells::Words(words), Cells::Numbers(n)) = (&words.cells, &n.cells) else { return Err("the engine gave no words".into()) };
    let mut all: BTreeMap<&str, usize> = BTreeMap::new();
    for (w, n) in words.iter().zip(n) {
        *all.entry(w.trim()).or_default() += *n as usize;
    }
    let mut all: Vec<(String, usize)> = all.into_iter().map(|(w, n)| (w.to_string(), n)).collect();
    all.sort_by_key(|w| std::cmp::Reverse(w.1));
    Ok(all)
}

impl Stand {
    /// Why the answer to a question over this table is not held against a limit though the file is whole. A question that names the
    /// column of units too takes care of them itself.
    pub(crate) fn unjudged(&self, sql: &str) -> Option<String> {
        self.changed.clone().or_else(|| self.units.iter().find(|(c, of, _)| names_column(sql, c) && !names_column(sql, of)).map(|u| u.2.clone()))
    }
}

/// Whether the engine reads this file as one record of JSON on each line.
#[cfg(feature = "sql")]
pub(crate) fn json_lines(f: &Path) -> bool {
    f.extension().is_some_and(|e| e.eq_ignore_ascii_case("jsonl") || e.eq_ignore_ascii_case("ndjson"))
}

/// Whether the engine reads this file as lines of text with cells. It does so with every ending but these, so a `.out`, a `.tab` and a
/// `.psv` are such tables as well. A database and a workbook are known by their first bytes.
pub(crate) fn is_text(f: &Path) -> bool {
    let ext = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if matches!(ext.as_str(), "parquet" | "pq" | "json" | "jsonl" | "ndjson") || !f.is_file() {
        return false;
    }
    let mut head = vec![];
    let _ = fs::File::open(f).and_then(|f| f.take(16).read_to_end(&mut head));
    ![&b"SQLite format 3\0"[..], b"PK\x03\x04", b"\xd0\xcf\x11\xe0"].iter().any(|b| head.starts_with(b))
}

/// How a text table stands. Nothing is said of a whole one in one unit, nor of other kinds of files: see [`unjudged_in`] for these.
pub(crate) fn stand(f: &Path) -> Stand {
    if !is_text(f) {
        return Stand::default();
    }
    match quarter_report::read_file(f, crate::LARGEST_FILE) {
        Ok(bytes) => stand_of(f, &bytes),
        // Too large for this reader and not for the engine: its end is looked at all the same, and `unjudged_in` asks for its units.
        Err(_) => Stand { gap: open_end(f).then(|| may_be_cut(f)), changed: changed_by(&crate::tidy::notes_raw(f)), units: vec![] },
    }
}

pub(crate) fn may_be_cut(f: &Path) -> String {
    format!("{}: the file ends without a line end, so it may be cut. Add the line end if the file is whole.", f.file_name().unwrap_or_default().to_string_lossy())
}

/// Why no limit is judged on a table with these lines above it, in the words that every command says.
fn changed_by(notes: &[String]) -> Option<String> {
    let was: Vec<String> = notes.iter().filter(|l| l.starts_with(crate::tidy::CHANGED)).map(|l| crate::tidy::note_words(l)).collect();
    crate::sheet::Sheet { changed: (!was.is_empty()).then(|| was.join(" Then: ")), ..Default::default() }.changed_words()
}

/// [`stand`] for a text table with these bytes.
pub(crate) fn stand_of(f: &Path, bytes: &[u8]) -> Stand {
    let changed = changed_by(&crate::tidy::notes_in(bytes));
    let name = f.file_name().unwrap_or_default().to_string_lossy();
    match crate::lists::read_any(&name, bytes) {
        Ok(s) => {
            // Most tables have no column of units, and a wide one is not asked column by column for nothing.
            let some = s.columns.iter().any(|c| crate::mixed::may_give_units(&c.name));
            let units = s.columns.iter().filter(|_| some).filter_map(|c| {
                let why = s.mixed_units(c)?;
                let of = s.columns.iter().find(|u| why.contains(&format!("the column {} gives ", u.name))).map_or(String::new(), |u| u.name.clone());
                Some((c.name.clone(), of, why))
            }).collect();
            Stand { gap: s.gap_words(&[]).map(|why| format!("{name}: {why}.")), changed, units }
        }
        // No table to the reader, such as a header alone. Its last line may still be cut.
        Err(_) => Stand { gap: (!bytes.is_empty() && !quarter_report::ends_its_line(bytes)).then(|| may_be_cut(f)), changed, units: vec![] },
    }
}

/// Whether a file that is not read whole ends inside a line. False when that cannot be seen.
fn open_end(f: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let mut last = [0u8; 1];
    std::fs::File::open(f).and_then(|mut f| { f.seek(SeekFrom::End(-1))?; f.read_exact(&mut last) }).is_ok() && !matches!(last[0], b'\n' | b'\r')
}

/// The outputs of this run so far: one step may write over the output of another.
type Made = Arc<Mutex<Vec<PathBuf>>>;

fn one(s: &Step, dir: &Path, ask: &Ask, stop: &Arc<AtomicBool>, leave: &Leave, made: &Made) -> Result<String, String> {
    let limit = Duration::from_secs(span(&s.limit).unwrap_or(3600));
    if !s.run.is_empty() {
        return command(&s.run, dir, limit, stop);
    }
    if !s.holds.is_empty() {
        let crate::rules::Looked { findings: all, notes: said, parts, .. } = crate::rules::file_looked(&input(dir, &s.holds)?, crate::rules::read_words)?;
        // With a part column in the checks a part that is not checked stops it, as it gives `entropy check` no exit code 0.
        let lots: Vec<String> = parts.iter().map(|(_, p)| p.line()).collect();
        return if all.iter().all(|f| f.holds) && !parts.iter().any(|(_, p)| p.open()) {
            Ok(std::iter::once(format!("{}.", crate::rules::sum(&all))).chain(said).chain(lots).collect::<Vec<_>>().join(" "))
        } else {
            Err(std::iter::once(format!("{}:", crate::rules::sum(&all))).chain(Some(crate::rules::told(&all)).filter(|t| !t.is_empty())).chain(lots).collect::<Vec<_>>().join("\n"))
        };
    }
    let (began, halt) = (Instant::now(), stop.clone());
    let over: Over = Arc::new(move || halt.load(Ordering::Relaxed) || began.elapsed() > limit);
    // Why it ended, and not only that it did.
    let why = |e: String| if stop.load(Ordering::Relaxed) { "Stopped by the user.".into() } else if began.elapsed() > limit { format!("Stopped after the time limit of {} s.", limit.as_secs()) } else { e };
    // An address of a server stays as it is; everything else is a file beside the pipeline.
    let from: Vec<PathBuf> = s.from.iter().map(|f| if server(f) { Ok(f.into()) } else { input(dir, f) }).collect::<Result<_, _>>()?;
    // Asked again right before the line is opened: the address may be another one than the person was asked about.
    for a in s.from.iter().filter(|f| server(f)) {
        let to = host(a)?;
        if !leave.servers.contains(&to) {
            return Err(format!("Not connected to {to}: nobody said yes to it. Run the pipeline again to be asked."));
        }
    }
    if let Some(f) = from.iter().zip(&s.from).find(|(p, f)| !server(f) && !p.exists()).map(|x| x.0) {
        return Err(format!("{} does not exist.", f.display()));
    }
    // The engine reads a cut table without a word. Nothing is asked of it, as `holds` passes nothing on it.
    let stands: Vec<Stand> = from.iter().map(|f| stand(f)).collect();
    if let Some(why) = stands.iter().find_map(|t| t.gap.clone()) {
        return Err(why);
    }
    if s.sql.is_empty() {
        // Nor is a check passed on a table that Entropy changed, or on rows in different units.
        if let Some((f, why)) = from.iter().zip(&stands).find_map(|(f, t)| Some((f, t.unjudged(&s.check)?))) {
            return Err(format!("Not checked. {}: {why}.", f.file_name().unwrap_or_default().to_string_lossy()));
        }
        let said = ask(&from, &s.check, None, &over).map_err(why)?;
        let (first, notes) = said.split_once('\n').unwrap_or((&said, ""));
        let notes = if notes.trim().is_empty() { String::new() } else { format!("\n{}", notes.trim()) };
        return match first.trim() {
            // Yes or no, not a number: a count of 1 is one bad row as often as it is a yes.
            "true" | "yes" => Ok(format!("Passed.{notes}")),
            x => Err(format!("Failed. The query returned {}:\n{}{notes}", if x.is_empty() { "empty" } else { x }, s.check.trim())),
        };
    }
    let to = output(dir, &s.to)?;
    let ours = |m: &Made| m.lock().unwrap_or_else(|e| e.into_inner()).contains(&to);
    if to.symlink_metadata().is_ok() && !leave.over.contains(&to) && !ours(made) {
        return Err(format!("{} is there already, and this pipeline did not make it. It was not written over. Move it, or run the pipeline again to be asked.", s.to));
    }
    let said = ask(&from, &s.sql, Some(&to), &over).map_err(why)?;
    made.lock().unwrap_or_else(|e| e.into_inner()).push(to.clone());
    // What Entropy changed in a table stays said in the table that is made out of it.
    let lost = crate::tidy::carry(&from, &to)?;
    let said = match lost { Some(l) => format!("{said}\n{l}"), None => said };
    let (n, notes) = said.split_once('\n').unwrap_or((&said, ""));
    Ok(format!("{n} rows in {}{}{notes}", s.to, if notes.is_empty() { "" } else { "\n" }))
}

/// An address of a database server, which is the only kind of address that a step may name.
fn server(f: &str) -> bool {
    f.starts_with("postgres://") || f.starts_with("postgresql://")
}

/// Thousandths are enough for a person, and they are read back as they were written.
fn whole(s: f64) -> f64 {
    (s * 1000.).round() / 1000.
}

/// Runs a flow in its folder, with leave for nothing that has to be asked: a step that would write over a file or connect
/// to a server fails.
pub fn run(f: &Flow, dir: &Path, ask: &Ask, stop: &Arc<AtomicBool>, told: &mut dyn FnMut(&[Record])) -> Run {
    run_with(f, dir, ask, stop, &Leave::default(), told)
}

/// Runs a flow in its folder. What can run beside each other does. `told` hears of every change. `leave` is what the
/// person allowed.
pub fn run_with(f: &Flow, dir: &Path, ask: &Ask, stop: &Arc<AtomicBool>, leave: &Leave, told: &mut dyn FnMut(&[Record])) -> Run {
    let made = Made::default();
    let began = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let clock = Instant::now();
    let mut all: Vec<Record> = f.steps.iter().map(|s| Record { name: s.name.clone(), state: State::Waiting, tries: 0, seconds: 0., said: String::new() }).collect();
    let at = |n: &str| f.steps.iter().position(|s| s.name == n).unwrap_or(0);
    let (tx, rx) = mpsc::channel::<(usize, u32, f64, Result<String, String>)>();
    let most = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    loop {
        for i in 0..all.len() {
            if all[i].state != State::Waiting {
                continue;
            }
            let needs: Vec<State> = f.steps[i].needs.iter().map(|n| all[at(n)].state).collect();
            if stop.load(Ordering::Relaxed) {
                all[i].state = State::Stopped;
            } else if needs.iter().any(|s| matches!(s, State::Failed | State::Skipped | State::Stopped)) {
                all[i].state = State::Skipped;
                all[i].said = format!("Not run, because {} was not completed.", f.steps[i].needs.iter().zip(&needs).find(|x| *x.1 != State::Done).map_or("", |x| x.0));
            } else if needs.iter().all(|s| *s == State::Done) && all.iter().filter(|r| r.state == State::Running).count() < most {
                all[i].state = State::Running;
                let (s, dir, ask, stop, tx) = (f.steps[i].clone(), dir.to_path_buf(), ask.clone(), stop.clone(), tx.clone());
                let (leave, made) = (leave.clone(), made.clone());
                std::thread::spawn(move || {
                    let t = Instant::now();
                    let mut tries = 0;
                    let out = loop {
                        tries += 1;
                        let out = one(&s, &dir, &ask, &stop, &leave, &made);
                        if out.is_ok() || tries > s.retry || stop.load(Ordering::Relaxed) {
                            break out;
                        }
                        // A little longer each time: what is busy now may not be then.
                        let wait = Instant::now() + Duration::from_millis(250 * u64::from(tries.min(40)) * u64::from(tries.min(40)));
                        while Instant::now() < wait && !stop.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    };
                    let _ = tx.send((i, tries, t.elapsed().as_secs_f64(), out));
                });
            }
        }
        told(&all);
        if !all.iter().any(|r| r.state == State::Running) && !all.iter().any(|r| r.state == State::Waiting) {
            break;
        }
        let Ok((i, tries, seconds, out)) = rx.recv() else { break };
        let state = match &out { Ok(_) => State::Done, Err(_) if stop.load(Ordering::Relaxed) => State::Stopped, Err(_) => State::Failed };
        all[i] = Record { name: all[i].name.clone(), state, tries, seconds: whole(seconds), said: out.unwrap_or_else(|e| e) };
    }
    Run { began, seconds: whole(clock.elapsed().as_secs_f64()), ok: all.iter().all(|r| r.state == State::Done), steps: all }
}

/// Where the runs of a flow are kept: beside its file.
pub fn shelf(file: &Path) -> PathBuf {
    file.with_file_name(".entropy").join(file.file_stem().unwrap_or_default())
}

pub fn keep(file: &Path, r: &Run) -> Result<(), String> {
    let d = shelf(file);
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let text = serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?;
    let to = (0..).map(|n| d.join(if n == 0 { format!("{}.json", r.began) } else { format!("{}-{n}.json", r.began) })).find(|p| !p.exists()).ok_or("no free file name")?;
    fs::write(to, text).map_err(|e| e.to_string())
}

/// The last runs, the newest first.
pub fn history(file: &Path, most: usize) -> Vec<Run> {
    // "T.json" is the first run that began at T, "T-1.json" the second. As text "-" sorts before ".", so the order is that
    // of the numbers: the time, then the count.
    let order = |name: &str| { let stem = name.trim_end_matches(".json"); let (t, n) = stem.split_once('-').unwrap_or((stem, "0")); (t.parse::<u64>().unwrap_or(0), n.parse::<u64>().unwrap_or(0), name.to_string()) };
    let mut names: BTreeMap<(u64, u64, String), PathBuf> = fs::read_dir(shelf(file)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".json")).map(|n| (order(&n), shelf(file).join(&n))).collect();
    let mut out = vec![];
    while let Some((_, p)) = names.pop_last() {
        out.extend(quarter_report::read_file(p, crate::LARGEST_FILE).ok().and_then(|b| serde_json::from_slice(&b).ok()));
        if out.len() == most {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_sql() -> Ask {
        Arc::new(|_: &[PathBuf], q: &str, to: Option<&Path>, _: &Over| match to { Some(t) => fs::write(t, q).map(|()| "7".into()).map_err(|e| e.to_string()), None => Ok(q.into()) })
    }

    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entropy-flow-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// iq.csv is the table iq, and Iq is a column of it.
    #[test]
    fn a_table_with_the_name_of_a_column_is_not_the_column() {
        for q in ["select max(\"Iq\") from iq", "select iq.iq from iq", "select 1 from a join iq on a.iq = 2", "select count(*) from t where x is distinct from iq"] {
            assert!(names_column(q, "Iq"), "{q}");
        }
        for q in ["select count(*) = 3 from iq", "select count(board) from \"iq\"", "select iq.board from a join iq on a.b = iq.b", "select iqs from iq"] {
            assert!(names(q, "Iq") && !names_column(q, "Iq"), "{q}");
        }
        let d = folder("stand");
        fs::write(d.join("iq.csv"), "board,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n").unwrap();
        let s = stand(&d.join("iq.csv"));
        assert!(s.gap.is_none() && s.unjudged("select max(\"Iq\") from iq").is_some_and(|w| w.contains("Iq is not in one unit")));
        assert!(s.unjudged("select count(*) = 3 from iq").is_none() && s.unjudged("select max(\"Iq\") from iq where \"Iq_unit\" = 'uA'").is_none());
        // The same column of units under other names, and with one unit in it.
        for of in ["U.O.M.", "U O M", "Iq U.O.M.", "Unit of Measure"] {
            fs::write(d.join("iq.csv"), format!("board,Iq,{of}\n1,900,uA\n2,3.1,mA\n3,850,uA\n")).unwrap();
            let s = stand(&d.join("iq.csv"));
            assert!(s.unjudged("select max(\"Iq\") from iq").is_some_and(|w| w.contains("Iq is not in one unit")), "{of}: {:?}", s.units);
            assert!(s.unjudged(&format!("select max(\"Iq\") from iq where \"{of}\" = 'uA'")).is_none(), "{of}");
            fs::write(d.join("iq.csv"), format!("board,Iq,{of}\n1,900,uA\n2,1100,uA\n3,850,uA\n")).unwrap();
            assert!(stand(&d.join("iq.csv")).unjudged("select max(\"Iq\") from iq").is_none(), "{of}");
        }
        let _ = fs::remove_dir_all(d);
    }

    /// Records of JSON, whose names and words come to the engine as they are written.
    #[cfg(feature = "sql")]
    #[test]
    fn a_table_that_the_engine_alone_reads_is_asked_for_its_units() {
        let d = folder("engine-units");
        let l = quarter_query::Lake::new().unwrap();
        let asked = |name: &str, records: &[&str], q: &str| {
            let f = d.join(format!("{name}.jsonl"));
            fs::write(&f, records.join("\n") + "\n").unwrap();
            let made = open_as_read(&l, &f, quarter_query::db::Named::ByFile).unwrap();
            assert_eq!(made.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), [name]);
            unjudged_in(&l, name, q)
        };
        let two = [r#"{"Iq":900,"Iq_unit":"uA"}"#, r#"{"Iq":3.1,"Iq_unit":"mA"}"#, r#"{"Iq":850,"Iq_unit":"uA"}"#];
        let why = asked("own", &two, "select max(\"Iq\") from own").unwrap();
        assert!(why.contains("Iq is not in one unit: the column Iq_unit gives uA in 2 rows and mA in 1 row."), "{why}");
        assert_eq!(unjudged_in(&l, "own", "select count(*) from own"), None);
        assert_eq!(unjudged_in(&l, "own", "select max(\"Iq\") from own where \"Iq_unit\" = 'uA'"), None);
        assert_eq!(unjudged_in(&l, "own", "select max(\"Iq\") from other"), None);
        for (name, records, held) in [
            ("points", [r#"{"Iq":900,"U.O.M.":"uA"}"#, r#"{"Iq":3.1,"U.O.M.":"mA"}"#], true),
            // Numbers that are text, one of them with a decimal comma.
            ("text", [r#"{"Iq":"900","unit":"uA"}"#, r#"{"Iq":"3,1","unit":"mA"}"#], true),
            ("one", [r#"{"Iq":900,"unit":"uA"}"#, r#"{"Iq":850,"unit":"\u00b5A "}"#], false),
            ("parts", [r#"{"Iq":900,"unit":"SN1"}"#, r#"{"Iq":850,"unit":"SN2"}"#], false),
            ("numbers", [r#"{"Iq":900,"unit":1}"#, r#"{"Iq":850,"unit":2}"#], false),
            ("blank", [r#"{"Iq":900,"unit":"uA"}"#, r#"{"Iq":null,"unit":"mA"}"#], false),
            ("words", [r#"{"Iq":"good","unit":"uA"}"#, r#"{"Iq":"bad","unit":"mA"}"#], false),
        ] {
            let said = asked(name, &records, &format!("select max(\"Iq\") from {name}"));
            assert_eq!(said.as_deref().is_some_and(|w| w.contains("Iq is not in one unit")), held, "{name}: {said:?}");
            assert_eq!(said.is_some(), held, "{name}: {said:?}");
        }
        // The heading gives uA and every row mA.
        let said = asked("heading", &[r#"{"Iq (uA)":3.1,"unit":"mA"}"#, r#"{"Iq (uA)":2.9,"unit":"mA"}"#], "select max(\"Iq (uA)\") from heading");
        assert!(said.as_deref().is_some_and(|w| w.contains("mA in 2 rows, and the heading gives uA")), "{said:?}");
        let _ = fs::remove_dir_all(d);
    }

    /// The engine takes every ending that it does not know for text, so what is no text is named, and not what is.
    #[test]
    fn a_text_table_is_one_under_any_ending() {
        let d = folder("endings");
        for name in ["runs.csv", "runs.out", "runs.tab", "runs.psv", "runs.OUT"] {
            fs::write(d.join(name), "id,amps\n1,12\n2,5").unwrap();
            assert!(is_text(&d.join(name)) && stand(&d.join(name)).gap.is_some(), "{name}");
            fs::write(d.join(name), "id,amps\n1,12\n2,5\n").unwrap();
            let s = stand(&d.join(name));
            assert!(s.gap.is_none() && s.changed.is_none() && s.units.is_empty(), "{name}: {:?}", s.gap);
        }
        // None of these ends with a line end, and none of them is cut.
        for (name, bytes) in [("log.dat", &b"SQLite format 3\0 and more"[..]), ("a.json", b"[{\"v\":1}]"), ("a.jsonl", b"{\"v\":1}"), ("a.parquet", b"PAR1 PAR1"), ("a.xlsx", b"PK\x03\x04 and more")] {
            fs::write(d.join(name), bytes).unwrap();
            assert!(!is_text(&d.join(name)) && stand(&d.join(name)).gap.is_none(), "{name}");
        }
        assert!(!is_text(&d) && !is_text(&d.join("nothing.csv")));
        let _ = fs::remove_dir_all(d);
    }

    #[cfg(feature = "sql")]
    #[test]
    fn a_file_that_names_a_server_asks_before_it_is_connected_to() {
        let (d, far) = (Path::new("sent"), "postgres://u@far.example/d?sslmode=disable");
        let e = named_by(d, far, false, &|_| false).unwrap_err();
        assert!(e.contains("far.example:5432") && e.contains("--trust"), "{e}");
        assert_eq!(named_by(d, far, false, &|to| to == "far.example:5432"), Ok(far.into()), "a yes from before counts");
        assert!(named_by(d, far, false, &|to| to == "other.example:5432").is_err(), "a yes to another server does not");
        assert_eq!(named_by(d, far, true, &|_| false), Ok(far.into()));
        assert!(named_by(d, "//far.example/share/x.csv", false, &|_| true).is_err());
        assert_eq!(named_by(d, "x.csv", false, &|_| false), Ok(d.join("x.csv")));
    }

    #[test]
    fn mistakes_in_a_flow_are_said() {
        let bad = |s: &str| Flow::read(&format!("name = \"x\"\n{s}")).unwrap_err();
        assert!(bad("[[step]]\nname = \"a\"\nrun = \"x\"\nneeds = [\"b\"]\n").contains("no such step"));
        assert!(bad("[[step]]\nname = \"a\"\nrun = \"x\"\nneeds = [\"b\"]\n[[step]]\nname = \"b\"\nrun = \"x\"\nneeds = [\"a\"]").contains("depends on itself"));
        assert!(bad("[[step]]\nname = \"a\"").contains("exactly one"));
        assert!(bad("[[step]]\nname = \"a\"\nsql = \"select 1\"").contains("\"to\""));
        assert!(bad("every = \"now and then\"\n[[step]]\nname = \"a\"\nrun = \"x\"").contains("not recognized"));
        assert!(bad("[[step]]\nnme = \"a\"").starts_with("line "));
    }

    #[test]
    fn the_next_time_is_right() {
        assert_eq!((span("90 s"), span("15 min"), span("2h"), span("0 s"), span("x")), (Some(90), Some(900), Some(7200), None, None));
        assert_eq!(next("15 min", Some(1000), 1200, 0), Some(1900));
        assert_eq!(next("15 min", Some(1000), 5000, 0), Some(5000), "one that was missed runs once, and not for each time");
        // 06:30 in a place that is eight hours behind is 14:30 in Greenwich.
        assert_eq!(next("day 06:30", None, 0, -480), Some(14 * 3600 + 1800));
        assert_eq!(next("day 06:30", None, 15 * 3600, -480), Some(86_400 + 14 * 3600 + 1800));
        assert_eq!(next("day 25:00", None, 0, 0), None);
    }

    #[cfg(unix)]
    #[test]
    fn steps_wait_for_each_other_and_a_mistake_stops_only_what_needs_it() {
        let d = folder("run");
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"make\"\nrun = \"echo hello > a.txt; echo made\"\n[[step]]\nname = \"use\"\nneeds = [\"make\"]\nrun = \"cat a.txt\"\n[[step]]\nname = \"again\"\nretry = 2\nrun = \"echo x >> n; test $(wc -l < n) -ge 3\"\n[[step]]\nname = \"bad\"\nrun = \"echo oops >&2; exit 4\"\n[[step]]\nname = \"after\"\nneeds = [\"bad\", \"use\"]\nrun = \"echo never\"\n[[step]]\nname = \"ask\"\nneeds = [\"make\"]\nsql = \"select 1\"\nfrom = [\"a.txt\"]\nto = \"b.csv\"\n[[step]]\nname = \"holds\"\nneeds = [\"ask\"]\ncheck = \"true\"\n").unwrap();
        assert_eq!(f.order().unwrap(), [0, 1, 0, 0, 2, 1, 2]);
        let mut heard = 0;
        let r = run(&f, &d, &no_sql(), &Arc::default(), &mut |_| heard += 1);
        let of = |n: &str| r.steps.iter().find(|s| s.name == n).unwrap();
        assert_eq!((of("use").state, of("use").said.as_str()), (State::Done, "hello\n"));
        assert_eq!((of("again").state, of("again").tries), (State::Done, 3));
        assert_eq!(of("bad").state, State::Failed);
        assert!(of("bad").said.contains("oops") && of("bad").said.contains("exit code 4"));
        assert_eq!((of("after").state, of("after").said.as_str()), (State::Skipped, "Not run, because bad was not completed."));
        assert_eq!((of("ask").said.as_str(), of("holds").state), ("7 rows in b.csv", State::Done));
        assert!(!r.ok && heard > 3);
        let file = d.join("day.flow");
        // Two runs that began in the same second: the one kept last is the newest (test plan F1). The same run twice
        // could not show the order.
        let later = Run { ok: !r.ok, ..r.clone() };
        keep(&file, &r).unwrap();
        keep(&file, &later).unwrap();
        assert_eq!(history(&file, 10), [later, r]);
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_program_left_running_does_not_hold_the_step() {
        let d = folder("left");
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"server\"\nrun = \"sleep 20 & echo started\"\n").unwrap();
        let t = Instant::now();
        let r = run(&f, &d, &no_sql(), &Arc::default(), &mut |_| {});
        assert!(t.elapsed() < Duration::from_secs(8) && r.ok && r.steps[0].said == "started\n", "{r:?}");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn only_a_pipeline_with_a_command_needs_a_yes() {
        let d = Path::new("project");
        let command = Flow::read("name = \"x\"\n[[step]]\nname = \"a\"\nrun = \"true\"\n").unwrap();
        let question = Flow::read("name = \"x\"\n[[step]]\nname = \"a\"\ncheck = \"true\"\n").unwrap();
        assert!(!may_run_with(&command, d, &|_| false) && may_run_with(&command, d, &|p| p == d));
        assert!(may_run_with(&question, d, &|_| false));
    }

    fn writes(to: &str) -> String {
        format!("name = \"x\"\n[[step]]\nname = \"a\"\nsql = \"new\"\nto = '{to}'\n")
    }

    /// A pipeline of only questions is run without the question of trust, and wrote over any file of this person.
    #[test]
    fn an_output_stays_in_the_folder_of_the_pipeline() {
        for to in ["../../.zshrc", "../x.csv", "a/../../x.csv", "/etc/x.csv", r"\\host\share\x.csv", "//host/x.csv", "C:/x.csv", "C:x.csv", r"..\x.csv", ".zshrc", ".git/hooks/post-checkout", "a/.venv/x.csv", "a/"] {
            assert!(Flow::read(&writes(to)).is_err_and(|e| e.contains("in the folder of the pipeline")), "{to}");
        }
        for to in ["x.csv", "./x.csv", "out/x.csv", "a.b/x.y.parquet"] {
            assert!(Flow::read(&writes(to)).is_ok(), "{to}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_output_does_not_leave_the_folder_through_a_link() {
        let (d, away) = (folder("link"), folder("link-away"));
        fs::write(away.join("mine.csv"), "mine").unwrap();
        std::os::unix::fs::symlink(&away, d.join("out")).unwrap();
        std::os::unix::fs::symlink(away.join("mine.csv"), d.join("one.csv")).unwrap();
        std::os::unix::fs::symlink(away.join("not-there.csv"), d.join("two.csv")).unwrap();
        for to in ["out/new.csv", "out/mine.csv", "one.csv", "two.csv"] {
            let f = Flow::read(&writes(to)).unwrap();
            // Also with leave to write over it.
            let r = run_with(&f, &d, &no_sql(), &Arc::default(), &Leave { over: vec![d.join(to)], ..Leave::default() }, &mut |_| {});
            assert!(!r.ok && r.steps[0].said.contains("not in the folder"), "{to}: {r:?}");
        }
        assert_eq!(fs::read_dir(&away).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(away.join("mine.csv")).unwrap(), "mine");
        fs::remove_dir_all(d).unwrap();
        fs::remove_dir_all(away).unwrap();
    }

    #[test]
    fn a_file_that_the_pipeline_did_not_make_is_not_written_over_unasked() {
        let (d, me) = (folder("over"), folder("over-me"));
        let (file, x) = (d.join("p.flow"), d.join("x.csv"));
        fs::write(&file, writes("x.csv")).unwrap();
        fs::write(&x, "mine").unwrap();
        let (f, kept) = (Flow::read(&writes("x.csv")).unwrap(), Kept::at(&me.join("k/pipelines.json")));
        let go = |leave: &Leave| run_with(&f, &d, &no_sql(), &Arc::default(), leave, &mut |_| {});
        let r = go(&Leave::default());
        assert!(!r.ok && r.steps[0].said.contains("did not make it"), "{r:?}");
        assert_eq!(fs::read_to_string(&x).unwrap(), "mine");
        kept.note(&file, &f, &r).unwrap();
        // It is asked about, and with a yes it is written.
        let all = Leave::all(&f, &file);
        let open = all.open(&file, Some(&kept));
        assert_eq!(open.over, [x.clone()]);
        assert!(open.words().contains("x.csv"));
        assert_eq!(all.open(&file, None), all, "without settings everything is asked");
        let r = go(&all);
        assert!(r.ok && fs::read_to_string(&x).unwrap() == "new", "{r:?}");
        // From now on it is this pipeline's own, and no other one's.
        kept.note(&file, &f, &r).unwrap();
        assert!(Leave::all(&f, &file).open(&file, Some(&kept)).is_empty());
        fs::write(d.join("other.flow"), writes("x.csv")).unwrap();
        assert!(!Leave::all(&f, &d.join("other.flow")).open(&d.join("other.flow"), Some(&kept)).is_empty());
        // A record beside the pipeline, as a sender could write it, is not looked at.
        assert!(!d.join(".entropy").exists());
        // Gone, and then there is another file of that name.
        fs::remove_file(&x).unwrap();
        let two = Flow::read(&format!("{}[[step]]\nname = \"b\"\nneeds = [\"a\"]\nsql = \"again\"\nto = \"y.csv\"\n[[step]]\nname = \"c\"\nneeds = [\"b\"]\nsql = \"third\"\nto = \"y.csv\"\n", writes("y.csv"))).unwrap();
        let r = run(&two, &d, &no_sql(), &Arc::default(), &mut |_| {});
        assert!(r.ok && fs::read_to_string(d.join("y.csv")).unwrap() == "third", "a step may write over the output of another: {r:?}");
        kept.note(&file, &two, &r).unwrap();
        fs::write(&x, "mine again").unwrap();
        assert_eq!(Leave::all(&f, &file).open(&file, Some(&kept)).over, [x]);
        fs::remove_dir_all(d).unwrap();
        fs::remove_dir_all(me).unwrap();
    }

    /// A pipeline connected to any server that it named, and nobody was asked.
    #[cfg(feature = "sql")]
    #[test]
    fn a_server_is_asked_about_once_before_the_first_connection() {
        let me = folder("servers");
        let kept = Kept::at(&me.join("pipelines.json"));
        let file = me.join("p.flow");
        let flow = |host: &str| Flow::read(&format!("name = \"x\"\n[[step]]\nname = \"a\"\ncheck = \"true\"\nfrom = [\"postgres://u:secret@{host}/d?sslmode=disable\"]\n")).unwrap();
        // Counts how often a step came as far as the engine, which is what connects.
        let asked = Arc::new(Mutex::new(0));
        let ask: Ask = { let asked = asked.clone(); Arc::new(move |_: &[PathBuf], q: &str, _: Option<&Path>, _: &Over| { *asked.lock().unwrap() += 1; Ok(q.into()) }) };
        let f = flow("one.example");
        let r = run(&f, &me, &ask, &Arc::default(), &mut |_| {});
        assert!(!r.ok && r.steps[0].said.contains("one.example:5432") && !r.steps[0].said.contains("secret"), "{r:?}");
        assert_eq!(*asked.lock().unwrap(), 0, "it connected before anybody said yes");
        let all = Leave::all(&f, &file);
        let open = all.open(&file, Some(&kept));
        assert_eq!(open.servers, ["one.example:5432"]);
        assert!(open.words().contains("one.example:5432") && !open.words().contains("secret"), "{}", open.words());
        assert!(run_with(&f, &me, &ask, &Arc::default(), &all, &mut |_| {}).ok && *asked.lock().unwrap() == 1);
        // The yes is kept for this server, and for no other one.
        kept.allow(&open.servers).unwrap();
        assert!(all.open(&file, Some(&kept)).is_empty());
        for other in ["two.example", "one.example:6000", "one.example.two.example"] {
            let l = Leave::all(&flow(other), &file);
            assert_eq!(l.open(&file, Some(&kept)), l, "{other}");
            assert!(!run_with(&flow(other), &me, &ask, &Arc::default(), &all, &mut |_| {}).ok, "{other}: leave for one server is none for another");
        }
        assert_eq!(*asked.lock().unwrap(), 1);
        // The servers stay when the outputs of a run are noted.
        let w = Flow::read(&writes("x.csv")).unwrap();
        kept.note(&file, &w, &run(&w, &me, &no_sql(), &Arc::default(), &mut |_| {})).unwrap();
        assert!(kept.connects("one.example:5432") && kept.made(&me.join("x.csv"), &file));
        fs::remove_dir_all(me).unwrap();
    }

    /// On Unix "//folder/file" is the plain file, so a step that reads it shows that the disk was asked.
    #[cfg(unix)]
    #[test]
    fn a_step_reads_no_file_of_another_computer() {
        let d = folder("reach");
        fs::write(d.join("a.csv"), "x\n1\n").unwrap();
        for (step, fine) in [("check = \"true\"\nfrom = [\"DIR/a.csv\"]", true), ("check = \"true\"\nfrom = [\"/DIR/a.csv\"]", false), ("check = \"true\"\nfrom = [\"https://host/a.csv\"]", false), ("holds = \"/DIR/a.csv\"", false)] {
            let f = Flow::read(&format!("name = \"x\"\n[[step]]\nname = \"a\"\n{}\n", step.replace("DIR", d.to_str().unwrap()))).unwrap();
            let r = run(&f, &d, &no_sql(), &Arc::default(), &mut |_| {});
            assert!(r.ok == fine && (fine || r.steps[0].said.contains("another computer")), "{step}: {r:?}");
        }
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_table_that_does_not_hold_stops_what_needs_it() {
        let d = folder("holds");
        fs::write(d.join(crate::rules::FILE), "[[table]]\nfiles = \"*.csv\"\n[table.column.amps]\nmost = 5\n").unwrap();
        fs::write(d.join("good.csv"), "amps\n1\n2\n").unwrap();
        fs::write(d.join("bad.csv"), "amps\n1\n9\n").unwrap();
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"good\"\nholds = \"good.csv\"\n[[step]]\nname = \"bad\"\nholds = \"bad.csv\"\n[[step]]\nname = \"after\"\nneeds = [\"bad\"]\ncheck = \"true\"\n").unwrap();
        let r = run(&f, &d, &no_sql(), &Arc::default(), &mut |_| {});
        assert_eq!(r.steps.iter().map(|s| s.state).collect::<Vec<_>>(), [State::Done, State::Failed, State::Skipped]);
        assert!(r.steps[1].said.contains("amps ≤ 5: no. Row 2 has 9."), "{}", r.steps[1].said);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_limit_ends_a_question_too() {
        let d = folder("long");
        let slow: Ask = Arc::new(|_: &[PathBuf], _: &str, _: Option<&Path>, over: &Over| { while !over() { std::thread::sleep(Duration::from_millis(5)) } Err("ended".into()) });
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"join\"\nlimit = \"1 s\"\nsql = \"select 1\"\nto = \"a.csv\"\n[[step]]\nname = \"holds\"\nlimit = \"1 s\"\ncheck = \"true\"\n").unwrap();
        let r = run(&f, &d, &slow, &Arc::default(), &mut |_| {});
        assert!(r.steps.iter().all(|s| s.said == "Stopped after the time limit of 1 s."), "{r:?}");
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_limit_and_a_stop_end_a_step_with_all_that_it_began() {
        let d = folder("stop");
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"long\"\nlimit = \"1 s\"\nrun = \"sleep 60 & sleep 60; echo no\"\n").unwrap();
        let t = Instant::now();
        let r = run(&f, &d, &no_sql(), &Arc::default(), &mut |_| {});
        assert!(t.elapsed() < Duration::from_secs(10) && r.steps[0].said.contains("after the time limit"), "{r:?}");
        let stop: Arc<AtomicBool> = Arc::default();
        let s = stop.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); s.store(true, Ordering::Relaxed) });
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"long\"\nretry = 9\nrun = \"sleep 60\"\n[[step]]\nname = \"next\"\nneeds = [\"long\"]\nrun = \"true\"\n").unwrap();
        let t = Instant::now();
        let r = run(&f, &d, &no_sql(), &stop, &mut |_| {});
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_eq!(r.steps.iter().map(|s| s.state).collect::<Vec<_>>(), [State::Stopped, State::Stopped]);
        fs::remove_dir_all(d).unwrap();
    }

    /// Audit H15. A stop ends the program that a step started, not only the step: the pid it wrote is no longer there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stop_ends_the_program_that_a_step_started() {
        let d = folder("group");
        let f = Flow::read("name = \"x\"\n[[step]]\nname = \"long\"\nrun = \"sleep 300 & echo $! > pid.txt; sleep 300\"\n").unwrap();
        let stop: Arc<AtomicBool> = Arc::default();
        let (s, at) = (stop.clone(), d.join("pid.txt"));
        std::thread::spawn(move || {
            while std::fs::read_to_string(&at).map_or(true, |t| t.trim().is_empty()) { std::thread::sleep(Duration::from_millis(20)) }
            s.store(true, Ordering::Relaxed)
        });
        let r = run(&f, &d, &no_sql(), &stop, &mut |_| {});
        assert_eq!(r.steps[0].state, State::Stopped, "{r:?}");
        let pid = fs::read_to_string(d.join("pid.txt")).unwrap().trim().to_string();
        let gone = (0..200).any(|_| { std::thread::sleep(Duration::from_millis(50)); !fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| r.trim_start().chars().next() != Some('Z'))) });
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
        assert!(gone, "the program that the step started is still running");
        fs::remove_dir_all(d).unwrap();
    }
}
