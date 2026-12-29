//! A report whose words are made from the data (job 136): a text in Markdown with questions in it. When the data change and the report is
//! made again, the numbers in the sentences change, and so do the sentences that stand behind an `if`.
//!
//! ```text
//! files: runs.csv, limits.csv
//!
//! # Week 51
//! We ran {{ select count(*) from runs }} tests, on the average at {{ select avg(amps) from runs | 2 }} A.
//! {{ if select max(amps) <= 40 from runs }}No run was over 40 A.{{ else }}**{{ select count(*) from runs where amps > 40 }} runs were over 40 A.**{{ end }}
//! {{ table select station, count(*) as n from runs group by station }}
//! {{ line select t, amps from runs order by t }}
//! ```

use std::path::Path;

use quarter_query::Cells;

use super::dash;
use crate::cli::{fail, flags};
use crate::sheet::short;

#[derive(Debug, PartialEq)]
enum Piece {
    Text(String),
    /// What stands between the braces, and the line it begins in.
    Ask(String, usize),
}

fn pieces(text: &str, first: usize) -> Result<Vec<Piece>, String> {
    let (mut out, mut rest, mut line) = (vec![], text, first);
    while let Some(i) = rest.find("{{") {
        out.push(Piece::Text(rest[..i].to_string()));
        line += rest[..i].matches('\n').count();
        let end = rest[i..].find("}}").ok_or_else(|| format!("line {line}: a {{{{ is never closed"))? + i;
        out.push(Piece::Ask(rest[i + 2..end].trim().to_string(), line));
        line += rest[i..end].matches('\n').count();
        rest = &rest[end + 2..];
    }
    out.push(Piece::Text(rest.to_string()));
    Ok(out)
}

/// The report while it is made.
struct Maker<'a> {
    lake: &'a dash::Opened,
    html: bool,
    /// The report is not made again when a file changes.
    once: bool,
    /// Each question with its answer, for the end of the report.
    asked: Vec<(String, String)>,
    notes: Vec<String>,
    /// How a table was read, which is said and is no reason for care.
    remarks: Vec<String>,
}

