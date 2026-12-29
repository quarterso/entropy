//! Round-two review: the cut guard of `runs` and the % tolerance.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file(name: &str, text: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("entropy-rvsys2-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn entropy(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn runs(a: &str, b: &str, extra: &[&str]) -> (i32, String) {
    let (fa, fb) = (file("a.csv", a), file("b.csv", b));
    let mut args = vec!["runs", "--a", fa.to_str().unwrap(), "--b", fb.to_str().unwrap()];
    args.extend_from_slice(extra);
    entropy(&args)
}

// The last field is the unit, not the value: the value 0.31 was written whole and cannot be cut.
#[test]
fn runs_file_without_final_newline_is_not_called_cut_when_the_last_field_is_not_the_value() {
    let t = "name,value,unit\nacc,0.9,\nloss,0.31,s";
    let (code, out) = runs(t, t, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Not checked") && !out.contains("not checked"), "{out}");
}

// A file that is cut by the missing line end must tell the user what to do.
#[test]
fn the_cut_message_of_a_column_command_says_how_to_fix_it() {
    let f = file("d.csv", "id,x\n1,10.1\n2,9.9\n3,10.2\n4,9.8\n5,10.0");
    let (code, out) = entropy(&["mean", f.to_str().unwrap(), "x", "--target", "10"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("add a line end") || out.contains("export"), "no way out is named: {out}");
}

#[test]
fn the_cut_message_of_runs_says_how_to_fix_it() {
    let t = "name,value\nacc,0.9\nloss,0.31";
    let (_, out) = runs(t, t, &[]);
    assert!(out.contains("add a line end") || out.contains("export") || out.contains("end of line"), "no way out is named: {out}");
}

// Mixed: reference written as %, new run written as a fraction. 50 % to 0.52 is 2 points: same under --abs-tol 5.
#[test]
fn abs_tol_with_percent_in_one_run_and_a_fraction_in_the_other() {
    let (code, out) = runs("name,value\nacc,50%\n", "name,value\nacc,0.52\n", &["--abs-tol", "5"]);
    assert_eq!(code, 0, "{out}");
}

// Reverse order, 0.50 then 57 %: 7 points, moved.
#[test]
fn abs_tol_fraction_then_percent_moved_by_seven_points() {
    let (code, out) = runs("name,value\nacc,0.50\n", "name,value\nacc,57%\n", &["--abs-tol", "5"]);
    assert_ne!(code, 0, "{out}");
}

// Value written as a plain number with unit %, 50 to 52: --abs-tol 5 is 5 of those numbers: same.
#[test]
fn abs_tol_plain_number_with_unit_percent_is_in_points() {
    let (code, out) = runs("name,value,unit\nacc,50,%\n", "name,value,unit\nacc,52,%\n", &["--abs-tol", "5"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = runs("name,value,unit\nacc,50,%\n", "name,value,unit\nacc,57,%\n", &["--abs-tol", "5"]);
    assert_ne!(code, 0, "{out}");
}
