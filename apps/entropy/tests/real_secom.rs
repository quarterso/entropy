//! Real use: the UCI SECOM data (a semiconductor line, 1567 runs, 590 sensors, -1 for a pass and 1 for a fail), which we did
//! not make. It is on the test computer only, so the tests are ignored elsewhere. Run on the test computer:
//! lt.sh real-try "-p entropy --test real_secom -- --ignored --nocapture" kernel/samples/real-try

use entropy::bars::{Order, bars};
use entropy::boxplot::boxplot;
use std::path::Path;

const AT: &str = "/home/worker/kernel/samples/real-try/entropy/secom";

/// What is in the folder: each file with its size and its first lines.
#[test]
#[ignore = "reads the SECOM data on the test computer"]
fn the_folder() {
    let mut all: Vec<_> = std::fs::read_dir(AT).expect("the SECOM folder").flatten().collect();
    all.sort_by_key(|e| e.path());
    for e in all {
        let p = e.path();
        let len = e.metadata().map(|m| m.len()).unwrap_or(0);
        println!("== {} {len} bytes", p.display());
        if let Ok(b) = std::fs::read(&p) {
            let head: String = String::from_utf8_lossy(&b[..b.len().min(400)]).into_owned();
            println!("{head}");
            println!("lines {}", b.iter().filter(|c| **c == b'\n').count());
        }
    }
}

/// The bar chart of the labels, a box plot of the first sensor, and the sensors that differ most between the runs that passed
/// and those that failed. secom.names says 104 of the 1567 runs failed; the quartiles of the first sensor are held against
/// Python's statistics module on the same file.
#[test]
#[ignore = "reads the SECOM data on the test computer"]
fn box_plots_and_bars_of_secom() {
    let data = entropy::rules::read(&Path::new(AT).join("secom.data")).expect("secom.data is read");
    let labels = entropy::rules::read(&Path::new(AT).join("secom_labels.data")).expect("secom_labels.data is read");
    println!("secom.data: {} rows, {} columns, {} lines not read. Notes: {:?}", data.rows, data.columns.len(), data.skipped, data.notes);
    println!("secom_labels.data: {} rows, columns {:?}", labels.rows, labels.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>());
    assert_eq!((data.rows, data.columns.len(), labels.rows), (1567, 590, 1567));

    println!("\n== entropy bars secom_labels.data \"Column 1\"");
    let b = bars(&labels, 0, None, Order::Largest).unwrap();
    println!("{}", b.text());
    let counts: Vec<(&str, usize)> = b.bars.iter().map(|x| (x.name.as_str(), x.rows)).collect();
    assert_eq!(counts, [("-1", 1463), ("1", 104)], "secom.names: 104 fails of 1567");

    println!("\n== entropy box secom.data \"Column 1\"");
    let p = boxplot(&data, 0, None).unwrap();
    println!("{}", p.text());
    // Python's own type 7 on the same file, column 1, NaN left out.
    let py = "import sys, statistics as st\nv = [float(l.split()[0]) for l in open(sys.argv[1])]\nv = [x for x in v if x == x]\nq = st.quantiles(v, n=4, method='inclusive')\nprint(len(v), repr(q[0]), repr(st.median(v)), repr(q[2]), repr(st.fmean(v)))\n";
    match std::process::Command::new("python3").args(["-I", "-c", py]).arg(Path::new(AT).join("secom.data")).output() {
        Ok(o) if o.status.success() => {
            let t: Vec<f64> = String::from_utf8_lossy(&o.stdout).split_whitespace().map(|v| v.parse().unwrap()).collect();
            let x = &p.boxes[0];
            println!("Python: n {} Q1 {} median {} Q3 {} mean {}", t[0], t[1], t[2], t[3], t[4]);
            println!("Entropy: n {} Q1 {} median {} Q3 {} mean {}", x.n, x.q1, x.median, x.q3, x.mean);
            let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1.);
            assert!(x.n as f64 == t[0] && close(x.q1, t[1]) && close(x.median, t[2]) && close(x.q3, t[3]) && close(x.mean, t[4]));
        }
        other => panic!("Python did not run: {other:?}"),
    }

    // The two files side by side: line k of each is the same run (secom.names).
    let mut joined = data.clone();
    joined.columns.push(entropy::sheet::Column { name: "result".into(), ..labels.columns[0].clone() });
    let result = joined.columns.len() - 1;
    // How far the median of the failed runs stands from that of the passed ones, in IQRs of the passed ones.
    let mut far: Vec<(f64, usize, f64, f64)> = vec![];
    let (mut drawn, mut refused) = (0, vec![]);
    for i in 0..590 {
        match boxplot(&joined, i, Some(result)) {
            Ok(p) => {
                drawn += 1;
                let (pass, fail) = (p.boxes.iter().find(|b| b.name == "-1"), p.boxes.iter().find(|b| b.name == "1"));
                if let (Some(a), Some(f)) = (pass, fail) && a.iqr() > 0. {
                    far.push(((f.median - a.median).abs() / a.iqr(), i, a.median, f.median));
                }
            }
            Err(e) => refused.push(format!("Column {}: {e}", i + 1)),
        }
    }
    println!("\n{drawn} of 590 sensors have a box plot by result; {} have none:", refused.len());
    refused.iter().take(5).for_each(|r| println!("  {r}"));
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("The sensors whose median moves most between pass (-1) and fail (1), in IQRs of the passed runs:");
    for (k, i, a, f) in far.iter().take(5) {
        println!("  Column {}: pass median {}, fail median {}, {:.2} IQR apart", i + 1, a, f, k);
    }
    let top = far[0].1;
    println!("\n== entropy box secom.data \"Column {}\" --by result", top + 1);
    println!("{}", boxplot(&joined, top, Some(result)).unwrap().text());
    println!("\n== entropy bars secom.data result --mean \"Column {}\"", top + 1);
    let b = bars(&joined, result, Some(top), Order::Name).unwrap();
    println!("{}", b.text());
    assert_eq!(b.bars.iter().map(|x| x.rows).sum::<usize>() + b.no_category, 1567);
}
