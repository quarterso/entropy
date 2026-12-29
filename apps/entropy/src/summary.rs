//! Rows and columns that sum up the others: an Average or a Range under a table, or a column Mean 1 beside the readings. Their numbers
//! were worked out and not measured. Read as a part, a Range near 0 made the parts look far apart, and a bad gauge passed.
//!
//! A name is all that a file says of such a row. So nothing is left out here in silence: the row is named, and the answer is Not checked.

use crate::sheet::{Cells, Column, Sheet, nothing};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// What a summary is called, in small letters and without what stands between the words, and rows of limits under a table.
const WORDS: &[&str] = &[
    "all", "overall", "allparts", "alloperators",
    "average", "averages", "avg", "ave", "mean", "means", "xbar", "xbarbar", "ybar", "rbar", "sbar", "range", "ranges", "total", "totals", "subtotal", "sum", "sums", "stdev", "stdevs", "stddev", "stdv", "standarddeviation", "deviation", "sigma", "variance",
    "median", "count", "difference", "diff", "grr", "cpk", "ppk", "ucl", "lcl", "usl", "lsl", "limit", "limits", "tolerance", "nominal", "target",
    // As sheets in German, French and Spanish write them.
    "mittelwert", "mittel", "durchschnitt", "spannweite", "summe", "standardabweichung", "streuung", "moyenne", "étendue", "etendue", "somme", "promedio", "rango", "suma",
];

/// The two ends. People are called Max and Min too, and a setting can be, so these alone say less.
const ENDS: &[&str] = &["max", "maximum", "maxima", "min", "minimum", "minima", "maxmin", "minmax"];

/// Signs of a mean and of a deviation that stand in no row of letters. The second and the third are the Greek letter and the sign micro.
const SIGNS: &[&str] = &["σ", "\u{3bc}", "\u{b5}", "ø"];

/// Signs of a summary that are as often the name of a part: R after P and Q.
const LETTERS: &[&str] = &["r", "x", "s", "n", "sd", "cl", "ev", "av", "pv", "tv"];

/// Words that stand beside those above and change nothing: "Average of all parts", "Grand total", "Upper limit".
const BESIDE: &[&str] = &[
    "of", "the", "all", "each", "every", "per", "by", "part", "parts", "row", "rows", "column", "columns", "operator", "operators", "reading", "readings", "trial", "trials", "value", "values", "sample", "samples", "piece", "pieces",
    "grand", "overall", "upper", "lower", "control", "spec", "specification",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Average, Std. Dev., Range (max-min), Grand total, x with a bar.
    Sum,
    /// Max, Minimum.
    End,
    /// R, X, SD.
    Letter,
    /// Range 1, Average of P7, Mean of 25: a summary, or a name that is counted.
    Counted,
}

/// The words of a name in small letters. A line over a letter is the word bar, so x with a line over it, X-bar and Xbar are one word.
fn words(name: &str) -> Vec<String> {
    let name = name.to_lowercase().replace(['\u{304}', '\u{305}'], "bar").replace('\u{33f}', "barbar").replace('\u{233}', "ybar");
    let mut out: Vec<String> = vec![];
    for w in name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let joins = w == "bar" && matches!(out.last().map(String::as_str), Some("x" | "xbar" | "y" | "r" | "s"));
        match out.pop() {
            Some(before) if joins => out.push(before + w),
            before => {
                out.extend(before);
                out.push(w.to_string());
            }
        }
    }
    out
}

fn is(list: &[&str], word: &str) -> bool {
    list.contains(&word)
}

