//! Questions in SQL over the files that are open. An answer is a table like any other: it can be drawn, fitted and
//! asked again.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use entropy::offers::{self, Known};
use gpui::{Context, Div, Entity, FontWeight, Role, SharedString, UniformListScrollHandle, div, prelude::*, px, relative, uniform_list};
use quarter_kit::FollowsFocus;
use quarter_kit::area::{Area, AreaEvent, Offer, Offers, Tongue};
use quarter_kit::inputs::Inputs;
use quarter_kit::{BarState, Kind, button, c, icon, icon_button, scrollbar, small_title};
use quarter_query::Lake;

use crate::fresh::Basis;
use crate::state::{Entropy, Table, WHOLE, columnar, held};

#[derive(Default)]
pub struct Desk {
    lake: Option<Result<Arc<Lake>, String>>,
    /// Files as tables to ask.
    pub tables: Vec<quarter_query::Table>,
    /// The same for the list that is offered while somebody writes a question.
    known: Rc<RefCell<Vec<Known>>>,
    unfolded: Vec<String>,
    /// Questions that were asked before, the newest first.
    pub before: Vec<String>,
    /// Where the address of a server is written, when it is asked for.
    pub address: Option<Entity<Area>>,
    /// Servers that were open once, without passwords.
    servers: Vec<String>,
    /// An address that was typed and put aside.
    draft: String,
    /// The tables of the databases that are open, and whether each is of a file on this computer (SQLite) or of a server.
    bases: std::collections::HashMap<String, bool>,
    /// The SQLite file that a table of a database is in.
    inside: std::collections::HashMap<String, PathBuf>,
    /// The table that each file became.
    files: std::collections::HashMap<PathBuf, String>,
    /// Each file as it was before that table was made of it. A text file is not read again when it is asked.
    made: std::collections::HashMap<PathBuf, Inputs>,
    /// Of each text file that is not what was measured, or was not read whole: what Entropy changed in it, and what was not read.
    marks: std::collections::HashMap<PathBuf, (Option<String>, Option<String>)>,
    /// The table that each example became, by the id of the example.
    examples: std::collections::HashMap<&'static str, String>,
}

pub use entropy::offers::quoted;

/// Rows that an answer shows at most.
const MOST: usize = 100_000;

/// Rows that are shown of a table of a server when it is opened.
const FIRST: usize = 1000;

pub use entropy::sheet::answer as sheet;

impl Desk {
    /// More tables to ask.
    pub fn add(&mut self, t: impl IntoIterator<Item = quarter_query::Table>) {
        self.tables.extend(t);
        self.offered();
    }

    fn offered(&self) {
        *self.known.borrow_mut() = self.tables.iter().map(|t| (t.name.clone(), t.columns.clone())).collect();
    }

    /// The table of a file, and the sheet that was read from it. `seen`: the file as it was before.
    pub fn add_file(&mut self, f: PathBuf, t: quarter_query::Table, read: Option<&entropy::sheet::Sheet>, seen: Inputs) {
        self.made.insert(f.clone(), seen);
        if let Some(mark) = read.map(|s| (s.changed.clone(), s.gap_words(&[]))).filter(|m| m.0.is_some() || m.1.is_some()) {
            self.marks.insert(f.clone(), mark);
        }
        self.files.insert(f, t.name.clone());
        self.add([t]);
    }

    /// The name of an example in SQL. It is made a table the first time, and keeps its name when its tab is opened again.
    pub fn example(&mut self, x: &'static entropy::sample::Sample, s: &entropy::sheet::Sheet) -> Option<String> {
        if let Some(n) = self.examples.get(x.id) {
            return Some(n.clone());
        }
        let l = self.lake().ok()?;
        let t = l.add_cells(std::path::Path::new(x.file), &s.query_columns()).ok()?;
        if s.holds_marks() {
            l.tell(&t.name, entropy::xlsx_out::MARKED.into());
        }
        entropy::flow::say_read(&l, &t.name, s);
        let name = t.name.clone();
        self.examples.insert(x.id, name.clone());
        self.add([t]);
        Some(name)
    }

    /// Lets go of the table of a file that is about to be read again, so that the new one has its name.
    pub fn forget(&mut self, f: &std::path::Path) {
        self.marks.remove(f);
        self.made.remove(f);
        let Some(name) = self.files.remove(f) else { return };
        if let Ok(l) = self.lake() {
            l.remove(&name);
        }
        self.tables.retain(|t| t.name != name);
        self.offered();
    }

    /// The tables of this question that only the engine reads. Each is made again before it is asked: the file may have
    /// grown, with types and columns that it did not have when it was opened.
    fn grown(&self, q: &str) -> Vec<(String, PathBuf)> {
        self.files.iter().filter(|(f, n)| columnar(f) && names(q, n)).map(|(f, n)| (n.clone(), f.clone())).collect()
    }

    /// What the answer to a question is read from: the text files as they were when their tables were made, the files that are read when it is
    /// asked, and the SQLite files, which are read then too. A server is no file, see [`Desk::asks_server`].
    fn reads(&self, q: &str) -> (Vec<Inputs>, Vec<PathBuf>, Vec<PathBuf>) {
        let made = self.files.iter().filter(|(f, n)| !columnar(f) && names(q, n)).filter_map(|(f, _)| self.made.get(f).cloned()).collect();
        let live = self.grown(q).into_iter().map(|g| g.1).collect();
        let mut bases: Vec<PathBuf> = self.inside.iter().filter(|(n, _)| names(q, n)).map(|(_, f)| f.clone()).collect();
        bases.sort();
        bases.dedup();
        (made, live, bases)
    }

    /// Whether a question names a table of a server.
    fn asks_server(&self, q: &str) -> bool {
        self.bases.iter().any(|(n, file)| !*file && names(q, n))
    }

    /// The table of a server whose first rows a question asks for, as opening the server does: its name in SQL.
    fn peek(&self, q: &str) -> Option<String> {
        let from = q.trim().trim_end_matches(';').trim_end().strip_prefix("select * from ")?.strip_suffix(&format!(" limit {FIRST}"))?;
        self.bases.iter().any(|(n, file)| !*file && quoted(n) == from).then(|| from.to_string())
    }

