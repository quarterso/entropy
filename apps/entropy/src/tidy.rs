//! Tidying a table (jobs 17, 18, 19, 25, 30, 31, 40, 81, 84): outliers, missing values, duplicate rows, column types,
//! rolling windows, smoothing, a Pareto of causes, a drift or a stuck sensor, and pivots.
//!
//! The file that is read is never changed. A table that comes out is a new file, and it says at its top what was done and
//! how many rows. When rows were left out or values were filled in, the line begins with [`CHANGED`], and the checks that
//! judge a limit (capability, mean, normality, fitcheck, hist with limits) answer Not checked on it: it is not what was
//! measured. Rows are counted from 1 below the header, as everywhere in Entropy.
//!
//! Every definition is a named one: quartiles are type 7 (NumPy, pandas), the standard deviation of a rolling window is
//! the sample one (pandas, n - 1), the z score is scipy.stats.zscore (n), a straight line is scipy.stats.linregress.

use std::collections::HashMap;

use crate::sheet::{self, Reading};

/// A table that had rows left out or values filled in: limits are not judged on it.
pub const CHANGED: &str = "# entropy changed this table:";
/// A table that only got columns, or was reshaped: nothing in it is less than what was measured.
pub const MADE: &str = "# entropy made this table:";

/// A table of text cells, as the file has them.
#[derive(Debug, Clone)]
pub struct Raw {
    pub names: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub delim: char,
    /// Lines that begin with # above the names, as they stand (earlier notes of Entropy).
    pub history: Vec<String>,
    /// The file ends without a line end: its last cell may be cut.
    pub unended: bool,
}

/// A note stays on one line and has none of the signs that cut a line into cells. A comma between two numbers (a list of
/// rows) becomes a slash: rows 2/4/9.
fn plain(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        let list = *c == ',' && i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1) == Some(&' ') && chars.get(i + 2).is_some_and(|n| n.is_ascii_digit());
        out.push(if list { '/' } else if matches!(c, ',' | ';' | '\t' | '|' | '\n' | '\r' | '"') { ' ' } else { *c });
    }
    let out = out.replace("/ ", "/");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a line that begins with # holds the names of the table ("#,Part,Qty", "#id,reading") and is no remark: it has as many
/// cells as the line below it, and the sign stands alone or right before a word, or there are numbers below.
fn names_with_hash(line: &str, tail: &str) -> bool {
    if line.starts_with(CHANGED) || line.starts_with(MADE) {
        return false;
    }
    let Some(next) = tail.lines().find(|l| !l.trim().is_empty()) else { return false };
    let Some(by) = [',', '\t', ';', '|'].into_iter().max_by_key(|c| line.matches(*c).count()).filter(|c| line.contains(*c)) else { return false };
    let first = line.split(by).next().unwrap_or("").trim_end();
    line.matches(by).count() == next.matches(by).count() && (first == "#" || !first[1..].starts_with([' ', '#']) || next.split(by).any(|c| c.trim().parse::<f64>().is_ok()))
}

fn quote(cell: &str, by: char) -> String {
    if cell.contains([by, '"', '\n', '\r']) || cell != cell.trim() {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_string()
    }
}

impl Raw {
    pub fn read(bytes: &[u8]) -> Result<Raw, String> {
        if bytes.is_empty() {
            return Err("the file is empty".into());
        }
        if bytes.contains(&0) {
            return Err("the file is not a text file".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text. Save it as CSV UTF-8 and try again".to_string())?;
        let text = text.trim_start_matches('\u{feff}');
        // Asked before the line ends are changed, as in `Sheet::read`: a \r alone can be the half of one.
        let unended = !quarter_report::ends_its_line(text);
        // Excel for Mac can end its lines with \r alone.
        let lines: std::borrow::Cow<str> = if text.contains('\r') && !text.contains('\n') { text.replace('\r', "\n").into() } else { text.into() };
        let mut rest = &*lines;
        let mut history = vec![];
        while rest.starts_with('#') {
            let (line, tail) = rest.split_once('\n').unwrap_or((rest, ""));
            if names_with_hash(line, tail) {
                break;
            }
            history.push(line.trim_end_matches('\r').to_string());
            rest = tail;
        }
        let head = rest.lines().find(|l| !l.trim().is_empty()).ok_or("the file has no table")?;
        let count = |c: char| head.matches(c).count();
        let delim = [',', '\t', ';', '|'].into_iter().fold((',', 0), |best, c| if count(c) > best.1 { (c, count(c)) } else { best }).0;
        let mut records: Vec<(usize, Vec<String>)> = vec![];
        let first_line = history.len() + 1;
        let (mut field, mut record, mut quoted, mut line, mut began) = (String::new(), Vec::<String>::new(), false, first_line, first_line);
        let mut it = rest.chars().peekable();
        while let Some(c) = it.next() {
            if quoted {
                if c == '"' {
                    if it.peek() == Some(&'"') {
                        it.next();
                        field.push('"');
                    } else {
                        quoted = false;
                    }
                } else {
                    if c == '\n' {
                        line += 1;
                    }
                    field.push(c);
                }
            } else if c == '"' && field.is_empty() {
                quoted = true;
            } else if c == delim {
                record.push(std::mem::take(&mut field));
            } else if c == '\n' {
                record.push(std::mem::take(&mut field));
                records.push((began, std::mem::take(&mut record)));
                line += 1;
                began = line;
            } else if c != '\r' {
                field.push(c);
            }
        }
        if quoted {
            return Err(format!("a quoted cell that begins in line {began} is never closed: the file may be cut there"));
        }
        if !field.is_empty() || !record.is_empty() {
            record.push(field);
            records.push((began, record));
        }
        // Blank lines before the names and after the rows are no rows. Between rows of one column, a blank line is a
        // blank cell.
        let blank = |r: &(usize, Vec<String>)| r.1.len() == 1 && r.1[0].trim().is_empty();
        let start = records.iter().position(|r| !blank(r)).unwrap_or(records.len());
        records.drain(..start);
        while records.last().is_some_and(blank) {
            records.pop();
        }
        if records.first().is_some_and(|r| r.1.len() > 1) {
            records.retain(|r| !blank(r));
        }
        let mut all = records.into_iter();
        let (_, names) = all.next().ok_or("the file has no table")?;
        let names: Vec<String> = names.iter().map(|n| n.trim().to_string()).collect();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for (i, n) in names.iter().enumerate() {
            if let Some(j) = seen.insert(n.as_str(), i) {
                return Err(format!("columns {} and {} have the same name \"{n}\"", j + 1, i + 1));
            }
        }
        let mut rows = vec![];
        for (at, r) in all {
            if r.len() != names.len() {
                return Err(format!("line {at} has {} cells and the names have {}, so the table is broken or cut there and nothing was changed", r.len(), names.len()));
            }
            rows.push(r);
        }
        Ok(Raw { names, rows, delim, history, unended })
    }

    /// The table as text, with a note on top when there is one: `(what was done, whether limits stop being judged)`. A table from
    /// a file that may be cut is never judged.
    pub fn write(&self, note: Option<(&str, bool)>) -> String {
        let mut s = String::new();
        for h in &self.history {
            s += h;
            s.push('\n');
        }
        if let Some((n, blocks)) = note {
            // The new file ends with a line end, so a cut in the file it was read from must be said here or nobody sees it.
            let cut = if self.unended { " The file it was read from ends without a line end, so it may be cut and its last value may be wrong." } else { "" };
            s += &format!("{} {}{cut}\n", if blocks || self.unended { CHANGED } else { MADE }, plain(n));
        }
        let by = self.delim;
        // A line that begins with # is a note to whoever reads the file, so a first cell with that sign goes in quotes.
        let line = |cells: &[String]| cells.iter().enumerate().map(|(i, c)| { let q = quote(c, by); if i == 0 && q.starts_with('#') { format!("\"{q}\"") } else { q } }).collect::<Vec<_>>().join(&by.to_string());
        s += &line(&self.names);
        s.push('\n');
        for r in &self.rows {
            s += &line(r);
            s.push('\n');
        }
        s
    }

    /// A column by its name, in any case. "Speed" finds "Speed (m/s)" when no column has exactly that name and only one has
    /// that name before its unit.
    pub fn col(&self, name: &str) -> Result<usize, String> {
        let want = name.trim();
        let same: Vec<usize> = (0..self.names.len()).filter(|i| self.names[*i].eq_ignore_ascii_case(want)).collect();
        if same.len() > 1 {
            return Err(format!("{} columns are called {want} (names are read in any case), so it is not clear which is meant. Give the columns different names in the file first", same.len()));
        }
        if let Some(i) = same.first() {
            return Ok(*i);
        }
        let by_base: Vec<usize> = (0..self.names.len()).filter(|i| split_unit(&self.names[*i]).0.eq_ignore_ascii_case(want)).collect();
        match by_base.as_slice() {
            [i] => Ok(*i),
            [] => Err(format!("there is no column {name}. The columns are {}", self.names.join(", "))),
            many => Err(format!("{name} could be {}. Write the whole name", many.iter().map(|i| self.names[*i].clone()).collect::<Vec<_>>().join(" or "))),
        }
    }

    pub fn cols(&self, list: &str) -> Result<Vec<usize>, String> {
        list.split(',').map(|n| self.col(n)).collect()
    }

    /// Why nothing that rests on the last row can be trusted: the file may be cut.
    pub fn torn(&self) -> Option<String> {
        self.unended.then(|| format!("the file ends without a line end after row {}, so its last value may be cut. Add the line end if the file is whole", self.rows.len()))
    }
}

/// What one cell is, as a number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cell {
    Missing,
    Number(f64),
    /// "1,250": the sign groups the digits (the first value) or is the decimal sign (the second). The file does not say.
    Unsure(char, f64, f64),
    /// Something that is no number.
    Odd,
}

/// Blank, "NA", "N/A", "n/a", "NULL", "null", "None", "#N/A", "-", "--" and "nan" in any case are missing. These are
/// pandas' defaults (blank, NA, N/A, n/a, NULL, null, None, #N/A, nan, NaN) and the two dashes that instruments write.
pub fn cell(s: &str) -> Cell {
    let t = sheet::clean(s);
    if sheet::nothing(t) {
        return Cell::Missing;
    }
    match sheet::reading(t) {
        Reading::No => Cell::Odd,
        Reading::Plain(v) | Reading::Settled(v, _) => Cell::Number(v),
        Reading::Unsure(sign, g, d) => Cell::Unsure(sign, g, d),
    }
}

/// Which cells of a column are numbers, blank, no number, or cannot be told.
pub struct Nums {
    /// NaN where the cell is blank, no number or unsure.
    pub v: Vec<f64>,
    pub missing: Vec<usize>,
    pub odd: Vec<usize>,
    pub unsure: Vec<usize>,
    /// What [`decimals`] said, where it had to be asked.
    known: Option<[(char, Option<char>); 2]>,
}

impl Nums {
    /// A cell of this column with its own digits, none rounded away: only what groups them is left out, and the decimal sign is
    /// a point. Empty for a cell that is no number here.
    pub(crate) fn written(&self, s: &str) -> String {
        let t = sheet::clean(s);
        if sheet::nothing(t) {
            return String::new();
        }
        match sheet::reading(t) {
            Reading::No => String::new(),
            Reading::Plain(_) => sheet::own_digits(t, '.'),
            Reading::Settled(_, d) => sheet::own_digits(t, d),
            Reading::Unsure(sign, ..) => self.known.and_then(|k| k.iter().find(|k| k.0 == sign).and_then(|k| k.1)).map_or(String::new(), |d| sheet::own_digits(t, d)),
        }
    }

