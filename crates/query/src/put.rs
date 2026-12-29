//! Rows written into a table of a SQLite file or of a Postgres server. All of them or none: one transaction, counted again before it
//! counts. The reader in `db` never writes, and nothing here is called by a question or a pipeline.

use std::path::Path;

use rusqlite::types::Value as Cell;

use crate::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The table must not be there yet.
    New,
    /// The rows go behind those that are there. The columns have to be the same.
    Append,
    /// The table is taken away and made again.
    Replace,
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The type of a column in SQLite, for a type of the engine.
fn declared(kind: &str) -> &'static str {
    if kind.starts_with("Int") || kind.starts_with("UInt") || kind == "Boolean" {
        "INTEGER"
    } else if kind.starts_with("Float") {
        "REAL"
    } else {
        // Exact decimals too: SQLite has none, and would round them.
        "TEXT"
    }
}

fn cell(v: &Value, kind: &str) -> Result<Cell, String> {
    Ok(match v {
        Value::Empty => Cell::Null,
        Value::Yes(b) => Cell::Integer(i64::from(*b)),
        Value::Number(x) if kind == "INTEGER" && x.fract() == 0. && x.abs() < 9e15 => Cell::Integer(*x as i64),
        Value::Number(x) if kind == "TEXT" => Cell::Text(x.to_string()),
        Value::Number(x) => Cell::Real(*x),
        // A whole number of more digits than a decimal number keeps comes as its text.
        Value::Text(t) if kind == "INTEGER" => Cell::Integer(t.parse().map_err(|_| format!("{t} does not fit into a whole number of SQLite"))?),
        // Infinite and no number have no place in SQLite: it would keep them as something else.
        Value::Text(t) if kind == "REAL" => return Err(format!("{t} is no number that SQLite keeps")),
        Value::Text(t) => Cell::Text(t.clone()),
        Value::Day(_) | Value::Moment(_) => return Err("a date that was not written as text".into()),
    })
}

/// Writes rows into a table of a SQLite file, which is made when it is not there. `columns` are the names with the types that the engine
/// gave them. Says how many rows the table had before, and how many it has now.
pub fn sqlite(file: &Path, table: &str, columns: &[(String, String)], rows: &[Vec<Value>], how: How) -> Result<(u64, u64), String> {
    let fresh = file.symlink_metadata().is_err();
    let done = written(file, table, columns, rows, how);
    // SQLite makes the file when it is opened. One that got no rows is no database that anybody asked for.
    if fresh && done.is_err() {
        let _ = std::fs::remove_file(file);
    }
    done
}

/// Why a table is not made again: these would go with the old one, and a person would only notice later.
fn would_lose(table: &str) -> String {
    format!("the table {table} has keys, indexes, triggers or rights of its own, which --replace would lose. Empty it in the database and use --append")
}

/// Whether a table of SQLite has more than columns with a type: an index, a trigger, a key, a default, a rule for its cells, or
/// another table that refers to it.
fn has_its_own(db: &rusqlite::Connection, table: &str) -> rusqlite::Result<bool> {
    let some = |q: &str| db.query_row(&format!("SELECT EXISTS ({q})"), [table], |r| r.get::<_, bool>(0));
    let made: Option<String> = db.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1 COLLATE NOCASE", [table], |r| r.get(0))?;
    // A UNIQUE column has an index that SQLite made for it.
    Ok(some("SELECT 1 FROM sqlite_master WHERE type IN ('index', 'trigger') AND tbl_name = ?1 COLLATE NOCASE")?
        || some("SELECT 1 FROM pragma_table_xinfo(?1) WHERE pk > 0 OR \"notnull\" > 0 OR dflt_value IS NOT NULL OR hidden > 0")?
        || some("SELECT 1 FROM sqlite_master m JOIN pragma_foreign_key_list(m.name) f WHERE m.type = 'table' AND (m.name = ?1 COLLATE NOCASE OR f.\"table\" = ?1 COLLATE NOCASE)")?
        || made.is_some_and(|m| has_rules(&m)))
}

