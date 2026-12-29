//! Lists as people keep them: every cell of an Excel workbook (.xlsx, .xlsm) or of a text file, as it stands there.
//! Unlike [`crate::sheet`], which wants columns of numbers, nothing is guessed here: a cell that the file does not answer
//! for, such as a formula without its result, says so.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufReader, Cursor, Read};
use std::sync::Arc;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use zip::ZipArchive;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Empty,
    Text(Arc<str>),
    Number(f64),
    /// A number whose format shows it as a percentage, as the file holds it: 0.045 for a cell that shows 4.5%.
    Percent(f64),
    /// Days since 30 December 1899, as Excel counts them.
    Date(f64),
    /// A time of day, or how long something took, in days: 25 hours and a half are 1.0625.
    Span(f64),
    Yes(bool),
    /// #REF! and the like: the sheet itself shows an error.
    Fault(Arc<str>),
    /// The file says nothing that could be read here.
    Broken(Arc<str>),
    /// A formula, and the file does not hold what comes out of it. The formula itself, where it stands in the cell.
    Unsaved(Arc<str>),
}

/// A formula, and the column and the row in which its text stands. A cell that shares it with others has their text.
#[derive(Debug, Clone, PartialEq)]
pub struct Formula {
    pub text: Arc<str>,
    pub at: (u16, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its number in Excel: the first is 1.
    pub at: u32,
    pub hidden: bool,
    /// In order, without the empty ones. The first column is 0.
    pub cells: Vec<(u16, Value)>,
    /// The cells that hold a formula.
    pub formulas: Vec<(u16, Formula)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub name: String,
    pub hidden: bool,
    pub rows: Vec<Row>,
    /// The numbers of the rows of a text file that have separators and nothing else, in order. They are not in `rows`. In a file with
    /// one column these are the blank lines between its rows.
    pub empty: Vec<u32>,
    pub hidden_columns: BTreeSet<u16>,
    /// The unit or currency that the number format of a cell shows, such as mm in 0 "mm", by its row and column.
    pub units: HashMap<(u32, u16), Arc<str>>,
    /// Cells under a merged one that took its value.
    pub filled: usize,
    /// Formulas whose results are not in the file.
    pub unsaved: usize,
    /// Why it could not be read. It has no rows then.
    pub refused: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub name: String,
    pub sha256: String,
    pub pages: Vec<Page>,
    /// What a person should know about the file.
    pub notes: Vec<String>,
    /// What is missing from it: it counts as not checked.
    pub missing: Vec<String>,
    /// Why a chart of a text file may not be of the whole file. `missing` is in the words of the comparison of two lists,
    /// and holds less: a file cut inside a word leaves nothing to compare, and still is not whole.
    pub damage: Vec<String>,
    /// Semicolons between the cells: where that is usual, a comma stands in the numbers.
    pub semicolons: bool,
    /// It is a workbook, so it says which cells are formulas.
    pub workbook: bool,
}

/// Said behind the name of a sheet that holds a chart and no cells, in `missing`.
pub(crate) const NO_LIST: &str = " is a chart or dialog sheet, not a list. It was not compared";

/// More cells than this are not read.
const MOST: usize = 30_000_000;
/// All parts of a workbook together are not unpacked further than this: a small file can hold a lot of nothing.
const LARGEST: u64 = 2 << 30;
/// As many rows as Excel has.
pub(crate) const ROWS: usize = 1_048_576;

impl Row {
    pub fn cell(&self, col: u16) -> &Value {
        self.cells.binary_search_by_key(&col, |c| c.0).map_or(&Value::Empty, |i| &self.cells[i].1)
    }

    pub fn formula(&self, col: u16) -> Option<&Formula> {
        self.formulas.iter().find(|f| f.0 == col).map(|f| &f.1)
    }
}

/// The letters over a column: 0 is A, 27 is AB.
pub fn letters(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, char::from(b'A' + (i % 26) as u8));
        if i < 26 {
            return s;
        }
        i = i / 26 - 1;
    }
}

/// "AB12" as column 27 and row 12.
fn place(s: &[u8]) -> Option<(u16, u32)> {
    let n = s.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    let col = s[..n].iter().try_fold(0u32, |a, b| a.checked_mul(26)?.checked_add(u32::from(b.to_ascii_uppercase() - b'A') + 1))?;
    let row: u32 = std::str::from_utf8(&s[n..]).ok()?.parse().ok()?;
    ((1..=16_384).contains(&col) && row > 0).then(|| (col as u16 - 1, row))
}

/// Year, month and day of a count of days since 30 December 1899 (Howard Hinnant's way).
fn calendar(days: i64) -> (i64, i64, i64) {
    let z = days - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// The same the other way. None when the day is not in the calendar.
pub fn days(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1900..10_000).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (y2, m2) = (if m <= 2 { y - 1 } else { y }, (m + 9) % 12);
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let n = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1 - 719_468 + 25_569;
    (calendar(n) == (y, m, d)).then_some(n)
}

/// A number as Excel shows it when nobody chose a format: fifteen digits at most.
pub fn plain(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let v: f64 = format!("{v:.14e}").parse().unwrap_or(v);
    if (1e-5..1e15).contains(&v.abs()) { format!("{v}") } else { format!("{v:e}").replace('e', "E") }
}

