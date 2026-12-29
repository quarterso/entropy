//! Bars for the categories of one column: how many rows each has, or the mean of a column of numbers in each, with its
//! count (job 39).
//!
//! - A category is a word of a column of words, or a value of a column of numbers (a code such as -1 and 1). 007 and 7 are two.
//! - A row with no category, and in a mean a row with no number, is left out and counted. Nothing is taken for zero.
//! - The bars stand in the order that was asked: largest first, smallest first, by name, or as in the file.
//! - A column with more values than a chart can show is refused with the reason: it is a measurement or an id.

use crate::sheet::{Cells, Sheet, short};

/// The most bars of one chart.
pub const MOST_BARS: usize = 100;

/// The categories of a column. `rows` holds for each row its place in `names`; place 0 is no category.
#[derive(Debug, Clone, PartialEq)]
pub struct Categories {
    pub rows: Vec<u32>,
    pub names: Vec<String>,
    /// For a column of numbers, the value of each name, to sort by.
    pub keys: Option<Vec<f64>>,
    /// Words that may mean none, such as NA and -, as they stand in the file. Each is a category all the same.
    pub like_none: Vec<String>,
}

/// Words that in some files mean that a cell holds nothing: those that pandas reads as missing, and -, -- and ?, which UCI
/// files use. In others they are a level of their own, so they are never left out. The charts say that they were kept.
pub fn means_none(w: &str) -> bool {
    const NONE: [&str; 17] = ["na", "n/a", "#n/a", "#n/a n/a", "#na", "<na>", "nan", "-nan", "null", "none", "1.#ind", "1.#qnan", "-1.#ind", "-1.#qnan", "-", "--", "?"];
    let w = w.trim();
    NONE.iter().any(|n| n.eq_ignore_ascii_case(w))
}

