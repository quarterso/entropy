//! The `entropy` command, as scripts use it: what it prints and the exit code (test plan C1 to C12). Scripts read the
//! codes: 0 same or passed, 1 different or failed, 2 refused, 5 not everything was checked.
#![cfg(feature = "sql")]

use std::path::{Path, PathBuf};
use std::process::Command;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("entropy-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put(d: &Path, name: &str, text: &str) -> String {
    std::fs::write(d.join(name), text).unwrap();
    d.join(name).to_string_lossy().into_owned()
}

/// Settings of the tests, so that no run notes anything in those of the person.
/// New in each run: the temporary folder can outlast a run, a process number comes again, and then the note of an earlier
/// run says that a pipeline made a file that it did not make here.
fn me() -> PathBuf {
    static RUN: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    let run = RUN.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    std::env::temp_dir().join(format!("entropy-test-me-{}-{run}", std::process::id()))
}

/// The exit code, what went to stdout, and what went to stderr.
fn entropy(d: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(d).env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me()).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn lists_say_same_different_and_refuse_by_their_exit_codes() {
    let d = folder("lists");
    let old = put(&d, "old.csv", "pn,qty\nA,1\nB,2\n");
    let new = put(&d, "new.csv", "pn,qty\nA,1\nB,3\n");
    // C1 and C2.
    assert_eq!(entropy(&d, &["lists", &old, &old]).0, 0);
    assert_eq!(entropy(&d, &["lists", &old, &new]).0, 1);
    // C3.
    let (code, _, err) = entropy(&d, &["lists", &old, &new, "--key", "Nope"]);
    assert_eq!(code, 2);
    assert!(err.contains("no sheet has the columns Nope"), "{err}");
    // C4: a file that is there is not written over, and nothing is compared first.
    let there = put(&d, "out.xlsx", "mine");
    let (code, _, err) = entropy(&d, &["lists", &old, &new, "--excel", &there]);
    assert_eq!(code, 2);
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(std::fs::read_to_string(&there).unwrap(), "mine");
    // C5.
    let (code, _, err) = entropy(&d, &["lists", &old, &new, "--excel", "x.html", "--page", "x.html"]);
    assert_eq!(code, 2);
    assert!(err.contains("need different names"), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn check_passes_fails_refuses_and_says_what_was_not_checked() {
    let d = folder("check");
    put(&d, "checks.toml", "[[table]]\nfiles = \"t*.csv\"\n[table.column.amps]\nmost = 40\n");
    // C6.
    let good = put(&d, "t1.csv", "time,amps\n1,12\n2,15\n");
    let (code, out, _) = entropy(&d, &["check", &good]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("All 2 checks passed"), "{out}");
    // C7.
    let bad = put(&d, "t2.csv", "time,amps\n1,12\n2,55\n");
    assert_eq!(entropy(&d, &["check", &bad]).0, 1);
    // C8: a column blank in every row is Not checked, never passed.
    let blank = put(&d, "t3.csv", "time,amps\n1,\n2,\n");
    let (code, out, _) = entropy(&d, &["check", &blank]);
    assert_eq!(code, 5, "{out}");
    assert!(out.lines().any(|l| l.trim_start().starts_with("not checked")), "{out}");
    // A cell that is no number is not passed by the limit either (audit H5).
    let mut text = "time,amps\n".to_string();
    (0..12).for_each(|i| text += &format!("{i},{}\n", 10 + i));
    text += "12,OVLD\n";
    let odd = put(&d, "t4.csv", &text);
    assert_eq!(entropy(&d, &["check", &odd]).0, 5);
    // C9: no checks for this file.
    let other = folder("check-none");
    let alone = put(&other, "x.csv", "a\n1\n");
    let (code, _, err) = entropy(&other, &["check", &alone]);
    assert_eq!(code, 2);
    assert!(err.contains("checks.toml"), "{err}");
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(other);
}

#[test]
fn runs_with_one_side_tables_of_another_kind_and_a_failing_pipeline() {
    let d = folder("misc");
    // C10.
    let a = put(&d, "a.json", r#"{"acc": 0.9}"#);
    let (code, out, err) = entropy(&d, &["runs", "--a", &a]);
    assert_eq!(code, 2, "{out}{err}");
    // C11.
    let f = put(&d, "f.flow", "name = \"f\"\n[[step]]\nname = \"bad\"\nrun = \"exit 4\"\n");
    let (code, out, _) = entropy(&d, &["flow", &f, "--trust"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("failed") && out.contains("bad"), "{out}");
    // C12.
    let t = put(&d, "t.csv", "id,v\n1,2\n");
    let m = put(&d, "m.pkl", "not a table");
    assert_eq!(entropy(&d, &["tables", &t, &m, "--key", "id"]).0, 2);
    let _ = std::fs::remove_dir_all(d);
}

/// A pipeline of a downloaded folder ran its commands at once. The settings of this person are a folder of the test.
#[cfg(unix)]
#[test]
fn a_pipeline_with_a_command_waits_for_a_yes_to_its_folder() {
    let (d, me) = (folder("flow-trust"), folder("flow-trust-me"));
    let f = put(&d, "f.flow", "name = \"f\"\n[[step]]\nname = \"mark\"\nrun = \"echo ran > mark.txt\"\n");
    let mark = d.join("mark.txt");
    let go = |more: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(["flow", f.as_str()]).args(more).current_dir(&d).env("HOME", &me).env("XDG_CONFIG_HOME", me.join(".config")).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (code, err) = go(&[]);
    assert!(code == 2 && err.contains("nothing was run") && !mark.exists(), "{code} {err}");
    assert_eq!(go(&["--trust"]).0, 0);
    assert!(mark.exists());
    std::fs::remove_file(&mark).unwrap();
    assert_eq!(go(&[]).0, 2, "--trust is for one run");
    // A yes to this pipeline is for its text, and not for another one that lands beside it.
    let answers = quarter_engine::git::Answers::at(&me.join(if cfg!(target_os = "macos") { "Library/Application Support/Quarter/trusted-projects.json" } else { ".config/Quarter/trusted-projects.json" }));
    let text = std::fs::read_to_string(&f).unwrap();
    assert_eq!(answers.trust_file(Path::new(&f), text.as_bytes()), Ok(true));
    assert!(go(&[]).0 == 0 && mark.exists(), "the yes to the file");
    std::fs::remove_file(&mark).unwrap();
    std::fs::write(&f, format!("{text}\n# changed\n")).unwrap();
    assert!(go(&[]).0 == 2 && !mark.exists(), "it changed");
    std::fs::write(&f, &text).unwrap();
    assert!(go(&[]).0 == 0 && mark.exists());
    std::fs::remove_file(&mark).unwrap();
    let late = put(&d, "late.flow", &text);
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(["flow", late.as_str()]).current_dir(&d).env("HOME", &me).env("XDG_CONFIG_HOME", me.join(".config")).output().unwrap();
    assert!(o.status.code() == Some(2) && !mark.exists(), "a pipeline that came later ran on the old yes");
    // The kept yes to the folder, and then another project in the same place.
    let list = me.join(if cfg!(target_os = "macos") { "Library/Application Support/Quarter/trusted-projects.json" } else { ".config/Quarter/trusted-projects.json" });
    quarter_engine::git::Answers::at(&list).say(&d, true).unwrap();
    let (code, err) = go(&[]);
    assert!(code == 0 && mark.exists(), "{code} {err}");
    std::fs::remove_file(&mark).unwrap();
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=T", "-c", "user.email=t@e.com", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "theirs"]] {
        assert!(quarter_engine::git::works(&d).run(args).is_ok_and(|s| s.code == 0), "{args:?}");
    }
    assert_eq!(go(&[]).0, 2, "another project runs on the old yes");
    assert!(!mark.exists());
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(me);
}

/// Only questions, so nothing asked: a downloaded pipeline wrote over `.zshrc`, or over any file beside it.
#[test]
fn a_pipeline_writes_over_nothing_that_it_did_not_make() {
    let d = folder("flow-over");
    let bad = put(&d, "bad.flow", "name = \"f\"\n[[step]]\nname = \"a\"\nsql = 'select 1 as \"COMMAND\" where false'\nto = \"../../.zshrc\"\n");
    let (code, _, err) = entropy(&d, &["flow", &bad, "--trust"]);
    assert!(code == 2 && err.contains("in the folder of the pipeline"), "{code} {err}");
    let copy = put(&d, "copy.flow", "name = \"f\"\n[[step]]\nname = \"a\"\ncheck = \"copy (select 1 as x) to 'planted.csv' stored as csv\"\n");
    let (code, out, _) = entropy(&d, &["flow", &copy, "--trust"]);
    assert!(code == 1 && !d.join("planted.csv").exists(), "{out}");
    let f = put(&d, "f.flow", "name = \"f\"\n[[step]]\nname = \"a\"\nsql = \"select 1 as x\"\nto = \"mine.csv\"\n");
    let mine = put(&d, "mine.csv", "mine\n");
    let (code, _, err) = entropy(&d, &["flow", &f]);
    assert!(code == 2 && err.contains("nothing was run") && err.contains("mine.csv"), "{code} {err}");
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mine\n");
    // With a yes it is written, and from then on it is the pipeline's own.
    assert_eq!(entropy(&d, &["flow", &f, "--trust"]).0, 0);
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "x\n1\n");
    let (code, out, err) = entropy(&d, &["flow", &f]);
    assert_eq!(code, 0, "{out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn capability_and_yield_from_the_command_line() {
    let d = folder("capability");
    // Single readings 1, 3, 2, 4, 3 against 0 and 6: Cp = 6 / (6 · 1.5 / 1.128) = 0.752. Five values are too few to judge.
    let t = put(&d, "p.csv", "x\n1\n3\n2\n4\n3\n");
    let (code, out, err) = entropy(&d, &["capability", &t, "x", "--least", "0", "--most", "6"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("Cp") && out.contains("0.752") && out.contains("moving range") && out.contains("Not checked: 5 values"), "{out}");
    // 30 values, 9 10 11 ten times: Cpk 1.7216 with limits 4 and 16 (pass), 0.8608 with 7 and 13 (fail).
    let nines = format!("x\n{}", (0..30).map(|i| format!("{}\n", 9 + i % 3)).collect::<String>());
    let n = put(&d, "n.csv", &nines);
    let (code, out, err) = entropy(&d, &["capability", &n, "x", "--least", "4", "--most", "16"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("PASS. The smaller of Cpk and Ppk is 1.72, 0.39 above the 1.33"), "{out}");
    let (code, out, _) = entropy(&d, &["capability", &n, "x", "--least", "7", "--most", "13"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL. The smaller of Cpk and Ppk is 0.86, 0.47 below"), "{out}");
    // A looser requirement turns the same numbers into a pass.
    let (code, _, _) = entropy(&d, &["capability", &n, "x", "--least", "7", "--most", "13", "--required", "0.8"]);
    assert_eq!(code, 0);
    // Limits from checks.toml when none are given.
    put(&d, "checks.toml", "[[table]]\nfiles = \"n.csv\"\n[table.column.x]\nleast = -100\nmost = 100\n");
    let (code, out, _) = entropy(&d, &["capability", &n, "x"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Limits from") && out.contains("checks.toml"), "{out}");
    // Yield: B failed and passed again, so it counts once.
    let y = put(&d, "y.csv", "serial,result,reason\nA,pass,\nB,fail,leak\nB,pass,\nC,maybe,\n");
    let (code, out, _) = entropy(&d, &["yield", &y, "--serial", "serial", "--result", "result", "--reason", "reason"]);
    assert_eq!(code, 5, "the row of C was not counted: {out}");
    assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2). Final yield 100.0 % (2)."), "{out}");
    assert!(out.contains("leak") && out.contains("not checked: Row 4"), "{out}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_control_chart_from_the_command_line() {
    let d = folder("control");
    // Single readings with one far outlier: row 10 is beyond 3 sigma (by hand in control.rs: upper limit 23.438), and rows 8 and 9 end eight in a row below the mean.
    let t = put(&d, "c.csv", "x,lot\n10,A\n12,A\n10,A\n12,A\n10,B\n12,B\n10,B\n12,B\n10,C\n30,C\n");
    let (code, out, _) = entropy(&d, &["control", &t, "x"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("3 points break a run rule. First: row 8, 8 in a row on one side of the centre line"), "{out}");
    assert!(out.contains("break: row 10, beyond 3 sigma"), "{out}");
    assert!(out.contains("Western Electric rules checked") && out.contains("Not checked: Nelson's rules 3, 4, 7 and 8"), "{out}");
    let (code, out, _) = entropy(&d, &["control", &t, "x", "--json"]);
    assert_eq!(code, 1);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(j["breaks"][0]["row"], 8);
    assert_eq!(j["breaks"][0]["rules"][0], 4);
    // With subgroups: three lots, X-bar and range.
    let (code, out, _) = entropy(&d, &["control", &t, "x", "--by", "lot"]);
    assert!(out.contains("X-bar: upper limit") && out.contains("Range: upper limit"), "{out}");
    assert!(code == 0 || code == 1);
    // A quiet column breaks nothing.
    let q = put(&d, "q.csv", "x\n10\n11\n10\n11\n10\n11\n10\n11\n10\n");
    let (code, out, _) = entropy(&d, &["control", &q, "x"]);
    assert_eq!((code, out.lines().next()), (0, Some("No point breaks a run rule.")), "{out}");
    let _ = std::fs::remove_dir_all(d);
}

/// Normality from the command line: 1 to 30 pass (p 0.4049, worked by hand), 1 to 100 fail by a hair (p 0.0497), five values
/// and a gap are not judged. Exit codes 0, 1, 5.
#[test]
fn normality_says_pass_fail_or_not_checked_by_its_exit_code() {
    let d = folder("normality");
    let num = |r: std::ops::RangeInclusive<u32>| format!("x\n{}", r.map(|i| format!("{i}\n")).collect::<String>());
    let a = put(&d, "a.csv", &num(1..=30));
    let (code, out, err) = entropy(&d, &["normality", &a, "x"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("PASS. No sign that the values are not normal: p = 0.4 is 0.3549 above the 0.05"), "{out}");
    assert!(out.contains("Jarque-Bera") && out.contains("1.8080"), "{out}");
    let b = put(&d, "b.csv", &num(1..=100));
    let (code, out, _) = entropy(&d, &["normality", &b, "x"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL. The values are not normal: p = 0.0497 is 0.0003 below the 0.05"), "{out}");
    let few = put(&d, "few.csv", &num(1..=5));
    let (code, out, _) = entropy(&d, &["normality", &few, "x"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: 5 values"), "{out}");
    // One empty cell in 31 rows is counted and named, as in the capability. A word, or two empty cells in 32 rows, end the verdict.
    let gap = |cells: &str| put(&d, "gap.csv", &(1..=30).fold("x,y\n".to_string(), |s, i| format!("{s}{i},1\n{}", if i == 15 { cells } else { "" })));
    let (code, out, err) = entropy(&d, &["normality", &gap(",1\n"), "x"]);
    assert!(code == 0 && out.contains("PASS.") && out.contains("1 of 31 readings has no value (empty or n/a) and is not used."), "{code} {out}{err}");
    for cells in ["OVER,1\n", "NaN,1\n", ",1\n,1\n"] {
        let (code, out, _) = entropy(&d, &["normality", &gap(cells), "x"]);
        assert_eq!(code, 5, "a row that is not a number: {out}");
        assert!(out.contains("Not checked: "), "{out}");
    }
    let (code, _, err) = entropy(&d, &["normality", &a, "nope"]);
    assert_eq!(code, 2, "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// Mean on target from the command line. 1 to 30: interval 12.2128 to 18.7872 (worked from the tables of t). A target of 13
/// is inside (exit 0), 12 is 0.2128 outside (exit 1), none, or five values with 9 values missing, is not judged (exit 5).
/// The target also comes from checks.toml, and an explicit --target wins.
#[test]
fn mean_says_pass_fail_or_not_checked_by_its_exit_code() {
    let d = folder("mean");
    let num = |r: std::ops::RangeInclusive<u32>| format!("x\n{}", r.map(|i| format!("{i}\n")).collect::<String>());
    let a = put(&d, "a.csv", &num(1..=30));
    let (code, out, err) = entropy(&d, &["mean", &a, "x", "--target", "13"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("PASS. The mean 15.5 is not shown to be off target 13: the target is inside the 95 % interval 12.21275 to 18.78725, 0.7872467 from the nearer end"), "{out}");
    let (code, out, _) = entropy(&d, &["mean", &a, "x", "--target", "12"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL. The mean 15.5 is off target 12: the target is 0.2127533 outside the 95 % interval 12.21275 to 18.78725, p = 0.038"), "{out}");
    let (code, out, _) = entropy(&d, &["mean", &a, "x"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: there is no target") && out.contains("95 % interval 12.21275 to 18.78725"), "{out}");
    let few = put(&d, "few.csv", &num(1..=4));
    let (code, out, _) = entropy(&d, &["mean", &few, "x", "--target", "2.5"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: 4 values"), "{out}");
    let one = put(&d, "one.csv", &num(1..=1));
    let (code, out, _) = entropy(&d, &["mean", &one, "x", "--target", "1"]);
    assert_eq!(code, 5, "{out}");
    // One empty cell in 31 rows is counted and named, as in the capability. A word, or two empty cells in 32 rows, end the verdict.
    let gap = |cells: &str| put(&d, "gap.csv", &(1..=30).fold("x,y\n".to_string(), |s, i| format!("{s}{i},1\n{}", if i == 15 { cells } else { "" })));
    let (code, out, err) = entropy(&d, &["mean", &gap(",1\n"), "x", "--target", "15.5"]);
    assert!(code == 0 && out.contains("PASS.") && out.contains("1 of 31 readings has no value (empty or n/a) and is not used."), "{code} {out}{err}");
    for cells in ["OVER,1\n", "NaN,1\n", ",1\n,1\n"] {
        let (code, out, _) = entropy(&d, &["mean", &gap(cells), "x", "--target", "15.5"]);
        assert_eq!(code, 5, "a row that is not a number: {out}");
        assert!(out.contains("Not checked: "), "{out}");
    }
    // The target of checks.toml, and --target over it.
    put(&d, "checks.toml", "[[table]]\nfiles = \"a.csv\"\n[table.column.x]\ntarget = 12\n");
    let (code, out, _) = entropy(&d, &["mean", &a, "x"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Target from ") && out.contains("off target 12"), "{out}");
    let (code, out, _) = entropy(&d, &["mean", &a, "x", "--target", "15"]);
    assert_eq!(code, 0, "{out}");
    let (code, _, err) = entropy(&d, &["mean", &a, "nope", "--target", "1"]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = entropy(&d, &["mean", &a, "x", "--target", "soon"]);
    assert_eq!(code, 2, "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// Fit quality from the command line, on NIST StRD Norris (36 points, certified R² 0.999993745883712 and residual
/// 0.884796396144373): the limits of checks.toml pass it, a stricter R² fails it by 0.00000125412, six points or a bent
/// curve are not judged (exit 5), and a limit on the command line wins.
#[test]
fn fitcheck_says_pass_fail_or_not_checked_by_its_exit_code() {
    let d = folder("fitcheck");
    let ex = |n: &str| format!("{}/examples/fitcheck/{n}", env!("CARGO_MANIFEST_DIR"));
    let (code, out, err) = entropy(&d, &["fitcheck", &ex("ozone.csv"), "reference", "reading"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("Limits from ") && out.contains("R² 0.9999937 is within the limit (at least 0.9999), 9.37459e-5 to spare"), "{out}");
    assert!(out.contains("Residual standard deviation 0.8847964 is within the limit (at most 1), 0.1152036 to spare"), "{out}");
    let (code, out, _) = entropy(&d, &["fitcheck", &ex("ozone.csv"), "reference", "reading", "--r2", "0.999995"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL. R² 0.9999937 is 1.25412e-6 under the limit (at least 0.999995)"), "{out}");
    assert!(out.contains("PASS. Residual standard deviation"), "{out}");
    let (code, out, _) = entropy(&d, &["fitcheck", &ex("ozone-few.csv"), "reference", "reading"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: 6 points"), "{out}");
    let (code, out, _) = entropy(&d, &["fitcheck", &ex("ozone-bent.csv"), "reference", "reading"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked") && out.contains("one side"), "{out}");
    // No limit anywhere: the fit is shown and nothing is passed.
    let a = put(&d, "a.csv", &(0..12).fold("x,y\n".to_string(), |s, i| format!("{s}{i},{}\n", 2 * i + 1)));
    let (code, out, _) = entropy(&d, &["fitcheck", &a, "x", "y"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("Not checked: there is no limit"), "{out}");
    let (code, out, _) = entropy(&d, &["fitcheck", &a, "x", "y", "--r2", "0.99", "--residual", "0.1"]);
    assert_eq!(code, 0, "{out}");
    let (code, _, err) = entropy(&d, &["fitcheck", &a, "x", "y", "--model", "Nope", "--r2", "0.9"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("no model Nope"), "{err}");
    let (code, _, _) = entropy(&d, &["fitcheck", &a, "x", "nope", "--r2", "0.9"]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_dir_all(d);
}
