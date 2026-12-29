//! One cell such as OVER or ---- makes a column of numbers text to the SQL engine, and then 100 is less than 40. The answer was
//! given with exit 0, a part of 100 A was written into good.csv, and only a line on stderr told of it. Such a question has no
//! answer now: no table, no file and exit 2. What does not ask by size is answered as before.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const TABLE: &str = "id,amps\n1,12\n2,100\n3,25\n4,OVER\n";

fn refused(d: &std::path::Path, q: &str, file: &str) {
    let (code, o, e) = entropy(d, &["sql", q, file]);
    assert!(code == 2 && o.is_empty(), "{q}: {code} {o}{e}");
    assert!(e.contains("Not answered") && e.contains("letter by letter") && e.contains("try_cast("), "{q}: {e}");
}

#[test]
fn numbers_are_never_compared_as_letters() {
    let d = folder("letters");
    let a = put(&d, "a.csv", TABLE);
    let dash = put(&d, "s.csv", &TABLE.replace("OVER", "----"));
    for f in [&a, &dash] {
        let t = if f == &a { "a" } else { "s" };
        for q in [
            "select count(*) = 0 as all_ok from T where amps > 40",
            "select id from T where amps <= 40",
            "select id from T where amps between 5 and 40",
            "select id from T where amps > '40'",
            "select id from T where amps = 100.0",
            "select id from T where amps in (12, 25)",
            "select min(amps) from T",
            "select max(amps) from T",
            "select max(\"amps\") || 'x' from T",
            "select id from T order by amps",
            "select * from T order by 2 desc limit 1",
            "select id, rank() over (order by amps) from T",
            "select max(amps) over () from T",
            "select greatest(amps, '40') from T",
            "select case when amps > 40 then 'over' else 'ok' end from T",
            // The column under another name, in a query inside the query, and with a function around it.
            "select max(x) from (select amps as x from T)",
            "with w as (select amps as x from T) select id from T where id in (select id from T where amps > 40)",
            "select x from (select amps as x, id from T) where x < 40",
            "select max(trim(amps)) from T",
            "select id from T where exists (select 1 from T as u where u.amps > 40)",
            "select count(*) filter (where amps > 40) from T",
            "select id, count(*) from T group by id having max(amps) > 40",
        ] {
            refused(&d, &q.replace('T', t), f);
        }
    }
    // The engine takes no 1 away from a text, so this one is not even asked.
    let (code, o, e) = entropy(&d, &["sql", "select max(\"amps\") - 1 from a", &a]);
    assert!(code == 2 && o.is_empty(), "{code} {o}{e}");
}

#[test]
fn no_file_is_written_from_such_a_question() {
    let d = folder("letters-to");
    let a = put(&d, "a.csv", TABLE);
    for to in ["good.csv", "good.parquet", "good.xlsx"] {
        let (code, o, e) = entropy(&d, &["sql", "select id, amps from a where amps <= 40", &a, "--to", to]);
        assert!(code == 2 && e.contains("letter by letter"), "{to}: {code} {o}{e}");
        assert!(!d.join(to).exists(), "{to} is there");
    }
    // A step of a pipeline said "done good".
    put(&d, "f.flow", "name = \"x\"\n[[step]]\nname = \"good\"\nfrom = [\"a.csv\"]\nsql = \"select id, amps from a where amps <= 40\"\nto = \"flow.csv\"\n");
    let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
    assert!(code != 0 && format!("{o}{e}").contains("letter by letter") && !d.join("flow.csv").exists(), "{code} {o}{e}");
    let left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains("half")).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// 12, 25 and 100 are numbers, and OVER is none: over 40 is 100 alone, the smallest is 12 and the largest 100.
#[test]
fn a_cast_is_an_answer_and_so_is_what_no_size_decides() {
    let d = folder("letters-cast");
    let a = put(&d, "a.csv", TABLE);
    let ask = |q: &str| {
        let (code, o, e) = entropy(&d, &["sql", q, &a]);
        assert_eq!(code, 0, "{q}: {o}{e}");
        o.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
    };
    assert_eq!(ask("select id from a where try_cast(amps as double) > 40"), ["2"]);
    assert_eq!(ask("select min(try_cast(amps as double)), max(try_cast(amps as double)) from a"), ["12 100"]);
    assert_eq!(ask("select max(cast(amps as varchar)) from a"), ["OVER"]);
    assert_eq!(ask("select amps from a where amps = 'OVER'"), ["OVER"]);
    assert_eq!(ask("select id, amps from a order by id desc limit 1"), ["4 OVER"]);
    assert_eq!(ask("select count(amps), max(id) from a"), ["4 4"]);
    assert_eq!(ask("select max(length(amps)) from a"), ["4"]);
    // Words are put in order as words, and part numbers with their zeros too.
    let p = put(&d, "p.csv", "part,maker\n00123,North\n00045,East\n");
    let (code, o, e) = entropy(&d, &["sql", "select part, maker from p order by maker", &p]);
    assert!(code == 0 && o.find("East") < o.find("North"), "{code} {o}{e}");
    let (code, o, e) = entropy(&d, &["sql", "select max(part) from p", &p]);
    assert!(code == 0 && o.contains("00123"), "{code} {o}{e}");
    // Without the cell, the same questions are answered by their numbers.
    let b = put(&d, "b.csv", "id,amps\n1,12\n2,100\n3,25\n");
    let (code, o, e) = entropy(&d, &["sql", "select min(amps) as low, max(amps) as high from b", &b]);
    assert!(code == 0 && o.contains("12") && o.contains("100"), "{code} {o}{e}");
}

/// The same for a question over more than one file.
fn none_of(d: &std::path::Path, q: &str, files: &[&str]) {
    let (code, o, e) = entropy(d, &[&["sql", q][..], files].concat());
    assert!(code == 2 && o.is_empty(), "{q}: {code} {o}{e}");
    assert!(e.contains("Not answered") && e.contains("letter by letter") && e.contains("try_cast("), "{q}: {e}");
}

