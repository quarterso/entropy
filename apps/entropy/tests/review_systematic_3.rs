//! Round-three review: `runs` blanks a metric only when the last field is its value, and cut messages say how to fix it.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file(name: &str, text: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("entropy-rvsys3-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn runs(a: &str, b: &str, extra: &[&str]) -> (i32, String) {
    let (fa, fb) = (file("a.csv", a), file("b.csv", b));
    let mut args = vec!["runs", "--a", fa.to_str().unwrap(), "--b", fb.to_str().unwrap()];
    args.extend_from_slice(extra);
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(&args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

// The value is the last field and has a unit-less cut: 0.95 written as 0.9. Whole reference, cut new file, a limit of 0.95.
#[test]
fn a_cut_value_as_last_field_is_not_a_pass() {
    let a = "name,value\nloss,0.1\nacc,0.96\n";
    let b = "name,value\nloss,0.1\nacc,0.9";
    let (code, out) = runs(a, b, &["--abs-tol", "0.05"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("line end"), "{out}");
}

// A cut inside an exponent (1.5e-3 kept as 1.5e-) must not be read as whole and equal.
#[test]
fn a_cut_exponent_in_the_last_value_is_not_a_pass() {
    let a = "name,value\nloss,0.1\nlr,0.0015\n";
    let b = "name,value\nloss,0.1\nlr,1.5e-";
    let (code, out) = runs(a, b, &[]);
    assert_ne!(code, 0, "{out}");
}

// Value column in the middle, unit last: the value is whole. A cut unit must not blank it (the round-two promise).
#[test]
fn a_unit_last_does_not_blank_the_value_but_a_short_last_line_does() {
    let a = "name,value,unit\nloss,0.1,s\nacc,0.96,\n";
    let b = "name,value,unit\nloss,0.1,s\nacc,0.9";
    let (code, out) = runs(a, b, &[]);
    assert_ne!(code, 0, "last line is short and ends in the value: {out}");
}

// Value first, name last (the other column order): a cut name is a different metric. It must not pass as a clean same.
#[test]
fn a_cut_name_in_the_last_field_is_not_a_clean_same() {
    let a = "value,name\n0.1,loss\n0.96,acc_top5\n";
    let b = "value,name\n0.1,loss\n0.96,acc_top";
    let (code, out) = runs(a, b, &[]);
    assert_ne!(code, 0, "{out}");
}

// Only a trailing blank before the end (spaces) after the value: the file may still end in the value.
#[test]
fn a_cut_value_followed_by_spaces_is_not_a_pass() {
    let a = "name,value\nacc,0.96\n";
    let b = "name,value\nacc,0.9  ";
    let (code, out) = runs(a, b, &["--abs-tol", "0.05"]);
    assert_ne!(code, 0, "{out}");
}

#[test]
fn the_cut_message_of_hist_says_how_to_fix_it() {
    let f = file("h.csv", "id,x\n1,10.1\n2,9.9\n3,10.2\n4,9.8\n5,10.0");
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(["hist", f.to_str().unwrap(), "x"]).output().unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(out.contains("line end"), "{out}");
    assert!(out.contains("export it again"), "{out}");
}
