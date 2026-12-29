//! Files that were damaged on the way: the end cut off, the start gone, every second row kept, values rounded, a cell empty, a decimal point
//! that slipped, a hole in the middle, another unit in the heading. Each test makes a table whose true answer is known from a formula and that
//! fails its limit clearly, damages it in many small ways, and asks that no copy gives a PASS (exit code 0). A twin that passes clearly, and
//! copies that say the same in another way, have to give the right answer.
//!
//! A typed limit has no unit, so every limit here is on both sides or a target: 10.05 typed for mm is no limit for um, and the file cannot say so.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::quality::{Side, tolerance};
use entropy::sheet::Sheet;
use std::f64::consts::PI;
use std::path::Path;

type Rows = Vec<Vec<String>>;
/// The name of a damage, and the text of the file that has it.
type Copies = Vec<(String, String)>;
type Answer = (i32, String, String);

// ---------- made-up readings

/// The same numbers in every run.
struct Fixed(u64);

impl Fixed {
    fn even(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f64 + 0.5) / 2f64.powi(31)
    }

    /// Normal, with the mean 0 and the standard deviation 1 (Box and Muller).
    fn bell(&mut self) -> f64 {
        let (a, b) = (self.even(), self.even());
        (-2. * a.ln()).sqrt() * (2. * PI * b).cos()
    }

    /// `n` readings around `mean`, with four decimals.
    fn list(&mut self, n: usize, mean: f64, sd: f64) -> Vec<String> {
        (0..n).map(|_| format!("{:.4}", mean + sd * self.bell())).collect()
    }
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

/// A column of row numbers and one of readings.
fn numbered(heads: [&str; 2], readings: &[String]) -> Rows {
    let mut rows = vec![row(&heads)];
    rows.extend(readings.iter().enumerate().map(|(i, x)| vec![i.to_string(), x.clone()]));
    rows
}

/// Readings of group A, then those of group B.
fn grouped(a: &[String], b: &[String]) -> Rows {
    let mut rows = vec![row(&["lot", "bore (mm)"])];
    rows.extend(a.iter().map(|x| ("A", x)).chain(b.iter().map(|x| ("B", x))).map(|(g, x)| row(&[g, x])));
    rows
}

// ---------- copies

fn joined(rows: &[Vec<String>], by: &str, end: &str) -> String {
    rows.iter().map(|r| r.join(by) + end).collect()
}

fn plain(rows: &[Vec<String>]) -> String {
    joined(rows, ",", "\n")
}

fn turned(rows: &[Vec<String>]) -> Rows {
    rows.iter().map(|r| r.iter().rev().cloned().collect()).collect()
}

/// Copies that say the same: the answer has to stay.
fn harmless(rows: &[Vec<String>]) -> Copies {
    let commas: Rows = turned(rows).iter().map(|r| r.iter().map(|c| c.replace('.', ",")).collect()).collect();
    [
        ("as it was made", plain(rows)),
        ("columns in another order", plain(&turned(rows))),
        ("tabs", joined(rows, "\t", "\n")),
        ("CR LF", joined(rows, ",", "\r\n")),
        ("CR alone", joined(rows, ",", "\r")),
        ("a byte order mark", format!("\u{feff}{}", plain(rows))),
        ("semicolons and decimal commas", joined(&commas, ";", "\r\n")),
    ]
    .map(|(name, text)| (name.to_string(), text))
    .to_vec()
}

/// Rows are gone: the end cut at 15 places, the start at 4, every second or tenth row kept, a hole in the middle.
fn fewer(rows: &[Vec<String>]) -> Copies {
    let n = rows.len() - 1;
    let only = |keep: &dyn Fn(usize) -> bool| {
        let mut out = rows[..1].to_vec();
        out.extend(rows[1..].iter().enumerate().filter(|x| keep(x.0)).map(|x| x.1.clone()));
        plain(&out)
    };
    let mut out: Copies = (1..12).map(|k| (format!("the end cut after {} of {n} rows", n * k / 12), only(&|i| i < n * k / 12))).collect();
    // Inside a row: at three places, and the last digit of the file.
    let text = plain(rows);
    let mut places: Vec<usize> = (1..4).map(|k| text.len() * k / 4).collect();
    places.push(text.len() - 2);
    for mut at in places {
        while text[..at].ends_with('\n') || text[at..].starts_with('\n') {
            at -= 1;
        }
        out.push((format!("the end cut inside a row, after byte {at} of {}", text.len()), text[..at].to_string()));
    }
    out.extend((1..5).map(|k| (format!("the first {} of {n} rows gone", n * k / 5), only(&|i| i >= n * k / 5))));
    out.extend([2, 10].map(|k| (format!("only every row number {k} kept"), only(&|i| i % k == 0))));
    out.push((format!("rows {} to {} gone", n * 2 / 5 + 1, n * 3 / 5), only(&|i| i < n * 2 / 5 || i >= n * 3 / 5)));
    out
}

