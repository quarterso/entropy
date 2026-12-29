//! Two versions of a list, such as a parts list: which row is which, and what changed in each, cell by cell.
//!
//! Nothing is passed over in silence. Rows whose key stands more than once are not compared, and are listed. Cells that
//! were taken as the same although they are written differently are listed too, with the rule that says so.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use crate::sheet::{Cells, Column, NO_PLACES, PERCENTAGES, Sheet, clean, keep_marks, mark_or_none, nothing, places, unit_apart, unit_in_any_case, units_under};
use crate::workbook::{Book, Page, Row, Value, days, hundred, letters, plain};

/// The old one, then the new one.
pub type Two<T> = [T; 2];

/// How the cells of a column are held against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 1.0 is 1.
    Numbers,
    /// 1.10 is not 1.1: revisions and part numbers.
    Text,
    /// Not compared at all.
    Out,
}

/// What a person may decide. Columns are named by their place in the old list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Choice {
    /// The row with the names of the columns, as Excel counts them. 0 when there is none.
    pub head: Two<Option<u32>>,
    pub key: Option<Vec<u16>>,
    pub modes: BTreeMap<u16, Mode>,
    /// Columns that only look as if they had a new name.
    pub apart: BTreeSet<u16>,
    /// R10 and r10 are the same.
    pub any_capitals: bool,
    /// 00123 and 123 are the same.
    pub any_zeros: bool,
    /// Spaces at the ends and double ones count too.
    pub strict_spaces: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct List {
    /// The row of the names.
    pub head: Option<u32>,
    pub names: Vec<String>,
    /// Where each column stands in the sheet.
    pub cols: Vec<u16>,
    /// The place of each row in the sheet.
    pub rows: Vec<u32>,
    /// Rows above the names.
    pub above: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    /// Places in the lists.
    pub at: Two<usize>,
    pub mode: Mode,
    /// It has another name now. How much of it is the same, 0 to 1.
    pub renamed: Option<f64>,
    /// Its name is written differently. True when that can mean something else: mW and MW, or + and -.
    pub respelled: Option<bool>,
    pub moved: bool,
    /// How many of its cells stand only once in their list: what a key needs. The smaller share of both.
    pub once: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Say {
    // Changed.
    Changed,
    Capitals,
    Zeros,
    Spaces,
    /// 1.10 and 1.1 in a column of text.
    SameNumber,
    /// One of them is shown as a date.
    Serial,
    SameDay,
    IsError,
    WasError,
    OtherError,
    /// The same number, and the number formats show two units.
    Unit,
    /// The same value, and a formula stands on one side only.
    Typed,
    NowFormula,
    // The same by a rule.
    /// A number or a day in one file, and the same as words in the other.
    Stored,
    AsNumber,
    Digits,
    AsDate,
    Signs,
    AnySpaces,
    AnyCapitals,
    AnyZeros,
    /// "C1, C2" and "C1,C2".
    Separators,
    // Not checked.
    Unsaved,
    /// The same formula in both, and no result.
    SameFormula,
    Fault,
    Broken,
    MaybeTime,
    Comma,
    MaybeDate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// Places in `List::rows`.
    pub row: Two<u32>,
    /// Place in `Found::pairs`.
    pub pair: u16,
    pub say: Say,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Twice {
    pub key: String,
    pub rows: Two<Vec<u32>>,
}

/// The same results from another formula, all the way down a column: once for each change of it.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherFormula {
    pub pair: u16,
    /// As they stand in the first of these rows.
    pub text: Two<String>,
    pub row: Two<u32>,
    pub count: usize,
}

/// Something beside the list, such as a line of the title: where it stands, and what it says in both files.
#[derive(Debug, Clone, PartialEq)]
pub struct Beside {
    pub place: String,
    pub text: Two<String>,
}

/// Cells of one column in which the same formula stands on both sides, without a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsaved {
    pub pair: u16,
    pub rows: Vec<Two<u32>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub lists: Two<List>,
    pub pairs: Vec<Pair>,
    /// Columns that are only in the old list, and only in the new one.
    pub alone: Two<Vec<usize>>,
    /// The key, as places in `pairs`, and why.
    pub key: Vec<usize>,
    pub why: String,
    /// The key is weak, and this says why: somebody has to look at it.
    pub doubt: Option<String>,
    /// What differs beside the list: lines above the names of the columns, and the name of the sheet.
    pub beside: Vec<Beside>,
    /// Rows above the names that were held against nothing.
    pub unheld: usize,
    pub matched: Vec<Two<u32>>,
    /// Rows that are only in the old list, and only in the new one.
    pub only: Two<Vec<u32>>,
    /// Rows that share their key and differ: nobody can say which is which.
    pub twice: Vec<Twice>,
    /// Rows that share their key, and the same ones stand in both lists. They were held against each other as a group.
    pub grouped: Vec<Twice>,
    /// Rows whose key is empty, or cannot be read.
    pub blank: Two<Vec<u32>>,
    /// Those of them that stand in both lists.
    pub blank_grouped: Two<Vec<u32>>,
    pub formulas: Vec<OtherFormula>,
    /// Not checked either, and for one reason all the way down a column.
    pub unsaved: Vec<Unsaved>,
    /// Each part on its own, when the lists name several in a row.
    pub parts: Option<crate::parts::Parts>,
    pub changed: Vec<Change>,
    /// In how many rows.
    pub changed_rows: usize,
    pub equal: Vec<Change>,
    pub open: Vec<Change>,
    /// A removed and an added row that are perhaps the same one, and what speaks for it.
    pub near: Vec<(Two<u32>, &'static str)>,
    /// Rows that stand in another order than before.
    pub moved: usize,
    pub notes: Vec<String>,
}

impl Say {
    pub fn text(self) -> &'static str {
        match self {
            Say::Changed => "",
            Say::Capitals => "Only upper/lower case differs.",
            Say::Zeros => "Only leading zeros differ.",
            Say::Spaces => "Only spaces differ.",
            Say::SameNumber => "Same number, different format.",
            Say::Serial => "Same number in the file, but one cell is formatted as a date.",
            Say::Stored => "A number or date in one file, the same text in the other file",
            Say::AsNumber => "Same number, different format",
            Say::Digits => "Equal to 15 digits, which is all that Excel shows",
            Say::AsDate => "Same date or time, different format",
            Say::Signs => "Symbols that look the same but have different codes, such as the two kinds of µ and Ω",
            Say::AnySpaces => "Only spaces or line breaks differ",
            Say::AnyCapitals => "Only upper/lower case differs",
            Say::AnyZeros => "Only leading zeros differ",
            Say::Separators => "The same designators in the same order, separated differently",
            Say::Unsaved => "The file has no usable saved result for this formula. Open it in Excel and save it.",
            Say::SameFormula => "The formula is the same in both files, but a file has no usable saved result for it. Open both files in Excel and save them.",
            Say::SameDay => "Same date, different format.",
            Say::IsError => "The new cell shows an error.",
            Say::WasError => "The old cell showed an error.",
            Say::OtherError => "The two cells show different errors.",
            Say::Unit => "Same number, but its number format shows another unit.",
            Say::Typed => "Same value, but the formula was replaced by a typed value.",
            Say::NowFormula => "Same value, but the typed value was replaced by a formula.",
            Say::Fault => "Both cells show the same error, so the values cannot be compared.",
            Say::Broken => "The file is damaged at this cell. Save it again in the program that wrote it.",
            Say::MaybeTime => "A time such as 12:30 can be hours and minutes or minutes and seconds.",
            Say::Comma => "The separator before three digits can be a thousands separator or a decimal separator.",
            Say::MaybeDate => "Possibly the same. Excel turns text such as 1/4-20 into a date, and a date can be written in several ways.",
        }
    }
}

// ---------- one list

/// Letters as they are held against each other: one space where there are several, none at the ends, and one sign where
/// two look the same.
fn folded(s: &str, signs: bool) -> String {
    let t = s.split(|c: char| c.is_whitespace() || matches!(c, '\u{200b}' | '\u{feff}')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if signs { t.replace('\u{b5}', "\u{3bc}").replace('\u{2126}', "\u{3a9}").replace('\u{2212}', "-") } else { t }
}

fn bare_zeros(s: &str) -> &str {
    let t = s.trim_start_matches('0');
    if t.starts_with(|c: char| c.is_ascii_digit()) { t } else if s.len() > t.len() && !t.starts_with('.') { &s[s.len() - t.len() - 1..] } else { s }
}

/// The designators of a cell that lists two or more of them, each a capital, letters and then a number: R1, U4A. M3 x8 is a thread and no list. Commas, semicolons and
/// spaces only part them.
fn listed(s: &str) -> Option<Vec<&str>> {
    designators(s).filter(|d| d.len() > 1 && d.iter().all(|d| d.starts_with(|c: char| c.is_ascii_uppercase()) && crate::parts::usual(d) && !d.contains(['-', '_'])))
}

/// A name of a column without what may differ: "Part No." and "part no".
fn name_key(s: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_alphanumeric() || matches!(c, '#' | '%' | '/')).collect::<String>().to_lowercase();
    if t.is_empty() { folded(s, true) } else { t }
}

/// Whether a name that is written differently can mean something else: another number, another sign, or other capitals
/// in a unit, such as mW and MW. None when both are written the same.
fn respelled(a: &str, b: &str) -> Option<bool> {
    let (a, b) = (folded(a, true), folded(b, true));
    if a == b {
        return None;
    }
    // Digits and signs, without those that only part words.
    let signs = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        let near = |i: usize, d: isize| i.checked_add_signed(d).and_then(|i| c.get(i)).copied().unwrap_or(' ');
        c.iter().enumerate().filter(|(i, x)| match x {
            '.' | ',' => near(*i, -1).is_ascii_digit() && near(*i, 1).is_ascii_digit(),
            '-' => !(near(*i, -1).is_alphanumeric() && near(*i, 1).is_alphanumeric()),
            '_' | ':' | ';' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}' => false,
            x => x.is_numeric() || !x.is_alphanumeric() && !x.is_whitespace(),
        }).map(|c| *c.1).collect::<String>()
    };
    // Each letter, and whether its case matters: inside brackets, and in a short word such as kHz.
    let letters = |s: &str| {
        let (mut out, mut word, mut inside): (Vec<(char, bool)>, Vec<char>, bool) = (vec![], vec![], false);
        for c in s.chars().chain([' ']) {
            if c.is_alphanumeric() {
                word.push(c);
                continue;
            }
            let unit = inside || word.len() <= 4 && word.windows(2).any(|w| w[0].is_lowercase() && w[1].is_uppercase());
            out.extend(word.drain(..).map(|c| (c, unit)));
            match c { '(' | '[' => inside = true, ')' | ']' => inside = false, _ => {} }
        }
        out
    };
    Some(signs(&a) != signs(&b) || letters(&a).iter().zip(&letters(&b)).any(|(x, y)| x.0 != y.0 && (x.1 || y.1)))
}

/// Words that usually stand over a column.
const USUAL: &[&str] = &["part", "qty", "quantity", "menge", "description", "bezeichnung", "benennung", "value", "from", "to", "von", "nach", "size", "type", "typ", "name", "cable", "core", "wire", "signal", "address", "length", "unit", "einheit", "note", "notes", "remark", "remarks", "comment", "colour", "color", "maker", "manufacturer", "supplier", "weight", "material", "price", "total", "footprint", "package", "position", "item", "pos", "status", "result", "min", "max", "channel", "pin", "net", "layer", "date", "voltage", "current"];

