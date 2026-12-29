//! Every command that reads a column says Not checked, with the row named, when the file may end inside its last number.

use std::path::PathBuf;
use std::process::Command;

fn file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-cut-{}-{}", std::process::id(), name));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("d.csv");
    std::fs::write(&p, text).unwrap();
    p
}

fn entropy(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn mean_on_a_file_cut_in_its_last_number_is_not_checked_and_names_the_row() {
    let whole = file("mean-whole", "id,x\n1,10.1\n2,9.9\n3,10.2\n4,9.8\n5,10.0\n");
    let cut = file("mean-cut", "id,x\n1,10.1\n2,9.9\n3,10.2\n4,9.8\n5,10.0");
    let (c, _) = entropy(&["mean", whole.to_str().unwrap(), "x", "--target", "10"]);
    assert_eq!(c, 0);
    let (c, out) = entropy(&["mean", cut.to_str().unwrap(), "x", "--target", "10"]);
    assert_eq!(c, 5, "{out}");
    assert!(out.contains("Not checked") && out.contains("row 5"), "{out}");
}

#[test]
fn fitcheck_on_a_file_cut_in_its_last_number_is_not_checked_and_names_the_row() {
    let body = "x,y\n1,2\n2,4.1\n3,5.9\n4,8.2\n5,9.8\n6,12.1\n";
    let cut = file("fit-cut", body.trim_end());
    let whole = file("fit-whole", body);
    let (c, out) = entropy(&["fitcheck", whole.to_str().unwrap(), "x", "y", "--r2", "0.9"]);
    assert!(!out.contains("ends right after"), "precondition, the whole file is not called cut ({c}): {out}");
    let (c, out) = entropy(&["fitcheck", cut.to_str().unwrap(), "x", "y", "--r2", "0.9"]);
    assert_eq!(c, 5, "{out}");
    assert!(out.contains("Not checked") && out.contains("row 6"), "{out}");
}
