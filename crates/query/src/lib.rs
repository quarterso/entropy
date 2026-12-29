//! SQL over files and databases. Each becomes a table with a name, and one can be asked with another: nothing is copied
//! first. The work is done by Apache DataFusion.

mod array;
mod letters;
mod room;
mod versions;
mod whole;
pub mod db;
pub mod put;

use std::path::Path;
use std::time::Instant;

use datafusion::arrow::array::{Array, ArrayRef, AsArray, RecordBatch};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Float32Type, Float64Type, Int32Type, Int64Type, TimeUnit};
use datafusion::arrow::util::display::{ArrayFormatter, FormatOptions};
use datafusion::execution::memory_pool::{FairSpillPool, MemoryLimit};
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::prelude::{CsvReadOptions, NdJsonReadOptions, ParquetReadOptions, SQLOptions, SessionConfig, SessionContext};

/// Cells of one column, in the two kinds that a person works with.
#[derive(Debug, Clone, PartialEq)]
pub enum Cells {
    /// NaN where there is nothing.
    Numbers(Vec<f64>),
    Words(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    /// What the file or the question says it is: "Int64", "Utf8".
    pub kind: String,
    pub cells: Cells,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    pub columns: Vec<Column>,
    pub rows: usize,
    /// There were more rows than were asked for.
    pub more: bool,
    pub millis: u128,
    /// What a person has to know to trust the answer.
    pub notes: Vec<String>,
    /// How a table of the question was read, where that is no reason to doubt the answer, see [`Lake::remark`].
    pub remarks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<(String, String)>,
}

/// Says when a question has gone on long enough.
pub type Over = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;

pub struct Lake {
    ctx: SessionContext,
    on: tokio::runtime::Runtime,
    /// Columns of databases that said they hold numbers, and do not, each with its table.
    odd: db::Odd,
    over: Option<Over>,
    /// Questions only read, see [`Lake::only_reads`].
    reads: SQLOptions,
    /// What a table that was read does not carry of its file, by the name of the table. Said when an answer from it is
    /// written to a file.
    told: std::sync::Mutex<Vec<(String, String)>>,
    /// Columns of text tables that hold numbers and are text here, each with its table, and what is said of a question that names one.
    doubted: std::sync::Mutex<Vec<Doubt>>,
    /// See [`Lake::remark`].
    remarked: std::sync::Mutex<Vec<Doubt>>,
    /// See [`Lake::alike`].
    alike: std::sync::Mutex<Vec<Alike>>,
    /// Text files that are read as they were at one moment, see [`Lake::hold`].
    held: std::sync::Mutex<Vec<Held>>,
}

/// In place of a column, for [`Lake::doubt`]: whichever column the question names, or none.
pub const ANY: &str = "*";

/// A column of versions, see [`Lake::alike`].
struct Alike {
    table: String,
    column: String,
    kind: String,
    /// Whether its numbers do not say what its cells say: 1.10 is in it.
    text: bool,
    /// Whether the table has it in one way of writing already.
    done: bool,
}

/// See [`Lake::doubt`] and [`Lake::remark`].
#[derive(Clone)]
struct Doubt {
    table: String,
    column: String,
    words: String,
}

/// A text file whose bytes are in memory.
#[derive(Clone)]
struct Held {
    path: std::path::PathBuf,
    /// Where the engine finds the bytes.
    at: String,
    /// What they are read as: "jsonl" or "csv".
    ending: &'static str,
    /// See [`above`].
    above: (bool, String),
}

/// What it means that the check of these cells went wrong itself. A column of text may then hold numbers that nobody saw, and the question is
/// refused. Lists may be of a kind that the check cannot read, and a question is not refused for that.
fn unchecked(of: &letters::Source, why: &str) -> Result<(), String> {
    match of {
        letters::Source::Cells { table, column, kind: letters::Kind::Plain, .. } => Err(format!("Not answered. It could not be checked whether {column} of {} holds numbers that stand as text, which would be compared letter by letter: {}", table.table(), why.trim_start_matches("Not answered: "))),
        _ => Ok(()),
    }
}

/// Whether a question names a table or a column: the name stands in it as a word of its own.
fn names_it(sql: &str, name: &str) -> bool {
    let (sql, name) = (sql.to_lowercase(), name.to_lowercase());
    let part = |c: char| c.is_alphanumeric() || c == '_';
    !name.is_empty() && sql.match_indices(&name).any(|(at, _)| !sql[..at].ends_with(part) && !sql[at + name.len()..].starts_with(part))
}

/// "flight log 12.csv" is asked for as flight_log_12.
pub fn name_for(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut s: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches('_');
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) { format!("t_{s}") } else { s.into() }
}

/// A path as the engine takes it letter for letter. It reads '[', '?' and '*' in a path as a pattern, so "run[1].parquet"
/// was run1.parquet. Such a path goes as a file address, which is no pattern.
fn literal(path: &Path) -> Result<String, String> {
    const LETTERS: &str = "its path has letters that cannot be used here";
    let as_is = path.to_str().ok_or(LETTERS)?;
    if !as_is.contains(['[', '?', '*']) {
        return Ok(as_is.into());
    }
    let whole = std::path::absolute(path).map_err(|e| format!("{as_is}: {e}"))?;
    let mut whole = whole.to_str().ok_or(LETTERS)?.to_string();
    if cfg!(windows) {
        whole = whole.trim_start_matches(r"\\?\").replace('\\', "/");
    }
    let mut at = String::from(if whole.starts_with('/') { "file://" } else { "file:///" });
    for b in whole.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            at.push(char::from(b));
        } else {
            at += &format!("%{b:02X}");
        }
    }
    // A folder ends with a slash, or it is taken for one file.
    if path.is_dir() && !at.ends_with('/') {
        at.push('/');
    }
    Ok(at)
}

/// What went wrong, without the names of the engine's parts.
fn plain(e: impl std::fmt::Display) -> String {
    let s = e.to_string();
    if s.contains("Resources exhausted") {
        return "Not answered: the question needs more memory or temporary disk than it may take here. Ask for less: fewer columns, a filter, or smaller tables".into();
    }
    let s = s.split("\n\nbacktrace").next().unwrap_or(&s);
    ["Error during planning: ", "SQL error: ", "External error: ", "db error: ", "Schema error: ", "This feature is not implemented: ", "Arrow error: ", "ParserError(\""].iter().fold(s.to_string(), |s, p| s.replace(p, "")).trim_end_matches("\")").trim().to_string()
}