/// The rows of an answer, without the line of the names, and what stands on stderr.
fn answered(d: &std::path::Path, q: &str, files: &[&str]) -> (Vec<String>, String) {
    let (code, o, e) = entropy(d, &[&["sql", q][..], files].concat());
    assert_eq!(code, 0, "{q}: {o}{e}");
    (o.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect(), e)
}

/// Of 12, 25, 100, 30 and 7, up to 40 are 12, 25, 30 and 7. By letters it was 12, 25, 100, 30 and ----: with a part of 100 A, and
/// without the one of 7 A. The first file has only numbers, so the column was one of numbers until the engine made text of it.
#[test]
fn a_number_in_front_does_not_hide_the_text_behind_it() {
    let d = folder("letters-union");
    let clean = put(&d, "clean.csv", "id,amps\n1,12\n2,25\n");
    let dirty = put(&d, "dirty.csv", "id,amps\n3,100\n4,30\n5,7\n6,----\n");
    let q = "select id, amps from (select id, amps from clean union all select id, amps from dirty) where amps <= 40";
    let (code, o, e) = entropy(&d, &["sql", q, &clean, &dirty, "--to", "good.csv"]);
    assert!(code == 2 && e.contains("letter by letter") && !d.join("good.csv").exists(), "{code} {o}{e}");
    // The largest is 100, and by letters it is 7. With 0 for the row 4 it is 100 again.
    for q in [
        "select max(amps) from (select amps from clean union all select amps from dirty)",
        "select id from (select id, amps from clean union select id, amps from dirty) order by amps desc limit 1",
        "select max(case when id = 4 then 0 else amps end) from dirty",
        "select id from dirty where case when id = 4 then 0 else amps end > 40",
        "select id from dirty where case when id = 4 then 0 else amps end between 5 and 40",
    ] {
        none_of(&d, q, &[&clean, &dirty]);
    }
    // With the cast it is 12, 25, 30 and 7.
    let q = "select id from (select id, amps from clean union all select id, try_cast(amps as bigint) from dirty) where amps <= 40 order by id";
    assert_eq!(answered(&d, q, &[&clean, &dirty]).0, ["1", "2", "4", "5"]);
}

/// The most of M1 is 100. By letters 25 stands before 100.
#[test]
fn the_order_of_distinct_on_is_looked_at() {
    let d = folder("letters-on");
    let a = put(&d, "a.csv", "motor,amps\nM1,100\nM1,25\nM1,----\nM2,12\n");
    none_of(&d, "select distinct on (motor) motor, amps from a order by motor, amps desc", &[&a]);
    // The order is that of the motors here, and it is words.
    assert_eq!(answered(&d, "select distinct on (motor) motor from a order by motor", &[&a]).0, ["M1", "M2"]);
}

/// The largest of 12, 100 and 25 is 100. By letters it is 25.
#[test]
fn a_computed_column_without_a_name_keeps_the_doubt() {
    let d = folder("letters-named");
    let a = put(&d, "a.csv", "id,amps\n1,12\n2,100\n3,25\n4,----\n");
    for q in [
        "select id, trim(amps) from a order by 2 desc limit 1",
        "select id, trim(amps) from a order by trim(amps) desc limit 1",
        "select id, coalesce(amps, '0') from a order by 2 desc limit 1",
        "select id, first_value(amps order by id) from a group by id order by 2 desc limit 1",
        "select array_max(array_agg(amps)) from a",
        "select array_min(array_agg(amps)) from a",
        "select array_sort(array_agg(amps)) from a",
    ] {
        none_of(&d, q, &[&a]);
    }
}

/// amps of a.csv is doubted. amps of b.csv holds the words high, low and mid, in this order by letters.
#[test]
fn a_column_of_the_same_name_in_another_file_is_answered() {
    let d = folder("letters-other");
    let a = put(&d, "a.csv", TABLE);
    let b = put(&d, "b.csv", "id,amps\n1,low\n2,high\n3,mid\n");
    let (rows, e) = answered(&d, "select amps from b order by amps", &[&a, &b]);
    assert!(rows == ["high", "low", "mid"] && !e.contains("letter by letter"), "{rows:?} {e}");
    assert_eq!(answered(&d, "select max(amps) from b", &[&a, &b]).0, ["mid"]);
    // high is in row 2, low in row 1 and mid in row 3.
    assert_eq!(answered(&d, "select a.id from a join b on a.id = b.id order by b.amps", &[&a, &b]).0, ["2", "1", "3"]);
    none_of(&d, "select a.id from a join b on a.id = b.id order by a.amps", &[&a, &b]);
}

/// The largest of 12, 100, 05 and 25 is 100, and by letters 25. The zero in front of the 5 keeps the column text on purpose, in JSON
/// the quotes do, and in m.csv the dashes are more than the numbers.
#[test]
fn numbers_that_are_text_are_not_put_in_order_whatever_file_they_come_from() {
    let d = folder("letters-any");
    let z = put(&d, "z.csv", "id,amps\n1,12\n2,100\n3,05\n4,25\n");
    let j = put(&d, "j.jsonl", "{\"id\":1,\"amps\":\"12\"}\n{\"id\":2,\"amps\":\"100\"}\n{\"id\":3,\"amps\":\"25\"}\n{\"id\":4,\"amps\":\"----\"}\n");
    let m = put(&d, "m.csv", "id,amps\n1,----\n2,----\n3,----\n4,100\n5,25\n");
    let (code, o, e) = entropy(&d, &["sql", "select * from j", &j, "--to", "k.parquet"]);
    assert_eq!(code, 0, "{o}{e}");
    let k = d.join("k.parquet").to_string_lossy().into_owned();
    for (t, f) in [("z", &z), ("j", &j), ("m", &m), ("k", &k)] {
        for q in ["select max(amps) from T", "select id from T order by amps desc limit 1", "select greatest(amps, '40') from T", "select id, row_number() over (order by amps) from T", "select array_max(array_agg(amps)) from T"] {
            none_of(&d, &q.replace('T', t), &[f]);
        }
        // 100 is in one row, whatever the order is.
        assert_eq!(answered(&d, &format!("select count(*) from {t} where amps = '100'"), &[f]).0, ["1"]);
    }
}

