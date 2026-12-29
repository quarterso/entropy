//! A column of numbers whose unit stands beside it, row by row: 34 rows in uA and 14 in mA. A limit says nothing about such numbers
//! before they are in one unit: 3.1 (mA) is under a limit of 2000 (uA), and it is 3100 uA.

use serde::{Deserialize, Serialize};

use crate::reshape::{unit_as_written, unit_word};
use crate::sheet::{Cells, Column, Sheet, nothing, unit_apart};

/// "Iq_unit", "Iq unit" and "IqUnit" are one name.
pub(crate) fn plain(name: &str) -> String {
    unit_apart(name).0.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a heading can be one of a column of units. A table without one is not asked column by column. By the same form of the name
/// as everything else here, in which "U.O.M." and "U O M" are uom.
pub(crate) fn may_give_units(heading: &str) -> bool {
    let name = plain(heading);
    name.contains("unit") || name.contains("uom")
}

/// A column of units with no name of a different column in it. "uom" is "unit of measure", which is also written out: "Unit of
/// Measure" and "unit_of_measurement" come here without their spaces.
fn general(name: &str) -> bool {
    matches!(name, "unit" | "units" | "uom" | "unitofmeasure" | "unitsofmeasure" | "unitofmeasurement" | "unitsofmeasurement")
}

/// Names of units that are written out, and may have a prefix that is written out: milliamperes.
const WRITTEN_OUT: &[(&str, &str)] = &[
    ("volt", "V"), ("amp", "A"), ("ampere", "A"), ("ohm", "ohm"), ("watt", "W"), ("hertz", "Hz"), ("second", "s"), ("meter", "m"), ("metre", "m"), ("gram", "g"), ("newton", "N"), ("pascal", "Pa"), ("joule", "J"), ("liter", "L"), ("litre", "L"),
    ("farad", "F"), ("henry", "H"), ("henries", "H"), ("siemens", "S"), ("tesla", "T"), ("bar", "bar"), ("radian", "rad"),
];
const PREFIXES: &[(&str, &str)] = &[("", ""), ("pico", "p"), ("nano", "n"), ("micro", "u"), ("milli", "m"), ("centi", "c"), ("deci", "d"), ("kilo", "k"), ("meg", "M"), ("mega", "M"), ("giga", "G")];
/// Other ways to write a unit, which take no prefix.
const OTHER_WAYS: &[(&str, &str)] = &[
    ("sec", "s"), ("msec", "ms"), ("usec", "us"), ("minute", "min"), ("mins", "min"), ("hour", "h"), ("hr", "h"), ("day", "d"), ("inch", "in"), ("inches", "in"), ("foot", "ft"), ("feet", "ft"), ("lbs", "lb"), ("percent", "%"), ("pct", "%"), ("kelvin", "K"),
    ("deg c", "degC"), ("degrees c", "degC"), ("celsius", "degC"), ("degrees celsius", "degC"), ("deg f", "degF"), ("degrees f", "degF"), ("fahrenheit", "degF"), ("degrees fahrenheit", "degF"),
];

/// The unit of a heading that is written out, such as "volts" and "Vdc". These are the same as V in the rows. None for a word that is no unit here.
fn written_out(heading: &str) -> Option<(String, [i8; 6])> {
    named(heading).or_else(|| measured(heading).map(|m| m.0))
}

/// The unit that a row gives, also when it is written out: "milliamps" is mA. How it was measured is a part of it here, because 1 V rms
/// and 1 V peak to peak are not the same. "ADC" is a converter, and its counts are no amperes.
pub(crate) fn in_row(word: &str) -> Option<(String, [i8; 6])> {
    let how = || measured(word).filter(|_| word.trim() != "ADC").map(|(unit, how)| (format!("{}{HOW}{how}", unit.0), unit.1));
    unit_word(word).or_else(|| named(word)).or_else(how)
}

/// Whether [`in_row`] takes a word with the case that it has. nA is a unit then and NA is none. Only a word that is written out (Volt, SECOND)
/// and how it was measured (VDC) may be in any case.
pub(crate) fn in_row_as_written(word: &str) -> bool {
    let unit = |w: &str| unit_as_written(w).is_some() || named(w).is_some();
    unit(word) || word.trim() != "ADC" && measured(word).is_some() && way(word).is_some_and(|(rest, _)| unit(rest))
}

/// Stands in what [`in_row`] gives between a unit and how it was measured.
const HOW: char = '\n';

/// Whether a unit of a row is the one of the heading, which says nothing of how it was measured.
fn fits(row: &str, heading: &str) -> bool {
    row.split(HOW).next() == Some(heading)
}

/// A unit by its name: volts, milliamperes.
pub(crate) fn named(word: &str) -> Option<(String, [i8; 6])> {
    let low = word.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_lowercase();
    let one = low.strip_suffix('s').unwrap_or(&low);
    if let Some(x) = OTHER_WAYS.iter().find(|x| x.0 == low || x.0 == one) {
        return unit_word(x.1);
    }
    for (name, unit) in WRITTEN_OUT {
        let before = one.strip_suffix(*name).or_else(|| low.strip_suffix(*name));
        if let Some(p) = before.and_then(|b| PREFIXES.iter().find(|p| p.0 == b)) {
            return unit_word(&format!("{}{unit}", p.1));
        }
    }
    None
}

/// Volts and amperes with how they were measured behind them: "Vdc", "mV pk-pk".
fn measured(word: &str) -> Option<((String, [i8; 6]), &'static str)> {
    let (rest, how) = way(word)?;
    let unit = unit_word(rest).or_else(|| named(rest))?;
    ["V", "A"].iter().any(|v| unit_word(v).is_some_and(|v| v.1 == unit.1)).then_some((unit, how))
}

/// A word that ends in how something was measured: what stands before that, and how.
fn way(word: &str) -> Option<(&str, &'static str)> {
    const WAYS: [(&str, &str); 8] = [("pk-pk", "pp"), ("p-p", "pp"), ("peak", "pk"), ("dc", "dc"), ("ac", "ac"), ("rms", "rms"), ("pp", "pp"), ("pk", "pk")];
    let t = word.trim();
    WAYS.iter().find_map(|(end, how)| {
        let n = t.len().checked_sub(end.len())?;
        t.get(n..)?.eq_ignore_ascii_case(end).then(|| (t[..n].trim_end(), *how))
    })
}

/// Boards and sites are called A, B and C in a column named "unit" too, and A alone would be ampere. Also for several of them as
/// [`given_by`] writes them: "A, B".
fn letters(word: &str) -> bool {
    word.split(", ").all(|w| w.len() == 1 && w.bytes().all(|b| b.is_ascii_uppercase()))
}

/// What stands in brackets behind a name and says how or where a value was taken, and nothing of its unit: Iq (max), V (DC peak),
/// V (CH1), reference (certified). Every word in the brackets has to be one of these.
fn no_unit(word: &str) -> bool {
    let low = word.trim().to_lowercase();
    let one = |w: &str| matches!(w.trim_end_matches('.'),
        "min" | "max" | "typ" | "typical" | "nom" | "nominal" | "avg" | "average" | "mean" | "median" | "raw" | "measured" | "calc" | "calculated" | "rms"
        | "dc" | "ac" | "peak" | "pk" | "pp" | "p-p" | "peak to peak" | "peak-to-peak" | "set" | "setpoint" | "set point" | "actual" | "target" | "reading" | "value" | "input" | "output" | "filtered"
        | "certified" | "master" | "true" | "known" | "reference" | "ref" | "elapsed") || channel(w);
    nothing(word) || one(&low) || low.split([' ', '-', '_']).filter(|w| !w.is_empty()).all(one)
}

/// The name of a channel, in small letters: ch1, ch 2, channel a.
fn channel(low: &str) -> bool {
    ["channel", "chan", "ch"].iter().find_map(|c| low.strip_prefix(c)).is_some_and(|n| {
        let n = n.trim_start_matches([' ', '-', '_']);
        !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) || matches!(n, "a" | "b" | "c" | "d")
    })
}

