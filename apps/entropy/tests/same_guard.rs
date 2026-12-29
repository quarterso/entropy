//! A dashboard, a report, the proof of a fix, a step of a pipeline and a folder of test runs ask the same before they judge a limit as
//! every command does: is the file whole, was the table changed by Entropy, are the rows of a column in one unit. And the capability
//! gives the answer that the study gives.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use std::path::Path;

const TORN: &str = "id,amps\n1,12\n2,5";
const WHOLE: &str = "id,amps\n1,12\n2,5\n";
const CHANGED: &str = "# entropy changed this table: 1 of 3 rows of raw.csv left out as outliers of amps: row 3.\nid,amps\n1,12\n2,5\n";
const TWO_UNITS: &str = "board,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n";
const ONE_UNIT: &str = "board,Iq,Iq_unit\n1,900,uA\n2,1100,uA\n3,850,uA\n";

fn read(d: &Path, name: &str) -> String {
    std::fs::read_to_string(d.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// One tile over one question, at most `most`.
fn tile(title: &str, sql: &str, most: f64) -> String {
    format!("[[tile]]\ntitle = \"{title}\"\nsql = '''{sql}'''\nmost = {most}\n")
}

fn dash(files: &str, tiles: &str) -> String {
    format!("title = \"T\"\nrefresh = 1\nfiles = [{files}]\n{tiles}")
}

/// The dashboard once: the exit code and the page.
fn page(d: &Path) -> (i32, String) {
    let (code, o, e) = entropy(d, &["dashboard", "dash.toml", "--to", "page.html"]);
    assert!(code == 0 || code == 5, "{code} {o}{e}");
    (code, read(d, "page.html"))
}

/// The file ends inside of its last number, which may have been 5, 50 or 500. At most 40 is not known to hold.
#[test]
fn a_tile_over_a_file_that_ends_inside_its_last_number_is_not_checked() {
    let d = folder("tile-torn");
    put(&d, "dash.toml", &dash("\"runs.csv\", \"other.csv\"", &(tile("Most", "select max(amps) from runs", 40.) + &tile("Other", "select max(v) from other", 9.))));
    put(&d, "other.csv", "id,v\n1,3\n2,4\n");
    put(&d, "runs.csv", TORN);
    let (code, p) = page(&d);
    assert_eq!(code, 5, "{p}");
    assert!(p.contains("Not checked, at most 40") && p.contains("no line end") && !p.contains("PASS, at most 40"), "{p}");
    // The file beside it is whole, and its tile keeps its answer.
    assert!(p.contains("PASS, at most 9"), "{p}");
    put(&d, "runs.csv", WHOLE);
    let (code, p) = page(&d);
    assert!(code == 0 && p.contains("PASS, at most 40") && p.contains("PASS, at most 9") && !p.contains("Not checked"), "{p}");
    put(&d, "runs.csv", "id,amps\n1,12\n2,50\n");
    let (code, p) = page(&d);
    assert!(code == 5 && p.contains("FAIL, at most 40"), "{p}");
}

/// A table with rows left out is judged by no command, and by no tile. And 3.1 mA is over 2000 uA, though 3.1 is under 2000.
#[test]
fn a_tile_over_a_changed_table_or_two_units_is_not_checked() {
    let d = folder("tile-changed");
    put(&d, "dash.toml", &dash("\"runs.csv\"", &tile("Most", "select max(amps) from runs", 40.)));
    put(&d, "runs.csv", CHANGED);
    let (code, p) = page(&d);
    assert!(code == 5 && p.contains("Not checked, at most 40") && p.contains("changed by Entropy") && !p.contains("PASS"), "{p}");
    let all = tile("Iq", "select max(\"Iq\") from iq", 2000.);
    put(&d, "dash.toml", &dash("\"iq.csv\"", &all));
    put(&d, "iq.csv", TWO_UNITS);
    let (code, p) = page(&d);
    assert!(code == 5 && p.contains("Not checked, at most 2000") && p.contains("Iq is not in one unit") && !p.contains("PASS"), "{p}");
    put(&d, "iq.csv", ONE_UNIT);
    let (code, p) = page(&d);
    assert!(code == 0 && p.contains("PASS, at most 2000"), "{p}");
    // "U.O.M." is a column of units as well.
    for (text, exit) in [(TWO_UNITS, 5), (ONE_UNIT, 0)] {
        put(&d, "iq.csv", &text.replace("Iq_unit", "U.O.M."));
        let (code, p) = page(&d);
        assert!(code == exit && p.contains("Not checked, at most 2000") == (exit == 5) && p.contains("PASS, at most 2000") == (exit == 0), "{code} {p}");
    }
    // A question that takes care of the units is answered, and so is one that is not about the current.
    put(&d, "iq.csv", TWO_UNITS);
    put(&d, "dash.toml", &dash("\"iq.csv\"", &(tile("In uA", "select max(case when \"Iq_unit\" = 'mA' then \"Iq\" * 1000 else \"Iq\" end) from iq", 4000.) + &tile("Boards", "select count(board) from iq", 5.))));
    let (code, p) = page(&d);
    assert!(code == 0 && p.contains("PASS, at most 4000") && p.contains("PASS, at most 5"), "{p}");
}

/// The engine reads a table under every ending that it does not know as text, and a tile over such a file asks the same as over a .csv.
#[test]
fn a_tile_asks_the_same_whatever_the_ending_of_the_file_is() {
    let d = folder("tile-endings");
    for name in ["runs.out", "runs.tab", "runs.psv"] {
        put(&d, "dash.toml", &dash(&format!("\"{name}\""), &tile("Most", "select max(amps) from runs", 40.)));
        for (text, why) in [(TORN, "no line end"), (CHANGED, "changed by Entropy")] {
            put(&d, name, text);
            let (code, p) = page(&d);
            assert!(code == 5 && p.contains("Not checked, at most 40") && p.contains(why) && !p.contains("PASS"), "{name}: {code} {p}");
        }
        // Letter by letter, 100,5 is not more than 40.
        put(&d, name, "id;amps\n1;100,5\n2;5,5\n");
        let (code, p) = page(&d);
        assert!(code == 5 && p.contains("FAIL, at most 40"), "{name}: {code} {p}");
        put(&d, name, WHOLE);
        let (code, p) = page(&d);
        assert!(code == 0 && p.contains("PASS, at most 40"), "{name}: {code} {p}");
    }
    put(&d, "dash.toml", &dash("\"iq.out\"", &tile("Iq", "select max(\"Iq\") from iq", 2000.)));
    for (text, exit) in [(TWO_UNITS, 5), (ONE_UNIT, 0)] {
        put(&d, "iq.out", text);
        let (code, p) = page(&d);
        assert!(code == exit && p.contains("Iq is not in one unit") == (exit == 5), "{code} {p}");
    }
}

/// The same rows in each kind of file that the SQL engine alone reads, as tables with this name.
fn kinds(d: &Path, name: &str, rows: &str) -> Vec<String> {
    let of = |ending: &str| format!("{name}.{ending}");
    put(d, &of("csv"), rows);
    let all = format!("select * from {name}");
    let (code, o, e) = entropy(d, &["sql", &all, &of("csv"), "--to", &of("parquet")]);
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = entropy(d, &["put", &all, &of("csv"), "--into", &of("sqlite"), "--table", name]);
    assert_eq!(code, 0, "{o}{e}");
    let records: Vec<String> = rows.lines().skip(1).map(|l| {
        let c: Vec<&str> = l.split(',').collect();
        format!("{{\"board\":{},\"Iq\":{},\"Iq_unit\":\"{}\"}}", c[0], c[1], c[2])
    }).collect();
    put(d, &of("jsonl"), &(records.join("\n") + "\n"));
    put(d, &of("json"), &format!("[{}]\n", records.join(",\n")));
    ["parquet", "sqlite", "jsonl", "json"].into_iter().map(of).collect()
}

/// 3.1 mA is 3100 uA, over the limit of 2000, whatever kind of file it stands in. A file in one unit has its answer, both ways.
#[test]
fn a_limit_over_parquet_json_and_a_database_asks_for_the_units_too() {
    let d = folder("engine-guard");
    let most = |table: &str| format!("select max(\"Iq\") from {table}");
    for (table, rows) in [("two", TWO_UNITS), ("one", ONE_UNIT)] {
        let mixed = table == "two";
        for file in kinds(&d, table, rows) {
            let why = format!("{file}: Iq is not in one unit: the column Iq_unit gives uA in 2 rows and mA in 1 row");
            let files = format!("\"{file}\"");
            put(&d, "dash.toml", &dash(&files, &tile("Iq", &most(table), 2000.)));
            let (code, p) = page(&d);
            assert!((code == 5) == mixed && p.contains("Not checked, at most 2000") == mixed && p.contains(&why) == mixed && p.contains("PASS, at most 2000") != mixed, "{file}: {code} {p}");
            // 1100 is over 1000.
            put(&d, "dash.toml", &dash(&files, &tile("Iq", &most(table), 1000.)));
            let (code, p) = page(&d);
            assert!(code == 5 && p.contains("FAIL, at most 1000") != mixed, "{file}: {code} {p}");
            // A question that takes care of the units, and one that is not about the current.
            let careful = format!("select max(case when \"Iq_unit\" = 'mA' then \"Iq\" * 1000 else \"Iq\" end) from {table}");
            put(&d, "dash.toml", &dash(&files, &(tile("In uA", &careful, 4000.) + &tile("Boards", &format!("select count(board) from {table}"), 5.))));
            let (code, p) = page(&d);
            assert!(code == 0 && p.contains("PASS, at most 4000") && p.contains("PASS, at most 5"), "{file}: {code} {p}");
            put(&d, "r.md", &format!("files: {file}\n{{{{ if select max(\"Iq\") <= 2000 from {table} }}}}It holds.{{{{ else }}}}It does not.{{{{ end }}}}\n"));
            let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "made.md"]);
            let made = read(&d, "made.md");
            assert!((code == 5) == mixed && made.contains(&why) == mixed && made.contains("Careful") == mixed, "{file}: {code} {o}{e} {made}");
            put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"limit\"\nfrom = [{files}]\ncheck = '''select max(\"Iq\") <= 2000 from {table}'''\n"));
            let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
            let said = o + &e;
            assert!(code == i32::from(mixed) && said.contains(&format!("Not checked. {why}")) == mixed, "{file}: {code} {said}");
        }
    }
    // Two tables of one database: only the one that the question names counts.
    let (code, o, e) = entropy(&d, &["put", "select * from one", "one.csv", "--into", "two.sqlite", "--table", "one"]);
    assert_eq!(code, 0, "{o}{e}");
    put(&d, "dash.toml", &dash("\"two.sqlite\"", &tile("Iq", &most("one"), 2000.)));
    let (code, p) = page(&d);
    assert!(code == 0 && p.contains("PASS, at most 2000"), "{code} {p}");
}

