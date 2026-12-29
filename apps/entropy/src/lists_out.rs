//! Two lists held against each other, as a report: the page and the workbook of `quarter_report`, words for a terminal,
//! and JSON.

use std::collections::{BTreeMap, HashSet};

use quarter_report::{Cell, Part, Report, Source, Table};
use serde_json::{Value as Json, json};

use crate::lists::{Both, Change, Choice, Found, Mode, Say, Two, Work, remark};
use crate::workbook::{Page, Value, plain};

/// The page shows so many rows of a table. The workbook has the others.
const PAGE: usize = 300;
/// The workbook takes so many of each. More of them say that the key is wrong, and nobody reads them.
const SHEET: usize = 200_000;

const HOW: &[&str] = &[
    "Rows of the old and the new list are matched by key. Rows with a duplicate key were compared as a group. If both lists have the same rows, in any order, they are equal. If not, the rows cannot be matched. They were not compared, and are listed. If only one list has the key, its rows are listed as removed or added.",
    "A row or column that only moved is not a change.",
    "Numbers are compared by value: 1.0 equals 1. In the key and in columns such as part number and revision, the text is compared: there 1.10 is different from 1.1. Digits after the fifteenth are ignored, as in Excel.",
    "Numbers with leading zeros, such as 00123, and whole numbers with more than 15 digits are compared as text.",
    "The other cells of a column show whether a comma is a decimal or a thousands separator. If they do not show it, the cell is not checked.",
    "Formula results are those saved in the file. Nothing was recalculated. In two workbooks, formulas with the same result were compared too, relative to their cells. A formula that was replaced by a typed value is a change. A formula that changed but has the same result is listed once for each column. The cause can be a longer range, an inserted column, or a mistake.",
    "The rows above the header were compared as whole lines. The sheet names were compared too.",
    "A cell that is merged over several rows applies to each of them.",
    "Colors, comments and images were not compared. Of number formats, only a unit or currency was compared, where both cells show one, such as 0 \"mm\" and 0 \"in\".",
];

/// What came out, over all sheets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sum {
    pub cells: usize,
    pub rows: usize,
    pub added: usize,
    pub removed: usize,
    /// The names of the columns that are only in the new list, only in the old one, and that have a new name.
    pub columns: [Vec<String>; 3],
    /// Lines above the list, and names of sheets.
    pub beside: usize,
    /// Rows of the old and of the new list that were not compared.
    pub open_rows: Two<usize>,
    /// Cells that were not checked, and the columns they are in.
    pub open_cells: usize,
    pub open_in: Vec<String>,
    /// Cells with the same result from another formula.
    pub formulas: usize,
    /// Columns that a person left out, and rows above the names that stand in one file only.
    pub left_out: Vec<String>,
    pub unheld: usize,
    /// Cells that are written differently and were taken as the same.
    pub taken: usize,
    /// How many lists name parts by designators, and how many of those parts are new, gone and changed.
    pub boards: usize,
    pub parts: [usize; 3],
    /// Parts that could not be followed, or not in every column.
    pub parts_open: usize,
    /// What the designators cannot show: rows without one that changed, came and went, and rows with another quantity.
    pub loose: [usize; 3],
    pub quantities: usize,
    /// Files and sheets of which something is missing.
    pub missing: usize,
    /// Nothing of one list was held against the other. Never said as "no difference".
    pub nothing: bool,
}

fn found(w: &Work) -> impl Iterator<Item = (&Both, &Found)> {
    w.pairs.iter().filter_map(|p| Some((p, p.found.as_ref().ok()?)))
}

/// Nothing differs in this sheet, nothing was left out, and nothing has to be looked at.
pub fn quiet(f: &Found) -> bool {
    let s = sum_of(f);
    s.same() && s.whole() && s.taken == 0 && f.doubt.is_none() && f.parts.as_ref().is_none_or(|p| p.wrong.is_empty())
}

/// The sheets in the order in which a person wants them: those that differ, and those of which not all was compared. Then
/// the others, which take one line together.
pub fn order(w: &Work) -> (Vec<usize>, Vec<usize>) {
    let rest = |i: &usize| w.pairs.len() > 1 && w.pairs[*i].found.as_ref().is_ok_and(quiet);
    let (last, mut first): (Vec<usize>, Vec<usize>) = (0..w.pairs.len()).partition(rest);
    first.sort_by_key(|i| w.pairs[*i].found.as_ref().is_ok_and(|f| sum_of(f).same()));
    (first, last)
}

/// "102 sheets were compared completely and have no differences: Index, 1, 2."
pub fn quiet_line(w: &Work) -> Option<String> {
    let names: Vec<String> = order(w).1.into_iter().map(|i| title(w, &w.pairs[i])).collect();
    (!names.is_empty()).then(|| format!("{} compared completely and {} no differences: {}.", if names.len() == 1 { "1 sheet was".into() } else { format!("{} sheets were", names.len()) }, if names.len() == 1 { "has" } else { "have" }, names.join(", ")))
}

/// Cells with the same formula and no result, as one line for the column: how many, and where the first are.
pub fn unsaved(pages: Two<&Page>, f: &Found, u: &crate::lists::Unsaved) -> (String, String) {
    let first: Vec<String> = u.rows.iter().take(3).map(|r| key(pages[1], f, 1, r[1])).collect();
    let such = match first.as_slice() { [a] => a.clone(), [a, b] => format!("{a} and {b}"), [a, b, c] if u.rows.len() == 3 => format!("{a}, {b} and {c}"), [a, b, c] => format!("such as {a}, {b} and {c}"), _ => String::new() };
    (if u.rows.len() == 1 { "1 cell".into() } else { format!("{} cells", u.rows.len()) }, such)
}

/// One column of some parts: its name and its value in the old and in the new list.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub name: Two<String>,
    pub value: Two<Option<String>>,
    /// The two values could not be held against each other.
    pub open: bool,
}

impl Line {
    /// The name and the value in one list.
    pub fn of(&self, s: usize) -> Option<(&str, &str)> {
        self.value[s].as_deref().map(|v| (self.name[s].as_str(), if v.is_empty() { "(empty)" } else { v }))
    }
}

/// What is told of some parts: the designators, what became of them, the cells beside them, and the rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub names: Vec<String>,
    pub what: &'static str,
    pub lines: Vec<Line>,
    pub at: Two<Option<u32>>,
}

impl Told {
    /// All that one list has for them, as one text.
    pub fn text(&self, s: usize) -> String {
        self.lines.iter().filter_map(|l| l.of(s).map(|(n, v)| format!("{n}: {v}{}", if l.open { " (not checked)" } else { "" }))).collect::<Vec<_>>().join("; ")
    }
}

