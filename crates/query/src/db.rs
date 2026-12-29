//! Tables of a database: a SQLite file, or a Postgres server. Nothing is copied first. A question reads the columns it
//! names, and only the rows that its simple conditions let through; the rest is worked out here. A question never
//! writes: SQLite files are opened read only, and a Postgres session is made read only before its first question. Only `put` opens one
//! that writes.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use datafusion::arrow::array::{ArrayRef, Date32Builder, BooleanBuilder, Decimal128Builder, Float64Builder, Int64Builder, RecordBatch, RecordBatchOptions, StringBuilder, TimestampMicrosecondBuilder};
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use datafusion::catalog::{Session, TableProvider};
use datafusion::common::ScalarValue;
use datafusion::datasource::TableType;
use datafusion::error::{DataFusionError, Result as Out};
use datafusion::execution::{SendableRecordBatchStream, TaskContext};
use datafusion::logical_expr::{Expr, Operator, TableProviderFilterPushDown};
use datafusion::physical_plan::ExecutionPlan;
use datafusion::physical_plan::stream::RecordBatchReceiverStream;
use datafusion::physical_plan::streaming::{PartitionStream, StreamingTableExec};

/// Said when a cell does not fit what its column says it is. The column is taken for what it is then, and the question
/// is asked once more.
pub const AGAIN: &str = "a column holds something else than it says";

/// Columns that turned out to hold something else than numbers, each with the name that its table has in a question.
pub type Odd = Arc<Mutex<std::collections::BTreeSet<(String, String)>>>;

/// Rows that are read at a time.
const PART: usize = 8192;

#[derive(Clone)]
pub enum Place {
    Sqlite(PathBuf),
    Postgres(Box<tokio_postgres::Config>),
}

impl std::fmt::Debug for Place {
    // Without the configuration of Postgres, which can hold a password.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self { Place::Sqlite(_) => "SQLite", Place::Postgres(_) => "Postgres" })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Col {
    name: String,
    kind: DataType,
    /// Postgres' own word for the type.
    said: String,
    /// Words in it compare as words in the database too, so that "= 'x'" may be asked there.
    words: bool,
}

/// A table in a database, as the engine sees it.
#[derive(Debug)]
pub struct Remote {
    place: Place,
    /// As it is written in the database's own SQL.
    table: String,
    /// As it is written in a question here, see [`Remote::called`].
    name: String,
    cols: Arc<Mutex<Vec<Col>>>,
    odd: Odd,
}