    /// The word for a new cell that has no number because of this cell of the column: its mark, such as NaN or a dash, and null where it
    /// holds something that is no number here. None for a number, an empty cell and n/a. An empty cell passes a check where few of them
    /// are empty, so a reading that went wrong is never written as one.
    pub(crate) fn wrong(&self, s: &str) -> Option<String> {
        marked(s).or_else(|| (!sheet::nothing(sheet::clean(s)) && self.written(s).is_empty()).then(|| "null".to_string()))
    }
}

/// The text of a cell that says that a reading went wrong: null, NaN, NA, None or a dash. None for every other cell, also for an empty one
/// and n/a, which only say that no reading was taken.
pub(crate) fn marked(s: &str) -> Option<String> {
    let t = sheet::clean(s);
    (sheet::mark(t) != 0).then(|| t.to_string())
}

/// How many cells of a column show a comma before their decimals, how many a point, how many are numbers, and how many are given.
fn signs(raw: &Raw, c: usize) -> (usize, usize, usize, usize) {
    let mut n = (0, 0, 0, 0);
    for r in &raw.rows {
        let t = sheet::clean(&r[c]);
        if sheet::nothing(t) {
            continue;
        }
        n.3 += 1;
        match sheet::reading(t) {
            Reading::No => continue,
            Reading::Settled(_, ',') => n.0 += 1,
            Reading::Settled(..) => n.1 += 1,
            _ => {}
        }
        n.2 += 1;
    }
    n
}

/// What a cell of column `c` with a comma, and one with a point, before three digits has as its decimal sign. It is what the
/// reader of the window says (`sheet::decimal`), and what that one would only take from the kind of the file stays open here.
pub(crate) fn decimals(raw: &Raw, c: usize) -> [(char, Option<char>); 2] {
    let own = signs(raw, c);
    // The other columns are only asked where this one is silent. One that is mostly words says nothing: "1,2" may be two pins.
    let file = if (own.0, own.1) != (0, 0) { (0, 0) } else {
        (0..raw.names.len()).filter(|k| *k != c).map(|k| signs(raw, k)).filter(|n| n.2 * 10 >= n.3 * 8).fold((0, 0), |a, n| (a.0 + n.0, a.1 + n.1))
    };
    [',', '.'].map(|sign| (sign, sheet::decimal((own.0, own.1), file, raw.delim as u8, sign).filter(|d| !d.1).map(|d| d.0)))
}

pub fn numbers(raw: &Raw, c: usize) -> Nums {
    // A cell such as "1.045" may be 1045 or 1.045 by itself. The cells of the file that show their own decimal sign decide it.
    let mut n = Nums { v: vec![], missing: vec![], odd: vec![], unsure: vec![], known: None };
    for (i, r) in raw.rows.iter().enumerate() {
        match cell(&r[c]) {
            Cell::Number(v) => n.v.push(v),
            Cell::Missing => { n.missing.push(i); n.v.push(f64::NAN) }
            Cell::Odd => { n.odd.push(i); n.v.push(f64::NAN) }
            Cell::Unsure(sign, g, d) => match n.known.get_or_insert_with(|| decimals(raw, c)).iter().find(|k| k.0 == sign).and_then(|k| k.1) {
                Some(dec) => n.v.push(if sign == dec { d } else { g }),
                None => { n.unsure.push(i); n.v.push(f64::NAN) }
            },
        }
    }
    n
}

pub fn shown(s: &str) -> String {
    let t: String = s.trim().chars().take(24).collect();
    format!("\"{t}\"")
}

pub fn rows_words(rows: &[usize]) -> String {
    let n: Vec<String> = rows.iter().take(10).map(|r| (r + 1).to_string()).collect();
    let more = if rows.len() > 10 { format!(" and {} more", rows.len() - 10) } else { String::new() };
    format!("{} {}{more}", if rows.len() == 1 { "row" } else { "rows" }, n.join(", "))
}

/// Every row of a list, none left out, for a note that has to be read again: runs of three or more are written 5-9.
pub fn rows_full(rows: &[usize]) -> String {
    let mut parts: Vec<String> = vec![];
    let mut i = 0;
    while i < rows.len() {
        let mut j = i;
        while j + 1 < rows.len() && rows[j + 1] == rows[j] + 1 {
            j += 1;
        }
        if j - i >= 2 {
            parts.push(format!("{}-{}", rows[i] + 1, rows[j] + 1));
        } else {
            parts.extend(rows[i..=j].iter().map(|r| (r + 1).to_string()));
        }
        i = j + 1;
    }
    format!("{} {}", if rows.len() == 1 { "row" } else { "rows" }, parts.join(", "))
}

/// The lines that Entropy wrote above a table, as they stand: what was left out, filled in or added. Empty for other files.
pub fn notes_raw(path: &std::path::Path) -> Vec<String> {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    let mut head = vec![];
    let _ = f.take(NOTES as u64).read_to_end(&mut head);
    notes_in(&head)
}

/// So much of a file is looked at for such lines.
const NOTES: usize = 1 << 20;

/// [`notes_raw`] for the bytes of the file.
pub(crate) fn notes_in(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(NOTES)]);
    text.lines().take_while(|l| l.starts_with('#')).filter(|l| l.starts_with(CHANGED) || l.starts_with(MADE)).map(str::to_string).collect()
}

/// The words of such a line, without its beginning.
pub fn note_words(line: &str) -> String {
    line.strip_prefix(CHANGED).or_else(|| line.strip_prefix(MADE)).unwrap_or(line).trim().to_string()
}

/// A table made out of tables that Entropy changed (a question, a pipeline step) is still such a table: the lines are written
/// above it again. A Parquet file cannot hold them, and then the answer is the words that say so. None: nothing to keep.
pub fn carry(from: &[std::path::PathBuf], to: &std::path::Path) -> Result<Option<String>, String> {
    carry_with(from, to, None)
}

/// Why a file that is not open any more was not read whole, if so.
pub fn gap_of(f: &std::path::Path) -> Option<String> {
    let name = f.file_name().unwrap_or_default().to_string_lossy();
    match quarter_report::read_file(f, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|b| crate::lists::read_any(&name, &b)) {
        Ok(s) => s.gap_words(&[]),
        Err(e) => Some(format!("{name} could not be read again ({e}), so it is not known whether it was read whole")),
    }
}

/// [`carry`], with a line of its own for a table that was not read whole (`gap`, as `Sheet::gap_words` says it): the new
/// file ends with a line end and has no bad line, so without that line it would be judged as whole.
pub fn carry_with(from: &[std::path::PathBuf], to: &std::path::Path, gap: Option<&str>) -> Result<Option<String>, String> {
    carry_sheet(from, None, to, gap)
}

/// [`carry_with`], with what the table itself says that Entropy changed (`Sheet::changed`). There may be no file that says it: a table of predictions
/// has none, and the file of another may be gone by now.
pub fn carry_sheet(from: &[std::path::PathBuf], changed: Option<&str>, to: &std::path::Path, gap: Option<&str>) -> Result<Option<String>, String> {
    let mut lines: Vec<String> = vec![];
    for f in from {
        for l in notes_raw(f) {
            if !lines.contains(&l) {
                lines.push(l);
            }
        }
    }
    if let Some(c) = changed {
        // The file and the table that was read from it say the same, once.
        let said: Vec<String> = lines.iter().filter(|l| l.starts_with(CHANGED)).map(|l| note_words(l)).collect();
        if said.is_empty() || said.join(" Then: ") != c {
            lines.push(format!("{CHANGED} {}", plain(c)));
        }
    }
    if let Some(g) = gap {
        lines.push(format!("{CHANGED} {}", plain(&format!("written from a table that was not read whole: {g}"))));
    }
    if lines.is_empty() {
        return Ok(None);
    }
    let ext = to.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "csv" | "tsv" | "txt") {
        return Ok(Some(format!("note: the file was made from a table that Entropy changed ({}), and a .{ext} file cannot hold that line, so it is lost here. Judge limits on the original table", lines.iter().map(|l| note_words(l)).collect::<Vec<_>>().join(" Then: "))));
    }
    let mut body = quarter_report::read_text(to, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    // Below a note, a row that begins with # would be taken for one: it is written again with that cell in quotes.
    if body.lines().any(|l| l.starts_with('#')) {
        let mut all = Raw::read(format!("{CHANGED}\n{body}").as_bytes())?;
        all.history.clear();
        body = all.write(None);
    }
    quarter_link::whole(to, format!("{}\n{body}", lines.join("\n"))).map_err(|e| e.to_string())?;
    Ok(None)
}

/// Short lines about the cells of a column that are not numbers (and not blank), so that nothing is skipped in silence.
pub fn said_odd(raw: &Raw, c: usize, n: &Nums) -> Vec<String> {
    let mut out = vec![];
    if !n.odd.is_empty() {
        let first: Vec<String> = n.odd.iter().take(5).map(|r| format!("row {} {}", r + 1, shown(&raw.rows[*r][c]))).collect();
        out.push(format!("Not checked: {} {} of {} {} no number, so {} not used: {}{}.", n.odd.len(), if n.odd.len() == 1 { "cell" } else { "cells" }, raw.names[c], if n.odd.len() == 1 { "is" } else { "are" }, if n.odd.len() == 1 { "it is" } else { "they are" }, first.join(", "), if n.odd.len() > 5 { " and more" } else { "" }));
    }
    out.extend(said_unsure(raw, c, n));
    out
}

/// The line about the cells of a column that can be read as two numbers, if there are any.
fn said_unsure(raw: &Raw, c: usize, n: &Nums) -> Option<String> {
    n.unsure.first().map(|&r| {
        let (g, d) = if let Cell::Unsure(_, g, d) = cell(&raw.rows[r][c]) { (g, d) } else { (0., 0.) };
        format!("Not checked: {} {} of {} such as {} (row {}) may be {} or {}: nothing in the file says which sign is the decimal one, so {} not used. Write them without the sign, or use `entropy types` to be asked.", n.unsure.len(), if n.unsure.len() == 1 { "cell" } else { "cells" }, raw.names[c], shown(&raw.rows[r][c]), r + 1, num(g), num(d), if n.unsure.len() == 1 { "it is" } else { "they are" })
    })
}

/// A number as text, with at most 12 digits, so that 0.1 + 0.2 is 0.3. A whole number keeps all of its digits: a time in
/// milliseconds since 1970 has 13.
pub fn num(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    if v == v.trunc() && v.abs() <= 9_007_199_254_740_992. {
        return format!("{v:.0}");
    }
    let r: f64 = format!("{v:.11e}").parse().unwrap_or(v);
    format!("{r}")
}

/// "Speed (m/s)" or "Speed [m/s]": the name, the bracket that was used, and the unit. The brackets that close the name are
/// matched, so "x (ln(V))" has the unit "ln(V)".
pub fn split_unit(name: &str) -> (&str, Option<(char, &str)>) {
    let t = name.trim();
    let close = match t.chars().last() {
        Some(c @ (')' | ']')) => c,
        _ => return (t, None),
    };
    let open = if close == ')' { '(' } else { '[' };
    let mut depth = 0i32;
    for (i, c) in t.char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth -= 1;
            if depth == 0 {
                let (base, unit) = (t[..i].trim_end(), t[i + 1..t.len() - 1].trim());
                return if base.is_empty() || unit.is_empty() { (t, None) } else { (base, Some((open, unit))) };
            }
        }
    }
    (t, None)
}

/// The name of a column made from another one: the words go before the unit, so that the unit still stands at the end and is
/// read as the unit ("Speed (m/s)" rolled becomes "Speed rolling mean 3 (m/s)").
pub fn derived(name: &str, what: &str) -> String {
    match split_unit(name) {
        (base, Some((open, unit))) => format!("{base} {what} {open}{unit}{}", if open == '(' { ')' } else { ']' }),
        (base, None) => format!("{base} {what}"),
    }
}

