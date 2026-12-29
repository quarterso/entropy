//! Shared by the tests of the rows that were closed: a folder of its own, a file in it, and the `entropy` command.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn folder(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("entropy-close-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn put(d: &Path, name: &str, text: &str) -> String {
    std::fs::write(d.join(name), text).unwrap();
    d.join(name).to_string_lossy().into_owned()
}

/// Settings of the tests, so that no run notes anything in those of the person.
pub fn me() -> PathBuf {
    std::env::temp_dir().join(format!("entropy-test-me-{}", std::process::id()))
}

/// The exit code, stdout and stderr.
pub fn entropy(d: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(d).env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me()).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// A file of the examples that ship with Entropy.
pub fn example(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(name).to_string_lossy().into_owned()
}

/// The first number after `label` on the line that begins with it (leading spaces ignored). Panics, naming the output, when
/// there is no such line: a test must read what a person reads.
pub fn field(out: &str, label: &str) -> f64 {
    let line = out.lines().map(str::trim_start).find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no line {label:?} in:\n{out}"));
    let rest = line[label.len()..].trim_start();
    let word = rest.split(|c: char| c.is_whitespace() || c == ',').next().unwrap_or("");
    word.parse().unwrap_or_else(|_| panic!("{label:?}: {word:?} is no number in line {line:?}"))
}

/// The number that follows `key` anywhere in the output.
pub fn after(out: &str, key: &str) -> f64 {
    let at = out.find(key).unwrap_or_else(|| panic!("no {key:?} in:\n{out}")) + key.len();
    let word: String = out[at..].trim_start().chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | '+')).collect();
    // A full stop that ends the sentence is not part of the number.
    word.trim_end_matches('.').parse().unwrap_or_else(|_| panic!("{key:?}: {word:?} is no number in:\n{out}"))
}

pub fn near(a: f64, b: f64, e: f64, what: &str) {
    assert!((a - b).abs() <= e, "{what}: {a} is not {b} (within {e})");
}

/// A file cut at every byte, opened through the command. It never panics. A cut inside a line is Not checked (5) or refused
/// (2), never an answer (0 or 1), except the cut that only takes the last line end. A cut at a line end is a shorter file that is
/// whole, and may be answered. `args` gets the path of the file at its place.
pub fn cut_everywhere(d: &Path, name: &str, full: &str, args: &[&str]) {
    let f = d.join(name);
    for k in 0..full.len() {
        if !full.is_char_boundary(k) {
            continue;
        }
        std::fs::write(&f, &full[..k]).unwrap();
        let path = f.to_string_lossy().into_owned();
        let a: Vec<String> = args.iter().map(|x| if *x == "@" { path.clone() } else { x.to_string() }).collect();
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        let (code, o, e) = entropy(d, &a);
        assert!(code >= 0 && code != 101 && !e.contains("panicked"), "{args:?} cut at byte {k} of {name}: code {code}\n{o}{e}");
        let whole = full[..k].is_empty() || full[..k].ends_with('\n') || full[..k].trim_end() == full.trim_end();
        if !whole {
            assert!(code == 2 || code == 5, "{args:?} cut at byte {k} ({:?}): answered with code {code}\n{o}{e}", &full[..k]);
        }
    }
}