/// Whether the words that made a table hold a rule that no list of SQLite gives: CHECK, COLLATE, STRICT. A name in quotes is none.
fn has_rules(made: &str) -> bool {
    let (mut words, mut word, mut last) = (vec![], String::new(), 0);
    let mut all = made.chars().peekable();
    while let Some(c) = all.next() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c.to_ascii_lowercase());
            continue;
        }
        if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        match c {
            '"' | '\'' | '`' => _ = all.by_ref().find(|n| *n == c),
            '[' => _ = all.by_ref().find(|n| *n == ']'),
            '-' if all.peek() == Some(&'-') => _ = all.by_ref().find(|n| *n == '\n'),
            '/' if all.peek() == Some(&'*') => {
                all.next();
                while let Some(n) = all.next() {
                    if n == '*' && all.peek() == Some(&'/') {
                        all.next();
                        break;
                    }
                }
            }
            ')' => last = words.len(),
            _ => {}
        }
    }
    words.push(word);
    // STRICT stands behind the columns. Among them it would be a name.
    words.iter().any(|w| matches!(w.as_str(), "check" | "collate" | "constraint")) || words[last..].iter().any(|w| w == "strict") || words.get(1).is_some_and(|w| w == "virtual")
}

fn written(file: &Path, table: &str, columns: &[(String, String)], rows: &[Vec<Value>], how: How) -> Result<(u64, u64), String> {
    if table.trim().is_empty() || table.to_ascii_lowercase().starts_with("sqlite_") {
        return Err(format!("\"{table}\" is no name for a table"));
    }
    if columns.is_empty() {
        return Err("the answer has no columns".into());
    }
    if file.symlink_metadata().is_ok() && !crate::db::is_sqlite(file) && file.metadata().map_or(true, |m| m.len() > 0) {
        return Err("the file is there and is no SQLite database, so it was not touched".into());
    }
    let said = |e: rusqlite::Error| e.to_string();
    let mut db = rusqlite::Connection::open(file).map_err(said)?;
    db.busy_timeout(std::time::Duration::from_secs(5)).map_err(said)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(said)?;
    let kind: Option<String> = {
        let mut s = tx.prepare("SELECT type FROM sqlite_master WHERE name = ?1 COLLATE NOCASE AND type IN ('table', 'view')").map_err(said)?;
        let mut found = s.query([table]).map_err(said)?;
        match found.next().map_err(said)? { Some(r) => Some(r.get(0).map_err(said)?), None => None }
    };
    if kind.as_deref() == Some("view") {
        return Err(format!("{table} is a view, and rows are written into tables only"));
    }
    let count = |tx: &rusqlite::Transaction| tx.query_row(&format!("SELECT count(*) FROM {}", quote(table)), [], |r| r.get::<_, i64>(0)).map(|n| n as u64).map_err(said);
    let before = if kind.is_some() { count(&tx)? } else { 0 };
    let kinds: Vec<String> = columns.iter().map(|c| declared(&c.1).to_string()).collect();
    match (kind.is_some(), how) {
        (true, How::New) => return Err(format!("the table {table} is there already, with {before} rows. Add to it with --append, or make it again with --replace")),
        (false, How::Append) => return Err(format!("there is no table {table} to add to")),
        (true, How::Append) => {
            let there: Vec<(String, String)> = {
                let mut s = tx.prepare(&format!("PRAGMA table_info({})", quote(table))).map_err(said)?;
                s.query_map([], |r| Ok((r.get(1)?, r.get(2)?))).and_then(Iterator::collect).map_err(said)?
            };
            let list = |v: &[(String, String)]| v.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(", ");
            if there.len() != columns.len() || columns.iter().any(|c| !there.iter().any(|t| t.0.eq_ignore_ascii_case(&c.0))) {
                return Err(format!("the table {table} has the columns {}, and the answer has {}", list(&there), list(columns)));
            }
            for (c, mine) in columns.iter().zip(&kinds) {
                let theirs = there.iter().find(|t| t.0.eq_ignore_ascii_case(&c.0)).map_or("", |t| t.1.as_str()).to_ascii_uppercase();
                let number = |t: &str| ["INT", "REAL", "FLOA", "DOUB", "NUM", "DEC", "BOOL"].iter().any(|k| t.contains(k));
                if number(&theirs) != number(mine) {
                    return Err(format!("the column {} is {} in the table and {} in the answer", c.0, if theirs.is_empty() { "of no type" } else { &theirs }, mine));
                }
                if theirs.contains("INT") && mine == "REAL" {
                    return Err(format!("the column {} holds whole numbers in the table, and the answer has decimal numbers. Round them in the question if that is right", c.0));
                }
            }
        }
        (there, _) => {
            if there {
                if has_its_own(&tx, table).map_err(said)? {
                    return Err(would_lose(table));
                }
                tx.execute(&format!("DROP TABLE {}", quote(table)), []).map_err(said)?;
            }
            let cols = columns.iter().zip(&kinds).map(|(c, k)| format!("{} {k}", quote(&c.0))).collect::<Vec<_>>().join(", ");
            tx.execute(&format!("CREATE TABLE {} ({cols})", quote(table)), []).map_err(said)?;
        }
    }
    {
        let names = columns.iter().map(|c| quote(&c.0)).collect::<Vec<_>>().join(", ");
        let marks = vec!["?"; columns.len()].join(", ");
        let mut s = tx.prepare(&format!("INSERT INTO {} ({names}) VALUES ({marks})", quote(table))).map_err(said)?;
        for (i, r) in rows.iter().enumerate() {
            let cells = r.iter().zip(&kinds).zip(columns).map(|((v, k), c)| cell(v, k).map_err(|e| format!("row {} of {}: {e}", i + 1, c.0))).collect::<Result<Vec<Cell>, String>>()?;
            s.execute(rusqlite::params_from_iter(cells)).map_err(|e| format!("row {}: {e}", i + 1))?;
        }
    }
    let after = count(&tx)?;
    let start = if how == How::Append { before } else { 0 };
    // A trigger of the database can add or drop rows. Then nothing is kept, because nobody knows what was.
    if after != start + rows.len() as u64 {
        return Err(format!("the table has {after} rows after {} were written to {start}, so nothing was kept", rows.len()));
    }
    tx.commit().map_err(said)?;
    Ok((before, after))
}