    /// The query that an empty tab offers. For a table of a server it is the one that opening the server asks, whose first rows are not judged.
    pub(crate) fn starter(&self, table: &str) -> String {
        format!("select * from {} limit {}", quoted(table), if self.bases.get(table) == Some(&false) { FIRST } else { 100 })
    }

    /// Whether a question is a whole table that the SQL engine reads from its source, as opening it asks for it: its name in SQL, and how many
    /// of its rows are shown at most. A text file, an example and a sheet of a workbook are none: a word such as OVER is no value in their
    /// tables, and would count as an empty cell.
    fn whole(&self, q: &str) -> Option<(String, usize)> {
        let from = q.trim().trim_end_matches(';').trim_end().strip_prefix("select * from ")?;
        let base = self.bases.iter().find(|b| quoted(b.0) == from).map(|b| if *b.1 { WHOLE } else { MOST });
        let most = base.or_else(|| self.files.iter().any(|(f, n)| columnar(f) && quoted(n) == from).then_some(WHOLE))?;
        Some((from.to_string(), most))
    }

    /// The text files that a question names. What their notes say goes on top of the file that is written from them.
    fn sources(&self, q: &str) -> Vec<PathBuf> {
        self.files.iter().filter(|(f, n)| !columnar(f) && !quarter_query::db::is_sqlite(f) && names(q, n)).map(|(f, _)| f.clone()).collect()
    }

    /// What an answer keeps of the files that its question names, since it is no better than they are.
    fn marks(&self, q: &str) -> (Option<String>, Vec<String>) {
        let all: Vec<&(Option<String>, Option<String>)> = self.sources(q).iter().filter_map(|f| self.marks.get(f)).collect();
        let changed: Vec<&str> = all.iter().filter_map(|m| m.0.as_deref()).collect();
        ((!changed.is_empty()).then(|| changed.join(" Then: ")), all.iter().filter_map(|m| m.1.as_ref()).map(|w| format!("A file that the query reads: {w}.")).collect())
    }

    /// Every file that a question names.
    fn read_by(&self, q: &str) -> Vec<PathBuf> {
        self.files.iter().filter(|(_, n)| names(q, n)).map(|(f, _)| f.clone()).collect()
    }

    fn renew(&mut self, fresh: Vec<quarter_query::Table>) {
        for t in fresh {
            if let Some(old) = self.tables.iter_mut().find(|o| o.name == t.name) {
                *old = t;
            }
        }
        self.offered();
    }

    /// What a box for questions offers while somebody writes in it.
    pub fn offers(&self) -> Offers {
        let known = self.known.clone();
        Rc::new(move |text, at, asked| offers::offers(&known.borrow(), text, at, asked).into_iter().map(|o| Offer { name: o.name, about: o.about, from: o.from, put: o.put, cursor: o.cursor }).collect())
    }

    /// The engine, started when it is first needed.
    pub fn lake(&mut self) -> Result<Arc<Lake>, String> {
        self.lake.get_or_insert_with(|| Lake::new().map(Arc::new)).clone()
    }
}

/// Whether two paths are one file: also through a link, and in other letter case on a disk that ignores it.
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (a.metadata(), b.metadata()) {
            return (a.dev(), a.ino()) == (b.dev(), b.ino());
        }
    }
    // A disk that cannot say where a path leads leaves the path itself. Windows ignores the case.
    let real = |p: &std::path::Path| {
        let p = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        if cfg!(windows) { PathBuf::from(p.to_string_lossy().to_lowercase()) } else { p }
    };
    real(a) == real(b)
}

/// Why nothing is written to `to`: it is one of the files that are open or read. The dialog asks before it replaces a file, and it does not
/// say that other sheets, formulas or lines that were not read would go.
pub(crate) fn not_over(to: &std::path::Path, open: &[PathBuf]) -> Option<String> {
    open.iter().any(|f| same_file(f, to)).then(|| format!("{} is open in Entropy or read by this query, and such a file is not written over. Choose another name", crate::state::name_of(to)))
}

/// Whether a question names a table: the name stands in it as a word of its own, in any case of its letters. A longer
/// word that only holds the name is another name.
fn names(question: &str, table: &str) -> bool {
    let (q, n) = (question.to_lowercase(), table.to_lowercase());
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    // Between quote signs, a quote sign of the name stands twice.
    [n.replace('"', "\"\""), n].iter().any(|n| {
        let (first, last) = (word(n.chars().next()), word(n.chars().next_back()));
        !n.is_empty()
            && q.char_indices().any(|(i, _)| {
                q[i..].starts_with(n.as_str()) && !(first && word(q[..i].chars().next_back())) && !(last && word(q[i + n.len()..].chars().next()))
            })
    })
}

fn queries_file() -> Option<std::path::PathBuf> {
    Some(quarter_kit::settings::quarter_dir()?.join("Entropy").join("queries.json"))
}

/// The queries that ran before, also in an earlier window.
/// Writes the queries that are kept. What cannot be written is not said: the list is a help, not a file of the person.
pub fn keep_queries(before: &[String]) {
    if let Some(f) = queries_file() {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, serde_json::json!(before).to_string());
    }
}

