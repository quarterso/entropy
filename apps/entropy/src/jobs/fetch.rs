//! Data from a web page or a public API as a table (job 7): JSON, JSON lines, XML and CSV as they come, and a table of an HTML page.
//! One request for each call, made only when a person runs the command. A page that is not whole, or not the last one, is said.

use std::time::Duration;

use super::flatten;
use crate::cli::{fail, flags};
use crate::tidy::Raw;

/// The most that is taken from the network.
const MOST: u64 = 256 << 20;

/// The address without what stands behind the question mark, and without a name and password before an @: a key may be in both.
fn plain_address(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or(url);
    let Some((scheme, rest)) = url.split_once("://") else { return url.into() };
    let host = rest.find('/').unwrap_or(rest.len());
    format!("{scheme}://{}", &rest[rest[..host].rfind('@').map_or(0, |i| i + 1)..])
}

/// Whether an address without https stays on this computer. In http://localhost:x@far.example/ the host is far.example.
fn stays_here(url: &str) -> bool {
    let shown = plain_address(url);
    ["http://localhost", "http://127.0.0.1"].iter().any(|h| shown.strip_prefix(h).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])))
}

/// Why nothing came from an address. A certificate that is not accepted is said in words, with what a person can do.
fn refused(shown: &str, e: &ureq::Error) -> String {
    if let ureq::Error::RequireHttpsOnly(to) = e {
        return format!("{shown} sends on to {}, which is not over https, so nothing was read", plain_address(to));
    }
    let e = e.to_string();
    let Some((_, why)) = e.split_once("invalid peer certificate: ") else { return format!("{shown}: {e}") };
    let todo = if why.contains("UnknownIssuer") { ". This computer does not trust who signed it. In the network of a company, install the authority of the company on this computer, or name its PEM file in the environment variable SSL_CERT_FILE, which then takes the place of the list of this computer" } else { "" };
    format!("{shown}: the certificate of the server was not accepted ({why}), so nothing was read{todo}")
}

/// The signs that HTML writes with a name. One that is not known here stays as it is.
fn unescape(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let end = tail.find(';').filter(|e| *e > 0 && *e <= 10);
        let sign = end.and_then(|e| match &tail[..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "deg" => Some('°'),
            "micro" => Some('µ'),
            "plusmn" => Some('±'),
            "minus" => Some('−'),
            "ndash" => Some('–'),
            n => n.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        }.map(|c| (e, c)));
        match sign {
            Some((e, c)) => {
                out.push(if c == '\u{a0}' { ' ' } else { c });
                rest = &tail[e + 1..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out + rest
}

#[derive(Default)]
struct Found {
    rows: Vec<Vec<String>>,
    /// Another table stands inside, or a cell reaches over several rows or columns in a way that cannot be followed.
    odd: Option<String>,
    closed: bool,
}

/// The value of an attribute in the text of a tag, in lower case names.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(name).map(|i| i + from) {
        let after = low[i + name.len()..].trim_start();
        if low[..i].ends_with(|c: char| c.is_whitespace()) && after.starts_with('=') {
            let v = after[1..].trim_start();
            return Some(match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").to_string(),
                _ => v.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_string(),
            });
        }
        from = i + name.len();
    }
    None
}

/// Where a tag ends: at the first > that stands in no quotes.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

/// A cell that is being read: its text, and over how many columns and rows it reaches.
struct Part {
    text: String,
    wide: usize,
    high: usize,
}

/// The bytes that the cells of one page may take. A cell over 1000 rows and 1000 columns is a million, and 30 letters of a page.
const ROOM: usize = 1 << 30;

