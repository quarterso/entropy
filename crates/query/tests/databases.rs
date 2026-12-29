//! Questions over a SQLite file, and over a real Postgres when one is there (QUARTER_PG=postgres://...).

use quarter_query::{Cells, Lake, db};

fn numbers(a: &quarter_query::Answer, i: usize) -> Vec<f64> {
    match &a.columns[i].cells { Cells::Numbers(v) => v.clone(), Cells::Words(w) => panic!("words: {w:?}") }
}

fn words(a: &quarter_query::Answer, i: usize) -> Vec<String> {
    match &a.columns[i].cells { Cells::Words(v) => v.clone(), Cells::Numbers(w) => panic!("numbers: {w:?}") }
}

#[test]
fn a_sqlite_file_answers_beside_a_table_of_text() {
    let d = std::env::temp_dir().join(format!("quarter-db-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join("shop.data");
    let c = rusqlite::Connection::open(&file).unwrap();
    c.execute_batch("CREATE TABLE flights (id INTEGER PRIMARY KEY, motor VARCHAR(8), amps REAL, \"odd \"\" name\" INT, grade INTEGER, big NUMERIC, price NUMBER(10,2), made DATETIME);
        CREATE VIEW strong AS SELECT motor, amps * 2 AS twice FROM flights WHERE amps > 2;
        CREATE TABLE empty (a INT);
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000) INSERT INTO flights SELECT i, 'M' || (i % 4), i / 10.0, NULL, i, i, i / 4.0, '2026-12-01' FROM n;
        UPDATE flights SET grade = 'good' WHERE id = 40000; UPDATE flights SET big = 9007199254740993 WHERE id = 3;").unwrap();
    let before = std::fs::read(&file).unwrap();
    std::fs::write(d.join("names.csv"), "motor,maker\nM1,North\nM2,East\n").unwrap();
    let l = Lake::new().unwrap();
    let t = l.open(file.to_str().unwrap()).unwrap();
    assert_eq!(t.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["empty", "flights", "strong"]);
    assert_eq!(t[2].columns, [("motor".into(), "Utf8".into()), ("twice".into(), "Float64".into())]);
    l.open(d.join("names.csv").to_str().unwrap()).unwrap();

    let a = l.ask("select maker, count(*), max(amps) from flights join names using (motor) where id <= 100 and flights.motor = 'M1' group by maker", 10).unwrap();
    assert_eq!((words(&a, 0), numbers(&a, 1), numbers(&a, 2)), (vec!["North".to_string()], vec![25.], vec![9.7]));
    assert_eq!(numbers(&l.ask("select count(*) from flights", 10).unwrap(), 0), [50_000.]);
    assert_eq!(numbers(&l.ask("select count(*) from empty", 10).unwrap(), 0), [0.]);
    assert_eq!(numbers(&l.ask("select sum(twice) from strong where twice < 5", 10).unwrap(), 0), [4.2 + 4.4 + 4.6 + 4.8]);
    let a = l.ask("select * from flights limit 7", 100).unwrap();
    assert_eq!((a.rows, a.more), (7, false));
    // A column of whole numbers with a word in it becomes one of words, and nothing is lost without a word.
    assert_eq!(words(&l.ask("select grade from flights where id = 40000", 10).unwrap(), 0), ["good"]);
    // And it is not compared, since text is compared letter by letter. Another question has nothing to fear.
    let e = l.ask("select count(*) from flights where grade > 5", 10).unwrap_err();
    assert!(e.contains("grade holds something") && e.contains("letter by letter") && e.contains("try_cast(grade as double)"), "{e}");
    assert!(l.ask("select max(grade) from flights", 10).is_err() && l.ask("select id from flights order by grade", 10).is_err());
    // 49,999 of the 50,000 are numbers, 1 to 50,000 without 40,000: 49,994 of them are over 5.
    assert_eq!(numbers(&l.ask("select count(*) from flights where try_cast(grade as double) > 5", 10).unwrap(), 0), [49_994.]);
    assert!(l.ask("select count(*) from flights where amps > 5", 10).unwrap().notes.is_empty());
    let keep: quarter_query::Over = std::sync::Arc::new(|| false);
    assert!(quarter_query::once(&[file.clone()], "select count(*) = 1 from flights where grade > 5", None, &keep).unwrap_err().contains("letter by letter"));
    // A type that SQLite does not know is what its values are.
    assert_eq!(numbers(&l.ask("select max(price), count(*) from flights where price > 100", 10).unwrap(), 0), [12_500.]);
    assert_eq!(words(&l.ask("select made from flights limit 1", 10).unwrap(), 0), ["2026-12-01"]);
    // A whole number that a float cannot hold is not rounded quietly.
    assert_eq!(words(&l.ask("select big from flights where id = 3", 10).unwrap(), 0), ["9007199254740993"]);
    assert!(l.ask("insert into flights values (1)", 1).is_err() || std::fs::read(&file).unwrap() == before);
    assert_eq!(std::fs::read(&file).unwrap(), before, "the file is as it was");
    // Windows removes no file that SQLite has open.
    drop((l, c));
    std::fs::remove_dir_all(d).unwrap();
}

/// 9, 100 and n/a in a column that SQLite was told is a NUMBER: more than 50 is only 100, and the engine gives 9 and n/a. The same
/// with "9.99" in quotes in JSON. PostgreSQL refuses it, and so does this. Whether a text is the same as a number is answered and
/// said, and a check is not passed with it.
#[test]
fn text_that_is_compared_with_a_number_is_refused_or_said() {
    let d = std::env::temp_dir().join(format!("quarter-letters-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let (db, json) = (d.join("p.db"), d.join("shop.jsonl"));
    rusqlite::Connection::open(&db).unwrap().execute_batch("CREATE TABLE p (a NUMBER, n INT); INSERT INTO p VALUES (9, 1), (100, 2), ('n/a', 3);").unwrap();
    std::fs::write(&json, "{\"price\":\"9.99\",\"n\":1}\n{\"price\":\"100.5\",\"n\":2}\n").unwrap();
    let l = Lake::new().unwrap();
    l.open(db.to_str().unwrap()).unwrap();
    l.open(json.to_str().unwrap()).unwrap();
    let notes = |q: &str| l.ask(q, 9).unwrap_or_else(|e| panic!("{q}: {e}")).notes;
    for (q, x) in [
        ("select a from p where a > 50", "a"),
        ("select a from p where case when a < 50 then true else false end", "a"),
        ("select n from shop where price > 50", "price"),
        ("select n from shop where price between 5 and 50", "price"),
        ("select n from shop where 5 >= price", "price"),
        ("select count(*) from p where n in (select n from shop where price < 50)", "price"),
        ("select n from p where n > '5'", "'5'"),
    ] {
        let e = l.ask(q, 9).unwrap_err();
        assert!(e.contains(&format!("{x} is text here")) && e.contains(&format!("try_cast({x} as double)")), "{q}: {e}");
        assert!(l.write(q, &d.join("no.csv")).is_err() && !d.join("no.csv").exists(), "{q}");
    }
    for (q, x) in [("select n from shop where 100.5 = price", "price"), ("select p.n from p join shop on p.n = shop.price", "price"), ("select n from shop where price in (100.5, 7)", "price")] {
        let said = notes(q);
        assert!(said.len() == 1 && said[0].starts_with(&format!("{x} is text here")) && said[0].contains(&format!("try_cast({x} as double)")), "{q}: {said:?}");
    }
    // What is said to write gives the one row, and nothing is said of it, nor of words that are compared with words.
    let a = l.ask("select n from p where try_cast(a as double) > 50", 9).unwrap();
    assert_eq!((numbers(&a, 0), a.notes.len()), (vec![2.], 0));
    assert!(notes("select n from p where a = 'n/a' and n > 1").is_empty());
    let keep: quarter_query::Over = std::sync::Arc::new(|| false);
    assert!(quarter_query::once(&[json], "select count(*) = 0 from shop where price > 50", None, &keep).unwrap_err().contains("letter by letter"));
    std::fs::remove_dir_all(d).unwrap();
}

/// 9.99 and 100.5 stand as text in shop. By letters 100.5 is less than 5 and than 9.99, so neither a number in front of them nor a CASE may
/// hide it. Whether one is the same as 100.5 is answered and said, in a CASE as with "=".
#[test]
fn text_behind_a_number_is_refused_or_said() {
    let d = std::env::temp_dir().join(format!("quarter-behind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let json = d.join("shop.jsonl");
    std::fs::write(&json, "{\"price\":\"9.99\",\"n\":1}\n{\"price\":\"100.5\",\"n\":2}\n").unwrap();
    let l = Lake::new().unwrap();
    l.open(json.to_str().unwrap()).unwrap();
    for q in [
        "select count(*) from (select 5 as x union all select price from shop) where x > 50",
        "select n from shop where case when n = 3 then 0 else price end > 50",
        "select max(price) from shop",
        "select n from shop where price > '50'",
        "select n from shop order by price",
    ] {
        let e = l.ask(q, 9).unwrap_err();
        assert!(e.contains("Not answered") && e.contains("letter by letter") && e.contains("try_cast("), "{q}: {e}");
    }
    let a = l.ask("select n, case price when 100.5 then 1 else 0 end as dear from shop order by n", 9).unwrap();
    assert_eq!((numbers(&a, 0), numbers(&a, 1)), (vec![1., 2.], vec![0., 1.]));
    assert!(a.notes.len() == 1 && a.notes[0].starts_with("price is text here"), "{:?}", a.notes);
    // Cells that a window read: the largest of 12, 100 and 25 is 100, and by letters 25.
    let words = |v: &[&str]| quarter_query::Column { name: "amps".into(), kind: "Utf8".into(), cells: Cells::Words(v.iter().map(ToString::to_string).collect()) };
    l.add_cells(std::path::Path::new("seen.csv"), &[words(&["12", "100", "25"])]).unwrap();
    assert!(l.ask("select max(amps) from seen", 9).unwrap_err().contains("letter by letter"));
    drop(l);
    std::fs::remove_dir_all(d).unwrap();
}

/// p.a was said to hold whole numbers and has a word in it. w.a holds the words x and y, and y is the last of them.
#[test]
fn only_the_table_with_the_word_in_it_is_doubted() {
    let d = std::env::temp_dir().join(format!("quarter-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let db = d.join("two.db");
    rusqlite::Connection::open(&db).unwrap().execute_batch("CREATE TABLE p (a INT); INSERT INTO p VALUES (9), (100), ('good'); CREATE TABLE w (a TEXT); INSERT INTO w VALUES ('x'), ('y');").unwrap();
    let l = Lake::new().unwrap();
    l.open(db.to_str().unwrap()).unwrap();
    let e = l.ask("select max(a) from p", 9).unwrap_err();
    assert!(e.contains("a holds something") && e.contains("try_cast(a as double)"), "{e}");
    let a = l.ask("select max(a) from w", 9).unwrap();
    assert!(words(&a, 0) == ["y"] && a.notes.is_empty(), "{a:?}");
    drop(l);
    std::fs::remove_dir_all(d).unwrap();
}

/// Text of SQLite: the largest are 100.5, 1000 (1,000 beside 999 and 5) and 1k, which is 1000 too. By letters they are 9,5 and 999 and 47.
#[test]
fn numbers_with_a_comma_or_a_prefix_are_found_in_a_database() {
    let d = std::env::temp_dir().join(format!("quarter-commas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let db = d.join("m.db");
    rusqlite::Connection::open(&db).unwrap().execute_batch("CREATE TABLE m (v TEXT, n TEXT, r TEXT); INSERT INTO m VALUES ('9,5', '999', '22'), ('100,5', '1,000', '47'), ('12,0', '5', '1k');").unwrap();
    let l = Lake::new().unwrap();
    l.open(db.to_str().unwrap()).unwrap();
    for (c, write) in [("v", "try_cast(replace(v, ',', '.') as double)"), ("n", "try_cast(replace(n, ',', '') as double)"), ("r", "try_cast(r as double)")] {
        for q in [format!("select max({c}) from m"), format!("select {c} from m order by {c}")] {
            let e = l.ask(&q, 9).unwrap_err();
            assert!(e.contains("Not answered") && e.contains("letter by letter") && e.contains(write), "{q}: {e}");
        }
    }
    assert_eq!(numbers(&l.ask("select max(try_cast(replace(v, ',', '.') as double)) from m", 9).unwrap(), 0), [100.5]);
    assert_eq!(numbers(&l.ask("select max(try_cast(replace(n, ',', '') as double)) from m", 9).unwrap(), 0), [1000.]);
    drop(l);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn an_answer_is_written_whole_or_not_at_all() {
    let d = std::env::temp_dir().join(format!("quarter-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = |n: &str| d.join(n);
    std::fs::write(f("raw.csv"), "motor,amps\nM1,4.5\nM2,-1\n").unwrap();
    let l = Lake::new().unwrap();
    l.open(f("raw.csv").to_str().unwrap()).unwrap();
    // No rows are an answer too, and take the place of the old file.
    for to in ["none.csv", "none.parquet"] {
        std::fs::write(f(to), "old").unwrap();
        assert_eq!(l.write("select motor, amps as \"a, b\" from raw where amps > 99", &f(to)).unwrap().0, 0);
        let n = Lake::new().unwrap();
        let t = n.open(f(to).to_str().unwrap()).unwrap();
        assert_eq!(t[0].columns.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["motor", "a, b"], "{to}");
        assert_eq!(numbers(&n.ask("select count(*) from none", 1).unwrap(), 0), [0.]);
    }
    // The file that is read can be the one that is written.
    assert_eq!(l.write("select * from raw where amps > 0", &f("raw.csv")).unwrap().0, 1);
    assert_eq!(std::fs::read_to_string(f("raw.csv")).unwrap(), "motor,amps\nM1,4.5\n");
    // One that goes wrong leaves the old file, and nothing beside it.
    assert!(l.write("select nothing from raw", &f("raw.csv")).is_err());
    assert_eq!(std::fs::read_to_string(f("raw.csv")).unwrap(), "motor,amps\nM1,4.5\n");
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 3, "nothing half written stays");
    // Two databases with a table of the same name, with a capital letter.
    for n in ["a.db", "b.db"] {
        rusqlite::Connection::open(f(n)).unwrap().execute_batch("CREATE TABLE Flights (id INT); INSERT INTO Flights VALUES (1);").unwrap();
    }
    assert_eq!(l.open(f("a.db").to_str().unwrap()).unwrap()[0].name, "Flights");
    assert_eq!(l.open(f("b.db").to_str().unwrap()).unwrap()[0].name, "Flights_2");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_question_ends_when_it_is_over() {
    let t = std::time::Instant::now();
    let over: quarter_query::Over = std::sync::Arc::new(move || t.elapsed().as_millis() > 400);
    let q = "select count(*) from generate_series(1, 100000) a, generate_series(1, 100000) b, generate_series(1, 100000) c where a.value + b.value * c.value = 3";
    assert!(quarter_query::once(&[], q, None, &over).is_err());
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

#[test]
fn a_postgres_server_answers() {
    let Ok(at) = std::env::var("QUARTER_PG") else { return println!("SKIPPED: QUARTER_PG names no server") };
    let l = Lake::new().unwrap();
    let t = l.open(&at).unwrap();
    assert!(t.iter().any(|t| t.name == "payments") && t.iter().any(|t| t.name == "lab_runs"), "{t:?}");
    let p = t.iter().find(|t| t.name == "payments").unwrap();
    assert_eq!(p.columns.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["Int64", "Decimal128(12, 2)", "Utf8", "Boolean", "Timestamp(Microsecond, Some(\"+00:00\"))", "Date32", "Utf8"]);
    let a = l.ask("select count(*), sum(amount) from payments", 10).unwrap();
    assert_eq!((numbers(&a, 0), numbers(&a, 1)), (vec![100_000.], vec![500.01 * 100_000.]));
    let a = l.ask("select id, at, day, note, paid from payments where who = 'ann' and id < 10 order by id", 10).unwrap();
    assert_eq!(numbers(&a, 0), [2., 4., 6., 8.]);
    assert_eq!((words(&a, 1)[0].as_str(), words(&a, 2)[0].as_str()), ("2026-12-01T00:02:00Z", "2026-12-03"));
    assert_eq!((words(&a, 3)[0].as_str(), numbers(&a, 4)[0]), ("{\"n\": 2}", 1.));
    assert!(l.ask("delete from payments", 1).is_err());
    assert_eq!(numbers(&l.ask("select count(*) from payments", 1).unwrap(), 0), [100_000.]);
    let wrong = db::without_password(&at).replace("5433", "5999");
    assert!(Lake::new().unwrap().open(&wrong).unwrap_err().contains("refused"));
}

/// All rows or none, exact values, and nothing that a table of others would lose. It makes a schema of its own and takes it away again.
#[test]
fn rows_go_into_a_table_of_a_postgres_server() {
    use quarter_query::Value::{Empty, Number, Text, Yes};
    use quarter_query::put::{How, postgres};
    let Ok(at) = std::env::var("QUARTER_PG") else { return println!("SKIPPED: QUARTER_PG names no server") };
    let on = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let db::Place::Postgres(c) = db::server(&at, db::Named::ByPerson).unwrap() else { panic!("{at} is no server") };
    // The servers of these tests are on this computer or in it, without a certificate.
    let own = on.block_on(async {
        let (own, line) = c.connect(tokio_postgres::NoTls).await.unwrap();
        tokio::spawn(async move { _ = line.await });
        own
    });
    let schema = format!("quarter_put_{}", std::process::id());
    let run = |sql: &str| on.block_on(own.batch_execute(&sql.replace("LAB", &schema))).unwrap();
    let one = |sql: &str| on.block_on(own.query_one(&sql.replace("LAB", &schema), &[])).unwrap().get::<_, String>(0);
    run("DROP SCHEMA IF EXISTS LAB CASCADE; CREATE SCHEMA LAB");
    let kinds = |k: &[(&str, &str)]| k.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    let cols = kinds(&[("Motor \"A\"", "Utf8View"), ("n", "Int64"), ("amps", "Float64"), ("cost", "Decimal128(12, 2)"), ("ok", "Boolean"), ("day", "Date32"), ("at", "Timestamp(Microsecond, None)")]);
    let text = |t: &str| Text(t.to_string());
    let rows = vec![
        vec![text("it's; \u{e9}"), Number(3.), Number(0.1), Number(12.5), Yes(true), text("2026-12-01"), text("2026-12-01T10:20:30.25")],
        vec![Empty, text("9007199254740993"), Empty, text("1234567890.12"), Empty, Empty, Empty],
    ];
    let table = format!("{schema}.runs");
    let put = |table: &str, cols: &[(String, String)], rows: &[Vec<quarter_query::Value>], how| postgres(&at, table, cols, rows, how);
    assert_eq!(put(&table, &cols, &rows, How::New), Ok((0, 2)));
    assert_eq!(one("SELECT string_agg(r::text, '|' ORDER BY n) FROM LAB.runs r"), "(\"it's; \u{e9}\",3,0.1,12.50,t,2026-12-01,\"2026-12-01 10:20:30.25\")|(,9007199254740993,,1234567890.12,,,)");
    assert_eq!(one("SELECT string_agg(format_type(atttypid, atttypmod), ',' ORDER BY attnum) FROM pg_attribute WHERE attrelid = 'LAB.runs'::regclass AND attnum > 0"), "text,bigint,double precision,numeric(12,2),boolean,date,timestamp without time zone");
    assert!(put(&table, &cols, &rows, How::New).unwrap_err().why.contains("is there already, with 2 rows"));
    // More rows than go over the line at a time, behind those that are there.
    let many: Vec<Vec<quarter_query::Value>> = (0..12_001).map(|i| vec![Empty, Number(f64::from(i)), Empty, Empty, Empty, Empty, Empty]).collect();
    assert_eq!(put(&table, &cols, &many, How::Append), Ok((2, 12_003)));
    assert_eq!(put(&table, &cols, &rows, How::Replace), Ok((12_003, 2)));

    // Tables that others made: a value that the column would round, cut or not take leaves all as it was.
    run("CREATE TABLE LAB.theirs (id INT PRIMARY KEY, cost NUMERIC(6,2), name VARCHAR(4)); INSERT INTO LAB.theirs VALUES (1, 1.25, 'a'); CREATE VIEW LAB.seen AS SELECT * FROM LAB.theirs");
    let theirs = format!("{schema}.theirs");
    let three = kinds(&[("name", "Utf8"), ("id", "Int64"), ("cost", "Float64")]);
    let good = vec![text("b"), Number(2.), Number(2.5)];
    assert_eq!(put(&theirs, &three, &[good.clone()], How::Append), Ok((1, 2)));
    for (bad, why) in [(vec![text("c"), Number(3.), Number(2.555)], "would be changed"), (vec![text("longer"), Number(3.), Number(1.)], "would be changed"), (vec![text("c"), Number(2.), Number(1.)], "duplicate key"), (vec![text("c"), Number(3e9), Number(1.)], "out of range")] {
        let e = put(&theirs, &three, &[vec![text("ok"), Number(9.), Number(1.)], bad], How::Append).unwrap_err();
        assert!(e.why.contains(why) && !e.unsure, "{why}: {e:?}");
    }
    assert!(put(&theirs, &kinds(&[("name", "Utf8"), ("id", "Utf8"), ("cost", "Float64")]), &[], How::Append).unwrap_err().why.contains("the column id is integer"));
    assert!(put(&theirs, &kinds(&[("id", "Int64")]), &[], How::Append).unwrap_err().why.contains("has the columns id, cost, name"));
    assert!(put(&theirs, &three, &[good.clone()], How::Replace).unwrap_err().why.contains("would lose"), "its key would be gone");
    assert!(put(&format!("{schema}.seen"), &three, &[good], How::Append).unwrap_err().why.contains("is no table"));
    assert!(put(&format!("{schema}.none"), &three, &[], How::Append).unwrap_err().why.contains("to add to"));
    assert_eq!(one("SELECT string_agg(id || ':' || cost || ':' || name, ' ' ORDER BY id) FROM LAB.theirs"), "1:1.25:a 2:2.50:b");
    run("DROP SCHEMA LAB CASCADE");
}
