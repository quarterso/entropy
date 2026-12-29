//! What stopped a release review with Entropy: options that a requirement names, a mix of units under one limit, holes in a sweep
//! and a workbook with several sheets. The numbers are worked out in the comments, by hand or in Python.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// 40 values: 10 plus the normal quantile of (i + 0.5) / 40, to two decimals. Mean 10.00, standard deviation 0.99626 (Python's statistics).
const NORMAL: [f64; 40] = [
    7.76, 8.22, 8.47, 8.64, 8.79, 8.91, 9.02, 9.11, 9.2, 9.29, 9.36, 9.44, 9.51, 9.58, 9.65, 9.71, 9.78, 9.84, 9.91, 9.97, 10.03, 10.09, 10.16, 10.22, 10.29, 10.35, 10.42, 10.49, 10.56, 10.64, 10.71,
    10.8, 10.89, 10.98, 11.09, 11.21, 11.36, 11.53, 11.78, 12.24,
];

/// The values in an order: the place in [`NORMAL`] of the k-th row.
fn bore(place: impl Fn(usize) -> usize) -> String {
    "n,bore (mm)\n".to_string() + &(0..40).map(|k| format!("{},{}\n", k + 1, NORMAL[place(k)])).collect::<String>()
}

/// Slow: 1 11 2 12 ... 10 20 and then 21 31 22 32 ... The 39 moving ranges add up to 33.00, so within = 33 / 39 / 1.128 = 0.75014.
/// Limits 6.5 and 13.5: Cpk = 3.5 / (3 x 0.75014) = 1.555 and Ppk = 3.5 / (3 x 0.99626) = 1.171. Against 1.33 Cpk is 0.23 above and Ppk
/// 0.16 below.
/// Fast: 1 21 2 22 ... The ranges add up to 58.88, within = 1.33843. Limits 6 and 14: Cpk = 4 / (3 x 1.33843) = 0.996 and Ppk = 1.338,
/// 0.01 above.
#[test]
fn a_requirement_that_names_ppk_or_cpk_is_judged_on_that_one() {
    let d = folder("index");
    let slow = put(&d, "slow.csv", &bore(|k| k / 20 * 20 + k % 20 / 2 + k % 2 * 10));
    let run = |f: &str, least: &str, most: &str, more: &[&str]| entropy(&d, &[&["capability", f, "bore", "--least", least, "--most", most][..], more].concat());
    let (code, o, e) = run(&slow, "6.5", "13.5", &[]);
    assert_eq!(code, 1, "{o}{e}");
    near(field(&o, "Cpk"), 1.555, 1e-3, "Cpk");
    near(field(&o, "Ppk"), 1.171, 1e-3, "Ppk");
    assert!(o.contains("Judged by   the smaller of Cpk and Ppk (Cpk 1.56, Ppk 1.17)") && o.contains("FAIL. The smaller of Cpk and Ppk is 1.17, 0.16 below the 1.33 asked for."), "{o}");
    let (code, o, _) = run(&slow, "6.5", "13.5", &["--index", "ppk"]);
    assert!(code == 1 && o.contains("Judged by   Ppk alone") && o.contains("FAIL. Ppk is 1.17, 0.16 below the 1.33 asked for. Cpk is 1.56 and was not judged."), "{o}");
    let (code, o, _) = run(&slow, "6.5", "13.5", &["--index", "Cpk"]);
    assert!(code == 0 && o.contains("PASS. Cpk is 1.56, 0.23 above the 1.33 asked for. Ppk is 1.17, below 1.33, and was not judged."), "{o}");
    // The other way round: the requirement names Ppk, which is met, and the default says no because of Cpk.
    let fast = put(&d, "fast.csv", &bore(|k| k / 2 + k % 2 * 20));
    let (code, o, _) = run(&fast, "6", "14", &[]);
    assert!(code == 1 && o.contains("FAIL. The smaller of Cpk and Ppk is 1.00"), "{o}");
    let (code, o, _) = run(&fast, "6", "14", &["--index", "ppk"]);
    assert!(code == 0 && o.contains("PASS. Ppk is 1.34, 0.01 above the 1.33 asked for. Cpk is 1.00, below 1.33, and was not judged."), "{o}");
    assert_eq!(run(&fast, "6", "14", &["--index", "cpk"]).0, 1);
    // A word that is no index is refused, and is not read as the default.
    for word in ["Cp", "both", ""] {
        let (code, o, e) = run(&fast, "6", "14", &["--index", word]);
        assert!(code == 2 && !o.contains("PASS") && e.contains("--index is smaller, cpk or ppk"), "{word}: {o}{e}");
    }
    // 29 values are too few for one index too.
    let few = put(&d, "few.csv", &bore(|k| k / 2 + k % 2 * 20).lines().take(30).map(|l| format!("{l}\n")).collect::<String>());
    let (code, o, _) = run(&few, "0", "20", &["--index", "ppk"]);
    assert!(code == 5 && o.contains("Not checked: 29 values"), "{o}");
}

