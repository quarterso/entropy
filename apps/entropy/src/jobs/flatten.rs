//! Nested JSON or XML as a flat table (job 4): an object in an object becomes a column `a.b`, a list becomes one row for each of
//! its entries, with the fields around it repeated. Numbers keep the digits of the file.

use std::collections::BTreeSet;

use crate::cli::{fail, flags};
use crate::tidy::Raw;

/// How deep fields may stand in one another.
const DEEP: usize = 100;
const MOST_ROWS: usize = 5_000_000;
const MOST_COLUMNS: usize = 20_000;
/// The most letters that the rows may have with the fields around a list repeated on each: a small file can ask for any number.
const MOST_LETTERS: usize = 4_000_000_000;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    /// An element of XML without a text.
    Nothing,
    /// The null of JSON. It is written as that word: an empty cell would not say that a reading went wrong.
    Null,
    Leaf(String),
    Map(Vec<(String, Node)>),
    List(Vec<Node>),
}

struct Json<'a> {
    text: &'a str,
    at: usize,
}

impl Json<'_> {
    fn bad<T>(&self, what: &str) -> Result<T, String> {
        let line = self.text.as_bytes()[..self.at.min(self.text.len())].iter().filter(|b| **b == b'\n').count() + 1;
        Err(format!("line {line}: {what}"))
    }

    fn peek(&mut self) -> Option<u8> {
        let b = self.text.as_bytes();
        while b.get(self.at).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
        b.get(self.at).copied()
    }

    fn string(&mut self) -> Result<String, String> {
        let (b, from) = (self.text.as_bytes(), self.at);
        let mut i = from + 1;
        while let Some(c) = b.get(i) {
            match c {
                b'\\' => i += 2,
                b'"' => {
                    self.at = i + 1;
                    return serde_json::from_str::<String>(&self.text[from..=i]).or_else(|e| self.bad(&format!("a text that is no JSON ({e})")));
                }
                _ => i += 1,
            }
        }
        self.bad("a text is never closed, so the file may be cut")
    }

    fn node(&mut self, deep: usize) -> Result<Node, String> {
        if deep > DEEP {
            return self.bad(&format!("fields stand in one another more than {DEEP} deep"));
        }
        match self.peek() {
            None => self.bad("the file ends in the middle, so it may be cut"),
            Some(b'"') => self.string().map(Node::Leaf),
            Some(b'{') => {
                self.at += 1;
                let mut out: Vec<(String, Node)> = vec![];
                let mut seen = std::collections::HashSet::new();
                if self.peek() == Some(b'}') {
                    self.at += 1;
                    return Ok(Node::Map(out));
                }
                loop {
                    if self.peek() != Some(b'"') {
                        return self.bad("a name in quotes is missing");
                    }
                    let name = self.string()?;
                    if self.peek() != Some(b':') {
                        return self.bad("a colon is missing");
                    }
                    self.at += 1;
                    let v = self.node(deep + 1)?;
                    if !seen.insert(name.clone()) {
                        return self.bad(&format!("the name \"{name}\" stands twice in one object, so it is not clear which value counts"));
                    }
                    out.push((name, v));
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Node::Map(out));
                        }
                        _ => return self.bad("a comma or } is missing"),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut out = vec![];
                if self.peek() == Some(b']') {
                    self.at += 1;
                    return Ok(Node::List(out));
                }
                loop {
                    out.push(self.node(deep + 1)?);
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Node::List(out));
                        }
                        _ => return self.bad("a comma or ] is missing"),
                    }
                }
            }
            Some(_) => {
                let rest = &self.text[self.at..];
                let word = &rest[..rest.find([',', '}', ']', ' ', '\t', '\n', '\r']).unwrap_or(rest.len())];
                let node = match word {
                    "null" => Node::Null,
                    "true" | "false" => Node::Leaf(word.into()),
                    // The engine says whether it is a number, and the digits stay those of the file.
                    _ if serde_json::from_str::<serde_json::Number>(word).is_ok() => Node::Leaf(word.into()),
                    _ => return self.bad(&format!("\"{}\" is no JSON", word.chars().take(30).collect::<String>())),
                };
                self.at += word.len();
                Ok(node)
            }
        }
    }
}

