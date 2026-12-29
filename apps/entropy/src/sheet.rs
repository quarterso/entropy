//! A table of measurements: read from a text file as instruments and programs write them, with titles above the
//! header, a row of units below it, commas or points in the numbers.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Cells {
    /// NaN where there is nothing.
    Numbers(Vec<f64>),
    /// For each row its place in the words. The first word is empty.
    Words { rows: Vec<u32>, words: Vec<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub unit: String,
    pub cells: Cells,
    /// Cells that have something in them and are no number, in a column of numbers.
    pub odd: usize,
    /// It was dates, and is now the seconds since the first row.
    pub dates: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub columns: Vec<Column>,
    pub rows: usize,
    /// What the reader did that a person should know.
    pub notes: Vec<String>,
    /// Lines with another number of cells than the names, which were not read, and the first of them, counted from 1.
    pub skipped: usize,
    pub first_skipped: usize,
    /// Rows at the end were not read: the file has more than the reader takes. Checks say nothing of them.
    pub cut: bool,
    /// The file ends without a line end right after a number: the last number may be cut (12.5 written, 12 kept). The column and
    /// the row, counted from 1. Nothing can tell the two apart, so what stands there is not vouched for.
    pub torn: Option<(String, usize)>,
    /// For each column of dates: the seconds since 1970 of its first date. The column itself counts from there.
    pub starts: Vec<(String, f64)>,
    /// In columns of numbers and dates, the cells whose text says more than the number, by the column and the row: what
    /// is no number (<0.5), leading zeros (00123), more digits than a number holds. An export writes them as they were. Also 1E3,
    /// which is a number to an export and a name to [`Sheet::written`].
    pub kept: HashMap<String, HashMap<usize, String>>,
    /// Columns of whole numbers and exact decimals of a typed file (Parquet, SQLite, JSON) with more digits than a number holds, such as
    /// nanoseconds since 1970. They are numbers here, to draw and to judge, and `kept` has the text of every cell that is not
    /// exactly its number: nothing of them is merged.
    pub exact: Vec<String>,
    /// In columns of numbers where a cell ends with a zero after its decimal sign (1.10): how many decimals each row was written with,
    /// or [`NO_PLACES`]. Its number is 1.1, which is another serial. [`Sheet::written`] asks this.
    pub places: HashMap<String, Vec<u8>>,
    /// The columns of numbers that are versions, see [`Versions`]: a question, a join and an export have them as text, as the file does.
    pub versions: Vec<String>,
    /// The columns of numbers that may be versions, and nothing says so: 1.1 and 1.10 both stand in them, or the name can mean a version. They are
    /// numbers, and an answer over them says that.
    pub unsure_versions: Vec<String>,
    /// In columns of numbers and dates, what stands in the blank cells that are neither empty nor n/a: for each row 0, or the place of its
    /// text in `MARKS`, or `UNKNOWN` or `SOME_NAN`. A column without such a cell is not in here, and rows past the end of the list have
    /// none. [`Sheet::blank_words`] says it in words. An empty cell is a reading that was not taken, and NaN may be one that went wrong.
    /// n/a is `NOT_TAKEN`: it counts as an empty cell everywhere, and only [`Sheet::says_none`] tells the two apart.
    pub blanks: HashMap<String, Vec<u8>>,
    /// Lines with nothing in them that are no rows of the table: those between two rows, and in a text file also lines of separators under
    /// the last row. They count from 1 at the top of the file, as the rows of a workbook do.
    pub empty_lines: Vec<usize>,
    /// The file begins with a line that Entropy wrote when it left out or filled in rows (see `tidy`): what was done, in its words.
    pub changed: Option<String>,
    /// Names that stood twice in the file: the first, and what the reader called the later one (`x` and `x 2`).
    pub renamed: Vec<(String, String)>,
    /// The line of a text file, counted from 1, that stands right under the names and was taken as their units, and not as a row.
    pub unit_line: Option<usize>,
    /// The unit in the heading of a column, where `Column::unit` is another one: a date is in s, "-" is no unit, and a column of percentages
    /// in a workbook is in %. Empty for such a column whose heading gives none. By the name.
    pub headed: HashMap<String, String>,
    /// Columns of numbers in which "1,250" or "1.250" was read one way though no cell of the column settles it: the note that says so. The
    /// numbers may be a thousand times too small or too large, so nothing is judged on them, see [`Sheet::doubt_words`]. Also a column of a
    /// workbook with cells such as 5% beside plain numbers, or under another unit.
    pub doubts: HashMap<String, String>,
    /// For the columns of `doubts`: by how much the numbers are to be multiplied for the other reading, 1000 or 0.001.
    pub other_way: HashMap<String, f64>,
    /// For a table that was read as a list: why it may not be the whole file, in words. Nothing is judged on such a table.
    pub damage: Vec<String>,
    /// The sheet of a workbook or the table of a database that this is. Empty for a file that holds one table.
    pub table: String,
    /// The others of the same file, which are not in here. A check says that it did not look at them.
    pub others: Vec<String>,
    /// A person named this one with --sheet. Otherwise it is the first.
    pub chosen: bool,
    /// Why a person wants this table judged although Entropy changed it, as typed behind --allow-changed. Empty: nobody did.
    pub allowed: String,
}

/// What is said of a column of dates whose order of day and month nothing settles, after its name.
const MONTH_FIRST: &str = ": dates such as 03/04/2026 or 03-04-2026 were read month first (March 4). No date in the column has a day over 12 that would settle it.";

/// The same where dates of the column can only be read one way and others only the other way.
const TWO_ORDERS: &str = ": some dates can only have the day first (13/04/2026) and others only the month (04/13/2026). All were read month first, and those that cannot be were not read.";

/// In the notes of `Sheet::doubts` about a column with cells that are percentages, and only there.
pub(crate) const PERCENTAGES: &str = "(5% is read as 0.05)";

/// For a cell whose decimals cannot be written again: it has a power of ten, more digits than a number holds, or no number.
pub(crate) const NO_PLACES: u8 = 255;

/// The texts of a blank cell that is neither empty nor n/a, for `Sheet::blanks`. The first place is for all the others.
const MARKS: [&str; 10] = ["", "-", "--", "NA", "null", "NULL", "None", "NaN", "nan", "NAN"];
/// The place of NaN in `MARKS`.
const NAN: u8 = 7;
/// A cell that says n/a. It is as blank as an empty one, but somebody wrote it.
const NOT_TAKEN: u8 = 253;
/// A blank cell in the answer to a query: the engine gives one for an empty cell, for NaN and for a word such as OVER alike.
#[cfg(feature = "sql")]
const UNKNOWN: u8 = 254;
/// A blank cell in a column of a file that has both empty cells and NaN, where it is not known which one this is.
#[cfg(feature = "sql")]
const SOME_NAN: u8 = 255;

/// The most columns that are read: a file with more is no table of measurements, and each column costs.
const MOST_COLUMNS: usize = 20_000;

/// The most rows that are read.
const MOST: usize = 50_000_000;

impl Column {
    pub fn numbers(&self) -> Option<&[f64]> {
        if let Cells::Numbers(v) = &self.cells { Some(v) } else { None }
    }

    /// What stands in a row. A number is written in full, never rounded or in powers of ten: serials, parts and units are
    /// told apart by these words.
    pub fn text(&self, row: usize) -> String {
        match &self.cells {
            Cells::Numbers(v) => v.get(row).filter(|x| !x.is_nan()).map(|x| x.to_string()).unwrap_or_default(),
            Cells::Words { rows, words } => rows.get(row).and_then(|w| words.get(*w as usize)).cloned().unwrap_or_default(),
        }
    }

    /// Why the rows cannot be told apart by their numbers: from 9007199254740992 (2 to the 53) a whole number is not kept to
    /// its last digit, so two serials can be read as one. None for words and for shorter numbers.
    pub fn merged(&self) -> Option<String> {
        self.numbers()?.iter().any(|x| x.abs() >= 9_007_199_254_740_992.).then(|| format!("{} holds numbers too long to tell apart (9007199254740992 or more). Put a letter before each one, such as SN, so that they are read as words", self.name))
    }
}

/// A heading as its name and its unit: "Q1 (degC)" and "Q1 [degC]" are Q1 in degC. One without a unit has an empty one.
pub fn unit_apart(heading: &str) -> (&str, &str) {
    let h = heading.trim();
    match h.rfind(['(', '[']).filter(|i| *i > 0 && h.ends_with([')', ']'])) {
        Some(i) => (h[..i].trim(), h[i + 1..h.len() - 1].trim()),
        None => (h, ""),
    }
}

/// Which headings of a table keep their unit in the name: those that are one name without it, such as "Q1 (degC)" and "Q1 (K)". As
/// Q1 and Q1 2 nobody could name one of them. "Force (N) (filtered)" beside "Force (N)" keeps it too: its name would be the heading of the
/// other column. A heading that stands twice as it is stays a repeated name.
pub(crate) fn keep_whole<S: AsRef<str>>(headings: &[S]) -> Vec<bool> {
    let apart: Vec<(String, &str)> = headings.iter().map(|h| unit_apart(h.as_ref())).map(|(n, u)| (n.to_lowercase(), if u == "-" { "" } else { u })).collect();
    let mut units: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    apart.iter().for_each(|(n, u)| *units.entry(n.as_str()).or_default().entry(*u).or_default() += 1);
    let all: std::collections::HashSet<String> = headings.iter().map(|h| h.as_ref().trim().to_lowercase()).collect();
    apart.iter().map(|(n, u)| !u.is_empty() && (units[n.as_str()].len() > 1 && units[n.as_str()][u] == 1 || n.ends_with([')', ']']) && all.contains(n))).collect()
}

/// A number with no more digits than say something.
pub fn short(v: f64) -> String {
    let a = v.abs();
    if v == v.trunc() && a < 1e15 {
        return format!("{v:.0}");
    }
    if !(1e-4..1e9).contains(&a) {
        return format!("{v:.5e}");
    }
    let s = format!("{v:.*}", (6 - a.log10().floor() as i32).clamp(0, 10) as usize);
    // Only zeros after the point say nothing.
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// One line taken apart. Quotes hold what they enclose together. Several spaces are one separator, and those at the ends are none:
/// a program that writes a fixed width puts them before a short number, and " 9.0 10.0" below "10.0  5.0" gave 9.0 to the
/// second column.
pub(crate) fn split<'a>(l: &'a str, by: u8, out: &mut Vec<&'a str>) {
    out.clear();
    let l = if by == b' ' { l.trim_matches(' ') } else { l };
    let (b, mut from, mut quoted) = (l.as_bytes(), 0, false);
    for (i, c) in b.iter().enumerate() {
        if *c == b'"' {
            quoted = !quoted;
        } else if *c == by && !quoted {
            if by != b' ' || i > from {
                out.push(&l[from..i]);
            }
            from = i + 1;
        }
    }
    out.push(&l[from..]);
}

/// What a file is when it is plainly no table, said before anything is guessed from its lines.
pub(crate) fn no_table(bytes: &[u8]) -> Option<&'static str> {
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if body.iter().all(u8::is_ascii_whitespace) {
        return Some("the file is empty");
    }
    // The container of Excel before 2007, and of a workbook with a password.
    if body.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Some("it is password protected or in the old .xls format. Open it in Excel and save it as .xlsx without a password");
    }
    body.starts_with(b"%PDF-").then_some("it is a PDF, not a table. Export the numbers as CSV or Excel, and open that file")
}

pub(crate) fn clean(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s).trim()
}

pub(crate) fn nothing(s: &str) -> bool {
    no_value(s) || matches!(s, "-" | "--" | "NA" | "null" | "NULL" | "None") || s.eq_ignore_ascii_case("nan")
}

/// An empty cell, or n/a in any case, also as Excel writes it. Nothing else says plainly that no reading was taken.
pub(crate) fn no_value(s: &str) -> bool {
    s.is_empty() || s.eq_ignore_ascii_case("n/a") || s.eq_ignore_ascii_case("#n/a")
}

/// The place in `MARKS` of a blank cell that is neither empty nor n/a. 0 for every other cell.
pub(crate) fn mark(s: &str) -> u8 {
    if no_value(s) || !nothing(s) { 0 } else { MARKS.iter().position(|m| *m == s).map_or(NAN, |i| i as u8) }
}

/// [`mark`], and `NOT_TAKEN` for a cell that says n/a.
pub(crate) fn mark_or_none(s: &str) -> u8 {
    if !s.is_empty() && no_value(s) { NOT_TAKEN } else { mark(s) }
}

/// Keeps the marks of a column. Two columns of one name share theirs, so that none of them is lost.
pub(crate) fn keep_marks(all: &mut HashMap<String, Vec<u8>>, name: &str, marks: Vec<u8>) {
    if marks.iter().all(|m| *m == 0) {
        return;
    }
    let of = all.entry(name.to_string()).or_default();
    if of.len() < marks.len() {
        of.resize(marks.len(), 0);
    }
    of.iter_mut().zip(marks).filter(|x| *x.0 == 0 || *x.0 == NOT_TAKEN && x.1 != 0).for_each(|(a, b)| *a = b);
}

/// What one cell says as a number, before the rest of its column is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Reading {
    No,
    /// No comma and no point, or only spaces between groups of three.
    Plain(f64),
    /// The cell itself shows which sign is the decimal one: "1,5", "1,234.5", "1.234.567", "0,250".
    Settled(f64, char),
    /// "1,250" or "1.250": one sign before three digits. It is 1250 when the sign groups the digits, and 1.25 when it is
    /// the decimal sign. The sign, then the two readings.
    Unsure(char, f64, f64),
}

/// Which sign stands before the decimals in the cells of a column that can be read two ways, "1,250" and "1.250" (`sign` is the
/// one that they have), and whether that has to be said because the file does not settle it. None: nothing says it, and such a
/// cell is not read. Both readers of text tables ask this, the one of the window and the one of the tidying commands.
///
/// `own` counts the cells of the column that show a comma before the decimals and those that show a point, and `file` counts the
/// same over all columns of numbers. A column that shows both settles nothing. A comma between the cells speaks for the point.
/// Semicolons stand between the cells because the comma is taken for the decimals, so there a comma is the decimal sign, also
/// beside a column of steps or versions (1.1). They say nothing of a point: many instruments write semicolons and points.
pub(crate) fn decimal(own: (usize, usize), file: (usize, usize), by: u8, sign: char) -> Option<(char, bool)> {
    let one = |n: (usize, usize)| match n { (k, 0) if k > 0 => Some(','), (0, p) if p > 0 => Some('.'), _ => None };
    if own != (0, 0) {
        return one(own).map(|d| (d, false));
    }
    match (one(file), by) {
        (shown, b';') if sign == ',' => Some((',', shown != Some(','))),
        // Two columns of a file with commas: "2,5" in quotes, and 1.250. The point may group the digits, or "2,5" may be a list.
        (Some(','), b',') if sign == '.' => None,
        // The same doubt the other way round: "1,250" beside "2,5", which may be two pins.
        (Some(','), b',') => Some((',', true)),
        (Some(d), _) => Some((d, false)),
        (None, b',') => Some(('.', sign == ',')),
        _ => None,
    }
}

const SPACES: [char; 3] = [' ', '\u{a0}', '\u{202f}'];