/// What a name says, and its words without numbers and without those of [`BESIDE`]. None for a name like any other.
fn sort(name: &str) -> Option<(Sort, String)> {
    let all = words(name);
    let joined = all.concat();
    for (list, sort) in [(WORDS, Sort::Sum), (SIGNS, Sort::Sum), (ENDS, Sort::End), (LETTERS, Sort::Letter)] {
        if is(list, &joined) {
            return Some((sort, joined));
        }
    }
    // "ø (n=25)". Not "ø 25", which is a diameter.
    if let [sign, n, many] = all.as_slice() && n == "n" && is(SIGNS, sign) && many.bytes().all(|b| b.is_ascii_digit()) {
        return Some((Sort::Sum, sign.clone()));
    }
    let count = |w: &str| w.chars().count() == 1 || w.chars().any(|c| c.is_ascii_digit());
    let core: Vec<&str> = all.iter().map(String::as_str).filter(|w| !count(w) && !is(BESIDE, w)).collect();
    let plain = core.concat();
    let counted = all.iter().any(|w| count(w));
    if is(WORDS, &plain) || core.iter().any(|w| is(WORDS, w)) && core.iter().all(|w| is(WORDS, w) || is(ENDS, w)) {
        return Some((if counted { Sort::Counted } else { Sort::Sum }, plain));
    }
    (!core.is_empty() && !counted && core.iter().all(|w| is(ENDS, w))).then_some((Sort::End, plain))
}

/// Whether a letter stands among its neighbours of the alphabet, as R does in P, Q, R. Another sign of a summary is no neighbour:
/// R and S under the parts 1 to 5 are a range and a deviation.
fn in_a_row_of_letters(name: &str, names: &[String]) -> bool {
    let name = name.trim();
    let Some(last) = name.chars().next_back().filter(char::is_ascii_alphabetic) else { return false };
    let before = &name[..name.len() - 1];
    let walk = |step: i8| {
        let mut at = last as u8;
        loop {
            at = at.wrapping_add_signed(step);
            let next = format!("{before}{}", at as char);
            if !at.is_ascii_alphabetic() || !names.iter().any(|n| n.trim() == next) {
                return false;
            }
            if !is(LETTERS, &next.to_lowercase()) {
                return true;
            }
        }
    };
    walk(-1) || walk(1)
}

/// The place of the first name that is a summary and no part. `names` holds the part of each row. Names that are counted, such as
/// Range 1 to Range 9, are parts when more than half of the rows are called so.
pub fn among_parts(names: &[String]) -> Option<usize> {
    let read: Vec<Option<(Sort, String)>> = names.iter().map(|n| sort(n)).collect();
    (0..names.len()).find(|i| match &read[*i] {
        None => false,
        Some((Sort::Sum | Sort::End, _)) => true,
        Some((Sort::Letter, _)) => !in_a_row_of_letters(&names[*i], names),
        Some(counted) => 2 * read.iter().flatten().filter(|o| *o == counted).count() <= names.len(),
    })
}

/// The same for operators. Max, Min and a single letter are people.
pub fn among_operators(names: &[String]) -> Option<usize> {
    names.iter().position(|n| {
        let all = words(n);
        is(WORDS, &all.concat()) || all.iter().any(|w| is(WORDS, w))
    })
}

/// "row 6 is named Range in the column Part, so it looks like ...". `what` is "a part". The row counts from 1.
pub fn said(row: usize, name: &str, column: &str, what: &str) -> String {
    format!("row {row} is named {name} in the column {column}, so it looks like a summary of the other rows, and not like {what}. Take it out of the table, or give it another name")
}

/// The word in a cell: in a column of numbers or dates, what was no number. Empty for a blank, and None for a number.
fn word<'a>(s: &'a Sheet, c: &'a Column, row: usize) -> Option<&'a str> {
    let text = match &c.cells {
        Cells::Words { rows, words } => rows.get(row).and_then(|w| words.get(*w as usize)),
        Cells::Numbers(v) if v.get(row).is_some_and(|x| x.is_finite()) => return None,
        Cells::Numbers(_) => s.kept.get(&c.name).and_then(|k| k.get(&row)),
    };
    Some(text.map_or("", |t| t.trim()))
}

