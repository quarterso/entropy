//! What can stand where a person writes a question in SQL: tables behind "from", the columns of the tables that the
//! question names, also behind an alias, and the functions and words of the language.

use std::collections::BTreeMap;

/// A table, and its columns with their kinds.
pub type Known = (String, Vec<(String, String)>);

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub name: String,
    pub about: String,
    /// The text from here to the cursor gives way to `put`, and the cursor then stands at this place in it.
    pub from: usize,
    pub put: String,
    pub cursor: usize,
}

const WORDS: &str = "select from where group by order limit join left right full inner outer cross on using as and or not in is null case when then else end with union all distinct having between like asc desc over partition offset exists cast interval true false";
/// The functions that people look for, and what each gives.
pub const FUNCTIONS: &[(&str, &str)] = &[("count", "number of rows"), ("sum", "total"), ("avg", "mean"), ("min", "smallest value"), ("max", "largest value"), ("median", "median"), ("stddev", "standard deviation"), ("corr", "correlation of two columns"), ("approx_percentile_cont", "(column, 0.95): 95th percentile, approximate"), ("round", "(x, digits)"), ("abs", "absolute value"), ("sqrt", "square root"), ("floor", "round down"), ("ceil", "round up"), ("ln", "natural logarithm"), ("log10", "base-10 logarithm"), ("power", "(x, n)"), ("coalesce", "first value that is not empty"), ("nullif", "(a, b): empty if both are equal"), ("try_cast", "(x as double): empty if it is not a number"), ("date_trunc", "('hour', t): down to the hour"), ("date_part", "('hour', t): a part of a time"), ("to_timestamp", "time from text"), ("lower", "lowercase"), ("upper", "uppercase"), ("trim", "removes spaces at both ends"), ("length", "number of characters"), ("substr", "(text, start, length)"), ("replace", "(text, old, new)"), ("split_part", "(text, separator, n)"), ("regexp_replace", "(text, pattern, new)"), ("concat", "joins texts"), ("row_number", "() over (order by x)"), ("lag", "(x) over (order by t): previous row"), ("lead", "(x) over (order by t): next row"), ("first_value", "(x) over (...)"), ("generate_series", "(from, to): series of numbers as a table")];
const MOST: usize = 40;

/// Gives a table, so it stands behind "from".
const SERIES: &str = "generate_series";

/// A name as SQL wants it written.
pub fn quoted(n: &str) -> String {
    let plain = !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit()) && !WORDS.split(' ').any(|w| w == n);
    if plain { n.into() } else { format!("\"{}\"", n.replace('"', "\"\"")) }
}

/// "Int64" as a person says it.
pub fn kind(k: &str) -> String {
    match k {
        "Int64" | "Int32" | "Int16" | "Int8" | "UInt64" | "UInt32" => "integer".into(),
        "Float64" | "Float32" => "number".into(),
        "Utf8" | "Utf8View" | "LargeUtf8" => "text".into(),
        "Boolean" => "yes or no".into(),
        k if k.starts_with("Timestamp") => "time".into(),
        k if k.starts_with("Date") => "date".into(),
        k => k.to_lowercase(),
    }
}

/// The words and names of a question before and behind the cursor, without remarks and texts in quotes. A name in
/// double quotes is one word. With each, where it begins.
fn pieces(s: &str) -> Vec<(usize, String)> {
    let (mut out, mut it): (Vec<(usize, String)>, _) = (vec![], s.char_indices().peekable());
    while let Some((i, c)) = it.next() {
        match c {
            '-' if s[i..].starts_with("--") => while it.peek().is_some_and(|x| x.1 != '\n') { it.next(); },
            '\'' => while let Some((_, x)) = it.next() { if x == '\'' { break } },
            '"' => {
                let mut name = String::new();
                while let Some((_, x)) = it.next() {
                    if x != '"' { name.push(x) } else if it.peek().is_some_and(|y| y.1 == '"') { name.push('"'); it.next(); } else { break }
                }
                out.push((i, name));
            }
            c if c.is_alphanumeric() || c == '_' => {
                let mut w = c.to_string();
                while let Some((_, x)) = it.peek().filter(|x| x.1.is_alphanumeric() || x.1 == '_') { w.push(*x); it.next(); }
                // A name without quotes is in small letters for the engine.
                out.push((i, w.to_lowercase()));
            }
            c if c.is_whitespace() => {}
            c => out.push((i, c.into())),
        }
    }
    out
}

