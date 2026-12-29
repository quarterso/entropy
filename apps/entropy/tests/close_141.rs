//! Row 141: did this table change, and where: two versions, in `entropy lists OLD NEW`. The change is named with its key,
//! column, old and new value and the row of each file. A version that may not be whole (a cut last number, a line with
//! cells missing) is Not checked, never "no difference". Exit codes: 0 same, 1 differs, 5 same as far as it was read, 2 refused.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const OLD: &str = "id,name,qty\n1,bolt,10\n2,nut,20\n3,washer,30\n4,pin,40\n";
/// Planted by hand: row 3 (id 2) qty 20 became 25, id 3 (row 4 of the old file) is gone, id 5 (row 5) is new.
const NEW: &str = "id,name,qty\n1,bolt,10\n2,nut,25\n4,pin,40\n5,clip,50\n";

#[test]
fn what_changed_and_where_is_named() {
    let d = folder("141-where");
    let (old, new) = (put(&d, "old.csv", OLD), put(&d, "new.csv", NEW));
    let (code, out, err) = entropy(&d, &["lists", &old, &new, "--key", "id"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("\"20\" changed to \"25\"") && out.contains("qty"), "{out}");
    assert!(out.lines().any(|l| l.contains("[removed]") && l.contains("washer")), "{out}");
    assert!(out.lines().any(|l| l.contains("[added]") && l.contains("clip")), "{out}");
    let (code, out, _) = entropy(&d, &["lists", &old, &new, "--key", "id", "--json"]);
    assert_eq!(code, 1, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let s = &v["sheets"][0];
    let c = &s["changed"];
    assert_eq!(c.as_array().unwrap().len(), 1, "{out}");
    assert_eq!((c[0]["column"].as_str(), c[0]["old"].as_str(), c[0]["new"].as_str()), (Some("qty"), Some("20"), Some("25")), "{out}");
    assert_eq!((c[0]["old_row"].as_u64(), c[0]["new_row"].as_u64()), (Some(3), Some(3)), "{out}");
    assert_eq!((&s["removed"], &s["added"]), (&serde_json::json!([4]), &serde_json::json!([5])), "{out}");
}

#[test]
fn the_same_table_is_the_same() {
    let d = folder("141-same");
    let (old, again) = (put(&d, "old.csv", OLD), put(&d, "again.csv", OLD));
    let (code, out, err) = entropy(&d, &["lists", &old, &again, "--key", "id"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("[changed]") && !out.contains("[not checked]"), "{out}");
}

/// A new version that ends right after its last number may have lost digits: 40 may have been 400. When all else is the same
/// it is exit 5 and the row is named. When the number differs the change is still told, and so is the doubt.
#[test]
fn a_version_cut_in_its_last_number_is_not_checked() {
    let d = folder("141-cut");
    let old = put(&d, "old.csv", OLD);
    let cut = put(&d, "cut.csv", OLD.trim_end());
    let (code, out, _) = entropy(&d, &["lists", &old, &cut, "--key", "id"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("[not checked]") && out.contains("ends right after the number in row 5"), "{out}");
    let worse = put(&d, "worse.csv", OLD.trim_end().trim_end_matches('0'));
    let (code, out, _) = entropy(&d, &["lists", &old, &worse, "--key", "id"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("\"40\" changed to \"4\"") && out.contains("ends right after the number in row 5"), "{out}");
}

/// A line with a cell too few, in the middle of the table, in both versions: the lists agree, but neither was read whole.
#[test]
fn a_line_with_cells_missing_is_not_checked() {
    let d = folder("141-short");
    let text = "id,name,qty\n1,bolt,10\n2,nut\n3,washer,30\n";
    let (a, b) = (put(&d, "a.csv", text), put(&d, "b.csv", text));
    let (code, out, _) = entropy(&d, &["lists", &a, &b, "--key", "id"]);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("[not checked]") && out.contains("1 row between the first and the last row has fewer cells than the rest (3)") && out.contains("The first is row 3"), "{out}");
}

#[test]
fn a_key_that_repeats_is_not_compared_and_a_file_that_cannot_be_read_is_refused() {
    let d = folder("141-refused");
    let old = put(&d, "old.csv", OLD);
    let twice = put(&d, "twice.csv", "id,name,qty\n1,bolt,10\n2,nut,20\n2,nut,21\n3,washer,30\n4,pin,40\n");
    let (code, out, _) = entropy(&d, &["lists", &old, &twice, "--key", "id"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("duplicate key"), "{out}");
    let empty = put(&d, "empty.csv", "");
    let (code, out, err) = entropy(&d, &["lists", &old, &empty]);
    assert_eq!(code, 2, "{out}{err}");
    std::fs::write(d.join("bin.csv"), [0u8, 1, 2, 159, 146]).unwrap();
    let (code, out, err) = entropy(&d, &["lists", &old, &d.join("bin.csv").to_string_lossy()]);
    assert_eq!(code, 2, "{out}{err}");
}