/// What is no number, and codes of one width, are put in order as before: by letters 00045 is before 00123, as 45 is before 123.
#[test]
fn words_dates_and_codes_are_put_in_order() {
    let d = folder("letters-good");
    let log = put(&d, "log.csv", "id,name\n1,12\n2,OVER\n3,4\n");
    let st = put(&d, "st.csv", "name\nOslo\nBern\nRome\n");
    assert_eq!(answered(&d, "select name from st order by name", &[&log, &st]).0, ["Bern", "Oslo", "Rome"]);
    let p = put(&d, "p.csv", "part,qty\n00123,1\n00045,2\n");
    assert_eq!(answered(&d, "select part from p order by part", &[&p]).0, ["00045", "00123"]);
    let j = put(&d, "j.jsonl", "{\"day\":\"2026-01-02\",\"at\":\"Bay 9\"}\n{\"day\":\"2025-12-31\",\"at\":\"Bay 10\"}\n{\"day\":\"2026-01-11\",\"at\":\"7\"}\n");
    assert_eq!(answered(&d, "select max(day) from j where day >= '2026-01-01'", &[&j]).0, ["2026-01-11"]);
    // One of the three is a number, so these are names: 7, Bay 10, Bay 9.
    assert_eq!(answered(&d, "select at from j order by at", &[&j]).0, ["7", "Bay 10", "Bay 9"]);
}

/// 1003-A stands beside 1001 and 1002: a code, and by letters 1001, 1002, 1003-A as by its numbers. 999 is less than 1001, and by
/// letters it is more.
#[test]
fn codes_with_a_letter_are_put_in_order_when_the_letters_do_it_rightly() {
    let d = folder("letters-codes");
    let p = put(&d, "p.csv", "part,qty\n1003-A,1\n1001,5\n1002,2\n");
    let (rows, e) = answered(&d, "select part from p order by part", &[&p]);
    assert!(rows == ["1001", "1002", "1003-A"] && e.contains("part holds numbers and is read here as text"), "{rows:?} {e}");
    assert_eq!(answered(&d, "select max(part) from p", &[&p]).0, ["1003-A"]);
    // By size it is not compared.
    none_of(&d, "select part from p where part > 1001", &[&p]);
    let w = put(&d, "w.csv", "part,qty\n1003-A,1\n1001,5\n999,2\n");
    none_of(&d, "select part from w order by part", &[&w]);
}

/// pandas writes text as categories. Over 40 is 100 alone, and by letters it is none of 12, 100 and 25: the check was true.
#[test]
fn text_of_a_category_is_text() {
    let d = folder("letters-dict");
    let j = put(&d, "j.jsonl", "{\"id\":1,\"amps\":\"12\"}\n{\"id\":2,\"amps\":\"100\"}\n{\"id\":3,\"amps\":\"25\"}\n");
    let (code, o, e) = entropy(&d, &["sql", "select id, arrow_cast(amps, 'Dictionary(Int32, Utf8)') as amps from j", &j, "--to", "d.parquet"]);
    assert_eq!(code, 0, "{o}{e}");
    let f = d.join("d.parquet").to_string_lossy().into_owned();
    none_of(&d, "select count(*) = 0 as all_ok from d where amps > 40", &[&f]);
    none_of(&d, "select max(amps) from d", &[&f]);
}

/// The state is over or ok, and no amps is in it. Row 4 is OVER.
#[test]
fn a_case_has_the_letters_of_what_it_gives() {
    let d = folder("letters-case");
    let a = put(&d, "a.csv", TABLE);
    let q = "select id, case amps when 'OVER' then 'over' else 'ok' end as state from a order by state, id";
    assert_eq!(answered(&d, q, &[&a]).0, ["1 ok", "2 ok", "3 ok", "4 over"]);
    none_of(&d, "select id, case id when 4 then '0' else amps end as x from a order by x", &[&a]);
}

/// a is in one row and b in two, and the list a, b stands before the list b. east is before north. Of the sizes 9, 12 and 100 the largest
/// is 100, and by letters it is 9.
#[test]
fn lists_and_structs_do_not_stop_a_good_question() {
    let d = folder("letters-lists");
    let j = put(&d, "j.jsonl", "{\"id\":1,\"tags\":[\"a\",\"b\"],\"place\":{\"site\":\"north\"}}\n{\"id\":2,\"tags\":[\"b\"],\"place\":{\"site\":\"east\"}}\n");
    assert_eq!(answered(&d, "select unnest(tags) as tag, count(*) from j group by 1 order by 1", &[&j]).0, ["a 1", "b 2"]);
    assert_eq!(answered(&d, "select tag, count(*) from (select unnest(tags) as tag from j) group by tag order by tag", &[&j]).0, ["a 1", "b 2"]);
    assert_eq!(answered(&d, "select id from j order by tags", &[&j]).0, ["1", "2"]);
    assert_eq!(answered(&d, "select array_sort(tags) from j", &[&j]).0.len(), 2);
    assert_eq!(answered(&d, "select * from (select unnest(place) from j) order by 1", &[&j]).0, ["east", "north"]);
    let m = put(&d, "m.jsonl", "{\"id\":1,\"sizes\":[\"9\",\"12\"]}\n{\"id\":2,\"sizes\":[\"100\"]}\n");
    none_of(&d, "select max(mm) from (select unnest(sizes) as mm from m)", &[&m]);
    // As the message says it.
    assert_eq!(answered(&d, "select max(mm) from (select try_cast(unnest(sizes) as double) as mm from m)", &[&m]).0, ["100"]);
}

