//! Two versions of a list: the files, the key and the rules at the left, what changed at the right, and one press for the
//! report page or the Excel workbook. `entropy::lists` does the work, away from the window.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use quarter_kit::FollowsFocus;
use quarter_kit::drafts::{Work as Unsaved, said};
use serde_json::{Value, json};
use entropy::lists::{Both, Change, Choice, Found, Mode, Two, VERSIONS, Work, older_first, table};
use entropy::lists_out::{self as out, Sum};
use entropy::workbook::Book;
use gpui::{Context, Div, Entity, FontWeight, HighlightStyle, PathPromptOptions, Role, SharedString, Stateful, StyledText, ListAlignment, ListState, div, list, point, prelude::*, px, relative};
use quarter_kit::input::Input;
use quarter_kit::inputs::{Inputs, Look, Moved, say as moved_words};
use quarter_kit::report::{As, keep_unless};
use quarter_kit::{BarState, Kind, button, c, icon, icon_button, message, scrollbar, small_title};

use crate::state::{Entropy, Page, Show, Table, held, held_sheet, name_of};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Changed,
    Added,
    Removed,
    Open,
    Equal,
    Columns,
    Beside,
    Formulas,
    Parts,
}

const TABS: [(Tab, &str); 9] = [(Tab::Parts, "By designator"), (Tab::Changed, "Changed"), (Tab::Added, "Added"), (Tab::Removed, "Removed"), (Tab::Open, "Not checked"), (Tab::Equal, "Treated as equal"), (Tab::Columns, "Columns"), (Tab::Beside, "Outside the table"), (Tab::Formulas, "Formula changes")];

/// The rows of the page in front. They are as high as their texts need.
#[derive(Clone)]
struct Rows(ListState);

impl quarter_kit::Scrolls for Rows {
    fn top(&self, _: &gpui::App) -> f32 {
        -f32::from(self.0.scroll_px_offset_for_scrollbar().y)
    }
    fn view(&self, _: &gpui::App) -> f32 {
        f32::from(self.0.viewport_bounds().size.height)
    }
    fn total(&self, cx: &gpui::App) -> f32 {
        self.view(cx) + f32::from(self.0.max_offset_for_scrollbar().y)
    }
    fn set(&self, top: f32, _: &mut gpui::App) {
        self.0.set_offset_from_scrollbar(point(px(0.), px(-top)));
    }
}

/// A row with one line of text.
const ROW: f32 = 29.;

pub struct Lists {
    files: Two<Option<PathBuf>>,
    work: Option<Arc<Work>>,
    /// The one before, with what a person decided, while the files are read again or when one of them could not be read.
    before: Option<Arc<Work>>,
    /// What was decided for sheets that are not in these files now, as after a sheet got another name. Used again once they are there.
    aside: Vec<(Two<String>, Choice)>,
    /// What told which file is the old one, when nobody said it. Gone once a person pressed something.
    guessed: Option<&'static str>,
    /// When each file was last changed.
    dates: Two<Option<String>>,
    /// Why a file was not read.
    wrong: Two<Option<String>>,
    busy: bool,
    /// Counts what was asked for, so that a late answer to an old question is dropped.
    turn: u64,
    front: usize,
    tab: Tab,
    picked: Option<usize>,
    /// A sheet without a partner that waits for one: the file, and its place.
    waits: Option<(usize, usize)>,
    /// Whether the sheets without a difference are shown one by one.
    unfold: bool,
    company: Entity<Input>,
    list: Rows,
    /// Whether any change has a remark. Without one its column takes no room.
    remarks: bool,
    bar: Entity<BarState>,
    /// Both files, as they were when they were read.
    behind: Inputs,
    /// Why the comparison is not about the files any more, in words without a full stop at the end.
    old: Option<String>,
    /// A file could not be opened, so both are tried again at each look.
    locked: bool,
    /// What was in front when both files were read again by themselves and could not be.
    stay: Option<Stay>,
}

/// What a person looks at in a comparison that is made again by itself.
struct Stay {
    /// The names of the two sheets.
    sheets: Two<String>,
    tab: Tab,
    /// "new.csv changed on disk."
    why: String,
}

/// How the notice ends after both files were read again by themselves.
const AGAIN: &str = "Both lists were compared again.";

/// What a look at the two files asks for.
#[derive(Debug, PartialEq)]
enum Next {
    Nothing,
    /// A file is being written, or is not there: the comparison is of older files, and nothing is read.
    Old(String),
    Read(String),
}

fn next(look: Look) -> Next {
    let words = |all: &[(PathBuf, Moved)]| if all.is_empty() { "One of the two files is being written".to_string() } else { moved_words(all).trim_end_matches('.').to_string() };
    match look {
        Look::Same => Next::Nothing,
        Look::Moving(all) => Next::Old(words(&all)),
        Look::Settled(all) if all.iter().any(|m| m.1 == Moved::Gone) => Next::Old(words(&all)),
        Look::Settled(all) => Next::Read(words(&all)),
    }
}

impl Lists {
    pub fn dress(&self, t: &quarter_shell::theme::Theme, cx: &mut Context<Entropy>) {
        self.company.update(cx, |i, _| i.theme = t.clone());
    }

    pub fn title(&self) -> String {
        match &self.files { [Some(a), Some(b)] => format!("{} and {}", name_of(a), name_of(b)), _ => "Compare two lists".into() }
    }

    fn now(&self) -> Option<(&Work, &Both, &Found)> {
        let w = self.work.as_deref()?;
        let p = w.pairs.get(self.front)?;
        Some((w, p, p.found.as_ref().ok()?))
    }

    /// The first page of the sheet in front that has something on it.
    fn first_tab(&mut self) {
        let tab = self.now().and_then(|(_, _, f)| [Tab::Parts, Tab::Changed, Tab::Added, Tab::Removed, Tab::Beside, Tab::Columns, Tab::Open, Tab::Formulas].into_iter().find(|t| if *t == Tab::Columns { self.count(f, *t).is_some() } else { self.rows(f, *t) > 0 }));
        self.show(tab.unwrap_or(Tab::Changed));
    }

    /// Puts the sheets and the page in front that were there before both files were read again. Sheets that are gone leave what a new comparison
    /// begins with.
    fn stay_at(&mut self, stay: &Stay) {
        let at = self.work.as_ref().and_then(|w| w.pairs.iter().position(|p| w.pages(p.at).map(|p| p.name.as_str()) == stay.sheets.each_ref().map(String::as_str)));
        let Some(i) = at else { return };
        self.front = i;
        // Not every comparison has the page of the parts.
        if stay.tab == Tab::Parts && self.now().is_none_or(|(_, _, f)| f.parts.is_none()) { self.first_tab() } else { self.show(stay.tab) }
    }

    /// Puts a page in front, from its first row.
    fn show(&mut self, tab: Tab) {
        (self.tab, self.picked) = (tab, None);
        let (n, remarks) = self.now().map_or((0, false), |(w, p, f)| {
            let pages = w.pages(p.at);
            (self.rows(f, tab), f.changed.iter().take(2000).any(|c| !out::say_of(pages, f, c).is_empty()))
        });
        self.remarks = remarks;
        self.list.0.reset_with_uniform_height(n, px(ROW));
    }

    fn rows(&self, f: &Found, tab: Tab) -> usize {
        match tab {
            Tab::Changed => f.changed.len(),
            Tab::Added => f.only[1].len(),
            Tab::Removed => f.only[0].len(),
            Tab::Parts => f.parts.as_ref().map_or(0, |p| p.changed.len() + p.only[0].len() + p.only[1].len() + p.regrouped.len() + p.unsure.len() + p.wrong.len() + p.notes.len()),
            Tab::Open => f.unsaved.len() + f.twice.len() + f.blank[0].len() + f.blank[1].len() + f.open.len(),
            Tab::Equal => f.equal.len(),
            Tab::Columns => f.pairs.len() + f.alone[0].len() + f.alone[1].len(),
            Tab::Beside => f.beside.len(),
            Tab::Formulas => f.formulas.len(),
        }
    }

    /// The number on a tab: what differs there, and nothing for what could not be compared, where rows, cells and whole
    /// columns stand in one list and have no common count.
    fn count(&self, f: &Found, tab: Tab) -> Option<usize> {
        match tab {
            Tab::Open => None,
            Tab::Columns => Some(out::sum_of(f).columns.iter().map(Vec::len).sum()),
            Tab::Parts => Some(self.rows(f, tab) - f.parts.as_ref().map_or(0, |p| p.regrouped.len())),
            Tab::Formulas => Some(f.formulas.iter().map(|o| o.count).sum()),
            _ => Some(self.rows(f, tab)),
        }
        .filter(|n| *n > 0)
    }

    /// The places of the columns as the window shows them: those that differ first. A place past the pairs is a column of
    /// one list only.
    fn columns(f: &Found) -> Vec<usize> {
        let differs = |i: &usize| f.pairs.get(*i).is_none_or(|p| p.renamed.is_some() || p.respelled == Some(true));
        let (first, rest): (Vec<usize>, Vec<usize>) = (0..f.pairs.len() + f.alone[0].len() + f.alone[1].len()).partition(differs);
        first.into_iter().chain(rest).collect()
    }

    /// What is told of some parts, in the row of that page.
    fn told(&self, i: usize) -> Option<out::Told> {
        let (w, p, f) = self.now().filter(|_| self.tab == Tab::Parts)?;
        out::part(w.pages(p.at), f, i)
    }

    /// The names over the rows, with their share of the room.
    fn heads(&self, f: &Found) -> Vec<(String, f32)> {
        let key = out::key_name(f);
        match self.tab {
            Tab::Changed => vec![(key, 1.), ("Column".into(), 0.7), ("Old".into(), 1.7), ("New".into(), 1.7), ("Remark".into(), 1.)].into_iter().take(if self.remarks { 5 } else { 4 }).collect(),
            Tab::Added | Tab::Removed => vec![(key, 1.), ("Other cells".into(), 4.)],
            Tab::Open => vec![(key, 1.), ("Item".into(), 0.9), ("Old".into(), 1.), ("New".into(), 1.), ("Reason".into(), 1.8)],
            Tab::Equal => vec![(key, 1.), ("Column".into(), 0.9), ("Old".into(), 1.4), ("New".into(), 1.4), ("Reason".into(), 1.3)],
            Tab::Parts => vec![("Designators".into(), 1.2), ("Change".into(), 0.7), ("Old".into(), 1.8), ("New".into(), 1.8)],
            Tab::Formulas => vec![("Column".into(), 0.8), ("Old formula".into(), 1.6), ("New formula".into(), 1.6), ("Cells".into(), 0.4)],
            Tab::Beside => vec![("Location".into(), 0.6), ("Old".into(), 1.5), ("New".into(), 1.5)],
            Tab::Columns => vec![("Old list".into(), 1.), ("New list".into(), 1.), ("Status".into(), 1.8), ("Compared as (click to change)".into(), 1.6)],
        }
    }