/// Does the work of a question, and once more in another way when the memory was not enough. A sort that spills first puts
/// what it holds in order, and for that it needs about a third more than it holds: the keys of the rows, beside the rows. The
/// engine keeps a fixed 10 MB back for it, or less, so a large sort filled the memory and ended there. The second time a third of
/// the memory is kept back, and one part at a time has it. Not the first time: each small sort would keep a third too.
async fn with_room<T, F: Future<Output = datafusion::error::Result<T>>>(ctx: SessionContext, work: impl Fn(SessionContext) -> F) -> datafusion::error::Result<T> {
    let out = work(ctx.clone()).await;
    // With the disk full there is no second way.
    let full = out.as_ref().err().map(ToString::to_string).is_some_and(|e| e.contains("Resources exhausted") && !e.contains("allowable limit"));
    let pool = ctx.runtime_env().memory_pool.clone();
    let MemoryLimit::Finite(memory) = pool.memory_limit() else { return out };
    if !full {
        return out;
    }
    // A moment for the parts of the first try to let go of their memory.
    for _ in 0..100 {
        if pool.reserved() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // The same tables, and the same memory and disk.
    let mut state = ctx.state();
    let parts = &mut state.config_mut().options_mut().execution;
    parts.target_partitions = 1;
    parts.sort_spill_reservation_bytes = memory / 3;
    work(SessionContext::new_with_state(state)).await
}

impl Lake {
    pub fn new() -> Result<Lake, String> {
        Lake::within(room::memory(), room::DISK)
    }

    /// A lake whose questions may take `memory` bytes, and `disk` bytes of temporary files for what does not fit: a sort
    /// or a sum spills into them. A question that needs more than both, or a join too large for the memory, ends with a
    /// message and gives no part of an answer. The tables that are held already do not count against it.
    pub fn within(memory: usize, disk: u64) -> Result<Lake, String> {
        let on = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
        let room = RuntimeEnvBuilder::new().with_memory_pool(std::sync::Arc::new(FairSpillPool::new(memory))).with_max_temp_directory_size(disk).build_arc().map_err(plain)?;
        let mut config = SessionConfig::new().with_information_schema(true);
        // Each part of a sort keeps some memory back to be able to spill, and needs room of its own. A small budget is
        // shared by few parts.
        let parts = &mut config.options_mut().execution;
        parts.target_partitions = parts.target_partitions.min((memory >> 25).max(1));
        parts.sort_spill_reservation_bytes = parts.sort_spill_reservation_bytes.min(memory / 64);
        let mut ctx = SessionContext::new_with_config_rt(config, room);
        whole::as_decimals(&mut ctx).map_err(plain)?;
        Ok(Lake { ctx, on, odd: db::Odd::default(), over: None, reads: SQLOptions::new(), told: Default::default(), doubted: Default::default(), remarked: Default::default(), alike: Default::default(), held: Default::default() })
    }

    /// Refuses every question that does more than read. "copy (select 1) to 'x'" writes any file that this person may
    /// write, and "create external table" reads any. For questions that a file brings, and that nobody typed here.
    pub fn only_reads(mut self) -> Lake {
        self.reads = SQLOptions::new().with_allow_ddl(false).with_allow_dml(false).with_allow_statements(false);
        self
    }

    /// Ends each question as soon as `over` says so.
    pub fn until(mut self, over: Over) -> Lake {
        self.over = Some(over);
        self
    }

    /// Waits for an answer, or until it is over. The work runs beside the one that waits, so that the wait ends also when
    /// the work does not pause to be asked. Work that is over is dropped where it pauses next.
    fn wait<T: Send + 'static>(&self, over: Option<&Over>, f: impl std::future::Future<Output = datafusion::error::Result<T>> + Send + 'static) -> Result<T, String> {
        use std::sync::mpsc::RecvTimeoutError;
        use std::time::Duration;
        let Some(over) = over else { return self.on.block_on(f).map_err(plain) };
        let (to, from) = std::sync::mpsc::channel();
        let work = self.on.spawn(async move {
            let _ = to.send(f.await);
        });
        let why = loop {
            match from.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => return r.map_err(plain),
                Err(RecvTimeoutError::Timeout) if over() => break "It was ended before it was done",
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break "the SQL engine stopped without an answer",
            }
        };
        work.abort();
        // A moment for the work to let go of its files. Work that does not pause is not waited for.
        for _ in 0..100 {
            if work.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(why.into())
    }

    /// What has to be said about a question: that it names a column which is compared by its letters, though it was
    /// thought to hold numbers. A column of the same name in a table that the question does not read says nothing.
    fn doubts(&self, sql: &str) -> Vec<String> {
        let looks = self.looks(sql);
        let tables = looks.first().map(letters::tables);
        // With no plan it is not known which tables are read, and nothing is left out.
        let reads = |t: &str| tables.as_ref().is_none_or(|all| all.contains(t));
        let doubted: Vec<Doubt> = self.doubted.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|d| reads(&d.table)).cloned().collect();
        let mut odd: Vec<String> = self.odd.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(t, _)| reads(t)).map(|(_, c)| c.clone()).collect();
        odd.sort();
        odd.dedup();
        let small = sql.to_lowercase();
        let database = odd.iter().filter(|n| small.contains(&n.to_lowercase())).map(|n| format!("{n} holds something that is no plain number, so it is text here, and compared letter by letter. To compare it as a number, write try_cast({} as double)", if n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') { n.clone() } else { format!("\"{}\"", n.replace('"', "\"\"")) }));
        let text = doubted.iter().filter(|d| d.column == ANY || names_it(sql, &d.column)).map(|d| d.words.clone());
        let known = |name: &str| odd.iter().any(|n| n.eq_ignore_ascii_case(name)) || doubted.iter().any(|d| d.column.eq_ignore_ascii_case(name));
        // Whatever the text comes from: a text column of Parquet, "9.99" in quotes in JSON, a column of SQLite with a word in it.
        let compared = letters::compared(&looks).into_iter().filter(|(name, _)| !name.as_ref().is_some_and(|n| known(n))).map(|(_, x)| format!("{x} is text here and is compared with a number, letter by letter: 9 is more than 50. To compare it as a number, write try_cast({x} as double)"));
        database.chain(text).chain(compared).collect()
    }

    /// Why the cells of this column are doubted, if they are.
    fn doubt_of(&self, of: &letters::Source) -> Option<String> {
        let letters::Source::Cells { table, column, .. } = of else { return None };
        let table = table.table();
        if let Some(d) = self.doubted.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.table == table && d.column == *column) {
            return Some(d.words.clone());
        }
        let odd = self.odd.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(t, c)| t == table && c == column);
        odd.then(|| format!("{column} holds something that is no plain number, so it is text here and would be compared letter by letter"))
    }

    /// Refuses a question whose answer would be decided by the letters of numbers: 9 is more than 50 there, and 100 is less. One
    /// cell such as OVER is enough to make a column of numbers text, and then "amps > 40" left out the 100. A remark beside such an
    /// answer is not read, so there is none. Every question comes through here, also one that is written into a file. Gives what has to be said
    /// of an answer that is not refused, see [`Lake::judged`].
    fn no_letters(&self, sql: &str, over: Option<&Over>) -> Result<Vec<String>, String> {
        use letters::{How, Source};
        let looks = self.looks(sql);
        if let Some(why) = looks.first().and_then(|p| self.not_asked(sql, &letters::tables(p))) {
            return Err(format!("Not answered. {why}"));
        }
        let uses = letters::uses(&looks);
        for u in uses.iter().filter(|u| u.how == How::Same) {
            if let Some((s, words)) = u.of.iter().find_map(|s| Some((s, self.doubt_of(s)?))) {
                return Err(format!("Not answered. {words}. {}", self.ways(Some(s), &letters::named(s), over)));
            }
        }
        if let Some((name, x)) = letters::by_size(&looks).first() {
            // The column of this name, or else the first that is compared so. Its cells tell what to write for them.
            let sized = || uses.iter().filter(|u| u.how == How::Size).flat_map(|u| u.of.iter()).filter(|s| matches!(s, Source::Cells { .. }));
            let of = sized().find(|s| matches!(s, Source::Cells { column, .. } if Some(column) == name.as_ref())).or_else(|| sized().next());
            let (why, x) = match of.and_then(|s| Some((self.doubt_of(s)?, letters::named(s)))) {
                Some(doubted) => doubted,
                None => (format!("{x} is text here and would be compared with a number, letter by letter: 9 is more than 50"), x.clone()),
            };
            return Err(format!("Not answered. {why}. {}", self.ways(of, &x, over)));
        }
        // Any other text of a table may hold numbers too, whatever file it is from. The cells tell.
        let (mut seen, mut notes) = (std::collections::BTreeMap::new(), vec![]);
        for u in uses.iter().filter(|u| u.how != How::Same) {
            if let Some(note) = self.judged(&u.of, &mut seen, over)? && !notes.contains(&note) {
                notes.push(note);
            }
        }
        notes.extend(self.two_ways(&looks, over)?);
        Ok(notes)
    }

    /// What has to be said where a column that [`Lake::alike`] writes again has to be the same as another one. A whole version is 2 in the first,
    /// and a column of a database, or one whose name says nothing of versions, can have 2.0: the two are not found as one. The cells are only
    /// looked at where such a column meets another one, and only a version that stands there in both ways is a reason to say it.
    fn two_ways(&self, looks: &[datafusion::logical_expr::LogicalPlan], over: Option<&Over>) -> Result<Vec<String>, String> {
        use letters::{Kind, Source};
        let done: Vec<(String, String)> = self.alike.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|a| a.done).map(|a| (a.table.clone(), a.column.clone())).collect();
        let mut notes: Vec<String> = vec![];
        if done.is_empty() {
            return Ok(notes);
        }
        for of in letters::held(looks) {
            let cells: Vec<(&Source, &str, &str)> = of.iter().filter_map(|s| match s {
                Source::Cells { table, column, kind, .. } if *kind != Kind::Other && self.ctx.table_exist(table.clone()).unwrap_or(false) => Some((s, table.table(), column.as_str())),
                _ => None,
            }).collect();
            let again = |c: &&(&Source, &str, &str)| done.iter().any(|d| d.0 == c.1 && d.1 == c.2);
            let (Some(a), Some(b)) = (cells.iter().find(again), cells.iter().find(|c| !again(c))) else { continue };
            let both = format!("{} of {} and {} of {} have to be the same text here", a.2, a.1, b.2, b.1);
            let note = match self.counted(letters::count_two_ways(cells.iter().map(|c| c.0)), over) {
                Ok(rows) => match rows.first() {
                    Some((whole, _)) => format!("{both}, and the whole version {whole} is written in two ways in their cells, such as {whole} and {whole}.0. These are not found as one. Write it without the zero in the source, or call its column rev or version in a file"),
                    None => continue,
                },
                // The question is asked once more, see `again`.
                Err(e) if e.contains(db::AGAIN) => return Err(e),
                Err(e) => format!("{both}, and it could not be checked whether a whole version is written in two ways in their cells, such as 2 and 2.0: {e}"),
            };
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Ok(notes)
    }

    /// Why no question over these tables is answered, or not this one: a table is doubted as a whole, or a whole version is asked for as 2.0 where
    /// the table has 2, see [`Lake::alike`]. It would not be found.
    fn not_asked(&self, sql: &str, tables: &std::collections::BTreeSet<String>) -> Option<String> {
        if let Some(d) = self.doubted.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.column == ANY && tables.contains(&d.table)) {
            return Some(d.words.clone());
        }
        let all = self.alike.lock().unwrap_or_else(|e| e.into_inner());
        let c = all.iter().find(|a| a.done && tables.contains(&a.table) && names_it(sql, &a.column))?;
        // Every second piece stands between two quotes.
        let (word, whole) = sql.split('\'').skip(1).step_by(2).find_map(|w| Some((w, versions::whole(w)?)))?;
        Some(format!("{} of {} holds versions, and a whole one is written without its zero here, so '{word}' would not be found. Write '{whole}'", c.column, c.table))
    }

    /// See [`letters::ways`]: `x` comes from the cells of `of`. Cells that cannot be counted are taken for plain numbers.
    fn ways(&self, of: Option<&letters::Source>, x: &str, over: Option<&Over>) -> String {
        letters::ways(x, &of.and_then(|s| self.found(s, over).ok()).unwrap_or_default())
    }

    /// What the cells of a column are.
    fn found(&self, of: &letters::Source, over: Option<&Over>) -> Result<letters::Found, String> {
        letters::Found::of(self.counted(letters::count_numbers(of), over)?).ok_or_else(|| "the SQL engine gave no count".into())
    }

    /// Whether these cells may be put in order by their letters. Each is taken as its leading number and the tail behind it, such as 9 and VDC, and all
    /// sources of one use are taken together, a number of the question too: 9 in one file and 100 in another are two numbers. Where two or more cells
    /// begin with a number, and at least half of those with a letter or a digit do, the question is refused when two of them with the same tail stand in
    /// another order by letters than by number, or when prefixes hide the size, see [`letters::Found::prefixes`]. With another tail, or with one that has
    /// digits in it, the note says that the letters made the order. Beside cells that are written the same way all numbers of such a cell count, as in
    /// 9/10/2026 and 1.10.0, and beside others the first, see [`letters::count_misplaced`]. Dates with the year
    /// behind get the note when time has another order than their letters. So 12, 12A and 14, 1k, 1k5 and 2k2, 00123, names and ISO dates are put in order
    /// as they are.
    /// `seen` are the columns that were counted for this question. Lists are looked at cell by cell, and a struct or a date is not looked at.
    ///
    /// The engine reads the whole column for this, once to count its numbers, and once more to put them in order when it has enough of them. A column
    /// that only stands in the answer is not read. Of a table on a server that is one column with
    /// all of its rows, `SELECT "amps"::text FROM "public"."runs"`, and nothing is asked there that the question itself may not ask. It ends when
    /// `over` says so.
    fn judged(&self, of: &std::collections::BTreeSet<letters::Source>, seen: &mut std::collections::BTreeMap<letters::Source, letters::Found>, over: Option<&Over>) -> Result<Option<String>, String> {
        use letters::{Comma, Found, Kind, Source};
        let mut all = Found::default();
        let mut read: Vec<&Source> = vec![];
        for s in of {
            match s {
                // A table that the engine makes while it answers, such as generate_series, cannot be asked by its name.
                Source::Cells { table, kind, .. } if *kind == Kind::Other || !self.ctx.table_exist(table.clone()).unwrap_or(false) => continue,
                // Text that the question made of the cells, as lpad does, may stand in the right order. A doubted column has no such trust.
                Source::Cells { as_is: false, .. } if self.doubt_of(s).is_none() => continue,
                Source::Word(w) if !letters::begins(w) => continue,
                _ => {}
            }
            let found = match seen.get(s) {
                Some(known) => known.clone(),
                None => match self.found(s, over) {
                    Ok(found) => found,
                    Err(e) => {
                        unchecked(s, &e)?;
                        continue;
                    }
                },
            };
            all.and(&found);
            seen.insert(s.clone(), found);
            read.push(s);
        }
        // Numbers of the question alone decide nothing.
        let Some((s, table, column)) = read.iter().find_map(|s| match s {
            Source::Cells { table, column, .. } if seen[*s].any() => Some((*s, table.table(), column)),
            _ => None,
        }) else { return Ok(None) };
        if !all.begin() {
            return Ok(None);
        }
        let why = if all.enough() && all.prefixes() {
            ", with prefixes such as k and M on some of them: 1k comes before 22, and 1M before 22k"
        } else {
            let rows = match self.counted(letters::count_misplaced(read.iter().copied()), over) {
                Ok(rows) => rows,
                Err(e) => {
                    read.iter().try_for_each(|s| unchecked(s, &e))?;
                    return Ok(None);
                }
            };
            let Some(&[same_a, same_b, any_a, any_b, late]) = rows.first().map(|r| r.1.as_slice()) else { return Err("the SQL engine gave no count".into()) };
            // With commas that can be either, both ways have to be in order.
            let wrong = |decimal: i64, thousands: i64| match all.commas() {
                [Comma::Thousands] => thousands > 0,
                [_, _] => decimal + thousands > 0,
                _ => decimal > 0,
            };
            if !all.enough() || !wrong(same_a, same_b) {
                let x = letters::named(s);
                return Ok((late > 0 || wrong(any_a, any_b)).then(|| format!("{column} of {table} is put in order here by its letters, and not by its numbers or by time: 9/10/2026 comes before 9/2/2026, 1.10.0 before 1.9.0, and 12 A before 9 V. For dates such as 9/2/2026, write to_date({x}, '%m/%d/%Y') in the query, and to_timestamp({x}, '%m/%d/%Y %H:%M') where a time stands behind them. The format has to be that of the cells, such as '%d.%m.%Y' for 25.12.2026. Dates with the year first, such as 2026-09-01, and times with two digits, such as 09:30, are put in order rightly")));
            }
            ": 100 comes before 25"
        };
        let doubt = self.doubt_of(s).map_or(String::new(), |words| format!(" {words}."));
        Err(format!("Not answered. {column} of {table} holds numbers that stand as text here, and they would be compared letter by letter{why}.{doubt} {}", letters::ways(&letters::named(s), &seen[s])))
    }

    /// The rows of an answer to a question of [`letters`]: the text in the first column, and the counts behind it. It goes to the engine itself, and not
    /// through [`Lake::no_letters`], which asks it.
    fn counted(&self, sql: String, over: Option<&Over>) -> Result<Vec<(String, Vec<i64>)>, String> {
        let parts = self.wait(over, with_room(self.ctx.clone(), move |ctx| {
            let q = sql.clone();
            async move { ctx.sql(&q).await?.collect().await }
        }))?;
        let mut out = vec![];
        for b in &parts {
            let text = cast(b.column(0), &DataType::Utf8).map_err(plain)?;
            let text = text.as_string::<i32>();
            let counts = b.columns()[1..].iter().map(|c| c.as_primitive_opt::<Int64Type>().ok_or("the SQL engine gave no count")).collect::<Result<Vec<_>, _>>()?;
            out.extend((0..b.num_rows()).map(|i| (if text.is_null(i) { String::new() } else { text.value(i).to_string() }, counts.iter().map(|c| c.value(i)).collect())));
        }
        Ok(out)
    }

    /// See [`letters::looks`]. Empty for a question that the engine cannot read.
    fn looks(&self, sql: &str) -> Vec<datafusion::logical_expr::LogicalPlan> {
        self.plan(sql).map(|p| letters::looks(p, &self.ctx.state())).unwrap_or_default()
    }

    /// What a person should know of the answer though it can be trusted: a check is passed with it.
    fn hints(&self, sql: &str) -> Vec<String> {
        // Most questions divide nothing, and are not planned once more for this.
        let divided = sql.contains('/') && self.plan(sql).is_some_and(|p| whole::told_apart(&p));
        divided.then(|| "this question groups or compares by a whole number divided by a whole number, which gives decimals here: 101 / 100 is 1.01, and 1 in PostgreSQL and SQLite. For the whole part, write floor(a / b)".to_string()).into_iter().collect()
    }

    /// What a question asks for, and nothing of it is done: `sql` itself would make a table that the question makes.
    fn plan(&self, sql: &str) -> Option<datafusion::logical_expr::LogicalPlan> {
        self.on.block_on(self.ctx.state().create_logical_plan(sql.trim().trim_end_matches(';'))).ok()
    }

    /// Says of each question that reads this table and names this column of it that it cannot be trusted: a check is not passed with it.
    /// With [`ANY`] for the column no question that reads the table is answered. A column without a name is only itself.
    pub fn doubt(&self, table: &str, column: &str, words: String) {
        self.doubted.lock().unwrap_or_else(|e| e.into_inner()).push(Doubt { table: table.into(), column: column.into(), words });
    }

    /// Says with each answer from this table how it was read, such as that a row of it held units. With a column: only where the question
    /// names it. Unlike [`Lake::doubt`] it is no reason not to trust the answer, and a check is passed with it.
    pub fn remark(&self, table: &str, column: &str, words: String) {
        self.remarked.lock().unwrap_or_else(|e| e.into_inner()).push(Doubt { table: table.into(), column: column.into(), words });
    }

    /// What [`Lake::remark`] has for a question.
    fn remarks(&self, sql: &str) -> Vec<String> {
        let all = self.remarked.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if all.is_empty() {
            return vec![];
        }
        let tables = self.looks(sql).first().map(letters::tables);
        all.into_iter().filter(|d| tables.as_ref().is_none_or(|t| t.contains(&d.table)) && (d.column.is_empty() || names_it(sql, &d.column))).map(|d| d.words).collect()
    }

    /// An error with what [`Lake::remark`] has of the columns that the question names: a sum over a column that is text on purpose fails.
    fn with_remarks(&self, sql: &str, e: String) -> String {
        let said: Vec<String> = self.remarked.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|d| names_it(sql, &d.column)).map(|d| d.words.clone()).collect();
        if said.is_empty() { e } else { format!("{}. {}", e.trim_end_matches('.'), said.join(". ")) }
    }

    /// From now on this text file, a table or one with a record of JSON on each line, is these bytes, whatever is written to it. The engine
    /// reads a file again for each question, so one that a program keeps writing to is another table each time, and can end inside a
    /// number. Call it before the file is added.
    pub fn hold(&self, path: &Path, bytes: Vec<u8>) -> Result<(), String> {
        use datafusion::datasource::object_store::ObjectStoreUrl;
        use datafusion::object_store::{ObjectStore, memory::InMemory};
        let records = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jsonl") || e.eq_ignore_ascii_case("ndjson"));
        // Only a text table can have lines above it that Entropy wrote.
        let (ending, above) = if records { ("jsonl", (false, String::new())) } else { ("csv", above_in(path, bytes.as_slice())?) };
        let name = format!("table.{ending}");
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        // Each one has a store of its own, so no two have one address.
        let place = format!("memory://held{}", held.len());
        let store = std::sync::Arc::new(InMemory::new());
        self.on.block_on(store.put(&name.as_str().into(), bytes.into())).map_err(plain)?;
        self.ctx.register_object_store(ObjectStoreUrl::parse(&place).map_err(plain)?.as_ref(), store);
        held.push(Held { path: path.into(), at: format!("{place}/{name}"), ending, above });
        Ok(())
    }

    /// Makes a table of a file, and of a folder of Parquet files. The name is one that is free.
    pub fn add(&self, path: &Path) -> Result<Table, String> {
        self.add_as(path, self.free(name_for(path)))
    }

    /// Makes the table of a file again, under the name that it has. The columns and their types are those of the file as
    /// it is now: with the ones from before, a 12.9 that was added to a file of whole numbers is read as 12.
    pub fn reload(&self, name: &str, path: &Path) -> Result<Table, String> {
        self.remove(name);
        self.add_as(path, name.into())
    }

    /// Reads the table of a text file again with these columns as text, as the file writes them. The engine takes a column of
    /// digits for numbers, and then the part numbers 00123 and 123 are one part. The other columns keep their types.
    pub fn keep_text(&self, table: &str, path: &Path, columns: &[String]) -> Result<Table, String> {
        let now = self.on.block_on(self.ctx.table(datafusion::sql::TableReference::bare(table))).map_err(plain)?;
        let fields: Vec<datafusion::arrow::datatypes::Field> = now.schema().fields().iter().map(|f| if columns.contains(f.name()) { f.as_ref().clone().with_data_type(DataType::Utf8) } else { f.as_ref().clone() }).collect();
        let kinds = datafusion::arrow::datatypes::Schema::new(fields);
        let _ = self.ctx.deregister_table(datafusion::sql::TableReference::bare(table));
        self.add_typed(path, table.into(), Some(&kinds))
    }

    /// Keeps versions in one way of writing in all tables, since those of one are held against those of another: `columns` are the columns of this
    /// table that hold versions by their names, each as what it counts and its name, and `text` are those of them in which 1.10 is not 1.1. Once
    /// a table has such a column, every column that counts the same is text in all tables, and a whole version is written 2 in them, also where a
    /// file has 2.0. The order in which the tables come does not matter. A column that is not among them keeps its cells, see [`Lake::two_ways`].
    pub fn alike(&self, table: &str, columns: &[(String, String)], text: &[String]) -> Result<(), String> {
        // The columns that are written again of each table, and whether one is text by itself.
        let mut due: std::collections::BTreeMap<String, Vec<(String, bool)>> = Default::default();
        {
            let mut all = self.alike.lock().unwrap_or_else(|e| e.into_inner());
            all.extend(columns.iter().map(|(kind, column)| Alike { table: table.into(), column: column.clone(), kind: kind.clone(), text: text.contains(column), done: false }));
            let kinds: std::collections::BTreeSet<String> = all.iter().filter(|a| a.text).map(|a| a.kind.clone()).collect();
            for a in all.iter_mut().filter(|a| !a.done && kinds.contains(&a.kind)) {
                a.done = true;
                due.entry(a.table.clone()).or_default().push((a.column.clone(), a.text));
            }
        }
        for (table, columns) in due {
            for (name, kind) in self.table(&table)?.columns {
                if !columns.iter().any(|c| c.0 == name && !c.1) {
                    continue;
                }
                if kind.contains("Utf8") {
                    self.remark(&table, &name, format!("a whole version in {name} of {table}, such as 2.0, is written 2 here, as in the other tables of this question"));
                } else {
                    self.remark(&table, &name, format!("{name} of {table} is text here, since a column of that kind has versions such as 1.10, which is not 1.1. Write a version in quotes, and try_cast({} as double) for its number", letters::written(&name)));
                }
            }
            self.one_way(&table, &columns.into_iter().map(|c| c.0).collect::<Vec<_>>())?;
        }
        Ok(())
    }

    /// Puts the table with these columns in one way of writing in the place of the table itself.
    fn one_way(&self, table: &str, columns: &[String]) -> Result<(), String> {
        let at = || datafusion::sql::TableReference::bare(table);
        let made = self.on.block_on(async {
            let plain = self.ctx.table_provider(at()).await?;
            let view = self.ctx.sql(&versions::select(table, &plain.schema(), columns)).await?.into_view();
            Ok::<_, datafusion::error::DataFusionError>(versions::Versions::new(plain, view, columns))
        }).map_err(plain)?;
        let _ = self.ctx.deregister_table(at());
        self.ctx.register_table(at(), std::sync::Arc::new(made)).map_err(plain)?;
        Ok(())
    }

    fn add_as(&self, path: &Path, name: String) -> Result<Table, String> {
        self.add_typed(path, name, None)
    }

    /// `kinds`: the columns of a text table with their types, where they are not to be taken from its cells.
    fn add_typed(&self, path: &Path, name: String, kinds: Option<&datafusion::arrow::datatypes::Schema>) -> Result<Table, String> {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().find(|h| h.path == path).cloned();
        let (at, ending) = match &held {
            Some(h) => (h.at.clone(), h.ending),
            None => (literal(path)?, path.extension().and_then(|e| e.to_str()).unwrap_or("")),
        };
        let at = at.as_str();
        let ext = ending.to_ascii_lowercase();
        let end = format!(".{ending}");
        // A Parquet file begins and ends with PAR1. One that does not was cut, and it is not read as a table with fewer rows, or none.
        if matches!(ext.as_str(), "parquet" | "pq") && path.is_file() {
            use std::io::{Read, Seek, SeekFrom};
            let whole = std::fs::File::open(path).ok().and_then(|mut f| {
                if f.metadata().ok()?.len() < 12 {
                    return None;
                }
                let (mut a, mut b) = ([0u8; 4], [0u8; 4]);
                f.read_exact(&mut a).ok()?;
                f.seek(SeekFrom::End(-4)).ok()?;
                f.read_exact(&mut b).ok()?;
                (&a == b"PAR1" && &b == b"PAR1").then_some(())
            });
            if whole.is_none() {
                return Err(format!("{}: it is not a whole Parquet file: such a file begins and ends with PAR1. It may be cut or damaged", path.display()));
            }
        }
        if ext == "json" && path.is_file() && array::is_array(path) {
            return self.add_array(path, name);
        }
        // Only a text table can have lines above it that Entropy wrote.
        let (noted, head) = if let Some(h) = held { h.above } else if path.is_dir() || matches!(ext.as_str(), "parquet" | "pq" | "json" | "jsonl" | "ndjson") { (false, String::new()) } else { above(path)? };
        self.on.block_on(async {
            match ext.as_str() {
                "parquet" | "pq" | "" if ext != "" || path.is_dir() => self.ctx.register_parquet(name.as_str(), at, if ext.is_empty() { ParquetReadOptions::default() } else { ParquetReadOptions { file_extension: &end, ..Default::default() } }).await,
                // The types come from every record. From the first ones alone, a later 12.9 was read as 12 and a later key was lost.
                "json" | "jsonl" | "ndjson" => self.ctx.register_json(name.as_str(), at, NdJsonReadOptions { file_extension: &end, schema_infer_max_records: usize::MAX, ..Default::default() }).await,
                _ => {
                    let by = [b',', b';', b'\t', b'|'].into_iter().max_by_key(|b| head.bytes().filter(|c| c == b).count()).unwrap_or(b',');
                    let opts = CsvReadOptions::new().delimiter(by).file_extension(&end).schema_infer_max_records(20_000);
                    let opts = if let Some(k) = kinds { opts.schema(k) } else { opts };
                    self.ctx.register_csv(name.as_str(), at, if noted { opts.comment(b'#') } else { opts }).await
                }
            }
        }).map_err(plain)?;
        let table = self.table(&name)?;
        self.fewer_rows_at_once(table.columns.len());
        Ok(table)
    }

    /// The reader of text tables sets aside a place for every cell of a batch before it reads one, in each part of the file. At
    /// 8192 rows and 15000 columns that is 1 GB for each part, and the program was ended by the system. A wide table is
    /// read in batches of fewer rows, and one of up to 512 columns as before.
    fn fewer_rows_at_once(&self, columns: usize) {
        const CELLS: usize = 1 << 22;
        let state = self.ctx.state_ref();
        let mut state = state.write();
        let execution = &mut state.config_mut().options_mut().execution;
        execution.batch_size = execution.batch_size.min((CELLS / columns.max(1)).max(1));
    }

    /// A file that holds one array of records. It is read whole into memory here: the copy of it with a record on each line
    /// is gone when this returns, also when the file is refused.
    fn add_array(&self, path: &Path, name: String) -> Result<Table, String> {
        const MOST: u64 = 2 << 30;
        let size = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
        if size > MOST {
            return Err(format!("{}: it is {} MB, larger than the limit of {} MB for a file that holds one array of records. It was not read. Write it with one record on each line (.jsonl)", path.display(), size.div_ceil(1 << 20), MOST >> 20));
        }
        let copy = array::copy(path)?;
        let read = literal(&copy).and_then(|at| {
            self.on.block_on(async {
                let d = self.ctx.read_json(at.as_str(), NdJsonReadOptions { file_extension: ".json", schema_infer_max_records: usize::MAX, ..Default::default() }).await?;
                let schema = std::sync::Arc::new(d.schema().as_arrow().clone());
                // Part after part, in the order of the file.
                let batches: Vec<RecordBatch> = d.collect_partitioned().await?.into_iter().flatten().collect();
                let schema = batches.first().map_or(schema, |b| b.schema());
                datafusion::datasource::MemTable::try_new(schema, vec![batches])
            }).map_err(|e| format!("{}: {}", path.display(), plain(e)))
        });
        let _ = std::fs::remove_file(&copy);
        self.ctx.register_table(datafusion::sql::TableReference::bare(name.clone()), std::sync::Arc::new(read?)).map_err(plain)?;
        self.table(&name)
    }

    /// Makes a table of cells that were read already, by the reader of a window, so that a question and an export see the
    /// table that the person sees and not the file read a second way. The name is one that is free.
    pub fn add_cells(&self, path: &Path, columns: &[Column]) -> Result<Table, String> {
        self.add_timed(path, columns, &[])
    }

    /// Keeps what has to be said when an answer from this table is written to a file.
    pub fn tell(&self, table: &str, words: String) {
        self.told.lock().unwrap_or_else(|e| e.into_inner()).push((table.into(), words));
    }

    /// `add_cells` for a table with times: `times` names columns of numbers, by their place, whose values are seconds
    /// since the given second since 1970. They are times in the table.
    pub fn add_timed(&self, path: &Path, columns: &[Column], times: &[(usize, f64)]) -> Result<Table, String> {
        use datafusion::arrow::array::{Float64Array, StringArray, TimestampMicrosecondArray};
        use datafusion::arrow::datatypes::{Field, Schema};
        if columns.is_empty() {
            return Err("it has no columns".into());
        }
        let name = self.free(name_for(path));
        let long = |c: &Column| match &c.cells { Cells::Numbers(v) => v.len(), Cells::Words(v) => v.len() };
        let rows = long(&columns[0]);
        if columns.iter().any(|c| long(c) != rows) {
            return Err("its columns do not have the same number of rows".into());
        }
        let arrays = |from_row: usize, to: usize| -> Vec<ArrayRef> { columns.iter().enumerate().map(|(i, c)| match (&c.cells, times.iter().find(|t| t.0 == i)) {
            (Cells::Numbers(v), Some((_, from))) => std::sync::Arc::new(TimestampMicrosecondArray::from_iter(v[from_row..to].iter().map(|x| (!x.is_nan()).then(|| ((from + x) * 1e6).round() as i64)))) as ArrayRef,
            (Cells::Numbers(v), None) => std::sync::Arc::new(Float64Array::from_iter(v[from_row..to].iter().map(|x| (!x.is_nan()).then_some(*x)))) as ArrayRef,
            (Cells::Words(v), _) => std::sync::Arc::new(StringArray::from_iter(v[from_row..to].iter().map(|w| (!w.is_empty()).then_some(w.as_str())))) as ArrayRef,
        }).collect() };
        let fields: Vec<Field> = columns.iter().zip(&arrays(0, 0)).map(|(c, a)| Field::new(c.name.as_str(), a.data_type().clone(), true)).collect();
        let schema = std::sync::Arc::new(Schema::new(fields));
        // In parts that each own their memory. The engine counts all of the memory behind a part, so of one large part every
        // slice counted as the whole table, and a sort that could spill to disk ended with "needs more memory".
        const PART: usize = 8192;
        let parts: Vec<RecordBatch> = (0..rows.div_ceil(PART).max(1)).map(|k| RecordBatch::try_new(schema.clone(), arrays(k * PART, ((k + 1) * PART).min(rows)))).collect::<Result<_, _>>().map_err(plain)?;
        let table = datafusion::datasource::MemTable::try_new(schema, vec![parts]).map_err(plain)?;
        self.ctx.register_table(datafusion::sql::TableReference::bare(name.clone()), std::sync::Arc::new(table)).map_err(plain)?;
        self.table(&name)
    }

    fn free(&self, base: String) -> String {
        (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") }).find(|n| !self.ctx.table_exist(datafusion::sql::TableReference::bare(n.as_str())).unwrap_or(false)).unwrap_or(base)
    }

    /// Makes tables of a file, of all that stands in a SQLite file, or of all that a Postgres server shows. The person named
    /// it here.
    pub fn open(&self, at: &str) -> Result<Vec<Table>, String> {
        self.open_named(at, db::Named::ByPerson)
    }

    /// [`Lake::open`] for a name that somebody else may have written, see [`db::Named`].
    pub fn open_named(&self, at: &str, named: db::Named) -> Result<Vec<Table>, String> {
        let path = Path::new(at);
        let found = if db::is_server(at) {
            let place = db::server(at, named)?;
            self.on.block_on(db::postgres(&place))?
        } else if db::is_sqlite(path) {
            db::sqlite(path, &self.odd)?
        } else {
            return self.add(path).map(|t| vec![t]);
        };
        found.into_iter().map(|(name, t)| {
            let name = self.free(name);
            self.ctx.register_table(datafusion::sql::TableReference::bare(name.clone()), std::sync::Arc::new(t.called(&name))).map_err(plain)?;
            self.table(&name)
        }).collect()
    }

    /// Asks once more when a column of a database turned out to be something else than it said.
    fn again<T>(&self, f: impl Fn() -> Result<T, String>) -> Result<T, String> {
        let mut out = f();
        for _ in 0..200 {
            match &out {
                Err(e) if e.contains(db::AGAIN) => out = f(),
                _ => break,
            }
        }
        out
    }

    pub fn remove(&self, name: &str) {
        let _ = self.ctx.deregister_table(datafusion::sql::TableReference::bare(name));
        self.told.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| t.0 != name);
        self.remarked.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| t.table != name);
        self.alike.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| t.table != name);
    }

    pub fn table(&self, name: &str) -> Result<Table, String> {
        let t = self.on.block_on(self.ctx.table(datafusion::sql::TableReference::bare(name))).map_err(plain)?;
        Ok(Table { name: name.into(), columns: t.schema().fields().iter().map(|f| (f.name().clone(), f.data_type().to_string())).collect() })
    }

    /// Asks a question and takes at most `most` rows of the answer.
    pub fn ask(&self, sql: &str, most: usize) -> Result<Answer, String> {
        self.again(|| self.ask_once(sql, most, self.over.as_ref()))
    }

    /// [`Lake::ask`] that ends as soon as `over` says so, for one question among others that are asked of the same tables.
    pub fn ask_until(&self, sql: &str, most: usize, over: &Over) -> Result<Answer, String> {
        self.again(|| self.ask_once(sql, most, Some(over)))
    }

    /// The columns of a question and at most one row more than `most`, which says whether there are more, with what [`Lake::no_letters`] says of them.
    fn batches(&self, sql: &str, most: usize, over: Option<&Over>) -> Result<(Vec<(String, DataType)>, Vec<RecordBatch>, Vec<String>), String> {
        let notes = self.no_letters(sql, over)?;
        let (ctx, q, reads) = (self.ctx.clone(), sql.trim().trim_end_matches(';').to_string(), self.reads);
        let (fields, batches) = self.wait(over, with_room(ctx, move |ctx| {
            let q = q.clone();
            async move {
                let d = ctx.sql_with_options(&q, reads).await?;
                let fields: Vec<(String, DataType)> = d.schema().fields().iter().map(|f| (f.name().clone(), f.data_type().clone())).collect();
                let reads = !fields.is_empty();
                let d = if reads { d.limit(0, Some(most.saturating_add(1)))? } else { d };
                Ok::<_, datafusion::error::DataFusionError>((fields, d.collect().await?))
            }
        })).map_err(|e| self.with_remarks(sql, e))?;
        Ok((fields, batches, notes))
    }

    fn ask_once(&self, sql: &str, most: usize, over: Option<&Over>) -> Result<Answer, String> {
        let t = Instant::now();
        let (fields, batches, notes) = self.batches(sql, most, over)?;
        let all: usize = batches.iter().map(RecordBatch::num_rows).sum();
        let rows = all.min(most);
        let columns = fields.into_iter().enumerate().map(|(k, (name, kind))| {
            let parts: Vec<ArrayRef> = batches.iter().map(|b| b.column(k).clone()).collect();
            Ok(Column { name, kind: kind.to_string(), cells: cells(&parts, &kind, rows)? })
        }).collect::<Result<_, String>>()?;
        Ok(Answer { columns, rows, more: all > most, millis: t.elapsed().as_millis(), notes: notes.into_iter().chain(self.doubts(sql)).chain(self.hints(sql)).collect(), remarks: self.remarks(sql) })
    }

    /// What has to be known about a file that is written from the answer to a question.
    fn told_of(&self, sql: &str) -> Vec<String> {
        let mut notes = self.doubts(sql);
        notes.extend(self.hints(sql));
        notes.extend(self.remarks(sql));
        notes.extend(self.told.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|t| names_it(sql, &t.0)).map(|t| t.1.clone()));
        notes
    }

    /// The answer row by row, each cell of the kind a spreadsheet keeps it as, with the notes that go with a file of it.
    pub fn rows(&self, sql: &str, most: usize) -> Result<Rows, String> {
        self.again(|| {
            let (fields, batches, mut notes) = self.batches(sql, most, self.over.as_ref())?;
            let all: usize = batches.iter().map(RecordBatch::num_rows).sum();
            let mut rows: Vec<Vec<Value>> = (0..all.min(most)).map(|_| Vec::with_capacity(fields.len())).collect();
            for (k, (_, kind)) in fields.iter().enumerate() {
                let mut at = 0;
                for b in &batches {
                    let take = b.num_rows().min(rows.len() - at);
                    for (row, v) in rows[at..at + take].iter_mut().zip(values(b.column(k), kind, take)?) {
                        row.push(v);
                    }
                    at += take;
                }
            }
            notes.extend(self.told_of(sql));
            Ok(Rows { names: fields.into_iter().map(|f| f.0).collect(), rows, more: all > most, notes })
        })
    }

    /// Writes the whole answer into a file: CSV or Parquet, by its ending. Says how many rows, and what has to be known
    /// about them. The file that was there stays until the new one is whole, also when the question reads from it.
    pub fn write(&self, sql: &str, to: &Path) -> Result<(usize, Vec<String>), String> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let part = |x: Option<&std::ffi::OsStr>| x.unwrap_or_default().to_string_lossy().into_owned();
        // CSV inside a file that is named as something else is a damaged file to the program that opens it.
        let ending = part(to.extension()).to_ascii_lowercase();
        if matches!(ending.as_str(), "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" | "json" | "jsonl" | "ndjson") {
            return Err(format!("{}: a .{ending} file cannot be written here, so nothing was written. Give the file the ending .csv or .parquet", to.display()));
        }
        // With the same ending, since that picks the kind.
        let half = to.with_file_name(format!(".{}.{}-{}.half.{}", part(to.file_stem()), std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), part(to.extension())));
        let done = self.again(|| self.write_once(sql, &half)).and_then(|done| std::fs::rename(&half, to).map(|()| done).map_err(|e| format!("{}: {e}", to.display())));
        if done.is_err() {
            let _ = std::fs::remove_file(&half);
        }
        done.map(|(n, notes)| (n, notes.into_iter().chain(self.told_of(sql)).collect()))
    }

    fn write_once(&self, sql: &str, to: &Path) -> Result<(usize, Vec<String>), String> {
        use datafusion::dataframe::DataFrameWriteOptions;
        let notes = self.no_letters(sql, self.over.as_ref())?;
        let at = literal(to)?;
        let at = at.as_str();
        let parquet = to.extension().is_some_and(|e| e.eq_ignore_ascii_case("parquet") || e.eq_ignore_ascii_case("pq"));
        let (ctx, q, at, reads) = (self.ctx.clone(), sql.trim().trim_end_matches(';').to_string(), at.to_string(), self.reads);
        let (kind, out) = self.wait(self.over.as_ref(), with_room(ctx, move |ctx| {
            let (q, at) = (q.clone(), at.clone());
            async move {
                let one = DataFrameWriteOptions::new().with_single_file_output(true);
                let d = ctx.sql_with_options(&q, reads).await?;
                let kind = std::sync::Arc::new(d.schema().as_arrow().clone());
                Ok::<_, datafusion::error::DataFusionError>((kind, if parquet { d.write_parquet(&at, one, None).await? } else { d.write_csv(&at, one, None).await? }))
            }
        }))?;
        let n = out.first().and_then(|b| b.column(0).as_any().downcast_ref::<datafusion::arrow::array::UInt64Array>().map(|a| a.value(0) as usize)).unwrap_or(0);
        // The engine writes no file at all for an answer without rows. Its columns are an answer too.
        if n == 0 {
            let f = std::fs::File::create(to).map_err(|e| e.to_string())?;
            if parquet {
                datafusion::parquet::arrow::ArrowWriter::try_new(f, kind, None).and_then(|w| w.close()).map_err(plain)?;
            } else {
                use std::io::Write;
                let cell = |s: &str| if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
                writeln!(&f, "{}", kind.fields().iter().map(|f| cell(f.name())).collect::<Vec<_>>().join(",")).map_err(|e| e.to_string())?;
            }
        }
        Ok((n, notes))
    }
}

