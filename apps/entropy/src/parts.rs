//! A parts list of a board names several parts in one row: "C1, C4, C7-C9". One more capacitor makes another row of it, and
//! says nothing of the others. So each part is followed on its own: which are new, which are gone, and which have something
//! else beside them now.
//!
//! The cells are read as `apps/voltage/src/bom.rs` reads them: commas, semicolons and spaces part the designators, and
//! R1-R4 or R1-4 is a range. A range counts here only when the quantity says so, or when it is written out and no quantity
//! says anything else.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::lists::{Change, Judged, List, Mode, Pair, Two};
use crate::workbook::{Page, Value};

/// Designators that share a row in each list.
#[derive(Debug, Clone, PartialEq)]
pub struct Together {
    pub names: Vec<String>,
    /// The old row and the new one.
    pub row: Two<u32>,
    /// What stands beside them and changed, and what could not be checked.
    pub changed: Vec<Change>,
    pub open: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parts {
    /// The column of the designators, and that of the quantity, as places in `Found::pairs`.
    pub pair: usize,
    pub quantity: Option<usize>,
    /// Columns that only count the rows.
    pub counts: Vec<usize>,
    /// How many parts each list names.
    pub total: Two<usize>,
    /// The designators of each row that are only in the old list, and only in the new one.
    pub only: Two<Vec<(Vec<String>, u32)>>,
    /// Parts with something else beside them now, those first whose row has no partner.
    pub changed: Vec<Together>,
    /// Parts that only stand together with others than before.
    pub regrouped: Vec<Together>,
    /// What nobody can say, in a sentence for each.
    pub unsure: Vec<String>,
    /// Rows whose quantity is another number than their designators: the list, the row, the quantity and the count.
    pub wrong: Vec<(usize, u32, String, usize)>,
    /// Rows that differ and name no part: changed, only in the new list, only in the old one.
    pub loose: [usize; 3],
    /// Rows with the same designators and another quantity.
    pub quantities: usize,
    pub notes: Vec<String>,
}

const NAMES: &[&str] = &["reference", "references", "ref", "refs", "designator", "designators", "refdes", "referencedesignator", "referencedesignators", "parts"];
const QUANTITY: &[&str] = &["qty", "quantity", "qnty", "count", "menge", "anzahl"];

fn bare(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
}

fn split(cell: &str) -> impl Iterator<Item = &str> {
    cell.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty())
}

/// "R12" as R and 12.
fn name(s: &str) -> Option<(&str, u64)> {
    let (p, n) = s.split_at(s.find(|c: char| c.is_ascii_digit())?);
    Some((p, n.parse().ok().filter(|_| n.bytes().all(|b| b.is_ascii_digit()))?))
}

/// The parts of R12-R15 or R12-15, and whether both ends are written out.
fn range(t: &str) -> Option<(Vec<String>, bool)> {
    let (low, high) = t.split_once('-')?;
    let (p, a) = name(low).filter(|n| !n.0.is_empty())?;
    let (q, b) = name(high)?;
    let whole = !q.is_empty();
    (p == q || !whole).then_some(())?;
    (a < b && b - a <= 10_000).then(|| ((a..=b).map(|n| format!("{p}{n}")).collect(), whole))
}