/// 1k is 1000, 4k7 is 4700, 1M is a million, 22 to 47 are less, and by letters 47 is the largest. 10uF says no size beside 22. The A of 1003 A is a unit and
/// no prefix, so it may be a code, and is put in order.
#[test]
fn a_number_with_a_unit_or_a_prefix_is_no_code() {
    let d = folder("letters-units");
    for cell in ["1k", "1M", "4k7", "10uF"] {
        let r = put(&d, "r.csv", &format!("ref,r\nR1,22\nR2,47\nR3,{cell}\n"));
        let j = put(&d, "j.jsonl", &format!("{{\"ref\":\"R1\",\"r\":\"22\"}}\n{{\"ref\":\"R2\",\"r\":\"47\"}}\n{{\"ref\":\"R3\",\"r\":\"{cell}\"}}\n"));
        for (t, f) in [("r", &r), ("j", &j)] {
            for q in ["select max(r) from T", "select ref from T order by r", "select ref from T where r > '40'", "select ref from T where r > 40"] {
                none_of(&d, &q.replace('T', t), &[f]);
            }
        }
    }
    // Codes: a letter behind a separator, or in front. By letters 1001, 1002 and then the code, as by the numbers 1001, 1002 and 1003.
    for cell in ["1003-A", "1003/A", "1003.A", "1003 B", "1003 A", "R12"] {
        let p = put(&d, "p.csv", &format!("part,qty\n{cell},1\n1002,5\n1001,2\n"));
        assert_eq!(answered(&d, "select part from p order by part", &[&p]).0, ["1001", "1002", cell]);
        none_of(&d, "select part from p where part > 1001", &[&p]);
    }
}

/// A file with one column v of texts.
fn texts(d: &std::path::Path, cells: &[&str]) -> String {
    put(d, "u.jsonl", &cells.iter().map(|c| format!("{{\"v\":\"{c}\"}}\n")).collect::<String>())
}

/// By their numbers 9 A is less than 12 A and 12 A less than 100 A. By letters it is 100 A, 12 A, 9 A, so 9 A was the largest. In the same way
/// 100,5 V is more than 9,5 V, 100% more than 80%, 1200 mm more than 900 mm, and 1000 g, with a comma as 1,000 g, more than 999 g.
#[test]
fn a_column_of_quantities_is_a_column_of_numbers() {
    let d = folder("letters-quantities");
    for (cells, write, most) in [
        (&["9 A", "12 A", "100 A"][..], "try_cast(regexp_replace(trim(v), ' *A$', '') as double)", "100"),
        (&["9A", "12A", "100A", "OVER"][..], "try_cast(regexp_replace(trim(v), ' *A$', '') as double)", "100"),
        (&["9,5 V", "100,5 V"][..], "try_cast(replace(regexp_replace(trim(v), ' *V$', ''), ',', '.') as double)", "100.5"),
        (&["80%", "100%"][..], "try_cast(regexp_replace(trim(v), ' *%$', '') as double)", "100"),
        (&["900 mm", "1200 mm"][..], "try_cast(regexp_replace(trim(v), ' *mm$', '') as double)", "1200"),
        (&["999 g", "1,000 g"][..], "try_cast(replace(regexp_replace(trim(v), ' *g$', ''), ',', '') as double)", "1000"),
    ] {
        let f = texts(&d, cells);
        for q in ["select max(v) from u", "select min(v) from u", "select v from u order by v", "select v from u where v > '40'", "select v from u where v > 40", "select greatest(v, '5 A') from u"] {
            none_of(&d, q, &[&f]);
            let (_, _, e) = entropy(&d, &["sql", q, &f]);
            assert!(e.contains("unit has to be taken off first") && e.contains(write), "{q} over {cells:?}: {e}");
        }
        // What the message says to write gives the largest.
        assert_eq!(answered(&d, &format!("select max({write}) from u"), &[&f]).0, [most]);
    }
    // The same in a text table, and no file is written from it. Up to 40 A are 9 A and 12 A, and by letters 100 A and 12 A.
    let a = put(&d, "a.csv", "id,amps\n1,9 A\n2,12 A\n3,100 A\n");
    none_of(&d, "select max(amps) from a", &[&a]);
    let (code, o, e) = entropy(&d, &["sql", "select id, amps from a where amps <= '40 A'", &a, "--to", "good.csv"]);
    assert!(code == 2 && e.contains("letter by letter") && !d.join("good.csv").exists(), "{code} {o}{e}");
    // What no order decides is answered: 100 A is in one row.
    assert_eq!(answered(&d, "select id from a where amps = '100 A'", &[&a]).0, ["3"]);
}

/// 1M is 1000k and more than 22k, 1 kV is 1000 V and more than 900 V, and 10k0 is 10000 and more than 4k7, which is 4700. By letters each of them stands
/// first. 100k is more than 22k and stands before it. 1.234.567 A is more than 9 A. No expression is offered for these: without
/// its k, 4k7 would be 47, and without its V, 1 kV would be left out.
#[test]
fn a_prefix_is_not_taken_off() {
    let d = folder("letters-prefixes");
    for cells in [&["1M", "22k"][..], &["900 V", "1 kV"], &["4k7", "10k0"], &["1k", "22k", "100k"], &["1.234.567 A", "9 A"]] {
        let f = texts(&d, cells);
        for q in ["select max(v) from u", "select v from u order by v desc", "select v from u where v >= '5k'", "select v from u where v > 40"] {
            none_of(&d, q, &[&f]);
            let (_, _, e) = entropy(&d, &["sql", q, &f]);
            assert!(e.contains("a prefix such as k or M cannot be taken off so simply") && !e.contains("replace("), "{q} over {cells:?}: {e}");
        }
    }
}

/// By letters and by numbers 1 A is before 2 A and 2 A before 5 A, 9.5 V before 9.75 V, 1980s before 1990s, and 4k7, which is 4700, before 5k6. 2 A and 3 V have no
/// order, and their numbers have. The others are no quantities: versions with a letter, codes, and words with one quantity among them.
#[test]
fn quantities_whose_letters_stand_in_order_are_answered_and_so_are_codes() {
    let d = folder("letters-in-order");
    for cells in [&["1 A", "2 A", "5 A"][..], &["2 A", "3 V"], &["9.5 V", "9.75 V"], &["1980s", "1990s"], &["4k7", "5k6"], &["1.0.2g", "1.1.0l", "1.1.1m"], &["1003-A", "R12", "R9"], &["9 A", "open", "short"]] {
        // The file has them the other way round.
        let f = texts(&d, &cells.iter().rev().copied().collect::<Vec<_>>());
        assert_eq!(answered(&d, "select v from u order by v", &[&f]).0, cells);
        assert_eq!(answered(&d, "select max(v) from u", &[&f]).0, [cells[cells.len() - 1]]);
    }
    let a = put(&d, "a.csv", "id,amps\n1,5 A\n2,1 A\n3,2 A\n");
    assert_eq!(answered(&d, "select id from a order by amps", &[&a]).0, ["2", "3", "1"]);
}

