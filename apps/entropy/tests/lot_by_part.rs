//! Which parts of a lot are good, by serial number. The small tables are made up, and every number is worked out by hand beside its test.
//! The 100 weights are the published ones of tests/lead_study.rs.
#![cfg(feature = "sql")]

mod gaps_common;

use entropy::by_part::{Answer, Parts};
use entropy::rules::{self, Finding};
use gaps_common::{entropy, folder, put};

/// The same as in lead_study.rs, in the order of
/// https://support.sas.com/documentation/cdl/en/qcug/67522/HTML/default/qcug_capability_sect006.htm
const CANS: [f64; 100] = [
    12.07, 12.02, 12.00, 12.01, 11.98, 11.96, 12.04, 12.05, 12.01, 11.97, 12.03, 12.03, 12.00, 12.04, 11.96, 12.02, 12.06, 12.00, 12.02, 11.91, 12.05, 11.98, 11.91, 12.01, 12.06, 12.02, 12.05, 11.90, 12.07, 11.98,
    12.02, 12.11, 12.00, 11.99, 11.95, 11.98, 12.05, 12.00, 12.10, 12.04, 12.06, 12.04, 11.99, 12.06, 11.99, 12.07, 11.96, 11.97, 12.00, 11.97, 12.09, 11.99, 11.95, 11.99, 11.99, 11.96, 11.94, 12.03, 12.09, 12.03,
    11.99, 12.00, 12.05, 12.04, 12.05, 12.01, 11.97, 11.93, 12.00, 11.97, 12.13, 12.07, 12.00, 11.96, 11.99, 11.97, 12.05, 11.94, 11.99, 12.02, 11.95, 11.99, 11.91, 12.06, 12.03, 12.06, 12.05, 12.04, 12.03, 11.98,
    12.05, 12.05, 12.11, 11.96, 12.00, 11.96, 11.96, 12.00, 12.01, 11.98,
];

const LOT: &str = "serial,bore (mm),length (mm)\nA1,10.00,50.0\nA2,10.03,50.0\nA3,9.99,\nA4,9.97,50.2\nA5,10.02,49.9\n";
const BORE: &str = "[table.column.bore]\nleast = 9.98\nmost = 10.02\n";
const LENGTH: &str = "[table.column.length]\nleast = 49.9\nmost = 50.1\n";

/// Holds a table against checks as `entropy check` does. `under` is what stands under [[table]].
fn judged(name: &str, under: &str, csv: &str) -> (Vec<Finding>, Parts) {
    let d = folder(&format!("lot-{name}"));
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\n{under}"));
    put(&d, "lot.csv", csv);
    let mut l = rules::file_looked(&d.join("lot.csv"), rules::read_words).unwrap();
    assert_eq!(l.parts.len(), 1, "one table, one list");
    (l.findings, l.parts.remove(0).1)
}

fn of(p: &Parts, a: Answer) -> Vec<&str> {
    p.list.iter().filter(|x| x.result == a).map(|x| x.part.as_str()).collect()
}

fn counts(p: &Parts) -> (usize, usize, usize) {
    (p.count(Answer::Good), p.count(Answer::Bad), p.count(Answer::NotChecked))
}