/// The pipeline of the guide: the first step writes a Parquet file, and the second one holds a limit against it.
#[test]
fn a_check_of_what_a_step_before_wrote_asks_for_the_units() {
    for (rows, exit) in [(TWO_UNITS, 1), (ONE_UNIT, 0)] {
        let d = folder("flow-parquet");
        put(&d, "raw.csv", rows);
        put(&d, "f.flow", "name = \"x\"\n[[step]]\nname = \"clean\"\nfrom = [\"raw.csv\"]\nsql = \"select * from raw\"\nto = \"clean.parquet\"\n[[step]]\nname = \"limit\"\nneeds = [\"clean\"]\nfrom = [\"clean.parquet\"]\ncheck = '''select max(\"Iq\") <= 2000 from clean'''\n");
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        let said = o + &e;
        assert!(code == exit && said.contains("Not checked. clean.parquet: Iq is not in one unit") == (exit == 1), "{code} {said}");
    }
}

/// Writes one line after the other to the end of a file while `during` runs.
fn logged<T>(file: &Path, during: impl FnOnce() -> T) -> T {
    logged_as(file, "7,12\n", during)
}

fn logged_as<T>(file: &Path, line: &str, during: impl FnOnce() -> T) -> T {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (over, began) = (AtomicBool::new(false), std::time::Instant::now());
    std::thread::scope(|s| {
        // Also when `during` fails, so that the thread ends.
        struct Ends<'a>(&'a AtomicBool);
        impl Drop for Ends<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let _ends = Ends(&over);
        s.spawn(|| {
            let mut f = std::fs::File::options().append(true).open(file).unwrap();
            while !over.load(Ordering::Relaxed) {
                f.write_all(line.as_bytes()).unwrap();
                std::thread::sleep(std::time::Duration::from_micros(300));
            }
        });
        let len = || file.metadata().unwrap().len();
        let was = len();
        while len() == was && began.elapsed().as_secs() < 60 {
            std::thread::yield_now();
        }
        during()
    })
}