/// The tables of an HTML page, in the order of the page. A cell over several rows or columns is repeated in each, up to `room` bytes.
fn tables(html: &str, mut room: usize) -> Vec<Found> {
    const SPAN: usize = 1000;
    let mut out: Vec<Found> = vec![];
    let mut inside = 0usize;
    // For each column, what a cell from above still fills, and in how many rows.
    let mut above: Vec<Option<(usize, String)>> = vec![];
    let (mut row, mut part): (Option<Vec<String>>, Option<Part>) = (None, None);

    // Takes what so many cells of a text need. False: there is no room for them, and none is left.
    fn takes(room: &mut usize, cells: usize, text: &str) -> bool {
        let left = room.checked_sub(cells.saturating_mul(text.len() + 24));
        *room = left.unwrap_or(0);
        left.is_some()
    }
    fn fill(row: &mut Vec<String>, above: &mut [Option<(usize, String)>], room: &mut usize) {
        while let Some(slot) = above.get_mut(row.len()) {
            let Some((n, text)) = slot.take() else { return };
            if !takes(room, 1, &text) {
                return;
            }
            row.push(text.clone());
            if n > 1 {
                *slot = Some((n - 1, text));
            }
        }
    }
    fn end_cell(row: &mut Option<Vec<String>>, part: &mut Option<Part>, above: &mut Vec<Option<(usize, String)>>, room: &mut usize) {
        let Some(p) = part.take() else { return };
        let Some(r) = row.as_mut() else { return };
        let text = unescape(&p.text).split_whitespace().collect::<Vec<_>>().join(" ");
        if !takes(room, p.wide * 2, &text) {
            return;
        }
        for _ in 0..p.wide {
            fill(r, above, room);
            let at = r.len();
            r.push(text.clone());
            if p.high > 1 {
                if above.len() <= at {
                    above.resize(at + 1, None);
                }
                above[at] = Some((p.high - 1, text.clone()));
            }
        }
    }
    fn end_row(out: &mut [Found], row: &mut Option<Vec<String>>, part: &mut Option<Part>, above: &mut Vec<Option<(usize, String)>>, room: &mut usize) {
        end_cell(row, part, above, room);
        if let Some(mut r) = row.take() {
            fill(&mut r, above, room);
            if let Some(t) = out.last_mut().filter(|_| !r.is_empty()) {
                t.rows.push(r);
            }
        }
    }

    let mut rest = html;
    while let Some(i) = rest.find('<') {
        if room == 0 {
            break;
        }
        if let Some(p) = part.as_mut().filter(|_| inside == 1) {
            p.text.push_str(&rest[..i]);
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        // "a < b" is text.
        if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            if let Some(p) = part.as_mut().filter(|_| inside == 1) {
                p.text.push('<');
            }
            rest = &rest[1..];
            continue;
        }
        let Some(e) = tag_end(rest) else { break };
        let tag = &rest[1..e];
        rest = &rest[e + 1..];
        let name: String = tag.chars().enumerate().take_while(|(i, c)| c.is_ascii_alphanumeric() || *i == 0 && *c == '/').map(|x| x.1).collect::<String>().to_ascii_lowercase();
        // What stands in a script or a style is no text of the page.
        if matches!(name.as_str(), "script" | "style") {
            let ends = |e: usize| rest[e + 2..].get(..name.len()).is_some_and(|n| n.eq_ignore_ascii_case(&name));
            rest = rest.match_indices("</").map(|m| m.0).find(|e| ends(*e)).map_or("", |e| &rest[e..]);
            continue;
        }
        let span = |k: &str| attribute(tag, k).map_or(Some(1), |v| v.trim().parse::<usize>().ok().filter(|n| (1..=SPAN).contains(n)));
        match name.as_str() {
            "table" => {
                inside += 1;
                if inside == 1 {
                    out.push(Found::default());
                    above.clear();
                } else if let Some(t) = out.last_mut() {
                    t.odd = Some("another table stands inside it".into());
                }
            }
            "/table" if inside > 0 => {
                if inside == 1 {
                    end_row(&mut out, &mut row, &mut part, &mut above, &mut room);
                    if let Some(t) = out.last_mut() {
                        t.closed = true;
                    }
                }
                inside -= 1;
            }
            "tr" if inside == 1 => {
                end_row(&mut out, &mut row, &mut part, &mut above, &mut room);
                row = Some(vec![]);
            }
            "/tr" if inside == 1 => end_row(&mut out, &mut row, &mut part, &mut above, &mut room),
            "td" | "th" if inside == 1 => {
                end_cell(&mut row, &mut part, &mut above, &mut room);
                if row.is_none() {
                    row = Some(vec![]);
                }
                match (span("colspan"), span("rowspan")) {
                    (Some(wide), Some(high)) => part = Some(Part { text: String::new(), wide, high }),
                    _ => {
                        if let Some(t) = out.last_mut() {
                            t.odd = Some("a cell of it reaches over a number of rows or columns that is not clear".into());
                        }
                    }
                }
            }
            "/td" | "/th" if inside == 1 => end_cell(&mut row, &mut part, &mut above, &mut room),
            // These end a word. Others, such as <b>, may stand in the middle of one.
            "br" | "p" | "/p" | "div" | "/div" | "li" | "/li" => {
                if let Some(p) = part.as_mut() {
                    p.text.push(' ');
                }
            }
            _ => {}
        }
    }
    // Also when it ran out at the last cell: some of the table is missing.
    if let Some(t) = out.last_mut().filter(|_| room == 0) {
        t.odd = Some("its cells over several rows and columns make a table that is too large".into());
    }
    out
}