pub(super) fn json(text: &str) -> Result<Node, String> {
    let mut j = Json { text, at: 0 };
    let n = j.node(0)?;
    if j.peek().is_some() {
        return j.bad("something stands behind the end of the data. A file with one record on each line needs the ending .jsonl");
    }
    Ok(n)
}

/// An element that is still open.
struct Open {
    name: String,
    fields: Vec<(String, Node)>,
    text: String,
}

impl Open {
    fn close(self) -> (String, Node) {
        let text = self.text.trim().to_string();
        if self.fields.is_empty() {
            return (self.name, if text.is_empty() { Node::Nothing } else { Node::Leaf(text) });
        }
        let mut out: Vec<(String, Node)> = vec![];
        let mut at = std::collections::HashMap::<String, usize>::new();
        for (name, node) in self.fields {
            let Some(i) = at.get(&name).copied() else {
                at.insert(name.clone(), out.len());
                out.push((name, node));
                continue;
            };
            match &mut out[i].1 {
                // An element never closes as a list, so a list here is one that was begun below.
                Node::List(l) => l.push(node),
                first => {
                    let one = std::mem::replace(first, Node::Nothing);
                    *first = Node::List(vec![one, node]);
                }
            }
        }
        if !text.is_empty() {
            out.push(("#text".into(), Node::Leaf(text)));
        }
        (self.name, Node::Map(out))
    }
}

pub(super) fn xml(text: &str) -> Result<Node, String> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_reader(text.as_bytes());
    r.config_mut().expand_empty_elements = true;
    let (mut buf, mut open, mut root) = (vec![], Vec::<Open>::new(), None);
    loop {
        buf.clear();
        let next = r.read_event_into(&mut buf);
        let at = r.buffer_position() as usize;
        let bad = |e: &dyn std::fmt::Display| format!("line {}: {e}", text.bytes().take(at).filter(|b| *b == b'\n').count() + 1);
        match next.map_err(|e| bad(&e))? {
            Event::Start(e) => {
                if open.len() > DEEP {
                    return Err(bad(&format!("elements stand in one another more than {DEEP} deep")));
                }
                if open.is_empty() && root.is_some() {
                    return Err(bad(&"a second outer element, which XML does not have"));
                }
                let mut fields = vec![];
                for a in e.attributes() {
                    let a = a.map_err(|e| bad(&e))?;
                    let raw = String::from_utf8_lossy(&a.value).into_owned();
                    let value = quick_xml::escape::unescape(&raw).map_err(|e| bad(&e))?.into_owned();
                    let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
                    // Where a name comes from is no data.
                    if key != "xmlns" && !key.starts_with("xmlns:") {
                        fields.push((format!("@{key}"), Node::Leaf(value)));
                    }
                }
                open.push(Open { name: String::from_utf8_lossy(e.name().as_ref()).into_owned(), fields, text: String::new() });
            }
            Event::End(_) => {
                let Some(o) = open.pop() else { return Err(bad(&"an element ends that never began")) };
                let (name, node) = o.close();
                match open.last_mut() {
                    Some(up) => up.fields.push((name, node)),
                    None => root = Some(node),
                }
            }
            Event::Text(t) => {
                let t = t.decode().map_err(|e| bad(&e))?;
                match open.last_mut() {
                    Some(o) => o.text.push_str(&t),
                    None if t.trim().is_empty() => {}
                    None => return Err(bad(&"text outside of the outer element")),
                }
            }
            Event::CData(t) => {
                let t = t.decode().map_err(|e| bad(&e))?;
                if let Some(o) = open.last_mut() {
                    o.text.push_str(&t);
                }
            }
            Event::GeneralRef(t) => {
                let c = match t.resolve_char_ref().map_err(|e| bad(&e))? {
                    Some(c) => c,
                    None => match &*t { b"amp" => '&', b"lt" => '<', b"gt" => '>', b"quot" => '"', b"apos" => '\'', _ => return Err(bad(&"a sign such as &name; that the file does not explain")) },
                };
                if let Some(o) = open.last_mut() {
                    o.text.push(c);
                }
            }
            Event::Eof if !open.is_empty() => return Err(bad(&format!("the element {} is never closed, so the file may be cut", open[open.len() - 1].name))),
            Event::Eof => return root.ok_or_else(|| "the file has no element".into()),
            _ => {}
        }
    }
}

