//! Row 104: judge a table against its limits, in `entropy check`: pass (0), fail (1), not checked (5), refused (2).
//! A table that was not read whole is never a pass. Limits are in checks.toml beside the table.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const CHECKS: &str = "[[table]]\nfiles = \"*.csv\"\n[table.column.amps]\nleast = 0\nmost = 40\n";

/// The files that ship in examples/capability, with their limits in checks.toml there: shaft.csv holds 40 values between
/// 9.9702 and 10.0298 against 9.90 to 10.10; shaft-tight.csv is the same 40 against 9.98 to 10.02, where by hand (Python on
/// the file) 6 values are under 9.98, the first in row 3 (9.977), and 6 over 10.02, the first in row 2 (10.0208).
#[test]
fn the_example_that_ships_passes_and_the_tight_one_fails_with_the_rows() {
    let d = folder("104-example");
    let (code, out, _) = entropy(&d, &["check", &example("capability/shaft.csv")]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("All 3 checks passed"), "{out}");
    let (code, out, _) = entropy(&d, &["check", &example("capability/shaft-tight.csv")]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("diameter ≥ 9.98. 6 rows failed. The first is row 3, with 9.977."), "{out}");
    assert!(out.contains("diameter ≤ 10.02. 6 rows failed. The first is row 2, with 10.0208."), "{out}");
}

/// A value exactly at its limit passes, one the least bit beyond fails, and the row is named.
#[test]
fn a_value_exactly_at_its_limit_passes_and_just_beyond_fails() {
    let d = folder("104-limit");
    put(&d, "checks.toml", CHECKS);
    let at = put(&d, "at.csv", "t,amps\n1,0\n2,40\n3,20\n");
    let (code, out, _) = entropy(&d, &["check", &at]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("All 3 checks passed"), "{out}");
    let over = put(&d, "over.csv", "t,amps\n1,0\n2,40\n3,40.0001\n");
    let (code, out, _) = entropy(&d, &["check", &over]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("amps ≤ 40. Row 3 has 40.0001."), "{out}");
    let under = put(&d, "under.csv", "t,amps\n1,-0.0001\n2,40\n3,20\n");
    let (code, out, _) = entropy(&d, &["check", &under]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("amps ≥ 0. Row 1 has -0.0001."), "{out}");
}

/// Everything that means "this table was not read whole" is Not checked: exit 5, the line or row named, never "All passed".
#[test]
fn a_table_that_was_not_read_whole_is_not_checked() {
    let d = folder("104-gaps");
    put(&d, "checks.toml", CHECKS);
    // Twelve numbers and one cell that is not: a column with that many is still a column of numbers.
    let twelve = |odd: &str| format!("t,amps\n{}12,{odd}\n", (0..12).map(|i| format!("{i},{}\n", 10 + i)).collect::<String>());
    let cases = [
        // A line with a cell too few: line 3 of the file.
        ("short.csv", &"t,amps\n1,10\n2\n3,12\n".to_string(), "line 3"),
        // The file ends inside its last number: 12 may have been 12.5.
        ("cut.csv", &"t,amps\n1,10\n2,12".to_string(), "row 2"),
        // A blank cell is held against no limit.
        ("blank.csv", &"t,amps\n1,10\n2,\n3,12\n".to_string(), "1 cell of amps is empty"),
        // NaN is no value.
        ("nan.csv", &twelve("NaN"), "amps"),
        // A cell that is no number.
        ("ovld.csv", &twelve("OVLD"), "1 cell of amps is not a number"),
    ];
    for (name, text, says) in cases {
        let f = put(&d, name, text);
        let (code, out, err) = entropy(&d, &["check", &f]);
        assert_eq!(code, 5, "{name}: {out}{err}");
        assert!(!out.contains("All "), "{name}: {out}");
        assert!(out.contains("Not everything was checked") && out.lines().any(|l| l.trim_start().starts_with("not checked") && l.contains(says)), "{name}: {out}");
    }
}

/// A failure is never hidden by a gap, and a gap is never hidden by a failure: both are said, the code is 1.
#[test]
fn a_failure_and_a_gap_are_both_said() {
    let d = folder("104-both");
    put(&d, "checks.toml", CHECKS);
    let f = put(&d, "both.csv", "t,amps\n1,10\n2,55\n3\n");
    let (code, out, _) = entropy(&d, &["check", &f]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Row 2 has 55.") && out.contains("every line of the file was read"), "{out}");
}

/// What cannot be read at all is refused with exit 2 and no verdict: an empty file, a header with no rows, a file that is no text.
#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let d = folder("104-refused");
    put(&d, "checks.toml", CHECKS);
    std::fs::write(d.join("binary.csv"), [0u8, 159, 146, 150, 0, 1, 2, 3]).unwrap();
    for name in ["empty.csv", "header.csv", "binary.csv"] {
        if name != "binary.csv" {
            put(&d, name, if name == "empty.csv" { "" } else { "t,amps\n" });
        }
        let f = d.join(name).to_string_lossy().into_owned();
        let (code, out, err) = entropy(&d, &["check", &f]);
        assert_eq!(code, 2, "{name}: {out}{err}");
        assert!(!out.contains("passed") && err.contains("entropy:"), "{name}: {out}{err}");
    }
}