/// The categories of the column at `at`, in the order in which they first come. More than `most` is an error with the reason.
/// Every word is a category, also NA, - or ?, as in Compare groups. Only an empty cell is none. A column of dates is named
/// by its dates.
pub fn categories(s: &Sheet, at: usize, most: usize, chart: &str) -> Result<Categories, String> {
    let c = s.columns.get(at).ok_or("There is no such column")?;
    let too_many = |k: usize| format!("{} has {k} different values, and a {chart} draws at most {most}. A column with that many values is a measurement or an id, not a category. Use Histogram to see how its values are spread, or pick a column with fewer values", c.name);
    match &c.cells {
        Cells::Words { rows, words } => {
            // The words come in the order in which the reader first met them. Some may have no row left (rows at the end that
            // held nothing are taken off), so they are counted again and kept in the same order.
            let mut used = vec![false; words.len()];
            rows.iter().for_each(|w| used[*w as usize] = true);
            let like_none: Vec<String> = words.iter().enumerate().skip(1).filter(|(i, w)| used[*i] && means_none(w)).map(|(_, w)| w.clone()).collect();
            let k = used.iter().skip(1).filter(|u| **u).count();
            if k > most {
                return Err(too_many(k));
            }
            let mut place = vec![0u32; words.len()];
            let mut names = vec![String::new()];
            for (i, w) in words.iter().enumerate().skip(1) {
                if used[i] {
                    place[i] = names.len() as u32;
                    names.push(w.clone());
                }
            }
            Ok(Categories { rows: rows.iter().map(|w| place[*w as usize]).collect(), names, keys: None, like_none })
        }
        Cells::Numbers(v) => {
            // Each value is a category: a code such as -1 and 1. The name is the shortest that reads back as the same number, so
            // two values never share a name. A date is named as a date: the reader keeps the seconds since the first one.
            // A workbook can have two columns of dates with one name, and each has its own first date, in the order of the columns.
            let nth = s.columns[..at].iter().filter(|k| k.dates && k.name == c.name).count();
            let start = if c.dates { s.starts.iter().filter(|x| x.0 == c.name).nth(nth).map(|x| x.1) } else { None };
            // To the millisecond: a time that a workbook holds as a part of a day is not exact in seconds.
            let exact = |f: f64, x: f64| ((f + x) * 1000.).round() / 1000.;
            let days = start.is_some_and(|f| v.iter().filter(|x| x.is_finite()).all(|x| exact(f, *x).rem_euclid(86_400.) == 0.));
            let name = |x: f64| match start {
                Some(f) => crate::tidy::iso(exact(f, x), !days, false),
                None => format!("{x}"),
            };
            // 007 and 7 are one number and two codes, and 1.10 and 1.1 are two revisions.
            let key = |row: usize, x: f64| (if x == 0. { 0f64.to_bits() } else { x.to_bits() }, s.code_of(c, row).map(String::from).or_else(|| s.version(c, row)));
            let mut seen: std::collections::HashMap<(u64, Option<String>), u32> = std::collections::HashMap::new();
            let (mut names, mut keys) = (vec![String::new()], vec![f64::NAN]);
            let mut rows = Vec::with_capacity(v.len());
            for (row, x) in v.iter().enumerate() {
                if !x.is_finite() {
                    rows.push(0);
                    continue;
                }
                let x = if *x == 0. { 0. } else { *x };
                let key_of = key(row, x);
                let text = key_of.1.clone();
                let at = *seen.entry(key_of).or_insert_with(|| {
                    names.push(text.unwrap_or_else(|| name(x)));
                    keys.push(x);
                    names.len() as u32 - 1
                });
                if names.len() - 1 > most {
                    // Counted to the end, so that the words say how many there are.
                    let all: std::collections::HashSet<(u64, Option<String>)> = v.iter().enumerate().filter(|x| x.1.is_finite()).map(|(row, x)| key(row, *x)).collect();
                    return Err(too_many(all.len()));
                }
                rows.push(at);
            }
            Ok(Categories { rows, names, keys: Some(keys), like_none: vec![] })
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Largest,
    Smallest,
    Name,
    File,
}

impl Order {
    pub const ALL: [Order; 4] = [Order::Largest, Order::Smallest, Order::Name, Order::File];

    /// From the word of `--sort`.
    pub fn parse(s: &str) -> Result<Order, String> {
        Order::ALL.into_iter().find(|o| o.flag().eq_ignore_ascii_case(s.trim())).ok_or_else(|| format!("--sort takes largest, smallest, name or file, not \"{s}\""))
    }

    /// The word of `--sort`.
    pub fn flag(self) -> &'static str {
        match self {
            Order::Largest => "largest",
            Order::Smallest => "smallest",
            Order::Name => "name",
            Order::File => "file",
        }
    }

    /// How the bars stand, in words.
    pub fn words(self) -> &'static str {
        match self {
            Order::Largest => "largest first",
            Order::Smallest => "smallest first",
            Order::Name => "by name",
            Order::File => "as in the file",
        }
    }

    /// The name on a button.
    pub fn button(self) -> &'static str {
        match self {
            Order::Largest => "Largest first",
            Order::Smallest => "Smallest first",
            Order::Name => "By name",
            Order::File => "As in the file",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub name: String,
    /// Rows with this category.
    pub rows: usize,
    /// For a mean: the rows of it with a number, which are the ones in the mean. For a count: the rows.
    pub n: usize,
    /// For a mean: None when no row of it has a number.
    pub mean: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bars {
    pub category: String,
    /// The column whose mean each bar is, and its unit. None: the bars are counts.
    pub value: Option<(String, String)>,
    pub order: Order,
    pub bars: Vec<Bar>,
    /// Rows of the table.
    pub rows: usize,
    /// Rows with no category, an empty cell: left out.
    pub no_category: usize,
    /// For a mean: rows with a category and no number in the value column (empty, or not a number): left out of the mean.
    pub no_number: usize,
    /// What a person should know: one category only, a category with no number, a file that was not read whole.
    pub notes: Vec<String>,
    /// The file was not read whole: lines not read, rows past the most that is read, a last number that may be cut. Or the numbers of the mean can be read in two ways.
    pub not_whole: bool,
}

/// Bars for the categories of the column at `cat`: counts, or with `value` the mean of that column in each.
pub fn bars(s: &Sheet, cat: usize, value: Option<usize>, order: Order) -> Result<Bars, String> {
    let c = s.columns.get(cat).ok_or("There is no such column")?;
    let v = match value {
        Some(i) if i == cat => return Err(format!("{} cannot be the categories and the mean of itself. Pick another column of numbers for the mean", c.name)),
        Some(i) => {
            let k = s.columns.get(i).ok_or("There is no such column")?;
            Some((k, k.numbers().ok_or_else(|| format!("{} holds words, so it has no mean. Pick a column of numbers for the mean", k.name))?))
        }
        None => None,
    };
    let cats = categories(s, cat, MOST_BARS, "bar chart")?;
    if cats.names.len() == 1 {
        return Err(format!("{} is empty in every row, so there is no category to count", c.name));
    }
    let k = cats.names.len();
    let (mut rows, mut n, mut sum) = (vec![0usize; k], vec![0usize; k], vec![0f64; k]);
    let mut no_number = 0;
    for (r, at) in cats.rows.iter().enumerate() {
        let at = *at as usize;
        rows[at] += 1;
        if at == 0 {
            continue;
        }
        if let Some((_, x)) = v {
            match x.get(r).filter(|x| x.is_finite()) {
                Some(x) => {
                    n[at] += 1;
                    sum[at] += x;
                }
                None => no_number += 1,
            }
        }
    }
    if let Some((k, _)) = v && n.iter().skip(1).all(|n| *n == 0) {
        return Err(format!("{} has no number in any row with a {}, so there is no mean", k.name, c.name));
    }
    let mut bars: Vec<Bar> = (1..k).map(|i| match v {
        Some(_) => Bar { name: cats.names[i].clone(), rows: rows[i], n: n[i], mean: (n[i] > 0).then(|| sum[i] / n[i] as f64) },
        None => Bar { name: cats.names[i].clone(), rows: rows[i], n: rows[i], mean: None },
    }).collect();
    // The place of each bar in the file, and its key for a name that is a number.
    let key = |b: &Bar| -> (usize, f64) { let i = cats.names.iter().position(|n| *n == b.name).unwrap_or(0); (i, cats.keys.as_ref().map_or(f64::NAN, |k| k[i])) };
    let height = |b: &Bar| if v.is_some() { b.mean } else { Some(b.rows as f64) };
    match order {
        Order::File => {}
        Order::Name if cats.keys.is_some() => bars.sort_by(|a, b| key(a).1.total_cmp(&key(b).1)),
        Order::Name => bars.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.name.cmp(&b.name))),
        // A bar with no number stands last either way; ties keep the order of the file.
        Order::Largest | Order::Smallest => bars.sort_by(|a, b| match (height(a), height(b)) {
            (Some(x), Some(y)) => if order == Order::Largest { y.total_cmp(&x) } else { x.total_cmp(&y) },
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }.then(key(a).0.cmp(&key(b).0))),
    }
    let mut notes = vec![];
    if bars.len() == 1 {
        notes.push(format!("There is one category only, {}, so the chart is one bar.", bars[0].name));
    }
    if v.is_some() {
        let none: Vec<&str> = bars.iter().filter(|b| b.mean.is_none()).map(|b| b.name.as_str()).collect();
        if !none.is_empty() {
            notes.push(format!("{} {} no number, so {} no mean and {} last.", list(&none), if none.len() == 1 { "has" } else { "have" }, if none.len() == 1 { "it has" } else { "they have" }, if none.len() == 1 { "stands" } else { "stand" }));
        }
    }
    let mut names = vec![c.name.as_str()];
    if let Some((k, _)) = v {
        names.push(k.name.as_str());
    }
    notes.extend(kept_words(&cats.like_none));
    let gap = not_whole(s, &names);
    // 1,250 may be a thousand times as large: a mean of such numbers is not sure either.
    let doubt = v.and_then(|(k, _)| s.doubts.get(&k.name).cloned());
    let not_whole = gap.is_some() || doubt.is_some();
    notes.extend(gap);
    notes.extend(doubt);
    Ok(Bars { category: c.name.clone(), value: v.map(|(k, _)| (k.name.clone(), k.unit.clone())), order, bars, rows: s.rows, no_category: rows[0], no_number, notes, not_whole })
}