/// A number of things. It has no unit that a column of units could give.
fn counted(word: &str) -> bool {
    matches!(word.to_lowercase().trim_end_matches('.'), "#" | "n" | "no" | "count" | "counts" | "cts" | "cycle" | "cycles" | "pcs" | "pieces" | "parts" | "hits" | "runs" | "shots")
}

fn is_unit_of(heading: &str, of: &str) -> bool {
    let (name, of) = (plain(heading), plain(of));
    !general(&name) && [name.strip_prefix(of.as_str()), name.strip_suffix(of.as_str())].into_iter().flatten().any(general)
}

/// The words of a column of units beside the values of `c`, in the order of the file, and beside how many values each one is.
fn words_beside<'a>(units: &'a Column, c: &Column) -> Option<Vec<(&'a str, usize)>> {
    let v = c.numbers()?;
    words_where(units, |row| v.get(row).is_some_and(|x| x.is_finite()))
}

/// The words of a column of units in the rows that count, in the order of the file, and in how many of these rows each one is.
fn words_where(units: &Column, counts: impl Fn(usize) -> bool) -> Option<Vec<(&str, usize)>> {
    let Cells::Words { rows: at, words } = &units.cells else { return None };
    let (mut count, mut order) = (vec![0usize; words.len()], vec![]);
    for (_, w) in at.iter().enumerate().filter(|x| counts(x.0)) {
        let w = *w as usize;
        let n = count.get_mut(w)?;
        if *n == 0 {
            order.push(w);
        }
        *n += 1;
    }
    Some(order.into_iter().map(|w| (words[w].trim(), count[w])).collect())
}

/// "uA in 34 rows, "mAmp" (not recognized) in 2 rows and no known unit in 1 row", for the words of a column of units, whether each one is
/// recognized, and in how many rows it is. None without a word.
fn in_rows(all: &[(&str, bool, usize)]) -> Option<String> {
    let rows = |n: usize| if n == 1 { "1 row".to_string() } else { format!("{n} rows") };
    let mut said: Vec<String> = all.iter().filter(|x| x.1).map(|x| format!("{} in {}", x.0, rows(x.2))).collect();
    let odd: Vec<(&str, usize)> = all.iter().filter(|x| !x.1 && !nothing(x.0)).map(|x| (x.0, x.2)).collect();
    said.extend(odd.iter().take(3).map(|x| format!("\"{}\" (not recognized) in {}", x.0, rows(x.1))));
    let rest = all.iter().filter(|x| !x.1 && nothing(x.0)).map(|x| x.2).sum::<usize>() + odd.iter().skip(3).map(|x| x.1).sum::<usize>();
    if rest > 0 {
        said.push(format!("no known unit in {}", rows(rest)));
    }
    let last = said.pop()?;
    Some(if said.is_empty() { last } else { format!("{} and {last}", said.join(", ")) })
}

/// What stands in the brackets of a heading. `Column::unit` alone is empty for a column that keeps its whole heading, "length (in)" beside
/// "length (mm)", so whoever compares two units asks here.
pub(crate) fn in_brackets(c: &Column) -> &str {
    if c.unit.is_empty() { unit_apart(&c.name).1 } else { c.unit.as_str() }
}

/// "uA in 34 rows and mA in 14 rows", when a column of units gives `c` more than one unit, or a different one than its heading. `words`
/// are the words of that column beside the values of `c`, and beside how many values each one is. `own`
/// is a column that has the name of `c` in its name. The second is what the heading gives when that is not recognized and the rows
/// have a unit that is: whether the two are one unit is not known.
fn told<W: AsRef<str>>(words: &[(W, usize)], c: &Column, own: bool) -> Option<(String, Option<String>)> {
    let all: Vec<(&str, Option<(String, [i8; 6])>, usize)> = words.iter().map(|(word, n)| {
        let word: &str = word.as_ref();
        (word, if nothing(word) { None } else { in_row(word) }, *n)
    }).collect();
    let known: Vec<&(String, [i8; 6])> = all.iter().filter_map(|x| x.1.as_ref()).collect();
    let odd: Vec<(&str, usize)> = all.iter().filter(|x| x.1.is_none() && !nothing(x.0)).map(|x| (x.0, x.2)).collect();
    // A column named "unit" is not about dates, nor about a column whose heading gives a unit of a different kind: time (s) beside
    // uA and mA.
    let written = in_brackets(c);
    // "min" is minutes first. Beside rows in a unit, also a unit that is written out counts.
    let heading = unit_word(written).or_else(|| if known.is_empty() { None } else { written_out(written) });
    if !own && (c.dates || heading.as_ref().is_some_and(|h| known.iter().all(|k| k.1 != h.1))) {
        return None;
    }
    let names = !own && all.iter().all(|x| nothing(x.0) || letters(x.0));
    // With a B among them, A and C are no ampere and no degree. F, H, S and T can be units that are not recognized alone.
    let boards = names && odd.iter().any(|x| !matches!(x.0, "F" | "H" | "S" | "T"));
    let against = heading.as_ref().is_some_and(|h| own && !odd.is_empty() || known.iter().any(|k| !fits(&k.0, &h.0) && (own || k.1 == h.1 && !boards)));
    // A word that is not recognized beside one that is: 3.1 "mAmp" is not 3.1 uA.
    let unclear = if own { odd.len() + known.len().min(1) > 1 } else { !known.is_empty() && !odd.is_empty() && !names };
    // A heading that is not recognized, over rows that give a unit: 3.1 mA is not held against a limit in "microA".
    let several = names && all.iter().filter(|x| !nothing(x.0)).count() > 1;
    // "ac" is alternating current, and beside an area it is the acre.
    let acre = written.eq_ignore_ascii_case("ac") && unit_word("m2").is_some_and(|a| known.iter().any(|k| k.1 == a.1));
    let strange = heading.is_none() && !known.is_empty() && !several && (acre || !no_unit(written)) && (own || !counted(written));
    if !against && !unclear && !strange && (boards || known.iter().all(|k| k.0 == known[0].0)) {
        return None;
    }
    let said = in_rows(&all.iter().map(|x| (x.0, x.1.is_some(), x.2)).collect::<Vec<_>>())?;
    Some(match (against, strange) {
        (true, _) => (format!("{said}, and the heading gives {written}"), None),
        (_, true) => (format!("{said}, and the heading gives {written}, which is not recognized"), Some(written.to_string())),
        _ => (said, None),
    })
}

