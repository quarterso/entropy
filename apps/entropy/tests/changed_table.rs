//! A table that Entropy changed (rows left out by `outliers`, values filled in by `missing`) is not what was measured. Every
//! rule of checks.toml that holds is Not checked on it (a rule that is broken stays FAIL), unless the checks say
//! `changed = "allowed"`; then it is judged and the result says what was changed. The other commands show the line, and the line
//! stays with a table that is made from it.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use std::path::Path;

fn readings() -> String {
    // 10 11 12 12 13 13 14 14 15 16 17 60: only 60 (row 12) is beyond the IQR fences (see tests/tidy.rs).
    let v = [10, 11, 12, 12, 13, 13, 14, 14, 15, 16, 17, 60];
    format!("id,reading\n{}\n", v.iter().enumerate().map(|(i, x)| format!("{},{x}", i + 1)).collect::<Vec<_>>().join("\n"))
}

fn checks(d: &Path, body: &str) {
    put(d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n{body}[table.column.reading]\nmost = 30\n"));
}

/// A folder with the readings, and the same without the outlier in clean.csv.
fn cleaned(name: &str, body: &str) -> (std::path::PathBuf, String, String) {
    let d = folder(name);
    let r = put(&d, "r.csv", &readings());
    let c = d.join("clean.csv").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["outliers", &r, "reading", "--to", &c]);
    assert_eq!(code, 0, "{o}{e}");
    checks(&d, body);
    (d, r, c)
}

#[test]
fn leaving_out_the_outlier_does_not_turn_a_fail_into_a_pass() {
    let (d, r, c) = cleaned("chk", "");
    // The measured table: 60 is over 30, it fails.
    let (code, o, _) = entropy(&d, &["check", &r]);
    assert_eq!(code, 1, "{o}");
    // The table without it: what holds is Not checked, with the words of capability, and it is not 0.
    let (code, o, _) = entropy(&d, &["check", &c]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("not checked") && o.contains("this table was changed by Entropy") && o.contains("so a limit is not judged on it"), "{o}");
    assert!(o.contains("row 12"), "the line says what was left out: {o}");
    let (code, o, _) = entropy(&d, &["capability", &c, "reading", "--most", "30", "--least", "5"]);
    assert_eq!(code, 5);
    assert!(o.contains("this table was changed by Entropy"), "{o}");
    // A rule that is broken stays broken: 10 and 11 are under 12.
    put(&d, "checks.toml", "[[table]]\nfiles = \"clean.csv\"\n[table.column.reading]\nleast = 12\nmost = 30\n");
    let (code, o, _) = entropy(&d, &["check", &c]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("no   ") && o.contains("not checked"), "one fails and one is not checked: {o}");
}

#[test]
fn a_person_can_say_the_cleaned_table_is_the_one_to_judge_and_it_still_shows_what_was_changed() {
    let (d, _, c) = cleaned("allowed", "changed = \"allowed\"\n");
    let (code, o, _) = entropy(&d, &["check", &c]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("the table was changed by Entropy") && o.contains("left out as outliers of reading") && o.contains("row 12"), "{o}");
    let (code, o, _) = entropy(&d, &["check", &c, "--json"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("the table was changed by Entropy") && o.contains("left out as outliers"), "{o}");
    // A word that is no choice is refused, and --learn never writes the choice.
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\nchanged = \"yes\"\n");
    assert_eq!(entropy(&d, &["check", &c]).0, 2);
    let e = folder("learn");
    let f = put(&e, "t.csv", &readings());
    let (code, _, _) = entropy(&e, &["check", "--learn", &f]);
    assert_eq!(code, 0);
    assert!(!std::fs::read_to_string(e.join("checks.toml")).unwrap().contains("changed"));
}

