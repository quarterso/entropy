//! Rows 23, 20, 26, 27, 85, 32 and 29, round 3: stacking tables, renaming and dropping columns, cleaning text, dates and times,
//! lining two series up in time, transforming a skewed column, and units. Each test starts at a file, runs the command a person
//! runs, and reads the answer, the exit code and the new file back. Every number is worked by hand in the comment above it, or
//! comes from examples/normality/waits.csv (a file of the repository) and from the definitions named there.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

use std::path::Path;

/// The rows of a table file as cells, without the lines that begin with # (Entropy's own note), header first. The cells of these
/// tests have no commas in them.
fn table(path: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.starts_with('#')).map(|l| l.split(',').map(str::to_string).collect()).collect()
}

fn note(path: &str) -> String {
    std::fs::read_to_string(path).unwrap().lines().filter(|l| l.starts_with('#')).collect::<Vec<_>>().join("\n")
}

fn first_line(path: &str) -> String {
    std::fs::read_to_string(path).unwrap().lines().next().unwrap_or("").to_string()
}

fn out(d: &Path, name: &str) -> String {
    d.join(name).to_string_lossy().into_owned()
}

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|c| c.to_string()).collect()
}

const MADE: &str = "# entropy made this table:";
const CHANGED: &str = "# entropy changed this table:";

// ---------------------------------------------------------------- row 23: stack tables that have the same columns

/// a.csv has id, amps (A), name; b.csv has the same columns in another order. By name, not by place: b's row 3, 0.9, z lands
/// under the right names. 2 + 1 = 3 rows, none left out, and the last column says the file.
#[test]
fn row_23_tables_with_the_same_columns_are_stacked_by_name_and_say_the_file() {
    let d = folder("s23a");
    let a = put(&d, "a.csv", "id,amps (A),name\n1,0.5,x\n2,0.7,y\n");
    let b = put(&d, "b.csv", "name,id,amps (A)\nz,3,0.9\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["stack", &a, &b, "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["id", "amps (A)", "name", "source"]), row(&["1", "0.5", "x", "a.csv"]), row(&["2", "0.7", "y", "a.csv"]), row(&["3", "0.9", "z", "b.csv"])]);
    assert!(o.contains("a.csv (2 rows), b.csv (1 row). 3 rows, none left out.") && o.contains("b.csv has its columns in another order than the others. They were matched by name."), "{o}");
    assert!(first_line(&to).starts_with(MADE) && note(&to).contains("The column source says which file each row came from"), "{}", note(&to));
    // The files that were read are as they were.
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "id,amps (A),name\n1,0.5,x\n2,0.7,y\n");
    // The name of the column is a choice.
    let to2 = out(&d, "o2.csv");
    let (code, _, e) = entropy(&d, &["stack", &a, &b, "--source-column", "file", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to2)[0], row(&["id", "amps (A)", "name", "file"]));
}

/// c.csv has a column temp that a.csv lacks and lacks name. The union is id, amps (A), name, temp; a's rows are blank under temp,
/// c's row is blank under name; both are said, and the exit is 5 (the tables were not alike).
#[test]
fn row_23_a_missing_or_extra_column_is_said_and_stands_blank() {
    let d = folder("s23b");
    let a = put(&d, "a.csv", "id,amps (A),name\n1,0.5,x\n2,0.7,y\n");
    let c = put(&d, "c.csv", "id,amps (A),temp\n4,1.1,20\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["stack", &a, &c, "--to", &to]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("column temp is not in a.csv, only in c.csv. Its 2 rows stand blank there."), "{o}");
    assert!(o.contains("column name is not in c.csv, only in a.csv. Its 1 row stand blank there."), "{o}");
    assert_eq!(table(&to), vec![row(&["id", "amps (A)", "name", "temp", "source"]), row(&["1", "0.5", "x", "", "a.csv"]), row(&["2", "0.7", "y", "", "a.csv"]), row(&["4", "1.1", "", "20", "c.csv"])]);
    assert!(note(&to).contains("The tables were not alike"), "{}", note(&to));
}

/// d.csv has text under amps (A), where a.csv has numbers: said, never joined in silence.
#[test]
fn row_23_a_column_of_another_type_is_said() {
    let d = folder("s23c");
    let a = put(&d, "a.csv", "id,amps (A),name\n1,0.5,x\n2,0.7,y\n");
    let b = put(&d, "d.csv", "id,amps (A),name\n5,high,w\n");
    let to = out(&d, "o.csv");
    let (code, o, _) = entropy(&d, &["stack", &a, &b, "--to", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Differs: column amps (A) is numbers in a.csv, text in d.csv."), "{o}");
    assert_eq!(table(&to)[3], row(&["5", "high", "w", "d.csv"]));
    // Dates under numbers are another type too.
    let e = put(&d, "e.csv", "id,amps (A),name\n6,2026-12-21,w\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, _) = entropy(&d, &["stack", &a, &e, "--to", &to2]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("column amps (A) is numbers in a.csv, dates in e.csv."), "{o}");
}

/// The same name with another unit is two columns, and Entropy says that they are the same quantity: "amps (A)" and "amps (mA)".
#[test]
fn row_23_the_same_name_with_another_unit_is_not_joined_and_says_so() {
    let d = folder("s23d");
    let a = put(&d, "a.csv", "id,amps (A),name\n1,0.5,x\n");
    let e = put(&d, "e.csv", "id,amps (mA),name\n6,900,v\n");
    let to = out(&d, "o.csv");
    let (code, o, _) = entropy(&d, &["stack", &a, &e, "--to", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("have the same name and not the same unit") && o.contains("entropy convert"), "{o}");
    let t = table(&to);
    assert_eq!(t[0], row(&["id", "amps (A)", "name", "amps (mA)", "source"]));
    assert_eq!(t[2], row(&["6", "", "v", "900", "e.csv"]));
    // Names that differ only in capitals are two columns, and that is said.
    let f = put(&d, "f.csv", "ID,amps (A),name\n7,1,u\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, _) = entropy(&d, &["stack", &a, &f, "--to", &to2]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("differ only in capitals"), "{o}");
}

#[test]
fn row_23_what_cannot_be_stacked_is_refused_and_no_file_is_written() {
    let d = folder("s23e");
    let a = put(&d, "a.csv", "id,v\n1,2\n");
    let s = put(&d, "s.csv", "id,source\n1,2\n");
    let one = put(&d, "ragged.csv", "id,v\n1,2\n3\n");
    let empty = put(&d, "empty.csv", "");
    let to = out(&d, "o.csv");
    let nope = out(&d, "nope.csv");
    // In the words of the system that the test runs on.
    let not_there = std::io::Error::from_raw_os_error(2).to_string();
    for (args, why) in [
        (vec!["stack", a.as_str(), s.as_str(), "--to", to.as_str()], "already has a column source"),
        (vec!["stack", a.as_str(), a.as_str(), "--to", to.as_str()], "named twice"),
        (vec!["stack", a.as_str(), "--to", to.as_str()], "entropy stack FILE FILE"),
        (vec!["stack", a.as_str(), one.as_str(), "--to", to.as_str()], "line 3 has 1 cells"),
        (vec!["stack", a.as_str(), empty.as_str(), "--to", to.as_str()], "the file is empty"),
        (vec!["stack", a.as_str(), nope.as_str(), "--to", to.as_str()], not_there.as_str()),
        (vec!["stack", a.as_str(), s.as_str()], "--to NEW.csv"),
    ] {
        let (code, o, e) = entropy(&d, &args);
        assert_eq!(code, 2, "{args:?}: {o}{e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&to).exists());
    }
    // A file that exists is not written over, and neither is a file that was read.
    let b = put(&d, "b.csv", "id,v\n3,4\n");
    put(&d, "o.csv", "keep me\n");
    let (code, _, e) = entropy(&d, &["stack", &a, &b, "--to", &to]);
    assert_eq!(code, 2, "{e}");
    assert!(e.contains("already exists"), "{e}");
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "keep me\n");
    let (code, _, e) = entropy(&d, &["stack", &a, &b, "--to", &b]);
    assert_eq!(code, 2, "{e}");
}

/// Rows and names that begin with # survive, and a table that was changed by Entropy stays changed when it is stacked.
#[test]
fn row_23_names_with_hash_survive_and_a_changed_table_stays_changed() {
    let d = folder("s23f");
    let h1 = put(&d, "h1.csv", "#,Part,Qty\n\"#1\",bolt,4\n");
    let h2 = put(&d, "h2.csv", "#,Part,Qty\n\"#2\",nut,9\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["stack", &h1, &h2, "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["\"#\"", "Part", "Qty", "source"]), row(&["\"#1\"", "bolt", "4", "h1.csv"]), row(&["\"#2\"", "nut", "9", "h2.csv"])]);
    // Read again by another command: the three rows are there.
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["columns", &to, "--drop", "source", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2), vec![row(&["\"#\"", "Part", "Qty"]), row(&["\"#1\"", "bolt", "4"]), row(&["\"#2\"", "nut", "9"])]);
    // One of two tables was changed by Entropy: the stacked table says so, above its own note.
    let ch = put(&d, "ch.csv", "# entropy changed this table: 1 of 5 rows of x.csv left out as outliers of v: row 3.\nid,v\n1,2\n");
    let ok = put(&d, "ok.csv", "id,v\n3,4\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["stack", &ch, &ok, "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(first_line(&to3).starts_with(CHANGED), "{}", note(&to3));
    assert_eq!(entropy::tidy::notes_raw(Path::new(&to3)).len(), 2);
}

// ---------------------------------------------------------------- row 20: rename, reorder and drop columns

/// Speed (m/s) renamed v keeps its unit: v (m/s). Temp (C) is dropped, name goes first. The values are as they were.
#[test]
fn row_20_columns_are_renamed_ordered_and_dropped_and_the_unit_stays() {
    let d = folder("c20a");
    let f = put(&d, "f.csv", "Speed (m/s),Temp (C),name\n1.5,20,a\n2.5,21,b\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["columns", &f, "--rename", "Speed (m/s)=v", "--order", "name", "--drop", "Temp (C)", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["name", "v (m/s)"]), row(&["a", "1.5"]), row(&["b", "2.5"])]);
    assert!(o.contains("keeps its unit m/s: the new name is v (m/s)") && o.contains("dropped Temp (C)") && o.contains("2 rows, none left out"), "{o}");
    assert!(first_line(&to).starts_with(MADE), "names and layout only: {}", note(&to));
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "Speed (m/s),Temp (C),name\n1.5,20,a\n2.5,21,b\n");
    // The new table is read with the unit.
    let s = entropy::sheet::Sheet::read(&std::fs::read(&to).unwrap()).unwrap();
    assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("name", ""), ("v", "m/s")]);
    // Several renames, a swap of two names, and brackets that stay brackets.
    let g = put(&d, "g.csv", "a,b [kg]\n1,2\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["columns", &g, "--rename", "a=b [kg]", "--rename", "b [kg]=a", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2), vec![row(&["b [kg]", "a [kg]"]), row(&["1", "2"])]);
}

/// A unit changed by a new name is not a conversion: refused, unless --relabel says the old unit was wrong, and then the table
/// is a changed one.
#[test]
fn row_20_a_new_unit_in_a_name_converts_nothing_and_is_refused_or_marked() {
    let d = folder("c20b");
    let f = put(&d, "f.csv", "speed (m/s),b\n1,2\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["columns", &f, "--rename", "speed (m/s)=speed (km/h)", "--to", &to]);
    assert_eq!(code, 2, "{o}{e}");
    assert!(e.contains("does not convert anything") && e.contains("entropy convert"), "{e}");
    assert!(!Path::new(&to).exists());
    let (code, o, e) = entropy(&d, &["columns", &f, "--rename", "speed (m/s)=speed (km/h)", "--relabel", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["speed (km/h)", "b"]), row(&["1", "2"])]);
    assert!(first_line(&to).starts_with(CHANGED) && o.contains("No value was converted"), "{o}");
}

#[test]
fn row_20_what_cannot_be_done_is_refused() {
    let d = folder("c20c");
    let f = put(&d, "f.csv", "speed (m/s),b\n1,2\n");
    let to = out(&d, "o.csv");
    for (args, why) in [
        (vec!["--rename", "b=speed (m/s)"], "would both be called"),
        (vec!["--rename", "b=SPEED (m/s)"], "differ only in capitals"),
        (vec!["--rename", "zzz=q"], "there is no column zzz"),
        (vec!["--rename", "b"], "needs OLD=NEW"),
        (vec!["--rename", "b="], "empty"),
        (vec!["--drop", "speed (m/s),b"], "every column would be dropped"),
        (vec!["--drop", "b", "--rename", "b=c"], "is dropped, so it cannot be renamed"),
        (vec!["--drop", "b", "--order", "b"], "it is dropped"),
        (vec!["--order", "speed (m/s),speed (m/s)"], "named twice"),
        (vec!["--order", "nothing"], "there is no column nothing"),
        (vec!["--drop", "b,b"], "named twice"),
        (vec!["--relabel"], "give --rename"),
        (vec![], "give --rename"),
    ] {
        let mut all = vec!["columns", f.as_str()];
        all.extend(args.iter().copied());
        all.extend(["--to", to.as_str()]);
        let (code, o, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {o}{e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&to).exists(), "{args:?}");
    }
}

/// A column named # first stays first and quoted; with another column in front it needs no quotes; a row that begins with # is
/// kept.
#[test]
fn row_20_a_column_named_hash_and_rows_that_begin_with_hash_survive() {
    let d = folder("c20d");
    let f = put(&d, "f.csv", "#,Part,Qty\n\"#1\",bolt,4\n\"#2\",nut,9\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["columns", &f, "--rename", "Part=Item", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["\"#\"", "Item", "Qty"]), row(&["\"#1\"", "bolt", "4"]), row(&["\"#2\"", "nut", "9"])]);
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["columns", &f, "--order", "Qty", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2), vec![row(&["Qty", "#", "Part"]), row(&["4", "#1", "bolt"]), row(&["9", "#2", "nut"])]);
    // And the table with the # column in the middle is read again by the same command.
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["columns", &to2, "--drop", "Qty", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3), vec![row(&["\"#\"", "Part"]), row(&["\"#1\"", "bolt"]), row(&["\"#2\"", "nut"])]);
    let to4 = out(&d, "o4.csv");
    let (code, _, e) = entropy(&d, &["columns", &f, "--drop", "#", "--to", &to4]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to4), vec![row(&["Part", "Qty"]), row(&["bolt", "4"]), row(&["nut", "9"])]);
}

