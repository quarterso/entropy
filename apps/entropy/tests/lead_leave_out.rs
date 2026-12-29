//! A row without a value: the study is Not checked until a person says that it is left out, and why. Then it goes on, and every
//! row that is left out is named with the reason.
#![cfg(feature = "sql")]

mod gaps_common;

use gaps_common::{entropy, field, folder, put};

/// 9, 10, 11 again and again in 40 rows, with an empty cell in row 8, n/a in row 20 and OVER in row 31.
fn gappy() -> String {
    let cell = |i: usize| match i {
        8 => String::new(),
        20 => "n/a".into(),
        31 => "OVER".into(),
        _ => (9 + i % 3).to_string(),
    };
    std::iter::once("id,x\n".to_string()).chain((1..=40).map(|i| format!("{i},{}\n", cell(i)))).collect()
}

const ROWS: &str = "rows 8, 20 (empty or n/a), row 31 (\"OVER\")";

#[test]
fn nothing_is_passed_until_the_reason_is_said() {
    let d = folder("lead-leave");
    let f = put(&d, "t.csv", &gappy());
    let ask = ["capability", f.as_str(), "x", "--least", "4", "--most", "16"];
    let (code, out, err) = entropy(&d, &ask);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("Not checked: 3 rows") && out.contains(ROWS) && !out.contains("PASS"), "{out}");
    let (code, out, err) = entropy(&d, &[&ask[..], &["--leave-out", "gauge not connected"]].concat());
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("PASS") && out.contains(ROWS) && out.contains("Reason: gauge not connected"), "{out}");
    assert_eq!(field(&out, "Values"), 37.);
    // No reason is no reason, also when it is typed.
    for why in ["", "-", "..."] {
        let (code, out, err) = entropy(&d, &[&ask[..], &["--leave-out", why]].concat());
        assert_eq!(code, 2, "{why:?}: {out}{err}");
        assert!(err.contains("why the rows are left out"), "{err}");
    }
    // Rows that are left out do not make a poor process good.
    let (code, out, _) = entropy(&d, &["capability", &f, "x", "--least", "8", "--most", "12", "--leave-out", "gauge not connected"]);
    assert_eq!(code, 1, "{out}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_control_chart_says_the_same() {
    let d = folder("lead-leave-control");
    let f = put(&d, "t.csv", &gappy());
    let (code, out, _) = entropy(&d, &["control", &f, "x"]);
    assert!(code == 5 && out.starts_with("Not checked: 3 of 40 rows") && out.contains(ROWS), "{code} {out}");
    let (code, out, _) = entropy(&d, &["control", &f, "x", "--leave-out", "gauge not connected"]);
    assert!(code == 0 && out.starts_with("No point breaks a run rule. 3 of 40 rows were left out") && out.contains(ROWS), "{code} {out}");
    let (code, out, _) = entropy(&d, &["control", &f, "x", "--leave-out", "gauge not connected", "--json"]);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!((code, j["rows_not_used"].as_u64(), j["rows_left_out_because"].as_str()), (0, Some(3), Some("gauge not connected")));
    let _ = std::fs::remove_dir_all(d);
}

/// A file with a line that was not read stays Not checked. A reason is for cells that a person can see, not for lines that
/// nobody read.
#[test]
fn a_reason_does_not_cover_a_line_that_was_not_read() {
    let d = folder("lead-leave-short");
    let f = put(&d, "t.csv", &format!("{}41\n42,10\n", gappy()));
    let (code, out, _) = entropy(&d, &["capability", &f, "x", "--least", "4", "--most", "16", "--leave-out", "gauge not connected"]);
    assert!(code == 5 && out.contains("line 42"), "{code} {out}");
    let _ = std::fs::remove_dir_all(d);
}