/// The row with the names: all words, each once, and as wide as the rows below it. Of several such rows it is the one with
/// most of the usual names, and else the first. Where rows as wide stand above it, they may be the beginning of a list
/// without names: then it is the one only when they look unlike the rows below, as a title does, or when its names are usual
/// ones.
fn find_head(p: &Page) -> Option<usize> {
    let usual = |i: usize| { let mut wide: Vec<usize> = p.rows[i + 1..].iter().take(100).map(|r| r.cells.len()).collect(); wide.sort_unstable(); wide.get(wide.len() / 2).copied() };
    let known = |i: usize| p.rows[i].cells.iter().filter(|c| matches!(&c.1, Value::Text(s) if s.chars().count() <= 40 && (is_code(s) || name_words(s).iter().any(|w| USUAL.contains(&w.as_str()))))).count();
    // A row of names with nothing under it, alone or below title lines, is a list with no rows. Read as data, two of them
    // would be a match. A lone row counts as names when it has a usual name, or two or more words and no digit.
    if let Some((r, above)) = p.rows.split_last()
        && above.iter().all(|x| x.cells.len() == 1)
        && r.cells.iter().all(|c| matches!(c.1, Value::Text(_)))
        && (known(above.len()) >= 2 || above.is_empty() && (known(0) >= 1 || r.cells.len() >= 2 && r.cells.iter().all(|c| !c.1.to_string().contains(|x: char| x.is_ascii_digit()))))
    {
        return Some(above.len());
    }
    let all: Vec<usize> = (0..p.rows.len().min(40)).filter(|i| {
        let r = &p.rows[*i];
        let Some(usual) = usual(*i) else { return false };
        let words: Vec<String> = r.cells.iter().filter_map(|c| if let Value::Text(s) = &c.1 { Some(folded(s, true)) } else { None }).filter(|s| s.chars().count() <= 80 && plain_number(s).is_none()).collect();
        let once: HashSet<&String> = words.iter().collect();
        // In a small table one name that stands twice is many of them. Over columns of numbers alone, words are the names all the same. A row of
        // units may stand between, and no other row of words: that one is the names, and the words above it are of groups of columns.
        let over_numbers = || {
            let numbers = |r: &Row| r.cells.iter().all(|c| !matches!(c.1, Value::Text(_)));
            let below: Vec<&Row> = p.rows[*i + 1..].iter().take(100).collect();
            let units = |u: &Row| {
                let cols: BTreeSet<u16> = r.cells.iter().chain(&u.cells).map(|c| c.0).collect();
                let cells = |r: &Row| cols.iter().map(|c| clean(&r.cell(*c).to_string()).to_string()).collect::<Vec<String>>();
                let under: Vec<Vec<String>> = below[1..].iter().map(|r| cells(r)).collect();
                units_under(&cells(u), &cells(r), &under).is_some()
            };
            let from = usize::from(below.first().is_some_and(|r| !numbers(r) && units(r)));
            words.len() == r.cells.len() && below.len() >= from + 2 && below[from..].iter().all(|r| numbers(r))
        };
        r.cells.len() * 4 >= usual * 3 && words.len() * 10 >= r.cells.len() * 8 && (once.len() * 10 >= words.len() * 7 || over_numbers()) && !words.is_empty()
    }).collect();
    let first = *all.first()?;
    // Further down it is the head of another table on the same page.
    let best = all.iter().copied().filter(|i| *i <= first + 8 && known(*i) >= 2).max_by_key(|i| (known(*i), std::cmp::Reverse(*i))).filter(|i| known(*i) > known(first)).unwrap_or(first);
    // What mostly stands in each column below: a number or words.
    let number_at = |v: &Value| match v { Value::Text(s) => number(s.trim(), Comma::Unknown) != Read::Not, Value::Number(_) | Value::Percent(_) | Value::Date(_) | Value::Span(_) => true, _ => false };
    let mut below: HashMap<u16, (usize, usize)> = HashMap::new();
    p.rows[best + 1..].iter().take(100).flat_map(|r| &r.cells).for_each(|c| { let e = below.entry(c.0).or_default(); if number_at(&c.1) { e.0 += 1 } else { e.1 += 1 } });
    let alike = |r: &Row| r.cells.iter().filter(|c| below.get(&c.0).is_some_and(|b| (b.0 > b.1) == number_at(&c.1))).count() * 4 >= r.cells.len() * 3;
    let wide = usual(best)?;
    let sure = known(best) >= 2 && known(best) * 3 >= p.rows[best].cells.len();
    (sure || p.rows[..best].iter().all(|r| r.cells.len() * 4 < wide * 3 || !alike(r))).then_some(best)
}

impl List {
    /// The list in a sheet, with its names in the row `head`, or where they seem to be.
    pub fn of(p: &Page, head: Option<u32>) -> List {
        let at = match head {
            Some(n) => p.rows.iter().position(|r| r.at == n),
            None => find_head(p),
        };
        let first = match (at, head) { (Some(i), _) => i + 1, (None, Some(n)) => p.rows.partition_point(|r| r.at <= n), _ => 0 };
        let mut cols = BTreeSet::new();
        p.rows[at.unwrap_or(first)..].iter().for_each(|r| cols.extend(r.cells.iter().map(|c| c.0)));
        let cols: Vec<u16> = cols.into_iter().collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        let names = cols.iter().map(|c| {
            let n = at.map(|i| folded(&p.rows[i].cell(*c).to_string(), false)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Column {}", letters(*c as usize)));
            let k = seen.entry(folded(&n, true)).or_default();
            *k += 1;
            if *k > 1 { format!("{n} ({k})") } else { n }
        }).collect();
        List { head: at.map(|i| p.rows[i].at), names, cols, rows: (first as u32..p.rows.len() as u32).collect(), above: (0..at.unwrap_or(first) as u32).collect() }
    }

    fn named(&self, p: &Page, i: usize) -> bool {
        self.head.is_some_and(|h| p.rows.iter().find(|r| r.at == h).is_some_and(|r| *r.cell(self.cols[i]) != Value::Empty))
    }

    fn row<'a>(&self, p: &'a Page, row: u32) -> &'a Row {
        &p.rows[self.rows[row as usize] as usize]
    }

    pub fn cell<'a>(&self, p: &'a Page, row: u32, col: usize) -> &'a Value {
        self.row(p, row).cell(self.cols[col])
    }

    /// The number of a row in Excel.
    pub fn at(&self, p: &Page, row: u32) -> u32 {
        self.row(p, row).at
    }
}

// ---------- one cell

/// "1234.5" without any marks, as a program writes it.
fn plain_number(s: &str) -> Option<f64> {
    let t = s.strip_prefix(['-', '\u{2212}']).unwrap_or(s);
    let mantissa = t.split(['e', 'E']).next()?;
    // Zeros at the end of a whole number are no digits that could be lost.
    let digits = if mantissa.contains('.') { mantissa } else { mantissa.trim_end_matches('0') }.chars().filter(char::is_ascii_digit).skip_while(|c| *c == '0').count();
    // 007 is a name, and of more than 15 digits a number in a computer loses some.
    let leading = t.len() > 1 && t.starts_with('0') && !t[1..].starts_with(['.', 'e', 'E']);
    if !t.starts_with(|c: char| c.is_ascii_digit() || c == '.') || t.chars().any(|c| !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '-' | '+'))) || digits > 15 || leading {
        return None;
    }
    let v: f64 = t.parse().ok().filter(|v: &f64| v.is_finite())?;
    Some(if t.len() == s.len() { v } else { -v })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Read {
    Not,
    One(f64),
    /// 1,234 is one thousand or one and a bit.
    Two(f64, f64),
}

/// What a comma means in a column.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Comma {
    Unknown,
    /// It stands before the decimals: other cells of the column say it. Then a point stands before thousands.
    Decimals,
    /// Only other columns say so, or the semicolons of the file. That settles a comma, and nothing about a point.
    Perhaps,
    Thousands,
}

/// A number as people write it. `%` is a hundredth.
fn number(s: &str, comma: Comma) -> Read {
    if let Some(p) = s.strip_suffix('%') {
        return match number(p.trim_end(), comma) { Read::One(v) => Read::One(v / 100.), Read::Two(a, b) => Read::Two(a / 100., b / 100.), n => n };
    }
    if let Some(v) = plain_number(s) {
        // In a column with commas before its decimals, the point of 1.234 stands before thousands.
        let three = s.split_once('.').is_some_and(|(a, b)| b.len() == 3 && a.trim_start_matches('-').len() <= 3 && a != "0" && a != "-0" && b.bytes().all(|b| b.is_ascii_digit()));
        return match comma { Comma::Decimals if three => Read::One(v * 1000.), Comma::Perhaps if three => Read::Two(v, v * 1000.), _ => Read::One(v) };
    }
    let (sign, t) = s.strip_prefix(['-', '\u{2212}']).map_or((1., s), |t| (-1., t));
    let part = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    // Digits in groups of three, as 1 234 567.
    let grouped = |x: &str, by: &dyn Fn(char) -> bool| { let p: Vec<&str> = x.split(by).collect(); (p.len() > 1 && part(p[0]) && p[0].len() <= 3 && !p[0].starts_with('0') && p[1..].iter().all(|x| x.len() == 3 && part(x))).then(|| p.concat()) };
    let space = |c: char| matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '\'' | '’');
    let one = |whole: String, rest: &str| plain_number(&format!("{whole}.{rest}0")).map_or(Read::Not, |v| Read::One(sign * v));
    if t.contains(space) {
        let (a, b) = t.split_at(t.find([',', '.']).unwrap_or(t.len()));
        return match grouped(a, &space) { Some(w) if b.is_empty() || part(&b[1..]) => one(w, b.get(1..).unwrap_or("")), _ => Read::Not };
    }
    let (commas, points) = (t.matches(',').count(), t.matches('.').count());
    match (commas, points) {
        (1, 0) => {
            let (a, b) = t.split_once(',').unwrap_or_default();
            if !part(a) || !part(b) {
                return Read::Not;
            }
            let (low, high) = (one(a.into(), b), grouped(t, &|c| c == ',').map(|w| one(w, "")));
            match (high, comma) { (None | Some(Read::Not), _) | (_, Comma::Decimals | Comma::Perhaps) => low, (Some(h), Comma::Thousands) => h, (Some(Read::One(h)), Comma::Unknown) => if let Read::One(l) = low { Read::Two(l, h) } else { low }, (Some(h), Comma::Unknown) => h }
        }
        (_, 0) => grouped(t, &|c| c == ',').map_or(Read::Not, |w| one(w, "")),
        (0, _) => grouped(t, &|c| c == '.').map_or(Read::Not, |w| one(w, "")),
        // The one that stands last is before the decimals.
        _ => {
            let (last, other) = if t.rfind(',') > t.rfind('.') { (',', '.') } else { ('.', ',') };
            let (a, b) = t.rsplit_once(last).unwrap_or_default();
            match grouped(a, &|c| c == other) { Some(w) if part(b) => one(w, b), _ => Read::Not }
        }
    }
}

/// Whether a text is a number in any way of writing it: 12,5 and 1 250 too.
pub(crate) fn is_number(s: &str) -> bool {
    number(s, Comma::Unknown) != Read::Not
}

/// Whether "3,4" can be two things and no number, such as two pins: whole numbers that rise.
fn may_be_two(s: &str) -> bool {
    let n = |x: &str| x.parse::<u32>().ok().filter(|_| !x.starts_with('0') && x.bytes().all(|b| b.is_ascii_digit()));
    s.split_once(',').and_then(|(a, b)| Some((n(a)?, n(b)?))).is_some_and(|(a, b)| a < b)
}

/// What the commas of a column mean, from its cells that leave no doubt: how many stand before decimals, how many before
/// thousands, and how many of the first can be nothing else than numbers.
fn comma<'a>(cells: impl Iterator<Item = &'a Value>) -> (usize, usize, usize) {
    cells.filter_map(|v| if let Value::Text(s) = v { Some(s) } else { None }).fold((0, 0, 0), |(d, g, sure), s| {
        let s = s.trim();
        if !s.contains([',', '.']) || !s.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
            return (d, g, sure);
        }
        match (number(s, Comma::Decimals), number(s, Comma::Thousands)) {
            (Read::One(a), Read::One(b)) if a == b => {
                let decimals = s.rfind(',') > s.rfind('.') && !(s.matches(',').count() > 1);
                if decimals { (d + 1, g, sure + usize::from(!may_be_two(s))) } else { (d, g + 1, sure) }
            }
            _ => (d, g, sure),
        }
    })
}

/// The days that a text can mean, as Excel counts them. "1/4-20" may be 4 January or 1 April 2020.
fn days_in(s: &str) -> Vec<i64> {
    let s = s.split_once([' ', 'T']).filter(|(_, t)| t.contains(':')).map_or(s, |(d, _)| d);
    let p: Vec<&str> = s.split(['-', '/', '.', ' ']).filter(|x| !x.is_empty()).collect();
    if !(2..=3).contains(&p.len()) || s.len() > 20 {
        return vec![];
    }
    const M: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let month = |x: &str| (x.len() >= 3).then(|| M.iter().position(|m| x.to_lowercase().starts_with(m))).flatten().map(|m| m as i64 + 1);
    let n = |x: &str| x.parse::<i64>().ok().filter(|_| x.len() <= 4 && x.bytes().all(|b| b.is_ascii_digit()));
    // Excel takes 00 to 29 as this century.
    let year = |x: &str| n(x).filter(|_| x.len() == 2 || x.len() == 4).map(|y| if x.len() == 4 { y } else if y < 30 { 2000 + y } else { 1900 + y });
    let mut all: Vec<Option<i64>> = match p.as_slice() {
        [a, b, c] if a.len() == 4 => vec![(|| days(n(a)?, n(b)?, n(c)?))()],
        [a, b, c] => match (month(a), month(b)) {
            (Some(m), _) => vec![(|| days(year(c)?, m, n(b)?))()],
            (_, Some(m)) => vec![(|| days(year(c)?, m, n(a)?))()],
            _ => vec![(|| days(year(c)?, n(a)?, n(b)?))(), (|| days(year(c)?, n(b)?, n(a)?))()],
        },
        _ => vec![],
    };
    all.sort();
    all.dedup();
    all.into_iter().flatten().collect()
}

/// The month and the day of a text without a year, "1/4" or "4-Jan", and of one with it. Excel puts its own year in.
fn month_days(s: &str) -> Vec<(i64, i64)> {
    let p: Vec<&str> = s.split(['-', '/', ' ']).filter(|x| !x.is_empty()).collect();
    let [a, b] = p.as_slice() else { return vec![] };
    let of = |y: &str| days_in(&format!("{a}-{b}-{y}")).into_iter().map(|d| { let t = Value::Date(d as f64).to_string(); (t[5..7].parse().unwrap_or(0), t[8..10].parse().unwrap_or(0)) }).collect::<Vec<_>>();
    of("2020")
}