/// Whether a number of a column has more digits than a decimal number keeps: 9007199254740993 would be shown as ...992. Whole
/// numbers and exact decimals have them, such as cents. A quotient of decimals has many places after its point that nobody
/// measured, and stays a number.
fn loses(a: &ArrayRef, kind: &DataType) -> Result<bool, String> {
    let exact = kind.is_integer() || matches!(kind, DataType::Decimal128(_, places) | DataType::Decimal256(_, places) if *places <= 4);
    if !exact {
        return Ok(false);
    }
    // There and back again: what does not come back as it was cannot be shown as a number. One too large comes back as nothing.
    let back = cast(&cast(a, &DataType::Float64).map_err(plain)?, a.data_type()).map_err(plain)?;
    Ok(back.as_ref() != a.as_ref())
}

fn cells(parts: &[ArrayRef], kind: &DataType, rows: usize) -> Result<Cells, String> {
    let mut long = false;
    for a in parts {
        long = long || loses(a, kind)?;
    }
    if !long && (kind.is_numeric() || matches!(kind, DataType::Boolean)) {
        let mut v = Vec::with_capacity(rows);
        for a in parts {
            // A logger that keeps 40.1 in 32 bits means 40.1. Widened as it is, it is 40.099998474121094, and 0.1 is above a limit of 0.1.
            if let Some(p) = a.as_primitive_opt::<Float32Type>() {
                v.extend((0..p.len()).take(rows - v.len()).map(|i| if p.is_null(i) { f64::NAN } else { p.value(i).to_string().parse().unwrap_or(f64::from(p.value(i))) }));
                continue;
            }
            let a = cast(a, &DataType::Float64).map_err(plain)?;
            let p = a.as_primitive::<Float64Type>();
            v.extend((0..p.len()).take(rows - v.len()).map(|i| if p.is_null(i) { f64::NAN } else { p.value(i) }));
        }
        return Ok(Cells::Numbers(v));
    }
    let how = FormatOptions::default().with_display_error(true);
    let mut v = Vec::with_capacity(rows);
    for a in parts {
        let f = ArrayFormatter::try_new(a, &how).map_err(plain)?;
        v.extend((0..a.len()).take(rows - v.len()).map(|i| if a.is_null(i) { String::new() } else { f.value(i).to_string() }));
    }
    Ok(Cells::Words(v))
}