/// How many rows of a column have each counted name: Range 1 and Range 2 are two of "range".
fn counted(s: &Sheet, c: &Column) -> HashMap<String, usize> {
    let mut of: HashMap<String, usize> = HashMap::new();
    for w in (0..s.rows).filter_map(|row| word(s, c, row)) {
        if let Some((Sort::Counted, plain)) = sort(w) {
            *of.entry(plain).or_default() += 1;
        }
    }
    of
}

/// The summary rows at the end of a column, each word once and none of them further up: a column that says "mean" in many rows
/// names what was measured. Max and Min count when both are there, or beside another one. With `few`, which says whether a counted
/// name is no naming scheme, Mean of 25 is one too, and a letter such as the R under an average does not end the search.
fn block<'a>(s: &'a Sheet, c: &'a Column, few: Option<&dyn Fn(&str) -> bool>) -> Vec<(usize, &'a str)> {
    const FAR: usize = 30;
    let mut block: Vec<(usize, &str, Sort)> = vec![];
    for row in (s.rows.saturating_sub(FAR)..s.rows).rev() {
        let Some(w) = word(s, c, row) else { break };
        if nothing(w) {
            continue;
        }
        match (sort(w), few) {
            (Some((kind @ (Sort::Sum | Sort::End), _)), _) => block.push((row, w, kind)),
            (Some((Sort::Letter, _)), Some(_)) => {}
            (Some((Sort::Counted, plain)), Some(few)) if few(&plain) => block.push((row, w, Sort::Counted)),
            _ => break,
        }
    }
    let Some(first) = block.last().map(|b| b.0) else { return vec![] };
    let twice = block.iter().enumerate().any(|(i, b)| block[..i].iter().any(|o| o.1 == b.1));
    let enough = block.len() > 1 || block[0].2 != Sort::End;
    // Row 0: the whole column is made of such words.
    if first == 0 || twice || !enough || (0..first).any(|row| word(s, c, row).is_some_and(|w| block.iter().any(|b| b.1 == w))) {
        return vec![];
    }
    block.into_iter().rev().map(|b| (b.0, b.1)).collect()
}

/// The [`block`] of plain names, and when there is none the one with counted names.
fn at_the_end<'a>(s: &'a Sheet, c: &'a Column, few: &dyn Fn(&str) -> bool) -> Vec<(usize, &'a str)> {
    let plain = block(s, c, None);
    if plain.is_empty() { block(s, c, Some(few)) } else { plain }
}

/// Whether most of the names are counted, as lots, parts and trials are: S1 where S2 stands too, or A where B does. Grades and kinds are
/// not, such as good and poor, or p50, p90 and p99.
fn in_a_count(names: &[&str]) -> bool {
    fn place(name: &str) -> Option<(&str, u64)> {
        if let [letter] = name.as_bytes() && letter.is_ascii_alphabetic() {
            return Some(("", u64::from(*letter)));
        }
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        Some((stem, name[stem.len()..].parse().ok()?))
    }
    let all: HashSet<(&str, u64)> = names.iter().filter_map(|n| place(n)).collect();
    let near = all.iter().filter(|(stem, n)| all.contains(&(*stem, n.wrapping_add(1))) || all.contains(&(*stem, n.wrapping_sub(1)))).count();
    2 * near > names.len()
}

