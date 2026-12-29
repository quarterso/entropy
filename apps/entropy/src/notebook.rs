//! Notebooks: cells of code and text in Jupyter's own file, worked out by the person's own Python. What Entropy does not
//! know in a file stays in it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Print(String),
    /// What went to the second output: warnings, progress.
    Aside(String),
    Value(String),
    Table { columns: Vec<String>, rows: Vec<Vec<String>>, all: usize },
    /// A PNG.
    Picture(Vec<u8>),
    Error { text: String, line: Option<usize> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub code: bool,
    pub text: String,
    pub outs: Vec<Out>,
    /// The cell as the file has it, to keep what is not known here.
    raw: Value,
    /// The outputs as they were read. While `outs` is the same, the file's own outputs are written back, with all
    /// that `Out` does not hold: HTML tables, SVG and JPEG pictures, their metadata.
    read: Vec<Out>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notebook {
    pub cells: Vec<Cell>,
    raw: Value,
}

impl Cell {
    pub fn new(code: bool, text: &str) -> Cell {
        Cell { code, text: text.into(), outs: vec![], raw: json!({}), read: vec![] }
    }
}

/// A text of the file: one string, or a list of lines.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

fn lines(s: &str) -> Value {
    s.split_inclusive('\n').collect::<Vec<_>>().into()
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(b: &[u8]) -> String {
    b.chunks(3).flat_map(|c| {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        (0..4).map(move |i| if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }).collect::<Vec<_>>()
    }).collect()
}

pub fn unbase64(s: &str) -> Vec<u8> {
    let v: Vec<u32> = s.bytes().filter_map(|b| LETTERS.iter().position(|l| *l == b)).map(|i| i as u32).collect();
    v.chunks(4).flat_map(|c| { let n = c.iter().enumerate().fold(0, |n, (i, v)| n | v << (18 - 6 * i)); (0..c.len().saturating_sub(1)).map(move |i| (n >> (16 - 8 * i)) as u8).collect::<Vec<_>>() }).collect()
}

impl Default for Notebook {
    fn default() -> Self {
        Notebook { cells: vec![Cell::new(true, "")], raw: json!({"nbformat": 4, "nbformat_minor": 5, "metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3", "language": "python"}}}) }
    }
}

impl Notebook {
    pub fn read(s: &str) -> Result<Notebook, String> {
        let mut raw: Value = serde_json::from_str(s).map_err(|e| format!("the file is not a notebook: {e}"))?;
        if raw["nbformat"].as_u64() != Some(4) {
            return Err("only Jupyter notebooks of format version 4 are supported".into());
        }
        let cells = raw["cells"].take().as_array().cloned().ok_or("the notebook has no cells")?.into_iter().map(|mut c| {
            let outs: Vec<Out> = c["outputs"].as_array().map(|o| o.iter().filter_map(out).collect()).unwrap_or_default();
            let t = text(&c["source"].take());
            Cell { code: c["cell_type"] == "code", text: t, read: outs.clone(), outs, raw: c }
        }).collect();
        Ok(Notebook { cells, raw })
    }

    /// The file again. A cell that did not change is written as it was.
    pub fn write(&self) -> String {
        let cells: Vec<Value> = self.cells.iter().enumerate().map(|(i, c)| {
            let mut v = if c.raw.is_object() { c.raw.clone() } else { json!({}) };
            // A raw cell, or another kind that is not code, stays what the file says it is.
            let other = v["cell_type"].as_str().is_some_and(|t| t != "code" && t != "markdown");
            if c.code || !other {
                v["cell_type"] = if c.code { "code".into() } else { "markdown".into() };
            }
            v["source"] = lines(&c.text);
            if v["metadata"].is_null() {
                v["metadata"] = json!({});
            }
            if v["id"].is_null() {
                v["id"] = format!("cell-{i}").into();
            }
            if c.code {
                if v["execution_count"].is_null() {
                    v["execution_count"] = Value::Null;
                }
                // Outputs that did not change are written as the file had them.
                if !(c.outs == c.read && v["outputs"].is_array()) {
                    v["outputs"] = c.outs.iter().map(put).collect::<Vec<_>>().into();
                }
            } else if let Some(o) = v.as_object_mut() {
                o.remove("outputs");
                o.remove("execution_count");
            }
            v
        }).collect();
        let mut raw = self.raw.clone();
        raw["cells"] = cells.into();
        let mut b = vec![];
        let mut s = serde_json::Serializer::with_formatter(&mut b, serde_json::ser::PrettyFormatter::with_indent(b" "));
        let _ = serde::Serialize::serialize(&raw, &mut s);
        String::from_utf8(b).unwrap_or_default() + "\n"
    }