/// Whether a place is inside of a remark, or of a text in quotes.
fn closed(s: &str) -> bool {
    let (mut text, mut name, mut remark) = (false, false, false);
    let mut last = ' ';
    for c in s.chars() {
        match c {
            '\n' => remark = false,
            _ if remark => {}
            '\'' if !name => text = !text,
            '"' if !text => name = !name,
            '-' if last == '-' && !text && !name => remark = true,
            _ => {}
        }
        last = c;
    }
    text || name || remark
}

/// The tables that a question names, by the name that stands for each: itself, or its alias.
fn named<'a>(p: &[(usize, String)], all: &'a [Known]) -> BTreeMap<String, &'a Known> {
    let mut out = BTreeMap::new();
    for i in 1..p.len() {
        let Some(t) = all.iter().find(|t| t.0 == p[i].1) else { continue };
        if !matches!(p[i - 1].1.as_str(), "from" | "join" | ",") {
            continue;
        }
        let next = if p.get(i + 1).is_some_and(|n| n.1 == "as") { i + 2 } else { i + 1 };
        if let Some(n) = p.get(next).filter(|n| n.1.starts_with(|c: char| c.is_alphabetic() || c == '_') && !WORDS.split(' ').any(|w| w == n.1)) {
            // With a name of its own here, the engine knows it by that one only.
            out.insert(n.1.clone(), t);
        } else {
            out.insert(t.0.clone(), t);
        }
    }
    out
}

