//! The gauge study from a long and from a wide table, as a page and as a workbook.
//!
//! The readings are the published example of 10 parts, 3 operators and 3 readings (90 in all). Its results are printed at
//! https://support.minitab.com/en-us/minitab/help-and-how-to/quality-and-process-improvement/measurement-system-analysis/how-to/gage-study/crossed-gage-r-r-study/before-you-start/example/
//! and were kept with the readings by an older branch of this program: contributions 7.76, 3.39, 4.37 and 92.24 %, study variation 27.86 %, and
//! 22.68 % of a tolerance of 8. A python3 program for this test gives 7.7622, 3.3937, 4.3685, 92.2378, 27.8607 and 22.6779.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;

/// [operator][part][trial]
const DATA: [[[f64; 3]; 10]; 3] = [
    [[0.29, 0.41, 0.64], [-0.56, -0.68, -0.58], [1.34, 1.17, 1.27], [0.47, 0.50, 0.64], [-0.80, -0.92, -0.84], [0.02, -0.11, -0.21], [0.59, 0.75, 0.66], [-0.31, -0.20, -0.17], [2.26, 1.99, 2.01], [-1.36, -1.25, -1.31]],
    [[0.08, 0.25, 0.07], [-0.47, -1.22, -0.68], [1.19, 0.94, 1.34], [0.01, 1.03, 0.20], [-0.56, -1.20, -1.28], [-0.20, 0.22, 0.06], [0.47, 0.55, 0.83], [-0.63, 0.08, -0.34], [1.80, 2.12, 2.19], [-1.68, -1.62, -1.50]],
    [[0.04, -0.11, -0.15], [-1.38, -1.13, -0.96], [0.88, 1.09, 0.67], [0.14, 0.20, 0.11], [-1.46, -1.07, -1.45], [-0.29, -0.67, -0.49], [0.02, 0.01, 0.21], [-0.46, -0.56, -0.49], [1.77, 1.45, 1.87], [-1.49, -1.77, -2.16]],
];

fn long() -> String {
    let mut s = "Part,Operator,Reading\n".to_string();
    for (o, name) in ["A", "B", "C"].iter().enumerate() {
        for p in 0..10 {
            DATA[o][p].iter().for_each(|x| s += &format!("{},{name},{x}\n", p + 1));
        }
    }
    s
}

fn wide(head: &str) -> String {
    let mut s = format!("{head}\n");
    for p in 0..10 {
        s += &format!("{}{}\n", p + 1, DATA.iter().flat_map(|o| o[p]).map(|x| format!(",{x}")).collect::<String>());
    }
    s
}

const NINE: &str = "Part,A1,A2,A3,B1,B2,B3,C1,C2,C3";

/// The text of the shares and the answer, which both layouts have to give alike.
fn tail(o: &str) -> String {
    o[o.find("  10 parts").unwrap_or_else(|| panic!("no study in:\n{o}"))..].to_string()
}