/// The band of the bore is 10.02 - 9.98 = 0.04, and that of the length 50.1 - 49.9 = 0.2.
/// A2: 10.03 is 0.01 over 10.02, and 0.01 / 0.04 = 25 %. A4: 9.97 is 0.01 under 9.98, 25 %, and 50.2 is 0.1 over 50.1, 0.1 / 0.2 = 50 %.
/// A3 has no length. A5 lies on both limits, and a limit is allowed.
#[test]
fn five_parts_two_good_two_bad_one_open() {
    let (_, p) = judged("five", &format!("part = \"serial\"\n{BORE}{LENGTH}"), LOT);
    assert_eq!(p.line(), "2 of 5 parts good, 2 bad, 1 not checked.");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A4", "A2"], vec!["A3"], vec!["A1", "A5"]), "the worst first");
    let a4 = &p.list[0];
    let m: Vec<_> = a4.misses.iter().map(|m| (m.column.as_str(), m.value.as_str(), m.limit, m.upper, m.over, m.percent, m.row)).collect();
    assert_eq!(m, [("length", "50.2", Some(50.1), true, Some(0.1), Some(50.), 3), ("bore", "9.97", Some(9.98), false, Some(0.01), Some(25.), 3)]);
    let a2 = &p.list[1].misses;
    assert_eq!((a2.len(), a2[0].over, a2[0].percent), (1, Some(0.01), Some(25.)));
    assert!(p.list[2].why.len() == 1 && p.list[2].why[0] == "row 3: length has no value", "{:?}", p.list[2]);

    // On the command line, and for a program.
    let d = folder("lot-five-cli");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\npart = \"serial\"\n{BORE}{LENGTH}"));
    let f = put(&d, "lot.csv", LOT);
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert_eq!(code, 1, "{o}{e}");
    let at = |w: &str| o.find(w).unwrap_or_else(|| panic!("no {w}: {o}"));
    let lines = ["2 of 5 parts good, 2 bad, 1 not checked.", "bad   A4, row 4: length 50.2 mm, upper limit 50.1, 0.1 past it, 50 % of the band", "bad   A4, row 4: bore 9.97 mm, lower limit 9.98, 0.01 past it, 25 % of the band", "bad   A2, row 2: bore 10.03 mm, upper limit 10.02, 0.01 past it, 25 % of the band", "not checked   A3, row 3: length has no value"];
    assert!(lines.windows(2).all(|w| at(w[0]) < at(w[1])), "{o}");
    let (code, o, _) = entropy(&d, &["check", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    let v = &v[0]["parts"][0];
    assert_eq!((code, v["good"].as_u64(), v["bad"].as_u64(), v["not_checked"].as_u64(), v["list"].as_array().map(Vec::len)), (1, Some(2), Some(2), Some(1), Some(5)), "{o}");
    assert_eq!((v["list"][0]["part"].as_str(), v["list"][0]["result"].as_str(), v["list"][0]["misses"][0]["percent"].as_f64(), v["list"][2]["result"].as_str()), (Some("A4"), Some("bad"), Some(50.), Some("not_checked")), "{o}");
}

/// Between 11.95 and 12.05 oz: 7 weigh less, 16 weigh more, and 13 lie on a limit, which is allowed. 100 - 7 - 16 = 77.
/// The worst is can 71 with 12.13: 0.08 over, and the band is 0.1, so 80 %.
#[test]
fn the_cans_are_77_good_and_23_bad() {
    assert_eq!((CANS.iter().filter(|v| **v < 11.95).count(), CANS.iter().filter(|v| **v > 12.05).count(), CANS.iter().filter(|v| [11.95, 12.05].contains(*v)).count()), (7, 16, 13));
    let csv: String = std::iter::once("can,weight (oz)\n".to_string()).chain(CANS.iter().enumerate().map(|(i, v)| format!("C{},{v:.2}\n", i + 1))).collect();
    let (_, p) = judged("cans", "part = \"can\"\n[table.column.weight]\nleast = 11.95\nmost = 12.05\n", &csv);
    assert_eq!(counts(&p), (77, 23, 0));
    let m = &p.list[0].misses[0];
    assert_eq!((p.list[0].part.as_str(), m.over, m.percent, m.row), ("C71", Some(0.08), Some(80.), 70));
}

/// A1 is measured twice, 10.00 and 10.05. The second is 0.03 over 10.02, and 0.03 / 0.04 = 75 %.
#[test]
fn a_serial_twice_is_one_part_and_its_worst_row_counts() {
    let (_, p) = judged("twice", &format!("part = \"serial\"\n{BORE}"), "serial,bore\nA1,10.03\nA1,10.05\nA1,10.00\nA2,10.00\nA3,10.01\n");
    assert_eq!(counts(&p), (2, 1, 0));
    let a1 = &p.list[0];
    assert_eq!((a1.part.as_str(), a1.rows, a1.misses.len(), a1.misses[0].over, a1.misses[0].percent, a1.row), ("A1", 3, 1, Some(0.03), Some(75.), 1));
}

/// A1 and A2 have the same address. The rule names row 2, so A2 is bad. Which of the two is wrong is not known, so A1 is not good.
#[test]
fn a_value_twice_in_two_parts_leaves_neither_good() {
    let (all, p) = judged("unique", &format!("part = \"serial\"\n{BORE}[table.column.mac]\nunique = true\n"), "serial,bore,mac\nA1,10.00,aa\nA2,10.01,aa\nA3,10.00,bb\n");
    assert!(all.iter().any(|f| f.rule == "mac has no duplicates" && !f.holds && f.rows == [1]), "{all:?}");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A2"], vec!["A1"], vec!["A3"]));
    assert_eq!(p.list[1].why, ["row 1: mac is the same as in row 2"]);
}

/// Three of four parts have two rows, which is most of them. B4 has one, so its second reading is missing.
#[test]
fn a_part_with_fewer_rows_than_most_is_not_checked() {
    let two = "serial,bore\nB1,10.00\nB1,10.01\nB2,10.00\nB2,10.01\nB3,10.00\nB3,10.01\nB4,10.00\n";
    let (all, p) = judged("fewer", &format!("part = \"serial\"\n{BORE}"), two);
    assert!(all.iter().all(|f| f.holds), "{all:?}");
    assert_eq!((counts(&p), of(&p, Answer::NotChecked)), ((3, 0, 1), vec!["B4"]));
    assert!(p.list[0].why[0].contains("it has 1 row, and most parts have 2"), "{:?}", p.list[0]);
}

#[test]
fn serials_00123_and_123_stay_apart() {
    let (_, p) = judged("zeros", &format!("part = \"serial\"\n{BORE}"), "serial,bore\n00123,10.03\n123,10.00\n1.10,10.01\n1.1,10.03\n");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::Good)), (vec!["00123", "1.1"], vec!["123", "1.10"]));
    // As numbers the two are one: a number holds about 16 digits. They stay two, and none is called good.
    let (_, p) = judged("long", &format!("part = \"serial\"\n{BORE}"), "serial,bore\n10000000000000001,10.03\n10000000000000002,10.00\n");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::NotChecked)), (vec!["10000000000000001"], vec!["10000000000000002"]));
    assert!(p.for_every_part.iter().any(|w| w.contains("Two serials may be read as one")), "{:?}", p.for_every_part);
}

/// A finding names a thousand rows for a person. The parts are judged from all 1500.
#[test]
fn fifteen_hundred_bad_rows_are_1500_bad_parts() {
    let csv: String = std::iter::once("serial,bore\n".to_string()).chain((0..1500).map(|i| format!("S{i},11\n"))).chain(["T1,10\n".to_string()]).collect();
    let (all, p) = judged("many", &format!("part = \"serial\"\n{BORE}"), &csv);
    assert_eq!(all.iter().find(|f| f.rule == "bore ≤ 10.02").unwrap().rows.len(), 1000);
    assert_eq!(counts(&p), (1, 1500, 0));
}

/// 900 uA, 3.1 mA and 850 uA against 2000: 3.1 is under 2000, and 3.1 mA is over it.
#[test]
fn two_units_in_a_column_leave_no_part_good() {
    let (_, p) = judged("units", "part = \"serial\"\n[table.column.Iq]\nmost = 2000\n", "serial,Iq,unit\nA1,900,uA\nA2,3.1,mA\nA3,850,uA\n");
    assert_eq!(counts(&p), (0, 0, 3));
    assert!(p.for_every_part.iter().any(|w| w.contains("not in one unit")), "{:?}", p.for_every_part);
}