/// The times that a text can mean, in days: 25:30 is hours and minutes, or minutes and seconds.
fn times_in(s: &str) -> Vec<f64> {
    let p: Option<Vec<f64>> = s.trim().split(':').map(|x| x.parse().ok().filter(|_| x.starts_with(|c: char| c.is_ascii_digit()))).collect();
    match p.as_deref() {
        Some([h, m, s]) => vec![(h * 3600. + m * 60. + s) / 86_400.],
        Some([a, b]) => vec![(a * 60. + b) / 1440., (a * 60. + b) / 86_400.],
        _ => vec![],
    }
}

/// Whether a text can be what the other is: a day, or words that Excel turned into one.
fn may_be_day(a: &str, b: &str) -> bool {
    let (x, y) = (days_in(a), days_in(b));
    if x.iter().any(|d| y.contains(d)) {
        return true;
    }
    let with = |d: &[i64], s: &str| if d.is_empty() { month_days(s) } else { d.iter().map(|d| { let t = Value::Date(*d as f64).to_string(); (t[5..7].parse().unwrap_or(0), t[8..10].parse().unwrap_or(0)) }).collect() };
    // One of them has no year.
    (x.is_empty() != y.is_empty() || x.is_empty()) && { let (x, y) = (with(&x, a), with(&y, b)); x.iter().any(|d| y.contains(d)) }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Judged {
    Same,
    Equal(Say),
    Changed(Say),
    Open(Say),
}

fn same_number(a: f64, b: f64) -> Option<Judged> {
    if a == b {
        return Some(Judged::Same);
    }
    let whole = a == a.trunc() && b == b.trunc() && a.abs().max(b.abs()) < 9e15;
    (!whole && (plain(a) == plain(b) || (a - b).abs() <= 4. * f64::EPSILON * a.abs().max(b.abs()) / 2.)).then_some(Judged::Equal(Say::Digits))
}

/// The error that a cell shows. A text file has the same words for it.
fn error(v: &Value) -> Option<&str> {
    const ERRORS: &[&str] = &["#N/A", "#REF!", "#VALUE!", "#DIV/0!", "#NAME?", "#NUM!", "#NULL!", "#SPILL!", "#CALC!", "#FIELD!", "#BLOCKED!", "#GETTING_DATA"];
    match v { Value::Fault(x) => Some(x), Value::Text(t) if t.trim_start().starts_with('#') => ERRORS.iter().find(|e| **e == t.trim()).copied(), _ => None }
}

/// Holds two cells against each other. The first rule that fits is the one that is named. `kin`: both files are of one kind,
/// so what other columns say of a comma holds for both or for none.
fn judge(a: &Value, b: &Value, numbers: bool, ch: &Choice, commas: Two<Comma>, kin: bool) -> Judged {
    use Judged::*;
    match (a, b) {
        (Value::Unsaved(x), Value::Unsaved(y)) if x == y && !x.is_empty() => return Open(Say::SameFormula),
        (Value::Unsaved(_), _) | (_, Value::Unsaved(_)) => return Open(Say::Unsaved),
        (Value::Broken(_), _) | (_, Value::Broken(_)) => return Open(Say::Broken),
        _ => {}
    }
    match (error(a), error(b)) {
        (Some(x), Some(y)) => return if x == y { Open(Say::Fault) } else { Changed(Say::OtherError) },
        (Some(_), None) => return Changed(Say::WasError),
        (None, Some(_)) => return Changed(Say::IsError),
        _ => {}
    }
    match (a, b) {
        (Value::Text(x), Value::Text(y)) if x == y => {
            // 1.234 is one thousand where commas stand before the decimals. The same letters are another number then.
            let other = numbers && !commas.contains(&Comma::Unknown) && !(kin && commas.contains(&Comma::Perhaps)) && commas[0] != commas[1] && number(x.trim(), commas[0]) != number(x.trim(), commas[1]);
            return if other { Open(Say::Comma) } else { Same };
        }
        (Value::Yes(x), Value::Yes(y)) => return if x == y { Same } else { Changed(Say::Changed) },
        (Value::Number(x), Value::Number(y)) | (Value::Percent(x), Value::Percent(y)) => return same_number(*x, *y).unwrap_or(Changed(Say::Changed)),
        // To a thousandth of a second.
        (Value::Date(x), Value::Date(y)) | (Value::Span(x), Value::Span(y)) => return if (x - y).abs() < 5e-9 { Same } else { Changed(Say::Changed) },
        (Value::Date(x) | Value::Span(x), Value::Number(y)) | (Value::Number(x), Value::Date(y) | Value::Span(y)) | (Value::Span(x), Value::Date(y)) | (Value::Date(x), Value::Span(y)) => return Changed(if x == y { Say::Serial } else { Say::Changed }),
        (Value::Percent(_), Value::Date(_) | Value::Span(_)) | (Value::Date(_) | Value::Span(_), Value::Percent(_)) => return Changed(Say::Changed),
        (Value::Empty, Value::Empty) => return Same,
        _ => {}
    }
    let (x, y) = (a.to_string(), b.to_string());
    if x == y {
        return Equal(Say::Stored);
    }
    let (fx, fy) = (folded(&x, false), folded(&y, false));
    if fx == fy {
        return if ch.strict_spaces { Changed(Say::Spaces) } else { Equal(Say::AnySpaces) };
    }
    if ch.strict_spaces && (fx != x || fy != y) {
        return Changed(Say::Changed);
    }
    let (fx, fy) = (folded(&fx, true), folded(&fy, true));
    if fx == fy {
        return Equal(Say::Signs);
    }
    if !ch.strict_spaces && listed(&fx).is_some_and(|x| Some(x) == listed(&fy)) {
        return Equal(Say::Separators);
    }
    if let (Value::Span(v), t) | (t, Value::Span(v)) = (a, b)
        && let times = times_in(&t.to_string())
        && times.iter().any(|t| (t - v).abs() < 5e-9)
    {
        return if times.len() > 1 { Open(Say::MaybeTime) } else if numbers { Equal(Say::AsDate) } else { Changed(Say::SameDay) };
    }
    let read = |v: &Value, t: &str, c: Comma| if let Value::Number(n) | Value::Percent(n) = v { Read::One(*n) } else if matches!(v, Value::Text(_)) { number(t, c) } else { Read::Not };
    let (nx, ny) = (read(a, &fx, commas[0]), read(b, &fy, commas[1]));
    let all = |r: Read| match r { Read::Not => vec![], Read::One(v) => vec![v], Read::Two(v, w) => vec![v, w] };
    let (vx, vy) = (all(nx), all(ny));
    let meet = vx.iter().any(|v| vy.iter().any(|w| same_number(*v, *w).is_some()));
    if meet && vx.len() + vy.len() > 2 {
        return Open(Say::Comma);
    }
    if meet {
        return if numbers { Equal(Say::AsNumber) } else { Changed(Say::SameNumber) };
    }
    let (lx, ly) = (fx.to_lowercase(), fy.to_lowercase());
    let (zx, zy) = (bare_zeros(&fx), bare_zeros(&fy));
    if lx == ly {
        return if ch.any_capitals { Equal(Say::AnyCapitals) } else { Changed(Say::Capitals) };
    }
    if zx == zy {
        return if ch.any_zeros { Equal(Say::AnyZeros) } else { Changed(Say::Zeros) };
    }
    if ch.any_capitals && ch.any_zeros && bare_zeros(&lx) == bare_zeros(&ly) {
        return Equal(Say::AnyZeros);
    }
    if vx.is_empty() || vy.is_empty() {
        let (dx, dy) = (days_in(&fx), days_in(&fy));
        // With a year of four digits and one way to read it, there is no doubt.
        let sure = |d: &[i64], t: &str| d.len() == 1 && t.split(|c: char| !c.is_ascii_digit()).any(|p| p.len() == 4) && !t.contains(':');
        if sure(&dx, &fx) && sure(&dy, &fy) && dx == dy {
            return if numbers { Equal(Say::AsDate) } else { Changed(Say::SameDay) };
        }
        // Only when one of them looks as Excel writes a day: with the name of a month, or with a year of four digits.
        let day = |v: &Value, t: &str| matches!(v, Value::Date(_)) || t.split(|c: char| !c.is_alphanumeric()).any(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_digit()) || p.len() >= 3 && p.bytes().all(|b| b.is_ascii_alphabetic()));
        if (day(a, &fx) || day(b, &fy)) && may_be_day(&fx, &fy) {
            return Open(Say::MaybeDate);
        }
    }
    Changed(Say::Changed)
}

/// The units that the number formats of two cells show, when both show one and they differ.
pub(crate) fn other_units<'a>(pages: Two<&'a Page>, lists: &Two<List>, pair: &Pair, row: Two<u32>) -> Option<Two<&'a str>> {
    let unit = |s: usize| pages[s].units.get(&(lists[s].at(pages[s], row[s]), lists[s].cols[pair.at[s]])).map(|u| &**u);
    let (a, b) = (unit(0)?, unit(1)?);
    (a != b).then_some([a, b])
}

/// Designators in a cell: "C1, C4, C5".
fn designators(s: &str) -> Option<Vec<&str>> {
    let v: Vec<&str> = s.split([',', ';', ' ', '\n', '\r', '\t', '\u{a0}']).filter(|x| !x.is_empty()).collect();
    let fits = |x: &&str| x.len() <= 10 && x.starts_with(|c: char| c.is_ascii_alphabetic()) && x.ends_with(|c: char| c.is_ascii_alphanumeric()) && x.bytes().any(|b| b.is_ascii_digit());
    (!v.is_empty() && v.iter().all(fits)).then_some(v)
}

/// What a person should know about a change, in a sentence. Of lists of designators it names those that went and came.
pub fn remark(old: &Value, new: &Value, say: Say) -> String {
    if say == Say::Changed
        && let (a, b) = (old.to_string(), new.to_string())
        && let (Some(x), Some(y)) = (designators(&a), designators(&b))
        && x.len() + y.len() > 2
    {
        let (sx, sy): (HashSet<&str>, HashSet<&str>) = (x.iter().copied().collect(), y.iter().copied().collect());
        let (gone, come): (Vec<&str>, Vec<&str>) = (x.iter().copied().filter(|s| !sy.contains(s)).collect(), y.iter().copied().filter(|s| !sx.contains(s)).collect());
        if gone.is_empty() && come.is_empty() {
            let sorted = |mut v: Vec<&str>| { v.sort_unstable(); v.iter().map(|s| s.to_string()).collect::<Vec<_>>() };
            return if sorted(x) == sorted(y) { "Same designators, different order." } else { "Same designators, one listed more than once." }.into();
        }
        if gone.len() < x.len() {
            return [("Removed", gone), ("Added", come)].into_iter().filter(|l| !l.1.is_empty()).map(|(n, l)| format!("{n}: {}.", l.join(", "))).collect::<Vec<_>>().join(" ");
        }
    }
    if say == Say::Comma {
        let both = [old, new].into_iter().filter_map(|v| {
            let t = v.to_string();
            [Comma::Unknown, Comma::Perhaps].into_iter().find_map(|c| if let (Value::Text(_), Read::Two(a, b)) = (v, number(t.trim(), c)) { Some(format!("{} can be {} or {}", t.trim(), plain(a), plain(b))) } else { None })
        }).collect::<Vec<_>>();
        return format!("{}. {}", both.join(", and "), say.text());
    }
    say.text().into()
}

// ---------- which row is which

/// A cell as a part of a key. Empty ones are "", and None is one that cannot be read.
fn key_part(v: &Value, ch: &Choice) -> Option<String> {
    if matches!(v, Value::Unsaved(_) | Value::Fault(_) | Value::Broken(_)) {
        return None;
    }
    let mut s = v.to_string();
    if !ch.strict_spaces {
        s = folded(&s, true);
        // A list of designators is the same key however its parts are separated.
        if let Some(joined) = listed(&s).map(|d| d.join(", ")) {
            s = joined;
        }
    }
    if ch.any_capitals {
        s = s.to_lowercase();
    }
    if ch.any_zeros {
        s = bare_zeros(&s).into();
    }
    Some(s)
}

fn keys(p: &Page, l: &List, cols: &[usize], ch: &Choice) -> Vec<Option<String>> {
    (0..l.rows.len() as u32).map(|r| {
        let parts: Vec<String> = cols.iter().map(|c| key_part(l.cell(p, r, *c), ch)).collect::<Option<_>>()?;
        parts.iter().any(|s| !s.trim().is_empty()).then(|| parts.join("\u{1f}"))
    }).collect()
}

fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Every cell of a column as a number, the same for the same content. 0 is empty.
fn hashes(p: &Page, l: &List, col: usize, ch: &Choice) -> Vec<u64> {
    (0..l.rows.len() as u32).map(|r| match key_part(l.cell(p, r, col), ch) { Some(s) if s.is_empty() => 0, Some(s) => hash(&s) | 1, None => 2 }).collect()
}

struct Rate {
    /// Share of rows that stand alone with their key in both lists.
    once: f64,
    /// Share of the other cells that are the same in rows that are in both.
    agree: f64,
    /// How many different keys there are, as a share of the rows.
    kinds: f64,
    score: f64,
}