// ---------------------------------------------------------------- row 26: clean text columns

/// Row 1 "  Alice  Smith " is trimmed to "Alice  Smith" (the two spaces inside stay), row 2 BOB JONES and row 3
/// carol-ann o'neil become Title Case: after a space or a hyphen a capital, the rest small. Row 4 is blank and stays blank.
/// 3 of 4 cells change. Only words changed, so the table is a made one.
#[test]
fn row_26_text_is_trimmed_and_cased_and_blank_stays_blank() {
    let d = folder("t26a");
    let f = put(&d, "f.csv", "id,name\n1,\"  Alice  Smith \"\n2,BOB JONES\n3,carol-ann o'neil\n4,\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["text", &f, "name", "--trim", "--case", "title", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["id", "name"]), row(&["1", "Alice  Smith"]), row(&["2", "Bob Jones"]), row(&["3", "Carol-Ann O'neil"]), row(&["4", ""])]);
    assert!(o.contains("3 cells of 4 changed") && o.contains("Title case"), "{o}");
    assert!(first_line(&to).starts_with(MADE), "{}", note(&to));
    for (case, want) in [("lower", "bob jones"), ("upper", "BOB JONES")] {
        let t = out(&d, &format!("{case}.csv"));
        let (code, _, e) = entropy(&d, &["text", &f, "name", "--case", case, "--to", &t]);
        assert_eq!(code, 0, "{e}");
        assert_eq!(table(&t)[2], row(&["2", want]));
    }
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "id,name\n1,\"  Alice  Smith \"\n2,BOB JONES\n3,carol-ann o'neil\n4,\n");
}