/// 9,5 and 100,5 are nine and a half and a hundred and a half, and by letters 9,5 is the largest. 999 is less than 1,000 when the comma
/// stands between the thousands, and nothing in those two cells says that it does. 1,234,567 says it, and 1.234,5 says the opposite.
#[test]
fn numbers_with_commas_are_numbers() {
    let d = folder("letters-commas");
    let json = |name: &str, cells: &[&str]| put(&d, name, &cells.iter().map(|c| format!("{{\"v\":\"{c}\"}}\n")).collect::<String>());
    let (point, none) = ("try_cast(replace(v, ',', '.') as double)", "try_cast(replace(v, ',', '') as double)");
    let both = "try_cast(replace(replace(v, '.', ''), ',', '.') as double)";
    for (cells, write, most) in [
        (&["9,5", "100,5"][..], &[point][..], "100.5"),
        (&["999", "1,000"][..], &[none, point][..], "1000"),
        (&["999", "1,000", "1,234,567"][..], &[none][..], "1234567"),
        (&["9,5", "1.234,5"][..], &[both][..], "1234.5"),
    ] {
        let j = json("j.jsonl", cells);
        for q in ["select max(v) from j", "select v from j order by v", "select v from j where v > '50'", "select v from j where v > 50"] {
            none_of(&d, q, &[&j]);
            let (_, _, e) = entropy(&d, &["sql", q, &j]);
            for w in [point, none, both] {
                assert_eq!(e.contains(w), write.contains(&w), "{q} over {cells:?}, {w}: {e}");
            }
        }
        // What the message says to write gives the largest.
        assert_eq!(answered(&d, &format!("select max({}) from j", write[0]), &[&j]).0, [most]);
    }
    // 3,5 says that the comma is the decimal sign: 1.25, 2.125 and 3.5 stand in this order by letters too.
    let j = json("j.jsonl", &["3,5", "1,250", "2,125"]);
    assert_eq!(answered(&d, "select v from j order by v", &[&j]).0, ["1,250", "2,125", "3,5"]);
}

/// amps is 100 in row 2 alone. As "amps = 100.0" does, "case amps when 100.0" compares 100 with the letters 100.0, and counted none.
#[test]
fn a_case_that_compares_with_a_number_is_as_an_equals_sign() {
    let d = folder("letters-when");
    let a = put(&d, "a.csv", TABLE);
    none_of(&d, "select count(*) from a where amps = 100.0", &[&a]);
    none_of(&d, "select count(case amps when 100.0 then 1 end) from a", &[&a]);
    assert_eq!(answered(&d, "select count(case try_cast(amps as double) when 100.0 then 1 end) from a", &[&a]).0, ["1"]);
}

/// One number among two cells is not put in another order by its letters: 9 and Unknown stand so. Beside the '100' of the question it is one of two numbers,
/// and 9 is not more than 100, though its letters are.
#[test]
fn a_number_of_the_question_is_a_cell_too() {
    let d = folder("letters-one");
    let j = put(&d, "j.jsonl", "{\"id\":1,\"v\":\"9\"}\n{\"id\":2,\"v\":\"Unknown\"}\n");
    assert_eq!(answered(&d, "select v from j order by v", &[&j]).0, ["9", "Unknown"]);
    none_of(&d, "select id from j where v > '100'", &[&j]);
    let k = put(&d, "k.jsonl", "{\"id\":1,\"v\":\"9\"}\n{\"id\":2,\"v\":\"Unknown\"}\n{\"id\":3,\"v\":\"12\"}\n");
    none_of(&d, "select id from k where v > '100'", &[&k]);
}

/// Whatever the unit is, 100 of it are more than 12 and 12 more than 9, and by letters 9 is the largest. The same for 9000 and 12000 RPM, 900 and 1500 rpm, and
/// the codes 999-A and 1003-A.
#[test]
fn a_unit_that_no_list_has_is_a_unit() {
    let d = folder("letters-any-unit");
    for unit in ["VDC", "VAC", "RPM", "PSI", "GB", "lbs", "hrs", "pcs"] {
        let f = texts(&d, &[&format!("9 {unit}"), &format!("12 {unit}"), &format!("100 {unit}")]);
        let write = format!("try_cast(regexp_replace(trim(v), ' *{unit}$', '') as double)");
        for q in ["select max(v) from u", "select v from u order by v", "select v from u where v > '40'"] {
            none_of(&d, q, &[&f]);
            let (_, _, e) = entropy(&d, &["sql", q, &f]);
            assert!(e.contains(&write), "{q}: {e}");
        }
        assert_eq!(answered(&d, &format!("select max({write}) from u"), &[&f]).0, ["100"]);
    }
    for cells in [&["9000 RPM", "12000 RPM"][..], &["9000 RPM", "12000 rpm"], &["900 rpm", "1 500 rpm"], &["9 mm\u{b2}", "12 mm\u{b2}"], &["999-A", "1003-A"]] {
        let f = texts(&d, cells);
        none_of(&d, "select max(v) from u", &[&f]);
        none_of(&d, "select min(v) from u", &[&f]);
    }
    let psu = put(&d, "psu.csv", "id,supply\n1,9 VDC\n2,12 VDC\n3,100 VDC\n");
    none_of(&d, "select max(supply) from psu", &[&psu]);
}

/// 1 VDC is 1000 mVDC and more than 900, 1 GB is more than 512 MB, 30 cm less than 5 m, and 1k more than 900R. By letters it is the other way round in each.
#[test]
fn one_unit_with_two_prefixes_is_not_put_in_order() {
    let d = folder("letters-two-prefixes");
    for cells in [["900 mVDC", "1 VDC"], ["512 MB", "1 GB"], ["5 m", "30 cm"], ["900R", "1k"]] {
        let f = texts(&d, &cells);
        none_of(&d, "select max(v) from u", &[&f]);
        none_of(&d, "select v from u order by v", &[&f]);
    }
}

