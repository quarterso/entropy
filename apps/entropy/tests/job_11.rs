//! Job 11 of the field job list: query a live database (SQLite, Postgres), as `entropy sql` does it.
//!
//! The SQLite file was made with Python's sqlite3, not by the code under test: flights (id, motor, amps) with
//! (1, M1, 4.5), (2, M2, 2.0), (3, M1, 1.5), (4, M2, 3.0). So M1 sums to 6 and M2 to 5.
//!
//! The Postgres half runs only where QUARTER_PG names a server with the tables that crates/query/tests/databases.rs
//! asks (payments, 100000 rows). Without one it says SKIPPED, and the job is not proven.
#![cfg(feature = "sql")]

fn asked(q: &str, from: &str) -> Vec<Vec<String>> {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_entropy")).args(["sql", q, from]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).lines().map(|l| l.split_whitespace().map(String::from).collect()).collect()
}

#[test]
fn a_sqlite_database_is_queried_and_left_as_it_was() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/shop.sqlite");
    let before = std::fs::read(file).unwrap();
    let got = asked("select motor, sum(amps) as total from flights group by motor order by motor", file);
    assert_eq!(got, [["motor", "total"], ["M1", "6"], ["M2", "5"]]);
    assert_eq!(std::fs::read(file).unwrap(), before);
}

#[test]
fn a_postgres_server_is_queried() {
    let Ok(at) = std::env::var("QUARTER_PG") else { return println!("SKIPPED: QUARTER_PG names no server") };
    assert_eq!(asked("select count(*) as n from payments", &at), [["n"], ["100000"]]);
}