/// Designators for a narrow column: up to eight as they are, "Q1 to Q28 (28)" if none is missing between them, and else
/// the first ones and how many more there are.
pub fn few(names: &[String]) -> String {
    const ALL: usize = 8;
    if names.len() <= ALL {
        return names.join(", ");
    }
    let split = |n: &String| { let i = n.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + n[i..].chars().next().map_or(1, char::len_utf8)); Some((n[..i].to_string(), n[i..].parse::<u64>().ok()?, n.len() - i)) };
    let parts: Option<Vec<_>> = names.iter().map(split).collect();
    // R9 and R10, or R09 and R10. R1, R02 is neither, and is not called a run.
    let run = parts.is_some_and(|p| p.windows(2).all(|w| w[0].0 == w[1].0 && w[0].1 + 1 == w[1].1) && (p.iter().all(|x| x.2 == p[0].2) || p.iter().all(|x| x.1.to_string().len() == x.2)));
    if run { format!("{} to {} ({})", names[0], names[names.len() - 1], names.len()) } else { format!("{} and {} more", names[..ALL - 2].join(", "), names.len() - (ALL - 2)) }
}

pub fn parts(pages: Two<&Page>, f: &Found) -> Vec<Told> {
    (0..).map_while(|i| part(pages, f, i)).collect()
}

/// One of them. The window asks for those in sight.
pub fn part(pages: Two<&Page>, f: &Found, mut i: usize) -> Option<Told> {
    let p = f.parts.as_ref()?;
    let rows = |row: Two<u32>| [0, 1].map(|s| Some(f.lists[s].at(pages[s], row[s])));
    if let Some(g) = p.changed.get(i) {
        let lines = g.changed.iter().map(|c| (c, false)).chain(g.open.iter().map(|c| (c, true))).map(|(c, open)| Line { name: [0, 1].map(|s| f.lists[s].names[f.pairs[c.pair as usize].at[s]].clone()), value: { let [a, b] = cells(pages, f, c).map(ToString::to_string); match crate::lists::other_units(pages, &f.lists, &f.pairs[c.pair as usize], c.row) { Some([x, y]) => [Some(format!("{a} {x}")), Some(format!("{b} {y}"))], None => [Some(a), Some(b)] } }, open }).collect();
        return Some(Told { names: g.names.clone(), what: if g.changed.is_empty() { "not checked" } else { "changed" }, lines, at: rows(g.row) });
    }
    i -= p.changed.len();
    for s in [1, 0] {
        if let Some((names, r)) = p.only[s].get(i) {
            let l = &f.lists[s];
            let aside: Vec<usize> = [p.pair].into_iter().chain(p.quantity).chain(p.counts.iter().copied()).map(|n| f.pairs[n].at[s]).collect();
            let one = |t: String| { let mut both = [None, None]; both[s] = Some(t); both };
            let lines = (0..l.cols.len()).filter(|c| !aside.contains(c)).map(|c| (c, l.cell(pages[s], *r, c))).filter(|c| *c.1 != Value::Empty).map(|(c, v)| Line { name: one(l.names[c].clone()).map(Option::unwrap_or_default), value: one(v.to_string()), open: false }).collect();
            let mut at = [None; 2];
            at[s] = Some(l.at(pages[s], *r));
            return Some(Told { names: names.clone(), what: ["removed", "added"][s], lines, at });
        }
        i -= p.only[s].len();
    }
    p.regrouped.get(i).map(|g| Told { names: g.names.clone(), what: "moved to another row, unchanged", lines: vec![], at: rows(g.row) })
}

/// Of the parts: what nobody can say, and where the quantity is another number than the designators.
pub fn parts_open(pages: Two<&Page>, f: &Found) -> (Vec<String>, Vec<String>) {
    let Some(p) = &f.parts else { return (vec![], vec![]) };
    (p.unsure.clone(), p.wrong.iter().map(|(s, r, q, n)| format!("Row {} of the {} list: quantity is {q}, but {n} {} listed.", f.lists[*s].at(pages[*s], *r), ["old", "new"][*s], if *n == 1 { "designator is" } else { "designators are" })).chain(p.notes.iter().cloned()).collect())
}

pub fn sum_of(f: &Found) -> Sum {
    let column_of = |n: &usize| column(f, *n);
    let cells_in: std::collections::BTreeSet<usize> = f.open.iter().map(|c| c.pair as usize).chain(f.unsaved.iter().map(|u| u.pair as usize)).collect();
    let mut s = Sum {
        cells: f.changed.len(),
        rows: f.changed_rows,
        added: f.only[1].len(),
        removed: f.only[0].len(),
        columns: [
            f.alone[1].iter().map(|c| f.lists[1].names[*c].clone()).collect(),
            f.alone[0].iter().map(|c| f.lists[0].names[*c].clone()).collect(),
            f.pairs.iter().filter(|p| p.renamed.is_some() || p.respelled == Some(true)).map(|p| format!("{} to {}", f.lists[0].names[p.at[0]], f.lists[1].names[p.at[1]])).collect(),
        ],
        beside: f.beside.len(),
        open_rows: [0, 1].map(|s| f.twice.iter().map(|t| t.rows[s].len()).sum::<usize>() + f.blank[s].len()),
        open_cells: f.open.len() + f.unsaved.iter().map(|u| u.rows.len()).sum::<usize>(),
        open_in: cells_in.iter().map(column_of).collect(),
        formulas: f.formulas.iter().map(|o| o.count).sum(),
        left_out: (0..f.pairs.len()).filter(|n| f.pairs[*n].mode == Mode::Out).map(|n| column(f, n)).collect(),
        unheld: f.unheld,
        taken: f.equal.iter().filter(|c| c.say != Say::Stored).count(),
        loose: [f.changed_rows, f.only[1].len(), f.only[0].len()],
        ..Sum::default()
    };
    if let Some(p) = &f.parts {
        (s.boards, s.parts) = (1, p.sum());
        s.parts_open = p.unsure.len() + p.changed.iter().filter(|g| !g.open.is_empty()).count();
        s.loose = p.loose;
        s.quantities = p.quantities;
    }
    s
}