#[test]
fn a_wide_table_gives_the_published_numbers_and_those_of_the_long_one() {
    let d = folder("grr-wide");
    let l = put(&d, "long.csv", &long());
    let w = put(&d, "wide.csv", &wide(NINE));
    let (code, a, e) = entropy(&d, &["grr", &l, "--part", "Part", "--operator", "Operator", "--value", "Reading", "--tolerance", "8"]);
    assert_eq!(code, 5, "{a}{e}");
    let (code, b, e) = entropy(&d, &["grr", &w, "--part", "Part", "--tolerance", "8"]);
    assert_eq!(code, 5, "{b}{e}");
    assert_eq!(tail(&a), tail(&b));
    assert!(b.contains("Operator B: B1 is trial 1, B2 is trial 2, B3 is trial 3"), "{b}");
    assert!(b.contains("%GRR of the study variation   27.86 %") && b.contains("%GRR of the tolerance         22.68 %"), "{b}");
    // The one range beyond D4 times the average: 1.02 against 0.341667 x (1 + 3 x 0.888 / 1.693) = 0.879292 (python3).
    assert!(b.contains("part 4 by operator B (1.02)") && b.contains("0.879"), "{b}");
    // Other names for the same columns, and a table with a column that holds no readings.
    let w = put(&d, "names.csv", &wide("Part,Ann trial 1,Ann trial 2,Ann trial 3,Bo trial 1,Bo trial 2,Bo trial 3,Cy trial 1,Cy trial 2,Cy trial 3"));
    let (code, o, e) = entropy(&d, &["grr", &w, "--part", "Part"]);
    assert!(code == 5 && o.contains("27.86 %") && o.contains("Operator Ann: Ann trial 1 is trial 1"), "{o}{e}");
    let more: String = wide(NINE).lines().enumerate().map(|(i, l)| format!("{l},{}\n", if i == 0 { "Nominal".to_string() } else { i.to_string() })).collect();
    let w = put(&d, "more.csv", &more);
    let (code, o, _) = entropy(&d, &["grr", &w, "--part", "Part"]);
    assert!(code == 5 && o.contains("the name of the column Nominal does not say"), "{o}");
    let (code, o, _) = entropy(&d, &["grr", &w, "--part", "Part", "--readings", "A1,A2,A3,B1,B2,B3,C1,C2,C3"]);
    assert!(code == 5 && o.contains("27.86 %"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// The gauge has a standard deviation of 0.302372, so 6 of them are 10 % of a tolerance of 18.1423 and 30 % of one of 6.04743
/// (python3). 18.15 passes with 9.996 %, 18.13 does not with 10.007 %, and 6.04 fails with 30.037 %.
#[test]
fn the_page_and_the_workbook_say_what_the_command_says() {
    let d = folder("grr-page");
    let f = put(&d, "wide.csv", &wide(NINE));
    let ask = |tol: &str, to: &str| entropy(&d, &["grr", &f, "--part", "Part", "--tolerance", tol, "--judge", "tolerance", "--to", to]);
    let page = |name: &str| std::fs::read_to_string(d.join(name)).unwrap();
    let (code, o, e) = ask("18.15", "good.html");
    assert!(code == 0 && o.contains("PASS. 10.00 % of the tolerance is under 10 %"), "{o}{e}");
    let p = page("good.html");
    for want in ["class=\"v good\"", "PASS. 10.00 % of the tolerance", "Where the spread comes from", "7.76", "92.24", "27.86", "Ranges of the repeated readings", "part 4 by operator B (1.02)", "SHA-256", "wide.csv", "B1 is trial 1"] {
        assert!(p.contains(want), "no {want} on the page");
    }
    assert!(!p.contains("NaN") && p.matches("<svg").count() == 2);
    let (code, o, _) = ask("18.13", "open.html");
    assert!(code == 5 && o.contains("Not a PASS: 10.01 %"), "{o}");
    assert!(page("open.html").contains("class=\"v open\"") && !page("open.html").contains("class=\"v good\""));
    let (code, o, _) = ask("6.04", "bad.html");
    assert!(code == 1 && o.contains("FAIL. 30.04 %"), "{o}");
    assert!(page("bad.html").contains("class=\"v bad\""));
    let (code, o, e) = ask("6.04", "bad.xlsx");
    assert_eq!(code, 1, "{o}{e}");
    let bytes = std::fs::read(d.join("bad.xlsx")).unwrap();
    assert!(bytes.starts_with(b"PK"));
    // The workbook opens again, with a sheet of averages that has a column for each operator and none for a trial.
    let (code, o, e) = entropy(&d, &["grr", "bad.xlsx", "--sheet", "Averages", "--part", "Part"]);
    assert!(code == 5 && o.contains("does not say the operator"), "{o}{e}");
    // A file that is there is not written over, and another ending is refused.
    assert_eq!(ask("8", "bad.html").0, 2);
    assert_eq!(ask("8", "study.pdf").0, 2);
    // Fewer parts than asked for: the page is written, and it says Not checked.
    let (code, _, _) = entropy(&d, &["grr", &f, "--part", "Part", "--tolerance", "18.15", "--judge", "tolerance", "--parts-min", "12", "--to", "few.html"]);
    assert!(code == 5 && page("few.html").contains("--parts-min asks for 12") && page("few.html").contains("class=\"v open\""));
    let _ = std::fs::remove_dir_all(d);
}

/// The example that ships (made up, 10 parts, 3 operators, 3 readings). A python3 program gives 11.1292 % of the study variation and
/// 7.6184 % of a tolerance of 0.4.
#[test]
fn the_example_that_ships_gives_these_numbers() {
    let d = folder("grr-example");
    let f = example("gauge/wide.csv");
    let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part", "--tolerance", "0.4", "--judge", "tolerance", "--to", "study.html"]);
    assert!(code == 0 && o.contains("PASS. 7.62 % of the tolerance") && o.contains("%GRR of the study variation   11.13 %"), "{o}{e}");
    assert!(d.join("study.html").exists());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_wide_table_that_lies_is_not_checked() {
    let d = folder("grr-bad");
    let whole = wide(NINE);
    let ask = |text: String| {
        let f = put(&d, "w.csv", &text);
        entropy(&d, &["grr", &f, "--part", "Part", "--to", "never.html"])
    };
    for (text, want) in [
        // A reading that is gone, a word, and a part that stands twice.
        (whole.replace("\n3,1.34,", "\n3,,"), "blank or no number"),
        (whole.replace("\n3,1.34,", "\n2,1.34,"), "part 2 stands in row 2 and in row 3"),
        (whole.replace("\n3,1.34,", "\n,1.34,"), "has no part"),
        // Two columns of one trial, a trial that is gone, the trial before the operator, and two units.
        (whole.replace("B2,B3", "B2,B4"), "has the trials 1, 2, 3 and operator B has 1, 2, 4"),
        (whole.replace("A1,A2,A3", "Trial 1 Op 1,Trial 2 Op 1,Trial 3 Op 1"), "does not say the operator and then the trial"),
        (whole.replace("B1,B2", "B1 (in),B2 (in)"), "All readings need one unit"),
        // One operator, written two ways.
        (whole.replace("B1,B2,B3", "a1,a2,a3"), "differ only in capitals"),
    ] {
        let (code, o, e) = ask(text);
        assert!((code == 5 && o.contains(want)) || (want == "differ only in capitals" && code == 2), "{want}: {code} {o}{e}");
        assert!(!d.join("never.html").exists());
    }
    cut_everywhere(&d, "cut.csv", &whole, &["grr", "@", "--part", "Part"]);
    let _ = std::fs::remove_dir_all(d);
}

/// Five parts that are all alike, so this gauge tells none from another: 100 % of the study variation, and a FAIL. With a row Range of
/// 0.02 below them, read as a sixth part, the parts looked far apart and it was a PASS with 0.19 % (python3).
const ALIKE: &str = "Part,A1,A2,B1,B2\nP1,10.00,10.01,10.01,10.00\nP2,10.01,10.00,10.00,10.02\nP3,10.00,10.02,10.01,10.00\nP4,10.02,10.01,10.00,10.01\nP5,10.01,10.00,10.02,10.01\n";
/// The same readings with the parts 0.5 apart: 1.09 %, a good gauge.
const APART: &str = "Part,A1,A2,B1,B2\nP1,10.00,10.01,10.01,10.00\nP2,10.51,10.50,10.50,10.52\nP3,11.00,11.02,11.01,11.00\nP4,11.52,11.51,11.50,11.51\nP5,12.01,12.00,12.02,12.01\n";

/// A wide table as a long one.
fn in_rows(wide: &str) -> String {
    let mut s = "Part,Operator,Reading\n".to_string();
    for l in wide.lines().skip(1) {
        let c: Vec<&str> = l.split(',').collect();
        for (i, who) in ["A", "A", "B", "B"].iter().enumerate() {
            s += &format!("{},{who},{}\n", c[0], c[i + 1]);
        }
    }
    s
}

#[test]
fn a_summary_under_a_gauge_table_is_no_part() {
    let d = folder("grr-summary");
    let ask = |text: &str| {
        let f = put(&d, "w.csv", text);
        entropy(&d, &["grr", &f, "--part", "Part", "--to", "never.html"])
    };
    let long = |text: &str| {
        let f = put(&d, "l.csv", text);
        entropy(&d, &["grr", &f, "--part", "Part", "--operator", "Operator", "--value", "Reading"])
    };
    for (row, name) in [("Range,0.02,0.02,0.02,0.02", "Range"), ("Average,10.008,10.008,10.008,10.008", "Average"), ("R,0.02,0.02,0.02,0.02", "R"), ("Std. Dev.,0.008,0.008,0.008,0.008", "Std. Dev."), ("Max,10.02,10.02,10.02,10.02", "Max")] {
        let text = format!("{ALIKE}{row}\n");
        let (code, o, e) = ask(&text);
        assert!(code == 5 && o.contains(&format!("row 6 is named {name} in the column Part")) && !o.contains("PASS") && !d.join("never.html").exists(), "{row}: {code} {o}{e}");
        // Four rows of a long table for each part, so the summary begins at row 21.
        let (code, o, e) = long(&in_rows(&text));
        assert!(code == 5 && o.contains(&format!("row 21 is named {name} in the column Part")) && !o.contains("PASS"), "{row}: {code} {o}{e}");
        // The older commands for a gauge read the parts in one place.
        let f = put(&d, "x.csv", &in_rows(&text));
        for args in [["grrx", f.as_str(), "--value", "Reading", "--part", "Part", "--by", "Operator"], ["emp", f.as_str(), "--value", "Reading", "--part", "Part", "--operator", "Operator"]] {
            let (code, o, e) = entropy(&d, &args);
            assert!(code == 5 && o.contains(&format!("row 21 is named {name}")) && !o.contains("PASS"), "{args:?}: {code} {o}{e}");
        }
    }
    // Parts that are numbers: the word stands alone in a column of numbers.
    let (code, o, e) = ask(&format!("{}Range,0.02,0.02,0.02,0.02\n", ALIKE.replace("\nP", "\n")));
    assert!(code == 5 && o.contains("row 6 is named Range"), "{o}{e}");
    // Without the row the answer is the FAIL that it was.
    let (code, o, e) = long(&in_rows(ALIKE));
    assert!(code == 1 && o.contains("FAIL. 100.00 % of the study variation"), "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// Operators A and B read 0.1 apart: 11.25 % of the study variation, which is no PASS. With the average of the two as a third operator it
/// was a PASS with 8.06 % (python3).
#[test]
fn an_average_beside_the_readings_is_no_operator() {
    let d = folder("grr-columns");
    let rows = |more: bool| (0..5).map(|p| {
        let x = |add: f64| format!(",{:.2}", 10. + 0.4 * f64::from(p) + add);
        let own = [0., 0.02, 0.1, 0.12].map(x).concat();
        format!("P{}{own}{}\n", p + 1, if more { [0.05, 0.07].map(x).concat() } else { String::new() })
    }).collect::<String>();
    let f = put(&d, "two.csv", &format!("Part,A1,A2,B1,B2\n{}", rows(false)));
    let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part"]);
    assert!(code == 5 && o.contains("Not a PASS: 11.25 %"), "{o}{e}");
    let f = put(&d, "three.csv", &format!("Part,A1,A2,B1,B2,Avg 1,Avg 2\n{}", rows(true)));
    let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part"]);
    assert!(code == 5 && o.contains("the columns of operator Avg are named like a summary") && !o.contains("PASS"), "{o}{e}");
    let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part", "--readings", "A1,A2,B1,B2"]);
    assert!(code == 5 && o.contains("Not a PASS: 11.25 %"), "{o}{e}");
    let long = |who: &str| rows(false).lines().flat_map(|l| {
        let c: Vec<String> = l.split(',').map(String::from).collect();
        (0..4).map(move |i| (c[0].clone(), i, c[i + 1].clone())).collect::<Vec<_>>()
    }).fold("Part,Operator,Reading\n".to_string(), |s, (p, i, x)| s + &format!("{p},{},{x}\n", if i < 2 { "A" } else { who }));
    let f = put(&d, "long.csv", &long("Average"));
    let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part", "--operator", "Operator", "--value", "Reading"]);
    assert!(code == 5 && o.contains("row 3 is named Average in the column Operator"), "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// Operator B wrote down mA and operator A uA, each in a column of units. As numbers this is the good gauge of APART.
#[test]
fn readings_of_a_wide_table_are_in_one_unit_by_their_columns_of_units() {
    let d = folder("grr-units");
    let ask = |b: &str| {
        let rows: String = APART.lines().skip(1).map(|l| { let c: Vec<&str> = l.split(',').collect(); format!("{},{},uA,{},uA,{},{b},{},{b}\n", c[0], c[1], c[2], c[3], c[4]) }).collect();
        let f = put(&d, "units.csv", &format!("Part,A1,A1_unit,A2,A2_unit,B1,B1_unit,B2,B2_unit\n{rows}"));
        entropy(&d, &["grr", &f, "--part", "Part", "--readings", "A1,A2,B1,B2"])
    };
    let (code, o, e) = ask("mA");
    assert!(code == 5 && o.contains("the readings are not in one unit: uA in A1, A2, and mA in B1, B2") && !o.contains("PASS"), "{code} {o}{e}");
    let (code, o, e) = ask("uA");
    assert!(code == 0 && o.contains("PASS"), "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// Names that look a little like a summary and are none: a good gauge keeps its PASS.
#[test]
fn parts_and_people_with_such_names_keep_their_answer() {
    let d = folder("grr-names");
    let letters = ["P", "Q", "R", "S", "T"].iter().enumerate().fold(APART.to_string(), |t, (i, l)| t.replace(&format!("\nP{},", i + 1), &format!("\n{l},")));
    let targets = (1..=5).fold(APART.to_string(), |t, i| t.replace(&format!("\nP{i},"), &format!("\nTarget {i},")));
    let people = APART.replace("A1,A2,B1,B2", "Max 1,Max 2,Min 1,Min 2");
    for (name, text) in [("plain", APART.to_string()), ("letters", letters), ("targets", targets), ("people", people)] {
        let f = put(&d, "g.csv", &text);
        let (code, o, e) = entropy(&d, &["grr", &f, "--part", "Part"]);
        assert!(code == 0 && o.contains("PASS. 1.09 % of the study variation"), "{name}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}