/// One cell of an answer as a spreadsheet keeps it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Empty,
    Number(f64),
    Text(String),
    Yes(bool),
    /// A date, as days since 30 December 1899.
    Day(f64),
    /// A date with a time of day and no time zone, as days since 30 December 1899.
    Moment(f64),
}

/// An answer row by row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rows {
    pub names: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    /// There were more rows than were asked for.
    pub more: bool,
    pub notes: Vec<String>,
}

/// Days from 30 December 1899 to 1 January 1970.
const TO_1970: f64 = 25_569.;

/// A spreadsheet counts 29 February 1900, which never was, and its calendar ends with the year 9999. A date outside of
/// that is kept as text.
fn counted(days: f64) -> bool {
    (61. ..2_958_466.).contains(&days)
}

/// Whether a whole or exact number has more digits than a spreadsheet keeps (15).
fn too_long(text: &str) -> bool {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').trim_end_matches('0').len() > 15
}

/// The first `take` cells of a part of a column. A number that a spreadsheet would change, a time finer than a
/// millisecond and a time with a zone stay the text that they are.
fn values(a: &ArrayRef, kind: &DataType, take: usize) -> Result<Vec<Value>, String> {
    let how = FormatOptions::default().with_display_error(true);
    let f = ArrayFormatter::try_new(a, &how).map_err(plain)?;
    let days = match kind {
        DataType::Date32 => Some(cast(a, &DataType::Int32).map_err(plain)?),
        DataType::Timestamp(_, None) => Some(cast(&cast(a, &DataType::Timestamp(TimeUnit::Microsecond, None)).map_err(plain)?, &DataType::Int64).map_err(plain)?),
        _ => None,
    };
    let exact = kind.is_integer() || matches!(kind, DataType::Decimal128(..) | DataType::Decimal256(..));
    Ok((0..take).map(|i| {
        if a.is_null(i) || matches!(kind, DataType::Null) {
            return Value::Empty;
        }
        if matches!(kind, DataType::Boolean) {
            return Value::Yes(a.as_boolean().value(i));
        }
        let text = f.value(i).to_string();
        match (kind, &days) {
            (DataType::Date32, Some(d)) => {
                let day = f64::from(d.as_primitive::<Int32Type>().value(i)) + TO_1970;
                if counted(day) { Value::Day(day) } else { Value::Text(text) }
            }
            (DataType::Timestamp(..), Some(d)) => {
                let day = d.as_primitive::<Int64Type>().value(i) as f64 / 86_400e6 + TO_1970;
                let fine = text.split_once('.').is_some_and(|(_, part)| part.trim_end_matches('0').len() > 3);
                if counted(day) && !fine { Value::Moment(day) } else { Value::Text(text) }
            }
            _ if kind.is_numeric() && !(exact && too_long(&text)) => text.parse::<f64>().ok().filter(|v| v.is_finite()).map_or(Value::Text(text), Value::Number),
            _ => Value::Text(text),
        }
    }).collect())
}

