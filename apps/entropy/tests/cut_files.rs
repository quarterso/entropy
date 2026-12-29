//! Every kind of file that Entropy reads, cut at every byte (at 400 places when it is over 20 KB) and opened through the door
//! a person uses. A cut must never panic and never hang, and it must never give an answer that rests on the part that is
//! gone. A cut that leaves the file whole (only the last line end gone, or a whole line fewer) may be answered.
//!
//! The kinds: CSV (examples/mean/fill-few.csv, the smallest in this folder), TSV (the repository has no TSV for Entropy, so
//! the smallest possible one is written here), JSON (a metrics file for `entropy runs`), JSON Lines and Parquet (through the SQL
//! engine, as `entropy sql`), Excel (a workbook that the test writes, as tests/lists.rs does), notebooks, flow files and
//! checks.toml (examples/mean/checks.toml, through `entropy check`).
#![cfg(feature = "sql")]

mod close_common;

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

fn points(len: usize) -> Vec<usize> {
    if len <= 20_000 {
        (0..len).collect()
    } else {
        let mut v: Vec<usize> = (0..400).map(|i| i * len / 400).collect();
        v.extend([len - 3, len - 2, len - 1]);
        v
    }
}

/// Runs `f` on its own thread: a panic or no answer in 20 seconds is the failure of that cut, and says which.
fn guarded<T: Send + 'static>(what: &str, cut: usize, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(v) => v,
        Err(RecvTimeoutError::Timeout) => panic!("{what} cut at byte {cut}: no answer in 20 seconds"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} cut at byte {cut}: it panicked"),
    }
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("entropy-cutfiles-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn example(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(rel)).unwrap()
}

/// Text kinds: a cut that ends where a line ends is a shorter file that is whole.
fn at_line_end(cut: &str) -> bool {
    cut.is_empty() || cut.ends_with('\n')
}

// ---------------------------------------------------------------- CSV and TSV

fn table_kind(name: &str, file: &str, text: &str) {
    let d = folder(name);
    let full = text.to_string();
    let whole = std::sync::Arc::new(entropy::workbook::Book::read(file, full.as_bytes()).unwrap());
    for k in points(full.len()) {
        let cut = full[..k].to_string();
        let mid_line = !at_line_end(&cut);
        // The door of every check: the table reader. A cut mid-line is an error, or it says that the file may be cut.
        let c = cut.clone();
        let (sheet, raw) = guarded(name, k, move || (entropy::sheet::Sheet::read(c.as_bytes()), entropy::tidy::Raw::read(c.as_bytes())));
        if mid_line {
            if let Ok(s) = &sheet {
                assert!(s.gap_words(&[]).is_some(), "{name} cut at byte {k} ({cut:?}): read as a whole table, and a number may be cut");
            }
            if let Ok(r) = &raw {
                assert!(r.torn().is_some(), "{name} cut at byte {k} ({cut:?}): the tidy reader takes it as whole");
            }
        }
        // The door of `entropy lists`: the whole file against the cut one is never "the same" when something is gone.
        let (c, w, file) = (cut.clone(), whole.clone(), file.to_string());
        let code = guarded(name, k, move || {
            entropy::workbook::Book::read(&file, c.as_bytes()).map(|b| entropy::lists_out::sum(&entropy::lists::Work::new([w, std::sync::Arc::new(b)])).exit_code())
        });
        if k < full.len() - 1 {
            if let Ok(code) = code {
                // Only the last line end gone leaves the same list, and so does a cut inside the white space at its end.
                assert!(code != 0 || full.trim_end() == cut.trim_end(), "{name} cut at byte {k} ({cut:?}): lists says the same");
            }
        }
    }
    // The command line, for a few: it ends with a code and no panic.
    for k in [0, full.len() / 3, full.len() / 2, full.len() - 1] {
        let f = d.join(file);
        std::fs::write(&f, &full[..k]).unwrap();
        for cmd in [vec!["dupes"], vec!["missing"]] {
            let mut a = cmd.clone();
            a.push(f.to_str().unwrap());
            let (code, _, e) = close_common::entropy(&d, &a);
            assert!(code >= 0 && code != 101 && !e.contains("panicked"), "{name} {cmd:?} cut at {k}: {code} {e}");
            if !at_line_end(&full[..k]) {
                assert!(code != 0, "{name} {cmd:?} cut at byte {k}: said 0 for a file that may be cut");
            }
        }
    }
}