/// The same with a unit of its own (the unit of a logarithm is not the unit of the value).
pub fn derived_in(name: &str, what: &str, unit: Option<&str>) -> String {
    let (base, old) = split_unit(name);
    match (unit, old) {
        (Some(u), Some((open, _))) => format!("{base} {what} {open}{u}{}", if open == '(' { ')' } else { ']' }),
        (Some(u), None) => format!("{base} {what} ({u})"),
        (None, _) => format!("{base} {what}"),
    }
}

pub struct Out {
    pub raw: Raw,
    pub note: String,
    pub blocks: bool,
    /// After "Wrote FILE: ".
    pub said: String,
}

pub struct Report {
    pub lines: Vec<String>,
    pub out: Option<Out>,
    pub code: i32,
}

fn sorted_finite(v: &[f64]) -> Vec<f64> {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    s
}

pub(crate) fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    if n % 2 == 1 { sorted[n / 2] } else { (sorted[n / 2 - 1] + sorted[n / 2]) / 2. }
}

pub(crate) fn finish(mut lines: Vec<String>, raw: &Raw, mut code: i32, extra_open: bool) -> (Vec<String>, i32) {
    if let Some(t) = raw.torn() {
        lines.push(format!("Not checked: {t}."));
        code = if code == 2 { 2 } else { 5 };
    } else if raw.rows.is_empty() && code == 0 {
        lines.push("Not checked: the table has names and no rows, so there was nothing to look at.".into());
        code = 5;
    }
    if extra_open && code == 0 {
        code = 5;
    }
    (lines, code)
}

// ---------------------------------------------------------------- 30: outliers

pub const MOST_OUTLIERS: usize = 8;

#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// Tukey's fences: beyond k times the interquartile range from the quartiles (k 1.5).
    Iqr(f64),
    /// Beyond k modified z scores, 0.6745 (x - median) / MAD (k 3.5, Iglewicz and Hoaglin).
    Mad(f64),
    /// Beyond k standard deviations (population, as scipy.stats.zscore) from the mean (k 3).
    Z(f64),
}

impl Rule {
    pub fn parse(name: &str, k: Option<f64>) -> Result<Rule, String> {
        if let Some(k) = k && !(k.is_finite() && k > 0.) {
            return Err("--k needs a number above 0".into());
        }
        match name {
            "iqr" => Ok(Rule::Iqr(k.unwrap_or(1.5))),
            "mad" => Ok(Rule::Mad(k.unwrap_or(3.5))),
            "z" => Ok(Rule::Z(k.unwrap_or(3.))),
            _ => Err(format!("the rule \"{name}\" is not known. The rules are iqr (the default), mad and z")),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Rule::Iqr(k) => format!("IQR rule (k {})", num(*k)),
            Rule::Mad(k) => format!("MAD rule (k {})", num(*k)),
            Rule::Z(k) => format!("z score rule (k {})", num(*k)),
        }
    }

    pub fn words(&self) -> String {
        match self {
            Rule::Iqr(k) => format!("A value is an outlier when it is below Q1 - {k} x IQR or above Q3 + {k} x IQR (Tukey's fences, the box plot rule). The quartiles are type 7, linear interpolation between the closest ranks, as NumPy and pandas have them.", k = num(*k)),
            Rule::Mad(k) => format!("A value is an outlier when its modified z score 0.6745 (x - median) / MAD is more than {} from 0 (Iglewicz and Hoaglin). MAD is the median of the distances from the median, not scaled.", num(*k)),
            Rule::Z(k) => format!("A value is an outlier when it is more than {} standard deviations from the mean, the deviation taken over n values as scipy.stats.zscore does. A big outlier raises the deviation itself, so with few values this rule cannot find any (with 10 values no z can pass 2.85).", num(*k)),
        }
    }
}

pub struct Found {
    /// Rows (counted from 0) that are outliers.
    pub out: Vec<usize>,
    pub how: Vec<String>,
}