/// By letters these stand as by their numbers: 12, 12 and 14; 1, 1 and 2; 1000, 1500 and 2200; 1, 2.2 and 5; 12, 22 and 47. A, C and F are units, and no
/// prefixes that make a number larger.
#[test]
fn codes_and_values_whose_letters_do_it_rightly_are_put_in_order() {
    let d = folder("letters-rightly");
    for cells in [["12", "12A", "14"], ["1A", "1C", "2A"], ["1A", "2F", "3C"], ["1k", "1k5", "2k2"], ["1R0", "2R2", "5R"], ["12 A", "22", "47"]] {
        let turned = [cells[2], cells[0], cells[1]];
        let j = texts(&d, &turned);
        let c = put(&d, "c.csv", &format!("id,v\n1,{}\n2,{}\n3,{}\n", turned[0], turned[1], turned[2]));
        for (t, f) in [("u", &j), ("c", &c)] {
            let (rows, e) = answered(&d, &format!("select v from {t} order by v"), &[f]);
            assert!(rows == cells && !e.contains("by its letters"), "{rows:?} {e}");
            assert_eq!(answered(&d, &format!("select min(v) from {t}"), &[f]).0, [cells[0]]);
            assert_eq!(answered(&d, &format!("select max(v) from {t}"), &[f]).0, [cells[2]]);
        }
    }
}

/// Each file has one number in a column. 100 is more than 12, so the check is not true. 100 and 101 are over the limit of 12, so all_ok is not true. Of 9 and 100 the
/// largest is 100. And 100 is more than 12, though its letters are less.
#[test]
fn the_numbers_of_all_sources_count_together() {
    let d = folder("letters-together");
    let result = put(&d, "result.jsonl", "{\"amps\":\"100\",\"max_amps\":\"12\"}\n");
    none_of(&d, "select amps <= max_amps from result", &[&result]);
    none_of(&d, "select amps from result where amps > '12'", &[&result]);
    put(&d, "f.flow", "name = \"x\"\n[[step]]\nname = \"limit\"\nfrom = [\"result.jsonl\"]\ncheck = \"select amps <= max_amps from result\"\n");
    let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
    assert!(code != 0 && format!("{o}{e}").contains("letter by letter"), "{code} {o}{e}");
    let runs = put(&d, "runs.jsonl", "{\"amps\":\"100\"}\n{\"amps\":\"101\"}\n");
    let spec = put(&d, "spec.jsonl", "{\"lim\":\"12\"}\n");
    none_of(&d, "select count(*) = 0 as all_ok from runs where amps > (select lim from spec)", &[&runs, &spec]);
    let (one, two) = (put(&d, "r1.jsonl", "{\"v\":\"9\"}\n"), put(&d, "r2.jsonl", "{\"v\":\"100\"}\n"));
    none_of(&d, "select max(v) from (select v from r1 union all select v from r2)", &[&one, &two]);
}

/// By letters 10/1/2026 is before 9/1/2026, 10:15 before 9:30, 10.0.0.1 before 9.1.1.1 and 12 mm2 before 9 mm2, and 22 before 3.3V. That is said, and a check is
/// not passed with it. With the year first and with two digits the letters are right, and nothing is said.
#[test]
fn an_order_that_only_letters_make_is_said() {
    let d = folder("letters-said");
    for cells in [&["10/1/2026", "9/1/2026"][..], &["10:15", "9:30"], &["10.0.0.1", "9.1.1.1"], &["12 mm2", "9 mm2"], &["22", "3.3V", "47"]] {
        let f = texts(&d, cells);
        for q in ["select v from u order by v", "select v from u where v > '0' order by v"] {
            let (rows, e) = answered(&d, q, &[&f]);
            assert!(rows == cells && e.contains("v of u is put in order here by its letters"), "{rows:?} {e}");
        }
        let (code, o, e) = entropy(&d, &["sql", "select v from u order by v", &f, "--to", "out.csv"]);
        assert!(code == 0 && e.contains("by its letters"), "{code} {o}{e}");
        std::fs::remove_file(d.join("out.csv")).unwrap();
        // The last by letters is what the check asks for, so without the note it would pass.
        put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"last\"\nfrom = [\"u.jsonl\"]\ncheck = \"select max(v) = '{}' from u\"\n", cells[cells.len() - 1]));
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        assert!(code != 0 && format!("{o}{e}").contains("by its letters"), "{code} {o}{e}");
    }
    for cells in [["2025-01-02", "2026-12-25"], ["09:30", "10:15"], ["2026-12-25 09:30", "2026-12-25 10:15"]] {
        let f = texts(&d, &cells);
        let (rows, e) = answered(&d, "select v from u order by v", &[&f]);
        assert!(rows == cells && !e.contains("by its letters"), "{rows:?} {e}");
        put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"last\"\nfrom = [\"u.jsonl\"]\ncheck = \"select max(v) = '{}' from u\"\n", cells[1]));
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        assert_eq!(code, 0, "{o}{e}");
    }
}

/// Asks for the order, the smallest and the largest of these cells, which stand here as their letters put them. `said`: whether the answer has the
/// note, and a check that is true by letters is stopped.
fn by_their_letters(d: &std::path::Path, cells: &[&str], said: bool) {
    // The file has them the other way round.
    let f = texts(d, &cells.iter().rev().copied().collect::<Vec<_>>());
    let last = cells[cells.len() - 1];
    for (q, rows) in [("select v from u order by v", cells), ("select min(v) from u", &cells[..1]), ("select max(v) from u", &[last][..])] {
        let (found, e) = answered(d, q, &[&f]);
        assert_eq!(found, rows, "{q}: {e}");
        assert_eq!(e.contains("v of u is put in order here by its letters"), said, "{q} over {cells:?}: {e}");
    }
    put(d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"last\"\nfrom = [\"u.jsonl\"]\ncheck = \"select max(v) = '{last}' from u\"\n"));
    let (code, o, e) = entropy(d, &["flow", "f.flow"]);
    assert_eq!(code != 0, said, "{cells:?}: {code} {o}{e}");
    assert_eq!(format!("{o}{e}").contains("by its letters"), said, "{cells:?}: {o}{e}");
}