/// A pattern replaces: "(555) 123-4567" without its non-digits is 5551234567, and "555-0000" is 5550000. Words became numbers,
/// so the table is a changed one and limits are not judged on it. A trim of " 5 " to "5" is the same number and changes nothing
/// that was measured.
#[test]
fn row_26_a_pattern_replaces_and_a_number_that_changes_marks_the_table_changed() {
    let d = folder("t26b");
    let f = put(&d, "f.csv", "id,tel\n1,(555) 123-4567\n2,555-0000\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["text", &f, "tel", "--replace", "[^0-9]", "--with", "", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["id", "tel"]), row(&["1", "5551234567"]), row(&["2", "5550000"])]);
    assert!(first_line(&to).starts_with(CHANGED) && o.contains("so limits are not judged"), "{o}");
    // A group can be used again: $1.
    let g = put(&d, "g.csv", "id,code\n1,AB-12\n2,CD-7\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["text", &g, "code", "--replace", "([A-Z]+)-(\\d+)", "--with", "$2:$1", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2)[1..], [row(&["1", "12:AB"]), row(&["2", "7:CD"])]);
    assert!(first_line(&to2).starts_with(MADE));
    // The same number with other spaces around it is not a change of a measured value.
    let h = put(&d, "h.csv", "id,v\n1, 5 \n2,6\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["text", &h, "v", "--trim", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3)[1..], [row(&["1", "5"]), row(&["2", "6"])]);
    assert!(first_line(&to3).starts_with(MADE) && o.contains("1 cell of 2 changed"), "{o}");
    // 5 to 7 is another number.
    let to4 = out(&d, "o4.csv");
    let (code, _, e) = entropy(&d, &["text", &h, "v", "--replace", "5", "--with", "7", "--to", &to4]);
    assert_eq!(code, 0, "{e}");
    assert!(first_line(&to4).starts_with(CHANGED));
}

/// Extract: the first group of -(\d+) in AB-123, CD-45, none is 123, 45 and blank (1 of 3 had no match: exit 5). Split at ";"
/// into last and first, trimmed: "Smith; John" is Smith and John, "Single" has one part: first is blank (1 of 3 fewer parts).
#[test]
fn row_26_a_part_is_extracted_and_a_cell_is_split_into_columns() {
    let d = folder("t26c");
    let f = put(&d, "f.csv", "id,code,full\n1,AB-123,Smith; John\n2,CD-45,Doe; Jane\n3,none,Single\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["text", &f, "code", "--extract", "-(\\d+)", "--to", &to]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["id", "code", "full", "code extract"]), row(&["1", "AB-123", "Smith; John", "123"]), row(&["2", "CD-45", "Doe; Jane", "45"]), row(&["3", "none", "Single", ""])]);
    assert!(o.contains("1 of 3 had no match"), "{o}");
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["text", &f, "full", "--trim", "--split", ";", "--into", "last,first", "--to", &to2]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(table(&to2)[0], row(&["id", "code", "full", "last", "first"]));
    assert_eq!(table(&to2)[1][3..], ["Smith", "John"]);
    assert_eq!(table(&to2)[2][3..], ["Doe", "Jane"]);
    assert_eq!(table(&to2)[3][3..], ["Single", ""]);
    assert!(o.contains("1 of 3 had fewer parts"), "{o}");
    // Three parts into two names: the last keeps the rest.
    let g = put(&d, "g.csv", "id,p\n1,a-b-c\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["text", &g, "p", "--split", "-", "--into", "x,y", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3)[1], row(&["1", "a-b-c", "a", "b-c"]));
}

#[test]
fn row_26_what_cannot_be_done_is_refused() {
    let d = folder("t26d");
    let f = put(&d, "f.csv", "id,name\n1,x\n");
    let to = out(&d, "o.csv");
    for (args, why) in [
        (vec!["--replace", "("], "is not a pattern that is understood"),
        (vec!["--extract", "["], "is not a pattern that is understood"),
        (vec!["--case", "shouting"], "lower, upper or title"),
        (vec!["--split", ";"], "go together"),
        (vec!["--into", "a,b"], "give --trim"),
        (vec!["--split", ";", "--into", "a"], "at least two names"),
        (vec!["--split", ";", "--into", "id,b"], "already has a column id"),
        (vec!["--split", ";", "--into", "a,a"], "named twice"),
        (vec!["--with", "x"], "--with goes with --replace"),
        (vec![], "give --trim"),
    ] {
        let mut all = vec!["text", f.as_str(), "name"];
        all.extend(args.iter().copied());
        all.extend(["--to", to.as_str()]);
        let (code, o, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {o}{e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&to).exists());
    }
    let (code, _, e) = entropy(&d, &["text", &f, "nothing", "--trim", "--to", &to]);
    assert_eq!(code, 2);
    assert!(e.contains("there is no column nothing"), "{e}");
}

// ---------------------------------------------------------------- row 27: dates and times

/// By hand (checked with Python's datetime.isocalendar). 2026-12-21 08:15:30 is a Monday, day 355 of the year, ISO week 52.
/// 2027-01-01 is a Friday, day 1, and belongs to ISO week 53 of 2026. 2024-12-30 is a Monday, day 365 of a leap year, and belongs
/// to week 1 of 2025. 2024-02-29 23:30 is a Thursday, day 60, week 9. A blank date stays blank in every new column.
#[test]
fn row_27_dates_are_parsed_cut_and_taken_apart() {
    let d = folder("d27a");
    let f = put(&d, "f.csv", "ts,v\n2026-12-21 08:15:30,1\n2027-01-01 00:00:00,2\n2024-12-30 12:00:00,3\n2024-02-29 23:30:00,4\n,5\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["time", &f, "ts", "--cut", "hour", "--parts", "year,month,day,hour,minute,second,weekday,dayofyear,week", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&to);
    assert_eq!(t[0], row(&["ts", "v", "ts iso", "ts cut hour", "ts year", "ts month", "ts day", "ts hour", "ts minute", "ts second", "ts weekday", "ts dayofyear", "ts week"]));
    assert_eq!(t[1], row(&["2026-12-21 08:15:30", "1", "2026-12-21T08:15:30", "2026-12-21T08:00:00", "2026", "12", "21", "8", "15", "30", "1", "355", "52"]));
    assert_eq!(t[2][2..], row(&["2027-01-01T00:00:00", "2027-01-01T00:00:00", "2027", "1", "1", "0", "0", "0", "5", "1", "53"])[..]);
    assert_eq!(t[3][2..], row(&["2024-12-30T12:00:00", "2024-12-30T12:00:00", "2024", "12", "30", "12", "0", "0", "1", "365", "1"])[..]);
    assert_eq!(t[4][2..], row(&["2024-02-29T23:30:00", "2024-02-29T23:00:00", "2024", "2", "29", "23", "30", "0", "4", "60", "9"])[..]);
    assert_eq!(t[5][..2], row(&["", "5"])[..]);
    assert!(t[5][2..].iter().all(|c| c.is_empty()) && t[5].len() == 13, "{:?}", t[5]);
    assert!(first_line(&to).starts_with(MADE), "new columns only: {}", note(&to));
    assert!(o.contains("no time zone and no daylight saving is assumed or applied") && o.contains("1 is Monday, 7 is Sunday"), "{o}");
    // Cut to the day and to the month.
    let to2 = out(&d, "o2.csv");
    let (code, _, e) = entropy(&d, &["time", &f, "ts", "--cut", "day", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to2)[1][3], "2026-12-21");
    assert_eq!(table(&to2)[4][3], "2024-02-29");
    let to3 = out(&d, "o3.csv");
    let (code, _, e) = entropy(&d, &["time", &f, "ts", "--cut", "month", "--to", &to3]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to3)[2][3], "2027-01");
}

/// 01:30 at +02:00 is 23:30 UTC the evening before: 2026-03-28T23:30:00Z, and the UTC day is 2026-03-28. A time without a zone
/// beside one with a zone cannot be put on one clock: refused.
#[test]
fn row_27_times_with_a_zone_go_to_utc_and_the_assumption_is_said() {
    let d = folder("d27b");
    let f = put(&d, "f.csv", "ts\n2026-03-29T01:30:00+02:00\n2026-03-29T00:30:00Z\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["time", &f, "ts", "--cut", "day", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["ts", "ts utc", "ts cut day"]), row(&["2026-03-29T01:30:00+02:00", "2026-03-28T23:30:00Z", "2026-03-28"]), row(&["2026-03-29T00:30:00Z", "2026-03-29T00:30:00Z", "2026-03-29"])]);
    assert!(o.contains("converted to UTC") && o.contains("UTC has no daylight saving") && o.contains("Europe/Berlin are not understood"), "{o}");
    let to2 = out(&d, "o2.csv");
    let (code, _, _) = entropy(&d, &["time", &f, "ts", "--cut", "hour", "--to", &to2]);
    assert_eq!(code, 0);
    assert_eq!(table(&to2)[1][2], "2026-03-28T23:00:00Z");
    // The spring-forward day: 02:30 does not exist in Berlin on 2026-03-29, and a time without a zone is kept as written.
    let g = put(&d, "g.csv", "ts\n2026-03-29 02:30:00\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, _) = entropy(&d, &["time", &g, "ts", "--to", &to3]);
    assert_eq!(code, 0, "{o}");
    assert_eq!(table(&to3)[1], row(&["2026-03-29 02:30:00", "2026-03-29T02:30:00"]));
    assert!(o.contains("A day of 23 or 25 hours"), "{o}");
    let h = put(&d, "h.csv", "ts\n2026-03-29T01:30:00+02:00\n2026-03-29 00:30:00\n");
    let to4 = out(&d, "o4.csv");
    let (code, _, e) = entropy(&d, &["time", &h, "ts", "--to", &to4]);
    assert_eq!(code, 2);
    assert!(e.contains("have a zone and the others have none"), "{e}");
}

/// 03/04/2026 can be 3 April or 4 March: asked, nothing written. Said, it is read as said. 25/12/2026 can only be day first and
/// settles the column.
#[test]
fn row_27_a_day_or_month_order_that_cannot_be_told_is_asked_never_guessed() {
    let d = folder("d27c");
    let f = put(&d, "f.csv", "d\n03/04/2026\n05/06/2026\n");
    let to = out(&d, "o.csv");
    let (code, o, _) = entropy(&d, &["time", &f, "d", "--to", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Asked: d: dates such as \"03/04/2026\" (row 1) may be 2026-04-03 or 2026-03-04") && o.contains("Nothing was written"), "{o}");
    assert!(!Path::new(&to).exists());
    let (code, _, e) = entropy(&d, &["time", &f, "d", "--day-first", "--to", &to]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to)[1..], [row(&["03/04/2026", "2026-04-03"]), row(&["05/06/2026", "2026-06-05"])]);
    let to2 = out(&d, "o2.csv");
    let (code, _, e) = entropy(&d, &["time", &f, "d", "--month-first", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to2)[1..], [row(&["03/04/2026", "2026-03-04"]), row(&["05/06/2026", "2026-05-06"])]);
    let g = put(&d, "g.csv", "d\n25/12/2026\n01/02/2026\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["time", &g, "d", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3)[1..], [row(&["25/12/2026", "2026-12-25"]), row(&["01/02/2026", "2026-02-01"])]);
    assert!(o.contains("day first"), "{o}");
    let (code, _, e) = entropy(&d, &["time", &f, "d", "--day-first", "--month-first", "--to", &out(&d, "x.csv")]);
    assert_eq!(code, 2, "{e}");
}

#[test]
fn row_27_a_cell_that_is_no_date_is_said_and_a_column_of_numbers_is_refused() {
    let d = folder("d27d");
    let f = put(&d, "f.csv", "ts,v\n2026-12-21,1\nsoon,2\n,3\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["time", &f, "ts", "--parts", "year", "--to", &to]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Not checked: 1 of ts is no date, the first is row 2 \"soon\"") && o.contains("1 cell read as dates"), "{o}");
    assert_eq!(table(&to)[1..], [row(&["2026-12-21", "1", "2026-12-21", "2026"]), row(&["soon", "2", "", ""]), row(&["", "3", "", ""])]);
    let n = put(&d, "n.csv", "t,v\n0,1\n1,2\n");
    for (args, why) in [
        (vec!["time", n.as_str(), "t"], "holds no dates or times"),
        (vec!["time", f.as_str(), "ts", "--cut", "week"], "minute, hour, day or month"),
        (vec!["time", f.as_str(), "ts", "--parts", "century"], "is not known"),
        (vec!["time", f.as_str(), "ts", "--parts", "year,year"], "named twice"),
        (vec!["time", f.as_str(), "v"], "holds no dates or times"),
    ] {
        let mut all = args.clone();
        let to2 = out(&d, "z.csv");
        all.extend(["--to", to2.as_str()]);
        let (code, _, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {e}");
        assert!(e.contains(why), "{args:?}: {e}");
    }
}

// ---------------------------------------------------------------- row 85: line two series up in time

fn series() -> (&'static str, &'static str) {
    (
        "t,temp (C)\n2026-12-21 00:00:00,20\n2026-12-21 00:00:10,21\n2026-12-21 00:00:20,22\n2026-12-21 00:00:40,24\n",
        "t,volts (V)\n2026-12-21 00:00:10,3.3\n2026-12-21 00:00:20,3.4\n2026-12-21 00:00:30,3.5\n",
    )
}

/// The times of a: :00 :10 :20 :40, of b: :10 :20 :30. On the times they have exactly: :00 :10 :20 :30 :40, five rows. Both
/// have :10 and :20. a has :00 and :40 alone (2 rows with no partner in b), b has :30 alone (1 row). Nothing is filled: the gaps
/// stay blank, and nothing was left out or combined, so the table is a made one.
#[test]
fn row_85_two_series_are_lined_up_on_their_times_and_the_rows_without_a_partner_are_counted() {
    let d = folder("a85a");
    let (ta, tb) = series();
    let (a, b) = (put(&d, "a.csv", ta), put(&d, "b.csv", tb));
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![
        row(&["t", "temp (C)", "volts (V)"]),
        row(&["2026-12-21T00:00:00", "20", ""]),
        row(&["2026-12-21T00:00:10", "21", "3.3"]),
        row(&["2026-12-21T00:00:20", "22", "3.4"]),
        row(&["2026-12-21T00:00:30", "", "3.5"]),
        row(&["2026-12-21T00:00:40", "24", ""]),
    ]);
    assert!(o.contains("a.csv (4 rows) and b.csv (3 rows) lined up on the times they have exactly: 5 times."), "{o}");
    assert!(o.contains("2 with rows of both") || o.contains("2 with rows of both."), "{o}");
    assert!(o.contains("2 rows of a.csv had no partner in b.csv, 1 row of b.csv had none in a.csv"), "{o}");
    assert!(o.contains("Gaps stay blank: nothing was filled.") && o.contains("no time zone and no daylight saving"), "{o}");
    assert!(first_line(&to).starts_with(MADE), "{}", note(&to));
    assert!(note(&to).contains("2 rows of a.csv and 1 rows of b.csv without a partner") || note(&to).contains("2 rows of a.csv"), "{}", note(&to));
}

/// Fill previous: temp at :30 takes 22 (the value at :20), volts at :40 takes 3.5; volts at :00 has nothing before it and stays
/// blank. 2 cells filled. Fill linear: temp at :30 is 22 + (24 - 22) x (10 / 20) = 23; volts at :40 has nothing after it and stays
/// blank (a line is never drawn outside its two ends). 1 cell filled. Both make a changed table.
#[test]
fn row_85_a_gap_is_filled_only_when_asked_and_the_table_then_says_changed() {
    let d = folder("a85b");
    let (ta, tb) = series();
    let (a, b) = (put(&d, "a.csv", ta), put(&d, "b.csv", tb));
    let to = out(&d, "p.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--fill", "previous", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&to);
    assert_eq!(t[1][1..], ["20", ""]);
    assert_eq!(t[4][1..], ["22", "3.5"]);
    assert_eq!(t[5][1..], ["24", "3.5"]);
    assert!(o.contains("2 blank cells were filled with the value before it"), "{o}");
    assert!(first_line(&to).starts_with(CHANGED) && note(&to).contains("2 blank cells were filled (previous)"), "{}", note(&to));
    let to2 = out(&d, "l.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--fill", "linear", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&to2);
    assert_eq!(t[4][1..], ["23", "3.5"]);
    assert_eq!(t[1][2], "");
    assert_eq!(t[5][2], "");
    assert!(o.contains("1 blank cell was filled by a straight line"), "{o}");
    assert!(first_line(&to2).starts_with(CHANGED));
}

/// Steps of 20 s from 0 (the day starts on a multiple of 20 s): a has :00 :10 in the first step, :20 in the second, :40 in the
/// third; b has :10 in the first, :20 and :30 in the second. Mean: temp (20 + 21) / 2 = 20.5, 22, 24; volts 3.3, (3.4 + 3.5) / 2
/// = 3.45, blank. Two rows were combined, so the table is a changed one. First instead of mean: 20 and 3.4.
#[test]
fn row_85_steps_combine_the_rows_in_each_and_say_how_many() {
    let d = folder("a85c");
    let (ta, tb) = series();
    let (a, b) = (put(&d, "a.csv", ta), put(&d, "b.csv", tb));
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "20s", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![
        row(&["t", "temp (C)", "volts (V)"]),
        row(&["2026-12-21T00:00:00", "20.5", "3.3"]),
        row(&["2026-12-21T00:00:20", "22", "3.45"]),
        row(&["2026-12-21T00:00:40", "24", ""]),
    ]);
    assert!(o.contains("1 row of a.csv had no partner in b.csv, 0 rows of b.csv had none in a.csv; 0 steps with rows of neither"), "{o}");
    assert!(o.contains("their mean") && o.contains("2 rows were combined or dropped this way"), "{o}");
    assert!(first_line(&to).starts_with(CHANGED) && note(&to).contains("2 rows were combined or dropped within a step"), "{}", note(&to));
    let to2 = out(&d, "f.csv");
    let (code, _, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "20s", "--bin", "first", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to2)[1][1..], ["20", "3.3"]);
    assert_eq!(table(&to2)[2][1..], ["22", "3.4"]);
    let to3 = out(&d, "g.csv");
    let (code, _, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "20s", "--bin", "last", "--to", &to3]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to3)[1][1..], ["21", "3.3"]);
    assert_eq!(table(&to3)[2][1..], ["22", "3.5"]);
}

/// Steps of 5 s: nine steps from :00 to :40. Rows fall on :00 :10 :20 :30 :40 only, so the four steps :05 :15 :25 :35 are
/// empty rows of blanks (gaps stay gaps). Nothing is combined or filled: a made table.
#[test]
fn row_85_a_step_with_no_row_is_a_blank_row_and_is_counted() {
    let d = folder("a85d");
    let (ta, tb) = series();
    let (a, b) = (put(&d, "a.csv", ta), put(&d, "b.csv", tb));
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "5s", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    let t = table(&to);
    assert_eq!(t.len(), 10, "header and nine steps");
    assert_eq!(t[2], row(&["2026-12-21T00:00:05", "", ""]));
    assert_eq!(t[3][1..], ["21", "3.3"]);
    assert!(o.contains("2 rows of a.csv had no partner in b.csv, 1 row of b.csv had none in a.csv; 4 steps with rows of neither"), "{o}");
    assert!(first_line(&to).starts_with(MADE), "{}", note(&to));
    // Steps of 5 s and a fill: the blank rows between stay blank at the ends and are filled inside.
    let to2 = out(&d, "q.csv");
    let (code, _, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "5s", "--fill", "linear", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    // temp at :05 is 20 + (21 - 20) x 5 / 10 = 20.5
    assert_eq!(table(&to2)[2][1], "20.5");
    assert!(first_line(&to2).starts_with(CHANGED));
}

/// Seconds since 1970 with thousandths have 13 digits. Both rows were written as 1766570400, with steps and without.
#[test]
fn row_85_times_of_13_digits_are_written_apart() {
    let d = folder("a85ms");
    let a = put(&d, "a.csv", "time,x\n1766570400.001,1\n1766570400.002,2\n");
    let b = put(&d, "b.csv", "time,y\n1766570400.001,3\n1766570400.002,4\n");
    for (k, step) in [&[][..], &["--every", "0.001"][..]].into_iter().enumerate() {
        let to = out(&d, &format!("o{k}.csv"));
        let mut args = vec!["align", a.as_str(), b.as_str(), "--time", "time", "--to", to.as_str()];
        args.extend(step);
        let (code, o, e) = entropy(&d, &args);
        assert_eq!(code, 0, "{o}{e}");
        assert_eq!(table(&to)[1..], [row(&["1766570400.001", "1", "3"]), row(&["1766570400.002", "2", "4"])], "{step:?}");
    }
}

/// Times that are numbers: steps of 1: a at 0 1 2, b at 0.5 and 1.5 fall in steps 0 and 1; step 2 has no b. A step of 0.1 and the
/// time 0.3 (0.3 / 0.1 is 2.9999999999999996 in floating point) falls in step 3, with b's 0.3.
#[test]
fn row_85_times_that_are_numbers_are_lined_up_too() {
    let d = folder("a85e");
    let a = put(&d, "a.csv", "t,x\n0,1\n1,2\n2,3\n");
    let b = put(&d, "b.csv", "t,y\n0.5,10\n1.5,20\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--every", "1", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["t", "x", "y"]), row(&["0", "1", "10"]), row(&["1", "2", "20"]), row(&["2", "3", ""])]);
    let a2 = put(&d, "a2.csv", "t,x\n0.1,1\n0.2,2\n0.3,3\n");
    let b2 = put(&d, "b2.csv", "t,y\n0.3,9\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, e) = entropy(&d, &["align", &a2, &b2, "--time", "t", "--every", "0.1", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2), vec![row(&["t", "x", "y"]), row(&["0.1", "1", ""]), row(&["0.2", "2", ""]), row(&["0.3", "3", "9"])]);
    // The second table names its time column otherwise.
    let b3 = put(&d, "b3.csv", "time_s,y\n0,5\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["align", &a, &b3, "--time", "t", "--time-b", "time_s", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("The time column time_s of b3.csv was matched with t of a.csv."), "{o}");
    assert_eq!(table(&to3)[1], row(&["0", "1", "5"]));
}

#[test]
fn row_85_what_cannot_be_lined_up_is_refused_or_said() {
    let d = folder("a85f");
    let to = out(&d, "o.csv");
    // No time in common: written, and not 0.
    let a = put(&d, "a.csv", "t,x\n0,1\n1,2\n");
    let b = put(&d, "b.csv", "t,y\n5,3\n6,4\n");
    let (code, o, _) = entropy(&d, &["align", &a, &b, "--time", "t", "--to", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("no time has rows of both") && o.contains("2 rows of a.csv had no partner in b.csv, 2 rows of b.csv had none in a.csv"), "{o}");
    assert_eq!(table(&to).len(), 5);
    // A time that cannot be read: the row is left out, said, and the table is a changed one.
    let c = put(&d, "c.csv", "t,x\n2026-12-21 00:00:00,1\nlater,2\n2026-12-21 00:00:10,3\n");
    let dd = put(&d, "d.csv", "t,y\n2026-12-21 00:00:10,9\n");
    let to2 = out(&d, "o2.csv");
    let (code, o, _) = entropy(&d, &["align", &c, &dd, "--time", "t", "--to", &to2]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 1 of c.csv has no time that can be read (row 2)"), "{o}");
    assert_eq!(table(&to2).len(), 3);
    assert!(first_line(&to2).starts_with(CHANGED) && note(&to2).contains("1 rows without a readable time are left out"), "{}", note(&to2));
    // Two columns with the same name in both: both get the file name, and the unit stays at the end.
    let u = put(&d, "u.csv", "t,v (V)\n0,1\n");
    let w = put(&d, "w.csv", "t,v (V)\n0,2\n");
    let to3 = out(&d, "o3.csv");
    let (code, o, e) = entropy(&d, &["align", &u, &w, "--time", "t", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3), vec![row(&["t", "v from u.csv (V)", "v from w.csv (V)"]), row(&["0", "1", "2"])]);
    // Refused.
    let rep = put(&d, "rep.csv", "t,x\n0,1\n0,2\n");
    let words = put(&d, "words.csv", "t,x\n0,a\n1,b\n");
    let dates = put(&d, "dates.csv", "t,y\n2026-12-21,1\n");
    let zoned = put(&d, "zoned.csv", "t,y\n2026-12-21T00:00:00Z,1\n");
    let plain = put(&d, "plain.csv", "t,y\n2026-12-21T00:00:00,1\n");
    for (args, why) in [
        (vec!["align", rep.as_str(), b.as_str(), "--time", "t"], "has the same time in rows 1, 2"),
        (vec!["align", a.as_str(), dates.as_str(), "--time", "t"], "they cannot be lined up"),
        (vec!["align", zoned.as_str(), plain.as_str(), "--time", "t"], "not on one clock"),
        (vec!["align", a.as_str(), b.as_str(), "--time", "nope"], "there is no column nope"),
        (vec!["align", a.as_str(), b.as_str(), "--time", "t", "--bin", "first"], "--bin needs --every"),
        (vec!["align", words.as_str(), b.as_str(), "--time", "t", "--every", "1"], "holds words, and a mean of words is none"),
        (vec!["align", words.as_str(), b.as_str(), "--time", "t", "--fill", "linear"], "--fill linear needs numbers"),
        (vec!["align", a.as_str(), b.as_str(), "--time", "t", "--every", "0"], "--every needs a number above 0"),
        (vec!["align", dates.as_str(), dates.as_str(), "--time", "t"], "the same file"),
        (vec!["align", a.as_str(), b.as_str(), "--time", "t", "--every", "0.000001"], "Take a longer step"),
        (vec!["align", a.as_str(), b.as_str(), "--time", "t", "--fill", "next"], "previous or linear"),
    ] {
        let mut all = args.clone();
        let z = out(&d, "z.csv");
        all.extend(["--to", z.as_str()]);
        let (code, _, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&z).exists());
    }
    // A table that was changed by Entropy stays changed when it is lined up.
    let ch = put(&d, "ch.csv", "# entropy changed this table: 1 of 5 rows of x.csv left out as outliers of v: row 3.\nt,x\n0,1\n");
    let to4 = out(&d, "o4.csv");
    let (code, _, e) = entropy(&d, &["align", &ch, &b, "--time", "t", "--to", &to4]);
    assert!(code == 0 || code == 5, "{e}");
    assert!(first_line(&to4).starts_with(CHANGED));
}

// ---------------------------------------------------------------- row 32: transform a skewed column

/// log-likelihood of the exponent l, written here from the definition and not taken from the program: for x above 0 and
/// y = (x^l - 1) / l (ln x for l = 0), llf = (l - 1) sum ln x - n/2 ln(var y), the variance with the divisor n.
fn llf(x: &[f64], l: f64) -> f64 {
    let n = x.len() as f64;
    let y: Vec<f64> = x.iter().map(|v| if l == 0. { v.ln() } else { (v.powf(l) - 1.) / l }).collect();
    let m = y.iter().sum::<f64>() / n;
    let s2 = y.iter().map(|v| v * v).sum::<f64>() / n - m * m;
    (l - 1.) * x.iter().map(|v| v.ln()).sum::<f64>() - n / 2. * s2.ln()
}

/// Worked by hand for 1, 2, 4. Exponent 1: y = x - 1 = 0, 1, 3, mean 4/3, variance (0 + 1 + 9) / 3 - 16/9 = 14/9, so
/// llf = 0 - 1.5 ln(14/9) = -1.5 x 0.44183 = -0.6627. Exponent 0: y = ln x = 0, ln 2, 2 ln 2, variance 2/3 (ln 2)^2 = 0.32030, so
/// llf = -ln 8 - 1.5 ln(0.32030) = -2.07944 + 1.70773 = -0.3717. Powers of 2 are equally spaced under the logarithm, so the best
/// exponent is 0 (the logarithm), and the transformed column is ln x.
#[test]
fn row_32_box_cox_by_maximum_likelihood_agrees_with_the_hand_worked_values() {
    let d = folder("x32a");
    let f = put(&d, "f.csv", "v\n1\n2\n4\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["transform", &f, "v", "--boxcox", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("-0.6627 at lambda 1 (no change)") && o.contains("-0.3717 at lambda 0 (the logarithm)"), "{o}");
    assert!((llf(&[1., 2., 4.], 1.) + 0.66275).abs() < 1e-4 && (llf(&[1., 2., 4.], 0.) + 0.37171).abs() < 1e-4);
    let t = table(&to);
    let y: Vec<f64> = t[1..].iter().map(|r| r[1].parse().unwrap()).collect();
    for (got, want) in y.iter().zip([0., 2f64.ln(), 4f64.ln()]) {
        assert!((got - want).abs() < 1e-3, "{y:?}");
    }
    assert!(first_line(&to).starts_with(MADE), "a new column beside the old one: {}", note(&to));
    assert_eq!(t[1][0], "1");
}

/// examples/normality/waits.csv of the repository: 50 waiting times from 0.04 to 18.42 s, skewed to the right. Worked with an
/// independent search written in Python (a grid of 0.001 and a refinement), not scipy, which is not on the Mac: lambda 0.26397,
/// log-likelihood -48.2905 there, -67.4814 at 1 and -51.9131 at 0; skewness 1.6356 before and -0.0527 after. The column that comes
/// out agrees with (x^0.264 - 1) / 0.264 and the unit stays at the end of its name.
#[test]
fn row_32_the_skewed_waits_of_the_repository_get_the_exponent_that_makes_them_symmetric() {
    let d = folder("x32b");
    let f = example("normality/waits.csv");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["transform", &f, "wait (s)", "--boxcox", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("lambda 0.2640 by maximum likelihood (50 values)"), "{o}");
    assert!(o.contains("Skewness 1.6356 before and -0.0527 after"), "{o}");
    assert!(o.contains("-48.2905 at lambda 0.2640") && o.contains("-67.4814 at lambda 1 (no change)") && o.contains("-51.9131 at lambda 0 (the logarithm)"), "{o}");
    let t = table(&to);
    assert_eq!(t[0], row(&["wait (s)", "wait boxcox lambda 0.264 (boxcox of s)"]));
    let x: Vec<f64> = t[1..].iter().map(|r| r[0].parse().unwrap()).collect();
    let y: Vec<f64> = t[1..].iter().map(|r| r[1].parse().unwrap()).collect();
    assert_eq!(x.len(), 50);
    for (a, b) in x.iter().zip(&y) {
        assert!(((a.powf(0.264) - 1.) / 0.264 - b).abs() < 2e-3, "{a} {b}");
    }
    // The exponent is a maximum: the likelihood there beats the one a little to each side.
    assert!(llf(&x, 0.264) > llf(&x, 0.254) && llf(&x, 0.264) > llf(&x, 0.274) && llf(&x, 0.264) > llf(&x, 0.) && llf(&x, 0.264) > llf(&x, 1.));
    // The unit is still read as the unit.
    let s = entropy::sheet::Sheet::read(&std::fs::read(&to).unwrap()).unwrap();
    assert_eq!((s.columns[1].name.as_str(), s.columns[1].unit.as_str()), ("wait boxcox lambda 0.264", "boxcox of s"));
}

/// 1 4 9 16 with lambda 0.5: 2 (sqrt x - 1) = 0 2 4 6. Power 2: 1 16 81 256. Power 0.5: 1 2 3 4. Log base 2 of 1 4 9 16: 0 2
/// 3.169925 4 (log2 9 = 3.16992500144). Log base 10 of 1 10 100: 0 1 2, and the unit of "wait (s)" becomes "log10 of s".
/// Natural log of 10 is 2.30258509299.
#[test]
fn row_32_log_power_and_a_given_box_cox_exponent_give_the_values_worked_by_hand() {
    let d = folder("x32c");
    let f = put(&d, "f.csv", "v,w\n1,a\n4,b\n9,c\n16,d\n");
    let col = |args: &[&str], name: &str| {
        let to = out(&d, name);
        let mut all = vec!["transform", f.as_str(), "v"];
        all.extend(args.iter().copied());
        all.extend(["--to", to.as_str()]);
        let (code, o, e) = entropy(&d, &all);
        assert_eq!(code, 0, "{args:?}: {o}{e}");
        assert!(first_line(&to).starts_with(MADE));
        let t = table(&to);
        (t[0].clone(), t[1..].iter().map(|r| r[2].clone()).collect::<Vec<_>>(), t[1..].iter().map(|r| r[1].clone()).collect::<Vec<_>>())
    };
    let (h, v, w) = col(&["--boxcox", "--lambda", "0.5"], "a.csv");
    assert_eq!(h[2], "v boxcox lambda 0.5");
    assert_eq!(v, ["0", "2", "4", "6"]);
    assert_eq!(w, ["a", "b", "c", "d"], "the other columns are as they were");
    assert_eq!(col(&["--power", "2"], "b.csv").1, ["1", "16", "81", "256"]);
    assert_eq!(col(&["--power", "0.5"], "c.csv").1, ["1", "2", "3", "4"]);
    assert_eq!(col(&["--power", "-1"], "d.csv").1[1], "0.25");
    let l2 = col(&["--log", "2"], "e.csv");
    assert_eq!((l2.0[2].as_str(), l2.1[0].as_str(), l2.1[1].as_str(), l2.1[2].as_str(), l2.1[3].as_str()), ("v log2", "0", "2", "3.16992500144", "4"));
    let g = put(&d, "g.csv", "wait (s)\n1\n10\n100\n");
    let to = out(&d, "g_out.csv");
    let (code, o, e) = entropy(&d, &["transform", &g, "wait (s)", "--log", "10", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["wait (s)", "wait log10 (log10 of s)"]), row(&["1", "0"]), row(&["10", "1"]), row(&["100", "2"])]);
    let s = entropy::sheet::Sheet::read(&std::fs::read(&to).unwrap()).unwrap();
    assert_eq!((s.columns[1].name.as_str(), s.columns[1].unit.as_str()), ("wait log10", "log10 of s"));
    let to2 = out(&d, "e_out.csv");
    let (code, _, e) = entropy(&d, &["transform", &put(&d, "ten.csv", "v\n10\n1\n"), "v", "--log", "e", "--to", &to2]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to2)[1], row(&["10", "2.30258509299"]));
    // A power of a column with a unit says the unit.
    let to3 = out(&d, "p_out.csv");
    let (code, _, e) = entropy(&d, &["transform", &put(&d, "volts.csv", "v (V)\n2\n3\n"), "v (V)", "--power", "2", "--to", &to3]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to3), vec![row(&["v (V)", "v power 2 (V to the power 2)"]), row(&["2", "4"]), row(&["3", "9"])]);
}

/// Zero and negative values are refused with the reason, naming the row; nothing is written. The reason of each is the one of
/// mathematics: ln 0 is minus infinity, a negative number has no real logarithm or fractional power, 0 to a negative power is
/// not a number, and a column with one value or no spread has no likelihood.
#[test]
fn row_32_zero_and_negative_values_are_refused_with_the_reason() {
    let d = folder("x32d");
    let to = out(&d, "o.csv");
    let zero = put(&d, "zero.csv", "v\n1\n0\n4\n");
    let neg = put(&d, "neg.csv", "v\n1\n-2\n4\n");
    let same = put(&d, "same.csv", "v\n5\n5\n5\n");
    let two = put(&d, "two.csv", "v\n5\n6\n");
    for (args, why) in [
        (vec!["--boxcox"], "Box-Cox needs values above 0: it takes the logarithm of every value"),
        (vec!["--log", "e"], "a logarithm needs values above 0"),
        (vec!["--log", "10"], "row 2"),
    ] {
        for f in [&zero, &neg] {
            let mut all = vec!["transform", f.as_str(), "v"];
            all.extend(args.iter().copied());
            all.extend(["--to", to.as_str()]);
            let (code, o, e) = entropy(&d, &all);
            assert_eq!(code, 2, "{args:?} {f}: {o}{e}");
            assert!(e.contains(why) && e.contains("row 2") && e.contains("Nothing was written"), "{args:?} {f}: {e}");
            assert!(!Path::new(&to).exists());
        }
    }
    let (code, _, e) = entropy(&d, &["transform", &neg, "v", "--power", "0.5", "--to", &to]);
    assert_eq!(code, 2);
    assert!(e.contains("negative number to a power with a fraction has no real value"), "{e}");
    let (code, _, e) = entropy(&d, &["transform", &zero, "v", "--power", "-1", "--to", &to]);
    assert_eq!(code, 2);
    assert!(e.contains("0 to a negative power is not a number"), "{e}");
    // A whole power of a negative number is fine: (-2)^2 = 4.
    let (code, _, e) = entropy(&d, &["transform", &neg, "v", "--power", "2", "--to", &to]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to)[2][1], "4");
    for (args, why) in [
        (vec!["transform", same.as_str(), "v", "--boxcox"], "the variance is 0"),
        (vec!["transform", two.as_str(), "v", "--boxcox"], "at least 3 values"),
        (vec!["transform", zero.as_str(), "v", "--power", "0"], "use --log"),
        (vec!["transform", zero.as_str(), "v"], "choose one of"),
        (vec!["transform", zero.as_str(), "v", "--log", "e", "--boxcox"], "choose one of"),
        (vec!["transform", zero.as_str(), "v", "--log", "7"], "e, 10 or 2"),
        (vec!["transform", zero.as_str(), "v", "--lambda", "1", "--log", "e"], "--lambda goes with --boxcox"),
    ] {
        let z = out(&d, "z.csv");
        let mut all = args.clone();
        all.extend(["--to", z.as_str()]);
        let (code, _, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&z).exists());
    }
}