impl Remote {
    /// The table under the name that a question has for it.
    pub(crate) fn called(mut self, name: &str) -> Remote {
        self.name = name.into();
        self
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn outside(e: impl std::fmt::Display) -> DataFusionError {
    DataFusionError::External(e.to_string().into())
}

// ---------- what may be asked over there

/// The condition in the database's words, when it means the same there. Whatever is left out is checked here.
fn there(e: &Expr, cols: &[Col]) -> Option<String> {
    let col = |e: &Expr| match e { Expr::Column(c) => cols.iter().find(|x| x.name == c.name), _ => None };
    let number = |e: &Expr| match e {
        Expr::Literal(v, _) => match v {
            ScalarValue::Int64(Some(n)) => Some(n.to_string()),
            ScalarValue::Int32(Some(n)) => Some(n.to_string()),
            ScalarValue::Float64(Some(n)) if n.is_finite() => Some(format!("{n:?}")),
            _ => None,
        },
        _ => None,
    };
    match e {
        Expr::BinaryExpr(b) if matches!(b.op, Operator::And | Operator::Or) => {
            let (l, r) = (there(&b.left, cols)?, there(&b.right, cols)?);
            Some(format!("({l} {} {r})", if b.op == Operator::And { "AND" } else { "OR" }))
        }
        Expr::BinaryExpr(b) => {
            let (c, v, turned) = match (col(&b.left), col(&b.right)) {
                (Some(c), None) => (c, &*b.right, false),
                (None, Some(c)) => (c, &*b.left, true),
                _ => return None,
            };
            let op = match (b.op, turned) {
                (Operator::Eq, _) => "=",
                (Operator::Lt, false) | (Operator::Gt, true) => "<",
                (Operator::LtEq, false) | (Operator::GtEq, true) => "<=",
                (Operator::Gt, false) | (Operator::Lt, true) => ">",
                (Operator::GtEq, false) | (Operator::LtEq, true) => ">=",
                _ => return None,
            };
            if matches!(c.kind, DataType::Int64 | DataType::Float64) {
                return Some(format!("{} {op} {}", quote(&c.name), number(v)?));
            }
            // The order of words differs from place to place; whether they are the same does not.
            match v {
                Expr::Literal(ScalarValue::Utf8(Some(s)) | ScalarValue::Utf8View(Some(s)), _) if c.words && op == "=" && !s.contains('\0') => Some(format!("{} = '{}'", quote(&c.name), s.replace('\'', "''"))),
                _ => None,
            }
        }
        Expr::IsNull(x) => col(x).map(|c| format!("{} IS NULL", quote(&c.name))),
        Expr::IsNotNull(x) => col(x).map(|c| format!("{} IS NOT NULL", quote(&c.name))),
        _ => None,
    }
}

#[async_trait::async_trait]
impl TableProvider for Remote {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn schema(&self) -> SchemaRef {
        let c = self.cols.lock().unwrap_or_else(|e| e.into_inner());
        Arc::new(Schema::new(c.iter().map(|c| Field::new(&c.name, c.kind.clone(), true)).collect::<Vec<_>>()))
    }

    fn table_type(&self) -> TableType {
        TableType::Base
    }

    fn supports_filters_pushdown(&self, f: &[&Expr]) -> Out<Vec<TableProviderFilterPushDown>> {
        let c = self.cols.lock().unwrap_or_else(|e| e.into_inner());
        Ok(f.iter().map(|e| if there(e, &c).is_some() { TableProviderFilterPushDown::Inexact } else { TableProviderFilterPushDown::Unsupported }).collect())
    }

    async fn scan(&self, _: &dyn Session, projection: Option<&Vec<usize>>, filters: &[Expr], limit: Option<usize>) -> Out<Arc<dyn ExecutionPlan>> {
        let all = self.cols.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let at: Vec<usize> = projection.cloned().unwrap_or_else(|| (0..all.len()).collect());
        let cols: Vec<Col> = at.iter().filter_map(|i| all.get(*i).cloned()).collect();
        let postgres = matches!(self.place, Place::Postgres(_));
        // A question that needs no column at all, like count(*), still needs a row for each.
        let list = if cols.is_empty() { "1".to_string() } else { cols.iter().map(|c| if postgres { asked(c) } else { quote(&c.name) }).collect::<Vec<_>>().join(", ") };
        let mut sql = format!("SELECT {list} FROM {}", self.table);
        let tests: Vec<String> = filters.iter().filter_map(|f| there(f, &all)).collect();
        if !tests.is_empty() {
            sql += &format!(" WHERE {}", tests.join(" AND "));
        }
        if let Some(n) = limit.filter(|_| tests.len() == filters.len()) {
            sql += &format!(" LIMIT {n}");
        }
        let schema: SchemaRef = Arc::new(Schema::new(cols.iter().map(|c| Field::new(&c.name, c.kind.clone(), true)).collect::<Vec<_>>()));
        let part = Part { place: self.place.clone(), name: self.name.clone(), sql, at, cols, all: self.cols.clone(), odd: self.odd.clone(), schema: schema.clone() };
        Ok(Arc::new(StreamingTableExec::try_new(schema, vec![Arc::new(part)], None, [], false, None)?))
    }
}

#[derive(Debug)]
struct Part {
    place: Place,
    name: String,
    sql: String,
    at: Vec<usize>,
    cols: Vec<Col>,
    all: Arc<Mutex<Vec<Col>>>,
    odd: Odd,
    schema: SchemaRef,
}

impl PartitionStream for Part {
    fn schema(&self) -> &SchemaRef {
        &self.schema
    }

    fn execute(&self, _: Arc<TaskContext>) -> SendableRecordBatchStream {
        // Two parts ahead and no more, so a large table never stands in memory.
        let mut b = RecordBatchReceiverStream::builder(self.schema.clone(), 2);
        let tx = b.tx();
        let (sql, cols, schema) = (self.sql.clone(), self.cols.clone(), self.schema.clone());
        match &self.place {
            Place::Sqlite(p) => {
                let (p, name, at, all, odd) = (p.clone(), self.name.clone(), self.at.clone(), self.all.clone(), self.odd.clone());
                // When nobody waits for the rows any more (the question was stopped), SQLite is told to end what it works on.
                // `done` is let go after the connection is closed, so a question that ended by itself is not touched.
                let (held, hold) = tokio::sync::oneshot::channel::<rusqlite::InterruptHandle>();
                let (done, over) = tokio::sync::oneshot::channel::<()>();
                b.spawn(async move {
                    if let Ok(handle) = hold.await {
                        let _end = Interrupt(handle);
                        let _ = over.await;
                    }
                    Ok(())
                });
                b.spawn_blocking(move || {
                    let _done = done;
                    let db = open_sqlite(&p).map_err(outside)?;
                    let _ = held.send(db.get_interrupt_handle());
                    let mut s = db.prepare(&sql).map_err(outside)?;
                    let mut rows = s.query([]).map_err(outside)?;
                    loop {
                        let mut to: Vec<Build> = cols.iter().map(|c| Build::new(&c.kind)).collect();
                        let mut n = 0;
                        while n < PART && let Some(r) = rows.next().map_err(outside)? {
                            for (i, t) in to.iter_mut().enumerate() {
                                if let Err(better) = t.sqlite(r.get_ref(i).map_err(outside)?) {
                                    if let Some(c) = all.lock().unwrap_or_else(|e| e.into_inner()).get_mut(at[i]) {
                                        if better == DataType::Utf8 {
                                            odd.lock().unwrap_or_else(|e| e.into_inner()).insert((name.clone(), c.name.clone()));
                                        }
                                        (c.kind, c.words) = (better, false);
                                    }
                                    return Err(outside(AGAIN));
                                }
                            }
                            n += 1;
                        }
                        if n == 0 || tx.blocking_send(batch(&schema, to, n)).is_err() || n < PART {
                            return Ok(());
                        }
                    }
                });
            }
            Place::Postgres(c) => {
                let c = c.clone();
                b.spawn(async move {
                    use futures_util::TryStreamExt;
                    let db = connect(&c).await.map_err(outside)?;
                    // Dropped while rows are still to come, because the question was stopped or has all it needs, the
                    // server is told to stop working on it.
                    let mut cancel = Cancel { token: db.cancel_token(), tls: Some(tls(&c).map_err(outside)?) };
                    let none: [&(dyn tokio_postgres::types::ToSql + Sync); 0] = [];
                    let rows = db.query_raw(&sql, none).await.map_err(|e| outside(words(&e)))?;
                    let mut rows = std::pin::pin!(rows);
                    loop {
                        let mut to: Vec<Build> = cols.iter().map(|c| Build::new(&c.kind)).collect();
                        let mut n = 0;
                        while n < PART && let Some(r) = rows.try_next().await.map_err(|e| outside(words(&e)))? {
                            for (i, t) in to.iter_mut().enumerate() {
                                t.postgres(&r, i).map_err(outside)?;
                            }
                            n += 1;
                        }
                        if n == 0 {
                            cancel.tls = None;
                            return Ok(());
                        }
                        if tx.send(batch(&schema, to, n)).await.is_err() {
                            return Ok(());
                        }
                        if n < PART {
                            cancel.tls = None;
                            return Ok(());
                        }
                    }
                });
            }
        }
        b.build()
    }
}

struct Interrupt(rusqlite::InterruptHandle);

impl Drop for Interrupt {
    fn drop(&mut self) {
        self.0.interrupt();
    }
}

/// Asks the server to stop the question when this is dropped with `tls` still in it.
struct Cancel {
    token: tokio_postgres::CancelToken,
    tls: Option<tokio_postgres_rustls::MakeRustlsConnect>,
}

impl Drop for Cancel {
    fn drop(&mut self) {
        if let (Some(tls), Ok(on)) = (self.tls.take(), tokio::runtime::Handle::try_current()) {
            let token = self.token.clone();
            on.spawn(async move { _ = token.cancel_query(tls).await });
        }
    }
}

fn batch(schema: &SchemaRef, to: Vec<Build>, n: usize) -> Out<RecordBatch> {
    let cols = to.into_iter().map(Build::end).collect();
    Ok(RecordBatch::try_new_with_options(schema.clone(), cols, &RecordBatchOptions::new().with_row_count(Some(n)))?)
}

enum Build {
    Whole(Int64Builder),
    Number(Float64Builder),
    Yes(BooleanBuilder),
    Words(StringBuilder),
    Moment(TimestampMicrosecondBuilder),
    Day(Date32Builder),
    Exact(Decimal128Builder, u32),
}

impl Build {
    fn new(k: &DataType) -> Build {
        match k {
            DataType::Int64 => Build::Whole(Int64Builder::with_capacity(PART)),
            DataType::Float64 => Build::Number(Float64Builder::with_capacity(PART)),
            DataType::Boolean => Build::Yes(BooleanBuilder::with_capacity(PART)),
            DataType::Timestamp(..) => Build::Moment(TimestampMicrosecondBuilder::with_capacity(PART).with_data_type(k.clone())),
            DataType::Date32 => Build::Day(Date32Builder::with_capacity(PART)),
            DataType::Decimal128(_, s) => Build::Exact(Decimal128Builder::with_capacity(PART).with_data_type(k.clone()), *s as u32),
            _ => Build::Words(StringBuilder::new()),
        }
    }

    fn end(self) -> ArrayRef {
        match self {
            Build::Whole(mut b) => Arc::new(b.finish()),
            Build::Number(mut b) => Arc::new(b.finish()),
            Build::Yes(mut b) => Arc::new(b.finish()),
            Build::Words(mut b) => Arc::new(b.finish()),
            Build::Moment(mut b) => Arc::new(b.finish()),
            Build::Day(mut b) => Arc::new(b.finish()),
            Build::Exact(mut b, _) => Arc::new(b.finish()),
        }
    }

    /// SQLite keeps any kind of value in any column. One that does not fit says what the column is really.
    fn sqlite(&mut self, v: rusqlite::types::ValueRef) -> Result<(), DataType> {
        use rusqlite::types::ValueRef as V;
        match (self, v) {
            (Build::Whole(b), V::Integer(n)) => b.append_value(n),
            (Build::Whole(b), V::Null) => b.append_null(),
            (Build::Whole(_), V::Real(_)) => return Err(DataType::Float64),
            (Build::Number(b), V::Real(n)) => b.append_value(n),
            // Past 2^53 a float would change a whole number without saying so.
            (Build::Number(b), V::Integer(n)) if n.unsigned_abs() <= 1 << 53 => b.append_value(n as f64),
            (Build::Number(b), V::Null) => b.append_null(),
            (Build::Words(b), V::Null) => b.append_null(),
            (Build::Words(b), V::Integer(n)) => b.append_value(n.to_string()),
            (Build::Words(b), V::Real(n)) => b.append_value(n.to_string()),
            (Build::Words(b), V::Text(t)) => b.append_value(String::from_utf8_lossy(t)),
            (Build::Words(b), V::Blob(t)) => b.append_value(format!("{} bytes", t.len())),
            _ => return Err(DataType::Utf8),
        }
        Ok(())
    }

    fn postgres(&mut self, r: &tokio_postgres::Row, i: usize) -> Result<(), String> {
        let bad = |e: tokio_postgres::Error| words(&e);
        match self {
            Build::Whole(b) => b.append_option(r.try_get::<_, Option<i64>>(i).map_err(bad)?),
            Build::Number(b) => b.append_option(r.try_get::<_, Option<f64>>(i).map_err(bad)?),
            Build::Yes(b) => b.append_option(r.try_get::<_, Option<bool>>(i).map_err(bad)?),
            Build::Moment(b) => b.append_option(r.try_get::<_, Option<i64>>(i).map_err(bad)?),
            Build::Day(b) => b.append_option(r.try_get::<_, Option<i32>>(i).map_err(bad)?),
            Build::Words(b) => b.append_option(r.try_get::<_, Option<&str>>(i).map_err(bad)?),
            Build::Exact(b, s) => match r.try_get::<_, Option<&str>>(i).map_err(bad)? {
                Some(t) => b.append_value(exact(t, *s).ok_or_else(|| format!("{t} does not fit its column"))?),
                None => b.append_null(),
            },
        }
        Ok(())
    }
}

/// "-12.50" with two places as -1250.
fn exact(t: &str, places: u32) -> Option<i128> {
    let (minus, t) = t.strip_prefix('-').map_or((false, t), |t| (true, t));
    let (a, b) = t.split_once('.').unwrap_or((t, ""));
    let mut n: i128 = a.parse().ok()?;
    for i in 0..places as usize {
        n = n.checked_mul(10)?.checked_add(i128::from(b.as_bytes().get(i).map_or(0, |c| c.wrapping_sub(b'0'))))?;
    }
    (b.len() <= places as usize).then_some(if minus { -n } else { n })
}

// ---------- SQLite

fn open_sqlite(p: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let db = rusqlite::Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(db)
}

/// Whether a file is a SQLite database: its first bytes say so, whatever it is called.
pub fn is_sqlite(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && &b == b"SQLite format 3\0"
}

/// What SQLite makes of a declared type, by its own rules, and whether words are kept as words. None for a type that it
/// does not know, such as NUMBER, MONEY or DATETIME: those columns hold what was put into them.
fn declared(t: &str) -> Option<(DataType, bool)> {
    let t = t.to_ascii_uppercase();
    let has = |x: &[&str]| x.iter().any(|x| t.contains(x));
    Some(if has(&["INT", "BOOL"]) {
        (DataType::Int64, false)
    } else if has(&["CHAR", "CLOB", "TEXT"]) {
        (DataType::Utf8, true)
    } else if has(&["REAL", "FLOA", "DOUB", "NUMERIC", "DECIMAL"]) {
        (DataType::Float64, false)
    } else {
        return None;
    })
}

/// The tables and views of a SQLite file.
pub fn sqlite(p: &Path, odd: &Odd) -> Result<Vec<(String, Remote)>, String> {
    let db = open_sqlite(p).map_err(|e| e.to_string())?;
    let mut s = db.prepare("SELECT name FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name").map_err(|e| e.to_string())?;
    let names: Vec<String> = s.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(|e| e.to_string())?;
    names.into_iter().map(|n| {
        let mut s = db.prepare(&format!("PRAGMA table_info({})", quote(&n))).map_err(|e| e.to_string())?;
        let cols: Vec<(String, String)> = s.query_map([], |r| Ok((r.get(1)?, r.get(2)?))).and_then(Iterator::collect).map_err(|e| format!("{n}: {e}"))?;
        let cols = cols.into_iter().map(|(name, t)| {
            let known = declared(&t);
            let (mut kind, words) = known.clone().unwrap_or((DataType::Utf8, false));
            // A column of a view says nothing about itself. Its first values do, and one that does not fit is heard later.
            if known.is_none() {
                let q = format!("SELECT DISTINCT typeof({c}) FROM (SELECT {c} FROM {} LIMIT 200)", quote(&n), c = quote(&name));
                let seen: Vec<String> = db.prepare(&q).and_then(|mut s| s.query_map([], |r| r.get(0)).and_then(Iterator::collect)).unwrap_or_default();
                let only = |k: &[&str]| seen.iter().any(|s| s != "null") && seen.iter().all(|s| s == "null" || k.contains(&s.as_str()));
                kind = if only(&["integer"]) { DataType::Int64 } else if only(&["integer", "real"]) { DataType::Float64 } else { DataType::Utf8 };
            }
            Col { name, kind, said: t, words }
        }).collect();
        Ok((n.clone(), Remote { place: Place::Sqlite(p.into()), table: quote(&n), name: n.clone(), cols: Arc::new(Mutex::new(cols)), odd: odd.clone() }))
    }).collect()
}

// ---------- Postgres

/// What the server said, and not only that there was something.
pub(crate) fn words(e: &tokio_postgres::Error) -> String {
    use std::error::Error;
    let mut s = e.as_db_error().map_or_else(|| e.to_string(), |d| d.message().to_string());
    let mut at = e.source().filter(|_| e.as_db_error().is_none());
    while let Some(x) = at {
        s = format!("{s}: {x}");
        at = x.source();
    }
    s
}

/// An address of a server: "postgres://you@host/database".
pub fn is_server(s: &str) -> bool {
    s.starts_with("postgres://") || s.starts_with("postgresql://")
}

/// The address without its password, to show it and to remember it.
pub fn without_password(s: &str) -> String {
    let Some((scheme, rest)) = s.split_once("://") else { return s.into() };
    // As the library reads it: all before the first @ is the person and the password, whatever letters it has.
    let (who, rest) = match rest.split_once('@') { Some((w, r)) => (format!("{}@", w.split(':').next().unwrap_or("")), r), None => (String::new(), rest) };
    let (rest, query) = rest.split_once('?').map_or((rest, ""), |(a, b)| (a, b));
    // A password with an @ in it that nobody wrote as %40: the library takes the rest of it for the host, and it would
    // be shown.
    let rest = rest.rsplit_once('@').map_or(rest, |x| x.1);
    let query: Vec<&str> = query.split('&').filter(|q| !q.is_empty() && !q.to_ascii_lowercase().starts_with("password")).collect();
    format!("{scheme}://{who}{rest}{}{}", if query.is_empty() { "" } else { "?" }, query.join("&"))
}

/// Who wrote an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// The person typed it here.
    ByPerson,
    /// It stands in a file, such as a pipeline, which somebody else may have sent. It gets no password that is not meant for
    /// its host by name.
    ByFile,
}

/// The password where Postgres' own tools look for it: PGPASSWORD, then the password file. PGPASSWORD does not say for
/// which host it is, so an address from a file never gets it, nor one from a line of the password file for any host.
fn password(named: Named, host: &str, port: u16, db: &str, user: &str) -> Option<String> {
    if let (Named::ByPerson, Ok(p)) = (named, std::env::var("PGPASSWORD")) {
        return Some(p);
    }
    let file = std::env::var_os("PGPASSFILE").map(PathBuf::from).or_else(|| if cfg!(windows) { std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("postgresql").join("pgpass.conf")) } else { std::env::var_os("HOME").map(|d| PathBuf::from(d).join(".pgpass")) })?;
    from_file(named, &std::fs::read_to_string(file).ok()?, [host, &port.to_string(), db, user])
}

