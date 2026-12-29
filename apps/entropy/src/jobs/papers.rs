//! A library of papers in BibTeX (job 139): read, checked, searched and added to, and cited in a text. A text says [@key], and gets the
//! citation in its place and the list of references at its end. Nothing is looked up: what a paper is, its entry says.

use std::collections::BTreeSet;
use std::path::Path;

use crate::cli::{fail, flags};

#[derive(Debug, Clone, PartialEq)]
struct Paper {
    kind: String,
    key: String,
    /// The names in small letters, in the order of the file.
    fields: Vec<(String, String)>,
}

impl Paper {
    fn get(&self, k: &str) -> &str {
        self.fields.iter().find(|f| f.0 == k).map_or("", |f| f.1.as_str())
    }
}

/// The signs of TeX that names and titles have most: accents, braces, and the ones with a backslash before them.
fn plain(s: &str) -> String {
    let mut s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    const MARKS: [(&str, &[(char, char)]); 6] = [
        ("\\\"", &[('a', 'ä'), ('o', 'ö'), ('u', 'ü'), ('A', 'Ä'), ('O', 'Ö'), ('U', 'Ü'), ('e', 'ë'), ('i', 'ï')]),
        ("\\'", &[('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú'), ('E', 'É'), ('A', 'Á'), ('O', 'Ó'), ('n', 'ń'), ('c', 'ć'), ('s', 'ś'), ('y', 'ý')]),
        ("\\`", &[('a', 'à'), ('e', 'è'), ('i', 'ì'), ('o', 'ò'), ('u', 'ù')]),
        ("\\^", &[('a', 'â'), ('e', 'ê'), ('i', 'î'), ('o', 'ô'), ('u', 'û')]),
        ("\\~", &[('n', 'ñ'), ('a', 'ã'), ('o', 'õ')]),
        ("\\c", &[('c', 'ç'), ('s', 'ş'), ('C', 'Ç')]),
    ];
    for (mark, list) in MARKS {
        for (a, b) in list {
            for form in [format!("{mark}{{{a}}}"), format!("{mark}{a}"), format!("{mark} {a}")] {
                // \c is also the beginning of longer commands, so only \c{c} and "\c c" count.
                if mark != "\\c" || form.len() > 3 {
                    s = s.replace(&form, &b.to_string());
                }
            }
        }
    }
    // A command of letters ends where the letters end: \o is ø, and \omega is not.
    for (a, b) in [("\\ss", "ß"), ("\\o", "ø"), ("\\O", "Ø"), ("\\aa", "å"), ("\\ae", "æ")] {
        let mut from = 0;
        while let Some(i) = s[from..].find(a).map(|i| i + from) {
            let rest = &s[i + a.len()..];
            if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                from = i + a.len();
                continue;
            }
            // The space behind a command only ends it.
            let end = i + a.len() + usize::from(rest.starts_with(' '));
            s.replace_range(i..end, b);
            from = i + b.len();
        }
    }
    for (a, b) in [("\\&", "&"), ("\\%", "%"), ("\\_", "_"), ("---", "\u{2013}"), ("--", "\u{2013}"), ("~", " ")] {
        s = s.replace(a, b);
    }
    s.replace(['{', '}'], "").trim().to_string()
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn bad<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("line {}: {what}", self.text[..self.at.min(self.text.len())].matches('\n').count() + 1))
    }
    fn space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }
    fn next(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }
    fn take(&mut self, c: char) -> bool {
        self.space();
        let yes = self.next() == Some(c);
        if yes {
            self.at += c.len_utf8();
        }
        yes
    }
    fn word(&mut self) -> String {
        self.space();
        let rest = &self.text[self.at..];
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, ',' | '=' | '{' | '}' | '"' | '#' | '(' | ')')).unwrap_or(rest.len());
        let w = rest[..end].to_string();
        self.at += end;
        w
    }
    /// A value in braces or quotes, a number, or a name of a month, with # between its parts.
    fn value(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            self.space();
            match self.next() {
                Some(open @ ('{' | '"')) => {
                    let (from, mut deep) = (self.at + 1, 0usize);
                    let mut end = None;
                    for (i, c) in self.text[from..].char_indices() {
                        match c {
                            '{' => deep += 1,
                            '}' if deep > 0 => deep -= 1,
                            '}' if open == '{' => { end = Some(i); break }
                            '"' if open == '"' && deep == 0 => { end = Some(i); break }
                            _ => {}
                        }
                    }
                    let Some(i) = end else { return self.bad("a value is never closed, so the file may be cut") };
                    out += &self.text[from..from + i];
                    self.at = from + i + 1;
                }
                Some(c) if c.is_ascii_alphanumeric() => {
                    let w = self.word();
                    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
                    if !w.chars().all(|c| c.is_ascii_digit()) && !MONTHS.contains(&w.to_lowercase().as_str()) {
                        return self.bad(&format!("\"{w}\" stands for a text that is kept elsewhere (@string), which is not read here. Write the text itself"));
                    }
                    out += &w;
                }
                _ => return self.bad("a value is missing"),
            }
            if !self.take('#') {
                return Ok(out);
            }
        }
    }
}