/// A logger that never rests: at each look the file is another one than when it was opened, and no tile over it had an answer. A run
/// that happens once says what the whole lines give, and passes nothing: a copy that is still going on looks the same.
#[test]
fn a_file_that_a_logger_keeps_writing_to_has_its_answer() {
    let d = folder("tile-logger");
    put(&d, "dash.toml", &dash("\"runs.csv\"", &tile("Most", "select max(amps) from runs", 40.)));
    put(&d, "r.md", "files: runs.csv\n{{ if select max(amps) <= 40 from runs }}It holds.{{ else }}It does not.{{ end }}\n");
    for (first, most, word, says) in [("1,12", 12, "Not checked", "It holds."), ("1,55", 55, "FAIL", "It does not.")] {
        put(&d, "runs.csv", &format!("id,amps\n{first}\n"));
        let (code, p) = logged(&d.join("runs.csv"), || page(&d));
        assert!(code == 5 && p.contains(&format!("<p class=\"big\">{most}</p>")) && p.contains(&format!("{word}, at most 40")) && !p.contains("PASS"), "{code} {p}");
        assert!(p.contains("runs.csv was still being written when it was read, so more may follow. This is the answer over its first"), "{p}");
        let (code, o, e) = logged(&d.join("runs.csv"), || entropy(&d, &["write", "r.md", "--to", "made.md"]));
        let made = read(&d, "made.md");
        assert!(code == 5 && made.contains(says) && made.contains("Careful: runs.csv was still being written when it was read"), "{code} {o}{e} {made}");
        assert_eq!(made.matches("Careful").count(), 1, "{made}");
        // The file at rest: the ordinary answer over the whole of it.
        let (exit, answer) = if most > 40 { (5, "FAIL, at most 40") } else { (0, "PASS, at most 40") };
        let (code, p) = page(&d);
        assert!(code == exit && p.contains(answer) && !p.contains("being written"), "{code} {p}");
        let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "made.md"]);
        let made = read(&d, "made.md");
        assert!(code == 0 && made.contains(says) && !made.contains("Careful") && !made.contains("being written"), "{code} {o}{e} {made}");
    }
}

