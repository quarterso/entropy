//! A table as an Excel workbook (.xlsx): the names in the first row and every row below them, on one sheet. A number is a
//! number, a date is a date, and a text is never a formula, whatever it begins with. What a sheet cannot hold is refused,
//! never cut.

use std::io::{BufRead, Seek, Write};
use std::path::{Path, PathBuf};

use quarter_query::{Cells, Column, Lake, Rows, Value};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// What a sheet of Excel takes, below the row of names.
const MOST_ROWS: usize = 1_048_575;
const MOST_COLUMNS: usize = 16_384;
const MOST_LETTERS: usize = 32_767;
/// The most rows of an answer that are held to be written as Parquet with its marks.
const MOST_HELD: usize = 5_000_000;

/// What is told of a table that has a cell such as null, NaN or a dash, see [`Lake::tell`]. In an answer the engine has nothing for such a
/// cell, as it has for an empty one, and an empty cell passes a check where few of them are empty. So with this said of a table that the
/// question names, no cell of the file is empty.
pub const MARKED: &str = "a table that the query reads has a cell such as null, NaN or a dash, which says that a reading went wrong. So each empty cell of the answer is written as null, and in a column of numbers of a Parquet file as NaN. A row that the query leaves out is not in the file";

pub fn is_workbook(to: &Path) -> bool {
    to.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
}

/// Writes the answer to a question into a file of the kind that its ending says: a workbook here, CSV or Parquet by the
/// SQL engine. Says how many rows, and what has to be known about them. An empty cell of the answer is a mark where a table that was read
/// has one, see [`MARKED`].
pub fn answer(lake: &Lake, sql: &str, to: &Path) -> Result<(usize, Vec<String>), String> {
    let wrong = marked(lake, sql)?;
    if is_workbook(to) {
        let mut a = sheet_rows(lake, sql)?;
        if wrong {
            for (y, row) in a.rows.iter_mut().enumerate() {
                // A dash under the names would be read as a unit.
                row.iter_mut().filter(|v| **v == Value::Empty || y == 0 && matches!(v, Value::Text(t) if dash(t.as_bytes()))).for_each(|v| *v = Value::Text("null".into()));
            }
        }
        save(to, &a.names, &a.rows)?;
        return Ok((a.rows.len(), once_each(a.notes)));
    }
    if !wrong {
        return lake.write(sql, to);
    }
    if is_parquet(to) {
        return parquet(lake, sql, to);
    }
    let (first, second) = (half_of(to), half_of(to));
    let said = |e: std::io::Error| format!("{}: {e}", to.display());
    let done = lake.write(sql, &first).map_err(|e| e.replace(&first.display().to_string(), &to.display().to_string())).and_then(|(n, notes)| {
        let from = std::io::BufReader::new(std::fs::File::open(&first).map_err(said)?);
        let mut out = std::io::BufWriter::new(std::fs::OpenOptions::new().write(true).create_new(true).open(&second).map_err(said)?);
        nulls(from, &mut out).and_then(|()| out.flush()).map_err(said)?;
        drop(out);
        std::fs::rename(&second, to).map_err(said)?;
        Ok((n, once_each(notes)))
    });
    let _ = std::fs::remove_file(&first);
    if done.is_err() {
        let _ = std::fs::remove_file(&second);
    }
    done
}

/// Whether a table that this question names has a cell that says that a reading went wrong. The question itself is not asked: it stands
/// behind a question for nothing, as a remark, since the engine goes by the names in the text.
pub(crate) fn marked(lake: &Lake, sql: &str) -> Result<bool, String> {
    // No name of its own for the column: a table of that name, such as x.csv, would be named by every question.
    let a = lake.rows(&format!("select 1 -- {}", sql.replace(['\n', '\r'], " ")), 1)?;
    Ok(a.notes.iter().any(|n| n == MARKED))
}

/// The notes of an answer, with [`MARKED`] said once for all of its tables.
fn once_each(mut notes: Vec<String>) -> Vec<String> {
    let mut seen = false;
    notes.retain(|n| n != MARKED || !std::mem::replace(&mut seen, true));
    notes
}