/// Names as a person lists them: "A", "A and B", "A, B and C", and at most eight.
pub(crate) fn list(names: &[&str]) -> String {
    let shown: Vec<&str> = names.iter().take(8).copied().collect();
    let more = names.len().saturating_sub(8);
    let mut out = match shown.as_slice() {
        [] => String::new(),
        [a] => a.to_string(),
        [rest @ .., last] if more == 0 => format!("{} and {last}", rest.join(", ")),
        all => all.join(", "),
    };
    if more > 0 {
        out += &format!(" and {more} more");
    }
    out
}

/// Said when a word that may mean none is a category: "- is kept as a category of its own, not as an empty cell."
pub(crate) fn kept_words(like_none: &[String]) -> Option<String> {
    let names: Vec<&str> = like_none.iter().map(String::as_str).collect();
    let as_what = match names.len() {
        0 => return None,
        1 => "is kept as a category of its own, not as an empty cell",
        _ => "are kept as categories of their own, not as empty cells",
    };
    Some(format!("{} {as_what}.", list(&names)))
}

/// Words for a file that was not read whole, as far as these columns go: lines that were not read, rows past the most that
/// is read, a last number that may be cut, or what the reader of lists saw of a cut or damaged file. None when it was read whole.
pub(crate) fn not_whole(s: &Sheet, columns: &[&str]) -> Option<String> {
    if let Some((name, row)) = &s.torn && columns.iter().any(|c| c.eq_ignore_ascii_case(name)) {
        return Some(format!("The file ends right after the number in row {row} of {name}, with no line end, so that number may be cut (12.5 kept as 12). Add a line end at the end of the file, or export it again."));
    }
    if s.skipped > 0 {
        let n = s.skipped;
        return Some(format!("{n} {} a different number of cells than the names and {} not read (the first is line {}), so {} in no bar or box.", if n == 1 { "line has" } else { "lines have" }, if n == 1 { "was" } else { "were" }, s.first_skipped, if n == 1 { "it is" } else { "they are" }));
    }
    if !s.damage.is_empty() {
        return Some(format!("The file may not be whole, so this chart may not show all of it. {}", s.damage.join(" ")));
    }
    s.cut.then(|| format!("Only the first {} rows were read, so the rest are in no bar or box.", s.rows))
}