/// Whether a column is in the unit that the checks ask for, by its heading and by the columns of units beside it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stated {
    /// The heading gives it, or every row that has a value does.
    Yes,
    /// The file gives another unit, or none.
    No(String),
    /// Some rows give it and others do not, or a unit is not recognized.
    Open(String),
}

/// What one column of units says of the unit `asked` for `c`, with its words. The last is whether it can be about `c`: rows in a unit of
/// another kind are about another column, unless the column of units has the name of `c` in its own. None when it gives no unit at all.
fn stated_by(units: &Column, c: &Column, asked: &str, own: bool) -> Option<(Stated, String, bool)> {
    let has = |row: usize| match &c.cells {
        Cells::Numbers(v) => v.get(row).is_some_and(|x| x.is_finite()),
        Cells::Words { rows, words } => rows.get(row).and_then(|w| words.get(*w as usize)).is_some_and(|w| !nothing(w)),
    };
    // Beside a column that is blank in every row each row counts: the unit is given there all the same.
    let mut all = words_where(units, has)?;
    if all.is_empty() {
        all = words_where(units, |_| true)?;
    }
    let want = in_row(asked);
    let known: Vec<Option<(String, [i8; 6])>> = all.iter().map(|x| if nothing(x.0) { None } else { in_row(x.0) }).collect();
    let (mut same, mut other, mut unclear, mut blank) = (0usize, 0usize, 0usize, 0usize);
    for ((word, n), k) in all.iter().zip(&known) {
        *match (k, &want) {
            _ if nothing(word) => &mut blank,
            _ if *word == asked.trim() => &mut same,
            (Some(k), Some(a)) if k.0 == a.0 || fits(&k.0, &a.0) => &mut same,
            // V where V rms is asked for.
            (Some(k), Some(a)) if fits(&a.0, &k.0) => &mut unclear,
            (Some(_), _) => &mut other,
            (None, _) => &mut unclear,
        } += *n;
    }
    // The names of boards and parts, as in `told`.
    let boards = !own && all.iter().all(|x| nothing(x.0) || letters(x.0)) && all.iter().zip(&known).any(|(x, k)| k.is_none() && !nothing(x.0) && !matches!(x.0, "F" | "H" | "S" | "T"));
    if boards || same + other + unclear == 0 || !own && same == 0 && known.iter().all(Option::is_none) {
        return None;
    }
    let of_kind = same > 0 || want.as_ref().is_some_and(|a| known.iter().flatten().any(|k| k.1 == a.1));
    let said = in_rows(&all.iter().zip(&known).map(|(x, k)| (x.0, k.is_some() || x.0 == asked.trim(), x.1)).collect::<Vec<_>>())?;
    let said = format!("The column {} gives {said}.", units.name);
    let stated = if same > 0 && other + unclear + blank == 0 {
        Stated::Yes
    } else if same == 0 && other > 0 && (unclear == 0 || !of_kind) {
        Stated::No(said.clone())
    } else {
        Stated::Open(format!("{said} {}", if other > 0 { "Convert the rows to one unit first.".to_string() } else { format!("Write {asked} in every row that is in {asked}.") }))
    };
    Some((stated, said, own || of_kind))
}

/// The unit of a column as one file gives it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Given {
    word: String,
    /// As in [`unit_word`], or [`in_row`] for the word of a row. None for a word that is not recognized.
    known: Option<(String, [i8; 6])>,
    /// By a column of units that has the name of the values in its name, so the word is a unit whatever it is.
    own: bool,
}

impl Given {
    /// What the heading gives, if that is a unit.
    pub(crate) fn heading(word: &str) -> Option<Given> {
        let known = unit_word(word).or_else(|| written_out(word));
        (known.is_some() || !no_unit(word) && !counted(word)).then(|| Given { word: word.trim().into(), known, own: false })
    }

    fn same(&self, other: &Given) -> bool {
        match (&self.known, &other.known) {
            (Some(a), Some(b)) => a.0 == b.0,
            (None, None) => self.word == other.word,
            _ => false,
        }
    }
}

/// What a column of units gives for the rows of a column: one word for each column of units that can be about it. It is kept with
/// limits that are saved, because the heading alone says nothing of it: 900 under "Iq" is one number in uA and another one in mA.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowUnits {
    pub words: Vec<String>,
    /// By a column that has the name of the values in its name, so each word is a unit whatever it is.
    pub own: bool,
}

impl RowUnits {
    pub(crate) fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether a word here is surely a unit. "SN7" in a column that is only called unit is the name of a part.
    fn sure(&self) -> bool {
        !self.words.is_empty() && (self.own || self.words.iter().any(|w| in_row(w).is_some()))
    }

    fn said(&self) -> String {
        self.words.join(" or ")
    }

    /// As [`Sheet::units_given`] gives it: the units of the rows, or else the one of the heading.
    fn given(&self, heading: &Option<Given>) -> Vec<Given> {
        if self.words.is_empty() {
            return heading.iter().cloned().collect();
        }
        self.words.iter().map(|w| Given { word: w.clone(), known: in_row(w), own: self.own }).collect()
    }