pub fn offers(all: &[Known], text: &str, at: usize, asked: bool) -> Vec<Offer> {
    if !text.is_char_boundary(at) || closed(&text[..at]) {
        return vec![];
    }
    let from = text[..at].char_indices().rev().take_while(|(_, c)| c.is_alphanumeric() || *c == '_').last().map_or(at, |x| x.0);
    let (typed, low) = (&text[from..at], text[from..at].to_lowercase());
    if typed.starts_with(|c: char| c.is_ascii_digit()) {
        return vec![];
    }
    let fits = |n: &str| { let x = n.to_lowercase(); if x.starts_with(&low) { Some(0u8) } else if low.len() >= 2 && x.split(['_', ' ', '.']).any(|p| p.starts_with(&low)) { Some(1) } else if low.len() >= 3 && x.contains(&low) { Some(2) } else { None } };
    let offer = |name: &str, about: String, put: String| Offer { name: name.into(), about, from, cursor: put.len(), put };
    let before = pieces(&text[..from]);
    // Only the part between two semicolons is this question.
    let begins = before.iter().rposition(|p| p.1 == ";").map_or(0, |i| before[i].0 + 1);
    let ends = text[at..].find(';').map_or(text.len(), |e| at + e);
    let whole = pieces(&text[begins..ends]);
    let here = named(&whole, all);

    if text[..from].ends_with('.') {
        let Some(t) = before.len().checked_sub(2).and_then(|i| here.get(&before[i].1).copied().or(all.iter().find(|t| t.0 == before[i].1))) else { return vec![] };
        // A name that is whole needs no help, and must not become a longer one.
        if !asked && t.1.iter().any(|c| c.0.to_lowercase() == low) {
            return vec![];
        }
        let mut v: Vec<(u8, Offer)> = t.1.iter().filter_map(|(n, k)| Some((fits(n)?, offer(n, kind(k), quoted(n))))).collect();
        v.sort_by_key(|x| (x.0, if low.is_empty() { 0 } else { x.1.name.len() }));
        return v.into_iter().map(|x| x.1).take(MOST).collect();
    }
    // Behind "from" and "join", and behind a comma in their list, stand tables.
    let last = |n: usize| before.len().checked_sub(n).map_or("", |i| before[i].1.as_str());
    let list = before.iter().rev().find(|p| WORDS.split(' ').any(|w| w == p.1)).map_or("", |p| p.1.as_str());
    let table = matches!(last(1), "from" | "join") || last(1) == "," && list == "from";
    // Behind "as" stands a name of the person's own. Behind a name or a bracket one may stand too, or a word of the language.
    if last(1) == "as" && !asked {
        return vec![];
    }
    let behind_name = { let l = last(1); l == ")" || l.starts_with(|c: char| c.is_alphanumeric() || c == '_') && !WORDS.split(' ').any(|w| w == l) };
    // What is whole needs no help.
    let whole_word = WORDS.split(' ').any(|w| w == low) || FUNCTIONS.iter().any(|f| f.0 == low) || all.iter().any(|t| t.0.to_lowercase() == low || t.1.iter().any(|c| c.0.to_lowercase() == low));
    if !asked && (typed.is_empty() && !table || !table && typed.len() < 2 || whole_word) {
        return vec![];
    }
    if typed.is_empty() && table && !text[..from].ends_with([' ', '\n', ',']) {
        return vec![];
    }
    let mut out: Vec<(u8, u8, Offer)> = vec![];
    let tables = |rank: u8, out: &mut Vec<(u8, u8, Offer)>| out.extend(all.iter().filter_map(|(n, c)| Some((fits(n)?, rank, offer(n, format!("table, {} columns", c.len()), quoted(n))))));
    if !behind_name {
        tables(if table { 0 } else { 1 }, &mut out);
    }
    let call = |n: &str, about: &str| { let put = format!("{n}()"); Offer { name: n.into(), about: about.into(), from, cursor: put.len() - 1, put } };
    if table && let Some((n, about)) = FUNCTIONS.iter().find(|f| f.0 == SERIES)
        && let Some(f) = fits(n).filter(|f| *f == 0 && !low.is_empty())
    {
        out.push((f, 2, call(n, about)));
    }
    if !table {
        // Each table by the name that it has here: one that is joined with itself has two. Before "from" is written,
        // every table can be meant.
        let there = !here.is_empty();
        let by: Vec<(&str, &Known)> = if there { here.iter().map(|(n, t)| (n.as_str(), *t)).collect() } else { all.iter().map(|t| (t.0.as_str(), t)).collect() };
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        by.iter().flat_map(|t| &t.1.1).for_each(|c| *seen.entry(&c.0).or_default() += 1);
        for (name, t) in by.iter().filter(|_| !behind_name) {
            for (n, k) in &t.1 {
                let Some(f) = fits(n) else { continue };
                // A name that two of them have says which one it is of.
                let two = there && seen[n.as_str()] > 1;
                out.push((f, 0, offer(n, if by.len() > 1 { format!("{name}, {}", kind(k)) } else { kind(k) }, if two { format!("{}.{}", quoted(name), quoted(n)) } else { quoted(n) })));
            }
        }
        for (n, about) in FUNCTIONS.iter().filter(|f| f.0 != SERIES && !behind_name) {
            if let Some(f) = fits(n).filter(|f| *f == 0) {
                out.push((f, 2, call(n, about)));
            }
        }
        out.extend(WORDS.split(' ').filter(|w| *w != low).filter_map(|w| Some((fits(w).filter(|f| *f == 0)?, 3, offer(w, String::new(), w.into())))));
    }
    let long = |o: &Offer| if low.is_empty() { 0 } else { o.name.len() };
    out.sort_by(|a, b| (a.0, a.1, long(&a.2), &a.2.name, &a.2.about).cmp(&(b.0, b.1, long(&b.2), &b.2.name, &b.2.about)));
    out.dedup_by(|a, b| a.2 == b.2);
    out.into_iter().map(|x| x.2).take(MOST).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Known> {
        let t = |n: &str, c: &[(&str, &str)]| (n.to_string(), c.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect());
        vec![t("flights", &[("id", "Int64"), ("motor", "Utf8"), ("amps", "Float64"), ("Air Time", "Float64")]), t("motors", &[("motor", "Utf8"), ("maker", "Utf8View")]), t("Odd Name", &[("x", "Int64")])]
    }

    fn at(text: &str, asked: bool) -> Vec<Offer> {
        offers(&all(), &text.replacen('|', "", 1), text.find('|').unwrap(), asked)
    }

    fn names(text: &str) -> Vec<String> {
        at(text, false).into_iter().map(|o| o.name).collect()
    }

    #[test]
    fn tables_stand_behind_from() {
        assert_eq!(names("select * from |"), ["Odd Name", "flights", "motors"]);
        assert_eq!(names("select * from flights, |"), ["Odd Name", "flights", "motors"]);
        assert_eq!(names("select * from flights f join mo|"), ["motors"]);
        assert_eq!(at("select * from odd|", false)[0].put, "\"Odd Name\"");
        // A comma in the list of columns is another one.
        assert!(names("select a, |").is_empty() && names("select * from flights |").is_empty());
    }

    #[test]
    fn columns_are_those_of_the_tables_that_are_named() {
        let v = at("select am| from flights", false);
        assert_eq!((v[0].name.as_str(), v[0].about.as_str(), v[0].put.as_str()), ("amps", "number", "amps"));
        assert_eq!(at("select air| from flights", false)[0].put, "\"Air Time\"");
        assert!(names("select ma| from flights").iter().all(|n| n != "maker"));
        assert!(names("select mak|").contains(&"maker".to_string()), "without a from, every table can be meant");
        // Both tables have a motor, so it says whose.
        let v = at("select mot| from flights f join motors m using (motor)", false);
        assert_eq!(v.iter().filter(|o| o.name == "motor").map(|o| o.put.as_str()).collect::<Vec<_>>(), ["f.motor", "m.motor"]);
        // Another question in the same box has nothing to say here.
        assert!(names("select maker from motors; select ma| from flights").iter().all(|n| n != "maker"));
    }

    #[test]
    fn an_alias_leads_to_its_columns() {
        assert_eq!(names("select f.| from flights as f"), ["id", "motor", "amps", "Air Time"]);
        assert_eq!(names("select m.ma| from flights f, motors m"), ["maker"]);
        assert_eq!(names("select \"Odd Name\".| from \"Odd Name\""), ["x"]);
        assert!(names("select z.| from flights f").is_empty() && names("select 1.|").is_empty());
    }

    #[test]
    fn a_word_that_is_whole_or_new_stays_as_it_is() {
        let more = [("orders".to_string(), vec![("id_motor".to_string(), "Int64".to_string()), ("id".into(), "Int64".into()), ("amps_max".into(), "Float64".into()), ("amps".into(), "Float64".into())])];
        let n = |t: &str| offers(&more, &t.replacen('|', "", 1), t.find('|').unwrap(), false).into_iter().map(|o| o.name).collect::<Vec<_>>();
        for quiet in ["select * from orders|", "select o.id| from orders o", "select o.amps| from orders o", "select amps|", "select count(*) as count|", "select sum(amps) as am| from orders", "select sum(amps) amp| from orders"] {
            assert!(n(quiet).is_empty(), "{quiet}: {:?}", n(quiet));
        }
        assert_eq!(n("select o.am| from orders o"), ["amps", "amps_max"]);
        assert_eq!((n("select * from orders whe|"), n("select * from gen|")), (vec!["when".to_string(), "where".into()], vec!["generate_series".to_string()]));
        assert_eq!(n("select * from orders ord|"), ["order"], "a name of its own, or the word");
        // A table that is joined with itself has two names here, and its columns say which.
        let v = at("select mot| from flights a join flights b on a.id = b.id", false);
        assert_eq!(v.iter().take(2).map(|o| o.put.as_str()).collect::<Vec<_>>(), ["a.motor", "b.motor"]);
    }

    #[test]
    fn functions_and_words_come_last_and_texts_are_left_alone() {
        let v = at("select cou| from flights", false);
        assert_eq!((v[0].name.as_str(), v[0].put.as_str(), v[0].cursor), ("count", "count()", 6));
        assert!(names("select * from flights whe|").contains(&"where".to_string()));
        // A word that is whole, a text, a remark and a number need nothing.
        for quiet in ["select * from flights where|", "select amps|  from flights", "where motor = 'am|'", "-- sel|", "select 12|", "select \"am|"] {
            assert!(names(quiet).is_empty(), "{quiet}: {:?}", names(quiet));
        }
        assert_eq!((quoted("order"), quoted("a\"b"), quoted("amps")), ("\"order\"".into(), "\"a\"\"b\"".into(), "amps".into()));
        let text = "select é, \"ü\"\"\" from flights f -- é\nwhere f.amps > 'ö' and 日本 = 3; select";
        for i in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
            for o in offers(&all(), text, i, true) {
                assert!(o.from <= i && text.is_char_boundary(o.from) && o.put.is_char_boundary(o.cursor));
            }
        }
    }
}
