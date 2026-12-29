//! The person's own Python: a notebook run again from top to bottom (job 127), and the versions of the packages kept so that a result can
//! be repeated (job 129). A notebook runs commands with the rights of whoever starts it, and it is started here by name.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::cli::{fail, flags};
use crate::notebook::{Cell, Event, Notebook, Out, Python, join, pythons};
use crate::quality_cli::plural;

/// The Python to use: the one that is named, or the first that answers.
fn program(named: Option<&str>, dir: &Path) -> PathBuf {
    if let Some(p) = named {
        return p.into();
    }
    if let Some((folder, p)) = crate::notebook::untrusted_python(Some(dir)) {
        println!("note: {} brings a Python of its own ({}), which is not used until you trust the folder in Entropy, or name it with --python.", folder.display(), p.display());
    }
    pythons(Some(dir)).into_iter().find(|p| std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success())).unwrap_or_else(|| fail("there is no Python here. Name one with --python"))
}

/// Runs the cells in their order in one new Python. Ok: every cell ran. Err: the first that did not, from 1, and why.
fn run_all(nb: &mut Notebook, python: &Path, dir: &Path, limit: Duration) -> Result<(String, usize), (usize, String)> {
    let (mut py, from) = Python::start(python, Some(dir)).map_err(|e| (0, e))?;
    let mut version = String::new();
    let mut ran = 0;
    let code: Vec<usize> = (0..nb.cells.len()).filter(|i| nb.cells[*i].code).collect();
    for i in &code {
        nb.cells[*i].outs.clear();
    }
    for i in code {
        let text = nb.cells[i].text.clone();
        if text.trim().is_empty() {
            continue;
        }
        // What is no Python is said by its name, before Python calls it a fault of the grammar.
        if let Some(l) = text.lines().map(str::trim_start).find(|l| l.starts_with(['%', '!'])) {
            return Err((i + 1, format!("\"{l}\" is a command of Jupyter, which is not run here")));
        }
        py.run(i as u64, &text).map_err(|e| (i + 1, e))?;
        let began = Instant::now();
        loop {
            let left = limit.checked_sub(began.elapsed()).filter(|l| !l.is_zero()).ok_or_else(|| (i + 1, format!("it did not end within {} seconds", limit.as_secs())))?;
            match from.recv_timeout(left) {
                Ok(Event::Ready { version: v, .. }) => version = v,
                Ok(Event::Out(o)) => join(&mut nb.cells[i].outs, o),
                Ok(Event::Done { id, ok, .. }) if id == i as u64 => {
                    ran += 1;
                    if ok {
                        break;
                    }
                    let why = nb.cells[i].outs.iter().rev().find_map(|o| if let Out::Error { text, .. } = o { text.lines().last().map(String::from) } else { None });
                    return Err((i + 1, why.unwrap_or_else(|| "it failed".into())));
                }
                Ok(Event::Done { .. }) => {}
                Ok(Event::Gone(said)) => return Err((i + 1, format!("Python ended in the middle of it. {}", said.lines().last().unwrap_or("")))),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return Err((i + 1, "Python is gone".into())),
            }
        }
    }
    Ok((version, ran))
}

/// What a cell showed. What goes to the second output (warnings, progress) is not in it, and what was printed around it is one text.
fn shown(c: &Cell) -> Vec<Out> {
    let mut out = vec![];
    c.outs.iter().filter(|o| !matches!(o, Out::Aside(_))).for_each(|o| join(&mut out, o.clone()));
    out
}

/// Whether two runs of a cell showed the same. None: this cannot be told. Jupyter keeps a table of pandas as text and this runner as a
/// table, a picture has other bytes with another version of what drew it, and an output with no text (a page, an SVG) is not read.
fn same(a: &[Out], b: &[Out]) -> Option<bool> {
    let mut sure = true;
    if a.len() != b.len() {
        return Some(false);
    }
    for (a, b) in a.iter().zip(b) {
        match (a, b) {
            (Out::Value(t), _) | (_, Out::Value(t)) if t.is_empty() => sure = false,
            (Out::Value(_), Out::Table { .. }) | (Out::Table { .. }, Out::Value(_)) => sure = false,
            (Out::Picture(x), Out::Picture(y)) => sure &= x == y,
            _ if a != b => return Some(false),
            _ => {}
        }
    }
    sure.then_some(true)
}