// ---------- Postgres

/// Why nothing was written, or, when `unsure`, why nobody can say whether it was: the line broke while the server was told to keep it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub why: String,
    pub unsure: bool,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { why, unsure: false }
    }
}

/// Rows that go over the line at a time.
const PART: usize = 5000;

/// The type of a column in Postgres, for a type of the engine.
fn typed(kind: &str) -> String {
    if kind.starts_with("Int") || kind.starts_with("UInt") {
        "bigint".into()
    } else if kind.starts_with("Float") {
        "double precision".into()
    } else if kind == "Boolean" {
        "boolean".into()
    } else if kind.starts_with("Date") {
        "date".into()
    } else if kind.starts_with("Timestamp") {
        if kind.contains("Some(") { "timestamp with time zone".into() } else { "timestamp without time zone".into() }
    } else if let Some(d) = kind.strip_prefix("Decimal128(").and_then(|d| d.strip_suffix(')')) {
        // "Decimal128(12, 2)": exact here and there.
        format!("numeric({})", d.replace(' ', ""))
    } else {
        "text".into()
    }
}

/// What two types have in common, so that a column of one takes values of the other: whole numbers go into any number.
fn family(t: &str) -> &'static str {
    let t = t.to_ascii_lowercase();
    let is = |x: &[&str]| x.iter().any(|x| t.starts_with(x));
    if is(&["smallint", "integer", "bigint"]) {
        "whole numbers"
    } else if is(&["numeric", "real", "double"]) {
        "numbers"
    } else if is(&["boolean"]) {
        "yes or no"
    } else if is(&["date"]) {
        "days"
    } else if t.starts_with("timestamp") {
        if t.contains("with time zone") { "moments with a time zone" } else { "moments without a time zone" }
    } else if is(&["text", "character"]) {
        "words"
    } else {
        "of a type of its own"
    }
}

/// A cell as the text that Postgres reads.
fn said(v: &Value, kind: &str) -> Result<Option<String>, String> {
    Ok(match v {
        Value::Empty => None,
        Value::Yes(b) => Some(b.to_string()),
        Value::Number(x) if kind == "bigint" && (x.fract() != 0. || x.abs() >= 9e15) => return Err(format!("{x} is no whole number that is known exactly")),
        Value::Number(x) => Some(x.to_string()),
        Value::Text(t) if t.contains('\0') => return Err("the text has a zero byte, which Postgres does not keep".into()),
        // Postgres keeps microseconds, and would round what is finer.
        Value::Text(t) if kind.starts_with("timestamp") && t.split_once('.').is_some_and(|(_, f)| f.chars().take_while(char::is_ascii_digit).skip(6).any(|c| c != '0')) => return Err(format!("{t} is finer than the microseconds that Postgres keeps")),
        Value::Text(t) => Some(t.clone()),
        Value::Day(_) | Value::Moment(_) => return Err("a date that was not written as text".into()),
    })
}