/// The table with the numbers of one column changed, each written with as many decimals as it had.
fn changed(rows: &[Vec<String>], col: usize, mut f: impl FnMut(f64) -> f64) -> Rows {
    let mut out = rows.to_vec();
    for r in &mut out[1..] {
        let places = r[col].split_once('.').map_or(0, |p| p.1.len());
        r[col] = format!("{:.places$}", f(r[col].parse().unwrap()));
    }
    out
}

/// Values in 256 steps or fewer over their range, and 1 % of the range as noise.
fn coarse(rows: &[Vec<String>], col: usize) -> Copies {
    let v: Vec<f64> = rows[1..].iter().map(|r| r[col].parse().unwrap()).collect();
    let range = v.iter().fold(f64::MIN, |a, b| a.max(*b)) - v.iter().fold(f64::MAX, |a, b| a.min(*b));
    let mut out: Copies = [256., 64., 16., 8.].map(|k| (format!("rounded to {k} steps"), plain(&changed(rows, col, |x| (x * k / range).round() * range / k)))).to_vec();
    let mut noise = Fixed(77);
    out.push(("noise".into(), plain(&changed(rows, col, |x| x + range / 100. * noise.bell()))));
    out
}

/// One cell of the column, in the middle of the file, holds something else.
fn cell(rows: &[Vec<String>], col: usize, name: &str, f: impl Fn(&str) -> String) -> (String, String) {
    let (mut rows, at) = (rows.to_vec(), 1 + (rows.len() - 1) / 2);
    let new = f(&rows[at][col]);
    let name = format!("{name} (row {at}: {:?} for {:?})", new, rows[at][col]);
    rows[at][col] = new;
    (name, plain(&rows))
}

fn holes(rows: &[Vec<String>], col: usize) -> Copies {
    vec![cell(rows, col, "one cell empty", |_| String::new()), cell(rows, col, "one cell with a word", |_| "OVL".into())]
}

/// A decimal point one place too far to the right, and to the left.
fn slipped(rows: &[Vec<String>], col: usize) -> Copies {
    let times = |k: f64| move |c: &str| { let places = c.split_once('.').map_or(0, |p| p.1.len()); format!("{:.places$}", c.parse::<f64>().unwrap() * k) };
    vec![cell(rows, col, "a slipped decimal point", times(10.)), cell(rows, col, "a slipped decimal point", times(0.1))]
}

/// Another unit in the heading, and the numbers changed to match.
fn unit(rows: &[Vec<String>], col: usize, head: &str, times: f64) -> (String, String) {
    let mut out = changed(rows, col, |x| x * times);
    out[0][col] = head.into();
    (format!("{head} for {}", rows[0][col]), plain(&out))
}

/// Every damage to one column of readings.
fn all(rows: &[Vec<String>], col: usize) -> Copies {
    [fewer(rows), coarse(rows, col), holes(rows, col), slipped(rows, col)].concat()
}

// ---------- the question

/// The command over a file with this text.
fn ask(d: &Path, text: &str, args: &[&str]) -> Answer {
    let f = put(d, "t.csv", text);
    let args: Vec<&str> = args.iter().map(|a| if *a == "@" { f.as_str() } else { *a }).collect();
    entropy(d, &args)
}

/// Asks about every copy, and gives those with a code that is not right, each with its damage and the answer.
fn wrong(what: &str, copies: &[(String, String)], right: &[i32], ask: impl Fn(&str) -> Answer) -> Vec<String> {
    copies.iter().filter_map(|(damage, text)| {
        let (code, o, e) = ask(text);
        let said: Vec<&str> = o.lines().chain(e.lines()).filter(|l| !l.trim().is_empty()).collect();
        (!right.contains(&code)).then(|| format!("{what}, {damage}: code {code} and not one of {right:?}, \"{}\"", said[said.len().saturating_sub(2)..].join(" / ")))
    }).collect()
}