pub(crate) fn reading(s: &str) -> Reading {
    let fin = |v: Option<f64>| v.filter(|x| x.is_finite());
    let (commas, points) = (s.matches(',').count(), s.matches('.').count());
    // With `dec` as the decimal sign: the digits may be grouped by the other sign or by spaces.
    let read = |dec: char| {
        let other = if dec == ',' { '.' } else { ',' };
        let signs = [other, SPACES[0], SPACES[1], SPACES[2]];
        fin(grouped(s, dec, &signs).or_else(|| (!s.contains(other) && !s.contains(SPACES)).then(|| s.replacen(dec, ".", 1).parse().ok()).flatten()))
    };
    let settled = |dec: char| read(dec).map_or(Reading::No, |v| Reading::Settled(v, dec));
    match (commas, points) {
        (0, 0) => fin(s.parse().ok()).or_else(|| fin(grouped(s, '.', &SPACES))).map_or(Reading::No, Reading::Plain),
        (c, p) if c > 0 && p > 0 => settled(if s.rfind('.') > s.rfind(',') { '.' } else { ',' }),
        (1, 0) | (0, 1) => {
            let sign = if commas == 1 { ',' } else { '.' };
            let body = s.strip_prefix(['-', '+']).unwrap_or(s);
            let (a, b) = body.split_once(sign).unwrap_or((body, ""));
            let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            // A group of three after a whole part of one to three digits that does not begin with 0.
            if digits(a) && a.len() <= 3 && !a.starts_with('0') && b.len() == 3 && digits(b) {
                let minus = if s.starts_with('-') { "-" } else { "" };
                match (format!("{minus}{a}{b}").parse(), format!("{minus}{a}.{b}").parse()) {
                    (Ok(g), Ok(d)) => Reading::Unsure(sign, g, d),
                    _ => Reading::No,
                }
            } else {
                settled(sign)
            }
        }
        // One sign many times only groups the digits.
        _ => settled(if commas > 1 { '.' } else { ',' }),
    }
}

/// A number, for finding the table and the kind of a column: an unsure cell is read with the decimal sign that the
/// separator suggests (`comma`). The values themselves are read by column, in [`Sheet::read`].
fn number(s: &str, comma: bool) -> Option<f64> {
    match reading(s) {
        Reading::No => None,
        Reading::Plain(v) | Reading::Settled(v, _) => Some(v),
        Reading::Unsure(sign, g, d) => Some(if (sign == ',') == comma { d } else { g }),
    }
}

/// A number whose whole part is cut into groups of three digits by one of `signs`, with `point` before its fraction.
/// None unless every group after the first has three digits, so "1,5" is no grouped number.
fn grouped(s: &str, point: char, signs: &[char]) -> Option<f64> {
    let (whole, part) = s.rsplit_once(point).unwrap_or((s, ""));
    let (sign, whole) = match whole.strip_prefix(['-', '+']) { Some(w) => (&s[..1], w), None => ("", whole) };
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(signs);
    let first = groups.next()?;
    let rest: Vec<&str> = groups.collect();
    if rest.is_empty() || !digits(first) || first.len() > 3 || !rest.iter().all(|g| g.len() == 3 && digits(g)) || !(part.is_empty() || digits(part)) {
        return None;
    }
    format!("{sign}{first}{}.{part}0", rest.concat()).parse().ok()
}

/// Whether a number begins with a zero that a number does not need, as a serial or a part number does (00123).
pub(crate) fn zero_first(s: &str) -> bool {
    let d = s.strip_prefix(['-', '+']).unwrap_or(s);
    d.len() > 1 && d.starts_with('0') && d.as_bytes()[1].is_ascii_digit()
}

/// Whether the text of a number says more than the number does: it begins with a zero, as a serial number does, or it
/// has more digits than are kept.
fn says_more(s: &str) -> bool {
    let d = s.strip_prefix(['-', '+']).unwrap_or(s);
    zero_first(s) || d.len() > 15 && d.bytes().all(|b| b.is_ascii_digit())
}

/// How many decimals a cell has when `dec` is its decimal sign, see [`Sheet::places`].
pub(crate) fn places(s: &str, dec: char) -> u8 {
    let part = s.rsplit_once(dec).map_or("", |x| x.1);
    if s.contains(['e', 'E']) || part.len() > 15 || !part.bytes().all(|b| b.is_ascii_digit()) { NO_PLACES } else { part.len() as u8 }
}

/// Whether a whole number is written with a power of ten and no more (1E3). In a column of serials that is a name, and not 1000.
fn power(s: &str) -> bool {
    s.split_once(['e', 'E']).is_some_and(|(a, b)| [a, b].iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
}

/// Whether a cell is a code of digits that begins with a zero (00123). An instrument that writes a fixed width also pads its
/// numbers, and those have decimals or a sign (007.250, +00012): they are measurements.
pub(crate) fn padded(s: &str) -> bool {
    s.len() > 1 && s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

/// Whether a cell that was kept is a name of digits: see [`padded`], or one with more digits than a number holds.
fn code(s: &str) -> bool {
    padded(s) || { let d = s.strip_prefix(['-', '+']).unwrap_or(s); d.len() > 15 && d.bytes().all(|b| b.is_ascii_digit()) }
}

/// The digits of a number as its cell has them, every one, with a point before the decimals and nothing between groups.
/// `dec` is the sign that the cell has before its decimals.
pub(crate) fn own_digits(s: &str, dec: char) -> String {
    let other = if dec == ',' { '.' } else { ',' };
    s.chars().filter(|c| *c != other && !SPACES.contains(c)).map(|c| if c == dec { '.' } else { c }).collect()
}

/// Whether a time says its zone. Its number is the time in UTC, so only its text keeps what the file said.
fn zoned(s: &str) -> bool {
    s.ends_with('Z') || s.split_once(['T', ' ']).is_some_and(|(_, t)| t.contains(['+', '-']))
}

/// Whether a time says that it is UTC: `Z`, or an offset of nothing. Its number is then the time as it was written.
#[cfg(feature = "sql")]
fn in_utc(s: &str) -> bool {
    match s.split_once(['T', ' ']).and_then(|(_, t)| t.split_once(['+', '-'])) {
        Some((_, off)) => off.trim_end_matches('Z').bytes().all(|b| b == b'0' || b == b':'),
        None => s.ends_with('Z'),
    }
}

/// The time at a second since 1970, as a file writes it.
#[cfg(feature = "sql")]
fn time_of(at: f64) -> String {
    chrono::DateTime::from_timestamp_micros((at * 1e6).round() as i64).map_or_else(String::new, |d| d.naive_utc().format("%Y-%m-%dT%H:%M:%S%.f").to_string())
}

/// Whether a cell is a unit that test benches and instruments write above their numbers, with or without brackets.
fn is_unit(s: &str) -> bool {
    matches!(s.trim_matches(['(', ')', '[', ']']), "s" | "ms" | "us" | "V" | "mV" | "A" | "mA" | "N" | "Nm" | "Pa" | "kPa" | "bar" | "C" | "°C" | "K" | "Hz" | "rpm" | "m" | "mm" | "m/s" | "deg" | "g" | "W" | "%" | "-"
        // Imperial units, and more of the metric ones that test benches write.
        | "psi" | "lbf" | "lb" | "in" | "ft" | "°F" | "kg" | "kN" | "kNm" | "MPa" | "hPa" | "mbar" | "kHz" | "MHz" | "µs" | "ns" | "µm" | "um" | "cm" | "µA" | "uA" | "mW" | "kW" | "kV" | "Ohm" | "Ω" | "min" | "dB" | "l/min" | "mm/s" | "km/h" | "mph" | "ppm")
}

/// Whether a cell says that nothing stands there, in any spelling: NA, n/a, nan, null, none or a dash. That is never a unit. nA is one.
pub(crate) fn says_nothing(s: &str) -> bool {
    let bare: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '[' | ']' | '.')).collect();
    let dash = |c: char| matches!(c, '-' | '\u{2012}'..='\u{2015}' | '\u{2212}');
    bare != "nA" && (matches!(bare.to_lowercase().as_str(), "na" | "n/a" | "#n/a" | "nan" | "null" | "none") || !bare.is_empty() && bare.chars().all(dash))
}

/// Whether a cell of a row of units is one, also one that is written out as some scopes write it (Second, Volt), and any other that a row of a
/// table can give: degC, Vdc, dBV. In the case that it has: kPa is one, and KPA is none. One letter that [`is_unit`] does not have (T, F) is none.
fn unit_cell(s: &str) -> bool {
    let bare = s.trim_matches(['(', ')', '[', ']']);
    !says_nothing(s) && (is_unit(s) || bare.chars().count() > 1 && crate::mixed::in_row_as_written(bare))
}

/// [`unit_cell`] for a heading or a word of a command, in which KPA is kPa.
pub(crate) fn unit_in_any_case(s: &str) -> bool {
    let bare = s.trim_matches(['(', ')', '[', ']']);
    !says_nothing(s) && (is_unit(s) || bare.chars().count() > 1 && crate::mixed::in_row(bare).is_some())
}

/// Words that a scope writes in its row of units over a column that only counts the readings.
fn counts(s: &str) -> bool {
    matches!(s.to_lowercase().as_str(), "sequence" | "seq" | "index" | "sample" | "samples" | "point" | "points")
}

/// Whether the row right under the names is a row of units: one cell at least is a unit over numbers or times, and each other one is a unit, empty, or
/// a word such as Sequence. A number may stand in it where nothing is in the rows below, as the start and the step of a scope do. NA may stand in it
/// beside a unit of more than one letter: K and NA can be a part and a reading that is missing. `under` are those rows.
fn unit_row(row: &[String], names: &[String], under: &[Vec<String>], comma: bool) -> bool {
    let read = |s: &str| number(s, comma).is_some();
    let below = |k: usize| under.iter().map(move |r| r[k].as_str()).filter(|s| !nothing(s));
    let numbers = |k: usize| below(k).any(|s| read(s) || s.starts_with(|c: char| c.is_ascii_digit()));
    let long = row.iter().enumerate().any(|(k, s)| s.chars().count() > 1 && unit_cell(s) && numbers(k));
    let fits = |k: usize, s: &str| if unit_cell(s) { !names[k].is_empty() && (numbers(k) || below(k).next().is_none()) } else { s.is_empty() || s == "-" || long && says_nothing(s) || counts(s) || read(s) && below(k).next().is_none() };
    names.iter().any(|n| !nothing(n) && !read(n)) && row.iter().enumerate().all(|(k, s)| fits(k, s)) && row.iter().enumerate().any(|(k, s)| unit_cell(s) && numbers(k))
}

/// Whether a cell of a row of units only counts, or is a setting of the scope: neither is a unit.
fn no_unit(s: &str, comma: bool) -> bool {
    counts(s) || number(s, comma).is_some()
}

/// Whether a cell of a row of units says that the column has none, as NA does. A dash is kept: it says that the numbers have no unit.
fn none_given(s: &str) -> bool {
    says_nothing(s) && s.trim_matches(['(', ')', '[', ']']) != "-"
}

/// The units in the row right under the names, one for each column and empty where it gives none. None when it is no such row: see
/// [`unit_row`]. The reader of workbooks asks this, so that a sheet has the units that its CSV has.
pub(crate) fn units_under(row: &[String], names: &[String], under: &[Vec<String>]) -> Option<Vec<String>> {
    unit_row(row, names, under, false).then(|| row.iter().map(|s| if no_unit(s, false) || none_given(s) { String::new() } else { s.trim_matches(['(', ')', '[', ']']).to_string() }).collect())
}

/// Finds the columns of numbers whose text says more than the number: 1.10 is another revision than 1.1. A column is one where its name says so,
/// see [`crate::lists::version_word`], and a cell such as 1.10 ends in a zero that the number does not have. A whole number says nothing: 2 and
/// 2.0 are one. A number below zero or a power of ten is no version. Where the name leaves it open, the numbers stay numbers and that is said.
pub(crate) struct Versions {
    named: bool,
    /// The name has a word such as release or sn, which can be a version and a measured value.
    hinted: bool,
    open: bool,
    zero: bool,
    both: bool,
    seen: HashMap<u64, u8>,
}

impl Versions {
    /// More different numbers than this are readings.
    const MOST: usize = 10_000;

    /// `unit` is the one of the heading.
    pub fn of(name: &str, unit: &str) -> Versions {
        let named = crate::lists::version_word(name, unit).is_some();
        let hinted = !named && crate::lists::version_in_doubt(name, unit);
        Versions { named, hinted, open: named || hinted || matches!(unit, "" | "-") && !crate::lists::is_measured(name), zero: false, both: false, seen: HashMap::new() }
    }

    /// Takes a number as a cell has it, with `places` decimals. False when the column can be none of versions any more.
    pub fn add(&mut self, x: f64, places: u8) -> bool {
        if !self.open || x < 0. || places == NO_PLACES {
            self.open = false;
            self.seen = HashMap::new();
            return false;
        }
        if places > 0 && x.fract() != 0. {
            if self.seen.len() <= Versions::MOST {
                self.both |= *self.seen.entry(x.to_bits()).or_insert(places) != places;
            }
            self.zero |= (self.named || self.hinted) && !self.zero && format!("{x:.*}", usize::from(places)).ends_with('0');
        }
        true
    }

    /// Whether the column is text.
    pub fn text(&self) -> bool {
        self.open && self.named && self.zero
    }

    /// Whether the column may be one of versions and stays numbers all the same.
    pub fn unsure(&self) -> bool {
        self.open && !self.named && (self.zero || self.both && self.seen.len() <= Versions::MOST)
    }
}

fn too_wide(wide: usize) -> String {
    format!("the table has {wide} columns, and Entropy reads at most {MOST_COLUMNS}")
}

/// What is said of a file that [`one_column`] cannot settle.
const ONE_OR_TWO: &str = "The lines of this file, such as 10,25, can be one column of numbers with a decimal comma or two columns of whole numbers. They were read as two columns.";

/// Whether lines that a comma cuts in two are one column of numbers with a decimal comma, as Excel with German settings writes it: one name
/// over lines such as 10,02. None: the lines are something else, or no single name stands above them. False: nothing settles it.
fn one_column(first: &[&str]) -> Option<bool> {
    // What stands before and behind the comma. A whole number alone has nothing behind it.
    fn cut(l: &str) -> Option<(&str, Option<&str>)> {
        let s = l.trim();
        let (a, b) = s.split_once(',').map_or((s, None), |(a, b)| (a, Some(b)));
        let bare = a.strip_prefix(['-', '+']).unwrap_or(a);
        let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
        // 1.234,5 as German settings write it, with a point between the thousands.
        let grouped = bare.split_once('.').is_some_and(|(x, rest)| matches!(x.len(), 1..=3) && digits(x) && rest.split('.').all(|g| g.len() == 3 && digits(g)));
        (!bare.is_empty() && (digits(bare) || grouped) && !zero_first(bare) && b.is_none_or(|b| {
            // 1,02E+01 has its power behind the digits.
            let (d, power) = b.split_once(['e', 'E']).map_or((b, None), |(d, p)| (d, Some(p.strip_prefix(['-', '+']).unwrap_or(p))));
            digits(d) && power.is_none_or(|p| !p.is_empty() && digits(p))
        })).then_some((a, b))
    }
    let start = first.iter().position(|l| cut(l).is_some_and(|c| c.1.is_some()))?;
    let at = (0..start).rev().find(|i| !nothing(first[*i].trim()) && cut(first[*i]).is_none())?;
    let name = clean(first[at]);
    let two = name.split_once(',');
    if name.starts_with('#') || two.is_some_and(|t| t.1.contains(',')) {
        return None;
    }
    let rows: Vec<(&str, Option<&str>)> = first[at + 1..].iter().filter(|l| !nothing(l.trim())).map(|l| cut(l)).collect::<Option<_>>()?;
    let (_, before) = rows.split_last()?;
    // "3," is a row of two columns with a blank cell. At the end of a file it can also be a number that was cut.
    if before.iter().any(|r| r.1 == Some("")) {
        return None;
    }
    // 1, 2, 3 before the comma can count the rows of two columns.
    let whole = |r: &(&str, Option<&str>)| r.0.parse::<i64>().ok();
    let counts = rows.len() > 1 && rows.windows(2).all(|w| whole(&w[0]).and_then(|n| n.checked_add(1)) == whole(&w[1]));
    // 0, 5, 10 or 0, 0, 1, 1 or up and down again in even steps can be the axis of a curve. Two lines show nothing.
    let axis = rows.len() < 3 || rows.iter().map(whole).collect::<Option<Vec<i64>>>().is_none_or(|v| {
        let steps: Vec<i128> = v.windows(2).map(|w| i128::from(w[1]) - i128::from(w[0])).collect();
        let even = steps.iter().all(|s| *s != 0 && s.abs() == steps[0].abs()) && v.iter().any(|n| *n != v[0] && *n != v[1]);
        steps.iter().any(|s| *s != 0) && (steps.iter().all(|s| *s >= 0) || steps.iter().all(|s| *s <= 0) || even)
    });
    let named = name.contains(char::is_alphabetic) && first[..=at].iter().all(|l| number(clean(l), true).is_none());
    // No whole number is written as 02. A line with one number is no row of two columns. A name with a unit is one of a column, and no title.
    // Such a line above all the others can say how many follow, and a unit does not tell the values of a curve from decimals.
    let zero = rows.iter().any(|r| r.1.is_some_and(|b| b.starts_with('0') && b[1..].starts_with(|c: char| c.is_ascii_digit())));
    // "Durchmesser, mm" is one name with its unit, "t,V" and "x,y" are two names. Where the two cannot be told apart, nothing is judged.
    if let Some((n, u)) = two {
        let (space, u) = (u.starts_with(' '), u.trim());
        // "hour,minute" are two units, so they are two names.
        if !space && unit_cell(n.trim()) && n.trim().chars().count() > 1 {
            return None;
        }
        let long = n.trim().chars().count() > 2 || u.chars().count() > 1;
        return (zero && space || (unit_cell(u) || u == "°") && (zero || space || long && !axis)).then_some(false);
    }
    let alone = before.iter().skip_while(|r| r.1.is_none()).any(|r| r.1.is_none());
    let shown = zero || alone || !axis && (unit_cell(unit_apart(name).1) || at > 0 && unit_cell(name));
    // 1.234,5 can be 1234.5, or 1.234 beside 5. 1,2E+01 can be 12, or 1 beside 20.
    Some(named && shown && !counts && !rows.iter().any(|r| r.0.contains('.') || r.1.is_some_and(|b| b.contains(['e', 'E']))))
}