/// How well a key tells the rows: each stands once, most are found again, and what stands beside them is mostly the same.
/// What was measured does not count there: in a test that was repeated all of it is different.
fn rate(cols: &[usize], h: &[Two<Vec<u64>>], rows: Two<usize>, most: usize, measured: &[bool]) -> Rate {
    // Of a long list the same few thousand keys of both sides are enough.
    let every = (rows[0].max(rows[1]) / most).max(1) as u64;
    let side = |s: usize| {
        let (mut m, mut n): (HashMap<u64, (u32, u32)>, usize) = (HashMap::new(), 0);
        for r in 0..rows[s] {
            let parts = cols.iter().map(|c| h[*c][s][r]);
            if parts.clone().all(|x| x == 0) || parts.clone().any(|x| x == 2) {
                n += usize::from(every == 1 || r as u64 % every == 0);
                continue;
            }
            let k = if cols.len() == 1 { h[cols[0]][s][r] } else { let mut d = DefaultHasher::new(); parts.for_each(|x| x.hash(&mut d)); d.finish() };
            if every == 1 || (k >> 8) % every == 0 {
                n += 1;
                m.entry(k).or_insert((r as u32, 0)).1 += 1;
            }
        }
        (m, n)
    };
    let ((a, na), (b, nb)) = (side(0), side(1));
    let once = |m: &HashMap<u64, (u32, u32)>, n: usize| if n == 0 { 0. } else { m.values().filter(|x| x.1 == 1).count() as f64 / n as f64 };
    let (mut both, mut same, mut seen) = (0, 0usize, 0usize);
    for (k, (r, n)) in &a {
        if let Some((s, 1)) = b.get(k).filter(|_| *n == 1) {
            both += 1;
            for (_, c) in h.iter().enumerate().filter(|(i, _)| !cols.contains(i) && !measured[*i]) {
                let (x, y) = (c[0][*r as usize], c[1][*s as usize]);
                seen += usize::from(x != 0 || y != 0);
                same += usize::from(x == y && x != 0);
            }
        }
    }
    let agree = if both == 0 { 0. } else if seen == 0 { 1. } else { same as f64 / seen as f64 };
    let kinds = a.len() as f64 / na.max(1) as f64;
    Rate { kinds, once: once(&a, na).min(once(&b, nb)), agree, score: both as f64 / na.max(nb).max(1) as f64 * agree }
}

/// The words of a name, small: "HwRev", "HW Rev" and "hw_rev" are hw and rev.
fn name_words(name: &str) -> Vec<String> {
    let (mut out, mut last) = (vec![String::new()], ' ');
    for c in folded(name, true).replace("P/N", "PN").replace("p/n", "pn").replace("S/N", "SN").replace("s/n", "sn").chars() {
        if !c.is_alphanumeric() || last.is_lowercase() && c.is_uppercase() || last.is_ascii_digit() != c.is_ascii_digit() {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
        last = c;
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Names of columns that tell a thing from the others, and of those that count versions: their cells are words, even when
/// they look like numbers.
fn is_code(name: &str) -> bool {
    /// With one of these words anywhere in it, a name is one of a code.
    const ANY: &[&str] = &["rev", "revision", "ver", "version", "issue", "firmware", "fw", "release", "pn", "mpn", "sku", "sn", "serial", "id", "no", "nr", "number", "nummer", "teilenummer", "artikelnummer", "tag", "code", "designator", "designators", "reference", "references", "refdes", "libref", "drawing"];
    /// These only when they stand alone: the weight of a part is a number.
    const ALONE: &[&str] = &["item", "part", "pos", "ref", "name", "cable", "wire", "pin", "terminal", "signal", "address", "adresse", "article", "artikel", "kabel", "designation", "index", "key", "hw", "sw"];
    const MEASURES: &[&str] = &["of", "cost", "price", "qty", "quantity", "weight", "mass", "length", "width", "height"];
    let w = name_words(name);
    let has = |list: &[&str]| w.iter().any(|w| list.contains(&w.as_str()));
    !has(MEASURES) && (has(ANY) || w.len() == 1 && has(ALONE) || w.last().is_some_and(|w| w == "part") || name.trim_end().ends_with('#'))
}

/// Words of a quantity in the name of a column.
const QUANTITY: &[&str] = &["cost", "price", "amount", "sum", "total", "count", "qty", "quantity", "weight", "mass", "length", "width", "height", "depth", "thickness", "diameter", "dia", "radius", "bore", "gap", "distance", "offset", "area", "volume",
    "temp", "temperature", "time", "speed", "rate", "flow", "freq", "frequency", "force", "load", "torque", "pressure", "stress", "strain", "current", "amps", "voltage", "volts", "power", "energy", "resistance", "ohms", "gain", "noise", "humidity", "ph",
    "angle", "deg", "degrees", "roughness", "ra", "rz", "hardness", "ratio", "percent", "pct", "preis", "menge", "gewicht", "masse", "druck", "kraft", "strom", "spannung", "temperatur", "zeit", "winkel", "breite", "dicke"];

/// Words of a version or of the name of a thing, and what each counts.
const KINDS: &[(&str, &str)] = &[("rev", "rev"), ("revision", "rev"), ("ver", "version"), ("version", "version"), ("firmware", "version"), ("fw", "version"), ("issue", "issue"), ("drawing", "drawing"), ("pn", "part"), ("mpn", "part"), ("sku", "sku"), ("serial", "serial")];

fn kind_of(word: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == word).map(|k| k.1)
}

/// Whether no unit stands in the brackets of a heading: they are empty, have a dash, or hold a word that says which one is meant, as in
/// "Rev (PCB)", or NA. One letter is none, since it can be a unit that is not known here, and neither is a quantity.
fn no_unit(unit: &str) -> bool {
    let word = |u: &str| u.chars().count() > 1 && u.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '_' | '-'));
    unit.is_empty() || crate::sheet::says_nothing(unit) || word(unit) && !crate::sheet::unit_in_any_case(unit) && !name_words(unit).iter().any(|w| QUANTITY.contains(&w.as_str()))
}

/// Whether a name and the heading of its column have no unit. The last word can be one: release_ms, fw_v.
fn without_unit(words: &[String], unit: &str) -> bool {
    use crate::reshape::unit_word;
    // In any case pn is a unit too, of a very small force.
    let is = |w: &String| kind_of(w).is_none() && (unit_word(w).is_some() || w.chars().count() == 1 && unit_word(&w.to_uppercase()).is_some());
    no_unit(unit) && !words.last().is_some_and(is)
}

/// What a column counts that is one of versions or of names of things by its name, so that 1.10 is another one than 1.1. Two names of one kind
/// have the same word: "HW Rev" and current_revision are both rev. A name that ends in rev, version or fw is one, whatever stands before it. Only
/// where the name begins with V, I, Vf or If and then fw it is forward: V_fw and V_fw_max are voltages, and uC_fw is firmware. Any other name with a quantity or a unit
/// in it is none. Fewer words than [`is_code`] has: a column named no, id or index holds 1.0 and 2.0 where a program wrote whole numbers with a point.
pub(crate) fn version_word(name: &str, unit: &str) -> Option<&'static str> {
    let w = name_words(name);
    // Two columns that differ only in their brackets, V_fw (typ) and V_fw (max), have these in the name.
    let parts = name_words(crate::sheet::unit_apart(name).0);
    let ends = |all: &[&str]| parts.last().is_some_and(|w| all.contains(&w.as_str()));
    let forward = matches!(parts.as_slice(), [a, b, ..] if matches!(a.as_str(), "v" | "i" | "vf" | "if") && b == "fw") && !ends(&["rev", "revision", "ver", "version"]);
    if forward {
        return None;
    }
    if let Some(last) = w.last().filter(|w| matches!(w.as_str(), "rev" | "revision" | "ver" | "version" | "fw") && no_unit(unit)) {
        return kind_of(last);
    }
    if !without_unit(&w, unit) || w.iter().any(|w| QUANTITY.contains(&w.as_str())) {
        return None;
    }
    let part = w.first().is_some_and(|w| w == "part") && w.get(1).is_some_and(|w| matches!(w.as_str(), "no" | "nr" | "number"));
    if part { Some("part") } else { w.iter().rev().find_map(|w| kind_of(w)) }
}

/// Names that can mean a version and a measured value: release is a time too, sn is tin and a ratio to the noise, fw_load has a quantity in it,
/// and V_fw is a forward voltage.
pub(crate) fn version_in_doubt(name: &str, unit: &str) -> bool {
    let w = name_words(name);
    version_word(name, unit).is_none() && without_unit(&w, unit) && w.iter().any(|w| kind_of(w).is_some() || matches!(w.as_str(), "release" | "sn"))
}

/// Names of columns that hold what was measured or worked out: 20.5 and 20.50 are one temperature, however they were typed.
pub(crate) fn is_measured(name: &str) -> bool {
    const WORKED: &[&str] = &["value", "values", "reading", "readings", "measured", "measurement", "result", "results", "actual", "nominal", "target", "setpoint", "limit", "least", "most", "lsl", "usl", "tol", "tolerance", "position", "level", "per",
        "error", "deviation", "dev", "sigma", "sd", "std", "mean", "avg", "average", "median", "min", "max", "x", "y", "z", "wert", "messwert"];
    let has = |list: &[&str]| name_words(name).iter().any(|w| list.contains(&w.as_str()));
    has(QUANTITY) || has(WORKED) && version_word(name, "").is_none()
}

fn percent(v: f64) -> String {
    let p = v * 100.;
    if p >= 99.95 || p <= 0. { format!("{p:.0} %") } else { format!("{:.1} %", p.min(99.9)) }
}

fn joined(v: &[String]) -> String {
    match v { [] => String::new(), [a] => a.clone(), [a @ .., z] => format!("{} and {z}", a.join(", ")) }
}

fn overlap(a: &[u64], b: &[u64]) -> f64 {
    let set = |v: &[u64]| v.iter().copied().filter(|x| *x > 2).collect::<HashSet<u64>>();
    let (x, y) = (set(a), set(b));
    let least = x.len().min(y.len());
    // Only columns in which most cells differ say who a row is.
    if least < 5 || x.len() * 2 < a.len() || y.len() * 2 < b.len() { 0. } else { x.intersection(&y).count() as f64 / least as f64 }
}

/// How many have to be taken out so that the others are in order.
fn out_of_order(v: &[u32]) -> Vec<usize> {
    let (mut tails, mut before): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![None; v.len()]);
    for i in 0..v.len() {
        let k = tails.partition_point(|t| v[*t] < v[i]);
        before[i] = k.checked_sub(1).map(|k| tails[k]);
        if k == tails.len() { tails.push(i) } else { tails[k] = i }
    }
    let mut kept = HashSet::new();
    let mut at = tails.last().copied();
    while let Some(i) = at {
        kept.insert(i);
        at = before[i];
    }
    (0..v.len()).filter(|i| !kept.contains(i)).collect()
}

/// Holds the lines above both lists against each other, and the names of the sheets. Lines that stand on both sides are the
/// same wherever they stand, and those between them belong together in their order.
fn beside(pages: Two<&Page>, lists: &Two<List>) -> (Vec<Beside>, usize) {
    let line = |s: usize, i: &u32| pages[s].rows[*i as usize].cells.iter().map(|c| folded(&c.1.to_string(), true)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" | ");
    let [a, b] = [0, 1].map(|s| lists[s].above.iter().map(|i| line(s, i)).collect::<Vec<_>>());
    let mut out = vec![];
    let names = [0, 1].map(|s| folded(&pages[s].name, true));
    if names[0] != names[1] && names.iter().all(|n| !n.is_empty()) {
        out.push(Beside { place: "Sheet name".into(), text: names });
    }
    if a.is_empty() || b.is_empty() {
        return (out, a.len() + b.len());
    }
    // A formula without its result says nothing, also when it is the same.
    let open = |s: usize| lists[s].above.iter().filter(|i| pages[s].rows[**i as usize].cells.iter().any(|c| matches!(c.1, Value::Unsaved(_) | Value::Broken(_)))).count();
    let unheld = open(0).max(open(1));
    let first = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let last = a[first..].iter().rev().zip(b[first..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[first..a.len() - last], &b[first..b.len() - last]);
    if x.len() * y.len() > 1_000_000 {
        return (out, unheld + x.len().max(y.len()));
    }
    // How many lines both have from here on.
    let wide = y.len() + 1;
    let mut most = vec![0u32; (x.len() + 1) * wide];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            most[i * wide + j] = if x[i] == y[j] { most[(i + 1) * wide + j + 1] + 1 } else { most[(i + 1) * wide + j].max(most[i * wide + j + 1]) };
        }
    }
    let (mut i, mut j, mut gap): (usize, usize, Two<Vec<usize>>) = (0, 0, [vec![], vec![]]);
    let at = |s: usize, k: usize| pages[s].rows[lists[s].above[first + k] as usize].at;
    let mut close = |gap: &mut Two<Vec<usize>>| {
        for k in 0..gap[0].len().max(gap[1].len()) {
            let (o, n) = (gap[0].get(k), gap[1].get(k));
            let place = match (o, n) { (Some(o), Some(n)) if at(0, *o) != at(1, *n) => format!("Row {}, now {}", at(0, *o), at(1, *n)), (Some(o), _) => format!("Row {}", at(0, *o)), (_, Some(n)) => format!("Row {}", at(1, *n)), _ => continue };
            out.push(Beside { place, text: [o.map(|o| x[*o].clone()).unwrap_or_default(), n.map(|n| y[*n].clone()).unwrap_or_default()] });
        }
        *gap = [vec![], vec![]];
    };
    while i < x.len() || j < y.len() {
        if i < x.len() && j < y.len() && x[i] == y[j] {
            close(&mut gap);
            (i, j) = (i + 1, j + 1);
        } else if j == y.len() || i < x.len() && most[(i + 1) * wide + j] >= most[i * wide + j + 1] {
            gap[0].push(i);
            i += 1;
        } else {
            gap[1].push(j);
            j += 1;
        }
    }
    close(&mut gap);
    (out, unheld)
}

