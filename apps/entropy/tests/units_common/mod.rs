//! Folders of made boards, each with a capture, its limits and what Voltage would hand over from them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use quarter_link::handover::{self, Capture, Handover, Row, Source, Verdict};

pub struct Root(pub PathBuf);

impl Root {
    pub fn new(name: &str) -> Root {
        let d = std::env::temp_dir().join(format!("entropy-units-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Root(d)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A row of the 3.3 V rail, held against 3.2..3.4 V.
pub fn row(quantity: &str, value: f64, verdict: Verdict) -> Row {
    Row { signal: "CH1".into(), quantity: quantity.into(), channel: "CH1".into(), from: "rail.csv".into(), verdict, value: Some(value), unit: "V".into(), low: Some(3.2), high: Some(3.4), doubt: Some(0.002), flags: vec![], why: if verdict == Verdict::NotChecked { "Too close to the limit to call.".into() } else { String::new() }, requirement: None }
}

pub fn mean(value: f64) -> Row {
    row("mean", value, Verdict::Held)
}

fn source(dir: &Path, path: &str) -> Source {
    let (sha256, sha256_lf) = handover::file_sums(&dir.join(path)).unwrap();
    Source { path: path.into(), sha256, sha256_lf }
}

/// A board's folder under `root`, with its capture and limits, and the handover file in it.
pub fn board_with(root: &Path, folder: &str, capture: &str, rows: Vec<Row>, edit: impl FnOnce(&mut Handover)) -> PathBuf {
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rail.csv"), capture).unwrap();
    std::fs::write(dir.join("limits.txt"), "CH1 mean 3.2..3.4 V\n").unwrap();
    let mut h = Handover {
        what: "measured".into(),
        by: "Voltage 0.0.5".into(),
        for_app: "Entropy".into(),
        unit_name: Some(folder.rsplit('/').next().unwrap().into()),
        sources: vec![source(&dir, "limits.txt"), source(&dir, "rail.csv")],
        captures: vec![Capture { path: "rail.csv".into(), samples: 2, interval: Some(1e-5) }],
        rows,
        ..Handover::default()
    };
    edit(&mut h);
    let at = handover::place(&dir, "measured");
    handover::write(&at, &h).unwrap();
    at
}

/// Each board's capture is its own: one capture under two boards is a mistake that Entropy names.
pub fn board(root: &Path, name: &str, rows: Vec<Row>) -> PathBuf {
    board_with(root, name, &format!("Time (s),CH1 (V)\n0,3.3\n1e-5,3.3\n# {name}\n"), rows, |_| {})
}

/// Three boards of revision B at 25 C: 3.29, 3.31 and 3.36 V.
pub fn three(root: &Path) -> Vec<PathBuf> {
    [("board-01", 3.29), ("board-02", 3.31), ("board-03", 3.36)].iter().map(|(n, v)| board_with(root, n, &format!("Time (s),CH1 (V)\n0,{v}\n1e-5,{v}\n"), vec![mean(*v)], |h| {
        h.revision = Some("B".into());
        h.condition = Some("25 C".into());
    })).collect()
}
