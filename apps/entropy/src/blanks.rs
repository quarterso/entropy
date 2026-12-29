//! The blank cells behind a question. A sum, a mean, a least, a most and a filter leave a blank cell out without a word, so a yes over
//! them passes nothing: nobody knows what the blank cell would have said.

use quarter_query::{Cells, Lake, Table};

/// A word or a sign of a question.
struct Word {
    at: usize,
    end: usize,
    text: String,
    /// A word without quotes, in small letters. It may be a word of SQL.
    plain: bool,
    /// A name in double quotes.
    quoted: bool,
}

impl Word {
    fn is(&self, s: &str) -> bool {
        self.plain && self.text == s
    }

    fn sign(&self, s: &str) -> bool {
        !self.plain && !self.quoted && self.text == s
    }

    fn one_of(&self, all: &[&str]) -> bool {
        self.plain && all.contains(&self.text.as_str())
    }
}

/// The words and signs of a question. A text in single quotes is one sign, and `runs.temp` is `temp`.
fn words(sql: &str) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    let mut all = sql.char_indices().peekable();
    while let Some((at, c)) = all.next() {
        if c.is_whitespace() {
            continue;
        }
        // A remark, to the end of its line.
        if c == '-' && all.peek().is_some_and(|x| x.1 == '-') {
            for (_, n) in all.by_ref() {
                if n == '\n' {
                    break;
                }
            }
            continue;
        }
        let mut w = Word { at, end: at + c.len_utf8(), text: c.to_string(), plain: c.is_alphanumeric() || c == '_', quoted: c == '"' };
        if w.plain {
            while let Some((i, n)) = all.next_if(|x| x.1.is_alphanumeric() || x.1 == '_') {
                w.text.push(n);
                w.end = i + n.len_utf8();
            }
            w.text = w.text.to_lowercase();
        } else if c == '"' || c == '\'' {
            let mut inside = String::new();
            for (i, n) in all.by_ref() {
                w.end = i + n.len_utf8();
                if n == c {
                    break;
                }
                inside.push(n);
            }
            if w.quoted {
                w.text = inside;
            }
        }
        out.push(w);
    }
    let mut i = 0;
    while i + 2 < out.len() {
        if !out[i].sign(".") && (out[i].plain || out[i].quoted) && out[i + 1].sign(".") && (out[i + 2].plain || out[i + 2].quoted) {
            out.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
    out
}

/// The tables that a question reads, each with the place of its name: what stands behind `from` and `join`.
fn tables(lake: &Lake, w: &[Word]) -> Vec<(usize, Table)> {
    let mut out: Vec<(usize, Table)> = vec![];
    let mut here = false;
    for (i, x) in w.iter().enumerate() {
        if x.one_of(&["from", "join"]) {
            here = true;
        } else if x.one_of(&["select", "where", "on", "using", "group", "order", "having", "limit", "union"]) {
            here = false;
        } else if here && (x.plain || x.quoted) {
            // Another name for a table, such as the r of "runs r", is none.
            if let Ok(t) = lake.table(&x.text) {
                out.push((i, t));
            }
        }
    }
    out
}

/// The rows of the one table of a plain question that its `where` does not rule out: a row with a blank cell in the `where` may belong
/// to them. None for a question of another form, and then every row counts.
fn rows(sql: &str, w: &[Word]) -> Option<String> {
    let once = |s: &str| w.iter().filter(|x| x.is(s)).count() == 1;
    if !once("select") || !once("from") {
        return None;
    }
    let after = &w[w.iter().position(|x| x.is("from"))?..];
    if after.iter().any(|x| x.one_of(&["join", "group", "having", "order", "limit", "offset", "fetch", "window", "qualify"])) {
        return None;
    }
    let cut = after.iter().position(|x| x.is("where"))?;
    if after[..cut].iter().any(|x| !x.plain && !x.quoted) {
        return None;
    }
    let rule = sql[after[cut].end..].trim().trim_end_matches(';').trim_end();
    // On a line of its own, since the rule may end with a remark.
    Some(format!("{}where ({rule}\n) is not false", &sql[after[0].at..after[cut].at]))
}

/// The columns that a question names and that have blank cells in the rows that it looks at, in words. Not among them are a column that
/// the question itself says something of (`is null`, `is not null`, `coalesce`), one that is only counted, since `count(temp)` counts what
/// is there, and one whose cell is the answer itself, which is then seen to be blank.
pub(crate) fn blanks(lake: &Lake, sql: &str) -> Vec<String> {
    let w = words(sql);
    let is = |i: usize, s: &str| w.get(i).is_some_and(|x| x.is(s));
    let sign = |i: usize, s: &str| w.get(i).is_some_and(|x| x.sign(s));
    let found = tables(lake, &w);
    let several = found.iter().any(|f| f.1.name != found[0].1.name);
    let scope = if several { None } else { rows(sql, &w) };
    // Only a plain question of one select gives a cell as it stands: a `case` makes something else of a blank one.
    let from = w.iter().position(|x| x.is("from")).unwrap_or(0);
    let plain = w.iter().filter(|x| x.is("select")).count() == 1 && !w.iter().any(|x| x.is("case"));
    let bare = |i: usize| plain && i < from && w[..i].iter().filter(|x| x.sign("(")).count() == w[..i].iter().filter(|x| x.sign(")")).count();
    let counted = |i: usize| i > 1 && sign(i - 1, "(") && is(i - 2, "count") && sign(i + 1, ")");
    let said = |i: usize| is(i + 1, "is") && (is(i + 2, "null") || is(i + 2, "not") && is(i + 3, "null"));
    let mut out = vec![];
    for (k, (_, t)) in found.iter().enumerate() {
        if found[..k].iter().any(|f| f.1.name == t.name) {
            continue;
        }
        for (column, kind) in &t.columns {
            let small = column.to_lowercase();
            let same = |x: &Word| (x.plain || x.quoted) && x.text.to_lowercase() == small;
            // Not the name of a table, of a function, or the one that the answer gets.
            let at: Vec<usize> = (0..w.len()).filter(|&i| same(&w[i]) && !found.iter().any(|f| f.0 == i) && !(w[i].plain && sign(i + 1, "(")) && !(i > 0 && is(i - 1, "as"))).collect();
            let filled = (0..w.len()).any(|i| w[i].one_of(&["coalesce", "ifnull", "nvl"]) && w.iter().skip(i + 2).take_while(|x| !x.sign(",")).any(|x| same(x)));
            if filled || at.iter().any(|&i| said(i)) || at.iter().all(|&i| counted(i) || bare(i)) {
                continue;
            }
            let c = format!("\"{}\"", column.replace('"', "\"\""));
            // NaN is a number to the engine, and is smaller than nothing and larger than all.
            let blank = if matches!(kind.as_str(), "Float32" | "Float64") { format!("{c} is null or isnan({c})") } else { format!("{c} is null") };
            let of = scope.clone().unwrap_or_else(|| format!("from \"{}\"", t.name.replace('"', "\"\"")));
            match lake.ask(&format!("select count(case when {blank} then 1 end) as blank, count(*) as cells {of}"), 1) {
                Err(e) => out.push(format!("whether {column} has blank cells could not be asked: {e}")),
                Ok(a) => {
                    let n = |i: usize| match a.columns.get(i).map(|c| &c.cells) {
                        Some(Cells::Numbers(v)) => v.first().copied().unwrap_or(f64::NAN),
                        _ => f64::NAN,
                    };
                    if n(0) != 0. {
                        out.push(format!("{} of {} cells of {column} in {} are blank, and the question leaves them out, so its answer passes nothing. If that is meant, write {column} is not null in the question", n(0), n(1), t.name));
                    }
                }
            }
        }
    }
    out
}