/// 3,451 is over 3.45 as 3.451 and as 3451, so B2 is bad. 3,328 may be 3.328 or 3328, so B1 and B3 are not good.
#[test]
fn a_comma_in_doubt_leaves_no_part_good() {
    let (_, p) = judged("comma", "part = \"board\"\n[table.column.rail]\nleast = 3.15\nmost = 3.45\n", "board;rail (V)\nB1;3,328\nB2;3,451\nB3;3,290\n");
    assert_eq!((counts(&p), of(&p, Answer::Bad)), ((0, 1, 2), vec!["B2"]));
    let m = &p.list[0].misses[0];
    assert_eq!((m.limit, m.over, m.percent), (Some(3.45), None, None), "how far depends on how it is read");
    // With one limit that the doubt cannot settle no part is bad, and none is good.
    let (_, p) = judged("comma4", "part = \"board\"\n[table.column.rail]\nmost = 4\n", "board;rail (V)\nB1;3,328\nB2;3,451\nB3;3,290\n");
    assert_eq!(counts(&p), (0, 0, 3));
}

/// `empty = 100` says that the table may have blank cells. A part without its reading is still not a good part, so with a part column the
/// exit code is 5: every check of the table passed, and not every part was checked.
#[test]
fn empty_100_does_not_make_a_blank_part_good() {
    let d = folder("lot-blank");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\npart = \"serial\"\n{BORE}empty = 100\n"));
    let f = put(&d, "lot.csv", "serial,bore\nA1,10.00\nA2,\nA3,10.01\n");
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("2 of 3 parts good, 0 bad, 1 not checked.") && o.contains("not checked   A2, row 2: bore has no value"), "{o}");
    // A word in place of a reading says that it went wrong: S8 of 40, with the word in the reason.
    for word in ["OVER", "NaN", "null"] {
        let csv: String = std::iter::once("serial,bore\n".to_string()).chain((1..=40).map(|i| if i == 8 { format!("S8,{word}\n") } else { format!("S{i},10.0{}\n", i % 3) })).collect();
        let (_, p) = judged("word", &format!("part = \"serial\"\n{BORE}empty = 100\n"), &csv);
        assert_eq!((counts(&p), of(&p, Answer::NotChecked)), ((39, 0, 1), vec!["S8"]), "{word}");
        assert!(p.list[0].why[0].contains(word), "{:?}", p.list[0]);
    }
    // `empty = 0` fails the table for the blank cell. That is no reading out of a limit, so A2 is not bad.
    let (all, p) = judged("blank0", &format!("part = \"serial\"\n{BORE}empty = 0\n"), "serial,bore\nA1,10.00\nA2,\nA3,10.01\n");
    assert!(all.iter().any(|f| !f.holds && !f.not_checked), "{all:?}");
    assert_eq!((counts(&p), of(&p, Answer::NotChecked)), ((2, 0, 1), vec!["A2"]));
}

/// Row 3 has no serial. Rows 5 to 7 are the results that a spreadsheet puts under the parts: 10.05 in Max is no part that is out.
#[test]
fn a_row_without_a_serial_is_named_and_is_no_part() {
    let rules = format!("part = \"serial\"\n{BORE}");
    let (all, p) = judged("noname", &rules, "serial,bore\nA1,10.00\nA2,10.01\n,10.00\nA3,10.02\nAverage,10.01\nMax,10.05\nLSL,9.98\n");
    assert_eq!((p.list.len(), counts(&p)), (3, (3, 0, 0)));
    assert_eq!((p.rows_without_part.as_slice(), p.rows_of_results.iter().map(|r| (r.0, r.1.as_str())).collect::<Vec<_>>()), ([2].as_slice(), vec![(4, "Average"), (5, "Max"), (6, "LSL")]));
    let said = p.notes().join("\n");
    assert!(said.contains("Rows without a value in serial are not parts: row 3.") && said.contains("row 5 (Average), row 6 (Max), row 7 (LSL)"), "{said}");
    assert!(all.iter().any(|f| !f.holds && !f.not_checked), "the table fails for the row, as before");
    // A row with nothing in it says nothing about the parts.
    let (_, p) = judged("noname-blank", &rules, "serial,bore\nA1,10.00\nA2,10.01\n,\nA3,10.02\n");
    assert_eq!((counts(&p), p.rows_without_part.len()), ((3, 0, 0), 1));
    // 10.05 in a row without a serial is a bad part, and nobody can say which.
    let (_, p) = judged("noname-bad", &rules, "serial,bore\nA1,10.00\nA2,10.01\n,10.05\nA3,10.02\n");
    assert_eq!(counts(&p), (0, 0, 3));
    assert!(p.for_every_part.iter().any(|w| w.contains("row 3")), "{:?}", p.for_every_part);
}

/// Four bores, and the limits that `--learn` makes of them are a little wider, so 10.40 is let through. That is why it is said.
#[test]
fn learned_limits_say_so() {
    let d = folder("lot-learned");
    let f = put(&d, "lot.csv", "serial,bore\nA1,9.99\nA2,10.00\nA3,10.01\nA4,10.40\n");
    assert_eq!(entropy(&d, &["check", "--learn", &f]).0, 0);
    let text = std::fs::read_to_string(d.join("checks.toml")).unwrap();
    assert!(text.contains("rows = 1\nlearned = true\n"), "{text}");
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains(rules::LEARNED), "{o}");
    // With a part column it stands beside the parts too.
    put(&d, "checks.toml", &text.replace("learned = true\n", "learned = true\npart = \"serial\"\n"));
    let (code, o, _) = entropy(&d, &["check", &f]);
    assert!(code == 0 && o.contains("4 of 4 parts good, 0 bad, 0 not checked.") && o.matches(rules::LEARNED).count() == 2, "{code} {o}");
    let (code, o, _) = entropy(&d, &["check", &f, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert!(code == 0 && v[0]["notes"].to_string().contains(rules::LEARNED) && v[0]["parts"][0]["learned"] == true, "{o}");
    // Who has typed the limits takes the line out.
    put(&d, "checks.toml", &text.replace("learned = true\n", ""));
    let (code, o, _) = entropy(&d, &["check", &f]);
    assert!(code == 0 && !o.contains(rules::LEARNED), "{code} {o}");
}

/// 0.5 over a limit that stands alone has no percent. It comes after 25 %, whatever its size.
#[test]
fn one_limit_by_itself_comes_after_those_with_a_band() {
    let (_, p) = judged("one", &format!("part = \"serial\"\n{BORE}[table.column.force]\nmost = 5\n"), "serial,bore,force\nA1,10.00,5.5\nA2,10.03,4\nA3,10.00,9\nA4,10.00,5\n");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::Good)), (vec!["A2", "A3", "A1"], vec!["A4"]));
    assert_eq!(p.list[1..3].iter().map(|x| (x.misses[0].over, x.misses[0].percent)).collect::<Vec<_>>(), [(Some(4.), None), (Some(0.5), None)]);
}