pub fn sum(w: &Work) -> Sum {
    // A column of many sheets is named once.
    let join = |mut a: Vec<String>, b: Vec<String>| { b.into_iter().for_each(|x| if !a.contains(&x) { a.push(x) }); a };
    let mut s = found(w).map(|f| sum_of(f.1)).fold(Sum::default(), |a, b| {
        let ([x, y, z], [l, m, n]) = (a.columns, b.columns);
        Sum { cells: a.cells + b.cells, rows: a.rows + b.rows, added: a.added + b.added, removed: a.removed + b.removed, columns: [join(x, l), join(y, m), join(z, n)], open_rows: [0, 1].map(|i| a.open_rows[i] + b.open_rows[i]), open_cells: a.open_cells + b.open_cells, open_in: join(a.open_in, b.open_in), formulas: a.formulas + b.formulas, beside: a.beside + b.beside, left_out: join(a.left_out, b.left_out), unheld: a.unheld + b.unheld, taken: a.taken + b.taken, boards: a.boards + b.boards, parts: [0, 1, 2].map(|i| a.parts[i] + b.parts[i]), parts_open: a.parts_open + b.parts_open, loose: [0, 1, 2].map(|i| a.loose[i] + b.loose[i]), quantities: a.quantities + b.quantities, missing: 0, nothing: false }
    });
    s.missing = missing(w).len();
    // No pair of sheets was compared, or no row of one list was ever held against a row of the other.
    s.nothing = found(w).all(|(_, f)| f.matched.is_empty() && f.grouped.is_empty() && f.blank_grouped[1].is_empty() && f.parts.is_none());
    s
}

fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// "Total and Price", "A, B, C, D and 3 more columns". A header can be a whole sentence: its beginning is enough here, and
/// one with a comma or an "and" in it stands in quotes.
fn names(v: &[String]) -> String {
    const MOST: usize = 40;
    let all: Vec<String> = v.iter().take(5).map(|n| {
        let n = if n.chars().count() > MOST { format!("{}…", n.chars().take(MOST).collect::<String>().trim_end()) } else { n.clone() };
        if [",", " and ", " or ", "…"].iter().any(|x| n.contains(x)) { format!("\"{n}\"") } else { n }
    }).collect();
    match all.as_slice() {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., b] if v.len() <= 5 => format!("{} and {b}", a.join(", ")),
        _ => format!("{} and {} more columns", all[..4].join(", "), v.len() - 4),
    }
}

impl Sum {
    pub fn same(&self) -> bool {
        self.cells + self.added + self.removed + self.beside == 0 && self.columns.iter().all(Vec::is_empty)
    }

    /// Nothing at all was left out.
    pub fn whole(&self) -> bool {
        self.compared() && self.formulas + self.missing == 0
    }

    /// Every row, cell, column and line of the two lists was held against its partner.
    pub fn compared(&self) -> bool {
        self.open_rows == [0, 0] && self.open_cells + self.unheld == 0 && self.left_out.is_empty()
    }

    /// 0 the same, 1 something differs, 5 the same as far as it was compared, and not everything was.
    pub fn exit_code(&self) -> i32 {
        if !self.same() { 1 } else if self.nothing || !self.whole() { 5 } else { 0 }
    }

    /// "1 row in each file", "2 rows in the old file and 3 in the new file".
    pub fn rows_open(&self) -> Option<String> {
        match self.open_rows {
            [0, 0] => None,
            [a, b] if a == b => Some(format!("{} in each file", many(a, "row", "rows"))),
            [a, 0] => Some(format!("{} in the old file", many(a, "row", "rows"))),
            [0, b] => Some(format!("{} in the new file", many(b, "row", "rows"))),
            [a, b] => Some(format!("{} in the old file and {b} in the new file", many(a, "row", "rows"))),
        }
    }

    /// "26 cells in Total and Price".
    pub fn cells_open(&self) -> Option<String> {
        (self.open_cells > 0).then(|| format!("{} in {}", many(self.open_cells, "cell", "cells"), names(&self.open_in)))
    }

    /// What was not checked, as the end of "Not checked: ".
    fn open(&self) -> String {
        let above = (self.unheld > 0).then(|| format!("{} above the header", many(self.unheld, "row", "rows")));
        let v: Vec<String> = [self.rows_open(), above, self.cells_open()].into_iter().flatten().collect();
        match v.as_slice() { [] => String::new(), [a] => a.clone(), [a @ .., b] => format!("{}, and {b}", a.join(", ")) }
    }

    /// The answer, and below it what it was counted from. A list of designators is answered by designator: its rows are
    /// only how the parts are put together. Another list is answered by row, and has nothing below.
    pub fn lines(&self) -> (String, String) {
        let mut rows = vec![];
        if self.cells > 0 {
            rows.push(format!("{} in {}", many(self.cells, "cell changed", "cells changed"), many(self.rows, "row", "rows")));
        }
        if self.added > 0 {
            rows.push(many(self.added, "row added", "rows added"));
        }
        if self.removed > 0 {
            rows.push(many(self.removed, "row removed", "rows removed"));
        }
        if self.beside > 0 {
            rows.push(many(self.beside, "line outside the table changed", "lines outside the table changed"));
        }
        let columns: Vec<String> = self.columns.iter().zip(["added", "removed", "renamed"]).filter(|c| !c.0.is_empty()).map(|(v, what)| format!("{} {what}: {}.", if v.len() == 1 { "Column" } else { "Columns" }, names(v))).collect();
        let (mut head, mut below) = (vec![], vec![]);
        if self.same() {
            head.push(if self.nothing { "Nothing was compared." } else if self.whole() { "No difference was found." } else { "No difference was found in what was compared." }.to_string());
        } else if self.boards > 0 {
            let [new, gone, changed] = self.parts;
            head.push(format!("By designator: {changed} changed, {new} added, {gone} removed{}.", if self.parts_open > 0 { ", not all checked" } else { "" }));
            // What the designators do not show must not be missing from the answer.
            if self.quantities > 0 {
                head.push(format!("Quantity changed in {}.", many(self.quantities, "row with the same designators", "rows with the same designators")));
            }
            if self.loose != [0; 3] {
                let [changed, new, gone] = self.loose;
                head.push(format!("Rows without a designator: {changed} changed, {new} added, {gone} removed."));
            }
            if !rows.is_empty() {
                below.push(format!("By row: {}.", rows.join(", ")));
            }
            below.extend(columns);
        } else {
            if !rows.is_empty() {
                head.push(format!("{}.", rows.join(", ")));
            }
            head.extend(columns);
        }
        let open = self.open();
        if !open.is_empty() {
            head.push(format!("Not checked: {open}."));
        }
        if !self.left_out.is_empty() {
            head.push(format!("{} excluded by the user: {}.", if self.left_out.len() == 1 { "Column" } else { "Columns" }, names(&self.left_out)));
        }
        if self.formulas > 0 {
            head.push(format!("{} changed with the same result.", many(self.formulas, "formula", "formulas")));
        }
        if self.same() && self.taken > 0 {
            head.push(format!("{} differently and {} treated as equal.", many(self.taken, "cell is written", "cells are written"), if self.taken == 1 { "was" } else { "were" }));
        }
        if self.missing > 0 {
            head.push(format!("{} not checked.", many(self.missing, "sheet or part of a file was", "sheets or parts of files were")));
        }
        (head.join(" "), below.join(" "))
    }