#[test]
fn csv_cut_at_every_byte() {
    table_kind("csv", "fill-few.csv", &example("mean/fill-few.csv"));
}

#[test]
fn tsv_cut_at_every_byte() {
    table_kind("tsv", "two.tsv", "x\ty\n1\t2.5\n3\t4.5\n5\t6.5\n");
}

// ---------------------------------------------------------------- JSON metrics

#[test]
fn json_metrics_cut_at_every_byte() {
    let d = folder("json");
    let full = "{\"loss\": 0.21, \"eval\": {\"acc\": 0.88, \"f1\": 0.8}, \"epochs\": 10}\n";
    let whole: serde_json::Value = serde_json::from_str(full).unwrap();
    for k in points(full.len()) {
        let at = d.join("m.json");
        std::fs::write(&at, &full[..k]).unwrap();
        let a = at.clone();
        let r = guarded("json", k, move || entropy::runs::RunMetrics::read(&a));
        let same = serde_json::from_str::<serde_json::Value>(&full[..k]).is_ok_and(|v| v == whole);
        if !same {
            assert!(r.is_err(), "json cut at byte {k} ({:?}): read as metrics", &full[..k]);
        }
    }
}

// ---------------------------------------------------------------- JSON Lines and Parquet, through the SQL engine

fn count(at: &Path) -> Result<usize, String> {
    let lake = quarter_query::Lake::new()?;
    lake.open(&at.to_string_lossy())?;
    let a = lake.ask("select count(*) as n from t", 10)?;
    match &a.columns[0].cells {
        quarter_query::Cells::Numbers(v) => Ok(v[0] as usize),
        quarter_query::Cells::Words(w) => w[0].parse().map_err(|_| "no count".to_string()),
    }
}

#[test]
fn json_lines_cut_at_every_byte() {
    let d = folder("jsonl");
    let full = "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n{\"a\":3,\"b\":\"z\"}\n";
    for k in points(full.len()) {
        let at = d.join("t.jsonl");
        std::fs::write(&at, &full[..k]).unwrap();
        let a = at.clone();
        let r = guarded("jsonl", k, move || count(&a));
        let rest = full[..k].rsplit('\n').next().unwrap_or("");
        let whole_lines = full[..k].lines().filter(|l| serde_json::from_str::<serde_json::Value>(l).is_ok()).count();
        if !rest.is_empty() && serde_json::from_str::<serde_json::Value>(rest).is_err() {
            assert!(r.is_err(), "jsonl cut at byte {k} ({:?}): answered {r:?}", &full[..k]);
        } else if let Ok(n) = r {
            assert_eq!(n, whole_lines, "jsonl cut at byte {k}: counted rows that are not there");
        }
    }
}

#[test]
fn parquet_cut_at_every_byte() {
    let d = folder("parquet");
    let csv = d.join("t.csv");
    std::fs::write(&csv, "a,b\n1,x\n2,y\n3,z\n").unwrap();
    let lake = quarter_query::Lake::new().unwrap();
    lake.open(&csv.to_string_lossy()).unwrap();
    let whole = d.join("whole").join("t.parquet");
    std::fs::create_dir_all(whole.parent().unwrap()).unwrap();
    lake.write("select * from t", &whole).unwrap();
    let bytes = std::fs::read(&whole).unwrap();
    assert_eq!(count(&whole), Ok(3), "the whole file counts 3 rows");
    for k in points(bytes.len()) {
        let at = d.join("cut").join("t.parquet");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, &bytes[..k]).unwrap();
        let a = at.clone();
        let r = guarded("parquet", k, move || count(&a));
        assert!(r.is_err(), "parquet cut at byte {k} of {}: answered {r:?}", bytes.len());
    }
}