/// A share as its percentage: 0.045 is 4.5. The decimal point is moved in the digits, since 0.07 * 100 is a little more than 7 and
/// would be past a limit of 7.
pub(crate) fn hundred(v: f64) -> f64 {
    let text = format!("{v:e}");
    text.split_once('e').and_then(|(digits, power)| format!("{digits}e{}", power.parse::<i32>().ok()? + 2).parse().ok()).unwrap_or(v * 100.)
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Empty => Ok(()),
            Value::Text(s) | Value::Fault(s) | Value::Broken(s) => f.write_str(s),
            Value::Number(v) => f.write_str(&plain(*v)),
            Value::Percent(v) => write!(f, "{}%", plain(hundred(*v))),
            Value::Yes(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Value::Unsaved(t) if t.is_empty() => f.write_str("(formula, no saved result)"),
            Value::Unsaved(t) => write!(f, "={t}"),
            Value::Span(v) => {
                let t = (v.abs() * 86_400.).round() as i64;
                write!(f, "{}{:02}:{:02}:{:02}", if *v < 0. { "-" } else { "" }, t / 3600, t / 60 % 60, t % 60)
            }
            Value::Date(v) => {
                let ms = (v * 86_400_000.).round() as i64;
                let (day, t) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000) / 1000);
                let (y, m, d) = calendar(day);
                let time = format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
                if t == 0 { write!(f, "{y:04}-{m:02}-{d:02}") } else { write!(f, "{y:04}-{m:02}-{d:02} {time}") }
            }
        }
    }
}

// ---------- text files

/// A text file as letters: UTF-8, UTF-16 with its mark, or the Western letters of Windows. The second is a note.
fn text(bytes: &[u8]) -> Result<(String, Option<String>), String> {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.chunks_exact(2).map(|b| f([b[0], b[1]])).collect::<Vec<_>>());
    match bytes {
        [0xff, 0xfe, b @ ..] => return Ok((wide(b, u16::from_le_bytes), None)),
        [0xfe, 0xff, b @ ..] => return Ok((wide(b, u16::from_be_bytes), None)),
        _ => {}
    }
    if let Ok(t) = std::str::from_utf8(bytes) {
        return if t.contains('\0') { Err("it is not a text file or an Excel workbook".into()) } else { Ok((t.trim_start_matches('\u{feff}').into(), None)) };
    }
    if bytes.contains(&0) {
        return Err("it is not a text file or an Excel workbook".into());
    }
    // Windows-1252 differs from Latin-1 only here.
    const W: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    Ok((bytes.iter().map(|b| if (0x80..0xa0).contains(b) { W[*b as usize - 0x80] } else { *b as char }).collect(), Some("The file is not UTF-8. Windows-1252 assumed. Check symbols such as µ and Ω.".into())))
}

/// Text taken apart into rows of cells. Quotes hold commas and line breaks together, and two of them are one. Also says
/// whether a quote was still open at the end.
fn records(t: &str, by: char, most: usize) -> (Vec<Vec<String>>, bool) {
    let (mut rows, mut row, mut cell, mut quoted, mut count) = (vec![], vec![], String::new(), false, 0);
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            match c {
                '"' if it.peek() == Some(&'"') => { it.next(); cell.push('"') }
                '"' => quoted = false,
                _ => cell.push(c),
            }
        } else if c == '"' && cell.trim().is_empty() {
            cell.clear();
            quoted = true;
        } else if c == by {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && it.peek() == Some(&'\n') {
                it.next();
            }
            row.push(std::mem::take(&mut cell));
            count += row.len();
            rows.push(std::mem::take(&mut row));
            // The caller refuses a file with more cells than MOST, and need not have all of them for that.
            if rows.len() == most || count > MOST {
                return (rows, false);
            }
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    (rows, quoted)
}

