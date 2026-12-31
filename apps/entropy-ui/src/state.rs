//! What Entropy's window has open: the tables, what is drawn of the one in front, the fit through it, and the questions
//! in SQL.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use entropy::by_part::Parts;
use entropy::rules::{self, Finding};
use entropy::fit::{self, Fit, MODELS};
use entropy::sample::Sample;
use entropy::sheet::{Cells, Sheet, short};
use entropy::spectrum::{Spectrum, spectrum};
use entropy::stats::{self, Summary};
use gpui::{Context, Entity, FocusHandle, KeyDownEvent, PathPromptOptions, Subscription, UniformListScrollHandle, Window, prelude::*};
use quarter_kit::drafts::{Work, said, unfiled, waiting};
use quarter_kit::area::{Area, AreaEvent, Tongue};
use quarter_kit::chart::{Chart, Curve, INKS};
use quarter_kit::input::Input;
use quarter_kit::{BarState, c};
use quarter_shell::theme::{AppId, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    /// A table is in front.
    Table,
    Book,
    Flow,
    /// Two lists and what changed between them.
    Lists,
    /// Boards measured by Voltage, pooled.
    Units,
    /// A table cleaned step by step.
    Clean,
    /// Every analysis, as a form.
    Analyses,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Plot,
    Rows,
    Spectrum,
    Models,
}

/// A table that is open: the answer to a question, and for a file the question is "all of it". With what was worked
/// out about it once.
pub struct Table {
    /// The question above it, in SQL. It is there once the table is in the window.
    pub ask: Option<Entity<Area>>,
    pub question: String,
    /// "200000 rows, 12 ms", or what was wrong with the last question.
    pub said: Result<String, String>,
    pub running: bool,
    /// Set to end the query that is running.
    pub stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub name: String,
    pub path: Option<PathBuf>,
    /// The workbook that this is a sheet of. Only its first sheet has it as `path` too: that one stands for the file.
    pub book: Option<PathBuf>,
    pub sheet: Arc<Sheet>,
    pub about: Arc<Vec<Summary>>,
    pub steps: Vec<String>,
    /// The column that the others are drawn over, and those that are drawn.
    pub over: Option<usize>,
    pub drawn: Vec<usize>,
    pub picked: usize,
    pub model: Option<usize>,
    pub fit: Option<Result<Fit, String>>,
    /// The rows that the fit left out because they stand far from the curve, and whether they were put back.
    pub fit_out: Vec<usize>,
    pub keep_outliers: bool,
    pub spectrum: Option<Result<Spectrum, String>>,
    /// The column whose words are the groups, and what came out of holding them against each other.
    pub groups: Option<(usize, Option<Result<entropy::groups::Answer, String>>)>,
    /// What a subgroup is for the control chart, the capability and the histogram.
    pub sub: crate::study::Sub,
    /// The column, or the columns, that gave the subgroups are not in the file any more. Nothing is worked out from subgroups until a person chooses.
    pub lost: Option<crate::study::Lost>,
    /// Columns across a row that gave the subgroups, or were lost, while a column that is none of them is shown, each row by its names. When one of
    /// them is shown again its subgroups are taken again or are lost again, and never become single readings by a look at another column.
    pub waiting: Vec<Vec<String>>,
    /// The limits, the target and the required index that were typed for the picked column.
    pub typed: entropy::study_kept::Kept,
    /// The same for the other columns, by their names, in a table that is no file. Of a file it is kept on the disk.
    pub aside: std::collections::BTreeMap<String, entropy::study_kept::Kept>,
    /// The picked column is drawn as a control chart, and the chart that was worked out for it.
    pub control_on: bool,
    pub control: Option<Result<entropy::control::Control, String>>,
    /// The picked column is drawn as a histogram, the number of bins that a person asked for (None: the rule), and the histogram.
    pub hist_on: bool,
    /// The picked column is held against its limits as a capability, and the answer that was worked out.
    pub cap_on: bool,
    pub cap: Option<Result<entropy::capability::Capability, String>>,
    /// The whole study beside it. Its answer is the one that is shown: an unstable process gets no PASS. A point
    /// beyond 3 sigma gives one only with the reason and the name of a person.
    pub study: Option<Result<entropy::capstudy::Study, String>>,
    /// The curve that was fitted to these values for the study. None in the last place while it is being fitted.
    pub found: Option<(Vec<f64>, entropy::curves::Ask, Option<entropy::curves::Found>)>,
    /// The picked column is tested for normality, and the answer.
    pub norm_on: bool,
    pub norm: Option<Result<entropy::normality::Normality, String>>,
    /// The mean of the picked column with its interval, held against the target of the checks of the file.
    pub mean_on: bool,
    pub mean: Option<Result<entropy::mean::Mean, String>>,
    pub hist_bins: Option<usize>,
    pub hist: Option<Result<entropy::histogram::Histogram, String>>,
    /// The picked column as a box plot, one box for each group chosen under Compare groups, and the plot.
    pub box_on: bool,
    pub boxes: Option<Result<entropy::boxplot::BoxPlot, String>>,
    /// The bar chart: on, the mean of the picked column in place of the counts, the order of the bars, and the chart.
    pub bars_on: bool,
    pub bars_mean: bool,
    pub bars_order: entropy::bars::Order,
    pub bars: Option<Result<entropy::bars::Bars, String>>,
    /// By which column the rows stand, and whether the largest is first.
    pub sorted: Option<(usize, bool)>,
    /// What somebody wrote that has to hold for this file, and what came out. None when there is nothing for it.
    pub checks: Option<Result<(PathBuf, Vec<Finding>), String>>,
    /// What checks.toml said when `checks` came out of it.
    pub checked_by: rules::Found,
    /// What checks.toml said when the answers about the picked column were worked out. The words about their limits come from it too.
    /// None: nothing on screen asked for it.
    pub rules: Option<rules::Found>,
    /// The run of the checks that is on its way. Only the one that was started last counts.
    pub check: Option<usize>,
    /// Which parts are good and which are bad, by a column such as serial. None when nobody named one.
    pub parts: Option<Parts>,
    /// The limits were made from a table, and nobody has typed them yet.
    pub learned: bool,
    /// The serials that are listed twice or are missing in a run, which no check asked about. It is said beside the result.
    pub listed: Option<String>,
    /// The column of the parts that a person chose here, for this tab. None: the one of the checks.
    pub part_by: Option<String>,
    /// The list of the parts is open, and so are the columns to choose from. The second one also asks for the box, where there are no parts.
    pub parts_open: bool,
    pub parts_pick: bool,
    /// Columns that a person turned into another unit, and the one that the source has.
    pub units: std::collections::BTreeMap<String, String>,
    /// The table as it was read, kept once a unit is changed. The checks of the file are held against it, in its units.
    pub source: Option<Arc<Sheet>>,
    pub order: Arc<Vec<u32>>,
    pub learn: crate::models::Learn,
    /// The SHA-256 of the file's bytes as they were read, so that a report cites what the window shows.
    pub hash: Option<String>,
    /// The files that the answers rest on, and whether they are still the ones that were read.
    pub behind: crate::fresh::Behind,
    /// The question the file was opened with. Asked again, it gives the same table, so the window keeps its own reading.
    pub first: String,
}

pub struct Entropy {
    pub focus: FocusHandle,
    pub menu: gpui::Entity<quarter_kit::menu::MenuBar>,
    pub theme: Theme,
    pub page: Page,
    pub tables: Vec<Table>,
    pub front: usize,
    pub show: Show,
    /// The pill under Curves, Rows, Spectrum and Models.
    pub slide: std::cell::Cell<quarter_kit::Glide>,
    /// The sentences behind "things to look at" are open.
    pub odd_open: bool,
    pub chart: Entity<Chart>,
    pub scroll: UniformListScrollHandle,
    pub bar: Entity<BarState>,
    pub recent: Vec<PathBuf>,
    pub notice: Option<(String, bool)>,
    pub jobs: usize,
    pub sql: crate::sql::Desk,
    pub book: Option<crate::book::Book>,
    pub pipe: Option<crate::flow::Pipe>,
    pub lists: Option<crate::lists::Lists>,
    /// Boards that Voltage handed over, pooled: worst unit, spread, yield.
    pub units: Option<crate::units::UnitsView>,
    /// The table that is being cleaned step by step, and its steps.
    pub clean: Option<crate::clean::Clean>,
    pub analyses: Option<crate::analyse::Analyses>,
    /// What gets the keys with the next picture.
    pub want: Option<FocusHandle>,
    /// How often a pipeline was set to run by itself.
    pub watches: u64,
    /// Whether a person meant it, when something unsaved is dropped.
    pub sure: quarter_kit::titlebar::Once,
    /// The tab or the cell that a person was asked about, since one answer is not for another of them.
    pub asked: Option<u64>,
    /// A dialog for new lists was opened after the question.
    pub agreed: bool,
    /// Typed once, for every report.
    pub company: Entity<Input>,
    /// The boxes for the limits of the picked column.
    pub boxes: crate::study::Boxes,
    _seen: Vec<Subscription>,
    /// What is not saved, kept beside the settings until it is.
    pub drafts: quarter_kit::drafts::Keeper,
}

/// Whether a menu has Save report… and Export to Excel… on this page: for a table and for a comparison of lists.
pub fn report_offered(id: &str, on_table: bool, on_lists: bool) -> bool {
    !matches!(id, "file.report" | "file.excel" | "file.copy-result") || on_table || on_lists
}

/// Commands, their words and their keys.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("file.open", "Open file…", "ctrl-o"),
    ("file.compare", "Compare two lists…", "ctrl-shift-o"),
    ("file.server", "Connect to Postgres…", ""),
    ("file.new-question", "New SQL query", "ctrl-n"),
    ("file.new-book", "New notebook", "ctrl-shift-n"),
    ("file.new-flow", "New pipeline…", ""),
    ("file.checks", "Create checks from this table", ""),
    ("file.close", "Close tab", "ctrl-w"),
    ("file.save", "Save", "ctrl-s"),
    ("file.save-answer", "Export table as CSV, Parquet or Excel…", "ctrl-shift-s"),
    ("file.report", "Save report…", "ctrl-e"),
    ("file.excel", "Export to Excel…", ""),
    ("file.copy-result", "Copy the result as text", "ctrl-shift-c"),
    ("file.versions", "Versions of this file…", "ctrl-alt-s"),
    ("run.ask", "Run query", "ctrl-enter"),
    ("run.all", "Run all cells", ""),
    ("run.flow", "Run pipeline", "ctrl-r"),
    ("run.stop", "Stop", ""),
    ("view.curves", "Curves", "ctrl-1"),
    ("view.rows", "Rows", "ctrl-2"),
    ("view.spectrum", "Spectrum", "ctrl-3"),
    ("view.models", "Models", "ctrl-4"),
    ("view.home", "Start page", ""),
    ("view.fit", "Zoom to fit", "f"),
    ("app.settings", "Settings", "ctrl-,"),
    ("help.about", "About Entropy", ""),
];

fn company_file() -> Option<PathBuf> {
    Some(quarter_kit::settings::quarter_dir()?.join("Entropy").join("company.txt"))
}

/// Keeps the name for the next report, when it is another one than before. It stays on this computer.
pub fn keep_company(name: &str) {
    if let Some(f) = company_file().filter(|f| std::fs::read_to_string(f).unwrap_or_default() != name) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, name);
    }
}

fn recent_file() -> Option<PathBuf> {
    Some(quarter_kit::settings::quarter_dir()?.join("Entropy").join("recent.json"))
}

/// What the checks of a file came to.
pub(crate) type Checked = Option<Result<(PathBuf, Vec<Finding>), String>>;

/// Holds a table against the checks that somebody wrote for its file, and judges its parts by the column `by` or by that of the checks.
/// Behind them stand whether the limits were made from a table, the note about serials that are listed twice or are missing, and the checks
/// themselves as they were read.
pub(crate) fn held(f: &Path, s: &Sheet, by: Option<&str>) -> Held {
    held_in(rules::find_all(f), s, by)
}

/// What came out of [`held`].
pub(crate) type Held = (Checked, Option<Parts>, bool, Option<String>, rules::Found);

/// [`held`] for a sheet of a workbook that is not its first one. Checks that do not name it are not for it, and it is never a pass for a
/// sheet that nothing was held against.
pub(crate) fn held_sheet(found: rules::Found, s: &Sheet, by: Option<&str>) -> Held {
    let open = match &found {
        Some(Ok((at, all))) if !all.iter().any(|t| t.sheet == s.table) => Some(at.clone()),
        _ => None,
    };
    match open {
        Some(at) => (Some(Ok((at, vec![Finding { column: None, rule: "this sheet was held against the checks".into(), holds: false, not_checked: true, detail: "The checks do not name this sheet, so it was not checked. To check it, write sheet = \"NAME\" under files in a [[table]] of its own.".into(), rows: vec![] }]))), None, false, None, found),
        None => held_in(found, s, by),
    }
}

