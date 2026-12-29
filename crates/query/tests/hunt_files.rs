//! JSON Lines read whole, and file names with the signs of a pattern taken letter for letter.

use quarter_query::{Cells, Lake};

fn one(l: &Lake, q: &str) -> Vec<f64> {
    let a = l.ask(q, 10).unwrap();
    a.columns.iter().map(|c| match &c.cells { Cells::Numbers(v) => v[0], Cells::Words(w) => panic!("words: {w:?}") }).collect()
}

fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("quarter-hunt-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// 1000 whole numbers, and then 12.9 with a key that was not there before.
#[test]
fn hunt_json_lines_are_typed_by_every_record() {
    let d = folder("jsonl");
    let file = d.join("log.jsonl");
    std::fs::write(&file, format!("{}{{\"amps\":12.9,\"error\":\"overcurrent\"}}\n", "{\"amps\":12}\n".repeat(1000))).unwrap();
    let l = Lake::new().unwrap();
    l.add(&file).unwrap();
    assert_eq!(one(&l, "select max(amps), count(error), count(*) from log"), [12.9, 1., 1001.]);
    std::fs::remove_dir_all(d).unwrap();
}

/// "run[1].parquet" is that file, not every file that the pattern would name.
#[test]
fn hunt_brackets_in_a_name_are_no_pattern() {
    let base = folder("glob");
    let d = base.join("day [2]");
    std::fs::create_dir_all(&d).unwrap();
    let l = Lake::new().unwrap();
    // Made under plain names and then renamed, so that only the reading is looked at here.
    for (name, v) in [("run1.parquet", 1), ("run[1].parquet", 2)] {
        l.write(&format!("select {v} as v"), &base.join("made.parquet")).unwrap();
        std::fs::rename(base.join("made.parquet"), d.join(name)).unwrap();
    }
    std::fs::write(d.join("log[2].jsonl"), "{\"v\":3}\n").unwrap();
    std::fs::write(d.join("x[1].csv"), "v\n4\n").unwrap();
    for (name, v) in [("run[1].parquet", 2.), ("log[2].jsonl", 3.), ("x[1].csv", 4.)] {
        let l = Lake::new().unwrap();
        let t = l.add(&d.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(t.columns.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["v"], "{name}");
        assert_eq!(one(&l, &format!("select sum(v) from {}", t.name)), [v], "{name}");
    }
    // An answer is written under the name that was asked for.
    let out = d.join("out[1].csv");
    assert_eq!(l.write("select 5 as v", &out).unwrap().0, 1);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "v\n5\n");
    std::fs::remove_dir_all(base).unwrap();
}

/// 0.1 kept in 32 bits is 0.10000000149011612 when it is widened, and then it was above a limit of 0.1. It is the 0.1 that was written.
#[test]
fn a_number_of_32_bits_is_the_decimal_that_was_written() {
    let d = folder("float32");
    let l = Lake::new().unwrap();
    l.write("select cast(0.1 as real) as a, cast(-40.1 as real) as b, cast(16777216 as real) as c", &d.join("log.parquet")).unwrap();
    let t = l.add(&d.join("log.parquet")).unwrap();
    assert!(t.columns.iter().all(|c| c.1 == "Float32"), "{t:?}");
    assert_eq!(one(&l, "select a, b, c from log"), [0.1, -40.1, 16_777_216.]);
    std::fs::remove_dir_all(d).unwrap();
}

/// The engine reads a file again for each question. One that is held stays the table that it was, whatever a logger adds to it, also
/// where a column of it is read again as text and where Entropy wrote a line on top.
#[test]
fn a_file_that_is_held_stays_as_it_was() {
    use std::io::Write;
    let d = folder("held");
    let (file, noted) = (d.join("run [1].out"), d.join("noted.csv"));
    let l = Lake::new().unwrap();
    for (f, text) in [(&file, "part;amps\n00123;12\n123;5\n"), (&noted, "# entropy changed this table: 1 row left out\nid,amps\n1,3\n")] {
        // More is in the file already than what is held.
        std::fs::write(f, format!("{text}7")).unwrap();
        l.hold(f, text.into()).unwrap();
    }
    let t = l.add(&file).unwrap();
    assert_eq!((t.name.as_str(), t.columns.len()), ("run_1", 2), "{t:?}");
    let other = l.add(&noted).unwrap();
    assert_eq!(other.columns.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["id", "amps"]);
    let q = "select count(*), max(amps) from run_1";
    assert_eq!(one(&l, q), [2., 12.]);
    std::fs::File::options().append(true).open(&file).unwrap().write_all(b"7;55\n").unwrap();
    assert_eq!(one(&l, q), [2., 12.]);
    let t = l.keep_text(&t.name, &file, &["part".into()]).unwrap();
    assert!(t.columns[0].1.starts_with("Utf8"), "{t:?}");
    assert_eq!(one(&l, "select count(distinct part), max(amps) from run_1"), [2., 12.]);
    assert_eq!(one(&l, "select max(amps) from noted"), [3.]);
    // Not held, it is what stands in the file now.
    let l = Lake::new().unwrap();
    l.add(&file).unwrap();
    assert_eq!(one(&l, q), [3., 55.]);
    // The same for a file with a record on each line, whose types come from the records that are held.
    let log = d.join("log.jsonl");
    let l = Lake::new().unwrap();
    std::fs::write(&log, "{\"amps\":12}\n{\"amps\":5.5}\n{\"am").unwrap();
    l.hold(&log, b"{\"amps\":12}\n{\"amps\":5.5}\n".to_vec()).unwrap();
    let t = l.add(&log).unwrap();
    assert_eq!((t.name.as_str(), t.columns.len()), ("log", 1), "{t:?}");
    std::fs::File::options().append(true).open(&log).unwrap().write_all(b"ps\":55}\n").unwrap();
    assert_eq!(one(&l, "select count(*), max(amps), min(amps) from log"), [2., 12., 5.5]);
    // A row that would be skipped as a line of Entropy is refused, as it is in a file.
    assert!(l.hold(&noted, b"# entropy changed this table: x\nid\n#7\n".to_vec()).unwrap_err().contains("begins with #"));
    std::fs::remove_dir_all(d).unwrap();
}
