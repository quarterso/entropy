//! The window's program is also the command line: `entropy-app --cli ...` answers as `entropy ...` does, and no window
//! opens. So the engine is shipped once, and `cli\entropy.exe` is only a launcher (crates/launch). Both run the same
//! `entropy::cli::run`; here the window's program is held to what the command line is known to say.

use std::process::Command;

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_entropy-app")).arg("--cli").args(args).output().unwrap()
}

#[test]
fn the_window_program_answers_the_command_line_as_entropy_does() {
    let v = cli(&["--version"]);
    assert!(String::from_utf8_lossy(&v.stdout).starts_with(&format!("entropy {} (", env!("CARGO_PKG_VERSION"))), "{}", String::from_utf8_lossy(&v.stdout));
    assert_eq!(v.status.code(), Some(0));

    // A real job with files, and its exit code: two lists that differ end with 1, the same two with 0.
    let dir = std::env::temp_dir().join(format!("entropy-app-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("a.csv"), dir.join("b.csv"));
    std::fs::write(&a, "Part,Qty\nR1,1\nR2,2\n").unwrap();
    std::fs::write(&b, "Part,Qty\nR1,1\nR2,3\n").unwrap();
    let differ = cli(&["lists", a.to_str().unwrap(), b.to_str().unwrap(), "--key", "Part"]);
    assert_eq!(differ.status.code(), Some(1), "{}{}", String::from_utf8_lossy(&differ.stdout), String::from_utf8_lossy(&differ.stderr));
    assert!(String::from_utf8_lossy(&differ.stdout).contains("R2"), "{}", String::from_utf8_lossy(&differ.stdout));
    let same = cli(&["lists", a.to_str().unwrap(), a.to_str().unwrap(), "--key", "Part"]);
    assert_eq!(same.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&same.stdout), String::from_utf8_lossy(&same.stderr));

    // A word it does not know ends with the usage and 2.
    let odd = cli(&["no-such-word"]);
    assert_eq!(odd.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&odd.stderr).contains("usage:"), "{}", String::from_utf8_lossy(&odd.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