fn dash(cell: &[u8]) -> bool {
    matches!(cell, b"-" | b"--")
}

fn is_parquet(to: &Path) -> bool {
    to.extension().is_some_and(|e| e.eq_ignore_ascii_case("parquet") || e.eq_ignore_ascii_case("pq"))
}

/// A name beside a file for what is not whole yet, with the same ending, since that picks the kind.
fn half_of(to: &Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let part = |x: Option<&std::ffi::OsStr>| x.unwrap_or_default().to_string_lossy().into_owned();
    to.with_file_name(format!(".{}.{}-{}.marks.{}", part(to.file_stem()), std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), part(to.extension())))
}

/// The answer row by row, as many as a sheet of Excel holds.
fn sheet_rows(lake: &Lake, sql: &str) -> Result<Rows, String> {
    let a = lake.rows(sql, MOST_ROWS)?;
    if a.more {
        return Err(format!("the answer has more than {MOST_ROWS} rows, and a sheet of Excel holds no more. Save it as CSV or Parquet"));
    }
    Ok(a)
}

/// Copies a CSV file of the engine, with the word null in each empty cell below the names. A cell can hold line ends in quotes.
fn nulls(mut from: impl BufRead, to: &mut impl Write) -> std::io::Result<()> {
    let (mut cell, mut quoted, mut line) = (Vec::<u8>::new(), false, 0usize);
    loop {
        let part = from.fill_buf()?;
        if part.is_empty() {
            // The last line has an end too, so nothing is left but in a file that is cut.
            return to.write_all(&cell);
        }
        for &b in part {
            quoted ^= b == b'"';
            if quoted || !matches!(b, b',' | b'\n') {
                cell.push(b);
                continue;
            }
            // A dash under the names would be read as a unit.
            let none = line > 0 && matches!(cell.as_slice(), b"" | b"\"\"") || line == 1 && dash(&cell);
            to.write_all(if none { &b"null"[..] } else { cell.as_slice() })?;
            to.write_all(&[b])?;
            cell.clear();
            line += usize::from(b == b'\n');
        }
        let n = part.len();
        from.consume(n);
    }
}

/// An answer as Parquet, where a table that was read has a mark. A column of numbers with an empty cell is decimal numbers with NaN there,
/// which Entropy reads as a mark. In whole numbers and exact decimals there is no NaN. Any other column with an empty cell is text with the
/// word null.
fn parquet(lake: &Lake, sql: &str, to: &Path) -> Result<(usize, Vec<String>), String> {
    let a = lake.ask(sql, MOST_HELD)?;
    if a.more {
        return Err(format!("a table that the query reads has a cell such as null or a dash, and the answer has more than {MOST_HELD} rows, too many to keep that in a Parquet file. Save it as CSV"));
    }
    let empty = |c: &Column| match &c.cells { Cells::Numbers(v) => v.iter().any(|x| x.is_nan()), Cells::Words(v) => v.iter().any(String::is_empty) };
    if !a.columns.iter().any(empty) {
        return lake.write(sql, to).map(|(n, notes)| (n, once_each(notes)));
    }
    let mut wrong = vec![];
    let columns: Vec<Column> = a.columns.into_iter().enumerate().map(|(i, c)| {
        if !empty(&c) {
            return c;
        }
        let Column { name, kind, cells } = c;
        let words: Vec<String> = match cells {
            Cells::Numbers(v) if kind != "Boolean" => {
                wrong.extend(v.iter().enumerate().filter(|x| x.1.is_nan()).map(|(row, _)| (i, row)));
                return Column { name, kind: "Float64".into(), cells: Cells::Numbers(v) };
            }
            Cells::Numbers(v) => v.iter().map(|x| String::from(if x.is_nan() { "null" } else if *x == 1. { "true" } else { "false" })).collect(),
            Cells::Words(v) => v.into_iter().map(|w| if w.is_empty() { "null".into() } else { w }).collect(),
        };
        Column { name, kind: "Utf8".into(), cells: Cells::Words(words) }
    }).collect();
    let n = typed(columns, &[], &wrong, to)?;
    // The notes that the engine has for the file, which it says when it writes.
    let mut notes = a.notes;
    notes.extend(a.remarks);
    notes.push(MARKED.into());
    Ok((n, notes))
}