    /// One row of what is shown, and where it stands in both files.
    fn row(&self, i: usize) -> (Vec<String>, Two<Option<u32>>) {
        let Some((w, p, f)) = self.now() else { return (vec![], [None; 2]) };
        let pages = w.pages(p.at);
        let at = |s: usize, r: u32| Some(f.lists[s].at(pages[s], r));
        let change = |c: &Change| {
            let [a, b] = out::cells(pages, f, c);
            (vec![out::key(pages[1], f, 1, c.row[1]), out::column(f, c.pair as usize), a.to_string(), b.to_string(), out::say_of(pages, f, c)], [at(0, c.row[0]), at(1, c.row[1])])
        };
        let one = |s: usize, r: u32| (vec![out::key(pages[s], f, s, r), out::line(pages[s], f, s, r)], if s == 0 { [at(0, r), None] } else { [None, at(1, r)] });
        match self.tab {
            Tab::Changed => f.changed.get(i).map(change),
            Tab::Equal => f.equal.get(i).map(change),
            Tab::Added => f.only[1].get(i).map(|r| one(1, *r)),
            Tab::Removed => f.only[0].get(i).map(|r| one(0, *r)),
            Tab::Parts => match out::part(pages, f, i) {
                Some(t) => Some((vec![t.names.join(", "), t.what.into(), t.text(0), t.text(1)], t.at)),
                None => {
                    let told = f.parts.as_ref().map_or(0, |p| p.changed.len() + p.only[0].len() + p.only[1].len() + p.regrouped.len());
                    let (unsure, wrong) = out::parts_open(pages, f);
                    unsure.into_iter().map(|u| ("not checked", u)).chain(wrong.into_iter().map(|u| ("quantity", u))).nth(i - told).map(|(what, u)| (vec![String::new(), what.into(), u, String::new()], [None; 2]))
                }
            },
            Tab::Open if i < f.unsaved.len() => {
                let u = &f.unsaved[i];
                let (n, at) = out::unsaved(pages, f, u);
                Some((vec![at, out::column(f, u.pair as usize), n.clone(), n, entropy::lists::Say::SameFormula.text().into()], [None; 2]))
            }
            Tab::Open => {
                let i = i - f.unsaved.len();
                let (n, a, b) = (f.twice.len(), f.blank[0].len(), f.blank[1].len());
                if let Some(t) = f.twice.get(i) {
                    let say = |s: usize| format!("{} {}{}", if t.rows[s].len() == 1 { "row" } else { "rows" }, t.rows[s].iter().take(12).filter_map(|r| Some(at(s, *r)?.to_string())).collect::<Vec<_>>().join(", "), if t.rows[s].len() > 12 { " and more" } else { "" });
                    Some((vec![t.key.clone(), "Rows".into(), say(0), say(1), "Duplicate key. Not compared. The rows differ, so they cannot be matched. Add a column to the key.".into()], [None; 2]))
                } else if i < n + a + b {
                    let i = i - n;
                    let (s, r) = if i < a { (0, f.blank[0][i]) } else { (1, f.blank[1][i - a]) };
                    let (mut v, rows) = one(s, r);
                    let line = v.pop().unwrap_or_default();
                    let (old, new) = if s == 0 { (line, String::new()) } else { (String::new(), line) };
                    Some((vec![String::new(), "Row".into(), old, new, "Not compared. The key is empty or unreadable.".into()], rows))
                } else {
                    f.open.get(i - n - a - b).map(change)
                }
            }
            Tab::Formulas => f.formulas.get(i).map(|o| (vec![out::column(f, o.pair as usize), o.text[0].clone(), o.text[1].clone(), o.count.to_string()], [at(0, o.row[0]), at(1, o.row[1])])),
            Tab::Beside => f.beside.get(i).map(|b| (vec![b.place.clone(), b.text[0].clone(), b.text[1].clone()], [None; 2])),
            Tab::Columns => {
                let (n, a) = (f.pairs.len(), f.alone[0].len());
                let name = |s: usize, i: usize| f.lists[s].names[i].clone();
                let i = Self::columns(f).get(i).copied().unwrap_or(usize::MAX);
                let cells = match f.pairs.get(i) {
                    Some(p) => vec![name(0, p.at[0]), name(1, p.at[1]), out::column_says(f, i), out::mode_word(p.mode).into()],
                    None if i < n + a => vec![name(0, f.alone[0][i - n]), String::new(), "Only in the old list".into(), String::new()],
                    None => vec![String::new(), f.alone[1].get(i.saturating_sub(n + a)).map(|c| name(1, *c)).unwrap_or_default(), "Only in the new list".into(), String::new()],
                };
                Some((cells, [None; 2]))
            }
        }
        .unwrap_or((vec![], [None; 2]))
    }
}

/// A cell as one paragraph. Of a very long one the first part, and how much more there is: a press on the row shows all.
fn flat(s: &str) -> String {
    const MOST: usize = 600;
    let all = s.chars().count();
    let text: String = s.chars().take(MOST).map(|c| if matches!(c, '\n' | '\r') { ' ' } else { c }).collect();
    if all > MOST { format!("{text}… ({} more characters, click the row)", all - MOST) } else { text }
}