// ---------------------------------------------------------------- Excel

/// A workbook of the sheets that are given as their own XML: name, attributes, and what stands in <worksheet>.
fn xlsx_book(sheets: &[(&str, &str, &str)], calc: &str) -> Vec<u8> {
    let rels = |b: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let each = |f: &dyn Fn(usize) -> String| (0..sheets.len()).map(f).collect::<String>();
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let mut put = |n: &str, t: String| {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    };
    put("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>".into()));
    put("xl/workbook.xml", format!("<workbook xmlns:r=\"r\"><sheets>{}</sheets>{calc}</workbook>", each(&|i| format!("<sheet name=\"{}\" sheetId=\"{i}\" {} r:id=\"s{i}\"/>", sheets[i].0, sheets[i].1))));
    put("xl/_rels/workbook.xml.rels", rels(each(&|i| format!("<Relationship Id=\"s{i}\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>")) + "<Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"/xl/styles.xml\"/><Relationship Id=\"ss\" Type=\"http://x/sharedStrings\" Target=\"sharedStrings.xml\"/>"));
    // Style 1 is a day, 2 is five digits with zeros before them.
    put("xl/styles.xml", "<styleSheet><numFmts><numFmt numFmtId=\"170\" formatCode=\"00000\"/><numFmt numFmtId=\"171\" formatCode=\"[h]:mm\"/></numFmts><cellStyleXfs><xf numFmtId=\"14\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"170\"/><xf numFmtId=\"171\"/><xf numFmtId=\"20\"/></cellXfs></styleSheet>".into());
    put("xl/sharedStrings.xml", "<sst><si><t>Part number</t></si><si><r><t>10 </t></r><r><t>k&#937; &amp; 5 %</t></r><rPh><t>spoken</t></rPh></si></sst>".into());
    for (i, s) in sheets.iter().enumerate() {
        put(&format!("xl/worksheets/sheet{i}.xml"), format!("<worksheet>{}</worksheet>", s.2));
    }
    z.finish().unwrap().into_inner()
}

/// Rows of cells, each as "n:5" a number, "d:46371" a day, "z:123" shown as 00123, "f:" a formula without its result,
/// "e:#REF!" an error, "b:1" yes, or words.
fn xrows(r: &[&[&str]]) -> String {
    let cell = |x: usize, y: usize, s: &str| {
        let at = format!("{}{}", entropy::workbook::letters(x), y + 1);
        match s.split_once(':').unwrap_or(("", s)) {
            (_, "") if s.is_empty() => String::new(),
            ("n", v) => format!("<c r=\"{at}\"><v>{v}</v></c>"),
            ("d", v) => format!("<c r=\"{at}\" s=\"1\"><v>{v}</v></c>"),
            ("z", v) => format!("<c r=\"{at}\" s=\"2\"><v>{v}</v></c>"),
            ("f", v) => format!("<c r=\"{at}\"><f>SUM(A1:A2)</f>{}</c>", if v.is_empty() { "<v></v>".into() } else { format!("<v>{v}</v>") }),
            ("e", v) => format!("<c r=\"{at}\" t=\"e\"><v>{v}</v></c>"),
            ("b", v) => format!("<c r=\"{at}\" t=\"b\"><v>{v}</v></c>"),
            _ => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{}</t></is></c>", s.replace('&', "&amp;").replace('<', "&lt;")),
        }
    };
    format!("<sheetData>{}</sheetData>", r.iter().enumerate().map(|(y, r)| format!("<row r=\"{}\">{}</row>", y + 1, r.iter().enumerate().map(|(x, s)| cell(x, y, s)).collect::<String>())).collect::<String>())
}


/// A workbook of one sheet with a header and three rows.
fn xlsx() -> Vec<u8> {
    xlsx_book(&[("S", "", &xrows(&[&["Part", "Qty"], &["A1", "n:1"], &["A2", "n:2"], &["A3", "n:3"]]))], "")
}