/// A person can say it for one run, with a reason that they type, and the result shows the reason. The 11 readings that are left are
/// 10 to 17, under the limit of 30.
#[test]
fn a_typed_reason_lets_check_judge_the_cleaned_table_and_the_result_shows_it() {
    let (d, r, c) = cleaned("typed", "");
    let (code, o, _) = entropy(&d, &["check", &c]);
    assert!(code == 5 && o.contains("--allow-changed \"REASON\""), "{code} {o}");
    let why = "row 12 was a wrong probe contact";
    let (code, o, e) = entropy(&d, &["check", &c, "--allow-changed", why]);
    assert_eq!(code, 0, "{o}{e}");
    for part in ["All 2 checks passed", "the table was changed by Entropy", "row 12", "--allow-changed was typed, with the reason: row 12 was a wrong probe contact"] {
        assert!(o.contains(part), "{part}: {o}");
    }
    let (code, o, _) = entropy(&d, &["check", &c, "--json", "--allow-changed", why]);
    assert!(code == 0 && o.contains(why) && serde_json::from_str::<serde_json::Value>(&o).is_ok(), "{o}");
    // It allows the change and nothing else: 60 in the measured table stays a FAIL, and the result says that nothing was allowed there.
    let (code, o, _) = entropy(&d, &["check", &r, "--allow-changed", why]);
    assert!(code == 1 && o.contains("this file has no note that Entropy changed it") && !o.contains("cannot hold"), "{code} {o}");
    put(&d, "checks.toml", "[[table]]\nfiles = \"clean.csv\"\n[table.column.reading]\nleast = 12\n");
    assert_eq!(entropy(&d, &["check", &c, "--allow-changed", why]).0, 1, "10 and 11 are under 12");
    // No reason, a dot for one, a file where the reason belongs (it would not be checked), and a word that is no option: refused,
    // and nothing is judged.
    for bad in [&["check", &c, "--allow-changed"][..], &["check", &c, "--allow-changed", "."], &["check", "--allow-changed", &r, &c], &["check", &c, "--allow-change", why], &["check", "--learn", &c, "--allow-changed", why]] {
        let (code, o, _) = entropy(&d, bad);
        assert!(code == 2 && o.is_empty(), "{bad:?}: {code} {o}");
    }
}