/// Holds a tab against the checks `found` of its file, and says whether its file is not the bytes that were read any more. Then nothing of it is
/// a pass, because the checks are held against what was read.
fn look_again(found: rules::Found, f: &Path, s: &Sheet, later: bool, by: Option<&str>, hash: Option<&str>) -> (Held, bool) {
    let old = hash.is_some_and(|h| changed(f, h));
    let mut out = if later { held_sheet(found, s, by) } else { held_in(found, s, by) };
    if old && let Some(Ok((_, all))) = &mut out.0 {
        let why = if crate::fresh::opens(f) { OLD } else { SHUT };
        for x in all.iter_mut().filter(|x| x.holds) {
            (x.holds, x.not_checked, x.detail) = (false, true, why.into());
        }
        if let Some(p) = &mut out.1 {
            p.stale(why);
        }
    }
    (out, old)
}

fn held_in(found: rules::Found, s: &Sheet, by: Option<&str>) -> Held {
    match rules::held_in(&found, s, by) {
        None => (None, None, false, None, found),
        Some(Err(e)) => (Some(Err(e)), None, false, None, found),
        Some(Ok(l)) => {
            let learned = l.notes.iter().any(|n| n == rules::LEARNED);
            let listed = l.notes.into_iter().find(|n| n.contains(entropy::listed::NOT_ASKED));
            (Some(Ok((l.at, l.findings))), l.parts.into_iter().next().map(|p| p.1), learned, listed, found)
        }
    }
}

/// Said of every check, and of the parts, once the file is another one than the window read.
const OLD: &str = "The file changed on disk after it was read.";

/// The same when the file cannot be opened, so that nobody can say whether it is the one that was read.
const SHUT: &str = "The file cannot be opened at the moment.";

/// What checks.toml says of a column, with its limits in the unit that the column has on screen. They are written in the
/// unit of the file, or in the unit that the rule names. A rule in a unit that cannot be turned into the one on screen
/// keeps its name, so that `other_unit` refuses it. A checks.toml that cannot be used is said.
fn rule_of(t: &Table, name: &str) -> Result<Option<rules::Rule>, String> {
    let Some(path) = t.path.as_deref() else { return Ok(None) };
    let now;
    let found = match &t.rules {
        Some(r) => r,
        None => {
            now = rules::find_all(path);
            &now
        }
    };
    let Some((_, mut r)) = rules::rule_in(found, &t.sheet.table, name)? else { return Ok(None) };
    let read = t.source.as_deref().unwrap_or(&t.sheet);
    if let Some(why) = read.columns.iter().find(|k| k.name == name).and_then(|k| rules::percent_unsaid(read, &r, k)) {
        return Err(why);
    }
    if let Some(was) = t.units.get(name)
        && let Some(k) = t.sheet.columns.iter().find(|k| k.name == name)
        && let Some(now) = quarter_units::units(&k.unit)
        && let Some(from) = quarter_units::units(r.unit.as_deref().unwrap_or(was)).filter(|u| u.1 == now.1)
    {
        let by = from.0 / now.0;
        for limit in [&mut r.least, &mut r.most, &mut r.target, &mut r.fit_residual] {
            *limit = limit.map(|v| v * by);
        }
        if r.unit.is_some() {
            r.unit = Some(k.unit.clone());
        }
    }
    Ok(Some(r))
}

/// The lower and upper limit that the checks give for a column, as `rules::limits` does, in the unit on screen.
pub(crate) fn limits_of(t: &Table, k: &entropy::sheet::Column) -> Result<(Option<f64>, Option<f64>), String> {
    let Some(r) = rule_of(t, &k.name)?.filter(|r| r.least.is_some() || r.most.is_some()) else { return Ok((None, None)) };
    match entropy::rules::other_unit(&r, k) {
        Some(why) => Err(why),
        None => Ok((r.least, r.most)),
    }
}

/// Whether a file is not the bytes that were read, or cannot be read any more.
fn changed(f: &Path, hash: &str) -> bool {
    quarter_report::sha256_file(f).map_or(true, |now| now != hash)
}

fn changed_words(name: &str) -> String {
    format!("{name} changed on disk since it was opened. These are the values from before. Close the tab and open the file again to read it.")
}

/// Why a file did not open. When nothing in it was a table, also what Entropy opens.
fn not_opened(name: &str, why: &str) -> String {
    let what = ["not a text file", "no table with numbers", "has no rows"].iter().any(|w| why.contains(w));
    format!("Could not open {name}: {why}.{}", if what { " Entropy opens tables: CSV, TSV or text with a line of column names, Excel (.xlsx, .xlsm), Parquet, JSON lines and SQLite." } else { "" })
}

/// The most rows of a file that only the SQL engine reads which are taken into the window.
pub(crate) const WHOLE: usize = 1_000_000;

/// The points of a long recording that a curve is fitted to: every `step`th of the first `rows`. A hundred thousand settle a
/// curve as well as ten million do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Part {
    pub rows: usize,
    pub step: usize,
}

impl Part {
    const MOST: usize = 100_000;

    /// A sine gets the first points without a gap. Of every tenth point of 10 kHz, 1300 Hz look like 300 Hz (Nyquist), and the
    /// fit found that one.
    pub(crate) fn of(model: &str, points: usize) -> Part {
        if model == "Sine" { Part { rows: points.min(Self::MOST), step: 1 } } else { Part { rows: points, step: points.div_ceil(Self::MOST).max(1) } }
    }

    /// What was fitted, where it was not every point.
    pub(crate) fn words(&self, points: usize) -> Option<String> {
        if self.step > 1 {
            Some(format!("every {}th of {points} points was fitted, so each ± is wider than all of them would give", self.step))
        } else {
            (self.rows < points).then(|| format!("the first {} of {points} points were fitted, without a gap: with points left out between, a sine can look slower than it is", self.rows))
        }
    }
}

/// The most cells of a table that are held a second time for the SQL engine.
const TWICE: usize = 40_000_000;

/// Files that only the SQL engine reads. Text files are read by the window's own reader.
pub fn columnar(f: &Path) -> bool {
    f.extension().is_some_and(|e| ["parquet", "pq", "json", "jsonl", "ndjson"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Units come from files, and the chart wants them to last as long as the program. There are never many.
pub fn lasting(u: &str) -> &'static str {
    use std::sync::{LazyLock, Mutex};
    static ALL: LazyLock<Mutex<Vec<&'static str>>> = LazyLock::new(|| Mutex::new(vec![""]));
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = all.iter().find(|x| **x == u) {
        return x;
    }
    if all.len() > 2000 {
        return "";
    }
    let x: &'static str = Box::leak(u.to_string().into_boxed_str());
    all.push(x);
    x
}

/// The example that takes a person from a table to a saved report. The start page opens it in one press.
const WORKED: &str = "cooling";

pub fn worked() -> &'static Sample {
    entropy::sample::SAMPLES.iter().find(|x| x.id == WORKED).unwrap_or(&entropy::sample::SAMPLES[0])
}

/// The example that a table is, as long as it shows what it was opened with. A query on it has a name of its own.
pub fn example_of(t: &Table) -> Option<&'static Sample> {
    entropy::sample::SAMPLES.iter().find(|x| t.path.is_none() && t.name == x.title)
}

/// What to do next with an example, said above its curves. The worked one goes on when its fit is there.
pub fn next_step(t: &Table) -> Option<String> {
    let x = example_of(t)?;
    if x.id != WORKED {
        return Some(x.about.into());
    }
    let fitted = t.model.is_some_and(|m| MODELS[m].name == "Exponential") && matches!(t.fit, Some(Ok(_)));
    Some(if fitted {
        "Step 2 of 2. The dashed line is the fit, and its time constant is on the right. Click Save report… to keep the result as a page, or Export to Excel… for a workbook. Example data made by Entropy, not a measurement."
    } else {
        "Step 1 of 2. A hot block cools in a room. How fast? In Curves, select temperature on the right, scroll to Curve fit and click Exponential. Example data made by Entropy, not a measurement."
    }.into())
}

impl Table {
    /// Everything about a sheet that takes long is worked out here, away from the window.
    pub fn new(name: String, path: Option<PathBuf>, sheet: Sheet) -> Table {
        let about: Vec<Summary> = sheet.columns.iter().map(stats::summary).collect();
        let over = sheet.along();
        let steps = over.and_then(|o| sheet.columns[o].numbers()).map(stats::steps).unwrap_or_default();
        // The first columns that say something are drawn to begin with.
        let drawn: Vec<usize> = (0..sheet.columns.len()).filter(|i| Some(*i) != over && sheet.columns[*i].numbers().is_some() && about[*i].most > about[*i].least).take(3).collect();
        let picked = drawn.first().copied().unwrap_or(0);
        let order = Arc::new((0..sheet.rows as u32).collect());
        let said = Ok(format!("{} rows, {} columns", sheet.rows, sheet.columns.len()));
        let typed = crate::study::kept(path.as_deref(), &sheet, picked);
        Table { typed, aside: Default::default(), book: None, checked_by: None, rules: None, check: None, ask: None, question: String::new(), said, running: false, stop: None, name, path, sheet: Arc::new(sheet), about: Arc::new(about), steps, over, drawn, picked, model: None, fit: None, fit_out: vec![], keep_outliers: false, spectrum: None, groups: None, sub: Default::default(), lost: None, waiting: vec![], control_on: false, control: None, hist_on: false, hist_bins: None, hist: None, box_on: false, boxes: None, bars_on: false, bars_mean: false, bars_order: Default::default(), bars: None, cap_on: false, cap: None, study: None, found: None, norm_on: false, norm: None, mean_on: false, mean: None, sorted: None, checks: None, parts: None, learned: false, listed: None, part_by: None, parts_open: true, parts_pick: false, units: Default::default(), source: None, order, learn: Default::default(), hash: None, behind: Default::default(), first: String::new() }
    }

    /// The file that this was read from. A later sheet of a workbook has one too, and no `path`.
    pub fn file(&self) -> Option<&Path> {
        self.path.as_deref().or(self.book.as_deref())
    }

    /// What the rows are of: the bytes that were read, and how many rows. An order that was worked out for others is not used. Another unit on
    /// the screen leaves both as they are.
    fn of(&self) -> (Option<String>, usize) {
        (self.hash.clone(), self.sheet.rows)
    }

    fn take_checks(&mut self, held: Held) {
        (self.checks, self.parts, self.learned, self.listed, self.checked_by) = held;
        self.check = None;
    }

    /// The answers about the picked column come from another checks.toml than the result of the checks beside them.
    fn mixed(&self) -> bool {
        self.behind.old.is_none() && self.path.is_some() && self.rules.as_ref().is_some_and(|r| *r != self.checked_by)
    }

    /// Runs the checks at once, in the reading that the answers come from, where they are of another one or are just being run: a report has one.
    pub(crate) fn settle(&mut self) {
        if self.behind.old.is_none() && (self.check.is_some() || self.mixed()) && let Some(f) = self.file() {
            let s = self.source.as_ref().unwrap_or(&self.sheet);
            let (held, _) = look_again(self.rules.clone().unwrap_or_else(|| rules::find_all(f)), f, s, self.path.is_none(), self.part_by.as_deref(), self.hash.as_deref());
            self.take_checks(held);
        }
    }
}