#[test]
fn excel_cut_at_every_byte() {
    let bytes = xlsx();
    assert!(entropy::workbook::Book::read("w.xlsx", &bytes).is_ok(), "the whole workbook is read");
    for k in points(bytes.len()) {
        let cut = bytes[..k].to_vec();
        // An error, or a book that says (in its Not checked lines) that it is no workbook.
        let r = guarded("xlsx", k, move || entropy::workbook::Book::read("w.xlsx", &cut).map(|b| b.missing.len()));
        assert!(matches!(r, Err(_) | Ok(1..)), "xlsx cut at byte {k} of {}: read as a workbook, and nothing is said", bytes.len());
    }
}

// ---------------------------------------------------------------- notebooks

#[test]
fn notebook_cut_at_every_byte() {
    let full = "{\"cells\":[{\"cell_type\":\"code\",\"source\":[\"print(1)\"],\"outputs\":[],\"execution_count\":null,\"metadata\":{}},{\"cell_type\":\"markdown\",\"source\":[\"# Title\"],\"metadata\":{}}],\"metadata\":{},\"nbformat\":4,\"nbformat_minor\":5}\n";
    assert!(entropy::notebook::Notebook::read(full).is_ok());
    let whole: serde_json::Value = serde_json::from_str(full).unwrap();
    for k in points(full.len()) {
        let cut = full[..k].to_string();
        let same = serde_json::from_str::<serde_json::Value>(&cut).is_ok_and(|v| v == whole);
        let c = cut.clone();
        let r = guarded("notebook", k, move || entropy::notebook::Notebook::read(&c).map(|_| ()));
        if !same {
            assert!(r.is_err(), "notebook cut at byte {k} ({cut:?}): read as a notebook");
        }
    }
}

// ---------------------------------------------------------------- flow files

#[test]
fn flow_file_cut_at_every_byte() {
    let full = "name = \"Flights\"\nevery = \"day 06:30\"\n\n[[step]]\nname = \"fetch\"\nrun = \"echo made\"\nretry = 12\nlimit = \"10 min\"\n\n[[step]]\nname = \"clean\"\nneeds = [\"fetch\"]\nsql = \"select 1\"\nto = \"clean.csv\"\n";
    assert!(entropy::flow::Flow::read_text(full).is_ok());
    for k in points(full.len()) {
        let cut = full[..k].to_string();
        let c = cut.clone();
        let r = guarded("flow", k, move || entropy::flow::Flow::read_text(&c).map(|f| f.steps.len()));
        if !at_line_end(&cut) {
            assert!(r.is_err(), "flow file cut at byte {k} ({cut:?}): taken as whole, with {r:?}");
        }
    }
}

// ---------------------------------------------------------------- checks.toml, through `entropy check`

#[test]
fn checks_toml_cut_at_every_byte() {
    let d = folder("toml");
    let full = example("mean/checks.toml");
    std::fs::write(d.join("fill.csv"), example("mean/fill.csv")).unwrap();
    let csv = d.join("fill.csv").to_string_lossy().into_owned();
    // The whole file: the checks of fill.csv are read. They ask for a target, which `check` does not judge: exit 5.
    std::fs::write(d.join("checks.toml"), &full).unwrap();
    let (code, o, e) = close_common::entropy(&d, &["check", &csv]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("not checked   fill is on target 500"), "{o}{e}");
    for k in points(full.len()) {
        std::fs::write(d.join("checks.toml"), &full[..k]).unwrap();
        let (code, o, e) = close_common::entropy(&d, &["check", &csv]);
        assert!(code >= 0 && code != 101 && !e.contains("panicked"), "checks.toml cut at byte {k}: {code} {e}");
        if !at_line_end(&full[..k]) {
            assert_eq!(code, 2, "checks.toml cut at byte {k} ({:?}): {code} {o}{e}", &full[..k]);
        }
    }
}
