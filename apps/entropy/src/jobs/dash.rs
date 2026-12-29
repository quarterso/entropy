//! A dashboard out of a small text file: numbers, tables and charts, each the answer to a question over files. `dashboard` writes it as one
//! page that others open from a shared folder and that is written again as the files change (job 46). `serve` answers a browser, and works
//! every number out again for each look (job 138).
//!
//! ```toml
//! title = "Line 3"
//! refresh = 60                 # seconds
//! files = ["runs.csv"]
//!
//! [[tile]]
//! title = "Yield today"
//! sql = "select 100.0 * sum(ok) / count(*) from runs"
//! show = "number"              # or table, bar, line
//! unit = "%"
//! least = 95
//! ```

use std::path::{Path, PathBuf};
use std::time::Duration;

use quarter_query::{Cells, Lake, db::Named};

use super::figure::{Page, Shape, drawn};
use crate::cli::{fail, flags};
use crate::flow::names;
use crate::sheet::short;

/// A page that was made here begins with this, and only such a page is written over.
pub(super) const MARK: &str = "<!-- made by entropy, and made again when its data change -->";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Dash {
    title: String,
    #[serde(default = "minute")]
    refresh: u64,
    files: Vec<String>,
    tile: Vec<Tile>,
}

fn minute() -> u64 {
    60
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Tile {
    title: String,
    sql: String,
    #[serde(default)]
    show: String,
    #[serde(default)]
    unit: String,
    least: Option<f64>,
    most: Option<f64>,
}

impl Dash {
    fn read(at: &Path) -> Result<Dash, String> {
        let text = quarter_report::read_text(at, 1 << 20).map_err(|e| format!("{}: {e}", at.display()))?;
        let d: Dash = toml::from_str(&text).map_err(|e| format!("{}: {}", at.display(), e.message()))?;
        if d.tile.is_empty() || d.files.is_empty() {
            return Err(format!("{}: a dashboard needs files and at least one [[tile]]", at.display()));
        }
        if !(1..=86_400).contains(&d.refresh) {
            return Err(format!("{}: refresh is from 1 to 86400 seconds", at.display()));
        }
        for t in &d.tile {
            if !matches!(t.show.as_str(), "" | "number" | "table" | "bar" | "line") {
                return Err(format!("the tile {}: show is number, table, bar or line, not \"{}\"", t.title, t.show));
            }
            // nan and inf are TOML, and no value is over a most of inf.
            if [t.least, t.most].into_iter().flatten().any(|x| !x.is_finite()) {
                return Err(format!("the tile {}: least and most are numbers, not nan or inf", t.title));
            }
            if (t.least.is_some() || t.most.is_some()) && !matches!(t.show.as_str(), "" | "number") {
                return Err(format!("the tile {}: least and most go with a number", t.title));
            }
        }
        Ok(d)
    }
}

/// Files that were opened as tables for questions that stand in a file, and what is known of each. The engine reads a cut table
/// without a word, so an answer goes onto a page together with [`Opened::gap`] and is held against a limit only without [`Opened::unjudged`].
pub(super) struct Opened {
    pub(super) lake: Lake,
    files: Vec<One>,
    /// The tables that the engine alone reads, such as those of Parquet, JSON and databases: the file and the name of the table.
    engine: Vec<(String, String)>,
}

/// A file that holds one table.
struct One {
    /// As the file with the questions names it.
    shown: String,
    at: PathBuf,
    table: String,
    /// How it stood before anything of it was read.
    look: Look,
    /// It gave no table at all, and why.
    broken: Option<String>,
    stand: crate::flow::Stand,
    /// It was written to in an earlier look of this run, see [`open_with`].
    moving: bool,
    /// Its bytes, for such a file.
    held: Option<Held>,
}

/// A text table, or a file with a record of JSON on each line, as it was at one moment. A file that a program keeps writing to is never
/// at rest, so the questions are asked of these bytes. A line that is not there to its end is left for the next read.
struct Held {
    bytes: Vec<u8>,
    /// So many of them are whole lines.
    whole: usize,
    /// So many lines these are.
    lines: usize,
    when: String,
    /// It was seen that the file goes on after these bytes.
    grew: std::cell::Cell<bool>,
}

impl Held {
    /// None for a file that is not read line by line, or that has no whole line yet, or where the last line end stands inside of a cell
    /// in quotes.
    fn of(at: &Path) -> Option<Held> {
        let records = crate::flow::json_lines(at);
        if !records && !crate::flow::is_text(at) {
            return None;
        }
        let bytes = quarter_report::read_file(at, crate::LARGEST_FILE).ok()?;
        let when = chrono::Local::now().format("%H:%M:%S").to_string();
        let whole = bytes.iter().rposition(|b| *b == b'\n')? + 1;
        // A record of JSON has no line end inside of it.
        if !records && bytes[..whole].iter().filter(|b| **b == b'"').count() % 2 == 1 {
            return None;
        }
        let lines = bytes[..whole].iter().filter(|b| **b == b'\n').count();
        let h = Held { bytes, whole, lines, when, grew: Default::default() };
        // The rest of a line that is being written comes soon. When it does not come, the file may be cut.
        let began = std::time::Instant::now();
        while h.torn() && !h.grew_in(at) && began.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(h)
    }

    /// The lines that are whole.
    fn table(&self) -> &[u8] {
        &self.bytes[..self.whole]
    }

    /// How many lines these are, in words.
    fn said(&self) -> String {
        if self.lines == 1 { "line".into() } else { format!("{} lines", self.lines) }
    }

    fn torn(&self) -> bool {
        self.whole < self.bytes.len()
    }

    /// Whether the file still begins with these bytes and goes on after them.
    fn grew_in(&self, at: &Path) -> bool {
        if !self.grew.get() {
            let longer = at.metadata().is_ok_and(|m| m.len() > self.bytes.len() as u64);
            self.grew.set(longer && begins_with(at, &self.bytes));
        }
        self.grew.get()
    }

    /// Whether the file is these bytes and no more.
    fn rests_in(&self, at: &Path) -> bool {
        at.metadata().is_ok_and(|m| m.len() == self.bytes.len() as u64) && begins_with(at, &self.bytes)
    }
}

fn begins_with(at: &Path, bytes: &[u8]) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(at) else { return false };
    let mut part = vec![0; 1 << 16];
    bytes.chunks(1 << 16).all(|b| f.read_exact(&mut part[..b.len()]).is_ok() && part[..b.len()] == *b)
}

