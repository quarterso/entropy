//! A few empty cells: they are counted and named, and the verdict stays. A word, a mark such as NaN or a dash, or more than 1 empty cell in
//! 20, is Not checked. The capability, the study, the mean, the test of normality and the histogram follow this one rule.
//!
//! The data are the 105 part gaps of the SAS/QC example (see gaps_common). The empty cells and the limits 170 and 350 are made up for
//! these tests: the published limits 240 and 270 give a FAIL, and a file with empty cells is not published. The expected numbers were
//! worked out with python3 from the 103 gaps that are left without rows 57 and 100: mean 259.84466, pooled standard deviation with c4
//! 12.36350, overall 14.11699, Cpk 2.42231 and Ppk 2.12143 against 170 and 350, Cpk 0.27380 and Ppk 0.23979 against 240 and 270.
//! No mean and no range of a subgroup is beyond 3 sigma.
#![cfg(feature = "sql")]

mod gaps_common;

use gaps_common::{GAPS, entropy, field, folder, put};

/// The gaps with other texts in some rows, counted from 1: one value in each row.
fn long(cells: &[(usize, &str)]) -> String {
    std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().flatten().enumerate().map(|(i, v)| format!("{},{}\n", i / 5 + 1, cell(cells, i + 1, *v)))).collect()
}

/// The same with one sample in each row.
fn wide(cells: &[(usize, &str)]) -> String {
    std::iter::once("sample,g1,g2,g3,g4,g5\n".to_string()).chain(GAPS.iter().enumerate().map(|(i, g)| {
        let row: Vec<String> = g.iter().enumerate().map(|(k, v)| cell(cells, i * 5 + k + 1, *v)).collect();
        format!("{},{}\n", i + 1, row.join(","))
    })).collect()
}

fn cell(cells: &[(usize, &str)], at: usize, v: u32) -> String {
    cells.iter().find(|c| c.0 == at).map_or(v.to_string(), |c| c.1.to_string())
}

const TWO: [(usize, &str); 2] = [(57, ""), (100, "n/a")];
const COUNTED: &str = "2 of 105 readings have no value (empty or n/a) and are not used.";