/// Holds one sheet against another. `books` are the files that they are from.
pub fn compare(pages: Two<&Page>, books: Two<&Book>, ch: &Choice) -> Result<Found, String> {
    let mut lists = [0, 1].map(|s| List::of(pages[s], ch.head[s]));
    // When the names of one list were looked for in the wrong row, the other list knows them.
    for s in [0, 1] {
        let other: HashSet<String> = lists[1 - s].names.iter().map(|n| name_key(n)).collect();
        let hits = |names: &[String]| names.iter().filter(|n| other.contains(&name_key(n))).count();
        if ch.head[s].is_none() && hits(&lists[s].names) * 2 < other.len().min(lists[s].names.len()) {
            let best = pages[s].rows.iter().take(40).map(|r| (hits(&r.cells.iter().map(|c| c.1.to_string()).collect::<Vec<_>>()), std::cmp::Reverse(r.at))).max();
            if let Some((_, std::cmp::Reverse(at))) = best.filter(|b| b.0 * 2 >= other.len() && b.0 > hits(&lists[s].names) && b.0 > 1) {
                lists[s] = List::of(pages[s], Some(at));
            }
        }
    }
    for s in [0, 1] {
        if lists[s].rows.is_empty() {
            return Err(format!("the {} list has no rows below its header", ["old", "new"][s]));
        }
    }
    let [old, new] = &lists;
    let mut f = Found::default();

    // Columns with the same name belong together. One without a name is known by what stands left of it. Then those whose
    // names differ only in how they are written, where no other column could be meant.
    let ids = [false, true].map(|loose| [0, 1].map(|s| {
        let l = &lists[s];
        let mut last = String::new();
        (0..l.names.len()).map(|i| {
            last = if l.head.is_some() && !l.named(pages[s], i) { format!("{last}\u{1f}next") } else if loose { name_key(&l.names[i]) } else { folded(&l.names[i], true) };
            last.clone()
        }).collect::<Vec<_>>()
    }));
    let mut free: Two<Vec<usize>> = [(0..old.names.len()).collect(), vec![]];
    let mut links: Vec<(usize, usize, Option<f64>)> = vec![];
    for (j, id) in ids[0][1].iter().enumerate() {
        match free[0].iter().position(|i| ids[0][0][*i] == *id) {
            Some(k) => links.push((free[0].remove(k), j, None)),
            None => free[1].push(j),
        }
    }
    let alone = |s: usize, id: &String| ids[1][s].iter().filter(|x| *x == id).count() == 1;
    let [gone, come] = &mut free;
    come.retain(|j| {
        let id = &ids[1][1][*j];
        let Some(k) = gone.iter().position(|i| ids[1][0][*i] == *id && !ch.apart.contains(&old.cols[*i])).filter(|_| alone(0, id) && alone(1, id)) else { return true };
        links.push((gone.remove(k), *j, None));
        false
    });
    let h = [0, 1].map(|s| (0..lists[s].cols.len()).map(|c| hashes(pages[s], &lists[s], c, ch)).collect::<Vec<_>>());
    // A column of codes that has another name now can still be the key.
    let rename = |free: &mut Two<Vec<usize>>, links: &mut Vec<(usize, usize, Option<f64>)>, share: &dyn Fn(usize, usize) -> f64| {
        let mut all: Vec<(f64, usize, usize)> = free[0].iter().filter(|i| !ch.apart.contains(&old.cols[**i])).flat_map(|i| free[1].iter().map(move |j| (*i, *j))).map(|(i, j)| (share(i, j), i, j)).filter(|x| x.0 >= 0.8).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        for (s, i, j) in all {
            if free[0].contains(&i) && free[1].contains(&j) {
                free[0].retain(|x| *x != i);
                free[1].retain(|x| *x != j);
                links.push((i, j, Some(s)));
            }
        }
    };
    rename(&mut free, &mut links, &|i, j| overlap(&h[0][i], &h[1][j]));
    links.sort_by_key(|l| l.0);
    let rows = [old.rows.len(), new.rows.len()];
    let both = |links: &[(usize, usize, Option<f64>)]| links.iter().map(|l| [h[0][l.0].clone(), h[1][l.1].clone()]).collect::<Vec<_>>();
    let hs = both(&links);
    if links.is_empty() {
        return Err("the two lists have no column in common. Check the header rows".into());
    }

    // The key: what a person chose, or the best that is found. What was measured has decimals. It changes from one version
    // to the next, and names nothing.
    let measures = |links: &[(usize, usize, Option<f64>)]| links.iter().map(|(i, j, _)| {
        let some: Vec<&Value> = (0..rows[0] as u32).step_by((rows[0] / 200).max(1)).map(|r| old.cell(pages[0], r, *i)).filter(|v| **v != Value::Empty).collect();
        let decimals = some.iter().filter(|v| match v { Value::Number(x) | Value::Percent(x) => x.fract() != 0., Value::Span(_) => true, Value::Text(s) => matches!(number(s.trim(), Comma::Unknown), Read::One(x) | Read::Two(x, _) if x.fract() != 0.), _ => false }).count();
        !is_code(&old.names[*i]) && !is_code(&new.names[*j]) && decimals * 3 > some.len()
    }).collect::<Vec<bool>>();
    let measured = measures(&links);
    let facts = |cols: &[usize]| {
        let r = rate(cols, &hs, rows, 4000, &measured);
        // What a name or a kind of cell says weighs little: it decides between keys that are as good.
        let weight = cols.iter().map(|c| {
            let (i, j, _) = links[*c];
            let cells = || (0..rows[0] as u32).step_by((rows[0] / 200).max(1)).map(|r| old.cell(pages[0], r, i)).filter(|v| **v != Value::Empty);
            let n = cells().count().max(1);
            let odd = cells().filter(|v| match v { Value::Date(_) => true, Value::Text(s) => s.chars().count() > 40, _ => false }).count();
            let code = is_code(&old.names[i]) || is_code(&new.names[j]);
            let counts = (1..rows[0].min(2000) as u32).filter(|r| matches!((old.cell(pages[0], r - 1, i), old.cell(pages[0], *r, i)), (a, b) if plain_number(&a.to_string()).zip(plain_number(&b.to_string())).is_some_and(|(a, b)| b == a + 1.))).count();
            let runs = rows[0] > 3 && counts * 10 > rows[0].min(2000) * 8;
            (if code { 1.05 } else { 1. }) * (if odd * 2 > n { 0.85 } else { 1. }) * (if runs { 0.93 } else { 1. }) * (if measured[*c] { 0.6 } else { 1. })
        }).product::<f64>().min(1.05);
        (r.score * weight, r)
    };
    let usable: Vec<usize> = (0..links.len()).filter(|c| [0, 1].iter().all(|s| hs[*c][*s].iter().filter(|x| **x > 2).count() * 10 >= rows[*s])).collect();
    let key: Vec<usize> = match &ch.key {
        Some(k) => k.iter().filter_map(|c| links.iter().position(|l| old.cols[l.0] == *c)).collect(),
        None => {
            // The columns with the most different cells: alone, in twos, and of those that tell most rows apart also with a
            // third and a fourth. First without what was measured, then with it.
            let mut by: Vec<(usize, usize)> = usable.iter().map(|c| (hs[*c][0].iter().filter(|x| **x > 2).collect::<HashSet<_>>().len(), *c)).collect();
            by.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            let mut all: Vec<(f64, Vec<usize>)> = vec![];
            for with in [false, true] {
                let by: Vec<usize> = by.iter().map(|c| c.1).filter(|c| with || !measured[*c]).take(10).collect();
                let mut last: Vec<Vec<usize>> = by.iter().map(|c| vec![*c]).collect();
                for _ in 0..4 {
                    let mut told: Vec<(f64, Vec<usize>)> = last.drain(..).map(|k| {
                        let (score, r) = facts(&k);
                        // One more column has to be worth it.
                        all.push((score - 0.02 * (k.len() - 1) as f64, k.clone()));
                        (r.kinds, k)
                    }).collect();
                    if all.iter().any(|a| a.0 > 0.9) {
                        break;
                    }
                    told.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
                    last = told.iter().take(5).flat_map(|k| by.iter().filter(|c| !k.1.contains(c)).map(|c| { let mut k = k.1.clone(); k.push(*c); k.sort_unstable(); k })).collect();
                    last.sort();
                    last.dedup();
                }
            }
            // Of keys that are as good, the one with fewer columns, and then the one that stands first. A sample of a long
            // list differs a little each time.
            let best = all.iter().map(|a| a.0).fold(f64::NEG_INFINITY, f64::max);
            all.into_iter().filter(|a| a.0 + 0.01 >= best).min_by(|a, b| a.1.len().cmp(&b.1.len()).then(a.1.cmp(&b.1))).map_or(vec![0], |a| a.1)
        }
    };
    if key.is_empty() {
        return Err("the key has no column that is in both lists. Select a different key column".into());
    }
    let side = |s: usize| key.iter().map(|k| if s == 0 { links[*k].0 } else { links[*k].1 }).collect::<Vec<_>>();
    let ks = [0, 1].map(|s| keys(pages[s], &lists[s], &side(s), ch));
    let mut places: Two<HashMap<&str, Vec<u32>>> = [HashMap::new(), HashMap::new()];
    for s in [0, 1] {
        for (r, k) in ks[s].iter().enumerate() {
            match k {
                Some(k) => places[s].entry(k).or_default().push(r as u32),
                None => f.blank[s].push(r as u32),
            }
        }
    }
    for s in [0, 1] {
        for (r, k) in ks[s].iter().enumerate().filter_map(|(r, k)| Some((r as u32, k.as_deref()?))) {
            let (here, there) = (&places[s][k], places[1 - s].get(k).map_or(&[][..], Vec::as_slice));
            if there.is_empty() {
                f.only[s].push(r);
            } else if s == 1 && here[0] == r {
                if here.len() == 1 && there.len() == 1 {
                    f.matched.push([there[0], r]);
                } else {
                    f.twice.push(Twice { key: k.replace('\u{1f}', ", "), rows: [there.to_vec(), here.clone()] });
                }
            }
        }
    }

    // Any other column with a new name is known by its cells, now that the rows are.
    let matched = std::mem::take(&mut f.matched);
    rename(&mut free, &mut links, &|i, j| {
        let mut same = HashSet::new();
        let (mut n, mut all) = (0, 0);
        for [a, b] in &matched {
            let (x, y) = (h[0][i][*a as usize], h[1][j][*b as usize]);
            all += usize::from(x != 0 || y != 0);
            if x == y && x > 2 {
                n += 1;
                same.insert(x);
            }
        }
        if n < 3 || same.len() < 2 { 0. } else { n as f64 / all as f64 }
    });
    let named: Vec<(usize, usize)> = key.iter().map(|k| (links[*k].0, links[*k].1)).collect();
    links.sort_by_key(|l| l.0);
    f.key = named.iter().filter_map(|n| links.iter().position(|l| (l.0, l.1) == *n)).collect();
    let moved: HashSet<usize> = out_of_order(&links.iter().map(|l| l.1 as u32).collect::<Vec<_>>()).into_iter().collect();
    let hs = both(&links);
    let once = |c: usize| [0, 1].map(|s| { let mut m: HashMap<u64, u32> = HashMap::new(); hs[c][s].iter().filter(|x| **x > 2).for_each(|x| *m.entry(*x).or_default() += 1); m.values().filter(|n| **n == 1).count() as f64 / rows[s] as f64 }).into_iter().fold(1., f64::min);
    f.pairs = links.iter().enumerate().map(|(n, (i, j, renamed))| {
        let usual = if f.key.contains(&n) || is_code(&old.names[*i]) || is_code(&new.names[*j]) { Mode::Text } else { Mode::Numbers };
        let spelled = respelled(&old.names[*i], &new.names[*j]).filter(|_| renamed.is_none() && [(old, i), (new, j)].iter().enumerate().all(|(s, (l, c))| l.named(pages[s], **c)));
        Pair { at: [*i, *j], respelled: spelled, mode: ch.modes.get(&old.cols[*i]).copied().filter(|m| *m != Mode::Out || !f.key.contains(&n)).unwrap_or(usual), renamed: *renamed, moved: moved.contains(&n), once: once(n) }
    }).collect();
    f.alone = free;

    // Cell by cell.
    let commas = [0, 1].map(|s| {
        let l = &lists[s];
        let each: Vec<(usize, usize, usize)> = (0..l.cols.len()).map(|c| comma((0..rows[s] as u32).map(|r| l.cell(pages[s], r, c)))).collect();
        // Pins and revisions say nothing of the numbers in other columns.
        let (d, g) = each.iter().zip(&l.names).filter(|e| !is_code(e.1)).fold((0, 0), |a, (e, _)| (a.0 + e.2, a.1 + e.1));
        let whole = match (d, g) { (0, 0) if books[s].semicolons => Comma::Perhaps, (1.., 0) => Comma::Perhaps, (0, 1..) => Comma::Thousands, _ => Comma::Unknown };
        // A column that has both leaves it open.
        each.into_iter().map(|e| match e { (1.., 1.., _) => Comma::Unknown, (1.., 0, _) => Comma::Decimals, (0, 1.., _) => Comma::Thousands, _ => whole }).collect::<Vec<Comma>>()
    });
    let formula = |s: usize, r: u32, c: usize| lists[s].row(pages[s], r).formula(lists[s].cols[c]);
    let workbooks = books.iter().all(|b| b.workbook);
    let kin = books[0].workbook == books[1].workbook && books[0].semicolons == books[1].semicolons;
    // Rows with one key, or with none, are the same when the same ones stand in both lists, in any order: then each is held
    // against its double, cell by cell.
    let line = |s: usize, r: u32| f.pairs.iter().map(|p| (h[s][p.at[s]][r as usize], if workbooks { formula(s, r, p.at[s]).map(|x| x.form()) } else { None })).collect::<Vec<_>>();
    let hold = |p: &Pair, [a, b]: Two<u32>| match judge(old.cell(pages[0], a, p.at[0]), new.cell(pages[1], b, p.at[1]), p.mode == Mode::Numbers, ch, [commas[0][p.at[0]], commas[1][p.at[1]]], kin) {
        Judged::Same | Judged::Equal(_) if other_units(pages, &lists, p, [a, b]).is_some() => Judged::Changed(Say::Unit),
        j => j,
    };
    let doubles = |rows: &Two<Vec<u32>>| {
        let [a, b] = [0, 1].map(|s| { let mut v: Vec<_> = rows[s].iter().map(|r| (line(s, *r), *r)).collect(); v.sort(); v });
        let same = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.0 == y.0 && f.pairs.iter().all(|p| p.mode == Mode::Out || matches!(hold(p, [x.1, y.1]), Judged::Same | Judged::Equal(_)) && (!workbooks || match (formula(0, x.1, p.at[0]), formula(1, y.1, p.at[1])) { (None, None) => true, (Some(x), Some(y)) => x.same(y), _ => false })));
        same.then(|| a.iter().zip(&b).map(|(x, y)| [x.1, y.1]).collect::<Vec<_>>())
    };
    let mut held: Vec<Two<u32>> = vec![];
    let (mut twice, mut grouped) = (vec![], vec![]);
    for t in &f.twice {
        match doubles(&t.rows) { Some(d) => { held.extend(d); grouped.push(t.clone()) } None => twice.push(t.clone()) }
    }
    let mut lines: BTreeMap<Vec<u64>, Two<Vec<u32>>> = BTreeMap::new();
    for s in [0, 1] {
        f.blank[s].iter().for_each(|r| lines.entry(line(s, *r).into_iter().map(|l| l.0).collect()).or_default()[s].push(*r));
    }
    let mut none: Two<Vec<u32>> = [vec![], vec![]];
    for d in lines.values().filter(|l| !l[1].is_empty()).filter_map(doubles) {
        d.iter().for_each(|[a, b]| { none[0].push(*a); none[1].push(*b) });
        held.extend(d);
    }
    let mut alike = vec![];
    for row in &held {
        alike.extend(f.pairs.iter().enumerate().filter(|p| p.1.mode != Mode::Out).filter_map(|(n, p)| if let Judged::Equal(say) = hold(p, *row) { Some(Change { row: *row, pair: n as u16, say }) } else { None }));
    }
    f.equal = alike;
    (f.twice, f.grouped) = (twice, grouped);
    none.iter_mut().for_each(|v| v.sort_unstable());
    for s in [0, 1] {
        f.blank[s].retain(|r| none[s].binary_search(r).is_err());
    }
    f.blank_grouped = none;
    let mut others: HashMap<(u16, Two<String>), usize> = HashMap::new();
    for [a, b] in &matched {
        for (n, p) in f.pairs.iter().enumerate().filter(|p| p.1.mode != Mode::Out) {
            let (x, y) = (old.cell(pages[0], *a, p.at[0]), new.cell(pages[1], *b, p.at[1]));
            let one = |say| Change { row: [*a, *b], pair: n as u16, say };
            let mut j = judge(x, y, p.mode == Mode::Numbers, ch, [commas[0][p.at[0]], commas[1][p.at[1]]], kin);
            // The same formula in a row that moved has other letters.
            if j == Judged::Open(Say::Unsaved) && workbooks && matches!((formula(0, *a, p.at[0]), formula(1, *b, p.at[1])), (Some(x), Some(y)) if x.same(y)) && matches!((x, y), (Value::Unsaved(_), Value::Unsaved(_))) {
                j = Judged::Open(Say::SameFormula);
            }
            // The same value from a formula on one side, or from another one.
            if matches!(j, Judged::Same | Judged::Equal(_)) && workbooks {
                match (formula(0, *a, p.at[0]), formula(1, *b, p.at[1])) {
                    (Some(_), None) => j = Judged::Changed(Say::Typed),
                    (None, Some(_)) => j = Judged::Changed(Say::NowFormula),
                    (Some(x), Some(y)) if !x.same(y) => {
                        let k = *others.entry((n as u16, [x.form(), y.form()])).or_insert_with(|| {
                            let text = [x.shown(old.cols[p.at[0]], old.at(pages[0], *a)), y.shown(new.cols[p.at[1]], new.at(pages[1], *b))];
                            f.formulas.push(OtherFormula { pair: n as u16, text, row: [*a, *b], count: 0 });
                            f.formulas.len() - 1
                        });
                        f.formulas[k].count += 1;
                    }
                    _ => {}
                }
            }
            if matches!(j, Judged::Same | Judged::Equal(_)) && other_units(pages, &lists, p, [*a, *b]).is_some() {
                j = Judged::Changed(Say::Unit);
            }
            match j {
                Judged::Same => {}
                Judged::Equal(s) => f.equal.push(one(s)),
                Judged::Changed(s) => f.changed.push(one(s)),
                Judged::Open(Say::SameFormula) => match f.unsaved.iter_mut().find(|u| u.pair == n as u16) {
                    Some(u) => u.rows.push([*a, *b]),
                    None => f.unsaved.push(Unsaved { pair: n as u16, rows: vec![[*a, *b]] }),
                },
                Judged::Open(s) => f.open.push(one(s)),
            }
        }
    }
    f.changed_rows = f.changed.chunk_by(|a, b| a.row == b.row).count();
    f.moved = out_of_order(&matched.iter().map(|m| m[0]).collect::<Vec<_>>()).len();
    f.near = near(&f, &ks, &h);
    f.parts = crate::parts::follow(pages, &lists, &f.pairs, hold);
    // Where every row is the same, every part is too, also one that nobody could tell from another.
    if let Some(p) = f.parts.as_mut().filter(|_| f.changed.is_empty() && f.open.is_empty() && f.twice.is_empty() && f.only.iter().all(Vec::is_empty)) {
        p.unsure.clear();
    }
    if let Some(mut p) = f.parts.take() {
        p.beside(pages, &lists, &f.pairs, &f.changed, &f.only);
        f.parts = Some(p);
    }

    // In words, why this key, and what there is to know about the lists.
    let names: Vec<String> = f.key.iter().map(|k| format!("\"{}\"", old.names[f.pairs[*k].at[0]])).collect();
    let r = rate(&f.key, &hs, rows, 20_000, &measures(&links));
    let cells = matched.len() * f.pairs.iter().filter(|p| p.mode != Mode::Out).count().saturating_sub(f.key.len());
    let agree = if cells == 0 { String::new() } else { format!(", and {} of their other cells are equal", percent(1. - (f.changed.len() + f.open.len() + f.unsaved.iter().map(|u| u.rows.len()).sum::<usize>()) as f64 / cells as f64)) };
    let single = |s: usize| places[s].values().filter(|v| v.len() == 1).count();
    f.why = format!("{} {} unique in {} of {} old rows and {} of {} new rows. {} rows match{agree}.", joined(&names), if names.len() == 1 { "is" } else { "together are" }, single(0), rows[0], single(1), rows[1], matched.len());
    let open = f.twice.iter().map(|t| t.rows[0].len() + t.rows[1].len()).sum::<usize>() + f.blank[0].len() + f.blank[1].len();
    let found = matched.len() + f.grouped.iter().map(|t| t.rows[1].len()).sum::<usize>() + f.blank_grouped[1].len();
    let doubts: Vec<String> = [(r.once < 0.9 && open * 10 > rows[0] + rows[1], "it is duplicated or empty in many rows that differ"), (found * 2 < rows[0].min(rows[1]), "fewer than half of the rows match"), (!matched.is_empty() && r.agree < 0.5, "most other cells in the matching rows differ")].into_iter().filter(|d| d.0).map(|d| d.1.to_string()).collect();
    f.doubt = (!doubts.is_empty()).then(|| format!("The key is weak: {}. Rows may be matched wrongly. Check the key before you use the changes.", joined(&doubts)));
    (f.beside, f.unheld) = beside(pages, &lists);
    match f.grouped.iter().map(|t| t.rows[1].len()).sum::<usize>() + f.blank_grouped[1].len() {
        0 => {}
        1 => f.notes.push("1 row has no key. The same row is in both lists.".into()),
        n => f.notes.push(format!("{n} rows have a duplicate key or no key. They were compared as groups, and both lists have the same rows.")),
    }
    for s in [0, 1] {
        f.notes.extend(remarks(pages[s], &lists[s], s, lists[1 - s].above.is_empty()));
    }
    f.matched = matched;
    f.lists = lists;
    Ok(f)
}