/// How held bytes stand as a text table. Records of JSON are none: [`Opened::unjudged`] asks the engine about them.
fn text_stand(at: &Path, bytes: &[u8]) -> crate::flow::Stand {
    if crate::flow::json_lines(at) { Default::default() } else { crate::flow::stand_of(at, bytes) }
}

impl One {
    /// Whether what was read is not the file any more, nor its beginning.
    fn moved(&self) -> bool {
        look(&self.at) != self.look && self.held.as_ref().is_none_or(|h| !h.grew.get() && !h.rests_in(&self.at) && !h.grew_in(&self.at))
    }

    /// The lines that were read of a file that goes on after them.
    fn first_lines(&self) -> Option<&Held> {
        self.held.as_ref().filter(|h| h.grew_in(&self.at))
    }

    fn gap(&self) -> Option<String> {
        self.stand.gap.clone().or_else(|| self.broken.clone()).or_else(|| {
            if self.moved() {
                return Some(format!("{} was written to while it was read, so this may be the answer over a part of it. It is asked again at the next read", self.shown));
            }
            // In the same words as for a file that was not held.
            let h = self.held.as_ref().filter(|h| h.torn() && self.first_lines().is_none())?;
            Some(text_stand(&self.at, &h.bytes).gap.unwrap_or_else(|| crate::flow::may_be_cut(&self.at)).trim_end_matches('.').to_string())
        })
    }
}

impl Opened {
    /// The files whose tables a question names.
    fn of(&self, sql: &str) -> Vec<&One> {
        self.files.iter().filter(|f| names(sql, &f.table)).collect()
    }

    /// Why the answer to this question may be over less than the whole of its files: a file that ends inside its last number, lines
    /// that were not read, a file that gave no table, or one that was written to since it was opened. Ask it after the question.
    pub(super) fn gap(&self, sql: &str) -> Option<String> {
        self.of(sql).into_iter().find_map(One::gap)
    }

    /// What is said beside the answer to this question where a program keeps writing to a file of it. The answer is whole for the
    /// lines that it names, and the next look replaces it, so this is no doubt. In a run that happens once: [`Opened::unfinished`].
    pub(super) fn so_far(&self, sql: &str) -> Vec<String> {
        self.of(sql).into_iter().filter_map(|f| f.first_lines().map(|h| format!("{} is being written to. This is the answer over its first {}, as it stood at {}", f.shown, h.said(), h.when))).collect()
    }

    /// Why the answer to this question is no PASS in a run that happens once: a file of it was still being written, and no later look
    /// replaces the answer. A copy that is still going on looks the same as a logger, also where it rests for a moment, so it counts
    /// that the file was written to since the run began. A value beyond a limit is beyond it all the same.
    pub(super) fn unfinished(&self, sql: &str) -> Vec<String> {
        self.of(sql).into_iter().filter(|f| f.moving).map(|f| {
            let so_far = f.held.as_ref().map_or(String::new(), |h| format!(" This is the answer over its first {}, as it stood at {}.", h.said(), h.when));
            format!("{} was still being written when it was read, so more may follow.{so_far} Ask again when the file is at rest", f.shown)
        }).collect()
    }

    /// The same for the list of files at the end of a page, with the sum of the lines that were read.
    pub(super) fn source(&self, file: &str) -> Option<String> {
        let f = self.files.iter().find(|f| f.shown == file)?;
        f.first_lines().map(|h| format!("being written to, read at {} up to the end of line {}, SHA-256 of these lines {}", h.when, h.lines, quarter_report::sha256(h.table())))
    }

    /// Why the answer to this question is not held against a limit though its files are whole: Entropy changed the table, or a column
    /// has rows in different units. A question that names the column of units too takes care of them itself.
    pub(super) fn unjudged(&self, sql: &str) -> Option<String> {
        let text = self.of(sql).into_iter().find_map(|f| f.stand.unjudged(sql).map(|why| format!("{}: {why}", f.shown)));
        text.or_else(|| self.engine.iter().find_map(|(shown, t)| crate::flow::unjudged_in(&self.lake, t, sql).map(|why| format!("{shown}: {why}"))))
    }

    /// The files that gave no table: the name that it would have, and why.
    pub(super) fn broken(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files.iter().filter_map(|f| Some((f.table.as_str(), f.broken.as_deref()?)))
    }