fn is_list(f: &Path) -> bool {
    !f.file_name().is_some_and(|n| n.to_string_lossy().starts_with(['.', '~'])) && f.extension().is_some_and(|e| ["xlsx", "xlsm", "csv", "tsv"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Two files with the old one first, as far as their names and dates tell it, and what told it.
fn sorted(a: PathBuf, b: PathBuf) -> (Two<PathBuf>, &'static str) {
    let when = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let (swap, why) = older_first([&name_of(&a), &name_of(&b)], [when(&a), when(&b)]);
    (if swap { [b, a] } else { [a, b] }, why)
}

/// The two lists in a folder, when there are exactly two.
fn two_in(f: &Path) -> Option<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(f).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_list(p)).collect();
    v.sort();
    (v.len() == 2).then_some(v)
}

impl Entropy {
    /// Asks where to, writes the two example files there in a folder of their own, and compares them.
    pub fn ask_boms(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Save here".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(p) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| match entropy::sample::boms(&p) {
                Ok([a, b]) => s.open_lists([Some(a), Some(b)], None, cx),
                Err(e) => s.say(format!("{e}."), false, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Two lists, or a folder with two in it, are held against each other. Anything else is opened one by one. `said` is
    /// true when a person named the old one first, as on the command line.
    pub fn open_all(&mut self, files: Vec<PathBuf>, said: bool, cx: &mut Context<Self>) {
        match files.as_slice() {
            [a, b] if is_list(a) && is_list(b) && said => self.open_lists([Some(a.clone()), Some(b.clone())], None, cx),
            [a, b] if is_list(a) && is_list(b) => self.open_two(a.clone(), b.clone(), cx),
            // A folder of boards that Voltage handed over, dropped on the window: pooled, as at the start.
            [d] if d.is_dir() && !crate::units::handovers(d).is_empty() => self.open_units(d.clone(), cx),
            [d] if d.is_dir() => match two_in(d) {
                Some(v) => self.open_two(v[0].clone(), v[1].clone(), cx),
                None => self.say(format!("{} does not contain exactly two lists (.xlsx, .xlsm, .csv, .tsv). Select the two files.", d.display()), false, cx),
            },
            // On the page of two lists, one more file takes the place that is free.
            [a] if is_list(a) && self.page == Page::Lists && self.lists.as_ref().is_some_and(|l| l.files.iter().any(Option::is_none)) => {
                let s = self.lists.as_ref().map_or(0, |l| usize::from(l.files[0].is_some()));
                self.set_list(s, a.clone(), cx);
            }
            _ => files.into_iter().for_each(|f| self.open(f, cx)),
        }
    }

    /// Two files that came together, in an order that nobody chose.
    fn open_two(&mut self, a: PathBuf, b: PathBuf, cx: &mut Context<Self>) {
        let (files, why) = sorted(a, b);
        self.open_lists(files.map(Some), Some(why), cx);
    }

    /// Reads the sheets of a workbook that are shown, each as a table that was held against its checks. It is done away from the window: when
    /// the workbook is opened, and when it changed on disk.
    pub(crate) fn read_workbook(f: PathBuf) -> Result<Vec<Table>, String> {
        let behind = crate::fresh::Behind::of(&f);
        let read = || -> Result<Vec<Table>, String> {
            let b = Book::open(&f)?;
            let hidden = b.pages.iter().filter(|p| p.hidden).count();
            let shown: Vec<_> = b.pages.iter().filter(|p| !p.hidden && !p.rows.is_empty()).collect();
            Ok::<_, String>(shown.iter().enumerate().map(|(i, p)| {
                let mut s = table(p);
                // What was not read of the file is not checked.
                entropy::rules::say_missing(&mut s, &b, p);
                if hidden > 0 {
                    s.notes.push(format!("{hidden} hidden {} not shown.", if hidden == 1 { "sheet is" } else { "sheets are" }));
                }
                s.notes.extend(b.notes.iter().map(|n| format!("{}.", n.trim_end_matches('.'))));
                s.notes.extend(b.pages.iter().filter_map(|p| Some(format!("The sheet \"{}\" was not read: {}.", p.name, p.refused.as_ref()?))));
                s.table.clone_from(&p.name);
                // The checks of the folder are of the file, and are held against the first sheet, which stands for it.
                let (checks, parts, learned, listed, checked_by) = if i == 0 {
                    s.others = entropy::rules::other_sheets(&b, &p.name);
                    held(&f, &s, None)
                } else {
                    held_sheet(entropy::rules::find_all(&f), &s, None)
                };
                // Only the first stands for the file: two tabs with one path would take each other's place.
                let t = Table::new(if shown.len() > 1 { format!("{}: {}", b.name, p.name) } else { b.name.clone() }, (i == 0).then(|| f.clone()), s);
                let typed = crate::study::kept(Some(&f), &t.sheet, t.picked);
                Table { checks, parts, learned, listed, checked_by, typed, hash: Some(b.sha256.clone()), behind: behind.clone(), book: Some(f.clone()), ..t }
            }).collect::<Vec<_>>())
        };
        read()
    }

    /// Every sheet of a workbook as a table to look at.
    pub fn open_workbook(&mut self, f: PathBuf, cx: &mut Context<Self>) {
        self.jobs += 1;
        self.remember(&f);
        let (name, book) = (name_of(&f), f.clone());
        let work = cx.background_spawn(async move { Self::read_workbook(f) });
        cx.spawn(async move |this, cx| {
            let out = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                match out {
                    Ok(all) if all.is_empty() => s.say(format!("{name} has no visible sheet with data."), false, cx),
                    Ok(all) => {
                        let names: Vec<String> = all.iter().map(|t| t.sheet.table.clone()).collect();
                        // The first sheet is the one in front.
                        let mut first = None;
                        for t in all {
                            // A sheet that is open and still the same keeps its tab, with all that was done in it.
                            match s.tables.iter().position(|o| o.book == t.book && o.sheet.table == t.sheet.table && o.hash == t.hash) {
                                Some(i) => {
                                    (s.front, s.page, s.tables[i].path, s.tables[i].behind) = (i, Page::Table, t.path, t.behind);
                                    s.check_tab(i, cx);
                                }
                                None => s.put(t, cx),
                            }
                            first.get_or_insert(s.front);
                        }
                        s.front = first.unwrap_or(0);
                        s.show = if s.tables[s.front].drawn.is_empty() { Show::Rows } else { Show::Plot };
                        s.draw(cx);
                        // The tab of a sheet that is gone stays with what was done in it, and nothing in its checks is a pass.
                        let gone: Vec<usize> = s.tables.iter().enumerate().filter(|(_, t)| t.book.as_ref() == Some(&book) && !names.contains(&t.sheet.table)).map(|x| x.0).collect();
                        let told: Vec<String> = gone.iter().map(|i| s.tables[*i].name.clone()).collect();
                        for i in gone {
                            // Another sheet may stand for the file now.
                            s.tables[i].path = None;
                            s.check_tab(i, cx);
                        }
                        if !told.is_empty() {
                            s.say(format!("Not in the file any more: {}. The tab shows the values from before. Close it when you do not need them.", told.join(", ")), false, cx);
                        }
                    }
                    Err(e) => s.say(format!("Could not open {name}: {e}."), false, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Every file that is open as a table or as a list. Nothing is saved over one of them.
    pub(crate) fn open_files(&self) -> Vec<PathBuf> {
        let lists = self.lists.iter().flat_map(|l| l.files.iter().flatten().cloned());
        self.tables.iter().filter_map(|t| t.file().map(Path::to_path_buf)).chain(lists).collect()
    }

    /// The page of two lists. A list that is in front is the old one.
    pub fn begin_lists(&mut self, cx: &mut Context<Self>) {
        if self.lists.is_none() {
            let first = self.table().filter(|_| self.page == Page::Table).and_then(|t| t.path.clone()).filter(|p| is_list(p));
            self.open_lists([first, None], None, cx);
        }
        self.page = Page::Lists;
        cx.notify();
    }

    /// Whether a person set the key, the header row or how a column is compared. None of it is in a file.
    pub fn lists_decided(&self) -> bool {
        self.lists.as_ref().is_some_and(|l| !l.aside.is_empty() || l.work.as_ref().or(l.before.as_ref()).is_some_and(|w| !decided(w).is_empty()))
    }

    /// Whether the comparison in front may go. One with settings of a person asks once.
    fn may_drop_lists(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.lists_decided() {
            return true;
        }
        if self.sure.sure("comparison") {
            self.forget_comparison();
            return true;
        }
        self.say("The settings of this comparison are not saved. Save the report, or repeat this to discard them.", false, cx);
        false
    }

    pub fn close_lists(&mut self, cx: &mut Context<Self>) {
        if self.lists_decided() {
            return self.ask_drop("Close the comparison?", "Its settings are in no file. Save the report first to keep what it found.", "Close", cx, |s, _, cx| {
                s.drop_lists(cx);
            });
        }
        self.drop_lists(cx);
    }

    /// Its settings were let go. Those of last time that this window does not hold stay kept: nobody saw them.
    fn forget_comparison(&mut self) {
        if let Some(at) = self.lists.as_ref().and_then(|l| comparison_place(&l.files)).filter(|at| self.drafts.holds(at)) {
            self.drafts.done(&at);
        }
    }

    /// The settings of the comparison, which are in no file.
    pub fn lists_work(&self) -> Option<Unsaved> {
        let l = self.lists.as_ref().filter(|_| self.lists_decided())?;
        let now = l.work.as_ref().or(l.before.as_ref()).map(|w| decided(w)).unwrap_or_default();
        let pairs: Vec<Value> = now.iter().chain(&l.aside).map(|(names, c)| {
            let modes: Vec<(u16, &str)> = c.modes.iter().map(|(i, m)| (*i, match m { Mode::Numbers => "numbers", Mode::Text => "text", Mode::Out => "out" })).collect();
            json!({"sheets": names, "head": c.head, "key": c.key, "modes": modes, "apart": c.apart,
                "any_capitals": c.any_capitals, "any_zeros": c.any_zeros, "strict_spaces": c.strict_spaces})
        }).collect();
        Some(Unsaved { file: comparison_place(&l.files)?, text: json!({"files": l.files.iter().map(|f| f.as_ref().map(|f| f.to_string_lossy())).collect::<Vec<_>>(), "pairs": pairs}).to_string(), was: marks(&l.files) })
    }

    /// The comparison whose settings were never saved, opened again. The settings go in once both files are read.
    pub(crate) fn bring_back_comparison(&mut self, left: &[PathBuf], cx: &mut Context<Self>) {
        for at in left.iter().filter(|f| f.to_string_lossy().starts_with(COMPARISON)) {
            let files = self.drafts.look(at, "").and_then(|d| serde_json::from_str::<Value>(&d.text).ok()).and_then(|v| serde_json::from_value::<Two<Option<PathBuf>>>(v["files"].clone()).ok());
            if let Some(files) = files.filter(|f| f.iter().all(|f| f.as_ref().is_some_and(|f| f.is_file()))) {
                return self.open_lists(files, None, cx);
            }
        }
    }

    fn drop_lists(&mut self, cx: &mut Context<Self>) {
        self.forget_comparison();
        self.lists = None;
        if self.page == Page::Lists {
            self.page = if self.tables.is_empty() { Page::Home } else { Page::Table };
            self.draw(cx);
        }
        cx.notify();
    }

    pub fn open_lists(&mut self, files: Two<Option<PathBuf>>, guessed: Option<&'static str>, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.agreed) && !self.may_drop_lists(cx) {
            return;
        }
        let (company, turn) = (self.company.clone(), self.lists.take().map_or(0, |l| l.turn));
        self.lists = Some(Lists { files, guessed, dates: [None, None], work: None, before: None, aside: vec![], wrong: [None, None], busy: false, turn, front: 0, tab: Tab::Changed, picked: None, waits: None, unfold: false, company, list: Rows(ListState::new(0, ListAlignment::Top, px(400.))), remarks: false, bar: BarState::new(cx), behind: Inputs::default(), old: None, locked: false, stay: None });
        (self.page, self.notice) = (Page::Lists, None);
        self.read_lists(cx);
    }

    fn set_list(&mut self, side: usize, f: PathBuf, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.agreed) && !self.may_drop_lists(cx) {
            return;
        }
        if let Some(l) = &mut self.lists {
            l.files[side] = Some(f);
            // It was for the other file: the settings were let go, or there were none.
            (l.work, l.before) = (None, None);
            l.aside.clear();
        }
        self.read_lists(cx);
    }

    fn ask_list(&mut self, side: usize, cx: &mut Context<Self>) {
        // Asked before the dialog, so that nobody picks a file for nothing.
        if !self.may_drop_lists(cx) {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Select".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut p))) = rx.await else { return };
            this.update(cx, |s, cx| {
                p.sort();
                s.agreed = p.len() == 1 || p.len() == 2;
                match p.as_slice() {
                    [a, b] => s.open_two(a.clone(), b.clone(), cx),
                    [a] => s.set_list(side, a.clone(), cx),
                    _ => s.say("Select one file, or both versions at once.", false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Looks whether the two files are those that were compared. When one changed the comparison goes at once, and both are read again as soon
    /// as nobody writes them any more. `now`: without waiting for a second look.
    pub(crate) fn look_at_lists(&mut self, now: bool, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lists else { return };
        // What is being read or compared is looked at when it is there.
        if l.busy || l.files.iter().any(Option::is_none) {
            return;
        }
        let look = if now { l.behind.look_now() } else { l.behind.look() };
        let why = match next(look) {
            Next::Nothing if l.locked && l.files.iter().flatten().all(|f| crate::fresh::opens(f)) => String::new(),
            Next::Nothing => return,
            Next::Old(why) => {
                l.old = Some(why);
                return cx.notify();
            }
            Next::Read(why) => why,
        };
        let stay = l.work.as_ref().and_then(|w| Some(Stay { sheets: w.pages(w.pairs.get(l.front)?.at).map(|p| p.name.clone()), tab: l.tab, why }));
        let stay = stay.or_else(|| l.stay.take());
        self.compare_files(stay, cx);
    }

    /// Reads both files, also again after somebody changed them, and keeps what was decided for a sheet.
    fn read_lists(&mut self, cx: &mut Context<Self>) {
        self.compare_files(None, cx);
    }

    /// The same. `stay`: nobody asked for it, so what is in front stays there, and the sheets stay together as they are.
    fn compare_files(&mut self, stay: Option<Stay>, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lists else { return };
        l.turn += 1;
        // Before they are read, so that a change while they are read is seen.
        l.behind = Inputs::of(l.files.iter().flatten());
        (l.old, l.locked, l.stay) = (None, false, None);
        (l.wrong, l.picked, l.waits, l.front) = ([None, None], None, None, 0);
        l.dates = [0, 1].map(|s| Some(chrono::DateTime::<chrono::Local>::from(l.files[s].as_ref()?.metadata().ok()?.modified().ok()?).format("%Y-%m-%d %H:%M").to_string()));
        let before = l.work.take().or_else(|| l.before.take());
        l.before = before.clone();
        let [Some(a), Some(b)] = l.files.clone() else { return cx.notify() };
        l.busy = true;
        let (turn, files) = (l.turn, [a, b]);
        let aside = l.aside.clone();
        // What was decided for these two files last time. Looked at only, so that it stays until it is in the comparison. It was looked at
        // before when both files are only read again, and what was decided in this window since then wins over it.
        let at = comparison_place(&l.files).filter(|at| before.is_none() && !self.drafts.holds(at));
        let kept = at.and_then(|at| self.drafts.look(&at, &marks(&l.files)));
        if stay.is_none() {
            files.iter().rev().for_each(|f| self.remember(f));
        }
        let brought = kept.as_ref().map(|d| d.moved_on);
        let kept = kept.map(|d| d.text);
        let as_before = stay.is_some();
        let work = cx.background_spawn(async move {
            // A file that another program holds is tried again. It may have let go of it by the time the other one is read.
            let shut = || files.iter().any(|f| f.is_file() && !crate::fresh::opens(f));
            let held = shut();
            let done = match files.each_ref().map(|f| Book::open(f).map(Arc::new)) {
                [Ok(a), Ok(b)] => {
                    let mut w = Work::new([a, b]);
                    if let Some(before) = before.as_deref().filter(|_| as_before) {
                        w.pair_as(before);
                    }
                    let (set, waited) = (before.as_deref().map(decided).unwrap_or_default(), aside.len());
                    let gone: Vec<_> = set.into_iter().chain(aside).filter(|(names, choice)| !w.settle(names, choice.clone())).collect();
                    // How many of those of last time are in it, of how many.
                    let kept = kept.map(|text| {
                        let (all, found) = decisions(&text);
                        (found.into_iter().map(|(names, choice)| w.settle(&names, choice)).filter(|fits| *fits).count(), all)
                    });
                    Ok((w, gone, waited, kept.unwrap_or_default()))
                }
                [a, b] => Err([a.err(), b.err()]),
            };
            let locked = done.is_err() && (held || shut());
            (done, locked)
        });
        cx.spawn(async move |this, cx| {
            let (done, locked) = work.await;
            this.update(cx, |s, cx| {
                let Some(l) = s.lists.as_mut().filter(|l| l.turn == turn) else { return };
                l.busy = false;
                match done {
                    Ok((w, gone, waited, (fit, all))) => {
                        // The first sheet in which something changed is in front.
                        l.front = w.pairs.iter().position(|p| p.found.as_ref().is_ok_and(|f| !out::sum_of(f).same())).unwrap_or(0);
                        (l.work, l.before) = (Some(Arc::new(w)), None);
                        let gone = { l.aside = gone; l.aside.len() };
                        l.first_tab();
                        let again = stay.as_ref().filter(|s| !s.why.is_empty()).map(|s| format!("{}. {AGAIN}", s.why));
                        if let Some(stay) = stay {
                            l.stay_at(&stay);
                        }
                        if let (Some(moved_on), Some(at)) = (brought, comparison_place(&l.files)) {
                            let was = marks(&l.files);
                            s.notice = Some(if fit == all && s.lists_decided() {
                                // From now on they are this window's, and go once the person lets go of them.
                                let _ = s.drafts.find(&at, &was);
                                said("the settings of the comparison", moved_on)
                            } else {
                                let place = s.drafts.unread(&at).map_or_else(|| "Their text is still kept, but it could not be written to a file of its own. Make room on the disk, then open the two files again".to_string(), |to| format!("Their text is in {}", to.display()));
                                let which = if fit == 0 { "The settings of this comparison from last time fit no sheet of these files any more, so they are not used.".to_string() } else { format!("Settings of this comparison from last time are back for {fit} of {all} pairs of sheets. The others fit no sheet of these files any more, so they are not used.") };
                                (format!("{which} {place}."), false)
                            });
                        } else if gone > 0 {
                            s.notice = Some((format!("What you set for {gone} {} of sheets is not used now: a sheet of that name is not in these files any more. It is kept. When the sheet has its name again, choose Reload files.", if gone == 1 { "pair" } else { "pairs" }), false));
                        } else if waited > 0 {
                            s.notice = Some(("The sheets have their names again, so what you set for them is used again.".into(), true));
                        } else if let Some(again) = again.filter(|_| s.page == Page::Lists && s.notice.as_ref().is_none_or(|n| n.0.ends_with(AGAIN))) {
                            s.notice = Some((again, true));
                        }
                    }
                    Err(e) => (l.wrong, l.locked, l.stay) = (e, locked, stay),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Compares two sheets with what a person decided, in the place of the same two or as new ones.
    fn run_lists(&mut self, at: Two<usize>, choice: Choice, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lists else { return };
        let Some(books) = l.work.as_ref().map(|w| w.books.clone()) else { return };
        // It counts as decided from now on: Reload takes it along, and Close asks, also before the comparison is done.
        if let Some(p) = l.work.as_mut().map(Arc::make_mut).and_then(|w| w.pairs.iter_mut().find(|p| p.at == at)) {
            p.choice = choice.clone();
        }
        l.turn += 1;
        (l.busy, l.picked) = (true, None);
        let turn = l.turn;
        let work = cx.background_spawn(async move { Work { books, pairs: vec![] }.run(at, choice) });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            this.update(cx, |s, cx| {
                let Some(l) = s.lists.as_mut().filter(|l| l.turn == turn) else { return };
                l.busy = false;
                if let Some(w) = l.work.as_mut().map(Arc::make_mut) {
                    match w.pairs.iter().position(|p| p.at == at) {
                        Some(i) => {
                            (w.pairs[i], l.front) = (done, i);
                            l.show(l.tab);
                        }
                        None => {
                            w.pairs.push(done);
                            l.front = w.pairs.len() - 1;
                            l.first_tab();
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn decide(&mut self, f: impl FnOnce(&mut Choice), cx: &mut Context<Self>) {
        let Some(l) = &self.lists else { return };
        // A second decision before the first is done would begin from the old one, and lose the first.
        if l.busy {
            return self.say("The comparison is still running. Try again when it is finished.", false, cx);
        }
        let Some((at, mut ch)) = l.work.as_ref().and_then(|w| w.pairs.get(l.front)).map(|p| (p.at, p.choice.clone())) else { return };
        f(&mut ch);
        self.run_lists(at, ch, cx);
    }

    fn press_list(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(l) = &mut self.lists else { return };
        l.picked = Some(i);
        // On the page of the columns a second press goes to the next way to compare.
        let next = l.now().filter(|_| l.tab == Tab::Columns).and_then(|(_, _, f)| {
            // The rows stand in the order of the page, and not of the pairs.
            let i = *Lists::columns(f).get(i)?;
            let p = f.pairs.get(i).filter(|_| !f.key.contains(&i))?;
            Some((f.lists[0].cols[p.at[0]], match p.mode { Mode::Numbers => Mode::Text, Mode::Text => Mode::Out, Mode::Out => Mode::Numbers }))
        });
        if let Some((col, m)) = next {
            self.decide(|c| _ = c.modes.insert(col, m), cx);
            if let Some(l) = &mut self.lists {
                l.picked = Some(i);
            }
        }
        cx.notify();
    }

    pub fn write_lists(&mut self, kind: As, cx: &mut Context<Self>) {
        self.look_at_lists(true, cx);
        if self.lists.as_ref().is_some_and(|l| l.busy) {
            return self.say("The comparison is still running. Save when it is finished.", false, cx);
        }
        if let Some(why) = self.lists.as_ref().and_then(|l| l.old.clone()) {
            return self.say(format!("Not saved: {why}. The comparison is of the older files. Put the file back, or select another one."), false, cx);
        }
        let Some((l, w)) = self.lists.as_ref().and_then(|l| Some((l, l.work.clone()?))) else { return self.say("There is no comparison to save yet. Select both files first.", false, cx) };
        let company = l.company.read(cx).text().trim().to_string();
        crate::state::keep_company(&company);
        let folder = l.files[1].as_ref().and_then(|f| f.parent()).map(Path::to_path_buf).unwrap_or_default();
        let name = format!("Changes {}", w.books.iter().map(|b| Path::new(&b.name).file_stem().unwrap_or_default().to_string_lossy().into_owned()).collect::<Vec<_>>().join(" to "));
        self.jobs += 1;
        let guessed = l.guessed;
        let mut basis = crate::fresh::Basis(vec![l.behind.clone()], vec![], None);
        let work = cx.background_spawn(async move {
            let mut r = out::report(&w, &company);
            if let Some(g) = guessed {
                out::guessed(&mut r, g);
            }
            r
        });
        cx.spawn(async move |this, cx| {
            let r = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                keep_unless(&r, kind, &folder, &name, move |s: &mut Self, to| crate::sql::not_over(to, &s.open_files()).or_else(|| basis.moved()), cx, |s: &mut Self, text, good, cx| s.say(text, good, cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    // ---------- how it looks

    fn list_chip(&self, id: SharedString, name: String, on: bool) -> Stateful<Div> {
        let t = &self.theme;
        quarter_kit::reach(t, div().id(id)).role(Role::CheckBox).aria_label(SharedString::from(name.clone())).aria_selected(on).flex().flex_none().max_w_full().items_center().gap_1p5().h(px(28.)).px(px(9.)).rounded_full().cursor_pointer().text_size(px(quarter_kit::scale::LABEL)).bg(crate::view::soft(t)).when(on, |d| d.bg(c(t.action_soft)).text_color(c(t.action_soft_ink)).font_weight(FontWeight::MEDIUM)).when(!on, |d| d.hover(|h| h.bg(crate::view::soft_hover(t)))).child(div().min_w_0().truncate().child(name))
    }

    /// One of the two files, and the row with its names.
    fn list_file(&self, l: &Lists, s: usize, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let file = l.files[s].as_ref();
        // Only the word is in a colour: the old one in the colour of what went, the new one in the colour of what came.
        let ink = [t.removed_ink, t.added_ink][s];
        div().flex().flex_col().gap_1().p_3().rounded(px(14.)).bg(crate::view::soft(t))
            .child(div().flex().items_center().gap_2().child(div().flex_none().text_size(px(quarter_kit::scale::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(c(ink)).child(["Old", "New"][s])).child(div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::MEDIUM).child(file.map(|f| name_of(f)).unwrap_or_default())).children(l.dates[s].as_ref().map(|d| div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(format!("modified {d}"))))).child(button(t, ("list-file", s), if file.is_some() { "Change file…" } else { "Select file…" }, None, if file.is_none() { Kind::Primary } else { Kind::Quiet }, cx.listener(move |x, _, _, cx| x.ask_list(s, cx)))))
            .children(l.wrong[s].as_ref().map(|e| div().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).text_color(c(t.removed_ink)).child(format!("Not read: {e}."))))
            // Also when nothing could be compared: these two buttons are the way out of a wrong row.
            .children(l.work.as_deref().and_then(|w| Some((w, w.pairs.get(l.front)?))).map(|(w, p)| {
                let found = p.heads[s];
                let first = found.and_then(|h| { let rows = &w.pages(p.at)[s].rows; rows.get(rows.partition_point(|r| r.at < h)) }).map(|r| r.cells.iter().take(5).map(|c| c.1.to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                // A row that was asked for may be empty, and the next press goes on from there.
                let head = p.choice.head[s].or(found);
                let to = move |by: i32| move |c: &mut Choice| c.head[s] = Some(head.unwrap_or(0).saturating_add_signed(by));
                div().flex().items_center().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(div().flex_1().min_w_0().child(div().truncate().child(match (head, found) { (Some(h), Some(_)) => format!("Header row: {h}"), (Some(h), None) if h > 0 => format!("Row {h} is empty"), _ => "No header row".into() })).when(!first.is_empty(), |d| d.child(div().truncate().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(first))))
                    .child(icon_button(t, ("head-up", s), "chevron-up", "Move header up one row", false, cx.listener(move |x, _, _, cx| x.decide(to(-1), cx)))).child(icon_button(t, ("head-down", s), "chevron-down", "Move header down one row", false, cx.listener(move |x, _, _, cx| x.decide(to(1), cx))))
            }))
    }

    /// The sheets that belong together, and those without a partner. Two presses bring two of them together.
    fn list_sheets(&self, l: &Lists, w: &Work, cx: &Context<Self>) -> Option<Div> {
        let t = &self.theme;
        let alone: Vec<(usize, usize)> = [0, 1].into_iter().flat_map(|s| w.alone(s).into_iter().map(move |i| (s, i))).filter(|(s, i)| !w.books[*s].pages[*i].rows.is_empty()).collect();
        if w.pairs.len() == 1 && alone.is_empty() {
            return None;
        }
        let (first, last) = out::order(w);
        let line = |id: SharedString, name: String, on: bool| quarter_kit::reach(t, div().id(id)).role(Role::ListItem).aria_label(SharedString::from(name.clone())).aria_selected(on).flex().items_center().gap_2().h(px(28.)).px_2().rounded_md().cursor_pointer().when(on, |d| d.bg(c(t.surface_selected))).when(!on, |d| d.hover(|h| h.bg(c(t.surface_hover)))).child(div().flex_1().min_w_0().truncate().child(name));
        Some(div().flex().flex_col().gap_0p5().child(small_title(t, "Sheets"))
            .children(first.iter().chain(if l.unfold || last.contains(&l.front) { &last[..] } else { &[] }).map(|i| (*i, &w.pairs[*i])).map(|(i, p)| {
                let (text, ink) = match &p.found {
                    _ if l.old.is_some() => ("not checked".into(), t.changed_ink),
                    Ok(f) => {
                        let s = out::sum_of(f);
                        let (text, look) = s.short();
                        (text, if look { t.changed_ink } else if s.same() { t.added_ink } else { t.ink })
                    }
                    Err(_) => ("not checked".into(), t.removed_ink),
                };
                line(format!("sheet {i}").into(), out::title(w, p), i == l.front).child(div().flex_none().text_size(px(quarter_kit::scale::LABEL)).text_color(c(ink)).child(text))
                    .child(icon_button(t, ("unpair", i), "x", "Do not compare these sheets", false, cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(l) = s.lists.as_mut().filter(|l| !l.busy) {
                            if let Some(w) = l.work.as_mut().map(Arc::make_mut) {
                                w.pairs.remove(i);
                                // The sheets in front stay in front when a pair above them goes.
                                if i < l.front {
                                    l.front -= 1;
                                }
                                l.front = l.front.min(w.pairs.len().saturating_sub(1));
                            }
                            l.first_tab();
                        }
                        cx.notify();
                    })))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(l) = &mut s.lists {
                            l.front = i;
                            l.first_tab();
                        }
                        cx.notify();
                    }))
            }))
            .children(out::quiet_line(w).map(|q| if l.old.is_some() { "The other sheets are not checked.".to_string() } else { q }).map(|q| quarter_kit::reach(t, div().id("quiet")).role(Role::Button).aria_label(SharedString::from(q.clone())).flex().items_start().gap_2().px_2().py_1p5().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover))).child(icon(if l.unfold { "chevron-down" } else { "chevron-right" }, 12., c(t.ink_3))).child(div().flex_1().min_w_0().max_h(px(90.)).overflow_hidden().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).text_color(c(t.added_ink)).child(q)).on_click(cx.listener(|s, _, _, cx| {
                if let Some(l) = &mut s.lists {
                    l.unfold = !l.unfold;
                }
                cx.notify();
            }))))
            .children(alone.into_iter().map(|(s, i)| {
                let on = l.waits == Some((s, i));
                line(format!("alone {s} {i}").into(), w.books[s].pages[i].name.clone(), on).child(div().flex_none().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.changed_ink)).child(if on { "now click the matching sheet" } else { ["only in the old file", "only in the new file"][s] }))
                    .on_click(cx.listener(move |x, _, _, cx| {
                        let Some(l) = x.lists.as_mut().filter(|l| !l.busy) else { return };
                        match l.waits.take() {
                            Some((o, j)) if o != s => x.run_lists(if s == 0 { [i, j] } else { [j, i] }, Choice::default(), cx),
                            Some(w) if w == (s, i) => {}
                            _ => l.waits = Some((s, i)),
                        }
                        cx.notify();
                    }))
            })))
    }

    /// The key, why it is this one, and the rules.
    fn list_rules(&self, p: &Both, f: &Found, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let quiet = |s: String| div().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).text_color(c(t.ink_2)).child(s);
        let rule = |id: &'static str, name: &str, on: bool, f: fn(&mut Choice)| self.list_chip(id.into(), name.into(), on).when(on, |d| d.child(icon("check", 12., c(t.action)))).on_click(cx.listener(move |s, _, _, cx| s.decide(f, cx)));
        div().flex().flex_col().gap_2()
            .child(div().flex().items_center().child(div().flex_1().child(small_title(t, "Key column (matches the rows)"))).when(p.choice.key.is_some(), |d| d.child(button(t, "propose", "Reset to suggested key", None, Kind::Quiet, cx.listener(|s, _, _, cx| s.decide(|c| c.key = None, cx))))))
            .child(div().flex().items_start().gap_2().when(f.doubt.is_some(), |d| d.p_2().rounded_lg().bg(c(t.changed_bg)).child(icon("alert", 15., c(t.changed_edge)))).child(div().flex_1().min_w_0().child(quiet(f.why.clone())).children(f.doubt.clone().map(quiet))))
            .child(div().flex().flex_wrap().gap_1p5().children(f.pairs.iter().enumerate().map(|(i, pair)| {
                let on = f.key.contains(&i);
                let mut key: Vec<u16> = f.key.iter().map(|k| f.lists[0].cols[f.pairs[*k].at[0]]).collect();
                let col = f.lists[0].cols[pair.at[0]];
                if on { key.retain(|k| *k != col) } else { key.push(col) }
                self.list_chip(format!("key {i}").into(), out::column(f, i), on).child(div().flex_none().text_color(c(t.ink_3)).child(format!("{:.0} %", (pair.once * 100.).floor())))
                    .on_click(cx.listener(move |s, _, _, cx| if key.is_empty() { s.say("The key needs at least one column. Select a different column first.", false, cx) } else { let k = key.clone(); s.decide(|c| c.key = Some(k), cx) }))
            })))
            .child(quiet("The percentage is the share of rows with a unique value in that column.".into()))
            .child(small_title(t, "Ignore"))
            .child(div().flex().flex_wrap().gap_1p5()
                .child(rule("r-space", "Extra spaces", !p.choice.strict_spaces, |c| c.strict_spaces = !c.strict_spaces))
                .child(rule("r-capital", "Upper/lower case: abc, ABC", p.choice.any_capitals, |c| c.any_capitals = !c.any_capitals))
                .child(rule("r-zero", "Leading zeros: 0012, 12", p.choice.any_zeros, |c| c.any_zeros = !c.any_zeros)))
    }

    /// The whole text of the row that is picked: the list cuts long cells off.
    fn list_detail(&self, l: &Lists, f: &Found, i: usize, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let (cells, at) = l.row(i);
        let place = match at { [Some(a), Some(b)] => format!("Row {a} of the old list, row {b} of the new list"), [Some(a), None] => format!("Row {a} of the old list"), [None, Some(b)] => format!("Row {b} of the new list"), _ => String::new() };
        let apart = Lists::columns(f).get(i).and_then(|i| f.pairs.get(*i)).filter(|p| l.tab == Tab::Columns && (p.renamed.is_some() || p.respelled == Some(true))).map(|p| f.lists[0].cols[p.at[0]]);
        quarter_kit::dock::region(t).flex().flex_col().flex_none().max_h(px(220.))
            .child(div().id("detail").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_4().py_2().gap_1().children(l.heads(f).into_iter().zip(cells).filter(|x| !x.1.is_empty()).map(|((n, _), v)| div().flex().gap_3().child(div().flex_none().w(px(110.)).truncate().text_color(c(t.ink_3)).child(n)).child(div().flex_1().min_w_0().line_height(relative(1.45)).child(v)))).when(!place.is_empty(), |d| d.child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(place))))
            .children(apart.map(|col| div().px_4().pb_2().child(button(t, "apart", "Treat as two different columns", None, Kind::Quiet, cx.listener(move |s, _, _, cx| s.decide(|c| _ = c.apart.insert(col), cx))))))
    }

    pub fn lists_page(&self, l: &Lists, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        // A version in both names is no guess that a person has to confirm.
        let asks = l.guessed.filter(|g| *g != VERSIONS);
        let left = quarter_kit::dock::region(t).flex().flex_col().flex_none().w(px(370.)).min_h_0()
            .child(div().id("list-left").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().p_3().gap_3()
                .child(self.list_file(l, 0, cx))
                .when(l.files.iter().any(Option::is_some), |d| d.child(div().flex().flex_col().gap_1()
                    .child(div().flex().gap_2()
                        .child(button(t, "swap", "Swap old and new", Some("replace"), Kind::Quiet, cx.listener(|s, _, _, cx| {
                            if !s.may_drop_lists(cx) {
                                return;
                            }
                            if let Some(l) = &mut s.lists {
                                l.files.swap(0, 1);
                                (l.work, l.before, l.guessed) = (None, None, None);
                                l.aside.clear();
                            }
                            s.read_lists(cx);
                        })))
                        .when(asks.is_some(), |d| d.child(button(t, "order-right", "Order is correct", Some("check"), Kind::Quiet, cx.listener(|s, _, _, cx| {
                            if let Some(l) = &mut s.lists {
                                l.guessed = None;
                            }
                            cx.notify();
                        }))))
                        .when(asks.is_none() && l.files.iter().all(Option::is_some), |d| d.child(button(t, "again", "Reload files", Some("refresh-cw"), Kind::Quiet, cx.listener(|s, _, _, cx| s.read_lists(cx))))))
                    .children(asks.map(|g| div().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).text_color(c(t.changed_ink)).child(format!("Old and new were guessed {g}. Check the order."))))))
                .child(self.list_file(l, 1, cx))
                .children(l.work.as_deref().and_then(|w| self.list_sheets(l, w, cx)))
                .children(l.now().map(|(_, p, f)| self.list_rules(p, f, cx))))
            .when(l.work.is_some(), |d| d.child(div().flex().flex_col().flex_none().gap_2().p_3()
                .child(div().flex().items_center().h(px(30.)).px_2().rounded_md().bg(c(t.surface_hover)).child(div().flex_1().min_w_0().child(l.company.clone())))
                .child(div().flex().gap_2().child(button(t, "lists-page", "Save report…", Some("file-text"), Kind::Primary, cx.listener(|s, _, _, cx| s.write_lists(As::Page, cx)))).child(button(t, "lists-excel", "Export to Excel…", None, Kind::Quiet, cx.listener(|s, _, _, cx| s.write_lists(As::Excel, cx)))))));
        let right = match (&l.work, l.now()) {
            (None, _) if l.busy => quarter_kit::dock::region(t).flex_1().child(message(t, "columns-2", "Reading both lists", &[], None)),
            (None, _) => quarter_kit::dock::region(t).flex_1().child(message(t, "columns-2", "Compare two lists", &["Select the old and the new version of a BOM, a cable list, test results or an I/O list, or drop both files here.".into(), "Excel (.xlsx, .xlsm) and text (.csv, .tsv) are supported. The files are not changed, and no data leaves this computer.".into(), "No files at hand? The example is two versions of a made-up BOM. You choose a folder to put them in.".into()], Some(button(t, "lists-example", "Try the example…", Some("flask-conical"), Kind::Quiet, cx.listener(|s, _, _, cx| s.ask_boms(cx))).into_any_element()))),
            (Some(w), None) => quarter_kit::dock::region(t).flex_1().child(message(t, "alert", "Not checked", &[w.pairs.get(l.front).and_then(|p| p.found.as_ref().err()).map_or("No sheets match between the two files. Click a sheet on the left, then the sheet to compare it with.".into(), |e| format!("{e}. Use the − and + buttons of each file to move its header row."))], w.pairs.get(l.front).map(|_| button(t, "anew", "Reset to suggested settings", None, Kind::Primary, cx.listener(|s, _, _, cx| s.decide(|c| *c = Choice::default(), cx))).into_any_element()))),
            (Some(w), Some((_, p, f))) => self.list_found(l, w, p, f, cx),
        };
        crate::view::page(t).child(div().flex().flex_col().flex_1().min_h_0().min_w_0().gap(px(quarter_kit::scale::GAP)).child(self.tabs(cx)).child(quarter_kit::dock::split(&t).flex_1().min_h_0().child(left).child(right)))
    }

    fn list_found(&self, l: &Lists, w: &Work, p: &Both, f: &Found, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let mark = |s: &Sum| if !s.whole() || (!s.same() && s.parts_open > 0) { (t.changed_ink, "alert") } else if s.same() { (t.added_ink, "check") } else { (t.ink, "columns-2") };
        let s = out::sum(w);
        let ((ink, sign), (head, below)) = match &l.old {
            Some(why) => ((t.changed_ink, "alert"), (format!("Not checked: {why}. What stands below is about the older files."), String::new())),
            None => (mark(&s), s.lines()),
        };
        let several = w.pairs.len() > 1 && l.old.is_none();
        let n = l.rows(f, l.tab);
        if l.list.0.item_count() != n {
            l.list.0.reset_with_uniform_height(n, px(ROW));
        }
        let heads = l.heads(f);
        let shares: Vec<f32> = heads.iter().map(|h| h.1).collect();
        let total: f32 = shares.iter().sum();
        let shown = list(l.list.0.clone(), cx.processor(move |s: &mut Self, i: usize, _, cx| {
                let t = &s.theme;
                let Some(l) = &s.lists else { return div().into_any_element() };
                let on = l.picked == Some(i);
                let told = l.told(i);
                quarter_kit::reach(t, div().id(("list-row", i))).role(Role::ListItem).aria_selected(on).flex().w_full().min_h(px(ROW)).items_start().py(px(5.)).px_3().cursor_pointer().when(on, |d| d.bg(c(t.surface_selected))).when(!on, |d| d.hover(|h| h.bg(c(t.surface_hover))))
                    .children(if told.is_some() { vec![] } else { l.row(i).0 }.into_iter().zip(&shares).enumerate().map(|(k, (text, share))| {
                        let ink = match (l.tab, k) { (Tab::Changed, 2) => t.removed_ink, (Tab::Changed, 3) => t.added_ink, (_, 0) => t.ink, _ => t.ink_2 };
                        // Only the key is cut: it can be a list of a hundred designators. The old and the new value never are.
                        div().flex_none().w(relative(share / total)).pr_3().text_color(c(ink)).text_size(px(quarter_kit::scale::LABEL)).line_height(px(18.)).child(div().w_full().when(k == 0, |d| d.line_clamp(3).text_ellipsis()).child(flat(&text)))
                    }))
                    .children(told.map(|told| {
                        let wide = |k: usize| relative(shares[k] / total);
                        // Each column of the parts is one line, with its old and its new value side by side.
                        let value = |l: &out::Line, s: usize| l.of(s).map(|(n, v)| {
                            let name = format!("{n}: ");
                            let pale = HighlightStyle { color: Some(c(t.ink_3)), ..HighlightStyle::default() };
                            let part = 0..name.len();
                            StyledText::new(format!("{name}{}{}", flat(v), if l.open { " (not checked)" } else { "" })).with_highlights([(part, pale)])
                        });
                        div().flex().w_full().text_size(px(quarter_kit::scale::LABEL)).line_height(px(18.)).text_color(c(t.ink_2))
                            .child(div().flex_none().w(wide(0)).pr_3().text_color(c(t.ink)).child(out::few(&told.names)))
                            .child(div().flex_none().w(wide(1)).pr_3().child(told.what))
                            .child(div().flex().flex_col().flex_1().min_w_0().children(told.lines.iter().map(|l| div().flex().w_full().children([0, 1].map(|s| div().flex_none().w(relative(0.5)).pr_3().text_color(c(t.ink)).children(value(l, s)))))))
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| s.press_list(i, cx)))
                    .into_any_element()
        })).size_full();
        let empty = match l.tab { Tab::Parts => "No reference designator column was found, or no part changed.", Tab::Changed => "No changed cells in the rows that were compared.", Tab::Added => "No added rows.", Tab::Removed => "No removed rows.", Tab::Open => "Every row and every cell was checked.", Tab::Equal => "No cells with the same value were written differently.", Tab::Columns => "", Tab::Formulas => "No formulas with the same result were changed, or the files have no formulas.", Tab::Beside => "No differences in the rows above the header or in the sheet names." };
        let notes: Vec<String> = f.notes.iter().cloned().chain(w.books.iter().flat_map(|b| b.notes.iter().map(move |n| format!("{}: {}.", b.name, n.trim_end_matches('.'))))).chain(out::missing(w)).collect();
        quarter_kit::dock::split(&t).flex_col().flex_1().min_w_0().min_h_0()
            .child(quarter_kit::dock::region(t).flex().flex_col().flex_1().min_h_0()
                .child(div().flex().flex_none().items_center().gap_2().px_4().min_h(px(48.)).py_2().child(icon(sign, 18., c(ink))).child(div().flex_1().min_w_0().text_size(px(quarter_kit::scale::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(c(ink)).child(head).when(!several && !below.is_empty(), |d| d.child(div().pt_0p5().text_size(px(quarter_kit::scale::LABEL)).font_weight(FontWeight::NORMAL).text_color(c(t.ink_2)).child(below)))).when(l.busy, |d| d.child(div().flex_none().text_color(c(t.ink_3)).child("Comparing again…"))))
                .when(several, |d| d.child(div().flex_none().px_4().pb_2().text_color(c(t.ink_2)).child(format!("{}: {}", out::title(w, p), out::sum_of(f).line()))))
                .child(div().flex().flex_none().px_3().pb_2().child(div().flex().flex_wrap().items_center().gap_1().p(px(3.)).rounded(px(17.)).bg(crate::view::soft(t)).children(TABS.iter().filter(|t| t.0 != Tab::Parts || f.parts.is_some()).map(|(tab, name)| {
                    let (on, n, count, tab) = (l.tab == *tab, l.rows(f, *tab), l.count(f, *tab), *tab);
                    let quiet = if tab == Tab::Open { n == 0 } else { count.is_none() };
                    quarter_kit::reach(t, div().id(*name)).role(Role::Tab).aria_label(SharedString::from(count.map_or(name.to_string(), |n| format!("{name}, {n}")))).aria_selected(on).flex().flex_none().items_center().gap_1p5().h(px(28.)).px(px(9.)).rounded_full().cursor_pointer().text_size(px(quarter_kit::scale::LABEL)).when(on, |d| d.bg(crate::view::pill_white(t)).shadow(quarter_kit::float_shadow(t)).text_color(c(t.ink)).font_weight(FontWeight::MEDIUM)).when(!on, |d| d.text_color(c(if quiet { t.ink_3 } else { t.ink })).hover(|h| h.bg(crate::view::soft_hover(t)))).when(tab == Tab::Open && n > 0, |d| d.text_color(c(t.changed_ink)).child(icon("alert", 13., c(t.changed_ink)))).child(*name).children(count.map(|n| div().font_weight(FontWeight::SEMIBOLD).text_color(c(t.ink_2)).child(n.to_string())))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let Some(l) = &mut s.lists {
                                l.show(tab);
                            }
                            cx.notify();
                        }))
                }))))
                .child(div().flex().flex_none().h(px(30.)).items_center().mx_3().px_3().rounded(px(8.)).bg(crate::view::soft(t)).children(heads.into_iter().map(|(n, share)| div().flex_none().w(relative(share / total)).pr_3().child(div().truncate().child(small_title(t, n))))))
                .child(if n == 0 { div().flex_1().px_4().py_3().text_color(c(t.ink_2)).child(empty) } else { div().relative().flex_1().min_h_0().child(shown).child(scrollbar(t, &l.bar, l.list.clone())) })
                .when(!notes.is_empty(), |d| d.child(div().id("list-notes").flex_none().max_h(px(110.)).overflow_y_scroll().follows_focus().px_4().py_2().children(notes.into_iter().map(|n| div().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.45)).text_color(c(t.ink_2)).child(n))))))
            .children(l.picked.filter(|i| *i < n).map(|i| self.list_detail(l, f, i, cx)))
    }
}

/// What the names begin with under which the settings of comparisons are kept.
const COMPARISON: &str = "comparison:";

/// Where the settings of a comparison of two files are kept. The name is that of the two files and of no other work, so it is not one of
/// `unfiled`: those are shared, and make room for newer work.
fn comparison_place(files: &Two<Option<PathBuf>>) -> Option<PathBuf> {
    let [Some(a), Some(b)] = files else { return None };
    Some(PathBuf::from(format!("{COMPARISON}{}|{}", a.display(), b.display())))
}

/// How both files stand, to say later whether one of them changed.
fn marks(files: &Two<Option<PathBuf>>) -> String {
    files.iter().flatten().map(|f| f.metadata().map(|m| format!("{} {:?};", m.len(), m.modified().ok())).unwrap_or_default()).collect()
}

/// What a person decided in a comparison, for each pair of sheets by their names.
fn decided(w: &Work) -> Vec<(Two<String>, Choice)> {
    w.pairs.iter().filter(|p| p.choice != Choice::default()).map(|p| (w.pages(p.at).map(|p| p.name.clone()), p.choice.clone())).collect()
}

/// What was decided in the text of a draft, for each pair of sheets by their names, and for how many pairs there was something.
fn decisions(text: &str) -> (usize, Vec<([String; 2], Choice)>) {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let all = v["pairs"].as_array().map_or(0, Vec::len);
    let found = v["pairs"].as_array().into_iter().flatten().filter_map(|p| {
        let part = |k: &str| p[k].clone();
        let modes: Vec<(u16, String)> = serde_json::from_value(part("modes")).ok()?;
        let choice = Choice {
            head: serde_json::from_value(part("head")).ok()?,
            key: serde_json::from_value(part("key")).ok()?,
            modes: modes.into_iter().map(|(i, m)| (i, match m.as_str() { "numbers" => Mode::Numbers, "text" => Mode::Text, _ => Mode::Out })).collect(),
            apart: serde_json::from_value(part("apart")).ok()?,
            any_capitals: p["any_capitals"].as_bool()?,
            any_zeros: p["any_zeros"].as_bool()?,
            strict_spaces: p["strict_spaces"].as_bool()?,
        };
        Some((serde_json::from_value(part("sheets")).ok()?, choice))
    });
    (all, found.collect())
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    fn keeping<'a>(cx: &'a mut gpui::TestAppContext, drafts: &Path) -> (Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, _| s.drafts.dir = Some(drafts.into()));
        (s, cx)
    }

    fn two(name: &str) -> (PathBuf, Two<Option<PathBuf>>) {
        let dir = std::env::temp_dir().join(format!("entropy-draft-lists-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = [dir.join("old.csv"), dir.join("new.csv")];
        std::fs::write(&files[0], "RefDes,Value\nR1,10k\nR2,1k\n").unwrap();
        std::fs::write(&files[1], "RefDes,Value\nR1,12k\nR2,1K\n").unwrap();
        (dir, files.map(Some))
    }

    /// Long enough for the drafts to be written.
    fn later(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(1500));
        cx.run_until_parked();
    }

    fn tick(cx: &mut gpui::VisualTestContext) {
        cx.executor().advance_clock(quarter_kit::inputs::EVERY);
        cx.run_until_parked();
    }

    /// Whether the comparison is Not checked, and how many cells it finds different.
    fn shown(s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext) -> (bool, usize) {
        s.read_with(cx, |s, _| {
            let l = s.lists.as_ref().unwrap();
            (l.old.is_some(), out::sum(l.work.as_ref().expect("compared")).cells)
        })
    }

    #[test]
    fn a_look_at_two_lists_reads_only_what_is_there_and_at_rest() {
        let f = |m: Moved| vec![(PathBuf::from("new.csv"), m)];
        assert_eq!(next(Look::Same), Next::Nothing);
        assert_eq!(next(Look::Moving(f(Moved::Changed))), Next::Old("new.csv changed on disk".into()));
        assert_eq!(next(Look::Moving(vec![])), Next::Old("One of the two files is being written".into()));
        assert_eq!(next(Look::Settled(f(Moved::Changed))), Next::Read("new.csv changed on disk".into()));
        assert_eq!(next(Look::Settled(f(Moved::Back))), Next::Read("new.csv changed on disk".into()));
        assert_eq!(next(Look::Settled(f(Moved::Gone))), Next::Old("new.csv is no longer there".into()));
        // One changed and the other is gone: there are no two files to compare.
        assert!(matches!(next(Look::Settled([f(Moved::Changed), f(Moved::Gone)].concat())), Next::Old(_)));
    }

    /// The comparison stood there as it was when one of the two files got other values, and a report of it could be saved.
    #[gpui::test]
    fn lists_that_change_on_disk_are_compared_again(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("fresh");
        let new = files[1].clone().unwrap();
        let (s, cx) = keeping(cx, &dir.join("kept"));
        s.update(cx, |s, cx| s.open_lists(files, None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.decide(|c| c.any_capitals = true, cx));
        cx.run_until_parked();
        s.update(cx, |s, _| s.lists.as_mut().unwrap().show(Tab::Columns));
        assert_eq!(shown(&s, cx), (false, 1));
        std::fs::write(&new, "RefDes,Value\nR1,10k\nR2,1K\n").unwrap();
        tick(cx);
        assert_eq!(shown(&s, cx), (true, 1), "Not checked before it is read");
        tick(cx);
        assert_eq!(shown(&s, cx), (false, 0));
        s.read_with(cx, |s, _| {
            let l = s.lists.as_ref().unwrap();
            assert!(l.tab == Tab::Columns && l.work.as_ref().unwrap().pairs[0].choice.any_capitals, "what a person set and looks at stays");
            assert_eq!(s.notice.clone().map(|n| n.0.to_string()).unwrap_or_default(), format!("new.csv changed on disk. {AGAIN}"));
        });
        // It goes: there is no answer, and nothing to save.
        std::fs::remove_file(&new).unwrap();
        tick(cx);
        tick(cx);
        assert!(shown(&s, cx).0);
        s.update(cx, |s, cx| s.write_lists(As::Page, cx));
        cx.run_until_parked();
        assert!(!cx.did_prompt_for_new_path(), "a report of a file that is gone");
        assert!(s.read_with(cx, |s, _| s.notice.as_ref().is_some_and(|n| !n.1 && n.0.contains("Not saved: new.csv is no longer there"))));
        std::fs::write(&new, "RefDes,Value\nR1,11k\nR2,2k\n").unwrap();
        tick(cx);
        tick(cx);
        assert_eq!(shown(&s, cx), (false, 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The report is made, the dialog is open, and a file changes: a page about the older files is not written.
    #[gpui::test]
    fn lists_that_change_under_the_save_dialog_are_not_reported(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("dialog");
        let (new, to) = (files[1].clone().unwrap(), dir.join("changes.html"));
        let (s, cx) = keeping(cx, &dir.join("kept"));
        s.update(cx, |s, cx| s.open_lists(files, None, cx));
        cx.run_until_parked();
        for written in [false, true] {
            s.update(cx, |s, cx| s.write_lists(As::Page, cx));
            cx.run_until_parked();
            assert!(cx.did_prompt_for_new_path());
            if !written {
                std::fs::write(&new, "RefDes,Value\nR1,10k\nR2,1k\n").unwrap();
                tick(cx);
                tick(cx);
                assert_eq!(shown(&s, cx), (false, 0));
            }
            let name = to.clone();
            cx.simulate_new_path_selection(move |_| Some(name));
            cx.run_until_parked();
            assert_eq!(to.exists(), written, "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Excel holds one of the files at the moment when both are read. Nothing changes on the disk when it lets go.
    #[cfg(unix)]
    #[gpui::test]
    fn lists_that_could_not_be_opened_are_tried_again(cx: &mut gpui::TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let (dir, files) = two("locked");
        let new = files[1].clone().unwrap();
        let mode = |m: u32| std::fs::set_permissions(&new, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0);
        // An administrator can open it all the same, and then there is nothing to try.
        if !crate::fresh::opens(&new) {
            let (s, cx) = keeping(cx, &dir.join("kept"));
            s.update(cx, |s, cx| s.open_lists(files, None, cx));
            cx.run_until_parked();
            tick(cx);
            assert!(s.read_with(cx, |s, _| s.lists.as_ref().is_some_and(|l| l.work.is_none() && l.wrong[1].is_some() && l.locked && !l.busy)));
            mode(0o644);
            tick(cx);
            assert!(!shown(&s, cx).0);
        }
        mode(0o644);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Settings that came back after a crash were kept a second time beside themselves. The person let go of one, and the other
    /// came back at a later start.
    #[gpui::test]
    fn settings_that_came_back_and_were_let_go_stay_gone(cx0: &mut gpui::TestAppContext) {
        let (dir, files) = two("gone");
        let drafts = dir.join("kept");
        let left = |s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.drafts.left().len());
        {
            let (s, cx) = keeping(cx0, &drafts);
            s.update(cx, |s, cx| s.open_lists(files, None, cx));
            cx.run_until_parked();
            s.update(cx, |s, cx| s.decide(|c| c.any_capitals = true, cx));
            later(cx);
            assert_eq!(left(&s, cx), 1);
            cx.update(|w, _| w.remove_window());
        }
        cx0.run_until_parked();
        let (s, cx) = keeping(cx0, &drafts);
        // Closed before both files are read: nobody saw the settings, so they stay.
        s.update(cx, |s, cx| {
            s.restore_left(cx);
            assert!(s.lists.is_some());
            s.drop_lists(cx);
        });
        later(cx);
        assert_eq!(left(&s, cx), 1, "settings that nobody saw");
        s.update(cx, |s, cx| s.restore_left(cx));
        later(cx);
        assert!(s.read_with(cx, |s, _| s.lists_decided() && s.notice.as_ref().is_some_and(|n| n.0.contains("is back"))));
        assert_eq!(left(&s, cx), 1, "kept once");
        // What Close does after its question.
        s.update(cx, |s, cx| s.drop_lists(cx));
        assert_eq!(left(&s, cx), 0);
        later(cx);
        assert_eq!(left(&s, cx), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The file on one side was changed, so the window came to a comparison that has settings of last time. They were never
    /// looked for there, and Close took them off the disk.
    #[gpui::test]
    fn settings_of_last_time_are_found_after_a_change_of_file(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("change");
        let drafts = dir.join("kept");
        let other = dir.join("other.csv");
        std::fs::write(&other, "RefDes,Value\nR1,11k\n").unwrap();
        // The one sheet of a CSV file has no name.
        let text = json!({"files": files, "pairs": [{"sheets": ["", ""], "head": [null, null], "key": null, "modes": [], "apart": [], "any_capitals": true, "any_zeros": false, "strict_spaces": false}]}).to_string();
        let (s, cx) = keeping(cx, &drafts);
        s.update(cx, |s, cx| s.open_lists([files[0].clone(), Some(other)], None, cx));
        cx.run_until_parked();
        quarter_kit::drafts::keep(&drafts, &comparison_place(&files).unwrap(), &text, "").unwrap();
        s.update(cx, |s, cx| s.set_list(1, files[1].clone().unwrap(), cx));
        // Closed while the files are read: nobody saw the settings.
        s.update(cx, |s, cx| s.close_lists(cx));
        later(cx);
        assert_eq!(s.read_with(cx, |s, _| s.drafts.left().len()), 1, "Close took what nobody saw");
        s.update(cx, |s, cx| s.open_lists([files[0].clone(), Some(dir.join("other.csv"))], None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.set_list(1, files[1].clone().unwrap(), cx));
        later(cx);
        assert!(s.read_with(cx, |s, _| s.lists_decided()), "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Reload twice, Reload while a file is away, and Close while the files are read: each lost what was decided, without a word.
    #[gpui::test]
    fn a_reload_never_loses_what_was_decided(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("reload");
        let (s, cx) = keeping(cx, &dir.join("kept"));
        s.update(cx, |s, cx| s.open_lists(files.clone(), None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.decide(|c| c.any_capitals = true, cx));
        later(cx);
        let kept = |s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| (s.lists_decided(), s.drafts.left().len()));
        s.update(cx, |s, cx| {
            s.read_lists(cx);
            s.read_lists(cx);
            assert!(s.lists_decided(), "Close would not ask while the files are read");
        });
        later(cx);
        assert_eq!(kept(&s, cx), (true, 1), "after two reloads");
        let (new, away) = (files[1].clone().unwrap(), dir.join("away.csv"));
        std::fs::rename(&new, &away).unwrap();
        s.update(cx, |s, cx| s.read_lists(cx));
        later(cx);
        assert_eq!(kept(&s, cx), (true, 1), "while a file is away");
        std::fs::rename(&away, &new).unwrap();
        s.update(cx, |s, cx| s.read_lists(cx));
        later(cx);
        assert_eq!(kept(&s, cx), (true, 1), "with the file back");
        assert!(s.read_with(cx, |s, _| s.lists.as_ref().is_some_and(|l| l.work.as_ref().is_some_and(|w| w.pairs[0].choice.any_capitals))));
        // Let go by choosing another file: they do not go over to it.
        s.update(cx, |s, cx| s.set_list(1, files[0].clone().unwrap(), cx));
        assert!(s.read_with(cx, |s, _| s.lists_decided()), "it asks once");
        s.update(cx, |s, cx| s.set_list(1, files[0].clone().unwrap(), cx));
        later(cx);
        assert_eq!(kept(&s, cx), (false, 0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A sheet got another name and Reload was pressed: the settings were gone, also from the drafts, and the old name did not bring them back.
    #[gpui::test]
    fn settings_of_a_sheet_that_was_renamed_are_kept_until_it_is_back(cx: &mut gpui::TestAppContext) {
        let (dir, _) = two("renamed");
        let drafts = dir.join("kept");
        let book = |file: &str, sheet: &str, most: f64| {
            let file = dir.join(file);
            crate::hunt_tests::sheets(&file, &[(sheet, &[1., 2., most])]);
            Some(file)
        };
        let files = [book("old.xlsx", "BOM", 3.), book("new.xlsx", "BOM", 4.)];
        let (s, cx) = keeping(cx, &drafts);
        s.update(cx, |s, cx| s.open_lists(files.clone(), None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.decide(|c| c.any_capitals = true, cx));
        later(cx);
        let used = |s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.lists.as_ref().unwrap().work.as_ref().unwrap().pairs.iter().any(|p| p.choice.any_capitals));
        let said = |s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
        assert!(used(&s, cx));
        let was = s.read_with(cx, |s, _| s.lists_work()).unwrap().text;
        book("new.xlsx", "BOM v2", 4.);
        for _ in 0..2 {
            s.update(cx, |s, cx| s.read_lists(cx));
            later(cx);
            assert!(!used(&s, cx) && said(&s, cx).contains("not used now"), "{}", said(&s, cx));
            assert!(s.read_with(cx, |s, _| s.lists_decided()), "Close would not ask");
            let kept = quarter_kit::drafts::find(&drafts, &comparison_place(&files).unwrap(), "").expect("the draft went too");
            assert_eq!(kept.text, was);
        }
        book("new.xlsx", "BOM", 4.);
        s.update(cx, |s, cx| s.read_lists(cx));
        later(cx);
        assert!(used(&s, cx) && said(&s, cx).contains("used again"), "{}", said(&s, cx));
        assert_eq!(s.read_with(cx, |s, _| s.lists_work()).unwrap().text, was);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The settings of last time were looked at when the files were opened. Reload looked at them again, and they took the place of
    /// what was set in this window since then.
    #[gpui::test]
    fn a_reload_does_not_bring_older_settings_over_newer_ones(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("older");
        let drafts = dir.join("kept");
        let (s, cx) = keeping(cx, &drafts);
        s.update(cx, |s, cx| s.open_lists(files.clone(), None, cx));
        cx.run_until_parked();
        // Older settings that this window does not hold, as when they could not be put aside.
        let text = json!({"files": files, "pairs": [{"sheets": ["", ""], "head": [null, null], "key": null, "modes": [], "apart": [], "any_capitals": true, "any_zeros": false, "strict_spaces": false}]}).to_string();
        quarter_kit::drafts::keep(&drafts, &comparison_place(&files).unwrap(), &text, "").unwrap();
        s.update(cx, |s, cx| s.decide(|c| c.any_zeros = true, cx));
        cx.run_until_parked();
        assert!(!s.read_with(cx, |s, _| s.drafts.holds(&comparison_place(&files).unwrap())), "nothing was kept yet");
        s.update(cx, |s, cx| s.read_lists(cx));
        cx.run_until_parked();
        let choice = s.read_with(cx, |s, _| s.lists.as_ref().unwrap().work.as_ref().unwrap().pairs[0].choice.clone());
        assert!(choice.any_zeros && !choice.any_capitals, "{choice:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Reload, or Close, while the lists are compared with a new setting: the setting was lost without a word.
    #[gpui::test]
    fn a_setting_counts_while_the_lists_are_still_compared(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("coming");
        let (s, cx) = keeping(cx, &dir.join("kept"));
        s.update(cx, |s, cx| s.open_lists(files, None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| {
            s.decide(|c| c.any_capitals = true, cx);
            assert!(s.lists.as_ref().unwrap().busy && s.lists_decided(), "Close would not ask");
            s.read_lists(cx);
        });
        cx.run_until_parked();
        assert!(s.read_with(cx, |s, _| s.lists.as_ref().unwrap().work.as_ref().unwrap().pairs[0].choice.any_capitals), "Reload lost it");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Of two settings one fits: it is back, the other is named, and the text of both is in a file.
    #[gpui::test]
    fn settings_of_which_some_fit_are_said_and_all_kept_as_text(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("some");
        let drafts = dir.join("kept");
        let (s, cx) = keeping(cx, &drafts);
        s.update(cx, |s, cx| s.open_lists(files.clone(), None, cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.decide(|c| c.any_capitals = true, cx));
        cx.run_until_parked();
        let mut v: Value = serde_json::from_str(&s.read_with(cx, |s, _| s.lists_work()).unwrap().text).unwrap();
        let mut gone = v["pairs"][0].clone();
        gone["sheets"] = json!(["was here", "was here"]);
        v["pairs"].as_array_mut().unwrap().push(gone);
        s.update(cx, |s, cx| s.drop_lists(cx));
        later(cx);
        quarter_kit::drafts::keep(&drafts, &comparison_place(&files).unwrap(), &v.to_string(), "").unwrap();
        s.update(cx, |s, cx| s.restore_left(cx));
        later(cx);
        let said = s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
        assert!(said.contains("1 of 2 pairs") && s.read_with(cx, |s, _| s.lists_decided()), "{said}");
        let kept = std::fs::read_dir(drafts.join("drafts")).unwrap().flatten().find(|f| f.path().extension().is_some_and(|e| e == "txt")).expect("a text file");
        assert_eq!(std::fs::read_to_string(kept.path()).unwrap(), v.to_string());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Settings that are for no sheet of the files any more are not said to be back, and their text is not lost.
    #[gpui::test]
    fn settings_that_fit_no_sheet_are_said_and_kept_as_text(cx: &mut gpui::TestAppContext) {
        let (dir, files) = two("unfit");
        let drafts = dir.join("kept");
        let text = json!({"files": files, "pairs": [{"sheets": ["was here", "was here"], "head": [null, null], "key": null, "modes": [], "apart": [], "any_capitals": true, "any_zeros": false, "strict_spaces": false}]}).to_string();
        quarter_kit::drafts::keep(&drafts, &comparison_place(&files).unwrap(), &text, "").unwrap();
        let (s, cx) = keeping(cx, &drafts);
        s.update(cx, |s, cx| s.restore_left(cx));
        later(cx);
        let said = s.read_with(cx, |s, _| s.notice.clone()).map(|n| n.0).unwrap_or_default();
        assert!(said.contains("fit no sheet") && !said.contains("is back"), "{said}");
        let kept = std::fs::read_dir(drafts.join("drafts")).unwrap().flatten().find(|f| f.path().extension().is_some_and(|e| e == "txt")).expect("a text file");
        assert_eq!(std::fs::read_to_string(kept.path()).unwrap(), text);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod hunt_tests {
    use super::*;

    /// The page of the columns shows those that differ first. A click changes the column that was clicked.
    #[gpui::test]
    fn hunt_a_click_on_a_column_changes_that_column(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("entropy-hunt-columns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("old.csv"), dir.join("new.csv"));
        std::fs::write(&a, "RefDes,Value,Footprint\nR1,10k,R0603\nR2,1k,R0402\n").unwrap();
        std::fs::write(&b, "RefDes,Value,Footprint,Supplier\nR1,12k,R0805,North\nR2,1k,R0402,East\n").unwrap();
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| s.open_lists([Some(a), Some(b)], None, cx));
        cx.run_until_parked();
        s.update(cx, |s, _| s.lists.as_mut().unwrap().show(Tab::Columns));
        // On screen: Supplier, which only the new list has, then RefDes, Value and Footprint.
        let shown: Vec<String> = s.read_with(cx, |s, _| (0..4).map(|i| s.lists.as_ref().unwrap().row(i).0.iter().find(|c| !c.is_empty()).cloned().unwrap_or_default()).collect());
        assert_eq!(shown, ["Supplier", "RefDes", "Value", "Footprint"]);
        let modes = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.lists.as_ref().unwrap().now().unwrap().2.pairs.iter().map(|p| out::mode_word(p.mode).to_string()).collect::<Vec<_>>());
        let before = modes(cx);
        // Value is the third row.
        s.update(cx, |s, cx| s.press_list(2, cx));
        cx.run_until_parked();
        let after = modes(cx);
        assert!(after[1] != before[1] && after[0] == before[0] && after[2] == before[2], "{before:?} to {after:?}");
        // Footprint is the fourth.
        s.update(cx, |s, cx| s.press_list(3, cx));
        cx.run_until_parked();
        let last = modes(cx);
        assert!(last[2] != after[2] && last[0] == after[0] && last[1] == after[1], "{after:?} to {last:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