impl Maker<'_> {
    /// A number over half a file is written with that beside it, and the report is not whole. So is one over a file that was still being
    /// written, where no later report replaces this one.
    fn doubt(&mut self, sql: &str) {
        match self.lake.gap(sql) {
            Some(why) => self.notes.push(why),
            None if self.once => self.notes.extend(self.lake.unfinished(sql)),
            None => {}
        }
    }

    fn one(&mut self, sql: &str) -> Result<(Cells, bool), String> {
        let a = self.lake.ask(sql, 2)?;
        if a.columns.len() != 1 || a.rows != 1 {
            return Err(format!("a number or a word in a sentence needs an answer of one row and one column, and this has {} and {}", if a.more { "more rows".into() } else { a.rows.to_string() }, a.columns.len()));
        }
        self.notes.extend(a.notes);
        self.remarks.extend(a.remarks);
        self.doubt(sql);
        let yes = a.columns[0].kind == "Boolean";
        a.columns.into_iter().next().map(|c| (c.cells, yes)).ok_or_else(|| "there is no answer".into())
    }

    fn value(&mut self, ask: &str) -> Result<String, String> {
        // The digits behind the last bar. A bar inside of the question is || and has no number behind it.
        let (sql, digits) = match ask.rsplit_once('|') {
            Some((q, d)) if !q.ends_with('|') => match d.trim().parse::<usize>() {
                Ok(n) if n <= 12 => (q.trim(), Some(n)),
                _ => return Err(format!("behind | stands how many digits after the point, from 0 to 12, not \"{}\"", d.trim())),
            },
            _ => (ask, None),
        };
        let (cells, yes) = self.one(sql)?;
        let shown = match (&cells, digits) {
            (Cells::Numbers(v), _) if !v[0].is_finite() => return Err("the answer is empty, and a sentence cannot say nothing".into()),
            (Cells::Numbers(v), Some(d)) => format!("{:.d$}", v[0]),
            (Cells::Numbers(v), None) => short(v[0]),
            (Cells::Words(v), None) if !v[0].is_empty() => v[0].clone(),
            (Cells::Words(v), Some(_)) if !v[0].is_empty() => return Err(format!("\"{}\" is no number that can have digits", v[0])),
            _ => return Err("the answer is empty, and a sentence cannot say nothing".into()),
        };
        // A mean or a most that left blank cells out is no mean or most of the column, and the sentence reads as if it were.
        self.notes.extend(crate::blanks::blanks(&self.lake.lake, sql));
        // A yes or no holds something against a limit, as an `if` does.
        if yes {
            self.notes.extend(self.lake.unjudged(sql));
        }
        self.asked.push((sql.to_string(), shown.clone()));
        Ok(shown)
    }

    fn truth(&mut self, sql: &str) -> Result<bool, String> {
        let (cells, yes) = self.one(sql)?;
        let v = match cells {
            Cells::Numbers(v) if yes && v[0].is_finite() => v[0] != 0.,
            _ => return Err("an if needs a question that is answered with yes or no, such as select max(amps) <= 40 from runs, and not with an empty cell".into()),
        };
        // An answer over cells that nobody filled in is written with that beside it, and the report is not whole. A no as well: the good
        // sentence may stand behind the else.
        self.notes.extend(crate::blanks::blanks(&self.lake.lake, sql));
        self.notes.extend(self.lake.unjudged(sql));
        self.asked.push((sql.to_string(), if v { "yes".into() } else { "no".into() }));
        Ok(v)
    }

    fn block(&mut self, what: &str, sql: &str) -> Result<String, String> {
        let a = self.lake.ask(sql, if what == "table" { 200 } else { 2000 })?;
        self.notes.extend(a.notes.iter().cloned());
        self.remarks.extend(a.remarks.iter().cloned());
        self.doubt(sql);
        self.notes.extend(crate::blanks::blanks(&self.lake.lake, sql));
        self.asked.push((sql.to_string(), format!("{} rows", if a.more { format!("more than {}", a.rows) } else { a.rows.to_string() })));
        if what == "table" {
            if a.more {
                self.notes.push(format!("only the first {} rows of a table are shown", a.rows));
            }
            if self.html {
                return Ok(format!("\n\n{}\n\n", dash::html_table(&a).replace('\n', " ")));
            }
            let cell = |s: String| s.replace('|', "\\|").replace('\n', " ");
            let line = |v: Vec<String>| format!("| {} |\n", v.join(" | "));
            let mut out = format!("\n\n{}{}", line(a.columns.iter().map(|c| cell(c.name.clone())).collect()), line(a.columns.iter().map(|c| if matches!(c.cells, Cells::Numbers(_)) { "---:".into() } else { "---".into() }).collect()));
            for r in 0..a.rows {
                out += &line(a.columns.iter().map(|c| cell(dash::text_of(&c.cells, r))).collect());
            }
            return Ok(out + "\n");
        }
        if !self.html {
            return Err(format!("a {what} chart needs a report that ends in .html"));
        }
        Ok(format!("\n\n{}\n\n", dash::chart(&a, what == "line")?.replace('\n', " ")))
    }

    fn fill(&mut self, all: &[Piece]) -> Result<String, String> {
        let mut out = String::new();
        // For each open if: whether its part counts, whether an else came, and its line.
        let mut open: Vec<(bool, bool, usize)> = vec![];
        for p in all {
            let on = open.iter().all(|o| o.0);
            match p {
                // Line by line: `esc` takes out every control sign, and the ends of the lines are what makes headings, lists and paragraphs.
                Piece::Text(t) if on => out += &if self.html { t.split('\n').map(super::esc).collect::<Vec<_>>().join("\n") } else { t.clone() },
                Piece::Text(_) => {}
                Piece::Ask(ask, line) => {
                    let (word, rest) = ask.split_once(char::is_whitespace).unwrap_or((ask, ""));
                    let rest = rest.trim();
                    let said = |e: String| format!("line {line}: {e}");
                    match word {
                        // A question in a part that does not count is not asked.
                        "if" => {
                            let v = !on || self.truth(rest).map_err(said)?;
                            open.push((v, false, *line));
                        }
                        "else" if rest.is_empty() => match open.last_mut() {
                            Some(o) if !o.1 => (o.0, o.1) = (!o.0, true),
                            _ => return Err(said("an else without its if".into())),
                        },
                        "end" if rest.is_empty() => { open.pop().ok_or_else(|| said("an end without its if".into()))?; }
                        "table" | "bar" | "line" => if on { out += &self.block(word, rest).map_err(said)? },
                        _ if ask.is_empty() => return Err(said("nothing stands between {{ and }}".into())),
                        _ => if on {
                            let v = self.value(ask).map_err(said)?;
                            out += &if self.html { super::esc(&v) } else { v };
                        },
                    }
                }
            }
        }
        match open.last() {
            Some(o) => Err(format!("line {}: an if without its end", o.2)),
            None => Ok(out),
        }
    }
}