    /// The line above everything.
    pub fn line(&self) -> String {
        let (head, below) = self.lines();
        if below.is_empty() { head } else { format!("{head} {below}") }
    }

    /// What a list of sheets says of one of them, and whether a person has to look at it because something was left out.
    pub fn short(&self) -> (String, bool) {
        let differs = match self.rows + self.added + self.removed { _ if self.same() => None, 0 => Some("differs".to_string()), 1 => Some("1 row differs".into()), n => Some(format!("{n} rows differ")) };
        match (differs, self.compared()) {
            (Some(d), true) => (d, false),
            (Some(d), false) => (format!("{d}, not all checked"), true),
            (None, false) => ("not all checked".into(), true),
            (None, true) if self.formulas > 0 => (if self.formulas == 1 { "formula changed" } else { "formulas changed" }.into(), true),
            (None, true) => ("no difference".into(), false),
        }
    }
}

/// Sheets and parts of files that were held against nothing.
pub fn missing(w: &Work) -> Vec<String> {
    let mut out: Vec<String> = w.books.iter().flat_map(|b| b.missing.iter().map(move |m| format!("{}: {m}.", b.name))).collect();
    out.extend(w.pairs.iter().filter_map(|p| Some(format!("{}: {}.", title(w, p), p.found.as_ref().err()?))));
    for s in [0, 1] {
        out.extend(w.alone(s).into_iter().map(|i| &w.books[s].pages[i]).filter(|p| !p.rows.is_empty() || p.refused.is_some()).map(|p| format!("The sheet \"{}\"{} in the {} file was not compared. It has no matching sheet.", p.name, if p.hidden { " (hidden)" } else { "" }, ["old", "new"][s])));
    }
    out
}

/// What a pair of sheets is called.
pub fn title(w: &Work, p: &Both) -> String {
    let [a, b] = w.pages(p.at);
    let name = if a.name == b.name || b.name.is_empty() { a.name.clone() } else if a.name.is_empty() { b.name.clone() } else { format!("{} and {}", a.name, b.name) };
    let name = if name.is_empty() { "The list".into() } else { name };
    if a.hidden || b.hidden { format!("{name} (hidden)") } else { name }
}

/// The key of a row, as a person reads it.
pub fn key(p: &Page, f: &Found, s: usize, row: u32) -> String {
    f.key.iter().map(|k| f.lists[s].cell(p, row, f.pairs[*k].at[s]).to_string()).collect::<Vec<_>>().join(", ")
}

/// Both cells of a change.
pub fn cells<'a>(pages: Two<&'a Page>, f: &Found, c: &Change) -> Two<&'a Value> {
    [0, 1].map(|s| f.lists[s].cell(pages[s], c.row[s], f.pairs[c.pair as usize].at[s]))
}

/// What is said of a change: [`remark`], and both units where the number formats show two.
pub fn say_of(pages: Two<&Page>, f: &Found, c: &Change) -> String {
    let [a, b] = cells(pages, f, c);
    let said = if c.say == Say::Unit { String::new() } else { remark(a, b, c.say) };
    match crate::lists::other_units(pages, &f.lists, &f.pairs[c.pair as usize], c.row) {
        Some([x, y]) => format!("Unit in the number format: {x}, now {y}. {said}").trim_end().to_string(),
        None => remark(a, b, c.say),
    }
}

/// The name of a column, with the new one when it has another now.
pub fn column(f: &Found, pair: usize) -> String {
    let p = &f.pairs[pair];
    let (a, b) = (&f.lists[0].names[p.at[0]], &f.lists[1].names[p.at[1]]);
    if p.renamed.is_some() || p.respelled == Some(true) { format!("{a}, now {b}") } else { b.clone() }
}

pub fn key_name(f: &Found) -> String {
    f.key.iter().map(|k| column(f, *k)).collect::<Vec<_>>().join(", ")
}

fn cell(v: &Value) -> Cell {
    match v { Value::Number(n) => Cell::Shown(*n, plain(*n)), v => v.to_string().into() }
}

fn count(n: u32) -> Cell {
    Cell::Shown(f64::from(n), n.to_string())
}

fn changes(pages: Two<&Page>, f: &Found, all: &[Change], title: String, last: &str) -> Table {
    let head = [key_name(f).as_str(), "Column", "Old", "New", last, "Old row", "New row"].map(String::from).into();
    let rows = all.iter().take(SHEET).map(|c| {
        let [a, b] = cells(pages, f, c);
        vec![key(pages[1], f, 1, c.row[1]).into(), column(f, c.pair as usize).into(), cell(a), cell(b), say_of(pages, f, c).into(), count(f.lists[0].at(pages[0], c.row[0])), count(f.lists[1].at(pages[1], c.row[1]))]
    }).collect();
    Table { title, head, rows }
}

/// Whole rows of one list, each with its number.
fn rows(p: &Page, f: &Found, s: usize, all: &[u32], title: String) -> Table {
    let l = &f.lists[s];
    Table { title, head: std::iter::once("Row".to_string()).chain(l.names.iter().cloned()).collect(), rows: all.iter().take(SHEET).map(|r| std::iter::once(count(l.at(p, *r))).chain((0..l.cols.len()).map(|c| cell(l.cell(p, *r, c)))).collect()).collect() }
}

/// One row as a line: "R17 (row 12): Value 10k; Footprint 0603".
pub fn line(p: &Page, f: &Found, s: usize, r: u32) -> String {
    let l = &f.lists[s];
    let k: Vec<usize> = f.key.iter().map(|k| f.pairs[*k].at[s]).collect();
    let rest: Vec<String> = (0..l.cols.len()).filter(|c| !k.contains(c)).map(|c| (c, l.cell(p, r, c))).filter(|c| *c.1 != Value::Empty).map(|(c, v)| format!("{} {v}", l.names[c])).collect();
    let key = key(p, f, s, r);
    format!("{} (row {}){}", if key.trim().is_empty() { "No key" } else { &key }, l.at(p, r), if rest.is_empty() { String::new() } else { format!(": {}", rest.join("; ")) })
}