/// Numbered samples, every 5 rows and one sample in each row: the same verdict and the same numbers, in both commands.
#[test]
fn two_empty_cells_in_105_do_not_end_the_verdict() {
    let d = folder("lead-empty");
    let (l, w) = (put(&d, "long.csv", &long(&TWO)), put(&d, "wide.csv", &wide(&TWO)));
    let ways: [&[&str]; 3] = [&[&l, "gap", "--by", "sample"], &[&l, "gap", "--size", "5"], &[&w, "--across", "g1,g2,g3,g4,g5"]];
    for way in ways {
        let rows = if way[0] == w { "row 12 (empty or n/a in g2), row 20 (empty or n/a in g5)" } else { "rows 57, 100 (empty or n/a)" };
        let (code, out, err) = entropy(&d, &[&["capability"][..], way, &["--least", "170", "--most", "350"]].concat());
        assert_eq!(code, 0, "{way:?}: {out}{err}");
        assert_eq!((field(&out, "Values"), field(&out, "Cpk"), field(&out, "Ppk")), (103., 2.422, 2.121), "{way:?}: {out}");
        assert!(out.contains(rows) && out.contains("2 of 105 readings have no value"), "{way:?}: {out}");
        let (code, out, err) = entropy(&d, &[&["study"][..], way, &["--least", "170", "--most", "350", "--to", "study.html"]].concat());
        assert_eq!(code, 0, "{way:?}: {out}{err}");
        let first = out.lines().next().unwrap_or_default();
        assert!(first.starts_with("PASS.") && first.ends_with(COUNTED), "{way:?}: {out}");
        let page = std::fs::read_to_string(d.join("study.html")).unwrap();
        assert!(page.contains("<div class=\"answer\">PASS.") && page.contains(COUNTED) && page.contains(rows) && page.contains("<h2>Rows left out</h2>"), "{page}");
        assert!(page.contains("<td>2.422</td>") && page.contains("<td>2.121</td>"), "{page}");
        std::fs::remove_file(d.join("study.html")).unwrap();
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 28 of the 103 gaps are outside 240 and 270. The empty cells do not hide that.
#[test]
fn a_fail_stays_a_fail() {
    let d = folder("lead-empty-fail");
    let l = put(&d, "long.csv", &long(&TWO));
    let (code, out, err) = entropy(&d, &["study", &l, "gap", "--by", "sample", "--least", "240", "--most", "270"]);
    let first = out.lines().next().unwrap_or_default();
    assert!(code == 1 && first.starts_with("FAIL") && first.ends_with(COUNTED), "{code} {out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// 5 of 105 is 1 in 21 and passes with Ppk 2.09199 (python3). 6 of 105 is more than 1 in 20. One word may be a reading that was out
/// of range, also beside a single empty cell. A person can still say why the rows are left out.
#[test]
fn a_word_or_too_many_empty_cells_are_not_checked() {
    let d = folder("lead-empty-not");
    let study = |cells: &[(usize, &str)], more: &[&str]| {
        let l = put(&d, "long.csv", &long(cells));
        entropy(&d, &[&["study", l.as_str(), "gap", "--by", "sample", "--least", "170", "--most", "350"][..], more].concat())
    };
    let five = [(3, ""), (20, ""), (57, "N/A"), (80, ""), (100, "n/a")];
    let (code, out, err) = study(&five, &[]);
    assert!(code == 0 && out.lines().next().unwrap().ends_with("5 of 105 readings have no value (empty or n/a) and are not used."), "{code} {out}{err}");
    let six = [&five[..], &[(41, "")]].concat();
    let (code, out, err) = study(&six, &[]);
    assert!(code == 5 && out.starts_with("Not checked: 6 rows"), "{code} {out}{err}");
    for cells in [&[(57, "OVER")][..], &[(57, ""), (100, "OVER")]] {
        let (code, out, err) = study(cells, &[]);
        assert!(code == 5 && out.starts_with("Not checked") && out.contains("\"OVER\""), "{code} {out}{err}");
    }
    let (code, out, err) = study(&six, &["--leave-out", "gauge not connected"]);
    assert!(code == 0 && out.lines().next().unwrap().ends_with("6 of 105 readings were left out by the person who made this study."), "{code} {out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// 40 readings 9, 10, 11 again and again, with rows 8 and 20 empty: 1 in 20. No run rule is broken. With a third one it is Not checked,
/// and limits to judge other files with are not saved over an empty row without a reason.
#[test]
fn a_control_chart_counts_them_too() {
    let d = folder("lead-empty-control");
    let text = |empty: &[usize]| std::iter::once("id,x\n".to_string()).chain((1..=40).map(|i| if empty.contains(&i) { format!("{i},\n") } else { format!("{i},{}\n", 9 + i % 3) })).collect::<String>();
    let f = put(&d, "two.csv", &text(&[8, 20]));
    let (code, out, err) = entropy(&d, &["control", &f, "x"]);
    assert!(code == 0 && out.starts_with("No point breaks a run rule. 2 of 40 rows have no value and are not on the chart.") && out.contains("rows 8, 20 (empty or n/a)"), "{code} {out}{err}");
    let (code, out, err) = entropy(&d, &["control", &f, "x", "--save-limits", "limits.json"]);
    assert!(code == 5 && out.contains("The limits were not saved: 2 of 40 rows have no value") && !d.join("limits.json").exists(), "{code} {out}{err}");
    let f = put(&d, "three.csv", &text(&[8, 20, 32]));
    let (code, out, err) = entropy(&d, &["control", &f, "x"]);
    assert!(code == 5 && out.starts_with("Not checked: 3 of 40 rows"), "{code} {out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// 40 readings 9, 10, 11 again and again, with another text in row 8.
fn forty(cell: &str) -> String {
    std::iter::once("id,x\n".to_string()).chain((1..=40).map(|i| if i == 8 { format!("8,{cell}\n") } else { format!("{i},{}\n", 9 + i % 3) })).collect()
}

/// The four answers about one column, with these words after them.
fn answers(d: &std::path::Path, file: &str, column: &str, limits: [&str; 3], more: &[&str]) -> Vec<(String, i32, String)> {
    let [least, most, target] = limits;
    let ways: [&[&str]; 4] = [&["capability", file, column, "--least", least, "--most", most], &["mean", file, column, "--target", target], &["normality", file, column], &["hist", file, column, "--lsl", least, "--usl", most]];
    ways.iter().map(|w| {
        let (code, out, err) = entropy(d, &[*w, more].concat());
        (w[0].to_string(), code, out + &err)
    }).collect()
}

/// Only an empty cell and n/a pass without a reason. NaN, a dash, null and the like may be a reading that went wrong: each command says
/// Not checked, names the cell as it stands, and goes on once a person gives the reason.
#[test]
fn only_an_empty_cell_and_n_a_pass_without_a_reason() {
    let d = folder("lead-empty-marks");
    let limits = ["4", "16", "10"];
    for cell in ["", "n/a", "N/A", "N/a", "#N/A"] {
        let f = put(&d, "f.csv", &forty(cell));
        for (what, code, out) in answers(&d, &f, "x", limits, &[]) {
            assert!(code == 0 && out.contains("row 8 (empty or n/a)") && out.contains("1 of 40 readings has no value"), "{what} {cell:?}: {code} {out}");
        }
    }
    for cell in ["NaN", "nan", "-", "--", "null", "NULL", "None", "NA"] {
        let f = put(&d, "f.csv", &forty(cell));
        for (what, code, out) in answers(&d, &f, "x", limits, &[]) {
            assert!(code == 5 && out.contains("Not checked") && !out.contains("PASS.") && out.contains(&format!("row 8 (\"{cell}\")")), "{what} {cell:?}: {code} {out}");
        }
        for (what, code, out) in answers(&d, &f, "x", limits, &["--leave-out", "gauge not connected"]) {
            assert!(code == 0 && out.contains("gauge not connected"), "{what} {cell:?}: {code} {out}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The same in a Parquet file, where NaN is a number to the engine and an empty cell is none. With both in one column it is not known
/// which row has which, so neither of them passes.
#[test]
fn nan_in_a_parquet_file_is_no_empty_cell() {
    let d = folder("lead-empty-parquet");
    let rows: String = (1..=40).map(|i| format!("{i},{}.5\n", 9 + i % 3)).collect();
    let l = quarter_query::Lake::new().unwrap();
    l.add(std::path::Path::new(&put(&d, "t.csv", &format!("id,x\n{rows}")))).unwrap();
    let made = |name: &str, x: &str| {
        let to = d.join(name);
        l.write(&format!("select id, {x} as x from t order by id"), &to).unwrap();
        to.to_string_lossy().into_owned()
    };
    let limits = ["4.5", "16.5", "10.5"];
    let empty = made("r_empty.parquet", "case when id = 8 then null else x end");
    for (what, code, out) in answers(&d, &empty, "x", limits, &[]) {
        assert!(code == 0 && out.contains("row 8 (empty or n/a)"), "{what}: {code} {out}");
    }
    let nan = made("r_nan.parquet", "case when id = 8 then cast('NaN' as double) else x end");
    for (what, code, out) in answers(&d, &nan, "x", limits, &[]) {
        assert!(code == 5 && out.contains("row 8 (\"NaN\")"), "{what}: {code} {out}");
    }
    let both = made("r_both.parquet", "case when id = 8 then cast('NaN' as double) when id = 20 then null else x end");
    for (what, code, out) in answers(&d, &both, "x", limits, &[]) {
        assert!(code == 5 && out.contains("rows 8, 20 (empty or NaN)"), "{what}: {code} {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A good study of 125 rows, 25 samples of 5: the 105 gaps and then the first 20 again. With one or two empty cells every answer about
/// the column is PASS and counts them. By python3, without row 8: Cpk 2.44099, Ppk 2.13475, mean 259.51613, p of Jarque-Bera 0.72080.
/// Without rows 8 and 60: 2.43840, 2.13833, 259.63415 and 0.75857. No mean and no range of a sample is beyond 3 sigma.
#[test]
fn a_good_study_of_125_rows_passes_with_one_or_two_empty_cells() {
    let d = folder("lead-empty-good");
    for (empty, said, cpk, ppk) in [(&[8][..], "1 of 125 readings has no value (empty or n/a) and is not used.", 2.441, 2.135), (&[8, 60][..], "2 of 125 readings have no value (empty or n/a) and are not used.", 2.438, 2.138)] {
        let rows: String = GAPS.iter().flatten().cycle().take(125).enumerate().map(|(i, v)| format!("{},{}\n", i / 5 + 1, if empty.contains(&(i + 1)) { String::new() } else { v.to_string() })).collect();
        let f = put(&d, "good.csv", &format!("sample,gap\n{rows}"));
        for (what, code, out) in answers(&d, &f, "gap", ["170", "350", "260"], &[]) {
            assert!(code == 0 && out.contains("PASS.") && out.contains(said.split(" (").next().unwrap()), "{what}: {code} {out}");
        }
        let (code, out, err) = entropy(&d, &["capability", &f, "gap", "--by", "sample", "--least", "170", "--most", "350"]);
        assert!(code == 0 && (field(&out, "Cpk"), field(&out, "Ppk")) == (cpk, ppk), "{code} {out}{err}");
        let (code, out, err) = entropy(&d, &["study", &f, "gap", "--by", "sample", "--least", "170", "--most", "350"]);
        let first = out.lines().next().unwrap_or_default();
        assert!(code == 0 && first.starts_with("PASS.") && first.ends_with(said), "{code} {out}{err}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 125 rows in lots of 5. The lot of row 8 is empty and its value was measured, so the value would be lost: Not checked, and the first line
/// says what to do. With the lot of row 8 and the value of row 20 empty it names both.
#[test]
fn a_value_without_a_subgroup_says_what_to_do() {
    let d = folder("lead-empty-lot");
    let text = |none: usize| {
        let rows: String = GAPS.iter().flatten().cycle().take(125).enumerate().map(|(i, v)| format!("{},{}\n", if i == 7 { String::new() } else { format!("L{}", i / 5 + 1) }, if i + 1 == none { String::new() } else { v.to_string() })).collect();
        format!("lot,x\n{rows}")
    };
    let f = put(&d, "lots.csv", &text(0));
    for what in ["study", "capability"] {
        let (code, out, err) = entropy(&d, &[what, &f, "x", "--by", "lot", "--least", "170", "--most", "350"]);
        assert!(code == 5 && out.contains("Not checked: 1 row has a value and no subgroup. Enter the subgroup in the file, or give a reason"), "{what}: {code} {out}{err}");
        assert!(out.contains("row 8 (in no subgroup)"), "{what}: {out}");
        let (code, out, err) = entropy(&d, &[what, &f, "x", "--by", "lot", "--least", "170", "--most", "350", "--leave-out", "label lost"]);
        assert!(code == 0 && out.contains("label lost"), "{what}: {code} {out}{err}");
    }
    let f = put(&d, "both.csv", &text(20));
    let (code, out, err) = entropy(&d, &["study", &f, "x", "--by", "lot", "--least", "170", "--most", "350"]);
    assert!(code == 5 && out.starts_with("Not checked: 2 rows are not used, and 1 of them has a value and no subgroup."), "{code} {out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// The page has rules for paper, and its parts are complete: each is there, and every one of them is closed again. How many sheets a
/// browser needs is not tested, so nothing says it.
#[test]
fn the_page_has_print_rules_and_every_part_is_closed() {
    let d = folder("lead-empty-paper");
    let l = put(&d, "long.csv", &long(&TWO));
    let (code, out, err) = entropy(&d, &["study", &l, "gap", "--by", "sample", "--least", "170", "--most", "350", "--target", "260", "--to", "study.html"]);
    assert_eq!(code, 0, "{out}{err}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    let style = page.split("</style>").next().unwrap();
    assert!(style.contains("@media print{") && style.contains("grid-template-columns:1fr 1fr") && style.contains(".numbers{display:flex"), "{style}");
    for part in ["<div class=\"all\">", "<div class=\"left\">", "<div class=\"numbers\">"] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert_eq!((page.matches("<div").count(), page.matches("<svg").count()), (page.matches("</div>").count(), 3), "{page}");
    // The rows without a value are named once, in their own part.
    assert_eq!(page.matches("rows 57, 100 (empty or n/a)").count(), 1, "{page}");
    let _ = std::fs::remove_dir_all(d);
}