/// `**bold**` of one line, which is already safe for a page.
fn bold(s: &str) -> String {
    let parts: Vec<&str> = s.split("**").collect();
    if parts.len() % 2 == 0 {
        return s.into();
    }
    parts.iter().enumerate().map(|(i, p)| if i % 2 == 1 { format!("<b>{p}</b>") } else { p.to_string() }).collect()
}

/// Headings, lists, paragraphs and bold words of Markdown, and the tables and charts that were put in.
fn to_html(text: &str) -> String {
    let (mut out, mut para, mut list) = (String::new(), Vec::<String>::new(), Vec::<String>::new());
    fn end(out: &mut String, para: &mut Vec<String>, list: &mut Vec<String>) {
        if !para.is_empty() {
            *out += &format!("<p>{}</p>\n", para.join(" "));
            para.clear();
        }
        if !list.is_empty() {
            *out += &format!("<ul>{}</ul>\n", list.iter().map(|l| format!("<li>{l}</li>")).collect::<String>());
            list.clear();
        }
    }
    for l in text.lines() {
        let t = l.trim();
        let deep = t.bytes().take_while(|b| *b == b'#').count();
        // Only what was made here begins with a sign that the text itself cannot have: its own are written as &lt;.
        if t.starts_with('<') {
            end(&mut out, &mut para, &mut list);
            out += &format!("{t}\n");
        } else if t.is_empty() {
            end(&mut out, &mut para, &mut list);
        } else if (1..=4).contains(&deep) && t[deep..].starts_with(' ') {
            end(&mut out, &mut para, &mut list);
            out += &format!("<h{deep}>{}</h{deep}>\n", bold(t[deep..].trim()));
        } else if let Some(item) = t.strip_prefix("- ") {
            if !para.is_empty() {
                end(&mut out, &mut para, &mut list);
            }
            list.push(bold(item));
        } else {
            if !list.is_empty() {
                end(&mut out, &mut para, &mut list);
            }
            para.push(bold(t));
        }
    }
    end(&mut out, &mut para, &mut list);
    out
}

struct Made {
    text: String,
    asked: usize,
    notes: Vec<String>,
    remarks: Vec<String>,
}

/// The files that the first line names.
fn named(head: &str) -> Result<Vec<String>, String> {
    let files: Vec<String> = head.trim_start_matches('\u{feff}').strip_prefix("files:").ok_or("the first line names the files, like files: runs.csv, limits.csv")?.split(',').map(|f| f.trim().to_string()).collect();
    if files.iter().any(|f| f.is_empty()) {
        return Err("line 1: the name of a file is empty".into());
    }
    Ok(files)
}