impl Entropy {
    pub fn new(files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = quarter_kit::theme_for(window, cx);
        let menu = cx.new(|_| quarter_kit::menu::MenuBar::new(theme.clone(), vec![]));
        cx.subscribe_in(&menu, window, |s: &mut Self, _, e: &quarter_kit::menu::Pick, w, cx| s.command(&e.0, w, cx)).detach();
        let chart = cx.new(|cx| Chart::new(theme.clone(), cx));
        let seen = vec![
            cx.observe_global_in::<quarter_kit::Prefs>(window, |s, w, cx| s.look(w, cx)),
            cx.observe_window_appearance(window, |s, w, cx| s.look(w, cx)),
            cx.observe_window_activation(window, |s: &mut Self, w, cx| {
                if w.is_window_active() {
                    quarter_kit::settings::reload(cx);
                    s.wake_flow(cx);
                    s.look_at_files(true, cx);
                }
            }),
        ];
        let recent = recent_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Vec<PathBuf>>(&t).ok()).unwrap_or_default().into_iter().filter(|p| p.is_file()).collect();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        quarter_kit::keep_focus(&focus, window, cx);
        crate::fresh::keep_looking(window, cx);
        let sql = crate::sql::Desk::default();
        let company = cx.new(|cx| {
            let mut i = Input::new("Company name on the report", theme.clone(), cx);
            i.set(&company_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default(), cx);
            i
        });
        // Closing Entropy ends a running pipeline step and the notebook's Python, with all they started (audit H15).
        cx.on_app_quit(|s: &mut Entropy, cx| {
            let running = s.flow_running();
            s.stop_flow();
            s.stop_python(false, cx);
            // The step's own loop sees the stop within 20 ms and ends its whole group; give it that time.
            let wait = running.then(|| cx.background_executor().timer(std::time::Duration::from_millis(250)));
            async move {
                if let Some(w) = wait {
                    w.await;
                }
            }
        })
        .detach();
        let dressed = theme.clone();
        let mut s = Entropy { focus, menu, theme, page: Page::Home, tables: vec![], front: 0, show: Show::Plot, slide: std::cell::Cell::new(quarter_kit::Glide::at(0.)), odd_open: false, chart, scroll: UniformListScrollHandle::new(), bar: BarState::new(cx), recent, notice: None, jobs: 0, sql, book: None, pipe: None, lists: None, units: None, clean: None, analyses: None, want: None, watches: 0, sure: Default::default(), _seen: seen, asked: None, agreed: false, company, boxes: crate::study::Boxes::new(&dressed, cx),
            // A test keeps nothing unless it says where.
            drafts: if cfg!(test) { Default::default() } else { quarter_kit::drafts::Keeper::new("Entropy") } };
        quarter_kit::drafts::follow(cx, |s| &mut s.drafts, Entropy::unsaved_work);
        // The other Quarter apps find this one by its card.
        cx.background_spawn(async {
            if let (Some(dir), Ok(me)) = (quarter_link::cards_dir(), std::env::current_exe()) {
                let _ = quarter_link::announce_answering(&dir, AppId::Entropy, env!("CARGO_PKG_VERSION"), &me, &["explain"]);
            }
        })
        .detach();
        if let Some(r) = quarter_kit::settings::quarter_dir().and_then(|d| quarter_kit::crash::last(&d.join("Entropy"))) {
            s.notice = Some((format!("Entropy crashed last time. The crash report is in {}. Nothing was sent.", r.display()), false));
        }
        s.sql.before = crate::sql::kept_queries();
        // A folder of boards that Voltage handed over opens as their pool: `entropy-app FOLDER`.
        let (boards, files): (Vec<PathBuf>, Vec<PathBuf>) = files.into_iter().partition(|f| f.is_dir() && !crate::units::handovers(f).is_empty());
        let nothing = boards.is_empty() && files.is_empty();
        s.open_all(files, true, cx);
        if nothing {
            s.restore_left(cx);
        }
        if let Some(b) = boards.into_iter().next() {
            s.open_units(b, cx);
        }
        let weak = cx.entity().downgrade();
        let (ask, save, gone) = (weak.clone(), weak.clone(), weak.clone());
        quarter_kit::titlebar::before_close_ask_then(
            window,
            cx,
            move |cx| ask.update(cx, |s, cx| { keep_company(s.company.read(cx).text().trim()); s.close_question(cx) }).ok().flatten(),
            move |_, cx| save.update(cx, |s, cx| s.save_all(cx)).unwrap_or(false),
            move |_, cx| _ = gone.update(cx, |s, _| s.drafts.forget()),
        );
        s
    }

    /// All that is typed or decided and in no file yet.
    pub fn unsaved_work(&self, cx: &gpui::App) -> Vec<Work> {
        let mut all: Vec<Work> = (0..self.tables.len()).filter_map(|i| Some(Work { text: self.unrun(i, cx)?, file: self.sql_place(i), was: self.tables[i].question.clone() })).collect();
        all.extend(self.book_work());
        all.extend(self.flow_work(cx));
        all.extend(self.lists_work());
        all
    }

    /// Where the SQL of a tab is kept: by its file, else by its place among the tabs.
    fn sql_place(&self, i: usize) -> PathBuf {
        self.tables.get(i).and_then(|t| t.path.clone()).unwrap_or_else(|| unfiled(&format!("sql:{i}")))
    }

    /// At a start with no file: what was never saved is opened again, and work in files is named.
    pub fn restore_left(&mut self, cx: &mut Context<Self>) {
        let mut back = vec![];
        if self.bring_back_new_book(cx) {
            back.push("the new notebook");
        }
        // Listed after that: work that waited behind newer work has its own name again only once something was looked for.
        let left = self.drafts.left();
        let mut queries = 0;
        for file in left.iter().filter(|f| f.to_string_lossy().starts_with("unfiled:sql:")) {
            let Some(found) = self.drafts.find(file, "") else { continue };
            self.new_question("", cx);
            if let Some(a) = self.table().and_then(|t| t.ask.clone()) {
                a.update(cx, |a, cx| a.set(&found.text, cx));
                queries += 1;
            }
        }
        if queries > 0 {
            back.push("the SQL query");
        }
        self.bring_back_comparison(&left, cx);
        if !back.is_empty() {
            let (told, good) = said(&back.join(" and "), false);
            return self.say(told, good, cx);
        }
        if let Some(t) = waiting(&left) {
            let t = match &self.notice {
                Some((before, _)) => format!("{before} {t}"),
                None => t,
            };
            self.say(t, false, cx);
        }
    }

    /// SQL that was typed into a tab and never ran. What ran is in the list of queries, which is kept.
    pub fn unrun(&self, i: usize, cx: &gpui::App) -> Option<String> {
        let t = self.tables.get(i)?;
        let text = t.ask.as_ref()?.read(cx).text().trim().to_string();
        (!text.is_empty() && text != t.question.trim() && !self.sql.before.contains(&text)).then_some(text)
    }

    /// Asks over the window: Save, Don't save, Cancel. `then` gets 0 for Save, 1 for Don't save, 2 for Cancel.
    pub fn ask_unsaved(&self, what: String, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static) {
        let me = cx.entity().downgrade();
        cx.defer(move |cx| {
            if let Some(h) = cx.windows().first().copied() {
                h.update(cx, |_, w, _| quarter_kit::ask::unsaved(w, &what, move |i, w, cx| _ = me.update(cx, |s, cx| then(s, i, w, cx)))).ok();
            }
        });
    }

    /// Asks over the window before something runs, or is let go that cannot be saved: Cancel, or the word of `go`. Enter is Cancel.
    pub fn ask_drop(&self, title: &str, text: &str, go: &str, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) {
        let (me, title, text, go) = (cx.entity().downgrade(), title.to_string(), text.to_string(), go.to_string());
        cx.defer(move |cx| {
            if let Some(h) = cx.windows().first().copied() {
                h.update(cx, |_, w, _| quarter_kit::ask::risky(w, title, text, &go, move |w, cx| _ = me.update(cx, |s, cx| then(s, w, cx)))).ok();
            }
        });
    }

    /// The question left the window, or something was changed: it has to be asked again.
    pub fn unasked(&mut self) {
        self.sure.clear();
        self.asked = None;
    }

    /// Save in the question when the window closes: everything that is in no file is saved, whatever page is in front.
    /// True when nothing is left that would be lost. A notebook that was never saved asks for its name, and the window
    /// stays until that is done.
    pub fn save_all(&mut self, cx: &mut Context<Self>) -> bool {
        if self.book_unsaved() {
            self.save_book(cx);
        }
        if self.pipe.as_ref().is_some_and(|p| p.dirty) {
            self.save_flow(cx);
        }
        // SQL that never ran goes into the list of queries, which is kept, as SQL that ran does.
        let typed: Vec<String> = (0..self.tables.len()).filter_map(|i| self.unrun(i, cx)).collect();
        if self.clean.as_ref().is_some_and(crate::clean::Clean::unsaved) {
            self.save_steps(cx);
        }
        if !typed.is_empty() {
            for q in typed {
                self.sql.before.retain(|b| *b != q);
                self.sql.before.insert(0, q);
            }
            self.sql.before.truncate(40);
            crate::sql::keep_queries(&self.sql.before);
        }
        let left = self.close_question(cx);
        if left.is_none() {
            self.drafts.forget();
        }
        if self.book_running() || self.flow_running() {
            self.say("Something still runs. Wait until it ends, or close with Don't save to stop it.", false, cx);
        } else if left.as_deref() == Some("the settings of the comparison") {
            self.say("The settings of the comparison are kept in no file. Save a report to keep what was found, or close with Don't save.", false, cx);
        }
        left.is_none()
    }

    /// What is in no file, for the question that is asked when the window closes: None when nothing would be lost.
    pub fn close_question(&self, cx: &gpui::App) -> Option<String> {
        let mut open: Vec<String> = (0..self.tables.len()).filter(|i| self.unrun(*i, cx).is_some()).map(|i| format!("the SQL in \"{}\"", self.tables[i].name)).collect();
        open.extend(self.book_unsaved().then(|| "the notebook".to_string()));
        open.extend(self.pipe.as_ref().filter(|p| p.dirty).map(|_| "the pipeline".to_string()));
        open.extend(self.clean.as_ref().filter(|c| c.unsaved()).map(|_| "the cleaning steps".to_string()));
        open.extend(self.lists_decided().then(|| "the settings of the comparison".to_string()));
        // Work that runs: closing ends it, and what it would give is lost.
        open.extend(self.book_running().then(|| "the notebook cell that is still running".to_string()));
        open.extend(self.flow_running().then(|| "the pipeline run that is still going".to_string()));
        (!open.is_empty()).then(|| open.join(", "))
    }

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let t = quarter_kit::theme_for(window, cx);
        if t != self.theme {
            self.theme = t.clone();
            self.chart.update(cx, |c, _| c.theme = t.clone());
            for x in self.tables.iter().filter_map(|t| t.ask.clone()) {
                let t = t.clone();
                x.update(cx, |a, cx| {
                    a.theme = t;
                    cx.notify();
                });
            }
            if let Some(a) = &self.sql.address {
                let t = t.clone();
                a.update(cx, |a, _| a.theme = t);
            }
            if let Some(b) = &self.book {
                b.dress(&t, cx);
            }
            if let Some(p) = &self.pipe {
                p.dress(&t, cx);
            }
            if let Some(l) = &self.lists {
                l.dress(&t, cx);
            }
            if let Some(c) = &self.clean {
                c.dress(&t, cx);
            }
            if let Some(a) = &self.analyses {
                a.dress(&t, cx);
            }
            let dress = t.clone();
            self.company.update(cx, |i, _| i.theme = dress);
            self.boxes.dress(&t, cx);
            cx.notify();
        }
    }

    pub fn say(&mut self, text: impl Into<String>, good: bool, cx: &mut Context<Self>) {
        let text = text.into();
        self.notice = Some((text.clone(), good));
        cx.notify();
        // A problem stays until it is closed: its last words say what to do. Good news goes by itself, later when it has a
        // button that opens what was saved.
        if !good {
            return;
        }
        let secs = if quarter_kit::report::saved_for(&text).is_some() { 12 } else { 4 };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(secs)).await;
            this.update(cx, |s, cx| {
                if s.notice.as_ref().is_some_and(|n| n.0 == text) {
                    s.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---------- tables

    pub fn ask_open(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Open".into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(p))) = rx.await {
                this.update(cx, |s, cx| p.into_iter().for_each(|f| s.open(f, cx))).ok();
            }
        })
        .detach();
    }

    /// Reads a file that holds one table, holds it against its checks, and makes it a table to ask in SQL. This takes long, so it is done away
    /// from the window: when the file is opened, and when it changed on disk.
    pub(crate) fn read_table(path: PathBuf, lake: Result<Arc<quarter_query::Lake>, String>) -> (Result<Table, String>, Result<quarter_query::Table, String>) {
        let columnar = columnar(&path);
        // Before anything of it is read, so that a change in the middle of the reading is seen as one.
        let behind = crate::fresh::Behind::of(&path);
        // The bytes are hashed as they are read: a report cites these, not what the file holds when it is saved. A file
        // that only the SQL engine reads is hashed a piece at a time, and never held whole here.
        let hash;
        let (table, asked) = if columnar {
            hash = quarter_report::sha256_file(&path).ok();
            let asked = match &lake {
                Ok(l) => l.add(&path),
                Err(e) => Err(e.clone()),
            };
            // These are read through SQL, a million rows at most to look at.
            (asked.clone().and_then(|t| lake.and_then(|l| entropy::sheet::whole_table(&l, &t.name, WHOLE))), asked)
        } else {
            let bytes = quarter_kit::disk::read_whole(&path, quarter_kit::disk::LARGEST_TABLE);
            hash = bytes.as_ref().ok().map(|b| quarter_report::sha256(b));
            // A table of words, that the reader of measurements does not take, is read as a list.
            let table = bytes.and_then(|b| entropy::lists::read_any(&name_of(&path), &b));
            // A question and an export see the table that the window shows, not the file read a second way. A table too
            // big to be held twice is read by the SQL engine, and that is said.
            let (asked, table) = match (&lake, table) {
                (Ok(l), Ok(s)) if s.rows * s.columns.len() <= TWICE => {
                    let made = l.add_cells(&path, &s.query_columns());
                    // Times and cells that are no numbers are not in the table: an export says so.
                    if let Ok(t) = &made {
                        s.lost_words(&t.name).into_iter().for_each(|w| l.tell(&t.name, w));
                        // A cell such as null is blank to the engine. An answer that is saved says so again.
                        if s.holds_marks() {
                            l.tell(&t.name, entropy::xlsx_out::MARKED.into());
                        }
                        entropy::flow::say_read(l, &t.name, &s);
                    }
                    (made, Ok(s))
                }
                (Ok(l), Ok(mut s)) => {
                    s.notes.push("The SQL engine reads this file with its own reader, not the one of the window, so a question or an export can read a title line, units or decimal commas another way.".into());
                    (l.add(&path).and_then(|t| entropy::flow::keep_codes(l, t, &path)).inspect(|t| entropy::flow::doubt_units(l, t, &s)), Ok(s))
                }
                (Err(e), t) => (Err(e.clone()), t),
                (_, Err(e)) => (Err(e.clone()), Err(e)),
            };
            (table, asked)
        };
        (table.map(|s| { let (checks, parts, learned, listed, checked_by) = held(&path, &s, None); Table { checks, parts, learned, listed, checked_by, hash, behind, ..Table::new(name_of(&path), Some(path), s) } }), asked)
    }

    /// Opens a file as a table to look at, and as one to ask in SQL.
    pub fn open(&mut self, f: PathBuf, cx: &mut Context<Self>) {
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("ipynb")) {
            return self.open_book(f, cx);
        }
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("flow")) {
            return self.open_flow(f, cx);
        }
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("model")) {
            return self.use_model(&f, cx);
        }
        // A file that is open already is put in front with its fit, axes and units, and not read again over them.
        if let Some(i) = self.tables.iter().position(|t| t.path.as_deref() == Some(f.as_path())) {
            (self.front, self.page, self.notice) = (i, Page::Table, None);
            self.show = if self.tables[i].drawn.is_empty() { Show::Rows } else { Show::Plot };
            self.draw(cx);
            self.say_if_changed(i, cx);
            cx.notify();
            return;
        }
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("xlsm")) {
            return self.open_workbook(f, cx);
        }
        if quarter_query::db::is_sqlite(&f) {
            self.remember(&f);
            return self.open_tables(f.to_string_lossy().into_owned(), cx);
        }
        self.jobs += 1;
        self.remember(&f);
        let name = name_of(&f);
        self.sql.forget(&f);
        let lake = self.sql.lake();
        let path = f.clone();
        let file = f.clone();
        let work = cx.background_spawn(async move { Self::read_table(path, lake) });
        cx.spawn(async move |this, cx| {
            let (table, asked) = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                let question = asked.as_ref().map(|t| format!("select * from {}", crate::sql::quoted(&t.name))).unwrap_or_default();
                if let Ok(t) = asked {
                    let seen = table.as_ref().map_or_else(|_| quarter_kit::inputs::Inputs::of([&file]), |t| t.behind.own());
                    s.sql.add_file(file, t, table.as_ref().ok().map(|t| &*t.sheet), seen);
                }
                match table {
                    Ok(t) => s.put(Table { first: question.clone(), question, ..t }, cx),
                    Err(e) => s.say(not_opened(&name, &e), false, cx),
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Says when the file of a tab is not what was read any more. The tab keeps what was done with it.
    fn say_if_changed(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some((f, hash, name)) = self.tables.get(i).and_then(|t| Some((t.file()?.to_path_buf(), t.hash.clone()?, t.name.clone()))) else { return };
        let work = cx.background_spawn(async move { changed(&f, &hash) });
        cx.spawn(async move |this, cx| {
            if work.await {
                this.update(cx, |s, cx| s.say(changed_words(&name), false, cx)).ok();
            }
        })
        .detach();
    }

    /// Runs the checks of every open table again, after somebody changed them: a tab behind the one in front keeps no result of old limits.
    pub fn check_again(&mut self, cx: &mut Context<Self>) {
        for i in 0..self.tables.len() {
            self.check_tab(i, cx);
        }
    }

    /// The same for one tab.
    pub(crate) fn check_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let Some(t) = self.tables.get_mut(i) else { return };
        let Some(f) = t.file().map(Path::to_path_buf) else { return };
        // The checks are held against what is on the disk now. What was read before gives no result.
        if t.behind.old.is_some() {
            return self.look_again_at(i, cx);
        }
        let run = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        t.check = Some(run);
        let (s, later, by, hash) = (t.source.clone().unwrap_or_else(|| t.sheet.clone()), t.path.is_none(), t.part_by.clone(), t.hash.clone());
        let work = cx.background_spawn(async move {
            let (held, old) = look_again(rules::find_all(&f), &f, &s, later, by.as_deref(), hash.as_deref());
            (held, old, old && !crate::fresh::opens(&f))
        });
        cx.spawn(async move |this, cx| {
            let (held, old, shut) = work.await;
            this.update(cx, |s, cx| {
                // By its run: the tab may have moved, or have another table or another column of parts by now.
                let Some(i) = s.tables.iter().position(|t| t.check == Some(run)) else { return };
                let t = &mut s.tables[i];
                t.take_checks(held);
                t.behind.shut = shut;
                if i == s.front {
                    let name = t.name.clone();
                    if old && !shut {
                        s.say(changed_words(&name), false, cx);
                    }
                    // The answers about the picked column take their limits from the same file.
                    s.draw(cx);
                } else {
                    // Worked out again when the tab is in front.
                    (t.rules, t.cap, t.study, t.mean, t.hist) = (None, None, None, None, None);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Lists the parts of the table in front by another column, for this tab only. None: by the one of the checks.
    pub fn choose_part(&mut self, by: Option<String>, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        (t.part_by, t.parts, t.parts_pick, t.parts_open) = (by, None, false, true);
        self.check_tab(self.front, cx);
        cx.notify();
    }

    /// Writes checks to begin with, from the table in front. A file of checks that is there already is never changed,
    /// and one of a folder above is never hidden: the lines are copied instead.
    pub fn write_checks(&mut self, cx: &mut Context<Self>) {
        // The checks are of the file, so they begin from what it holds and in its units.
        let Some((f, s)) = self.table().and_then(|t| Some((t.path.clone()?, t.source.clone().unwrap_or_else(|| t.sheet.clone())))) else { return self.say("Checks are kept beside a file. Open a CSV or Excel file, then create them from its table.", false, cx) };
        let to = f.with_file_name(rules::FILE);
        let text = rules::learn(&name_of(&f), &s);
        if let Some(why) = rules::not_to_write(&f) {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            return self.say(format!("{why}. The checks for this table are on the clipboard. Paste them into the file of checks."), false, cx);
        }
        match std::fs::write(&to, text) {
            Ok(()) => {
                self.say(format!("Saved {}. Review the limits: they come from the values in this table, a little wider.", to.display()), true, cx);
                self.check_files(cx);
            }
            Err(e) => self.say(format!("Not saved: {e}."), false, cx),
        }
    }

    /// Shows a row of the table in front, wherever it stands in the order.
    pub fn show_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(t) = self.table() else { return };
        let at = t.order.iter().position(|r| *r as usize == row).unwrap_or(row);
        self.show = Show::Rows;
        self.scroll.scroll_to_item(at, gpui::ScrollStrategy::Center);
        self.draw(cx);
        cx.notify();
    }

    pub fn open_sample(&mut self, x: &'static Sample, cx: &mut Context<Self>) {
        // The same example again goes to the tab that is open.
        if let Some(i) = self.tables.iter().position(|o| o.path.is_none() && o.name == x.title) {
            (self.front, self.page) = (i, Page::Table);
            self.draw(cx);
            return cx.notify();
        }
        let s = match Sheet::read(x.text().as_bytes()) {
            Ok(s) => s,
            Err(e) => return self.say(format!("Could not open the example {}: {e}.", x.title), false, cx),
        };
        // An example can be asked in SQL and exported, as a file can.
        let question = self.sql.example(x, &s).map(|n| format!("select * from {}", crate::sql::quoted(&n))).unwrap_or_default();
        self.put(Table { first: question.clone(), question, ..Table::new(x.title.into(), None, s) }, cx);
    }

    /// The box for the question of a table. Ctrl+Enter in it asks.
    fn asks(&self, text: &str, cx: &mut Context<Self>) -> Entity<Area> {
        let t = self.theme.clone();
        let a = cx.new(|cx| Area::new(text, "Ask with SQL", Tongue::Sql, t, cx));
        let offers = self.sql.offers();
        a.update(cx, |a, _| a.offers = Some(offers));
        cx.subscribe(&a, |s: &mut Self, _, e, cx| if matches!(e, AreaEvent::Changed) { s.unasked(); cx.notify() }).detach();
        cx.subscribe(&a, |s: &mut Self, a, e, cx| if matches!(e, AreaEvent::Run) && let Some(i) = s.tables.iter().position(|t| t.ask.as_ref() == Some(&a)) { s.ask(i, cx) }).detach();
        a
    }

    /// A tab with nothing in it but room for a question.
    pub fn new_question(&mut self, text: &str, cx: &mut Context<Self>) {
        // The first number that no tab has, so that two tabs never read the same.
        let n = (1..).find(|n| { let name = format!("Query {n}"); self.tables.iter().all(|t| t.name != name) }).unwrap_or(1);
        let t = Table { question: text.into(), said: Ok(String::new()), ..Table::new(format!("Query {n}"), None, Sheet::default()) };
        self.put(t, cx);
        self.want = self.table().and_then(|t| t.ask.as_ref()).map(|a| a.read(cx).focus.clone());
        if !text.is_empty() {
            self.ask(self.front, cx);
        }
    }

    /// Puts a table in front.
    pub fn put(&mut self, mut t: Table, cx: &mut Context<Self>) {
        let there = self.tables.iter().position(|o| match (&o.book, &t.book) {
            (Some(a), Some(b)) => a == b && o.sheet.table == t.sheet.table,
            (None, None) => o.path.is_some() && o.path == t.path,
            _ => false,
        });
        // The same file or sheet again takes the place of its tab, and SQL that was typed there stays.
        let typed = there.and_then(|i| self.unrun(i, cx));
        // SQL typed here last time and never run.
        let back = match (&typed, &t.path) {
            (None, Some(p)) => self.drafts.find(p, &t.question).map(|d| d.text),
            _ => None,
        };
        let name = back.is_some().then(|| t.name.clone());
        t.ask = Some(self.asks(typed.as_deref().or(back.as_deref()).unwrap_or(&t.question), cx));
        match there {
            Some(i) => {
                self.stop_query(i, cx);
                // A column of parts that was chosen in this tab stays chosen.
                t.part_by = self.tables[i].part_by.take();
                let chosen = t.part_by.is_some();
                self.tables[i] = t;
                self.front = i;
                if chosen {
                    self.tables[i].parts = None;
                    self.check_tab(i, cx);
                }
            }
            None => {
                self.tables.push(t);
                self.front = self.tables.len() - 1;
            }
        }
        (self.page, self.notice) = (Page::Table, None);
        // Numbers are drawn; words are read.
        self.show = if self.tables[self.front].drawn.is_empty() { Show::Rows } else { Show::Plot };
        if let Some(name) = name {
            let (told, good) = said(&format!("the SQL of {name}"), false);
            self.say(told, good, cx);
        }
        self.draw(cx);
        cx.notify();
    }

    pub fn close(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(text) = self.unrun(i, cx) {
            let name = self.tables.get(i).map(|t| t.name.clone()).unwrap_or_default();
            let id = self.tables.get(i).and_then(|t| t.ask.as_ref()).map(|a| a.entity_id());
            let kept = self.sql_place(i);
            // Save puts the SQL into the list of queries. The tab may have moved while the question was open.
            return self.ask_unsaved(format!("the SQL in \"{name}\""), cx, move |s, a, _, cx| {
                if a == 2 {
                    return;
                }
                if a == 0 {
                    s.keep_query(text);
                }
                s.drafts.done(&kept);
                if let Some(i) = s.tables.iter().position(|t| t.ask.as_ref().map(|x| x.entity_id()) == id) {
                    s.drop_table(i, cx);
                }
            });
        }
        self.drop_table(i, cx);
    }

    fn drop_table(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.tables.len() {
            // Nobody will see the answer of a query that still runs.
            self.stop_query(i, cx);
            self.tables.remove(i);
            // The tab in front stays in front when one before it goes.
            if i < self.front {
                self.front -= 1;
            }
        }
        self.front = self.front.min(self.tables.len().saturating_sub(1));
        // A tab closed from another page does not take the person away from it.
        if self.tables.is_empty() && self.page == Page::Table {
            self.page = if self.lists.is_some() { Page::Lists } else if self.book.is_some() { Page::Book } else if self.pipe.is_some() { Page::Flow } else { Page::Home };
        }
        self.draw(cx);
        cx.notify();
    }

    pub fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(30);
        if let Some(file) = recent_file() {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, serde_json::json!(self.recent).to_string());
        }
    }

    pub fn table(&self) -> Option<&Table> {
        self.tables.get(self.front)
    }

    /// Whether the menu on this page has the command: only what does something here is offered.
    pub fn in_menu(&self, id: &str) -> bool {
        let on = |p: Page| self.page == p;
        let does = match id {
            "run.ask" | "view.curves" | "view.rows" | "view.spectrum" | "view.models" | "view.fit" | "file.save-answer" => on(Page::Table),
            // Checks are kept beside a file.
            "file.checks" => on(Page::Table) && self.table().is_some_and(|t| t.path.is_some()),
            "run.all" => on(Page::Book),
            "run.flow" => on(Page::Flow),
            "run.stop" => on(Page::Table) || on(Page::Book) || on(Page::Flow),
            "file.close" => !on(Page::Home),
            // The boards from Voltage have a report and a text, and no workbook.
            "file.report" | "file.copy-result" if on(Page::Units) => return true,
            _ => true,
        };
        does && report_offered(id, on(Page::Table), on(Page::Lists))
    }

    /// Changes something about the table in front, and draws it again.
    pub fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Table)) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        let before = (t.picked, t.model, t.over);
        let (was, typed) = (t.sheet.columns.get(t.picked).map(|k| k.name.clone()), t.typed.clone());
        let across = crate::study::row_names(t);
        f(t);
        if before != (t.picked, t.model, t.over) {
            (t.fit, t.spectrum, t.fit_out) = (None, None, vec![]);
        }
        if before.0 != t.picked {
            if let Some(was) = was.filter(|_| t.file().is_none()) {
                t.aside.insert(was, typed);
            }
            t.typed = crate::study::typed_before(t);
            crate::study::row_left(t, across);
            crate::study::column_shown(t);
        }
        if before.0 != t.picked
            && let Some(g) = t.groups.as_ref().map(|g| g.0)
        {
            self.by_group(g, cx);
        }
        self.draw(cx);
        cx.notify();
    }

    /// Holds the groups of a column of words against each other, in the numbers of the picked column.
    pub fn by_group(&mut self, by: usize, cx: &mut Context<Self>) {
        self.group_tab(self.front, by, cx);
        // The control chart, the capability and the histogram take the subgroups at once too.
        self.draw(cx);
        cx.notify();
    }

    /// The same for a tab that need not be in front.
    pub(crate) fn group_tab(&mut self, i: usize, by: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(i) else { return };
        t.groups = Some((by, None));
        // The box plot and the bar chart take the groups at once.
        Self::group_charts(t, self.show);
        let (sheet, picked) = (t.sheet.clone(), t.picked);
        // Held until the answer is in: it names the numbers that were asked about, wherever their tab stands then.
        let asked = sheet.clone();
        let work = cx.background_spawn(async move { entropy::groups::of_sheet(&sheet, by, picked) });
        cx.spawn(async move |this, cx| {
            let out = work.await;
            this.update(cx, |s, cx| {
                if let Some(t) = s.tables.iter_mut().find(|t| Arc::ptr_eq(&t.sheet, &asked) && t.picked == picked && t.groups.as_ref().is_some_and(|g| g.0 == by)) {
                    t.groups = Some((by, Some(out)));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Writes the numbers of a column in another unit of the same kind.
    pub fn convert(&mut self, col: usize, to: &str, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        let gave = crate::study::gave(t);
        if !Self::in_unit(t, col, to) {
            return;
        }
        crate::study::unit_shown(t, gave);
        let by = t.groups.as_ref().map(|g| g.0);
        self.draw(cx);
        // The groups were held against each other in the old unit.
        if let Some(by) = by {
            self.by_group(by, cx);
        }
        cx.notify();
    }

    /// Writes a column of a table in another unit. False when this is no unit of the same kind.
    pub(crate) fn in_unit(t: &mut Table, col: usize, to: &str) -> bool {
        let (Some(from), Some(want)) = (quarter_units::units(&t.sheet.columns[col].unit), quarter_units::units(to)) else { return false };
        // Degrees of heat begin at different places, so they are not only a factor apart.
        if from.1 != want.1 || from.1 == quarter_units::Kind::HEAT {
            return false;
        }
        // Worked out from the numbers as they were read, so that going there and back changes no digit.
        let source = t.source.get_or_insert_with(|| t.sheet.clone()).clone();
        let read = &source.columns[col];
        let k = quarter_units::units(&read.unit).map_or(1., |u| u.0) / want.0;
        let sheet = Arc::make_mut(&mut t.sheet);
        if let (Cells::Numbers(v), Cells::Numbers(was)) = (&mut sheet.columns[col].cells, &read.cells) {
            *v = if to == read.unit { was.clone() } else { was.iter().map(|x| x * k).collect() };
        }
        let was = std::mem::replace(&mut sheet.columns[col].unit, to.into());
        let name = sheet.columns[col].name.clone();
        let first = t.units.entry(name.clone()).or_insert(was);
        if first == to {
            t.units.remove(&name);
        }
        if t.units.is_empty() {
            t.source = None;
        }
        let about = stats::summary(&t.sheet.columns[col]);
        Arc::make_mut(&mut t.about)[col] = about;
        (t.fit, t.spectrum) = (None, None);
        // A model learned the old numbers: its predictions and its C code would be in the old unit.
        t.learn.stale();
        if t.over == Some(col) {
            t.steps = t.sheet.columns[col].numbers().map(stats::steps).unwrap_or_default();
        }
        true
    }

    /// The control chart of the picked column, with the subgroups that were chosen, and without any as single readings.
    pub(crate) fn control_of(t: &Table) -> Result<entropy::control::Control, String> {
        if t.sheet.columns.get(t.picked).and_then(|k| k.numbers()).is_none() {
            return Err("This column holds words, so there is no control chart".into());
        }
        let x = Self::taken(t).map_err(|w| if t.lost.is_some() { format!("Not checked: {w}") } else { w })?;
        Self::whole(t, &x.columns).map_err(|w| format!("Not checked: {w}"))?;
        // Limits that cannot be held are no reason to take others.
        let open = |w: String| format!("Not checked: {w}");
        let (held, file) = (t.typed.held.trim(), t.typed.held_file.as_str());
        if held.is_empty() && file.is_empty() {
            return x.control();
        }
        if let Some(why) = t.sheet.changed_words() {
            return Err(open(why));
        }
        if !file.is_empty() {
            return entropy::held::Saved::read(std::path::Path::new(file)).and_then(|l| x.control_saved(&l)).map_err(open);
        }
        entropy::held::first_rows(&t.sheet, held, None).and_then(|(n, from)| x.control_held(n, from)).map_err(open)
    }

    /// Why nothing is judged: a file behind the answer changed, the table was not read whole, Entropy changed it, or its rows are in several units. The command line
    /// stops for the same reasons in the same order. The pages put "Not checked" before it.
    pub(crate) fn whole(t: &Table, cols: &[usize]) -> Result<(), String> {
        if let Some(why) = &t.behind.old {
            return Err(why.clone());
        }
        let names: Vec<&str> = cols.iter().filter_map(|i| t.sheet.columns.get(*i)).map(|k| k.name.as_str()).collect();
        let mixed = || cols.iter().filter_map(|i| t.sheet.columns.get(*i)).find_map(|k| t.sheet.mixed_units(k));
        t.sheet.gap_words(&names).or_else(|| t.sheet.doubt_words(&names)).or_else(|| t.sheet.changed_words()).or_else(mixed).map_or(Ok(()), Err)
    }

    /// The capability of the picked column against the limits that the checks of the file give for it, with the words of the
    /// column chosen under Compare groups as subgroups. Without a limit there is no capability, and the answer says so.
    pub(crate) fn cap_of(t: &Table) -> Result<entropy::capability::Capability, String> {
        let (least, most) = Self::limits_taken(t)?;
        Self::required(t)?;
        Self::cap_with(t, least, most)
    }

    /// Are the values of the picked column normal: PASS, FAIL or Not checked.
    pub(crate) fn norm_of(t: &Table) -> Result<entropy::normality::Normality, String> {
        Self::whole(t, &[t.picked])?;
        t.sheet.columns.get(t.picked).and_then(|k| k.numbers()).ok_or("This column holds words, so there is no test of normality")?;
        Self::single(t)?.normality()
    }

    /// The mean of the picked column with its 95 % interval, against the `target` of the checks of the file: PASS, FAIL or Not checked.
    pub(crate) fn mean_of(t: &Table) -> Result<entropy::mean::Mean, String> {
        Self::whole(t, &[t.picked])?;
        let k = t.sheet.columns.get(t.picked).ok_or("There is no column")?;
        k.numbers().ok_or("This column holds words, so there is no mean")?;
        if let Some(target) = Self::typed_limits(t)?.2 {
            return Self::single(t)?.mean(Some(target));
        }
        let rule = rule_of(t, &k.name)?.filter(|r| r.target.is_some());
        if let Some(why) = rule.as_ref().and_then(|r| entropy::rules::other_unit(r, k)) {
            return Err(why);
        }
        Self::single(t)?.mean(rule.and_then(|r| r.target))
    }

    /// The fit on screen against the `fit_r2` and `fit_residual` of the picked column in the checks of the file: PASS, FAIL or
    /// Not checked for each limit, or for the lack of one. None when no fit is shown.
    pub(crate) fn fit_judged(t: &Table) -> Option<Vec<entropy::fitcheck::Line>> {
        let f = t.fit.as_ref()?.as_ref().ok()?;
        let k = t.sheet.columns.get(t.picked)?;
        let (rule, unusable) = match rule_of(t, &k.name) {
            Ok(rule) => (rule, None),
            Err(why) => (None, Some(why)),
        };
        let lim = entropy::fitcheck::Limits { r2: rule.as_ref().and_then(|r| r.fit_r2), residual: rule.as_ref().and_then(|r| r.fit_residual) };
        let mut lines = entropy::fitcheck::judge(f, t.fit_out.len(), &lim);
        if let Some(why) = rule.as_ref().filter(|r| r.fit_residual.is_some()).and_then(|r| entropy::rules::other_unit(r, k)) {
            entropy::fitcheck::hold_residual(&mut lines, &why);
        }
        if let Some(why) = unusable {
            lines.iter_mut().for_each(|l| l.judgement = entropy::mean::Judgement::NotChecked(why.clone()));
        }
        // Rows without a number in x or y were never fitted.
        let over = t.over.filter(|o| *o != t.picked).and_then(|o| t.sheet.columns.get(o)).and_then(|x| x.numbers());
        entropy::fitcheck::hold_unread(&mut lines, &entropy::fitcheck::unread(over, k.numbers()?));
        // The fit was made on what was read. When that is not the whole table no limit is passed or failed on it.
        if let Err(e) = Self::whole(t, &[Some(t.picked), t.over].into_iter().flatten().collect::<Vec<_>>()) {
            lines.iter_mut().for_each(|l| l.judgement = entropy::mean::Judgement::NotChecked(e.clone()));
        }
        Some(lines)
    }

    pub(crate) fn cap_with(t: &Table, least: Option<f64>, most: Option<f64>) -> Result<entropy::capability::Capability, String> {
        if t.sheet.columns.get(t.picked).and_then(|k| k.numbers()).is_none() {
            return Err("This column holds words, so there is no capability".into());
        }
        let x = Self::taken(t)?;
        Self::whole(t, &x.columns)?;
        if least.is_none() && most.is_none() {
            return Err(if t.path.is_some() { "There is no limit for this column. Type the lower or the upper limit under Limits, or put least and most in checks.toml" } else { "There is no limit for this column. Type the lower or the upper limit under Limits" }.into());
        }
        x.capability(least, most)
    }

    /// The numbers of the picked column over those of the axis, for a fit and for a spectrum.
    pub(crate) fn pair(t: &Table) -> Option<(Vec<f64>, Vec<f64>)> {
        let y = t.sheet.columns.get(t.picked)?.numbers()?.to_vec();
        let x = match t.over {
            Some(o) if o != t.picked => t.sheet.columns[o].numbers()?.to_vec(),
            _ => (0..y.len()).map(|i| i as f64).collect(),
        };
        Some((x, y))
    }

    /// Works out what is switched on for the picked column, as the view `show` has it.
    pub(crate) fn judge(t: &mut Table, show: Show) {
        let here = show == Show::Plot && t.over != Some(t.picked);
        // Read once for all the answers, and for the words about their limits.
        let asked = t.cap_on || t.mean_on || t.hist_on || t.fit.is_some();
        t.rules = t.path.as_deref().filter(|_| asked).map(rules::find_all);
        t.behind.judged_by(Some(&t.typed.held_file).filter(|f| t.control_on && here && !f.is_empty()).map(PathBuf::from));
        t.control = (t.control_on && here).then(|| Self::control_of(t));
        t.cap = (t.cap_on && here).then(|| Self::cap_of(t));
        t.study = (t.cap_on && here).then(|| Self::study_of(t));
        t.mean = (t.mean_on && here).then(|| Self::mean_of(t));
        t.norm = (t.norm_on && here).then(|| Self::norm_of(t));
        t.hist = (t.hist_on && here).then(|| Self::hist_of(t));
        Self::group_charts(t, show);
    }

    /// Draws what is picked. A fit or a spectrum that is missing is worked out on the side and comes when it is there.
    pub fn draw(&mut self, cx: &mut Context<Self>) {
        self.fill_boxes(cx);
        let show = self.show;
        let front = self.front;
        let Some(t) = self.tables.get_mut(front) else { return };
        Self::judge(t, show);
        // Somebody changed checks.toml since its checks were run: they are run again, so that both speak of the same limits.
        if t.check.is_none() && t.mixed() {
            self.check_tab(front, cx);
        }
        let Some(t) = self.tables.get_mut(front) else { return };
        // A curve for values that are not normal is tested with samples, and that can take seconds.
        if let Some((v, ask)) = Self::curve_wanted(t) {
            t.found = Some((v.clone(), ask, None));
            let values = v.clone();
            let work = cx.background_spawn(async move { entropy::curves::find(&values, ask) });
            cx.spawn(async move |this, cx| {
                let out = work.await;
                this.update(cx, |s, cx| {
                    // Every tab that waits for these values, and none whose values or curve were changed meanwhile.
                    for t in s.tables.iter_mut().filter(|t| t.found.as_ref().is_some_and(|f| f.0 == v && f.1 == ask && f.2.is_none())) {
                        t.found = Some((v.clone(), ask, Some(out.clone())));
                    }
                    s.draw(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        // A column of words has no spectrum: the chart is cleared, and the page says so.
        if show == Show::Spectrum
            && t.spectrum.is_none()
            && let Some((x, y)) = Self::pair(t)
        {
            let (picked, over, asked) = (t.picked, t.over, t.sheet.clone());
            let work = cx.background_spawn(async move { spectrum(&x, &y) });
            cx.spawn(async move |this, cx| {
                let out = work.await;
                this.update(cx, |s, cx| {
                    if let Some(t) = s.tables.iter_mut().find(|t| Arc::ptr_eq(&t.sheet, &asked) && (t.picked, t.over) == (picked, over)) {
                        t.spectrum = Some(out);
                        s.draw(cx);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        if let (Show::Plot, Some(m), None) = (show, t.model, &t.fit)
            && let Some((x, y)) = Self::pair(t)
        {
            let (picked, keep, over, asked) = (t.picked, t.keep_outliers, t.over, t.sheet.clone());
            let work = cx.background_spawn(async move {
                let part = Part::of(MODELS[m].name, x.len());
                let step = part.step;
                let (x, y): (Vec<f64>, Vec<f64>) = (x.iter().take(part.rows).step_by(step).copied().collect(), y.iter().take(part.rows).step_by(step).copied().collect());
                if keep {
                    return fit::fit(&MODELS[m], &x, &y, None).map(|f| entropy::robust::Robust { fit: f, left_out: vec![] });
                }
                // The rows of the data, not of what was thinned out.
                entropy::robust::without_outliers(&MODELS[m], &x, &y).map(|mut r| { r.left_out.iter_mut().for_each(|i| *i *= step); r })
            });
            cx.spawn(async move |this, cx| {
                let out = work.await;
                this.update(cx, |s, cx| {
                    // Not the tab that is in front now, and not numbers, an axis or a choice that were changed meanwhile.
                    if let Some(t) = s.tables.iter_mut().find(|t| Arc::ptr_eq(&t.sheet, &asked) && (t.picked, t.over, t.keep_outliers) == (picked, over, keep) && t.model == Some(m)) {
                        (t.fit, t.fit_out) = match out { Ok(r) => (Some(Ok(r.fit)), r.left_out), Err(e) => (Some(Err(e)), vec![]) };
                        s.draw(cx);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        let Some(t) = self.tables.get(front) else { return };
        let (mut curves, mut axis, mut unit, mut log) = (vec![], "row".to_string(), "", false);
        let ctl = t.control.as_ref().and_then(|r| r.as_ref().ok());
        match show {
            // A control chart: the column, its centre line and limits, and in the colour of failure a mark on each point
            // that breaks a run rule. The chart of the ranges has its own pane, by a unit that cannot be seen.
            Show::Plot if ctl.is_some() => {
                let k = ctl.expect("checked");
                let col = &t.sheet.columns[t.picked];
                let subgroups = k.kind == entropy::control::Kind::Subgroups;
                axis = if subgroups { "subgroup" } else { "row" }.to_string();
                let x: Rc<Vec<f64>> = Rc::new(if subgroups { (1..=k.points.len()).map(|i| i as f64).collect() } else { k.points.iter().map(|p| (p.row - 1) as f64).collect() });
                for (pi, p) in k.panels.iter().enumerate() {
                    let u = if pi == 0 { lasting(&col.unit) } else { lasting("\u{200b}") };
                    let named = |w: &str| if pi == 0 { w.to_string() } else { format!("{}, {}", p.name.to_lowercase(), w.to_lowercase()) };
                    let mut one = |name: String, ink, y: &[f64], dashed, run| curves.push(Curve { name: name.into(), unit: u, ink, x: x.clone(), y: Rc::new(y.to_vec()), run, dashed });
                    one(if pi == 0 && t.sub == crate::study::Sub::Row { "Mean of each row".to_string() } else if pi == 0 { col.name.clone() } else { p.name.to_string() }, c(INKS[pi % INKS.len()]), &p.y, false, 0);
                    one(named("Centre line"), c(self.theme.ink_3), &p.center, true, 0);
                    one(named("Upper limit"), c(self.theme.changed_edge), &p.ucl, true, 0);
                    one(named("Lower limit"), c(self.theme.changed_edge), &p.lcl, true, 0);
                    // A short upright stroke through each marked point: the chart draws lines, and two points make one.
                    let finite = p.y.iter().chain(&p.ucl).chain(&p.lcl).copied().filter(|v| v.is_finite());
                    let (lo, hi) = finite.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
                    let d = (hi - lo) * 0.025;
                    let (mut mx, mut my) = (vec![], vec![]);
                    for h in k.hits.iter().filter(|h| h.panel == pi) {
                        let (at, v) = (x[h.point], p.y[h.point]);
                        mx.extend([at, at]);
                        my.extend([v - d, v + d]);
                    }
                    if !mx.is_empty() {
                        curves.push(Curve { name: named("Breaks a run rule").into(), unit: u, ink: c(self.theme.removed_edge), x: Rc::new(mx), y: Rc::new(my), run: 2, dashed: false });
                    }
                }
            }
            Show::Spectrum => {
                if let Some(Ok(s)) = &t.spectrum {
                    let u = &t.sheet.columns[t.picked].unit;
                    curves.push(Curve { name: t.sheet.columns[t.picked].name.clone().into(), unit: lasting(u), ink: c(INKS[0]), x: Rc::new(s.frequency.clone()), y: Rc::new(s.height.clone()), run: 0, dashed: false });
                }
                (axis, unit) = ("frequency".into(), if t.over.is_some_and(|o| t.sheet.columns[o].unit == "s") { "Hz" } else { "" });
            }
            _ => {
                let x = match t.over {
                    Some(o) => {
                        (axis, unit) = (t.sheet.columns[o].name.clone(), lasting(&t.sheet.columns[o].unit));
                        t.sheet.columns[o].numbers().map(<[f64]>::to_vec)
                    }
                    None => None,
                };
                let x = Rc::new(x.unwrap_or_else(|| (0..t.sheet.rows).map(|i| i as f64).collect()));
                for (n, i) in t.drawn.iter().enumerate() {
                    if let Some(v) = t.sheet.columns[*i].numbers() {
                        let k = &t.sheet.columns[*i];
                        // Columns without a unit get a pane each, by a unit that cannot be seen.
                        let u = if k.unit.is_empty() { lasting(&"\u{200b}".repeat(n + 1)) } else { lasting(&k.unit) };
                        curves.push(Curve { name: k.name.clone().into(), unit: u, ink: c(INKS[n % INKS.len()]), x: x.clone(), y: Rc::new(v.to_vec()), run: 0, dashed: false });
                    }
                }
                if let (Some(m), Some(Ok(f))) = (t.model, &t.fit)
                    && let Some(n) = t.drawn.iter().position(|d| *d == t.picked)
                {
                    let (a, b) = x.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
                    let fx: Vec<f64> = (0..=600).map(|i| a + (b - a) * f64::from(i) / 600.).collect();
                    let fy = fx.iter().map(|x| MODELS[m].value(&f.numbers, *x)).collect();
                    let u = curves.get(n).map_or("", |c| c.unit);
                    curves.push(Curve { name: format!("{}, fitted", t.sheet.columns[t.picked].name).into(), unit: u, ink: c(&self.theme.ink), x: Rc::new(fx), y: Rc::new(fy), run: 0, dashed: true });
                }
                log = false;
            }
        }
        self.chart.update(cx, |h, cx| {
            // Also other data under the same names, such as another tab, a new answer or another unit of the x-axis: a
            // zoom into the old data could show an empty chart.
            let ends = |v: &[Curve]| v.first().map(|k| (k.x.len(), k.x.first().map(|x| x.to_bits()), k.x.last().map(|x| x.to_bits())));
            let other = h.axis.as_ref() != axis.as_str() || h.axis_unit != unit || h.curves.len() != curves.len() || ends(&h.curves) != ends(&curves);
            h.curves = curves;
            (h.axis, h.axis_unit, h.log) = (axis.into(), unit, log);
            if other {
                h.cursors.clear();
                h.fit(cx);
            }
            cx.notify();
        });
    }

    /// Puts the rows in the order of a column: up, then down, then as they were.
    pub fn sort(&mut self, col: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        t.sorted = match t.sorted {
            Some((k, false)) if k == col => Some((k, true)),
            Some((k, true)) if k == col => None,
            _ => Some((col, false)),
        };
        self.put_in_order(self.front, cx);
        cx.notify();
    }

    /// Works out the order that a tab asks for.
    pub(crate) fn put_in_order(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get(i) else { return };
        // The box of the query stays with its tab, so it finds the tab again wherever it stands then.
        let (sheet, sorted, ask, of) = (t.sheet.clone(), t.sorted, t.ask.clone(), t.of());
        self.jobs += 1;
        let work = cx.background_spawn(async move {
            let mut v: Vec<u32> = (0..sheet.rows as u32).collect();
            if let Some((k, down)) = sorted {
                match &sheet.columns[k].cells {
                    // What is empty stands at the end either way.
                    Cells::Numbers(n) => v.sort_by(|a, b| { let (a, b) = (n[*a as usize], n[*b as usize]); a.is_nan().cmp(&b.is_nan()).then(if down { b.total_cmp(&a) } else { a.total_cmp(&b) }) }),
                    Cells::Words { rows, words } => v.sort_by(|a, b| { let (a, b) = (&words[rows[*a as usize] as usize], &words[rows[*b as usize] as usize]); a.is_empty().cmp(&b.is_empty()).then(if down { b.cmp(a) } else { a.cmp(b) }) }),
                }
            }
            v
        });
        cx.spawn(async move |this, cx| {
            let v = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                if let Some(t) = s.tables.iter_mut().find(|t| t.ask == ask && t.sorted == sorted && t.of() == of) {
                    t.order = Arc::new(v);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The fit in one line, to paste into a report.
    pub fn fit_words(t: &Table) -> Option<String> {
        let (m, f) = (&MODELS[t.model?], t.fit.as_ref()?.as_ref().ok()?);
        Some(format!("{} = {}, {} (± is the 95 % confidence interval), R² = {}, {} points", t.sheet.columns[t.picked].name, m.formula, m.numbers.iter().zip(f.numbers.iter().zip(&f.within)).map(|(n, (v, w))| format!("{n} = {} ± {}", short(*v), short(*w))).collect::<Vec<_>>().join(", "), f.r_squared(), f.points))
    }

    // ---------- keys

    pub fn key_of(&self, id: &str, cx: &gpui::App) -> String {
        let own = quarter_kit::prefs(cx).own_keys().into_iter().find(|k| k.0 == id).map(|k| k.1);
        own.unwrap_or_else(|| COMMANDS.iter().find(|c| c.0 == id).map(|c| c.2.to_string()).unwrap_or_default())
    }

    pub fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if quarter_kit::tab_moves(e, window, cx) {
            return;
        }
        let k = &e.keystroke;
        let (typing, held) = (!self.focus.is_focused(window), k.modifiers.control || k.modifiers.platform);
        if k.key == "escape" {
            window.focus(&self.focus, cx);
            self.notice = None;
            self.unasked();
            return cx.notify();
        }
        if typing && !held {
            return;
        }
        let mut name = String::new();
        for (on, n) in [(held, "ctrl-"), (k.modifiers.alt, "alt-"), (k.modifiers.shift, "shift-")] {
            if on {
                name += n;
            }
        }
        name += &k.key;
        if let Some((id, ..)) = COMMANDS.iter().find(|c| self.key_of(c.0, cx) == name) {
            self.command(id, window, cx);
            cx.stop_propagation();
        }
    }

    pub fn command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        match id {
            "file.open" => self.ask_open(cx),
            "file.versions" => {
                // The file of the page in front, not of a pipeline or a notebook that happens to be open behind it.
                let (file, unsaved) = match self.page {
                    Page::Flow => (self.pipe.as_ref().map(|p| p.disk.path.clone()), self.pipe.as_ref().is_some_and(|p| p.dirty)),
                    Page::Book => (self.book.as_ref().and_then(|b| b.path.clone()), self.book_unsaved()),
                    Page::Table => (self.table().and_then(|t| t.path.clone()), false),
                    _ => (self.recent.first().cloned(), false),
                };
                if let Err(e) = quarter_kit::versions::show(file.as_deref(), unsaved, "quarter.entropy", cx) {
                    self.say(e, false, cx);
                }
            }
            "file.compare" => self.begin_lists(cx),
            "file.server" => self.ask_server(cx),
            "file.new-question" => self.new_question("", cx),
            "file.new-book" => self.new_book(cx),
            "file.new-flow" => self.new_flow(cx),
            "file.checks" => self.write_checks(cx),
            "file.close" if self.page == Page::Lists => self.close_lists(cx),
            "file.close" if self.page == Page::Units => self.close_units(cx),
            "file.close" if matches!(self.page, Page::Clean | Page::Analyses) => self.page = if self.tables.is_empty() { Page::Home } else { Page::Table },
            "file.save" if self.page == Page::Clean => self.save_steps(cx),
            "file.copy-result" if self.page == Page::Units => self.write_units(quarter_kit::report::As::Text, cx),
            "file.copy-result" if self.page == Page::Lists => self.write_lists(quarter_kit::report::As::Text, cx),
            "file.copy-result" if self.page == Page::Table => self.save_table(quarter_kit::report::As::Text, cx),
            "file.report" if self.page == Page::Units => self.write_units(quarter_kit::report::As::Page, cx),
            "file.close" if self.page == Page::Flow => self.close_flow(cx),
            "file.close" if self.page == Page::Book => self.close_book(cx),
            "file.close" if self.page == Page::Table => self.close(self.front, cx),
            "file.save-answer" if self.page == Page::Table => {
                if self.may_write(cx) {
                    self.write_sql(window, cx);
                }
            }
            "run.ask" if self.page == Page::Table => self.ask(self.front, cx),
            "run.all" if self.page == Page::Book => self.run_all(cx),
            "run.flow" if self.page == Page::Flow => self.run_flow(cx),
            "run.stop" if self.page == Page::Flow => self.stop_flow(),
            "run.stop" if self.page == Page::Table => self.stop_query(self.front, cx),
            "run.stop" => {
                let ran = self.book_running();
                self.stop_python(false, cx);
                if ran {
                    self.say("Stopped. All variables were cleared.", true, cx);
                }
            }
            "view.curves" | "view.rows" | "view.spectrum" | "view.models" if self.page == Page::Table => {
                self.show = match id { "view.rows" => Show::Rows, "view.spectrum" => Show::Spectrum, "view.models" => Show::Models, _ => Show::Plot };
                self.draw(cx);
            }
            "view.home" => {
                // The start, also when the examples were shown last.
                quarter_kit::pieces::show_examples(window, false);
                self.page = Page::Home;
            }
            "file.save" if self.page == Page::Flow => _ = self.save_flow(cx),
            "file.save" if self.page == Page::Book => self.save_book(cx),
            "file.save" => self.say(if self.page == Page::Table { "Entropy does not change the files it opens. Use \"Export table as CSV, Parquet or Excel…\" to save a table." } else { "This page has no file of its own to save. Use \"Save report…\" for a table or a comparison." }, false, cx),
            "file.report" if self.page == Page::Lists => self.write_lists(quarter_kit::report::As::Page, cx),
            "file.excel" if self.page == Page::Lists => self.write_lists(quarter_kit::report::As::Excel, cx),
            "file.report" if self.page == Page::Table => self.save_table(quarter_kit::report::As::Page, cx),
            "file.excel" if self.page == Page::Table => self.save_table(quarter_kit::report::As::Excel, cx),
            "file.report" | "file.excel" | "file.copy-result" => self.say("There is no result on this page. Open a table or compare two lists first.", false, cx),
            "view.fit" => self.chart.update(cx, |h, cx| h.fit(cx)),
            "app.settings" => self.settings("look", cx),
            "help.about" => self.settings("about", cx),
            _ => {}
        }
        cx.notify();
    }

    pub fn settings(&mut self, page: &str, cx: &mut Context<Self>) {
        use quarter_kit::settings::{About, Command, Extra};
        let me = cx.entity();
        let about = About {
            name: "Entropy",
            app_id: "quarter.entropy",
            extras: vec![Extra {
                page: "about",
                title: "Entropy",
                about: "version about licence",
                draw: Rc::new(|t, _, _| {
                    let pair = |a: &str, b: String| gpui::div().flex().gap_4().px_4().py_2().child(gpui::div().flex_none().w(gpui::px(150.)).text_color(c(t.ink_2)).child(a.to_string())).child(gpui::div().flex_1().min_w_0().line_height(gpui::relative(1.4)).child(b));
                    gpui::div()
                        .child(pair("Made by", "Quarter".into()))
                        .children(quarter_kit::settings::company(t))
                        .child(pair("Version", env!("CARGO_PKG_VERSION").to_string()))
                        .child(pair("Files", "Tables as text (.csv, .tsv, .txt), Excel (.xlsx, .xlsm), Parquet, JSON lines, SQLite, notebooks (.ipynb), pipelines (.flow)".into()))
                        .child(pair("SQL", "Apache DataFusion (Apache-2.0), SQLite (public domain)".into()))
                        .child(pair("Drawn with", quarter_kit::settings::drawn_with()))
                        .into_any_element()
                }),
            }],
            commands: Rc::new(move |cx| COMMANDS.iter().map(|(id, title, _)| Command { id, title, keys: me.read(cx).key_of(id, cx) }).collect()),
            act: Rc::new(|_, _, _| {}),
        };
        let page = page.to_string();
        cx.defer(move |cx| quarter_kit::settings::open(about, &page, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{COMMANDS, Part};

    /// 1,000,000 points at 10 kHz. Every tenth is 1 kHz, where 1300 Hz and 300 Hz are the same points.
    #[test]
    fn a_sine_is_fitted_to_a_stretch_without_gaps_and_that_is_said() {
        let alike = (0..1000).all(|i| { let t = f64::from(i) / 1000.; ((std::f64::consts::TAU * 1300. * t).sin() - (std::f64::consts::TAU * 300. * t).sin()).abs() < 1e-9 });
        assert!(alike);
        assert_eq!((Part::of("Sine", 1_000_000), Part::of("Line", 1_000_000)), (Part { rows: 100_000, step: 1 }, Part { rows: 1_000_000, step: 10 }));
        assert!(Part::of("Sine", 1_000_000).words(1_000_000).unwrap().starts_with("the first 100000 of 1000000 points"));
        assert!(Part::of("Line", 1_000_000).words(1_000_000).unwrap().starts_with("every 10th of 1000000 points"));
        for m in ["Sine", "Line"] {
            assert_eq!((Part::of(m, 100_000).words(100_000), Part::of(m, 0).step), (None, 1), "{m}");
        }
    }

    /// Every way to drop something typed asks first, and what is asked says what goes and what to do.
    #[test]
    fn every_way_out_asks() {
        // Without the tests, or this list would find itself instead of the functions.
        let all = [include_str!("state.rs"), include_str!("lists.rs"), include_str!("book.rs"), include_str!("flow.rs")].map(|f| f.split("#[cfg(test)]").next().unwrap_or_default()).join("\n");
        for (f, guard) in [
            ("    pub fn close(&mut self", "self.ask_unsaved("), ("    pub fn close_lists(", "self.ask_drop("), ("    pub fn open_lists(", "self.may_drop_lists(cx)"),
            ("    fn set_list(", "self.may_drop_lists(cx)"), ("    fn ask_list(", "self.may_drop_lists(cx)"), ("    pub fn close_book(", "self.ask_unsaved("), ("    pub fn open_book(", "self.ask_unsaved("), ("    pub fn close_flow(", "self.ask_unsaved("), ("    pub fn open_flow(", "self.save_flow(cx)"),
        ] {
            assert_eq!(all.matches(f).count(), 1, "{f}");
            let body = all.split(f).nth(1).unwrap_or_else(|| panic!("{f} is not there"));
            let end = body.find("\n    }\n").unwrap();
            let at = body[..end].find(guard).unwrap_or_else(|| panic!("{f} does not ask"));
            // It asks before anything is let go.
            assert!(["self.tables.remove(", "self.lists = None", "self.lists.take(", "self.book = None", "self.pipe = None", "l.files[side]"].iter().all(|x| body[..end].find(x).is_none_or(|x| x > at)), "{f} asks too late");
        }
        let lists = include_str!("lists.rs");
        let swap = &lists[lists.find("l.files.swap(0, 1)").unwrap() - 300..];
        assert!(swap[..300].contains("may_drop_lists"), "the two lists change places without a question");
        assert!(include_str!("book.rs").contains("s.ask_drop(\"Delete this cell?\""), "a cell with text is deleted without a question");
        assert!(include_str!("state.rs").split("#[cfg(test)]").next().unwrap().contains("before_close_ask_then("), "the window asks Save, Don't save or Cancel");
    }

    #[test]
    fn the_file_menu_has_the_report_and_excel_after_save() {
        let at = |id: &str| COMMANDS.iter().position(|c| c.0 == id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!((COMMANDS[at("file.report")].1, COMMANDS[at("file.report")].2, COMMANDS[at("file.excel")].1, COMMANDS[at("file.excel")].2), ("Save report…", "ctrl-e", "Export to Excel…", ""));
        assert!(at("file.save") < at("file.report") && at("file.report") + 1 == at("file.excel") && at("view.home") > 0);
        // No key stands for two commands.
        let keys: Vec<&str> = COMMANDS.iter().map(|c| c.2).filter(|k| !k.is_empty()).collect();
        assert_eq!(keys.iter().collect::<std::collections::BTreeSet<_>>().len(), keys.len(), "{keys:?}");
    }
}

#[cfg(test)]
mod report_tests {
    use super::report_offered;

    #[test]
    fn a_report_is_offered_for_a_table_and_for_two_lists_only() {
        assert!(report_offered("file.report", true, false) && report_offered("file.excel", false, true));
        assert!(!report_offered("file.report", false, false), "a notebook, a pipeline, the start page");
        assert!(report_offered("file.save", false, false));
    }
}

#[cfg(test)]
mod real_use_tests {
    use super::*;

    fn spring() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("entropy-use-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Twenty readings of a spring, 20 N and a little over, and one bad reading of 40 N at 34 mm.
        let mut text = "length (mm),force (N)\n".to_string();
        for i in 0..20 {
            let x = 6 + 2 * i;
            text += &format!("{x},{}\n", if x == 34 { 40. } else { 20. + 0.3 * f64::from(i % 3) });
        }
        let file = dir.join("spring-test.csv");
        std::fs::write(&file, text).unwrap();
        (dir, file)
    }

    /// A table that Entropy changed is opened in the window: the checks of its folder do not pass on it. The result of the window
    /// is the one that `entropy check` gives, because both hold the table with `rules::check`.
    #[gpui::test]
    fn a_table_that_entropy_changed_is_not_passed_by_the_checks_in_the_window(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("entropy-changed-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 12 readings of which the 60 was left out, and a limit of 30 that the rest keep.
        std::fs::write(dir.join("clean.csv"), "# entropy changed this table: 1 of 12 rows of r.csv left out as outliers of reading by the IQR rule: row 12.\nid,reading\n1,10\n2,11\n3,12\n4,13\n").unwrap();
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"clean.csv\"\n[table.column.reading]\nmost = 30\n").unwrap();
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let file = dir.join("clean.csv");
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
        cx.run_until_parked();
        let found = s.read_with(cx, |s, _| s.tables.first().and_then(|t| t.checks.clone()));
        let all = found.expect("the checks were found").expect("and read").1;
        assert!(!all.is_empty() && all.iter().all(|f| f.not_checked && !f.holds), "{all:?}");
        assert!(all[0].detail.contains("this table was changed by Entropy") && all[0].detail.contains("row 12"), "{:?}", all[0].detail);
        // With the choice made in the checks, it is judged and says what was changed.
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"clean.csv\"\nchanged = \"allowed\"\n[table.column.reading]\nmost = 30\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
        cx.run_until_parked();
        let all = s.read_with(cx, |s, _| s.tables.first().and_then(|t| t.checks.clone())).unwrap().unwrap().1;
        assert!(all.iter().any(|f| f.rule == entropy::rules::CHANGED_RULE) && all.iter().filter(|f| f.rule != entropy::rules::CHANGED_RULE).all(|f| f.holds), "{all:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The way a person uses it: open the file, see the reading that stands out, fit a line, and hand in the report. The
    /// bad reading is named with its rule, is left out of the fit, and the report says so.
    #[gpui::test]
    fn a_table_with_a_bad_reading_is_opened_fitted_and_reported(cx: &mut gpui::TestAppContext) {
        let (dir, file) = spring();
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
        cx.run_until_parked();
        let said = s.read_with(cx, |s, _| s.tables.first().map(|t| t.about[1].odd.join(" ")).unwrap_or_default());
        assert!(said.contains("outside 1.5 × the interquartile range") && said.contains("row 15"), "{said}");
        // A line through the readings.
        s.update(cx, |s, cx| s.change(cx, |t| { t.model = Some(0); t.picked = 1; t.over = Some(0); }));
        s.update(cx, |s, cx| s.draw(cx));
        cx.run_until_parked();
        let (out, line) = s.read_with(cx, |s, _| { let t = &s.tables[0]; (t.fit_out.clone(), t.fit.as_ref().and_then(|f| f.as_ref().ok()).map(|f| f.numbers.clone())) });
        assert_eq!(out, vec![14], "the row of 34 mm is left out: {out:?}");
        let line = line.expect("a line was fitted");
        assert!(line[1].abs() < 0.1, "without the bad point the line is flat: {line:?}");
        // Save report… with this one table open.
        s.update_in(cx, |s, w, cx| s.command("file.report", w, cx));
        cx.run_until_parked();
        cx.simulate_new_path_selection(|d| Some(d.join("report.html")));
        cx.run_until_parked();
        let page = std::fs::read_to_string(std::env::temp_dir().join("report.html")).or_else(|_| std::fs::read_to_string(dir.join("report.html"))).unwrap_or_default();
        assert!(page.contains("Curve fit") && page.contains("1 point was left out") && page.contains("Not checked"), "{}", &page[..page.len().min(800)]);
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;

    /// SQL that was typed and never run is in no file: the window asks before it closes.
    #[gpui::test]
    fn closing_with_typed_sql_asks_save_dont_save_or_cancel(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| s.new_question("", cx));
        assert_eq!(s.read_with(cx, |s, cx| s.close_question(cx)), None, "nothing typed yet");
        s.update(cx, |s, cx| { let a = s.tables[0].ask.clone().unwrap(); a.update(cx, |a, cx| a.set("select 1 as one", cx)); });
        assert!(s.read_with(cx, |s, cx| s.close_question(cx)).is_some(), "typed and not run");
        cx.update(|w, cx| quarter_kit::titlebar::close(w, cx));
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "the window asks before it closes");
        cx.update(|w, cx| quarter_kit::ask::answer(0, w, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "Cancel keeps the window");
        cx.update(|w, cx| quarter_kit::titlebar::close(w, cx));
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "it asks again");
        cx.update(|w, cx| quarter_kit::ask::answer(1, w, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0, "Don't save lets it go");
    }

    /// Gate blocker 7. A notebook with changes, and a table in front: Save in the close question saved the page in front,
    /// which said "Entropy does not change the files it opens". The notebook was not saved and the window stayed.
    #[gpui::test]
    fn save_in_the_close_question_saves_the_notebook_behind_a_table(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-close-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("work.ipynb");
        std::fs::write(&file, r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{},"outputs":[],"source":"x = 1"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#).unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| {
            s.open_book(file.clone(), cx);
            s.book.as_mut().unwrap().dirty = true;
            s.new_question("", cx);
            s.page = Page::Table;
        });
        assert!(s.read_with(cx, |s, cx| s.close_question(cx)).is_some_and(|q| q.contains("notebook")));
        cx.update(|w, cx| quarter_kit::titlebar::close(w, cx));
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "the window asks before it closes");
        cx.update(|w, cx| quarter_kit::ask::answer(2, w, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 0, "the notebook was saved and the window went");
        assert!(entropy::notebook::Notebook::read(&std::fs::read_to_string(&file).unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate blocker 8. From the start page the way back to a table was its file under Recent, which read it again over its
    /// tab and dropped the fit, the axes and the units without a question.
    #[gpui::test]
    fn opening_a_file_that_is_open_puts_its_tab_in_front_with_its_work(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        let path = std::env::temp_dir().join("entropy-open-twice.csv");
        s.update(cx, |s, cx| {
            let t = Table { model: Some(0), ..Table::new("t.csv".into(), Some(path.clone()), Sheet::read(b"t,v\n1,2\n2,4\n3,6\n").unwrap()) };
            s.put(t, cx);
            s.page = Page::Home;
            s.open(path.clone(), cx);
        });
        assert!(s.read_with(cx, |s, _| s.page == Page::Table && s.tables.len() == 1 && s.tables[0].model == Some(0)));
    }

    /// Whether the process is there. A zombie that nobody has read the end of is gone.
    #[cfg(target_os = "linux")]
    fn alive(pid: &str) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| r.trim_start().chars().next() != Some('Z')))
    }

    #[cfg(target_os = "linux")]
    fn pid_in(file: &std::path::Path) -> String {
        for _ in 0..200 {
            if let Some(p) = std::fs::read_to_string(file).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
                return p;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{} was not written", file.display());
    }

    #[cfg(target_os = "linux")]
    fn gone_within(pid: &str, secs: u64) -> bool {
        for _ in 0..secs * 20 {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }

    /// A pipeline of a downloaded folder ran its commands at the first press. Nobody said yes to this new folder.
    #[gpui::test]
    fn a_pipeline_with_a_command_asks_before_it_runs_in_a_new_folder(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-ask-flow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("theirs.flow");
        std::fs::write(&file, "name = \"theirs\"\n[[step]]\nname = \"mark\"\nrun = \"echo ran > mark.txt\"\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| { s.open_flow(file.clone(), cx); s.run_flow(cx); });
        assert!(!s.read_with(cx, |s, _| s.flow_running()), "it ran");
        cx.run_until_parked();
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "no question");
        cx.update(|w, cx| quarter_kit::ask::answer(0, w, cx));
        cx.run_until_parked();
        assert!(!s.read_with(cx, |s, _| s.flow_running()) && !dir.join("mark.txt").exists(), "Cancel runs nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Audit H15, the rest. Closing the window while a pipeline step runs: the step and the program it started are
    /// ended, not left running with nobody to see them.
    #[cfg(target_os = "linux")]
    #[gpui::test]
    fn closing_the_window_ends_a_running_pipeline_step_with_all_it_started(cx: &mut gpui::TestAppContext) {
        let app = cx.clone();
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-quit-flow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, pidfile) = (dir.join("long.flow"), dir.join("pid.txt"));
        let _ = std::fs::remove_file(&pidfile);
        std::fs::write(&file, "name = \"long\"\n[[step]]\nname = \"long\"\nrun = \"sleep 300 & echo $! > pid.txt; sleep 300\"\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        // Trust is asked before this, and is not what is tested here: nothing is written to the person's own answers.
        s.update(cx, |s, cx| { s.open_flow(file.clone(), cx); s.start_flow(Default::default(), cx); });
        let pid = pid_in(&pidfile);
        assert!(alive(&pid) && s.read_with(cx, |s, _| s.flow_running()), "the step runs");
        app.update(|cx| cx.shutdown());
        let ended = gone_within(&pid, 10);
        let _ = std::process::Command::new("kill").args(["-KILL", &pid]).status();
        assert!(ended, "the program that the step started was left running");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same for a notebook: the cell is running a program of its own when the window closes.
    #[cfg(target_os = "linux")]
    #[gpui::test]
    fn closing_the_window_ends_the_python_of_a_running_cell_with_all_it_started(cx: &mut gpui::TestAppContext) {
        let app = cx.clone();
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-quit-book-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, pidfile) = (dir.join("work.ipynb"), dir.join("pid.txt"));
        let _ = std::fs::remove_file(&pidfile);
        let code = format!("import subprocess, time\np = subprocess.Popen(['sleep', '300'])\nopen(r'{}', 'w').write(str(p.pid))\ntime.sleep(300)", pidfile.display());
        let nb = serde_json::json!({"cells": [{"cell_type": "code", "execution_count": null, "id": "a", "metadata": {}, "outputs": [], "source": code}], "metadata": {}, "nbformat": 4, "nbformat_minor": 5});
        std::fs::write(&file, nb.to_string()).unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| { s.open_book(file.clone(), cx); s.line_up(); s.start_cell(cx); });
        assert!(s.read_with(cx, |s, _| s.book_running()), "no Python on this computer: the cell did not start");
        let pid = pid_in(&pidfile);
        assert!(alive(&pid));
        app.update(|cx| cx.shutdown());
        let ended = gone_within(&pid, 10);
        let _ = std::process::Command::new("kill").args(["-KILL", &pid]).status();
        assert!(ended, "the program that the cell started was left running");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cloned folder brings a pipeline with a command. In a folder that nobody trusted, Run starts nothing.
    #[gpui::test]
    fn a_pipeline_of_a_folder_nobody_trusted_runs_no_command(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-untrusted-flow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("x.flow");
        std::fs::write(&file, "name = \"x\"\n[[step]]\nname = \"x\"\nrun = \"echo x > PWNED\"\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| { s.open_flow(file.clone(), cx); s.run_flow(cx); });
        assert!(!s.read_with(cx, |s, _| s.flow_running()));
        cx.run_until_parked();
        assert!(!dir.join("PWNED").exists(), "a command of a folder nobody trusted ran");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pipeline with only questions starts no program, so nobody was asked, and it wrote over any file in its folder.
    #[gpui::test]
    fn a_pipeline_that_writes_over_a_file_it_did_not_make_asks(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-ask-over-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("theirs.flow");
        std::fs::write(&file, "name = \"theirs\"\n[[step]]\nname = \"a\"\nsql = \"select 1 as x\"\nto = \"mine.csv\"\n").unwrap();
        std::fs::write(dir.join("mine.csv"), "mine\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| { s.open_flow(file.clone(), cx); s.run_flow(cx); });
        assert!(!s.read_with(cx, |s, _| s.flow_running()), "it ran");
        cx.run_until_parked();
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "no question");
        cx.update(|w, cx| quarter_kit::ask::answer(0, w, cx));
        cx.run_until_parked();
        assert!(!s.read_with(cx, |s, _| s.flow_running()), "Cancel runs nothing");
        assert_eq!(std::fs::read_to_string(dir.join("mine.csv")).unwrap(), "mine\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate blocker 8. With work open, the start page shows its tabs: the way back to a table is its tab.
    #[gpui::test]
    fn the_start_page_shows_the_tabs_of_open_work(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        assert!(!s.read_with(cx, |s, _| s.start_shows_tabs()), "nothing is open");
        s.update(cx, |s, cx| {
            s.put(Table::new("t.csv".into(), None, Sheet::read(b"t,v\n1,2\n2,4\n3,6\n").unwrap()), cx);
            s.page = Page::Home;
        });
        assert!(s.read_with(cx, |s, _| s.start_shows_tabs()), "a table is open, and the page is the start page");
        let view = include_str!("view.rs").split("#[cfg(test)]").next().unwrap();
        let first = &view[view.find("fn first_page").unwrap()..];
        assert!(first[..first.find("\n    }\n").unwrap()].contains("self.tabs(cx)"), "the start page draws no tabs");
    }

    /// Gate blocker 3. A text file with a title line, a row of units and decimal commas: the window reads it right, and a
    /// question or an export over it sees that table, not the file read again by the first line.
    #[gpui::test]
    fn a_question_over_a_text_file_sees_the_table_of_the_window(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-sql-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("instrument.csv");
        std::fs::write(&file, "Instrument export\ntime;force\ns;N\n0;1,5\n1;2,5\n2;3,5\n").unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![file.clone()], window, cx));
        cx.run_until_parked();
        let (question, force) = s.read_with(cx, |s, _| (s.tables[0].question.clone(), s.tables[0].sheet.columns[1].numbers().map(<[f64]>::to_vec)));
        assert_eq!(force.as_deref(), Some(&[1.5, 2.5, 3.5][..]), "the window reads it right");
        let lake = s.update(cx, |s, _| s.sql.lake()).unwrap();
        let a = lake.ask(&format!("{question} order by force"), 10).unwrap();
        assert_eq!(a.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["time", "force"]);
        assert_eq!(a.columns[1].cells, quarter_query::Cells::Numbers(vec![1.5, 2.5, 3.5]), "the question reads what the window shows");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