/// "R6: Comment: 10K changed to 18K; LibRef: A changed to B (row 28, now 26)".
fn part_line(t: &Told) -> String {
    let rows = match t.at { [Some(a), Some(b)] if a == b => format!("row {a}"), [Some(a), Some(b)] => format!("row {a}, now {b}"), [a, b] => a.or(b).map(|r| format!("row {r}")).unwrap_or_default() };
    let text: Vec<String> = t.lines.iter().map(|l| match (l.of(0), l.of(1)) {
        (Some((_, a)), Some((n, b))) if l.open => format!("{n}: {a} and {b} (not checked)"),
        (Some((m, a)), Some((n, b))) => format!("{n}: {a} changed to {b}{}", if m == n { String::new() } else { format!(" (column {m} in the old list)") }),
        (a, b) => a.or(b).map(|(n, v)| format!("{n}: {v}")).unwrap_or_default(),
    }).collect();
    format!("{}: {}({rows})", t.names.join(", "), if text.is_empty() { String::new() } else { format!("{} ", text.join("; ")) })
}

/// A table where the page can carry it. Else its first rows as lines, and all of them in the workbook.
fn put(parts: &mut Vec<Part>, t: Table, all: usize, lines: impl Fn(usize) -> String) {
    if all == 0 {
        return;
    }
    let name = t.title.clone();
    if all <= PAGE && t.head.len() <= 7 {
        return parts.push(Part::Table(t));
    }
    parts.push(Part::Head(name.clone()));
    if all > PAGE {
        parts.push(Part::Text(format!("These are the first {PAGE} of {all}. {}", if all > SHEET { format!("The workbook has the first {SHEET}.") } else { "The workbook has all of them.".into() })));
    }
    parts.push(Part::List((0..all.min(PAGE)).map(lines).collect()));
    parts.push(Part::Sheet(t));
}

pub fn mode_word(m: Mode) -> &'static str {
    match m { Mode::Numbers => "Numbers by value, text as written", Mode::Text => "Text as written", Mode::Out => "Not compared" }
}

/// What became of a column.
pub fn column_says(f: &Found, n: usize) -> String {
    let p = &f.pairs[n];
    let mut what = vec![];
    if f.key.contains(&n) {
        what.push("Key".to_string());
    }
    if let Some(s) = p.renamed {
        what.push(format!("Treated as the same column, renamed: {:.0} % of its cells are equal", (s * 100.).floor()));
    }
    if let Some(s) = p.respelled {
        what.push(if s { "Renamed" } else { "Same name, written differently" }.into());
    }
    if p.moved {
        what.push("Moved".into());
    }
    what.join(". ")
}

/// The columns of both lists, and what became of each.
fn columns(f: &Found, title: String) -> Table {
    let name = |s: usize, i: usize| Cell::from(f.lists[s].names[i].as_str());
    let mut rows: Vec<Vec<Cell>> = f.pairs.iter().enumerate().map(|(n, p)| vec![name(0, p.at[0]), name(1, p.at[1]), column_says(f, n).into(), mode_word(p.mode).into()]).collect();
    rows.extend(f.alone[0].iter().map(|i| vec![name(0, *i), Cell::Empty, "Only in the old list".into(), mode_word(Mode::Out).into()]));
    rows.extend(f.alone[1].iter().map(|i| vec![Cell::Empty, name(1, *i), "Only in the new list".into(), mode_word(Mode::Out).into()]));
    Table { title, head: ["Old list", "New list", "Status", "Compared as"].map(String::from).into(), rows }
}

/// How often each rule made two cells the same.
pub fn rules(f: &Found) -> Vec<(Say, usize)> {
    let mut m: BTreeMap<&str, (Say, usize)> = BTreeMap::new();
    f.equal.iter().for_each(|c| m.entry(c.say.text()).or_insert((c.say, 0)).1 += 1);
    m.into_values().collect()
}

/// What was decided for a comparison: the key, the rules, the rows with the names.
fn settings(f: &Found, ch: &Choice) -> Vec<(String, String)> {
    let yes = |b: bool| if b { "ignored" } else { "compared" };
    let head = |s: usize| f.lists[s].head.map_or("none".into(), |h| format!("row {h}"));
    vec![
        ("Key".into(), format!("{}{}", key_name(f), if ch.key.is_some() { ", selected by the user" } else { ", suggested by Entropy" })),
        ("Upper/lower case".into(), yes(ch.any_capitals).into()),
        ("Leading, trailing and double spaces".into(), yes(!ch.strict_spaces).into()),
        ("Leading zeros".into(), yes(ch.any_zeros).into()),
        ("Header row".into(), format!("old list: {}, new list: {}", head(0), head(1))),
    ]
}

