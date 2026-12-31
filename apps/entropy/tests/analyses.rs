//! Every analysis that the window offers runs with its example: none is refused for how it was asked (exit code 2).

use std::process::Command;

use entropy::analyses::{Data, JOBS, example, words};

#[test]
fn every_example_runs() {
    let dir = std::env::temp_dir().join(format!("entropy-analyses-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut refused = vec![];
    for j in JOBS {
        let file = dir.join(format!("{}.csv", j.command));
        if j.data != Data::None {
            std::fs::write(&file, example(j.data)).unwrap();
        }
        let values: Vec<String> = j.fields.iter().map(|f| f.example.to_string()).collect();
        let w = words(j, file.to_str(), &values, &|e| dir.join(format!("{}-out.{e}", j.command)).to_string_lossy().into_owned()).unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(&w).current_dir(&dir).output().unwrap();
        if !matches!(o.status.code(), Some(0 | 1 | 3 | 5)) {
            refused.push(format!("{w:?}: {:?} {}", o.status.code(), String::from_utf8_lossy(&o.stderr)));
        }
    }
    assert!(refused.is_empty(), "{}", refused.join("\n"));
    let _ = std::fs::remove_dir_all(dir);
}