pub fn kept_queries() -> Vec<String> {
    queries_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn servers_file() -> Option<std::path::PathBuf> {
    Some(quarter_kit::settings::quarter_dir()?.join("Entropy").join("servers.json"))
}

impl Entropy {
    /// Shows the place for the address of a server, or takes it away.
    pub fn ask_server(&mut self, cx: &mut Context<Self>) {
        // The address stands beside the tables, which the start page, two lists and the boards do not show.
        let seen = !matches!(self.page, crate::state::Page::Home | crate::state::Page::Lists | crate::state::Page::Units | crate::state::Page::Clean | crate::state::Page::Analyses);
        if seen && let Some(a) = self.sql.address.take() {
            // It comes back with the next press, and is written to no file: it may have a password in it.
            self.sql.draft = a.read(cx).text().to_string();
        } else {
            if self.sql.address.is_none() {
                self.sql.servers = servers_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                let t = self.theme.clone();
                let a = cx.new(|cx| Area::new(if self.sql.draft.trim().is_empty() { self.sql.servers.first().map_or("", String::as_str) } else { &self.sql.draft }, "postgres://you@host/database", Tongue::Plain, t, cx));
                cx.subscribe(&a, |s: &mut Self, _, e, cx| if matches!(e, AreaEvent::Run) { s.connect(cx) }).detach();
                self.sql.address = Some(a);
            }
            if !seen {
                if self.tables.is_empty() {
                    self.new_question("", cx);
                } else {
                    self.page = crate::state::Page::Table;
                    self.draw(cx);
                }
            }
            self.want = self.sql.address.as_ref().map(|a| a.read(cx).focus.clone());
        }
        cx.notify();
    }

    pub fn connect(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.sql.address.as_ref().map(|a| a.read(cx).text().split_whitespace().collect::<String>()) else { return };
        if !quarter_query::db::is_server(&at) {
            return self.say("Enter an address such as postgres://you@host/database.", false, cx);
        }
        self.open_tables(at, cx);
    }

    /// Opens all the tables of a database: a SQLite file, or a server.
    pub fn open_tables(&mut self, at: String, cx: &mut Context<Self>) {
        self.jobs += 1;
        let lake = self.sql.lake();
        let place = at.clone();
        let work = cx.background_spawn(async move { lake.and_then(|l| l.open(&place)) });
        cx.spawn(async move |this, cx| {
            let out = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                let shown = quarter_query::db::without_password(&at);
                match out {
                    Ok(t) if t.is_empty() => s.say(format!("{shown} has no tables that you can read. Check the permissions of this user."), false, cx),
                    Ok(t) => {
                        if quarter_query::db::is_server(&at) {
                            s.sql.address = None;
                            s.sql.draft.clear();
                            s.sql.servers.retain(|x| *x != shown);
                            s.sql.servers.insert(0, shown);
                            s.sql.servers.truncate(8);
                            if let Some(f) = servers_file() {
                                let _ = f.parent().map(std::fs::create_dir_all);
                                let _ = std::fs::write(f, serde_json::json!(s.sql.servers).to_string());
                            }
                        }
                        // The first is shown, so that something is there to look at; the others wait at the left. A file is shown whole, as
                        // the command line reads it. A table of a server can be of any size.
                        let file = !quarter_query::db::is_server(&at);
                        let first = format!("select * from {}{}", quoted(&t[0].name), if file { String::new() } else { format!(" limit {FIRST}") });
                        s.sql.bases.extend(t.iter().map(|t| (t.name.clone(), file)));
                        if file {
                            s.sql.inside.extend(t.iter().map(|t| (t.name.clone(), PathBuf::from(&at))));
                        }
                        s.sql.add(t);
                        s.notice = None;
                        s.new_question(&first, cx);
                    }
                    Err(e) => s.say(format!("Could not open {shown}: {e}."), false, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Asks the question of a tab. The answer takes the place of the table in it, and what was drawn stays drawn when
    /// its columns are still there.
    /// Puts a query at the top of the kept list, which is written to its file.
    pub fn keep_query(&mut self, text: String) {
        self.sql.before.retain(|b| *b != text);
        self.sql.before.insert(0, text);
        self.sql.before.truncate(40);
        if let Some(f) = queries_file() {
            let _ = f.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(f, serde_json::json!(self.sql.before).to_string());
        }
    }

    /// Ends the query of a tab, when one is running. The tab keeps what it showed before.
    pub fn stop_query(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(stop) = self.tables.get(i).and_then(|t| t.stop.as_ref()) {
            stop.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    pub fn ask(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(area) = self.tables.get(i).and_then(|t| t.ask.clone()) else { return };
        let text = area.read(cx).text().trim().to_string();
        if text.is_empty() {
            return self.say(if self.sql.tables.is_empty() { "There is no table to query yet. Open a file or an example first." } else { "Type a query first. Every file that is open is a table in it." }, false, cx);
        }
        let Some(t) = self.tables.get_mut(i) else { return };
        if t.running {
            return;
        }
        t.running = true;
        let stop = Arc::new(AtomicBool::new(false));
        t.stop = Some(stop.clone());
        let over: quarter_query::Over = {
            let stop = stop.clone();
            Arc::new(move || stop.load(Ordering::Relaxed))
        };
        // The question that a Parquet or JSON file was opened with reads that file again, as opening it did: what was read
        // is held against the checks, and its bytes are the ones that a report cites.
        let again = t.path.clone().filter(|p| !t.first.is_empty() && text.trim() == t.first.trim() && columnar(p));
        // The column of the parts that was chosen in this tab stays while the tab shows its file.
        let part_by = t.part_by.clone().filter(|_| again.is_some());
        self.jobs += 1;
        let grown = self.sql.grown(&text);
        let whole = self.sql.whole(&text);
        let lake = self.sql.lake();
        // The first rows of a table: it is asked for more than those, so that the answer says whether there are more.
        let peek = self.sql.peek(&text);
        let q = peek.as_ref().map_or_else(|| text.clone(), |from| format!("select * from {from}"));
        let most = if peek.is_some() { FIRST } else { whole.as_ref().map_or(MOST, |w| w.1) };
        let server = self.sql.asks_server(&text);
        let (changed, damage) = self.sql.marks(&text);
        let (made, live, bases) = self.sql.reads(&text);
        let work = cx.background_spawn(async move {
            // Before anything is read, so that a change while the query runs is seen as one.
            let mut behind = again.as_ref().map_or_else(|| crate::fresh::Behind::of_answer(made, &live, &bases), |p| crate::fresh::Behind::of(p));
            let hash = again.as_ref().and_then(|p| quarter_report::sha256_file(p).ok());
            let mut fresh = vec![];
            let asked = lake.and_then(|l| {
                for (name, f) in &grown {
                    fresh.push(l.reload(name, f)?);
                }
                let a = l.ask_until(&q, most, &over)?;
                let mut s = sheet(&a);
                if peek.is_some() && a.more {
                    s.notes = vec![format!("Only the first {FIRST} rows are shown, so nothing is judged. For more rows, delete limit {FIRST} in the query and click Run.")];
                }
                // A whole table: its blank cells are named as the command line names them. For a query that a person wrote it is not known
                // what they were. A table that is not shown to its end gets no result, so its source is not read a second time.
                if let Some((from, _)) = whole.as_ref().filter(|_| !a.more) {
                    entropy::sheet::settle_blanks(&mut s, &a, &l, from);
                }
                Ok((a, s))
            });
            let asked = asked.map_err(|e| if stop.load(Ordering::Relaxed) { "The query was stopped. What is shown is from before it.".to_string() } else { e });
            // When it came, and not when it was asked: a query can take longer than its answer counts.
            behind.server = server.then(std::time::SystemTime::now);
            let out = asked.map(|(a, s)| {
                let s = entropy::sheet::Sheet { changed, damage, ..s };
                let (checks, parts, learned, listed, checked_by) = again.as_ref().map_or((None, None, false, None, None), |p| held(p, &s, part_by.as_deref()));
                (Table { checks, parts, learned, listed, checked_by, part_by, hash, behind, ..Table::new(String::new(), None, s) }, a.more, a.millis, a.notes.into_iter().chain(a.remarks).collect::<Vec<_>>())
            });
            (fresh, out)
        });
        cx.spawn(async move |this, cx| {
            let (fresh, out) = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                s.sql.renew(fresh);
                let Some(i) = s.tables.iter().position(|t| t.ask.as_ref() == Some(&area)) else { return };
                let t = &mut s.tables[i];
                (t.running, t.stop) = (false, None);
                // The question a text file was opened with: the window read that file with its own reader, which knows
                // title lines, a row of units and decimal commas, and holds its checks and what was not read. The SQL
                // engine takes the first line for the names, so its answer does not take the table's place.
                let same = !t.first.is_empty() && text.trim() == t.first.trim();
                // An example is the same: its units are in the window and not in the SQL engine.
                let example = crate::state::example_of(t).is_some();
                let own = same && (example || t.path.as_ref().is_some_and(|p| !columnar(p)));
                match out {
                    Ok(_) if own => t.said = Ok(format!("{} rows, {} columns, {}", t.sheet.rows, t.sheet.columns.len(), if example { "as opened" } else { "as read from the file" })),
                    Ok((n, more, ms, notes)) => {
                        let find = |k: usize| crate::fresh::same_column(&t.sheet, &n.sheet, k).filter(|i| n.sheet.columns[*i].numbers().is_some());
                        let kept: Vec<usize> = t.drawn.iter().filter_map(|k| find(*k)).collect();
                        let over = t.over.and_then(find).or(n.over);
                        // The column that was picked stays picked while the answer has it, with the limits that were typed for it.
                        let picked = find(t.picked);
                        let drawn = if kept.is_empty() { n.drawn.clone() } else { kept };
                        let said = Ok(format!("{}{} rows, {} columns, {ms} ms", n.sheet.rows, if more { "+" } else { "" }, n.sheet.columns.len()));
                        let (ask, name, path, first, hash) = (t.ask.take(), std::mem::take(&mut t.name), t.path.take(), std::mem::take(&mut t.first), t.hash.take());
                        // What was typed stays with a table that is no file, as the panel says. A reason was said of the rows of the answer
                        // before, and is none for another question.
                        let mut aside = std::mem::take(&mut t.aside);
                        if path.is_none() && t.book.is_none() {
                            if let Some(k) = t.sheet.columns.get(t.picked) {
                                aside.insert(k.name.clone(), std::mem::take(&mut t.typed));
                            }
                            if text.trim() != t.question.trim() {
                                aside.values_mut().for_each(|k| *k = k.without_reasons());
                            }
                        }
                        // Another question on a file or a sheet is no longer the file: its name says so, and a report does not cite
                        // the file's bytes for it.
                        let (name, path, hash) = if same || (path.is_none() && t.book.is_none() && !example) { (name, path, n.hash.clone().or(hash)) } else { (format!("Query on {name}"), None, None) };
                        // A tab that a query opened has no table yet when it is run first.
                        let again = text.trim() == t.question.trim() && !t.sheet.columns.is_empty();
                        let mut old = std::mem::replace(t, Table { ask, name, path, first, hash, aside, question: text.clone(), said, over, picked: picked.or(drawn.first().copied()).unwrap_or(0), drawn, ..n });
                        if again {
                            crate::fresh::asked_again(&mut old, t);
                        }
                        let by = t.groups.as_ref().map(|g| g.0);
                        // Of a file, what was typed is kept on this computer, and stands in the boxes again.
                        t.typed = crate::study::typed_before(t);
                        s.sql.before.retain(|b| *b != text);
                        s.sql.before.insert(0, text);
                        s.sql.before.truncate(40);
                        if let Some(f) = queries_file() {
                            let _ = f.parent().map(std::fs::create_dir_all);
                            let _ = std::fs::write(f, serde_json::json!(s.sql.before).to_string());
                        }
                        if let Some(by) = by {
                            s.group_tab(i, by, cx);
                        }
                        if s.front == i && s.tables[i].drawn.is_empty() {
                            s.show = crate::state::Show::Rows;
                        }
                        if !notes.is_empty() {
                            s.say(format!("{}.", notes.join(". ")), false, cx);
                        }
                    }
                    Err(e) => t.said = Err(e),
                }
                // A text file may have changed since its table was made: then this answer is an older one from the beginning.
                if s.tables[i].file().is_none() {
                    s.look_at_answer(i, cx);
                }
                s.draw(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// What an answer to this question rests on when it is saved: the tab in front, and every file that the question names.
    pub(crate) fn behind_answer(&self, q: &str) -> Basis {
        let read = self.sql.read_by(q);
        let mut all = self.table().map_or_else(|| Basis(vec![], vec![], None), |t| t.behind.basis());
        // A query is asked again when its answer is saved, so the age of what is shown does not matter. A table without one is saved as it is shown.
        if !q.is_empty() {
            all.2 = None;
        }
        all.0.push(Inputs::of(&read));
        // The tab of such a file knows it as it was when its table in SQL was made.
        all.0.extend(self.tables.iter().filter(|t| t.file().is_some_and(|f| read.iter().any(|r| r == f))).flat_map(|t| t.behind.basis().0));
        all
    }

    /// Writes the whole answer into a file: CSV, Parquet or an Excel workbook.
    pub fn write_sql(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(t) = self.table() else { return };
        let (q, file) = (t.question.clone(), t.path.clone());
        // Nothing in the file would say that the table has more rows, and it would be judged as the whole table.
        if t.sheet.cut && self.sql.peek(&q).is_some() {
            return self.say(format!("Not saved: these are only the first {FIRST} rows of the table. Delete limit {FIRST} in the query and click Run, then export the table."), false, cx);
        }
        // All rows were there when it was asked. The table may have more than the first ones by now, and the file is to hold all of them.
        let q = self.sql.peek(&q).map_or(q, |from| format!("select * from {from}"));
        // A table as it was opened or made is written whole, from what the window read: times as times, cells as they were
        // written, and each name with its unit. An example and a further sheet of a workbook are no file, so their tab names
        // them. What only the SQL engine reads may be shown in part, so it is asked again.
        let whole = Some(t).filter(|t| t.question.trim() == t.first.trim() && !t.sheet.columns.is_empty()).and_then(|t| {
            let at = match &t.path {
                Some(p) if columnar(p) || quarter_query::db::is_sqlite(p) => return None,
                Some(p) => p.clone(),
                None if t.first.is_empty() || crate::state::example_of(t).is_some() => PathBuf::from(&t.name),
                None => return None,
            };
            Some((at, t.source.clone().unwrap_or_else(|| t.sheet.clone())))
        }).filter(|(_, s)| !s.cut || q.is_empty());
        if whole.is_none() && q.is_empty() {
            return self.say("There is nothing to export yet. Run a query first.", false, cx);
        }
        let lake = match self.sql.lake() {
            Ok(l) => l,
            Err(e) => return self.say(format!("Not saved: the SQL engine did not start: {e}."), false, cx),
        };
        // The source is asked again, and it knows nothing of a unit that was changed on the screen.
        let units = self.table().map(|t| t.units.iter().map(|(c, u)| format!("{c} in {u}")).collect::<Vec<_>>().join(", ")).filter(|u| !u.is_empty()).map_or(String::new(), |u| format!(" Units are as in the source: {u}."));
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
        let dir = self.recent.first().and_then(|p| p.parent()).map_or(home, |p| p.to_path_buf());
        let table = self.table().map(|t| t.name.clone()).unwrap_or_default();
        // The type first, since it makes the ending, and then the name, from the table.
        let kind = window.prompt(gpui::PromptLevel::Info, "Save the answer as", Some("A CSV opens anywhere. Parquet keeps the type of each column. An Excel workbook holds up to 1,048,575 rows."), &[gpui::PromptButton::ok("CSV"), gpui::PromptButton::new("Parquet"), gpui::PromptButton::new("Excel"), gpui::PromptButton::cancel("Cancel")], cx);
        let grown = self.sql.grown(&q);
        let bases: Vec<quarter_query::Table> = self.sql.tables.iter().filter(|t| self.sql.bases.get(&t.name) == Some(&true)).cloned().collect();
        let from: Vec<PathBuf> = if whole.is_some() { file.into_iter().collect() } else { self.sql.sources(&q) };
        let mut read = self.sql.read_by(&q);
        read.extend(self.table().and_then(|t| t.file()).map(std::path::Path::to_path_buf));
        // The sheets of those that are open say what was not read of them.
        let open: Vec<_> = match &whole {
            Some((_, s)) => vec![Some(s.clone())],
            None => from.iter().map(|f| self.tables.iter().find(|t| t.path.as_ref() == Some(f)).map(|t| t.source.clone().unwrap_or_else(|| t.sheet.clone()))).collect(),
        };
        // A query's columns are named without units, so they are said beside the answer.
        let bare: Vec<String> = if whole.is_some() { vec![] } else { open.iter().flatten().flat_map(|s| s.columns.iter().filter(|c| !c.unit.is_empty() && !c.dates).map(|c| format!("{} in {}", c.name, c.unit))).collect() };
        let bare = if bare.is_empty() { String::new() } else { format!(" The column names of a query carry no unit. In the source: {}.", bare.join(", ")) };
        let mut basis = self.behind_answer(&q);
        cx.spawn(async move |this, cx| {
            let ext = match kind.await { Ok(0) => "csv", Ok(1) => "parquet", Ok(2) => "xlsx", _ => return };
            let Ok(asked) = this.update(cx, |_, cx| cx.prompt_for_new_path(&quarter_kit::save::dir(Some(&dir)), Some(&answer_file(&table, ext)))) else { return };
            let Ok(Ok(Some(to))) = asked.await else { return };
            let to = with_type(to, ext);
            quarter_kit::save::used(&to);
            let at = to.clone();
            let Ok(open_now) = this.update(cx, |s, _| s.open_files()) else { return };
            read.extend(open_now);
            let out = cx.background_spawn(async move {
                if let Some(why) = not_over(&at, &read).or_else(|| basis.moved()) {
                    return Err(why);
                }
                let gaps: Vec<String> = open.iter().enumerate().filter_map(|(i, s)| match s {
                    Some(s) => s.gap_words(&[]),
                    None => from.get(i).and_then(|f| entropy::tidy::gap_of(f)),
                }).collect();
                let gap = (!gaps.is_empty()).then(|| gaps.join(" "));
                // By the file that is written: a typed ending says the type, whichever button was pressed.
                let ext = at.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                if let Some(g) = gap.as_ref().filter(|_| ext != "csv") {
                    return Err(format!("a .{ext} file cannot hold the line that says the table was not read whole, so save it as CSV ({g})"));
                }
                let changed = whole.as_ref().and_then(|(_, s)| s.changed.clone());
                let (n, mut notes, as_text) = match whole {
                    None => {
                        for (name, f) in &grown {
                            let t = lake.reload(name, f)?;
                            entropy::flow::tell_marks(&lake, f, &q, &[t]);
                        }
                        // The tables of a SQLite file, which is no text.
                        entropy::flow::tell_marks(&lake, std::path::Path::new(""), &q, &bases);
                        let (n, notes) = entropy::xlsx_out::answer(&lake, &q, &at)?;
                        (n, notes, String::new())
                    }
                    Some((path, sheet)) => {
                        let (n, notes, as_text) = entropy::xlsx_out::whole(&sheet, &path, &at)?;
                        let as_text = if as_text.is_empty() { String::new() } else { format!(" Written as text, as the file has it: {}.", as_text.join(", ")) };
                        (n, notes, as_text)
                    }
                };
                // What Entropy changed in a table stays said in the file that is written from it.
                match entropy::tidy::carry_sheet(&from, changed.as_deref(), &at, gap.as_deref()) {
                    Ok(lost) => notes.extend(lost),
                    Err(e) => {
                        // A file without its note would pass for what was measured.
                        let _ = std::fs::remove_file(&at);
                        return Err(e);
                    }
                }
                if let Some(g) = gap {
                    notes.push(format!("The table was not read whole, and the top of the file says so: {g}"));
                }
                Ok::<_, String>((n, notes, as_text))
            })
            .await;
            this.update(cx, |s, cx| match out {
                Ok((n, notes, as_text)) => s.say(format!("{n} rows saved in {}.{units}{bare}{as_text}{}", to.display(), notes.iter().map(|n| format!(" {n}.")).collect::<String>()), notes.is_empty(), cx),
                Err(e) => s.say(format!("Not saved: {e}."), false, cx),
            })
            .ok();
        })
        .detach();
    }

    /// The files that can be asked, their columns, and what was asked before.
    pub fn explorer(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let d = &self.sql;
        quarter_kit::dock::region(t).flex().flex_col().flex_none().w(px(232.)).min_h_0()
            .child(div().flex().items_center().justify_between().px_3().pt_2().pb_1().child(small_title(t, "Tables")).child(div().flex_1()).child(icon_button(t, "sql-server", "link", "Connect to database", false, cx.listener(|s, _, _, cx| s.ask_server(cx)))).child(icon_button(t, "sql-open", "plus", "Open file", false, cx.listener(|s, _, _, cx| s.ask_open(cx)))))
            .children(d.address.clone().map(|a| div().flex().flex_col().gap_1p5().mx_2().mb_2().p_2().rounded_lg().bg(c(t.surface_sunken)).child(div().text_size(px(quarter_kit::scale::LABEL)).font_weight(FontWeight::MEDIUM).child("Address of the Postgres server")).child(div().rounded_md().bg(c(t.surface_hover)).px_1p5().py_1().overflow_hidden().child(a)).child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("The password comes from PGPASSWORD or your Postgres password file. Entropy only reads from the database and does not store the password.")).child(button(t, "server-go", "Connect", None, Kind::Primary, cx.listener(|s, _, _, cx| s.connect(cx))))))
            .child(div().id("sql-tables").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_1p5().pb_2()
                .when(d.tables.is_empty(), |x| x.child(div().px_1p5().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.45)).child("Open a CSV, Parquet, JSON or SQLite file, or connect to a Postgres server. Each table has a name in SQL. Tables from different files can be joined.")))
                .children(d.tables.iter().enumerate().map(|(i, x)| {
                    let (open, name, put) = (d.unfolded.contains(&x.name), x.name.clone(), x.name.clone());
                    div().flex().flex_col()
                        .child(quarter_kit::reach(t, div().id(("sql-t", i))).role(Role::TreeItem).aria_label(SharedString::from(name.clone())).flex().items_center().gap_1p5().h(px(27.)).px_1p5().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover)))
                            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 12., c(t.ink_3))).child(icon("database", 14., c(t.action))).child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name.clone())).child(icon_button(t, ("sql-go", i), "arrow-right", "Open in a tab", false, cx.listener(move |s, _, _, cx| { cx.stop_propagation(); let q = format!("select * from {}", quoted(&put)); s.new_question(&q, cx) })))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if s.sql.unfolded.contains(&name) { s.sql.unfolded.retain(|n| *n != name) } else { s.sql.unfolded.push(name.clone()) }
                                cx.notify();
                            })))
                        .when(open, |y| y.children(x.columns.iter().enumerate().map(|(k, (n, kind))| {
                            let write = quoted(n);
                            quarter_kit::reach(t, div().id(SharedString::from(format!("sql-c {i} {k}")))).role(Role::Button).aria_label(SharedString::from(n.clone())).flex().items_center().gap_2().h(px(23.)).pl(px(34.)).pr_1p5().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover))).child(div().flex_1().min_w_0().truncate().text_size(px(quarter_kit::scale::LABEL)).child(n.clone())).child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(offers::kind(kind)))
                                .on_click(cx.listener(move |s, _, _, cx| if let Some(a) = s.table().and_then(|t| t.ask.clone()) {
                                    a.update(cx, |a, cx| a.add(&write, cx));
                                    // The query that it went into is shown, also from a notebook or a pipeline.
                                    if s.page != crate::state::Page::Table {
                                        s.page = crate::state::Page::Table;
                                        s.draw(cx);
                                        cx.notify();
                                    }
                                }))
                        })))
                }))
                .when(!d.before.is_empty(), |x| x.child(div().pt_3().pb_1().px_1p5().child(small_title(t, "Recent queries"))).children(d.before.iter().take(12).enumerate().map(|(i, q)| {
                    let (one, whole) = (q.split_whitespace().collect::<Vec<_>>().join(" "), q.clone());
                    quarter_kit::reach(t, div().id(("sql-b", i))).role(Role::Button).aria_label(SharedString::from(one.clone())).h(px(24.)).px_1p5().flex().items_center().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover))).child(div().truncate().font_family(t.font_mono).text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_2)).child(one)).on_click(cx.listener(move |s, _, _, cx| s.new_question(&whole, cx)))
                }))))
    }

    /// Rows of a table: only those in sight are drawn, so it does not matter how many there are.
    pub fn rows(&self, n: usize, scroll: UniformListScrollHandle, bar: &Entity<BarState>, cx: &Context<Self>, cells: impl Fn(&Self, usize) -> Vec<(String, bool)> + 'static) -> Div {
        let t = self.theme.clone();
        let list = uniform_list("rows", n, cx.processor(move |s, range: std::ops::Range<usize>, _, _| {
            let t = &s.theme;
            range.map(|i| {
                let first = (64., div().flex().justify_end().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child((i + 1).to_string()).into_any_element());
                quarter_kit::pieces::table_row(t, i, std::iter::once(first).chain(cells(s, i).into_iter().map(|(text, number)| (0., div().w_full().flex().when(number, |d| d.justify_end()).font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).child(div().truncate().child(text)).into_any_element())))).w_full().h(px(30.))
            }).collect::<Vec<_>>()
        })).track_scroll(&scroll).size_full();
        div().relative().flex_1().min_h_0().child(list).child(scrollbar(&t, bar, scroll.0.borrow().base_handle.clone()))
    }

    /// The heads of the columns over the rows: name, unit, and which way they are sorted.
    pub fn grid(&self, id: &'static str, heads: Vec<(String, String, bool)>, sorted: Option<(usize, bool)>, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        quarter_kit::pieces::table_head(t, std::iter::once((64., div().into_any_element())).chain(heads.into_iter().enumerate().map(|(k, (name, unit, number))| {
            (0., quarter_kit::reach(t, div().id(SharedString::from(format!("{id} {k}")))).role(Role::ColumnHeader).aria_label(SharedString::from(name.clone())).w_full().h(px(30.)).flex().items_center().gap_1().rounded_md().when(number, |d| d.justify_end()).cursor_pointer().hover(|h| h.bg(c(t.surface_hover)))
                .child(div().truncate().child(name)).when(!unit.is_empty(), |d| d.child(div().flex_none().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(unit)))
                .when_some(sorted.filter(|s| s.0 == k), |d, s| d.child(quarter_kit::pieces::sorted(t, !s.1)))
                .on_click(cx.listener(move |s, _, _, cx| if id == "data" { s.sort(k, cx) }))
                .into_any_element())
        })))
    }
}