/// The unit stands in a column of its own. In uA, 2100 is 100 over 2000, and the band is 2000 - 0, so 5 %. In mA the limits are not compared, and
/// no part is bad for them.
#[test]
fn a_column_of_units_gives_the_unit_of_the_limits() {
    let rules = "part = \"serial\"\n[table.column.iq]\nunit = \"uA\"\nleast = 0\nmost = 2000\n";
    let rows = |u: &str| format!("serial,iq,unit\nA1,900,{u}\nA2,2100,{u}\nA3,850,{u}\n");
    let (_, p) = judged("unit-column", rules, &rows("uA"));
    assert_eq!((counts(&p), of(&p, Answer::Bad)), ((2, 1, 0), vec!["A2"]));
    assert_eq!((p.list[0].misses[0].over, p.list[0].misses[0].percent), (Some(100.), Some(5.)));
    let (all, p) = judged("unit-column-other", rules, &rows("mA"));
    assert_eq!(counts(&p), (0, 0, 3), "{p:?}");
    assert!(all.iter().any(|f| f.rule == "unit of iq is uA" && !f.holds && !f.not_checked), "{all:?}");
    assert!(p.list.iter().any(|x| x.part == "A2" && x.why[0].contains("The column unit gives mA in 3 rows")), "{p:?}");
}

/// What speaks of the whole table leaves no part good: a file that ends inside a number, a table that Entropy changed, a column with a limit
/// that is not there, and checks without a limit.
#[test]
fn what_is_open_for_the_table_is_open_for_every_part() {
    let rules = format!("part = \"serial\"\n{BORE}");
    let good = "serial,bore\nA1,10.00\nA2,10.03\nA3,10.01\n";
    assert_eq!(counts(&judged("whole", &rules, good).1), (2, 1, 0));
    for (name, under, csv) in [
        ("torn", rules.clone(), good.trim_end().to_string()),
        ("changed", rules.clone(), format!("# entropy changed this table: 1 of 4 rows left out as outliers of bore: row 4.\n{good}")),
        ("missing", format!("{rules}{LENGTH}"), good.to_string()),
    ] {
        let (_, p) = judged(name, &under, &csv);
        assert_eq!((counts(&p), of(&p, Answer::Bad)), ((0, 1, 2), vec!["A2"]), "{name}: {:?}", p.for_every_part);
        assert!(!p.for_every_part.is_empty(), "{name}");
    }
    // Checks that ask for a number of rows and for no limit say nothing about a part.
    let (_, p) = judged("nolimit", "part = \"serial\"\nrows = 1\n", good);
    assert_eq!(counts(&p), (0, 0, 3));
}

/// The checks of the table are the same, and in place of a list stands why there is none. The parts that were asked for were not checked: 5.
#[test]
fn a_part_column_that_is_not_there_is_said() {
    let d = folder("lot-nocolumn");
    let f = put(&d, "lot.csv", "Serial,bore\nA1,10.00\nA2,10.01\n");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\npart = \"serial\"\n{BORE}"));
    let (code, o, _) = entropy(&d, &["check", &f]);
    assert!(code == 5 && o.contains("There is no list of parts. The table has no column serial. There is a column named Serial."), "{code} {o}");
}

/// The page and the workbook of `entropy report` name the bad serials.
#[test]
fn the_report_of_the_command_line_names_the_bad_parts() {
    let d = folder("lot-report");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\npart = \"serial\"\nlearned = true\n{BORE}{LENGTH}"));
    let f = put(&d, "lot.csv", LOT);
    let to = d.join("lot.html").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["report", &f, "--to", &to]);
    assert_eq!(code, 1, "{o}{e}");
    let page = std::fs::read_to_string(&to).unwrap();
    for w in ["2 of 5 parts good, 2 bad, 1 not checked.", "Percent of the band", "Upper limit. Row 4.", "length has no value", rules::LEARNED] {
        assert!(page.contains(w), "{w}: {page}");
    }
    let x = d.join("lot.xlsx").to_string_lossy().into_owned();
    assert_eq!(entropy(&d, &["report", &f, "--to", &x]).0, 1);
}

/// 0 passed, 1 failed, 2 not read, 5 not checked: the same with and without a part column, and without one the answer for a program has no
/// parts in it.
#[test]
fn the_exit_code_is_as_before() {
    let d = folder("lot-codes");
    let good = put(&d, "good.csv", "serial,bore\nA1,10.00\nA2,10.01\n");
    let bad = put(&d, "bad.csv", "serial,bore\nA1,10.00\nA2,10.05\n");
    let open = put(&d, "open.csv", "serial,bore\nA1,10.00\nA2,\n");
    let gone = d.join("gone.csv").to_string_lossy().into_owned();
    for part in ["", "part = \"serial\"\n"] {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n{part}{BORE}"));
        for (f, code) in [(&good, 0), (&bad, 1), (&gone, 2), (&open, 5)] {
            let (got, o, e) = entropy(&d, &["check", f]);
            assert_eq!(got, code, "{part}{f}: {o}{e}");
            assert_eq!(o.contains("parts good"), !part.is_empty() && code != 2, "{o}");
        }
        let (_, o, _) = entropy(&d, &["check", &good, "--json"]);
        let v: serde_json::Value = serde_json::from_str(&o).unwrap();
        assert_eq!(v[0].get("parts").is_some(), !part.is_empty(), "{o}");
    }
}

/// Both columns may have blank cells, so nothing but the rows without a serial is open.
fn both_may_be_blank() -> String {
    format!("part = \"serial\"\n{BORE}empty = 100\n{LENGTH}empty = 100\n")
}