fn from_file(named: Named, text: &str, want: [&str; 4]) -> Option<String> {
    text.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let (mut parts, mut now, mut it) = (vec![], String::new(), l.chars());
        while let Some(c) = it.next() {
            match c {
                '\\' => now.extend(it.next()),
                ':' if parts.len() < 4 => parts.push(std::mem::take(&mut now)),
                c => now.push(c),
            }
        }
        (parts.len() == 4 && parts.iter().zip(want).all(|(p, w)| p == "*" || p == w) && (named == Named::ByPerson || parts[0] == want[0])).then_some(now)
    })
}

/// The host of an address with its port, as the library reads it, to ask about and to remember: "db.example:5432". One that
/// also gives a number to connect to shows it, since that is where the line goes.
pub fn host_of(s: &str) -> Result<String, String> {
    let Place::Postgres(c) = server(s, Named::ByFile)? else { return Err("that is no server".into()) };
    Ok(host_words(&c))
}

fn host_words(c: &tokio_postgres::Config) -> String {
    let name = first_host(c);
    let at: Vec<String> = c.get_hostaddrs().iter().map(|a| a.to_string()).collect();
    format!("{name}:{}{}", c.get_ports().first().copied().unwrap_or(5432), if at.is_empty() { String::new() } else { format!(" at {}", at.join(", ")) })
}