/// Five parts at 100 to 500, operator A reads +0 and +2, B +1 and +3, as in r4_109_grr.rs: gauge variance 1.785714, 0.845 % of the study.
/// Of a tolerance of 20: 6 x sqrt(1.785714) / 20 = 6 x 1.336306 / 20 = 40.09 %.
#[test]
fn a_gauge_is_judged_on_the_share_that_is_named_and_with_enough_operators() {
    let d = folder("grr");
    let text = "part,operator,reading\n".to_string() + &(1..=5).flat_map(|p| [("A", 0), ("A", 2), ("B", 1), ("B", 3)].map(|(o, x)| format!("{p},{o},{}\n", p * 100 + x))).collect::<String>();
    let f = put(&d, "g.csv", &text);
    let run = |more: &[&str]| entropy(&d, &[&["grr", f.as_str(), "--part", "part", "--operator", "operator", "--value", "reading"][..], more].concat());
    let (code, o, e) = run(&["--tolerance", "20"]);
    assert!(code == 1 && o.contains("FAIL. 40.09 % of the tolerance is over 30 %. The verdict uses the larger of the two percentages."), "{o}{e}");
    assert!(o.contains("2 operators, 5 parts and 2 trials (20 readings)"), "{o}");
    let (code, o, _) = run(&["--tolerance", "20", "--judge", "study"]);
    assert!(code == 0 && o.contains("PASS. 0.85 % of the study variation is under 10 %.") && o.contains("The one of the tolerance is 40.09 % and was not judged"), "{o}");
    let (code, o, _) = run(&["--tolerance", "20", "--judge", "tolerance"]);
    assert!(code == 1 && o.contains("FAIL. 40.09 % of the tolerance") && o.contains("The one of the study variation is 0.85 % and was not judged"), "{o}");
    // Two operators where three are asked for: neither a PASS nor a FAIL.
    for more in [&["--operators-min", "3"][..], &["--operators-min", "3", "--tolerance", "20"]] {
        let (code, o, _) = run(more);
        assert!(code == 5 && o.contains("Not checked: the study has 2 operators, and --operators-min asks for 3.") && !o.contains("PASS") && !o.contains("FAIL"), "{o}");
    }
    let (code, o, _) = run(&["--parts-min", "10", "--trials-min", "3"]);
    assert!(code == 5 && o.contains("5 parts, and --parts-min asks for 10; 2 trials, and --trials-min asks for 3."), "{o}");
    assert_eq!(run(&["--operators-min", "2", "--parts-min", "5", "--trials-min", "2"]).0, 0);
    for wrong in [&["--judge", "both"][..], &["--judge", "tolerance"], &["--operators-min", "0"], &["--operators-min", "2.5"]] {
        assert_eq!(run(wrong).0, 2, "{wrong:?}");
    }
}

