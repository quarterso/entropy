//! A wrong or a missing argument is answered with one line that says what is wrong and the usage of that command, and `--help` after a command
//! shows that command alone. The whole help pushed the answer out of a terminal that shows only the end.

use std::process::Command;

fn said(words: &[&str]) -> (Option<i32>, String, String) {
    let folder = std::env::temp_dir().join(format!("entropy-short-help-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(words).current_dir(&folder).output().unwrap();
    (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// The commands that the whole help names, each once.
fn commands() -> Vec<String> {
    let (code, whole, err) = said(&["--help"]);
    assert!(code == Some(0) && err.is_empty(), "{code:?} {err}");
    let mut all: Vec<String> = whole.lines().filter_map(|l| l.strip_prefix("  entropy ")).filter_map(|l| l.split_whitespace().next()).map(String::from).collect();
    all.sort();
    all.dedup();
    assert!(all.len() > 60, "{all:?}");
    all
}

#[test]
fn the_help_of_a_command_shows_that_command_only() {
    let all = commands();
    for c in &all {
        let (code, out, err) = said(&[c, "--help"]);
        assert!(code == Some(0) && err.is_empty(), "{c}: {code:?} {err}");
        assert!(out.contains(&format!("entropy {c}")), "{c}: {out}");
        assert!(out.lines().count() < 40, "{c}: {out}");
        let other = out.lines().filter_map(|l| l.trim_start().trim_start_matches("usage: ").strip_prefix("entropy ")).filter_map(|l| l.split_whitespace().next()).find(|w| w != c && all.iter().any(|a| a == w));
        assert_eq!(other, None, "{c}: {out}");
        assert_eq!(said(&["help", c]), (code, out, err), "{c}");
    }
}

#[test]
fn a_wrong_argument_is_named_with_the_usage_of_its_command() {
    for (words, says, command) in [
        (&["check"][..], "entropy check needs FILE.\nusage: entropy check FILE", "entropy check "),
        (&["check", "a.csv", "--jsno"], "entropy check: the option --jsno is not in its usage.\nusage: entropy check FILE", "entropy check "),
        (&["capability"], "entropy capability needs FILE", "entropy capability "),
        (&["sql"], "entropy sql needs \"select ...\" FILE.\nusage: entropy sql ", "entropy sql "),
    ] {
        let (code, out, err) = said(words);
        assert!(code == Some(2) && out.is_empty() && err.starts_with(says), "{words:?}: {code:?} {out} {err}");
        assert!(err.len() < 1200 && err.lines().count() < 10, "{words:?}: {err}");
        assert!(err.lines().skip(1).filter(|l| l.contains("entropy ")).all(|l| l.contains(command)), "{words:?}: {err}");
    }
    let (code, out, err) = said(&["chekc", "a.csv"]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(2), "", "There is no command \"chekc\".\nusage: entropy COMMAND ...\nEvery command: entropy --help\n"));
}