    /// The files that were written to since they were opened, so that the answers may not be over what stood in them.
    pub(super) fn moved(&self) -> Vec<PathBuf> {
        self.files.iter().filter(|f| f.moved()).map(|f| f.at.clone()).collect()
    }

    /// Asks a question. Where the engine cannot answer because a file is not whole, that is the reason.
    pub(super) fn ask(&self, sql: &str, most: usize) -> Result<quarter_query::Answer, String> {
        self.lake.ask(sql, most).map_err(|e| self.gap(sql).unwrap_or(e))
    }
}

/// Opens files as tables for questions that stand in a file: they only read. A file that is just being written may give no table yet:
/// the others are asked all the same, and [`Opened::gap`] says it for the questions over this one.
pub(super) fn open(dir: &Path, files: &[String]) -> Result<Opened, String> {
    open_with(dir, files, &[])
}

/// [`open`], where the text tables and the files of JSON lines in `hold` are read once, up to their last line end, and every question is
/// asked of these lines. They are the files that a program wrote to while they were read, see [`Opened::moved`]: with each question they would be another table.
pub(super) fn open_with(dir: &Path, files: &[String], hold: &[PathBuf]) -> Result<Opened, String> {
    let lake = Lake::new()?.only_reads();
    let (mut all, mut engine) = (vec![], vec![]);
    for f in files {
        let server = quarter_query::db::is_server(f);
        // These words go onto a page that others read.
        let shown = if server { quarter_query::db::without_password(f) } else { f.clone() };
        let at = crate::flow::named_in(dir, f, super::trust()).map_err(|e| format!("{shown}: {e}"))?;
        // A pipe or a device would be read without an end.
        if !server && at.metadata().is_ok_and(|m| !m.is_file() && !m.is_dir()) {
            return Err(format!("{shown}: it is no plain file, so it is not read"));
        }
        let read = || crate::flow::open_as_read(&lake, &at, Named::ByFile).map_err(|e| format!("{shown}: {e}"));
        // A database and a folder keep themselves whole, and hold tables with names of their own.
        if server || !at.is_file() || quarter_query::db::is_sqlite(&at) {
            engine.extend(read()?.into_iter().map(|t| (shown.clone(), t.name)));
            continue;
        }
        // Before the file is read, so that whatever is written to it from now on is seen.
        let look = look(&at);
        let base = quarter_query::name_for(&at);
        // The name that the engine gives: one that is free.
        let table = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") }).find(|n| lake.table(n).is_err()).unwrap_or_default();
        let moving = hold.contains(&at);
        let held = if moving { Held::of(&at) } else { None };
        let (mut stand, made) = match &held {
            Some(h) => (text_stand(&at, h.table()), crate::flow::open_held(&lake, &at, h.table()).map_err(|e| format!("{shown}: {e}"))),
            None => (crate::flow::stand(&at), read()),
        };
        let broken = made.as_ref().err().cloned();
        engine.extend(made.into_iter().flatten().map(|t| (shown.clone(), t.name)));
        stand.gap = stand.gap.map(|g| g.trim_end_matches('.').to_string());
        if broken.is_some() {
            lake.remove(&table);
        }
        all.push(One { shown, at, table, look, broken, stand, moving, held });
    }
    Ok(Opened { lake, files: all, engine })
}

pub(super) fn text_of(c: &Cells, row: usize) -> String {
    match c {
        Cells::Numbers(v) => if v[row].is_finite() { short(v[row]) } else { String::new() },
        Cells::Words(v) => v[row].clone(),
    }
}

/// Bars, or a line, of the second column of an answer over the first, as SVG.
pub(super) fn chart(a: &quarter_query::Answer, line: bool) -> Result<String, String> {
    const MOST: usize = 2000;
    let [x, y] = a.columns.as_slice() else { return Err("a chart needs an answer of two columns".into()) };
    let Cells::Numbers(v) = &y.cells else { return Err(format!("{} holds no numbers to draw", y.name)) };
    if a.rows == 0 {
        return Err("the answer has no rows".into());
    }
    if a.more || a.rows > MOST || !line && a.rows > 60 {
        return Err(format!("the answer has too many rows for a chart (the most is {})", if line { MOST } else { 60 }));
    }
    if let Some(i) = v.iter().position(|v| !v.is_finite()) {
        return Err(format!("row {} of the answer has no number", i + 1));
    }
    let (w, h, l, t, r, b) = (330., 170., 48., 10., 322., 140.);
    // Bars stand on 0: a cut axis would make a small difference look large.
    let (low, high) = v.iter().fold(if line { (f64::INFINITY, f64::NEG_INFINITY) } else { (0., 0.) }, |(a, b), x| (f64::min(a, *x), f64::max(b, *x)));
    let (low, high) = if high > low { (low, high) } else { (low - 0.5, high + 0.5) };
    let py = |v: f64| b - (v - low) / (high - low) * (b - t);
    let ink = (0, 114, 178);
    let words = |x: f64, y: f64, at: f64, words: String| Shape::Text { x, y, at, size: 8., up: false, words };
    let mut shapes = vec![words(l - 4., t + 6., 1., short(high)), words(l - 4., b, 1., short(low))];
    let n = a.rows as f64;
    if line {
        let at: Vec<f64> = match &x.cells {
            Cells::Numbers(x) if x.iter().all(|x| x.is_finite()) => {
                let (from, to) = x.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
                x.iter().map(|x| if to > from { l + (x - from) / (to - from) * (r - l) } else { (l + r) / 2. }).collect()
            }
            _ => (0..a.rows).map(|i| if n > 1. { l + i as f64 / (n - 1.) * (r - l) } else { (l + r) / 2. }).collect(),
        };
        shapes.push(Shape::Line { points: at.iter().zip(v).map(|(x, v)| (*x, py(*v))).collect(), wide: 1.2, ink, dash: false });
        if a.rows <= 60 {
            shapes.extend(at.iter().zip(v).map(|(x, v)| Shape::Dot { x: *x, y: py(*v), r: 1.8, ink, full: true }));
        }
    } else {
        let step = (r - l) / n;
        for (i, v) in v.iter().enumerate() {
            let (top, foot) = (py(v.max(0.)), py(v.min(0.)));
            shapes.push(Shape::Box { x: l + step * (i as f64 + 0.15), y: top, w: step * 0.7, h: foot - top, ink });
            if a.rows <= 8 {
                shapes.push(words(l + step * (i as f64 + 0.5), b + 11., 0.5, text_of(&x.cells, i).chars().take(12).collect()));
            }
        }
    }
    shapes.push(Shape::Line { points: vec![(l, t), (l, b), (r, b)], wide: 0.6, ink: (0, 0, 0), dash: false });
    if line || a.rows > 8 {
        shapes.push(words(l, b + 11., 0., text_of(&x.cells, 0)));
        shapes.push(words(r, b + 11., 1., text_of(&x.cells, a.rows - 1)));
    }
    shapes.push(words((l + r) / 2., b + 24., 0.5, format!("{} over {}", y.name, x.name)));
    Ok(drawn(&Page { w, h, shapes }))
}