/// 34 sleep currents of 900 to 933 uA and 14 of 3.0 to 3.13 mA, against 2000 uA: 3.0 mA is 3000 uA, over the limit, and 3.0 is under it.
#[test]
fn numbers_in_two_units_pass_no_limit() {
    let d = folder("units");
    // Half of the cells are numbers, so that the reader of measurements takes the table for capability and the others too.
    let rows = |mixed: bool| "n,board,Iq,unit\n".to_string() + &(0..48).map(|i| if i < 34 || !mixed { format!("{i},B{i},{},uA\n", 900 + i) } else { format!("{i},B{i},{:.2},mA\n", 3. + f64::from(i - 34) / 100.) }).collect::<String>();
    let f = put(&d, "iq.csv", &rows(true));
    let f = f.as_str();
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.Iq]\nmost = 2000\n");
    let (code, o, e) = entropy(&d, &["check", f]);
    assert!(code == 5 && o.contains("not checked   Iq ≤ 2000. Iq is not in one unit: the column unit gives uA in 34 rows and mA in 14 rows."), "{o}{e}");
    for args in [&["capability", f, "Iq", "--most", "2000"][..], &["mean", f, "Iq", "--target", "656"], &["hist", f, "Iq", "--usl", "2000"], &["study", f, "Iq", "--least", "0", "--most", "2000"], &["tolerance", f, "Iq", "--coverage", "0.95", "--confidence", "0.95"], &["control", f, "Iq"]] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 5 && o.contains("Not checked: Iq is not in one unit") && !o.contains("PASS"), "{args:?}: {code} {o}{e}");
    }
    // A histogram without a limit judges nothing, and is drawn.
    let bare = folder("units-bare");
    let free = put(&bare, "iq.csv", &rows(true));
    assert!(!entropy(&bare, &["hist", &free, "Iq"]).1.contains("not in one unit"));
    // The same rows with a word that is no unit here, and with mA in every row under a heading in uA: neither is a PASS.
    for (name, text) in [("word.csv", rows(true).replace(",mA", ",mAmp")), ("head.csv", "n,Iq (uA),unit\n1,3.0,mA\n2,3.1,mA\n".to_string())] {
        let f = put(&d, name, &text);
        let (code, o, e) = entropy(&d, &["check", &f]);
        assert!(code == 5 && o.contains("Iq is not in one unit"), "{name}: {code} {o}{e}");
    }
    let one = put(&d, "one.csv", &rows(false));
    let (code, o, e) = entropy(&d, &["check", &one]);
    assert_eq!(code, 0, "{o}{e}");
}