/// The same for a logger that writes a record of JSON on each line. A value beyond the limit is a FAIL while it goes on.
#[test]
fn json_lines_that_a_logger_keeps_writing_to_have_their_answer() {
    let d = folder("tile-logger-json");
    let file = d.join("runs.jsonl");
    put(&d, "dash.toml", &dash("\"runs.jsonl\"", &tile("Most", "select max(amps) from runs", 40.)));
    put(&d, "r.md", "files: runs.jsonl\n{{ if select max(amps) <= 40 from runs }}It holds.{{ else }}It does not.{{ end }}\n");
    for (most, word, says) in [(12, "Not checked", "It holds."), (55, "FAIL", "It does not.")] {
        put(&d, "runs.jsonl", &format!("{{\"amps\":{most}}}\n"));
        let (code, p) = logged_as(&file, "{\"amps\":12}\n", || page(&d));
        assert!(code == 5 && p.contains(&format!("<p class=\"big\">{most}</p>")) && p.contains(&format!("{word}, at most 40")) && !p.contains("PASS"), "{code} {p}");
        assert!(p.contains("runs.jsonl was still being written when it was read, so more may follow. This is the answer over its first"), "{p}");
        let (code, o, e) = logged_as(&file, "{\"amps\":12}\n", || entropy(&d, &["write", "r.md", "--to", "made.md"]));
        let made = read(&d, "made.md");
        assert!(code == 5 && made.contains(says) && made.contains("Careful: runs.jsonl was still being written when it was read"), "{code} {o}{e} {made}");
        // The file at rest: the ordinary answer over the whole of it.
        let (exit, answer) = if most > 40 { (5, "FAIL, at most 40") } else { (0, "PASS, at most 40") };
        let (code, p) = page(&d);
        assert!(code == exit && p.contains(answer) && !p.contains("being written"), "{code} {p}");
    }
}

