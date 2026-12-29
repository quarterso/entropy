//! A pipeline step reads a text table. Its numbers are numbers, however they are written, and a check that cannot tell is
//! not passed.
#![cfg(feature = "sql")]

use std::path::Path;
use std::process::Command;

/// Runs a flow with one step over one table, and gives whether it got done and what was said.
fn step(dir: &Path, table: &str, step: &str) -> (bool, String) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("clean.csv"), table).unwrap();
    std::fs::write(dir.join("f.flow"), format!("name = \"hunt\"\n[[step]]\nname = \"limit\"\nfrom = [\"clean.csv\"]\n{step}\n")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_entropy")).arg("flow").arg(dir.join("f.flow")).env("HOME", dir).env("XDG_CONFIG_HOME", dir).env("APPDATA", dir).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

const OVER_40: &str = "check = \"select count(*) = 0 from clean where amps > 40\"";

#[test]
fn hunt_a_check_compares_numbers_as_numbers() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-flow-{}", std::process::id()));
    // Decimal commas: 100,5 is more than 40.
    let (done, said) = step(&dir, "id;amps\nA;12,0\nB;100,5\n", OVER_40);
    assert!(!done && said.contains("failed"), "{said}");
    // A "-" for a reading that is not there: 100 is more than 40.
    let (done, said) = step(&dir, "id,amps\nA,12\nB,100\nC,-\n", OVER_40);
    assert!(!done && said.contains("failed"), "{said}");
    // Within the limit, it passes.
    let (done, said) = step(&dir, "id;amps\nA;12,0\nB;39,5\n", OVER_40);
    assert!(done, "{said}");
    // A cell that is no number cannot be compared, so the check is not passed, and says why.
    let (done, said) = step(&dir, "id;amps\nA;12,5\nB;-OVL\n", OVER_40);
    assert!(!done && said.contains("no number"), "{said}");
    // An sql step gives the rows by their numbers, with the times as times.
    let (done, said) = step(&dir, "time;amps\n2026-12-13 10:00:00;12,0\n2026-12-13 10:00:01;100,5\n", "sql = \"select * from clean where amps > 40\"\nto = \"out.csv\"");
    let out = std::fs::read_to_string(dir.join("out.csv")).unwrap_or_default();
    assert!(done && out.starts_with("time,amps\n2026-12-13T10:00:01,100.5"), "{said} {out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command line asks a text table as a step does, and a long serial number keeps every digit.
#[test]
fn hunt_the_command_line_reads_numbers_and_a_long_serial_is_kept() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-cli-sql-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("clean.csv"), "serial;amps\n1234567890123456789;12,0\n9223372036854775001;100,5\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_entropy")).arg("sql").arg("select serial from clean where amps > 40").arg(dir.join("clean.csv")).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("9223372036854775001") && !said.contains("1234567890123456789"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 00123 and 123 are two part numbers: 1 + 2 = 3 of the first and 4 of the other, and a join finds only its own. One row with 7
/// came out of the group. The table that the window hands over keeps them apart too.
#[test]
fn hunt_a_part_number_keeps_its_zeros_in_a_question() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-zeros-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.csv"), "part,qty\n00123,1\n00123,2\n123,4\n").unwrap();
    std::fs::write(dir.join("names.csv"), "id,box\n00123,7\n00456,8\n").unwrap();
    let ask = |q: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_entropy")).args(["sql", q]).arg(dir.join("t.csv")).arg(dir.join("names.csv")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).lines().map(|l| l.split_whitespace().map(String::from).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    assert_eq!(ask("select part, sum(qty) as n from t group by part order by part"), [["part", "n"], ["00123", "3"], ["123", "4"]]);
    assert_eq!(ask("select sum(qty) as n from t join names on t.part = names.id"), [["n"], ["3"]]);
    let s = entropy::sheet::Sheet::read(b"part,qty\n00123,1\n123,4\n").unwrap();
    let quarter_query::Cells::Words(w) = &s.query_columns()[0].cells else { panic!("the part numbers are numbers") };
    assert_eq!(w, &["00123", "123"]);
    // 3.301 with semicolons and nothing that shows what the point is: a check on it is not passed. With 0.5 beside it, it is.
    let (done, said) = step(&dir, "id;volts\n1;3.301\n2;3.299\n", "check = \"select max(volts) < 4 from clean\"");
    assert!(!done && said.contains("3.301"), "{said}");
    let (done, said) = step(&dir, "id;volts\n0.5;3.301\n0.6;3.299\n", "check = \"select max(volts) < 4 from clean\"");
    assert!(done, "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (7.25 + 12.5) / 2 = 9.875. Numbers that an instrument writes with a fixed width are no codes, and were text with no mean.
#[test]
fn hunt_a_padded_decimal_is_a_number_in_a_question() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-padded-{}", std::process::id()));
    for cells in ["007.250\n012.500", "+00007.25\n+00012.50"] {
        let (done, said) = step(&dir, &format!("volts\n{cells}\n"), "check = \"select avg(volts) = 9.875 from clean\"");
        assert!(done, "{cells:?}: {said}");
        let s = entropy::sheet::Sheet::read(format!("volts\n{cells}\n").as_bytes()).unwrap();
        assert_eq!(s.query_columns()[0].cells, quarter_query::Cells::Numbers(vec![7.25, 12.5]));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// OVL among the volts says nothing of the part numbers: a check on the parts holds. One on the volts still cannot tell, and neither
/// can one that compares a part with a number.
#[test]
fn hunt_a_code_is_not_doubted_for_another_column() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-code-doubt-{}", std::process::id()));
    let table = "part,v\n00123,1\n00456,OVL\n00789,2\n";
    let (done, said) = step(&dir, table, "check = \"select count(distinct part) = 3 from clean\"");
    assert!(done, "{said}");
    let (done, said) = step(&dir, table, "check = \"select count(*) = 0 from clean where v > 40\"");
    assert!(!done && said.contains("OVL"), "{said}");
    let (done, said) = step(&dir, table, "check = \"select count(*) = 0 from clean where part > 40\"");
    assert!(!done && said.contains("letter by letter"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where the two readers do not take the same line for the names, or no comma can be told apart, a check is not passed.
#[test]
fn hunt_a_check_that_cannot_tell_is_not_passed() {
    let dir = std::env::temp_dir().join(format!("entropy-hunt-untold-{}", std::process::id()));
    // The first row has no number, so the reader takes it for the names.
    let (done, said) = step(&dir, "id;amps\nX1;\nA;12,0\nB;100,5\n", OVER_40);
    assert!(!done, "{said}");
    // Every comma can be 1250 or 1.25.
    let (done, said) = step(&dir, "id|amps\nA|1,250\nB|2,500\n", OVER_40);
    assert!(!done, "{said}");
    // Read as 1.25 and 1.3, "no rpm over 1000" held: 1,300 may be thirteen hundred.
    let (done, said) = step(&dir, "t;rpm\n0.5;1,250\n1.0;1,300\n", "check = \"select count(*) = 0 from clean where rpm > 1000\"");
    assert!(!done && said.contains("No cell of the column shows"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A time with a zone is exported as the file wrote it, and not as the time in UTC with no zone.
#[test]
fn hunt_a_time_keeps_its_zone_in_an_export() {
    let s = entropy::sheet::Sheet::read(b"time,v\n2026-12-13T10:00:00+02:00,1\n2026-12-13T10:00:01+02:00,2\n").unwrap();
    let (columns, times, _) = s.export_columns();
    let quarter_query::Cells::Words(w) = &columns[0].cells else { panic!("the times are numbers") };
    assert_eq!((w[0].as_str(), times.len()), ("2026-12-13T10:00:00+02:00", 0));
}