fn under(path: &str, name: &str) -> String {
    if path.is_empty() { name.into() } else { format!("{path}.{name}") }
}

/// The paths at which a list stands anywhere in the file.
fn lists(n: &Node, path: &str, out: &mut BTreeSet<String>) {
    match n {
        Node::Map(m) => m.iter().for_each(|(k, v)| lists(v, &under(path, k), out)),
        Node::List(l) => {
            if !path.is_empty() {
                out.insert(path.into());
            }
            l.iter().for_each(|v| lists(v, path, out));
        }
        _ => {}
    }
}

type Row = Vec<(String, String)>;

/// The rows that a node makes. `lists` are the places of lists in the whole file: beside one list no second one is spread out.
fn rows(n: &Node, path: &str, places: &BTreeSet<String>, join: &[&str]) -> Result<Vec<Row>, String> {
    let name = || if path.is_empty() { "value".to_string() } else { path.to_string() };
    Ok(match n {
        Node::Nothing => vec![vec![(name(), String::new())]],
        Node::Null => vec![vec![(name(), "null".into())]],
        Node::Leaf(s) => vec![vec![(name(), s.clone())]],
        Node::List(l) if join.contains(&path) => {
            let words = l.iter().map(|n| match n {
                Node::Leaf(s) if !s.contains("; ") => Ok(s.clone()),
                Node::Nothing => Ok(String::new()),
                Node::Null => Ok("null".into()),
                _ => Err(format!("--join {path}: only a list of plain values without \"; \" in them can stand in one cell")),
            }).collect::<Result<Vec<_>, _>>()?;
            vec![vec![(name(), words.join("; "))]]
        }
        // A record whose list is empty stays: it is a row without the fields of the list.
        Node::List(l) if l.is_empty() => vec![vec![]],
        // Which place in the inner list means what, nothing says: its values below one another would be a column of mixed things.
        Node::List(l) if l.iter().any(|n| matches!(n, Node::List(_))) => return Err(format!("{} is a list of lists, whose places have no names, so it is no table that is known here", if path.is_empty() { "the data" } else { path })),
        Node::List(l) => {
            let mut out = vec![];
            for n in l {
                out.extend(rows(n, path, places, join)?);
                if out.len() > MOST_ROWS {
                    return Err(format!("this makes more than {MOST_ROWS} rows"));
                }
            }
            out
        }
        Node::Map(m) => {
            let mut out: Vec<Row> = vec![vec![]];
            let mut held = 0usize;
            for (k, v) in m {
                let here = under(path, k);
                let more = rows(v, &here, places, join)?;
                // Counted before it is made.
                let new = more.iter().flatten().map(|f| f.0.len() + f.1.len()).sum::<usize>();
                held = held.saturating_mul(more.len()).saturating_add(new.saturating_mul(out.len()));
                if held > MOST_LETTERS || out.len().saturating_mul(more.len()) > MOST_ROWS {
                    return Err(format!("{here}: the fields around the list repeated on each of its rows make a table that is too large"));
                }
                if let [one] = more.as_slice() {
                    out.iter_mut().for_each(|r| r.extend(one.iter().cloned()));
                } else {
                    out = out.iter().flat_map(|r| more.iter().map(move |m| r.iter().chain(m).cloned().collect())).collect();
                }
            }
            out
        }
    })
}

/// Two lists beside each other: every entry of one with every entry of the other would be rows that nobody wrote.
fn beside(places: &BTreeSet<String>) -> Option<(String, String)> {
    let all: Vec<&String> = places.iter().collect();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            if !b.starts_with(&format!("{a}.")) && !a.starts_with(&format!("{b}.")) {
                return Some((a.to_string(), b.to_string()));
            }
        }
    }
    None
}

