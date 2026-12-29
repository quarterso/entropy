//! What was not read, and what is blank, is never a pass: every command that judges a column says Not checked and why.

use entropy::rules::{self, Rules};
use entropy::sheet::Sheet;
use std::path::PathBuf;
use std::process::Command;

fn file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-gaps-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("d.csv");
    std::fs::write(&p, text).unwrap();
    p
}

fn entropy(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn held(rules: &str, csv: &str) -> Vec<rules::Finding> {
    let r = Rules::read(&format!("[[table]]\nfiles = \"*\"\n{rules}")).unwrap();
    rules::check(&r.tables[0], &Sheet::read(csv.as_bytes()).unwrap())
}

/// 40 values around 10 with one hump and no skew, so nothing but the file itself can stop the judgement.
fn forty() -> Vec<f64> {
    (0..40).map(|i| { let p = (i as f64 + 0.5) / 40.; 10. + 0.1 * (p / (1. - p)).ln() }).collect()
}

/// The same values in another order: the 1st, the 21st, the 2nd, the 22nd and so on. The mean is 10, the average moving range over 1.128 is
/// 0.2291, and the outer values 9.5631 and 10.4369 are 1.91 of it from the mean, so the process is stable (python3).
fn steady() -> Vec<f64> {
    let v = forty();
    (0..40).map(|k| v[k / 2 + k % 2 * 20]).collect()
}

fn table(short_line: bool) -> String {
    of_x(&steady(), short_line)
}

fn of_x(x: &[f64], short_line: bool) -> String {
    let mut t = String::from("id,x,y\n");
    for (i, x) in x.iter().enumerate() {
        t += &format!("{},{x:.4},{:.4}\n", i + 1, 2. * i as f64 + 5. + 0.01 * (i % 3) as f64);
        if short_line && i == 20 {
            t += "99,55\n";
        }
    }
    t
}

#[test]
fn a_blank_cell_under_a_limit_is_not_checked() {
    for rule in ["most = 10", "least = 1", "rises = true", "gap = 100"] {
        let all = held(&format!("[table.column.x]\n{rule}\n"), "id,x\n1,5\n2,\n3,6\n");
        let sum = rules::sum(&all);
        assert!(!sum.starts_with("All") && sum.contains("not checked"), "{rule}: {sum}");
        let open: Vec<_> = all.iter().filter(|f| f.not_checked).collect();
        assert!(open.len() == 1 && open[0].rows == [1] && open[0].detail.starts_with("1 cell of x is empty"), "{rule}: {all:?}");
    }
    let all = held("[table.column.who]\none_of = [\"A\", \"B\"]\n", "x,who\n1,A\n2,\n3,B\n");
    assert!(all.iter().any(|f| f.not_checked && f.column.as_deref() == Some("who")), "{all:?}");
}

#[test]
fn a_file_that_says_how_much_may_be_empty_is_held_to_that() {
    let csv = "id,x\n1,5\n2,\n3,6\n";
    let sum = rules::sum(&held("[table.column.x]\nmost = 10\nempty = 100\n", csv));
    assert!(sum.starts_with("All"), "{sum}");
    let sum = rules::sum(&held("[table.column.x]\nmost = 10\nempty = 0\n", csv));
    assert!(sum.contains("failed") && !sum.contains("not checked"), "{sum}");
    // The advice it gives is enough for the file it is about.
    let all = held("[table.column.x]\nmost = 10\n", csv);
    let said = all.iter().find(|f| f.not_checked).unwrap().detail.clone();
    let advice = said.rsplit("empty = ").next().unwrap().trim_end_matches('.').to_string();
    let sum = rules::sum(&held(&format!("[table.column.x]\nmost = 10\nempty = {advice}\n"), csv));
    assert!(sum.starts_with("All"), "{advice}: {sum}");
}

/// A tester file of mostly words was refused with "no table with numbers was found", and the window judged it.
#[test]
fn a_table_of_mostly_words_is_judged_as_the_window_judges_it() {
    let rows: String = steady().iter().enumerate().map(|(i, x)| format!("SN{:03},ann,pass,{x:.4}\n", i + 1)).collect();
    let words = file("words", &format!("serial,operator,result,x (mm)\n{rows}"));
    let cut = file("words-cut", format!("serial,operator,result,x (mm)\n{rows}").trim_end());
    let same = file("words-not", &table(false));
    let runs: [&[&str]; 6] = [
        &["capability", "FILE", "x", "--least", "8", "--most", "12"],
        &["study", "FILE", "x", "--least", "8", "--most", "12"],
        &["normality", "FILE", "x"],
        &["mean", "FILE", "x", "--target", "10"],
        &["control", "FILE", "x"],
        &["hist", "FILE", "x"],
    ];
    for run in runs {
        let with = |p: &PathBuf| entropy(&run.iter().map(|a| if *a == "FILE" { p.to_str().unwrap() } else { a }).collect::<Vec<_>>());
        let ((code, out), (want, _)) = (with(&words), with(&same));
        assert!(code == want && code != 2 && !out.contains("no table with numbers"), "{run:?}: {code}, and {want} for the same values: {out}");
        // The last number may be cut, and the reader of lists does not see that by itself.
        let (code, out) = with(&cut);
        assert!(code == 5 && out.contains("Not checked") && out.contains("without a line end"), "{run:?}: {code} {out}");
    }
}

/// A cell that is no number is counted once, as no number, and not as a blank too.
#[test]
fn a_cell_that_is_no_number_is_not_called_empty() {
    let csv = format!("t,x\n{}20,OVLD\n", (0..12).map(|i| format!("{i},{}\n", 10 + i)).collect::<String>());
    let all = held("[table.column.x]\nmost = 40\n", &csv);
    let open: Vec<_> = all.iter().filter(|f| f.not_checked).collect();
    assert!(open.len() == 1 && open[0].detail.starts_with("1 cell of x is not a number"), "{all:?}");
}

#[test]
fn a_line_that_was_not_read_stops_every_judgement() {
    let whole = file("whole", &table(false));
    let short = file("short", &table(true));
    let runs: [&[&str]; 5] = [
        &["capability", "FILE", "x", "--least", "8", "--most", "12"],
        &["normality", "FILE", "x"],
        &["mean", "FILE", "x", "--target", "10"],
        &["fitcheck", "FILE", "id", "y", "--r2", "0.9"],
        &["control", "FILE", "y"],
    ];
    for run in runs {
        let with = |p: &PathBuf| entropy(&run.iter().map(|a| if *a == "FILE" { p.to_str().unwrap() } else { a }).collect::<Vec<_>>());
        let (c, out) = with(&whole);
        assert_ne!(c, 5, "the whole file is judged: {run:?} {out}");
        let (c, out) = with(&short);
        assert_eq!(c, 5, "{run:?}: {out}");
        assert!(out.contains("Not checked") && out.contains("line 23"), "{run:?}: {out}");
    }
    // The column x only rose until now, and the capability of it was a PASS. A process that only rises is not stable, so its capability is
    // Not checked, as in the study. For this test, which is about the line that was not read, x now stands in a stable order. Cpk is
    // 2 / (3 x 0.2291) = 2.91 and Ppk 3.75.
    let ask = |p: &PathBuf| entropy(&["capability", p.to_str().unwrap(), "x", "--least", "8", "--most", "12"]);
    let (c, out) = ask(&whole);
    assert!(c == 0 && out.contains("PASS. The smaller of Cpk and Ppk is 2.91"), "{c} {out}");
    // The rising values as they were: the average moving range is (10.4369 - 9.5631) / 39 = 0.022405, over 1.128 it is 0.019863, and row 1 is
    // 0.4369 / 0.019863 = 22 of it under the mean. Every line was read, so that is the only reason. With the short line the line is named.
    let (c, out) = ask(&file("rising", &of_x(&forty(), false)));
    assert!(c == 5 && out.contains("Not checked: the process is not stable: row 1, beyond 3 sigma") && !out.contains("line 23") && !out.contains("PASS."), "{c} {out}");
    let (c, out) = ask(&file("rising-short", &of_x(&forty(), true)));
    assert!(c == 5 && out.contains("Not checked") && out.contains("line 23"), "{c} {out}");
}

#[test]
fn yield_over_a_line_that_was_not_read_is_not_checked() {
    let body = "serial,value,result\nA,1,pass\nB,2,pass\nC,3,fail\n";
    let (c, out) = entropy(&["yield", file("yield-whole", body).to_str().unwrap(), "--serial", "serial", "--result", "result"]);
    assert_eq!(c, 0, "{out}");
    let (c, out) = entropy(&["yield", file("yield-short", &format!("{body}D,fail\n")).to_str().unwrap(), "--serial", "serial", "--result", "result"]);
    assert_eq!(c, 5, "{out}");
    // A tester file is read by another reader, which keeps the line and names what it lacks.
    assert!(out.contains("not checked: Row 4"), "{out}");
}

#[test]
fn a_table_with_more_rows_than_are_read_has_a_gap() {
    let s = Sheet { cut: true, ..Sheet::read(b"id,x\n1,12\n2,15\n").unwrap() };
    assert!(s.gap_words(&["x"]).is_some_and(|w| w.contains("only the first 2 rows")));
    let h = entropy::histogram::of_sheet(&s, &s.columns[1], None, Some(0.), Some(20.)).unwrap();
    assert!(h.gaps.iter().any(|g| g.contains("only the first 2 rows")), "{:?}", h.gaps);
    let whole = Sheet::read(b"id,x\n1,12\n2,15\n").unwrap();
    assert_eq!(whole.gap_words(&["x"]), None);
}