/// One table of a page: its first row is the names.
fn of_page(html: &str, which: Option<usize>) -> Result<(Raw, String), String> {
    let all = tables(html, ROOM);
    let list = || all.iter().enumerate().map(|(i, t)| format!("{}: {} rows, begins with {}", i + 1, t.rows.len(), t.rows.first().map_or("nothing".into(), |r| r.iter().take(4).cloned().collect::<Vec<_>>().join(" | ")))).collect::<Vec<_>>().join("; ");
    let at = match (which, all.len()) {
        (_, 0) => return Err("the page has no table. One that a script draws is not in the page itself: look for the address that the script asks".into()),
        (None, 1) => 0,
        (None, n) => return Err(format!("the page has {n} tables. Choose one with --table. {}", list())),
        (Some(k), n) if k >= 1 && k <= n => k - 1,
        (Some(k), _) => return Err(format!("there is no table {k}. {}", list())),
    };
    let t = &all[at];
    if let Some(why) = &t.odd {
        return Err(format!("table {} cannot be read: {why}", at + 1));
    }
    if !t.closed {
        return Err(format!("table {} never ends, so the page may be cut", at + 1));
    }
    let Some((names, rows)) = t.rows.split_first().filter(|x| !x.1.is_empty()) else { return Err(format!("table {} has no rows below its names", at + 1)) };
    if let Some(i) = rows.iter().position(|r| r.len() != names.len()) {
        return Err(format!("row {} of table {} has {} cells and the names have {}", i + 1, at + 1, rows[i].len(), names.len()));
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(n) = names.iter().find(|n| !seen.insert(n.to_lowercase())) {
        return Err(format!("two columns of table {} are called \"{n}\"", at + 1));
    }
    Ok((Raw { names: names.clone(), rows: rows.to_vec(), delim: ',', history: vec![], unended: false }, format!("table {} of the page", at + 1)))
}

/// Fields at the top of an answer that say where the next page is.
fn next_page(top: &flatten::Node) -> Option<String> {
    let flatten::Node::Map(m) = top else { return None };
    // {"page": 1, "total_pages": 5}
    let number = |names: &[&str]| m.iter().find_map(|(k, v)| match v {
        flatten::Node::Leaf(s) if names.contains(&k.to_lowercase().replace(['_', '-'], "").as_str()) => s.parse::<u64>().ok().map(|n| (k, n)),
        _ => None,
    });
    if let (Some((_, at)), Some((k, all))) = (number(&["page", "currentpage", "pagenumber"]), number(&["totalpages", "pagecount", "lastpage", "pages"])) && at < all {
        return Some(k.clone());
    }
    m.iter().find_map(|(k, v)| {
        let low = k.to_lowercase().replace(['_', '-'], "");
        match v {
            flatten::Node::Leaf(s) if matches!(low.as_str(), "next" | "nextpage" | "nextpagetoken" | "nextcursor" | "nexturl" | "nextlink" | "hasmore" | "hasnext" | "hasnextpage" | "@odata.nextlink") && !matches!(s.as_str(), "" | "false" | "0") => Some(k.clone()),
            // {"links": {"next": ...}} and {"paging": {"next": ...}}
            flatten::Node::Map(_) if matches!(low.as_str(), "links" | "paging" | "pagination" | "meta" | "pageinfo") => next_page(v).map(|n| format!("{k}.{n}")),
            flatten::Node::Map(_) if low == "next" => Some(k.clone()),
            _ => None,
        }
    })
}

/// How many records the part of an answer has whose rows were taken: the entries of its one list. A list inside of a record makes more rows
/// than there are records, and an empty list makes one row. None where no one list is the records.
fn records(n: &flatten::Node) -> Option<usize> {
    match n {
        flatten::Node::List(l) => Some(l.len()),
        flatten::Node::Map(m) => {
            let mut lists = m.iter().filter_map(|(_, v)| match v {
                flatten::Node::List(l) => Some(l.len()),
                _ => None,
            });
            let first = lists.next()?;
            if lists.next().is_some() { None } else { Some(first) }
        }
        _ => None,
    }
}

/// An answer that says how many records there are, and brings fewer.
fn fewer(top: &flatten::Node, rows: usize) -> Option<String> {
    let flatten::Node::Map(m) = top else { return None };
    m.iter().find_map(|(k, v)| {
        let low = k.to_lowercase().replace(['_', '-'], "");
        match v {
            flatten::Node::Leaf(s) if matches!(low.as_str(), "totalresults" | "totalcount" | "totalrecords" | "totalitems" | "totalrows" | "totalhits" | "totalelements") => s.parse::<u64>().ok().filter(|n| *n > rows as u64).map(|n| format!("the answer says {k} {n}, and {rows} came, so there may be more pages than this one")),
            flatten::Node::Map(_) if matches!(low.as_str(), "links" | "paging" | "pagination" | "meta" | "pageinfo") => fewer(v, rows),
            _ => None,
        }
    })
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy fetch URL [--rows PATH] [--join PATH[,PATH]] [--table N] [--token-env NAME] --to NEW.csv";
    let (set, plain) = flags(args, &["--rows", "--join", "--table", "--token-env", "--to"]);
    let ([url], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    let url = url.as_str();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        fail("the address begins with https:// or http://");
    }
    crate::tidy_cli::free(Some(*to), "");
    let which = super::whole(&set, "--table").map(|n| n as usize);
    let shown = plain_address(url);
    // The certificates that this computer trusts. Without one, a page over https is refused, and never read unchecked.
    let roots = rustls_native_certs::load_native_certs().certs.into_iter().map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned()).collect::<Vec<_>>();
    // What was asked over https is not taken from an address without it that the server sends on to.
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider())).root_certs(ureq::tls::RootCerts::from(roots)).build();
    let agent = ureq::Agent::config_builder().tls_config(tls).https_only(url.starts_with("https://")).http_status_as_error(false).max_redirects(5).timeout_global(Some(Duration::from_secs(120))).user_agent(concat!("entropy/", env!("CARGO_PKG_VERSION"))).build().new_agent();
    let mut ask = agent.get(url).header("Accept", "application/json, text/csv, application/xml, text/html;q=0.8, */*;q=0.5");
    // The key stays in the environment: on the command line it would stand in the history of the terminal.
    if let Some(name) = set.get("--token-env") {
        if url.starts_with("http://") && !stays_here(url) {
            fail("a key is only sent over https://");
        }
        let key = std::env::var(name).unwrap_or_else(|_| fail(&format!("the environment has no {name}")));
        ask = ask.header("Authorization", format!("Bearer {}", key.trim()));
    }
    let mut res = ask.call().unwrap_or_else(|e| fail(&refused(&shown, &e)));
    let status = res.status().as_u16();
    if status != 200 {
        fail(&format!("{shown} answered {status}{}, so nothing was written", match status { 401 | 403 => " (it wants a key, or does not allow this)", 404 => " (there is nothing at this address)", 429 => " (too many requests: wait before the next one)", 500.. => " (the server has a fault)", _ => "" }));
    }
    let more_by_header = res.headers().get("link").and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("rel=\"next\"") || v.contains("rel=next"));
    let kind = res.body().mime_type().unwrap_or("").to_lowercase();
    let body = res.body_mut().with_config().limit(MOST).read_to_vec().unwrap_or_else(|e| fail(&format!("{shown}: the answer did not arrive whole: {e}")));
    let sum = quarter_report::sha256(&body);
    let start = String::from_utf8_lossy(&body[..body.len().min(400)]).trim_start_matches('\u{feff}').trim_start().to_lowercase();
    let page = kind.contains("html") || start.starts_with("<!doctype html") || start.starts_with("<html");
    let bad = |e: String| -> ! { fail(&format!("{shown}: {e}")) };
    let mut open: Vec<String> = vec![];
    let what: String;
    let raw = if page {
        let text = std::str::from_utf8(&body).unwrap_or_else(|_| bad("the page is not UTF-8 text".into()));
        let (raw, name) = of_page(text, which).unwrap_or_else(|e| bad(e));
        what = name;
        raw
    } else {
        if which.is_some() {
            fail("--table goes with a page of HTML, and this is none");
        }
        let form = if kind.contains("ndjson") || kind.contains("jsonl") || kind.contains("json-seq") || shown.ends_with(".jsonl") || shown.ends_with(".ndjson") { "jsonl" } else if kind.contains("json") || start.starts_with(['{', '[']) { "json" } else if kind.contains("xml") || start.starts_with('<') { "xml" } else { "csv" };
        what = form.to_uppercase();
        if form == "csv" {
            if set.contains_key("--rows") || set.contains_key("--join") {
                fail("--rows and --join go with JSON and XML, and this is none");
            }
            let raw = Raw::read(&body).unwrap_or_else(|e| bad(e));
            if raw.names.len() < 2 && !kind.contains("csv") {
                bad(format!("the answer ({}) is no table that is known here", if kind.is_empty() { "of no named kind" } else { &kind }));
            }
            if let Some(t) = raw.torn() {
                open.push(t);
            }
            raw
        } else {
            let top = flatten::tree_of(&format!("x.{form}"), &body).unwrap_or_else(|e| bad(e));
            if let Some(n) = next_page(&top) {
                open.push(format!("the answer has the field {n}, so there are more pages than this one"));
            }
            let (n, beside) = match set.get("--rows") {
                Some(p) => flatten::part(&top, p).unwrap_or_else(|e| bad(e)),
                None => (&top, vec![]),
            };
            if !beside.is_empty() {
                println!("note: not in the table, because they stand outside of the rows: {}.", beside.join(", "));
            }
            let join: Vec<&str> = set.get("--join").map_or(vec![], |j| super::listed(j, U));
            let raw = flatten::flat(n, &join).unwrap_or_else(|e| bad(e));
            if open.is_empty() {
                open.extend(fewer(&top, records(n).unwrap_or(raw.rows.len())));
            }
            raw
        }
    };
    if more_by_header {
        open.push("the server says that there is a next page".into());
    }
    crate::lists_out::write_new(std::path::Path::new(to), raw.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {} rows and {} columns from {what}.", raw.rows.len(), raw.names.len());
    println!("Source: {shown}, asked {}, {} bytes, SHA-256 {sum}.", chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z"), body.len());
    open.iter().for_each(|o| println!("Not checked: {o}."));
    if open.is_empty() { 0 } else { 5 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 cells of 1000 x 1000 in a page of 7 KB are 200 million cells.
    #[test]
    fn a_small_page_does_not_become_a_table_that_fills_the_memory() {
        let page = format!("<table><tr>{}{}</table>", "<td colspan=1000 rowspan=1000>x".repeat(200), "<tr>".repeat(1000));
        let t = tables(&page, 1 << 20);
        assert!(t.len() == 1 && t[0].odd.as_deref().is_some_and(|o| o.contains("too large")), "{:?}", t[0].odd);
        let page = "<table><tr><th>a<th>b<tr><td rowspan=2>1<td>2<tr><td>3</table>";
        let t = tables(page, 1 << 20);
        assert_eq!((t[0].rows.clone(), t[0].odd.clone(), t[0].closed), (vec![vec!["a".to_string(), "b".into()], vec!["1".into(), "2".into()], vec!["1".into(), "3".into()]], None, true));
    }

    /// 100 of 1234 records came, and the answer has no field for the next page.
    #[test]
    fn an_answer_with_fewer_records_than_it_says_is_not_whole() {
        let top = |text: &str| flatten::tree_of("x.json", text.as_bytes()).unwrap();
        let said = fewer(&top("{\"total_count\": 1234, \"items\": [{\"id\": 1}]}"), 100).unwrap();
        assert!(said.contains("total_count 1234, and 100 came"), "{said}");
        assert!(fewer(&top("{\"meta\": {\"totalResults\": 3}, \"items\": []}"), 2).is_some());
        // All of them, and the sum of an order, which counts nothing.
        assert_eq!(fewer(&top("{\"total_count\": 100, \"items\": [{\"id\": 1}]}"), 100), None);
        assert_eq!(fewer(&top("{\"total\": 512, \"items\": [{\"id\": 1}]}"), 1), None);
        // Two orders with three lines each are six rows of two records, and no record at all is one row.
        let two = "{\"total_count\": 5, \"orders\": [{\"lines\": [1, 2, 3]}, {\"lines\": [4, 5, 6]}]}";
        assert_eq!((records(&top(two)), records(&top("{\"total_count\": 1, \"items\": []}"))), (Some(2), Some(0)));
        assert!(fewer(&top(two), 2).is_some());
        assert_eq!(records(&top("{\"a\": [1], \"b\": [2]}")), None);
    }

    #[test]
    fn a_script_ends_at_its_own_end_in_any_letters() {
        let page = "<SCRIPT>'<table>' </b></Script><table><tr><td>a</table><script></scrip\u{e4}";
        let t = tables(page, 1 << 20);
        assert_eq!((t.len(), t[0].rows.clone()), (1, vec![vec!["a".to_string()]]));
    }
}