/// The table of a tree, with the fields in the order in which they first came.
pub(super) fn flat(top: &Node, join: &[&str]) -> Result<Raw, String> {
    let mut places = BTreeSet::new();
    lists(top, "", &mut places);
    for j in join {
        if !places.remove(*j) {
            return Err(format!("--join {j}: there is no list {j}. The lists are {}", if places.is_empty() { "none".into() } else { places.iter().cloned().collect::<Vec<_>>().join(", ") }));
        }
    }
    if let Some((a, b)) = beside(&places) {
        return Err(format!("{a} and {b} are two lists beside each other, and one table cannot hold both without rows that nobody wrote. Take one of them with --rows, or put a list of plain values into one cell with --join"));
    }
    let all = rows(top, "", &places, join)?;
    let mut names: Vec<String> = vec![];
    let mut at = std::collections::HashMap::<String, usize>::new();
    let mut out = vec![];
    for r in all {
        let mut row = vec![String::new(); names.len()];
        let mut seen = BTreeSet::new();
        for (k, v) in r {
            let i = *at.entry(k.clone()).or_insert_with(|| { names.push(k); names.len() - 1 });
            if !seen.insert(i) {
                return Err(format!("two fields of one record are both called {}", names[i]));
            }
            if i >= MOST_COLUMNS {
                return Err(format!("this makes more than {MOST_COLUMNS} columns"));
            }
            if i >= row.len() {
                row.resize(i + 1, String::new());
            }
            row[i] = v;
        }
        out.push(row);
    }
    if names.is_empty() {
        return Err("there is no field in it".into());
    }
    out.iter_mut().for_each(|r| r.resize(names.len(), String::new()));
    // "x" once as a value and once as an object is a field of two kinds: said by its columns x and x.y, both kept.
    Ok(Raw { names, rows: out, delim: ',', history: vec![], unended: false })
}

/// The part of the tree at a path of names, and what stands beside it.
pub(super) fn part<'a>(top: &'a Node, path: &str) -> Result<(&'a Node, Vec<String>), String> {
    let (mut n, mut beside) = (top, vec![]);
    for step in path.split('.') {
        let Node::Map(m) = n else { return Err(format!("--rows {path}: there is no single object above {step}")) };
        let found = m.iter().find(|f| f.0 == step).ok_or_else(|| format!("--rows {path}: there is no {step}. There is {}", m.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")))?;
        beside.extend(m.iter().filter(|f| f.0 != step).map(|f| f.0.clone()));
        n = &found.1;
    }
    Ok((n, beside))
}

pub(super) fn tree(file: &str) -> Result<Node, String> {
    let bytes = quarter_report::read_file(file, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    tree_of(file, &bytes)
}

pub(super) fn tree_of(name: &str, bytes: &[u8]) -> Result<Node, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_string())?.trim_start_matches('\u{feff}');
    let ext = std::path::Path::new(name).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    match ext.as_str() {
        "jsonl" | "ndjson" => text.lines().enumerate().filter(|l| !l.1.trim().is_empty()).map(|(i, l)| json(l).map_err(|e| format!("line {}: {}", i + 1, e.trim_start_matches("line 1: ")))).collect::<Result<Vec<_>, _>>().map(Node::List),
        "xml" => xml(text),
        "json" => json(text),
        _ if text.trim_start().starts_with('<') => xml(text),
        _ => json(text),
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy flatten FILE.json|FILE.jsonl|FILE.xml [--rows PATH] [--join PATH[,PATH]] --to NEW.csv";
    let (set, plain) = flags(args, &["--rows", "--join", "--to"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    crate::tidy_cli::free(Some(*to), file);
    let top = tree(file).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let (n, beside) = match set.get("--rows") {
        Some(p) => part(&top, p).unwrap_or_else(|e| fail(&format!("{file}: {e}"))),
        None => (&top, vec![]),
    };
    let join: Vec<&str> = set.get("--join").map_or(vec![], |j| super::listed(j, U));
    let raw = flat(n, &join).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    crate::lists_out::write_new(std::path::Path::new(to), raw.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {} rows and {} columns: {}.", raw.rows.len(), raw.names.len(), raw.names.join(", "));
    let mut places = BTreeSet::new();
    lists(n, "", &mut places);
    let spread: Vec<String> = places.into_iter().filter(|p| !join.contains(&p.as_str())).collect();
    if !spread.is_empty() {
        println!("note: each entry of {} is a row, and the fields around it are repeated on each. Do not add those up.", spread.join(" and "));
    }
    if !beside.is_empty() {
        println!("note: not in the table, because they stand outside of the rows: {}.", beside.join(", "));
    }
    println!("A field that is missing is blank. One that is null in the file is written as null.");
    0
}