pub fn report(w: &Work, company: &str) -> Report {
    let s = sum(w);
    let mut r = Report {
        title: format!("Changes from {} to {}", w.books[0].name, w.books[1].name),
        company: company.into(),
        made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
        date: quarter_report::today(),
        summary: s.line(),
        not_read: missing(w),
        sentences: true,
        how: HOW.iter().map(|h| h.to_string()).collect(),
        // Both files can have one name, in two folders. The beginning of the SHA-256 tells which is which.
        settings: w.books.iter().zip(["Old file", "New file"]).map(|(b, n)| (n.to_string(), format!("{} ({}…)", b.name, &b.sha256[..8]))).collect(),
        sources: w.books.iter().map(|b| Source { name: b.name.clone(), sha256: b.sha256.clone() }).collect(),
        last_word: "This report lists the differences between the two files. Whether a change is correct is for the engineer to decide.".into(),
        unproven: crate::unproven(),
        ..Report::default()
    };
    let many = w.pairs.len() > 1;
    let about: Vec<String> = w.books.iter().flat_map(|b| b.notes.iter().map(move |n| format!("{}: {}.", b.name, n.trim_end_matches('.')))).collect();
    if !about.is_empty() {
        r.parts.push(Part::List(about));
    }
    // The two files of the built-in example, byte for byte, also after they were swapped: the page says so itself.
    if w.books.iter().all(|b| crate::sample::BOMS.iter().any(|x| b.sha256 == quarter_report::sha256(x.1.as_bytes()))) {
        r.parts.push(Part::Text("Example data made by Entropy, not a real product.".into()));
    }
    let (first, last) = order(w);
    for (p, f) in first.iter().filter_map(|i| Some((&w.pairs[*i], w.pairs[*i].found.as_ref().ok()?))) {
        let (pages, name) = (w.pages(p.at), title(w, p));
        let of = |t: &str| if many { format!("{t}, {name}") } else { t.to_string() };
        let open = sum_of(f);
        let of_sheet = if many { format!("{name}: ") } else { String::new() };
        if let Some(n) = open.rows_open() {
            r.not_read.push(format!("{of_sheet}{n}: the key is duplicated, empty or unreadable."));
        }
        if let Some(n) = open.cells_open() {
            r.not_read.push(format!("{of_sheet}{n}. The reason is given for each."));
        }
        if let Some(d) = &f.doubt {
            r.not_read.push(format!("{}{d}", if many { format!("{name}: ") } else { String::new() }));
        }
        if f.unheld > 0 {
            r.not_read.push(format!("{}{} above the header not compared: the other list has none, or a formula has no saved result.", if many { format!("{name}: ") } else { String::new() }, if f.unheld == 1 { "1 row".into() } else { format!("{} rows", f.unheld) }));
        }
        let out: Vec<String> = (0..f.pairs.len()).filter(|n| f.pairs[*n].mode == Mode::Out).map(|n| column(f, n)).collect();
        if !out.is_empty() {
            r.not_read.push(format!("{}Columns excluded by the user: {}.", if many { format!("{name}: ") } else { String::new() }, out.join(", ")));
        }
        r.settings.extend(settings(f, &p.choice).into_iter().map(|(a, b)| (of(&a), b)));
        let about = format!("{} {} rows are equal in every cell that was compared.{}", f.why, f.matched.len() - f.changed.iter().chain(&f.open).map(|c| c.row).chain(f.unsaved.iter().flat_map(|u| u.rows.iter().copied())).collect::<HashSet<_>>().len(), if f.moved > 0 { format!(" {} rows only moved, which is not a change.", f.moved) } else { String::new() });
        if many {
            r.parts.push(Part::Item { title: name.clone(), about: format!("{} {about}", open.line()), notes: f.notes.clone() });
        } else {
            r.parts.push(Part::Text(about));
            r.parts.push(Part::List(f.notes.clone()));
        }
        let change = |c: &Change| { let [a, b] = cells(pages, f, c); let t = |v: &Value| if *v == Value::Empty { "(empty)".into() } else { v.to_string() }; format!("{}, {}: {} changed to {}. {}", key(pages[1], f, 1, c.row[1]), column(f, c.pair as usize), t(a), t(b), say_of(pages, f, c)) };
        let beside = Table { title: of("Outside the table"), head: ["Location", "Old", "New"].map(String::from).into(), rows: f.beside.iter().map(|b| vec![b.place.as_str().into(), b.text[0].as_str().into(), b.text[1].as_str().into()]).collect() };
        put(&mut r.parts, beside, f.beside.len(), |i| { let b = &f.beside[i]; format!("{}: \"{}\" changed to \"{}\"", b.place, b.text[0], b.text[1]) });
        let told = parts(pages, f);
        let big = |s: &str| { let mut c = s.chars(); c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() };
        let at_row = |r: &Option<u32>| r.map_or(Cell::Empty, count);
        let board = Table { title: of("Changes by designator"), head: ["Designators", "Change", "Old", "New", "Old row", "New row"].map(String::from).into(), rows: told.iter().take(SHEET).map(|t| vec![t.names.join(", ").into(), big(t.what).into(), t.text(0).into(), t.text(1).into(), at_row(&t.at[0]), at_row(&t.at[1])]).collect() };
        put(&mut r.parts, board, told.len(), |i| part_line(&told[i]));
        let (unsure, wrong) = parts_open(pages, f);
        r.not_read.extend(unsure.into_iter().map(|u| format!("{}{u}", if many { format!("{name}: ") } else { String::new() })));
        if !wrong.is_empty() {
            r.parts.push(Part::Head(of("Quantity does not match designators")));
            r.parts.push(Part::List(wrong));
        }
        put(&mut r.parts, changes(pages, f, &f.changed, of("Changed"), "Remark"), f.changed.len(), |i| change(&f.changed[i]));
        for (s, t) in [(1, "Added"), (0, "Removed")] {
            put(&mut r.parts, rows(pages[s], f, s, &f.only[s], of(t)), f.only[s].len(), |i| line(pages[s], f, s, f.only[s][i]));
        }
        let near = Table { title: of("Possible matches"), head: ["Removed", "Added", "Reason", "Old row", "New row"].map(String::from).into(), rows: f.near.iter().take(SHEET).map(|([a, b], why)| vec![key(pages[0], f, 0, *a).into(), key(pages[1], f, 1, *b).into(), (*why).into(), count(f.lists[0].at(pages[0], *a)), count(f.lists[1].at(pages[1], *b))]).collect() };
        put(&mut r.parts, near, f.near.len(), |i| { let ([a, b], why) = f.near[i]; format!("{} was removed and {} added. {why}.", key(pages[0], f, 0, a), key(pages[1], f, 1, b)) });
        let at = |s: usize, v: &[u32]| v.iter().take(200).map(|r| f.lists[s].at(pages[s], *r).to_string()).collect::<Vec<_>>().join(", ") + if v.len() > 200 { " and more" } else { "" };
        let twice = Table { title: of("Not checked, duplicate key"), head: [key_name(f).as_str(), "Old rows", "New rows"].map(String::from).into(), rows: f.twice.iter().take(SHEET).map(|t| vec![t.key.as_str().into(), at(0, &t.rows[0]).into(), at(1, &t.rows[1]).into()]).collect() };
        put(&mut r.parts, twice, f.twice.len(), |i| { let t = &f.twice[i]; format!("{}: old rows {}, new rows {}. Duplicate key. Not compared.", t.key, at(0, &t.rows[0]), at(1, &t.rows[1])) });
        for s in [0, 1] {
            put(&mut r.parts, rows(pages[s], f, s, &f.blank[s], of(["Not checked, no key, old", "Not checked, no key, new"][s])), f.blank[s].len(), |i| line(pages[s], f, s, f.blank[s][i]));
        }
        let cells_of = |n: usize| if n == 1 { "1 cell".to_string() } else { format!("{n} cells") };
        let others = Table { title: of("Formula changed, same result"), head: ["Column", "Old formula", "New formula", "Cells", "First in old row", "In new row"].map(String::from).into(), rows: f.formulas.iter().take(SHEET).map(|o| vec![column(f, o.pair as usize).into(), o.text[0].as_str().into(), o.text[1].as_str().into(), count(o.count as u32), count(f.lists[0].at(pages[0], o.row[0])), count(f.lists[1].at(pages[1], o.row[1]))]).collect() };
        put(&mut r.parts, others, f.formulas.len(), |i| { let o = &f.formulas[i]; format!("{}: {} changed to {} in {}", column(f, o.pair as usize), o.text[0], o.text[1], cells_of(o.count)) });
        let without = Table { title: of("Formulas without saved results"), head: ["Column", "Cells", "Location", "Reason"].map(String::from).into(), rows: f.unsaved.iter().map(|u| vec![column(f, u.pair as usize).into(), count(u.rows.len() as u32), unsaved(pages, f, u).1.into(), Say::SameFormula.text().into()]).collect() };
        put(&mut r.parts, without, f.unsaved.len(), |i| { let u = &f.unsaved[i]; let (n, at) = unsaved(pages, f, u); format!("{}: {n}, {at}. {}", column(f, u.pair as usize), Say::SameFormula.text()) });
        put(&mut r.parts, changes(pages, f, &f.open, of("Cells not checked"), "Reason"), f.open.len(), |i| change(&f.open[i]));
        if !f.equal.is_empty() {
            r.parts.push(Part::Head(of("Treated as equal")));
            r.parts.push(Part::List(rules(f).into_iter().map(|(say, n)| {
                let some: Vec<String> = f.equal.iter().filter(|c| c.say == say).take(3).map(|c| { let [a, b] = cells(pages, f, c); format!("\"{a}\" and \"{b}\" in {}", key(pages[1], f, 1, c.row[1])) }).collect();
                format!("{}: {n} {}, such as {}.", say.text(), if n == 1 { "cell" } else { "cells" }, some.join("; "))
            }).collect()));
            if f.equal.len() > SHEET {
                r.parts.push(Part::Text(format!("The workbook has the first {SHEET} of them.")));
            }
            r.parts.push(Part::Sheet(changes(pages, f, &f.equal, of("Treated as equal"), "Reason")));
        }
        r.parts.push(Part::Table(columns(f, of("Columns"))));
    }
    if let Some(q) = quiet_line(w) {
        r.parts.push(Part::Head("Sheets without differences".into()));
        r.parts.push(Part::Text(q));
        let head = ["Sheet", "Rows", "Key", "Header row", "Notes"].map(String::from).into();
        let rows = last.iter().filter_map(|i| Some((&w.pairs[*i], w.pairs[*i].found.as_ref().ok()?))).map(|(p, f)| vec![title(w, p).into(), count(f.lists[1].rows.len() as u32), key_name(f).into(), settings(f, &p.choice).pop().map(|s| s.1).unwrap_or_default().into(), f.notes.join(" ").into()]).collect();
        r.parts.push(Part::Sheet(Table { title: "Sheets without differences".into(), head, rows }));
    }
    r
}