/// Finds the table in a text: the separator, how many columns, the first line of numbers, the names and the units. What
/// stands above is noted in `sheet`.
#[allow(clippy::type_complexity)]
fn header(text: &str, sheet: &mut Sheet) -> Result<(u8, usize, usize, Vec<String>, Vec<String>), String> {
    let changed: Vec<&str> = text.lines().take_while(|l| l.starts_with('#')).filter_map(|l| l.strip_prefix(crate::tidy::CHANGED)).map(str::trim).collect();
    let first: Vec<&str> = text.lines().take(200).collect();
    // The separator is the one that cuts most lines into the same number of pieces, and more than one.
    let mut cut = vec![];
    let (by, wide, alike) = [b'\t', b';', b',', b'|', b' '].into_iter().map(|by| {
        let mut counts: HashMap<usize, usize> = HashMap::new();
        first.iter().filter(|l| !l.trim().is_empty()).for_each(|l| {
            split(l, by, &mut cut);
            *counts.entry(cut.len()).or_default() += 1;
        });
        let best = counts.into_iter().filter(|c| c.0 > 1).max_by_key(|c| (c.1, c.0)).unwrap_or((1, 0));
        (by, best.0, best.1)
    // Of two that cut as many, the one that is named first: a comma or a space is more often part of a cell.
    }).rev().max_by_key(|x| x.2).filter(|x| x.2 > 0).unwrap_or((b',', 1, 0));
    // Told before the cells are looked at: each is tried as a number and as a date, and a million of them take seconds.
    if wide > MOST_COLUMNS && alike * 2 >= first.iter().filter(|l| !l.trim().is_empty()).count() {
        return Err(too_wide(wide));
    }
    let numeric = |l: &str, by: u8, wide: usize| { let comma = by == b';' || by == b'\t'; let mut c = vec![]; split(l, by, &mut c); c.len() == wide && c.iter().filter(|s| { let s = clean(s); number(s, comma).is_some() || nothing(s) || date(s, false).or(date(s, true)).is_some() }).count() * 2 >= wide && c.iter().any(|s| number(clean(s), comma).is_some()) };
    // A table of mostly words has no line with enough numbers (C,7,y). A row of units under its names tells it from a list: each
    // unit stands over a number of the first row that has one.
    let unit = |u: &str| is_unit(u) || unit_cell(u);
    let worded = || {
        let cells = |l: &str| { let mut c = vec![]; split(l, by, &mut c); c.iter().map(|s| clean(s).to_string()).collect::<Vec<_>>() };
        let comma = by == b';' || by == b'\t';
        let top = first.iter().position(|l| !l.trim().is_empty() && !l.starts_with("# "))?;
        let (names, units) = (cells(first[top]), cells(first.get(top + 1)?));
        if wide < 2 || names.len() != wide || units.len() != wide || !names.iter().all(|s| !nothing(s) && number(s, comma).is_none()) || !units.iter().any(|u| unit(u) || says_nothing(u)) {
            return None;
        }
        let at = (top + 2..first.len()).find(|i| { let c = cells(first[*i]); c.len() == wide && c.iter().any(|s| number(s, comma).is_some()) })?;
        let row = cells(first[at]);
        // Where no cell of it is a unit (,NA,) it is the first row.
        let at = if units.iter().any(|u| unit_cell(u)) { at } else { top + 1 };
        units.iter().zip(&row).all(|(u, s)| u.is_empty() || counts(u) || (unit(u) || says_nothing(u)) && number(s, comma).is_some()).then_some(((by, wide), at))
    };
    // With a semicolon as the separator nothing is cut, and a comma stands before the decimals.
    let one = if by == b',' && wide == 2 { one_column(&first) } else { None };
    let (by, wide) = if one == Some(true) { (b';', 1) } else { (by, wide) };
    // "amps [mA]" above one column of numbers has a space, and no second column.
    let ((by, wide), mut begin) = [(by, wide), (b',', 1)].into_iter().find_map(|(b, w)| Some(((b, w), first.iter().position(|l| numeric(l, b, w))?))).or_else(worded).ok_or("no table with numbers was found")?;
    if wide > MOST_COLUMNS {
        return Err(too_wide(wide));
    }
    let comma = by == b';' || by == b'\t';
    // A separator at the end of each row makes one cell more than the names have.
    let open = { let mut c = vec![]; split(first[begin], by, &mut c); c.last().is_some_and(|s| s.trim().is_empty()) };
    let same = |l: &str| { let mut c = vec![]; split(l, by, &mut c); if open && c.len() + 1 == wide { c.push("") }; (c.len() == wide).then(|| c.iter().map(|s| clean(s).to_string()).collect::<Vec<_>>()) };
    // A row of mostly words (1001,OVLD,OVLD) is a row and no header: it has a number, and further up stands a line of
    // words alone, as wide, which holds the names.
    let up = (0..begin).rev().take_while(|i| same(first[*i]).is_some_and(|v| v.iter().any(|s| number(s, comma).is_some()))).count();
    if up > 0 && up < begin && same(first[begin - up - 1]).is_some_and(|v| v.iter().all(|s| !nothing(s) && number(s, comma).is_none())) {
        begin -= up;
    }
    // Readings that all went wrong (null, NaN) can be the first rows. They are rows, and "null" is no name. Na can be one, of sodium. Dashes under
    // two names or more say that none has a unit. Under one name alone a dash is a reading.
    let lost = |v: &[String]| v.iter().all(|s| nothing(s) || s != "Na" && says_nothing(s)) && v.iter().any(|s| !s.is_empty() && (wide == 1 || !matches!(s.as_str(), "-" | "--")));
    let up = (0..begin).rev().take_while(|i| same(first[*i]).is_some_and(|v| lost(&v))).count();
    if up > 0 && up < begin && same(first[begin - up - 1]).is_some_and(|v| v.iter().all(|s| !nothing(s) && number(s, comma).is_none())) {
        begin -= up;
    }
    // A table with a column of words has rows with hardly a number (B,,x), and those under the names are rows all the same.
    // Where the first line of the file is a line of names, as wide as the table, and only such lines stand between it and the
    // first row of numbers, that first line holds the names and nothing under it is left out. A table of numbers is not read
    // this way: the lines above it stay titles.
    let top = first.iter().position(|l| !l.trim().is_empty() && !l.starts_with("# "));
    if let Some(top) = top.filter(|t| wide > 1 && t + 1 < begin) {
        let rows: Vec<Vec<String>> = first[begin..].iter().filter_map(|l| same(l)).collect();
        let name = |s: &str| !nothing(s) && number(s, comma).is_none() && date(s, false).or(date(s, true)).is_none();
        let word: Vec<bool> = (0..wide).map(|k| {
            let all: Vec<&str> = rows.iter().map(|r| r[k].as_str()).filter(|s| !nothing(s)).collect();
            all.iter().filter(|s| name(s)).count() * 2 > all.len()
        }).collect();
        let named = same(first[top]).is_some_and(|v| v.iter().enumerate().all(|(k, s)| (k == 0 && s.is_empty()) || name(s)));
        let under = (top + 1..begin).all(|i| same(first[i]).is_some_and(|v| v.iter().any(|s| !s.is_empty())));
        if word.contains(&true) && named && under {
            // Units may stand right under the names: every cell is a unit or empty, and none under a column of words is filled.
            // One reading that went wrong (OVER) among three does not make words of a column.
            let below: Vec<Vec<String>> = first[top + 2..].iter().filter_map(|l| same(l)).collect();
            let spelled = |v: &[String]| same(first[top]).is_some_and(|names| unit_row(v, &names, &below, comma));
            let units = same(first[top + 1]).is_some_and(|v| v.iter().any(|s| unit_cell(s)) && v.iter().zip(&word).all(|(s, w)| s.is_empty() || s == "-" || (!*w && is_unit(s))) || spelled(&v));
            begin = top + 1 + usize::from(units);
        }
    }
    // A row of units can look like one of numbers (Sequence,Volt,-6e-03,2e-06), and so can the names above it (x-axis,1).
    let under_units = (begin.saturating_sub(1)..=begin + 1).filter(|u| *u > 0).find(|u| {
        let row = |i: usize| first.get(i).and_then(|l| same(l));
        let (Some(names), Some(units)) = (row(u - 1), row(*u)) else { return false };
        let below: Vec<Vec<String>> = first[u + 1..].iter().filter_map(|l| same(l)).collect();
        unit_row(&units, &names, &below, comma)
    });
    if let Some(u) = under_units {
        begin = u + 1;
    }
    // Right above the numbers stand the names, or the units and above those the names.
    let above: Vec<Vec<String>> = (0..begin).rev().take(2).map_while(|i| same(first[i])).collect();
    let looks_like_units = |v: &[String]| v.iter().filter(|s| !s.is_empty()).all(|s| s.chars().count() <= 9 && !s.contains('_')) && v.iter().any(|s| is_unit(s));
    let (mut names, mut units) = match above.as_slice() {
        [u, n, ..] if under_units.is_some() || looks_like_units(u) => (n.clone(), u.clone()),
        [n, ..] => (n.clone(), vec![String::new(); wide]),
        [] => ((1..=wide).map(|i| format!("Column {i}")).collect(), vec![String::new(); wide]),
    };
    if under_units.is_some() {
        // What only counts, and the settings of the scope, are no units.
        units.iter_mut().filter(|s| no_unit(s, comma)).for_each(String::clear);
        // One scope writes Source over the time. That is a word for the channels beside it, so the column has the name of its unit.
        if names[0].eq_ignore_ascii_case("source") && unit_cell(&units[0]) {
            names[0] = std::mem::take(&mut units[0]).trim_matches(['(', ')', '[', ']']).to_string();
            sheet.notes.push(format!("The first column is headed Source in the file, over its unit. It is called {} here.", names[0]));
        }
    }
    // NA in a row of units says that the column has none.
    units.iter_mut().filter(|s| none_given(s)).for_each(String::clear);
    if !changed.is_empty() {
        sheet.changed = Some(changed.join(" Then: "));
    }
    let used = if above.is_empty() { 0 } else if units.iter().any(|u| !u.is_empty()) { 2 } else { 1 };
    if used == 2 {
        sheet.unit_line = Some(begin);
    }
    if begin > used {
        sheet.notes.push(format!("{} {} above the table were skipped.", begin - used, if begin - used == 1 { "line" } else { "lines" }));
    }
    if above.is_empty() {
        sheet.notes.push("The columns have no names.".into());
    }
    if one == Some(false) {
        sheet.notes.push(ONE_OR_TWO.into());
    }
    Ok((by, wide, begin, names, units))
}

/// Seconds since 1970 of a date that is written with the year first (2026-12-14, 2026/12/14 08:30), and None for any other
/// way of writing it: 03/04/2026 may be March 4 or April 3, and nothing here decides.
pub fn year_first(s: &str) -> Option<f64> {
    let s = s.trim();
    let year = s.split(['-', '/', '.', 'T', ' ']).next().unwrap_or("");
    (year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit())).then(|| date(s, false)).flatten()
}

/// Seconds since 1970 of "2026-12-13T10:20:30.5Z", "2026-12-13 10:20", "12/13/2026 10:20:30". 03/04/2026 and 03-04-2026 are
/// written both ways, so `day_first` decides them. Points stand in dates with the day first (03.04.2026).
pub(crate) fn date(s: &str, day_first: bool) -> Option<f64> {
    let (d, t) = s.split_once(['T', ' ']).unwrap_or((s, "0:0:0"));
    let p: Vec<i64> = d.split(['-', '/', '.']).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [a, b, c] = p.as_slice() else { return None };
    let (y, m, d) = if *a > 31 { (*a, *b, *c) } else if !d.contains('.') && !day_first { (*c, *a, *b) } else { (*c, *b, *a) };
    if !(1900..2200).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    if d > [31, if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m as usize - 1] {
        return None;
    }
    let t = t.trim_end_matches('Z');
    let (t, off) = match t.rfind(['+', '-']).filter(|i| *i > 4) {
        Some(i) => { let o = &t[i + 1..]; let (h, m) = o.split_once(':').unwrap_or(if o.len() == 4 && o.is_ascii() { o.split_at(2) } else { (o, "0") }); let o = h.parse::<f64>().ok()? * 3600. + m.parse::<f64>().ok()? * 60.; (&t[..i], if t.as_bytes()[i] == b'-' { -o } else { o }) }
        None => (t, 0.),
    };
    let mut parts = t.split(':').map(|x| x.trim().parse::<f64>());
    let (h, mi, s) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next().map_or(Some(0.), Result::ok)?);
    // 10:20:30:500 has milliseconds or frames at its end. Without them every row of one second had one time.
    if parts.next().is_some() {
        return None;
    }
    // The 61st second is the leap second.
    if !(0. ..24.).contains(&h) || !(0. ..60.).contains(&mi) || !(0. ..61.).contains(&s) {
        return None;
    }
    // Days since 1970 (Howard Hinnant's way).
    let (y, m2) = (if m <= 2 { y - 1 } else { y }, (m + 9) % 12);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1;
    Some(((era * 146_097 + doe - 719_468) as f64) * 86_400. + h * 3600. + mi * 60. + s - off)
}

impl Sheet {
    pub fn read(bytes: &[u8]) -> Result<Sheet, String> {
        if let Some(why) = no_table(bytes) {
            return Err(why.into());
        }
        Sheet::read_as(bytes, None)
    }

    /// A table that came as names and cells, as a notebook sends one: the names are taken as they are, and no row of the
    /// cells is guessed to be a title or a header (names such as 0 and 1 were taken for a row of numbers).
    pub fn of_cells(names: &[String], rows: &[Vec<String>]) -> Result<Sheet, String> {
        let quoted = |x: &String| { let x = x.replace(['\n', '\r'], " "); if x.contains([',', '"']) { format!("\"{}\"", x.replace('"', "'")) } else { x } };
        let text: String = rows.iter().map(|r| r.iter().map(quoted).collect::<Vec<_>>().join(",") + "\n").collect();
        Sheet::read_as(text.as_bytes(), Some(names))
    }