/// Row 2 has a bore, no length and no serial. The length may be missing for A1 or for A2, so neither is good.
#[test]
fn a_missing_reading_without_a_serial_leaves_no_part_good() {
    let (all, p) = judged("merged", &both_may_be_blank(), "serial,bore,length\nA1,10.00,50.0\n,10.01,\nA2,10.00,50.0\n");
    assert!(all.iter().all(|f| f.holds), "{all:?}");
    assert_eq!(counts(&p), (0, 0, 2));
    let said = p.for_every_part.join("\n");
    assert!(said.contains("may be of any part: row 2.") && said.contains("here A1 for row 2, but the file does not say that its cells were merged"), "{said}");
    // With the length in that row nothing is missing, and both are good.
    let (_, p) = judged("merged-whole", &both_may_be_blank(), "serial,bore,length\nA1,10.00,50.0\n,10.01,50.1\nA2,10.00,50.0\n,10.01,49.9\n");
    assert_eq!(counts(&p), (2, 0, 0));
    // Row 3 stands under the average, and not under A1. No part is named as its owner.
    let (_, p) = judged("merged-average", &both_may_be_blank(), "serial,bore,length\nA1,10.00,50.0\nAverage,10.00,50.0\n,10.01,\n");
    let said = p.for_every_part.join("\n");
    assert!(counts(&p) == (0, 0, 1) && said.contains("may be of any part: row 3. Write the serial in every row."), "{said}");
}

/// An empty last row, or an empty row between parts that each have their serial, is no reading of anybody.
#[test]
fn an_empty_row_does_not_spoil_a_lot() {
    for (name, csv) in [("last", "serial,bore,length\nA1,10.00,50.0\nA2,10.01,50.0\n,,\n"), ("between", "serial,bore,length\nA1,10.00,50.0\n,,\nA2,10.01,50.0\n,,\n,,\n")] {
        let (_, p) = judged(&format!("empty-{name}"), &both_may_be_blank(), csv);
        assert_eq!(counts(&p), (2, 0, 0), "{name}: {:?}", p.for_every_part);
    }
}

/// The serial is written once for the rows under it. A1 and A3 have two rows, and A2 has one.
#[test]
fn rows_without_a_serial_count_for_the_part_above() {
    let rules = format!("part = \"serial\"\n{BORE}empty = 100\n");
    let (_, p) = judged("under", &rules, "serial,bore\nA1,10.00\n,10.01\nA2,10.00\nA3,10.00\n,10.01\n");
    assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A2"], vec!["A1", "A3"]));
    assert!(p.list[0].why[0].starts_with("it has 1 row, and most parts have 2 or more, counted with the rows without a serial"), "{:?}", p.list[0]);
    // Rows are 2, 1 and 1, so none has too few. Row 4 is empty, and in such a table it may be the second reading of A2.
    let (_, p) = judged("under-empty", &rules, "serial,bore\nA1,10.00\n,10.01\nA2,10.00\n,\nA3,10.00\n");
    assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A2"], vec!["A1", "A3"]));
    assert_eq!((p.list[0].row, p.list[0].why.len()), (3, 1), "{:?}", p.list[0]);
}

/// 3 comes after 5, so row 2 breaks `rises`: A2 is bad. If 5 is the wrong one it is A1, so A1 is not good. 4 comes after 3.
/// From 2 to 9 are 7, more than the 2 that are allowed: A3 is bad and A2 is open. From 1 to 2 and from 9 to 10 is 1.
#[test]
fn the_row_before_a_wrong_step_is_not_good_either() {
    let (_, p) = judged("rises", &format!("part = \"serial\"\n{BORE}[table.column.time]\nrises = true\n"), "serial,bore,time\nA1,10.00,5\nA2,10.00,3\nA3,10.00,4\n");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A2"], vec!["A1"], vec!["A3"]));
    assert_eq!(p.list[1].why, ["row 1: time does not rise from here to row 2, and either of the two may be wrong"]);
    let (_, p) = judged("gap", &format!("part = \"serial\"\n{BORE}[table.column.time]\ngap = 2\n"), "serial,bore,time\nA1,10.00,1\nA2,10.00,2\nA3,10.00,9\nA4,10.00,10\n");
    assert_eq!((of(&p, Answer::Bad), of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A3"], vec!["A2"], vec!["A1", "A4"]));
    // The average of 1 and 2 under the parts is no reading, and it says nothing about A2.
    let (_, p) = judged("rises-average", &format!("part = \"serial\"\n{BORE}[table.column.time]\nrises = true\n"), "serial,bore,time\nA1,10.00,1\nA2,10.00,2\nAverage,10.00,1.5\n");
    assert_eq!(counts(&p), (2, 0, 0));
}

/// Two of four parts have two rows, which is exactly half, and one of two parts has two rows. The larger count is taken in both.
#[test]
fn fewer_rows_also_count_when_half_of_the_parts_have_more() {
    let rules = format!("part = \"serial\"\n{BORE}");
    let (_, p) = judged("half", &rules, "serial,bore\nB1,10.00\nB1,10.01\nB2,10.00\nB2,10.01\nB3,10.00\nB4,10.00\n");
    assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["B3", "B4"], vec!["B1", "B2"]));
    assert_eq!(p.list[0].why, ["it has 1 row, and other parts have 2 or more"]);
    let (_, p) = judged("two", &rules, "serial,bore\nB1,10.00\nB1,10.01\nB2,10.00\n");
    assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["B2"], vec!["B1"]));
}

/// 0.394 in are 10.0076 mm, inside 9.98 to 10.02. As a bare number 0.394 is under 9.98. The limits are not compared, so no part is bad.
#[test]
fn a_limit_in_another_unit_makes_no_part_bad() {
    let (all, p) = judged("inch", &format!("part = \"serial\"\n{BORE}unit = \"mm\"\n"), "serial,bore (in)\nA1,0.394\nA2,0.394\n");
    let failed: Vec<&str> = all.iter().filter(|f| !f.holds && !f.not_checked).map(|f| f.rule.as_str()).collect();
    assert_eq!(failed, ["unit of bore is mm", "bore ≥ 9.98"], "the table is judged as before");
    assert_eq!(counts(&p), (0, 0, 2));
    assert!(p.list.iter().all(|x| x.misses.is_empty() && x.why.len() == 1 && x.why[0].contains("gives the limits of bore in mm and the column is in in")), "{:?}", p.list);
    assert!(!p.printed().join("\n").contains("of the band"), "{:?}", p.printed());
}