/// For a terminal.
pub fn words(w: &Work) -> String {
    let mut s = format!("{}\n", sum(w).line());
    for (p, f) in order(w).0.into_iter().filter_map(|i| Some((&w.pairs[i], w.pairs[i].found.as_ref().ok()?))) {
        let pages = w.pages(p.at);
        s += &format!("\n{}: {}\n{}\n", title(w, p), sum_of(f).line(), f.why);
        f.doubt.iter().for_each(|d| s += &format!("  [warning]     {d}\n"));
        f.beside.iter().take(PAGE).for_each(|b| s += &format!("  [outside]     {}: \"{}\" changed to \"{}\"\n", b.place, b.text[0], b.text[1]));
        let (told, (unsure, wrong)) = (parts(pages, f), parts_open(pages, f));
        told.iter().take(PAGE).for_each(|t| s += &format!("  [part {}] {}\n", t.what, part_line(t)));
        unsure.iter().for_each(|u| s += &format!("  [part not checked] {u}\n"));
        wrong.iter().for_each(|u| s += &format!("  [quantity]    {u}\n"));
        for c in f.changed.iter().take(PAGE) {
            let [a, b] = cells(pages, f, c);
            s += format!("  [changed]     {}, {}: \"{a}\" changed to \"{b}\". {}", key(pages[1], f, 1, c.row[1]), column(f, c.pair as usize), say_of(pages, f, c)).trim_end();
            s += "\n";
        }
        for (k, tag) in [(1, "[added]      "), (0, "[removed]    ")] {
            f.only[k].iter().take(PAGE).for_each(|r| s += &format!("  {tag} {}\n", line(pages[k], f, k, *r)));
        }
        f.twice.iter().take(PAGE).for_each(|t| s += &format!("  [not checked] {}: duplicate key, {} old and {} new rows\n", t.key, t.rows[0].len(), t.rows[1].len()));
        for k in [0, 1] {
            f.blank[k].iter().take(PAGE).for_each(|r| s += &format!("  [not checked] {}\n", line(pages[k], f, k, *r)));
        }
        for u in &f.unsaved {
            let (n, at) = unsaved(pages, f, u);
            s += &format!("  [not checked] {}: {n}, {at}. {}\n", column(f, u.pair as usize), Say::SameFormula.text());
        }
        for c in f.open.iter().take(PAGE) {
            let [a, b] = cells(pages, f, c);
            s += &format!("  [not checked] {}, {}: \"{a}\" and \"{b}\". {}\n", key(pages[1], f, 1, c.row[1]), column(f, c.pair as usize), say_of(pages, f, c));
        }
        f.formulas.iter().take(PAGE).for_each(|o| s += &format!("  [formula]     {}: {} changed to {} in {}, same result\n", column(f, o.pair as usize), o.text[0], o.text[1], if o.count == 1 { "1 cell".into() } else { format!("{} cells", o.count) }));
        rules(f).into_iter().for_each(|(say, n)| s += &format!("  [equal]       {}: {n}\n", say.text()));
        for k in [0, 1] {
            f.alone[k].iter().for_each(|c| s += &format!("  [column]      \"{}\" is only in the {} list\n", f.lists[k].names[*c], ["old", "new"][k]));
        }
        f.pairs.iter().enumerate().filter(|p| p.1.renamed.is_some() || p.1.respelled.is_some()).for_each(|(n, p)| s += &format!("  [column]      \"{}\" and \"{}\". {}\n", f.lists[0].names[p.at[0]], f.lists[1].names[p.at[1]], column_says(f, n)));
        f.pairs.iter().filter(|p| p.mode == Mode::Out).for_each(|p| s += &format!("  [not checked] Column \"{}\" was excluded by the user\n", f.lists[1].names[p.at[1]]));
        f.notes.iter().for_each(|n| s += &format!("  [note]        {n}\n"));
        if [f.changed.len(), f.only[0].len(), f.only[1].len(), f.twice.len(), f.open.len()].iter().any(|n| *n > PAGE) {
            s += &format!("  Only the first {PAGE} of each kind are shown. --excel and --page write all of them.\n");
        }
    }
    quiet_line(w).iter().for_each(|q| s += &format!("\n{q}\n"));
    missing(w).iter().for_each(|m| s += &format!("[not checked]  {m}\n"));
    w.books.iter().for_each(|b| b.notes.iter().for_each(|n| s += &format!("[note]          {}: {n}\n", b.name)));
    s
}