fn library(text: &str) -> Result<Vec<Paper>, String> {
    let mut r = Reader { text, at: 0 };
    let mut out: Vec<Paper> = vec![];
    // What stands between the entries is a remark.
    while let Some(i) = r.text[r.at..].find('@') {
        r.at += i + 1;
        let kind = r.word().to_lowercase();
        if !r.take('{') {
            // An address of a mail in a remark.
            continue;
        }
        if kind == "comment" || kind == "preamble" || kind == "string" {
            r.at -= 1;
            r.value()?;
            continue;
        }
        let key = r.word();
        if key.is_empty() {
            return r.bad("an entry has no key");
        }
        if out.iter().any(|p| p.key == key) {
            return r.bad(&format!("the key {key} stands twice, so it is not clear what [@{key}] cites"));
        }
        let mut p = Paper { kind, key, fields: vec![] };
        loop {
            if r.take('}') {
                break;
            }
            if !r.take(',') {
                return r.bad(&format!("a comma or }} is missing in {}", p.key));
            }
            if r.take('}') {
                break;
            }
            let name = r.word().to_lowercase();
            if name.is_empty() || !r.take('=') {
                return r.bad(&format!("a field of {} has no name or no =", p.key));
            }
            let v = plain(&r.value()?);
            if p.fields.iter().any(|f| f.0 == name) {
                return r.bad(&format!("{} has {name} twice", p.key));
            }
            p.fields.push((name, v));
        }
        out.push(p);
    }
    Ok(out)
}

/// The authors as family name and the first letters of the others. A name in one piece is a body, such as NIST.
fn people(p: &Paper) -> Vec<(String, String)> {
    let all = if p.get("author").is_empty() { p.get("editor") } else { p.get("author") };
    all.split(" and ").map(str::trim).filter(|a| !a.is_empty()).map(|a| {
        let (family, given) = match a.split_once(',') {
            Some((f, g)) => (f.trim().to_string(), g.trim().to_string()),
            None => {
                let w: Vec<&str> = a.split(' ').collect();
                // van, von, de: small words before the last one go with it.
                let from = (0..w.len()).find(|i| *i + 1 < w.len() && *i > 0 && w[*i].starts_with(char::is_lowercase)).unwrap_or(w.len() - 1);
                (w[from..].join(" "), w[..from].join(" "))
            }
        };
        let letters = given.split([' ', '-', '.']).filter_map(|g| g.chars().next()).map(|c| format!("{c}.")).collect::<Vec<_>>().join(" ");
        (family, letters)
    }).collect()
}

/// What an entry of its kind has to have, and does not.
fn lacks(p: &Paper) -> Vec<&'static str> {
    let need: &[&'static str] = match p.kind.as_str() {
        "article" => &["author", "title", "journal", "year"],
        "book" => &["author", "title", "publisher", "year"],
        "inproceedings" | "conference" | "incollection" => &["author", "title", "booktitle", "year"],
        "phdthesis" | "mastersthesis" => &["author", "title", "school", "year"],
        "techreport" => &["author", "title", "institution", "year"],
        _ => &["title"],
    };
    need.iter().copied().filter(|k| p.get(k).is_empty() && !(*k == "author" && !p.get("editor").is_empty())).collect()
}