pub(super) fn html_table(a: &quarter_query::Answer) -> String {
    let e = super::esc;
    let class = |c: &quarter_query::Column| if matches!(c.cells, Cells::Numbers(_)) { " class=\"n\"" } else { "" };
    let head: String = a.columns.iter().map(|c| format!("<th{}>{}</th>", class(c), e(&c.name))).collect();
    let rows: String = (0..a.rows).map(|r| format!("<tr>{}</tr>\n", a.columns.iter().map(|c| format!("<td{}>{}</td>", class(c), e(&text_of(&c.cells, r)))).collect::<String>())).collect();
    format!("<table><tr>{head}</tr>\n{rows}</table>{}", if a.more { "<p class=\"open\">Only the first rows are shown.</p>" } else { "" })
}

/// One tile. The second says whether everything in it could be worked out and is inside of its limits. `once`: no later look replaces it.
fn tile(o: &Opened, t: &Tile, once: bool) -> (String, bool) {
    let made = || -> Result<(String, &'static str, bool), String> {
        let a = o.ask(&t.sql, if matches!(t.show.as_str(), "bar" | "line") { 2000 } else { 50 })?;
        // In a changed table, or over two units, a FAIL says as little as a PASS. Asked before the gap, which sees a file that was
        // replaced meanwhile.
        let limited = t.least.is_some() || t.most.is_some();
        let unjudged = if limited { o.unjudged(&t.sql) } else { None };
        // What the engine doubts, and that a file is not whole, is said on the tile, and such a number is not held against a limit.
        let gap = o.gap(&t.sql);
        let doubt = a.notes.iter().chain(&gap).map(|n| format!("<p class=\"open\">{}.</p>", super::esc(n))).collect::<String>();
        // How a table was read stands beside the answer, and is no doubt.
        let read: String = a.remarks.iter().map(|n| format!("<p class=\"q\">{}.</p>", super::esc(n))).collect();
        // With a gap it is Not checked already.
        let unfinished = if once && gap.is_none() { o.unfinished(&t.sql) } else { vec![] };
        let (so_far, kind) = if once { (unfinished.clone(), "open") } else { (o.so_far(&t.sql), "q") };
        let so_far: String = so_far.iter().map(|n| format!("<p class=\"{kind}\">{}.</p>", super::esc(n))).collect();
        let (html, class, fine) = match t.show.as_str() {
            "table" => (html_table(&a) + &doubt, "", doubt.is_empty()),
            "bar" | "line" => (chart(&a, t.show == "line")? + &doubt, "", doubt.is_empty()),
            _ => {
                if a.columns.len() != 1 || a.rows != 1 || a.more {
                    return Err("a number needs an answer of one row and one column".into());
                }
                let unit = if t.unit.is_empty() { String::new() } else { format!(" {}", t.unit) };
                let words = text_of(&a.columns[0].cells, 0);
                // A FAIL stands, and a PASS is not given over cells that nobody filled in.
                let holes = if limited { crate::blanks::blanks(&o.lake, &t.sql) } else { vec![] };
                let limits = match (t.least, t.most) { (Some(a), Some(b)) => format!("{} to {}", short(a), short(b)), (Some(a), None) => format!("at least {}", short(a)), (None, Some(b)) => format!("at most {}", short(b)), _ => String::new() };
                let (class, word) = match &a.columns[0].cells {
                    _ if limits.is_empty() => ("", ""),
                    Cells::Numbers(v) if v[0].is_finite() && doubt.is_empty() && unjudged.is_none() => if t.least.is_none_or(|l| v[0] >= l) && t.most.is_none_or(|m| v[0] <= m) { if holes.is_empty() && unfinished.is_empty() { ("good", "PASS") } else { ("open", "Not checked") } } else { ("bad", "FAIL") },
                    _ => ("open", "Not checked"),
                };
                let doubt = doubt + &unjudged.iter().chain(&holes).map(|n| format!("<p class=\"open\">{}.</p>", super::esc(n))).collect::<String>();
                let shown = if words.is_empty() { "no value".to_string() } else { format!("{}{}", super::esc(&words), super::esc(&unit)) };
                (format!("<p class=\"big\">{shown}</p>{}{doubt}", if limits.is_empty() { String::new() } else { format!("<p class=\"{class}\">{word}, {}{}</p>", super::esc(&limits), super::esc(&unit)) }), class, !matches!(class, "bad" | "open") && !words.is_empty() && doubt.is_empty())
            }
        };
        Ok((html + &so_far + &read, class, fine && unfinished.is_empty()))
    };
    let (body, class, fine) = made().unwrap_or_else(|e| (format!("<p class=\"open\">Not checked: {}.</p>", super::esc(&e)), "open", false));
    (format!("<section class=\"{class}\"><h2>{}</h2>{body}</section>\n", super::esc(&t.title)), fine)
}