/// A blank cell stays blank, a word is said, is null in the new column and leaves the exit at 5. Johnson needs 20 values: nothing is written.
#[test]
fn row_32_blank_and_word_cells_are_said_and_johnson_needs_twenty_values() {
    let d = folder("x32e");
    let f = put(&d, "f.csv", "id,v\n1,1\n2,\n3,OVLD\n4,4\n5,9\n6,16\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["transform", &f, "v", "--boxcox", "--lambda", "0.5", "--to", &to]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Not checked: 1 cell of v is no number") && o.contains("1 blank cell stays blank"), "{o}");
    assert_eq!(table(&to)[1..].iter().map(|r| r[2].clone()).collect::<Vec<_>>(), ["0", "", "null", "2", "4", "6"]);
    let z = out(&d, "j.csv");
    let (code, o, _) = entropy(&d, &["transform", &f, "v", "--johnson", "--to", &z]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("need at least 20") && !Path::new(&z).exists(), "{o}");
}

// ---------------------------------------------------------------- row 29: units on every column, and converting them

/// 1.5 V is 1500 mV (x 1000). 0.0033 V is 3.3 mV. A blank stays blank, a word (OVLD) stays as it is and is said (exit 5). The
/// name now says mV, and the table is a changed one: a limit written in V is not judged on numbers in mV.
#[test]
fn row_29_a_column_is_converted_and_its_name_carries_the_new_unit() {
    let d = folder("u29a");
    let f = put(&d, "f.csv", "t,volts (V)\n0,1.5\n1,0.0033\n2,\n3,OVLD\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["convert", &f, "volts", "--unit", "mV", "--to", &to]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["t", "volts (mV)"]), row(&["0", "1500"]), row(&["1", "3.3"]), row(&["2", ""]), row(&["3", "OVLD"])]);
    assert!(o.contains("volts (V) to volts (mV): each value times 1000. 2 values converted, the first is row 1: 1.5 V is 1500 mV."), "{o}");
    assert!(o.contains("Not checked: 1 cell of volts (V) is no number"), "{o}");
    assert!(first_line(&to).starts_with(CHANGED), "{}", note(&to));
    let s = entropy::sheet::Sheet::read(&std::fs::read(&to).unwrap()).unwrap();
    assert_eq!((s.columns[1].name.as_str(), s.columns[1].unit.as_str()), ("volts", "mV"));
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "t,volts (V)\n0,1.5\n1,0.0033\n2,\n3,OVLD\n");
}