/// The summary rows of a column of names wherever they stand, such as an Average under each lot. The other names have to be counted
/// ([`in_a_count`]), also when each stands in many rows, or be mostly different ones. In the second case no summary may stand there more
/// often than there are such names, nor all of them in half of the rows: a column that says "average" in many rows holds grades or kinds.
/// Max and Min count when both are there more than once.
fn among_names<'a>(s: &Sheet, c: &'a Column, few: &dyn Fn(&str) -> bool) -> Vec<(usize, &'a str)> {
    let Cells::Words { rows, words } = &c.cells else { return vec![] };
    let mut times = vec![0usize; words.len()];
    for w in rows {
        if let Some(n) = times.get_mut(*w as usize) {
            *n += 1;
        }
    }
    let sorts: Vec<Option<(Sort, String)>> = words.iter().map(|w| sort(w)).collect();
    let end = |i: usize| matches!(sorts[i], Some((Sort::End, _)));
    let ends = (0..words.len()).filter(|i| times[*i] > 1 && end(*i)).count() > 1;
    let summary: Vec<bool> = sorts.iter().enumerate().map(|(i, o)| match o {
        Some((Sort::Sum, _)) => true,
        Some((Sort::Counted, plain)) => few(plain),
        _ => ends && end(i),
    }).collect();
    let (mut summed, mut most, mut named, mut names) = (0usize, 0usize, 0usize, vec![]);
    for (i, n) in times.iter().copied().enumerate().filter(|x| x.1 > 0) {
        if summary[i] {
            summed += n;
            most = most.max(n);
        } else if !nothing(words[i].trim()) {
            named += n;
            names.push(words[i].trim());
        }
    }
    let different = 2 * names.len() > named && most <= names.len() && 2 * summed < s.rows;
    if summed == 0 || !different && !in_a_count(&names) {
        return vec![];
    }
    rows.iter().enumerate().filter(|(_, w)| summary.get(**w as usize) == Some(&true)).map(|(row, w)| (row, words[*w as usize].trim())).collect()
}