/// A program that is ended when the test ends, also when it fails.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a command that goes on by itself.
fn start(d: &Path, args: &[&str]) -> Running {
    Running(std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(d).env("HOME", me()).env("XDG_CONFIG_HOME", me()).env("APPDATA", me()).stdout(std::process::Stdio::null()).spawn().unwrap())
}

/// With --watch the next look replaces the answer, so the word may stand, with the lines and the time beside it. When the logger has
/// ended, the answer is over the whole file.
#[test]
fn a_page_that_is_made_again_passes_the_lines_that_a_logger_wrote_so_far() {
    let d = folder("tile-logger-watch");
    put(&d, "dash.toml", &dash("\"runs.csv\"", &tile("Most", "select max(amps) from runs", 40.)));
    put(&d, "r.md", "files: runs.csv\n{{ if select max(amps) <= 40 from runs }}It holds.{{ else }}It does not.{{ end }}\n");
    put(&d, "runs.csv", "id,amps\n1,12\n");
    let until = |file: &str, what: &str, fits: &dyn Fn(&str) -> bool| {
        let began = std::time::Instant::now();
        loop {
            let p = std::fs::read_to_string(d.join(file)).unwrap_or_default();
            if fits(&p) {
                return;
            }
            assert!(began.elapsed().as_secs() < 60, "{what}: not within 60 seconds: {p}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    let so_far = "runs.csv is being written to. This is the answer over its first ";
    let _runs = logged(&d.join("runs.csv"), || {
        let runs = (start(&d, &["dashboard", "dash.toml", "--to", "page.html", "--watch"]), start(&d, &["write", "r.md", "--to", "made.md", "--watch"]));
        until("page.html", "the lines so far", &|p| p.contains("PASS, at most 40") && p.contains(so_far) && p.contains(" lines, as it stood at "));
        until("made.md", "the lines so far", &|p| p.contains("It holds.") && p.contains(so_far) && !p.contains("Careful"));
        runs
    });
    until("page.html", "the whole file", &|p| p.contains("PASS, at most 40") && !p.contains("being written"));
    until("made.md", "the whole file", &|p| p.contains("It holds.") && !p.contains("being written"));
}

/// A logger that is in the middle of a line, or has just made its file, leaves the page a page: the tile says why it is not checked,
/// and has its answer when the line is there.
#[test]
fn a_file_that_is_being_written_does_not_take_the_page_away() {
    let d = folder("tile-watch");
    put(&d, "dash.toml", &dash("\"runs.csv\"", &tile("Most", "select max(amps) from runs", 40.)));
    put(&d, "runs.csv", WHOLE);
    let _run = start(&d, &["dashboard", "dash.toml", "--to", "page.html", "--watch"]);
    let until = |what: &str| {
        let began = std::time::Instant::now();
        loop {
            // The page is put in place whole, so it can be read at any time.
            let p = std::fs::read_to_string(d.join("page.html")).unwrap_or_default();
            assert!(p.is_empty() || p.contains("<h2>Most</h2>") && !p.contains("<h2>Not checked</h2>"), "{p}");
            if p.contains(what) {
                return p;
            }
            assert!(began.elapsed().as_secs() < 60, "{what}: not within 60 seconds: {p}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    until("PASS, at most 40");
    put(&d, "runs.csv", "id,amps\n1,12\n2,5\n3,1");
    let p = until("Not checked, at most 40");
    assert!(p.contains("no line end") && !p.contains("PASS"), "{p}");
    put(&d, "runs.csv", "id,amps\n1,12\n2,5\n3,17\n");
    until("PASS, at most 40");
    // Made again and still empty: there is no table yet.
    put(&d, "runs.csv", "");
    until("Not checked");
    put(&d, "runs.csv", "id,amps\n1,12\n2,55\n");
    until("FAIL, at most 40");
}

/// The sentence behind an if is a verdict, as in a tile.
#[test]
fn a_report_says_that_its_yes_is_over_a_cut_or_a_changed_table() {
    let d = folder("write-guard");
    put(&d, "r.md", "files: runs.csv\n{{ if select max(amps) <= 40 from runs }}It holds.{{ else }}It does not.{{ end }}\n");
    for (text, why) in [(TORN, "no line end"), (CHANGED, "changed by Entropy")] {
        put(&d, "runs.csv", text);
        let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "made.md"]);
        assert!(code == 5 && read(&d, "made.md").contains("Careful") && read(&d, "made.md").contains(why), "{code} {o}{e}");
    }
    put(&d, "runs.csv", WHOLE);
    let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "whole.md"]);
    assert!(code == 0 && read(&d, "whole.md").contains("It holds.") && !read(&d, "whole.md").contains("Careful"), "{code} {o}{e}");
}

#[test]
fn a_proof_over_a_cut_or_a_changed_table_is_open() {
    let d = folder("proof-guard");
    let act = |s: &str| format!("[[{s}]]\naction = \"a\"\nowner = \"Ada\"\ndue = \"2026-11-20\"\ndone = \"2026-11-19\"\n");
    put(&d, "c.toml", &format!("number = \"C-1\"\ncustomer = \"K\"\npart = \"P\"\nreceived = \"2026-11-01\"\nproblem = \"hot\"\nextent = \"9 parts\"\nteam = [\"Ada\"]\nanswered = \"2026-12-01\"\nclosed = \"2026-12-02\"\nclosed_by = \"Ada\"\n{}[cause]\nwhy = \"w\"\nevidence = \"e\"\nescape = \"s\"\nescape_evidence = \"f\"\n{}[proof]\nquestion = \"select max(amps) <= 40 from runs\"\nfiles = [\"runs.csv\"]\nseen = \"2026-11-25\"\n{}", act("containment"), act("corrective"), act("preventive")));
    let go = || entropy(&d, &["capa", "c.toml", "--on", "2026-12-20"]);
    for (text, why) in [(TORN, "no line end"), (CHANGED, "changed by Entropy")] {
        put(&d, "runs.csv", text);
        let (code, o, e) = go();
        assert!(code != 0 && o.lines().any(|l| l.contains("open  D6 proof") && l.contains(why)), "{why}: {code} {o}{e}");
    }
    put(&d, "runs.csv", WHOLE);
    let (code, o, e) = go();
    assert!(code == 0 && o.contains("is true in runs.csv"), "{code} {o}{e}");
}

/// `holds` of a pipeline passes nothing on a changed table or on two units, and `check` neither.
#[test]
fn a_check_of_a_pipeline_is_not_passed_on_a_changed_table_or_two_units() {
    let d = folder("flow-guard");
    let go = |file: &str, text: &str, check: &str| {
        put(&d, file, text);
        put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"limit\"\nfrom = [\"{file}\"]\ncheck = '''{check}'''\n"));
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        (code, o + &e)
    };
    let (code, said) = go("runs.csv", CHANGED, "select max(amps) <= 40 from runs");
    assert!(code == 1 && said.contains("Not checked. runs.csv: this table was changed by Entropy") && !said.contains("Passed"), "{code} {said}");
    let (code, said) = go("iq.csv", TWO_UNITS, "select max(\"Iq\") <= 2000 from iq");
    assert!(code == 1 && said.contains("Iq is not in one unit") && !said.contains("Passed"), "{code} {said}");
    for (file, text, check) in [("runs.csv", WHOLE, "select max(amps) <= 40 from runs"), ("iq.csv", ONE_UNIT, "select max(\"Iq\") <= 2000 from iq"), ("iq.csv", TWO_UNITS, "select count(*) = 3 from iq")] {
        let (code, said) = go(file, text, check);
        assert_eq!(code, 0, "{check}: {said}");
    }
}