    /// Why the numbers of `column` are not held against limits that were saved from numbers with the units `saved`. Both have the same
    /// heading. `saved` is None for limits that were saved before the unit of the rows was kept.
    pub(crate) fn apart_from(&self, saved: Option<&RowUnits>, column: &str, unit: &str) -> Option<String> {
        let written = written(column, unit);
        let heading = Given::heading(written);
        let Some(saved) = saved else {
            return (self.sure() && !tells(&heading)).then(|| format!("the rows of {column} are in {} by a column of units, and the saved limits are from before the unit of the rows was kept with them, so whether they are in the same unit is not known. Save the limits again", self.said()));
        };
        let (before, now) = (saved.given(&heading), self.given(&heading));
        if let Some(said) = between(&[("the saved limits", before.as_slice()), (column, now.as_slice())]) {
            return Some(format!("the saved limits and {column} are not in one unit: {said}. Convert them to one unit first"));
        }
        // Both headings say "counts", or both give the same unit: a column of units that says it once more changes nothing.
        if heading.is_some() || counted(written) || saved.words.is_empty() == self.words.is_empty() {
            return None;
        }
        if saved.sure() {
            return Some(format!("the saved limits are in {} by a column of units, and nothing gives the unit of {column} here, so they are not compared", saved.said()));
        }
        self.sure().then(|| format!("the rows of {column} are in {} by a column of units, and the saved limits have no unit, so they are not compared", self.said()))
    }
}

/// What stands in the brackets of the heading, as [`in_brackets`] takes it from a column.
fn written<'a>(column: &'a str, unit: &'a str) -> &'a str {
    if unit.is_empty() { unit_apart(column).1 } else { unit }
}

/// Whether a heading gives a unit that is known. Rows in another one are held back in their own file (see [`Sheet::mixed_units`]).
fn tells(heading: &Option<Given>) -> bool {
    heading.as_ref().is_some_and(|h| h.known.is_some())
}

/// What cannot be compared with limits that were saved before the unit of the rows was kept. None when the heading gives the unit.
pub(crate) fn not_kept(column: &str, unit: &str) -> Option<String> {
    (!tells(&Given::heading(written(column, unit)))).then(|| format!("The saved limits are from before the unit of the rows was kept with them. If a column of units stood beside {column} there, its unit was not compared. Save the limits again to have it compared."))
}

/// Whether these are different units, by the rules of [`told`] for the rows of one file: two that are not recognized are names where
/// the column of units is only called unit, and so are A and B.
fn apart(all: &[&Given]) -> bool {
    let (known, odd): (Vec<&Given>, Vec<&Given>) = all.iter().copied().partition(|g| g.known.is_some());
    let differ = |v: &[&Given]| v.iter().any(|g| !g.same(v[0]));
    let names = all.iter().all(|g| !g.own && letters(&g.word));
    differ(&known) || !known.is_empty() && !odd.is_empty() && !names || all.iter().any(|g| g.own) && differ(&odd)
}

/// What a column of units gives for the rows of `c`, as one word, and how many words it has there: the first one that is a unit, or else
/// the first one. Several letters in a column that is only called unit are the names of boards, and all of them are kept as one name.
fn given_by(units: &Column, c: &Column, own: bool) -> Option<(Given, usize)> {
    let words: Vec<&str> = words_beside(units, c)?.into_iter().map(|w| w.0).filter(|w| !nothing(w)).collect();
    let first = *words.first()?;
    if !own && words.iter().all(|w| letters(w)) && words.iter().any(|w| *w != first) {
        return Some((Given { word: words.join(", "), known: None, own }, words.len()));
    }
    let word = words.iter().copied().find(|w| in_row(w).is_some()).unwrap_or(first);
    Some((Given { word: word.into(), known: in_row(word), own }, words.len()))
}

/// "uA in run1.csv and run3.csv, and mA in run2.csv", when files that are held against one limit give a column different units. For
/// each file its name and what [`Sheet::units_given`] says.
pub(crate) fn between(files: &[(&str, &[Given])]) -> Option<String> {
    let most = files.iter().map(|f| f.1.len()).max()?;
    let all = (0..most).map(|i| files.iter().filter_map(|f| Some((f.0, f.1.get(i)?))).collect::<Vec<(&str, &Given)>>()).find(|all| apart(&all.iter().map(|g| g.1).collect::<Vec<_>>()))?;
    let mut kinds: Vec<(&Given, Vec<&str>)> = vec![];
    for (file, g) in all {
        match kinds.iter_mut().find(|k| k.0.same(g)) {
            Some(k) => k.1.push(file),
            None => kinds.push((g, vec![file])),
        }
    }
    let said: Vec<String> = kinds.iter().map(|(g, files)| {
        let more = files.len().saturating_sub(3);
        format!("{}{} in {}{}", g.word, if g.known.is_some() { "" } else { " (not recognized)" }, files[..files.len() - more].join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })
    }).collect();
    let (last, before) = said.split_last()?;
    Some(format!("{}, and {last}", before.join(", ")))
}

/// "s in a.csv, and ms in b.csv", when the headings of two columns give different units, or one gives a unit and the other a word that is not
/// recognized: "ticks" can be any time. For each its file and its heading. A heading without a unit says nothing, and neither do two that are
/// not recognized: they may be names.
pub(crate) fn headings_apart(a: (&str, &str), b: (&str, &str)) -> Option<String> {
    let (x, y) = (unit_apart(a.1).1, unit_apart(b.1).1);
    // Some programs write (S) for seconds.
    if x.eq_ignore_ascii_case(y) {
        return None;
    }
    let (g, h) = (Given::heading(x), Given::heading(y));
    if tells(&g) && counted(y) || tells(&h) && counted(x) {
        return Some(format!("{x} in {}, and {y} in {}", a.0, b.0));
    }
    between(&[(a.0, g.as_slice()), (b.0, h.as_slice())])
}

impl Sheet {
    /// The name of a column as the file has it.
    fn heading_of(&self, c: &Column) -> String {
        self.renamed.iter().find(|r| r.1 == c.name).map_or(c.name.clone(), |r| r.0.clone())
    }

    /// The columns of units that can be about `c`, and whether they have its name in theirs. The others are each one that is called unit.
    fn units_beside(&self, c: &Column) -> (Vec<&Column>, bool) {
        // The reader calls the second column "unit" of a file "unit 2".
        let heading = |u: &Column| self.heading_of(u);
        let beside: Vec<&Column> = self.columns.iter().filter(|u| u.name != c.name).collect();
        let own: Vec<&Column> = beside.iter().copied().filter(|u| !plain(&c.name).is_empty() && is_unit_of(&heading(u), &c.name)).collect();
        let is_own = !own.is_empty();
        (if is_own { own } else { beside.iter().copied().filter(|u| general(&plain(&heading(u)))).collect() }, is_own)
    }

