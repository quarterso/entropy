//! What changed between two versions of its files, as Entropy tells Kernel and Hub through `--explain`.

use std::path::Path;

use quarter_explain::{Sort, Told};

fn told(name: &str, a: &str, b: &str) -> Told {
    quarter_explain::told_by(entropy::explain::parts, Path::new(name), a.as_bytes(), b.as_bytes()).expect("the app knows this file")
}

#[allow(dead_code)]
fn has(t: &Told, sort: Sort, what: &str, before: &str, after: &str) -> bool {
    t.lines.iter().any(|l| l.sort == sort && l.what == what && l.before == before && l.after == after)
}

#[test]
fn entropy_tells_run_results() {
    let t = told("eval_results.json", r#"{"accuracy": 0.8, "loss": 0.5}"#, r#"{"accuracy": 0.88, "loss": 0.5, "f1": 0.7}"#);
    assert_eq!((t.by.as_str(), t.headline.as_str()), ("Entropy", "1 number moved, 1 number added"));
    assert!(has(&t, Sort::Changed, "accuracy", "0.8", "0.88 (+10.0%)"), "{:?}", t.lines);
    assert!(!t.not_checked.is_empty(), "one run a side may be noise, and that is said");
}