/// Writes columns as Parquet, in the order of their rows. `wrong` names cells of columns of numbers, by the column and the row, that are NaN
/// in the file. Every other NaN is an empty cell. Each column has the type that its `kind` says.
fn typed(columns: Vec<Column>, times: &[(usize, f64)], wrong: &[(usize, usize)], to: &Path) -> Result<usize, String> {
    let rows = columns.first().map_or(0, |c| match &c.cells { Cells::Numbers(v) => v.len(), Cells::Words(v) => v.len() });
    let quoted = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
    let mut all = Vec::with_capacity(columns.len() + 2);
    // The name of each column in the file, its name while it is written, and its kind.
    let mut names: Vec<(String, String)> = vec![];
    for (i, c) in columns.into_iter().enumerate() {
        // An answer can have two columns of one name, and a file cannot.
        let name = (1..).map(|n| if n == 1 { c.name.clone() } else { format!("{} {n}", c.name) }).find(|n| !names.iter().any(|x| x.0 == *n)).unwrap_or_default();
        names.push((name, c.kind.clone()));
        all.push(Column { name: format!("c{i}"), ..c });
    }
    let mut at: Vec<usize> = wrong.iter().map(|w| w.0).collect();
    at.sort_unstable();
    at.dedup();
    for i in &at {
        let mut v = vec![f64::NAN; rows];
        wrong.iter().filter(|w| w.0 == *i).for_each(|w| v[w.1] = 1.);
        all.push(Column { name: format!("w{i}"), kind: "Float64".into(), cells: Cells::Numbers(v) });
    }
    // Not a name of the file, which would be taken in its place.
    let mut by = "place".to_string();
    while names.iter().any(|n| n.0.eq_ignore_ascii_case(&by)) {
        by.push('_');
    }
    all.push(Column { name: by.clone(), kind: "Float64".into(), cells: Cells::Numbers((0..rows).map(|r| r as f64).collect()) });
    let own = Lake::new()?;
    let t = own.add_timed(Path::new("answer"), &all, times)?;
    let ask = |as_they_were: bool| {
        let list: Vec<String> = names.iter().enumerate().map(|(i, (name, kind))| {
            let known = ["Int", "UInt", "Float32", "Decimal", "Boolean", "Date32", "Timestamp"].iter().any(|k| kind.starts_with(*k)) && !kind.starts_with("Interval");
            let what = if at.contains(&i) {
                format!("case when \"w{i}\" is null then \"c{i}\" else cast('NaN' as double) end")
            } else if as_they_were && known {
                format!("arrow_cast(\"c{i}\", '{}')", kind.replace('\'', "''"))
            } else {
                format!("\"c{i}\"")
            };
            format!("{what} as {}", quoted(name))
        }).collect();
        format!("select {} from {} order by {}", list.join(", "), crate::offers::quoted(&t.name), quoted(&by))
    };
    // A type that the engine cannot make again stays what it was read as: a number, or text.
    own.write(&ask(true), to).or_else(|_| own.write(&ask(false), to)).map(|x| x.0)
}

/// Writes a whole table that the window read into a file of the kind that its ending says, `from` being where it is from: how many rows, what
/// has to be known about them, and the columns that are text because a number does not say what their cells say. A mark such as null or a
/// dash is there in each kind of file: as its word in CSV and in a workbook, and as NaN in a column of numbers of a Parquet file.
pub fn whole(s: &crate::sheet::Sheet, from: &Path, to: &Path) -> Result<(usize, Vec<String>, Vec<String>), String> {
    let e = s.exported(|c| if is_parquet(to) { c.dates } else { !is_workbook(to) });
    if is_parquet(to) && !e.marks.is_empty() {
        let wrong: Vec<(usize, usize)> = e.marks.iter().map(|m| (m.0, m.1)).collect();
        return Ok((typed(e.columns, &e.times, &wrong, to)?, vec![], e.as_text));
    }
    let own = Lake::new()?;
    let t = own.add_timed(from, &e.columns, &e.times)?;
    let q = format!("select * from {}", crate::offers::quoted(&t.name));
    if e.marks.is_empty() {
        return answer(&own, &q, to).map(|(n, notes)| (n, notes, e.as_text));
    }
    let mut a = sheet_rows(&own, &q)?;
    for (column, row, word) in e.marks {
        match a.rows.get_mut(row).and_then(|r| r.get_mut(column)) {
            Some(v) if *v == Value::Empty => *v = Value::Text(word.into()),
            _ => return Err(format!("row {} was not written as it was read. Save the table as CSV", row + 1)),
        }
    }
    save(to, &a.names, &a.rows)?;
    Ok((a.rows.len(), a.notes, e.as_text))
}