/// A1 has one reading and seven blank cells. Five reasons are kept, and 7 - 5 = 2 are counted.
#[test]
fn the_reasons_of_a_part_are_capped_and_the_rest_is_counted() {
    let (_, p) = judged("capped", &format!("part = \"serial\"\n{BORE}"), &format!("serial,bore\nA1,10.00\n{}", "A1,\n".repeat(7)));
    assert_eq!((counts(&p), p.list[0].why.len(), p.list[0].why_more), ((0, 0, 1), 5, 2));
    let said = p.printed().join("\n");
    assert!(said.contains("row 6: bore has no value; and 2 more"), "{said}");
    assert_eq!(p.json("")["list"][0]["why_more"], 2);
}

/// Every check of the table passes in all three: a part column that is misspelled, a part with one row where the other has two, and a
/// blank cell that `empty = 100` allows. Without `part` the exit code is 0 as before, and with it 5. `report` and a pipeline agree.
#[test]
fn a_part_that_is_not_checked_is_no_exit_code_0() {
    let d = folder("lot-open-codes");
    let flow = put(&d, "p.flow", "name = \"p\"\n[[step]]\nname = \"h\"\nholds = \"lot.csv\"\n");
    for (i, (part, csv)) in [("serail", "serial,bore\nA1,10.00\nA2,10.01\n"), ("serial", "serial,bore\nA1,10.00\nA1,10.01\nA2,10.01\n"), ("serial", "serial,bore\nA1,10.00\nA2,\nA3,10.01\n")].into_iter().enumerate() {
        let f = put(&d, "lot.csv", csv);
        for (with, code) in [(String::new(), 0), (format!("part = \"{part}\"\n"), 5)] {
            put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\n{with}{BORE}empty = 100\n"));
            let (got, o, e) = entropy(&d, &["check", &f]);
            assert_eq!(got, code, "{i} {with}: {o}{e}");
            assert_eq!(entropy(&d, &["check", &f, "--json"]).0, code, "{i} {with}");
            let to = d.join(format!("{i}-{code}.html")).to_string_lossy().into_owned();
            assert_eq!(entropy(&d, &["report", &f, "--to", &to]).0, code, "{i} {with}");
            let (got, o, e) = entropy(&d, &["flow", &flow]);
            assert_eq!(got, i32::from(code != 0), "{i} {with}: {o}{e}");
        }
    }
}

/// n/a in place of the bore, in a row without a serial. Somebody wrote it, so the reading of A1 or of A2 is missing and neither is good.
#[test]
fn a_written_na_without_a_serial_is_no_empty_row() {
    let rules = format!("part = \"serial\"\n{BORE}empty = 100\n");
    for (i, word) in ["n/a", "N/A", "#N/A"].into_iter().enumerate() {
        let (all, p) = judged(&format!("na-{i}"), &rules, &format!("serial,bore\nA1,10.00\n,{word}\nA2,10.00\n"));
        assert!(all.iter().all(|f| f.holds), "{word}: {all:?}");
        assert_eq!(counts(&p), (0, 0, 2), "{word}");
        assert!(p.for_every_part.join(" ").contains("may be of any part: row 2."), "{word}: {:?}", p.for_every_part);
        // The same with the serial in every row: only that part is open.
        let (_, p) = judged(&format!("na-own-{i}"), &rules, &format!("serial,bore\nA1,10.00\nA1,{word}\nA2,10.00\nA2,10.01\n"));
        assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A1"], vec!["A2"]), "{word}");
    }
    // In the last row, and in a column of numbers without a rule.
    let (_, p) = judged("na-last", &rules, "serial,bore\nA1,10.00\nA2,10.00\n,n/a\n");
    assert_eq!(counts(&p), (0, 0, 2));
    let (_, p) = judged("na-beside", &rules, "serial,bore,temp\nA1,10.00,20\n,,n/a\nA2,10.00,21\n");
    assert_eq!(counts(&p), (0, 0, 2));
    // A remark column that says n/a in an empty row is no reading, as before.
    let (_, p) = judged("na-note", &rules, "serial,bore,temp,note\nA1,10.00,20,ok\n,,,n/a\nA2,10.00,21,ok\n");
    assert_eq!((counts(&p), p.empty_rows.as_slice()), ((2, 0, 0), [1].as_slice()));
}

/// The same in a table of words alone, on the command line: n/a, and null, which says that a reading went wrong.
#[test]
fn a_written_word_for_nothing_is_seen_in_a_table_of_words() {
    let d = folder("lot-na-words");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\npart = \"serial\"\n[table.column.result]\none_of = [\"ok\"]\nempty = 100\n");
    for (cell, code, said) in [("n/a", 5, "0 of 2 parts good, 0 bad, 2 not checked."), ("null", 5, "0 of 2 parts good, 0 bad, 2 not checked."), ("", 0, "2 of 2 parts good, 0 bad, 0 not checked.")] {
        let f = put(&d, "lot.csv", &format!("serial,result\nA1,ok\n,{cell}\nA2,ok\n"));
        let (got, o, e) = entropy(&d, &["check", &f]);
        assert!(got == code && o.contains(said), "{cell}: {got} {o}{e}");
    }
}

/// One table of words with one set of checks, read by `entropy check` and read by the window. The parts, and each finding.
type Told = (usize, Vec<usize>, Vec<(String, bool, bool, Vec<usize>)>, Vec<(String, Answer)>);

fn both_readers(name: &str, under: &str, csv: &str) -> [Told; 2] {
    let d = folder(&format!("lot-both-{name}"));
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\n{under}"));
    put(&d, "lot.csv", csv);
    let window = |f: &std::path::Path| entropy::lists::read_any("lot.csv", &std::fs::read(f).unwrap());
    let told = |s: entropy::sheet::Sheet| -> Told {
        let l = rules::file_looked(&d.join("lot.csv"), |_: &std::path::Path| Ok(s.clone())).unwrap();
        let findings = l.findings.into_iter().map(|f| (f.rule, f.holds, f.not_checked, f.rows)).collect();
        let parts = l.parts.into_iter().flat_map(|p| p.1.list).map(|p| (p.part, p.result)).collect();
        (s.rows, s.empty_lines.clone(), findings, parts)
    };
    [told(rules::read_words(&d.join("lot.csv")).unwrap()), told(window(&d.join("lot.csv")).unwrap())]
}

