//! The answers of a tab rest on its file and on checks.toml. When one of them changes on disk the answer goes at once, the file is read again
//! by itself, and the tab keeps what a person did in it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use entropy::rules::{self, FILE, Finding};
use entropy::sheet::Sheet;
use entropy::stats;
use gpui::{AppContext as _, Context, Window};
use quarter_kit::inputs::{EVERY, Inputs, Look, Moved, say};

use crate::state::{Entropy, Table, columnar, name_of};

/// So many minutes the answer of a query on a server counts. Entropy cannot see there whether a row changed.
const SERVER: u64 = 10;

/// The files behind the answers of a tab, and whether the answers are still of them.
#[derive(Debug, Clone, Default)]
pub struct Behind {
    inputs: Inputs,
    /// The file alone, without its checks, as it was before it was read. An answer in SQL that was made from it rests on no checks.
    own: Inputs,
    /// For the answer of a query, which has no file of its own: the files that it was read from, and the journals of the databases among them.
    read: Vec<Inputs>,
    journals: Vec<Journal>,
    /// For the answer of a query that names a table of a server: when it came.
    pub(crate) server: Option<SystemTime>,
    /// It is `old` only because it came from a server too long ago.
    aged: bool,
    /// Why nothing counts at the moment, in words without a full stop at the end. None: what is shown is what the files say.
    pub old: Option<String>,
    /// The values in the tab are not those of the file any more, so it has to be read again before anything counts.
    unread: bool,
    reading: bool,
    /// The file could not be opened when it was read last, as when Excel or a virus scanner holds it. Then it is tried again at each look. One
    /// that was read and not understood is not, until it changes.
    locked: bool,
    /// The same for the file when the checks were held against it last.
    pub shut: bool,
    /// The file of saved control limits that the chart is judged by. The chart reads it anew each time it is made, so it only has to be made again.
    limits: Option<Limits>,
}

#[derive(Debug, Clone)]
struct Limits {
    at: PathBuf,
    inputs: Inputs,
    locked: bool,
}

/// What another program wrote into a SQLite file can stand for long in the journal beside it before it is in the file itself.
#[derive(Debug, Clone)]
pub(crate) struct Journal {
    base: PathBuf,
    stamp: Option<(std::time::SystemTime, u64)>,
}

impl Journal {
    fn of(base: &Path) -> Journal {
        Journal { base: base.into(), stamp: Journal::now(base) }
    }

    /// An empty journal is as good as none: reading the database can leave one behind.
    fn now(base: &Path) -> Option<(std::time::SystemTime, u64)> {
        let mut at = base.as_os_str().to_owned();
        at.push("-wal");
        let m = std::fs::metadata(PathBuf::from(at)).ok().filter(|m| m.len() > 0)?;
        Some((m.modified().ok()?, m.len()))
    }

    fn moved(&self) -> bool {
        Journal::now(&self.base) != self.stamp
    }
}

/// Whether a file can be opened and read now. One that is not there cannot.
pub(crate) fn opens(f: &Path) -> bool {
    std::fs::File::open(f).and_then(|mut f| f.read(&mut [0; 1])).is_ok()
}

/// The file itself, and every file of checks that could be for it: as far up as `entropy::rules::find_all` looks. One that is not there
/// counts when it appears.
fn files(f: &Path) -> Vec<PathBuf> {
    let mut all = vec![f.to_path_buf()];
    for dir in f.parent().into_iter().flat_map(Path::ancestors).take(4) {
        all.push(dir.join(FILE));
        if dir.join(".git").exists() {
            break;
        }
    }
    all
}

impl Behind {
    /// Of a file that is about to be read.
    pub fn of(f: &Path) -> Behind {
        Behind { inputs: Inputs::of(files(f)), own: Inputs::of([f]), ..Default::default() }
    }

    /// Of a query that is about to be asked. `made`: the text files, as they were when their tables in SQL were made. The engine reads the
    /// files in `live` and the databases in `bases` when it is asked, so what counts is how they are now.
    pub(crate) fn of_answer(made: Vec<Inputs>, live: &[PathBuf], bases: &[PathBuf]) -> Behind {
        let mut read = made;
        read.push(Inputs::of(live.iter().chain(bases)));
        Behind { read, journals: bases.iter().map(|b| Journal::of(b)).collect(), ..Default::default() }
    }

    /// For a table that is made from this one, such as the one with predictions: it gets old with the same files and the same server.
    pub(crate) fn passed_on(&self) -> Behind {
        Behind { read: self.read.clone(), journals: self.journals.clone(), server: self.server, ..Default::default() }
    }

    /// The file alone, as it was before it was read.
    pub(crate) fn own(&self) -> Inputs {
        self.own.clone()
    }