/// Letters and then a number: R12, USB1, RB2, U4A.
pub(crate) fn usual(t: &str) -> bool {
    let t = t.strip_suffix(|c: char| c.is_ascii_alphabetic()).filter(|t| t.ends_with(|c: char| c.is_ascii_digit())).unwrap_or(t);
    t.starts_with(|c: char| c.is_ascii_alphabetic()) && t.ends_with(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// The designators of a cell, or why nobody can say which they are.
fn read(cell: &str, quantity: Option<f64>) -> Result<Vec<String>, String> {
    let all: Vec<&str> = split(cell).collect();
    let ranges: Vec<Option<(Vec<String>, bool)>> = all.iter().map(|t| range(t)).collect();
    let plain = || all.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    if ranges.iter().all(Option::is_none) {
        return Ok(plain());
    }
    let whole: Vec<String> = all.iter().zip(&ranges).flat_map(|(t, r)| r.as_ref().map_or_else(|| vec![t.to_string()], |r| r.0.clone())).collect();
    let says = |q: &str| Err(format!("\"{}\" can be {} parts or {}. {q} These parts were not compared", cell.trim(), whole.len(), all.len()));
    match quantity {
        Some(q) if q == whole.len() as f64 => Ok(whole),
        Some(q) if q == all.len() as f64 => Ok(plain()),
        Some(q) => says(&format!("The quantity is {q}. Correct it, or write out each designator.")),
        None if ranges.iter().flatten().all(|r| r.1) => Ok(whole),
        None => says("No quantity is given. Write out each designator."),
    }
}

fn number(v: &Value) -> Option<f64> {
    match v { Value::Number(n) | Value::Percent(n) => Some(*n), Value::Text(t) => t.trim().parse().ok().filter(|n: &f64| n.is_finite()), _ => None }
}

/// Follows each part, when both lists have a column that is clearly one of designators: by its name, by its cells, with more
/// than one of them in some cell, and nearly all of them in one row only. `hold` holds one cell of two rows against each other.
pub(crate) fn follow(pages: Two<&Page>, lists: &Two<List>, pairs: &[Pair], hold: impl Fn(&Pair, Two<u32>) -> Judged) -> Option<Parts> {
    let rows = |s: usize| 0..lists[s].rows.len() as u32;
    let named = |p: &Pair, all: &[&str]| [0, 1].iter().any(|s| all.contains(&bare(&lists[*s].names[p.at[*s]]).as_str()));
    let cell = |s: usize, p: &Pair, r: u32| lists[s].cell(pages[s], r, p.at[s]);
    let clear = |p: &&Pair| named(p, NAMES) && {
        let each = [0, 1].map(|s| rows(s).filter_map(|r| if let Value::Text(t) = cell(s, p, r) { Some(split(t).collect::<Vec<_>>()) } else { None }).collect::<Vec<_>>());
        // "Parts" is also what other lists call their column, so there nearly all have to be designators.
        let most = if named(p, &NAMES[..NAMES.len() - 1]) { 80 } else { 95 };
        each.iter().all(|e| { let t = e.iter().map(Vec::len).sum::<usize>(); t > 0 && e.iter().flatten().filter(|t| usual(t)).count() * 100 >= t * most }) && each.iter().flatten().any(|c| c.len() > 1 && c.iter().all(|t| usual(t)) || c.iter().any(|t| range(t).is_some()))
    };
    let pair = pairs.iter().position(|p| clear(&p))?;
    let p = &pairs[pair];
    let mut out = Parts { pair, quantity: pairs.iter().position(|p| named(p, QUANTITY)), ..Parts::default() };
    // "Item 1, 2, 3": a row that was put in changes it for all rows below, and for no part.
    out.counts = (0..pairs.len()).filter(|n| *n != pair && Some(*n) != out.quantity && [0, 1].iter().all(|s| {
        let v: Vec<Option<f64>> = rows(*s).map(|r| number(cell(*s, &pairs[*n], r))).collect();
        v.len() > 2 && v.windows(2).filter(|w| matches!(w, [Some(a), Some(b)] if *b == a + 1.)).count() * 10 >= (v.len() - 1) * 8
    })).collect();

    let mut place: Two<HashMap<String, u32>> = [HashMap::new(), HashMap::new()];
    let mut order: Two<Vec<String>> = [vec![], vec![]];
    let mut twice: Two<HashSet<String>> = [HashSet::new(), HashSet::new()];
    // Parts of cells that nobody can read: what may stand there is neither new nor gone.
    let mut dark: HashSet<String> = HashSet::new();
    let which = ["old", "new"];
    for s in [0, 1] {
        let quantity = |r: u32| out.quantity.and_then(|q| number(cell(s, &pairs[q], r)));
        let mut counted = vec![];
        for r in rows(s) {
            let v = cell(s, p, r);
            if *v == Value::Empty {
                continue;
            }
            let t = v.to_string();
            match read(&t, quantity(r)) {
                Ok(all) => {
                    if let Some(q) = quantity(r) {
                        counted.push((r, q, all.len()));
                    }
                    for d in all {
                        if place[s].insert(d.clone(), r).is_some() { _ = twice[s].insert(d) } else { order[s].push(d) }
                    }
                }
                Err(why) => {
                    out.unsure.push(format!("Row {} of the {} list: {why}.", lists[s].at(pages[s], r), which[s]));
                    split(&t).for_each(|t| { dark.insert(t.into()); dark.extend(range(t).map(|r| r.0).unwrap_or_default()) });
                }
            }
        }
        // The quantity for ten boards is ten times as many in every row, and no mistake.
        let times = counted.first().map(|c| c.1 / c.2 as f64).filter(|k| *k > 1. && k.fract() == 0. && counted.len() > 2 && counted.iter().all(|c| c.1 == k * c.2 as f64));
        match times {
            Some(k) => out.notes.push(format!("In every row of the {} list, the quantity is {k} times the number of designators.", which[s])),
            None => out.wrong.extend(counted.iter().filter(|c| c.1 != c.2 as f64).map(|c| (s, c.0, crate::workbook::plain(c.1), c.2))),
        }
    }
    // In the list of a harness a connector stands in the row of each thing that belongs to it. That is no list of parts.
    if [0, 1].iter().any(|s| twice[*s].len() * 4 > place[*s].len()) {
        return None;
    }
    let mut both: Vec<String> = twice.iter().flatten().cloned().collect();
    both.sort();
    both.dedup();
    if !both.is_empty() {
        out.unsure.push(format!("{} {} listed in more than one row. Not compared by designator.", both.join(", "), if both.len() == 1 { "is" } else { "are" }));
    }
    out.total = [0, 1].map(|s| order[s].len());
    let told = |d: &String| !dark.contains(d) && !twice.iter().any(|t| t.contains(d));
    let mut pairs_of: BTreeMap<Two<u32>, Vec<String>> = BTreeMap::new();
    for s in [0, 1] {
        let mut alone: Vec<(Vec<String>, u32)> = vec![];
        for d in order[s].iter().filter(|d| told(d)) {
            let r = place[s][d];
            match place[1 - s].get(d) {
                Some(b) if s == 0 => pairs_of.entry([r, *b]).or_default().push(d.clone()),
                Some(_) => {}
                None => match alone.last_mut() { Some(a) if a.1 == r => a.0.push(d.clone()), _ => alone.push((vec![d.clone()], r)) },
            }
        }
        out.only[s] = alone;
    }
    for (row, names) in pairs_of {
        let mut g = Together { names, row, changed: vec![], open: vec![] };
        for (n, q) in pairs.iter().enumerate().filter(|(n, q)| *n != pair && Some(*n) != out.quantity && !out.counts.contains(n) && q.mode != Mode::Out) {
            match hold(q, row) {
                Judged::Changed(say) => g.changed.push(Change { row, pair: n as u16, say }),
                Judged::Open(say) => g.open.push(Change { row, pair: n as u16, say }),
                _ => {}
            }
        }
        // The same designators in both rows: where nothing else changed, there is nothing to tell.
        let set = |s: usize| read(&cell(s, p, row[s]).to_string(), out.quantity.and_then(|q| number(cell(s, &pairs[q], row[s])))).map(|v| v.into_iter().collect::<HashSet<_>>());
        let same = set(0) == set(1);
        if !g.changed.is_empty() || !g.open.is_empty() { out.changed.push(g) } else if !same { out.regrouped.push(g) }
    }
    // What the rows do not show stands first: parts whose row has no partner.
    out.changed.sort_by_key(|g| matches!(hold(p, g.row), Judged::Same | Judged::Equal(_)));
    Some(out)
}

impl Parts {
    /// Looks at the changes of the rows for what no designator shows.
    pub(crate) fn beside(&mut self, pages: Two<&Page>, lists: &Two<List>, pairs: &[Pair], changed: &[Change], only: &Two<Vec<u32>>) {
        let names_none = |s: usize, r: u32| *lists[s].cell(pages[s], r, pairs[self.pair].at[s]) == Value::Empty;
        let rows: HashSet<Two<u32>> = changed.iter().map(|c| c.row).filter(|r| names_none(0, r[0]) && names_none(1, r[1])).collect();
        self.loose = [rows.len(), only[1].iter().filter(|r| names_none(1, **r)).count(), only[0].iter().filter(|r| names_none(0, **r)).count()];
        let moved: HashSet<Two<u32>> = changed.iter().filter(|c| c.pair as usize == self.pair).map(|c| c.row).chain(rows).collect();
        self.quantities = changed.iter().filter(|c| Some(c.pair as usize) == self.quantity && !moved.contains(&c.row)).count();
    }

    /// New, gone, and changed parts.
    pub fn sum(&self) -> [usize; 3] {
        let n = |v: &[(Vec<String>, u32)]| v.iter().map(|g| g.0.len()).sum();
        [n(&self.only[1]), n(&self.only[0]), self.changed.iter().filter(|g| !g.changed.is_empty()).map(|g| g.names.len()).sum()]
    }
}