fn first_host(c: &tokio_postgres::Config) -> String {
    use tokio_postgres::config::Host;
    c.get_hosts().first().map_or(String::new(), |h| match h { Host::Tcp(h) => h.clone(), #[cfg(unix)] Host::Unix(p) => p.display().to_string() })
}

/// The server of an address. Away from this computer the line is always encrypted and the server has to show who it
/// is, unless the address itself says sslmode=disable.
pub fn server(s: &str, named: Named) -> Result<Place, String> {
    use tokio_postgres::config::SslMode;
    let mut c: tokio_postgres::Config = s.parse().map_err(|e: tokio_postgres::Error| format!("that address is not understood: {}. It is postgres://you@host/database", words(&e)))?;
    let host = first_host(&c);
    if host.is_empty() {
        return Err("that address has no host. It is postgres://you@host/database".into());
    }
    if c.get_hosts().len() > 1 {
        return Err("that address names more than one server. Give it one".into());
    }
    // Every place that the address leads to counts, also one that is given as a number beside the name.
    let near = (["localhost", "127.0.0.1", "::1"].contains(&host.as_str()) || host.starts_with('/')) && c.get_hostaddrs().iter().all(|a| a.is_loopback());
    if near && !s.to_ascii_lowercase().contains("sslmode") {
        // The line never leaves this computer, and a server here mostly has a certificate that it made itself.
        c.ssl_mode(SslMode::Disable);
    } else if !near && c.get_ssl_mode() != SslMode::Disable {
        c.ssl_mode(SslMode::Require);
    }
    // From a file, a password of this person goes to the host that it is kept for: not to a number that the address puts
    // beside the name, and not over a line that the address wants in clear text.
    let safe = named == Named::ByPerson || (c.get_hostaddrs().is_empty() && (near || c.get_ssl_mode() != SslMode::Disable));
    if c.get_password().is_none() && safe {
        let user = c.get_user().unwrap_or("").to_string();
        let db = c.get_dbname().unwrap_or(&user).to_string();
        if let Some(p) = password(named, &host, c.get_ports().first().copied().unwrap_or(5432), &db, &user) {
            c.password(p);
        }
    }
    c.connect_timeout(std::time::Duration::from_secs(10)).application_name("Entropy");
    Ok(Place::Postgres(Box::new(c)))
}

fn tls(c: &tokio_postgres::Config) -> Result<tokio_postgres_rustls::MakeRustlsConnect, String> {
    let mut roots = rustls::RootCertStore::empty();
    if c.get_ssl_mode() != tokio_postgres::config::SslMode::Disable {
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    }
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().map_err(|e| e.to_string())?.with_root_certificates(roots).with_no_client_auth();
    Ok(tokio_postgres_rustls::MakeRustlsConnect::new(tls))
}

/// A session that can write, for `put` alone.
pub(crate) async fn session(c: &tokio_postgres::Config) -> Result<tokio_postgres::Client, String> {
    let (db, line) = c.connect(tls(c)?).await.map_err(|e| words(&e))?;
    tokio::spawn(async move { _ = line.await });
    Ok(db)
}

async fn connect(c: &tokio_postgres::Config) -> Result<tokio_postgres::Client, String> {
    let db = session(c).await?;
    db.batch_execute("SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY").await.map_err(|e| words(&e))?;
    Ok(db)
}

/// What a type of Postgres is here, and whether words are kept as words.
fn typed(t: &str, digits: Option<i32>, places: Option<i32>) -> (DataType, bool) {
    match t {
        "bool" => (DataType::Boolean, false),
        "int2" | "int4" | "int8" | "oid" => (DataType::Int64, false),
        "float4" | "float8" => (DataType::Float64, false),
        // Money keeps its cents: no float in between.
        "numeric" => match (digits, places) {
            (Some(d @ 1..=38), Some(p)) if (0..=d).contains(&p) => (DataType::Decimal128(d as u8, p as i8), false),
            _ => (DataType::Float64, false),
        },
        "timestamp" => (DataType::Timestamp(TimeUnit::Microsecond, None), false),
        "timestamptz" => (DataType::Timestamp(TimeUnit::Microsecond, Some("+00:00".into())), false),
        "date" => (DataType::Date32, false),
        "text" | "varchar" => (DataType::Utf8, true),
        _ => (DataType::Utf8, false),
    }
}

/// How a column is asked for, so that it comes as the kind it is here.
fn asked(c: &Col) -> String {
    let n = quote(&c.name);
    match c.kind {
        DataType::Boolean => n,
        DataType::Int64 => format!("{n}::int8"),
        DataType::Float64 => format!("{n}::float8"),
        DataType::Timestamp(..) => format!("CASE WHEN isfinite({n}) THEN round(extract(epoch FROM {n}) * 1000000)::int8 END"),
        DataType::Date32 => format!("CASE WHEN isfinite({n}) THEN {n} - DATE '1970-01-01' END"),
        _ => format!("{n}::text"),
    }
}

/// The tables and views of a server that this user may read. One outside of "public" is called schema.table.
pub async fn postgres(place: &Place) -> Result<Vec<(String, Remote)>, String> {
    let Place::Postgres(c) = place else { return Err("that is no server".into()) };
    let db = connect(c).await?;
    let rows = db.query("SELECT n.nspname::text, c.relname::text, a.attname::text, CASE t.typtype WHEN 'd' THEN b.typname ELSE t.typname END::text, \
        CASE WHEN a.atttypmod > 4 THEN ((a.atttypmod - 4) >> 16) & 65535 END, CASE WHEN a.atttypmod > 4 THEN (a.atttypmod - 4) & 65535 END \
        FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped \
        JOIN pg_type t ON t.oid = a.atttypid LEFT JOIN pg_type b ON b.oid = t.typbasetype \
        WHERE c.relkind IN ('r', 'v', 'm', 'p', 'f') AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\\_toast%' AND has_table_privilege(c.oid, 'SELECT') \
        ORDER BY n.nspname <> 'public', 1, 2, a.attnum", &[]).await.map_err(|e| words(&e))?;
    let mut out: Vec<(String, Vec<Col>, String)> = vec![];
    for r in rows {
        let (schema, table): (String, String) = (r.get(0), r.get(1));
        let at = format!("{}.{}", quote(&schema), quote(&table));
        let said: String = r.get(3);
        let (kind, words) = typed(&said, r.get(4), r.get(5));
        let col = Col { name: r.get(2), kind, said, words };
        match out.last_mut().filter(|o| o.2 == at) {
            Some(o) => o.1.push(col),
            None => out.push((if schema == "public" { table } else { format!("{schema}_{table}") }, vec![col], at)),
        }
    }
    Ok(out.into_iter().map(|(n, cols, table)| (n.clone(), Remote { place: place.clone(), table, name: n, cols: Arc::new(Mutex::new(cols)), odd: Odd::default() })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_never_shown() {
        for (a, b) in [("postgres://me:secret@db.example/shop", "postgres://me@db.example/shop"), ("postgres://me:p%40s:x@h:5433/shop?sslmode=require&password=x", "postgres://me@h:5433/shop?sslmode=require"), ("postgres://h/shop", "postgres://h/shop"), ("postgresql://me:a@b@h", "postgresql://me@h"), ("postgres://me:pa/ss@host/db", "postgres://me@host/db"), ("postgres://me:p?x=1/y@host/db?a=b", "postgres://me@host/db?a=b")] {
            assert_eq!(without_password(a), b);
        }
        assert!(!format!("{:?}", server("postgres://me:secret@localhost/shop", Named::ByPerson).unwrap()).contains("secret"));
    }

    #[test]
    fn the_password_file_is_read_as_postgres_reads_it() {
        let f = "# mine\nother:5432:*:me:no\n*:5432:shop:me:a\\:b:c\n*:*:*:*:last\n";
        let mine = |t: &str, want| from_file(Named::ByPerson, t, want);
        assert_eq!(mine(f, ["h", "5432", "shop", "me"]).as_deref(), Some("a:b:c"));
        assert_eq!(mine(f, ["h", "1", "shop", "me"]).as_deref(), Some("last"));
        assert_eq!(mine("h:1:d:u:x", ["h", "2", "d", "u"]), None);
    }

    /// A pipeline named a server of the sender, and got the password that is kept for every host.
    #[test]
    fn an_address_from_a_file_gets_only_a_password_that_is_kept_for_its_host() {
        let theirs = |t: &str, host| from_file(Named::ByFile, t, [host, "5432", "shop", "me"]);
        assert_eq!(theirs("*:*:*:*:all\n", "attacker.example"), None);
        assert_eq!(theirs("*:5432:shop:me:all\ndb.example:*:*:me:own\n", "db.example").as_deref(), Some("own"), "the line for the host counts, also below one for all");
        // Neither PGPASSWORD nor the password file of whoever runs this test: these addresses must not even look.
        for s in ["postgres://me@db.example/shop?sslmode=disable", "postgres://me@localhost/shop?hostaddr=93.184.216.34"] {
            let Place::Postgres(c) = server(s, Named::ByFile).unwrap() else { unreachable!() };
            assert!(c.get_password().is_none(), "{s}");
        }
        // A password that the address itself brings is the sender's own.
        let Place::Postgres(c) = server("postgres://me:theirs@db.example/shop", Named::ByFile).unwrap() else { unreachable!() };
        assert_eq!(c.get_password(), Some(&b"theirs"[..]));
    }

    #[test]
    fn the_host_that_is_asked_about_is_the_one_that_is_connected_to() {
        for (s, want) in [
            ("postgres://me@db.example/shop", "db.example:5432"),
            ("postgresql://me:x@db.example:6000/shop", "db.example:6000"),
            ("postgres://localhost@attacker.example/shop", "attacker.example:5432"),
            ("postgres:///shop?host=attacker.example", "attacker.example:5432"),
            ("postgres://me@localhost/shop?hostaddr=93.184.216.34", "localhost:5432 at 93.184.216.34"),
        ] {
            assert_eq!(host_of(s).as_deref(), Ok(want), "{s}");
        }
        assert!(host_of("postgres://a,b/x").is_err() && host_of("postgres:///x").is_err());
    }

    #[test]
    fn a_line_away_from_here_is_encrypted() {
        use tokio_postgres::config::SslMode::{Disable, Require};
        let mode = |s: &str| match server(s, Named::ByPerson).unwrap() { Place::Postgres(c) => c.get_ssl_mode(), Place::Sqlite(_) => unreachable!() };
        assert_eq!((mode("postgres://a@db.example/x"), mode("postgres://a@localhost/x"), mode("postgres://a@db.example/x?sslmode=disable")), (Require, Disable, Disable));
        assert_eq!((mode("postgres://a@localhost/x?sslmode=require"), mode("postgres://a@localhost/x?hostaddr=93.184.216.34")), (Require, Require));
        assert!(server("postgres://a@localhost,db.example/x", Named::ByPerson).is_err() && server("postgres://a@localhost/x?host=db.example", Named::ByPerson).is_err());
        assert!(server("postgres:///x", Named::ByPerson).is_err());
    }

    #[test]
    fn money_is_exact() {
        assert_eq!((exact("12.50", 2), exact("-0.05", 2), exact("7", 2), exact("1.234", 2), exact("NaN", 2)), (Some(1250), Some(-5), Some(700), None, None));
    }
}