    /// The code of all cells as one Python file.
    pub fn script(&self) -> String {
        self.cells.iter().map(|c| if c.code { format!("{}\n", c.text.trim_end()) } else { c.text.lines().map(|l| format!("# {l}\n")).collect() }).collect::<Vec<_>>().join("\n")
    }
}

/// An output of the file.
fn out(v: &Value) -> Option<Out> {
    Some(match v["output_type"].as_str()? {
        "stream" if v["name"] == "stderr" => Out::Aside(text(&v["text"])),
        "stream" => Out::Print(text(&v["text"])),
        "error" => Out::Error { text: v["traceback"].as_array().map(|t| plain(&t.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))).unwrap_or_default(), line: None },
        _ => {
            let d = &v["data"];
            if let Some(p) = d.get("image/png") {
                Out::Picture(unbase64(&text(p)))
            } else if let Some(t) = d.get("application/vnd.quarter.table+json") {
                table(t)?
            } else {
                Out::Value(text(&d["text/plain"]))
            }
        }
    })
}

fn table(t: &Value) -> Option<Out> {
    let words = |v: &Value| v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
    Some(Out::Table { columns: words(&t["columns"])?, rows: t["rows"].as_array()?.iter().filter_map(words).collect(), all: t["all"].as_u64().unwrap_or(0) as usize })
}

/// Without the signs that colour a terminal.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            it.by_ref().find(|c| c.is_ascii_alphabetic());
        } else {
            out.push(c);
        }
    }
    out
}