pub(super) const LOOK: &str = "body{font:15px/1.45 system-ui,sans-serif;margin:24px;color:#1b1f24;background:#fff}h1{font-size:24px;margin:0 0 4px}h2{font-size:15px;margin:0 0 8px}main{display:flex;flex-wrap:wrap;gap:16px;margin:16px 0}section{background:#f5f6f8;border-radius:10px;padding:14px 16px;min-width:200px}.big{font-size:34px;margin:4px 0}.good{color:#11663c}.bad{color:#a3231b}.open{color:#7a5200}section.good,section.bad,section.open{color:inherit}section.bad{background:#fbeae8}section.open{background:#fdf4e0}table{border-collapse:collapse}td,th{padding:3px 10px 3px 0;text-align:left;border-bottom:1px solid #e3e5e8}.n{text-align:right}footer,.q{color:#5b626b;font-size:13px}svg{max-width:100%;height:auto}";

/// The whole page, and whether every tile is fine. `once`: this page is not made again when a file changes.
fn page(d: &Dash, dir: &Path, once: bool) -> (String, bool) {
    let now = chrono::Local::now();
    let not_checked = |why: &str| format!("<section class=\"open\"><h2>Not checked</h2><p>{}.</p></section>\n", super::esc(why));
    let (mut left, mut hold) = (3, Vec::<PathBuf>::new());
    let (fine, body, read) = loop {
        left -= 1;
        let o = match open_with(dir, &d.files, &hold) {
            Ok(o) => o,
            Err(e) => break (false, not_checked(&e), None),
        };
        let (mut fine, mut body) = (true, String::new());
        for t in &d.tile {
            let (html, ok) = tile(&o, t, once);
            body += &html;
            fine &= ok;
        }
        // A file that gave no table and that no tile asks for is said too.
        for (_, why) in o.broken().filter(|b| !d.tile.iter().any(|t| names(&t.sql, b.0))) {
            body += &not_checked(why);
            fine = false;
        }
        // A program may have added a line meanwhile. Such a file is held for the next look.
        let moved = o.moved();
        // One that moves for the first time in the last look has given a plain answer, so it is held too.
        if moved.is_empty() || left <= 0 && moved.iter().all(|m| hold.contains(m)) {
            break (fine, body, Some(o));
        }
        hold.extend(moved);
    };
    let sources: Vec<String> = d.files.iter().map(|f| {
        if quarter_query::db::is_server(f) {
            return super::esc(&quarter_query::db::without_password(f));
        }
        if let Some(s) = read.as_ref().and_then(|o| o.source(f)) {
            return format!("{} ({s})", super::esc(f));
        }
        let at = beside(dir, f);
        let when = at.metadata().and_then(|m| m.modified()).map_or("not there".to_string(), |t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M:%S").to_string());
        format!("{} (changed {when}, SHA-256 {})", super::esc(f), super::sum_of(&at).unwrap_or_else(|_| "not read".into()))
    }).collect();
    // A page that nobody writes any more looks like a good one. The browser counts how old it is, and says so.
    let old = format!("<p id=\"old\" class=\"open\" hidden></p><script>setInterval(function(){{var s=Math.round(Date.now()/1000-{});if(s>{}){{var o=document.getElementById('old');o.hidden=false;o.textContent='These numbers are '+Math.round(s/60)+' minutes old. The program that writes this page may have stopped.'}}}},1000)</script>", now.timestamp(), d.refresh * 3 + 30);
    (format!("<!DOCTYPE html>\n{MARK}\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta http-equiv=\"refresh\" content=\"{}\"><title>{2}</title><style>{LOOK}</style></head><body><h1>{2}</h1><p class=\"q\">Worked out {1}</p>{old}\n<main>\n{body}</main>\n<footer>From {3}. Entropy {4}.</footer></body></html>\n", d.refresh, now.format("%Y-%m-%d %H:%M:%S"), super::esc(&d.title), sources.join(", "), env!("CARGO_PKG_VERSION")), fine)
}

/// Writes a page over one that was made here, or into a new file. Any other file is left alone.
pub(super) fn replace(to: &Path, text: &str) -> Result<(), String> {
    if to.symlink_metadata().is_err() {
        return crate::lists_out::write_new(to, text.as_bytes());
    }
    let head = quarter_report::read_text(to, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    if !head.lines().take(3).any(|l| l == MARK) {
        return Err("the file is there and was not made by this command, so it is not written over. Give another name".into());
    }
    quarter_link::whole(to, text).map_err(|e| e.to_string())
}

/// A file that the dashboard names, or the dashboard itself by its whole path, which may lie in a shared folder.
pub(super) fn beside(dir: &Path, f: &str) -> PathBuf {
    if Path::new(f).starts_with(dir) { f.into() } else if super::trust() { dir.join(f) } else { quarter_engine::reach::beside(dir, f) }
}

/// How files stood before they were read, to see later whether one of them changed.
pub(super) struct Seen {
    dir: PathBuf,
    files: Vec<String>,
    looks: Vec<Look>,
    /// What stood in them, while one of them was only just written: see [`Seen::changed`].
    sums: Option<Vec<Option<String>>>,
}

/// When a file was last changed, and how long it is.
type Look = Option<(std::time::SystemTime, u64)>;

fn look(at: &Path) -> Look {
    at.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

impl Seen {
    /// Call it before the files are read: a change while they are read, or worked on, is then seen as one.
    pub(super) fn before(dir: &Path, files: &[String]) -> Seen {
        let mut s = Seen { dir: dir.into(), files: files.to_vec(), looks: vec![], sums: None };
        s.looks = s.look();
        s.sums = s.young().then(|| s.read());
        s
    }

    fn look(&self) -> Vec<Look> {
        self.files.iter().map(|f| look(&beside(&self.dir, f))).collect()
    }

    fn read(&self) -> Vec<Option<String>> {
        self.files.iter().map(|f| super::sum_of(&beside(&self.dir, f)).ok()).collect()
    }

    /// Whether one was written less than three seconds ago, or after now by the clock of another computer.
    fn young(&self) -> bool {
        self.looks.iter().flatten().any(|l| l.0.elapsed().map_or(true, |d| d.as_secs() < 3))
    }

    /// A file can change twice in one step of a coarse clock, two seconds on a USB stick, and look the same with the same length.
    /// So one that was only just written is held against what stood in it, once it has rested.
    pub(super) fn changed(&mut self) -> bool {
        if self.look() != self.looks {
            return true;
        }
        !self.young() && self.sums.take().is_some_and(|was| was != self.read())
    }
}

pub(super) fn dashboard(args: &[String]) -> i32 {
    const U: &str = "usage: entropy dashboard DASH.toml --to PAGE.html [--watch] [--trust]";
    let watch = args.iter().any(|a| a == "--watch");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--watch").cloned().collect();
    let (set, plain) = flags(&rest, &["--to"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let dir = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut d = Dash::read(&at).unwrap_or_else(|e| fail(&e));
    let mut last = None;
    let own = [at.to_string_lossy().into_owned()];
    loop {
        // Noted before the files are read, so that a change while the page is made makes it again.
        let mut form = Seen::before(&dir, &own);
        // A dashboard that is just being edited keeps its last good form, and says so.
        match Dash::read(&at) {
            Ok(n) => d = n,
            Err(e) => eprintln!("entropy: {e}. The page keeps its last form."),
        }
        let mut data = Seen::before(&dir, &d.files);
        let (text, fine) = page(&d, &dir, !watch);
        match replace(Path::new(to), &text) {
            Ok(()) => println!("{} written {}{}", to, chrono::Local::now().format("%H:%M:%S"), if fine { "" } else { ". A tile is outside of its limits or not checked" }),
            Err(e) if last.is_none() => fail(&format!("{to}: {e}")),
            // A shared folder that is away for a moment comes back.
            Err(e) => eprintln!("entropy: {to}: {e}"),
        }
        if !watch {
            return if fine { 0 } else { 5 };
        }
        // Again when a file changed, and at the latest after the time of the dashboard, so that the page does not grow old.
        last = Some(());
        let began = std::time::Instant::now();
        while !form.changed() && !data.changed() && began.elapsed().as_secs() < d.refresh {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// A word that nobody guesses, out of the chance that the system gives each program.
fn key() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2).map(|i| { let mut h = std::collections::hash_map::RandomState::new().build_hasher(); h.write_u64(i); format!("{:016x}", h.finish()) }).collect()
}

/// The address of this computer for others in its network. Nothing is sent: a connection of this kind only picks the way.
fn own_address() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

fn answer(mut s: &std::net::TcpStream, key: &str, at: &Path, dir: &Path) -> std::io::Result<()> {
    use std::io::{Read, Write};
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(20)))?;
    let (mut head, mut part) = (vec![], [0u8; 1024]);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut part)?;
        if n == 0 || head.len() > 16_384 {
            return Ok(());
        }
        head.extend_from_slice(&part[..n]);
    }
    let first = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
    let mut words = first.split(' ');
    let (how, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let (status, body) = if how != "GET" {
        ("405 Method Not Allowed", "This page is only for reading.".to_string())
    } else if path.trim_end_matches('/') != format!("/{key}") {
        ("404 Not Found", "There is nothing here. The address needs its key.".to_string())
    } else {
        match Dash::read(at) {
            Ok(d) => ("200 OK", page(&d, dir, false).0),
            Err(e) => ("500 Internal Server Error", format!("Not checked: {}", super::esc(&e))),
        }
    };
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}", body.len())?;
    s.flush()
}

pub(super) fn serve(args: &[String]) -> i32 {
    const U: &str = "usage: entropy serve DASH.toml [--lan] [--port N] [--trust]";
    /// Looks that are answered at one time.
    const MOST: usize = 8;
    let lan = args.iter().any(|a| a == "--lan");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--lan").cloned().collect();
    let (set, plain) = flags(&rest, &["--port"]);
    let [file] = plain.as_slice() else { fail(U) };
    let port = super::whole(&set, "--port").map_or(0, |p| u16::try_from(p).unwrap_or_else(|_| fail("--port is from 0 to 65535")));
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let dir = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    Dash::read(&at).unwrap_or_else(|e| fail(&e));
    let l = std::net::TcpListener::bind((if lan { "0.0.0.0" } else { "127.0.0.1" }, port)).unwrap_or_else(|e| fail(&format!("port {port}: {e}")));
    let port = l.local_addr().map_or(port, |a| a.port());
    let host = if lan { own_address().unwrap_or_else(|| fail("this computer has no address in a network")).to_string() } else { "127.0.0.1".into() };
    let key = key();
    println!("Open http://{host}:{port}/{key}/\n{} Every look works the numbers out again. It ends with Ctrl+C.", if lan { "Whoever has this address and is in the same network can read the dashboard, over a line that is not encrypted, and cannot change anything." } else { "Only this computer can open it. With --lan, colleagues in the same network can." });
    {
        use std::io::Write;
        let _ = std::io::stdout().flush();
    }
    let busy = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for s in l.incoming() {
        let Ok(s) = s else { continue };
        use std::sync::atomic::Ordering::SeqCst;
        if busy.fetch_add(1, SeqCst) >= MOST {
            busy.fetch_sub(1, SeqCst);
            continue;
        }
        let (busy, key, at, dir) = (busy.clone(), key.clone(), at.clone(), dir.clone());
        std::thread::spawn(move || {
            // One look that goes wrong ends alone, and gives its place back.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&s, &key, &at, &dir)));
            busy.fetch_sub(1, SeqCst);
        });
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile over a file that was held with `before` in it, and into which `after` was written while the questions were asked. The next
    /// look replaces it.
    fn look_at(name: &str, before: &str, after: &dyn Fn(&Path)) -> (String, bool) {
        looked(name, before, after, false)
    }

    fn looked(name: &str, before: &str, after: &dyn Fn(&Path), once: bool) -> (String, bool) {
        looked_in("runs.csv", name, before, after, once)
    }

    fn looked_in(file: &str, name: &str, before: &str, after: &dyn Fn(&Path), once: bool) -> (String, bool) {
        let d = std::env::temp_dir().join(format!("entropy-dash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(file), before).unwrap();
        let dash: Dash = toml::from_str(&format!("title = \"T\"\nfiles = [\"{file}\"]\n[[tile]]\ntitle = \"Most\"\nsql = \"select max(amps) from runs\"\nmost = 40\n")).unwrap();
        let at = open(&d, &dash.files).unwrap().files[0].at.clone();
        let o = open_with(&d, &dash.files, &[at]).unwrap();
        after(&d.join(file));
        let (html, fine) = tile(&o, &dash.tile[0], once);
        std::fs::remove_dir_all(&d).unwrap();
        (html, fine)
    }

    fn append(at: &Path, text: &str) {
        use std::io::Write;
        std::fs::File::options().append(true).open(at).unwrap().write_all(text.as_bytes()).unwrap();
    }

    /// The engine reads a file again for each question. What a logger adds between two of them is no part of either answer.
    #[test]
    fn a_file_that_grows_is_judged_over_its_whole_lines() {
        let (html, fine) = look_at("grows", "id,amps\n1,12\n2,5\n", &|f| append(f, "3,55\n4,"));
        assert!(fine && html.contains("PASS, at most 40") && html.contains("runs.csv is being written to. This is the answer over its first 3 lines"), "{html}");
        // 55 is beyond the limit whatever follows. The last line was half there: 1 of 17.
        let (html, fine) = look_at("beyond", "id,amps\n1,55\n2,1", &|f| append(f, "7\n"));
        assert!(!fine && html.contains("FAIL, at most 40") && html.contains("its first 2 lines"), "{html}");
        // And 5 of 500 is in no answer.
        let (html, fine) = look_at("half", "id,amps\n1,12\n2,5", &|f| append(f, "00\n"));
        assert!(fine && html.contains(">12<") && html.contains("PASS, at most 40") && html.contains("its first 2 lines"), "{html}");
    }

    /// A logger of JSON lines is held as one of a text table is. Before, each look saw the file move and no tile over it had an answer.
    #[test]
    fn json_lines_that_grow_are_judged_over_their_whole_lines() {
        for file in ["runs.jsonl", "runs.ndjson"] {
            let so_far = format!("{file} is being written to. This is the answer over its first 2 lines");
            let good = "{\"amps\":12}\n{\"amps\":5}\n";
            let more: &dyn Fn(&Path) = &|f| append(f, "{\"amps\":55}\n{\"am");
            let (html, fine) = looked_in(file, "json-grows", good, more, false);
            assert!(fine && html.contains("PASS, at most 40") && html.contains(&so_far), "{html}");
            // Nobody looks again.
            let (html, fine) = looked_in(file, "json-once", good, more, true);
            assert!(!fine && html.contains(">12<") && html.contains("Not checked, at most 40") && !html.contains("PASS") && html.contains(&format!("{file} was still being written when it was read")), "{html}");
            // 55 is beyond the limit whatever follows, also with an odd number of quotes before it, and with half a record behind it.
            for once in [false, true] {
                let (html, fine) = looked_in(file, "json-beyond", "{\"part\":\"5\\\" bolt\",\"amps\":55}\n{\"part\":\"b\",\"amps\":2}\n{\"part\":\"c\",\"amps\":1", &|f| append(f, "7}\n"), once);
                assert!(!fine && html.contains("FAIL, at most 40") && html.contains("its first 2 lines"), "{html}");
            }
            // The logger writes the unit beside each value: 3 mA is 3000 uA.
            let (html, fine) = looked_in(file, "json-units", "{\"amps\":9,\"amps_unit\":\"uA\"}\n{\"amps\":3,\"amps_unit\":\"mA\"}\n", &|f| append(f, "{\"amps\":9,\"amps_unit\":\"uA\"}\n"), false);
            assert!(!fine && html.contains("Not checked, at most 40") && html.contains("amps is not in one unit") && !html.contains("PASS"), "{html}");
        }
    }

    /// At rest it has the ordinary answer. One that ends inside a record, or that became another file, is not checked.
    #[test]
    fn json_lines_that_do_not_grow_are_whole_or_not_checked() {
        let good = "{\"amps\":12}\n{\"amps\":5}\n";
        let (html, fine) = looked_in("runs.jsonl", "json-whole", good, &|_| (), false);
        assert!(fine && html.contains("PASS, at most 40") && !html.contains("being written to"), "{html}");
        let (html, fine) = looked_in("runs.jsonl", "json-cut", "{\"amps\":12}\n{\"amps\":5", &|_| (), false);
        assert!(!fine && html.contains("Not checked, at most 40") && html.contains("ends without a line end"), "{html}");
        let (html, fine) = looked_in("runs.jsonl", "json-other", good, &|f| std::fs::write(f, "{\"amps\":55}\n{\"amps\":5}\n{\"amps\":7}\n").unwrap(), false);
        assert!(!fine && html.contains("Not checked, at most 40") && html.contains("was written to while it was read"), "{html}");
    }

    /// The copy of a finished table of 5000 rows with 55 in row 4000: it was read near row 2000, and nobody looks again.
    #[test]
    fn a_copy_that_is_still_going_on_gives_no_pass_in_a_run_that_happens_once() {
        let rows = |r: std::ops::RangeInclusive<usize>| r.map(|i| format!("{i},{}\n", if i == 4000 { 55 } else { 12 })).collect::<String>();
        let first = format!("id,amps\n{}", rows(1..=2000));
        // It goes on, or rests for a moment.
        for more in [rows(2001..=5000), String::new()] {
            let (html, fine) = looked("copy", &first, &|f| append(f, &more), true);
            assert!(!fine && html.contains(">12<") && html.contains("Not checked, at most 40") && !html.contains("PASS"), "{html}");
            assert!(html.contains("runs.csv was still being written when it was read, so more may follow. This is the answer over its first 2001 lines"), "{html}");
        }
        // With 55 in the lines that are there, it is beyond the limit whatever follows.
        let (html, fine) = looked("copy-beyond", &format!("id,amps\n{}", rows(3990..=4010)), &|f| append(f, &rows(4011..=5000)), true);
        assert!(!fine && html.contains("FAIL, at most 40") && html.contains("its first 22 lines"), "{html}");
    }

    /// A file at rest has the ordinary answer over the whole of it, in a run that happens once and in one that goes on.
    #[test]
    fn a_page_over_a_file_at_rest_has_its_answer() {
        let d = std::env::temp_dir().join(format!("entropy-dash-rest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let dash: Dash = toml::from_str("title = \"T\"\nfiles = [\"runs.csv\"]\n[[tile]]\ntitle = \"Most\"\nsql = \"select max(amps) from runs\"\nmost = 40\n").unwrap();
        for (text, word) in [("id,amps\n1,12\n2,5\n", "PASS"), ("id,amps\n1,12\n2,55\n", "FAIL")] {
            std::fs::write(d.join("runs.csv"), text).unwrap();
            for once in [true, false] {
                let (html, fine) = page(&dash, &d, once);
                assert!(fine == (word == "PASS") && html.contains(&format!("{word}, at most 40")) && !html.contains("being written"), "{once}: {html}");
            }
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_that_does_not_grow_and_ends_inside_a_line_is_not_checked() {
        for text in ["id,amps\n1,12\n2,5", "id,amps\n1,55\n2,5"] {
            let (html, fine) = look_at("rests", text, &|_| ());
            assert!(!fine && html.contains("Not checked, at most 40") && html.contains("no line end") && !html.contains("being written to"), "{html}");
        }
        let (html, fine) = look_at("whole", "id,amps\n1,12\n2,5\n", &|_| ());
        assert!(fine && html.contains("PASS, at most 40") && !html.contains("being written to"), "{html}");
    }

    /// Another table was put in its place: the answer is over neither.
    #[test]
    fn a_file_that_became_another_one_is_not_checked() {
        for text in ["id,amps\n1,55\n2,5\n3,7\n", "id,amps\n1,12\n", ""] {
            let (html, fine) = look_at("other", "id,amps\n1,12\n2,5\n", &|f| std::fs::write(f, text).unwrap());
            assert!(!fine && html.contains("Not checked, at most 40") && html.contains("was written to while it was read"), "{html}");
        }
    }
}