/// Tables of words. In the first, A1 has two rows, and row 4 is empty: it may be the second reading of A2. The window left that row out, and
/// A2 was good there. In the second and third a cell of three is empty, and `empty` does not allow it. In the last, lines 4 and 5 are what
/// Excel saves for empty rows that it formatted: they are no rows, as in a table with numbers, and are named.
#[test]
fn an_empty_row_of_a_table_of_words_is_the_same_in_the_window_and_in_check() {
    let result = "[table.column.result]\none_of = [\"PASS\"]\n";
    let [check, window] = both_readers("merged", &format!("part = \"serial\"\n{result}empty = 100\n"), "serial,result\nA1,PASS\n,PASS\nA2,PASS\n,\nA3,PASS\n");
    assert_eq!(check, window);
    assert_eq!(window.0, 5);
    let open: Vec<&str> = window.3.iter().filter(|p| p.1 != Answer::Good).map(|p| p.0.as_str()).collect();
    assert_eq!(open, ["A2"]);
    for (name, csv, row) in [("plain", "serial,result\nA1,PASS\n,\nA2,PASS\n", 1), ("one", "result\nPASS\n\nPASS\n", 1)] {
        let [check, window] = both_readers(name, result, csv);
        assert_eq!(check, window, "{name}");
        assert!(window.0 == 3 && window.2.iter().any(|f| !f.1 && f.2 && f.3 == [row]), "{name}: {window:?}");
    }
    let [check, window] = both_readers("below", &format!("part = \"serial\"\n{result}"), "serial,result\nA1,PASS\nA2,PASS\n,\n,\n");
    assert_eq!(check, window);
    assert!((window.0, window.1.as_slice()) == (2, [4, 5].as_slice()) && window.2.iter().all(|f| f.1), "{window:?}");
}

/// A pipeline step with `holds` on a table of words was refused with "no table with numbers", and `entropy check` read the same file.
#[test]
fn a_pipeline_and_check_read_one_table_of_words() {
    let d = folder("lot-flow-words");
    let flow = put(&d, "p.flow", "name = \"p\"\n[[step]]\nname = \"h\"\nholds = \"lot.csv\"\n");
    put(&d, "checks.toml", "[[table]]\nfiles = \"lot.csv\"\n[table.column.result]\none_of = [\"PASS\"]\n");
    for (word, code) in [("PASS", 0), ("FAIL", 1)] {
        let f = put(&d, "lot.csv", &format!("serial,result\nA1,PASS\nA2,{word}\n"));
        let (got, o, e) = entropy(&d, &["check", &f]);
        assert_eq!(got, code, "{word}: {o}{e}");
        let (got, o, e) = entropy(&d, &["flow", &flow]);
        assert_eq!(got, code, "{word}: {o}{e}");
        assert!(!format!("{o}{e}").contains("no table with numbers"), "{word}: {o}{e}");
    }
}

/// Time falls from 5 to 3 between A1 and A2, and only the average is between them. 1 comes after 5, so the table fails at the average, and
/// 3 comes after 1. From 1 to 5 are 4, more than the 2 that are allowed: from 1 to 3 and from 3 to 5 are 2 each, so the table passes.
#[test]
fn a_row_of_results_hides_no_step_between_two_parts() {
    let rules = |rule: &str| format!("part = \"serial\"\n{BORE}[table.column.time]\n{rule}\n");
    let (all, p) = judged("across-rises", &rules("rises = true"), "serial,bore,time\nA1,10.00,5\nAverage,10.00,1\nA2,10.00,3\n");
    assert!(all.iter().any(|f| f.rule == "time rises" && !f.holds && f.rows == [1]), "{all:?}");
    assert_eq!(counts(&p), (0, 0, 2));
    let why = |p: &Parts, part: &str| p.list.iter().find(|x| x.part == part).unwrap().why.clone();
    assert_eq!(why(&p, "A1"), ["row 1: time does not rise from here to row 3, with only rows of results between them, and either of the two may be wrong"]);
    assert_eq!(why(&p, "A2"), ["row 3: time does not rise from row 1 to here, with only rows of results between them, and either of the two may be wrong"]);
    let (all, p) = judged("across-gap", &rules("gap = 2"), "serial,bore,time\nA1,10.00,1\nAverage,10.00,3\nA2,10.00,5\nA3,10.00,6\n");
    assert!(all.iter().all(|f| f.holds), "{all:?}");
    assert_eq!((of(&p, Answer::NotChecked), of(&p, Answer::Good)), (vec!["A1", "A2"], vec!["A3"]));
    // A row without a serial before the average: 5 may be the wrong one, and it may be of any part.
    let (_, p) = judged("across-nameless", &rules("rises = true"), "serial,bore,time\nA1,10.00,1\n,10.00,5\nAverage,10.00,2\nA2,10.00,3\nA3,10.00,4\n");
    assert_eq!(p.count(Answer::Good), 0, "{:?}", p.list);
    // 1, 2, 3, 4 rise over an average that has no time, and with one that fits between them. Nothing is hurt.
    for (name, average) in [("blank", ""), ("fits", "2.5")] {
        let (all, p) = judged(&format!("across-{name}"), &rules("rises = true\nempty = 100"), &format!("serial,bore,time\nA1,10.00,1\nA2,10.00,2\nAverage,10.00,{average}\nA3,10.00,3\nA4,10.00,4\n"));
        assert!(all.iter().all(|f| f.holds) && counts(&p) == (4, 0, 0), "{name}: {all:?} {:?}", p.list);
    }
}

