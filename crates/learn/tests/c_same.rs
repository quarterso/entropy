//! The C that is written from a model has to say what the model says, for every row that a board can hand to it.
//!
//! The models here are written by hand as `.model` text, so what they have to say follows from their numbers alone:
//! a line is `w * (x - mean) / wide + b`, a tree goes left when the cell is the cut or less. Nothing that is
//! expected here was read off the code under test.

use std::path::PathBuf;
use std::process::Command;

use quarter_learn::{Column, Input, Model, Values};

fn cc() -> bool {
    let there = Command::new("cc").arg("--version").output().is_ok_and(|o| o.status.success());
    if !there { println!("SKIPPED: no C compiler here") }
    there
}

/// Compiles the header with a row of inputs written as C, and gives back what it printed for each.
fn run_c(tag: &str, header: &str, rows: &[String]) -> Vec<f64> {
    let dir: PathBuf = std::env::temp_dir().join(format!("quarter-learn-same-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("m.h"), header).unwrap();
    let main = format!("#include <stdio.h>\n#include <math.h>\n#include \"m.h\"\nstatic const m_input rows[] = {{\n{}\n}};\nint main(void) {{ for (unsigned i = 0; i < sizeof rows / sizeof rows[0]; i++) printf(\"%.9g\\n\", (double)m_predict(&rows[i])); return 0; }}\n", rows.join(",\n"));
    std::fs::write(dir.join("m.c"), main).unwrap();
    let o = Command::new("cc").args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-O1", "-o", "m", "m.c", "-lm"]).current_dir(&dir).output().unwrap();
    assert!(o.status.success(), "{tag}: {}", String::from_utf8_lossy(&o.stderr).chars().take(2000).collect::<String>());
    let said = String::from_utf8(Command::new(dir.join("m")).output().unwrap().stdout).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    said.lines().map(|l| l.parse().unwrap()).collect()
}

fn numbers(name: &str, v: &[f64]) -> Column {
    Column { name: name.into(), values: Values::Numbers(v.to_vec()) }
}

/// A model as its file has it.
fn model(kind: &str, classes: &str, inputs: &str, made: &str) -> Model {
    Model::read(&format!("{{\"quarter\":1,\"kind\":\"{kind}\",\"target\":\"y\",\"classes\":{classes},\"inputs\":{inputs},\"rows\":100,\"score\":{{\"off\":0.0,\"hard\":0.0,\"good\":1.0}},\"made\":{made}}}")).unwrap()
}

fn number_input(name: &str, middle: f64, gaps: bool) -> String {
    format!("{{\"Number\":{{\"name\":\"{name}\",\"middle\":{middle:?},\"least\":-1e30,\"most\":1e30,\"gaps\":{gaps}}}}}")
}

/// A float as C reads it.
fn c_float(v: f64) -> String {
    if v.is_nan() { "NAN".into() } else if v == f64::INFINITY { "INFINITY".into() } else if v == f64::NEG_INFINITY { "-INFINITY".into() } else { format!("{:?}f", v as f32) }
}

/// A cell without end is no number: the model puts the middle in its place, as for an empty cell, and so must the C.
#[test]
fn a_number_without_end_counts_as_none_in_c_too() {
    // y = 2 x + 10 (when x is none) + 1, and the middle of x is 5.
    let m = model("Line", "[]", &format!("[{}]", number_input("x", 5., true)), "{\"Line\":{\"mean\":[0.0,0.0],\"wide\":[1.0,1.0],\"out\":{\"w\":[2.0,10.0,1.0],\"inputs\":2},\"classes\":false}}");
    let x = [3., f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let by_hand = [2. * 3. + 1., 2. * 5. + 10. + 1., 2. * 5. + 10. + 1., 2. * 5. + 10. + 1.];
    assert_eq!(m.tell(&[numbers("x", &x)]).unwrap().values, by_hand);
    if !cc() { return }
    let said = run_c("inf", &m.c("m"), &x.iter().map(|v| format!("{{{}}}", c_float(*v))).collect::<Vec<_>>());
    assert_eq!(said, by_hand);
}

/// A tree goes left when the cell is the cut or less. A cut lies between two values of the table, and as a float it
/// may land on the upper one. Then the C sends that value left and the model sends it right.
#[test]
fn a_cut_between_two_floats_parts_them_in_c_as_in_the_model() {
    // Floats above 2^24 are 2 apart. 16777219 lies in the middle of two of them, and to the nearest float it is the
    // upper one, 16777220 (IEEE 754, ties to even: 16777218 = 2 * 8388609, 16777220 = 2 * 8388610).
    let (below, cut, above) = (16777218., 16777219., 16777220.);
    assert_eq!((below as f32 as f64, above as f32 as f64, cut as f32 as f64), (below, above, above));
    let m = model("Tree", "[]", &format!("[{}]", number_input("x", 0., false)), &format!("{{\"Trees\":{{\"start\":[0.0],\"trees\":[{{\"nodes\":[{{\"cell\":0,\"cut\":{cut:?},\"left\":-1,\"right\":-2}}],\"leaves\":[10.0,20.0],\"of\":null}}],\"mean\":false,\"classes\":false}}}}"));
    let x = [below, above, -below, -above];
    let by_hand = [10., 20., 10., 10.];
    assert_eq!(m.tell(&[numbers("x", &x)]).unwrap().values, by_hand);
    // The same below zero, where the nearest float of -16777219 is the lower one.
    let n = model("Tree", "[]", &format!("[{}]", number_input("x", 0., false)), &format!("{{\"Trees\":{{\"start\":[0.0],\"trees\":[{{\"nodes\":[{{\"cell\":0,\"cut\":{:?},\"left\":-1,\"right\":-2}}],\"leaves\":[10.0,20.0],\"of\":null}}],\"mean\":false,\"classes\":false}}}}", -cut));
    let by_hand_below = [20., 20., 20., 10.];
    assert_eq!(n.tell(&[numbers("x", &x)]).unwrap().values, by_hand_below);
    if !cc() { return }
    let rows: Vec<String> = x.iter().map(|v| format!("{{{}}}", c_float(*v))).collect();
    assert_eq!(run_c("cut", &m.c("m"), &rows), by_hand);
    assert_eq!(run_c("cut-below", &n.c("m"), &rows), by_hand_below);
}

/// Numbers by chance that are the same each time (xorshift64, Marsaglia 2003, https://doi.org/10.18637/jss.v008.i14).
struct Chance(u64);

impl Chance {
    /// From 0 to 1, and a float, so the C gets the very number that the model got.
    fn part(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        f64::from(((self.0 >> 40) as f32) / 16777216.)
    }
}

fn words(name: &str, v: &[&str]) -> Column {
    let mut w: Vec<String> = vec![];
    let rows = v.iter().map(|x| match w.iter().position(|y| y == x) { Some(i) => i as u32, None => { w.push(x.to_string()); w.len() as u32 - 1 } }).collect();
    Column { name: name.into(), values: Values::Words { rows, words: w } }
}

/// Every kind, learned from a table with empty cells, is asked in C about rows that it knows, rows with empty cells,
/// rows without end, rows far outside, and words that it never saw. All cells are floats, so both get the same rows.
#[test]
fn every_kind_tells_the_same_in_c_also_for_odd_rows() {
    use std::sync::atomic::AtomicBool;
    if !cc() { return }
    let n = 500;
    let mut d = Chance(0x2545_f491_4f6c_dd1d);
    let mut t: Vec<f64> = (0..n).map(|_| d.part()).collect();
    let l: Vec<f64> = (0..n).map(|_| d.part() * 3.).collect();
    let kind: Vec<&str> = (0..n).map(|_| if d.part() < 0.5 { "old" } else { "new" }).collect();
    let amps: Vec<f64> = (0..n).map(|i| 2. + 20. * t[i] * t[i] + 4. * l[i] * t[i] + if kind[i] == "old" { 3. } else { 0. } + 0.2 * (d.part() - 0.5)).collect();
    let state: Vec<&str> = (0..n).map(|i| if t[i] * l[i] > 1.2 { "hot" } else if t[i] < 0.2 { "cold" } else { "fine" }).collect();
    // Some cells of the throttle are empty where it learns.
    (0..n).step_by(9).for_each(|i| t[i] = f64::NAN);
    let all = vec![numbers("throttle", &t), numbers("load", &l), words("kind", &kind), numbers("amps", &amps), words("state", &state)];
    // The rows to ask about: 150 of the table, and odd ones.
    let mut ask: Vec<(f64, f64, &str)> = (0..150).map(|i| (t[i], l[i], kind[i])).collect();
    ask.extend([(f64::NAN, f64::NAN, "old"), (f64::INFINITY, 1., "new"), (0.5, f64::NEG_INFINITY, "old"), (5., 1., "brand new"), (-3., 40., ""), (0.5, 1.5, "brand new"), (1e30, -1e30, "new"), (0., 0., "old")]);
    let table = vec![numbers("throttle", &ask.iter().map(|a| a.0).collect::<Vec<_>>()), numbers("load", &ask.iter().map(|a| a.1).collect::<Vec<_>>()), words("kind", &ask.iter().map(|a| a.2).collect::<Vec<_>>())];
    let from = ["throttle".to_string(), "load".to_string(), "kind".to_string()];
    let mut differ = vec![];
    for target in ["amps", "state"] {
        let c = quarter_learn::contest(&all, target, &from, &quarter_learn::Split::Mixed, &AtomicBool::new(false), &|_| {}).unwrap().unwrap();
        for trial in &c.trials {
            let m = quarter_learn::build(&all, &c, trial.kind, &AtomicBool::new(false)).unwrap().unwrap();
            let Input::Words { words: known, .. } = &m.inputs[2] else { panic!() };
            let rows: Vec<String> = ask.iter().map(|a| format!("{{{}, {}, {}}}", c_float(a.0), c_float(a.1), known.iter().position(|w| w == a.2).map_or(-1, |p| p as i64))).collect();
            let said = run_c(&format!("all-{target}-{}", trial.kind.word()), &m.c("m"), &rows);
            let told = m.tell(&table).unwrap().values;
            assert_eq!(said.len(), told.len());
            for (i, (s, t)) in said.iter().zip(&told).enumerate() {
                // A float holds 7 digits, and the sums of a model lose a few of them.
                let same = if target == "amps" { (s - t).abs() <= 2e-4 * t.abs().max(1.) } else { s == t };
                if !same { differ.push(format!("{target} {:?} row {i} {:?}: C {s}, model {t}", trial.kind, ask[i])) }
            }
        }
    }
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
}