/// One line of the list of references.
fn reference(p: &Paper) -> String {
    let who: Vec<String> = people(p).into_iter().map(|(f, g)| if g.is_empty() { f } else { format!("{f}, {g}") }).collect();
    let mut s = match who.as_slice() { [] => String::new(), [a] => a.clone(), [most @ .., last] => format!("{} and {last}", most.join(", ")) };
    if !p.get("year").is_empty() {
        s += &format!("{}({})", if s.is_empty() { "" } else { " " }, p.get("year"));
    }
    if !s.is_empty() {
        s += ". ";
    }
    s += &format!("{}.", p.get("title").trim_end_matches('.'));
    let place = ["journal", "booktitle", "publisher", "school", "institution", "howpublished"].iter().map(|k| p.get(k)).find(|v| !v.is_empty()).unwrap_or("");
    if !place.is_empty() {
        s += &format!(" {place}");
        if !p.get("volume").is_empty() {
            s += &format!(" {}", p.get("volume"));
        }
        if !p.get("number").is_empty() {
            s += &format!("({})", p.get("number"));
        }
        if !p.get("pages").is_empty() {
            s += &format!(", {}", p.get("pages"));
        }
        s += ".";
    }
    if !p.get("doi").is_empty() {
        s += &format!(" https://doi.org/{}", p.get("doi").trim_start_matches("https://doi.org/"));
    } else if !p.get("url").is_empty() {
        s += &format!(" {}", p.get("url"));
    }
    s
}

/// The keys of [@a] and [@a; @b], or None when this is no citation.
fn cited(inside: &str) -> Option<Vec<&str>> {
    inside.split(';').map(|k| k.trim().strip_prefix('@').filter(|k| !k.is_empty() && !k.contains(char::is_whitespace))).collect()
}