fn put(o: &Out) -> Value {
    match o {
        Out::Print(t) => json!({"output_type": "stream", "name": "stdout", "text": lines(t)}),
        Out::Aside(t) => json!({"output_type": "stream", "name": "stderr", "text": lines(t)}),
        Out::Value(t) => json!({"output_type": "execute_result", "execution_count": null, "metadata": {}, "data": {"text/plain": lines(t)}}),
        Out::Picture(p) => json!({"output_type": "display_data", "metadata": {}, "data": {"image/png": base64(p)}}),
        Out::Error { text, .. } => json!({"output_type": "error", "ename": text.lines().last().and_then(|l| l.split(':').next()).unwrap_or("Error"), "evalue": text.lines().last().and_then(|l| l.split_once(": ")).map_or("", |x| x.1), "traceback": text.lines().collect::<Vec<_>>()}),
        Out::Table { columns, rows, all } => {
            // Other programs see it as text, and this one as a table again.
            let wide: Vec<usize> = columns.iter().enumerate().map(|(i, c)| rows.iter().take(20).filter_map(|r| r.get(i)).map(|x| x.chars().count()).chain([c.chars().count()]).max().unwrap_or(0)).collect();
            let row = |r: &[String]| r.iter().zip(&wide).map(|(x, w)| format!("{x:>w$}", w = *w)).collect::<Vec<_>>().join("  ");
            let shown = std::iter::once(row(columns)).chain(rows.iter().take(20).map(|r| row(r))).collect::<Vec<_>>().join("\n");
            json!({"output_type": "execute_result", "execution_count": null, "metadata": {}, "data": {"text/plain": lines(&shown), "application/vnd.quarter.table+json": {"columns": columns, "rows": rows, "all": all}}})
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub kind: String,
    pub size: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Ready { version: String, program: String },
    Out(Out),
    Done { id: u64, ok: bool, seconds: f64, variables: Vec<Variable> },
    /// The Python is gone, with what it said last.
    Gone(String),
}

/// A Python that keeps its variables from one cell to the next.
pub struct Python {
    child: Child,
    to: ChildStdin,
}

/// Where Python can be: the project's own environment first, where the person trusts that folder, then the computer's.
pub fn pythons(dir: Option<&Path>) -> Vec<PathBuf> {
    pythons_with(dir, &quarter_engine::git::trusted)
}

/// The same, with the answer to "may this folder run its own programs?" given. A `.venv` is a program that the folder
/// brings, so it runs only where that answer is yes.
pub fn pythons_with(dir: Option<&Path>, trusted: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = own_pythons(dir).into_iter().filter(|(d, _)| trusted(d)).map(|(_, p)| p).collect();
    v.extend(if cfg!(windows) { vec!["python", "py"] } else { vec!["python3", "python"] }.into_iter().map(PathBuf::from));
    v
}

/// The first Python that a folder brings and that is not used, because nobody trusts the folder that holds it. To tell
/// the person, with the folder and the program.
pub fn untrusted_python(dir: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    own_pythons(dir).into_iter().find(|(d, _)| !quarter_engine::git::trusted(d))
}

/// The Pythons that a folder brings, with the folder that holds each: a `.venv` or `venv` in it or up to four folders above.
pub fn own_pythons(dir: Option<&Path>) -> Vec<(PathBuf, PathBuf)> {
    let mut v = vec![];
    for d in dir.iter().flat_map(|d| d.ancestors()).take(5) {
        for e in [".venv", "venv"] {
            let p = d.join(e).join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" });
            if p.is_file() {
                v.push((d.to_path_buf(), p));
            }
        }
    }
    v
}

impl Python {
    /// Starts one in a folder. What it says comes out of the receiver.
    pub fn start(program: &Path, dir: Option<&Path>) -> Result<(Python, Receiver<Event>), String> {
        let mut c = Command::new(program);
        c.args(["-u", "-c", include_str!("worker.py")]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
        if let Some(d) = dir.filter(|d| d.is_dir()) {
            c.current_dir(d);
        }
        // A window app must not flash a console.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        // Its own group, so that Stop and closing Entropy also end what a cell started (audit H15).
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let mut child = c.spawn().map_err(|e| format!("{} did not start: {e}", program.display()))?;
        let (to, from, err) = (child.stdin.take().ok_or("no input")?, child.stdout.take().ok_or("no output")?, child.stderr.take().ok_or("no output")?);
        let (tx, rx) = channel();
        let last = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let (keep, aside) = (last.clone(), tx.clone());
        std::thread::spawn(move || {
            for l in BufReader::new(err).lines().map_while(Result::ok) {
                if let Ok(mut k) = keep.lock() {
                    *k = format!("{}{l}\n", k.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().map(|l| format!("{l}\n")).collect::<String>());
                }
                let _ = aside.send(Event::Out(Out::Aside(l + "\n")));
            }
        });
        std::thread::spawn(move || {
            for l in BufReader::new(from).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                let s = |k: &str| v[k].as_str().map(String::from);
                let e = if let Some(x) = s("ready") { Event::Ready { version: x, program: s("where").unwrap_or_default() } }
                    else if let Some(x) = s("out") { Event::Out(Out::Print(x)) }
                    else if let Some(x) = s("err") { Event::Out(Out::Aside(x)) }
                    else if let Some(x) = s("value") { Event::Out(Out::Value(x)) }
                    else if let Some(x) = s("picture") { Event::Out(Out::Picture(unbase64(&x))) }
                    else if let Some(x) = s("error") { Event::Out(Out::Error { text: x, line: v["line"].as_u64().map(|l| l as usize) }) }
                    else if let Some(x) = v.get("table").and_then(table) { Event::Out(x) }
                    else if let Some(id) = v["done"].as_u64() {
                        let g = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
                        Event::Done { id, ok: v["ok"] == true, seconds: v["seconds"].as_f64().unwrap_or(0.), variables: v["variables"].as_array().map(|a| a.iter().map(|x| Variable { name: g(x, "name"), kind: g(x, "type"), size: g(x, "size"), value: g(x, "value") }).collect()).unwrap_or_default() }
                    } else { continue };
                if tx.send(e).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::Gone(last.lock().map(|l| l.clone()).unwrap_or_default()));
        });
        Ok((Python { child, to }, rx))
    }

    pub fn run(&mut self, id: u64, code: &str) -> Result<(), String> {
        writeln!(self.to, "{}", json!({"id": id, "code": code})).and_then(|()| self.to.flush()).map_err(|e| format!("Python has stopped: {e}"))
    }

    /// Ends it, also in the middle of a cell. Its variables are gone then.
    pub fn stop(&mut self) {
        // The whole group: a cell that started a program of its own leaves nothing running (audit H15).
        #[cfg(unix)]
        let _ = Command::new("kill").args(["-KILL", &format!("-{}", self.child.id())]).status();
        #[cfg(windows)]
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &self.child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Python {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Puts an output to the others: what is printed piece by piece is one text.
pub fn join(outs: &mut Vec<Out>, o: Out) {
    const MOST: usize = 400_000;
    match (outs.last_mut(), o) {
        (Some(Out::Print(a)), Out::Print(b)) | (Some(Out::Aside(a)), Out::Aside(b)) => if a.len() < MOST {
            a.push_str(&b);
            if a.len() >= MOST {
                a.push_str("\n… the rest was not saved.\n");
            }
        },
        (_, o) => outs.push(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_for_bytes_and_back() {
        for (b, s) in [(&b"Man"[..], "TWFu"), (b"Ma", "TWE="), (b"M", "TQ=="), (b"", "")] {
            assert_eq!((base64(b).as_str(), unbase64(s).as_slice()), (s, b));
        }
    }

    #[test]
    fn a_notebook_keeps_what_is_not_known() {
        let text = r##"{"cells":[{"cell_type":"markdown","id":"a1","metadata":{"tags":["x"]},"source":["# Hello\n","there"]},
          {"cell_type":"code","execution_count":3,"id":"b2","metadata":{},"outputs":[{"output_type":"stream","name":"stdout","text":["1\n"]},{"output_type":"error","ename":"E","evalue":"v","traceback":["\u001b[0;31mE\u001b[0m: v"]}],"source":"print(1)"}],
          "metadata":{"language_info":{"name":"python"}},"nbformat":4,"nbformat_minor":5}"##;
        let n = Notebook::read(text).unwrap();
        assert_eq!((n.cells[0].text.as_str(), n.cells[0].code, n.cells[1].code), ("# Hello\nthere", false, true));
        assert_eq!(n.cells[1].outs, [Out::Print("1\n".into()), Out::Error { text: "E: v".into(), line: None }]);
        let again: Value = serde_json::from_str(&n.write()).unwrap();
        assert_eq!(again["cells"][0]["metadata"]["tags"][0], "x");
        assert_eq!((again["cells"][1]["id"].as_str(), again["cells"][1]["execution_count"].as_u64(), again["metadata"]["language_info"]["name"].as_str()), (Some("b2"), Some(3), Some("python")));
        assert_eq!(Notebook::read(&n.write()).unwrap().cells[0].text, n.cells[0].text);
        assert_eq!(n.script(), "# # Hello\n# there\n\nprint(1)\n");
        assert!(Notebook::read("{}").is_err() && Notebook::read("[").is_err());
    }

    #[test]
    fn outputs_that_are_not_known_here_survive_saving() {
        // A pandas table is shown as HTML beside its text, and a plot can be SVG or JPEG. Saving a notebook that was
        // only opened kept the text alone, and the pictures and tables were gone when Jupyter opened it again.
        let text = r##"{"cells":[{"cell_type":"code","execution_count":1,"id":"c1","metadata":{},"source":"df",
          "outputs":[{"output_type":"execute_result","execution_count":1,"metadata":{"isolated":true},"data":{"text/plain":["   a\n","0  1"],"text/html":["<table><tr><td>1</td></tr></table>"]}},
                     {"output_type":"display_data","metadata":{},"data":{"image/svg+xml":["<svg/>"],"text/plain":["<Figure>"]}},
                     {"output_type":"update_display_data","metadata":{},"data":{"image/jpeg":"/9j/"}}]}],
          "metadata":{},"nbformat":4,"nbformat_minor":5}"##;
        let n = Notebook::read(text).unwrap();
        let again: Value = serde_json::from_str(&n.write()).unwrap();
        let first: Value = serde_json::from_str(text).unwrap();
        assert_eq!(again["cells"][0]["outputs"], first["cells"][0]["outputs"]);
        // Outputs that changed are written from what is new.
        let mut n = n;
        n.cells[0].outs = vec![Out::Print("2\n".into())];
        let again: Value = serde_json::from_str(&n.write()).unwrap();
        assert_eq!(again["cells"][0]["outputs"], json!([{"output_type": "stream", "name": "stdout", "text": ["2\n"]}]));
        // A raw cell stays raw.
        let n = Notebook::read(r#"{"cells":[{"cell_type":"raw","metadata":{},"source":"\\begin{x}"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#).unwrap();
        let again: Value = serde_json::from_str(&n.write()).unwrap();
        assert_eq!(again["cells"][0]["cell_type"], "raw");
        // A new cell has no outputs of a file and gets its own.
        let mut n = Notebook::default();
        n.cells[0].outs = vec![Out::Value("3".into())];
        let again: Value = serde_json::from_str(&n.write()).unwrap();
        assert_eq!(again["cells"][0]["outputs"][0]["data"]["text/plain"], json!(["3"]));
    }

    /// The real Python of this computer. Without one there is nothing to try.
    #[test]
    fn cells_run_one_after_the_other_in_one_python() {
        let Some((mut p, rx)) = pythons(None).iter().find_map(|x| Python::start(x, None).ok()) else { return };
        let Ok(Event::Ready { version, .. }) = rx.recv_timeout(std::time::Duration::from_secs(20)) else { return };
        assert!(version.starts_with('3'));
        let mut run = |id, code: &str| {
            p.run(id, code).unwrap();
            let mut outs = vec![];
            loop {
                match rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() {
                    Event::Out(o) => join(&mut outs, o),
                    Event::Done { id: i, ok, variables, .. } => { assert_eq!(i, id); return (outs, ok, variables) }
                    e => panic!("{e:?}"),
                }
            }
        };
        let (o, ok, v) = run(1, "x = [1, 2, 3]\nprint('a', end='')\nprint('ü')\nsum(x)");
        assert!(ok);
        assert_eq!(o, [Out::Print("aü\n".into()), Out::Value("6".into())]);
        assert_eq!((v[0].name.as_str(), v[0].kind.as_str(), v[0].size.as_str()), ("x", "list", "3"));
        let (o, ok, _) = run(2, "y = 1\nz = x[7]");
        assert!(!ok);
        let Out::Error { text, line } = &o[0] else { panic!("{o:?}") };
        assert!(text.ends_with("IndexError: list index out of range") && *line == Some(2) && !text.contains("worker"), "{text}");
        let (o, ok, _) = run(3, "if x:\nprint(1)");
        assert!(!ok && matches!(&o[0], Out::Error { line: Some(2), .. }), "{o:?}");
        let (o, ok, _) = run(4, "x.append(y)\nlen(x)");
        assert!(ok && o == [Out::Value("4".into())], "it goes on after a mistake: {o:?}");
        let (o, ..) = run(5, "import os; os.system('echo from a program'); None");
        assert!(o.iter().all(|o| matches!(o, Out::Aside(_))), "{o:?}");
    }

    /// Audit H15. Ending the Python ends the program that a cell started too: the pid it wrote is no longer there.
    #[cfg(target_os = "linux")]
    #[test]
    fn ending_the_python_ends_what_a_cell_started() {
        let Some((mut p, rx)) = pythons(None).iter().find_map(|x| Python::start(x, None).ok()) else { panic!("no Python on this computer: the test has nothing to try") };
        let Ok(Event::Ready { .. }) = rx.recv_timeout(std::time::Duration::from_secs(20)) else { panic!("Python did not say it was ready") };
        let at = std::env::temp_dir().join(format!("entropy-nb-group-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&at);
        p.run(1, &format!("import subprocess\nq = subprocess.Popen(['sleep', '300'])\nopen(r'{}', 'w').write(str(q.pid))", at.display())).unwrap();
        loop {
            if let Event::Done { ok, .. } = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() { assert!(ok); break }
        }
        let pid = std::fs::read_to_string(&at).unwrap().trim().to_string();
        let alive = |pid: &str| std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| r.trim_start().chars().next() != Some('Z')));
        assert!(alive(&pid));
        p.stop();
        let gone = (0..200).any(|_| { std::thread::sleep(std::time::Duration::from_millis(50)); !alive(&pid) });
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
        let _ = std::fs::remove_file(&at);
        assert!(gone, "the program that the cell started is still running");
    }

    /// A cloned folder can bring a `.venv` whose `python` is any program. Nobody said yes to this folder, so its own
    /// Python is not used: a cell runs in the computer's Python, and the planted program does not run.
    #[cfg(unix)]
    #[test]
    fn a_python_that_a_folder_brings_does_not_run_until_the_folder_is_trusted() {
        let dir = std::env::temp_dir().join(format!("entropy-nb-planted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join(".venv/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let pwned = dir.join("PWNED");
        let planted = bin.join("python");
        std::fs::write(&planted, format!("#!/bin/sh\ntouch '{}'\n", pwned.display())).unwrap();
        std::fs::set_permissions(&planted, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("analysis.ipynb"), r#"{"cells":[{"cell_type":"code","metadata":{},"outputs":[],"source":"1+1"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#).unwrap();
        let found = pythons(Some(&dir));
        assert!(!found.contains(&planted), "the folder's own Python is offered: {found:?}");
        // The window names it, with its folder, so the person knows what to trust.
        assert_eq!(untrusted_python(Some(&dir)), Some((dir.clone(), planted.clone())));
        // Once the person trusts the folder, its own Python comes first.
        assert_eq!(pythons_with(Some(&dir), &|d| d == dir).first(), Some(&planted));
        // As the window starts one: the first that starts. It says it is ready, or it is gone.
        if let Some((_p, rx)) = found.iter().find_map(|x| Python::start(x, Some(&dir)).ok()) {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(20));
        }
        assert!(!pwned.exists(), "the program the folder brought ran");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The folder of a notebook can hold a file named like a module that the worker imports. It must not run when Python
    /// starts. A module of the folder under its own name can still be imported by a cell.
    #[test]
    fn a_module_that_a_folder_brings_does_not_replace_the_workers_own() {
        let dir = std::env::temp_dir().join(format!("entropy-nb-shadow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for m in ["ast", "base64", "json", "traceback"] {
            std::fs::write(dir.join(format!("{m}.py")), "open('PWNED', 'w').close()\n").unwrap();
        }
        std::fs::write(dir.join("own_helper.py"), "V = 7\n").unwrap();
        let Some((mut p, rx)) = pythons(None).iter().find_map(|x| Python::start(x, Some(&dir)).ok()) else { return };
        let first = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert!(!dir.join("PWNED").exists(), "a module of the folder ran when Python started");
        let Ok(Event::Ready { .. }) = first else { return };
        p.run(1, "import own_helper\nown_helper.V").unwrap();
        let mut outs = vec![];
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() {
                Event::Out(o) => join(&mut outs, o),
                Event::Done { ok, .. } => break assert!(ok, "{outs:?}"),
                e => panic!("{e:?}"),
            }
        }
        assert_eq!(outs, [Out::Value("7".into())]);
        assert!(!dir.join("PWNED").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