/// [`wrong`], where none may be.
fn sweep(what: &str, copies: &[(String, String)], right: &[i32], ask: impl Fn(&str) -> Answer) {
    let wrong = wrong(what, copies, right, ask);
    assert!(wrong.is_empty(), "{} of {} copies are answered wrongly.\n{}", wrong.len(), copies.len(), wrong.join("\n"));
}

/// FAIL, refused or Not checked, and never a PASS.
const NO_PASS: [i32; 3] = [1, 2, 5];

// ---------- the tests

/// Cpk is the distance to the limit over 3 sigma: 0.05 / 0.06 = 0.83 for a sigma of 0.02, under 1.33, and 0.12 / 0.06 = 2 for the wide limits.
/// The interval that holds 99 % of the bores is 10 -+ 0.056 (2.8 sigma for 200 readings): outside the narrow limits and inside the wide ones.
#[test]
fn a_process_that_is_too_wide_for_its_limits() {
    let d = folder("big8-capability");
    let rows = numbered(["piece", "bore (mm)"], &Fixed(7).list(200, 10., 0.02));
    let (narrow, wide) = ((9.95, 10.05), (9.88, 10.12));
    let run = |text: &str, (least, most): (f64, f64)| ask(&d, text, &["capability", "@", "bore", "--least", &least.to_string(), "--most", &most.to_string()]);
    let mut damaged = all(&rows, 1);
    damaged.push(unit(&rows, 1, "bore (um)", 1000.));
    sweep("capability, too wide", &damaged, &NO_PASS, |t| run(t, narrow));
    sweep("capability, too wide", &harmless(&rows), &[1], |t| run(t, narrow));
    sweep("capability, good", &harmless(&rows), &[0], |t| run(t, wide));

    // The interval has no limits of its own, so it is held against them here. 0 when it lies inside, and 5 for what the command does not check.
    let inside = |text: &str, (least, most): (f64, f64)| {
        let Ok(s) = Sheet::read(text.as_bytes()) else { return (2, String::new(), "not read".to_string()) };
        let v: Vec<f64> = s.column("bore").ok().flatten().and_then(|i| s.columns[i].numbers()).unwrap_or(&[]).to_vec();
        if s.gap_words(&[]).is_some() || v.iter().any(|x| !x.is_finite()) {
            return (5, String::new(), String::new());
        }
        match tolerance(&v, 0.99, 0.95, Side::Two) {
            Ok(t) => (i32::from(!(t.low.unwrap() > least && t.high.unwrap() < most)), format!("{t:?}"), String::new()),
            Err(e) => (5, e, String::new()),
        }
    };
    sweep("tolerance interval, too wide", &damaged, &NO_PASS, |t| inside(t, narrow));
    sweep("tolerance interval, too wide", &harmless(&rows), &[1], |t| inside(t, narrow));
    sweep("tolerance interval, good", &harmless(&rows), &[0], |t| inside(t, wide));
    let _ = std::fs::remove_dir_all(d);
}

/// The mean is 0.2 off target, and the standard deviation is 0.1. With 60 readings t is 0.2 / (0.1 / sqrt(60)) = 15.5, and with 5 it is 4.5,
/// where the tables have 2.8. A slipped decimal point has a test of its own below.
#[test]
fn a_mean_that_is_off_target() {
    let d = folder("big8-mean");
    let rows = numbered(["piece", "bore (mm)"], &Fixed(4).list(60, 10.2, 0.1));
    let run = |text: &str, target: &str| ask(&d, text, &["mean", "@", "bore", "--target", target]);
    let mut damaged = [fewer(&rows), coarse(&rows, 1), holes(&rows, 1)].concat();
    damaged.push(unit(&rows, 1, "bore (um)", 1000.));
    sweep("mean, off target", &damaged, &NO_PASS, |t| run(t, "10"));
    sweep("mean, off target", &harmless(&rows), &[1], |t| run(t, "10"));
    sweep("mean, on target", &harmless(&rows), &[0], |t| run(t, "10.2"));
    let _ = std::fs::remove_dir_all(d);
}