/// Why the values in the columns `values` are not all readings: a row that has a value there and is named like a summary in another
/// column. Such a row stands at the end of the table, or its name stands among numbers (1, 2, 3, Average) or among names that are
/// counted or mostly different (A1, A2, Average, B1, B2, Average). A name with a count, such as
/// Mean of 25, is a summary unless more than half of the rows are called so, as in [`among_parts`]. None when there is none.
pub fn row(s: &Sheet, values: &[usize]) -> Option<String> {
    let used = |row: usize| values.iter().filter_map(|k| s.columns.get(*k)?.numbers()?.get(row)).any(|x| x.is_finite());
    let mut found: Option<(usize, &str, &str)> = None;
    for (_, c) in s.columns.iter().enumerate().filter(|(k, _)| !values.contains(k)) {
        let of: OnceCell<HashMap<String, usize>> = OnceCell::new();
        let few = |plain: &str| 2 * of.get_or_init(|| counted(s, c)).get(plain).copied().unwrap_or(0) <= s.rows;
        let sums = |w: &str| match sort(w) {
            Some((Sort::Sum, _)) => true,
            Some((Sort::Counted, plain)) => few(&plain),
            _ => false,
        };
        let mut all = at_the_end(s, c, &few);
        all.extend(among_names(s, c, &few));
        if c.odd > 0 && let (Some(v), Some(kept)) = (c.numbers(), s.kept.get(&c.name)) {
            all.extend(kept.iter().filter(|(row, w)| v.get(**row).is_some_and(|x| !x.is_finite()) && sums(w)).map(|(row, w)| (*row, w.trim())));
        }
        if let Some((row, w)) = all.into_iter().filter(|x| used(x.0)).min_by_key(|x| x.0) && found.is_none_or(|f| row < f.0) {
            found = Some((row, w, c.name.as_str()));
        }
    }
    found.map(|(row, w, column)| said(row + 1, w, column, "a reading"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(rest: &[&str]) -> Option<usize> {
        let names: Vec<String> = ["P1", "P2", "P3", "P4", "P5"].iter().chain(rest).map(|n| n.to_string()).collect();
        among_parts(&names)
    }

    #[test]
    fn a_summary_is_known_by_its_name() {
        for name in ["Range", "R", "Rbar", "R-bar", "AVERAGE", "Avg", "avg.", "Mean", "Xbar", "X-bar", "x\u{304}", "Total", "Grand total", "Sum", "Max", "Min", "StDev", "Std. Dev.", "Standard deviation", "SD", "Range (max-min)", "Average of parts", "Range 1", "P1 average", "Upper limit", "Nominal", "Mittelwert", "All parts", "Overall"] {
            assert_eq!(parts(&[name]), Some(5), "{name}");
        }
        assert_eq!(parts(&["R", "S"]), Some(5), "a range and a deviation are no row of letters");
    }

    #[test]
    fn a_part_and_a_person_keep_their_names() {
        for name in ["P6", "R1", "R-12", "MAX 232", "Meaner", "Summit", "Shaft mean diameter", "Range hood", "Control arm", "Lower part", "S7", "", "12.5"] {
            assert_eq!(parts(&[name]), None, "{name}");
        }
        let names = |v: &[&str]| v.iter().map(|n| n.to_string()).collect::<Vec<String>>();
        // Parts that are called by letters or counted under one name.
        assert_eq!(among_parts(&names(&["P", "Q", "R", "S", "T"])), None);
        assert_eq!(among_parts(&names(&["V", "W", "X"])), None);
        assert_eq!(among_parts(&names(&["X", "Y", "Z"])), None);
        assert_eq!(among_parts(&names(&["Target 1", "Target 2", "Target 3"])), None);
        assert_eq!(among_parts(&names(&["A", "B", "C", "R"])), Some(3));
        assert_eq!(among_operators(&names(&["Max", "Min", "R", "Ann", "Op 1"])), None);
        assert_eq!(among_operators(&names(&["Ann", "Bo", "Average"])), Some(2));
        assert_eq!(among_operators(&names(&["A", "B", "A Avg"])), Some(2));
    }

    fn why(text: &str) -> Option<String> {
        let s = Sheet::read(text.as_bytes()).unwrap();
        let x = s.columns.iter().position(|c| c.name == "x").unwrap();
        row(&s, &[x])
    }

    #[test]
    fn a_row_under_the_readings_is_named() {
        let ids: String = (1..=9).map(|i| format!("{i},{i}.5\n")).collect();
        for (text, want) in [
            // Among numbers, and among numbers further up.
            (format!("id,x\n{ids}Average,5.5\n"), "row 10 is named Average in the column id"),
            (format!("id,x\n{ids}Average,5.5\n{ids}"), "row 10 is named Average in the column id"),
            // Among words, with two of them, and in a column that is blank everywhere else.
            ("lot,x\nA,1.5\nB,2.5\nMean,2\nRange,1\n".to_string(), "row 3 is named Mean in the column lot"),
            ("lot,x\nA,1.5\nB,2.5\nMax,2.5\nMin,1.5\n".to_string(), "row 3 is named Max in the column lot"),
            ("x,note\n1.5,\n2.5,\n4,Total\n".to_string(), "row 3 is named Total in the column note"),
        ] {
            assert!(why(&text).is_some_and(|w| w.starts_with(want)), "{text}: {:?}", why(&text));
        }
        for text in [
            format!("id,x\n{ids}"),
            // The summary has no number in this column, so nothing was read as a reading.
            format!("id,x\n{ids}Average,\n"),
            // Settings, grades and kinds of a value, not summaries of the rows above.
            "speed,x\nlow,1.5\nhigh,2.5\nmax,3.5\n".to_string(),
            "grade,x\ngood,1.5\naverage,2.5\npoor,3.5\naverage,4.5\n".to_string(),
            "kind,x\nmean,1.5\nrange,2.5\nmean,3.5\nrange,4.5\n".to_string(),
        ] {
            assert_eq!(why(&text), None, "{text}");
        }
    }

    /// An average under each lot was found when the lots are called 1, 2, 3, and not when they have names. The row is the first of them:
    /// four readings stand above it, or three, or two.
    #[test]
    fn a_summary_under_each_lot_is_named_and_a_common_grade_is_not() {
        let lots = |under: &str| ["A", "B"].iter().map(|lot| (1..=4).map(|i| format!("{lot}{i},{i}.5\n")).collect::<String>() + under).collect::<String>();
        for (text, want) in [
            (lots("Average,3\n"), "row 5 is named Average"),
            (lots("Average (n=4),3\n"), "row 5 is named Average (n=4)"),
            (lots("Range,3\nMean,3\n"), "row 5 is named Range"),
            (lots("Max,4.5\nMin,1.5\n"), "row 5 is named Max"),
            // One between the lots and none at the end.
            (lots("Average,3\n").trim_end_matches("Average,3\n").to_string(), "row 5 is named Average"),
            ("A,1.5\n,2.5\n,3.5\nAverage,2.5\nB,1.5\n,2.5\n,3.5\nAverage,2.5\n".to_string(), "row 4 is named Average"),
            // Each lot has the same few names, or each reading has the name of its lot.
            ("S1,1.5\nS2,2.5\nS3,3.5\nAverage,2.5\n".repeat(3), "row 4 is named Average"),
            ("A,1.5\nA,2.5\nA,3.5\nAverage,2.5\nB,1.5\nB,2.5\nB,3.5\nAverage,2.5\n".to_string(), "row 4 is named Average"),
            // As many summaries as readings.
            ("A1,1.5\nA2,2.5\nAverage,2\nRange,1\nB1,1.5\nB2,2.5\nAverage,2\nRange,1\n".to_string(), "row 3 is named Average"),
        ] {
            let said = why(&format!("lot,x\n{text}"));
            assert!(said.as_ref().is_some_and(|w| w.starts_with(&format!("{want} in the column lot"))), "{text}: {said:?}");
        }
        let cycle = |kinds: &[&str]| (0..30).map(|i| format!("{},{i}.5\n", kinds[i % kinds.len()])).collect::<String>();
        for text in [
            // The averages have no number in this column.
            lots("Average,\n"),
            // Grades, kinds and settings that come again and again, also where only one row says average: 5 names in 31 rows.
            cycle(&["good", "average", "poor"]),
            cycle(&["mean", "p50", "p90", "p99"]),
            cycle(&["min", "low", "high", "max"]),
            cycle(&["good", "poor", "fair", "bad", "ugly"]) + "average,1.5\ngood,2.5\n",
            // A person who is called Max, twice.
            "Ann,1.5\nMax,2.5\nBo,3.5\nMax,4.5\nCy,5.5\nDee,6.5\n".to_string(),
        ] {
            assert_eq!(why(&format!("lot,x\n{text}")), None, "{text}");
        }
    }

    /// The label of an average often says of how many readings, or is a sign.
    #[test]
    fn a_counted_name_or_a_sign_under_the_readings_is_named() {
        let table = |own: &str, end: &str| (1..=9).map(|i| format!("{own}{i},{i}.5\n")).fold("id,x\n".to_string(), |s, l| s + &l) + end;
        for own in ["", "L"] {
            for name in ["Mean of 9", "Average (n=9)", "Average (9 readings)", "x\u{304}", "X\u{305}", "x\u{304} (n=9)", "X-bar (n=9)", "\u{233}", "\u{d8}", "\u{f8} (n=9)", "\u{3c3}", "\u{b5}"] {
                let said = why(&table(own, &format!("{name},5.5\n")));
                assert!(said.as_ref().is_some_and(|w| w.starts_with(&format!("row 10 is named {name} in the column id"))), "{own} {name}: {said:?}");
            }
            // The two rows of a control chart by hand: the R alone is a letter, and it does not hide the average above it.
            let said = why(&table(own, "x\u{304},5.5\nR,1\n"));
            assert!(said.as_ref().is_some_and(|w| w.starts_with("row 10 is named x\u{304} in the column id")), "{own}: {said:?}");
            // An ordinary tenth reading, and a diameter.
            for name in ["10", "L10", "S10", "\u{d8} 25"] {
                assert_eq!(why(&table(own, &format!("{name},5.5\n"))), None, "{own} {name}");
            }
        }
        // Lots that are called Range 1 and so on, alone and after three others.
        let lots: String = (1..=6).map(|i| format!("Range {i},{i}.5\n")).collect();
        for text in [format!("lot,x\n{lots}"), format!("lot,x\nA1,1\nA2,2\nA3,3\n{lots}")] {
            assert_eq!(why(&text), None, "{text}");
        }
    }
}
