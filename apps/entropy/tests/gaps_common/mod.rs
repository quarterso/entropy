//! The part gaps of the SAS/QC example, 21 samples of 5, and a run of the command line. The data stand in full at
//! https://support.sas.com/documentation/onlinedoc/qc/ex_code/132/shwxex4.html with the limits 240 and 270.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

pub const GAPS: [[u32; 5]; 21] = [
    [255, 270, 268, 290, 267], [260, 240, 265, 262, 263], [238, 236, 260, 250, 256], [260, 242, 281, 254, 263], [268, 260, 279, 289, 269], [270, 249, 265, 253, 263], [280, 260, 256, 256, 243],
    [229, 266, 250, 243, 252], [250, 270, 245, 273, 262], [248, 258, 247, 266, 256], [280, 251, 252, 270, 287], [245, 253, 243, 279, 245], [268, 260, 289, 275, 273], [264, 286, 275, 271, 279],
    [271, 257, 263, 247, 247], [291, 250, 273, 265, 266], [228, 253, 240, 260, 264], [270, 260, 269, 245, 276], [259, 257, 246, 271, 257], [252, 244, 230, 266, 248], [254, 251, 239, 233, 263],
];

/// One value in each row, with the number of its sample.
pub fn long() -> String {
    std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |v| format!("{},{v}\n", i + 1)))).collect()
}

/// One sample in each row.
pub fn wide() -> String {
    std::iter::once("sample,g1,g2,g3,g4,g5\n".to_string()).chain(GAPS.iter().enumerate().map(|(i, g)| format!("{},{},{},{},{},{}\n", i + 1, g[0], g[1], g[2], g[3], g[4]))).collect()
}

/// The values and the subgroups, for the engine itself.
pub fn numbers() -> (Vec<f64>, Vec<u32>) {
    (GAPS.iter().flatten().map(|v| f64::from(*v)).collect(), (0..105).map(|i| i / 5 + 1).collect())
}

pub fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("entropy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn put(d: &Path, name: &str, text: &str) -> String {
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

/// Runs the command line in `d`: its exit code, what it said, and what it said on the second output.
pub fn entropy(d: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_entropy")).current_dir(d).env("HOME", d).env("XDG_CONFIG_HOME", d).env("APPDATA", d).args(args).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// The number after a name in the lines of an answer.
pub fn field(out: &str, name: &str) -> f64 {
    out.lines().find_map(|l| l.trim().strip_prefix(name)?.strip_prefix(' ')?.trim().split(' ').next()?.parse().ok()).unwrap_or_else(|| panic!("no {name} in {out}"))
}