/// Rows 2, 4 and 5 have nothing in them. The answer stays, and the notes name each of them, on the page too.
#[test]
fn every_empty_row_is_named_by_its_number() {
    let csv = "serial,bore\nA1,10.00\n,\nA2,10.01\n,\n,\nA3,10.00\n";
    let rules = format!("part = \"serial\"\n{BORE}empty = 100\n");
    let (_, p) = judged("named", &rules, csv);
    assert_eq!((counts(&p), p.empty_rows.as_slice()), ((3, 0, 0), [1, 3, 4].as_slice()));
    let said = p.notes().join("\n");
    assert!(said.contains("Rows without a value in serial are not parts: rows 2, 4, 5. Rows 2, 4, 5 have no reading, so one may be missing there."), "{said}");
    let d = folder("lot-named-report");
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"lot.csv\"\n{rules}"));
    let f = put(&d, "lot.csv", csv);
    let to = d.join("lot.html").to_string_lossy().into_owned();
    assert_eq!(entropy(&d, &["report", &f, "--to", &to]).0, 0);
    let page = std::fs::read_to_string(&to).unwrap();
    assert!(page.contains("Rows 2, 4, 5 have no reading, so one may be missing there."), "{page}");
    // Every second row of 50 is empty: 25 rows, of which 20 are named.
    let many: String = (1..=25).map(|i| format!("S{i},10.00\n,\n")).collect::<String>() + "S26,10.00\n";
    let (_, p) = judged("named-many", &rules, &format!("serial,bore\n{many}"));
    let said = p.notes().join("\n");
    assert!(said.contains("36, 38, 40 and 5 more have no reading") && !said.contains("42"), "{said}");
}

/// A line of tabs alone, a line of separators under the last row, and an empty row of a workbook are no rows of the table. Lines count from
/// the top of the file: the names are line 1, A1 is line 2 and the empty one line 3.
#[test]
fn an_empty_line_that_is_no_row_is_named_too() {
    let rules = format!("part = \"serial\"\n{BORE}empty = 100\n");
    for (name, csv, line) in [("tabs", "serial\tbore\nA1\t10.00\n\t\nA2\t10.01\n", 3), ("last", "serial,bore\nA1,10.00\nA2,10.01\n,\n", 4), ("last-tabs", "serial\tbore\nA1\t10.00\nA2\t10.01\n\t\n", 4)] {
        let (_, p) = judged(&format!("lines-{name}"), &rules, csv);
        assert_eq!((counts(&p), p.empty_lines.as_slice()), ((2, 0, 0), [line].as_slice()), "{name}");
        let said = p.notes().join("\n");
        assert!(said.contains(&format!("Empty lines of the file, not read as rows: line {line}, counted from the top of the file. A reading may be missing there.")), "{name}: {said}");
    }
    // The reader of workbooks leaves such a row out. It reads this text in the same way.
    let book = entropy::workbook::Book::read("lot.csv", b"serial,bore\nA1,10.00\n,\n,\nA2,10.01\n").unwrap();
    let s = entropy::lists::table(&book.pages[0]);
    assert_eq!((s.rows, s.empty_lines.as_slice()), (2, [3, 4].as_slice()));
    // A file without such a line has nothing to say.
    let (_, p) = judged("lines-none", &rules, "serial,bore\nA1,10.00\nA2,10.01\n");
    assert_eq!(p.notes(), ["A part is one value of the column serial."]);
}

/// The names are row 1, A1 is row 2, and a damaged file says that A2 is row 4294967295. An Excel sheet has 1048576 rows, so no more
/// empty lines than that are kept. The first of them is row 3.
#[test]
fn a_row_number_far_past_a_sheet_keeps_no_more_lines_than_a_sheet_has() {
    use entropy::workbook::{Page, Row, Value};
    let row = |at: u32, a: &str, b: &str| Row { at, hidden: false, formulas: vec![], cells: vec![(0, Value::Text(a.into())), (1, Value::Text(b.into()))] };
    let p = Page { rows: vec![row(1, "serial", "bore"), row(2, "A1", "10.00"), row(u32::MAX, "A2", "10.01")], ..Page::default() };
    let s = entropy::lists::table(&p);
    assert_eq!((s.empty_lines.len(), s.empty_lines.first()), (1_048_576, Some(&3)));
}

/// Max is 10.05, which is 0.03 over 10.02. It may be the largest value or a part with that name, and the first line has to say it.
#[test]
fn a_result_past_a_limit_is_said_in_the_first_line() {
    let rules = format!("part = \"serial\"\n{BORE}");
    let (_, p) = judged("max", &rules, "serial,bore\nA1,10.00\nMax,10.05\n");
    assert_eq!(p.line(), "The table fails its checks. 1 of 1 part good, 0 bad, 0 not checked. Row 2 (Max) does not meet a rule and is not counted as a part.");
    assert!(p.printed()[0] == p.line() && p.json("")["line"] == p.line());
    // With a bad part the count shows that the table fails, and the row is named all the same.
    let (_, p) = judged("max-bad", &rules, "serial,bore\nA1,10.05\nA2,10.00\nMax,10.05\nUSL,10.02\nRange,0.05\n");
    assert_eq!(p.line(), "1 of 2 parts good, 1 bad, 0 not checked. Row 3 (Max) and 1 more do not meet a rule and are not counted as parts.");
    // Results inside the limits change nothing.
    let (_, p) = judged("max-good", &rules, "serial,bore\nA1,10.00\nMax,10.00\n");
    assert_eq!(p.line(), "1 of 1 part good, 0 bad, 0 not checked.");
}

/// `entropy report` with a fit that cannot be made: the sentence about it is no file.
#[test]
fn a_fit_that_cannot_be_made_is_not_called_a_file_that_was_not_read() {
    let d = folder("lot-no-fit");
    let f = put(&d, "one.csv", "x,y\n1,2\n2,4\n");
    let to = d.join("one.html").to_string_lossy().into_owned();
    let (code, o, e) = entropy(&d, &["report", &f, "--to", &to, "--fit", "x,y"]);
    assert_eq!(code, 5, "{o}{e}");
    let page = std::fs::read_to_string(&to).unwrap();
    assert!(page.contains("<td>Not read or compared</td><td>the fit of y over x</td>") && !page.contains("File not read"), "{page}");
}