/// Five runs of three boards. In the second one a board gave 3.1 mA among uA, or Entropy left a row out.
#[test]
fn a_run_with_two_units_or_a_changed_table_is_held_against_no_limit() {
    let d = folder("runs-guard");
    std::fs::create_dir(d.join("runs")).unwrap();
    let run = |k: i32, second: &str| format!("board,Iq,Iq_unit\n1,{},uA\n2,{second}\n3,{},uA\n", 900 + k % 2, 850 + k % 2);
    for k in 1..=5 {
        put(&d.join("runs"), &format!("run{k}.csv"), &run(k, "1100,uA"));
    }
    let go = |to: &str| {
        let (code, o, e) = entropy(&d, &["testruns", "runs", "--columns", "Iq", "--most", "2000", "--to", to]);
        (code, o + &e, read(&d, to))
    };
    let (code, said, p) = go("good.html");
    assert!(code == 0 && p.matches(">inside<").count() == 5, "{code} {said}");
    for (text, why, to) in [(run(2, "3.1,mA"), "Iq is not in one unit", "units.html"), (format!("# entropy changed this table: 1 row left out\n{}", run(2, "1100,uA")), "changed by Entropy", "changed.html")] {
        put(&d.join("runs"), "run2.csv", &text);
        let (code, said, p) = go(to);
        assert!(code == 5 && said.contains("Not checked: run2.csv: ") && said.contains(why), "{code} {said}");
        assert!(p.matches(">inside<").count() == 4 && p.contains("<td class=\"open\">Not checked</td>"), "{p}");
    }
    put(&d.join("runs"), "run2.csv", &run(2, "2100,uA"));
    let (code, said, _) = go("over.html");
    assert!(code == 1 && said.contains("1 runs are outside"), "{code} {said}");
}

