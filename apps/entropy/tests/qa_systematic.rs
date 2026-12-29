//! Systematic faults, found by reading all six apps for the mistakes that Voltage had. Each test is red while the fault is open.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file(name: &str, text: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("entropy-qasys-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn entropy(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn hist(text: &str, limit: &[&str]) -> (i32, String) {
    let f = file("d.csv", text);
    let mut a = vec!["hist", f.to_str().unwrap(), "x"];
    a.extend_from_slice(limit);
    entropy(&a)
}

// (b) A blank cell in a measured column is a measurement that is missing. The limit holds for the rest only.
#[test]
fn a_blank_cell_in_a_limited_column_is_not_checked() {
    let (code, out) = hist("id,x\n1,5\n2,\n3,5\n4,5\n", &["--usl", "10"]);
    assert_eq!(code, 5, "{out}");
}

// (b) A row that stopped after its first cell.
#[test]
fn a_short_row_in_a_limited_column_is_not_checked() {
    let (code, out) = hist("id,x\n1,5\n2,5\n3\n", &["--usl", "10"]);
    assert_ne!(code, 0, "{out}");
}

// (b) The file ends inside the last number: 12.5 was written, 12 was kept, and 12 is under the limit of 12.3.
#[test]
fn a_column_cut_inside_its_last_number_is_no_pass() {
    let (whole, _) = hist("id,x\n1,5\n2,5\n3,12.5\n", &["--usl", "12.3"]);
    assert_eq!(whole, 3);
    let (cut, out) = hist("id,x\n1,5\n2,5\n3,12", &["--usl", "12.3"]);
    assert_ne!(cut, 0, "{out}");
}

fn runs(a: &str, b: &str, extra: &[&str]) -> (i32, String) {
    let (fa, fb) = (file("a.csv", a), file("b.csv", b));
    let mut args = vec!["runs", "--a", fa.to_str().unwrap(), "--b", fb.to_str().unwrap()];
    args.extend_from_slice(extra);
    entropy(&args)
}

// (c) 50 % is 0.5. The suffix is cut off and the 50 stays, so a metric in percent and one as a fraction never meet.
#[test]
fn a_percent_and_the_same_fraction_are_the_same() {
    let (code, out) = runs("name,value\nacc,0.5\n", "name,value\nacc,50%\n", &[]);
    assert_eq!(code, 0, "{out}");
}

// (c) A limit of 100 % on a metric that is kept as a fraction: every value of 0..1 is under it.
#[test]
fn a_limit_in_percent_is_held_against_a_fraction() {
    let (code, out) = runs("name,value\nacc,0.5\n", "name,value,high\nacc,0.99,95%\n", &[]);
    assert_eq!(code, 3, "{out}");
}

// (c) 99% is 0.99 inside, and a bare limit of 95 stays 95: it passed. With one % sign of the two the scale is not known.
#[test]
fn a_percent_against_a_bare_limit_over_one_is_not_checked() {
    for (value, low, high) in [("99%", "", "95"), ("40", "95%", ""), ("99", "", "95%")] {
        let line = format!("name,value,low,high\nacc,{value},{low},{high}\n");
        let (code, out) = runs(&line, &line, &[]);
        assert_eq!(code, 5, "{value} {low} {high}: {out}");
        assert!(out.contains("not on one scale"), "{out}");
    }
    // The limit of side A counts where B gives none.
    let (code, out) = runs("name,value,high\nacc,90%,95\n", "name,value\nacc,99%\n", &["--abs-tol", "20"]);
    assert_eq!(code, 5, "{out}");
    // On one scale it is judged: both with %, both bare, a fraction and a %.
    for (value, high, want) in [("99%", "95%", 3), ("90%", "95%", 0), ("99", "95", 3), ("0.9", "95%", 0), ("99%", "0.95", 3)] {
        let line = format!("name,value,high\nacc,{value},{high}\n");
        let (code, out) = runs(&line, &line, &[]);
        assert_eq!(code, want, "{value} {high}: {out}");
    }
}

// (c) --rel-tol is a fraction. 5 is meant as 5 %, and with it a change of 200 % is the same.
#[test]
fn a_relative_tolerance_over_one_is_refused() {
    let (code, out) = runs("name,value\nloss,100\n", "name,value\nloss,300\n", &["--rel-tol", "5"]);
    assert_ne!(code, 0, "{out}");
}
