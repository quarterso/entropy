//! A scatter or a line of one column over another, or over the row number, as an SVG picture (job 35).

use super::Panel;
use crate::cli::{fail, flags};
use crate::quality_cli::{label, nums, open_as, plural};

const MOST: usize = 100_000;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy plot FILE [XCOLUMN] YCOLUMN --svg NEW.svg [--line]";
    let line = args.iter().any(|a| a == "--line");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--line").cloned().collect();
    let (set, plain) = flags(&rest, &["--svg"]);
    let Some(svg) = set.get("--svg") else { fail(U) };
    let (file, wanted): (&str, Vec<&str>) = match plain.as_slice() {
        [file, y] => (file.as_str(), vec![y.as_str()]),
        [file, x, y] => (file.as_str(), vec![x.as_str(), y.as_str()]),
        _ => fail(U),
    };
    let Some((s, ix)) = open_as(file, &wanted, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let y = nums(&s, ix[ix.len() - 1]);
    let x: Vec<f64> = if ix.len() == 2 { nums(&s, ix[0]).to_vec() } else { (1..=y.len()).map(|i| i as f64).collect() };
    let yc = &s.columns[ix[ix.len() - 1]];
    let yname = label(yc);
    let xname = match ix.len() {
        2 if s.columns[ix[0]].dates => format!("{}, seconds since the first", s.columns[ix[0]].name),
        2 => label(&s.columns[ix[0]]),
        _ => "row".to_string(),
    };
    let mut pieces: Vec<Vec<(f64, f64)>> = vec![vec![]];
    let mut left = 0usize;
    for (x, y) in x.iter().zip(y) {
        if x.is_finite() && y.is_finite() {
            if let Some(p) = pieces.last_mut() {
                p.push((*x, *y));
            }
        } else {
            left += 1;
            pieces.push(vec![]);
        }
    }
    let drawn: usize = pieces.iter().map(Vec::len).sum();
    if drawn == 0 {
        println!("Not checked: no row has a number to draw.");
        return 5;
    }
    if drawn > MOST {
        fail(&format!("{drawn} points are too many for one picture (the most is {MOST}). Take a sample with entropy sample"));
    }
    // A line breaks where a row is left out. A point with no neighbour is drawn as a dot, so that it is not lost.
    let dots: Vec<(f64, f64)> = pieces.iter().filter(|p| !line || p.len() == 1).flatten().copied().collect();
    let lines: Vec<Vec<(f64, f64)>> = if line { pieces.into_iter().filter(|p| p.len() > 1).collect() } else { vec![] };
    let title = format!("{yname} over {xname}");
    super::picture(svg, &[Panel { title, x: xname, y: yc.name.clone(), dots, lines }]);
    println!("{drawn} points drawn{}.", if line { ", joined in the order of the file" } else { "" });
    if left > 0 {
        println!("Not checked: {} no number in a column that is drawn (blank, or a word), and {} not in the picture.", plural(left, "row has", "rows have"), if left == 1 { "is" } else { "are" });
        return 5;
    }
    0
}