/// Five runs, each in one unit, and the second in another one than the rest: 1.1 mA is under the limit of 1000 as a number, and it is
/// 1100 uA.
#[test]
fn runs_in_different_units_are_held_against_no_limit() {
    let d = folder("runs-units");
    std::fs::create_dir(d.join("runs")).unwrap();
    let all = |head: &str, row: &str, of: &dyn Fn(i32) -> (&'static str, &'static str, &'static str)| for k in 1..=5 {
        let (a, b, unit) = of(k);
        let line = |id: i32, v: &str| row.replace("ID", &id.to_string()).replace("V", v).replace("U", unit) + "\n";
        put(&d.join("runs"), &format!("run{k}.csv"), &(head.replace("U", unit) + "\n" + &line(1, a) + &line(2, b)));
    };
    let go = |to: &str| {
        let (code, o, e) = entropy(&d, &["testruns", "runs", "--columns", "Iq", "--most", "1000", "--to", to]);
        (code, o + &e, read(&d, to))
    };
    let micro = |k: i32| if k % 2 == 0 { ("901", "911") } else { ("900", "910") };
    let one = |k: i32| { let (a, b) = micro(k); (a, b, "uA") };
    let two = |k: i32| if k == 2 { ("0.9", "1.1", "mA") } else { one(k) };
    // The unit stands beside the values, in a column with their name or in one named unit, or in the heading.
    for (n, (head, row)) in [("board,Iq,Iq_unit", "ID,V,U"), ("board,Iq,unit", "ID,V,U"), ("board,Iq (U)", "ID,V")].into_iter().enumerate() {
        all(head, row, &two);
        let (code, said, p) = go(&format!("two{n}.html"));
        assert!(code == 5 && said.contains("Not checked: Iq is not in one unit in all runs: uA in run1.csv, run3.csv, run4.csv and 1 more, and mA in run2.csv."), "{head}: {code} {said}");
        assert!(!p.contains(">inside<") && !p.contains(">FAIL<") && p.matches("<td class=\"open\">Not checked</td>").count() == 5, "{head}: {p}");
        all(head, row, &one);
        let (code, said, p) = go(&format!("one{n}.html"));
        assert!(code == 0 && p.matches(">inside<").count() == 5, "{head}: {code} {said}");
    }
    // uA and \u{b5}A are one unit, and a column named unit may name the part that was tested.
    all("board,Iq,unit", "ID,V,U", &|k| { let (a, b) = micro(k); (a, b, if k == 2 { "\u{b5}A" } else { "uA" }) });
    assert_eq!(go("micro.html").0, 0);
    all("board,Iq,unit", "ID,V,U", &|k| { let (a, b) = micro(k); (a, b, ["SN1", "SN2", "SN3", "SN4", "SN5"][k as usize - 1]) });
    assert_eq!(go("parts.html").0, 0);
}