    /// [`Sheet::read`]. With `given` names the file has commas between its cells and every line is a row.
    fn read_as(bytes: &[u8], given: Option<&[String]>) -> Result<Sheet, String> {
        let text = match std::str::from_utf8(bytes) {
            Ok(t) => std::borrow::Cow::Borrowed(t),
            // Windows writes UTF-16 for some programs, and older instruments write Latin letters.
            Err(_) if bytes.starts_with(&[0xff, 0xfe]) => String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).into(),
            Err(_) if bytes.iter().take(4096).any(|b| *b == 0) => return Err("the file is not a text file".into()),
            Err(_) => bytes.iter().map(|b| *b as char).collect::<String>().into(),
        };
        let text = text.trim_start_matches('\u{feff}');
        // Asked before the line ends are changed: a \r alone can be the half of one.
        let unended = !quarter_report::ends_its_line(text);
        // Excel for Mac can end its lines with \r alone. The whole file was one line then.
        let lines: std::borrow::Cow<str> = if text.contains('\r') && !text.contains('\n') { text.replace('\r', "\n").into() } else { text.into() };
        let text = &*lines;
        let mut sheet = Sheet::default();
        let (by, wide, begin, names, units) = match given {
            Some(n) => (b',', n.len(), 0, n.to_vec(), vec![String::new(); n.len()]),
            None => header(text, &mut sheet)?,
        };
        if wide == 0 || wide > MOST_COLUMNS {
            return Err(format!("the table has {wide} columns, and Entropy reads 1 to {MOST_COLUMNS}"));
        }
        let comma = by == b';' || by == b'\t';
        // Each column begins as numbers and becomes words when most of its first cells are none.
        struct Build { numbers: Vec<f64>, words: HashMap<String, u32>, list: Vec<String>, rows: Vec<u32>, odd: usize, some: usize, kind: u8, blank: bool, points: usize, commas: usize, unsure: Vec<(usize, char, f64, f64)>, other: Vec<(usize, f64, String)>, kept: HashMap<usize, String>, unread: Vec<(usize, String)>, places: Vec<u8>, zeros: bool, marks: Vec<u8> }
        let mut cols: Vec<Build> = (0..wide).map(|_| Build { numbers: vec![], words: HashMap::from([(String::new(), 0)]), list: vec![String::new()], rows: vec![], odd: 0, some: 0, kind: 0, blank: false, points: 0, commas: 0, unsure: vec![], other: vec![], kept: HashMap::new(), unread: vec![], places: vec![], zeros: false, marks: vec![] }).collect();
        let sample: Vec<Vec<String>> = text.lines().skip(begin).filter(|l| !l.trim().is_empty()).take(400).filter_map(|l| { let mut c = vec![]; split(l, by, &mut c); (c.len() == wide).then(|| c.iter().map(|s| clean(s).to_string()).collect()) }).collect();
        for (k, c) in cols.iter_mut().enumerate() {
            let all: Vec<&str> = sample.iter().map(|r| r[k].as_str()).filter(|s| !nothing(s)).collect();
            let n = all.iter().filter(|s| number(s, comma).is_some()).count();
            let d = all.iter().filter(|s| date(s, false).or(date(s, true)).is_some()).count();
            c.kind = if n * 10 >= all.len() * 8 { 0 } else if d * 10 >= all.len() * 9 { 2 } else { 1 };
            c.blank = all.is_empty();
        }
        // `filled` counts the rows up to the last one that has something in it: rows of separators alone at the end, as
        // Excel writes them below a table, are no rows of the table and no empty cells.
        let (mut rows, mut broken, mut filled) = (0usize, 0usize, 0usize);
        // Lines with nothing in them since the last row that has something: all of them, and those that have separators.
        let (mut gap, mut tail): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
        let mut cut = vec![];
        let last_line = text.lines().count().saturating_sub(1);
        let mut torn_at: Option<(usize, usize)> = None;
        for (n, l) in text.lines().enumerate().skip(begin) {
            // In a table of one column a blank line is a blank cell. Those at the end are no rows (see `filled`).
            if l.trim().is_empty() && wide > 1 {
                if rows > 0 {
                    gap.push(n + 1);
                    // Tabs alone are the empty row of an export.
                    tail.extend((by != b' ' && l.as_bytes().contains(&by)).then_some(n + 1));
                }
                continue;
            }
            split(l, by, &mut cut);
            if cut.len() != wide {
                // A separator at the end of each line, or a line that was cut off.
                if cut.len() == wide + 1 && cut[wide].trim().is_empty() { cut.truncate(wide) } else { if broken == 0 { sheet.first_skipped = n + 1 }; broken += 1; continue }
            }
            if rows == MOST {
                sheet.notes.push(format!("Only the first {MOST} rows were read."));
                sheet.cut = true;
                break;
            }
            let mut any = false;
            let last_cell = cut.iter().rposition(|x| !x.trim().is_empty());
            for (k, (s, c)) in cut.iter().zip(&mut cols).enumerate() {
                let s = clean(s);
                let empty = nothing(s);
                any |= !s.is_empty();
                // A column with nothing in its first rows is what its first cell says it is.
                if c.blank && c.some == 0 && !empty && number(s, comma).is_none() {
                    c.kind = if date(s, false).or(date(s, true)).is_some() { 2 } else { 1 };
                    c.rows = vec![0; c.numbers.len()];
                }
                c.some += usize::from(!empty);
                match c.kind {
                    1 => {
                        let w = match c.words.get(s) {
                            Some(w) => *w,
                            None => {
                                let w = c.list.len() as u32;
                                c.words.insert(s.to_string(), w);
                                c.list.push(s.to_string());
                                w
                            }
                        };
                        c.rows.push(w);
                    }
                    kind => {
                        let v = if empty { None } else if kind == 2 {
                            // Which of the two is meant is known when the whole column is.
                            let (month, day) = (date(s, false), date(s, true));
                            if month != day {
                                c.other.push((c.numbers.len(), day.unwrap_or(f64::NAN), if month.is_none() { s.to_string() } else { String::new() }));
                                Some(month.unwrap_or(f64::NAN))
                            } else {
                                month
                            }
                        } else {
                            match reading(s) {
                                Reading::No => None,
                                Reading::Plain(v) => Some(v),
                                Reading::Settled(v, dec) => {
                                    if dec == ',' { c.commas += 1 } else { c.points += 1 }
                                    Some(v)
                                }
                                // Read when the whole column is known.
                                Reading::Unsure(sign, g, d) => {
                                    c.unsure.push((c.numbers.len(), sign, g, d));
                                    c.unread.push((c.numbers.len(), s.to_string()));
                                    Some(f64::NAN)
                                }
                            }
                        };
                        if unended && n == last_line && Some(k) == last_cell && v.is_some() && kind != 2 {
                            torn_at = Some((k, rows + 1));
                        }
                        c.odd += usize::from(!empty && v.is_none());
                        if !empty && (v.is_none() || kind == 0 && (says_more(s) || power(s)) || kind == 2 && zoned(s)) {
                            c.kept.insert(c.numbers.len(), s.to_string());
                        }
                        if kind == 0 {
                            c.zeros |= s.ends_with('0') && s.contains(['.', ',']);
                            c.places.push(match reading(s) {
                                _ if empty => NO_PLACES,
                                Reading::No => NO_PLACES,
                                Reading::Plain(_) => places(s, '.'),
                                Reading::Settled(_, dec) => places(s, dec),
                                Reading::Unsure(sign, ..) => places(s, sign),
                            });
                        }
                        let m = mark_or_none(s);
                        if m != 0 {
                            c.marks.resize(c.numbers.len(), 0);
                            c.marks.push(m);
                        }
                        c.numbers.push(v.unwrap_or(f64::NAN));
                    }
                }
            }
            rows += 1;
            if any {
                filled = rows;
                sheet.empty_lines.append(&mut gap);
                tail.clear();
            } else {
                tail.push(n + 1);
            }
        }
        sheet.empty_lines.append(&mut tail);
        if filled < rows {
            for c in &mut cols {
                c.numbers.truncate(filled);
                c.places.truncate(filled);
                c.marks.truncate(filled);
                c.rows.truncate(filled);
            }
            rows = filled;
        }
        if broken > 0 {
            sheet.notes.push(format!("{broken} {} a different number of cells and were not read.", if broken == 1 { "line has" } else { "lines have" }));
        }
        sheet.rows = rows;
        sheet.skipped = broken;
        let torn_at = torn_at.filter(|t| t.1 == rows);
        // The cells anywhere in the file that show which sign is the decimal one.
        let file = cols.iter().fold((0, 0), |a, c| (a.0 + c.commas, a.1 + c.points));
        let mut seen: HashMap<String, usize> = HashMap::new();
        // The unit of a row of units belongs to the heading: Strain in mm/mm and Strain in % are two columns.
        let headings: Vec<String> = names.iter().zip(&units).map(|(n, u)| match u.trim_matches(['(', ')', '[', ']']) { "" => n.trim().to_string(), u => format!("{} ({u})", n.trim()) }).collect();
        let whole = keep_whole(&headings);
        for (k, mut c) in cols.into_iter().enumerate() {
            let (mut name, mut unit) = (names[k].trim().to_string(), units[k].trim_matches(['(', ')', '[', ']']).to_string());
            if whole[k] && !unit.is_empty() {
                (name, unit) = (headings[k].clone(), String::new());
            }
            // "Speed (m/s)" and "Speed [m/s]" carry their unit.
            if unit.is_empty() && !whole[k] && let Some(i) = name.rfind(['(', '[']).filter(|i| *i > 0 && name.ends_with([')', ']'])) {
                unit = name[i + 1..name.len() - 1].trim().to_string();
                name = name[..i].trim().to_string();
            }
            let headed = unit.clone();
            if unit == "-" {
                unit.clear();
            }
            if name.is_empty() {
                name = format!("Column {}", k + 1);
            }
            let n = seen.entry(name.clone()).or_default();
            *n += 1;
            if *n > 1 {
                let first = name.clone();
                name = format!("{name} {n}");
                sheet.renamed.push((first, name.clone()));
            }
            // "1,250" and "1.250": see `decimal`. Where nothing says which sign is the decimal one, the cell is not read.
            let (own, unsure) = ((c.commas, c.points), std::mem::take(&mut c.unsure));
            for sign in [',', '.'] {
                let of: Vec<&(usize, char, f64, f64)> = unsure.iter().filter(|u| u.1 == sign).collect();
                let Some(&&(first, _, g, d)) = of.first() else { continue };
                let n = of.len();
                let example = c.unread.iter().find(|u| u.0 == first).map_or(String::new(), |u| u.1.clone());
                let (cells, the) = (if n == 1 { "cell" } else { "cells" }, if sign == ',' { "the comma" } else { "the point" });
                let dec = decimal(own, file, by, sign);
                if let Some((dec, say)) = dec {
                    of.iter().for_each(|u| {
                        c.numbers[u.0] = if sign == dec { u.3 } else { u.2 };
                        if sign != dec {
                            c.places[u.0] = 0;
                        }
                    });
                    // A sign that groups the digits because of another column makes a number a thousand times as large.
                    if say || own == (0, 0) && sign != dec {
                        let because = match file {
                            _ if wide == 1 && by == b';' => "the file has one column, and a comma between columns would make two of it",
                            (k, 0) if k > 0 => "another column of the file shows a decimal comma",
                            _ if by == b';' && sign == ',' => "the cells of the file stand between semicolons, as they do where the comma is the decimal sign",
                            (0, p) if p > 0 => "another column of the file shows a decimal point",
                            _ => "the cells of the file stand between commas",
                        };
                        let (is, other) = if sign == dec { (d, g) } else { (g, d) };
                        let note = format!("{name}: {n} {cells} such as {example} {} read as {}, because {because}. No cell of the column shows whether {the} groups the digits or is the decimal sign. The other way, {example} is {}.", if n == 1 { "was" } else { "were" }, short(is), short(other));
                        if c.kind == 0 {
                            sheet.doubts.insert(name.clone(), note.clone());
                            // A column with both signs in doubt has no one factor: nothing is sure of it then.
                            let by = if sign == dec { 1000. } else { 0.001 };
                            sheet.other_way.entry(name.clone()).and_modify(|k| *k = f64::NAN).or_insert(by);
                        }
                        sheet.notes.push(note);
                    }
                } else {
                    c.odd += n;
                    // `unread` holds the text of each cell of `unsure`, in the same order.
                    c.kept.extend(c.unread.iter().zip(&unsure).filter(|(_, u)| u.1 == sign).map(|(t, _)| t.clone()));
                    sheet.notes.push(format!("{name}: {n} {cells} such as {example} can be read as {} or as {}: nothing in the file settles whether {the} groups the digits or is the decimal sign, so {} not read.", short(g), short(d), if n == 1 { "it was" } else { "they were" }));
                }
            }
            let dates = c.kind == 2;
            if dates {
                // 13/04/2026 can only be day first, and 04/13/2026 only month first. One of them anywhere in the column settles it.
                let only_day = c.other.iter().any(|o| c.numbers[o.0].is_nan());
                let only_month = c.other.iter().any(|o| o.1.is_nan());
                if only_day && !only_month {
                    c.other.iter().for_each(|o| c.numbers[o.0] = o.1);
                } else if only_day {
                    let unread: Vec<(usize, String)> = c.other.iter().filter(|o| c.numbers[o.0].is_nan()).map(|o| (o.0, o.2.clone())).collect();
                    c.odd += unread.len();
                    c.kept.extend(unread);
                    sheet.notes.push(format!("{name}{TWO_ORDERS}"));
                } else if !only_month && !c.other.is_empty() {
                    sheet.notes.push(format!("{name}{MONTH_FIRST}"));
                }
                if c.kept.iter().any(|(row, s)| zoned(s) && c.numbers.get(*row).is_some_and(|x| !x.is_nan())) {
                    sheet.notes.push(format!("{name}: times with a time zone are shown in UTC."));
                }
                let from = c.numbers.iter().copied().find(|x| !x.is_nan()).unwrap_or(0.);
                c.numbers.iter_mut().for_each(|x| *x -= from);
                unit = "s".into();
                sheet.starts.push((name.clone(), from));
            }
            // A separator at the end makes a column with nothing in it.
            if c.some == 0 && names[k].trim().is_empty() {
                continue;
            }
            if headed != unit && !headed.is_empty() {
                sheet.headed.insert(name.clone(), headed);
            }
            if torn_at.is_some_and(|t| t.0 == k) {
                sheet.torn = Some((name.clone(), rows));
            }
            if c.kind != 1 && !c.kept.is_empty() {
                sheet.kept.insert(name.clone(), std::mem::take(&mut c.kept));
            }
            if c.kind != 1 {
                keep_marks(&mut sheet.blanks, &name, std::mem::take(&mut c.marks));
            }
            if c.kind == 0 && c.zeros {
                sheet.places.insert(name.clone(), std::mem::take(&mut c.places));
            }
            sheet.columns.push(Column { name, unit, cells: if c.kind == 1 { Cells::Words { rows: c.rows, words: c.list } } else { Cells::Numbers(c.numbers) }, odd: c.odd, dates });
        }
        if sheet.columns.is_empty() || rows == 0 {
            return Err("the file has no rows".into());
        }
        sheet.note_versions();
        // Under the names that the columns have in the end: "Durchmesser (außen)" has lost its bracket, and a second x is "x 2".
        if sheet.notes.iter().any(|n| n == ONE_OR_TWO) {
            let names: Vec<String> = sheet.columns.iter().map(|c| c.name.clone()).collect();
            sheet.doubts.extend(names.into_iter().map(|n| (n, ONE_OR_TWO.to_string())));
        }
        Ok(sheet)
    }

    /// Fills `versions` and `unsure_versions`.
    pub(crate) fn note_versions(&mut self) {
        let (mut text, mut unsure) = (vec![], vec![]);
        for c in self.columns.iter().filter(|c| !c.dates) {
            let (Some(v), Some(p)) = (c.numbers(), self.places.get(&c.name)) else { continue };
            let mut all = Versions::of(&c.name, self.headed.get(&c.name).unwrap_or(&c.unit));
            if !v.iter().zip(p).filter(|x| x.0.is_finite()).all(|(x, n)| all.add(*x, *n)) {
                continue;
            }
            if all.text() {
                text.push(c.name.clone());
            } else if all.unsure() {
                unsure.push(c.name.clone());
            }
        }
        (self.versions, self.unsure_versions) = (text, unsure);
    }

    /// The text of a cell where the column is one of `versions`: 1.10, and not 1.1.
    pub(crate) fn version(&self, c: &Column, row: usize) -> Option<String> {
        self.versions.contains(&c.name).then(|| self.written(c, row))
    }

    /// What stands in a blank cell that is neither empty nor n/a, in words: "\"NaN\"". None for an empty cell, for n/a and for a number.
    pub fn blank_words(&self, name: &str, row: usize) -> Option<String> {
        match *self.blanks.get(name)?.get(row)? {
            0 | NOT_TAKEN => None,
            #[cfg(feature = "sql")]
            UNKNOWN => Some("blank in the answer to the query, and the text of the file is not known".into()),
            #[cfg(feature = "sql")]
            SOME_NAN => Some("empty or NaN".into()),
            m => Some(format!("\"{}\"", MARKS.get(usize::from(m)).unwrap_or(&"?"))),
        }
    }

    /// Whether a cell says n/a, which is no value and still something that was written. False for an empty cell.
    pub(crate) fn says_none(&self, c: &Column, row: usize) -> bool {
        let text = self.written(c, row);
        let t = clean(&text);
        if t.is_empty() { self.blanks.get(&c.name).and_then(|m| m.get(row)) == Some(&NOT_TAKEN) } else { no_value(t) }
    }

    /// The word that a blank cell of a column of numbers is written with, so that a new table says too that a reading went wrong: the
    /// text of the file, and null where that is not known. A dash in the first row would be read as a unit, so it is null there. None for
    /// an empty cell, for n/a and for a number.
    pub fn mark_word(&self, name: &str, row: usize) -> Option<&'static str> {
        match *self.blanks.get(name)?.get(row)? {
            0 | NOT_TAKEN => None,
            m => Some(MARKS.get(usize::from(m)).copied().filter(|w| row > 0 || !w.starts_with('-')).unwrap_or("null")),
        }
    }

    /// The word for a new cell that is worked out from this one and has no value because of it. None for a value, an empty cell and n/a.
    pub(crate) fn wrong_word(&self, c: &Column, row: usize) -> Option<String> {
        let Cells::Numbers(v) = &c.cells else { return crate::tidy::marked(&c.text(row)) };
        if v.get(row).is_none_or(|x| x.is_finite()) {
            return None;
        }
        let odd = || self.kept.get(&c.name).and_then(|k| k.get(&row)).filter(|t| !nothing(clean(t))).map(|_| "null");
        self.mark_word(&c.name, row).or_else(odd).map(String::from)
    }

    /// Whether any cell of the table says that a reading went wrong: a mark such as null or a dash, or something in a column of numbers
    /// that is no number.
    pub fn holds_marks(&self) -> bool {
        self.columns.iter().any(|c| match &c.cells {
            Cells::Numbers(_) => c.odd > 0 || self.blanks.get(&c.name).is_some_and(|m| m.iter().any(|m| *m != 0 && *m != NOT_TAKEN)),
            Cells::Words { words, .. } => words.iter().any(|w| mark(clean(w)) != 0),
        })
    }

    /// The second since 1970 that the numbers of a column of dates count from. A workbook can have two such columns of one name.
    pub(crate) fn start_of(&self, c: &Column) -> Option<f64> {
        let nth = self.columns.iter().filter(|o| o.dates && o.name == c.name).position(|o| std::ptr::eq(o, c)).unwrap_or(0);
        self.starts.iter().filter(|s| c.dates && s.0 == c.name).nth(nth).map(|s| s.1)
    }

    /// A second as its file means it. A workbook holds a time as a part of a day, which is exact in milliseconds and not beyond.
    pub(crate) fn as_meant(&self, second: f64) -> f64 {
        let parts = if self.table.is_empty() { 1e6 } else { 1e3 };
        (second * parts).round() / parts
    }

    /// The table as it was read, for the SQL engine: what a question or an export sees is what the window shows. A cell that
    /// is no number, and a blank one, is no value. A column with a code in it (00123, or more digits than a number holds) is
    /// text with the cells of the file: as numbers, 00123 and 123 were one part in a group and in a join.
    #[cfg(feature = "sql")]
    pub fn query_columns(&self) -> Vec<quarter_query::Column> {
        self.columns.iter().map(|c| match &c.cells {
            Cells::Numbers(v) => match self.kept.get(&c.name).filter(|k| !c.dates && k.values().any(|s| code(s))) {
                Some(kept) => {
                    let cell = |(row, x): (usize, &f64)| if x.is_nan() { String::new() } else { kept.get(&row).cloned().unwrap_or_else(|| x.to_string()) };
                    quarter_query::Column { name: c.name.clone(), kind: "Utf8".into(), cells: quarter_query::Cells::Words(v.iter().enumerate().map(cell).collect()) }
                }
                None if self.versions.contains(&c.name) => {
                    let cell = |(row, x): (usize, &f64)| if x.is_nan() { String::new() } else { self.written(c, row) };
                    quarter_query::Column { name: c.name.clone(), kind: "Utf8".into(), cells: quarter_query::Cells::Words(v.iter().enumerate().map(cell).collect()) }
                }
                None => quarter_query::Column { name: c.name.clone(), kind: "Float64".into(), cells: quarter_query::Cells::Numbers(v.clone()) },
            },
            Cells::Words { rows, words } => quarter_query::Column { name: c.name.clone(), kind: "Utf8".into(), cells: quarter_query::Cells::Words(rows.iter().map(|w| words.get(*w as usize).cloned().unwrap_or_default()).collect()) },
        }).collect()
    }

    /// The table as the file wrote it, for an export of the whole of it: dates are times again, and a column with a cell
    /// that a number does not say (<0.5, 00123) is written as text. The second names the columns of times by their place,
    /// with the second since 1970 that theirs count from. The third names the columns that are text for this. A column of numbers or of
    /// dates with a mark such as null or a dash is text too, and keeps the mark: as an empty cell it would pass a check.
    #[cfg(feature = "sql")]
    pub fn export_columns(&self) -> (Vec<quarter_query::Column>, Vec<(usize, f64)>, Vec<String>) {
        let e = self.exported(|_| true);
        (e.columns, e.times, e.as_text)
    }

    /// [`Sheet::export_columns`] for a file that keeps the type of a cell. A column for which `text` says no stays numbers or times, and
    /// its marks are named beside it.
    #[cfg(feature = "sql")]
    pub fn exported(&self, text: impl Fn(&Column) -> bool) -> Exported {
        let (mut columns, mut times, mut as_text, mut marks) = (self.query_columns(), vec![], vec![], vec![]);
        for (i, c) in self.columns.iter().enumerate() {
            // The unit stays with the name, as a file writes it. A column of dates was given its seconds here.
            if !c.unit.is_empty() && !c.dates {
                columns[i].name = format!("{} ({})", c.name, c.unit);
            }
            let Cells::Numbers(v) = &c.cells else { continue };
            let from = self.start_of(c);
            // A column of times that are all read and all UTC loses nothing as times, so it stays one.
            let kept = self.kept.get(&c.name).filter(|k| k.values().any(|s| !power(s))).filter(|k| from.is_none() || !k.iter().all(|(row, s)| in_utc(s) && v.get(*row).is_some_and(|x| x.is_finite())));
            let wrong: Vec<(usize, &'static str)> = v.iter().enumerate().filter(|x| x.1.is_nan() && kept.is_none_or(|k| !k.contains_key(&x.0))).filter_map(|(row, _)| Some((row, self.mark_word(&c.name, row)?))).collect();
            let words = matches!(columns[i].cells, quarter_query::Cells::Words(_));
            if kept.is_some() || !wrong.is_empty() && (words || text(c)) {
                let written = |(row, x): (usize, &f64)| match (kept.and_then(|k| k.get(&row)), from) {
                    (Some(text), _) => text.clone(),
                    _ if x.is_nan() => self.mark_word(&c.name, row).unwrap_or_default().to_string(),
                    (None, Some(from)) => time_of(self.as_meant(from + x)),
                    (None, None) => self.version(c, row).unwrap_or_else(|| x.to_string()),
                };
                columns[i] = quarter_query::Column { name: columns[i].name.clone(), kind: "Utf8".into(), cells: quarter_query::Cells::Words(v.iter().enumerate().map(written).collect()) };
                if kept.is_some() || self.versions.contains(&c.name) {
                    as_text.push(c.name.clone());
                }
                continue;
            }
            if self.versions.contains(&c.name) {
                as_text.push(c.name.clone());
            }
            marks.extend(wrong.into_iter().map(|(row, word)| (i, row, word)));
            if let Some(from) = from {
                if !self.table.is_empty() && let quarter_query::Cells::Numbers(v) = &mut columns[i].cells {
                    v.iter_mut().for_each(|x| *x = self.as_meant(from + *x) - from);
                }
                times.push((i, from));
            }
        }
        // A workbook can have two columns of one name. A file that is written from it cannot.
        let mut seen: HashMap<String, usize> = HashMap::new();
        for c in &mut columns {
            let n = seen.entry(c.name.clone()).or_default();
            *n += 1;
            if *n > 1 {
                c.name = format!("{} {n}", c.name);
            }
        }
        Exported { columns, times, as_text, marks }
    }

    /// What the table of numbers that a question is asked of does not carry of its file, named as `table`.
    #[cfg(feature = "sql")]
    pub fn lost_words(&self, table: &str) -> Vec<String> {
        let mut out = vec![];
        for c in &self.columns {
            if let Some((_, from)) = self.starts.iter().find(|s| c.dates && s.0 == c.name) {
                let utc = if self.kept.get(&c.name).is_some_and(|k| k.values().any(|s| zoned(s))) { " UTC" } else { "" };
                out.push(format!("{} in {table} is written as the seconds since {}{utc}", c.name, time_of(*from)));
            }
            if c.odd > 0 {
                out.push(format!("{} of {} in {table} {} no number and {} written as null", if c.odd == 1 { "1 cell".to_string() } else { format!("{} cells", c.odd) }, c.name, if c.odd == 1 { "is" } else { "are" }, if c.odd == 1 { "is" } else { "are" }));
            }
        }
        out
    }

    /// What the answer to a question over this table has to say of how it was read, `table` being its name there. It is no doubt.
    #[cfg(feature = "sql")]
    pub fn how_read(&self, table: &str) -> Option<String> {
        const FEW: usize = 8;
        let line = self.unit_line?;
        // A column of dates was given its seconds here.
        let unit = |c: &Column| self.headed.get(&c.name).cloned().unwrap_or_else(|| if c.dates { String::new() } else { c.unit.clone() });
        let all: Vec<String> = self.columns.iter().filter_map(|c| Some(unit(c)).filter(|u| !u.is_empty() && u != "-").map(|u| format!("{} in {u}", c.name))).collect();
        let more = all.len().saturating_sub(FEW);
        Some(format!("line {line} of {table}, right under the names, was taken as units and not as data{}{}{}", if all.is_empty() { "" } else { ": " }, all[..all.len() - more].join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }))
    }

    /// What stands in a row of a column that names things (a serial, a part, an operator), as the file wrote it: 007 and 7 are two,
    /// and so are 1E3 and 1000, and 1.10 and 1.1. A date that was read stays the time that it is.
    pub fn written(&self, c: &Column, row: usize) -> String {
        let number = c.numbers().and_then(|v| v.get(row)).copied().filter(|x| x.is_finite());
        if let Some(kept) = self.kept.get(&c.name).filter(|_| !(c.dates && number.is_some())).and_then(|k| k.get(&row)) {
            return kept.clone();
        }
        let zeros = || {
            let (x, n) = (number?, *self.places.get(&c.name)?.get(row)?);
            // Only what is this number again: the numbers of a column can be in another unit by now.
            (n != NO_PLACES).then(|| format!("{x:.*}", usize::from(n))).filter(|t| t.parse() == Ok(x))
        };
        zeros().unwrap_or_else(|| c.text(row))
    }

    /// What is shown of a cell: [`Column::text`], of a number with too many digits every digit of the file, and of a date the date.
    pub fn shown(&self, c: &Column, row: usize) -> String {
        if let (Some(start), Some(x)) = (self.start_of(c), c.numbers().and_then(|v| v.get(row)).filter(|x| x.is_finite())) {
            let at = self.as_meant(start + x);
            let time = at.rem_euclid(86_400.) != 0. || self.as_meant(start).rem_euclid(86_400.) != 0.;
            return crate::tidy::iso(at, time, false).replace('T', " ");
        }
        let own = || {
            let kept = self.kept.get(&c.name).filter(|_| self.exact.contains(&c.name))?.get(&row)?;
            // Not when the numbers are in another unit by now.
            (kept.parse::<f64>().ok()? == *c.numbers()?.get(row)?).then(|| kept.clone())
        };
        own().or_else(|| self.version(c, row)).unwrap_or_else(|| c.text(row))
    }

    /// Why the rows of a column cannot be told apart, see [`Column::merged`]. A column of `exact` has the text of each.
    pub fn merged(&self, c: &Column) -> Option<String> {
        if self.exact.contains(&c.name) { None } else { c.merged() }
    }

    /// The numbers of a column of `exact` as whole numbers of its last decimal place, and how many decimals that are. The step from one
    /// nanosecond to the next is gone from the numbers themselves. None for any other column.
    pub(crate) fn whole_numbers(&self, c: &Column) -> Option<(Vec<Option<i128>>, i32)> {
        if !self.exact.contains(&c.name) {
            return None;
        }
        let v = c.numbers()?;
        let texts: Vec<String> = (0..v.len()).map(|i| self.written(c, i)).collect();
        let places = texts.iter().filter_map(|t| t.split_once('.')).map(|x| x.1.len()).max().unwrap_or(0);
        let whole = |t: &String| if t.is_empty() { None } else { let (a, b) = t.split_once('.').unwrap_or((t, "")); format!("{a}{b:0<places$}").parse::<i128>().ok() };
        Some((texts.iter().map(whole).collect(), i32::try_from(places).ok()?))
    }

    /// What names the group of a row in a column that others are compared by. A code such as 007 is another group than 7, and so is
    /// each number of too many digits, and revision 1.10 than 1.1. Anything else is the group of its number: 20.50 and 20.5 degrees are one.
    pub fn group(&self, c: &Column, row: usize) -> String {
        self.code_of(c, row).map(String::from).or_else(|| self.version(c, row)).unwrap_or_else(|| c.text(row))
    }

    /// The text of a cell that was read as a number and is a code, see [`Sheet::group`].
    pub(crate) fn code_of(&self, c: &Column, row: usize) -> Option<&str> {
        let read = !c.dates && c.numbers()?.get(row)?.is_finite();
        self.kept.get(&c.name).filter(|_| read)?.get(&row).map(String::as_str).filter(|s| code(s) || self.exact.contains(&c.name))
    }

    /// Words for a stop when the file may end inside the last number of one of these columns (none named: of any column).
    pub fn cut_words(&self, cols: &[&str]) -> Option<String> {
        let (name, row) = self.torn.as_ref()?;
        (cols.is_empty() || cols.iter().any(|c| c.eq_ignore_ascii_case(name))).then(|| format!("the file ends right after the number in row {row} of {name}, with no line end, so that number may be cut (12.5 kept as 12) and nothing was checked. To fix it, add a line end at the end of the file, or export it again"))
    }

    /// Why an answer over these columns (none named: any column) cannot be a pass: a last number that may be cut, lines that
    /// were not read, rows past the most that is read, or a list that may not be whole. None when the table was read whole.
    pub fn gap_words(&self, cols: &[&str]) -> Option<String> {
        if let Some(w) = self.cut_words(cols) {
            return Some(w);
        }
        if self.skipped > 0 {
            let n = self.skipped;
            return Some(format!("{n} {} a different number of cells than the names and {} not read (the first is line {}), so nothing was judged. To fix it, correct or remove {}", if n == 1 { "line has" } else { "lines have" }, if n == 1 { "was" } else { "were" }, self.first_skipped, if n == 1 { "that line" } else { "those lines" }));
        }
        if self.cut {
            return Some(format!("only the first {} rows were read, so nothing was judged", self.rows));
        }
        // The reader of lists sets none of the above. It says what it saw of a cut or damaged file.
        (!self.damage.is_empty()).then(|| format!("the file may not be whole, so nothing was judged. {}", self.damage.join(" ").trim_end_matches('.')))
    }

    /// Which table of a file with several this is, and which were not read. None for a file with one table.
    pub fn table_words(&self) -> Option<String> {
        const MOST: usize = 10;
        let n = self.others.len();
        (n > 0).then(|| {
            let names = self.others.iter().take(MOST).map(|o| format!("\"{o}\"")).collect::<Vec<_>>().join(", ");
            format!("only \"{}\" was read, the {} one. Not read: {names}{}", self.table, if self.chosen { "chosen" } else { "first" }, if n > MOST { format!(" and {} more", n - MOST) } else { String::new() })
        })
    }

    /// Why nothing can be judged on these columns: the reader took a comma or a point before three digits for the decimal sign, or
    /// for one that groups the digits, and the column does not say which. None when no column that is named has such cells.
    pub fn doubt_words(&self, cols: &[&str]) -> Option<String> {
        let note = cols.iter().find_map(|c| self.doubts.iter().find(|d| d.0.eq_ignore_ascii_case(c)))?.1;
        if note == ONE_OR_TWO {
            return Some(format!("{note} So nothing was judged. To settle it, write the numbers with a decimal point if they are one column, or give each of the two columns a name"));
        }
        if note.contains(PERCENTAGES) {
            return Some(format!("{note} So nothing was judged. To settle it, give all cells of the column the same number format, and write the unit that they have in the heading"));
        }
        Some(format!("{note} So nothing was judged. To settle it, write the numbers without a sign between the thousands and with another number of decimals than three"))
    }

    /// Whether the dates of a column may have the day first: they were read month first, and nothing settles it, or two dates
    /// settle it two ways.
    pub fn unsure_dates(&self, name: &str) -> bool {
        self.notes.iter().any(|n| [MONTH_FIRST, TWO_ORDERS].iter().any(|w| n.strip_suffix(*w) == Some(name)))
    }

    /// Why a limit cannot be judged on this table: Entropy left rows out of it or filled values in, so it is not what was measured.
    pub fn changed_words(&self) -> Option<String> {
        self.changed.as_ref().map(|c| format!("this table was changed by Entropy ({c}), so a limit is not judged on it. Judge the original file, or the one with the rows kept and flagged"))
    }

    /// Whether a column is in % because its cells are percentages, and its heading does not say so. A limit without a unit may then be
    /// 5 or 0.05.
    pub fn percent_by_cells(&self, c: &Column) -> bool {
        c.unit == "%" && !c.dates && self.headed.contains_key(&c.name)
    }

    /// Whether a column is in `unit` by its heading. A date is in s, and in the zone that its heading gives.
    pub(crate) fn in_unit(&self, c: &Column, unit: &str) -> bool {
        let own = unit_apart(&c.name).1;
        if own.is_empty() { self.given_in(c, unit) } else { own == unit }
    }

    /// The same without what stands in the name: "Force (N) (filtered)" is a column Force (N), and what it gives as its unit is "filtered".
    pub(crate) fn given_in(&self, c: &Column, unit: &str) -> bool {
        c.unit == unit || self.headed.get(&c.name).is_some_and(|u| u == unit)
    }

    /// The heading of a column with its unit, as the file has it: "diameter (mm)".
    pub fn heading(&self, c: &Column) -> String {
        // The numbers are those of the cells, 4.5 of 4.5%, so the sign goes with them.
        if self.percent_by_cells(c) && self.headed.get(&c.name).is_some_and(|u| u.is_empty() || u == "-") {
            return format!("{} (%)", c.name);
        }
        // The unit of a date is of Entropy and not of the file.
        match self.headed.get(&c.name).or(Some(&c.unit).filter(|_| !c.dates)) {
            Some(u) if !u.is_empty() && unit_apart(&c.name).1 != u => format!("{} ({u})", c.name),
            _ => c.name.clone(),
        }
    }

    /// The column that a person names, in any case: by the heading as it stands in the file, "diameter (mm)", or without its unit when
    /// only one column has that name. Err: the name fits more than one, and all of them are named. A name that stands twice in the
    /// file is for [`Sheet::clash`].
    pub fn column(&self, want: &str) -> Result<Option<usize>, String> {
        let want = want.trim();
        let (base, unit) = unit_apart(want);
        let all = |f: &dyn Fn(&Column) -> bool| self.columns.iter().enumerate().filter(|c| f(c.1)).map(|c| c.0).collect::<Vec<usize>>();
        let based = |c: &Column| unit_apart(&c.name).0.eq_ignore_ascii_case(base);
        let hits = if unit.is_empty() {
            all(&|c| c.name.eq_ignore_ascii_case(want) || based(c))
        } else {
            // mW and MW are two units, so the case of a unit counts where one column has it as it is written.
            let exact = all(&|c| c.name == want || based(c) && self.in_unit(c, unit) || c.name.eq_ignore_ascii_case(base) && self.given_in(c, unit));
            if exact.is_empty() { all(&|c| c.name.eq_ignore_ascii_case(want) || self.heading(c).eq_ignore_ascii_case(want)) } else { exact }
        };
        let Some(first) = hits.first() else { return self.by_unit(want) };
        let name = |i: &usize| self.columns[*i].name.as_str();
        if hits.iter().all(|i| name(i).eq_ignore_ascii_case(name(first))) {
            return Ok(Some(*first));
        }
        let heads: Vec<String> = hits.iter().map(|i| format!("\"{}\"", self.heading(&self.columns[*i]))).collect();
        let bare = hits.iter().any(|i| self.heading(&self.columns[*i]).eq_ignore_ascii_case(want));
        let (last, before) = heads.split_last().expect("there are two");
        Err(format!("{want} fits {} columns: {} and {last}, so it is not clear which is meant. {}", hits.len(), before.join(", "), if bare { "Give the columns different names in the file first" } else { "Write the whole heading" }))
    }

    /// The column over which `want` is written out as the unit in a row of units. Volt was the name of a channel CH1 before that row was read as
    /// one, and commands and checks have it. Err: it is the unit of more than one.
    pub(crate) fn by_unit(&self, want: &str) -> Result<Option<usize>, String> {
        if self.unit_line.is_none() || is_unit(want) || !unit_in_any_case(want) {
            return Ok(None);
        }
        let hits: Vec<usize> = self.columns.iter().enumerate().filter(|(_, c)| self.headed.get(&c.name).unwrap_or(&c.unit).eq_ignore_ascii_case(want)).map(|x| x.0).collect();
        match hits.as_slice() {
            [] => Ok(None),
            [i] => Ok(Some(*i)),
            _ => Err(format!("{want} is the unit of {} columns: {}, so it is not clear which is meant. Write the name of the column", hits.len(), hits.iter().map(|i| self.columns[*i].name.as_str()).collect::<Vec<_>>().join(", "))),
        }
    }

    /// Why the column at `i` cannot be named in a command: its name stands twice in the table, so a name would pick one of two
    /// columns in silence. The reader renames the later one (`x` becomes `x 2`), and other readers may leave both equal.
    pub fn clash(&self, i: usize) -> Option<String> {
        let name = self.columns[i].name.as_str();
        if let Some((first, later)) = self.renamed.iter().find(|(a, b)| a.eq_ignore_ascii_case(name) || b.eq_ignore_ascii_case(name)) {
            return Some(format!("the table has a column {first} and a column {later}: a name that stands twice is renamed by the reader (the later one gets 2, 3 and so on), so it is not clear which is meant. Give the columns different names in the file first"));
        }
        let same = self.columns.iter().filter(|c| c.name.eq_ignore_ascii_case(name)).count();
        (same > 1).then(|| format!("the table has {same} columns called {name} (names are read in any case), so it is not clear which is meant. Give the columns different names in the file first"))
    }

    /// The column that is the time, or the first that only rises: what the others are drawn over.
    pub fn along(&self) -> Option<usize> {
        let rises = |c: &Column| c.numbers().is_some_and(|v| v.len() > 1 && v.iter().zip(&v[1..]).filter(|(a, b)| b < a).count() * 200 < v.len());
        let named = |c: &Column| { let n = c.name.to_lowercase(); n.starts_with("time") || n == "t" || n.contains("timestamp") || c.dates || n.starts_with("freq") };
        self.columns.iter().position(|c| named(c) && rises(c)).or_else(|| self.columns.first().filter(|c| rises(c)).map(|_| 0))
    }
}