    /// Whether a column is in the unit `asked`. A heading that gives a unit says it, as long as the rows do not say another one. Without
    /// one the columns of units beside it do, see [`Sheet::mixed_units`] for which these are.
    pub(crate) fn stated_unit(&self, c: &Column, asked: &str) -> Stated {
        let heading = in_brackets(c);
        if !heading.is_empty() {
            return if heading != asked { Stated::No(format!("The unit is {heading}.")) } else { self.mixed_units(c).map_or(Stated::Yes, |why| Stated::Open(format!("{why}."))) };
        }
        let (list, own) = self.units_beside(c);
        let mut given: Vec<(Stated, String, bool)> = list.into_iter().filter_map(|u| stated_by(u, c, asked, own)).collect();
        if given.iter().any(|g| g.2) {
            given.retain(|g| g.2);
        }
        match given.as_slice() {
            [] => Stated::No("The file gives no unit.".into()),
            [one] => one.0.clone(),
            all if all.iter().all(|g| g.0 == Stated::Yes) => Stated::Yes,
            all => {
                let said = all.iter().map(|g| g.1.as_str()).collect::<Vec<_>>().join(" ");
                if all.iter().all(|g| matches!(g.0, Stated::No(_))) { Stated::No(said) } else { Stated::Open(format!("{said} Write the unit of {0} in its heading, such as {0} ({asked}).", c.name)) }
            }
        }
    }

    /// The unit that this file gives a column, to hold it against the same column of another file with [`between`]: one for each column
    /// of units that can be about it, or else the one of its heading. Nothing where [`Sheet::mixed_units`] says that it has several.
    pub(crate) fn units_given(&self, c: &Column) -> Vec<Given> {
        if self.mixed_units(c).is_some() {
            return vec![];
        }
        let rows = self.rows_given(c);
        if rows.is_empty() { Given::heading(in_brackets(c)).into_iter().collect() } else { rows }
    }

    /// "uA in A1, and mA in B1", when columns that are read as one measurement have different units by their columns of units.
    pub(crate) fn columns_apart(&self, at: &[usize]) -> Option<String> {
        let given: Vec<(&str, Vec<Given>)> = at.iter().filter_map(|k| self.columns.get(*k)).map(|c| (c.name.as_str(), self.units_given(c))).collect();
        let all: Vec<(&str, &[Given])> = given.iter().map(|g| (g.0, g.1.as_slice())).collect();
        between(&all).or_else(|| self.next_apart(at))
    }

    /// [`Sheet::columns_apart`] for before, unit, after, unit: each of the two columns called unit can be about each value by its name,
    /// and the place says which one is. A heading that gives a unit says it itself.
    fn next_apart(&self, at: &[usize]) -> Option<String> {
        let said = |c: &Column| tells(&Given::heading(in_brackets(c))) || self.units_beside(c).1 || self.mixed_units(c).is_some();
        if at.iter().any(|k| self.columns.get(*k).is_none_or(said)) {
            return None;
        }
        let given: Vec<(&str, Vec<Given>)> = at.iter().zip(self.next_to(at)?).filter_map(|(k, u)| {
            let c = &self.columns[*k];
            Some((c.name.as_str(), vec![given_by(&self.columns[u], c, false)?.0]))
        }).collect();
        let all: Vec<(&str, &[Given])> = given.iter().map(|g| (g.0, g.1.as_slice())).collect();
        between(&all)
    }

    /// For each of these columns the one called unit that is next to it: right behind each of them, or right before each of them, or else
    /// the nearest one, behind it first.
    fn next_to(&self, at: &[usize]) -> Option<Vec<usize>> {
        let units: Vec<usize> = (0..self.columns.len()).filter(|i| {
            let u = &self.columns[*i];
            matches!(u.cells, Cells::Words { .. }) && general(&plain(&self.heading_of(u)))
        }).collect();
        let each = |next: &dyn Fn(usize) -> Option<usize>| at.iter().map(|k| next(*k)).collect::<Option<Vec<usize>>>();
        let behind = |k: usize| units.iter().copied().find(|u| *u > k);
        let before = |k: usize| units.iter().rev().copied().find(|u| *u < k);
        each(&|k: usize| behind(k).filter(|u| *u == k + 1))
            .or_else(|| each(&|k: usize| before(k).filter(|u| *u + 1 == k)))
            .or_else(|| each(&behind))
            .or_else(|| each(&|k: usize| behind(k).or_else(|| before(k))))
    }

    /// What [`Sheet::units_given`] says without the heading, to keep it with limits that are saved.
    pub(crate) fn row_units(&self, c: &Column) -> RowUnits {
        let rows = if self.mixed_units(c).is_some() { vec![] } else { self.rows_given(c) };
        let own = rows.iter().any(|g| g.own);
        // A column that is only called unit is not about a number of things.
        if !own && counted(in_brackets(c)) {
            return RowUnits::default();
        }
        RowUnits { own, words: rows.into_iter().map(|g| g.word).collect() }
    }

    fn rows_given(&self, c: &Column) -> Vec<Given> {
        let heading = Given::heading(in_brackets(c));
        let kind = heading.as_ref().and_then(|h| h.known.as_ref()).map(|k| k.1);
        let (list, own) = self.units_beside(c);
        list.into_iter().filter_map(|u| {
            let (g, words) = given_by(u, c, own)?;
            // Several words that are no units are the names of the parts, and rows in a unit of another kind are about another column.
            // V rms under a heading in V says nothing more than the heading.
            let about = own || match (&g.known, kind) {
                (Some(k), Some(h)) => k.1 == h && !k.0.contains(HOW),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => words == 1 || letters(&g.word),
            };
            about.then_some(g)
        }).collect()
    }

    /// Why no limit can be judged on a column: a column of units beside it gives two or more units for its rows, or a different one
    /// than the heading, or one beside a heading that is not recognized. That is a column with its name and "unit", such as Iq_unit, or
    /// else each one that is called unit, units, uom, unit of measure or unit of measurement.
    pub fn mixed_units(&self, c: &Column) -> Option<String> {
        self.mixed_by(c, |u| words_beside(u, c))
    }