    /// The files of an answer that are others now than when it was made.
    fn answer_moved(&mut self) -> Vec<(PathBuf, Moved)> {
        let mut all: Vec<(PathBuf, Moved)> = self.read.iter_mut().flat_map(|i| match i.look_now() { Look::Same => vec![], Look::Moving(v) | Look::Settled(v) => v }).collect();
        for j in self.journals.iter().filter(|j| j.moved()) {
            if all.iter().all(|a| a.0 != j.base) {
                all.push((j.base.clone(), Moved::Changed));
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    /// The chart is about to be judged by this file of saved limits, or by none.
    pub(crate) fn judged_by(&mut self, f: Option<PathBuf>) {
        self.limits = f.map(|at| Limits { inputs: Inputs::of([&at]), locked: !opens(&at), at });
    }

    /// Whether the chart has to be made again because its saved limits are others now, or can be opened at last. It is said once.
    fn limits_moved(&mut self) -> bool {
        let moved = self.limits.as_mut().is_some_and(|l| l.inputs.look_now() != Look::Same || l.locked && opens(&l.at));
        if moved {
            self.limits = None;
        }
        moved
    }

    /// The files as they are now, for a last look before something that was made from them is written.
    pub(crate) fn basis(&self) -> Basis {
        Basis(std::iter::once(&self.inputs).chain(self.limits.as_ref().map(|l| &l.inputs)).chain(&self.read).cloned().collect(), self.journals.clone(), self.server)
    }
}

/// Whether an answer came from a server too long ago. A clock that was set back does not make it younger.
fn too_old(server: Option<SystemTime>) -> bool {
    server.is_some_and(|at| !at.elapsed().is_ok_and(|d| d < Duration::from_secs(SERVER * 60)))
}

/// The files that a report was made from, and when its values came from a server. The dialog for its name can stay open for long, and the tab
/// may have read the files again by then.
pub(crate) struct Basis(pub Vec<Inputs>, pub Vec<Journal>, pub Option<SystemTime>);

impl Basis {
    /// Why it may not be written any more, without a full stop at the end. None: the files are the same, and no server gave it too long ago.
    pub(crate) fn moved(&mut self) -> Option<String> {
        if too_old(self.2) {
            return Some(format!("What was to be saved came from a server more than {SERVER} minutes ago. Run the query again, then save it again"));
        }
        let mut all: Vec<(PathBuf, Moved)> = vec![];
        for m in self.0.iter_mut().flat_map(|i| match i.look_now() { Look::Same => vec![], Look::Moving(v) | Look::Settled(v) => v }) {
            // One file can be behind two parts of the answer.
            if all.iter().all(|a| a.0 != m.0) {
                all.push(m);
            }
        }
        for j in self.1.iter().filter(|j| j.moved()) {
            if all.iter().all(|a| a.0 != j.base) {
                all.push((j.base.clone(), Moved::Changed));
            }
        }
        (!all.is_empty()).then(|| format!("{} What was to be saved is about the older files. Save it again", say(&all)))
    }
}

/// What a look at the files asks for. The words say why.
#[derive(Debug, PartialEq)]
enum Next {
    Nothing,
    /// A file is being written: the answer goes, and nothing is read yet.
    Withdraw(String),
    /// The file is another one now.
    Read(String),
    /// The file is not there.
    Lost(String),
    /// The values are still those of the file, and the checks are others.
    Check(String),
}

fn next(look: &Look, file: &Path, unread: bool) -> Next {
    let words = |all: &[(PathBuf, Moved)]| Some(say(all).trim_end_matches('.').to_string()).filter(|w| !w.is_empty()).unwrap_or_else(|| "A file behind this result is being written".into());
    match look {
        Look::Same => Next::Nothing,
        Look::Moving(all) => Next::Withdraw(words(all)),
        Look::Settled(all) => match all.iter().find(|m| m.0 == file).map(|m| m.1) {
            Some(Moved::Gone) => Next::Lost(words(all)),
            Some(_) => Next::Read(words(all)),
            None if unread => Next::Read(words(all)),
            None => Next::Check(words(all)),
        },
    }
}

/// The charts and tests that are on.
fn switches(old: &Table, new: &mut Table) {
    (new.control_on, new.hist_on, new.cap_on, new.norm_on, new.mean_on, new.box_on) = (old.control_on, old.hist_on, old.cap_on, old.norm_on, old.mean_on, old.box_on);
    (new.hist_bins, new.bars_on, new.bars_mean, new.bars_order) = (old.hist_bins, old.bars_on, old.bars_mean, old.bars_order);
}

/// Where a column of an answer is in the next one. An answer with the same names has it at the same place. Otherwise its name has to be there
/// once in both: a join can give two columns of one name, and one of them is never taken for the other.
pub(crate) fn same_column(old: &Sheet, new: &Sheet, i: usize) -> Option<usize> {
    let name = &old.columns.get(i)?.name;
    if old.columns.iter().map(|k| &k.name).eq(new.columns.iter().map(|k| &k.name)) {
        return Some(i);
    }
    let once = |s: &Sheet| s.columns.iter().filter(|k| k.name == *name).count() == 1;
    if once(old) && once(new) { new.columns.iter().position(|k| k.name == *name) } else { None }
}

/// The same query was run again: the charts and tests that were on stay on when the same column is picked, and so do the subgroups. Subgroups
/// whose columns are not in the new answer are lost, and never become single readings.
pub(crate) fn asked_again(old: &mut Table, new: &mut Table) {
    if same_column(&old.sheet, &new.sheet, old.picked) == Some(new.picked) {
        switches(old, new);
        (new.model, new.keep_outliers) = (old.model, old.keep_outliers);
    }
    // The columns of a model are kept by their places. The models themselves were of the rows from before.
    if old.sheet.columns.iter().map(|k| &k.name).eq(new.sheet.columns.iter().map(|k| &k.name)) {
        new.learn = std::mem::take(&mut old.learn);
        new.learn.stale();
    }
    new.groups = old.groups.as_ref().and_then(|g| same_column(&old.sheet, &new.sheet, g.0)).map(|i| (i, None));
    new.sub = old.sub;
    if old.over.is_none() {
        (new.over, new.steps) = (None, vec![]);
    }
    crate::study::subgroups_again(old, new);
}

/// Puts what a person did in a tab into the same table as it is in the file now. Columns are found again by their names. A column that is gone
/// leaves the choice that a new table begins with.
fn carry(old: &mut Table, new: &mut Table) {
    let (was, now) = (old.sheet.clone(), new.sheet.clone());
    let find = |i: usize| {
        let name = &was.columns.get(i)?.name;
        // Two columns can have one name: then the place counts.
        if now.columns.get(i).is_some_and(|k| k.name == *name) { Some(i) } else { now.columns.iter().position(|k| k.name == *name) }
    };
    let numbers = |i: &usize| now.columns[*i].numbers().is_some();
    if let Some(i) = find(old.picked) {
        new.picked = i;
        new.typed = old.typed.clone();
    }
    new.over = match old.over {
        None => None,
        Some(i) => find(i).filter(numbers).or(new.over),
    };
    new.steps = new.over.and_then(|i| now.columns[i].numbers()).map(stats::steps).unwrap_or_default();
    let drawn: Vec<usize> = old.drawn.iter().filter_map(|i| find(*i)).filter(numbers).collect();
    if !drawn.is_empty() || old.drawn.is_empty() {
        new.drawn = drawn;
    }
    (new.model, new.keep_outliers) = (old.model, old.keep_outliers);
    new.sub = old.sub;
    if new.sub == crate::study::Sub::Row && entropy::subgroups::alike(&now, new.picked).is_empty() {
        new.sub = Default::default();
    }
    switches(old, new);
    new.sorted = old.sorted.and_then(|(i, down)| Some((find(i)?, down)));
    new.groups = old.groups.as_ref().and_then(|g| Some((find(g.0)?, None)));
    (new.part_by, new.parts_open, new.parts_pick) = (old.part_by.take(), old.parts_open, old.parts_pick);
    new.aside = std::mem::take(&mut old.aside);
    // The columns of a model are kept by their places.
    if was.columns.iter().map(|k| &k.name).eq(now.columns.iter().map(|k| &k.name)) {
        new.learn = std::mem::take(&mut old.learn);
        new.learn.stale();
    }
    for name in old.units.keys() {
        let shown = was.columns.iter().find(|k| k.name == *name).map(|k| k.unit.clone());
        if let (Some(shown), Some(i)) = (shown, now.columns.iter().position(|k| k.name == *name)) {
            Entropy::in_unit(new, i, &shown);
        }
    }
    // Columns across a row belong together by the units on the screen, so these have to be there first.
    crate::study::subgroups_again(old, new);
    // The box with the SQL, and a query that runs for it.
    (new.ask, new.running, new.stop) = (old.ask.take(), old.running, old.stop.take());
    if old.said.is_err() {
        new.said = old.said.clone();
    }
}

impl Table {
    /// Takes every answer away. Nothing is a pass until the files behind it were read again.
    fn withdraw(&mut self, why: String) {
        if let Some(Ok((_, all))) = &mut self.checks {
            *all = vec![Finding { column: None, rule: "the file is as it was read".into(), holds: false, not_checked: true, detail: format!("{why}."), rows: vec![] }];
        }
        if let Some(p) = self.parts.as_mut().filter(|_| self.behind.old.is_none()) {
            p.stale(&why);
        }
        // An answer that is on its way is one of the old files.
        self.check = None;
        self.behind.old = Some(why);
    }
}

/// Looks at the files behind the open tables, also while another window is in front: the answer can stand beside it on the screen, and one
/// look reads no file. It ends with the window.
pub(crate) fn keep_looking(window: &Window, cx: &mut Context<Entropy>) {
    cx.spawn_in(window, async move |this, cx| {
        loop {
            cx.background_executor().timer(EVERY).await;
            let there = cx.update(|_, app| this.update(app, |s, cx| s.look_at_files(false, cx)).is_ok());
            if !there.unwrap_or(false) {
                break;
            }
        }
    })
    .detach();
}

impl Entropy {
    /// Looks whether the files behind every tab, behind the two lists and behind the boards are those that were read. `now`: without waiting for a second look.
    pub(crate) fn look_at_files(&mut self, now: bool, cx: &mut Context<Self>) {
        for i in 0..self.tables.len() {
            self.look_at(i, now, cx);
        }
        self.look_at_lists(now, cx);
        self.look_at_boards(now, cx);
    }

    /// The same for one tab. True when something was different.
    fn look_at(&mut self, i: usize, now: bool, cx: &mut Context<Self>) -> bool {
        if self.tables.get_mut(i).is_some_and(|t| t.behind.limits_moved()) {
            self.show_again(i, cx);
        }
        let Some(t) = self.tables.get_mut(i) else { return false };
        let Some(f) = t.file().map(Path::to_path_buf) else { return self.look_at_answer(i, cx) };
        // What is being read is looked at when it is there.
        if t.behind.reading {
            return false;
        }
        let look = if now { t.behind.inputs.look_now() } else { t.behind.inputs.look() };
        match next(&look, &f, t.behind.unread) {
            Next::Nothing => {
                // Nothing changes on the disk when another program lets a file go, so one that could not be opened is tried again.
                if t.behind.unread {
                    if t.behind.locked && opens(&f) {
                        self.read_again(i, cx);
                    }
                } else if t.behind.old.is_none() && t.check.is_none() && (t.behind.shut || rules::unopened(&t.checked_by)) && opens(&f) && !rules::unopened(&rules::find_all(&f)) {
                    self.check_tab(i, cx);
                }
                return false;
            }
            Next::Withdraw(why) => t.withdraw(why),
            Next::Lost(why) => {
                t.withdraw(why.clone());
                t.behind.unread = true;
                if i == self.front {
                    self.say(format!("{why}. The tab shows the values from before."), false, cx);
                }
            }
            Next::Read(why) => {
                t.withdraw(why);
                self.read_again(i, cx);
            }
            Next::Check(why) => {
                t.withdraw(why.clone());
                t.behind.old = None;
                self.check_tab(i, cx);
                if i == self.front && self.notice.is_none() && look != Look::Settled(vec![]) {
                    self.say(format!("{why}. The checks were run again."), true, cx);
                }
            }
        }
        self.show_again(i, cx);
        true
    }

    /// The same for the answer of a query. A query can take long, and a person wrote it, so it is not asked again by itself. The answer stays on
    /// the screen as the one from before the change, and nothing of it counts until the query is run again.
    pub(crate) fn look_at_answer(&mut self, i: usize, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.tables.get_mut(i).filter(|t| t.behind.old.is_none()) else { return false };
        // A table with predictions was made from an answer, and has no query that could be run again.
        let made = t.question.is_empty();
        let run = if made { "Run the query again, then make the predictions again" } else { "Click Run to query again" };
        let moved = t.behind.answer_moved();
        if moved.is_empty() {
            if !too_old(t.behind.server) {
                return false;
            }
            t.withdraw(format!("This result came from a server more than {SERVER} minutes ago, and Entropy cannot see changes there. {run}"));
            t.behind.aged = true;
            self.show_again(i, cx);
            return true;
        }
        // A text file is read again by its own tab, and the query would read the older table when it has none.
        let shut: Vec<String> = {
            let bases: Vec<&PathBuf> = self.tables[i].behind.journals.iter().map(|j| &j.base).collect();
            moved.iter().map(|m| &m.0).filter(|f| !columnar(f) && !bases.contains(f) && self.tables.iter().all(|t| t.file() != Some(f.as_path()))).map(|f| name_of(f)).collect()
        };
        let then = if made || shut.is_empty() { run.to_string() } else { format!("Open {} again, then click Run", shut.join(" and ")) };
        self.tables[i].withdraw(format!("{} This result is from before the change. {then}", say(&moved)));
        self.show_again(i, cx);
        true
    }

    /// For a tab whose answers were taken away: looks now, and reads the file again when that is what is missing.
    pub(crate) fn look_again_at(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.look_at(i, true, cx) && self.tables.get(i).is_some_and(|t| t.behind.unread && !t.behind.reading) {
            self.read_again(i, cx);
        }
    }

    /// Runs the checks of every tab after Entropy itself wrote a file of them.
    pub(crate) fn check_files(&mut self, cx: &mut Context<Self>) {
        for i in 0..self.tables.len() {
            if !self.look_at(i, true, cx) {
                self.check_tab(i, cx);
            }
        }
    }

    /// Works out the answers again for the tab in front. Those of another tab are worked out when it comes to the front.
    fn show_again(&mut self, i: usize, cx: &mut Context<Self>) {
        if i == self.front {
            self.draw(cx);
        } else if let Some(t) = self.tables.get_mut(i) {
            (t.rules, t.control, t.cap, t.study, t.mean, t.norm, t.hist) = (None, None, None, None, None, None, None);
        }
        cx.notify();
    }

    /// Whether the result in front can be written or copied now. When its file is being read again it is not, and that is said.
    pub(crate) fn may_write(&mut self, cx: &mut Context<Self>) -> bool {
        self.look_at(self.front, true, cx);
        // The answer of a query is not read again by itself.
        if let Some(why) = self.table().filter(|t| t.file().is_none()).and_then(|t| t.behind.old.clone()) {
            self.say(format!("Nothing was written. {why}."), false, cx);
            return false;
        }
        let Some(why) = self.table().filter(|t| t.behind.reading).map(|t| t.behind.old.clone().unwrap_or_default()) else { return true };
        self.say(format!("{why}. It is being read again, so nothing was written. Try again when the new values are there."), false, cx);
        false
    }

    /// The same for a trained model. It is no result that passes, so the age of the answer of a server alone does not stop it: a click on Run
    /// would throw it away.
    pub(crate) fn may_write_model(&mut self, cx: &mut Context<Self>) -> bool {
        self.look_at(self.front, true, cx);
        if let Some(t) = self.tables.get_mut(self.front).filter(|t| t.behind.aged) {
            // The clock does not look at its files any more.
            t.behind.aged = t.behind.answer_moved().is_empty();
            if t.behind.aged {
                return true;
            }
        }
        self.may_write(cx)
    }

    /// The report, the workbook or the copied text of the table in front.
    pub(crate) fn save_table(&mut self, kind: quarter_kit::report::As, cx: &mut Context<Self>) {
        if self.may_write(cx) {
            self.write_table(kind, cx);
        }
    }

    /// Reads the file of a tab again, once for all the sheets of a workbook.
    fn read_again(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get(i) else { return };
        let Some(f) = t.file().map(Path::to_path_buf) else { return };
        let (book, why) = (t.book.is_some(), t.behind.old.clone().unwrap_or_default());
        for k in 0..self.tables.len() {
            let t = &mut self.tables[k];
            if t.file() != Some(f.as_path()) {
                continue;
            }
            if t.behind.old.is_none() {
                t.withdraw(why.clone());
            }
            (t.behind.unread, t.behind.reading) = (true, true);
            if k != self.front {
                self.show_again(k, cx);
            }
        }
        self.jobs += 1;
        // The table in SQL is made again too, under its name.
        let lake = (!book).then(|| {
            self.sql.forget(&f);
            self.sql.lake()
        });
        let path = f.clone();
        let work = cx.background_spawn(async move {
            let (mut behind, at, shut) = (Behind::of(&path), path.clone(), !opens(&path));
            let (tables, asked) = match lake {
                None => (Self::read_workbook(path), None),
                Some(lake) => {
                    let (table, asked) = Self::read_table(path, lake);
                    (table.map(|t| vec![t]), asked.ok())
                }
            };
            behind.locked = tables.is_err() && (shut || !opens(&at));
            (behind, tables, asked)
        });
        cx.spawn(async move |this, cx| {
            let (behind, tables, asked) = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                s.land(&f, &behind, tables, asked, cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The file was read again.
    fn land(&mut self, f: &Path, behind: &Behind, tables: Result<Vec<Table>, String>, asked: Option<quarter_query::Table>, cx: &mut Context<Self>) {
        let name = name_of(f);
        let question = asked.as_ref().map(|t| format!("select * from {}", crate::sql::quoted(&t.name))).unwrap_or_default();
        if let Some(t) = asked {
            self.sql.add_file(f.to_path_buf(), t, tables.as_ref().ok().and_then(|all| all.first()).map(|t| &*t.sheet), behind.own());
        }
        let mine: Vec<usize> = (0..self.tables.len()).filter(|i| self.tables[*i].behind.reading && self.tables[*i].file() == Some(f)).collect();
        let (mut all, failed) = match tables {
            Ok(all) => (all.into_iter().map(Some).collect::<Vec<_>>(), None),
            Err(_) if !f.exists() => (vec![], Some(format!("{name} is no longer there"))),
            Err(e) => (vec![], Some(format!("{name} could not be read again: {}{}", e.trim_end_matches('.'), if behind.locked { ". It is tried again by itself" } else { "" }))),
        };
        for i in mine {
            let sheet = self.tables[i].book.is_some().then(|| self.tables[i].sheet.table.clone());
            let new = all.iter_mut().find(|n| matches!(&**n, Some(n) if sheet.as_ref().is_none_or(|s| n.sheet.table == *s))).and_then(Option::take);
            if let Some(new) = new {
                self.renew(i, new, &question, cx);
            } else {
                let t = &mut self.tables[i];
                let why = failed.clone().unwrap_or_else(|| format!("The sheet \"{}\" is not in {name} any more", t.sheet.table));
                if failed.is_none() {
                    // Another sheet may stand for the file now.
                    t.path = None;
                }
                (t.behind.inputs, t.behind.unread, t.behind.reading, t.behind.locked) = (behind.inputs.clone(), true, false, behind.locked);
                t.withdraw(why.clone());
                if i == self.front {
                    self.say(format!("{why}. The tab shows the values from before."), false, cx);
                }
            }
            self.show_again(i, cx);
            // It may have changed while it was read.
            self.look_at(i, false, cx);
        }
        cx.notify();
    }

    /// Puts a table that was read again in the place of the old one.
    fn renew(&mut self, i: usize, mut new: Table, question: &str, cx: &mut Context<Self>) {
        let name = new.file().map(name_of).unwrap_or_default();
        // What else stands there is not about the file, and stays until it was read by a person.
        let mine = i == self.front && self.notice.as_ref().is_none_or(|n| n.0.starts_with(&name));
        let old = &mut self.tables[i];
        // The same bytes under another date: nothing in the tab changes.
        if new.hash.is_some() && new.hash == old.hash {
            (old.path, old.behind) = (new.path.take(), std::mem::take(&mut new.behind));
            if mine {
                self.notice = None;
            }
            return self.check_tab(i, cx);
        }
        let untouched = old.question.trim() == old.first.trim();
        if old.book.is_some() {
            (new.question, new.first) = (std::mem::take(&mut old.question), std::mem::take(&mut old.first));
        } else {
            new.first = question.into();
            new.question = if untouched { question.into() } else { old.question.clone() };
            // SQL that was typed and not run stays in its box.
            if let Some(a) = old.ask.clone().filter(|a| untouched && old.first != question && a.read(cx).text().trim() == old.first.trim()) {
                a.update(cx, |a, cx| a.set(question, cx));
            }
        }
        carry(old, &mut new);
        let (sorted, groups, chosen) = (new.sorted.is_some(), new.groups.as_ref().map(|g| g.0), new.part_by.is_some());
        if chosen {
            new.parts = None;
        }
        let lost = new.lost.as_ref().filter(|_| new.control_on || new.cap_on || new.hist_on).map(|l| l.why.clone());
        self.tables[i] = new;
        if chosen {
            self.check_tab(i, cx);
        }
        if sorted {
            self.put_in_order(i, cx);
        }
        if let Some(by) = groups {
            self.group_tab(i, by, cx);
        }
        if mine {
            match lost {
                Some(why) => self.say(format!("{name} changed on disk and was read again. Not checked: {why}."), false, cx),
                None => self.say(format!("{name} changed on disk and was read again."), true, cx),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_open::{dir, open};
    use crate::state::Show;

    fn at(names: &[(&str, Moved)]) -> Vec<(PathBuf, Moved)> {
        names.iter().map(|n| (PathBuf::from(n.0), n.1)).collect()
    }

    #[test]
    fn a_look_says_what_has_to_be_done() {
        let f = Path::new("d/lot.csv");
        let of = |look: Look, unread: bool| next(&look, f, unread);
        assert_eq!((of(Look::Same, false), of(Look::Same, true)), (Next::Nothing, Next::Nothing));
        assert_eq!(of(Look::Moving(at(&[("d/lot.csv", Moved::Changed)])), false), Next::Withdraw("lot.csv changed on disk".into()));
        assert_eq!(of(Look::Moving(vec![]), false), Next::Withdraw("A file behind this result is being written".into()));
        assert_eq!(of(Look::Settled(at(&[("d/lot.csv", Moved::Changed)])), false), Next::Read("lot.csv changed on disk".into()));
        assert_eq!(of(Look::Settled(at(&[("d/lot.csv", Moved::Gone)])), false), Next::Lost("lot.csv is no longer there".into()));
        assert_eq!(of(Look::Settled(at(&[("d/lot.csv", Moved::Back)])), true), Next::Read("lot.csv changed on disk".into()));
        // The checks changed. The values are still those of the file, but for a file that was gone.
        let checks = || Look::Settled(at(&[("d/checks.toml", Moved::Changed)]));
        assert_eq!((of(checks(), false), of(checks(), true)), (Next::Check("checks.toml changed on disk".into()), Next::Read("checks.toml changed on disk".into())));
    }

    #[test]
    fn every_file_of_checks_in_reach_is_looked_at() {
        let d = dir("reach");
        let deep = d.join("a/b/c/d/e");
        std::fs::create_dir_all(&deep).unwrap();
        let f = deep.join("lot.csv");
        let up = |n: usize| deep.ancestors().nth(n).unwrap().join(FILE);
        assert_eq!(files(&f), [f.clone(), up(0), up(1), up(2), up(3)]);
        std::fs::create_dir_all(d.join("a/b/c/d/.git")).unwrap();
        assert_eq!(files(&f), [f.clone(), up(0), up(1)]);
        let _ = std::fs::remove_dir_all(d);
    }

    fn table(text: &str) -> Table {
        Table::new("lot.csv".into(), None, Sheet::read(text.as_bytes()).unwrap())
    }

    /// The file has a new column in front, so every place is another one.
    #[test]
    fn what_was_done_in_a_tab_is_found_again_by_the_names() {
        let mut old = table("t (s),x (mm),y (mm),lot\n0,1,5,a\n1,2,6,a\n2,3,7,b\n");
        assert!(Entropy::in_unit(&mut old, 1, "cm"));
        (old.picked, old.over, old.drawn) = (2, Some(0), vec![2, 1]);
        (old.cap_on, old.hist_bins, old.sorted, old.groups, old.sub) = (true, Some(7), Some((1, true)), Some((3, None)), crate::study::Sub::Size(2));
        (old.typed.least, old.typed.left_out) = ("4".into(), "gauge was off".into());
        let mut new = table("n,t (s),x (mm),y (mm),lot\n1,0,10,5,a\n2,1,20,6,a\n3,2,30,9,b\n4,3,40,9,b\n");
        carry(&mut old, &mut new);
        assert_eq!((new.picked, new.over, new.drawn.as_slice()), (3, Some(1), [3, 2].as_slice()));
        assert_eq!((new.cap_on, new.hist_bins, new.sorted, new.groups.map(|g| g.0), new.sub), (true, Some(7), Some((2, true)), Some(4), crate::study::Sub::Size(2)));
        assert_eq!((new.typed.least.as_str(), new.typed.left_out.as_str()), ("4", "gauge was off"));
        // The unit on the screen stays, with the new numbers.
        assert_eq!(new.sheet.columns[2].unit, "cm");
        assert!(new.sheet.columns[2].numbers().unwrap().iter().zip([1., 2., 3., 4.]).all(|(a, b)| (a - b).abs() < 1e-9));
        assert_eq!(new.sheet.columns[3].numbers().unwrap(), [5., 6., 9., 9.]);
    }

    /// A join gives two columns of one name. Run again took the first one for the second, with the tests on, and that one could pass.
    #[test]
    fn a_query_again_never_takes_one_column_for_another_of_its_name() {
        let answer = |names: &[&str]| {
            let line = |k: usize| (0..names.len()).map(|i| (10 * i + k).to_string()).collect::<Vec<_>>().join(",");
            let head = (0..names.len()).map(|i| format!("c{i}")).collect::<Vec<_>>().join(",");
            let mut s = Sheet::read(format!("{head}\n{}\n{}\n{}\n", line(1), line(3), line(2)).as_bytes()).unwrap();
            for (c, n) in s.columns.iter_mut().zip(names) {
                c.name = (*n).to_string();
            }
            Table::new("Query 1".into(), None, s)
        };
        let mut old = answer(&["id", "u", "id", "u"]);
        (old.picked, old.cap_on, old.groups) = (3, true, Some((2, None)));
        let mut new = answer(&["id", "u", "id", "u"]);
        new.picked = 3;
        asked_again(&mut old, &mut new);
        assert!(new.cap_on && new.lost.is_none() && new.groups.as_ref().is_some_and(|g| g.0 == 2));
        // One more column: nothing says which u and which id they were.
        let mut new = answer(&["id", "u", "z", "id", "u"]);
        assert_eq!(same_column(&old.sheet, &new.sheet, 3), None);
        asked_again(&mut old, &mut new);
        assert!(!new.cap_on && new.groups.is_none());
        assert!(new.lost.as_ref().is_some_and(|l| l.why.starts_with("the column id gave the subgroups, and it is not sure any more")), "{:?}", new.lost);
        let mut next = answer(&["id", "u", "z", "id", "u"]);
        asked_again(&mut new, &mut next);
        assert!(next.groups.is_none() && next.lost.is_some(), "and it stays so when the query is run once more");
        // A name that is there once is found at any place.
        assert_eq!(same_column(&answer(&["a", "b"]).sheet, &answer(&["n", "b", "a"]).sheet, 0), Some(2));
        // Columns across a row with the same names once more are other subgroups.
        let mut old = answer(&["x1", "x2"]);
        (old.picked, old.sub) = (0, crate::study::Sub::Row);
        let mut new = answer(&["x1", "x2", "x1", "x2"]);
        new.picked = 0;
        asked_again(&mut old, &mut new);
        assert!(new.lost.is_some());
    }

    /// What gave the subgroups is not in the file any more: that is no reason to take single readings. When it is back, it gives them again.
    #[test]
    fn lost_subgroups_never_become_single_readings() {
        use crate::study::Sub;
        let rows = "a,1,2,3\na,2,3,4\nb,3,4,5\nb,5,4,6\n";
        let begin = |sub: Sub, by: Option<usize>| {
            let mut t = table(&format!("lot,x1,x2,x3\n{rows}"));
            (t.picked, t.sub, t.groups) = (1, sub, by.map(|g| (g, None)));
            (t.cap_on, t.hist_on, t.control_on) = (true, true, true);
            (t.typed.least, t.typed.most) = ("0".into(), "9".into());
            t
        };
        for (mut old, heading, word) in [
            (begin(Sub::Groups, Some(0)), "batch,x1,x2,x3", "the column lot gave the subgroups"),
            (begin(Sub::Row, None), "lot,x1,x2,y", "the subgroups were taken across x1, x2, x3"),
            // The picked column went, and the lots stand in its place.
            (begin(Sub::Row, None), "lot,a,x2,x3", "the subgroups were taken across x1, x2, x3"),
        ] {
            assert!(Entropy::taken(&old).is_ok_and(|x| x.split.is_some() || x.across.is_some()), "{heading}");
            let mut new = table(&format!("{heading}\n{rows}"));
            carry(&mut old, &mut new);
            let why = Entropy::taken(&new).err().unwrap();
            assert!(why.starts_with(word) && why.ends_with("Choose the subgroups again"), "{heading}: {why}");
            assert!(Entropy::control_of(&new).err().unwrap().starts_with("Not checked: "), "{heading}");
            if new.sheet.columns[new.picked].name == "x1" {
                assert_eq!(Entropy::cap_of(&new).err().unwrap(), why);
                let h = Entropy::hist_of(&new).unwrap();
                assert_eq!((h.held.as_ref(), h.cp, h.cpk), (Some(&why), None, None), "{heading}");
                // The next export is as the first one, and is judged as the first one.
                let mut back = table(&format!("lot,x1,x2,x3\n{rows}a,2,2,3\n"));
                carry(&mut new, &mut back);
                assert!(back.lost.is_none() && Entropy::taken(&back).is_ok_and(|x| x.split.is_some() || x.across.is_some()), "{heading}");
            }
        }
        // The lots go as well while another column is shown. Each loss is told, and each is made good by its own columns.
        let mut old = begin(Sub::Row, None);
        let mut new = table(&format!("lot,x1,x2,y\n{rows}"));
        carry(&mut old, &mut new);
        (new.picked, new.groups) = (3, Some((0, None)));
        crate::study::column_shown(&mut new);
        assert!(Entropy::taken(&new).is_ok_and(|x| x.split.is_some() && x.across.is_none()), "y has its lots");
        let mut less = table(&format!("batch,x1,x2,y\n{rows}"));
        carry(&mut new, &mut less);
        assert!(Entropy::taken(&less).err().unwrap().starts_with("the column lot gave the subgroups"));
        let mut lots = table(&format!("lot,x1,x2,y\n{rows}"));
        carry(&mut less, &mut lots);
        assert!(Entropy::taken(&lots).is_ok_and(|x| x.split.is_some() && x.across.is_none()));
        lots.picked = 1;
        crate::study::column_shown(&mut lots);
        assert!(Entropy::taken(&lots).err().unwrap().starts_with("the subgroups were taken across x1, x2, x3"));
        // Single readings and so many rows need no column.
        let mut old = begin(Sub::Size(2), None);
        let mut new = table(&format!("batch,x1,x2,x3\n{rows}"));
        carry(&mut old, &mut new);
        assert!(new.lost.is_none() && new.sub == Sub::Size(2));
    }

    #[test]
    fn a_column_that_is_gone_leaves_what_a_new_table_begins_with() {
        let mut old = table("t (s),x,y\n0,1,5\n1,2,6\n2,3,7\n");
        (old.picked, old.over, old.drawn, old.sorted) = (2, Some(2), vec![2], Some((2, false)));
        old.typed.least = "4".into();
        let mut new = table("t (s),x\n0,1\n1,2\n2,3\n");
        let (picked, over, drawn) = (new.picked, new.over, new.drawn.clone());
        carry(&mut old, &mut new);
        assert_eq!((new.picked, new.over, new.drawn, new.sorted), (picked, over, drawn, None));
        assert_eq!(new.typed.least, "", "limits of another column");
    }

    #[test]
    fn an_answer_that_is_withdrawn_is_neither_a_pass_nor_a_failure() {
        let mut t = table("t (s),x\n0,1\n1,2\n2,3\n");
        let good = Finding { column: Some("x".into()), rule: "x is at most 5".into(), holds: true, not_checked: false, detail: String::new(), rows: vec![] };
        t.checks = Some(Ok(("checks.toml".into(), vec![good])));
        (t.check, t.typed.least, t.typed.most) = (Some(3), "0".into(), "5".into());
        assert!(Entropy::whole(&t, &[1]).is_ok());
        t.withdraw("lot.csv changed on disk".into());
        let Some(Ok((_, all))) = &t.checks else { panic!("the checks went") };
        assert!(all.len() == 1 && all[0].not_checked && !all[0].holds && all[0].detail == "lot.csv changed on disk.", "{all:?}");
        assert_eq!((Entropy::whole(&t, &[1]), t.check), (Err("lot.csv changed on disk".into()), None));
        t.picked = 1;
        assert!(Entropy::cap_of(&t).is_err() && Entropy::norm_of(&t).is_err() && Entropy::mean_of(&t).is_err());
        assert!(Entropy::hist_of(&t).is_ok_and(|h| h.held.is_some()));
    }

    const CHECKS: &str = "[[table]]\nfiles = \"lot.csv\"\n[table.column.x]\nmost = 5\n";

    /// "PASS", "FAIL" or "Not checked" of the checks of the tab in front, and the last value of x.
    fn word(s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext) -> (&'static str, f64) {
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            let all = &t.checks.as_ref().expect("checks").as_ref().expect("read").1;
            let word = if all.iter().any(|f| !f.holds && !f.not_checked) { "FAIL" } else if all.iter().all(|f| f.holds) { "PASS" } else { "Not checked" };
            (word, *t.sheet.columns[1].numbers().unwrap().last().unwrap())
        })
    }

    fn tick(cx: &mut gpui::VisualTestContext) {
        cx.executor().advance_clock(EVERY);
        cx.run_until_parked();
    }

    /// Nobody clicks: a file that changes, that goes and that comes back, and checks that change, are seen by themselves. Before the new answer
    /// is there the old one is gone.
    #[gpui::test]
    fn a_change_on_disk_is_shown_without_a_click(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.cap_on) = (1, true)));
        tick(cx);
        assert_eq!(word(&s, cx), ("PASS", 3.));

        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n4,99\n").unwrap();
        tick(cx);
        assert_eq!(word(&s, cx), ("Not checked", 3.), "the first look takes the answer away");
        assert!(s.read_with(cx, |s, _| s.tables[0].cap.as_ref().is_some_and(|c| c.is_err())), "the capability too");
        tick(cx);
        assert_eq!(word(&s, cx), ("FAIL", 99.));
        assert!(s.read_with(cx, |s, _| s.tables[0].cap_on && s.tables[0].picked == 1 && s.tables.len() == 1), "the tab is as it was left");

        std::fs::write(d.join(FILE), CHECKS.replace("most = 5", "most = 100")).unwrap();
        tick(cx);
        assert_eq!(word(&s, cx).0, "Not checked");
        tick(cx);
        assert_eq!(word(&s, cx), ("PASS", 99.));

        std::fs::remove_file(&f).unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(word(&s, cx), ("Not checked", 99.));
        assert!(s.read_with(cx, |s, _| s.notice.as_ref().is_some_and(|n| n.0.contains("lot.csv is no longer there"))));
        // The button that runs the checks makes no pass of the old values.
        s.update(cx, |s, cx| s.check_again(cx));
        cx.run_until_parked();
        assert_eq!(word(&s, cx), ("Not checked", 99.));
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,101\n").unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(word(&s, cx), ("FAIL", 101.));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The answer stands beside the program in front, which may be the one that writes the file. So it goes there too, and nobody has to come back.
    #[gpui::test]
    fn a_window_that_is_not_in_front_sees_a_change_too(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-beside");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        cx.deactivate_window();
        assert!(!cx.update(|w, _| w.is_window_active()));
        assert_eq!(word(&s, cx), ("PASS", 3.));
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n4,99\n").unwrap();
        tick(cx);
        assert_eq!(word(&s, cx), ("Not checked", 3.));
        tick(cx);
        assert_eq!(word(&s, cx), ("FAIL", 99.));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Lets nobody open a file, or everybody. False: this user can open it all the same, so nothing can be tried here.
    #[cfg(unix)]
    fn lock(f: &Path, on: bool) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(if on { 0 } else { 0o644 })).unwrap();
        opens(f) != on
    }

    /// Excel or a virus scanner holds the file at the moment when it is read. When it is let go nothing changes on the disk, and the tab stayed at
    /// the values from before until somebody saved the file once more.
    #[cfg(unix)]
    #[gpui::test]
    fn a_file_that_could_not_be_opened_is_tried_again(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-locked");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n4,99\n").unwrap();
        if lock(&f, true) {
            for _ in 0..4 {
                tick(cx);
            }
            assert_eq!(word(&s, cx), ("Not checked", 3.));
            assert!(s.read_with(cx, |s, _| s.jobs == 0 && s.notice.as_ref().is_some_and(|n| n.0.contains("could not be read again") && n.0.contains("tried again by itself"))));
            lock(&f, false);
            tick(cx);
            assert_eq!(word(&s, cx), ("FAIL", 99.));
        }
        lock(&f, false);
        let _ = std::fs::remove_dir_all(d);
    }

    /// The same for the checks: they were locked when the file was opened, and then nothing was held against it.
    #[cfg(unix)]
    #[gpui::test]
    fn checks_that_could_not_be_opened_are_tried_again(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-locked-checks");
        let (f, checks) = (d.join("lot.csv"), d.join(FILE));
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(&checks, CHECKS).unwrap();
        if lock(&checks, true) {
            let (s, cx) = open(vec![f.clone()], cx);
            tick(cx);
            assert!(s.read_with(cx, |s, _| matches!(s.tables[0].checks, Some(Err(_)))));
            lock(&checks, false);
            tick(cx);
            assert_eq!(word(&s, cx), ("PASS", 3.));
            // One that was read and has a mistake is not tried again, until it changes.
            std::fs::write(&checks, "most = = 5\n").unwrap();
            tick(cx);
            tick(cx);
            assert!(s.read_with(cx, |s, _| matches!(s.tables[0].checks, Some(Err(_))) && !rules::unopened(&s.tables[0].checked_by) && s.tables[0].check.is_none()));
        }
        lock(&checks, false);
        let _ = std::fs::remove_dir_all(d);
    }

    /// A file that was read and holds no table is not read again and again.
    #[gpui::test]
    fn a_file_that_is_no_table_is_read_once(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-no-table");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        std::fs::write(&f, "").unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(word(&s, cx).0, "Not checked");
        assert!(s.read_with(cx, |s, _| s.tables[0].behind.unread && !s.tables[0].behind.locked));
        s.update(cx, |s, cx| {
            s.look_at_files(false, cx);
            assert!(s.jobs == 0 && !s.tables[0].behind.reading, "nothing is read when nothing changed");
        });
        let _ = std::fs::remove_dir_all(d);
    }

    /// The saved limits of a chart are looked at beside the file of the table, once for each change.
    #[test]
    fn the_file_of_saved_limits_is_looked_at() {
        let d = dir("fresh-limits");
        let at = d.join("limits.json");
        let mut b = Behind::default();
        assert!(!b.limits_moved(), "there is none");
        std::fs::write(&at, "one").unwrap();
        b.judged_by(Some(at.clone()));
        assert!(!b.limits_moved());
        std::fs::write(&at, "another").unwrap();
        assert!(b.limits_moved() && !b.limits_moved(), "the chart is made again, and looks at the file anew then");
        b.judged_by(Some(at.clone()));
        std::fs::remove_file(&at).unwrap();
        assert!(b.limits_moved());
        b.judged_by(Some(at.clone()));
        assert!(!b.limits_moved(), "it is still gone");
        std::fs::write(&at, "one").unwrap();
        assert!(b.limits_moved(), "it is back");
        let _ = std::fs::remove_dir_all(d);
    }

    /// The dialog for the name was open while the file changed. The tab may have read it again by then, so the look is at the files of the report.
    #[test]
    fn a_basis_says_what_changed_since() {
        let d = dir("fresh-basis");
        let (f, at) = (d.join("lot.csv"), d.join("limits.json"));
        std::fs::write(&f, "1").unwrap();
        std::fs::write(&at, "1").unwrap();
        let mut b = Behind::of(&f);
        b.judged_by(Some(at.clone()));
        assert_eq!((b.basis().moved(), Behind::default().basis().moved()), (None, None));
        let (mut of_file, mut of_limits, mut of_checks) = (b.basis(), b.basis(), b.basis());
        std::fs::write(&f, "1, 2").unwrap();
        assert_eq!(of_file.moved().unwrap(), "lot.csv changed on disk. What was to be saved is about the older files. Save it again");
        std::fs::write(&at, "1, 2").unwrap();
        assert!(of_limits.moved().is_some_and(|w| w.contains("limits.json")));
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        assert!(of_checks.moved().is_some_and(|w| w.contains(FILE)), "checks that were not there");
        let _ = std::fs::remove_dir_all(d);
    }

    /// The dialog for the name was open until the values from a server were too old. The report was written all the same.
    #[test]
    fn a_basis_gets_old_with_the_answer_of_a_server() {
        let ago = |minutes: u64| SystemTime::now().checked_sub(Duration::from_secs(minutes * 60));
        let mut basis = Behind { server: ago(9), ..Default::default() }.basis();
        assert_eq!(basis.moved(), None);
        basis.2 = ago(11);
        assert_eq!(basis.moved().unwrap(), "What was to be saved came from a server more than 10 minutes ago. Run the query again, then save it again");
    }

    /// A report that was made before the file changed is not written after it, and the next one is.
    #[gpui::test]
    fn a_file_that_changes_under_the_save_dialog_stops_the_report(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-dialog");
        let (f, to) = (d.join("lot.csv"), d.join("report.html"));
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        let save = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.update(cx, |s, cx| s.save_table(quarter_kit::report::As::Page, cx));
        let choose = |cx: &mut gpui::VisualTestContext| {
            let to = to.clone();
            cx.simulate_new_path_selection(move |_| Some(to));
            cx.run_until_parked();
        };
        save(&s, cx);
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n4,99\n").unwrap();
        // The clock reads the file again while the dialog is open.
        tick(cx);
        tick(cx);
        assert_eq!(word(&s, cx), ("FAIL", 99.));
        choose(cx);
        assert!(!to.exists(), "a page that says PASS of a file that fails");
        assert!(s.read_with(cx, |s, _| s.notice.clone()).is_some_and(|n| !n.1 && n.0.contains("lot.csv changed on disk") && n.0.contains("Save it again")));
        save(&s, cx);
        choose(cx);
        assert!(to.exists(), "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        let _ = std::fs::remove_dir_all(d);
    }

    /// A question over two files, asked in the tab of one of them. The other one is behind the answer as well.
    #[gpui::test]
    fn an_answer_that_is_saved_rests_on_every_file_of_its_question(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-join");
        let (a, b) = (d.join("volts.csv"), d.join("amps.csv"));
        std::fs::write(&a, "id,u\n1,1\n2,2\n").unwrap();
        std::fs::write(&b, "id,i\n1,1\n2,2\n").unwrap();
        // Two files at once are held against each other as lists, so the second comes after the first.
        let (s, cx) = open(vec![b.clone()], cx);
        s.update(cx, |s, cx| s.open(a.clone(), cx));
        cx.run_until_parked();
        s.update(cx, |s, _| s.front = s.tables.iter().position(|t| t.file() == Some(a.as_path())).unwrap());
        let basis = |s: &gpui::Entity<Entropy>, q: &str, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.behind_answer(q));
        let mut both = basis(&s, "select * from volts join amps using (id)", cx);
        assert_eq!(both.moved(), None);
        std::fs::write(&b, "id,i\n1,1\n2,2\n3,3\n").unwrap();
        assert_eq!(both.moved().unwrap(), "amps.csv changed on disk. What was to be saved is about the older files. Save it again");
        // It changed before the question for the name, and the table in SQL is still the older one.
        assert!(basis(&s, "select * from volts join amps using (id)", cx).moved().is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Asks a query in a tab of its own and waits for the answer.
    fn query(s: &gpui::Entity<Entropy>, text: &str, cx: &mut gpui::VisualTestContext) {
        s.update(cx, |s, cx| s.new_question(text, cx));
        cx.run_until_parked();
    }

    /// Why the answer in front does not count, how many rows it has, and whether it may be written.
    fn answer(s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext) -> (Option<String>, usize, bool) {
        let (old, rows) = s.read_with(cx, |s, _| (s.tables[s.front].behind.old.clone(), s.tables[s.front].sheet.rows));
        (old, rows, s.update(cx, |s, cx| s.may_write(cx)))
    }

    /// The answer of a query stayed a PASS, and was exported, after the file that it was read from had changed.
    #[gpui::test]
    fn an_answer_of_a_query_says_that_its_file_changed(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-query");
        let (f, other) = (d.join("volts.csv"), d.join("amps.csv"));
        std::fs::write(&f, "id,u\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(&other, "id,i\n1,1\n2,2\n").unwrap();
        // Two files at once are held against each other as lists, so the second comes after the first.
        let (s, cx) = open(vec![f.clone()], cx);
        s.update(cx, |s, cx| s.open(other.clone(), cx));
        cx.run_until_parked();
        query(&s, "select id, u from volts where u < 3", cx);
        s.update(cx, |s, cx| {
            // A query begins with its rows, and the answers are worked out beside the curves.
            s.show = Show::Plot;
            s.change(cx, |t| (t.picked, t.cap_on) = (1, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("0".into(), "9".into()));
        });
        assert_eq!(answer(&s, cx), (None, 2, true));
        // Checks and a file that the query does not name are not behind it.
        std::fs::write(d.join(FILE), "[[table]]\nfiles = \"volts.csv\"\n[table.column.u]\nmost = 5\n").unwrap();
        std::fs::write(&other, "id,i\n1,1\n2,2\n3,3\n").unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(answer(&s, cx), (None, 2, true));
        std::fs::write(&f, "id,u\n1,1\n2,2\n3,2.5\n4,99\n").unwrap();
        tick(cx);
        tick(cx);
        let why = "volts.csv changed on disk. This result is from before the change. Click Run to query again";
        assert_eq!(answer(&s, cx), (Some(why.into()), 2, false), "it stays on the screen and is not asked again");
        s.read_with(cx, |s, _| {
            assert_eq!(s.tables[s.front].cap.as_ref().unwrap().as_ref().err().map(String::as_str), Some(why));
            assert!(s.notice.as_ref().is_some_and(|n| !n.1 && n.0.starts_with("Nothing was written. volts.csv changed on disk.")), "{:?}", s.notice);
        });
        // Neither the export nor the report asks for a name.
        s.update_in(cx, |s, w, cx| s.command("file.save-answer", w, cx));
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        s.update(cx, |s, cx| s.save_table(quarter_kit::report::As::Page, cx));
        cx.run_until_parked();
        assert!(!cx.did_prompt_for_new_path());
        // A person runs it again. The tab of the file has read it by now.
        s.update(cx, |s, cx| s.ask(s.front, cx));
        cx.run_until_parked();
        assert_eq!(answer(&s, cx), (None, 3, true));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The query was typed in the tab of the file itself, so no tab reads the file again, and Run alone would ask the older table.
    #[gpui::test]
    fn an_answer_whose_file_has_no_tab_says_to_open_it(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-query-alone");
        let f = d.join("volts.csv");
        std::fs::write(&f, "id,u\n1,1\n2,2\n").unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        let run = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| {
                s.front = 0;
                s.tables[0].ask.clone().unwrap().update(cx, |a, cx| a.set("select id, u from volts where u > 0", cx));
                s.ask(0, cx);
            });
            cx.run_until_parked();
        };
        run(&s, cx);
        assert_eq!(answer(&s, cx), (None, 2, true));
        std::fs::write(&f, "id,u\n1,1\n2,2\n3,99\n").unwrap();
        tick(cx);
        let why = Some("volts.csv changed on disk. This result is from before the change. Open volts.csv again, then click Run".to_string());
        assert_eq!(answer(&s, cx), (why.clone(), 2, false));
        // The answer of the older table is never one of the file as it is now, not for a moment.
        run(&s, cx);
        assert_eq!(answer(&s, cx), (why, 2, false));
        s.update(cx, |s, cx| s.open(f.clone(), cx));
        cx.run_until_parked();
        run(&s, cx);
        assert_eq!(answer(&s, cx), (None, 3, true));
        let _ = std::fs::remove_dir_all(d);
    }

    /// A table of a SQLite file has no file of its own on its tab, so nothing followed the database.
    #[gpui::test]
    fn a_table_of_a_database_says_that_its_file_changed(cx: &mut gpui::TestAppContext) {
        use quarter_query::{Value, put::{How, sqlite}};
        let d = dir("fresh-sqlite");
        let f = d.join("lab.sqlite");
        let columns = [("id".to_string(), "Int64".to_string()), ("x".to_string(), "Float64".to_string())];
        let rows = |n: u32| (1..=n).map(|i| vec![Value::Number(f64::from(i)), Value::Number(10.)]).collect::<Vec<Vec<Value>>>();
        sqlite(&f, "runs", &columns, &rows(3), How::New).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        tick(cx);
        assert_eq!(answer(&s, cx), (None, 3, true));
        // Enough rows for a larger file.
        sqlite(&f, "runs", &columns, &rows(3000), How::Append).unwrap();
        tick(cx);
        let (old, rows, may) = answer(&s, cx);
        assert_eq!((old.as_deref(), rows, may), (Some("lab.sqlite changed on disk. This result is from before the change. Click Run to query again"), 3, false));
        s.update(cx, |s, cx| s.ask(s.front, cx));
        cx.run_until_parked();
        assert_eq!(answer(&s, cx), (None, 3003, true));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Another program writes into the journal beside the database first. An empty journal says nothing.
    #[test]
    fn the_journal_of_a_database_counts() {
        let d = dir("journal");
        let (f, wal) = (d.join("lab.sqlite"), d.join("lab.sqlite-wal"));
        std::fs::write(&f, "x").unwrap();
        let mut b = Behind::of_answer(vec![], &[], std::slice::from_ref(&f));
        let mut basis = b.basis();
        std::fs::write(&wal, "").unwrap();
        assert!(b.answer_moved().is_empty() && basis.moved().is_none());
        std::fs::write(&wal, "a page").unwrap();
        assert_eq!(b.answer_moved(), [(f, Moved::Changed)]);
        assert!(basis.moved().is_some_and(|w| w.starts_with("lab.sqlite changed on disk.")));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Voltage's PASS for a board holds for the captures that it measured. The page and the report do not go on with it when one is another one.
    #[gpui::test]
    fn the_boards_follow_the_files_behind_their_handovers(cx: &mut gpui::TestAppContext) {
        use entropy::units::Status;
        use quarter_link::handover::{self, Handover, Row, Source, Verdict};
        let d = dir("fresh-boards");
        let to = d.join("boards.html");
        for name in ["SN-1", "SN-2"] {
            let b = d.join(name);
            std::fs::create_dir_all(&b).unwrap();
            std::fs::write(b.join("rail.csv"), "Time (s),CH1 (V)\n0,3.3\n1,3.29\n").unwrap();
            let (sha256, sha256_lf) = handover::file_sums(&b.join("rail.csv")).unwrap();
            let row = Row { signal: "CH1".into(), quantity: "mean".into(), channel: "CH1".into(), from: "rail.csv".into(), verdict: Verdict::Held, value: Some(3.295), unit: "V".into(), low: Some(3.2), high: Some(3.4), doubt: None, flags: vec![], why: String::new(), requirement: None };
            let h = Handover { what: "measured".into(), by: "Voltage 0.0.5".into(), for_app: "Entropy".into(), serial: Some(name.into()), sources: vec![Source { path: "rail.csv".into(), sha256, sha256_lf }], rows: vec![row], ..Handover::default() };
            handover::write(&handover::place(&b, "measured"), &h).unwrap();
        }
        let (s, cx) = open(vec![d.clone()], cx);
        let passed = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.units.as_ref().unwrap().shown().map(|u| u.count(Status::Passed)));
        let save = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.update(cx, |s, cx| s.write_units(quarter_kit::report::As::Page, cx));
        let choose = |cx: &mut gpui::VisualTestContext| {
            let to = to.clone();
            cx.simulate_new_path_selection(move |_| Some(to));
            cx.run_until_parked();
        };
        tick(cx);
        assert_eq!(passed(&s, cx), Some(2));
        save(&s, cx);
        std::fs::write(d.join("SN-2/rail.csv"), "Time (s),CH1 (V)\n0,3.3\n1,3.99\n2,3.99\n").unwrap();
        choose(cx);
        assert!(!to.exists() && s.read_with(cx, |s, _| s.notice.clone()).is_some_and(|n| !n.1 && n.0.contains("rail.csv changed on disk")));
        // Nobody presses Read again.
        tick(cx);
        assert_eq!(passed(&s, cx), None, "nothing counts while the file may still be written");
        save(&s, cx);
        assert!(s.read_with(cx, |s, _| s.notice.clone()).is_some_and(|n| !n.1 && n.0.starts_with("Not saved: rail.csv")));
        tick(cx);
        assert_eq!(passed(&s, cx), Some(1));
        // A capture that comes later is not measured.
        std::fs::write(d.join("SN-1/rail-again.csv"), "Time (s),CH1 (V)\n0,3.1\n").unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(passed(&s, cx), Some(0));
        save(&s, cx);
        choose(cx);
        assert!(to.exists(), "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The folder of one board as Voltage hands it over. The limit is 3.2 to 3.4 V.
    fn board(d: &Path, name: &str, verdict: quarter_link::handover::Verdict) {
        use quarter_link::handover::{self, Handover, Row, Source};
        let b = d.join(name);
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("rail.csv"), "Time (s),CH1 (V)\n0,3.3\n1,3.29\n").unwrap();
        let (sha256, sha256_lf) = handover::file_sums(&b.join("rail.csv")).unwrap();
        let value = if verdict == handover::Verdict::Held { 3.295 } else { 3.45 };
        let row = Row { signal: "CH1".into(), quantity: "mean".into(), channel: "CH1".into(), from: "rail.csv".into(), verdict, value: Some(value), unit: "V".into(), low: Some(3.2), high: Some(3.4), doubt: None, flags: vec![], why: String::new(), requirement: None };
        let h = Handover { what: "measured".into(), by: "Voltage 0.0.5".into(), for_app: "Entropy".into(), serial: Some(name.into()), sources: vec![Source { path: "rail.csv".into(), sha256, sha256_lf }], rows: vec![row], ..Handover::default() };
        handover::write(&handover::place(&b, "measured"), &h).unwrap();
    }

    /// How many boards passed, how many crossed, how many files were not read, and the exit code. None while nothing counts.
    fn counted(s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext) -> Option<(usize, usize, usize, i32)> {
        use entropy::units::Status;
        s.read_with(cx, |s, _| s.units.as_ref().unwrap().shown().map(|u| (u.count(Status::Passed), u.count(Status::Crossed), u.refused.len(), u.exit())))
    }

    /// Read again forgot a board whose handover was away for a moment, and the others alone all passed.
    #[gpui::test]
    fn read_again_does_not_drop_a_board_whose_handover_is_gone(cx: &mut gpui::TestAppContext) {
        use quarter_link::handover::{Verdict, place};
        let d = dir("fresh-gone");
        for name in ["SN-1", "SN-2", "SN-3"] {
            board(&d, name, if name == "SN-3" { Verdict::Crossed } else { Verdict::Held });
        }
        let (s, cx) = open(vec![d.clone()], cx);
        assert_eq!(counted(&s, cx), Some((2, 1, 0, 3)));
        let (at, away) = (place(&d.join("SN-3"), "measured"), d.join("away"));
        std::fs::rename(&at, &away).unwrap();
        for _ in 0..2 {
            s.update(cx, |s, cx| s.read_units_again(cx));
            cx.run_until_parked();
            assert_eq!(counted(&s, cx), Some((2, 0, 1, 5)), "it is Not read, and not forgotten");
        }
        std::fs::rename(&away, &at).unwrap();
        s.update(cx, |s, cx| s.read_units_again(cx));
        cx.run_until_parked();
        assert_eq!(counted(&s, cx), Some((2, 1, 0, 3)));
        // Taken away on purpose: the folder is opened anew.
        std::fs::remove_file(&at).unwrap();
        s.update(cx, |s, cx| s.open_units(d.clone(), cx));
        cx.run_until_parked();
        assert_eq!(counted(&s, cx), Some((2, 0, 0, 0)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The page said that every board was checked, and a failed one had come in a folder that was not there before.
    #[gpui::test]
    fn a_board_in_a_new_folder_is_found_without_a_click(cx: &mut gpui::TestAppContext) {
        use quarter_link::handover::Verdict;
        let d = dir("fresh-new-board");
        let to = d.join("boards.html");
        board(&d, "SN-1", Verdict::Held);
        board(&d, "SN-2", Verdict::Held);
        let (s, cx) = open(vec![d.clone()], cx);
        tick(cx);
        assert_eq!(counted(&s, cx), Some((2, 0, 0, 0)));
        // It comes while the dialog for the name of the report is open.
        s.update(cx, |s, cx| s.write_units(quarter_kit::report::As::Page, cx));
        board(&d, "SN-3", Verdict::Crossed);
        let chosen = to.clone();
        cx.simulate_new_path_selection(move |_| Some(chosen));
        cx.run_until_parked();
        let notice = s.read_with(cx, |s, _| s.notice.clone());
        assert!(!to.exists() && notice.as_ref().is_some_and(|n| !n.1 && n.0.contains("SN-3 came into the folder after the boards were read")), "{notice:?}");
        // The regular look takes it in.
        tick(cx);
        assert_eq!(counted(&s, cx), Some((2, 1, 0, 3)));
        // Between two looks a report finds it as well.
        board(&d, "SN-4", Verdict::Held);
        s.update(cx, |s, cx| s.write_units(quarter_kit::report::As::Page, cx));
        let notice = s.read_with(cx, |s, _| s.notice.clone());
        assert!(notice.as_ref().is_some_and(|n| n.0.starts_with("Not saved: SN-4 came into the folder")), "{notice:?}");
        cx.run_until_parked();
        assert_eq!(counted(&s, cx), Some((3, 1, 0, 3)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The file was read again while its rows were put in order. It has as many rows, and the order of the old ones was laid over them.
    #[gpui::test]
    fn an_order_of_older_rows_is_dropped(cx: &mut gpui::TestAppContext) {
        let (s, cx) = open(vec![], cx);
        let of = |text: &str, hash: &str| {
            let mut t = table(text);
            (t.hash, t.sorted) = (Some(hash.to_string()), Some((1, false)));
            t
        };
        s.update(cx, |s, cx| {
            s.tables.push(of("id,x\n1,3\n2,2\n3,1\n", "a"));
            s.put_in_order(0, cx);
            s.tables[0] = of("id,x\n1,1\n2,2\n3,3\n", "b");
        });
        cx.run_until_parked();
        assert_eq!(s.read_with(cx, |s, _| s.tables[0].order.to_vec()), [0, 1, 2]);
        s.update(cx, |s, cx| {
            s.tables[0] = of("id,x\n1,3\n2,2\n3,1\n", "a");
            s.put_in_order(0, cx);
        });
        cx.run_until_parked();
        assert_eq!(s.read_with(cx, |s, _| s.tables[0].order.to_vec()), [2, 1, 0]);
    }

    /// A report looks first, also between two looks of the clock, and has no answer of the old file.
    #[gpui::test]
    fn a_report_is_not_written_from_a_file_that_changed(cx: &mut gpui::TestAppContext) {
        let d = dir("report-fresh");
        let f = d.join("lot.csv");
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n").unwrap();
        std::fs::write(d.join(FILE), CHECKS).unwrap();
        let (s, cx) = open(vec![f.clone()], cx);
        std::fs::write(&f, "id,x\n1,1\n2,2\n3,3\n4,99\n").unwrap();
        assert_eq!(word(&s, cx), ("PASS", 3.), "the clock did not look yet");
        assert!(!s.update(cx, |s, cx| s.may_write(cx)));
        assert_eq!(word(&s, cx).0, "Not checked");
        cx.run_until_parked();
        assert_eq!(word(&s, cx), ("FAIL", 99.));
        assert!(s.update(cx, |s, cx| s.may_write(cx)));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Every sheet of a workbook is read again at once, and SQL that was typed in a tab and not run stays there.
    #[gpui::test]
    fn the_sheets_of_a_workbook_are_read_again_together(cx: &mut gpui::TestAppContext) {
        let d = dir("fresh-book");
        let f = d.join("bench.xlsx");
        crate::hunt_tests::sheets(&f, &[("one", &[1., 2., 3.]), ("two", &[10., 11., 12.])]);
        let (s, cx) = open(vec![f.clone()], cx);
        // The writer of the workbook puts a first sheet and others of its own beside these two.
        let at = |s: &Entropy, name: &str| s.tables.iter().position(|t| t.sheet.table == name).unwrap();
        let (tabs, front) = s.read_with(cx, |s, _| (s.tables.len(), (s.front, s.show)));
        s.update(cx, |s, cx| {
            let two = at(s, "two");
            s.tables[two].ask.clone().unwrap().update(cx, |a, cx| a.set("select 1", cx));
        });
        crate::hunt_tests::sheets(&f, &[("one", &[1., 2., 3., 4.]), ("two", &[10., 11., 12., 13.])]);
        s.update(cx, |s, cx| s.look_at_files(true, cx));
        cx.run_until_parked();
        s.read_with(cx, |s, cx| {
            assert_eq!((s.tables.len(), ["one", "two"].map(|n| s.tables[at(s, n)].sheet.rows)), (tabs, [4, 4]));
            assert_eq!(s.tables[at(s, "two")].ask.as_ref().unwrap().read(cx).text(), "select 1");
            assert_eq!(s.tables.iter().filter_map(|t| t.behind.old.clone()).collect::<Vec<_>>(), Vec::<String>::new());
            assert!(s.jobs == 0 && (s.front, s.show) == front, "the tab in front stays: {} {}", s.jobs, s.front);
        });
        // One sheet is gone: its tab stays, and says so.
        crate::hunt_tests::sheets(&f, &[("two", &[10., 11.])]);
        s.update(cx, |s, cx| s.look_at_files(true, cx));
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let (one, two) = (&s.tables[at(s, "one")], &s.tables[at(s, "two")]);
            assert!(one.behind.old.as_ref().is_some_and(|w| w.contains("\"one\" is not in bench.xlsx any more")) && one.path.is_none(), "{:?} {:?}", one.behind.old, one.path);
            assert_eq!(two.sheet.rows, 2);
            // One tab stands for the file, and it is not the one that went.
            assert_eq!(s.tables.iter().filter(|t| t.path.as_deref() == Some(f.as_path())).count(), 1);
        });
        let _ = std::fs::remove_dir_all(d);
    }
}