fn from_text(bytes: &[u8], book: &mut Book) -> Result<(), String> {
    let (t, note) = text(bytes)?;
    book.notes.extend(note);
    // UTF-16 has two bytes for each sign. One byte more is half of a sign, and the reader drops it.
    if (bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff])) && bytes.len() % 2 == 1 {
        let why = "The file is UTF-16 and ends in the middle of a sign, so it may be cut and rows may be lost";
        book.missing.push(why.into());
        book.damage.push(format!("{why}."));
    }
    let mut t = t.as_str();
    if t.trim_start().starts_with('<') {
        return Err("it contains HTML or XML, not a list, despite its file extension. Open it in Excel and save it as .xlsx".into());
    }
    // "sep=;" in the first line tells Excel the separator.
    let mut named = None;
    if let Some(l) = t.lines().next().filter(|l| l.to_lowercase().starts_with("sep=")) {
        named = l.chars().nth(4).or(Some('\t'));
        t = &t[l.len()..];
        t = t.strip_prefix("\r\n").or(t.strip_prefix('\n')).unwrap_or(t);
    }
    // The separator is the one that cuts most lines into the same number of cells, and of two the one that makes more.
    let by = named.unwrap_or_else(|| ['\t', ';', ',', '|'].into_iter().rev().max_by_key(|by| {
        let mut counts: HashMap<usize, usize> = HashMap::new();
        records(t, *by, 200).0.iter().filter(|r| r.len() > 1).for_each(|r| *counts.entry(r.len()).or_default() += 1);
        counts.into_iter().map(|(wide, n)| (n, wide)).max().unwrap_or((0, 0))
    }).unwrap_or(','));
    book.semicolons = by == ';';
    let (rows, open) = records(t, by, usize::MAX);
    if open {
        book.missing.push("The file ends inside a quoted cell. It may be incomplete, or a quotation mark may be missing. Rows may have been lost".into());
    }
    // A table that may not be whole: a file that ends right after a number, or lines with fewer cells than the rest.
    let (before, opened) = (usize::from(named.is_some()), rows.len());
    if open {
        book.damage.push("The file ends inside a quoted cell, so rows may be lost. A quotation mark may be missing.".into());
    } else if !quarter_report::ends_its_line(t) {
        book.damage.push("The file ends without a line end, so its last cell may be cut (12.5 kept as 12). Add a line end at the end of the file, or export it again.".into());
    }
    if !open && !quarter_report::ends_its_line(t) && !t.trim_end().ends_with('"') && rows.last().and_then(|r| r.last()).map(|l| l.trim()).is_some_and(|l| l.parse::<f64>().is_ok() || !l.ends_with('%') && crate::lists::is_number(l)) {
        book.missing.push(format!("The file ends right after the number in row {}, with no line end, so that number may be cut (12.5 kept as 12) and was not trusted. To fix it, add a line end at the end of the file, or export it again", opened + before));
    }
    let mut widths: HashMap<usize, usize> = HashMap::new();
    rows.iter().filter(|r| r.len() > 1).for_each(|r| *widths.entry(r.len()).or_default() += 1);
    if let Some(wide) = widths.iter().max_by_key(|(w, n)| (**n, **w)).map(|(w, _)| *w)
        && let (Some(a), Some(b)) = (rows.iter().position(|r| r.len() == wide), rows.iter().rposition(|r| r.len() == wide))
    {
        // A row whose only filled cell is the first is a title of a section ("Fasteners" between the parts): it is a line of the
        // list like another, and no cell of it is lost. A row with more cells filled, and fewer than the rest, may have lost some.
        let title = |r: &Vec<String>| !r[0].trim().is_empty() && r[1..].iter().all(|c| c.trim().is_empty());
        // For a chart, from the names to the end of the file: a row with fewer cells, also the last one, and a row with a cell
        // beyond the last name (a separator inside a cell that is not in quotes).
        let filled = |c: &[String]| c.iter().any(|c| !c.trim().is_empty());
        let uneven: Vec<usize> = (a..rows.len()).filter(|i| { let r = &rows[*i]; (r.len() < wide && filled(r) && !title(r)) || (r.len() > wide && filled(&r[wide..])) }).collect();
        if let Some(f) = uneven.first() {
            let n = uneven.len();
            book.damage.push(format!("{n} {} another number of cells than the rest ({wide}), so a cell may be lost or stand under the wrong name. The first is row {}.", if n == 1 { "row has" } else { "rows have" }, f + 1 + before));
        }
        let short: Vec<usize> = (a..=b).filter(|i| rows[*i].len() < wide && rows[*i].iter().any(|c| !c.trim().is_empty()) && !title(&rows[*i])).collect();
        if let Some(f) = short.first() {
            let n = short.len();
            book.missing.push(format!("{n} {} between the first and the last row {} fewer cells than the rest ({wide}), so a cell or the end of the line may be lost and {} not compared as whole. The first is row {}", if n == 1 { "row" } else { "rows" }, if n == 1 { "has" } else { "have" }, if n == 1 { "it was" } else { "they were" }, f + 1 + before));
        }
    }
    if rows.iter().map(Vec::len).sum::<usize>() > MOST || rows.iter().any(|r| r.len() > 16_384) {
        return Err(format!("it has more than {} million cells, or more than 16,384 columns", MOST / 1_000_000));
    }
    let first = u32::from(named.is_some());
    let one = rows.iter().all(|r| r.len() == 1);
    let last = rows.iter().rposition(|r| r.iter().any(|c| !c.is_empty()));
    let empty = rows.iter().enumerate().filter(|(i, r)| r.iter().all(String::is_empty) && (r.len() > 1 || (one && Some(*i) < last))).map(|(i, _)| i as u32 + 1 + first).collect();
    let mut known: HashMap<String, Arc<str>> = HashMap::new();
    let rows: Vec<Row> = rows.into_iter().enumerate().map(|(i, r)| Row {
        at: i as u32 + 1 + first,
        hidden: false,
        formulas: vec![],
        cells: r.into_iter().enumerate().filter(|c| !c.1.is_empty()).map(|(k, s)| (k as u16, Value::Text(match known.get(&s) { Some(a) => a.clone(), None => { let a: Arc<str> = s.as_str().into(); known.insert(s, a.clone()); a } }))).collect(),
    }).filter(|r| !r.cells.is_empty()).collect();
    if rows.is_empty() {
        return Err("the file is empty".into());
    }
    book.pages.push(Page { rows, empty, ..Page::default() });
    Ok(())
}

// ---------- workbooks

struct Zip<'a> {
    files: ZipArchive<Cursor<&'a [u8]>>,
    /// How much may still be unpacked.
    left: u64,
}

fn attribute(e: &BytesStart, name: &[u8]) -> Option<String> {
    let a = e.attributes().with_checks(false).flatten().find(|a| a.key.local_name().as_ref() == name)?;
    let raw = String::from_utf8_lossy(&a.value);
    Some(quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or_else(|_| raw.clone().into_owned()))
}

fn yes(v: Option<String>) -> bool {
    v.is_some_and(|v| v == "1" || v == "true")
}