/// Finds the outliers among the numbers of a column. `Err` is the reason why nothing can be said.
pub fn find(v: &[f64], rule: &Rule) -> Result<Found, String> {
    let s = sorted_finite(v);
    if s.len() < MOST_OUTLIERS {
        return Err(format!("{} {} in the column, and {MOST_OUTLIERS} are the least for a rule to say what is far from the rest", s.len(), if s.len() == 1 { "number" } else { "numbers" }));
    }
    let mut how = vec![];
    let out: Vec<usize> = match rule {
        Rule::Iqr(k) => {
            let (q1, q3) = (crate::quantiles::percentile(&s, 25.).unwrap_or(0.), crate::quantiles::percentile(&s, 75.).unwrap_or(0.));
            let iqr = q3 - q1;
            let (low, high) = (q1 - k * iqr, q3 + k * iqr);
            how.push(format!("Q1 {} Q3 {} IQR {}: values below {} or above {} are outliers.", num(q1), num(q3), num(iqr), num(low), num(high)));
            if iqr == 0. {
                how.push("note: the middle half of the values are the same, so every other value is beyond the fences.".into());
            }
            (0..v.len()).filter(|i| v[*i].is_finite() && (v[*i] < low || v[*i] > high)).collect()
        }
        Rule::Mad(k) => {
            let m = median(&s);
            let mad = median(&sorted_finite(&s.iter().map(|x| (x - m).abs()).collect::<Vec<_>>()));
            if mad == 0. {
                return Err("more than half of the values equal the median, so the MAD is 0 and this rule cannot say what is far. Try --rule iqr".into());
            }
            how.push(format!("median {} MAD {}: values more than {} from the median are outliers.", num(m), num(mad), num(k * mad / 0.6745)));
            (0..v.len()).filter(|i| v[*i].is_finite() && (0.6745 * (v[*i] - m) / mad).abs() > *k).collect()
        }
        Rule::Z(k) => {
            let n = s.len() as f64;
            let mean = s.iter().sum::<f64>() / n;
            let sd = (s.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
            if !(sd > 0.) {
                return Err("the values do not vary, so no value is far from the rest".into());
            }
            how.push(format!("mean {} standard deviation {}: values more than {} from the mean are outliers.", num(mean), num(sd), num(k * sd)));
            (0..v.len()).filter(|i| v[*i].is_finite() && ((v[*i] - mean) / sd).abs() > *k).collect()
        }
    };
    if out.len() * 10 > s.len() {
        how.push(format!("note: {} of {} values stand out, more than one in ten. The rule may not suit these values, and a curve or a group may be what is different.", out.len(), s.len()));
    }
    Ok(Found { out, how })
}

pub fn outliers(raw: &Raw, col: &str, rule: &Rule, keep: bool, file: bool, source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let n = numbers(raw, c);
    if n.v.iter().all(|x| x.is_nan()) {
        return Err(format!("{} holds no numbers", raw.names[c]));
    }
    let mut lines = vec![format!("{}: {} rows, {} blank", raw.names[c], raw.rows.len(), n.missing.len()), format!("Rule: {}", rule.name()), rule.words()];
    let mut open = !n.odd.is_empty() || !n.unsure.is_empty();
    lines.extend(said_odd(raw, c, &n));
    if !n.missing.is_empty() {
        lines.push(format!("Not checked: {} of {} cells of {} {} blank ({}), and nobody knows whether the value that belongs there stands out.", n.missing.len(), raw.rows.len(), raw.names[c], if n.missing.len() == 1 { "is" } else { "are" }, rows_words(&n.missing)));
        open = true;
    }
    let found = match find(&n.v, rule) {
        Ok(f) => f,
        Err(e) => {
            lines.push(format!("Not checked: {e}."));
            return Ok(Report { lines, out: None, code: 5 });
        }
    };
    lines.extend(found.how.iter().cloned());
    if found.out.is_empty() {
        lines.push("No outlier by this rule.".into());
    } else {
        lines.push(format!("{} {} of {} values:", found.out.len(), if found.out.len() == 1 { "outlier" } else { "outliers" }, n.v.iter().filter(|x| x.is_finite()).count()));
        for r in found.out.iter().take(50) {
            lines.push(format!("  row {}  {}", r + 1, raw.rows[*r][c].trim()));
        }
        if found.out.len() > 50 {
            lines.push(format!("  and {} more", found.out.len() - 50));
        }
    }
    let mut out = None;
    let mut code = i32::from(!found.out.is_empty());
    if file {
        let total = raw.rows.len();
        let list = rows_full(&found.out);
        let mut r = raw.clone();
        let (note, said, blocks);
        if keep {
            let name = format!("{} outlier", raw.names[c]);
            if raw.names.contains(&name) {
                return Err(format!("the table already has a column {name}"));
            }
            r.names.push(name);
            for (i, row) in r.rows.iter_mut().enumerate() {
                row.push(if found.out.binary_search(&i).is_ok() { "yes".into() } else { String::new() });
            }
            note = format!("{} {} of {} rows in {} flagged in the column {} outlier by the {} of {source}. No row was left out.", found.out.len(), if found.out.len() == 1 { "outlier" } else { "outliers" }, total, raw.names[c], raw.names[c], rule.name());
            said = format!("all {total} rows, {} flagged in a new column", found.out.len());
            blocks = false;
        } else {
            r.rows = raw.rows.iter().enumerate().filter(|(i, _)| found.out.binary_search(i).is_err()).map(|(_, x)| x.clone()).collect();
            note = format!("{} of {} rows of {source} left out as outliers of {} by the {}: {}.", found.out.len(), total, raw.names[c], rule.name(), if found.out.is_empty() { "none".to_string() } else { list });
            said = format!("{} of {total} rows, {} left out", r.rows.len(), found.out.len());
            blocks = !found.out.is_empty();
        }
        code = 0;
        open |= false;
        out = Some(Out { raw: r, note, blocks, said });
    } else if !found.out.is_empty() {
        lines.push("Nothing was changed. Add --to NEW.csv to write the table without them, or --to NEW.csv --keep to write all rows with the outliers flagged.".into());
    }
    let (lines, code) = finish(lines, raw, code, open);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 17: missing values

#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Mean,
    Median,
    Previous,
    Next,
    Value(String),
}

impl Fill {
    pub fn parse(s: &str) -> Fill {
        match s {
            "mean" => Fill::Mean,
            "median" => Fill::Median,
            "previous" => Fill::Previous,
            "next" => Fill::Next,
            v => Fill::Value(v.to_string()),
        }
    }
}

fn is_numeric(n: &Nums, total: usize) -> bool {
    let numbers = n.v.iter().filter(|x| x.is_finite()).count();
    numbers > 0 && numbers >= n.odd.len() + n.unsure.len() && numbers + n.odd.len() + n.unsure.len() + n.missing.len() == total
}

pub fn missing(raw: &Raw, cols: &str, drop: bool, fill: Option<&Fill>, flag: bool, file: bool, source: &str) -> Result<Report, String> {
    let sel: Vec<usize> = if cols.is_empty() { (0..raw.names.len()).collect() } else { raw.cols(cols)? };
    if drop && (fill.is_some() || flag) {
        return Err("--drop leaves the rows out, so it cannot go with --fill or --flag".into());
    }
    let acts = drop || fill.is_some() || flag;
    if acts != file {
        return Err(if acts { "--drop, --fill and --flag write a new table, so --to NEW.csv is needed".into() } else { "--to needs --drop, --fill or --flag".into() });
    }
    let total = raw.rows.len();
    let mut lines = vec![];
    let mut gone: Vec<Vec<usize>> = vec![];
    let mut open = false;
    let mut any = 0usize;
    for &c in &sel {
        let n = numbers(raw, c);
        // A word column: its blanks and its NA are the missing ones. A number column: the cells that are no number are not missing, and are said.
        let miss: Vec<usize> = n.missing.clone();
        if !miss.is_empty() {
            any += miss.len();
            lines.push(format!("  {}: {} of {} missing ({})", raw.names[c], miss.len(), total, rows_words(&miss)));
        }
        if is_numeric(&n, total) || (!n.odd.is_empty() && n.v.iter().any(|x| x.is_finite()) && n.v.iter().filter(|x| x.is_finite()).count() >= n.odd.len()) {
            lines.extend(said_odd(raw, c, &n).into_iter().map(|l| l.replace("so they are not used", "so they are not counted as missing and stay as they are").replace("so it is not used", "so it is not counted as missing and stays as it is")));
            open |= !n.odd.is_empty() || !n.unsure.is_empty();
        }
        gone.push(miss);
    }
    let mut head = vec![if any == 0 { "No missing value in the columns looked at.".to_string() } else { format!("{any} missing {} (blank, NA, N/A, n/a, NULL, null, None, #N/A, nan, - and --):", if any == 1 { "cell" } else { "cells" }) }];
    head.extend(lines);
    let mut lines = head;
    let mut r = raw.clone();
    let mut out = None;
    if drop {
        let bad: Vec<usize> = (0..total).filter(|i| gone.iter().any(|g| g.binary_search(i).is_ok())).collect();
        r.rows = raw.rows.iter().enumerate().filter(|(i, _)| bad.binary_search(i).is_err()).map(|(_, x)| x.clone()).collect();
        let note = format!("{} of {} rows of {source} dropped because a value was missing in {}: {}.", bad.len(), total, if cols.is_empty() { "any column".to_string() } else { cols.to_string() }, if bad.is_empty() { "none".to_string() } else { rows_full(&bad) });
        out = Some(Out { raw: r, note, blocks: !bad.is_empty(), said: format!("{} of {total} rows, {} dropped", total - bad.len(), bad.len()) });
    } else if file {
        let mut done: Vec<String> = vec![];
        let mut unfilled = 0usize;
        let mut flagged = 0usize;
        for (k, &c) in sel.iter().enumerate() {
            let miss = &gone[k];
            if miss.is_empty() {
                continue;
            }
            if flag {
                let name = format!("{} was missing", raw.names[c]);
                if r.names.contains(&name) {
                    return Err(format!("the table already has a column {name}"));
                }
                r.names.push(name);
                for (i, row) in r.rows.iter_mut().enumerate() {
                    row.push(if miss.binary_search(&i).is_ok() { "yes".into() } else { "no".into() });
                }
                flagged += 1;
            }
            let Some(f) = fill else { continue };
            let n = numbers(raw, c);
            let numeric = n.v.iter().any(|x| x.is_finite()) && n.v.iter().filter(|x| x.is_finite()).count() >= n.odd.len() + n.unsure.len();
            let value: Option<String> = match f {
                Fill::Mean | Fill::Median => {
                    if !numeric {
                        return Err(format!("{} is not a column of numbers, so there is no {} to fill it with. Use previous, next or a value", raw.names[c], if *f == Fill::Mean { "mean" } else { "median" }));
                    }
                    let s = sorted_finite(&n.v);
                    Some(num(if *f == Fill::Mean { s.iter().sum::<f64>() / s.len() as f64 } else { median(&s) }))
                }
                Fill::Value(v) => {
                    if numeric && !matches!(cell(v), Cell::Number(_)) {
                        return Err(format!("{} is a column of numbers and \"{v}\" is no number", raw.names[c]));
                    }
                    Some(v.clone())
                }
                _ => None,
            };
            let mut filled = 0usize;
            match (&value, f) {
                (Some(v), _) => {
                    for &i in miss {
                        r.rows[i][c] = v.clone();
                        filled += 1;
                    }
                }
                (None, Fill::Previous) => {
                    let mut last: Option<String> = None;
                    for i in 0..total {
                        if miss.binary_search(&i).is_ok() {
                            if let Some(l) = &last { r.rows[i][c] = l.clone(); filled += 1 }
                        } else {
                            last = Some(raw.rows[i][c].clone());
                        }
                    }
                }
                (None, _) => {
                    let mut next: Option<String> = None;
                    for i in (0..total).rev() {
                        if miss.binary_search(&i).is_ok() {
                            if let Some(l) = &next { r.rows[i][c] = l.clone(); filled += 1 }
                        } else {
                            next = Some(raw.rows[i][c].clone());
                        }
                    }
                }
            }
            unfilled += miss.len() - filled;
            let with = value.map_or_else(|| if *f == Fill::Previous { "the value above".to_string() } else { "the value below".to_string() }, |v| v);
            done.push(format!("{}: {} filled with {with}", raw.names[c], filled));
        }
        lines.extend(done.iter().map(|d| format!("  filled {d}")));
        if unfilled > 0 {
            lines.push(format!("Not checked: {unfilled} missing {} could not be filled (there is no value above or below), and stay blank.", if unfilled == 1 { "cell" } else { "cells" }));
            open = true;
        }
        let note = if fill.is_some() { format!("missing values of {source} filled in ({}). {} rows, none left out.", if done.is_empty() { "nothing was missing".to_string() } else { done.join("; ") }, total) } else { format!("{flagged} columns of {source} got a column that says which values were missing. {total} rows, none changed.") };
        out = Some(Out { raw: r, note, blocks: fill.is_some() && any > 0, said: format!("{total} rows{}", if fill.is_some() { format!(", {} values filled in", any - unfilled) } else { format!(", {flagged} columns flagged") }) });
    }
    let mut code = if acts { 0 } else { i32::from(any > 0) };
    if open {
        code = 5;
    }
    let (lines, code) = finish(lines, raw, code, false);
    if !acts && any > 0 {
        let mut l = lines;
        l.push("Nothing was changed. Add --to NEW.csv with --drop, --fill mean|median|previous|next|VALUE or --flag.".into());
        return Ok(Report { lines: l, out, code });
    }
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 19: duplicate rows

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Keep {
    First,
    Last,
    None,
}

pub fn dupes(raw: &Raw, by: &str, keep: Keep, file: bool, source: &str) -> Result<Report, String> {
    let sel: Vec<usize> = if by.is_empty() { (0..raw.names.len()).collect() } else { raw.cols(by)? };
    let key = |r: &Vec<String>| -> String {
        sel.iter().map(|c| { let t = r[*c].as_str(); if sheet::nothing(sheet::clean(t)) { "\u{0}".to_string() } else { t.to_string() } }).collect::<Vec<_>>().join("\u{1f}")
    };
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, r) in raw.rows.iter().enumerate() {
        let k = key(r);
        match at.get(&k) {
            Some(g) => groups[*g].push(i),
            None => {
                at.insert(k, groups.len());
                groups.push(vec![i]);
            }
        }
    }
    let same: Vec<&Vec<usize>> = groups.iter().filter(|g| g.len() > 1).collect();
    let mut gone: Vec<usize> = same.iter().flat_map(|g| match keep {
        Keep::First => g[1..].to_vec(),
        Keep::Last => g[..g.len() - 1].to_vec(),
        Keep::None => (*g).clone(),
    }).collect();
    gone.sort_unstable();
    let rule = format!("Rows are the same when the cells of {} have the same text (spaces and the case of letters count, 1 and 1.0 are not the same, and every kind of missing value is the same as another). Same as pandas drop_duplicates({}).", if by.is_empty() { "every column".to_string() } else { by.to_string() }, if by.is_empty() { String::new() } else { format!("subset=[{by}]") });
    let mut lines = vec![rule];
    if same.is_empty() {
        lines.push("No row is repeated.".into());
    } else {
        lines.push(format!("{} of {} rows have a twin, in {} {}:", same.iter().map(|g| g.len()).sum::<usize>(), raw.rows.len(), same.len(), if same.len() == 1 { "group" } else { "groups" }));
        for g in same.iter().take(20) {
            let kept = match keep { Keep::First => format!("row {} stays", g[0] + 1), Keep::Last => format!("row {} stays", g[g.len() - 1] + 1), Keep::None => "none stays".to_string() };
            lines.push(format!("  {} are the same ({kept})", rows_words(g)));
        }
        if same.len() > 20 {
            lines.push(format!("  and {} more groups", same.len() - 20));
        }
    }
    let mut out = None;
    if file {
        let mut r = raw.clone();
        r.rows = raw.rows.iter().enumerate().filter(|(i, _)| gone.binary_search(i).is_err()).map(|(_, x)| x.clone()).collect();
        let note = format!("{} of {} rows of {source} left out as repeats (kept: {}) by {}: {}.", gone.len(), raw.rows.len(), match keep { Keep::First => "the first", Keep::Last => "the last", Keep::None => "none of a repeated row" }, if by.is_empty() { "all columns".to_string() } else { by.to_string() }, if gone.is_empty() { "none".to_string() } else { rows_full(&gone) });
        out = Some(Out { said: format!("{} of {} rows, {} left out", r.rows.len(), raw.rows.len(), gone.len()), raw: r, note, blocks: !gone.is_empty() });
    } else if !gone.is_empty() {
        lines.push("Nothing was changed. Add --to NEW.csv to write the table without the repeats.".into());
    }
    let code = if file { 0 } else { i32::from(!gone.is_empty()) };
    let (lines, code) = finish(lines, raw, code, false);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 18: column types

/// The date of a cell as seconds, with the day or the month first, or None when it is not a date in that order.
pub(crate) fn dated(s: &str, day_first: bool) -> Option<f64> {
    sheet::date(sheet::clean(s), day_first)
}

/// A date with slashes for its points, and the time behind it as it is.
fn slashed(s: &str) -> String {
    let s = s.trim();
    let end = s.find(['T', ' ']).unwrap_or(s.len());
    s[..end].replace('.', "/") + &s[end..]
}

pub(crate) fn civil(secs: f64) -> (i64, i64, i64, i64, i64, f64) {
    let days = (secs / 86_400.).floor();
    let rest = secs - days * 86_400.;
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let h = (rest / 3600.).floor();
    let mi = ((rest - h * 3600.) / 60.).floor();
    (y, m, d, h as i64, mi as i64, rest - h * 3600. - mi * 60.)
}

pub(crate) fn iso(secs: f64, time: bool, zone: bool) -> String {
    // In whole microseconds: the last digits of seconds since 1970 are rounding.
    let micros = (secs * 1e6).round() as i64;
    let part = micros.rem_euclid(1_000_000);
    let (y, m, d, h, mi, s) = civil(micros.div_euclid(1_000_000) as f64);
    if !time {
        return format!("{y:04}-{m:02}-{d:02}");
    }
    let sec = if part == 0 { format!("{:02}", s as i64) } else if part % 1000 == 0 { format!("{:02}.{:03}", s as i64, part / 1000) } else { format!("{:02}.{part:06}", s as i64) };
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{sec}{}", if zone { "Z" } else { "" })
}

/// [`iso`] of the date `v` that stands in the cell `s`, with the fraction of its second as the cell has it, digit by digit: seconds
/// since 1970 hold microseconds, and a logger may write nanoseconds.
pub(crate) fn iso_own(s: &str, day_first: bool, v: f64, time: bool, zone: bool) -> String {
    let t = sheet::clean(s);
    // Only a point behind the seconds: 10:20.5 is a part of a minute.
    let point = t.split_once(['T', ' ']).and_then(|(d, clock)| clock.find('.').filter(|i| clock[..*i].matches(':').count() == 2).map(|i| d.len() + 1 + i));
    let Some(at) = point else { return iso(v, time, zone) };
    let end = t[at + 1..].find(|c: char| !c.is_ascii_digit()).map_or(t.len(), |i| at + 1 + i);
    match dated(&format!("{}{}", &t[..at], &t[end..]), day_first) {
        Some(whole) if end > at + 1 => format!("{}.{}{}", iso(whole, true, false), &t[at + 1..end], if zone { "Z" } else { "" }),
        _ => iso(v, time, zone),
    }
}

pub(crate) fn has_zone(s: &str) -> bool {
    let t = s.trim();
    match t.split_once(['T', ' ']) {
        Some((_, time)) => time.ends_with('Z') || time.rfind(['+', '-']).is_some_and(|i| i > 4),
        None => false,
    }
}

/// `day`: the columns the person said are day first (true) or month first (false). `decimal`: the columns where the person
/// said which sign is the decimal one.
pub fn types(raw: &Raw, day: &[(usize, bool)], decimal: &[(usize, char)], file: bool, source: &str) -> Result<Report, String> {
    let total = raw.rows.len();
    let mut lines = vec![];
    let mut asked: Vec<String> = vec![];
    let mut odd_cells = 0usize;
    let mut r = raw.clone();
    let mut changed = 0usize;
    for c in 0..raw.names.len() {
        let name = &raw.names[c];
        let cells: Vec<&str> = raw.rows.iter().map(|x| x[c].as_str()).collect();
        let miss = cells.iter().filter(|s| matches!(cell(s), Cell::Missing)).count();
        let given = total - miss;
        if given == 0 {
            lines.push(format!("  {name}: empty ({total} blank)"));
            continue;
        }
        let nums = cells.iter().filter(|s| matches!(cell(s), Cell::Number(_) | Cell::Unsure(..))).count();
        let dates = cells.iter().filter(|s| !matches!(cell(s), Cell::Missing) && (dated(s, false).is_some() || dated(s, true).is_some() || day.contains(&(c, false)) && dated(&slashed(s), false).is_some())).count();
        if nums * 2 > given {
            // Numbers. Where the cells say which sign is the decimal one, that holds for the column.
            let (commas, points, ..) = signs(raw, c);
            let said = decimal.iter().find(|d| d.0 == c).map(|d| d.1);
            let unsure: Vec<&&str> = cells.iter().filter(|s| matches!(cell(s), Cell::Unsure(..))).collect();
            let known = if unsure.is_empty() || said.is_some() { [(',', said), ('.', said)] } else { decimals(raw, c) };
            let sign_of = |sign: char| known.iter().find(|k| k.0 == sign).and_then(|k| k.1);
            let open = |s: &str| matches!(cell(s), Cell::Unsure(sign, ..) if sign_of(sign).is_none());
            let dec = said.or(match (commas, points) { (k, 0) if k > 0 => Some(','), (0, p) if p > 0 => Some('.'), (0, 0) => sign_of('.').or(sign_of(',')), _ => None });
            let unsure: Vec<&&str> = unsure.into_iter().filter(|s| open(s)).collect();
            if !unsure.is_empty() {
                let (g, d) = if let Cell::Unsure(_, g, d) = cell(unsure[0]) { (g, d) } else { (0., 0.) };
                asked.push(format!("Asked: {name}: {} may be {} or {}, and nothing in the file says which sign is the decimal one. Say --decimal-comma {name} (the comma is the decimal sign) or --decimal-point {name} (the point is, and the comma groups digits).", shown(unsure[0]), num(g), num(d)));
                lines.push(format!("  {name}: numbers, but {} cells cannot be told ({})", unsure.len(), shown(unsure[0])));
                continue;
            }
            let mut rewritten = 0usize;
            let mut odd = 0usize;
            let mut first_odd = String::new();
            let mut codes = 0usize;
            for (i, s) in cells.iter().enumerate() {
                // The digits of the cell, all of them: a number would lose the zeros of 00123 and the end of a long one.
                let own = sheet::clean(s);
                let v = match sheet::reading(own) {
                    _ if sheet::nothing(own) => continue,
                    Reading::Plain(_) => Some(sheet::own_digits(own, '.')),
                    Reading::Settled(_, d) => Some(sheet::own_digits(own, d)),
                    Reading::Unsure(sign, ..) => sign_of(sign).map(|d| sheet::own_digits(own, d)),
                    Reading::No => None,
                };
                match v {
                    Some(t) => {
                        codes += usize::from(sheet::zero_first(&t));
                        if t != s.trim() {
                            rewritten += 1;
                            r.rows[i][c] = t;
                        }
                    }
                    None => {
                        if odd == 0 {
                            first_odd = format!("row {} {}", i + 1, shown(s));
                        }
                        odd += 1;
                    }
                }
            }
            changed += rewritten;
            odd_cells += odd;
            lines.push(format!("  {name}: numbers{}, {rewritten} rewritten as plain numbers with a point{}{}", match dec { Some(',') => " (comma is the decimal sign)", Some(_) => " (point is the decimal sign)", None => "" }, if codes > 0 { format!("; {codes} with leading zeros {} them", if codes == 1 { "keeps" } else { "keep" }) } else { String::new() }, if odd > 0 { format!("; {odd} {} no number and {} as {}, the first is {first_odd}", if odd == 1 { "cell is" } else { "cells are" }, if odd == 1 { "stays" } else { "stay" }, if odd == 1 { "it is" } else { "they are" }) } else { String::new() }));
        } else if dates * 2 > given {
            let both: Vec<usize> = (0..total).filter(|i| !matches!(cell(cells[*i]), Cell::Missing) && dated(cells[*i], false).is_some() && dated(cells[*i], true).is_some() && dated(cells[*i], false) != dated(cells[*i], true)).collect();
            let only_day = (0..total).filter(|i| dated(cells[*i], true).is_some() && dated(cells[*i], false).is_none()).count();
            let only_month = (0..total).filter(|i| dated(cells[*i], false).is_some() && dated(cells[*i], true).is_none()).count();
            let said = day.iter().find(|d| d.0 == c).map(|d| d.1);
            let order = if only_day > 0 && only_month > 0 && said.is_none() {
                asked.push(format!("Asked: {name}: some dates can only be day first and some only month first (rows {} and {}). Say which is meant with --day-first {name} or --month-first {name}; the others are left as they are.", only_day, only_month));
                lines.push(format!("  {name}: dates in two orders"));
                continue;
            } else if let Some(d) = said {
                d
            } else if only_day > 0 {
                true
            } else if only_month > 0 {
                false
            } else if !both.is_empty() {
                asked.push(format!("Asked: {name}: dates such as {} (row {}) may be {} or {}. Is the day first? Say --day-first {name} or --month-first {name}.", shown(cells[both[0]]), both[0] + 1, iso(dated(cells[both[0]], true).unwrap_or(0.), false, false), iso(dated(cells[both[0]], false).unwrap_or(0.), false, false)));
                lines.push(format!("  {name}: dates, and {} cells cannot be told day first from month first", both.len()));
                continue;
            } else {
                false
            };
            // Points stand in dates with the day first, so 03.04.2026 is April 3 to the reader whatever it is asked. The person's word is
            // stronger: said to be month first, it is read as 03/04/2026 is.
            let cells: Vec<String> = cells.iter().map(|s| if said == Some(false) { slashed(s) } else { s.to_string() }).collect();
            let parsed: Vec<Option<f64>> = cells.iter().map(|s| if matches!(cell(s), Cell::Missing) { None } else { dated(s, order) }).collect();
            let time = parsed.iter().flatten().any(|s| s.rem_euclid(86_400.) != 0.);
            let zone = cells.iter().any(|s| has_zone(s));
            let (mut rewritten, mut odd, mut first_odd) = (0usize, 0usize, String::new());
            for (i, s) in cells.iter().enumerate() {
                if matches!(cell(s), Cell::Missing) {
                    continue;
                }
                match parsed[i] {
                    Some(v) => {
                        // Only a time that says its zone is put into UTC, and only that one says so.
                        let t = iso_own(s, order, v, time, has_zone(s));
                        if t != raw.rows[i][c].trim() {
                            rewritten += 1;
                            r.rows[i][c] = t;
                        }
                    }
                    None => {
                        if odd == 0 {
                            first_odd = format!("row {} {}", i + 1, shown(&raw.rows[i][c]));
                        }
                        odd += 1;
                    }
                }
            }
            changed += rewritten;
            odd_cells += odd;
            let how = if said.is_some() { "as you said" } else if only_day > 0 || only_month > 0 { "a date with a day over 12 settles it" } else { "no date can be read two ways" };
            lines.push(format!("  {name}: dates, {} ({how}), {rewritten} rewritten as {}{}{}", if order { "day first" } else { "month first" }, if time { "YYYY-MM-DDTHH:MM:SS" } else { "YYYY-MM-DD" }, if zone { ", times with a zone converted to UTC (Z)" } else { "" }, if odd > 0 { format!("; {odd} {} no date and {} as {}, the first is {first_odd}", if odd == 1 { "cell is" } else { "cells are" }, if odd == 1 { "stays" } else { "stay" }, if odd == 1 { "it is" } else { "they are" }) } else { String::new() }));
        } else {
            let words = given - nums.min(given);
            lines.push(format!("  {name}: text ({given} cells{})", if nums > 0 && words > 0 { format!(", {nums} of them look like numbers, so the column is left as it is") } else { String::new() }));
            if nums > 0 && words > 0 {
                odd_cells += nums;
            }
        }
    }
    let mut all = vec![format!("{total} rows. A cell is blank or missing when it is empty, NA, N/A, n/a, NULL, null, None, #N/A, nan, - or --. Numbers are written plainly with a point and keep the digits they have, dates as YYYY-MM-DD.")];
    all.extend(lines);
    all.extend(asked.iter().cloned());
    let mut out = None;
    if asked.is_empty() && file {
        let note = format!("columns of {source} written in one type each: {changed} cells rewritten. {total} rows, none left out.");
        out = Some(Out { raw: r, note, blocks: false, said: format!("{total} rows, {changed} cells rewritten") });
    } else if !asked.is_empty() && file {
        all.push("Nothing was written: the questions above need an answer first.".into());
    }
    let code = if !asked.is_empty() || odd_cells > 0 { 5 } else { 0 };
    let (lines, code) = finish(all, raw, code, false);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 31 and 81: rolling windows, lags, smoothing

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stat {
    Mean,
    Sum,
    Min,
    Max,
    Median,
    Std,
}

impl Stat {
    pub fn parse(s: &str) -> Result<Stat, String> {
        Ok(match s {
            "mean" => Stat::Mean,
            "sum" => Stat::Sum,
            "min" => Stat::Min,
            "max" => Stat::Max,
            "median" => Stat::Median,
            "std" => Stat::Std,
            _ => return Err(format!("the statistic \"{s}\" is not known. They are mean, sum, min, max, median and std")),
        })
    }

    pub fn word(&self) -> &'static str {
        match self {
            Stat::Mean => "mean",
            Stat::Sum => "sum",
            Stat::Min => "min",
            Stat::Max => "max",
            Stat::Median => "median",
            Stat::Std => "std",
        }
    }
}

/// pandas `Series.rolling(window, min_periods, center).stat()`: the window of the last `window` rows including this one (or,
/// centred, `(window - 1) // 2` rows after it), the blank and NaN cells left out, a result only where at least
/// `min_periods` numbers are in the window. `std` is the sample deviation, n - 1.
pub fn rolling(v: &[f64], window: usize, min_periods: usize, center: bool, stat: Stat) -> Vec<f64> {
    let n = v.len();
    (0..n).map(|i| {
        let mut w: Vec<f64> = v[window_at(i, n, window, center)].iter().copied().filter(|x| x.is_finite()).collect();
        if w.len() < min_periods.max(1) {
            return f64::NAN;
        }
        let k = w.len() as f64;
        match stat {
            Stat::Sum => w.iter().sum(),
            Stat::Mean => w.iter().sum::<f64>() / k,
            Stat::Min => w.iter().copied().fold(f64::INFINITY, f64::min),
            Stat::Max => w.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            Stat::Median => { w.sort_by(f64::total_cmp); median(&w) }
            Stat::Std => {
                if w.len() < 2 { return f64::NAN }
                let m = w.iter().sum::<f64>() / k;
                (w.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (k - 1.)).sqrt()
            }
        }
    }).collect()
}

/// The rows of the window of row `i`, of `n` rows.
fn window_at(i: usize, n: usize, window: usize, center: bool) -> std::ops::Range<usize> {
    let end = i + 1 + if center { (window - 1) / 2 } else { 0 };
    end.saturating_sub(window)..end.min(n)
}

/// pandas `Series.shift(k)`: the value k rows above, blank for the first k rows.
pub fn lag(v: &[f64], k: usize) -> Vec<f64> {
    (0..v.len()).map(|i| if i >= k { v[i - k] } else { f64::NAN }).collect()
}

/// pandas `Series.ewm(alpha=a, adjust=False).mean()`: y0 = x0, y(t) = a x(t) + (1 - a) y(t-1).
pub fn exponential(v: &[f64], alpha: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(v.len());
    for (i, x) in v.iter().enumerate() {
        let y = if i == 0 { *x } else { alpha * x + (1. - alpha) * out[i - 1] };
        out.push(y);
    }
    out
}

pub(crate) fn push_column(r: &mut Raw, name: String, values: &[f64]) -> Result<(), String> {
    push_cells(r, name, values.iter().map(|v| num(*v)))
}

/// [`push_column`], with `word` for a row that has no number: what [`Nums::wrong`] says of the cells that it was made from.
pub(crate) fn push_marked(r: &mut Raw, name: String, values: &[f64], word: impl Fn(usize) -> Option<String>) -> Result<(), String> {
    push_cells(r, name, values.iter().enumerate().map(|(i, v)| if v.is_nan() { word(i).unwrap_or_default() } else { num(*v) }))
}

/// What is said where a new column has such words. None where no cell of the column went wrong.
pub(crate) fn said_wrong(name: &str, wrong: &[Option<String>]) -> Option<String> {
    let rows: Vec<usize> = (0..wrong.len()).filter(|i| wrong[*i].is_some()).collect();
    let first = wrong.iter().flatten().next()?;
    Some(format!("{} of {name} {} no number that can be used ({}, the first is written as {first}). A new cell that has no number because of {} says so with such a word, and is not empty.", if rows.len() == 1 { "1 cell".to_string() } else { format!("{} cells", rows.len()) }, if rows.len() == 1 { "holds" } else { "hold" }, rows_words(&rows), if rows.len() == 1 { "it" } else { "them" }))
}

fn push_cells(r: &mut Raw, name: String, cells: impl Iterator<Item = String>) -> Result<(), String> {
    if r.names.contains(&name) {
        return Err(format!("the table already has a column {name}"));
    }
    r.names.push(name);
    for (row, v) in r.rows.iter_mut().zip(cells) {
        row.push(v);
    }
    Ok(())
}

/// pandas `Series.diff(k)`: the value less the one k rows above, blank where one of the two is missing.
pub fn difference(v: &[f64], k: usize) -> Vec<f64> {
    v.iter().zip(lag(v, k)).map(|(a, b)| a - b).collect()
}

/// Rolling windows, lags and differences of one column.
pub fn roll(raw: &Raw, col: &str, window: Option<usize>, stat: Stat, min_periods: Option<usize>, center: bool, lags: &[usize], diffs: &[usize], source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let n = numbers(raw, c);
    if n.v.iter().all(|x| x.is_nan()) {
        return Err(format!("{} holds no numbers", raw.names[c]));
    }
    if window.is_none() && lags.is_empty() && diffs.is_empty() {
        return Err("give --window N, --lag K, --diff K, or more than one of them".into());
    }
    let total = raw.rows.len();
    let wrong: Vec<Option<String>> = raw.rows.iter().map(|r| n.wrong(&r[c])).collect();
    let mut r = raw.clone();
    let mut lines = vec![];
    let mut added = vec![];
    if let Some(w) = window {
        if w == 0 || w > total {
            return Err(format!("--window needs a whole number from 1 to the number of rows, {total}"));
        }
        let m = min_periods.unwrap_or(w);
        if m == 0 || m > w {
            return Err("--min-periods needs a whole number from 1 to the window".into());
        }
        let name = derived(&raw.names[c], &format!("rolling {} {w}{}", stat.word(), if center { " centered" } else { "" }));
        let v = rolling(&n.v, w, m, center, stat);
        let blank = v.iter().filter(|x| x.is_nan()).count();
        push_marked(&mut r, name.clone(), &v, |i| wrong[window_at(i, total, w, center)].iter().flatten().next().cloned())?;
        lines.push(format!("{name}: window of {w} rows ({}), at least {m} numbers in it, {} blank {}. Same as pandas rolling({w}, min_periods={m}{}).{}", if center { "centred on the row" } else { "this row and the rows above" }, blank, if blank == 1 { "row" } else { "rows" }, if center { ", center=True" } else { "" }, if stat == Stat::Std { " The deviation is the sample one, n - 1." } else { "" }));
        added.push(name);
    }
    for &k in lags {
        if k == 0 || k >= total {
            return Err(format!("--lag needs whole numbers from 1 to {}", total.saturating_sub(1)));
        }
        let name = derived(&raw.names[c], &format!("lag {k}"));
        // The value itself, as pandas shifts it, and not a number that was made from it.
        push_cells(&mut r, name.clone(), (0..total).map(|i| if i >= k { wrong[i - k].clone().unwrap_or_else(|| n.written(&raw.rows[i - k][c])) } else { String::new() }))?;
        lines.push(format!("{name}: the value {k} {} above, blank for the first {k} {}. Same as pandas shift({k}).", if k == 1 { "row" } else { "rows" }, if k == 1 { "row" } else { "rows" }));
        added.push(name);
    }
    for &k in diffs {
        if k == 0 || k >= total {
            return Err(format!("--diff needs whole numbers from 1 to {}", total.saturating_sub(1)));
        }
        let name = derived(&raw.names[c], &format!("diff {k}"));
        let v = difference(&n.v, k);
        let blank = v.iter().filter(|x| x.is_nan()).count();
        push_marked(&mut r, name.clone(), &v, |i| if i >= k { wrong[i].clone().or_else(|| wrong[i - k].clone()) } else { None })?;
        lines.push(format!("{name}: the value less the one {k} {} above, {blank} blank {} (the first {k}, and where one of the two is missing). Same as pandas diff({k}).", if k == 1 { "row" } else { "rows" }, if blank == 1 { "row" } else { "rows" }));
        added.push(name);
    }
    lines.extend(said_wrong(&raw.names[c], &wrong));
    lines.push("The rows are taken in the order of the file, and as equally spaced.".into());
    let open = !n.odd.is_empty() || !n.unsure.is_empty();
    let mut all = said_odd(raw, c, &n);
    all.extend(lines);
    let note = format!("columns added to {source}: {}. {total} rows, none left out.", added.join("; "));
    let out = Some(Out { raw: r, note, blocks: false, said: format!("{total} rows, new {}: {}", if added.len() == 1 { "column" } else { "columns" }, added.join(", ")) });
    let (lines, code) = finish(all, raw, 0, open);
    Ok(Report { lines, out, code })
}

/// A moving average or an exponential smoothing of one column, as a new column.
pub fn smooth(raw: &Raw, col: &str, average: Option<usize>, alpha: Option<f64>, span: Option<f64>, center: bool, source: &str) -> Result<Report, String> {
    let c = raw.col(col)?;
    let n = numbers(raw, c);
    if n.v.iter().all(|x| x.is_nan()) {
        return Err(format!("{} holds no numbers", raw.names[c]));
    }
    let total = raw.rows.len();
    let given = usize::from(average.is_some()) + usize::from(alpha.is_some()) + usize::from(span.is_some());
    if given != 1 {
        return Err("give one of --average N (moving average), --alpha A (exponential, A from 0 to 1) or --span N (exponential, A = 2 / (N + 1))".into());
    }
    let mut r = raw.clone();
    let name;
    let mut lines = vec![];
    let mut code = 0;
    let odd = said_odd(raw, c, &n);
    if let Some(w) = average {
        if w < 2 || w > total {
            return Err(format!("--average needs a whole number from 2 to the number of rows, {total}"));
        }
        let v = rolling(&n.v, w, w, center, Stat::Mean);
        name = derived(&raw.names[c], &format!("average {w}{}", if center { " centered" } else { "" }));
        let wrong: Vec<Option<String>> = raw.rows.iter().map(|r| n.wrong(&r[c])).collect();
        push_marked(&mut r, name.clone(), &v, |i| wrong[window_at(i, total, w, center)].iter().flatten().next().cloned())?;
        lines.extend(said_wrong(&raw.names[c], &wrong));
        lines.push(format!("{name}: the mean of {w} rows ({}), blank until {w} numbers are in the window. Same as pandas rolling({w}).mean(){}.", if center { "centred on the row" } else { "this row and the rows above" }, if center { " with center=True" } else { "" }));
    } else {
        let a = match (alpha, span) {
            (Some(a), _) => a,
            (_, Some(s)) => {
                if !(s.is_finite() && s >= 1.) {
                    return Err("--span needs a number of 1 or more".into());
                }
                2. / (s + 1.)
            }
            _ => unreachable!(),
        };
        if !(a > 0. && a <= 1.) {
            return Err("--alpha needs a number above 0 and up to 1".into());
        }
        if n.v.iter().any(|x| x.is_nan()) {
            let mut l = odd;
            l.push(format!("Not checked: {} {} of {} {} blank or no number, and an exponential smoothing needs a number in every row. Fill them with `entropy missing`, then smooth.", n.v.iter().filter(|x| x.is_nan()).count(), if n.v.iter().filter(|x| x.is_nan()).count() == 1 { "cell" } else { "cells" }, raw.names[c], if n.v.iter().filter(|x| x.is_nan()).count() == 1 { "is" } else { "are" }));
            let (lines, code) = finish(l, raw, 5, false);
            return Ok(Report { lines, out: None, code });
        }
        let v = exponential(&n.v, a);
        name = derived(&raw.names[c], &format!("smoothed a={}", num(a)));
        push_column(&mut r, name.clone(), &v)?;
        lines.push(format!("{name}: first row as it is, then a x value + (1 - a) x the row above, with a = {}. Same as pandas ewm(alpha={}, adjust=False).mean().", num(a), num(a)));
    }
    lines.push("The rows are taken in the order of the file, and as equally spaced.".into());
    let open = !n.odd.is_empty() || !n.unsure.is_empty();
    let mut all = odd;
    all.extend(lines);
    let note = format!("column added to {source}: {name}. {total} rows, none left out.");
    let out = Some(Out { raw: r, note, blocks: false, said: format!("{total} rows, new column: {name}") });
    if open {
        code = 5;
    }
    let (lines, code) = finish(all, raw, code, false);
    Ok(Report { lines, out, code })
}

// ---------------------------------------------------------------- 40: Pareto

pub struct Bar {
    pub cause: String,
    pub count: f64,
    /// Cumulative share in percent.
    pub cum: f64,
}

pub struct Pareto {
    pub bars: Vec<Bar>,
    pub total: f64,
    /// How many bars it takes to reach 80 %.
    pub few: usize,
    pub lines: Vec<String>,
    pub code: i32,
}

/// Causes by their count (rows, or the sum of `weight`), most first, equal counts in the order they were first seen, the
/// share that has built up (cumulative percent), and the few that make 80 %. Blank causes are one bar, "(blank)".
pub fn pareto(raw: &Raw, cause: &str, weight: Option<&str>, top: Option<usize>) -> Result<Pareto, String> {
    let c = raw.col(cause)?;
    let w = match weight { Some(w) => Some(raw.col(w)?), None => None };
    let mut order: Vec<String> = vec![];
    let mut sum: HashMap<String, f64> = HashMap::new();
    let mut lines = vec![];
    let mut open = false;
    let mut left = 0usize;
    let counts = w.map(|wc| (wc, numbers(raw, wc)));
    for (i, r) in raw.rows.iter().enumerate() {
        let t = r[c].trim();
        let key = if sheet::nothing(sheet::clean(t)) { "(blank)".to_string() } else { t.to_string() };
        let add = match &counts {
            None => 1.,
            Some((wc, n)) => match n.v[i] {
                v if v >= 0. => v,
                v if v < 0. => return Err(format!("row {} of {} is {}: a count below 0 cannot be a bar", i + 1, raw.names[*wc], num(v))),
                // NaN: blank, no number, or a number that can be read two ways.
                _ => { left += usize::from(n.unsure.binary_search(&i).is_err()); continue }
            },
        };
        if !sum.contains_key(&key) {
            order.push(key.clone());
        }
        *sum.entry(key).or_insert(0.) += add;
    }
    if left > 0 {
        open = true;
        lines.push(format!("Not checked: {left} {} of {} blank or no number, so {} not counted.", if left == 1 { "cell" } else { "cells" }, raw.names[w.unwrap_or(0)], if left == 1 { "it is" } else { "they are" }));
    }
    if let Some(said) = counts.as_ref().and_then(|(wc, n)| said_unsure(raw, *wc, n)) {
        open = true;
        lines.push(said);
    }
    let mut v: Vec<(String, f64)> = order.into_iter().map(|k| { let x = sum[&k]; (k, x) }).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total: f64 = v.iter().map(|x| x.1).sum();
    if !(total > 0.) {
        return Err("there is nothing to count".into());
    }
    if let Some(t) = top && t >= 1 && v.len() > t + 1 {
        let rest: f64 = v[t..].iter().map(|x| x.1).sum();
        let others = v.len() - t;
        v.truncate(t);
        v.push((format!("Other ({others} causes)"), rest));
    }
    let mut run = 0.;
    let bars: Vec<Bar> = v.into_iter().map(|(cause, count)| { run += count; Bar { cause, count, cum: 100. * run / total } }).collect();
    let few = bars.iter().position(|b| b.cum >= 80.).map_or(bars.len(), |p| p + 1);
    if bars.iter().any(|b| b.cause == "(blank)") {
        open = true;
        lines.push("Not checked: some rows have no cause (blank), and they are one bar, \"(blank)\". A cause that is not written down cannot be tackled.".into());
    }
    Ok(Pareto { bars, total, few, lines, code: if open { 5 } else { 0 } })
}

pub fn pareto_svg(p: &Pareto, title: &str) -> String {
    let (w, h, left, top, bottom) = (720., 360., 60., 40., 90.);
    let plot_w = w - left - 60.;
    let plot_h = h - top - bottom;
    let n = p.bars.len().max(1) as f64;
    let step = plot_w / n;
    let max = p.bars.iter().map(|b| b.count).fold(0., f64::max).max(1e-9);
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"11\">\n<title>{}</title>\n<text x=\"{left}\" y=\"20\" font-size=\"14\">{}</text>\n", esc(title), esc(title));
    s += &format!("<line x1=\"{left}\" y1=\"{top}\" x2=\"{left}\" y2=\"{}\" stroke=\"#444\"/>\n<line x1=\"{left}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#444\"/>\n", top + plot_h, top + plot_h, left + plot_w, top + plot_h);
    let mut line = String::new();
    for (i, b) in p.bars.iter().enumerate() {
        let x = left + step * i as f64;
        let bh = plot_h * b.count / max;
        s += &format!("<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#4a78b5\"/>\n", x + step * 0.1, top + plot_h - bh, step * 0.8, bh);
        s += &format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" transform=\"rotate(-40 {:.1} {:.1})\">{}</text>\n", x + step * 0.5, top + plot_h + 14., x + step * 0.5, top + plot_h + 14., esc(&b.cause));
        let (cx, cy) = (x + step * 0.5, top + plot_h * (1. - b.cum / 100.));
        line += &format!("{}{cx:.1},{cy:.1}", if i == 0 { "" } else { " " });
        s += &format!("<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"3\" fill=\"#c0392b\"/>\n");
    }
    s += &format!("<polyline points=\"{line}\" fill=\"none\" stroke=\"#c0392b\"/>\n");
    s += &format!("<line x1=\"{left}\" y1=\"{:.1}\" x2=\"{}\" y2=\"{:.1}\" stroke=\"#999\" stroke-dasharray=\"4\"/>\n<text x=\"{}\" y=\"{:.1}\">80 %</text>\n", top + plot_h * 0.2, left + plot_w, top + plot_h * 0.2, left + plot_w + 4., top + plot_h * 0.2 + 4.);
    s += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>\n<text x=\"{}\" y=\"{}\" text-anchor=\"end\">0</text>\n", left - 4., top + 8., num(max), left - 4., top + plot_h);
    s += "</svg>\n";
    s
}