impl Bars {
    /// What a bar stands for: its count, or its mean.
    pub fn height(&self, b: &Bar) -> Option<f64> {
        if self.value.is_some() { b.mean } else { Some(b.rows as f64) }
    }

    /// Rows that are in no bar.
    pub fn left_out(&self) -> usize {
        self.no_category + self.no_number
    }

    /// The first line: what the bars are, in which order, and how many.
    pub fn headline(&self) -> String {
        let counted = self.rows - self.no_category;
        let what = match &self.value {
            Some((v, u)) => format!("Mean of {}{} for each {}", v, if u.is_empty() { String::new() } else { format!(" ({u})") }, self.category),
            None => format!("Rows for each {}", self.category),
        };
        format!("{what}, {}. {} {}, {counted} of {} rows.", self.order.words(), self.bars.len(), if self.bars.len() == 1 { "category" } else { "categories" }, self.rows)
    }

    /// The number at the end of a bar: the count with its share, or the mean with its count.
    pub fn label(&self, b: &Bar) -> String {
        match (&self.value, b.mean) {
            (Some(_), Some(m)) => format!("{}  n {} of {} {}", short(m), b.n, b.rows, if b.rows == 1 { "row" } else { "rows" }),
            (Some(_), None) => format!("no number  n 0 of {} {}", b.rows, if b.rows == 1 { "row" } else { "rows" }),
            (None, _) => format!("{} ({:.1} %)", b.rows, 100. * b.rows as f64 / (self.rows - self.no_category).max(1) as f64),
        }
    }

    /// What was left out, in words. Empty when nothing was.
    pub fn left_out_words(&self) -> String {
        let mut out = vec![];
        if self.no_category > 0 {
            out.push(format!("{} {} no {}", self.no_category, if self.no_category == 1 { "row has" } else { "rows have" }, self.category));
        }
        if let Some((v, _)) = &self.value && self.no_number > 0 {
            out.push(format!("{} {} with a {} {} no number in {v} (empty, or not a number)", self.no_number, if self.no_number == 1 { "row" } else { "rows" }, self.category, if self.no_number == 1 { "has" } else { "have" }));
        }
        if out.is_empty() { String::new() } else { format!("Left out: {}. None of them is taken for zero.", out.join("; ")) }
    }

    /// The chart as text, to paste: the headline, one line for each bar with a row of #, and what was left out.
    pub fn text(&self) -> String {
        let mut out = vec![self.headline()];
        let wide = self.bars.iter().map(|b| b.name.chars().count()).max().unwrap_or(0).min(40);
        let top = self.bars.iter().filter_map(|b| self.height(b)).fold(0f64, |a, h| a.max(h.abs()));
        for b in &self.bars {
            let marks = match self.height(b) {
                Some(h) if top > 0. => "#".repeat(((h.abs() / top) * 40.).round().max(if h != 0. { 1. } else { 0. }) as usize),
                _ => String::new(),
            };
            let name: String = b.name.chars().take(40).collect();
            let sign = if self.height(b).is_some_and(|h| h < 0.) { "-" } else { "" };
            out.push(format!("  {name:<wide$}  {sign}{marks:<41} {}", self.label(b)));
        }
        if self.bars.iter().any(|b| self.height(b).is_some_and(|h| h < 0.)) {
            out.push("A bar that begins with - stands for a negative mean.".into());
        }
        let left = self.left_out_words();
        if !left.is_empty() {
            out.push(left);
        }
        out.extend(self.notes.iter().cloned());
        out.join("\n")
    }

    /// 0 when every row is in a bar and the file was read whole, 5 when rows were left out or the file was not read whole.
    pub fn exit(&self) -> i32 {
        if self.left_out() > 0 || self.not_whole { 5 } else { 0 }
    }

    pub fn to_json(&self) -> serde_json::Value {
        let bars: Vec<_> = self.bars.iter().map(|b| serde_json::json!({ "name": b.name, "rows": b.rows, "n": b.n, "mean": b.mean })).collect();
        serde_json::json!({
            "category": self.category,
            "value": self.value.as_ref().map(|v| &v.0),
            "unit": self.value.as_ref().map(|v| &v.1),
            "measure": if self.value.is_some() { "mean" } else { "count" },
            "order": self.order.flag(),
            "rows": self.rows,
            "no_category": self.no_category,
            "no_number": self.no_number,
            "not_whole": self.not_whole,
            "bars": bars,
            "notes": self.notes,
        })
    }
}