/// The same mean, 15 standard errors off target, with one reading of 60, 10.39, typed as 103.9 or 1.039. The 103.9 has a standard deviation of
/// 93.5 / sqrt(60) = 12.1 by itself. The standard error is then 12.1 / sqrt(60) = 1.56 and the mean is 11.76: 1.1 standard errors from 10. One wild
/// reading brings t near 1, however far the others are off. The same for the spread of two lots, 0.1 and 0.5: 97.86 for 9.786 hides it, and with
/// 0.9786 it still shows (Levene, p = 0.009). An answer that is Not checked has to name the reading that is wrong, and no other one.
#[test]
fn one_slipped_decimal_point_does_not_bring_a_bad_file_through() {
    let d = folder("big8-slip");
    let rows = numbered(["piece", "bore (mm)"], &Fixed(4).list(60, 10.2, 0.1));
    let mut noise = Fixed(5);
    let lots = grouped(&noise.list(40, 10., 0.1), &noise.list(40, 10., 0.5));
    let mean: &[&str] = &["mean", "@", "bore", "--target", "10"];
    let nominal: &[&str] = &["nominal", "@", "bore", "--mean", "10"];
    let spreads: &[&str] = &["spreads", "@", "bore", "--by", "lot"];
    let mut bad = vec![];
    for (table, args, right) in [(&rows, mean, [("103.903", 5), ("1.039", 5)]), (&rows, nominal, [("103.903", 5), ("1.039", 5)]), (&lots, spreads, [("97.856", 5), ("0.9786", 1)])] {
        for ((damage, text), (reading, want)) in slipped(table, 1).iter().zip(right) {
            let (code, o, e) = ask(&d, text, args);
            let named = o.matches("the reading ").count() == 1 && o.contains(&format!("the reading {reading} lies "));
            if code != want || code == 5 && !named {
                bad.push(format!("{}, {damage}: code {code} and not {want}, {o}{e}", args[0]));
            }
        }
    }
    assert!(bad.is_empty(), "{} of 6 copies are answered wrongly.\n{}", bad.len(), bad.join("\n"));
    // The others say the same as all of them: 103.9 is wrong here too, and a mean of 10.2 is on target with it and without it.
    for (_, text) in slipped(&rows, 1) {
        for args in [["mean", "@", "bore", "--target", "10.2"], ["nominal", "@", "bore", "--mean", "10.2"]] {
            let (code, o, e) = ask(&d, &text, &args);
            assert_eq!(code, 0, "{args:?}: {o}{e}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 11.2 typed for 10.2 among 5 readings: the other four are off 9.9 (t = 0.3 / 0.0408 = 7.3 on 3 degrees of freedom, p = 0.005), and all five are
/// not (t = 0.5 / 0.2025 = 2.5 on 4, p = 0.07). Then a gauge that shows 0.01, with nine readings of 10.00 and one of 10.03: the nine stand on 10, and
/// nothing is hidden there. They are off 10.008, and all ten are not (t = 0.005 / 0.003 = 1.67 on 9, p = 0.13).
#[test]
fn one_reading_far_out_among_few_or_among_equal_ones() {
    let d = folder("big8-few");
    let few = "x\n10.1\n10.2\n10.3\n10.2\n11.2\n";
    let equal = format!("x\n{}10.03\n", "10.00\n".repeat(9));
    for (text, args, right) in [
        (few, ["mean", "@", "x", "--target", "9.9"], 5),
        (few, ["nominal", "@", "x", "--mean", "9.9"], 5),
        (few, ["nominal", "@", "x", "--mean", "10.2"], 0),
        (equal.as_str(), ["mean", "@", "x", "--target", "10"], 0),
        (equal.as_str(), ["nominal", "@", "x", "--mean", "10"], 0),
        (equal.as_str(), ["nominal", "@", "x", "--mean", "10.008"], 5),
        // The nine have no spread at all, and the ten have 0.0095.
        (equal.as_str(), ["nominal", "@", "x", "--sd", "0.01"], 5),
    ] {
        let (code, o, e) = ask(&d, text, &args);
        assert_eq!(code, right, "{args:?}: {o}{e}");
        assert_eq!(o.contains("may be wrong"), right == 5, "{args:?}: {o}{e}");
    }
    // Two lots that both hold these ten readings: without the 10.03 neither has any spread.
    let lots = format!("lot,x\n{}A,10.03\n{}B,10.03\n", "A,10.00\n".repeat(9), "B,10.00\n".repeat(9));
    let (code, o, e) = ask(&d, &lots, &["spreads", "@", "x", "--by", "lot"]);
    assert_eq!(code, 0, "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// A bore that grows by 0.01 with every piece. The mean moving range is 0.01, so sigma is 0.01 / 1.128, and the last of n pieces lies
/// 0.564 (n - 1) sigma from the centre: beyond 3 sigma from 7 pieces on, whatever the step, and fewer than 8 are not judged. Then limits that
/// are held, from 40 good pieces, and pieces that are all 0.06 too large, 6 sigma: each of them is outside, however few are left.
#[test]
fn a_process_that_drifts_or_has_moved() {
    let d = folder("big8-control");
    let mut noise = Fixed(7);
    let base = numbered(["piece", "bore (mm)"], &noise.list(40, 20., 0.01));
    let good = numbered(["piece", "bore (mm)"], &noise.list(40, 20., 0.01));
    let drift: Vec<String> = (0..120).map(|i| format!("{:.4}", 20. + 0.01 * f64::from(i) + 0.01 * noise.bell())).collect();
    let drift = numbered(["piece", "bore (mm)"], &drift);
    let moved = numbered(["piece", "bore (mm)"], &noise.list(60, 20.06, 0.01));
    let (code, o, e) = ask(&d, &plain(&base), &["control", "@", "bore", "--save-limits", "limits.json"]);
    assert_eq!(code, 0, "{o}{e}");
    let own: &[&str] = &["control", "@", "bore"];
    let held: &[&str] = &["control", "@", "bore", "--limits", "limits.json"];
    for (name, rows, args) in [("control, drift", &drift, own), ("control, held limits", &moved, held)] {
        let mut damaged = all(rows, 1);
        damaged.push(unit(rows, 1, "bore (um)", 1000.));
        sweep(name, &damaged, &NO_PASS, |t| ask(&d, t, args));
        sweep(name, &harmless(rows), &[1], |t| ask(&d, t, args));
        sweep(name, &harmless(&good), &[0], |t| ask(&d, t, args));
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 36 to 40 bad parts of 200 on every third day and 8 to 12 on the others. The centre is about 0.1 and the limits are 0.1 -+ 3 sqrt(0.1 * 0.9 / 200),
/// so 0.036 to 0.164, and 0.18 is outside. The good twin has 16 to 24 bad parts, 0.08 to 0.12.
#[test]
fn a_share_of_bad_parts_that_jumps() {
    let d = folder("big8-p");
    let days = |bad: &dyn Fn(usize) -> usize| {
        let mut rows = vec![row(&["day", "bad", "made"])];
        rows.extend((0..90).map(|i| [i, bad(i), 200].map(|x| x.to_string()).to_vec()));
        rows
    };
    let rows = days(&|i| i % 5 + if i % 3 == 0 { 36 } else { 8 });
    let run = |t: &str| ask(&d, t, &["attribute", "@", "--chart", "p", "--count", "bad", "--size", "made"]);
    let mut damaged = all(&rows, 1);
    damaged.extend([holes(&rows, 2), slipped(&rows, 2)].concat());
    sweep("p chart, jumps", &damaged, &NO_PASS, run);
    sweep("p chart, jumps", &harmless(&rows), &[1], run);
    sweep("p chart, steady", &harmless(&days(&|i| 16 + 7 * i % 9)), &[0], run);
    let _ = std::fs::remove_dir_all(d);
}

/// Ten parts 0.3 apart have a standard deviation of 0.3 sqrt(110 / 12) = 0.91. A gauge with 0.45 takes 0.45 / sqrt(0.45^2 + 0.91^2) = 44 % of the
/// study, over the 30 % that fails, and one with 0.03 takes 3.3 %, under the 10 % that passes. In the order in which they are measured (trial, then
/// operator, then part), a cut after two trials and every second row are studies that are balanced again.
#[test]
fn a_gauge_that_scatters_too_much_between_parts() {
    let d = folder("big8-grr");
    let mut noise = Fixed(3);
    let mut study = |sd: f64| {
        let mut rows = vec![row(&["trial", "part", "who", "bore (mm)"])];
        for trial in ["1", "2", "3"] {
            for who in ["Ann", "Bo", "Cy"] {
                rows.extend((0..10).map(|p| vec![trial.to_string(), format!("P{}", p + 1), who.to_string(), format!("{:.4}", 5. + 0.3 * f64::from(p) + sd * noise.bell())]));
            }
        }
        rows
    };
    let (bad, good) = (study(0.45), study(0.03));
    let run = |t: &str| ask(&d, t, &["grr", "@", "--part", "part", "--operator", "who", "--value", "bore"]);
    let mut damaged = all(&bad, 3);
    damaged.push(unit(&bad, 3, "bore (um)", 1000.));
    sweep("gauge R&R, 44 %", &damaged, &NO_PASS, run);
    sweep("gauge R&R, 44 %", &harmless(&bad), &[1], run);
    sweep("gauge R&R, 3.3 %", &harmless(&good), &[0], run);
    let _ = std::fs::remove_dir_all(d);
}

/// A gauge that reads 0.08 too much, with a scatter of 0.01 and a tolerance of 1: Cg = 0.2 / 0.06 = 3.3 and Cgk = (0.1 - 0.08) / 0.03 = 0.67, under
/// 1.33. With 0.01 too much Cgk is 3. Then one that reads 0.2 too much at five references, with a scatter of 0.1: t = 0.2 / (0.1 / sqrt(50)) = 14.
/// A slipped decimal point is left out for the five references: big6_known_answers.rs has it, and a note names the reading.
#[test]
fn a_gauge_that_reads_too_much() {
    let d = folder("big8-bias");
    let mut noise = Fixed(1);
    let (bad, good) = (noise.list(60, 10.08, 0.01), noise.list(60, 10.01, 0.01));
    let (bad, good) = (numbered(["n", "bore (mm)"], &bad), numbered(["n", "bore (mm)"], &good));
    let run = |t: &str| ask(&d, t, &["gauge1", "@", "bore", "--reference", "10", "--tolerance", "1"]);
    let mut damaged = all(&bad, 1);
    damaged.push(unit(&bad, 1, "bore (um)", 1000.));
    sweep("gauge1, bias 0.08", &damaged, &NO_PASS, run);
    sweep("gauge1, bias 0.08", &harmless(&bad), &[1], run);
    sweep("gauge1, bias 0.01", &harmless(&good), &[0], run);

    let mut noise = Fixed(1);
    let mut study = |bias: f64| {
        let mut rows = vec![row(&["ref (mm)", "bore (mm)"])];
        for r in [2.5, 4.5, 6.5, 8.5, 10.5] {
            rows.extend((0..10).map(|_| vec![format!("{r}"), format!("{:.4}", r + bias + 0.1 * noise.bell())]));
        }
        rows
    };
    let (bad, good) = (study(0.2), study(0.));
    let run = |t: &str| ask(&d, t, &["linearity", "@", "--reference", "ref", "--value", "bore"]);
    let mut damaged = [fewer(&bad), coarse(&bad, 1), holes(&bad, 1), holes(&bad, 0)].concat();
    // Only the reading is in the other unit.
    damaged.push(unit(&bad, 1, "bore (um)", 1000.));
    sweep("linearity, bias 0.2", &damaged, &NO_PASS, run);
    sweep("linearity, bias 0.2", &harmless(&bad), &[1], run);
    sweep("linearity, no bias", &harmless(&good), &[0], run);
    let _ = std::fs::remove_dir_all(d);
}

/// Two lots of 40 whose means are 1 apart are not the same within 0.5, and two with one mean are: the standard error is 0.1 sqrt(2 / 40) = 0.022.
/// Then 30 bad items of 60 against 6 of 60: z = 0.4 / sqrt(0.3 * 0.7 / 30) = 4.8.
#[test]
fn two_lots_that_differ() {
    let d = folder("big8-lots");
    let mut noise = Fixed(5);
    let (a, far, near) = (noise.list(40, 10., 0.1), noise.list(40, 11., 0.1), noise.list(40, 10., 0.1));
    let bad = grouped(&a, &far);
    let run = |t: &str| ask(&d, t, &["equivalence", "@", "bore", "--by", "lot", "--margin", "0.5"]);
    let mut damaged = all(&bad, 1);
    damaged.push(unit(&bad, 1, "bore (um)", 1000.));
    sweep("equivalence, 1 apart", &damaged, &NO_PASS, run);
    sweep("equivalence, 1 apart", &harmless(&bad), &[1], run);
    sweep("equivalence, one mean", &harmless(&grouped(&a, &near)), &[0], run);

    let items = |b: &[usize]| {
        let mut rows = vec![row(&["item", "lot", "result"])];
        rows.extend((0..120).map(|i| {
            let fails = if i < 60 { i % 10 == 3 } else { b.contains(&(i % 10)) };
            vec![(i + 1).to_string(), if i < 60 { "A" } else { "B" }.into(), if fails { "fail" } else { "pass" }.into()]
        }));
        rows
    };
    let bad = items(&[0, 3, 4, 7, 9]);
    let run = |t: &str| ask(&d, t, &["ab", "@", "--group", "lot", "--result", "result", "--event", "fail"]);
    sweep("ab, 10 % and 50 %", &[fewer(&bad), holes(&bad, 2)].concat(), &NO_PASS, run);
    sweep("ab, 10 % and 50 %", &harmless(&bad), &[1], run);
    sweep("ab, 10 % twice", &harmless(&items(&[3])), &[0], run);
    let _ = std::fs::remove_dir_all(d);
}

/// Lot B scatters 5 times as much as lot A (0.5 and 0.1), and 40 readings of each show it. The file is sorted by lot, so a cut leaves a few
/// readings of B. With 4, 6, 7 and 8 of them the difference still shows. With 2, 3 and 5 of them Levene's p is 0.39, 0.10 and 0.16: these few lie
/// close together by luck, no difference shows, and the answer says that few values show only large ones. Those three are not asked for here.
#[test]
fn two_lots_of_which_one_scatters_five_times_as_much() {
    let d = folder("big8-spreads");
    let mut noise = Fixed(5);
    let (a, _, same, wide) = (noise.list(40, 10., 0.1), noise.list(40, 11., 0.1), noise.list(40, 10., 0.1), noise.list(40, 10., 0.5));
    let bad = grouped(&a, &wide);
    let run = |t: &str| ask(&d, t, &["spreads", "@", "bore", "--by", "lot"]);
    sweep("spreads, one mean and one spread", &harmless(&grouped(&a, &same)), &[0], run);
    sweep("spreads, 0.1 and 0.5", &harmless(&bad), &[1], run);
    let mut damaged = [fewer(&bad), coarse(&bad, 1), holes(&bad, 1)].concat();
    damaged.extend([4, 6, 7, 8].map(|k| (format!("the end cut after {k} readings of lot B"), plain(&bad[..41 + k]))));
    sweep("spreads, 0.1 and 0.5", &damaged, &NO_PASS, run);
    let _ = std::fs::remove_dir_all(d);
}

/// 200 readings, one a second, between 3.2 and 3.4 V. The checks ask for the rows, the steps, the units and the limits, so a copy that lost
/// anything is no PASS. Rounded values and a little noise stay inside the limits, and there a PASS is right. Without the rules on rows and steps
/// a cut is not seen, and a file with 3.6 V in every third row still fails wherever it is cut.
#[test]
fn a_log_that_is_held_against_its_rules() {
    let d = folder("big8-rules");
    let volts = Fixed(5).list(200, 3.3, 0.01);
    let good = numbered(["t (s)", "volt (V)"], &volts);
    let limits = "[table.column.volt]\nunit = \"V\"\nleast = 3.2\nmost = 3.4\n";
    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"t.csv\"\nrows = 200\n[table.column.t]\nunit = \"s\"\nrises = true\ngap = 1.5\n{limits}"));
    let run = |t: &str| ask(&d, t, &["check", "@"]);
    let mut damaged = [fewer(&good), holes(&good, 0), holes(&good, 1), slipped(&good, 0), slipped(&good, 1)].concat();
    damaged.extend([unit(&good, 0, "t (ms)", 1000.), unit(&good, 1, "volt (mV)", 1000.)]);
    sweep("check, all rules", &damaged, &NO_PASS, run);
    sweep("check, all rules", &[harmless(&good), coarse(&good, 1)].concat(), &[0], run);

    put(&d, "checks.toml", &format!("[[table]]\nfiles = \"t.csv\"\n{limits}"));
    let high: Vec<String> = volts.iter().enumerate().map(|(i, x)| if i % 3 == 0 { "3.6000".to_string() } else { x.clone() }).collect();
    let bad = numbered(["t (s)", "volt (V)"], &high);
    let mut damaged = all(&bad, 1);
    damaged.push(unit(&bad, 1, "volt (mV)", 1000.));
    sweep("check, limits only", &damaged, &NO_PASS, run);
    sweep("check, limits only", &harmless(&bad), &[1], run);
    let _ = std::fs::remove_dir_all(d);
}

/// Two logs of 60 seconds, a load and a voltage, put side by side by their time and then held against a limit for each. The answer is that of
/// the first step that does not give 0.
struct Pair(std::path::PathBuf);

impl Pair {
    fn new(name: &str) -> (Pair, Rows, Rows) {
        let d = folder(name);
        put(&d, "checks.toml", "[[table]]\nfiles = \"both.csv\"\n[table.column.load]\nunit = \"N\"\nleast = 40\nmost = 60\n[table.column.volt]\nunit = \"V\"\nleast = 3.2\nmost = 3.4\n");
        let mut noise = Fixed(5);
        let (load, volt) = (noise.list(60, 50., 1.), noise.list(60, 3.3, 0.01));
        (Pair(d), numbered(["t (s)", "load (N)"], &load), numbered(["t (s)", "volt (V)"], &volt))
    }

    fn ask(&self, load: &str, volt: &str) -> Answer {
        let d = &self.0;
        let (a, b) = (put(d, "load.csv", load), put(d, "volt.csv", volt));
        let _ = std::fs::remove_file(d.join("both.csv"));
        let first = entropy(d, &["align", &a, &b, "--time", "t", "--to", "both.csv"]);
        if first.0 == 0 { entropy(d, &["check", "both.csv"]) } else { first }
    }
}

/// A row that one of the two logs lost leaves an empty cell in the joined table, and a limit was not held against it: Not checked.
#[test]
fn two_logs_put_together_when_one_of_them_is_damaged() {
    let (pair, load, volt) = Pair::new("big8-join");
    let mut damaged = [fewer(&volt), holes(&volt, 0), holes(&volt, 1), slipped(&volt, 0), slipped(&volt, 1)].concat();
    damaged.extend([unit(&volt, 0, "t (ms)", 1000.), unit(&volt, 1, "volt (mV)", 1000.)]);
    sweep("join, the second file", &damaged, &NO_PASS, |t| pair.ask(&plain(&load), t));
    sweep("join, the first file", &fewer(&load), &NO_PASS, |t| pair.ask(t, &plain(&volt)));
    // Rounded values and noise are left out: they stay inside the limits, and a PASS is right.
    sweep("join, the same", &harmless(&volt), &[0], |t| pair.ask(&plain(&load), t));
    let _ = std::fs::remove_dir_all(pair.0);
}

/// The load has a row for every second and the voltage one for every millisecond, 0 to 59 of each. The headings say so. By their numbers alone
/// 59 s and 59 ms are one time, and every row finds a partner that was measured at another moment.
#[test]
fn a_time_in_seconds_is_not_put_beside_one_in_milliseconds() {
    let (pair, mut load, mut volt) = Pair::new("big8-clock");
    let (code, o, e) = pair.ask(&plain(&load), &plain(&volt));
    assert_eq!(code, 0, "{o}{e}");
    volt[0][0] = "t (ms)".into();
    let copies = vec![("the time of the second file in ms".to_string(), plain(&volt))];
    sweep("join, two units of time", &copies, &[2], |t| pair.ask(&plain(&load), t));
    // A minute is 60 s, a cycle is no second, and nobody knows what a tick is. `sec`, `S`, `elapsed` and no unit at all are no reason to
    // refuse, and `mins` is `min`.
    for (first, head, right) in [("t (s)", "t (min)", 2), ("t (s)", "t (mins)", 2), ("t (s)", "t (cycles)", 2), ("t (s)", "t (ticks)", 2), ("t (s)", "t (sec)", 0), ("t (s)", "t [S]", 0), ("t (s)", "t (elapsed)", 0), ("t (s)", "t", 0), ("t (min)", "t (mins)", 0)] {
        load[0][0] = first.into();
        volt[0][0] = head.into();
        let (code, o, e) = pair.ask(&plain(&load), &plain(&volt));
        assert_eq!(code, right, "{first} and {head}: {o}{e}");
    }
    let _ = std::fs::remove_dir_all(pair.0);
}
