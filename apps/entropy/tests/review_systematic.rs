//! Review of the systematic fixes: the cut and short-row guards live in `hist` and `check` only. The other commands read the
//! same sheet and take a cut last number, or a row that stopped early, as whole. Each test is red while that is open.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn file(name: &str, text: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("entropy-rvsys-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn entropy(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

/// 29 values that look normal, mean 10, sd 0.07.
const BASE: [f64; 29] = [10.082, 10.045, 9.969, 10.0, 9.975, 9.938, 9.886, 10.062, 9.947, 9.988, 9.994, 10.012, 10.096, 10.071, 9.918, 10.148, 9.962, 10.053, 9.852, 9.904, 10.114, 10.038, 10.006, 10.031, 9.982, 9.929, 10.018, 10.025, 9.955];

fn column(last: &str, end: &str) -> String {
    let mut s = String::from("id,x\n");
    BASE.iter().enumerate().for_each(|(i, v)| s += &format!("{},{v}\n", i + 1));
    s + &format!("30,{last}{end}")
}

/// Whole file, then the same file cut inside its last number (no line end): the whole one must not pass, and the cut one must
/// not be better than "not checked".
fn whole_and_cut(cmd: &[&str], whole_last: &str, cut_last: &str, extra: &[&str]) -> ((i32, String), (i32, String)) {
    let run = |text: String| {
        let f = file("d.csv", &text);
        let mut a = vec![cmd[0], f.to_str().unwrap(), "x"];
        a.extend_from_slice(extra);
        entropy(&a)
    };
    (run(column(whole_last, "\n")), run(column(cut_last, "")))
}

#[test]
fn capability_on_a_column_cut_in_its_last_number_is_no_pass() {
    // 10.5 is over the most of 10.3; 10 is the same number with its end cut off.
    let (whole, cut) = whole_and_cut(&["capability"], "10.5", "10", &["--least", "9.7", "--most", "10.3"]);
    assert_ne!(whole.0, 0, "precondition, the whole file must not pass: {}", whole.1);
    assert_ne!(cut.0, 0, "a cut last number passed: {}", cut.1);
}

#[test]
fn normality_on_a_column_cut_in_its_last_number_is_no_pass() {
    let (whole, cut) = whole_and_cut(&["normality"], "100", "10", &[]);
    assert_ne!(whole.0, 0, "precondition: {}", whole.1);
    assert_ne!(cut.0, 0, "a cut last number passed: {}", cut.1);
}

#[test]
fn a_control_chart_on_a_column_cut_in_its_last_number_is_no_pass() {
    let (whole, cut) = whole_and_cut(&["control"], "100", "10", &[]);
    assert_eq!(whole.0, 1, "precondition: {}", whole.1);
    assert_ne!(cut.0, 0, "a cut last number passed: {}", cut.1);
}

#[test]
fn capability_with_a_short_row_left_out_is_no_pass() {
    // The row `30,10.5` stopped before its last cell and is dropped; its x is over the most of 10.3.
    let mut s = String::from("id,x,y\n");
    BASE.iter().enumerate().for_each(|(i, v)| s += &format!("{},{v},1\n", i + 1));
    s += "30,10.5\n";
    let f = file("d.csv", &s);
    let (code, out) = entropy(&["capability", f.to_str().unwrap(), "x", "--least", "9.7", "--most", "10.3"]);
    assert_ne!(code, 0, "{out}");
}

fn runs(a: &str, b: &str, extra: &[&str]) -> (i32, String) {
    let (fa, fb) = (file("a.csv", a), file("b.csv", b));
    let mut args = vec!["runs", "--a", fa.to_str().unwrap(), "--b", fb.to_str().unwrap()];
    args.extend_from_slice(extra);
    entropy(&args)
}

// A change of 10 points (50 % to 60 %) with --abs-tol 5 meant as 5 points: before the fix the values were 50 and 60 and the
// change was different. Now they are 0.5 and 0.6, 5 is a tolerance of 500 points, and the same run is "same", as --rel-tol 5 was.
#[test]
fn an_absolute_tolerance_that_is_a_hundred_times_the_metric_is_not_silently_the_same() {
    let (code, out) = runs("name,value\nacc,50%\n", "name,value\nacc,60%\n", &["--abs-tol", "5"]);
    assert_ne!(code, 0, "{out}");
}