// ---------------------------------------------------------------- 84: drift and stuck sensors

/// The fewest values from which a drift is looked for.
pub const MOST_DRIFT: usize = 10;

/// A straight line through the values over their row numbers: scipy.stats.linregress. Returns slope, its standard error, the
/// residual standard deviation (n - 2) and the two-sided p-value of the slope.
pub fn line(v: &[f64]) -> (f64, f64, f64, f64) {
    let n = v.len() as f64;
    let xm = (n - 1.) / 2.;
    let ym = v.iter().sum::<f64>() / n;
    let sxx: f64 = (0..v.len()).map(|i| (i as f64 - xm).powi(2)).sum();
    let sxy: f64 = v.iter().enumerate().map(|(i, y)| (i as f64 - xm) * (y - ym)).sum();
    let slope = sxy / sxx;
    let icpt = ym - slope * xm;
    let sse: f64 = v.iter().enumerate().map(|(i, y)| (y - (icpt + slope * i as f64)).powi(2)).sum();
    let resid = (sse / (n - 2.)).sqrt();
    let se = resid / sxx.sqrt();
    let p = if se == 0. { if slope == 0. { 1. } else { 0. } } else { crate::groups::t_luck(slope / se, n - 2.) };
    (slope, se, resid, p)
}

/// Runs of at least `run` readings with exactly the same number, as (first row, last row, value), counted from 0.
pub fn stuck(v: &[f64], run: usize) -> Vec<(usize, usize, f64)> {
    let mut out = vec![];
    let mut i = 0;
    while i < v.len() {
        if !v[i].is_finite() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[i] {
            j += 1;
        }
        if j + 1 - i >= run {
            out.push((i, j, v[i]));
        }
        i = j + 1;
    }
    out
}

