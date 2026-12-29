//! Two answers that a person read wrongly: "The file gives no unit" over a file with a column of units, and "All 4 checks passed" over a list
//! of 200 boards in which three were there twice and three were missing. The tables are made up as those were.
#![cfg(feature = "sql")]

mod gaps_common;

use gaps_common::{entropy, folder, put};

/// 240 currents, 1 to 240 as numbers of the rows. The first `n` are in uA (901, 902 ...) and the others have the word `rest` for a unit.
fn currents(n: usize, rest: &str) -> String {
    "n,iq,unit\n".to_string() + &(1..=240).map(|i| if i <= n { format!("{i},{},uA\n", 900 + i) } else { format!("{i},3.{},{rest}\n", i % 10) }).collect::<String>()
}

/// 147 rows in uA, and 240 - 147 = 93 in mA. Three things are asked: numbers, the unit and the limit. The first holds, and the other two
/// cannot be said of a column in two units: 5, and no FAIL.
#[test]
fn a_column_of_units_answers_the_check_of_the_unit() {
    let d = folder("listed-units");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.iq]\nunit = \"uA\"\nmost = 2000\n");
    let check = |name: &str, text: &str| entropy(&d, &["check", &put(&d, name, text)]);
    let (code, o, e) = check("mixed.csv", &currents(147, "mA"));
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Not everything was checked: 1 of 3 checks passed, 2 not checked"), "{o}");
    assert!(o.contains("not checked   unit of iq is uA. The column unit gives uA in 147 rows and mA in 93 rows. Convert the rows to one unit first."), "{o}");
    assert!(o.contains("not checked   iq ≤ 2000. iq is not in one unit") && !o.contains("gives no unit") && !o.contains("  no   "), "{o}");
    // Every row in uA: 901 to 1140 are under 2000.
    let (code, o, e) = check("one.csv", &currents(240, ""));
    assert!(code == 0 && o.contains("All 3 checks passed"), "{code} {o}{e}");
    // Every row in mA is a FAIL that says so.
    let (code, o, e) = check("other.csv", &currents(0, "mA"));
    assert!(code == 1 && o.contains("no   unit of iq is uA. The column unit gives mA in 240 rows."), "{code} {o}{e}");
    // 10 rows without a unit.
    let (code, o, e) = check("blank.csv", &currents(230, ""));
    assert!(code == 5 && o.contains("unit of iq is uA. The column unit gives uA in 230 rows and no known unit in 10 rows."), "{code} {o}{e}");
    // No column of units, as before.
    let (code, o, e) = check("none.csv", "n,iq\n1,900\n2,910\n");
    assert!(code == 1 && o.contains("no   unit of iq is uA. The file gives no unit."), "{code} {o}{e}");
}

/// 0001 to 0200 without 0058, 0117 and 0164 are 197 boards. 0023, 0090 and 0150 are there once more, in rows 198 to 200, so there are 200
/// rows. 0023 is in row 23. Before 0090 one is missing: row 89. Before 0150 two are: row 148.
fn boards(again: bool) -> String {
    let all = (1..=200).filter(|n| ![58, 117, 164].contains(n)).chain([23, 90, 150].into_iter().filter(|_| again));
    "serial,volts\n".to_string() + &all.enumerate().map(|(i, n)| format!("{n:04},3.{}\n", 28 + i % 5)).collect::<String>()
}

const VOLTS: &str = "[table.column.volts]\nleast = 3.2\nmost = 3.4\nempty = 0\n";
const NOTE: &str = "serial has 197 different values in 200 rows. 3 values are in more than one row: 0023 (rows 23 and 198), 0090 (rows 89 and 199) and 0150 (rows 148 and 200). The numbers run from 0001 to 0200, and 3 of them are not in the column: 0058, 0117 and 0164. The checks do not ask about this, and the result stays the same. To check it, write unique = true under [table.column.serial] and rows = 200 under files in checks.toml.";

/// 3.28 to 3.32 are inside 3.2 to 3.4, so the four checks hold: numbers, the two limits, and no blank cell. The note changes nothing of it.
#[test]
fn a_list_with_serials_twice_and_missing_passes_with_a_note() {
    let d = folder("listed-boards");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n{VOLTS}"));
    let f = put(&d, "final.csv", &boards(true));
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert!(code == 0 && o.contains("All 4 checks passed"), "{code} {o}{e}");
    assert!(o.lines().any(|l| l == format!("  note   {NOTE}")), "{o}");
    let (code, o, _) = entropy(&d, &["check", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert!(code == 0 && v[0]["holds"] == true && v[0]["checks"].as_array().map(Vec::len) == Some(4) && v[0]["notes"] == serde_json::json!([NOTE]), "{o}");
    let to = d.join("final.html").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["report", &f, "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(std::fs::read_to_string(&to).unwrap().contains("3 of them are not in the column: 0058, 0117 and 0164."));
}

/// The two lines of the note make it a check. The three that are twice fail it, and without them the table has 197 rows, which is under 200.
#[test]
fn the_lines_of_the_note_make_it_a_check() {
    let d = folder("listed-check");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\nrows = 200\n{VOLTS}[table.column.serial]\nunique = true\n"));
    let (code, o, e) = entropy(&d, &["check", &put(&d, "final.csv", &boards(true))]);
    assert!(code == 1 && o.contains("no   serial has no duplicates. 3 rows failed. The first is row 198, with 0023.") && !o.contains("note"), "{code} {o}{e}");
    let (code, o, e) = entropy(&d, &["check", &put(&d, "once.csv", &boards(false))]);
    assert!(code == 1 && o.contains("no   at least 200 rows. The table has 197."), "{code} {o}{e}");
}