/// Writes rows into a table of a Postgres server that a person named. `table` is a name, or schema.name. Dates come as ISO 8601. Says how
/// many rows the table had before, and how many it has now.
pub fn postgres(address: &str, table: &str, columns: &[(String, String)], rows: &[Vec<Value>], how: How) -> Result<(u64, u64), Failed> {
    let crate::db::Place::Postgres(c) = crate::db::server(address, crate::db::Named::ByPerson)? else { return Err("that is no server".to_string().into()) };
    if columns.is_empty() {
        return Err("the answer has no columns".to_string().into());
    }
    let on = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    on.block_on(send(&c, table, columns, rows, how))
}

async fn send(c: &tokio_postgres::Config, table: &str, columns: &[(String, String)], rows: &[Vec<Value>], how: How) -> Result<(u64, u64), Failed> {
    let bad = |e: tokio_postgres::Error| crate::db::words(&e);
    let (schema, name) = match table.split_once('.') {
        Some((s, n)) => (Some(s.trim()), n.trim()),
        None => (None, table.trim()),
    };
    if name.is_empty() || name.contains('.') || schema.is_some_and(str::is_empty) {
        return Err(format!("\"{table}\" is no name for a table. It is NAME, or SCHEMA.NAME").into());
    }
    let mut db = crate::db::session(c).await?;
    // Whatever goes wrong from here on, the transaction is dropped and the server forgets it.
    let tx = db.transaction().await.map_err(bad)?;
    // Another person's work on the table is not waited for without an end.
    tx.batch_execute("SET LOCAL lock_timeout = '10s'").await.map_err(bad)?;
    let schema = match schema {
        Some(s) => s.to_string(),
        None => tx.query_one("SELECT current_schema()::text", &[]).await.map_err(bad)?.get::<_, Option<String>>(0).ok_or_else(|| "the server has no schema for new tables; write SCHEMA.NAME".to_string())?,
    };
    let at = format!("{}.{}", quote(&schema), quote(name));
    let find = "SELECT c.relkind::text, c.relhasindex OR c.relhastriggers OR c.relhasrules OR c.relacl IS NOT NULL OR EXISTS (SELECT 1 FROM pg_constraint k WHERE k.conrelid = c.oid) \
        FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1::text AND c.relname = $2::text";
    let found = tx.query_opt(find, &[&schema, &name]).await.map_err(bad)?;
    let kinds: Vec<String> = columns.iter().map(|c| typed(&c.1)).collect();
    let mut before = 0;
    // The whole type of each column of the table, with its digits or its length.
    let mut theirs: Vec<String> = kinds.clone();
    if let Some(f) = &found {
        if !["r", "p"].contains(&f.get::<_, &str>(0)) {
            return Err(format!("{table} is there and is no table, and rows are written into tables only").into());
        }
        // Nobody else adds rows until this is over, so the count at the end says what was done here.
        tx.batch_execute(&format!("LOCK TABLE {at} IN SHARE ROW EXCLUSIVE MODE")).await.map_err(bad)?;
        before = tx.query_one(&format!("SELECT count(*) FROM {at}"), &[]).await.map_err(bad)?.get::<_, i64>(0) as u64;
    }
    match (&found, how) {
        (Some(_), How::New) => return Err(format!("the table {table} is there already, with {before} rows. Add to it with --append, or make it again with --replace").into()),
        (None, How::Append) => return Err(format!("there is no table {table} to add to").into()),
        (Some(_), How::Append) => {
            let list = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod) FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
                WHERE n.nspname = $1::text AND c.relname = $2::text AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum";
            let there: Vec<(String, String)> = tx.query(list, &[&schema, &name]).await.map_err(bad)?.iter().map(|r| (r.get(0), r.get(1))).collect();
            let names = |v: &[(String, String)]| v.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(", ");
            if there.len() != columns.len() || columns.iter().any(|c| !there.iter().any(|t| t.0 == c.0)) {
                return Err(format!("the table {table} has the columns {}, and the answer has {}", names(&there), names(columns)).into());
            }
            theirs = columns.iter().filter_map(|c| there.iter().find(|t| t.0 == c.0).map(|t| t.1.clone())).collect();
            for ((c, mine), their) in columns.iter().zip(&kinds).zip(&theirs) {
                let (a, b) = (family(their), family(mine));
                if a != b && (a, b) != ("numbers", "whole numbers") {
                    return Err(format!("the column {} is {their} in the table and {mine} in the answer. Turn it into the same in the question if that is right", c.0).into());
                }
            }
        }
        (there, _) => {
            if let Some(f) = there {
                if f.get::<_, bool>(1) {
                    return Err(would_lose(table).into());
                }
                tx.batch_execute(&format!("DROP TABLE {at}")).await.map_err(bad)?;
            }
            let cols = columns.iter().zip(&kinds).map(|(c, k)| format!("{} {k}", quote(&c.0))).collect::<Vec<_>>().join(", ");
            tx.batch_execute(&format!("CREATE TABLE {at} ({cols})")).await.map_err(bad)?;
        }
    }
    let names = columns.iter().map(|c| quote(&c.0)).collect::<Vec<_>>().join(", ");
    let marks = (1..=columns.len()).map(|i| format!("${i}::text[]")).collect::<Vec<_>>().join(", ");
    let short = (1..=columns.len()).map(|i| format!("c{i}")).collect::<Vec<_>>().join(", ");
    let casts = kinds.iter().enumerate().map(|(i, k)| format!("c{}::{k}", i + 1)).collect::<Vec<_>>().join(", ");
    let insert = tx.prepare(&format!("INSERT INTO {at} ({names}) SELECT {casts} FROM unnest({marks}) AS u({short})")).await.map_err(bad)?;
    for (n, part) in rows.chunks(PART).enumerate() {
        let mut lists: Vec<Vec<Option<String>>> = vec![Vec::with_capacity(part.len()); columns.len()];
        for (i, r) in part.iter().enumerate() {
            for (k, v) in r.iter().enumerate() {
                lists[k].push(said(v, &kinds[k]).map_err(|e| format!("row {} of {}: {e}", n * PART + i + 1, columns[k].0))?);
            }
        }
        // Postgres rounds a number, and a moment, to the digits of its column without a word. What would not come back as it was is refused.
        for ((list, mine), (their, c)) in lists.iter().zip(&kinds).zip(theirs.iter().zip(columns)) {
            if mine != their {
                let q = format!("SELECT count(*), min(x) FROM unnest($1::text[]) AS u(x) WHERE (x::{mine}::{their})::text::{mine} IS DISTINCT FROM x::{mine}");
                let r = tx.query_one(&q, &[list]).await.map_err(|e| format!("the column {}: {}", c.0, bad(e)))?;
                let lost: i64 = r.get(0);
                if lost > 0 {
                    return Err(format!("the column {} is {their}, and {lost} values would be changed by it, such as {}. Round them in the question if that is right", c.0, r.get::<_, Option<String>>(1).unwrap_or_default()).into());
                }
            }
        }
        let with: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = lists.iter().map(|l| l as &(dyn tokio_postgres::types::ToSql + Sync)).collect();
        tx.execute(&insert, &with).await.map_err(|e| format!("rows {} to {}: {}", n * PART + 1, n * PART + part.len(), bad(e)))?;
    }
    let after = tx.query_one(&format!("SELECT count(*) FROM {at}"), &[]).await.map_err(bad)?.get::<_, i64>(0) as u64;
    let start = if how == How::Append { before } else { 0 };
    // A trigger or a rule of the database can add or drop rows. Then nothing is kept, because nobody knows what was.
    if after != start + rows.len() as u64 {
        return Err(format!("the table has {after} rows after {} were written to {start}, so nothing was kept", rows.len()).into());
    }
    // A refusal of the server is a no. A line that breaks here leaves it open.
    tx.commit().await.map_err(|e| Failed { unsure: e.as_db_error().is_none(), why: bad(e) })?;
    Ok((before, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with something of its own is refused, as on a server, and stays as it was. A plain one is made again, whoever made it.
    #[test]
    fn a_table_with_an_index_a_trigger_or_a_rule_is_not_made_again() {
        let dir = std::env::temp_dir().join(format!("quarter-put-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let columns = vec![("id".to_string(), "Int64".to_string()), ("amps".to_string(), "Float64".to_string())];
        let rows = vec![vec![Value::Number(7.), Value::Number(0.5)]];
        let make = |name: &str, sql: &str| {
            let file = dir.join(format!("{name}.sqlite"));
            rusqlite::Connection::open(&file).unwrap().execute_batch(&format!("{sql}; INSERT INTO runs (id, amps) VALUES (1, 1.5), (2, 2.5)")).unwrap();
            file
        };
        let all = |file: &Path| {
            let db = rusqlite::Connection::open(file).unwrap();
            let mut s = db.prepare("SELECT type || ' ' || name || ' ' || coalesce(sql, '') FROM sqlite_master ORDER BY name").unwrap();
            let made: Vec<String> = s.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            (made, db.query_row("SELECT count(*) FROM runs", [], |r| r.get::<_, i64>(0)).unwrap())
        };
        for (name, sql) in [
            ("index", "CREATE TABLE runs (id INTEGER, amps REAL); CREATE INDEX by_id ON runs (id)"),
            ("trigger", "CREATE TABLE runs (id INTEGER, amps REAL); CREATE TABLE seen (id INTEGER); CREATE TRIGGER keep AFTER DELETE ON runs BEGIN INSERT INTO seen VALUES (old.id); END"),
            ("key", "CREATE TABLE runs (id INTEGER PRIMARY KEY, amps REAL)"),
            ("unique", "CREATE TABLE runs (id INTEGER UNIQUE, amps REAL)"),
            ("notnull", "CREATE TABLE runs (id INTEGER NOT NULL, amps REAL)"),
            ("default", "CREATE TABLE runs (id INTEGER, amps REAL DEFAULT 0)"),
            ("check", "CREATE TABLE runs (id INTEGER, amps REAL CHECK (amps < 40))"),
            ("refers", "CREATE TABLE lots (id INTEGER PRIMARY KEY); INSERT INTO lots VALUES (1), (2); CREATE TABLE runs (id INTEGER REFERENCES lots (id), amps REAL)"),
            ("strict", "CREATE TABLE runs (id INTEGER, amps REAL) STRICT"),
        ] {
            let file = make(name, sql);
            let was = all(&file);
            // The name in other letters is the same table to SQLite.
            for table in ["runs", "RUNS"] {
                let why = sqlite(&file, table, &columns, &rows, How::Replace).unwrap_err();
                assert_eq!(why, would_lose(table), "{name}");
            }
            assert_eq!(all(&file), was, "{name}");
        }
        for (name, sql) in [
            ("plain", "CREATE TABLE runs (id INTEGER, amps REAL)"),
            ("quoted", "CREATE TABLE \"runs\" (\n\"id\" INTEGER,\n  \"amps\" REAL, \"check\" TEXT, strict TEXT -- the collate of the check\n)"),
            ("beside", "CREATE TABLE runs (id INTEGER, amps REAL); CREATE TABLE lots (id INTEGER PRIMARY KEY); CREATE INDEX by_lot ON lots (id)"),
        ] {
            let file = make(name, sql);
            assert_eq!(sqlite(&file, "runs", &columns, &rows, How::Replace), Ok((2, 1)), "{name}");
            // And once more over the table that was made here.
            assert_eq!(sqlite(&file, "runs", &columns, &rows, How::Replace), Ok((1, 1)), "{name}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_kind_of_the_engine_has_its_type_on_a_server() {
        for (kind, want) in [("Int64", "bigint"), ("Float64", "double precision"), ("Boolean", "boolean"), ("Date32", "date"), ("Timestamp(Microsecond, None)", "timestamp without time zone"), ("Timestamp(Microsecond, Some(\"+00:00\"))", "timestamp with time zone"), ("Decimal128(12, 2)", "numeric(12,2)"), ("Utf8View", "text")] {
            assert_eq!(typed(kind), want);
        }
        assert_eq!((family("character varying(8)"), family("numeric(12,2)"), family("integer"), family("uuid")), ("words", "numbers", "whole numbers", "of a type of its own"));
        assert_eq!((said(&Value::Number(0.1), "double precision"), said(&Value::Number(7.), "bigint"), said(&Value::Empty, "text")), (Ok(Some("0.1".into())), Ok(Some("7".into())), Ok(None)));
        assert!(said(&Value::Number(0.5), "bigint").is_err() && said(&Value::Text("a\0b".into()), "text").is_err());
        let at = |t: &str| said(&Value::Text(t.into()), "timestamp without time zone").is_ok();
        assert!(at("2026-12-01T00:00:00.123456") && at("2026-12-01T00:00:00.123456000") && !at("2026-12-01T00:00:00.123456789"));
    }
}