pub fn drift(raw: &Raw, col: &str, run: usize) -> Result<Report, String> {
    let c = raw.col(col)?;
    let n = numbers(raw, c);
    if n.v.iter().all(|x| x.is_nan()) {
        return Err(format!("{} holds no numbers", raw.names[c]));
    }
    if run < 2 {
        return Err("--run needs a whole number of 2 or more".into());
    }
    let mut lines = vec![format!("{}: {} rows. The rows are taken in the order of the file, and as equally spaced.", raw.names[c], raw.rows.len())];
    lines.extend(said_odd(raw, c, &n));
    let gaps = n.v.iter().any(|x| x.is_nan());
    if gaps {
        lines.push(format!("Not checked: {} {} blank or no number, and a drift is not looked for in a series with holes, because the rows would no longer be equally spaced. Fill them with `entropy missing` first. A stuck run is still looked for below.", n.v.iter().filter(|x| x.is_nan()).count(), if n.v.iter().filter(|x| x.is_nan()).count() == 1 { "cell is" } else { "cells are" }));
    }
    let mut found = false;
    let mut open = gaps;
    let s = stuck(&n.v, run);
    lines.push(format!("Stuck: {} or more readings in a row with exactly the same number (a blank or no-number cell ends a run).", run));
    if s.is_empty() {
        lines.push("  none.".into());
        if run > n.v.len() {
            lines.push(format!("Not checked: {} rows cannot hold {run} readings in a row, so a stuck sensor would not be seen. Take a smaller --run.", n.v.len()));
            open = true;
        }
    }
    for (a, b, v) in &s {
        found = true;
        lines.push(format!("  rows {} to {}: {} readings, all {}", a + 1, b + 1, b - a + 1, num(*v)));
    }
    if !s.is_empty() {
        lines.push("note: a sensor that rounds to few digits may repeat honestly, and a stuck one repeats too. The raw readings tell them apart.".into());
    }
    if !gaps {
        if n.v.len() < MOST_DRIFT {
            lines.push(format!("Not checked: a drift needs {MOST_DRIFT} readings, and there are {}.", n.v.len()));
            open = true;
        } else {
            let (slope, se, resid, p) = line(&n.v);
            let total = slope * (n.v.len() as f64 - 1.);
            lines.push(format!("Drift: a straight line over the row numbers (scipy.stats.linregress): slope {} per row (standard error {}), {} over the {} rows, noise around the line {}, {}.", num(slope), num(se), num(total), n.v.len(), num(resid), crate::groups::p_value(p)));
            let drifting = p < 0.01 && total.abs() > 2. * resid;
            if drifting {
                found = true;
                lines.push(format!("  DRIFT: the line {} by {}, more than 2 times the noise {}, and a slope that large comes by luck in less than 1 case in 100.", if total > 0. { "rises" } else { "falls" }, num(total.abs()), num(resid)));
            } else {
                lines.push("  no drift: the line moves less than 2 times the noise, or its slope could be luck (p of 0.01 or more).".into());
            }
            lines.push("note: the p-value takes the noise around the line as independent from row to row. A slow wander also looks like a trend.".into());
        }
    }
    let code = if found { 1 } else if open { 5 } else { 0 };
    let (lines, code) = finish(lines, raw, code, false);
    Ok(Report { lines, out: None, code })
}