/// The first numbers are the same here, and the ones behind them are not. By letters 9/10 stands before 9/2 and 1/12 before 1/2, for a 1 is less than a 2.
/// By time 2 September is before 10 September, and 2 January before 12 January. Version 1.9.0 is before 1.10.0, address 10.0.0.9 before 10.0.0.10,
/// 9:30:9 before 9:30:10, and 1,2,3 before 1,10,3.
#[test]
fn every_number_of_a_cell_counts_in_its_order() {
    let d = folder("letters-groups");
    for cells in [["9/10/2026", "9/2/2026"], ["1/12/2026", "1/2/2026"], ["1.10.0", "1.9.0"], ["10.0.0.10", "10.0.0.9"], ["9:30:10", "9:30:9"], ["1,10,3", "1,2,3"]] {
        by_their_letters(&d, &cells, true);
    }
    // The same in a text table: the last day is 10 September.
    let c = put(&d, "c.csv", "id,day\n1,9/2/2026\n2,9/10/2026\n");
    let (rows, e) = answered(&d, "select max(day) from c", &[&c]);
    assert!(rows == ["9/2/2026"] && e.contains("day of c is put in order here by its letters"), "{rows:?} {e}");
}

/// With the day in front, 1 December stands before 8 November, and 1 February before 31 January. With the month in front, 15 January 2026 stands before
/// 31 December 2025.
#[test]
fn dates_with_the_year_behind_are_not_in_the_order_of_time() {
    let d = folder("letters-year-behind");
    for cells in [["01.12.2026", "08.11.2026"], ["01-02-2026", "31-01-2026"], ["01/15/2026", "12/31/2025"], ["01.12.2026 09:30", "08.11.2026 10:00"], ["10/1/2026", "9/1/2026 08:00"]] {
        by_their_letters(&d, &cells, true);
    }
    // Only the day is another, or only the year, and with two digits the letters are right.
    for cells in [&["01/09/2026", "02/09/2026", "10/09/2026"][..], &["31.12.2025", "31.12.2026"], &["01.12.2026 09:30", "01.12.2026 10:15"]] {
        by_their_letters(&d, cells, false);
    }
}

/// 15 January, 3 February and 30 November stand so by letters too, and 1 November and 8 December in both readings: 11 January is before 12 August. With
/// 3 October between them they do not: by letters it stands behind 1 November. 01/15 has the month in front and 15/02 the day, so nobody can say the order.
#[test]
fn dates_get_the_note_when_time_has_another_order() {
    let d = folder("letters-time");
    for cells in [&["01/15/2026", "02/03/2026", "11/30/2026"][..], &["01.11.2026", "08.12.2026"], &["12/31/2025", "12/31/2026"]] {
        by_their_letters(&d, cells, false);
    }
    for cells in [&["01.11.2026", "03.10.2026", "08.12.2026"][..], &["01/15/2026", "15/02/2026"]] {
        by_their_letters(&d, cells, true);
    }
}

/// December 2025 is before January 2026, and 8 November before 1 December, however the date is written. One in the afternoon is after nine in the morning.
/// January 2026 is before December 2026, 1 November before 8 December, and ten in the morning before nine in the evening.
#[test]
fn dates_are_known_in_other_ways_of_writing() {
    let d = folder("letters-date-ways");
    for cells in [["01/2026", "12/2025"], ["01. 12. 2026", "08. 11. 2026"], ["01.12.2026.", "08.11.2026."], ["01.12.2026-09:30", "08.11.2026-10:00"], ["01/15/2026 01:00 PM", "01/15/2026 09:00 AM"]] {
        by_their_letters(&d, &cells, true);
    }
    for cells in [["01/2026", "12/2026"], ["01. 11. 2026", "08. 12. 2026"], ["01.11.2026.", "08.12.2026."], ["01.11.2026-09:30", "08.12.2026-08:00"], ["01/15/2026 10:00 AM", "01/15/2026 9:00 PM"]] {
        by_their_letters(&d, &cells, false);
    }
}

/// 05-2100 and 06-2001 look like a month and a year, and 05-1001 and 06-3000 do not, so all four are part numbers, and their letters have them in order. 300 is
/// less than 2001, and 2001 less than 10001. Without the part numbers January 2001 is before May 2000 only by letters.
#[test]
fn part_numbers_are_no_months() {
    let d = folder("letters-no-months");
    by_their_letters(&d, &["05-1001", "05-2100", "06-2001", "06-3000"], false);
    for cells in [["05-2001", "05-300"], ["05-10001", "05-2001"], ["01-2001", "05-2000"]] {
        by_their_letters(&d, &cells, true);
    }
    // What the guide says to write for a month and a year: January 2026 is after December 2025.
    let f = texts(&d, &["12/2025", "01/2026"]);
    let (rows, e) = answered(&d, "select cast(max(to_date('01/' || v, '%d/%m/%Y')) as varchar) from u", &[&f]);
    assert!(rows == ["2026-01-01"] && !e.contains("by its letters"), "{rows:?} {e}");
}

/// December 2025 is before January 2026, and by letters it stands behind. A blank such as 12/9999, 99/9999, 12/2999 or 12/3000, a year of two digits and a month 13 are odd
/// cells and no part numbers, and the months beside them are months still. So are they with two spaces or a no-break space behind the sign.
#[test]
fn one_odd_cell_does_not_hide_the_months() {
    let d = folder("letters-odd-month");
    for cells in [["01/2026", "12/2025", "12/9999"], ["01/2026", "12/2025", "99/9999"], ["01/2026", "12/2025", "12/2999"], ["01/2026", "12/2025", "12/3000"], ["01/2026", "05/25", "12/2025"], ["01/2026", "12/2025", "13/2025"]] {
        by_their_letters(&d, &cells, true);
    }
    for cells in [["01/  2026", "12/  2025"], ["01/2026", "12/  2025"], ["01/\u{a0}2026", "12/\u{a0}2025"]] {
        let f = texts(&d, &cells);
        let (_, e) = answered(&d, "select max(v) from u", &[&f]);
        assert!(e.contains("v of u is put in order here by its letters"), "{cells:?}: {e}");
    }
}