/// The name a saved answer is offered under: of the table, with the ending of the type that was chosen. A table that came
/// from a file is not offered under the name of that file, so that the source is never written over.
pub fn answer_file(table: &str, ext: &str) -> String {
    let slug = |s: &str| s.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let path = std::path::Path::new(table);
    let (stem, from_file) = (slug(&path.file_stem().unwrap_or_default().to_string_lossy()), path.extension().is_some());
    match (stem.is_empty(), from_file) {
        (true, _) => format!("answer.{ext}"),
        (false, true) => format!("{stem}-answer.{ext}"),
        (false, false) => format!("{stem}.{ext}"),
    }
}

/// The path with the ending of the type that was chosen, unless the person typed the ending of one of the three types.
pub fn with_type(path: std::path::PathBuf, ext: &str) -> std::path::PathBuf {
    quarter_kit::save::with_one_of(path, &["csv", "parquet", "xlsx"], ext)
}

#[cfg(test)]
mod name_tests {
    use std::path::PathBuf;

    use super::{answer_file, not_over, with_type};

    /// A link to an open file, and its name in other letters on a disk that ignores them, are that file.
    #[test]
    fn an_open_file_is_known_by_another_name() {
        let dir = std::env::temp_dir().join(format!("entropy-same-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (file, other) = (dir.join("runs.csv"), dir.join("other.csv"));
        std::fs::write(&file, "a\n1\n").unwrap();
        std::fs::write(&other, "a\n1\n").unwrap();
        let open = [file.clone()];
        assert!(not_over(&file, &open).is_some_and(|w| w.contains("runs.csv") && w.contains("Choose another name")));
        assert!(not_over(&other, &open).is_none(), "the same bytes in another file");
        assert!(not_over(&dir.join("new.csv"), &open).is_none());
        std::fs::hard_link(&file, dir.join("hard.csv")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&file, dir.join("soft.csv")).unwrap();
            assert!(not_over(&dir.join("soft.csv"), &open).is_some());
            assert!(not_over(&dir.join("hard.csv"), &open).is_some());
        }
        let loud = dir.join("RUNS.CSV");
        assert_eq!(not_over(&loud, &open).is_some(), loud.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_answer_is_offered_under_the_name_of_its_table_with_the_ending_of_its_type() {
        assert_eq!(answer_file("Query 1", "csv"), "query-1.csv");
        assert_eq!(answer_file("motors.csv", "parquet"), "motors-answer.parquet");
        assert_eq!(answer_file("", "csv"), "answer.csv");
        assert_eq!(with_type(PathBuf::from("/a/b"), "csv"), PathBuf::from("/a/b.csv"));
        assert_eq!(with_type(PathBuf::from("/a/b.PARQUET"), "csv"), PathBuf::from("/a/b.PARQUET"), "the ending that was typed says the type");
        assert_eq!(with_type(PathBuf::from("/a/b.v2"), "parquet"), PathBuf::from("/a/b.v2.parquet"));
        assert_eq!(answer_file("motors.csv", "xlsx"), "motors-answer.xlsx");
        assert_eq!(with_type(PathBuf::from("/a/b"), "xlsx"), PathBuf::from("/a/b.xlsx"));
    }
}
#[cfg(test)]
mod table_name_tests {
    use super::names;

    #[test]
    fn a_table_is_named_by_a_whole_word_only() {
        // "s" and "a" are letters of "select", "amps" and "as", and none of them is that table.
        assert!(!names("select amps as x from log", "s"));
        assert!(!names("select amps as x from log", "a"));
        assert!(!names("select * from log_2", "log"));
        assert!(!names("select * from catalog", "log"));
        for q in ["select * from log", "SELECT * FROM LOG;", "select log.v from\nlog", "select * from \"log\"", "select * from public.log where 1=1", "from (log)", "select * from log_2, log"] {
            assert!(names(q, "log"), "{q}");
        }
        assert!(names("select * from \"My Run.1\"", "My Run.1"));
        assert!(names("select * from \"a \"\"b\"\"\"", "a \"b\""));
        assert!(names("select * from \"(1)\"", "(1)"));
        assert!(names("select * from Messung", "messung"));
        assert!(!names("select * from log", ""));
    }
}

#[cfg(test)]
mod server_tests {
    use std::time::{Duration, SystemTime};

    use crate::first_open::{dir, open};
    use crate::state::{Entropy, Show};
    use crate::study::Sub;

    /// Opens a file of so many rows whose table in SQL, `volts`, stands for one of a server, and asks a query in a tab of its own.
    fn asked<'a>(name: &str, rows: usize, q: &str, cx: &'a mut gpui::TestAppContext) -> (std::path::PathBuf, gpui::Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        let d = dir(name);
        let f = d.join("volts.csv");
        std::fs::write(&f, std::iter::once("id,u\n".to_string()).chain((0..rows).map(|i| format!("{i},{}\n", 1 + i % 3))).collect::<String>()).unwrap();
        let (s, cx) = open(vec![f], cx);
        s.update(cx, |s, cx| {
            s.sql.bases.insert("volts".into(), false);
            s.new_question(q, cx);
        });
        cx.run_until_parked();
        (d, s, cx)
    }

    /// A result from a server was a PASS for as long as its tab was open. Run again also switched the capability off and forgot the subgroups.
    #[gpui::test]
    fn a_result_of_a_server_gets_old(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-old", 40, "select id, u from volts where u < 9", cx);
        s.update(cx, |s, cx| {
            s.show = Show::Plot;
            s.change(cx, |t| {
                (t.picked, t.cap_on) = (1, true);
                t.choose(Sub::Size(4));
            });
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("0".into(), "9".into()));
        });
        cx.run_until_parked();
        let later = |secs: u64, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| {
                let i = s.front;
                s.tables[i].behind.server = SystemTime::now().checked_sub(Duration::from_secs(secs));
                s.look_at_files(false, cx);
                let old = s.tables[i].behind.old.clone();
                (old, s.tables[i].cap.as_ref().is_some_and(|c| c.is_ok()), s.may_write(cx))
            })
        };
        assert!(s.read_with(cx, |s, _| s.tables[s.front].behind.server.is_some() && s.tables[0].behind.server.is_none()));
        assert_eq!(later(9 * 60, cx), (None, true, true));
        let why = "This result came from a server more than 10 minutes ago, and Entropy cannot see changes there. Click Run to query again";
        assert_eq!(later(10 * 60 + 1, cx), (Some(why.into()), false, false));
        s.update(cx, |s, cx| s.ask(s.front, cx));
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            assert!(t.behind.old.is_none() && t.cap_on && t.sub == Sub::Size(4), "{:?}", t.behind.old);
            assert_eq!((t.typed.least.as_str(), t.typed.most.as_str()), ("0", "9"));
            assert!(t.cap.as_ref().is_some_and(|c| c.is_ok()), "{:?}", t.cap);
        });
        let _ = std::fs::remove_dir_all(d);
    }

    /// A join gives two columns u. Run again took the first one for the second, with the capability on and the limits that were typed.
    #[gpui::test]
    fn run_again_keeps_the_second_of_two_columns_of_one_name(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-join", 40, "select * from volts a join (select id, u + 10 as u from volts) b on a.id = b.id", cx);
        assert_eq!(s.read_with(cx, |s, _| s.tables[s.front].sheet.columns.iter().map(|k| k.name.clone()).collect::<Vec<_>>()), ["id", "u", "id", "u"]);
        s.update(cx, |s, cx| {
            s.show = Show::Plot;
            s.change(cx, |t| (t.picked, t.cap_on) = (3, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("0".into(), "9".into()));
        });
        cx.run_until_parked();
        s.update(cx, |s, cx| s.ask(s.front, cx));
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            assert!(t.picked == 3 && t.cap_on && t.typed.most == "9");
            assert!(t.cap.as_ref().is_some_and(|c| c.as_ref().is_ok_and(|c| c.mean > 10.)), "{:?}", t.cap);
        });
        let _ = std::fs::remove_dir_all(d);
    }

    /// A table of a server opens with its first 1000 rows. Those passed as if they were the table.
    #[gpui::test]
    fn the_first_rows_of_a_table_of_a_server_are_not_judged(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-first", 1200, "select * from volts limit 1000", cx);
        let seen = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            (t.sheet.rows, t.sheet.cut, t.sheet.notes.iter().any(|n| n.contains("delete limit 1000 in the query")), Entropy::whole(t, &[1]).err())
        });
        assert_eq!(seen(&s, cx), (1000, true, true, Some("only the first 1000 rows were read, so nothing was judged".into())));
        // Exported they would be a file of their own, which passes as a whole table.
        s.update_in(cx, |s, w, cx| s.command("file.save-answer", w, cx));
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        assert!(s.read_with(cx, |s, _| s.notice.as_ref().is_some_and(|n| n.0.starts_with("Not saved: these are only the first 1000 rows"))));
        // The whole table, and a table that has no more rows than are shown.
        s.update(cx, |s, cx| s.new_question("select * from volts", cx));
        cx.run_until_parked();
        assert_eq!(seen(&s, cx), (1200, false, false, None));
        let text = crate::first_open::export(&s, &d.join("all.csv"), cx);
        assert_eq!(text.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).count(), 1200);
        let _ = std::fs::remove_dir_all(d);
    }

    /// The table had fewer rows than the first ones when it was opened, and more when it was exported. The file had the first ones only.
    #[gpui::test]
    fn a_table_of_a_server_that_grew_is_exported_whole(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-grew", 1200, "select * from volts limit 1000", cx);
        s.update(cx, |s, _| {
            let i = s.front;
            std::sync::Arc::make_mut(&mut s.tables[i].sheet).cut = false;
        });
        let text = crate::first_open::export(&s, &d.join("all.csv"), cx);
        assert_eq!(text.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).count(), 1200);
        // The server is asked for the file, so only a table without a query is as old as what is shown.
        s.read_with(cx, |s, _| assert!(s.behind_answer("select * from volts").2.is_none() && s.behind_answer("").2.is_some()));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The query that an empty tab offers asked for 100 rows of a table of a server, and those passed as if they were the table.
    #[gpui::test]
    fn the_offered_query_on_a_server_is_not_judged_in_part(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-offer", 1200, "", cx);
        crate::charts::tests::click("query-first", cx);
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            assert_eq!((t.question.as_str(), t.sheet.rows, t.sheet.cut), ("select * from volts limit 1000", 1000, true));
        });
        let _ = std::fs::remove_dir_all(d);
    }

    #[gpui::test]
    fn a_small_table_of_a_server_is_read_whole(cx: &mut gpui::TestAppContext) {
        let (d, s, cx) = asked("server-small", 1000, "select * from volts limit 1000", cx);
        s.read_with(cx, |s, _| assert_eq!((s.tables[1].sheet.rows, s.tables[1].sheet.cut), (1000, false)));
        let _ = std::fs::remove_dir_all(d);
    }
}