/// Worked from the definitions (NIST SP 811): 1 in = 0.0254 m; 1 lbf = 4.4482216152605 N, so 1 psi = 4.4482216152605 / 0.0254^2 =
/// 6894.757293168 Pa. 100 kPa = 100000 / 6894.757293168 = 14.503773773 psi; 101.325 kPa (1 atm) = 14.6959487755 psi. 10 m/s =
/// 36 km/h. 25.4 mm = 1 in. Temperatures are readings: 0 C = 32 F, 100 C = 212 F, -40 C = -40 F, 25 C = 77 F; 0 C = 273.15 K;
/// 212 F = 100 C.
#[test]
fn row_29_pressure_speed_length_and_temperature_agree_with_the_definitions() {
    let d = folder("u29b");
    let run = |content: &str, col: &str, args: &[&str], name: &str| -> (Vec<String>, Vec<String>) {
        let f = put(&d, &format!("in_{name}"), content);
        let to = out(&d, name);
        let mut all = vec!["convert", f.as_str(), col];
        all.extend(args.iter().copied());
        all.extend(["--to", to.as_str()]);
        let (code, o, e) = entropy(&d, &all);
        assert_eq!(code, 0, "{args:?}: {o}{e}");
        let t = table(&to);
        (t[0].clone(), t[1..].iter().map(|r| r[r.len() - 1].clone()).collect())
    };
    let (h, v) = run("p (kPa)\n100.0\n101.325\n", "p", &["--unit", "psi"], "a.csv");
    assert_eq!(h, ["p (psi)"]);
    assert_eq!(v, ["14.503773773", "14.6959487755"]);
    let (h, v) = run("p [psi]\n1\n", "p", &["--unit", "Pa"], "b.csv");
    assert_eq!((h[0].as_str(), v[0].as_str()), ("p [Pa]", "6894.75729317"));
    assert_eq!(run("p (bar)\n1\n", "p", &["--unit", "kPa"], "c.csv").1, ["100"]);
    assert_eq!(run("v (m/s)\n10\n", "v", &["--unit", "km/h"], "d.csv").1, ["36"]);
    let (h, v) = run("x\n25.4\n", "x", &["--unit", "in", "--from", "mm"], "e.csv");
    assert_eq!((h[0].as_str(), v[0].as_str()), ("x (in)", "1"));
    assert_eq!(run("temp (C)\n0\n100\n-40\n25\n", "temp", &["--unit", "degF"], "f.csv").1, ["32", "212", "-40", "77"]);
    assert_eq!(run("temp (°C)\n0\n100\n", "temp", &["--unit", "K"], "g.csv").1, ["273.15", "373.15"]);
    assert_eq!(run("temp (°F)\n212\n32\n-40\n", "temp", &["--unit", "°C"], "h.csv").1, ["100", "0", "-40"]);
    assert_eq!(run("f (kN)\n2\n", "f", &["--unit", "lbf"], "i.csv").1, ["449.617886199"], "kN to lbf");
}