/// One question over files: the number of rows written to `to` and, in the lines after it, what has to be known about
/// them; or the first cell as text when there is no `to`, and in the lines after it what a person should know. Each call has its own engine, so questions that run beside
/// each other cannot get in each other's way. The question only reads, see [`Lake::only_reads`].
pub fn once(files: &[std::path::PathBuf], q: &str, to: Option<&Path>, over: &Over) -> Result<String, String> {
    once_by(files, q, to, over, |l, f| l.open(f.to_str().ok_or("its path has letters that cannot be used here")?).map(drop))
}

/// `once`, with each file made a table by `open`, so that the caller can read a text file with its own reader.
pub fn once_by(files: &[std::path::PathBuf], q: &str, to: Option<&Path>, over: &Over, open: impl Fn(&Lake, &Path) -> Result<(), String>) -> Result<String, String> {
    let l = Lake::new()?.only_reads().until(over.clone());
    for f in files {
        open(&l, f)?;
    }
    match to {
        Some(t) => l.write(q, t).map(|(n, notes)| std::iter::once(n.to_string()).chain(notes).collect::<Vec<_>>().join("\n")),
        // A check that compares letters where numbers were meant proves nothing.
        None => {
            let a = l.ask(q, 1)?;
            let hints = l.hints(q);
            let doubts: Vec<String> = a.notes.iter().filter(|n| !hints.contains(n)).cloned().collect();
            if !doubts.is_empty() {
                return Err(doubts.join("\n"));
            }
            let first = match a.columns.first() {
                Some(Column { cells: Cells::Numbers(v), kind, .. }) => v.first().map_or(String::new(), |n| if kind == "Boolean" { (*n == 1.).to_string() } else { n.to_string() }),
                // On one line: a cell of two lines is no "yes" with a remark.
                Some(Column { cells: Cells::Words(v), .. }) => v.first().map_or(String::new(), |w| w.replace(['\n', '\r'], " ")),
                None => String::new(),
            };
            Ok(std::iter::once(first).chain(hints).chain(a.remarks).collect::<Vec<_>>().join("\n"))
        }
    }
}