/// The columns of an export, see [`Sheet::exported`].
#[cfg(feature = "sql")]
pub struct Exported {
    pub columns: Vec<quarter_query::Column>,
    /// The columns of times by their place, with the second since 1970 that theirs count from.
    pub times: Vec<(usize, f64)>,
    /// The columns that are text because a number does not say what their cells say.
    pub as_text: Vec<String>,
    /// The marks of the columns that stayed numbers or times: the column, the row and the word.
    pub marks: Vec<(usize, usize, &'static str)>,
}

/// A whole table that the SQL engine reads (Parquet, JSON, a table of a SQLite file), with `most` rows at most.
#[cfg(feature = "sql")]
pub fn whole_table(lake: &quarter_query::Lake, table: &str, most: usize) -> Result<Sheet, String> {
    let from = crate::offers::quoted(table);
    let a = lake.ask(&format!("select * from {from}"), most)?;
    let mut s = answer(&a);
    settle_blanks(&mut s, &a, lake, &from);
    Ok(s)
}

/// Says what the blank cells of `s` are, where `a` is all of `select * from {from}` and `s` is its sheet. The table is asked how many cells of each
/// column have no value, which are empty cells, and how many are NaN. The rows of two queries can come in another order, so only the
/// numbers of cells are compared, and where they do not explain every blank cell the cells stay unknown.
#[cfg(feature = "sql")]
pub fn settle_blanks(s: &mut Sheet, a: &quarter_query::Answer, lake: &quarter_query::Lake, from: &str) {
    let mut asked: Vec<&str> = vec![];
    for c in a.columns.iter().filter(|c| s.blanks.contains_key(&c.name)).collect::<Vec<_>>() {
        if a.columns.iter().filter(|o| o.name == c.name).count() > 1 {
            continue;
        }
        // Whole numbers, decimals and yes or no have no NaN.
        if ["Int", "UInt", "Decimal", "Boolean"].iter().any(|k| c.kind.starts_with(*k)) && !c.kind.starts_with("Interval") {
            s.blanks.remove(&c.name);
        } else if matches!(c.kind.as_str(), "Float32" | "Float64") {
            asked.push(&c.name);
        }
    }
    if asked.is_empty() {
        return;
    }
    let counts: Vec<String> = asked.iter().enumerate().map(|(i, name)| {
        let q = format!("\"{}\"", name.replace('"', "\"\""));
        format!("count(case when {q} is null then 1 end) as e{i}, count(case when isnan({q}) then 1 end) as n{i}")
    }).collect();
    let Ok(said) = lake.ask(&format!("select {} from {from}", counts.join(", ")), 1) else { return };
    let count = |i: usize| match said.columns.get(i).map(|c| &c.cells) {
        Some(quarter_query::Cells::Numbers(v)) => v.first().copied().unwrap_or(f64::NAN),
        _ => f64::NAN,
    };
    for (i, name) in asked.iter().enumerate() {
        let (empty, nan) = (count(2 * i), count(2 * i + 1));
        let Some(marks) = s.blanks.get_mut(*name) else { continue };
        if empty + nan != marks.iter().filter(|m| **m != 0).count() as f64 {
            continue;
        }
        if nan == 0. {
            s.blanks.remove(*name);
        } else {
            let m = if empty == 0. { NAN } else { SOME_NAN };
            marks.iter_mut().filter(|x| **x != 0).for_each(|x| *x = m);
        }
    }
}

/// An answer of the SQL engine as a sheet, with words kept once each. What its blank cells were in the file is not known, so they are marked
/// so: a cell with OVER is blank to the engine too.
#[cfg(feature = "sql")]
pub fn answer(a: &quarter_query::Answer) -> Sheet {
    let (mut exact, mut kept, mut blanks) = (vec![], HashMap::new(), HashMap::new());
    let unknown = |v: &[f64]| v.iter().map(|x| if x.is_nan() { UNKNOWN } else { 0 }).collect::<Vec<u8>>();
    let columns = a.columns.iter().map(|c| {
        // "Interval" is no "Int64": a length of time stays the words that it is.
        let whole = ["Int", "UInt", "Decimal"].iter().any(|k| c.kind.starts_with(*k)) && !c.kind.starts_with("Interval") && a.columns.iter().filter(|o| o.name == c.name).count() == 1;
        let cells = match &c.cells {
            quarter_query::Cells::Numbers(v) => {
                keep_marks(&mut blanks, &c.name, unknown(v));
                Cells::Numbers(v.clone())
            }
            // The engine hands over the digits because a number would lose some.
            quarter_query::Cells::Words(v) if whole => {
                let numbers: Vec<f64> = v.iter().map(|w| w.parse().unwrap_or(f64::NAN)).collect();
                kept.insert(c.name.clone(), v.iter().zip(&numbers).enumerate().filter(|(_, (w, x))| !w.is_empty() && **w != x.to_string()).map(|(row, (w, _))| (row, w.clone())).collect::<HashMap<usize, String>>());
                exact.push(c.name.clone());
                keep_marks(&mut blanks, &c.name, unknown(&numbers));
                Cells::Numbers(numbers)
            }
            quarter_query::Cells::Words(v) => {
                let mut known = HashMap::from([(String::new(), 0u32)]);
                let mut words = vec![String::new()];
                let rows = v.iter().map(|w| *known.entry(w.clone()).or_insert_with(|| { words.push(w.clone()); words.len() as u32 - 1 })).collect();
                Cells::Words { rows, words }
            }
        };
        Column { name: c.name.clone(), unit: String::new(), cells, odd: 0, dates: false }
    }).collect();
    Sheet { columns, rows: a.rows, notes: if a.more { vec![format!("Only the first {} rows are shown.", a.rows)] } else { vec![] }, cut: a.more, exact, kept, blanks, ..Sheet::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_table() {
        let s = Sheet::read(b"time_s,Speed (m/s),note\n0,1.5,ok\n0.1,,ok\n0.2,2.5,bad\n").unwrap();
        assert_eq!((s.rows, s.columns.len()), (3, 3));
        assert_eq!((s.columns[1].name.as_str(), s.columns[1].unit.as_str()), ("Speed", "m/s"));
        let v = s.columns[1].numbers().unwrap();
        assert!(v[0] == 1.5 && v[1].is_nan());
        assert_eq!(s.columns[2].text(2), "bad");
        assert_eq!(s.along(), Some(0));
        assert!(s.notes.is_empty());
    }

    /// The first readings went wrong. They were read as the names of the columns, and the names were left out.
    #[test]
    fn a_first_row_of_nan_is_a_row_and_no_names() {
        for text in ["x (V)\nnull\nnull\n1\n2\n", "x (V),y\nnull,NaN\nNaN,null\n1,2\n2,3\n", "x,y\nV,A\nnull,null\nnull,null\n1,2\n2,3\n"] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert_eq!((s.rows, s.columns[0].name.as_str(), s.columns[0].unit.as_str()), (4, "x", "V"), "{text}");
            assert!(s.blank_words("x", 0).as_deref() == Some("\"null\"") && s.blank_words("x", 2).is_none() && s.notes.is_empty(), "{text}: {:?}", s.notes);
        }
        // Dashes under the names are units of numbers without one, as before.
        let s = Sheet::read(b"x,y\n-,-\n1,2\n2,3\n").unwrap();
        assert_eq!((s.rows, s.columns[0].name.as_str()), (2, "x"));
    }

    #[test]
    fn an_instruments_export_with_a_title_units_and_commas_in_the_numbers() {
        let s = Sheet::read("Prüfstand 4;;\r\nDatum;13.12.2026;\r\n\r\nZeit;Kraft;Weg\r\ns;N;mm\r\n0,00;1,5;0,001\r\n0,01;1.234,5;0,002\r\n0,02;---x;0,003\r\n0,03;2;0,004\r\n0,04;3;0,005\r\n".as_bytes()).unwrap();
        assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("Zeit", "s"), ("Kraft", "N"), ("Weg", "mm")]);
        assert_eq!(s.columns[1].numbers().unwrap()[..2], [1.5, 1234.5]);
        assert_eq!(s.columns[1].odd, 1);
        assert_eq!(s.notes, ["3 lines above the table were skipped."]);
    }

    /// Excel with German settings writes one column so. It was cut at each comma, and 10,25 passed an upper limit of 10.1 as 10.
    #[test]
    fn one_column_with_decimal_commas_is_not_cut_in_two() {
        for (text, want) in [
            ("Durchmesser (mm)\r\n10,02\r\n9,98\r\n10,25\r\n", vec![10.02, 9.98, 10.25]),
            // The unit, a leading zero behind the comma, or a whole number alone shows it.
            ("Durchmesser (mm)\n10,2\n9,8\n10,1\n", vec![10.2, 9.8, 10.1]),
            ("Durchmesser\n10,02\n9,98\n10,25\n", vec![10.02, 9.98, 10.25]),
            ("Durchmesser\n10,2\n10\n-9,8\n", vec![10.2, 10., -9.8]),
            ("Prüfstand 4\nDurchmesser\nmm\n10,2\n9,8\n10,1\n", vec![10.2, 9.8, 10.1]),
        ] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert_eq!((s.columns.len(), s.columns[0].name.as_str()), (1, "Durchmesser"), "{text}");
            assert_eq!(s.columns[0].numbers().unwrap(), want, "{text}");
            assert_eq!((s.doubt_words(&["Durchmesser"]), s.gap_words(&[]), s.skipped), (None, None, 0), "{text}");
            assert_eq!(s.columns[0].unit, if text.contains("mm") { "mm" } else { "" }, "{text}");
        }
        // The end is gone: the last number is not vouched for.
        for text in ["Durchmesser (mm)\n10,02\n9,98\n10,2", "Durchmesser (mm)\n10,02\n9,98\n10,"] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert!(s.columns.len() == 1 && s.torn == Some(("Durchmesser".into(), 3)), "{text}: {s:?}");
        }
    }

    /// Nothing shows whether the comma stands before decimals or between columns: that is said, and nothing is judged.
    #[test]
    fn lines_that_can_be_one_column_or_two_are_not_judged() {
        for text in [
            "Durchmesser\n10,25\n9,98\n10,31\n",
            "Voltage (V)\n1,5\n2,7\n3,9\n",
            // An axis in other steps, also below 0. Read as decimals, the reading 15 was 5.15 and passed a limit of 14.
            "Trace A (dB)\n0,12\n5,15\n10,11\n",
            "Trace A (dB)\n-5,12\n0,15\n5,11\n",
            "Trace A (dB)\n420,12\n410,15\n400,11\n",
            // How many lines follow.
            "Sample 4\n3\n1,10\n4,20\n2,15\n",
            // The unit behind a comma, and a point between the thousands.
            "Durchmesser, mm\r\n10,02\r\n9,98\r\n10,25\r\n",
            "Durchmesser, mm\n10,2\n9,8\n10,1\n",
            "Kraft (N)\n1.234,5\n987,6\n1.301,2\n",
            // Two lines or one, and lines that only rise.
            "Durchmesser, mm\n9,98\n10,25\n",
            "Durchmesser, mm\n10,25\n",
            "Kraft, N\n987,6\n1.234,5\n",
            "t, V\n1,5\n2,7\n",
            "Durchmesser,mm\n10,2\n9,8\n10,1\n",
            // A bracket that the name loses, words that are no unit, and a power of ten.
            "Durchmesser (außen), mm\n10,2\n9,8\n10,1\n",
            "Durchmesser, Probe 3\n10,02\n9,98\n10,25\n",
            "Winkel, °\n10,2\n9,8\n10,1\n",
            "Strom, mA\n1,02E+01\n9,98E+00\n1,25E+01\n",
            // An axis that repeats a value, or turns back.
            "Trace A (dB)\n0,12\n0,15\n1,11\n1,13\n",
            "Trace A (dB)\n0,12\n1,15\n2,14\n1,13\n0,11\n",
        ] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert_eq!(s.columns.len(), 2, "{text}");
            for c in &s.columns {
                assert!(s.doubt_words(&[&c.name]).is_some_and(|w| w.contains("one column") && w.contains("decimal point")), "{text}: {}", c.name);
            }
            assert!(s.notes.iter().any(|n| n == ONE_OR_TWO), "{text}: {:?}", s.notes);
        }
        // Two names, or no name, are as before.
        for text in ["a,b\n10,25\n9,98\n", "10,25\n9,98\n", "t,V\n1,5\n2,7\n", "t,V\n1,5\n0,7\n2,6\n", "hour,minute\n10,05\n9,58\n11,02\n", "x,y\n1,2E+01\n2,3E+01\n"] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert!(s.columns.len() == 2 && s.doubts.is_empty(), "{text}");
        }
        // Three digits behind every comma: one column, but the comma can group the digits.
        let s = Sheet::read(b"Kraft (N)\n1,250\n3,300\n2,100\n").unwrap();
        assert!(s.columns.len() == 1 && s.doubt_words(&["Kraft"]).is_some(), "{s:?}");
    }

    /// Excel for Mac, "CSV (Macintosh)". The whole file was one row of ten columns.
    #[test]
    fn lines_that_end_with_a_return_alone_are_lines() {
        let read = |text: &str| Sheet::read(text.as_bytes()).unwrap();
        let text = "t,a,b,c\n0,1.0,2.0,3.0\n1,1.1,2.1,3.1\n";
        let mac = read(&text.replace('\n', "\r"));
        assert_eq!((mac.rows, mac.columns.len(), mac.columns[0].name.as_str()), (2, 4, "t"));
        assert_eq!(mac, read(text));
        // Cut inside its last number.
        assert_eq!(read("t,a\r0,1.5\r1,12").torn, Some(("a".into(), 2)));
    }

    #[test]
    fn a_table_of_mostly_words_keeps_its_names_and_every_row() {
        let s = Sheet::read(b"part,mass [g],note\nA,5,x\nB,,x\nC,7.5,\n").unwrap();
        assert_eq!((s.rows, s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()), (3, vec!["part", "mass", "note"]));
        assert_eq!((s.columns[0].text(0), s.columns[0].text(1), s.columns[0].text(2)), ("A".to_string(), "B".to_string(), "C".to_string()));
        assert!(s.notes.is_empty(), "{:?}", s.notes);
        // Words alone in the first rows, and a row of units under the names.
        let s = Sheet::read(b"id,value\nA,n.d.\nB,5\n").unwrap();
        assert_eq!((s.rows, s.columns[0].name.as_str(), s.columns[0].text(0)), (2, "id", "A".to_string()));
        let s = Sheet::read(b"part,mass,note\n,g,\nA,heavy,x\nC,7,y\nD,8,z\n").unwrap();
        assert_eq!((s.rows, s.columns[1].unit.as_str()), (3, "g"));
    }

    #[test]
    fn dates_become_seconds() {
        let s = Sheet::read(b"when\tv\n2026-12-13T23:59:59.5Z\t1\n2026-12-14 00:00:00\t2\n2026-12-14T01:00:01+01:00\t3\n").unwrap();
        let v = s.columns[0].numbers().unwrap();
        assert!((v[1] - 0.5).abs() < 1e-6 && (v[2] - 1.5).abs() < 1e-6, "{v:?}");
        assert!(s.columns[0].dates && s.along() == Some(0));
        assert_eq!(date("1970-01-01 00:00", false), Some(0.));
        assert_eq!(date("2000-03-01", false), Some(951_868_800.));
        assert_eq!(date("1.5", false), None);
    }

    #[test]
    fn a_column_of_dates_is_shown_as_dates() {
        let s = Sheet::read(b"when,v\n2026-12-13T23:59:59.5Z,1\n2026-12-14 00:00:00,2\n,3\n").unwrap();
        assert_eq!([0, 1, 2].map(|r| s.shown(&s.columns[0], r)), ["2026-12-13 23:59:59.500", "2026-12-14 00:00:00", ""]);
        assert!(s.notes.iter().any(|n| n == "when: times with a time zone are shown in UTC."), "{:?}", s.notes);
        // A logger with a clock of microseconds keeps them. Days alone have no time.
        let s = Sheet::read(b"when,v\n2026-12-13 10:00:00.000001,1\n2026-12-13 10:00:00.000002,2\n").unwrap();
        assert_eq!([0, 1].map(|r| s.shown(&s.columns[0], r)), ["2026-12-13 10:00:00.000001", "2026-12-13 10:00:00.000002"]);
        assert!(s.notes.is_empty(), "{:?}", s.notes);
        let s = Sheet::read(b"day,v\n2026-12-13,1\n2026-12-14,2\n").unwrap();
        assert_eq!(s.shown(&s.columns[0], 1), "2026-12-14");
    }

    /// Two columns of dates can have one name in a workbook, and its times are parts of a day, not exact beyond the millisecond.
    #[cfg(feature = "sql")]
    #[test]
    fn dates_of_a_workbook_keep_their_own_start() {
        let dates = |v: Vec<f64>| Column { name: "at".into(), unit: "s".into(), cells: Cells::Numbers(v), odd: 0, dates: true };
        let s = Sheet { columns: vec![dates(vec![0., 10.000_002]), dates(vec![0., 86_400.])], rows: 2, starts: vec![("at".into(), 0.), ("at".into(), 86_400.)], table: "S".into(), ..Sheet::default() };
        assert_eq!((s.shown(&s.columns[0], 1), s.shown(&s.columns[1], 1)), ("1970-01-01 00:00:10".to_string(), "1970-01-03".to_string()));
        let (columns, times, _) = s.export_columns();
        assert_eq!(columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["at", "at 2"]);
        assert_eq!(times, [(0, 0.), (1, 86_400.)]);
    }

    #[cfg(feature = "sql")]
    #[test]
    fn times_in_utc_are_exported_as_times() {
        for t in ["2026-12-13T10:00:00Z", "2026-12-13 10:00:00+00:00", "2026-12-13T10:00:00-0000"] {
            let s = Sheet::read(format!("time,v\n{t},1\n2026-12-13T10:00:01Z,2\n").as_bytes()).unwrap();
            let (columns, times, as_text) = s.export_columns();
            assert!(matches!(columns[0].cells, quarter_query::Cells::Numbers(_)), "{t}");
            assert_eq!((times.len(), times[0].0, as_text.len()), (1, 0, 0), "{t}");
        }
        // One offset would be shifted, so the column is text, and the UTC cell keeps its Z beside it.
        let s = Sheet::read(b"time,v\n2026-12-13T10:00:00+02:00,1\n2026-12-13T10:00:01Z,2\n").unwrap();
        let (columns, times, _) = s.export_columns();
        let quarter_query::Cells::Words(w) = &columns[0].cells else { panic!("the times are numbers") };
        assert_eq!((w[0].as_str(), w[1].as_str(), times.len()), ("2026-12-13T10:00:00+02:00", "2026-12-13T10:00:01Z", 0));
    }

    #[test]
    fn what_is_no_table_is_refused_and_what_is_broken_is_said() {
        assert!(Sheet::read(b"hello world").is_err());
        assert!(Sheet::read(b"").is_err());
        assert!(Sheet::read(&[0, 1, 2, 255, 0, 3]).is_err());
        let s = Sheet::read(b"a,b\n1,2\n3\n4,5\n").unwrap();
        assert_eq!((s.rows, s.notes.len()), (2, 1));
        let s = Sheet::read(b"1 2 3\n4 5 6\n").unwrap();
        assert_eq!((s.rows, s.columns.len(), s.columns[0].name.as_str()), (2, 3, "Column 1"));
    }

    #[test]
    fn a_large_number_keeps_its_zeros() {
        // Seven digits that say something: 1500000.3 is 1500000 to seven digits, by rounding alone. A zero before the
        // point is a digit of the number and cannot be left away.
        assert_eq!(short(1_500_000.3), "1500000");
        assert_eq!(short(12_345_670.4), "12345670");
        assert_eq!(short(-3_000_000.25), "-3000000");
        assert_eq!(short(100_000_000.5), "100000000");
        // After the point they can.
        assert_eq!(short(20.5), "20.5");
        assert_eq!(short(1200.25), "1200.25");
    }

    #[test]
    fn commas_that_group_the_digits_are_no_decimal_comma() {
        // In "1,234.5" the point comes after the comma, so the comma can only group the digits: one thousand two
        // hundred thirty-four and a half. With tabs or semicolons between the cells it was read as 1.2345.
        assert_eq!(number("1,234.5", true), Some(1234.5));
        assert_eq!(number("1,234,567.25", true), Some(1_234_567.25));
        // The other way round stays as it was.
        assert_eq!(number("1.234,5", true), Some(1234.5));
        assert_eq!(number("1,5", true), Some(1.5));
        let s = Sheet::read(b"mass\tn\n1,234.5\t2\n2,000.25\t3\n3,100.75\t4\n").unwrap();
        assert_eq!(s.columns[0].numbers().unwrap(), [1234.5, 2000.25, 3100.75]);
    }

    #[test]
    fn an_offset_without_a_colon_is_hours_and_minutes() {
        // ISO 8601 writes the offset as +hh:mm or +hhmm, and Python's %z writes +hhmm:
        // https://docs.python.org/3/library/datetime.html#strftime-and-strptime-format-codes
        // 01:00:01 at +01:00 is 00:00:01 UTC. 2026-12-14 is 20 801 days after 1970-01-01 (56 years with 14 leap days,
        // and 347 days to 14 December), so 20 801 * 86 400 + 1.
        let utc = 20_801. * 86_400. + 1.;
        assert_eq!(date("2026-12-14T00:00:01Z", false), Some(utc));
        assert_eq!(date("2026-12-14T01:00:01+01:00", false), Some(utc));
        assert_eq!(date("2026-12-14T01:00:01+0100", false), Some(utc));
        assert_eq!(date("2026-12-13T18:30:01-0530", false), Some(utc));
        assert_eq!(date("2026-12-14T01:00:01+01", false), Some(utc));
    }

    #[test]
    fn a_day_that_is_not_in_the_calendar_is_no_date() {
        // February has 28 days, and 29 in a leap year: every fourth, but of the hundreds only every fourth (Gregorian
        // calendar). 30 February was read as 2 March.
        assert_eq!(date("2026-02-31", false), None);
        assert_eq!(date("2025-02-29", false), None);
        assert_eq!(date("1900-02-29", false), None);
        assert_eq!(date("31.04.2026", false), None);
        assert!(date("2024-02-29", false).is_some() && date("2000-02-29", false).is_some() && date("2026-12-31", false).is_some());
        // A day has 24 hours of 60 minutes.
        assert_eq!(date("2026-12-14 25:00:00", false), None);
        assert_eq!(date("2026-12-14 10:61:00", false), None);
        assert_eq!(date("2026-12-14 10:00:75", false), None);
        assert_eq!(date("2026-12-14 23:59:59.5", false), Some(20_801. * 86_400. + 86_399.5));
    }

    #[test]
    fn the_separator_is_found_when_two_cut_as_many_lines() {
        // A semicolon at the end of each row and none after the names, as some test benches write it. The comma in the
        // numbers cuts as many lines as the semicolon does.
        let s = Sheet::read("Zeit;Kraft;Weg\r\n0,00;1,5;0,001;\r\n0,01;2,5;0,002;\r\n0,02;3,5;0,003;\r\n".as_bytes()).unwrap();
        assert_eq!(s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Zeit", "Kraft", "Weg"]);
        assert_eq!(s.columns[0].numbers().unwrap(), [0., 0.01, 0.02]);
        assert_eq!(s.columns[1].numbers().unwrap(), [1.5, 2.5, 3.5]);
        assert_eq!(s.notes, Vec::<String>::new());
        // Words with a space in every line of a file with commas.
        let s = Sheet::read(b"id,full name\n1,John Smith\n2,Ann Lee\n").unwrap();
        assert_eq!((s.columns.len(), s.columns[1].name.as_str(), s.columns[1].text(1)), (2, "full name", "Ann Lee".to_string()));
        assert_eq!(s.columns[0].numbers().unwrap(), [1., 2.]);
        // A date and a time with a space between them.
        let s = Sheet::read(b"date time,value\n2026-12-13 10:20:30,1.5\n2026-12-13 10:20:31,1.6\n").unwrap();
        assert!(s.columns[0].dates);
        assert_eq!((s.columns[0].numbers().unwrap(), s.columns[1].numbers().unwrap()), (&[0., 1.][..], &[1.5, 1.6][..]));
    }

    #[test]
    fn rows_of_separators_alone_below_the_table_are_no_rows() {
        // Excel saves the empty rows it formatted below a table as ";;" lines. They were read as rows, so a column of
        // three values was said to have five cells, two of them empty.
        let s = Sheet::read(b"Zeit;Kraft;Weg\n0,0;1,5;1\n0,1;2,5;2\n0,2;3,5;3\n;;\n;;\n").unwrap();
        assert_eq!(s.rows, 3);
        assert_eq!(s.columns[1].numbers().unwrap(), [1.5, 2.5, 3.5]);
        assert!(crate::stats::summary(&s.columns[1]).odd.is_empty(), "{:?}", crate::stats::summary(&s.columns[1]).odd);
        // An empty row inside the table stays: it is a row with nothing measured.
        let s = Sheet::read(b"a,b\n1,2\n,\n3,4\n,\n").unwrap();
        assert_eq!((s.rows, s.columns[0].numbers().unwrap().len()), (3, 3));
        // Words too.
        let s = Sheet::read(b"id,note\n1,ok\n2,bad\n,\n").unwrap();
        assert_eq!((s.rows, s.columns[1].text(1)), (2, "bad".to_string()));
        assert!(Sheet::read(b"a,b\n,\n,\n").is_err(), "a table of nothing has no rows");
    }

    #[test]
    fn digits_in_groups_of_three_are_one_number() {
        // Where the comma is the decimal sign, a point or a space groups the digits: 1.234.567 and 1 234,5 (DIN 1333,
        // and French). Where the point is, a comma does: "1,234" in quotes in a file with commas, as Excel writes it.
        assert_eq!(number("1.234.567", true), Some(1_234_567.));
        assert_eq!(number("1 234,5", true), Some(1234.5));
        assert_eq!(number("-1\u{a0}234\u{a0}567,25", true), Some(-1_234_567.25));
        assert_eq!(number("1,234", false), Some(1234.));
        assert_eq!(number("1,234,567.25", false), Some(1_234_567.25));
        assert_eq!(number("-12,345", false), Some(-12_345.));
        // A sign that is not before a group of three is the decimal sign, whatever the file.
        assert_eq!(number("1,5", false), Some(1.5));
        assert_eq!(number("12,34", false), Some(12.34));
        assert_eq!(number("0,250", false), Some(0.25));
        // Groups that are not all of three are no number.
        assert_eq!(number("1.23.456", true), None);
        assert_eq!(number("abc,def", false), None);
        assert_eq!(number("1.5e3", true), Some(1500.));
        let s = Sheet::read(b"part,mass\nA,\"1,234.5\"\nB,\"2,000\"\nC,17\n").unwrap();
        assert_eq!((s.columns[1].numbers().unwrap(), s.columns[1].odd), (&[1234.5, 2000., 17.][..], 0));
        let s = Sheet::read("Teil;Menge\nA;1.234.567\nB;2.000.000\nC;3\n".as_bytes()).unwrap();
        assert_eq!((s.columns[1].numbers().unwrap(), s.columns[1].odd), (&[1_234_567., 2_000_000., 3.][..], 0));
    }

    #[test]
    fn a_thousands_comma_in_a_tab_file_is_no_decimal_comma() {
        // Gate blocker 1. A tab file from a US Excel: 1,250 was read as 1.25 because every tab file was taken to have
        // decimal commas. The mean was wrong by a thousand, without a word.
        let s = Sheet::read(b"part\tmass\nA\t950\nB\t1,250\nC\t1,300.5\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [950., 1250., 1300.5]);
        // The same with a decimal comma elsewhere in the column: then 1,250 is one and a quarter.
        let s = Sheet::read(b"part\tmass\nA\t0,5\nB\t1,250\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [0.5, 1.25]);
        // Nothing in the column says it: the cell is not read, counted, and both readings are named.
        let s = Sheet::read(b"part\tmass\nA\t950\nB\t1,250\nC\t1,300\n").unwrap();
        let v = s.columns[1].numbers().unwrap();
        assert!(v[0] == 950. && v[1].is_nan() && v[2].is_nan(), "{v:?}");
        assert_eq!(s.columns[1].odd, 2);
        assert!(s.notes.iter().any(|n| n.contains("mass: 2 cells such as 1,250 can be read as 1250 or as 1.25")), "{:?}", s.notes);
        // A German file with semicolons: 1.234 may be one thousand two hundred thirty-four, or 1.234 of an instrument with
        // decimal points. The semicolon does not say it, so the cell is not read.
        let s = Sheet::read("Teil;Masse\nA;1.234\nB;12\n".as_bytes()).unwrap();
        assert!(s.columns[1].numbers().unwrap()[0].is_nan() && s.columns[1].odd == 1, "{s:?}");
        assert!(s.notes.iter().any(|n| n.contains("1.234 can be read as 1234 or as 1.234")), "{:?}", s.notes);
        // A US file with commas: "1,234" is 1234, and that this is taken from the kind of the file is said.
        let s = Sheet::read(b"part,mass\nA,\"1,234\"\nB,12\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [1234., 12.]);
        assert!(s.notes.iter().any(|n| n.contains("1,234 was read as 1234")), "{:?}", s.notes);
    }

    #[test]
    fn three_decimals_in_a_semicolon_file_are_read_by_what_the_file_shows() {
        // Volts of a bench with semicolons and decimal points. 0.000 can only be a decimal, so 3.301 is 3.301 V and not 3301.
        let s = Sheet::read(b"t;volts\n0.000;3.301\n0.001;3.299\n0.002;3.302\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [3.301, 3.299, 3.302]);
        assert!(s.notes.is_empty() && s.columns[1].odd == 0, "{:?}", s.notes);
        // With a decimal comma elsewhere the point groups the digits.
        let s = Sheet::read(b"t;grams\n0,5;3.301\n0,6;3.299\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [3301., 3299.]);
        // The mirror: commas between the cells and decimal commas in quotes. 2,5 shows what 1,250 is.
        let s = Sheet::read(b"a,b\n\"1,250\",\"2,5\"\n\"1,300\",\"3,5\"\n").unwrap();
        assert_eq!(s.columns[0].numbers().unwrap(), [1.25, 1.3]);
        // Points in a file with commas are decimals, with nothing to say.
        let s = Sheet::read(b"a,b\n1.250,7\n1.300,8\n").unwrap();
        assert_eq!((s.columns[0].numbers().unwrap(), s.notes.len()), (&[1.25, 1.3][..], 0));
        // A column that shows both signs settles nothing. The larger count decided before.
        let s = Sheet::read(b"v\tn\n1.5\t1\n2.5\t2\n3,5\t3\n1,250\t4\n").unwrap();
        assert!(s.columns[0].numbers().unwrap()[3].is_nan() && s.columns[0].odd == 1, "{s:?}");
    }

    #[test]
    fn a_comma_in_a_semicolon_file_is_the_decimal_sign_whatever_other_columns_show() {
        // 3,301 V of a German export: three volts and three tenths, also beside steps 1.1 and 1.2 and beside whole numbers.
        for text in ["pos;volts\n1.1;3,301\n1.2;3,299\n", "n;volts\n1;3,301\n2;3,299\n"] {
            let s = Sheet::read(text.as_bytes()).unwrap();
            assert_eq!((s.columns[1].numbers().unwrap(), s.columns[1].odd), (&[3.301, 3.299][..], 0), "{text:?}");
            assert!(s.notes.iter().any(|n| n.starts_with("volts: 2 cells such as 3,301 were read as 3.301") && n.contains("3,301 is 3301")), "{:?}", s.notes);
        }
        // A decimal comma elsewhere settles it, with nothing to say.
        let s = Sheet::read(b"t;volts\n0,5;3,301\n0,6;3,299\n").unwrap();
        assert_eq!((s.columns[1].numbers().unwrap(), s.notes.len()), (&[3.301, 3.299][..], 0));
        // Its own column says otherwise: 1,234.5 has the point before the decimals.
        let s = Sheet::read(b"n;grams\n1;1,234.5\n2;3,299\n").unwrap();
        assert_eq!(s.columns[1].numbers().unwrap(), [1234.5, 3299.]);
    }

    #[test]
    fn a_reading_that_another_column_decided_is_said() {
        // Two pins in "1,2" may be no decimal comma, and then the counts are 1250 and 1300.
        let s = Sheet::read(b"count,pins\n\"1,250\",\"1,2\"\n\"1,300\",\"3,4\"\n").unwrap();
        assert!(s.notes.iter().any(|n| n.starts_with("count: 2 cells such as 1,250 were read as 1.25") && n.contains("1,250 is 1250")), "{:?}", s.notes);
        // 3.301 is 3301 because of the decimal comma of another column.
        let s = Sheet::read(b"t;grams\n0,5;3.301\n0,6;3.299\n").unwrap();
        assert!(s.notes.iter().any(|n| n.contains("3.301 were read as 3301") && n.contains("decimal comma")), "{:?}", s.notes);
    }

    #[test]
    fn a_day_over_12_makes_the_whole_column_day_first() {
        // 03/04/2026 was always 4 March, and 13/04/2026 was no date at all.
        let s = Sheet::read(b"when,v\n03/04/2026,1\n13/04/2026,2\n").unwrap();
        assert!(s.columns[0].dates);
        assert_eq!(s.columns[0].numbers().unwrap(), [0., 10. * 86_400.]);
        assert_eq!(s.columns[0].odd, 0);
        // Month first where a month first date settles it.
        let s = Sheet::read(b"when,v\n03/04/2026,1\n04/13/2026,2\n").unwrap();
        assert_eq!(s.columns[0].numbers().unwrap(), [0., 40. * 86_400.]);
        // Where nothing settles it, month first, and it is said.
        let s = Sheet::read(b"when,v\n03/04/2026,1\n05/04/2026,2\n").unwrap();
        assert!(s.notes.iter().any(|n| n.contains("month first")), "{:?}", s.notes);
    }

    #[test]
    fn a_date_with_dashes_is_as_open_as_one_with_slashes() {
        // March 4 is day 63 of 2026 and April 3 day 93. 2026-01-01 is day 20 454 since 1970 (56 years with 14 leap days).
        let day = |n: f64| Some((20_454. + n - 1.) * 86_400.);
        assert_eq!((date("03-04-2026", false), date("03-04-2026", true)), (day(63.), day(93.)));
        assert_eq!((date("03.04.2026", false), date("03.04.2026", true)), (day(93.), day(93.)));
        assert_eq!((date("13-04-2026", false), date("04-13-2026", true)), (None, None));
        // Nothing settles it: month first, and it is said. A day over 12 settles it.
        let s = Sheet::read(b"when,v\n03-04-2026,1\n05-04-2026,2\n").unwrap();
        assert!(s.unsure_dates("when"), "{:?}", s.notes);
        let s = Sheet::read(b"when,v\n03-04-2026,1\n13-04-2026,2\n").unwrap();
        assert_eq!((s.columns[0].numbers().unwrap(), s.columns[0].odd, s.unsure_dates("when")), (&[0., 10. * 86_400.][..], 0, false));
    }

    #[test]
    fn the_whole_column_decides_the_order_of_day_and_month() {
        // A row an hour from 1 December 2026, day first. The 13th begins with row 289 of 480, and 500 rows of 1 December stand
        // above: the first 400 rows alone settle nothing. Day 1 to day 20 is 19 days, with 23 hours on the last.
        let mut t = String::from("when,v\n");
        (0..500).for_each(|_| t.push_str("01/12/2026 00:00,1\n"));
        (0..480).for_each(|h| t.push_str(&format!("{:02}/12/2026 {:02}:00,1\n", h / 24 + 1, h % 24)));
        let s = Sheet::read(t.as_bytes()).unwrap();
        let v = s.columns[0].numbers().unwrap();
        assert_eq!((v[499], v[500 + 24], v[979], s.columns[0].odd), (0., 86_400., (19. * 24. + 23.) * 3600., 0));
        // 1 December 2026 is day 335 of the year, and 2026-01-01 is day 20 454 since 1970.
        assert_eq!(s.starts, [("when".to_string(), (20_454. + 334.) * 86_400.)]);
        assert!(s.notes.is_empty(), "{:?}", s.notes);
        // One date that can only be day first and one that can only be month first: said, and the first is not read.
        let s = Sheet::read(b"when,v\n13/04/2026,1\n04/13/2026,2\n04/05/2026,3\n").unwrap();
        assert!(s.unsure_dates("when") && s.columns[0].odd == 1 && s.columns[0].numbers().unwrap()[0].is_nan(), "{s:?}");
        assert_eq!(s.kept["when"][&0], "13/04/2026");
    }

    #[test]
    fn a_row_of_imperial_units_is_units_and_not_names() {
        // Units that were not known made the row of units the names, and the names were skipped.
        let s = Sheet::read(b"Pressure,Load,Stroke\npsi,lbf,in\n1,2,3\n4,5,6\n").unwrap();
        assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("Pressure", "psi"), ("Load", "lbf"), ("Stroke", "in")]);
        assert!(s.notes.is_empty(), "{:?}", s.notes);
    }

    #[test]
    fn a_column_that_begins_late_keeps_its_words() {
        // The kind of a column is read from its first 400 rows. Remarks that begin after them were all lost.
        let mut t = String::from("t,note,late,when\n");
        (0..450).for_each(|i| t.push_str(&format!("{i},,,\n")));
        t.push_str("450,broke here,1.5,2026-12-13 10:00:00\n451,fine,2.5,2026-12-13 10:00:02\n");
        let s = Sheet::read(t.as_bytes()).unwrap();
        assert_eq!(s.rows, 452);
        assert_eq!((s.columns[1].text(0), s.columns[1].text(450), s.columns[1].text(451)), (String::new(), "broke here".into(), "fine".into()));
        assert_eq!(s.columns[1].odd, 0);
        // Numbers and dates that begin late are still numbers and dates.
        assert_eq!(s.columns[2].numbers().unwrap()[449..].iter().map(|x| x.to_string()).collect::<Vec<_>>(), ["NaN", "1.5", "2.5"]);
        assert!(s.columns[3].dates);
        assert_eq!(s.columns[3].numbers().unwrap()[450..], [0., 2.]);
    }
}