#[test]
fn row_29_units_that_do_not_fit_are_refused_and_never_guessed() {
    let d = folder("u29c");
    let f = put(&d, "f.csv", "t,volts (V)\n0,1.5\n");
    let g = put(&d, "g.csv", "t,volts\n0,1.5\n");
    let to = out(&d, "o.csv");
    for (args, why) in [
        (vec!["convert", f.as_str(), "volts", "--unit", "mm"], "V is a voltage and mm is a length"),
        (vec!["convert", f.as_str(), "volts", "--unit", "furlong"], "\"furlong\" is not a unit that Entropy knows"),
        (vec!["convert", f.as_str(), "volts", "--unit", "V"], "already in V"),
        (vec!["convert", g.as_str(), "volts", "--unit", "mV"], "has no unit at the end of its name"),
        (vec!["convert", f.as_str(), "volts", "--unit", "mV", "--from", "A"], "says V and --from says A"),
        (vec!["convert", g.as_str(), "volts", "--unit", "mV", "--from", "m"], "m is a length and mV is a voltage"),
        (vec!["convert", f.as_str(), "volts", "--unit", "F"], "F alone could be a degree or a farad"),
        (vec!["convert", g.as_str(), "volts", "--from", "degC", "--unit", "mm"], "is a temperature and mm is a length"),
        (vec!["convert", g.as_str(), "volts", "--from", "mm", "--unit", "degC"], "is a length and degC is a temperature"),
        (vec!["convert", g.as_str(), "volts", "--from", "degC/s", "--unit", "degF/s"], "is not converted"),
        (vec!["convert", g.as_str(), "volts", "--from", "kg/m*s", "--unit", "g/m/s"], "write only more /"),
        (vec!["convert", f.as_str(), "volts"], "--unit UNIT"),
        (vec!["convert", f.as_str(), "nothing", "--unit", "mV"], "there is no column nothing"),
    ] {
        let mut all = args.clone();
        all.extend(["--to", to.as_str()]);
        let (code, o, e) = entropy(&d, &all);
        assert_eq!(code, 2, "{args:?}: {o}{e}");
        assert!(e.contains(why), "{args:?}: {e}");
        assert!(!Path::new(&to).exists(), "{args:?}");
    }
    // 1,250 may be 1250 or 1.25: it would stay in the old unit under the new name, so nothing is written.
    let (code, o, _) = entropy(&d, &["convert", &put(&d, "unsure.csv", "t,volts (V)\n0,\"1,250\"\n1,2\n"), "volts", "--unit", "mV", "--to", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Nothing was written") && !Path::new(&to).exists(), "{o}");
    // The new name may not be the name of another column.
    let c = put(&d, "c.csv", "volts (V),volts (mV)\n1,2\n");
    let (code, _, e) = entropy(&d, &["convert", &c, "volts (V)", "--unit", "mV", "--to", &to]);
    assert_eq!(code, 2);
    assert!(e.contains("already has a column volts (mV)"), "{e}");
}

/// Every column made from a column with a unit keeps the unit at the end of its name, where it is read as the unit: rolling,
/// lag, difference and smoothing of "Speed (m/s)", and the columns that `entropy time`, `columns` and `align` make.
#[test]
fn row_29_the_unit_stays_on_every_column_that_is_made_from_another() {
    let d = folder("u29d");
    let f = put(&d, "f.csv", "t,Speed (m/s)\n0,1\n1,3\n2,6\n3,10\n");
    let to = out(&d, "o.csv");
    let (code, o, e) = entropy(&d, &["roll", &f, "Speed", "--window", "2", "--lag", "1", "--diff", "1", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to)[0], row(&["t", "Speed (m/s)", "Speed rolling mean 2 (m/s)", "Speed lag 1 (m/s)", "Speed diff 1 (m/s)"]));
    let s = entropy::sheet::Sheet::read(&std::fs::read(&to).unwrap()).unwrap();
    assert_eq!(s.columns.iter().map(|c| (c.name.as_str(), c.unit.as_str())).collect::<Vec<_>>(), [("t", ""), ("Speed", "m/s"), ("Speed rolling mean 2", "m/s"), ("Speed lag 1", "m/s"), ("Speed diff 1", "m/s")]);
    let to2 = out(&d, "s.csv");
    let (code, o, e) = entropy(&d, &["smooth", &f, "Speed", "--average", "2", "--to", &to2]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to2)[0][2], "Speed average 2 (m/s)");
    // Rolling a column of a table that was converted: the converted unit goes on.
    let to3 = out(&d, "k.csv");
    let (code, _, e) = entropy(&d, &["convert", &f, "Speed", "--unit", "km/h", "--to", &to3]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to3)[1..], [row(&["0", "3.6"]), row(&["1", "10.8"]), row(&["2", "21.6"]), row(&["3", "36"])]);
    assert_eq!(table(&to3)[0][1], "Speed (km/h)");
    // Aligned tables: their units are in their names, and stay.
    let a = put(&d, "a.csv", "t,Speed (m/s)\n0,1\n1,3\n");
    let b = put(&d, "b.csv", "t,Speed (km/h)\n0,4\n1,5\n");
    let to4 = out(&d, "m.csv");
    let (code, _, e) = entropy(&d, &["align", &a, &b, "--time", "t", "--to", &to4]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to4)[0], row(&["t", "Speed (m/s)", "Speed (km/h)"]));
}