/// The line with the names of a text table, and whether Entropy wrote lines above it ("# entropy ..."), which are no part of the
/// table and are skipped. The engine skips every line that begins with #, so a row that begins with one would be gone without a
/// word: such a file is refused. In quotes the sign is part of the cell, and Entropy writes it so.
fn above(path: &Path) -> Result<(bool, String), String> {
    std::fs::File::open(path).map_or_else(|_| Ok((false, String::new())), |f| above_in(path, std::io::BufReader::new(f)))
}

/// [`above`] for the bytes of the file.
fn above_in(path: &Path, mut f: impl std::io::BufRead) -> Result<(bool, String), String> {
    let (mut noted, mut head, mut at, mut line) = (false, None::<String>, 0usize, vec![]);
    let mut first = String::new();
    loop {
        line.clear();
        if f.read_until(b'\n', &mut line).map_err(|e| format!("{}: {e}", path.display()))? == 0 {
            break;
        }
        at += 1;
        if at == 1 {
            first = String::from_utf8_lossy(&line).into_owned();
            if !line.starts_with(b"#") {
                return Ok((false, first));
            }
        }
        if head.is_none() && line.starts_with(b"# entropy ") {
            noted = true;
        } else if line.starts_with(b"#") {
            if noted {
                return Err(format!("{}: line {at} begins with #, like the lines that Entropy wrote on top, so it would be skipped as one. Put its first cell in quotes", path.display()));
            }
        } else if head.is_none() {
            if !noted {
                return Ok((false, first));
            }
            head = Some(String::from_utf8_lossy(&line).into_owned());
        }
    }
    Ok((noted, head.unwrap_or(first)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_tables_and_answer_questions() {
        let d = std::env::temp_dir().join(format!("quarter-query-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Flight log 12.csv"), "time;motor;amps\n0;a;1.5\n1;a;2.5\n2;b;\n3;b;4\n").unwrap();
        std::fs::write(d.join("names.jsonl"), "{\"motor\":\"a\",\"maker\":\"Acme\"}\n{\"motor\":\"b\",\"maker\":\"Other\"}\n").unwrap();
        let l = Lake::new().unwrap();
        let t = l.add(&d.join("Flight log 12.csv")).unwrap();
        assert_eq!(t.name, "flight_log_12");
        assert_eq!(t.columns.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["time", "motor", "amps"]);
        l.add(&d.join("names.jsonl")).unwrap();
        let a = l.ask("select n.maker, avg(f.amps) as mean, count(*) n from flight_log_12 f join names n on f.motor = n.motor group by n.maker order by 1;", 100).unwrap();
        assert_eq!(a.columns[0].cells, Cells::Words(vec!["Acme".into(), "Other".into()]));
        assert_eq!(a.columns[1].cells, Cells::Numbers(vec![2., 4.]));
        let a = l.ask("select * from flight_log_12 order by time", 3).unwrap();
        assert!(a.more && a.rows == 3);
        let Cells::Numbers(v) = &a.columns[2].cells else { panic!() };
        assert!(v[2].is_nan());
        // Written as Parquet, it is a table again with the same numbers.
        assert_eq!(l.write("select * from flight_log_12", &d.join("out.parquet")).unwrap().0, 4);
        l.add(&d.join("out.parquet")).unwrap();
        assert_eq!(l.ask("select sum(amps) s from out", 1).unwrap().columns[0].cells, Cells::Numbers(vec![8.]));
        let e = l.ask("select nothing from flight_log_12", 1).unwrap_err();
        assert!(e.contains("nothing") && !e.contains("Error during"), "{e}");
        assert!(l.ask("selct 1", 1).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// A question of a pipeline wrote any file with `copy`, past the check of the step's own output.
    #[test]
    fn a_question_from_a_file_cannot_write_or_open_files_by_itself() {
        let d = std::env::temp_dir().join(format!("quarter-query-reads-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (out, to) = (d.join("out.csv"), d.join("to.csv"));
        let over: Over = std::sync::Arc::new(|| false);
        let copy = format!("copy (select 1 as x) to '{}' stored as csv", out.display());
        for q in [copy.clone(), format!("explain analyze {copy}"), format!("create external table t stored as csv location '{}'", d.display()), "create view v as select 1".into(), "set datafusion.execution.batch_size = 1".into()] {
            for to in [None, Some(to.as_path())] {
                assert!(once(&[], &q, to, &over).is_err(), "{q}");
            }
        }
        assert!(!out.exists() && !to.exists());
        assert_eq!(once(&[], "select 1 as x", Some(&to), &over), Ok("1".into()));
        // The trap works: typed in the window, it writes.
        Lake::new().unwrap().ask(&copy, 1).unwrap();
        assert!(out.exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Cells that a window read are a table of their own: a title line, a row of units and decimal commas are not asked
    /// about again, and a blank cell is no value.
    #[test]
    fn cells_that_were_read_are_asked_as_they_are() {
        let l = Lake::new().unwrap();
        let cols = [
            Column { name: "force".into(), kind: "Float64".into(), cells: Cells::Numbers(vec![1.5, f64::NAN, 3.5]) },
            Column { name: "note".into(), kind: "Utf8".into(), cells: Cells::Words(vec!["a".into(), String::new(), "c".into()]) },
        ];
        let t = l.add_cells(Path::new("/x/Run 1.csv"), &cols).unwrap();
        assert_eq!((t.name.as_str(), t.columns.len()), ("run_1", 2));
        let a = l.ask("select force, note from run_1 order by force", 10).unwrap();
        let Cells::Numbers(v) = &a.columns[0].cells else { panic!() };
        assert_eq!(&v[..2], [1.5, 3.5]);
        assert!(v[2].is_nan());
        assert_eq!(l.ask("select count(note) n from run_1", 1).unwrap().columns[0].cells, Cells::Numbers(vec![2.]));
        // The same name again is a second table, never the first one written over.
        assert_eq!(l.add_cells(Path::new("/y/Run 1.csv"), &cols).unwrap().name, "run_1_2");
    }

    /// 3 failed of 100 is 0.03 and the median of 1 and 2 is 1.5, as DuckDB says too. The engine said 0 and 1 for a file, and
    /// 0.03 and 1.5 for the same table from the window, which hands over decimals.
    #[test]
    fn a_question_has_one_answer_for_whole_numbers_wherever_they_come_from() {
        let d = std::env::temp_dir().join(format!("quarter-query-whole-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("t.csv"), "failed,total\n1,40\n2,60\n").unwrap();
        let file = Lake::new().unwrap();
        file.add(&d.join("t.csv")).unwrap();
        let window = Lake::new().unwrap();
        let numbers = |n: &str, v: &[f64]| Column { name: n.into(), kind: "Float64".into(), cells: Cells::Numbers(v.to_vec()) };
        window.add_cells(Path::new("t.csv"), &[numbers("failed", &[1., 2.]), numbers("total", &[40., 60.])]).unwrap();
        for l in [&file, &window] {
            for (q, want) in [("sum(failed) / sum(total)", 0.03), ("median(failed)", 1.5), ("approx_median(failed)", 1.5), ("approx_percentile_cont(failed, 0.5)", 1.5), ("approx_percentile_cont(0.5) within group (order by failed)", 1.5), ("count(failed) / (count(*) * 4)", 0.25), ("max(total) / 8", 7.5), ("max(total) % 7", 4.), ("7.5 / 3", 2.5)] {
                assert_eq!(l.ask(&format!("select {q} as x from t"), 1).unwrap().columns[0].cells, Cells::Numbers(vec![want]), "{q}");
            }
            let a = l.ask("select total / 8, count(*) from t group by total / 8 order by total / 8", 9).unwrap();
            assert_eq!(a.columns[0].cells, Cells::Numbers(vec![5., 7.5]));
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    /// 100 / 100 = 1 and 101 / 100 = 1.01 are two groups here and one in PostgreSQL, and that is said. The answer can be trusted, so
    /// a check is passed. The whole part, a ratio under a limit and a division of decimals say nothing.
    #[test]
    fn a_group_by_a_quotient_of_whole_numbers_is_said() {
        let d = std::env::temp_dir().join(format!("quarter-query-quotient-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("t.csv"), "id,v\n100,1.5\n101,2.5\n").unwrap();
        let l = Lake::new().unwrap();
        l.add(&d.join("t.csv")).unwrap();
        let said = |q: &str| l.ask(q, 9).unwrap().notes.iter().any(|n| n.contains("floor(a / b)"));
        for q in ["select id / 100, count(*) from t group by id / 100", "select distinct id / 100 from t", "select count(*) from t where id / 100 = 1"] {
            assert!(said(q), "{q}");
        }
        for q in ["select floor(id / 100), count(*) from t group by floor(id / 100)", "select count(*) from t where floor(id / 100) = 1", "select max(id) / 100 < 2 from t", "select v / 2, count(*) from t group by v / 2", "select count(*) from t where cast(id as double) / cast(100 as double) = 1"] {
            assert!(!said(q), "{q}");
        }
        let over: Over = std::sync::Arc::new(|| false);
        let passed = once(&[d.join("t.csv")], "select count(*) = 1 from t where id / 100 = 1", None, &over).unwrap();
        assert!(passed.starts_with("true\n") && passed.contains("floor(a / b)"), "{passed}");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// 2^53 + 1 = 9007199254740993 is the first whole number that a decimal number does not keep. It was shown as ...992, and an
    /// export of the same answer had ...993. Shorter ones stay numbers.
    #[test]
    fn a_long_whole_number_is_shown_with_every_digit() {
        let d = std::env::temp_dir().join(format!("quarter-query-long-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let l = Lake::new().unwrap();
        l.write("select 9007199254740993 as id, 5 as n union all select 9007199254740992, 6", &d.join("ids.parquet")).unwrap();
        l.add(&d.join("ids.parquet")).unwrap();
        let first = |q: &str| l.ask(q, 9).unwrap().columns[0].cells.clone();
        assert_eq!(first("select id from ids order by n"), Cells::Words(vec!["9007199254740993".into(), "9007199254740992".into()]));
        assert_eq!(first("select n from ids order by n"), Cells::Numbers(vec![5., 6.]));
        assert_eq!(first("select id from ids where n = 6"), Cells::Numbers(vec![9_007_199_254_740_992.]));
        // Cents that are added past it: 9007199254740992 + 5 + 6 = 9007199254741003.
        assert_eq!(first("select 9007199254740992 + sum(n) as s from ids"), Cells::Words(vec!["9007199254741003".into()]));
        assert_eq!(first("select cast('90071992547409.93' as decimal(20, 2)) as s"), Cells::Words(vec!["90071992547409.93".into()]));
        assert_eq!(first("select cast('12.50' as decimal(20, 2)) as s"), Cells::Numbers(vec![12.5]));
        // A quotient of exact decimals is a number.
        assert!(matches!(first("select cast(1 as decimal(20, 2)) / cast(3 as decimal(20, 2)) as s"), Cells::Numbers(_)));
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Runs `f` on another thread and fails when it has not answered within 10 seconds.
    fn answered<T: Send + 'static>(what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || _ = tx.send(f()));
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or_else(|_| panic!("{what}: no answer within 10 seconds"))
    }

    /// Stop ends a query of the engine and one that SQLite itself is stuck in, and the tables answer after it. The view
    /// gives 200 rows at once and then searches for a number below 0 for ever. The whole Lake is dropped inside the
    /// time limit, which waits for the thread that reads SQLite, so that thread has ended too.
    #[test]
    fn a_query_is_ended_when_it_is_told_to_and_the_tables_still_answer() {
        let d = std::env::temp_dir().join(format!("quarter-query-stop-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("forever.db");
        let _ = std::fs::remove_file(&db);
        rusqlite::Connection::open(&db).unwrap().execute_batch("create view forever as with recursive c(x) as (select 1 union all select x + 1 from c) select x as v from c where x <= 200 or x < 0;").unwrap();
        for question in ["select sum(value) from generate_series(1, 100000000000)", "select count(*) from forever"] {
            let db = db.clone();
            let (stopped, after) = answered(question, move || {
                let l = Lake::new().unwrap();
                l.open(db.to_str().unwrap()).unwrap();
                let start = Instant::now();
                let over: Over = std::sync::Arc::new(move || start.elapsed().as_millis() > 300);
                let stopped = l.ask_until(question, 1, &over);
                (stopped, l.ask("select 1 + 1 as n", 1).map(|a| a.columns[0].cells.clone()))
            });
            assert!(stopped.as_ref().is_err_and(|e| e.contains("ended")), "{question}: {stopped:?}");
            assert_eq!(after, Ok(Cells::Numbers(vec![2.])), "{question}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    /// A Parquet file or a SQLite file that was cut short is answered with a refusal, never waited for, and never read as a
    /// shorter table with no word about it.
    #[test]
    fn a_file_cut_short_is_answered_within_ten_seconds() {
        let d = std::env::temp_dir().join(format!("quarter-query-cut-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // Parquet, from a table of 20 000 rows.
        let l = Lake::new().unwrap();
        l.add_cells(Path::new("whole.csv"), &[Column { name: "v".into(), kind: "Float64".into(), cells: Cells::Numbers((0..20_000).map(f64::from).collect()) }]).unwrap();
        l.write("select * from whole", &d.join("whole.parquet")).unwrap();
        let bytes = std::fs::read(d.join("whole.parquet")).unwrap();
        for (name, keep) in [("half", bytes.len() / 2), ("no-footer", bytes.len() - 4), ("eight", 8)] {
            let at = d.join(format!("{name}.parquet"));
            std::fs::write(&at, &bytes[..keep]).unwrap();
            let out = answered("a Parquet file cut short", move || { let l = Lake::new().unwrap(); l.open(at.to_str().unwrap()).and_then(|t| l.ask(&format!("select count(*) n from {}", t[0].name), 1)) });
            assert!(out.is_err(), "{name}: a Parquet file cut short was read as a table: {out:?}");
        }
        // SQLite, from a table of 20 000 rows.
        let db = d.join("whole.db");
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch("create table t(v integer, w text);").unwrap();
            c.execute_batch(&format!("begin; {} commit;", (0..20_000).map(|i| format!("insert into t values({i}, 'row {i}');")).collect::<String>())).unwrap();
        }
        let bytes = std::fs::read(&db).unwrap();
        for (name, keep) in [("half", bytes.len() / 2), ("header-only", 100), ("page", 4096)] {
            let at = d.join(format!("{name}.db"));
            std::fs::write(&at, &bytes[..keep]).unwrap();
            let out = answered("a SQLite file cut short", move || { let l = Lake::new().unwrap(); l.open(at.to_str().unwrap()).and_then(|t| l.ask(&format!("select count(*) n from {}", t[0].name), 1)) });
            assert!(out.is_err(), "{name}: a SQLite file cut short was read as a table with {:?} rows", out.as_ref().map(|a| a.columns[0].cells.clone()));
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