/// The text with its citations. `numbered`: [1] in the order of the text; else (Box and Cox 1964) and a list by names.
fn cite(text: &str, all: &[Paper], numbered: bool) -> Result<(String, usize), String> {
    let (mut found, mut spans, mut from, mut gone) = (Vec::<&Paper>::new(), vec![], 0, BTreeSet::new());
    while let Some(i) = text[from..].find("[@").map(|i| i + from) {
        let end = text[i..].find(']').ok_or_else(|| format!("line {}: a [@ is never closed", text[..i].matches('\n').count() + 1))? + i;
        from = end + 1;
        let Some(keys) = cited(&text[i + 1..end]) else { continue };
        let mut here = vec![];
        for k in keys {
            match all.iter().find(|p| p.key == k) {
                Some(p) => {
                    if !found.iter().any(|f| f.key == p.key) {
                        found.push(p);
                    }
                    here.push(p);
                }
                None => { gone.insert(k.to_string()); }
            }
        }
        spans.push((i, end + 1, here));
    }
    if !gone.is_empty() {
        return Err(format!("the library has no {}", gone.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if found.is_empty() {
        return Err("the text cites nothing. A citation is written [@key]".into());
    }
    if let Some(p) = found.iter().find(|p| !lacks(p).is_empty()) {
        return Err(format!("{} has no {}, so it cannot be cited as it should", p.key, lacks(p).join(", ")));
    }
    let short = |p: &Paper| {
        let who = people(p);
        let name = match who.as_slice() { [] => p.get("title").to_string(), [a] => a.0.clone(), [a, b] => format!("{} and {}", a.0, b.0), [a, ..] => format!("{} et al.", a.0) };
        format!("{name} {}", if p.get("year").is_empty() { "n.d." } else { p.get("year") })
    };
    if !numbered {
        found.sort_by_key(|p| (short(p).to_lowercase(), p.key.clone()));
    }
    // Two papers of the same people and year are told apart by a letter.
    let named: Vec<String> = found.iter().map(|p| {
        let same: Vec<&str> = found.iter().filter(|q| short(q) == short(p)).map(|q| q.key.as_str()).collect();
        let letter = same.iter().position(|k| *k == p.key).filter(|_| same.len() > 1).map(|i| char::from(b'a' + (i % 26) as u8));
        format!("{}{}", short(p), letter.map_or(String::new(), String::from))
    }).collect();
    let place = |p: &Paper| found.iter().position(|f| f.key == p.key).unwrap_or(0);
    let (mut out, mut last) = (String::new(), 0);
    for (a, b, here) in &spans {
        out += &text[last..*a];
        out += &if numbered { format!("[{}]", here.iter().map(|p| (place(p) + 1).to_string()).collect::<Vec<_>>().join(", ")) } else { format!("({})", here.iter().map(|p| named[place(p)].clone()).collect::<Vec<_>>().join("; ")) };
        last = *b;
    }
    out += &text[last..];
    out = format!("{}\n\n## References\n\n", out.trim_end());
    for (i, p) in found.iter().enumerate() {
        // The letter of the citation stands behind the year here too.
        let letter = named[i].strip_prefix(short(p).as_str()).unwrap_or("");
        let line = if letter.is_empty() { reference(p) } else { reference(p).replacen(&format!("({})", p.get("year")), &format!("({}{letter})", p.get("year")), 1) };
        out += &if numbered { format!("{}. {line}\n", i + 1) } else { format!("- {line}\n") };
    }
    Ok((out, found.len()))
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy papers LIBRARY.bib   or   entropy papers LIBRARY.bib --find WORDS   or   entropy papers LIBRARY.bib --add NEW.bib   or   entropy papers LIBRARY.bib --cite TEXT.md --to NEW.md [--style number|name]";
    let (set, plain) = flags(args, &["--find", "--add", "--cite", "--to", "--style"]);
    let [file] = plain.as_slice() else { fail(U) };
    if ["--find", "--add", "--cite"].iter().filter(|k| set.contains_key(**k)).count() > 1 || set.contains_key("--cite") != set.contains_key("--to") || set.contains_key("--style") && !set.contains_key("--cite") {
        fail(U);
    }
    let read = |f: &str| quarter_report::read_text(f, 256 << 20).unwrap_or_else(|e| fail(&format!("{f}: {e}")));
    let papers = |f: &str, t: &str| library(t).unwrap_or_else(|e| fail(&format!("{f}: {e}")));
    let missing_ok = set.contains_key("--add") && Path::new(file.as_str()).symlink_metadata().is_err();
    let text = if missing_ok { String::new() } else { read(file) };
    let all = papers(file, &text);
    if let Some(new) = set.get("--add") {
        let more_text = read(new);
        let more = papers(new, &more_text);
        if more.is_empty() {
            fail(&format!("{new} has no entry"));
        }
        for p in &more {
            if all.iter().any(|q| q.key == p.key) {
                fail(&format!("the library has the key {} already. Nothing was added", p.key));
            }
            let doi = |p: &Paper| p.get("doi").trim_start_matches("https://doi.org/").to_lowercase();
            if let Some(q) = all.iter().find(|q| !doi(p).is_empty() && doi(q) == doi(p) || q.get("title").eq_ignore_ascii_case(p.get("title")) && q.get("year") == p.get("year") && !p.get("title").is_empty()) {
                fail(&format!("{} is in the library already, as {}. Nothing was added", p.key, q.key));
            }
        }
        let joined = if text.trim().is_empty() { format!("{}\n", more_text.trim()) } else { format!("{}\n\n{}\n", text.trim_end(), more_text.trim()) };
        // The library has to be read as before and with the new ones, or it stays as it is.
        if library(&joined).map(|l| l.len()) != Ok(all.len() + more.len()) {
            fail("the two files cannot be put together. Nothing was added");
        }
        quarter_link::whole(Path::new(file.as_str()), joined).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        println!("Added {} to {file}, which has {} papers now.", more.iter().map(|p| p.key.as_str()).collect::<Vec<_>>().join(", "), all.len() + more.len());
        return 0;
    }
    if let (Some(from), Some(to)) = (set.get("--cite"), set.get("--to")) {
        let numbered = match set.get("--style").copied() { None | Some("number") => true, Some("name") => false, _ => fail(U) };
        crate::tidy_cli::free(Some(*to), from);
        let (out, n) = cite(&read(from), &all, numbered).unwrap_or_else(|e| fail(&format!("{from}: {e}. Nothing was written")));
        crate::lists_out::write_new(Path::new(to), out.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: {n} papers cited, with their list at the end.");
        return 0;
    }
    let words: Vec<String> = set.get("--find").map_or(vec![], |w| w.split_whitespace().map(str::to_lowercase).collect());
    let hits: Vec<&Paper> = all.iter().filter(|p| { let t = p.fields.iter().map(|f| f.1.to_lowercase()).chain([p.key.to_lowercase()]).collect::<Vec<_>>().join(" "); words.iter().all(|w| t.contains(w)) }).collect();
    println!("{} of {} papers{}.", hits.len(), all.len(), if words.is_empty() { "" } else { " fit" });
    let mut open = 0;
    for p in &hits {
        println!("  [@{}] {}", p.key, reference(p));
        let gone = lacks(p);
        if !gone.is_empty() {
            open += 1;
            println!("      not whole: no {}", gone.join(", "));
        }
    }
    if open > 0 { 5 } else { 0 }
}