    /// [`Sheet::mixed_units`] for a table whose cells are somewhere else, such as in a large Parquet file: of the sheet only the names of
    /// the columns count, and `beside` says for a column of units what [`words_beside`] does.
    pub(crate) fn mixed_by<'a, W: AsRef<str>>(&'a self, c: &Column, mut beside: impl FnMut(&'a Column) -> Option<Vec<(W, usize)>>) -> Option<String> {
        let (list, is_own) = self.units_beside(c);
        list.into_iter().find_map(|u| {
            let (said, strange) = told(&beside(u)?, c, is_own)?;
            let bare = c.unit.is_empty() && unit_apart(&c.name).1.is_empty();
            let out = if is_own || !bare { String::new() } else { format!(" If {} is not about {1}, write the unit of {1} in its heading, such as {1} (s).", u.name, c.name) };
            let out = out + &strange.map_or(String::new(), |w| format!(" If {w} is no unit, take it out of the brackets."));
            Some(format!("{} is not in one unit: the column {} gives {said}. A limit cannot be compared with these numbers. Convert them to one unit first.{out}", c.name, u.name).trim_end_matches('.').to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(t: &str) -> Sheet {
        Sheet::read(t.as_bytes()).unwrap()
    }

    fn said(t: &str, column: &str) -> Option<String> {
        let s = sheet(t);
        s.mixed_units(s.columns.iter().find(|c| c.name == column).unwrap())
    }

    #[test]
    fn two_units_beside_one_column_are_counted() {
        let t = "id,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n4,700,µA\n5,800,\n";
        let w = said(t, "Iq").unwrap();
        assert!(w.contains("Iq is not in one unit: the column Iq_unit gives uA in 2 rows, mA in 1 row, µA in 1 row and no known unit in 1 row."), "{w}");
        // The number of the board has no unit, and the column is not about it.
        assert_eq!(said(t, "id"), None);
        for head in ["unit", "Units", "Iq unit", "IqUnit", "iq_units"] {
            assert!(said(&t.replace("Iq_unit", head), "Iq").is_some(), "{head}");
        }
        // A blank value was held against nothing, so its unit is not counted.
        assert_eq!(said("id,Iq,unit\n1,900,uA\n2,,mA\n3,850,uA\n", "Iq"), None);
    }

    #[test]
    fn one_unit_is_not_mixed() {
        for t in ["id,Iq,unit\n1,900,uA\n2,850,uA\n", "id,Iq,unit\n1,900,uA\n2,850,µA\n", "id,Iq,unit\n1,900,A\n2,850,B\n", "id,Iq,unit\n1,900,SN1\n2,850,SN2\n", "id,Iq,unit\n1,900,A1\n2,850,A2\n", "id,Iq,maker\n1,900,uA\n2,850,mA\n"] {
            assert_eq!(said(t, "Iq"), None, "{t}");
        }
        // The temperatures of K and °C are 273.15 apart, and a torque is written with a space.
        assert!(said("id,T,unit\n1,20,°C\n2,293,K\n", "T").is_some());
        assert!(said("id,torque,unit\n1,24.8,N m\n2,25.3,lbf ft\n", "torque").is_some());
    }

    #[test]
    fn a_heading_with_a_unit_of_its_own_kind_is_not_meant() {
        let t = "time (s),Iq (uA),unit\n0,900,uA\n1,3.1,mA\n";
        assert_eq!(said(t, "time"), None);
        // The heading says uA and the rows say mA too: which is right is not known.
        assert!(said(t, "Iq").is_some());
        // The unit beside a column with a name of its own does not count for the others that have one.
        let t = "I,I_unit,V,V_unit\n1,mA,5,V\n2,uA,5,V\n";
        assert!(said(t, "I").is_some() && said(t, "V").is_none());
    }

    /// Row 2 is 3.1 mA in each table, over 2000 uA, and its unit is written in a way that no conversion knows. 0.1 uF is 100 nF.
    #[test]
    fn a_unit_that_is_not_recognized_beside_one_that_is() {
        for other in ["mAmp", "MA", "ma", "milliampere"] {
            let w = said(&format!("id,Iq,unit\n1,900,uA\n2,3.1,{other}\n"), "Iq");
            assert!(w.is_some_and(|w| w.contains("uA in 1 row and ") && w.contains(other)), "{other}");
        }
        for two in [["nF", "uF"], ["MHZ", "GHZ"], ["dBm", "dBuV"], ["mAh", "Ah"], ["VA", "W"]] {
            assert!(said(&format!("id,x,unit\n1,100,{}\n2,0.1,{}\n", two[0], two[1]), "x").is_some(), "{two:?}");
        }
        assert_eq!(said("id,x,unit\n1,100,dBuV\n2,99,dBµV\n", "x"), None);
        // A column with the name of the values in its name is about them, so two words are two units, whatever they are.
        assert!(said("id,x,x_unit\n1,100,counts\n2,0.1,turns\n", "x").is_some_and(|w| w.contains("\"counts\" (not recognized) in 1 row and \"turns\" (not recognized) in 1 row")));
        assert_eq!(said("id,x,x_unit\n1,100,counts\n2,0.1,counts\n", "x"), None);
    }

    /// Every row is in mA and the heading gives uA: 3.1 is under 2000 and is 3100 uA.
    #[test]
    fn a_heading_that_gives_a_different_unit_than_the_rows() {
        for (units, rows) in [("unit", "mA"), ("Iq_unit", "mA"), ("unit", "ma"), ("Iq_unit", "milliampere")] {
            let w = said(&format!("id,Iq (uA),{units}\n1,3.1,{rows}\n2,2.9,{rows}\n"), "Iq").unwrap();
            assert!(w.contains(rows) && w.contains("in 2 rows, and the heading gives uA"), "{w}");
        }
        assert_eq!(said("id,Iq (uA),unit\n1,900,µA\n2,850,uA\n", "Iq"), None);
    }

    /// The names that a parts list and a database give to a column of units.
    #[test]
    fn a_unit_of_measure_is_a_column_of_units() {
        for head in ["Unit of Measure", "unit_of_measure", "Units of measure", "unit of measurement", "Units of Measurement", "UNIT-OF-MEASURE", "Iq unit of measure"] {
            let mixed = said(&format!("id,Iq,{head}\n1,900,uA\n2,3.1,mA\n3,850,uA\n"), "Iq");
            assert!(mixed.is_some_and(|w| w.contains("uA in 2 rows and mA in 1 row")), "{head}");
            assert_eq!(said(&format!("id,Iq,{head}\n1,900,uA\n2,910,uA\n3,850,uA\n"), "Iq"), None, "{head}");
        }
        // With points or spaces between its letters it is uom, for the values beside it and with their name in front.
        for head in ["U.O.M.", "u.o.m.", "U O M", "U-O-M", "Iq U.O.M."] {
            assert!(may_give_units(head) && said(&format!("id,Iq,{head}\n1,900,uA\n2,3.1,mA\n3,850,uA\n"), "Iq").is_some(), "{head}");
        }
        assert!(!may_give_units("board") && !may_give_units("Iq (uA)"));
        // Another column that only begins so is none.
        assert_eq!(said("id,Iq,unit of test\n1,900,uA\n2,3.1,mA\n", "Iq"), None);
    }

    /// The heading gives a unit in a way that nothing here knows, and the rows are in mA: 3.1 is under 2000 and may be 3100 of it.
    #[test]
    fn a_heading_that_is_not_recognized_over_rows_in_a_known_unit() {
        for units in ["unit", "Iq_unit", "Unit of Measure"] {
            for head in ["mcA", "microA", "uAmp"] {
                let w = said(&format!("id,Iq ({head}),{units}\n1,3.1,mA\n2,2.9,mA\n"), "Iq").unwrap_or_default();
                assert!(w.contains(&format!("mA in 2 rows, and the heading gives {head}, which is not recognized")) && w.contains("take it out of the brackets"), "{units} {head}: {w}");
            }
        }
        // F alone may be a name in a row, and in a heading it is farad beside uF.
        assert!(said("id,C (F),C_unit\n1,3.1,uF\n2,2.9,uF\n", "C").is_some());
        // The same word in the heading and in the rows, words that are the unit written out, and words that are no unit.
        for (head, rows) in [("turns", "turns"), ("microamps", "uA"), ("Amperes", "A"), ("Vdc", "V"), ("V rms", "V"), ("deg C", "°C"), ("Celsius", "degC"), ("seconds", "s"), ("Ohms", "ohm"), ("inches", "in"), ("max", "uA"), ("typ.", "mA"), ("-", "uA")] {
            for units in ["unit", "x_unit"] {
                assert_eq!(said(&format!("id,x ({head}),{units}\n1,3.1,{rows}\n2,2.9,{rows}\n"), "x"), None, "{head} {rows} {units}");
            }
        }
        // Written out, it is still compared.
        assert!(said("id,Iq (microamps),unit\n1,3.1,mA\n2,2.9,mA\n", "Iq").is_some_and(|w| w.contains("and the heading gives microamps") && !w.contains("not recognized")));
        // A time and a count are not what a column named unit is about.
        let t = "t (seconds),hits (counts),Iq (uA),unit\n0,5,900,uA\n1,6,910,uA\n";
        assert!(["t", "hits", "Iq"].iter().all(|c| said(t, c).is_none()));
    }

    /// What says how or where a value was taken is no unit, and a unit that nothing here knows still holds the column back.
    #[test]
    fn words_in_brackets_that_are_no_unit_hold_nothing_back() {
        for head in ["DC", "AC", "dc", "peak", "Peak", "pk", "pk-pk", "p-p", "peak-to-peak", "rms", "set", "setpoint", "CH1", "ch 2", "Channel 12", "CH A", "CH1 max", "DC peak", "V pk-pk", "V peak"] {
            for units in ["unit", "Voltage_unit"] {
                assert_eq!(said(&format!("id,Voltage ({head}),{units}\n1,3.30,V\n2,3.31,V\n"), "Voltage"), None, "{head} {units}");
            }
            assert!(said(&format!("id,Voltage ({head}),unit\n1,3.30,V\n2,3310,mV\n"), "Voltage").is_some(), "{head}");
        }
        for head in ["microA", "DC microA", "CH1 mcA", "ch", "channels", "uAmp peak"] {
            assert!(said(&format!("id,Iq ({head}),unit\n1,3.1,mA\n2,2.9,mA\n"), "Iq").is_some(), "{head}");
        }
        // Acres.
        assert!(said("id,plot (ac),unit\n1,3.1,m2\n2,2.9,m2\n", "plot").is_some());
    }

    /// The same column in several files that are held against one limit.
    #[test]
    fn files_that_give_a_column_different_units_are_told_apart() {
        let two = |a: &str, b: &str| {
            let given = |t: &str| { let s = sheet(t); s.units_given(s.columns.iter().find(|c| c.name == "Iq").unwrap()) };
            let (a, b) = (given(a), given(b));
            between(&[("a", &a[..]), ("b", &b[..])])
        };
        let own = |u: &str| format!("id,Iq,Iq_unit\n1,3,{u}\n2,4,{u}\n");
        let any = |u: &str| format!("id,Iq,unit\n1,3,{u}\n2,4,{u}\n");
        let head = |u: &str| format!("id,Iq ({u})\n1,3\n2,4\n");
        for (a, b) in [(own("uA"), own("mA")), (any("uA"), any("mA")), (head("uA"), head("mA")), (own("uA"), head("mA")), (any("uA"), any("mAmp")), (head("uA"), head("microA")), (own("counts"), own("turns"))] {
            assert!(two(&a, &b).is_some(), "{a}{b}");
        }
        for (a, b) in [(own("uA"), any("\u{b5}A")), (head("microamps"), any("uA")), (any("SN1"), any("SN2")), (any("A"), any("B")), (head("CH1"), head("max")), (own("counts"), own("counts")), (own("uA"), "id,Iq\n1,3\n2,4\n".to_string())] {
            assert_eq!(two(&a, &b), None, "{a}{b}");
        }
        assert_eq!(two(&own("uA"), &own("mA")).unwrap(), "uA in a, and mA in b");
        // The second column "unit" is about the voltage, and the first one gives the same in both.
        let second = |u: &str| format!("I,unit,Iq,unit\n1,A,5,{u}\n2,A,6,{u}\n");
        assert!(two(&second("V"), &second("mV")).is_some() && two(&second("V"), &second("V")).is_none());
    }

    /// 900 microamps and 900 milliamps, in a column that is only called unit. Two words that are no units are names there, and both of
    /// these were taken for names.
    #[test]
    fn a_unit_that_is_written_out_in_the_rows_is_a_unit() {
        for (a, b) in [("microamps", "milliamps"), ("nanofarads", "microfarads"), ("Vrms", "mVrms"), ("Vrms", "Vpp")] {
            for units in ["unit", "x_unit"] {
                assert!(said(&format!("id,x,{units}\n1,900,{a}\n2,900,{b}\n"), "x").is_some(), "{units} {a} {b}");
                assert_eq!(said(&format!("id,x,{units}\n1,900,{a}\n2,910,{a}\n"), "x"), None, "{units} {a}");
            }
        }
        // The heading gives uA.
        assert!(said("id,Iq (uA),unit\n1,3.1,milliamps\n2,2.9,milliamps\n", "Iq").is_some());
        for (head, a, b) in [("x", "microamps", "uA"), ("x", "Milliamperes", "mA"), ("x (uA)", "microamps", "microamp"), ("x (V)", "Vdc", "Vdc"), ("x", "SN1", "SN7"), ("x", "ADC", "DAC")] {
            assert_eq!(said(&format!("id,{head},unit\n1,900,{a}\n2,910,{b}\n"), "x"), None, "{head} {a} {b}");
        }
    }

    /// C is a degree and A is ampere, and with a B among them they are three boards.
    #[test]
    fn letters_of_boards_are_no_units() {
        let of = |head: &str, all: &[&str]| all.iter().enumerate().fold(format!("id,{head},unit\n"), |s, (i, w)| s + &format!("{i},{},{w}\n", 900 + i));
        for all in [&["A", "B"][..], &["C", "D"], &["A", "B", "C"]] {
            for head in ["Iq", "Iq (uA)"] {
                assert_eq!(said(&of(head, all), "Iq"), None, "{head} {all:?}");
            }
            let s = sheet(&of("Iq", all));
            let kept = s.row_units(&s.columns[1]);
            assert!(kept.words == [all.join(", ")] && !kept.sure(), "{kept:?}");
        }
        // Each of these can be a unit: volts and amperes, kelvin and degrees, volts beside amperes and farads.
        for all in [&["V", "A"][..], &["K", "C"], &["V", "A", "F"]] {
            assert!(said(&of("Iq", all), "Iq").is_some(), "{all:?}");
        }
    }

    /// Which of two columns called unit is about a value is told by its place.
    #[test]
    fn columns_with_a_unit_next_to_each_are_told_apart() {
        let apart = |head: &str, row: &str, at: &[usize]| sheet(&format!("{head}\n1,{row}\n2,{row}\n")).columns_apart(at);
        assert_eq!(apart("id,before,unit,after,unit", "900,uA,3.1,mA", &[1, 3]).unwrap(), "uA in before, and mA in after");
        assert_eq!(apart("id,before,unit,after,unit", "900,uA,910,uA", &[1, 3]), None);
        assert!(apart("id,unit,before,unit,after", "uA,900,mA,3.1", &[2, 4]).is_some());
        // One unit behind both, and another column with its own.
        assert_eq!(apart("id,before,after,unit,leak,unit", "900,910,uA,3.1,mA", &[1, 2]), None);
        // The names of the parts.
        assert_eq!(apart("id,before,unit,after,unit", "900,SN1,910,SN2", &[1, 3]), None);
    }

    /// The checks ask for a unit. Of three rows in uA all three say it. Of 900 uA and 3.1 mA one row says it and one does not.
    #[test]
    fn the_unit_that_the_checks_ask_for_is_looked_for_in_the_rows() {
        let stated = |t: &str, column: &str, asked: &str| {
            let s = sheet(t);
            s.stated_unit(s.columns.iter().find(|c| c.name == column).unwrap(), asked)
        };
        for (t, column, asked) in [
            ("id,Iq,unit\n1,900,uA\n2,850,µA\n3,860,microamps\n", "Iq", "uA"),
            ("id,Iq,Iq_unit\n1,900,counts\n2,850,counts\n", "Iq", "counts"),
            ("id,Iq (uA)\n1,900\n2,850\n", "Iq", "uA"),
            // The first column of units is about the current: amperes are no volts.
            ("I,unit,V,unit\n1,A,5,V\n2,A,6,V\n", "V", "V"),
            // The value of row 2 is blank, so its unit does not count.
            ("id,Iq,unit\n1,900,uA\n2,,mA\n3,850,uA\n", "Iq", "uA"),
            // No reading at all, and the unit is given.
            ("id,n,Iq,unit\n1,5,,uA\n2,6,,uA\n", "Iq", "uA"),
        ] {
            assert_eq!(stated(t, column, asked), Stated::Yes, "{t}");
        }
        for (t, column, asked, why) in [
            ("id,Iq,unit\n1,3.1,mA\n2,2.9,mA\n", "Iq", "uA", "The column unit gives mA in 2 rows."),
            ("id,Iq (mA)\n1,3.1\n2,2.9\n", "Iq", "uA", "The unit is mA."),
            ("id,Iq\n1,900\n2,850\n", "Iq", "uA", "The file gives no unit."),
            // The names of parts and of boards are no units.
            ("id,Iq,unit\n1,900,SN1\n2,850,SN7\n", "Iq", "uA", "The file gives no unit."),
            ("id,Iq,unit\n1,900,A\n2,850,B\n", "Iq", "uA", "The file gives no unit."),
        ] {
            assert_eq!(stated(t, column, asked), Stated::No(why.into()), "{t}");
        }
        for (t, column, asked, why) in [
            ("id,Iq,unit\n1,900,uA\n2,3.1,mA\n", "Iq", "uA", "The column unit gives uA in 1 row and mA in 1 row. Convert the rows to one unit first."),
            ("id,Iq,unit\n1,900,uA\n2,850,\n", "Iq", "uA", "The column unit gives uA in 1 row and no known unit in 1 row. Write uA in every row that is in uA."),
            ("id,Iq,Iq_unit\n1,3.1,mAmp\n2,2.9,mAmp\n", "Iq", "mA", "The column Iq_unit gives \"mAmp\" (not recognized) in 2 rows. Write mA in every row that is in mA."),
            // Two columns called unit, both of a current: which one is about Iq is not written.
            ("I,unit,Iq,unit\n1,mA,900,uA\n2,mA,850,uA\n", "Iq", "uA", "The column unit gives mA in 2 rows. The column unit 2 gives uA in 2 rows. Write the unit of Iq in its heading, such as Iq (uA)."),
        ] {
            assert_eq!(stated(t, column, asked), Stated::Open(why.into()), "{t}");
        }
        // The heading says uA and the rows say mA. The heading alone was a yes.
        assert!(matches!(stated("id,Iq (uA),unit\n1,3.1,mA\n2,2.9,mA\n", "Iq", "uA"), Stated::Open(w) if w.contains("mA in 2 rows, and the heading gives uA")));
    }

    /// value, unit, value, unit: the reader calls the second one "unit 2", and that is the one with V and mV.
    #[test]
    fn every_column_of_units_is_looked_at() {
        let t = "I,unit,V,unit\n1,A,5,V\n2,A,4900,mV\n";
        assert!(said(t, "V").is_some_and(|w| w.contains("the column unit 2 gives V in 1 row and mV in 1 row")));
        // Which of the two is about I is not written, so its heading has to give the unit.
        assert!(said(t, "I").is_some());
        assert_eq!(said(&t.replace("I,", "I (A),"), "I"), None);
        for head in ["unit_Iq", "Iq_uom", "UOM"] {
            assert!(said(&format!("Iq,{head}\n900,uA\n3.1,mA\n"), "Iq").is_some(), "{head}");
        }
        // "units" ends with s, and is no column of the units of s.
        assert_eq!(said("s,Iq,units\n1,900,uA\n2,3.1,mA\n".replace("s,Iq", "s (s),Iq").as_str(), "s"), None);
    }
}