// ---------------------------------------------------------------- 25: pivot and back

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Agg {
    Sum,
    Mean,
    Count,
    Min,
    Max,
    First,
}

impl Agg {
    pub fn parse(s: &str) -> Result<Agg, String> {
        Ok(match s {
            "sum" => Agg::Sum,
            "mean" => Agg::Mean,
            "count" => Agg::Count,
            "min" => Agg::Min,
            "max" => Agg::Max,
            "first" => Agg::First,
            _ => return Err(format!("the aggregation \"{s}\" is not known. They are sum, mean, count, min, max and first")),
        })
    }
}

fn order_keys(keys: &mut Vec<String>) {
    let nums: Option<Vec<f64>> = keys.iter().map(|k| match cell(k) { Cell::Number(v) => Some(v), _ => None }).collect();
    if let Some(n) = nums {
        let mut z: Vec<(f64, String)> = n.into_iter().zip(keys.drain(..)).collect();
        z.sort_by(|a, b| a.0.total_cmp(&b.0));
        *keys = z.into_iter().map(|x| x.1).collect();
    } else {
        keys.sort();
    }
}

/// Long to wide. `values` None counts rows (a cross-tab, empty combinations are 0). Without `agg` a combination of row and
/// column keys may be in one row only, as in pandas `pivot`. A place with a cell such as null or a dash has that word, whichever way it is
/// summed up: a sum or a first value of the others would hide the reading that went wrong. A count says how many readings there are, so a
/// marked cell is none of them, and that is said on the screen and at the top of the file. A sum, mean, minimum or maximum of a place with a
/// word such as OVER is null.
pub fn pivot(raw: &Raw, rows: &str, cols: &str, values: Option<&str>, agg: Option<Agg>, source: &str) -> Result<Report, String> {
    let rc = raw.cols(rows)?;
    let cc = raw.col(cols)?;
    let vc = match values { Some(v) => Some(raw.col(v)?), None => None };
    if rc.contains(&cc) || vc.is_some_and(|v| v == cc || rc.contains(&v)) {
        return Err("the rows, the columns and the values need three different columns".into());
    }
    let named = agg;
    let agg = match (vc, agg) {
        (None, _) => Agg::Count,
        (Some(_), Some(a)) => a,
        (Some(_), None) => Agg::First,
    };
    let key = |r: &Vec<String>| rc.iter().map(|c| r[*c].trim().to_string()).collect::<Vec<_>>().join("\u{1f}");
    let mut row_keys: Vec<String> = vec![];
    let mut col_keys: Vec<String> = vec![];
    let mut cells: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, r) in raw.rows.iter().enumerate() {
        let (rk, ck) = (key(r), r[cc].trim().to_string());
        if !row_keys.contains(&rk) {
            row_keys.push(rk.clone());
        }
        if !col_keys.contains(&ck) {
            col_keys.push(ck.clone());
        }
        cells.entry((rk, ck)).or_default().push(i);
    }
    let mut lines = vec![];
    let mut open = false;
    if vc.is_some() && named.is_none() && let Some(((rk, ck), ix)) = cells.iter().filter(|(_, v)| v.len() > 1).min_by_key(|(_, v)| v[0]) {
        return Err(format!("{} come in the same place ({} {}, {} {}): a pivot needs one row for each, or an aggregation that is named, --agg sum|mean|count|min|max|first", rows_words(ix), rows, rk.replace('\u{1f}', "/"), cols, ck));
    }
    order_keys(&mut row_keys);
    order_keys(&mut col_keys);
    let mut r = Raw { names: rc.iter().map(|c| raw.names[*c].clone()).collect(), rows: vec![], delim: raw.delim, history: raw.history.clone(), unended: raw.unended };
    // The values keep their unit: "volts (V)" summed by sensor gives "S1 (V)", "S2 (V)". A count of rows has none.
    let unit = vc.filter(|_| agg != Agg::Count).and_then(|v| split_unit(&raw.names[v]).1.map(|x| (x.0, x.1.to_string())));
    for ck in &col_keys {
        let name = if ck.is_empty() { "(blank)".to_string() } else { ck.clone() };
        let name = match &unit {
            Some((open, u)) => format!("{name} {open}{u}{}", if *open == '(' { ')' } else { ']' }),
            None => name,
        };
        if r.names.contains(&name) {
            return Err(format!("the value \"{name}\" would make a column with the name of one of the row columns"));
        }
        r.names.push(name);
    }
    // Read as a column, so that 10.5 says what 10.125 is.
    let read = vc.map(|v| numbers(raw, v));
    for rk in &row_keys {
        let mut row: Vec<String> = rk.split('\u{1f}').map(str::to_string).collect();
        for ck in &col_keys {
            let at = cells.get(&(rk.clone(), ck.clone()));
            let text = match (at, vc) {
                (None, None) => "0".to_string(),
                (None, Some(_)) => String::new(),
                (Some(ix), None) => ix.len().to_string(),
                (Some(ix), Some(v)) => {
                    let n = read.as_ref().expect("the values were read");
                    // Each number with its row: the least and the most are written as their cell has them.
                    let nums: Vec<(f64, usize)> = ix.iter().map(|i| (n.v[*i], *i)).filter(|x| !x.0.is_nan()).collect();
                    let own = |x: Option<&(f64, usize)>| x.map_or(String::new(), |x| n.written(&raw.rows[x.1][v]));
                    let mark = ix.iter().find_map(|i| marked(&raw.rows[*i][v]));
                    let wrong = ix.iter().find_map(|i| n.wrong(&raw.rows[*i][v]));
                    match agg {
                        Agg::Count => ix.iter().filter(|i| !matches!(cell(&raw.rows[**i][v]), Cell::Missing)).count().to_string(),
                        _ if mark.is_some() => mark.unwrap_or_default(),
                        Agg::First => raw.rows[ix[0]][v].trim().to_string(),
                        // A word such as OVER, or a cell that can be two numbers: a result of the other cells would hide it.
                        _ if wrong.is_some() => wrong.unwrap_or_default(),
                        _ if nums.is_empty() => String::new(),
                        Agg::Sum => num(nums.iter().map(|x| x.0).sum()),
                        Agg::Mean => num(nums.iter().map(|x| x.0).sum::<f64>() / nums.len() as f64),
                        Agg::Min => own(nums.iter().min_by(|a, b| a.0.total_cmp(&b.0))),
                        Agg::Max => own(nums.iter().max_by(|a, b| a.0.total_cmp(&b.0))),
                    }
                }
            };
            row.push(text);
        }
        r.rows.push(row);
    }
    // A count and the value itself take the cells as they are, so nothing is left out of them.
    if let (Some(v), Some(n)) = (vc, &read) && !matches!(agg, Agg::Count | Agg::First) && !(n.odd.is_empty() && n.unsure.is_empty()) {
        open = true;
        let odd = n.odd.len();
        if odd > 0 {
            lines.push(format!("Not checked: {odd} {} in {} {} no number. {} in the new table has null, and no result of the other cells.", if odd == 1 { "cell" } else { "cells" }, raw.names[v], if odd == 1 { "is" } else { "are" }, if odd == 1 { "Its place" } else { "Their places" }));
        }
        lines.extend(said_unsure(raw, v, n));
    }
    let (gone, blank): (Vec<usize>, Vec<usize>) = match (vc, &read) {
        (Some(v), Some(n)) => n.missing.iter().partition(|i| marked(&raw.rows[**i][v]).is_some()),
        _ => (vec![], vec![]),
    };
    if let Some(v) = vc && !matches!(agg, Agg::Count | Agg::First) && !blank.is_empty() {
        open = true;
        let n = blank.len();
        lines.push(format!("Not checked: {n} {} in {} {} blank ({}) and left out of the sums, means, minimums and maximums.", if n == 1 { "cell" } else { "cells" }, raw.names[v], if n == 1 { "is" } else { "are" }, rows_words(&blank)));
    }
    // Without a way to sum up that is named, each place has one row and its cell is written as it is.
    let mut hidden = String::new();
    if let Some(v) = vc && named.is_some() && let Some(first) = gone.first() {
        open = true;
        let one = gone.len() == 1;
        let said = format!("{} {} in {} {} that a reading went wrong ({}, the first is {})", gone.len(), if one { "cell" } else { "cells" }, raw.names[v], if one { "says" } else { "say" }, rows_words(&gone), shown(&raw.rows[*first][v]));
        if agg == Agg::Count {
            lines.push(format!("Not checked: {said}. {} not counted: a count here is the number of readings that are there.", if one { "It is" } else { "They are" }));
            hidden = format!(" {said} and {} not counted.", if one { "is" } else { "are" });
        } else {
            lines.push(format!("Not checked: {said}. Its place in the new table has that word, and no {}.", if agg == Agg::First { "first value" } else { "result of the other cells" }));
        }
    }
    let words = match (vc, agg) {
        (None, _) => "cross-tab: the number of rows for each pair (as pandas crosstab), 0 where a pair never comes".to_string(),
        (Some(v), a) => format!("{} of {} for each pair", match a { Agg::Sum => "sum", Agg::Mean => "mean", Agg::Count => "count", Agg::Min => "min", Agg::Max => "max", Agg::First => "the value" }, raw.names[v]),
    };
    let note = format!("{source} turned from long to wide: {} down, {} across, {words}.{hidden}", row_keys.len(), col_keys.len());
    let mut all = vec![format!("{} rows of {} became {} rows by {} columns ({words}).", raw.rows.len(), raw.names.join(", "), row_keys.len(), col_keys.len())];
    all.extend(lines);
    let out = Some(Out { said: format!("{} rows by {} value columns", r.rows.len(), col_keys.len()), raw: r, note, blocks: false });
    let (lines, code) = finish(all, raw, 0, open);
    Ok(Report { lines, out, code })
}