/// Goes through one part of the workbook. `f` gets each beginning, each end (with None) and each piece of text.
enum Piece<'a> {
    Start(&'a BytesStart<'a>),
    End(&'a [u8]),
    Text(&'a str),
}

fn walk(zip: &mut Zip, name: &str, mut f: impl FnMut(Piece) -> Result<(), String>) -> Result<(), String> {
    let file = zip.files.by_name(name).map_err(|_| format!("its part {name} is missing"))?;
    let most = zip.left;
    let mut r = Reader::from_reader(BufReader::with_capacity(1 << 16, file.take(most)));
    r.config_mut().expand_empty_elements = true;
    let (mut buf, mut depth) = (vec![], 0usize);
    let bad = |e: &dyn std::fmt::Display| format!("its part {name} is damaged ({e})");
    loop {
        buf.clear();
        let next = r.read_event_into(&mut buf);
        if r.buffer_position() >= most {
            return Err("it is too large when it is unpacked".into());
        }
        match next.map_err(|e| bad(&e))? {
            Event::Start(e) => {
                depth += 1;
                f(Piece::Start(&e))?
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                f(Piece::End(e.local_name().as_ref()))?
            }
            Event::Text(t) => f(Piece::Text(&t.decode().map_err(|e| bad(&e))?))?,
            Event::CData(t) => f(Piece::Text(&t.decode().map_err(|e| bad(&e))?))?,
            Event::GeneralRef(t) => {
                let c = match t.resolve_char_ref().map_err(|e| bad(&e))? {
                    Some(c) => c,
                    None => match &*t { b"amp" => '&', b"lt" => '<', b"gt" => '>', b"quot" => '"', b"apos" => '\'', _ => return Err(bad(&"a sign that nobody explains")) },
                };
                f(Piece::Text(c.encode_utf8(&mut [0; 4])))?
            }
            Event::Eof if depth > 0 => return Err(bad(&"incomplete")),
            Event::Eof => {
                zip.left -= r.buffer_position();
                return Ok(());
            }
            _ => {}
        }
    }
}

/// Excel writes signs that XML cannot hold as _x000D_.
fn unescaped(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("_x") {
        out += &rest[..i];
        let code = rest.get(i + 2..i + 6).filter(|_| rest.as_bytes().get(i + 6) == Some(&b'_')).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match code {
            Some(c) => { out.push(c); rest = &rest[i + 7..] }
            None => { out += "_x"; rest = &rest[i + 2..] }
        }
    }
    out + rest
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Day,
    Time,
    /// [h]:mm, which goes on after 24 hours.
    Span,
    /// "00000": a number that is shown with zeros before it.
    Zeros(usize),
    /// "0.0%": shown a hundred times as large, with the sign behind it.
    Percent,
}

/// What a number format makes of a number.
fn look(code: &str) -> Look {
    let first = code.split(';').next().unwrap_or("");
    if first.len() > 1 && first.len() < 40 && first.bytes().all(|b| b == b'0') {
        return Look::Zeros(first.len());
    }
    let (mut bare, mut it) = (String::new(), first.chars());
    while let Some(c) = it.next() {
        match c {
            '"' => _ = it.find(|c| *c == '"'),
            '\\' | '_' | '*' => _ = it.next(),
            '[' => {
                let inside: String = it.by_ref().take_while(|c| *c != ']').collect();
                // [h] counts the hours. The others are colours, conditions and currencies.
                if !inside.is_empty() && inside.to_lowercase().chars().all(|c| matches!(c, 'h' | 'm' | 's')) {
                    return Look::Span;
                }
            }
            c => bare.push(c.to_ascii_lowercase()),
        }
    }
    match bare {
        b if b.contains('%') => Look::Percent,
        b if b.contains("general") => Look::Plain,
        b if b.contains(['d', 'y']) => Look::Day,
        b if b.contains(['h', 's']) => Look::Time,
        b if b.contains('m') => Look::Day,
        _ => Look::Plain,
    }
}

/// The letters and signs of currencies that a format writes beside a number. None when it writes no unit.
fn unit_of(code: &str) -> Option<Arc<str>> {
    let (mut unit, mut it) = (String::new(), code.chars());
    while let Some(c) = it.next() {
        match c {
            ';' => break,
            '"' => unit.extend(it.by_ref().take_while(|c| *c != '"')),
            '\\' => unit.extend(it.next()),
            '_' | '*' => _ = it.next(),
            '[' => {
                // [$€-407] is a currency and its country. The others are colours, conditions and hours.
                let inside: String = it.by_ref().take_while(|c| *c != ']').collect();
                unit.extend(inside.strip_prefix('$').and_then(|c| c.split('-').next()));
            }
            '$' | '€' | '£' | '¥' => unit.push(c),
            _ => {}
        }
    }
    unit.retain(|c| !c.is_whitespace());
    unit.chars().any(|c| c.is_alphabetic() || "$€£¥¢₩₪₫₭₮₱₲₴₵₸₹₺₼₽฿°\"'′″%‰".contains(c)).then(|| unit.into())
}

/// What each style shows a number as, and the unit that it writes beside it.
type Looks = (Vec<Look>, Vec<Option<Arc<str>>>);

fn looks(zip: &mut Zip, name: &str) -> Result<Looks, String> {
    let (mut codes, mut all, mut inside) = (HashMap::new(), vec![], false);
    let mut units = vec![];
    walk(zip, name, |p| {
        match p {
            Piece::Start(e) => match e.local_name().as_ref() {
                b"numFmt" => {
                    let code = attribute(e, b"formatCode").unwrap_or_default();
                    codes.insert(attribute(e, b"numFmtId").unwrap_or_default(), (look(&code), unit_of(&code)));
                }
                b"cellXfs" => inside = true,
                b"xf" if inside => {
                    let id = attribute(e, b"numFmtId").unwrap_or_default();
                    let own = match id.parse::<u32>() { Ok(9 | 10) => Look::Percent, Ok(18..=21 | 45 | 47) => Look::Time, Ok(46) => Look::Span, Ok(14..=17 | 22 | 27..=36 | 50..=58) => Look::Day, _ => Look::Plain };
                    let (look, unit) = codes.get(&id).cloned().unwrap_or((own, None));
                    all.push(look);
                    units.push(unit);
                    if all.len() > 100_000 {
                        return Err("it has more formats than Excel takes".into());
                    }
                }
                _ => {}
            },
            Piece::End(b"cellXfs") => inside = false,
            _ => {}
        }
        Ok(())
    })?;
    Ok((all, units))
}

fn shared(zip: &mut Zip, name: &str) -> Result<Vec<Arc<str>>, String> {
    let (mut all, mut s, mut on, mut sound) = (vec![], String::new(), false, false);
    let none: Arc<str> = "".into();
    walk(zip, name, |p| {
        match p {
            // How a Japanese word is spoken stands beside it, and is not part of it.
            Piece::Start(e) => match e.local_name().as_ref() { b"rPh" => sound = true, b"t" => on = !sound, _ => {} },
            Piece::End(b"rPh") => sound = false,
            Piece::End(b"t") => on = false,
            Piece::End(b"si") => {
                all.push(if s.is_empty() { none.clone() } else { unescaped(&std::mem::take(&mut s)).into() });
                if all.len() > MOST {
                    return Err(format!("it has more than {} million texts", MOST / 1_000_000));
                }
            }
            Piece::Text(t) if on => s += t,
            _ => {}
        }
        Ok(())
    })?;
    Ok(all)
}

struct Around {
    words: Vec<Arc<str>>,
    looks: Vec<Look>,
    units: Vec<Option<Arc<str>>>,
    from_1904: bool,
    /// The file asks to be worked out anew when it is opened, so what it holds for its formulas may be anything.
    anew: bool,
}

fn page(zip: &mut Zip, name: &str, a: &Around, cells: &mut usize) -> Result<Page, String> {
    let mut p = Page::default();
    let mut merged: Vec<((u16, u32), (u16, u32))> = vec![];
    let mut row = Row { at: 0, hidden: false, cells: vec![], formulas: vec![] };
    // Formulas that one cell holds for several, by their number.
    let (mut family, mut families): (Option<String>, HashMap<String, Formula>) = (None, HashMap::new());
    let (mut at, mut kind, mut style, mut formula, mut value, mut inline) = (0u16, String::new(), 0usize, None::<String>, None::<String>, String::new());
    let (mut on_formula, mut on_value, mut on_text, mut sound) = (false, false, false, false);
    let (mut next, mut wrong, mut unsaved) = (0u16, false, 0usize);
    walk(zip, name, |x| {
        match x {
            Piece::Start(e) => match e.local_name().as_ref() {
                b"row" => {
                    let n = attribute(e, b"r").and_then(|r| r.parse().ok()).unwrap_or(row.at + 1);
                    row = Row { at: n, hidden: yes(attribute(e, b"hidden")), cells: vec![], formulas: vec![] };
                    next = 0;
                }
                b"c" => {
                    at = attribute(e, b"r").and_then(|r| place(r.as_bytes())).map_or(next, |p| p.0);
                    next = at.saturating_add(1);
                    kind = attribute(e, b"t").unwrap_or_default();
                    style = attribute(e, b"s").and_then(|s| s.parse().ok()).unwrap_or(0);
                    (formula, value) = (None, None);
                    inline.clear();
                }
                b"f" => (on_formula, formula, family) = (true, Some(String::new()), attribute(e, b"si")),
                b"v" => (on_value, value) = (true, Some(String::new())),
                b"rPh" => sound = true,
                b"t" => on_text = !sound,
                b"mergeCell" => {
                    let r = attribute(e, b"ref").unwrap_or_default();
                    merged.extend(r.split_once(':').and_then(|(a, b)| Some((place(a.as_bytes())?, place(b.as_bytes())?))));
                    if merged.len() > ROWS {
                        return Err("it has more merged cells than Excel has rows".into());
                    }
                }
                b"col" if yes(attribute(e, b"hidden")) => {
                    let n = |k: &[u8]| attribute(e, k).and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
                    p.hidden_columns.extend((n(b"min")..=n(b"max").min(16_384)).filter(|c| *c > 0).map(|c| c - 1));
                }
                _ => {}
            },
            Piece::Text(t) => {
                if on_formula {
                    formula.get_or_insert_default().push_str(t);
                } else if on_value {
                    value.get_or_insert_default().push_str(t);
                } else if on_text {
                    inline += t;
                }
            }
            Piece::End(b"f") => on_formula = false,
            Piece::End(b"v") => on_value = false,
            Piece::End(b"t") => on_text = false,
            Piece::End(b"rPh") => sound = false,
            Piece::End(b"c") => {
                let v = value.take();
                let words = |s: &str| if s.is_empty() { Value::Empty } else { Value::Text(s.into()) };
                if let Some(t) = &formula {
                    let own = || Formula { text: t.as_str().into(), at: (at, row.at) };
                    let form = if t.is_empty() { family.as_ref().and_then(|f| families.get(f)).cloned().unwrap_or_else(own) } else { own() };
                    if let Some(f) = family.take().filter(|_| !t.is_empty()) {
                        families.insert(f, form.clone());
                    }
                    row.formulas.push((at, form));
                }
                let x = if let Some(t) = formula.take().filter(|_| a.anew || v.is_none() || v.as_deref() == Some("") && kind != "str") {
                    unsaved += 1;
                    Value::Unsaved(t.into())
                } else {
                    match (kind.as_str(), v) {
                        ("inlineStr", _) => words(&unescaped(&inline)),
                        (_, None) => Value::Empty,
                        ("s", Some(v)) => match v.trim().parse::<usize>().ok().and_then(|i| a.words.get(i)) {
                            Some(w) if w.is_empty() => Value::Empty,
                            Some(w) => Value::Text(w.clone()),
                            None => Value::Broken("(text missing in the file)".into()),
                        },
                        ("str", Some(v)) => words(&unescaped(&v)),
                        ("b", Some(v)) => Value::Yes(v.trim() == "1" || v.trim() == "true"),
                        ("e", Some(v)) => Value::Fault(v.as_str().into()),
                        ("d", Some(v)) => moment(&v).map_or_else(|| words(&v), Value::Date),
                        (_, Some(v)) => match (v.trim().parse::<f64>().ok().filter(|v| v.is_finite()), a.looks.get(style).copied().unwrap_or(Look::Plain)) {
                            (None, _) if v.is_empty() => Value::Empty,
                            (None, _) => Value::Broken("(unreadable number)".into()),
                            // Below a day there is only the time. A large number that is shown as a time is a day with its time.
                            (Some(n), Look::Span) => Value::Span(n),
                            (Some(n), Look::Time) if n < 1000. => Value::Span(n),
                            (Some(n), Look::Day | Look::Time) if n < 1. => Value::Span(n),
                            // Excel believes that 1900 had a 29 February, so its first days are one off.
                            (Some(n), Look::Day | Look::Time) if !a.from_1904 && (60. ..61.).contains(&n) => Value::Text("1900-02-29".into()),
                            (Some(n), Look::Day | Look::Time) => Value::Date(if a.from_1904 { n + 1462. } else if n < 60. { n + 1. } else { n }),
                            (Some(_), Look::Plain) if long(v.trim()) => Value::Text(v.trim().into()),
                            (Some(n), Look::Zeros(wide)) if n >= 0. && n == n.trunc() && n < 1e15 => Value::Text(format!("{:0wide$}", n as u64).into()),
                            (Some(n), Look::Percent) if hundred(n).is_finite() => Value::Percent(n),
                            (Some(n), _) => Value::Number(n),
                        },
                    }
                };
                if x != Value::Empty {
                    wrong |= row.cells.last().is_some_and(|c| c.0 >= at);
                    if let (Value::Number(_) | Value::Percent(_), Some(Some(unit))) = (&x, a.units.get(style)) {
                        p.units.insert((row.at, at), unit.clone());
                    }
                    row.cells.push((at, x));
                    *cells += 1;
                    if *cells > MOST {
                        return Err(format!("it has more than {} million cells", MOST / 1_000_000));
                    }
                }
            }
            Piece::End(b"row") => {
                if std::mem::take(&mut wrong) {
                    row.cells.sort_by_key(|c| c.0);
                    if row.cells.windows(2).any(|c| c[0].0 == c[1].0) {
                        return Err(format!("row {} has two cells in the same column", row.at));
                    }
                }
                if !row.cells.is_empty() {
                    let done = Row { at: row.at, hidden: row.hidden, cells: std::mem::take(&mut row.cells), formulas: std::mem::take(&mut row.formulas) };
                    p.rows.push(done);
                }
                if p.rows.len() > ROWS {
                    return Err("it has more rows than Excel takes".into());
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    p.unsaved = unsaved;
    if !p.rows.is_sorted_by_key(|r| r.at) {
        p.rows.sort_by_key(|r| r.at);
    }
    // A cell that is merged over several rows holds for each of them.
    let mut steps = 0;
    for ((c, from), (_, to)) in merged.into_iter().filter(|m| m.1.1 > m.0.1) {
        let first = p.rows.partition_point(|r| r.at < from);
        let Some(v) = p.rows.get(first).filter(|r| r.at == from).map(|r| r.cell(c).clone()).filter(|v| *v != Value::Empty) else { continue };
        for r in p.rows[first + 1..].iter_mut().take_while(|r| r.at <= to) {
            steps += 1;
            if steps > MOST {
                return Err("its merged cells overlap".into());
            }
            if let Err(i) = r.cells.binary_search_by_key(&c, |x| x.0) {
                r.cells.insert(i, (c, v.clone()));
                if let Some(unit) = p.units.get(&(from, c)).cloned() {
                    p.units.insert((r.at, c), unit);
                }
                p.filled += 1;
            }
        }
    }
    Ok(p)
}

/// A whole number with more digits than a number in a computer keeps. Zeros at its end are no digits that could be lost.
pub fn long(s: &str) -> bool {
    let t = s.strip_prefix('-').unwrap_or(s);
    t.bytes().all(|b| b.is_ascii_digit()) && t.trim_start_matches('0').trim_end_matches('0').len() > 15
}

/// A formula with each of its references as `say` writes it: whether the column is fixed by a $, the column, and the same of
/// the row.
fn references(f: &str, say: impl Fn((bool, u16), (bool, u32)) -> String) -> String {
    let (mut out, mut rest) = (String::new(), f);
    while let Some(c) = rest.chars().next() {
        let name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '\\');
        // Words in quotes and names of sheets stay as they are.
        let n = if c == '"' || c == '\'' { rest[1..].find(c).map_or(rest.len(), |i| i + 2) } else if name(c) { rest.find(|c| !name(c)).unwrap_or(rest.len()) } else { c.len_utf8() };
        let (word, after) = rest.split_at(n);
        let (c_fixed, w) = word.strip_prefix('$').map_or((false, word), |w| (true, w));
        let (letters, digits) = w.split_at(w.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(w.len()));
        let (r_fixed, digits) = digits.strip_prefix('$').map_or((false, digits), |d| (true, d));
        match place(format!("{letters}{digits}").as_bytes()).filter(|_| !letters.is_empty() && !after.starts_with(['(', '!'])) {
            Some((c, r)) => out += &say((c_fixed, c), (r_fixed, r)),
            None => out += word,
        }
        rest = after;
    }
    out
}

/// A formula with its references written from where it stands: B2*$C$1 in D2 is R[0]C[-2]*R1C3.
fn relative(f: &str, col: u16, row: u32) -> String {
    references(f, |(c_fixed, c), (r_fixed, r)| {
        let r = if r_fixed { format!("R{r}") } else { format!("R[{}]", i64::from(r) - i64::from(row)) };
        r + &if c_fixed { format!("C{}", c + 1) } else { format!("C[{}]", i32::from(c) - i32::from(col)) }
    })
}

impl Formula {
    /// The same in every cell that a formula was copied to.
    pub fn form(&self) -> String {
        relative(&self.text, self.at.0, self.at.1)
    }

    /// Whether two formulas do the same, each from its own cell. One that the file does not tell is like no other.
    pub fn same(&self, other: &Formula) -> bool {
        !self.text.is_empty() && (self == other || self.form() == other.form())
    }

    /// As Excel shows it in a cell.
    pub fn shown(&self, col: u16, row: u32) -> String {
        if self.text.is_empty() {
            return "(formula not given in the file)".into();
        }
        let (dc, dr) = (i64::from(col) - i64::from(self.at.0), i64::from(row) - i64::from(self.at.1));
        "=".to_string() + &references(&self.text, |(c_fixed, c), (r_fixed, r)| {
            let (c, r) = (i64::from(c) + if c_fixed { 0 } else { dc }, i64::from(r) + if r_fixed { 0 } else { dr });
            if c < 0 || r < 1 { "#REF!".into() } else { format!("{}{}{}{r}", if c_fixed { "$" } else { "" }, letters(c as usize), if r_fixed { "$" } else { "" }) }
        })
    }
}

/// "2026-12-15T10:30:00" as Excel counts days.
fn moment(s: &str) -> Option<f64> {
    let (d, t) = s.trim().trim_end_matches('Z').split_once('T').unwrap_or((s.trim(), "0:0:0"));
    let d: Vec<i64> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<f64> = t.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = d.as_slice() else { return None };
    Some(days(*y, *m, *d)? as f64 + t.iter().zip([3600., 60., 1.]).map(|(a, b)| a * b).sum::<f64>() / 86_400.)
}

/// Where a part that another one names lies: "../a/b.xml" beside "xl/workbook.xml".
fn beside(from: &str, to: &str) -> String {
    if let Some(t) = to.strip_prefix('/') {
        return t.into();
    }
    let mut at: Vec<&str> = from.split('/').collect();
    at.pop();
    to.split('/').for_each(|x| match x { ".." => _ = at.pop(), "." => {} x => at.push(x) });
    at.join("/")
}

/// The parts that a part names: its id, what it is, and where.
fn links(zip: &mut Zip, of: &str) -> Result<Vec<(String, String, String)>, String> {
    let name = of.rsplit_once('/').map_or_else(|| format!("_rels/{of}.rels"), |(d, n)| format!("{d}/_rels/{n}.rels"));
    let mut all = vec![];
    walk(zip, &name, |p| {
        if let Piece::Start(e) = p && e.local_name().as_ref() == b"Relationship" {
            let a = |n: &[u8]| attribute(e, n).unwrap_or_default();
            all.push((a(b"Id"), a(b"Type").rsplit('/').next().unwrap_or_default().into(), beside(of, &a(b"Target"))));
        }
        Ok(())
    })?;
    Ok(all)
}

fn from_workbook(bytes: &[u8], book: &mut Book) -> Result<(), String> {
    let files = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "the Excel workbook is damaged or incomplete")?;
    let mut zip = Zip { files, left: LARGEST };
    book.workbook = true;
    let main = links(&mut zip, "")?.into_iter().find(|l| l.1 == "officeDocument").map(|l| l.2).ok_or("it is an archive without an Excel workbook")?;
    if main.ends_with(".bin") {
        return Err("it is a binary workbook (.xlsb). Save it as .xlsx in Excel".into());
    }
    let parts = links(&mut zip, &main)?;
    let (mut names, mut a) = (vec![], Around { words: vec![], looks: vec![], units: vec![], from_1904: false, anew: false });
    walk(&mut zip, &main, |p| {
        if let Piece::Start(e) = p {
            match e.local_name().as_ref() {
                b"sheet" => names.push((attribute(e, b"name").unwrap_or_default(), attribute(e, b"id").unwrap_or_default(), attribute(e, b"state").is_some_and(|s| s != "visible"))),
                b"workbookPr" => a.from_1904 = yes(attribute(e, b"date1904")),
                b"calcPr" => a.anew = yes(attribute(e, b"fullCalcOnLoad")),
                _ => {}
            }
        }
        Ok(())
    })?;
    if names.is_empty() || names.len() > 5000 {
        return Err(if names.is_empty() { "there is no sheet in it" } else { "it has more than 5000 sheets" }.into());
    }
    if let Some(l) = parts.iter().find(|l| l.1 == "sharedStrings") {
        a.words = shared(&mut zip, &l.2)?;
    }
    if let Some(l) = parts.iter().find(|l| l.1 == "styles") {
        (a.looks, a.units) = looks(&mut zip, &l.2)?;
    }
    let mut cells = 0;
    for (name, id, hidden) in names {
        let Some(l) = parts.iter().find(|l| l.0 == id) else {
            book.pages.push(Page { name, hidden, refused: Some("the file does not contain it".into()), ..Page::default() });
            continue;
        };
        if l.1 != "worksheet" {
            book.missing.push(format!("\"{name}\"{NO_LIST}"));
            continue;
        }
        let p = page(&mut zip, &l.2, &a, &mut cells).unwrap_or_else(|e| Page { refused: Some(e), ..Page::default() });
        book.pages.push(Page { name, hidden, ..p });
    }
    if a.anew && book.pages.iter().any(|p| p.unsaved > 0) {
        book.notes.push("The file asks Excel to recalculate its formulas when it opens, so its saved results were not used. Open it in Excel, save it, and reload it here".into());
    }
    if book.pages.iter().all(|p| p.rows.is_empty() && p.refused.is_none()) {
        return Err("the file is empty".into());
    }
    Ok(())
}

impl Book {
    /// `name` is only shown. What the file is, its first bytes say.
    pub fn read(name: &str, bytes: &[u8]) -> Result<Book, String> {
        let mut b = Book { name: name.into(), sha256: quarter_report::sha256(bytes), ..Book::default() };
        if bytes.is_empty() {
            return Err("it is empty".into());
        }
        if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
            return Err("it is password protected or in the old .xls format. Open it in Excel and save it as .xlsx without a password".into());
        }
        if bytes.starts_with(b"PK") { from_workbook(bytes, &mut b)? } else { from_text(bytes, &mut b)? }
        // A file with the ending of a workbook that is no zip was cut before its second byte, or is a text file with the wrong ending.
        let ending = name.rsplit('.').next().map(str::to_ascii_lowercase).unwrap_or_default();
        if matches!(ending.as_str(), "xlsx" | "xlsm" | "xltx" | "xltm") && !bytes.starts_with(b"PK") {
            b.missing.push("It is named like a workbook, and it is no workbook (a workbook is a zip that begins with PK), so it was read as text. It may be a workbook that was cut or damaged, or a text file with the wrong ending".into());
        }
        Ok(b)
    }

    pub fn open(path: &std::path::Path) -> Result<Book, String> {
        let bytes = quarter_report::read_file(path, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
        Book::read(&path.file_name().unwrap_or_default().to_string_lossy(), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formats() {
        for (code, want) in [("General", Look::Plain), ("m/d/yyyy", Look::Day), ("[h]:mm", Look::Span), ("h:mm AM/PM", Look::Time), ("mm:ss.0", Look::Time), ("mmm", Look::Day), ("d/m/yy h:mm", Look::Day), ("0.00 \"mm\"", Look::Plain), ("0\\m\\m", Look::Plain), ("[Red]0.0", Look::Plain), ("[$-409]d-mmm;@", Look::Day), ("00000", Look::Zeros(5)), ("0", Look::Plain), ("0.00E+00", Look::Plain), ("_-* #,##0.00_-", Look::Plain), ("0%", Look::Percent), ("0.0%;[Red]-0.0%", Look::Percent), ("0.0\\ %", Look::Percent), ("0 \"%\"", Look::Plain), ("0.0\\%", Look::Plain)] {
            assert!(look(code) == want, "{code}");
        }
    }

    #[test]
    fn days_as_excel_counts_them() {
        // 2026-12-15 is 46371 in Excel, and 1 March 1900 is 61.
        assert_eq!((days(2026, 12, 15), days(1900, 3, 1), days(2025, 2, 29)), (Some(46371), Some(61), None));
        assert_eq!((Value::Date(46371.).to_string(), Value::Date(46371.4375).to_string(), Value::Span(0.5).to_string()), ("2026-12-15".into(), "2026-12-15 10:30:00".into(), "12:00:00".into()));
        assert_eq!(moment("2026-12-15T10:30:00"), Some(46371.4375));
    }

    #[test]
    fn numbers_as_excel_shows_them() {
        for (v, want) in [(1., "1"), (0.1 + 0.2, "0.3"), (-2.5, "-2.5"), (1e20, "1E20"), (123_456_789_012., "123456789012"), (1e-7, "1E-7")] {
            assert_eq!(plain(v), want);
        }
    }

    /// The number of the sheet, to its last digit: 0.07 * 100 and 0.29 * 100 are a little off.
    #[test]
    fn a_percentage_is_the_number_that_the_cell_shows() {
        for (v, want) in [(0.045, 4.5), (0.07, 7.), (0.29, 29.), (0.57, 57.), (1., 100.), (0., 0.), (-0.0125, -1.25), (1e-7, 1e-5), (12.5, 1250.)] {
            assert_eq!(hundred(v), want, "{v}");
        }
        assert_eq!((Value::Percent(0.045).to_string(), Value::Percent(0.07).to_string(), Value::Percent(1.).to_string()), ("4.5%".to_string(), "7%".to_string(), "100%".to_string()));
    }

    #[test]
    fn a_formula_is_the_same_in_a_row_that_moved() {
        let f = Formula { text: "B2*$C$1".into(), at: (3, 2) };
        assert_eq!((f.shown(3, 2), f.shown(4, 9)), ("=B2*$C$1".to_string(), "=C9*$C$1".to_string()));
        assert!(f.same(&Formula { text: "B7*$C$1".into(), at: (3, 7) }) && !f.same(&Formula { text: "B7*$C$2".into(), at: (3, 7) }));
        assert!(!Formula { text: "".into(), at: (3, 2) }.same(&Formula { text: "".into(), at: (3, 2) }));
        assert_eq!(relative("B2*$C$1+SUM(D2:D9)", 3, 2), "R[0]C[-2]*R1C3+SUM(R[0]C[0]:R[7]C[0])");
        assert_eq!(relative("B7*$C$1", 3, 7), relative("B2*$C$1", 3, 2));
        assert_ne!(relative("B7*2", 3, 7), relative("B7+7", 3, 7));
        // What only looks like a reference is none: a function, a word in quotes, a sheet, a name.
        assert_eq!(relative("LOG10(A1)&\"A1\"&'A1'!B1&A1!B1&rate_A1", 0, 1), "LOG10(R[0]C[0])&\"A1\"&'A1'!R[0]C[1]&A1!R[0]C[1]&rate_A1");
    }
}