/// A limit written in mV, held against values that were converted to V, would pass (3.4 is under 3350). The converted table is a
/// changed one, so the rule is Not checked (5), and the original table, whose 3400 is over 3350, fails (1). A person who says the
/// converted table is the one to judge, and names the unit the limit is in, gets FAIL on the unit.
#[test]
fn row_29_a_limit_in_the_old_unit_does_not_pass_on_a_converted_column() {
    let d = folder("u29e");
    let f = put(&d, "orig.csv", "t,volts (mV)\n0,3300\n1,3400\n");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.volts]\nmost = 3350\n");
    let (code, o, _) = entropy(&d, &["check", &f]);
    assert_eq!(code, 1, "{o}");
    let to = out(&d, "conv.csv");
    let (code, o, e) = entropy(&d, &["convert", &f, "volts", "--unit", "V", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to)[1..], [row(&["0", "3.3"]), row(&["1", "3.4"])]);
    let (code, o, _) = entropy(&d, &["check", &to]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("this table was changed by Entropy") || o.contains("changed by Entropy"), "{o}");
    put(&d, "checks.toml", "[[table]]\nfiles = \"conv.csv\"\nchanged = \"allowed\"\n[table.column.volts]\nunit = \"mV\"\nmost = 3350\n");
    let (code, o, _) = entropy(&d, &["check", &to]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("The unit is V."), "{o}");
}