pub(super) fn notebook(args: &[String]) -> i32 {
    const U: &str = "usage: entropy notebook FILE.ipynb (--to NEW.ipynb | --check) [--python PROGRAM] [--limit SECONDS]";
    let check = args.iter().any(|a| a == "--check");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--check").cloned().collect();
    let (set, plain) = flags(&rest, &["--to", "--python", "--limit"]);
    let [file] = plain.as_slice() else { fail(U) };
    if check == set.contains_key("--to") {
        fail(U);
    }
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let limit = Duration::from_secs(super::whole(&set, "--limit").unwrap_or(3600).clamp(1, 86_400));
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let dir = at.parent().unwrap_or(Path::new(".")).to_path_buf();
    let text = quarter_report::read_text(&at, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let old = Notebook::read(&text).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let mut new = old.clone();
    let cells = new.cells.iter().filter(|c| c.code && !c.text.trim().is_empty()).count();
    if cells == 0 {
        fail(&format!("{file} has no cell of code"));
    }
    let python = program(set.get("--python").copied(), &dir);
    let done = run_all(&mut new, &python, &dir, limit);
    if let Some(to) = set.get("--to") {
        crate::lists_out::write_new(Path::new(to), new.write().as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    }
    match &done {
        Ok((version, ran)) => println!("{} of code ran from top to bottom in a new Python {version}.", plural(*ran, "cell", "cells")),
        Err((i, why)) => {
            println!("FAIL: cell {i} of {file} did not run: {why}. The cells behind it were not run.");
            if let Some(to) = set.get("--to") {
                println!("Wrote {to} with what the cells before it showed.");
            }
            return 1;
        }
    }
    if let Some(to) = set.get("--to") {
        println!("Wrote {to}. {file} is not changed.");
        return 0;
    }
    // A cell without a kept output has nothing to be held against.
    let (mut other, mut bare, mut unsure) = (vec![], vec![], vec![]);
    for (i, (a, b)) in old.cells.iter().zip(&new.cells).enumerate().filter(|(_, (a, _))| a.code) {
        let (a, b) = (shown(a), shown(b));
        if a.is_empty() && !b.is_empty() {
            bare.push((i + 1).to_string());
        } else {
            match same(&a, &b) {
                Some(true) => {}
                Some(false) => other.push((i + 1).to_string()),
                None => unsure.push((i + 1).to_string()),
            }
        }
    }
    if !other.is_empty() {
        println!("FAIL: cell {} showed something else than the file has. The file may be from cells that ran in another order, from other data or other packages.", other.join(", "));
        return 1;
    }
    if !bare.is_empty() {
        println!("Not checked: cell {} has no output in the file to hold the new one against.", bare.join(", "));
    }
    if !unsure.is_empty() {
        println!("Not checked: cell {} shows a table, a picture or a page that cannot be held against the one in the file. Look at it with --to.", unsure.join(", "));
    }
    if !bare.is_empty() || !unsure.is_empty() {
        return 5;
    }
    println!("PASS: every cell showed what the file has.");
    0
}

// ---------------------------------------------------------------- 129

/// The version of Python, its system, and every package that is there, one on a line: NAME==VERSION.
const LIST: &str = "import sys\nif sys.path[:1] == ['']: del sys.path[0]\nimport platform\nfrom importlib import metadata\nprint('# python ' + platform.python_version())\nprint('# system ' + platform.system() + ' ' + platform.machine())\nseen = {}\nfor d in metadata.distributions():\n    n = d.metadata['Name']\n    if n: seen.setdefault(n.lower().replace('_', '-').replace('.', '-'), d.version)\nfor n in sorted(seen): print(n + '==' + seen[n])\n";

const HEAD: &str = "# kept by entropy pins. To build the same environment: python -m pip install -r THIS_FILE";

/// The lines of a list of pins as names and versions. Err: a line that pins nothing.
fn pins(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = vec![];
    for (i, l) in text.lines().enumerate() {
        let l = l.trim();
        let pair = if let Some(p) = l.strip_prefix("# python ") { Some(("python", p)) } else if let Some(p) = l.strip_prefix("# system ") { Some(("system", p)) } else if l.is_empty() || l.starts_with('#') { None } else { Some(l.split_once("==").ok_or_else(|| format!("line {}: \"{l}\" pins no version", i + 1))?) };
        if let Some((n, v)) = pair {
            let n = n.trim().to_lowercase().replace(['_', '.'], "-");
            if out.iter().any(|o| o.0 == n) {
                return Err(format!("line {}: {n} stands twice", i + 1));
            }
            out.push((n, v.trim().to_string()));
        }
    }
    Ok(out)
}

pub(super) fn pinned(args: &[String]) -> i32 {
    const U: &str = "usage: entropy pins --write NEW.txt | --check PINS.txt [--python PROGRAM]";
    let (set, plain) = flags(args, &["--write", "--check", "--python"]);
    if !plain.is_empty() || set.contains_key("--write") == set.contains_key("--check") {
        fail(U);
    }
    crate::tidy_cli::free(set.get("--write").copied(), "");
    let here = std::env::current_dir().unwrap_or_else(|e| fail(&e.to_string()));
    let python = program(set.get("--python").copied(), &here);
    let o = std::process::Command::new(&python).args(["-c", LIST]).output().unwrap_or_else(|e| fail(&format!("{}: {e}", python.display())));
    if !o.status.success() {
        fail(&format!("{} could not list its packages: {}", python.display(), String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
    }
    let now = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    let have = pins(&now).unwrap_or_else(|e| fail(&e));
    let of = |list: &[(String, String)], n: &str| list.iter().find(|p| p.0 == n).map(|p| p.1.clone());
    let packages = have.iter().filter(|p| p.0 != "python" && p.0 != "system").count();
    if let Some(to) = set.get("--write") {
        crate::lists_out::write_new(Path::new(to), format!("{HEAD}\n{now}").as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: Python {} and {}.", of(&have, "python").unwrap_or_default(), plural(packages, "package", "packages"));
        return 0;
    }
    let file = set.get("--check").copied().unwrap_or("");
    let text = quarter_report::read_text(file, 16 << 20).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if !text.ends_with('\n') {
        println!("Not checked: {file} ends without a line end, so its last version may be cut.");
        return 5;
    }
    let want = pins(&text).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if of(&want, "python").is_none() {
        println!("Not checked: {file} does not say which Python it is for (a line # python 3.13.1).");
        return 5;
    }
    let mut wrong = 0;
    for (n, v) in &want {
        match of(&have, n) {
            Some(h) if h == *v => {}
            // Another system can give other last digits, and is no other package.
            Some(h) if n == "system" => println!("note: it was kept on {v}, and this is {h}. The last digits of a result can differ."),
            Some(h) => { wrong += 1; println!("  {n}: {v} is kept, and {h} is here"); }
            None => { wrong += 1; println!("  {n}: {v} is kept, and it is not here"); }
        }
    }
    let more: Vec<&str> = have.iter().filter(|h| of(&want, &h.0).is_none()).map(|h| h.0.as_str()).collect();
    if !more.is_empty() {
        println!("note: here and not in the list: {}.", more.join(", "));
    }
    if wrong > 0 {
        println!("FAIL: {} of {} differ, so a result may not come out the same. Build the environment with: python -m pip install -r {file}", wrong, want.len());
        return 1;
    }
    println!("PASS: Python and {} are as they were kept.", plural(want.iter().filter(|w| w.0 != "python" && w.0 != "system").count(), "package", "packages"));
    0
}