/// The file is written beside the one that is there and takes its place only when it is whole.
fn save(to: &Path, names: &[String], rows: &[Vec<Value>]) -> Result<(), String> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let stem = to.file_stem().unwrap_or_default().to_string_lossy();
    let half = to.with_file_name(format!(".{stem}.{}-{}.half.xlsx", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let said = |e: std::io::Error| format!("{}: {e}", to.display());
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&half).map_err(said)?;
    let done = book(std::io::BufWriter::new(file), names, rows)
        .and_then(|mut out| out.flush().map_err(said))
        .and_then(|()| std::fs::rename(&half, to).map_err(said));
    if done.is_err() {
        let _ = std::fs::remove_file(&half);
    }
    done
}

/// A, B, ... Z, AA: the name of a column, the first being 0.
fn letters(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, char::from(b'A' + (i % 26) as u8));
        if i < 26 {
            return s;
        }
        i = i / 26 - 1;
    }
}

/// A text inside the XML of a sheet. Letters that XML cannot hold are written as Excel writes them (_x000D_), and words
/// that look like that already keep their underscore.
fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '_' if matches!(&s.as_bytes()[i..], [b'_', b'x', a, b, c, d, b'_', ..] if [a, b, c, d].iter().all(|h| h.is_ascii_hexdigit())) => out.push_str("_x005F_"),
            '\t' | '\n' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => out.push_str(&format!("_x{:04X}_", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

fn text(at: &str, s: &str, style: &str) -> String {
    format!("<c r=\"{at}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escaped(s))
}

fn cell(at: &str, v: &Value) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Number(n) => format!("<c r=\"{at}\"><v>{n:e}</v></c>"),
        Value::Text(s) => text(at, s, ""),
        Value::Yes(b) => format!("<c r=\"{at}\" t=\"b\"><v>{}</v></c>", u8::from(*b)),
        Value::Day(d) => format!("<c r=\"{at}\" s=\"2\"><v>{d}</v></c>"),
        Value::Moment(d) => format!("<c r=\"{at}\" s=\"3\"><v>{d}</v></c>"),
    }
}

/// How wide a column is, from its name and its first rows. A date in a narrow column is shown as ####.
fn width(name: &str, rows: &[Vec<Value>], k: usize) -> usize {
    rows.iter().take(500).map(|r| match r.get(k) {
        Some(Value::Text(s)) => s.chars().count(),
        Some(Value::Number(_)) => 12,
        Some(Value::Day(_)) => 10,
        Some(Value::Moment(_)) => 19,
        Some(Value::Yes(_)) => 5,
        _ => 0,
    }).chain([name.chars().count()]).max().unwrap_or(8).clamp(8, 60) + 2
}

/// Whether every text fits in a cell.
fn fits(names: &[String], rows: &[Vec<Value>]) -> Result<(), String> {
    // Excel counts a letter outside of the first 65,536 twice.
    let long = |s: &str| s.len() > MOST_LETTERS && s.encode_utf16().count() > MOST_LETTERS;
    if names.len() > MOST_COLUMNS {
        return Err(format!("the table has {} columns, and a sheet of Excel holds {MOST_COLUMNS}. Save it as CSV", names.len()));
    }
    if rows.len() > MOST_ROWS {
        return Err(format!("the table has {} rows, and a sheet of Excel holds {MOST_ROWS}. Save it as CSV or Parquet", rows.len()));
    }
    if names.iter().any(|n| long(n)) {
        return Err(format!("a column name is longer than the {MOST_LETTERS} letters that a cell of Excel holds. Save it as CSV"));
    }
    for (y, row) in rows.iter().enumerate() {
        if let Some(k) = row.iter().position(|v| matches!(v, Value::Text(s) if long(s))) {
            return Err(format!("row {} of {} holds more than the {MOST_LETTERS} letters that a cell of Excel takes. Save it as CSV", y + 1, names.get(k).map_or("a column", String::as_str)));
        }
    }
    Ok(())
}

/// The workbook, written into `to`.
pub fn book<W: Write + Seek>(to: W, names: &[String], rows: &[Vec<Value>]) -> Result<W, String> {
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const O: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const R: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const T: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    fits(names, rows)?;
    let mut z = ZipWriter::new(to);
    let parts = [
        ("[Content_Types].xml", format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{T}.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{T}.styles+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{T}.worksheet+xml\"/></Types>")),
        ("_rels/.rels", format!("{X}<Relationships xmlns=\"{R}\"><Relationship Id=\"rId1\" Type=\"{O}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", format!("{X}<workbook xmlns=\"{M}\" xmlns:r=\"{O}\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", format!("{X}<Relationships xmlns=\"{R}\"><Relationship Id=\"rId1\" Type=\"{O}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{O}/styles\" Target=\"styles.xml\"/></Relationships>")),
        ("xl/styles.xml", format!("{X}<styleSheet xmlns=\"{M}\"><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"yyyy\\-mm\\-dd\"/><numFmt numFmtId=\"165\" formatCode=\"yyyy\\-mm\\-dd\\ hh:mm:ss\"/></numFmts><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"4\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"165\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>")),
    ];
    let bad = |e: zip::result::ZipError| e.to_string();
    let lost = |e: std::io::Error| e.to_string();
    for (name, body) in parts {
        z.start_file(name, SimpleFileOptions::default()).map_err(bad)?;
        z.write_all(body.as_bytes()).map_err(lost)?;
    }
    z.start_file("xl/worksheets/sheet1.xml", SimpleFileOptions::default()).map_err(bad)?;
    let cols: String = names.iter().enumerate().map(|(k, n)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", k + 1, width(n, rows, k))).collect();
    let cols = if cols.is_empty() { cols } else { format!("<cols>{cols}</cols>") };
    let head: String = names.iter().enumerate().map(|(k, n)| text(&format!("{}1", letters(k)), n, " s=\"1\"")).collect();
    z.write_all(format!("{X}<worksheet xmlns=\"{M}\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>{cols}<sheetData><row r=\"1\">{head}</row>").as_bytes()).map_err(lost)?;
    // Row by row, so that a large table is not held a second time.
    for (y, row) in rows.iter().enumerate() {
        let cells: String = row.iter().enumerate().map(|(k, v)| cell(&format!("{}{}", letters(k), y + 2), v)).collect();
        z.write_all(format!("<row r=\"{}\">{cells}</row>", y + 2).as_bytes()).map_err(lost)?;
    }
    z.write_all(b"</sheetData></worksheet>").map_err(lost)?;
    z.finish().map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells in quotes can hold commas, quotes and line ends. The names stay as they are, also an empty one.
    #[test]
    fn only_the_empty_cells_below_the_names_become_null() {
        let made = |text: &str| {
            let mut out = vec![];
            // A few bytes at a time, as a large file comes in parts.
            nulls(std::io::BufReader::with_capacity(3, text.as_bytes()), &mut out).unwrap();
            String::from_utf8(out).unwrap()
        };
        assert_eq!(made("a,,b\n1,,\n,\"x, \"\"y\"\"\n,\",2\n"), "a,,b\n1,null,null\nnull,\"x, \"\"y\"\"\n,\",2\n");
        assert_eq!(made("a\n\"\"\n1\n"), "a\nnull\n1\n");
        // A dash right under the names would be read as a unit.
        assert_eq!(made("a,b\n-,--\n-,1\n"), "a,b\nnull,null\n-,1\n");
    }
}