/// Wide to long: Jan (EUR) and Feb (EUR) become one column of sales that is in EUR. Columns that do not share a unit are said
/// to be mixed. Long to wide: the values of v (V) come out as S1 (V) and S2 (V).
#[test]
fn row_29_pivot_and_unpivot_keep_the_unit_or_say_that_they_mix_it() {
    let d = folder("u29f");
    let wide = put(&d, "wide.csv", "region,Jan (EUR),Feb (EUR)\nN,10,20\nS,30,\n");
    let to = out(&d, "long.csv");
    let (code, o, e) = entropy(&d, &["unpivot", &wide, "--keep", "region", "--names", "month", "--values", "sales", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to), vec![row(&["region", "month", "sales (EUR)"]), row(&["N", "Jan (EUR)", "10"]), row(&["N", "Feb (EUR)", "20"]), row(&["S", "Jan (EUR)", "30"])]);
    let mixed = put(&d, "mixed.csv", "region,a (V),b (A)\nN,1,2\n");
    let to2 = out(&d, "long2.csv");
    let (code, o, _) = entropy(&d, &["unpivot", &mixed, "--keep", "region", "--to", &to2]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("have different units (V, A), so that column mixes them"), "{o}");
    assert_eq!(table(&to2), vec![row(&["region", "variable", "value"]), row(&["N", "a (V)", "1"]), row(&["N", "b (A)", "2"])]);
    let long = put(&d, "l.csv", "sensor,t,v (V)\nS1,1,3.3\nS2,1,3.4\nS1,2,3.5\nS2,2,3.6\n");
    let to3 = out(&d, "w.csv");
    let (code, o, e) = entropy(&d, &["pivot", &long, "--rows", "t", "--cols", "sensor", "--values", "v", "--to", &to3]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(table(&to3), vec![row(&["t", "S1 (V)", "S2 (V)"]), row(&["1", "3.3", "3.4"]), row(&["2", "3.5", "3.6"])]);
    // A count of rows has no unit.
    let to4 = out(&d, "c.csv");
    let (code, _, e) = entropy(&d, &["pivot", &long, "--rows", "t", "--cols", "sensor", "--to", &to4]);
    assert_eq!(code, 0, "{e}");
    assert_eq!(table(&to4)[0], row(&["t", "S1", "S2"]));
}

/// A cut file is said on the screen (exit 5), and the new file must carry it too: it ends with a line end, so nothing else would
/// tell. The same limit that passes on the whole file is Not checked on what was made from the cut one. "1.25" cut to "1.2".
#[test]
fn a_table_made_from_a_cut_file_is_not_judged_later() {
    let d = folder("cutmark");
    let whole = "t,volts (V)\n0,1.10\n1,1.25\n";
    let good = put(&d, "good.csv", whole);
    let cut = put(&d, "cut.csv", &whole[..whole.len() - 2]);
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.volts]\nmost = 1.3\n");
    let runs: [(&str, Vec<&str>); 5] = [
        ("columns", vec!["columns", "FILE", "--order", "volts (V)"]),
        ("text", vec!["text", "FILE", "t", "--trim"]),
        ("transform", vec!["transform", "FILE", "volts", "--power", "2"]),
        ("roll", vec!["roll", "FILE", "volts", "--lag", "1"]),
        ("stack", vec!["stack", "FILE", "OTHER"]),
    ];
    let other = put(&d, "other.csv", whole);
    for (name, words) in runs {
        for (file, made, judged) in [(&good, 0, 0), (&cut, 5, 5)] {
            let to = out(&d, &format!("{name}-{made}.csv"));
            let mut a: Vec<&str> = words.iter().map(|w| match *w { "FILE" => file.as_str(), "OTHER" => other.as_str(), w => w }).collect();
            a.extend(["--to", to.as_str()]);
            let (code, o, e) = entropy(&d, &a);
            assert_eq!(code, made, "{name}: {o}{e}");
            let (code, o, e) = entropy(&d, &["check", &to]);
            assert_eq!(code, judged, "{name}, {}: {o}{e}", note(&to));
            assert_eq!(note(&to).contains("may be cut"), made == 5, "{name}: {}", note(&to));
        }
    }
}

/// A pattern that turns FAIL into PASS changes a result, so the table says that it was changed. Other words stay Made.
#[test]
fn row_26_a_result_that_is_replaced_marks_the_table_as_changed() {
    let d = folder("t26r");
    let f = put(&d, "r.csv", "serial,result,site\n1,PASS,Line A\n2,FAIL,Line B\n");
    let to = out(&d, "swapped.csv");
    let (code, o, e) = entropy(&d, &["text", &f, "result", "--replace", "FAIL", "--with", "PASS", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(first_line(&to).starts_with(CHANGED), "{}", first_line(&to));
    assert!(o.contains("another result now"), "{o}");
    let to = out(&d, "small.csv");
    entropy(&d, &["text", &f, "result", "--case", "lower", "--to", &to]);
    assert!(first_line(&to).starts_with(MADE), "pass and fail in small letters are the same results: {}", first_line(&to));
    let to = out(&d, "site.csv");
    entropy(&d, &["text", &f, "site", "--replace", "Line ", "--with", "L", "--to", &to]);
    assert!(first_line(&to).starts_with(MADE), "{}", first_line(&to));
}

/// Large values and a strongly negative exponent: x^-4 of 3000 is 1e-14, and 1 less that has two digits left. The exponent does
/// not depend on the unit, so it must be the same in mV and in V. The values are 3000 / (1 + k / 400)^(1/4) for k = 1 to 40,
/// so that 1 / x^4 is evenly spaced and the exponent lies well below -1. In mV the new column would lose its digits and is refused.
#[test]
fn row_32_the_exponent_does_not_depend_on_the_unit_and_lost_digits_are_refused() {
    let d = folder("bcunit");
    let xs: Vec<f64> = (1..=40).map(|k| 3000. / (1. + f64::from(k) / 400.).powf(0.25)).collect();
    let file = |unit: &str, by: f64| format!("v ({unit})\n{}", xs.iter().map(|x| format!("{:.12}\n", x * by)).collect::<String>());
    let (mv, v) = (put(&d, "mv.csv", &file("mV", 1.)), put(&d, "v.csv", &file("V", 0.001)));
    let lambda = |o: &str| -> String { o.split("lambda ").nth(1).unwrap().split([' ', ',']).next().unwrap().to_string() };
    let to = out(&d, "v-out.csv");
    let (code, o, e) = entropy(&d, &["transform", &v, "v", "--boxcox", "--to", &to]);
    assert_eq!(code, 0, "{o}{e}");
    let in_v = lambda(&o);
    // By its own formula, in logarithms, on a grid of 0.01: the best exponent.
    let l: Vec<f64> = xs.iter().map(|x| x.ln()).collect();
    let m = l.iter().sum::<f64>() / 40.;
    let fit = |p: f64| { let y: Vec<f64> = l.iter().map(|u| ((u - m) * p).exp() / p).collect(); let a = y.iter().sum::<f64>() / 40.; -20. * (y.iter().map(|k| (k - a).powi(2)).sum::<f64>() / 40.).ln() };
    let best = (-500..-10).map(|k| f64::from(k) / 100.).fold((f64::NEG_INFINITY, 0.), |b, p| if fit(p) > b.0 { (fit(p), p) } else { b }).1;
    assert!((in_v.parse::<f64>().unwrap() - best).abs() <= 0.0101, "{in_v} against {best}");
    let no = out(&d, "mv-out.csv");
    let (code, o, e) = entropy(&d, &["transform", &mv, "v", "--boxcox", "--to", &no]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("Nothing was written") && o.contains("does not depend on the unit"), "{o}");
    assert_eq!(lambda(&o), in_v, "{o}");
    assert!(!Path::new(&no).exists());
}