/// `once`: the report is not made again when a file changes.
fn make(at: &Path, html: bool, once: bool) -> Result<Made, String> {
    let text = quarter_report::read_text(at, 64 << 20).map_err(|e| e.to_string())?;
    let (head, body) = text.split_once('\n').unwrap_or((&text, ""));
    let files = named(head)?;
    let dir = at.parent().unwrap_or(Path::new("."));
    let all = pieces(body, 2)?;
    let (mut left, mut hold) = (3, Vec::<std::path::PathBuf>::new());
    let (filled, asked, said, seen, read) = loop {
        left -= 1;
        let o = dash::open_with(dir, &files, &hold)?;
        let mut m = Maker { lake: &o, html, once, asked: vec![], notes: vec![], remarks: vec![] };
        let made = match o.broken().next() {
            Some((_, why)) => Err(why.to_string()),
            None => m.fill(&all),
        };
        let (asked, notes, remarks) = (m.asked, m.notes, m.remarks);
        // A program may have added a line to a file meanwhile. Such a file is held for the next look.
        let moved = o.moved();
        // One that moves for the first time in the last look has given a plain answer, so it is held too.
        if moved.is_empty() || left <= 0 && moved.iter().all(|m| hold.contains(m)) {
            break (made?, asked, notes, remarks, o);
        }
        hold.extend(moved);
    };
    let sources: Vec<String> = files.iter().filter(|f| !quarter_query::db::is_server(f)).map(|f| match read.source(f) {
        Some(s) => format!("{f} ({s})"),
        None => format!("{f} (SHA-256 {})", quarter_report::sha256_file(&dash::beside(dir, f)).unwrap_or_else(|_| "not read".into())),
    }).collect();
    // Beside the answers, and no reason for care where the next report replaces this one: they are whole for the lines that are named.
    // In a run that happens once the same stands in the notes.
    let mut growing: Vec<String> = vec![];
    for n in asked.iter().filter(|_| !once).flat_map(|(q, _)| read.so_far(q)) {
        if !growing.contains(&n) {
            growing.push(n);
        }
    }
    let mut notes: Vec<String> = vec![];
    for n in said {
        if !notes.contains(&n) {
            notes.push(n);
        }
    }
    let mut remarks: Vec<String> = vec![];
    for n in seen {
        if !remarks.contains(&n) {
            remarks.push(n);
        }
    }
    growing.extend(remarks.iter().cloned());
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let e = super::esc;
    let text = if html {
        let title = filled.lines().find_map(|l| l.trim().strip_prefix("# ")).unwrap_or("Report").to_string();
        let rows: String = asked.iter().map(|(q, a)| format!("<tr><td>{}</td><td>{}</td></tr>\n", e(q), e(a))).collect();
        let careful: String = notes.iter().map(|n| format!("<p class=\"open\">Careful: {}.</p>\n", e(n))).collect();
        let careful = careful + &growing.iter().map(|n| format!("<p class=\"q\">{}.</p>\n", e(n))).collect::<String>();
        format!("<!DOCTYPE html>\n{}\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title><style>{}main{{display:block;max-width:760px}}</style></head><body><main>\n{}</main>\n{careful}<details><summary>Where the numbers come from</summary><table><tr><th>Question</th><th>Answer</th></tr>\n{rows}</table></details>\n<footer>Made {now} from {}. Entropy {}.</footer></body></html>\n", dash::MARK, dash::LOOK, to_html(&filled), e(&sources.join(", ")), env!("CARGO_PKG_VERSION"))
    } else {
        let careful: String = notes.iter().map(|n| format!("Careful: {n}.\n")).chain(growing.iter().map(|n| format!("{n}.\n"))).collect();
        format!("{}\n{}\n{careful}\nMade {now} from {}. Entropy {}.\n", dash::MARK, filled.trim_end(), sources.join(", "), env!("CARGO_PKG_VERSION"))
    };
    let asked = asked.len();
    Ok(Made { text, asked, notes, remarks })
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy write TEXT.md --to REPORT.html|REPORT.md [--watch] [--trust]   (questions stand in the text as {{ select avg(amps) from runs | 2 }}, {{ if select ... }} ... {{ else }} ... {{ end }}, {{ table select ... }}, {{ bar select ... }} and {{ line select ... }}; its first line names the files)";
    let watch = args.iter().any(|a| a == "--watch");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--watch").cloned().collect();
    let (set, plain) = flags(&rest, &["--to"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    let html = match Path::new(to).extension().and_then(|e| e.to_str()) { Some("html" | "htm") => true, Some("md") => false, _ => fail("the report ends in .html or .md") };
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let dir = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    let own = vec![at.to_string_lossy().into_owned()];
    let mut files: Vec<String> = vec![];
    let mut first = true;
    loop {
        // How the files stand is noted before they are read: what changes while the report is made is then seen, and makes it
        // again. Noted afterwards, such a change was never seen, and the report kept its old numbers.
        let mut text = dash::Seen::before(&dir, &own);
        if let Some(f) = quarter_report::read_text(&at, 64 << 20).ok().and_then(|t| named(t.lines().next().unwrap_or("")).ok()) {
            files = f;
        }
        let mut data = dash::Seen::before(&dir, &files);
        match make(&at, html, !watch).and_then(|m| dash::replace(Path::new(to), &m.text).map(|()| m).map_err(|e| format!("{to}: {e}"))) {
            Ok(m) => {
                println!("{to} written: {} questions answered.", m.asked);
                m.notes.iter().chain(&m.remarks).for_each(|n| println!("note: {n}."));
                if !watch {
                    return if m.notes.is_empty() { 0 } else { 5 };
                }
            }
            // A sentence without its number is never written. While it watches, the last whole report stays, with its time in it.
            Err(e) if first || !watch => fail(&format!("{file}: {e}. Nothing was written")),
            Err(e) => eprintln!("entropy: {file}: {e}. The report stays as it was."),
        }
        first = false;
        while !text.changed() && !data.changed() {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
}