/// 200 values from 9 to 11 and one of 14.5, with at most 14: Cpk is over 1.33, and one part is bad. The study says FAIL, and the
/// command says the same sentence. Without that part both pass.
#[test]
fn the_capability_fails_for_a_value_beyond_a_limit_as_the_study_does() {
    let d = folder("cap-outside");
    // The same few steps again and again, about 10, close to a normal curve.
    let steps = [0., 0.3, -0.3, 0.1, -0.6, 0.6, -0.1, 0.2, -0.2, 0.9, -0.9, 0.4, -0.4];
    let rows = |more: &str| format!("x\n{}{more}", (0..208).map(|i| format!("{:.1}\n", 10. + steps[i % 13])).collect::<String>());
    put(&d, "bad.csv", &rows("14.5\n"));
    put(&d, "good.csv", &rows(""));
    let last = |o: &str| o.lines().find(|l| ["PASS", "FAIL", "Not checked"].iter().any(|w| l.starts_with(w))).unwrap_or_else(|| panic!("{o}")).to_string();
    let limits = ["x", "--least", "6", "--most", "14"];
    let (code, o, e) = entropy(&d, &[&["capability", "bad.csv"][..], &limits].concat());
    assert!(after(&o, "(Cpk ") > 1.33, "the index alone would pass: {o}");
    let said = last(&o);
    assert!(code == 1 && said.starts_with("FAIL. 1 of 209 values is beyond the limits. The smaller of Cpk and Ppk is "), "{code} {o}{e}");
    let (code, study, e) = entropy(&d, &[&["study", "bad.csv"][..], &limits].concat());
    assert!(code == 1 && study.contains(&said), "{code} {study}{e}");
    for index in ["cpk", "ppk"] {
        let (code, o, e) = entropy(&d, &[&["capability", "bad.csv"][..], &limits, &["--index", index]].concat());
        assert!(code == 1 && last(&o).starts_with("FAIL. 1 of 209 values is beyond the limits."), "{index}: {code} {o}{e}");
    }
    let (code, o, e) = entropy(&d, &[&["capability", "good.csv"][..], &limits].concat());
    assert!(code == 0 && last(&o).starts_with("PASS."), "{code} {o}{e}");
    // The 16 values of 10.9 are over 10.8, and the index of 0.39 is over the 0.3 asked for. At 10.9 they are on the limit, which is inside.
    let near = |most: &str| entropy(&d, &["capability", "good.csv", "x", "--least", "6", "--most", most, "--required", "0.3"]);
    let (code, o, e) = near("10.8");
    assert!(code == 1 && last(&o).starts_with("FAIL. 16 of 208 values are beyond the limits."), "{code} {o}{e}");
    let (code, o, e) = near("10.9");
    assert!(code == 0 && last(&o).starts_with("PASS."), "{code} {o}{e}");
}