/// A workbook cannot hold the note. Row 12 is missing in this one, so the result may not say that Entropy did not change it.
#[test]
fn a_workbook_without_the_note_is_not_called_unchanged() {
    let (d, _, c) = cleaned("typed-xlsx", "");
    let x = d.join("out.xlsx").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["sql", "select * from clean", &c, "--to", &x]);
    assert!(code == 0 && o.contains("cannot hold that line"), "{code} {o}{e}");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.xlsx\"\n[table.column.reading]\nmost = 30\n");
    let (code, o, e) = entropy(&d, &["check", &x, "--allow-changed", "row 12 was a wrong probe contact"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(!o.contains("did not change") && o.contains("this file has no note that Entropy changed it. A .xlsx file cannot hold one"), "{o}");
}

#[test]
fn a_pipeline_stops_at_a_changed_table_unless_the_checks_allow_it() {
    let (d, _, _) = cleaned("flow", "");
    let f = put(&d, "p.flow", "name = \"p\"\n[[step]]\nname = \"h\"\nholds = \"clean.csv\"\n");
    let (code, o, _) = entropy(&d, &["flow", &f]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("failed") && o.contains("changed by Entropy"), "{o}");
    checks(&d, "changed = \"allowed\"\n");
    let (code, o, _) = entropy(&d, &["flow", &f]);
    assert_eq!(code, 0, "{o}");
}

#[test]
fn the_other_commands_show_the_line_and_the_limit_ones_are_not_checked() {
    let (d, r, c) = cleaned("others", "");
    let said = |o: &str| o.contains("clean.csv was changed or made by Entropy") && o.contains("left out as outliers");
    for cmd in [vec!["percentile", &c, "reading"], vec!["control", &c, "reading"], vec!["correlate", &c, "id", "reading"], vec!["hist", &c, "reading"], vec!["lists", &c, &r, "--key", "id"], vec!["sql", "select count(*) as n from clean", &c]] {
        let (code, o, e) = entropy(&d, &cmd);
        assert!(said(&o), "{cmd:?} ({code}): {o}{e}");
    }
    for cmd in [vec!["hist", &c, "reading", "--usl", "30"], vec!["mean", &c, "reading", "--target", "14"], vec!["normality", &c, "reading"]] {
        let (code, o, _) = entropy(&d, &cmd);
        assert_eq!(code, 5, "{cmd:?}: {o}");
        assert!(o.contains("this table was changed by Entropy"), "{cmd:?}: {o}");
    }
    // A yield of a table without its repeated rows says it too.
    let y = put(&d, "y.csv", "serial,result\n1,pass\n2,fail\n1,pass\n");
    let y2 = d.join("y2.csv").to_string_lossy().into_owned();
    assert_eq!(entropy(&d, &["dupes", &y, "--to", &y2]).0, 0);
    let (_, o, e) = entropy(&d, &["yield", &y2, "--serial", "serial", "--result", "result"]);
    assert!(o.contains("y2.csv was changed or made by Entropy") && o.contains("left out as repeats"), "{o}{e}");
}

#[test]
fn the_note_stays_with_a_table_that_is_written_again() {
    let (d, _, c) = cleaned("keep", "");
    let words = "# entropy changed this table:";
    // A question, a second tidy step and a pipeline step each write the table again, with the note on top.
    let q = d.join("q.csv").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["sql", "select * from clean where id > 2", &c, "--to", &q]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(std::fs::read_to_string(&q).unwrap().starts_with(words), "{}", std::fs::read_to_string(&q).unwrap());
    let (code, o, _) = entropy(&d, &["mean", &q, "reading", "--target", "14"]);
    assert_eq!(code, 5, "{o}");
    let r2 = d.join("r2.csv").to_string_lossy().into_owned();
    assert_eq!(entropy(&d, &["roll", &c, "reading", "--window", "3", "--to", &r2]).0, 0);
    let t = std::fs::read_to_string(&r2).unwrap();
    assert!(t.starts_with(words) && t.contains("# entropy made this table:"), "{t}");
    assert_eq!(entropy(&d, &["mean", &r2, "reading", "--target", "14"]).0, 5);
    let f = put(&d, "s.flow", "name = \"s\"\n[[step]]\nname = \"again\"\nsql = \"select * from clean\"\nfrom = [\"clean.csv\"]\nto = \"again.csv\"\n");
    let (code, o, _) = entropy(&d, &["flow", &f]);
    assert_eq!(code, 0, "{o}");
    assert!(std::fs::read_to_string(d.join("again.csv")).unwrap().starts_with(words));
    // Parquet cannot hold the line, and the answer says that it is lost there.
    let pq = d.join("q.parquet").to_string_lossy().into_owned();
    let (code, o, _) = entropy(&d, &["sql", "select * from clean", &c, "--to", &pq]);
    assert_eq!(code, 0, "{o}");
    assert!(o.contains("cannot hold that line"), "{o}");
}

#[test]
fn every_row_that_was_left_out_is_in_the_note() {
    let d = folder("rows");
    // 200 readings of 10 to 19 and 11 of 1000 in rows 3, 6, ... 33, and a run of 12 of them at the end.
    let mut rows = vec![];
    for i in 1..=200usize {
        rows.push(format!("{i},{}", if i % 3 == 0 && i <= 33 { 1000 } else { 10 + i % 10 }));
    }
    let f = put(&d, "m.csv", &format!("id,reading\n{}\n", rows.join("\n")));
    let to = d.join("m2.csv").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    let top = std::fs::read_to_string(&to).unwrap().lines().next().unwrap().to_string();
    assert!(top.contains("11 of 200 rows") && top.contains("rows 3/6/9/12/15/18/21/24/27/30/33"), "{top}");
    assert!(!top.contains("more"), "{top}");
    // A run of rows is written as a range.
    let mut rows = vec![];
    for i in 1..=200usize {
        rows.push(format!("{i},{}", if i > 188 { 1000 } else { 10 + i % 10 }));
    }
    let g = put(&d, "g.csv", &format!("id,reading\n{}\n", rows.join("\n")));
    let to = d.join("g2.csv").to_string_lossy().into_owned();
    assert_eq!(entropy(&d, &["outliers", &g, "reading", "--to", &to]).0, 0);
    assert!(std::fs::read_to_string(&to).unwrap().lines().next().unwrap().contains("rows 189-200"));
}

/// "#12" is a part number, and "#" a usual name for the first column. Neither is a remark, and neither goes missing.
#[test]
fn a_row_or_a_name_that_begins_with_a_hash_is_not_lost() {
    let d = folder("hash");
    let rows: Vec<String> = [10, 11, 12, 12, 13, 13, 14, 14, 15, 16, 17, 60].iter().enumerate().map(|(i, v)| format!("#{},{v}", i + 1)).collect();
    for (k, names) in ["part,reading", "#,reading", "#id,reading"].into_iter().enumerate() {
        let f = put(&d, &format!("p{k}.csv"), &format!("{names}\n{}\n", rows.join("\n")));
        let c = d.join(format!("c{k}.csv")).to_string_lossy().into_owned();
        let (code, o, e) = entropy(&d, &["outliers", &f, "reading", "--to", &c]);
        assert_eq!(code, 0, "{names}: {o}{e}");
        assert!(o.contains("12 rows") && o.contains("row 12"), "{names}: {o}");
        // Asked with SQL, and a table made from the answer asked again: 11 rows each time, the sum 147.
        let q = d.join(format!("q{k}.csv")).to_string_lossy().into_owned();
        for (from, to) in [(format!("c{k}"), Some(&q)), (format!("q{k}"), None)] {
            let file = d.join(format!("{from}.csv")).to_string_lossy().into_owned();
            let (code, o, e) = entropy(&d, &["sql", &format!("select count(*) as n, sum(reading) as s from {from}"), &file]);
            assert!(code == 0 && o.contains("11") && o.contains("147"), "{names} {from}: {o}{e}");
            if let Some(to) = to {
                let (code, o, e) = entropy(&d, &["sql", &format!("select * from {from}"), &file, "--to", to]);
                assert_eq!(code, 0, "{names}: {o}{e}");
            }
        }
    }
    // Every row is a repeat of another but for the names: a lost line of names would leave row 1 as the names.
    let f = put(&d, "twice.csv", "#,reading\n1,5\n1,5\n2,6\n");
    let (_, o, _) = entropy(&d, &["dupes", &f]);
    assert!(o.contains("2 of 3 rows"), "{o}");
    // A remark above the names is still one.
    let f = put(&d, "remark.csv", "# exported by the tester, bench 2\nid,reading\nA,5\nA,5\n");
    let (_, o, _) = entropy(&d, &["dupes", &f]);
    assert!(o.contains("2 of 2 rows"), "{o}");
    // Written by hand below a note, without quotes: refused, never skipped.
    let f = put(&d, "hand.csv", "# entropy changed this table: by hand.\npart,reading\n#1,5\nB,6\n");
    let (code, o, e) = entropy(&d, &["sql", "select count(*) from hand", &f]);
    assert!(code == 2 && format!("{o}{e}").contains("line 3 begins with #"), "{code}: {o}{e}");
}

/// The sample of the beta has checks.toml beside its files. A person who names the folder is told to name the files, and not that there are no checks.
#[test]
fn a_folder_is_told_to_name_its_files() {
    let d = folder("whole-folder");
    let r = put(&d, "r.csv", &readings());
    checks(&d, "");
    let whole = d.to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["check", &whole]);
    assert_eq!(code, 2, "{o}{e}");
    assert!(e.contains("is a folder. Name the files in it") && !e.contains("no checks.toml"), "{o}{e}");
    // The file in it is judged: 60 is over 30.
    assert_eq!(entropy(&d, &["check", &r]).0, 1);
}