/// Wide to long: every column that is not kept becomes a name and a value, as pandas `melt`. Empty cells and n/a are not rows. A cell such
/// as null or a dash is a row with that word: a reading went wrong there, and without the row nothing would say so.
pub fn unpivot(raw: &Raw, keep: &str, names_to: &str, values_to: &str, source: &str) -> Result<Report, String> {
    let kc = raw.cols(keep)?;
    let rest: Vec<usize> = (0..raw.names.len()).filter(|c| !kc.contains(c)).collect();
    if rest.is_empty() {
        return Err("every column is kept, so there is nothing to turn into rows".into());
    }
    if names_to.eq_ignore_ascii_case(values_to) || kc.iter().any(|c| raw.names[*c].eq_ignore_ascii_case(names_to) || raw.names[*c].eq_ignore_ascii_case(values_to)) {
        return Err("--names and --values need names that no kept column has, and they must differ".into());
    }
    let mut r = Raw { names: kc.iter().map(|c| raw.names[*c].clone()).collect(), rows: vec![], delim: raw.delim, history: raw.history.clone(), unended: raw.unended };
    r.names.push(names_to.to_string());
    // The unit of the columns that become one column stays on it, when they all have the same one. When they do not, the
    // column mixes units, and that is said: each row still says in its name cell which column it came from.
    let units: Vec<Option<(char, String)>> = rest.iter().map(|c| split_unit(&raw.names[*c]).1.map(|x| (x.0, x.1.to_string()))).collect();
    let same_unit = units.iter().all(|u| u.as_ref().map(|x| &x.1) == units[0].as_ref().map(|x| &x.1));
    let mut mixed = None;
    match (&units[0], same_unit) {
        (Some((open, u)), true) if split_unit(values_to).1.is_none() => r.names.push(format!("{values_to} {open}{u}{}", if *open == '(' { ')' } else { ']' })),
        (_, false) => {
            let mut all: Vec<String> = units.iter().map(|u| u.as_ref().map_or("none".to_string(), |x| x.1.clone())).collect();
            all.dedup();
            mixed = Some(format!("Not checked: the columns that became {values_to} have different units ({}), so that column mixes them. The name cell of each row says which column it came from, with its unit.", all.join(", ")));
            r.names.push(values_to.to_string());
        }
        _ => r.names.push(values_to.to_string()),
    }
    let (mut empty, mut marks) = (0usize, 0usize);
    for row in &raw.rows {
        for &c in &rest {
            if marked(&row[c]).is_some() {
                marks += 1;
            } else if matches!(cell(&row[c]), Cell::Missing) {
                empty += 1;
                continue;
            }
            let mut o: Vec<String> = kc.iter().map(|k| row[*k].clone()).collect();
            o.push(raw.names[c].clone());
            o.push(row[c].clone());
            r.rows.push(o);
        }
    }
    let note = format!("{source} turned from wide to long: {} columns became rows. {} rows in, {} out, {empty} empty cells are no rows.", rest.len(), raw.rows.len(), r.rows.len());
    let mut lines = vec![format!("{} rows with {} columns became {} rows ({} of the {} cells were empty and are no rows).", raw.rows.len(), rest.len(), r.rows.len(), empty, raw.rows.len() * rest.len())];
    if marks > 0 {
        lines.push(format!("{marks} {} that a reading went wrong, such as null, NaN or a dash. {} with {}, so that a check of the new table asks for a reason.", if marks == 1 { "cell says" } else { "cells say" }, if marks == 1 { "It stays a row" } else { "They stay rows" }, if marks == 1 { "its word" } else { "their words" }));
    }
    let open = mixed.is_some();
    lines.extend(mixed);
    let out = Some(Out { said: format!("{} rows", r.rows.len()), raw: r, note, blocks: false });
    let (lines, code) = finish(lines, raw, 0, open);
    Ok(Report { lines, out, code })
}