/// A workbook of the sheets that are given, each with a line of names and rows. A cell that is a number is written as one.
fn workbook(sheets: &[(&str, Vec<Vec<String>>)]) -> Vec<u8> {
    use std::io::Write;
    let rels = |b: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let cell = |s: &String| if s.parse::<f64>().is_ok() { format!("<c><v>{s}</v></c>") } else { format!("<c t=\"inlineStr\"><is><t>{s}</t></is></c>") };
    let each = |f: &dyn Fn(usize, &str) -> String| sheets.iter().enumerate().map(|(i, s)| f(i + 1, s.0)).collect::<String>();
    let mut files = vec![
        ("_rels/.rels".to_string(), rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>".into())),
        ("xl/workbook.xml".into(), format!("<workbook xmlns:r=\"r\"><sheets>{}</sheets></workbook>", each(&|i, n| format!("<sheet name=\"{n}\" sheetId=\"{i}\" r:id=\"s{i}\"/>")))),
        ("xl/_rels/workbook.xml.rels".into(), rels(each(&|i, _| format!("<Relationship Id=\"s{i}\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>")))),
    ];
    for (i, (_, rows)) in sheets.iter().enumerate() {
        let body: String = rows.iter().map(|r| format!("<row>{}</row>", r.iter().map(cell).collect::<String>())).collect();
        files.push((format!("xl/worksheets/sheet{}.xml", i + 1), format!("<worksheet><sheetData>{body}</sheetData></worksheet>")));
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in files {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// A test report: "Info" comes first and holds words. "EOL" has 35 spans of 4.51 to 4.85 V, the one in the middle, the 18th, is 4.68.
/// "Retest" has 9 V in its first row, over the limit of 5.
#[test]
fn a_command_reads_the_sheet_that_is_named() {
    let d = folder("sheets");
    let words = |r: &[&str]| r.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let head = || words(&["serial", "span_V (V)"]);
    let eol: Vec<Vec<String>> = std::iter::once(head()).chain((1..=35).map(|k| vec![k.to_string(), format!("{:.2}", 4.5 + f64::from(k) / 100.)])).collect();
    let info = vec![words(&["Field", "Value"]), words(&["Build", "PVT2"]), words(&["Station", "S4"])];
    std::fs::write(d.join("w.xlsx"), workbook(&[("Info", info), ("EOL", eol), ("Retest", vec![head(), words(&["1", "9"]), words(&["2", "4.6"])])])).unwrap();
    // Without the option the first sheet is read, and the message says where the column is.
    let (code, o, e) = entropy(&d, &["percentile", "w.xlsx", "span_V"]);
    assert!(code == 2 && e.contains("w.xlsx has no column span_V in \"Info\". It is in \"EOL\", \"Retest\": add --sheet \"EOL\""), "{o}{e}");
    let (code, o, e) = entropy(&d, &["spreads", "w.xlsx", "span_V", "--by", "Field"]);
    assert!(code == 2 && e.contains("add --sheet \"EOL\""), "{o}{e}");
    let (code, o, e) = entropy(&d, &["percentile", "w.xlsx", "span_V", "--p", "50", "--sheet", "EOL"]);
    assert!(code == 0 && o.contains("4.68"), "{o}{e}");
    assert!(e.contains("only \"EOL\" was read, the chosen one. Not read: \"Info\", \"Retest\"."), "{e}");
    // The checks name no sheet, so they are for the first one, and there the column is missing.
    put(&d, "checks.toml", "[[table]]\nfiles = \"w.xlsx\"\n[table.column.\"span_V (V)\"]\nmost = 5\n");
    let (code, o, e) = entropy(&d, &["check", "w.xlsx"]);
    assert!(code == 1 && o.contains("The column is missing. It is in \"EOL\", \"Retest\"."), "{o}{e}");
    let (code, o, e) = entropy(&d, &["check", "w.xlsx", "--sheet", "EOL"]);
    assert!(code == 0 && o.contains("Checked: \"EOL\". Not checked: \"Info\", \"Retest\""), "{o}{e}");
    let (code, o, e) = entropy(&d, &["check", "--sheet", "Retest", "w.xlsx"]);
    assert!(code == 1 && o.contains("Row 1 has 9."), "{o}{e}");
    // A report says which sheet it is of, and its command makes the same one again.
    let (code, o, e) = entropy(&d, &["report", "w.xlsx", "--to", "r.html", "--sheet", "EOL"]);
    assert_eq!(code, 0, "{o}{e}");
    let page = std::fs::read_to_string(d.join("r.html")).unwrap();
    assert!(page.contains("--sheet EOL") && page.contains("the chosen one"));
    // A sheet that is not there, no name, two names, a file without sheets, and a command that compares two files: refused.
    let (code, _, e) = entropy(&d, &["check", "w.xlsx", "--sheet", "EOL2"]);
    assert!(code == 2 && e.contains("no sheet \"EOL2\" with data. Its sheets are \"Info\", \"EOL\", \"Retest\""), "{e}");
    put(&d, "a.csv", "serial,span_V\n1,4\n2,5\n");
    for args in [&["check", "w.xlsx", "--sheet"][..], &["check", "w.xlsx", "--sheet", "EOL", "--sheet", "Info"], &["percentile", "a.csv", "span_V", "--sheet", "EOL"], &["tables", "a.csv", "a.csv", "--key", "serial", "--sheet", "EOL"]] {
        assert_eq!(entropy(&d, args).0, 2, "{args:?}");
    }
}

/// EOL passes (4.51 to 4.85 V, limit 5) and Retest has 9 V. The first line said "w.xlsx: All 3 checks passed" for EOL, as if the
/// workbook had passed, and counted the note about the sheet as the third check. Two things are checked: the column holds numbers,
/// and none is over 5.
#[test]
fn one_sheet_that_passes_is_not_the_workbook_that_passes() {
    let d = folder("one-sheet");
    let words = |r: &[&str]| r.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let head = || words(&["serial", "span_V (V)"]);
    let eol = vec![head(), words(&["1", "4.51"]), words(&["2", "4.85"])];
    let retest = vec![head(), words(&["1", "9"]), words(&["2", "4.6"])];
    std::fs::write(d.join("w.xlsx"), workbook(&[("EOL", eol.clone()), ("Retest", retest)])).unwrap();
    std::fs::write(d.join("one.xlsx"), workbook(&[("EOL", eol)])).unwrap();
    let limit = "[table.column.\"span_V (V)\"]\nmost = 5\n";
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.xlsx\"\n{limit}"));
    let (code, o, e) = entropy(&d, &["check", "w.xlsx", "--sheet", "EOL"]);
    // The sheet that was asked for passed, so 0. The first line is of that sheet, and the one that was not checked is named.
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(o.lines().next(), Some("w.xlsx, only \"EOL\": All 2 checks passed"), "{o}");
    assert!(o.contains("Not checked: \"Retest\". The result is for \"EOL\" only, not for the whole file"), "{o}");
    let (code, o, _) = entropy(&d, &["check", "w.xlsx", "--sheet", "EOL", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert!(code == 0 && v[0]["sheet"] == "EOL" && v[0]["checks"].as_array().unwrap().iter().any(|c| c["detail"].as_str().unwrap().contains("Not checked: \"Retest\"")), "{o}");
    // The page names the sheet in its answer too.
    let (code, o, e) = entropy(&d, &["report", "w.xlsx", "--to", "eol.html", "--sheet", "EOL"]);
    assert!(code == 0 && std::fs::read_to_string(d.join("eol.html")).unwrap().contains("Every check of EOL holds"), "{code} {o}{e}");
    // Nobody named a sheet: Not checked, as before.
    let (code, o, _) = entropy(&d, &["check", "w.xlsx"]);
    assert!(code == 5 && o.starts_with("w.xlsx: Not everything was checked: 2 of 3 checks passed, 1 not checked"), "{code} {o}");
    // A workbook of one sheet has nothing that was not checked.
    let (code, o, _) = entropy(&d, &["check", "one.xlsx", "--sheet", "EOL"]);
    assert!(code == 0 && o.starts_with("one.xlsx: All 2 checks passed") && !o.contains("Not checked"), "{code} {o}");
    // The checks ask for Retest too, and with --sheet EOL they were not run.
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.xlsx\"\nsheet = \"EOL\"\n{limit}[[table]]\nfiles = \"*.xlsx\"\nsheet = \"Retest\"\n{limit}"));
    let (code, o, _) = entropy(&d, &["check", "w.xlsx", "--sheet", "EOL"]);
    assert!(code == 0 && o.contains("checks.toml also has checks for \"Retest\". They were not run."), "{code} {o}");
    let (code, o, _) = entropy(&d, &["check", "w.xlsx"]);
    assert!(code == 1 && o.contains("Row 1 has 9."), "{code} {o}");
}

/// "Q1 (degC)" in the file: 81.2 in row 2 is over 80, whichever way the rule writes the name.
#[test]
fn the_unit_of_a_heading_may_be_in_the_name_of_a_rule() {
    let d = folder("heading");
    put(&d, "t.csv", "t,Q1 (degC)\n0,79\n1,81.2\n2,80\n");
    put(&d, "two.csv", "t,Q1 (degC),Q1 (K)\n0,79,352\n1,79,352\n");
    for key in ["Q1", "\"Q1 (degC)\""] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n[table.column.{key}]\nmost = 80\n"));
        let (code, o, e) = entropy(&d, &["check", "t.csv"]);
        assert!(code == 1 && o.contains("Q1 ≤ 80. Row 2 has 81.2."), "{key}: {o}{e}");
    }
    // Two columns are Q1 without their units. A rule for Q1 passes on neither, and one with the whole heading is for that column.
    for (key, want, says) in [("Q1", 5, "which column is Q1"), ("\"Q1 (degC)\"", 0, "passed"), ("\"Q1 (K)\"", 1, "Q1 (K) ≤ 80. 2 rows failed.")] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n[table.column.{key}]\nmost = 80\n"));
        let (code, o, e) = entropy(&d, &["check", "two.csv"]);
        assert!(code == want && o.contains(says), "{key}: {code} {o}{e}");
    }
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.\"Q1 (degC)\"]\nmost = 80\n");
    // The limit of the checks is also the one of capability: --most is not given.
    let (_, o, e) = entropy(&d, &["capability", "t.csv", "Q1"]);
    assert!(o.contains("Limits from"), "{o}{e}");
}