/// 12 AM is midnight and before 1 AM, and 12 PM is noon and before 1 PM. By letters 01 stands before 12.
#[test]
fn twelve_is_the_first_hour_without_minutes_too() {
    let d = folder("letters-twelve");
    for cells in [["01/15/2026 01 AM", "01/15/2026 12 AM"], ["01/15/2026 01 PM", "01/15/2026 12 PM"]] {
        by_their_letters(&d, &cells, true);
    }
    by_their_letters(&d, &["01/15/2026 01 AM", "01/15/2026 12 PM"], false);
}

/// 2.25 is less than 2.5, 11.575 less than 11.6, and -10 less than -2, as the letters have it. 10.25 is more than 2.5, and by letters it is less.
#[test]
fn fractions_in_a_list_stay_fractions() {
    let d = folder("letters-lists-of-decimals");
    for cells in [["1.5,2.25,3.5", "1.5,2.5,3.5"], ["48.137,11.575", "48.137,11.6"], ["48.1,-10", "48.1,-2"]] {
        by_their_letters(&d, &cells, false);
    }
    by_their_letters(&d, &["1.5,10.25", "1.5,2.5"], true);
}

/// 1/10 is behind 1/2 by its numbers and before it by its letters. In a cell of more than 200 letters only the first number is looked at, and it is 1 in both.
#[test]
fn a_very_long_cell_is_held_by_its_first_number() {
    let d = folder("letters-long");
    for (more, said) in [(10, true), (250, false)] {
        let long = "n".repeat(more);
        let f = texts(&d, &[&format!("1/2 {long}"), &format!("1/10 {long}")]);
        let (rows, e) = answered(&d, "select length(max(v)) from u", &[&f]);
        assert!(rows == [(more + 4).to_string()] && e.contains("by its letters") == said, "{more}: {rows:?} {e}");
    }
}

/// Cells that are not written the same way are held against each other by their first numbers. By letters 10 stands before 9 in each pair, so the last is
/// 9-Feb-2026, 9:00 AM and 9:30. By time 10 March is after 9 February, ten in the evening after nine in the morning, and 10:15:20 after 9:30.
#[test]
fn cells_that_are_written_in_two_ways_keep_their_note() {
    let d = folder("letters-two-ways");
    for cells in [["10-Mar-2026", "9-Feb-2026"], ["10:00 PM", "9:00 AM"], ["10:15:20", "9:30"]] {
        by_their_letters(&d, &cells, true);
    }
}

/// With the year first and with two digits, letters are the order of time. A quarter of a second is less than a half. 74HC00 is before 74HC595. In a
/// UUID and in a serial number with letters between its digits there is no size, and 1.25 mm2 is less than 1.5 mm2. 1456 and 1500 are no years here but
/// the builds of two versions, and 1.2 is before 1.3.
#[test]
fn what_the_letters_put_in_order_rightly_gets_no_note() {
    let d = folder("letters-no-note");
    for cells in [
        ["2026-09-02", "2026-09-10"],
        ["2026-12-25T09:30", "2026-12-25T10:15"],
        ["2026-12-25 09:30:15.25", "2026-12-25 09:30:15.5"],
        ["09:30", "09:45"],
        ["1fab4c2d-7f3e-4b1a-9c5d-2e8f6a7b1c3d", "9f1c2d3e-4a5b-4c7d-8e9f-0a1b2c3d4e5f"],
        ["74HC00", "74HC595"],
        ["12-10A4", "12-3A4"],
        ["1.2.0", "1.3.0"],
        ["1.2.1456", "1.3.1500"],
        ["1.25 mm2", "1.5 mm2"],
    ] {
        by_their_letters(&d, &cells, false);
    }
}

/// What the note says to write gives the order of time: 10 September is after 2 September, and 1 December after 8 November.
#[test]
fn the_note_says_how_to_read_a_date() {
    let d = folder("letters-to-date");
    let f = texts(&d, &["9/2/2026", "9/10/2026"]);
    let (_, e) = answered(&d, "select max(v) from u", &[&f]);
    assert!(e.contains("to_date(v, '%m/%d/%Y')") && e.contains("to_timestamp(v, '%m/%d/%Y %H:%M')"), "{e}");
    let (rows, e) = answered(&d, "select cast(max(to_date(v, '%m/%d/%Y')) as varchar) from u", &[&f]);
    assert!(rows == ["2026-09-10"] && !e.contains("by its letters"), "{rows:?} {e}");
    assert_eq!(answered(&d, "select v from u order by to_date(v, '%m/%d/%Y')", &[&f]).0, ["9/2/2026", "9/10/2026"]);
    let f = texts(&d, &["01.12.2026 09:30", "08.11.2026 10:00"]);
    let (rows, e) = answered(&d, "select cast(max(to_timestamp(v, '%d.%m.%Y %H:%M')) as varchar) from u", &[&f]);
    assert!(rows == ["2026-12-01T09:30:00"] && !e.contains("by its letters"), "{rows:?} {e}");
}

/// December is month 12 and after month 9. The engine makes text of the 12 when 9 stands in quotes, and by letters 12 is less than 9.
#[test]
fn a_number_in_quotes_makes_text_of_a_date_part() {
    let d = folder("letters-part");
    let j = put(&d, "j.jsonl", "{\"id\":1,\"day\":\"2026-03-01\"}\n{\"id\":2,\"day\":\"2026-12-25\"}\n");
    none_of(&d, "select id from j where date_part('month', cast(day as date)) >= '9'", &[&j]);
    assert_eq!(answered(&d, "select id from j where date_part('month', cast(day as date)) >= 9", &[&j]).0, ["2"]);
}
