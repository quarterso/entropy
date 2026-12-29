//! Control limits that are held: they come from the first rows, from the rows before a date, or from a file, and the later readings
//! are judged against them.
//!
//! Every limit here is worked out by hand from readings 10, 12, 10, 12 ...: the mean is 11 and every moving range is 2, so the spread
//! within is 2 / 1.128 = 1.773050, the upper limit 11 + 3 x 1.773050 = 16.319149 and the lower 5.680851. The moving range has its
//! upper limit at (1.128 + 3 x 0.853) x 1.773050 = 6.537234. d2 = 1.128 and d3 = 0.853 are those of the NIST/SEMATECH e-Handbook, 6.3.2.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::capability::Within;
use entropy::control::{control, control_against, control_with};
use entropy::held::Limits;

fn steady(n: usize) -> Vec<f64> {
    (0..n).map(|i| if i % 2 == 0 { 10. } else { 12. }).collect()
}

fn file(v: &[f64]) -> String {
    std::iter::once("id,x\n".to_string()).chain(v.iter().enumerate().map(|(i, x)| if x.is_finite() { format!("{},{x}\n", i + 1) } else { format!("{},\n", i + 1) })).collect()
}

fn run(d: &std::path::Path, name: &str, v: &[f64], extra: &[&str]) -> (i32, String, String) {
    let f = put(d, name, &file(v));
    entropy(d, &[&["control", f.as_str(), "x"][..], extra].concat())
}