/// Removed and added rows that may be the same one: their keys differ only in how they are written, or everything beside
/// the key is the same.
fn near(f: &Found, ks: &Two<Vec<Option<String>>>, h: &Two<Vec<Vec<u64>>>) -> Vec<(Two<u32>, &'static str)> {
    let loose = |k: &str| k.to_lowercase().split('\u{1f}').map(|p| { let t = p.chars().filter(|c| c.is_alphanumeric() || *c == '.').collect::<String>(); bare_zeros(&t).trim_end_matches(".0").to_string() }).collect::<Vec<_>>().join("\u{1f}");
    let mut out = vec![];
    let mut used: Two<HashSet<u32>> = [HashSet::new(), HashSet::new()];
    let rest = |s: usize, r: u32| {
        let cells: Vec<u64> = f.pairs.iter().enumerate().filter(|(n, p)| !f.key.contains(n) && p.mode != Mode::Out).map(|(_, p)| h[s][p.at[s]][r as usize]).collect();
        (cells.iter().filter(|c| **c > 2).collect::<HashSet<_>>().len() >= 2).then(|| format!("{cells:?}"))
    };
    let first = |s: usize, r: u32| ks[s][r as usize].as_deref().map(loose).filter(|k| k.chars().any(char::is_alphanumeric));
    let ways: [(&dyn Fn(usize, u32) -> Option<String>, &'static str); 2] = [(&first, "The keys differ only in case, punctuation, spaces or zeros"), (&rest, "All cells except the key are the same")];
    for (of, why) in ways {
        let side = |s: usize, used: &HashSet<u32>| {
            let mut m: HashMap<String, Vec<u32>> = HashMap::new();
            f.only[s].iter().filter(|r| !used.contains(r)).for_each(|r| if let Some(k) = of(s, *r) { m.entry(k).or_default().push(*r) });
            m
        };
        let (a, b) = (side(0, &used[0]), side(1, &used[1]));
        for (k, x) in a {
            if let ([x], Some([y])) = (x.as_slice(), b.get(&k).map(Vec::as_slice)) {
                out.push(([*x, *y], why));
                used[0].insert(*x);
                used[1].insert(*y);
            }
        }
    }
    // A parts list of a board names each row by its designators, and one more of them makes another key.
    let mut of: HashMap<&str, u32> = HashMap::new();
    for r in f.only[0].iter().filter(|r| !used[0].contains(r)) {
        for d in ks[0][*r as usize].as_deref().and_then(designators).unwrap_or_default() {
            of.insert(d, *r);
        }
    }
    let [taken, come] = &mut used;
    for r in f.only[1].iter().filter(|r| !come.contains(r)) {
        let Some(d) = ks[1][*r as usize].as_deref().and_then(designators) else { continue };
        let mut shared: BTreeMap<u32, usize> = BTreeMap::new();
        d.iter().filter_map(|d| of.get(d)).for_each(|o| *shared.entry(*o).or_default() += 1);
        if let Some((o, _)) = shared.into_iter().filter(|(o, n)| n * 2 > d.len() && !taken.contains(o)).max_by_key(|s| s.1) {
            out.push(([o, *r], "They share most of their designators"));
            taken.insert(o);
        }
    }
    out.sort_by_key(|o| o.0);
    out
}

/// What there is to know about one of the lists.
fn remarks(p: &Page, l: &List, s: usize, alone: bool) -> Vec<String> {
    let which = ["Old list", "New list"][s];
    let mut out = vec![];
    let n = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let some = |rows: &[u32]| format!("{}{}", joined(&rows.iter().take(5).map(u32::to_string).collect::<Vec<_>>()), if rows.len() > 5 { " and others" } else { "" });
    match l.head {
        None => out.push(format!("{which}: no header row was found, so columns are named by letter.")),
        Some(h) => {
            if !l.above.is_empty() {
                let (n, one) = (n(l.above.len(), "row", "rows"), l.above.len() == 1);
                out.push(format!("{which}: {n} above the header (row {h}) {}.", if alone { if one { "was not compared. The other list has none" } else { "were not compared. The other list has none" } } else if one { "was compared as one line" } else { "were compared line by line" }));
            }
        }
    }
    let hidden: Vec<u32> = l.rows.iter().map(|r| &p.rows[*r as usize]).filter(|r| r.hidden).map(|r| r.at).collect();
    if !hidden.is_empty() {
        out.push(format!("{which}: {} hidden in Excel (row {}). Hidden rows were compared too.", if hidden.len() == 1 { "1 row is".into() } else { format!("{} rows are", hidden.len()) }, some(&hidden)));
    }
    let cols: Vec<String> = l.cols.iter().zip(&l.names).filter(|c| p.hidden_columns.contains(c.0)).map(|c| format!("\"{}\"", c.1)).collect();
    if !cols.is_empty() {
        out.push(format!("{which}: {} hidden in Excel. Hidden columns were compared too.", if cols.len() == 1 { format!("the column {} is", cols[0]) } else { format!("the columns {} are", joined(&cols)) }));
    }
    if p.filled > 0 {
        out.push(format!("{which}: {} filled from merged cells.", n(p.filled, "cell", "cells")));
    }
    // A date among words is what Excel makes of 1/4-20 and of part numbers such as MAR-1.
    for (c, name) in l.names.iter().enumerate() {
        let (mut words, mut dates) = (0, vec![]);
        for r in 0..l.rows.len() as u32 {
            match l.cell(p, r, c) { Value::Text(_) => words += 1, Value::Date(_) => dates.push(l.at(p, r)), _ => {} }
        }
        if !dates.is_empty() && words > dates.len() {
            out.push(format!("{which}: {} in column \"{name}\" {} in a text column (row {}). Excel turns text such as 1/4-20 and some part numbers into dates. The file does not contain the original text. Check these cells.", if dates.len() == 1 { "1 cell".into() } else { format!("{} cells", dates.len()) }, if dates.len() == 1 { "is a date" } else { "are dates" }, some(&dates)));
        }
    }
    out
}

// ---------- whole files

/// A sheet of the old file with one of the new.
#[derive(Debug, Clone)]
pub struct Both {
    /// Places in `Book::pages`.
    pub at: Two<usize>,
    pub choice: Choice,
    pub found: Result<Found, String>,
    /// The rows with the names, also when nothing could be compared: a person has to see them to choose others.
    pub heads: Two<Option<u32>>,
}

#[derive(Debug, Clone)]
pub struct Work {
    pub books: Two<Arc<Book>>,
    pub pairs: Vec<Both>,
}

impl Work {
    /// Sheets with the same name are held against each other, and where one sheet is left on each side, those two.
    pub fn new(books: Two<Arc<Book>>) -> Work {
        let mut w = Work { pairs: vec![], books };
        let key = |p: &Page| folded(&p.name, true).to_lowercase();
        let [a, b] = [0, 1].map(|s| w.books[s].pages.iter().enumerate().filter(|p| !p.1.rows.is_empty() || p.1.refused.is_some()).collect::<Vec<_>>());
        let mut at: Vec<Two<usize>> = a.iter().filter_map(|(i, p)| b.iter().find(|q| key(q.1) == key(p)).map(|q| [*i, q.0])).collect();
        let left = |s: usize, v: &[(usize, &Page)]| v.iter().filter(|p| !at.iter().any(|x| x[s] == p.0)).map(|p| p.0).collect::<Vec<_>>();
        if let ([i], [j]) = (left(0, &a).as_slice(), left(1, &b).as_slice()) {
            at.push([*i, *j]);
        }
        at.sort_unstable();
        w.pairs = at.into_iter().map(|at| w.run(at, Choice::default())).collect();
        w
    }

    pub fn run(&self, at: Two<usize>, choice: Choice) -> Both {
        let p = self.pages(at);
        let found = match (&p[0].refused, &p[1].refused) {
            (Some(e), _) => Err(format!("the sheet \"{}\" of the old file was not read: {e}", p[0].name)),
            (_, Some(e)) => Err(format!("the sheet \"{}\" of the new file was not read: {e}", p[1].name)),
            _ => compare(p, [&self.books[0], &self.books[1]], &choice),
        };
        let heads = [0, 1].map(|s| found.as_ref().map_or_else(|_| List::of(p[s], choice.head[s]).head, |f| f.lists[s].head));
        Both { at, choice, found, heads }
    }

    pub fn pages(&self, at: Two<usize>) -> Two<&Page> {
        [0, 1].map(|s| &self.books[s].pages[at[s]])
    }

    /// What was decided for the two sheets of these names, also for two that a person put together by hand. False: one of
    /// them is not there any more.
    pub fn settle(&mut self, names: &Two<String>, choice: Choice) -> bool {
        let of = |s: usize| self.books[s].pages.iter().position(|p| p.name == names[s]);
        let [Some(a), Some(b)] = [of(0), of(1)] else { return false };
        let done = self.run([a, b], choice);
        match self.pairs.iter().position(|p| p.at == [a, b]) {
            Some(i) => self.pairs[i] = done,
            None => self.pairs.push(done),
        }
        true
    }

    /// Holds the same sheets against each other as `before` does, by their names: also those that a person put together by hand, and not those
    /// that a person took apart. For files that are read again without a press of anybody.
    pub fn pair_as(&mut self, before: &Work) {
        fn named(w: &Work, p: &Both) -> Two<String> {
            w.pages(p.at).map(|p| p.name.clone())
        }
        let was: Vec<Two<String>> = before.pairs.iter().map(|p| named(before, p)).collect();
        // A sheet that was empty was held against nothing, and nobody took it apart.
        let there = |s: usize, name: &String| before.books[s].pages.iter().any(|p| p.name == *name && (!p.rows.is_empty() || p.refused.is_some()));
        let now: Vec<Two<String>> = self.pairs.iter().map(|p| named(self, p)).collect();
        let mut stays = now.iter().map(|n| was.contains(n) || !there(0, &n[0]) || !there(1, &n[1]));
        self.pairs.retain(|_| stays.next().unwrap_or(true));
        for names in was.iter().filter(|n| !now.contains(n)) {
            self.settle(names, Choice::default());
        }
    }

    /// Sheets that are held against nothing.
    pub fn alone(&self, s: usize) -> Vec<usize> {
        (0..self.books[s].pages.len()).filter(|i| !self.pairs.iter().any(|p| p.at[s] == *i)).collect()
    }
}

/// What older_first says when both names carry a version: nobody has to confirm that.
pub const VERSIONS: &str = "from the versions in the file names";

/// The day in the words of a name that ends in a year, such as 30-11-2026: read with the day first, and with the month first.
fn day_in(words: &[String]) -> Option<Two<Option<i64>>> {
    let n = |s: &str| s.parse::<i64>().ok();
    let year = |s: &str| s.len() == 4 && (s.starts_with("19") || s.starts_with("20"));
    let of = |a: i64, b: i64, y: i64| [days(y, b, a), days(y, a, b)];
    words.windows(3).find(|w| year(&w[2]) && w[0].len() <= 2 && w[1].len() <= 2).and_then(|w| Some(of(n(&w[0])?, n(&w[1])?, n(&w[2])?)))
        // 30112026
        .or_else(|| words.iter().find(|w| w.len() == 8 && w.is_ascii() && year(&w[4..]) && !year(&w[..4])).and_then(|w| Some(of(n(&w[..2])?, n(&w[2..4])?, n(&w[4..])?))))
        .filter(|d| d.iter().any(Option::is_some))
}

/// Which of two files is the old one, by their names and then by their dates: whether they have to change places, and what
/// told it. A name that comes first in the alphabet is not the older one: "new" stands before "old".
pub fn older_first(names: Two<&str>, changed: Two<Option<std::time::SystemTime>>) -> (bool, &'static str) {
    const OLD: &[&str] = &["old", "older", "alt", "alte", "before", "vorher", "previous", "prev", "orig", "original", "backup", "sicherung", "archive", "archiv"];
    const NEW: &[&str] = &["new", "newer", "neu", "neue", "after", "nachher", "current", "latest", "updated"];
    let w = names.map(|n| name_words(n.rsplit_once('.').map_or(n, |n| n.0)));
    let rank = [0, 1].map(|s| i32::from(w[s].iter().any(|w| NEW.contains(&w.as_str()))) - i32::from(w[s].iter().any(|w| OLD.contains(&w.as_str()))));
    if rank[0] != rank[1] {
        return (rank[0] > rank[1], "from the words in the file names");
    }
    // The first place in which they differ: numbers by their size, and letters such as rev A and rev B.
    let at = w[0].iter().zip(&w[1]).take_while(|(a, b)| a == b).count();
    // One more word tells nothing, such as "final" or "copy". One more number does, as in "BOM (1)".
    let numbers = |s: usize| w[s][at..].iter().all(|w| w.parse::<u128>().is_ok());
    let by_name = match (w[0].get(at), w[1].get(at)) {
        _ if day_in(&w[0]).is_some() && day_in(&w[1]).is_some() => {
            // Day first or month first: only when both ways that are possible say the same.
            let (Some(a), Some(b)) = (day_in(&w[0]), day_in(&w[1])) else { return (false, "") };
            let says: BTreeSet<std::cmp::Ordering> = [0, 1].into_iter().filter_map(|k| Some(a[k]?.cmp(&b[k]?))).collect();
            match says.into_iter().collect::<Vec<_>>().as_slice() { [std::cmp::Ordering::Less] => Some(false), [std::cmp::Ordering::Greater] => Some(true), _ => None }
        }
        (None, Some(_)) if numbers(1) => Some(false),
        (Some(_), None) if numbers(0) => Some(true),
        (Some(a), Some(b)) => match (a.parse::<u128>(), b.parse::<u128>()) {
            (Ok(a), Ok(b)) => Some(a > b),
            _ if a.chars().count() == 1 && b.chars().count() == 1 => Some(a > b),
            _ => None,
        },
        _ => None,
    };
    // "v3.3" and "v3.4": before the first place in which they differ stand only numbers, and before those the word.
    let version = w[0][..at].iter().rev().find(|x| x.parse::<u128>().is_err()).is_some_and(|x| ["v", "ver", "version", "r", "rev", "revision", "release", "issue"].contains(&x.as_str()));
    // Files that were copied together are seconds apart, and that says nothing against a name.
    let against = |a: std::time::SystemTime, b: std::time::SystemTime| a.duration_since(b).is_ok_and(|d| d.as_secs() > 60);
    match (by_name, changed) {
        (Some(swap), _) if version => (swap, VERSIONS),
        (Some(swap), [Some(a), Some(b)]) if (if swap { against(b, a) } else { against(a, b) }) => (swap, "from the file names, but the file dates show the opposite"),
        (Some(swap), _) => (swap, "from the file names"),
        (None, [Some(a), Some(b)]) if a != b => (a > b, "from the file dates"),
        _ => (false, "without evidence: neither the names nor the dates show it"),
    }
}

/// A sheet of a workbook as a table to look at and to draw: columns of numbers, and columns of words.
pub fn table(p: &Page) -> Sheet {
    let mut l = List::of(p, None);
    let units = take_units(p, &mut l);
    let mut s = table_of(p, &l);
    if let Some(at) = units {
        s.unit_line = Some(at as usize);
        s.notes.push(format!("Row {at}, right under the names, was taken as units and not as data."));
    }
    s
}

/// In the note of [`table`] about hidden rows, which the command line says too.
pub(crate) const HIDDEN: &str = " hidden in Excel";

/// In the note of [`table`] about a column that is in % by its cells alone.
pub(crate) const IN_PERCENT: &str = ": the cells are percentages and the heading does not say so. The numbers here are in %, so 5% is 5.";

/// Takes a row of units right under the names off the rows, by the rule of the text reader, and writes the units into the headings as that
/// reader does. Gives the number of the row. The comparison of two lists keeps such a row: it is a row of both.
fn take_units(p: &Page, l: &mut List) -> Option<u32> {
    const UNDER: usize = 200;
    let head = p.rows.iter().find(|r| Some(r.at) == l.head)?;
    let at = p.rows.get(*l.rows.first()? as usize)?.at;
    if head.at.checked_add(1) != Some(at) {
        return None;
    }
    let cells = |r: &Row| l.cols.iter().map(|c| clean(&r.cell(*c).to_string()).to_string()).collect::<Vec<String>>();
    let names = cells(head);
    let under: Vec<Vec<String>> = l.rows.iter().skip(1).take(UNDER).map(|i| cells(&p.rows[*i as usize])).collect();
    let units = units_under(&cells(&p.rows[l.rows[0] as usize]), &names, &under)?;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (k, unit) in units.iter().enumerate() {
        // Two columns of one name are apart by their units. With the same unit the second gets a number, as `List::of` gives it.
        let own = match (folded(&head.cell(l.cols[k]).to_string(), false), unit.as_str()) {
            (own, "" | "-") if own.is_empty() => l.names[k].clone(),
            (own, "" | "-") => own,
            (own, unit) => format!("{own} ({unit})"),
        };
        let n = seen.entry(folded(&own, true)).or_default();
        *n += 1;
        l.names[k] = if *n > 1 { format!("{own} ({n})") } else { own };
    }
    l.rows.remove(0);
    Some(at)
}

/// [`table`] for a text file, with its rows that have separators and nothing else, as [`crate::rules::read_words`] keeps them: a row
/// under a serial may be a lost reading of that part. Below the last row they are no rows, and their lines are named.
fn table_of_text(mut p: Page) -> Sheet {
    let mut l = List::of(&p, None);
    let empty = std::mem::take(&mut p.empty);
    let (Some(top), Some(last)) = (l.head.or(p.rows.first().map(|r| r.at)), p.rows.last().map(|r| r.at)) else { return table_of(&p, &l) };
    for at in empty.iter().copied().filter(|at| (top..last).contains(at)) {
        l.rows.push(p.rows.len() as u32);
        p.rows.push(Row { at, hidden: false, cells: vec![], formulas: vec![] });
    }
    l.rows.sort_by_key(|i| p.rows[*i as usize].at);
    let mut s = table_of(&p, &l);
    s.empty_lines.extend(empty.iter().filter(|at| **at > last).map(|at| *at as usize).take(crate::workbook::ROWS));
    s
}

fn table_of(p: &Page, l: &List) -> Sheet {
    let rows = l.rows.len();
    let mut starts = vec![];
    // As the reader of measurements keeps them: the cells of a column of numbers that are no number (ERR), and how many decimals a
    // text was written with (1.10). Without the first a check of `one_of` or `unique` passed over them, and without the second the
    // serials 1.1 and 1.10 were one unit.
    let mut kept: Vec<(String, HashMap<usize, String>)> = vec![];
    let mut decimals: Vec<(String, Vec<u8>)> = vec![];
    let mut blanks = HashMap::new();
    let mut headed = HashMap::new();
    // Columns with cells such as 5% whose numbers may be a hundred times too small or too large, and what is said of the others.
    let (mut doubts, mut said): (HashMap<String, String>, Vec<String>) = (HashMap::new(), vec![]);
    // The headings as they stand in the file: a list calls one that stands there twice "x (2)". A file can have a heading "x (2)" of its own.
    let head = l.head.and_then(|h| p.rows.iter().find(|r| r.at == h));
    let mut times: HashMap<String, usize> = HashMap::new();
    let own: Vec<&str> = l.names.iter().zip(&l.cols).map(|(n, c)| {
        let real = head.is_some_and(|r| folded(&r.cell(*c).to_string(), false) == *n);
        let first = n.rsplit_once(" (").filter(|_| !real).filter(|(a, b)| b.strip_suffix(')').and_then(|b| b.parse().ok()).is_some_and(|k: usize| times.get(&folded(a, true)).is_some_and(|t| t + 1 == k))).map_or(n.as_str(), |x| x.0);
        *times.entry(folded(first, true)).or_default() += 1;
        first
    }).collect();
    let whole = crate::sheet::keep_whole(&own);
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut renamed: Vec<(String, String)> = vec![];
    let columns: Vec<Column> = (0..l.cols.len()).map(|c| {
        let cells = || (0..rows as u32).map(|r| l.cell(p, r, c));
        let style = if matches!(comma(cells()), (1.., 0, _)) { Comma::Decimals } else { Comma::Unknown };
        // A time of day is seconds here, and a plain number is not. Where both stand in a column, the fewer of them are no numbers of it:
        // 0.25 in a cell with the format h:mm was 21600 among volts.
        let count = |f: &dyn Fn(&Value) -> bool| cells().filter(|v| f(v)).count();
        let spans = count(&|v| matches!(v, Value::Span(_)));
        let timed = spans > count(&|v| matches!(v, Value::Number(_) | Value::Percent(_)));
        // A percentage as its cell shows it: 4.5 of 4.5%. A workbook holds 0.045 for it.
        let shown = |v: &Value| match v {
            Value::Percent(n) => Some(hundred(*n)),
            Value::Text(s) => s.trim().strip_suffix('%').and_then(|t| if let Read::One(n) = number(t.trim_end(), style) { Some(n) } else { None }),
            _ => None,
        };
        let bare = |v: &Value| match v { Value::Number(_) => true, Value::Text(s) => !s.trim().ends_with('%') && matches!(number(s.trim(), style), Read::One(_)), _ => false };
        let (percent, others) = (count(&|v| shown(v).is_some()), count(&bare));
        // The numbers of such a column are those that the cells show, in %, unless the heading has another unit or some cells are plain numbers.
        let given = unit_apart(own[c]).1;
        let in_percent = percent > 0 && others == 0 && !timed && (given.contains('%') || !unit_in_any_case(given));
        let value = |v: &Value| if in_percent { shown(v) } else { match v { Value::Percent(n) | Value::Number(n) => (!timed).then_some(*n), Value::Span(d) => timed.then_some(d * 86_400.), Value::Text(_) if timed => None, Value::Text(s) => if let Read::One(n) = number(s.trim(), style) { Some(n) } else { None }, _ => None } };
        // N/A and the like are blank cells, as in a text file.
        let blank = |v: &Value| match v { Value::Empty => true, Value::Text(s) => nothing(s.trim()), _ => false };
        let some = cells().filter(|v| !blank(v)).count();
        // Which blank cells are not empty.
        let marks = || cells().map(|v| if let Value::Text(s) = v { mark_or_none(s.trim()) } else { 0 }).collect::<Vec<u8>>();
        // What the cells say that did not become a number. A formula without its result is said for the whole sheet.
        let rest = |v: &[f64]| cells().zip(v).enumerate().filter(|(_, (c, x))| x.is_nan() && !blank(c) && !matches!(c, Value::Unsaved(_))).map(|(r, (c, _))| (r, c.to_string().trim().to_string())).collect::<HashMap<usize, String>>();
        let (mut name, mut unit) = (own[c].to_string(), String::new());
        if let Some(i) = name.rfind(['(', '[']).filter(|i| *i > 0 && !whole[c] && name.ends_with([')', ']'])) {
            unit = name[i + 1..name.len() - 1].trim().to_string();
            name = name[..i].trim().to_string();
        }
        // The later of two columns of one name is x 2, as the reader of measurements calls it. The number is no unit.
        let n = seen.entry(name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            let later = format!("{name} {n}");
            renamed.push((std::mem::replace(&mut name, later.clone()), later));
        }
        let in_seconds = |headed: &mut HashMap<String, String>, unit: &str| if whole[c] || !unit.is_empty() && unit != "s" { headed.insert(name.clone(), unit.to_string()); };
        let days: Vec<f64> = cells().map(|v| if let Value::Date(d) = v { d * 86_400. } else { f64::NAN }).collect();
        let dated = days.iter().filter(|d| !d.is_nan()).count();
        if dated > 0 && dated * 10 >= some * 9 {
            let from = days.iter().copied().find(|d| !d.is_nan()).unwrap_or(0.);
            // As the reader of measurements keeps it, so that a chart can name the dates: the seconds since 1970, which is day 25569.
            starts.push((name.clone(), from - 25_569. * 86_400.));
            kept.push((name.clone(), rest(&days)));
            keep_marks(&mut blanks, &name, marks());
            in_seconds(&mut headed, &unit);
            return Column { name, unit: "s".into(), cells: Cells::Numbers(days.into_iter().map(|d| d - from).collect()), odd: some - dated, dates: true };
        }
        let v: Vec<f64> = cells().map(|v| value(v).unwrap_or(f64::NAN)).collect();
        let good = v.iter().filter(|x| !x.is_nan()).count();
        if good * 10 >= some * 8 && good > 0 {
            kept.push((name.clone(), rest(&v)));
            keep_marks(&mut blanks, &name, marks());
            let sign = if style == Comma::Decimals { ',' } else { '.' };
            if cells().any(|v| matches!(v, Value::Text(s) if s.contains(sign) && s.trim().ends_with('0'))) {
                decimals.push((name.clone(), cells().map(|v| if let Value::Text(s) = v { places(s.trim(), sign) } else { NO_PLACES }).collect()));
            }
            if timed {
                in_seconds(&mut headed, &unit);
                unit = "s".into();
            }
            if in_percent && !given.contains('%') {
                headed.insert(name.clone(), std::mem::replace(&mut unit, "%".into()));
                said.push(format!("{name}{IN_PERCENT}"));
            } else if percent > 0 && !in_percent && !timed {
                let why = if others > 0 {
                    format!("{percent} of its numbers {} {PERCENTAGES} and {others} {} no %, so some may be a hundred times too small.", if percent == 1 { "is a percentage" } else { "are percentages" }, if others == 1 { "has" } else { "have" })
                } else {
                    format!("the cells are percentages {PERCENTAGES} and the heading gives the unit {given}, so it is not clear which unit the numbers have.")
                };
                said.push(format!("{name}: {why}"));
                doubts.insert(name.clone(), format!("{name}: {why}"));
            }
            return Column { name, unit, cells: Cells::Numbers(v), odd: some - good, dates: false };
        }
        let mut known: HashMap<String, u32> = HashMap::from([(String::new(), 0)]);
        let mut words = vec![String::new()];
        let rows = cells().map(|v| { let s = v.to_string(); *known.entry(s.clone()).or_insert_with(|| { words.push(s); words.len() as u32 - 1 }) }).collect();
        Column { name, unit, cells: Cells::Words { rows, words }, odd: 0, dates: false }
    }).collect();
    let mut notes = vec![];
    if let Some(h) = l.head.filter(|h| p.rows[0].at < *h) {
        notes.push(format!("Header row: {h}. The rows above it are not shown."));
    }
    if p.unsaved > 0 {
        notes.push(format!("{} formulas have no usable saved result in the file. Open it in Excel and save it.", p.unsaved));
    }
    let hidden: Vec<u32> = l.rows.iter().map(|r| &p.rows[*r as usize]).filter(|r| r.hidden).map(|r| r.at).collect();
    if !hidden.is_empty() {
        let first = joined(&hidden.iter().take(5).map(u32::to_string).collect::<Vec<_>>());
        let more = if hidden.len() > 5 { " and others" } else { "" };
        let (rows, they) = if hidden.len() == 1 { ("1 row is".to_string(), "It is") } else { (format!("{} rows are", hidden.len()), "They are") };
        notes.push(format!("{rows}{HIDDEN} (row {first}{more}). {they} counted here."));
    }
    notes.append(&mut said);
    // The reader of workbooks leaves out a row with nothing in it, also under a serial that is merged over it.
    let lines: Vec<u32> = (0..rows as u32).map(|r| l.at(p, r)).collect();
    // A file can give a row any number, up to 4 billion. No more lines are kept than a sheet of Excel has rows.
    let empty_lines = lines.windows(2).flat_map(|w| w[0].saturating_add(1)..w[1]).map(|n| n as usize).take(crate::workbook::ROWS).collect();
    // By the name, so only for a name that stands once.
    let once = |n: &str| columns.iter().filter(|c| c.name == n).count() == 1;
    let kept: HashMap<String, HashMap<usize, String>> = kept.into_iter().filter(|k| !k.1.is_empty() && once(&k.0)).collect();
    let places: HashMap<String, Vec<u8>> = decimals.into_iter().filter(|k| once(&k.0)).collect();
    let mut s = Sheet { columns, rows, notes, starts, kept, places, blanks, empty_lines, renamed, headed, doubts, ..Sheet::default() };
    s.note_versions();
    s
}

/// A table from a file that is not a workbook: the reader of measurements first, and where it finds no table of numbers,
/// the reader of lists, so that a table of words (serials and stations, a BOM saved as CSV) opens as its .xlsx does.
pub fn read_any(name: &str, bytes: &[u8]) -> Result<Sheet, String> {
    // The reader of lists would take the lines of a PDF for a list.
    if let Some(why) = crate::sheet::no_table(bytes) {
        return Err(why.into());
    }
    Sheet::read(bytes).or_else(|e| {
        let book = Book::read(name, bytes).map_err(|_| e.clone())?;
        match book.pages.into_iter().next().map(table_of_text) {
            Some(mut s) if s.rows > 0 && !s.columns.is_empty() => {
                // Said at the top of the table too: not every page judges, and each shows what was read.
                if !book.damage.is_empty() {
                    s.notes.push(format!("The file may not be whole. {}", book.damage.join(" ")));
                }
                Ok(Sheet { damage: book.damage, ..s })
            }
            _ => Err(e),
        }
    })
}

#[cfg(test)]
mod read_any_tests {
    use super::*;

    /// Gate blocker 5. Fewer than half of the cells of each row are numbers: "no table with numbers was found", while the
    /// same sheet as .xlsx opened.
    #[test]
    fn a_table_that_is_mostly_words_opens() {
        let csv = b"serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\nA102,S1,ann,pass,3.5\n";
        assert!(Sheet::read(csv).is_err(), "the reader of measurements wants numbers");
        let s = read_any("parts.csv", csv).unwrap();
        assert_eq!((s.rows, s.columns.len()), (3, 5));
        assert_eq!(s.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["serial", "station", "operator", "result", "value"]);
        assert_eq!(s.columns[4].numbers().unwrap(), [1.5, 2.5, 3.5]);
        assert_eq!(s.columns[3].text(1), "fail");
        // A table of numbers is read as before, and what is no table stays refused.
        assert_eq!(read_any("a.csv", b"t,v\n1,2\n3,4\n").unwrap(), Sheet::read(b"t,v\n1,2\n3,4\n").unwrap());
        assert!(read_any("e.csv", b"").is_err());
    }
}
