//! Faults that a read of the code found in the judging commands, each with its input and the answer worked by hand.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// Two serials of 16 digits are two units: one passed and one failed, so the yield is 1 of 2 both first and final.
#[test]
fn hunt_long_serials_are_not_merged() {
    let d = folder("hunt-serial");
    let t = put(&d, "t.csv", "serial,result\n2026122300000001,pass\n2026122300000002,fail\n");
    let (code, out, err) = entropy(&d, &["yield", &t, "--serial", "serial", "--result", "result"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2). Final yield 50.0 % (1)."), "{out}");
    // Numbers with a part after the point are told apart too: lot 20261223, units 1 and 2.
    let p = put(&d, "p.csv", "serial,result\n20261223.1,pass\n20261223.2,fail\n");
    let (code, out, err) = entropy(&d, &["yield", &p, "--serial", "serial", "--result", "result"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2)."), "{out}");
    put(&d, "checks.toml", "[[table]]\nfiles = \"t.csv\"\n[table.column.serial]\nunique = true\n");
    let (code, out, err) = entropy(&d, &["check", &t]);
    assert_eq!(code, 0, "{out}{err}");
}

/// 007 failed and 7 passed: two units, one of each, 50 % first and final. They were one unit that passed its retest: 0 % and
/// 100 %. The same with 1E3 and 1000, with the parts of a gauge study, and with the units of a paired test.
#[test]
fn hunt_serials_are_told_apart_as_they_are_written() {
    let d = folder("hunt-names");
    for (name, a, b) in [("zero.csv", "007", "7"), ("power.csv", "1E3", "1000"), ("part.csv", "1.1", "1.10")] {
        let t = put(&d, name, &format!("serial,result\n{a},fail\n{b},pass\n"));
        let (code, out, err) = entropy(&d, &["yield", &t, "--serial", "serial", "--result", "result"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("2 units. First pass yield 50.0 % (1 of 2). Final yield 50.0 % (1)."), "{out}");
    }
    // Each unit once before and once after: 007 twice before was "more than one row".
    let p = put(&d, "p.csv", "unit,when,v\n007,before,1\n7,before,2\n8,before,3\n007,after,2\n7,after,4\n8,after,3.5\n");
    let (_, out, err) = entropy(&d, &["paired", &p, "--unit", "unit", "--when", "when", "--value", "v"]);
    assert!(!format!("{out}{err}").contains("more than one row"), "{out}{err}");
    // Two parts, two operators, two readings each: 007 and 7 were one part with four.
    let mut text = String::from("part,op,value\n");
    for (i, (part, op)) in [("007", "ann"), ("007", "bob"), ("7", "ann"), ("7", "bob")].iter().enumerate() {
        (0..2).for_each(|k| text += &format!("{part},{op},{}\n", 10. + i as f64 + 0.1 * f64::from(k)));
    }
    let g = put(&d, "g.csv", &text);
    let (_, out, err) = entropy(&d, &["grr", &g, "--part", "part", "--operator", "op", "--value", "value"]);
    assert!(out.contains("2 parts"), "{out}{err}");
}

/// Nanoseconds since 1970 in a Parquet file, 100 apart. Near 1.77e18 a number holds multiples of 256, so the four are not four numbers.
/// The column was words, with no time axis and no rule. It rises, no gap is over 100, no value stands twice, and each is shown with
/// its digits.
#[test]
fn hunt_nanoseconds_of_a_typed_file_are_numbers() {
    let d = folder("hunt-nanos");
    let t = |i: i64| 1_766_534_400_123_456_789 + 100 * i;
    let rows: String = (0..4).map(|i| format!("{},{}.5\n", t(i), i)).collect();
    let l = quarter_query::Lake::new().unwrap();
    l.add(std::path::Path::new(&put(&d, "t.csv", &format!("t,x\n{rows}")))).unwrap();
    let to = d.join("t.parquet");
    l.write("select * from t order by t", &to).unwrap();
    let s = entropy::rules::read(&to).unwrap();
    assert!(s.columns[0].numbers().is_some() && s.along() == Some(0));
    assert_eq!((0..4).map(|i| s.shown(&s.columns[0], i)).collect::<Vec<_>>(), (0..4).map(|i| t(i).to_string()).collect::<Vec<_>>());
    let held = |rules: &str| {
        let r = entropy::rules::Rules::read(&format!("[[table]]\nfiles = \"t.parquet\"\n[table.column.t]\n{rules}\n")).unwrap();
        let f = entropy::rules::check(&r.tables[0], &s);
        (f.iter().all(|f| f.holds), f.iter().any(|f| f.not_checked))
    };
    assert_eq!(held("rises = true\ngap = 100\nunique = true\nleast = 0"), (true, false));
    assert_eq!(held("gap = 99"), (false, false));
    // The limit is read as the number that the last value is rounded to: on which side it lies is not known.
    assert_eq!(held(&format!("most = {}", t(3))), (false, true));
}

/// Lot 007 has 1, 2, 3 and lot 7 has 11, 12, 13: two boxes with the medians 2 and 12, and two groups of spreads. They were one of six
/// values. 20.5 and 20.50 degrees are one group.
#[test]
fn hunt_groups_are_told_apart_as_codes() {
    use entropy::sheet::Sheet;
    let text = "lot,x\n007,1\n007,2\n007,3\n7,11\n7,12\n7,13\n";
    let s = Sheet::read(text.as_bytes()).unwrap();
    let p = entropy::boxplot::boxplot(&s, 1, Some(0)).unwrap();
    assert_eq!(p.boxes.iter().map(|b| (b.name.as_str(), b.n, b.median)).collect::<Vec<_>>(), [("007", 3, 2.), ("7", 3, 12.)]);
    let d = folder("hunt-groups");
    let (_, out, err) = entropy(&d, &["spreads", &put(&d, "t.csv", text), "x", "--by", "lot"]);
    assert!(out.contains("007 ") && out.matches(" 3 values").count() == 2, "{out}{err}");
    let s = Sheet::read(b"deg,x\n20.5,1\n20.50,2\n21.0,3\n").unwrap();
    assert_eq!(entropy::bars::categories(&s, 0, 9, "chart").unwrap().names, ["", "20.5", "21"]);
}

/// Above 9007199254740992 a number is not kept to the last digit: 20261223000000001 and ...002 are read as one number.
/// Such serials are not counted, and the words say what to do.
#[test]
fn hunt_serials_too_long_to_keep_are_refused() {
    let d = folder("hunt-toolong");
    let t = put(&d, "t.csv", "serial,result\n20261223000000001,pass\n20261223000000002,fail\n");
    let (code, out, err) = entropy(&d, &["yield", &t, "--serial", "serial", "--result", "result"]);
    let said = format!("{out}{err}");
    assert!(code == 2 || code == 5, "{code}: {said}");
    assert!(said.contains("too long to tell apart") && !said.contains("1 units"), "{said}");
    put(&d, "checks.toml", "[[table]]\nfiles = \"t.csv\"\n[table.column.serial]\nunique = true\n");
    let (code, out, err) = entropy(&d, &["check", &t]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("too long to tell apart"), "{out}");
    let g = put(&d, "g.csv", "part,op,value\n20261223000000001,ann,1\n20261223000000002,ann,2\n");
    let (code, out, err) = entropy(&d, &["grr", &g, "--part", "part", "--operator", "op", "--value", "value"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("too long to tell apart"), "{out}");
}

/// 1.1, 1.2 and 1.3 V against a most of 40 mV. 1.2 V is 1200 mV, so no command may pass it.
#[test]
fn hunt_a_limit_in_another_unit_is_not_compared() {
    let d = folder("hunt-unit");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.ripple]\nunit = \"mV\"\nmost = 40\ntarget = 1200\nfit_residual = 5\n");
    let rows: String = (0..30).map(|i| format!("{}\n", ["1.1", "1.2", "1.3"][i % 3])).collect();
    let r = put(&d, "r.csv", &format!("ripple (V)\n{rows}"));
    let line: String = (1..=30).map(|i| format!("{i},{}\n", 0.1 * f64::from(i) + if i % 2 == 0 { 0.001 } else { -0.001 })).collect();
    let f = put(&d, "f.csv", &format!("t,ripple (V)\n{line}"));
    let runs: [&[&str]; 4] = [&["capability", &r, "ripple"], &["mean", &r, "ripple"], &["hist", &r, "ripple"], &["fitcheck", &f, "t", "ripple"]];
    for run in runs {
        let (code, out, err) = entropy(&d, run);
        assert_eq!(code, 5, "{run:?}: {out}{err}");
        assert!(out.contains("Not checked") && out.contains("in mV") && out.contains("in V") && !out.contains("PASS"), "{run:?}: {out}");
    }
    // A limit that is typed is in the unit of the column: Cpk = (2 - 1.2) / (3 x 0.11617) = 2.3, and it is judged.
    let (code, out, err) = entropy(&d, &["capability", &r, "ripple", "--most", "2"]);
    assert_eq!(code, 0, "{out}{err}");
}

/// x = 4.91, 4.92, 4.93 ten times, limits 4.9 and 5.1 in the checks. The average moving range is 0.38 / 29, so sigma within
/// is 0.011617. With the most typed as 5.2 the least still holds: Cpk = 0.02 / 0.03485 = 0.574, FAIL.
#[test]
fn hunt_one_typed_limit_keeps_the_other_from_the_checks() {
    let d = folder("hunt-side");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.x]\nleast = 4.9\nmost = 5.1\n");
    let rows: String = (0..30).map(|i| format!("{}\n", ["4.91", "4.92", "4.93"][i % 3])).collect();
    let f = put(&d, "f.csv", &format!("x\n{rows}"));
    let (code, out, err) = entropy(&d, &["capability", &f, "x", "--most", "5.2"]);
    assert_eq!(code, 1, "{out}{err}");
    near(field(&out, "Cpk"), 0.574, 0.001, "Cpk with 4.9 and 5.2");
    assert!(out.contains("Limits from"), "{out}");
    // And the other way round: with the least typed as 4.0 the most is 5.1, Cpk = 0.18 / 0.03485 = 5.165.
    let (code, out, err) = entropy(&d, &["capability", &f, "x", "--least", "4.0"]);
    assert_eq!(code, 0, "{out}{err}");
    near(field(&out, "Cpk"), 5.165, 0.001, "Cpk with 4.0 and 5.1");
    let h = put(&d, "h.csv", &format!("x\n{rows}4.85\n"));
    let (code, out, err) = entropy(&d, &["hist", &h, "x", "--usl", "5.2"]);
    assert_eq!(code, 3, "{out}{err}");
    assert!(out.contains("below the lower limit 4.9: 1 of 31") && out.contains("above the upper limit 5.2: 0 of 31"), "{out}");
}

/// Rows 26 to 30 of y read OVLD. The fit sees 25 points and cannot pass for the rest.
#[test]
fn hunt_a_fit_over_rows_that_are_not_numbers_is_not_passed() {
    let d = folder("hunt-fit");
    let mut t: String = (1..=25).map(|i| format!("{i},{}\n", 2. * f64::from(i) + if i % 2 == 0 { 0.1 } else { -0.1 })).collect();
    (26..=30).for_each(|i| t += &format!("{i},OVLD\n"));
    let f = put(&d, "f.csv", &format!("x,y\n{t}"));
    let (code, out, err) = entropy(&d, &["fitcheck", &f, "x", "y", "--r2", "0.99"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("Not checked") && out.contains("5 rows") && out.contains("26, 27, 28, 29, 30") && !out.contains("PASS"), "{out}");
    // A miss is a miss whatever else was not read.
    let (code, out, err) = entropy(&d, &["fitcheck", &f, "x", "y", "--r2", "0.99999999"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("26, 27, 28, 29, 30"), "{out}");
}

/// Twenty readings that go 10.0, 10.1 and four cells that read OVLD. Nothing breaks a rule on the twenty, and the four were
/// not looked at, so it is Not checked. A break that is seen is still a break.
#[test]
fn hunt_a_control_chart_with_cells_left_out_is_not_passed() {
    let d = folder("hunt-control");
    let mut n = 0;
    let rows: String = (1..=24).map(|i| if i % 6 == 0 { "OVLD\n".to_string() } else { n += 1; format!("{}\n", if n % 2 == 0 { "10.1" } else { "10.0" }) }).collect();
    let f = put(&d, "f.csv", &format!("x\n{rows}"));
    let (code, out, err) = entropy(&d, &["control", &f, "x"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.starts_with("Not checked: 4 of 24 rows"), "{out}");
    let (code, out, _) = entropy(&d, &["control", &f, "x", "--json"]);
    assert_eq!(code, 5, "{out}");
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(j["first_line"].as_str().unwrap().starts_with("Not checked"), "{out}");
    let b = put(&d, "b.csv", &format!("x\n{rows}30\n"));
    let (code, out, err) = entropy(&d, &["control", &b, "x"]);
    assert_eq!(code, 1, "{out}{err}");
}

/// Five subgroups of 5 (9, 9.5, 10, 10.5, 11) and one of 2 (9.5, 10.5). Pooled s = sqrt(13 / 21) = 0.78680, c4(22) =
/// 0.98817, sigma = 0.79622. The upper limit is 10 + 3 sigma / sqrt(5) = 11.068 for 5 values and 10 + 3 sigma / sqrt(2) =
/// 11.689 for 2, and both are said.
#[test]
fn hunt_control_limits_are_said_for_each_subgroup_size() {
    let d = folder("hunt-sizes");
    let mut t = String::from("x,lot\n");
    for lot in ["A", "B", "C", "D", "E"] {
        ["9", "9.5", "10", "10.5", "11"].iter().for_each(|v| t += &format!("{v},{lot}\n"));
    }
    t += "9.5,F\n10.5,F\n";
    let f = put(&d, "s.csv", &t);
    let (code, out, err) = entropy(&d, &["control", &f, "x", "--by", "lot"]);
    assert_eq!(code, 0, "{out}{err}");
    let line = out.lines().find(|l| l.trim_start().starts_with("X-bar: upper limit")).unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("11.689") && line.contains("(n = 2)") && line.contains("11.068") && line.contains("(n = 5)"), "{line}");
    assert!(out.contains("differ in size"), "{out}");
}

/// A checks.toml without its last line end is not used. Each command that would have taken a limit from it says so.
#[test]
fn hunt_checks_that_cannot_be_used_are_said() {
    let d = folder("hunt-cutchecks");
    let x = put(&d, "x.csv", &format!("t,x\n{}", (1..=9).map(|i| format!("{i},{i}\n")).collect::<String>()));
    let runs: [&[&str]; 4] = [&["capability", &x, "x"], &["mean", &x, "x"], &["hist", &x, "x"], &["fitcheck", &x, "t", "x"]];
    for (checks, why) in [("[[table]]\nfiles = \"*.csv\"\n[table.column.x]\nmost = 5", "line end"), ("[[table]]\nfiles = \"*.csv\"\n[table.column.x]\nmost = = 5\n", "line 4")] {
        put(&d, "checks.toml", checks);
        for run in runs {
            let (code, out, err) = entropy(&d, run);
            assert_eq!(code, 5, "{run:?}: {out}{err}");
            assert!(out.contains("Not checked") && out.contains("checks.toml") && out.contains(why), "{run:?}: {out}{err}");
        }
    }
    // Limits that are all typed need no checks.
    let (code, out, err) = entropy(&d, &["hist", &x, "x", "--lsl", "0", "--usl", "10"]);
    assert_eq!(code, 0, "{out}{err}");
}

/// Twenty readings near 10 and one of 60. With the 60 left out by `outliers --to`, a chart of the rest is not a pass.
#[test]
fn hunt_a_control_chart_of_a_cleaned_table_is_not_passed() {
    let d = folder("hunt-cleaned");
    let rows: String = (0..20).map(|i| if i % 2 == 0 { "10.0\n" } else { "10.1\n" }).collect();
    let f = put(&d, "r.csv", &format!("x\n{rows}60\n"));
    let c = d.join("clean.csv").to_string_lossy().into_owned();
    let (code, out, err) = entropy(&d, &["outliers", &f, "x", "--to", &c]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = entropy(&d, &["control", &c, "x"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("Not checked") && !out.contains("No point breaks"), "{out}");
}