#[test]
fn the_limits_are_those_worked_out_by_hand_and_good_readings_pass() {
    let d = folder("held-good");
    // The later readings swing by 6, so limits from all the rows would be other ones.
    let mut v = steady(20);
    v.extend([14., 8., 14., 8., 10., 12.]);
    let (code, o, e) = run(&d, "a.csv", &v, &["--first", "20"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "Individuals: centre"), 11., 1e-9, "centre");
    near(field(&o, "Individuals: upper limit"), 16.319149, 1e-3, "upper");
    near(field(&o, "Individuals: lower limit"), 5.680851, 1e-3, "lower");
    near(field(&o, "Moving range: upper limit"), 6.537234, 1e-3, "moving range");
    assert!(o.starts_with("PASS. None of 6 readings from row 21 on breaks a run rule of the limits from the first 20 rows."), "{o}");
    // Without held limits the same file answers as it did before, with other limits.
    let (_, o, _) = run(&d, "a.csv", &v, &[]);
    assert!(o.starts_with("No point breaks a run rule.") && !o.contains("PASS") && field(&o, "Individuals: upper limit") > 16.4, "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// 16.32 is 3.0005 sigma above the centre line and 16.31 is 2.9948.
#[test]
fn a_reading_just_beyond_the_held_limit_fails_and_one_just_inside_passes() {
    let d = folder("held-edge");
    let with = |x: f64| { let mut v = steady(40); v.extend([x, 12., 10., 12.]); v };
    let (code, o, e) = run(&d, "over.csv", &with(16.32), &["--first", "20"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.starts_with("FAIL. 1 of 24 readings from row 21 on breaks a run rule of the limits from the first 20 rows. First: row 41, beyond 3 sigma."), "{o}");
    let (code, o, _) = run(&d, "under.csv", &with(16.31), &["--first", "20"]);
    assert_eq!(code, 0, "{o}");
    assert!(o.starts_with("PASS."), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// The held limits are bit for bit those of a chart of the first rows alone, and no later reading moves them.
#[test]
fn later_readings_never_move_the_limits() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
    for case in 0..100 {
        let k = 20 + (next() * 40.) as usize;
        let mut v: Vec<f64> = (0..k).map(|_| 50. + next()).collect();
        let alone = control(&v, None, &[]).unwrap();
        for scale in [1., 1000.] {
            v.truncate(k);
            v.extend((0..15).map(|_| 50. + scale * next()));
            let held = control_against(&v, None, &[], Limits::of(&alone, "the first rows".into()), k).unwrap();
            assert_eq!(held.sigma, alone.sigma, "case {case}");
            for (a, b) in held.panels.iter().zip(&alone.panels) {
                assert_eq!((a.center[0], a.ucl[0], a.lcl[0]), (b.center[0], b.ucl[0], b.lcl[0]), "case {case}");
                assert!(a.ucl.iter().all(|x| *x == a.ucl[0]) && a.ucl.len() == v.len(), "case {case}");
            }
            assert!(held.hits.iter().all(|h| held.points[h.point].row > k), "case {case}: only later readings are judged");
        }
    }
}

/// A 20 stands among the 25 first rows. Their mean is 11.36, the mean moving range 60 / 24 = 2.5 and the spread 2.216312, so row 11 is
/// 3.898 sigma out. Limits from such rows are too wide, so nothing passes on them. A reading beyond even those fails.
#[test]
fn nothing_passes_on_limits_from_rows_that_were_not_stable() {
    let d = folder("held-base");
    let mut v = steady(25);
    v[10] = 20.;
    v.extend(steady(10));
    let (code, o, _) = run(&d, "a.csv", &v, &["--first", "25"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.starts_with("Not checked: the rows that give the limits are not stable themselves: row 11, beyond 3 sigma") && !o.contains("PASS"), "{o}");
    v.push(40.);
    let (code, o, _) = run(&d, "b.csv", &v, &["--first", "25"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.starts_with("FAIL.") && o.contains("row 36, beyond 3 sigma") && o.contains("The limits are in doubt too"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn what_cannot_give_limits_is_not_checked_with_the_reason() {
    let d = folder("held-not");
    let v = steady(40);
    for (first, why) in [("19", "the limits come from 19 readings, and 20 are the least"), ("40", "no row is left to judge"), ("400", "no row is left to judge")] {
        let (code, o, e) = run(&d, "a.csv", &v, &["--first", first]);
        assert!(code == 5 && o.contains(why) && !o.contains("PASS"), "{first}: {code} {o}{e}");
    }
    // Readings that are all equal give no limits, and no later reading fails on limits of nothing.
    let mut flat = vec![5.; 25];
    flat.extend([5., 6., 5.]);
    let (code, o, _) = run(&d, "flat.csv", &flat, &["--first", "25"]);
    assert!(code == 5 && o.contains("do not vary"), "{o}");
    // A wrong call is told, and never read as something else.
    for bad in [&["--first", "0"][..], &["--first", "ten"], &["--first", "20", "--before", "2026-01-01"], &["--dates", "id"], &["--before", "25"]] {
        let (code, o, e) = run(&d, "a.csv", &v, bad);
        assert!(code == 2 && !o.contains("PASS"), "{bad:?}: {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// An empty cell among the first rows, and one among the later ones. Both hold back the PASS until a person says why.
#[test]
fn a_hole_is_not_passed_over() {
    let d = folder("held-hole");
    for hole in [6, 30] {
        let mut v = steady(40);
        v[hole] = f64::NAN;
        let (code, o, _) = run(&d, "a.csv", &v, &["--first", "24"]);
        assert!(code == 5 && o.starts_with("Not checked: 1 of 40 rows"), "{hole}: {o}");
        let (code, o, e) = run(&d, "a.csv", &v, &["--first", "24", "--leave-out", "gauge not connected"]);
        assert!(code == 0 && o.starts_with("PASS.") && o.contains("1 of 40 rows were left out by the person"), "{hole}: {o}{e}");
    }
    // Every later cell is empty: nothing was judged.
    let mut v = steady(24);
    v.extend([f64::NAN; 10]);
    let (code, o, _) = run(&d, "b.csv", &v, &["--first", "24", "--leave-out", "gauge not connected"]);
    assert!(code == 5 && o.contains("no reading stands after"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// Forty days from 1 November. The rows before 21 November are the first 20.
#[test]
fn the_rows_before_a_date_give_the_limits() {
    let d = folder("held-dates");
    let day = |i: usize| if i < 30 { format!("2026-11-{:02}", i + 1) } else { format!("2026-12-{:02}", i - 29) };
    let text = |order: &dyn Fn(usize) -> String| std::iter::once("day,x\n".to_string()).chain(steady(40).iter().enumerate().map(|(i, x)| format!("{},{x}\n", order(i)))).collect::<String>();
    let f = put(&d, "days.csv", &text(&day));
    let (code, o, e) = entropy(&d, &["control", &f, "x", "--before", "2026-11-21"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.starts_with("PASS. None of 20 readings from row 21 on") && o.contains("the 20 rows before 2026-11-21"), "{o}");
    near(field(&o, "Individuals: upper limit"), 16.319149, 1e-3, "upper");
    for (when, why) in [("2026-10-01", "no row stands before"), ("2027-01-01", "no row is left to judge"), ("03/04/2026", "one way only"), ("2026-11-21T00:00Z", "say no time zone")] {
        let (code, o, e) = entropy(&d, &["control", &f, "x", "--before", when]);
        assert!(code == 5 && o.contains(why), "{when}: {code} {o}{e}");
    }
    // Two days that changed places: the first rows are not the ones before a date.
    let g = put(&d, "mixed.csv", &text(&|i| day(match i { 18 => 25, 25 => 18, i => i })));
    let (code, o, _) = entropy(&d, &["control", &g, "x", "--before", "2026-11-21"]);
    assert!(code == 5 && o.contains("earlier than the row before it"), "{o}");
    // A file without dates.
    let (code, o, _) = run(&d, "none.csv", &steady(40), &["--before", "2026-11-21"]);
    assert!(code == 5 && o.contains("no column of dates"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn saved_limits_judge_another_file() {
    let d = folder("held-saved");
    let (code, o, e) = run(&d, "base.csv", &steady(20), &["--save-limits", "limits.json"]);
    assert!(code == 0 && o.contains("Limits saved in limits.json"), "{o}{e}");
    // Never written over.
    assert_eq!(run(&d, "base.csv", &steady(20), &["--save-limits", "limits.json"]).0, 2);
    let (code, o, e) = run(&d, "new.csv", &[10., 12., 16.31], &["--limits", "limits.json"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.starts_with("PASS. None of 3 readings from row 1 on") && o.contains("all 20 rows of base.csv") && o.contains("Rule 4 needs 8 points"), "{o}");
    near(field(&o, "Individuals: upper limit"), 16.319149, 1e-3, "upper");
    let (code, o, _) = run(&d, "bad.csv", &[10., 12., 16.32], &["--limits", "limits.json"]);
    assert!(code == 1 && o.contains("First: row 3, beyond 3 sigma"), "{o}");

    // A file of limits that was changed, that was cut, that is another file, or that is not there.
    let whole = std::fs::read_to_string(d.join("limits.json")).unwrap();
    assert!(whole.contains("\"centre\": \"11\""), "{whole}");
    put(&d, "changed.json", &whole.replace("\"centre\": \"11\"", "\"centre\": \"12\""));
    put(&d, "cut.json", &whole[..whole.len() / 2]);
    put(&d, "other.json", "{\"a\": 1}\n");
    for (name, why) in [("changed.json", "was changed after it was saved"), ("cut.json", "whole"), ("other.json", "whole"), ("missing.json", "cannot be read")] {
        let (code, o, e) = run(&d, "new.csv", &[10., 12., 11.], &["--limits", name]);
        assert!(code == 5 && o.contains(why) && !o.contains("PASS"), "{name}: {code} {o}{e}");
    }
    // Another column, another unit, and subgroups in the place of single readings.
    for (text, column, extra, why) in [("id,y\n1,10\n2,12\n", "y", &[][..], "are those of x"), ("id,x (mm)\n1,10\n2,12\n", "x", &[], "in no unit"), ("id,x\n1,10\n1,12\n2,10\n2,12\n", "x", &["--by", "id"], "Choose the same subgroups")] {
        let f = put(&d, "c.csv", text);
        let (code, o, e) = entropy(&d, &[&["control", f.as_str(), column, "--limits", "limits.json"][..], extra].concat());
        assert!(code == 5 && o.contains(why), "{why}: {code} {o}{e}");
    }
    // Limits that nothing would pass on are not saved.
    let (code, o, _) = run(&d, "few.csv", &steady(12), &["--save-limits", "few.json"]);
    assert!(code == 5 && o.contains("The limits were not saved: the limits come from 12 readings") && !d.join("few.json").exists(), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// Five subgroups of 9, 10, 11, 10, 10. Each has a sum of squares of 2, so the pooled deviation is the root of 10 / 20, and over
/// c4(21) = 0.987583 it is 0.715997. The mean of five has its upper limit at 10 + 3 x 0.715997 / 2.236068 = 10.960612. A subgroup that lies
/// 0.96 higher is inside, and one 0.97 higher is beyond.
#[test]
fn subgroups_are_judged_against_held_limits() {
    let d = folder("held-sub");
    let one = [9., 10., 11., 10., 10.];
    let long = |up: f64| std::iter::once("lot,x\n".to_string()).chain((0..6).flat_map(|g| one.map(move |v| format!("L{g},{}\n", if g == 5 { v + up } else { v })))).collect::<String>();
    let wide = |up: f64| std::iter::once("lot,x1,x2,x3,x4,x5\n".to_string()).chain((0..6).map(|g| format!("L{g},{}\n", one.map(|v| (if g == 5 { v + up } else { v }).to_string()).join(",")))).collect::<String>();
    for (up, code, word) in [(0.96, 0, "PASS. None of the 1 subgroup from row"), (0.97, 1, "FAIL. 1 of the 1 subgroup from row")] {
        let (a, b) = (put(&d, "long.csv", &long(up)), put(&d, "wide.csv", &wide(up)));
        let (got, o, e) = entropy(&d, &["control", &a, "x", "--by", "lot", "--first", "25"]);
        assert!(got == code && o.starts_with(word), "{up}: {got} {o}{e}");
        near(field(&o, "X-bar: upper limit"), 10.960612, 1e-3, "upper");
        assert!(o.contains("Handbooks ask for 20 to 25 points"), "{o}");
        let (got, o, e) = entropy(&d, &["control", &b, "--across", "x1,x2,x3,x4,x5", "--first", "5"]);
        assert!(got == code && o.starts_with(word) && o.contains("from row 6 on"), "{up}: {got} {o}{e}");
    }
    // The first rows end inside a subgroup: it would be judged by limits that it helped to make.
    let f = put(&d, "long.csv", &long(0.));
    let (code, o, _) = entropy(&d, &["control", &f, "x", "--by", "lot", "--first", "22"]);
    assert!(code == 5 && o.contains("subgroup L4 has rows among those that give the limits"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// The chart of all the rows is as it was, for the study and for everybody else.
#[test]
fn a_chart_with_its_own_limits_holds_none() {
    let c = control_with(&steady(30), None, &[], Within::Usual).unwrap();
    assert!(c.held.is_none() && c.word().is_none() && c.exit() == 0);
    assert_eq!(c.first_line(), "No point breaks a run rule.");
    assert!(c.to_json()["limits_from"].is_null());
}

/// An Average under 25 readings was read as reading 26, and it lies near the centre line: "PASS. None of the 1 reading from row 26 on".
#[test]
fn an_average_under_the_readings_is_no_reading() {
    let d = folder("held-summary");
    let table = |ids: &str, end: &str| {
        let own = |i: usize| if ids == "number" { (i + 1).to_string() } else { format!("S{}", i + 1) };
        std::iter::once("id,x\n".to_string()).chain(steady(25).iter().enumerate().map(|(i, x)| format!("{},{x}\n", own(i)))).chain([format!("{end},10.96\n")]).collect::<String>()
    };
    put(&d, "base.csv", &file(&steady(20)));
    assert_eq!(entropy(&d, &["control", "base.csv", "x", "--save-limits", "limits.json"]).0, 0);
    for ids in ["number", "word"] {
        let f = put(&d, "a.csv", &table(ids, "Average"));
        for held in [["--first", "25"], ["--limits", "limits.json"]] {
            let (code, o, e) = entropy(&d, &["control", &f, "x", held[0], held[1]]);
            assert!(code == 5 && o.contains("Not checked: row 26 is named Average in the column id") && !o.contains("PASS"), "{ids} {held:?}: {code} {o}{e}");
        }
        // It gives no limits to others either. The chart of all rows is no judgement, so it is drawn, with a note.
        let (code, o, e) = entropy(&d, &["control", &f, "x", "--save-limits", "never.json"]);
        assert!(code == 5 && o.contains("The limits were not saved: row 26 is named Average") && !d.join("never.json").exists(), "{ids}: {code} {o}{e}");
        let (code, o, e) = entropy(&d, &["control", &f, "x"]);
        assert!(code == 0 && o.contains("note: Look at the table: row 26 is named Average"), "{ids}: {code} {o}{e}");
        // The indices alone, and the study with its page.
        for job in ["capability", "study"] {
            let (code, o, e) = entropy(&d, &[job, &f, "x", "--least", "0", "--most", "22"]);
            assert!(code == 5 && o.contains("Not checked: row 26 is named Average"), "{job}: {code} {o}{e}");
        }
        // The same reading under an ordinary name is judged.
        let f = put(&d, "b.csv", &table(ids, if ids == "number" { "26" } else { "S26" }));
        for held in [["--first", "25"], ["--limits", "limits.json"]] {
            let (code, o, e) = entropy(&d, &["control", &f, "x", held[0], held[1]]);
            assert!(code == 0 && o.starts_with("PASS. None of"), "{ids} {held:?}: {code} {o}{e}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// An Average under each of two lots, whose rows have names: both were readings. The 20 rows of A give the limits 5.68 and 16.32 worked
/// out above, and each Average is 11, right on the centre line, so nothing broke a rule and the answer was PASS.
#[test]
fn an_average_under_each_lot_is_no_reading() {
    let d = folder("held-lots");
    put(&d, "base.csv", &file(&steady(20)));
    assert_eq!(entropy(&d, &["control", "base.csv", "x", "--save-limits", "limits.json"]).0, 0);
    let lot = |name: &str, n: usize| steady(n).iter().enumerate().map(|(i, x)| format!("{name}{},{x}\n", i + 1)).collect::<String>();
    let f = put(&d, "lots.csv", &format!("lot,x\n{}Average,11\n{}Average,11\n", lot("A", 20), lot("B", 10)));
    for args in [&["control", f.as_str(), "x", "--first", "20"][..], &["control", f.as_str(), "x", "--limits", "limits.json"], &["capability", f.as_str(), "x", "--least", "0", "--most", "22"], &["study", f.as_str(), "x", "--least", "0", "--most", "22"]] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 5 && o.contains("Not checked: row 21 is named Average in the column lot") && !o.contains("PASS. None of"), "{args:?}: {code} {o}{e}");
    }
    // The lots alone are judged, and so is a column of grades in which every third row says average.
    let alone = put(&d, "alone.csv", &format!("lot,x\n{}{}", lot("A", 20), lot("B", 10)));
    let grades = put(&d, "grades.csv", &steady(30).iter().enumerate().fold("grade,x\n".to_string(), |s, (i, x)| s + &format!("{},{x}\n", ["good", "average", "poor"][i % 3])));
    for f in [&alone, &grades] {
        let (code, o, e) = entropy(&d, &["control", f, "x", "--first", "20"]);
        assert!(code == 0 && o.starts_with("PASS. None of 10 readings from row 21 on"), "{f}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The same row with a label that says of how many readings it is, or with a sign. Each of these was reading 26, and passed.
#[test]
fn an_average_with_a_count_or_a_sign_is_no_reading() {
    let d = folder("held-counted");
    put(&d, "base.csv", &file(&steady(20)));
    assert_eq!(entropy(&d, &["control", "base.csv", "x", "--save-limits", "limits.json"]).0, 0);
    for own in ["", "S"] {
        let table = |end: &str| steady(25).iter().enumerate().fold("id,x\n".to_string(), |s, (i, x)| s + &format!("{own}{},{x}\n", i + 1)) + &format!("{end},10.96\n");
        for name in ["Mean of 25", "Average (n=25)", "x\u{304}", "\u{d8}"] {
            let f = put(&d, "a.csv", &table(name));
            for args in [&["control", f.as_str(), "x", "--first", "25"][..], &["control", f.as_str(), "x", "--limits", "limits.json"], &["capability", f.as_str(), "x", "--least", "0", "--most", "22"], &["study", f.as_str(), "x", "--least", "0", "--most", "22"]] {
                let (code, o, e) = entropy(&d, args);
                assert!(code == 5 && o.contains(&format!("Not checked: row 26 is named {name} in the column id")) && !o.contains("PASS. None of"), "{args:?}: {code} {o}{e}");
            }
        }
        let f = put(&d, "b.csv", &table(&format!("{own}26")));
        for held in [["--first", "25"], ["--limits", "limits.json"]] {
            let (code, o, e) = entropy(&d, &["control", &f, "x", held[0], held[1]]);
            assert!(code == 0 && o.starts_with("PASS. None of"), "{own} {held:?}: {code} {o}{e}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A file of limits as it was before the unit of the rows was kept in it: without that field, and with the sum over the others.
fn as_before(text: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
    let o = v.as_object_mut().unwrap();
    assert!(o.remove("rows_unit").is_some());
    let mut all = String::new();
    for k in ["what", "column", "unit", "chart", "centre", "sd_within", "method", "readings", "points", "from", "file", "sha256", "date"] {
        let x = o[k].as_str().map_or_else(|| o[k].to_string(), str::to_string);
        all += &format!("{}:{x}\n", x.len());
    }
    o.insert("check".into(), quarter_report::sha256(all.as_bytes()).into());
    v.to_string()
}

/// 24 readings of 900 and 910 with this heading, and in each row what stands behind the reading.
fn with_units(head: &str, behind: &str) -> String {
    (0..24).fold(format!("id,{head}\n"), |s, i| s + &format!("{},{}{behind}\n", i + 1, 900 + 10 * (i % 2)))
}

/// 900 uA and 900 mA are one number under the heading Iq, and only the column Iq_unit tells them apart: a thousand times too much
/// passed on limits that were saved from readings in uA.
#[test]
fn the_unit_of_the_rows_is_kept_with_saved_limits() {
    let d = folder("held-units");
    let judge = |text: &str, limits: &str| {
        put(&d, "new.csv", text);
        entropy(&d, &["control", "new.csv", "Iq", "--limits", limits])
    };
    for (name, text) in [("own", with_units("Iq,Iq_unit", ",uA")), ("any", with_units("Iq,unit", ",uA")), ("none", with_units("Iq", "")), ("part", with_units("Iq,unit", ",SN1")), ("head", with_units("Iq (uA)", ""))] {
        put(&d, "base.csv", &text);
        let (code, o, e) = entropy(&d, &["control", "base.csv", "Iq", "--save-limits", &format!("{name}.json")]);
        assert_eq!(code, 0, "{name}: {o}{e}");
        put(&d, &format!("{name}-before.json"), &as_before(&std::fs::read_to_string(d.join(format!("{name}.json"))).unwrap()));
    }
    for (limits, head, behind, why) in [
        ("own.json", "Iq,Iq_unit", ",mA", "uA in the saved limits, and mA in Iq"),
        ("any.json", "Iq,unit", ",mA", "uA in the saved limits, and mA in Iq"),
        ("own.json", "Iq,unit", ",mA", "uA in the saved limits, and mA in Iq"),
        ("own.json", "Iq", "", "nothing gives the unit of Iq here"),
        ("none.json", "Iq,Iq_unit", ",mA", "the saved limits have no unit"),
        // Saved before: whether the unit is the same is not known.
        ("own-before.json", "Iq,Iq_unit", ",mA", "from before the unit of the rows was kept"),
        ("own-before.json", "Iq,Iq_unit", ",uA", "from before the unit of the rows was kept"),
    ] {
        let (code, o, e) = judge(&with_units(head, behind), limits);
        assert!(code == 5 && o.starts_with("Not checked: ") && o.contains(why) && !o.contains("PASS"), "{limits} {head} {behind}: {code} {o}{e}");
    }
    for (limits, head, behind, noted) in [
        ("own.json", "Iq,Iq_unit", ",uA", false),
        ("own.json", "Iq,Iq_unit", ",\u{b5}A", false),
        ("any.json", "Iq,Iq_unit", ",uA", false),
        ("none.json", "Iq", "", false),
        // The parts are called SN1 and SN7 in a column named unit.
        ("part.json", "Iq,unit", ",SN7", false),
        ("none.json", "Iq,unit", ",SN7", false),
        ("head.json", "Iq (uA),Iq_unit", ",uA", false),
        // Saved before: the heading gives the unit, or no column gives one and a note says what was not compared.
        ("head-before.json", "Iq (uA),Iq_unit", ",uA", false),
        ("none-before.json", "Iq", "", true),
        ("own-before.json", "Iq", "", true),
    ] {
        let (code, o, e) = judge(&with_units(head, behind), limits);
        assert!(code == 0 && o.starts_with("PASS. None of 24 readings"), "{limits} {head} {behind}: {code} {o}{e}");
        assert_eq!(o.contains("its unit was not compared"), noted, "{limits} {head} {behind}: {o}");
    }
    // The unit in the file of limits is under its sum as every other field.
    let own = std::fs::read_to_string(d.join("own.json")).unwrap();
    assert!(own.contains("\"uA\""), "{own}");
    put(&d, "changed.json", &own.replace("\"uA\"", "\"mA\""));
    let (code, o, _) = judge(&with_units("Iq,Iq_unit", ",mA"), "changed.json");
    assert!(code == 5 && o.contains("was changed after it was saved"), "{o}");
    let _ = std::fs::remove_dir_all(d);
}

/// The same readings with the unit written out. 900 milliamps passed on limits from 900 microamps, because both words were taken for
/// names of parts.
#[test]
fn a_unit_that_is_written_out_is_kept_with_saved_limits() {
    let d = folder("held-units-words");
    put(&d, "base.csv", &with_units("Iq,unit", ",microamps"));
    let (code, o, e) = entropy(&d, &["control", "base.csv", "Iq", "--save-limits", "l.json"]);
    assert_eq!(code, 0, "{o}{e}");
    for (unit, want) in [("milliamps", 5), ("mA", 5), ("microamps", 0), ("uA", 0)] {
        put(&d, "new.csv", &with_units("Iq,unit", &format!(",{unit}")));
        let (code, o, e) = entropy(&d, &["control", "new.csv", "Iq", "--limits", "l.json"]);
        assert!(code == want && o.contains("PASS") == (want == 0) && o.contains(&format!("microamps in the saved limits, and {unit} in Iq")) == (want == 5), "{unit}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Boards A and B gave the limits, and boards C and D are judged. A was taken for ampere, and the file was refused.
#[test]
fn letters_of_boards_beside_saved_limits_are_no_units() {
    let d = folder("held-boards");
    let of = |a: &str, b: &str| (0..24).fold("id,Iq,unit\n".to_string(), |s, i| s + &format!("{},{},{}\n", i + 1, 900 + 10 * (i % 2), if i % 3 == 0 { a } else { b }));
    put(&d, "base.csv", &of("A", "B"));
    let (code, o, e) = entropy(&d, &["control", "base.csv", "Iq", "--save-limits", "l.json"]);
    assert_eq!(code, 0, "{o}{e}");
    for (a, b, want) in [("C", "D", 0), ("A", "B", 0), ("A", "A", 0), ("mA", "mA", 5)] {
        put(&d, "new.csv", &of(a, b));
        let (code, o, e) = entropy(&d, &["control", "new.csv", "Iq", "--limits", "l.json"]);
        assert!(code == want && o.contains("PASS") == (want == 0), "{a} {b}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The same across a row: each of x1 and x2 has a column of units of its own.
#[test]
fn columns_across_a_row_are_in_one_unit_by_their_columns_of_units() {
    let d = folder("held-units-across");
    let table = |a: &str, b: &str| (0..24).fold("id,x1,x1_unit,x2,x2_unit\n".to_string(), |s, i| s + &format!("{},900,{a},910,{b}\n", i + 1));
    put(&d, "base.csv", &table("uA", "uA"));
    let (code, o, e) = entropy(&d, &["control", "base.csv", "--across", "x1,x2", "--save-limits", "limits.json"]);
    assert_eq!(code, 0, "{o}{e}");
    for (unit, want) in [("uA", 0), ("mA", 5)] {
        put(&d, "new.csv", &table(unit, unit));
        let (code, o, e) = entropy(&d, &["control", "new.csv", "--across", "x1,x2", "--limits", "limits.json"]);
        assert!(code == want && o.starts_with("PASS.") == (want == 0), "{unit}: {code} {o}{e}");
    }
    // 910 mA is under a limit of 2000 (uA) as a number.
    put(&d, "two.csv", &table("uA", "mA"));
    for args in [&["control", "two.csv", "--across", "x1,x2", "--limits", "limits.json"][..], &["capability", "two.csv", "--across", "x1,x2", "--most", "2000"]] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 2 && e.contains("uA in x1, and mA in x2") && !o.contains("PASS"), "{args:?}: {code} {o}{e}");
    }
    put(&d, "one.csv", &table("uA", "uA"));
    let (code, o, e) = entropy(&d, &["capability", "one.csv", "--across", "x1,x2", "--most", "2000"]);
    assert!(code != 2 && !o.contains("not in one unit"), "{code} {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}