pub fn json(w: &Work) -> Json {
    let sheets: Vec<Json> = w.pairs.iter().map(|p| {
        let pages = w.pages(p.at);
        let f = match &p.found { Ok(f) => f, Err(e) => return json!({"old": pages[0].name, "new": pages[1].name, "not_read": e}) };
        let at = |s: usize, v: &[u32]| v.iter().map(|r| f.lists[s].at(pages[s], *r)).collect::<Vec<_>>();
        let list = |v: &[Change]| v.iter().map(|c| { let [a, b] = cells(pages, f, c); json!({"key": key(pages[1], f, 1, c.row[1]), "old_row": f.lists[0].at(pages[0], c.row[0]), "new_row": f.lists[1].at(pages[1], c.row[1]), "column": f.lists[0].names[f.pairs[c.pair as usize].at[0]], "old": a.to_string(), "new": b.to_string(), "say": say_of(pages, f, c)}) }).collect::<Vec<_>>();
        let names = |s: usize, v: &[usize]| v.iter().map(|c| f.lists[s].names[*c].clone()).collect::<Vec<_>>();
        json!({
            "old": pages[0].name, "new": pages[1].name, "names_in_row": [f.lists[0].head, f.lists[1].head],
            "key": f.key.iter().map(|k| f.lists[0].names[f.pairs[*k].at[0]].clone()).collect::<Vec<_>>(), "why": f.why, "doubt": f.doubt,
            "rows": [f.lists[0].rows.len(), f.lists[1].rows.len()], "in_both": f.matched.len(),
            "changed": list(&f.changed), "added": at(1, &f.only[1]), "removed": at(0, &f.only[0]),
            "repeated": f.twice.iter().map(|t| (t, false)).chain(f.grouped.iter().map(|t| (t, true))).map(|(t, same)| json!({"key": t.key, "old": at(0, &t.rows[0]), "new": at(1, &t.rows[1]), "same": same})).collect::<Vec<_>>(),
            "no_key": [at(0, &f.blank[0]), at(1, &f.blank[1])], "no_key_same": [at(0, &f.blank_grouped[0]), at(1, &f.blank_grouped[1])],
            "other_formulas": f.formulas.iter().map(|o| json!({"column": f.lists[0].names[f.pairs[o.pair as usize].at[0]], "old": o.text[0], "new": o.text[1], "cells": o.count})).collect::<Vec<_>>(), "not_checked": list(&f.unsaved.iter().flat_map(|u| u.rows.iter().map(|r| Change { row: *r, pair: u.pair, say: Say::SameFormula })).chain(f.open.iter().copied()).collect::<Vec<_>>()),
            "parts": f.parts.as_ref().map(|p| { let name = |n: usize| f.lists[0].names[f.pairs[n].at[0]].clone(); let columns = |v: &[Change]| v.iter().map(|c| name(c.pair as usize)).collect::<Vec<_>>(); let groups = |v: &[crate::parts::Together]| v.iter().map(|g| json!({"names": g.names, "old_row": f.lists[0].at(pages[0], g.row[0]), "new_row": f.lists[1].at(pages[1], g.row[1]), "changed": columns(&g.changed), "not_checked": columns(&g.open)})).collect::<Vec<_>>(); let alone = |s: usize| p.only[s].iter().flat_map(|g| g.0.clone()).collect::<Vec<_>>(); json!({"column": name(p.pair), "quantity": p.quantity.map(name), "counts": p.counts.iter().map(|n| name(*n)).collect::<Vec<_>>(), "total": p.total, "new": alone(1), "gone": alone(0), "changed": groups(&p.changed), "regrouped": groups(&p.regrouped), "not_told": p.unsure, "wrong_quantity": p.wrong.iter().map(|(s, r, q, n)| json!([(if *s == 0 { "old" } else { "new" }), f.lists[*s].at(pages[*s], *r), q, n])).collect::<Vec<_>>()}) }), "taken_as_same": list(&f.equal),
            "perhaps_same": f.near.iter().map(|(r, why)| json!({"old": f.lists[0].at(pages[0], r[0]), "new": f.lists[1].at(pages[1], r[1]), "why": why})).collect::<Vec<_>>(),
            "columns_removed": names(0, &f.alone[0]), "columns_added": names(1, &f.alone[1]),
            "columns_renamed": f.pairs.iter().filter(|p| p.renamed.is_some()).map(|p| json!([f.lists[0].names[p.at[0]], f.lists[1].names[p.at[1]]])).collect::<Vec<_>>(),
            "columns_respelled": f.pairs.iter().filter(|p| p.respelled.is_some()).map(|p| json!([f.lists[0].names[p.at[0]], f.lists[1].names[p.at[1]]])).collect::<Vec<_>>(),
            "names_changed": f.pairs.iter().filter(|p| p.respelled == Some(true)).count(),
            "beside": f.beside.iter().map(|b| json!([b.place, b.text[0], b.text[1]])).collect::<Vec<_>>(), "unheld": f.unheld,
            "moved_rows": f.moved, "notes": f.notes,
        })
    }).collect();
    let s = sum(w);
    json!({"made_by": format!("Entropy {}", env!("CARGO_PKG_VERSION")), "files": w.books.iter().map(|b| json!({"name": b.name, "sha256": b.sha256, "notes": b.notes})).collect::<Vec<_>>(), "found": s.line(), "sheets": sheets, "left_out": missing(w), "exit_code": s.exit_code()})
}

/// Writes a file that is not there yet. One that is there stays as it is, whoever made it, also when it is a link.
pub fn write_new(to: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(to).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "the file already exists and is not overwritten. Enter a different name".into() } else { e.to_string() })?;
    f.write_all(bytes).and_then(|()| f.sync_all()).map_err(|e| {
        let _ = std::fs::remove_file(to);
        e.to_string()
    })
}

/// Says in the report that nobody chose which file is the old one, and what told it.
pub fn guessed(r: &mut Report, why: &str) {
    r.settings.insert(0, ("Old and new file".into(), format!("guessed {why}")));
}
