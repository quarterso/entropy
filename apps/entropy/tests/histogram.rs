//! The histogram of one column: the bins by hand, the edges, the maximum, what was not a number, the Freedman-Diaconis width,
//! the limits and the words they get, a column that does not vary, a million values, and the command `entropy hist`.

use entropy::histogram::{Status, histogram};

fn counts(h: &entropy::histogram::Histogram) -> Vec<usize> {
    h.counts.clone()
}

#[test]
fn a_small_column_counted_by_hand() {
    // 1, 2, 3.5, 3.5, 4, 6.5, 7, 8, 9, 10: range 9 over 4 bins is a width of 2.25 (exact in binary), so the edges are
    // 1, 3.25, 5.5, 7.75, 10. [1, 3.25): 1, 2. [3.25, 5.5): 3.5, 3.5, 4. [5.5, 7.75): 6.5, 7. [7.75, 10]: 8, 9, 10.
    let v = [2., 3.5, 3.5, 7., 9., 10., 1., 4., 6.5, 8.];
    let h = histogram(&v, 0, Some(4), None, None).unwrap();
    assert_eq!(h.edges, [1., 3.25, 5.5, 7.75, 10.]);
    assert_eq!(counts(&h), [2, 3, 2, 3]);
    // The sum is 54.5, so the mean is 5.45. The median is the middle of 4 and 6.5.
    assert_eq!((h.n, h.min, h.max, h.median), (10, 1., 10., 5.25));
    assert!((h.mean - 5.45).abs() < 1e-12, "{}", h.mean);
    // The sample standard deviation: the squares of the distances from 5.45 sum to 84.725, over 9.
    assert!((h.sd.unwrap() - (84.725f64 / 9.).sqrt()).abs() < 1e-12, "{:?}", h.sd);
}

#[test]
fn values_on_an_edge_are_in_the_bin_that_starts_there() {
    // 0 to 4 in 4 bins: edges 0, 1, 2, 3, 4. [0, 1): 0. [1, 2): 1, 1. [2, 3): 2. [3, 4]: 3, 4, 4.
    let h = histogram(&[0., 1., 1., 2., 3., 4., 4.], 0, Some(4), None, None).unwrap();
    assert_eq!(counts(&h), [1, 2, 1, 3]);
    assert_eq!(h.bin_label(0), "[0, 1)");
    assert_eq!(h.bin_label(3), "[3, 4]", "the last bin is closed on both sides");
}

#[test]
fn the_maximum_lands_in_the_last_bin() {
    let h = histogram(&[0., 10.], 0, Some(5), None, None).unwrap();
    assert_eq!(counts(&h), [1, 0, 0, 0, 1]);
    // Whatever the number of bins, the count of the last bin is at least one, and nothing is lost.
    for k in 1..=40 {
        let v: Vec<f64> = (0..=100).map(|i| f64::from(i) * 0.1).collect();
        let h = histogram(&v, 0, Some(k), None, None).unwrap();
        assert!(*h.counts.last().unwrap() >= 1, "{k}: {:?}", h.counts);
        assert_eq!(h.counts.iter().sum::<usize>(), 101, "{k}");
        assert_eq!(*h.edges.last().unwrap(), 10.);
    }
}

#[test]
fn n_is_the_sum_of_the_counts_and_what_was_not_a_number_is_named() {
    // Five numbers, two cells with words in them (the reader counts them), one empty cell.
    let nan = f64::NAN;
    let h = histogram(&[1., nan, 2., 3., nan, 4., nan, 5.], 2, None, None, None).unwrap();
    assert_eq!((h.n, h.unreadable, h.empty), (5, 2, 1));
    assert_eq!(h.counts.iter().sum::<usize>(), h.n, "a cell that is no number is in no bin");
    assert_eq!(h.not_numbers(), 3);
    assert!(h.notes.iter().any(|n| n.contains("2 cells hold something that is no number and were not read") && n.contains("1 cell is empty") && n.contains("none was taken for zero")), "{:?}", h.notes);
    let line = h.summary_line();
    assert!(line.contains("n 5,") && line.contains("3 cells were not numbers: 2 not read, 1 empty"), "{line}");
    // A cell that was taken for zero would have made 0 the minimum.
    assert_eq!(h.min, 1.);
    assert!(h.facts().contains(&("Cells not read (no number)".to_string(), "2".to_string())));
}

#[test]
fn the_freedman_diaconis_width_by_hand() {
    // The values 1 to 1500. Quartiles by linear interpolation between sorted values (position p (n - 1), from 0):
    //   Q1: 0.25 x 1499 = 374.75, so value 375 + 0.75 x 1 = 375.75.   Q3: 0.75 x 1499 = 1124.25, so value 1125 + 0.25 = 1125.25.
    //   IQR = 1125.25 - 375.75 = 749.5.   The cube root of 1500 is 11.4471427.
    //   Width h = 2 x 749.5 / 11.4471427 = 1499 / 11.4471427 = 130.9497.   Range 1499 / 130.9497 = 11.4471 (here the range is
    //   exactly 2 x IQR, so the ratio is the cube root of n), rounded up: 12 bins.
    //   The width drawn is the range over the bins: 1499 / 12 = 124.916667.
    let v: Vec<f64> = (1..=1500).map(f64::from).collect();
    let h = histogram(&v, 0, None, None, None).unwrap();
    assert_eq!(h.counts.len(), 12);
    assert!((h.width - 1499. / 12.).abs() < 1e-9, "{}", h.width);
    assert!(h.rule.starts_with("Freedman-Diaconis rule: 2 x IQR / cube root of n = 130.94"), "{}", h.rule);
    assert!(h.rule.contains("gives 12 bins") && h.rule.contains("Bin width 124.9"), "{}", h.rule);
    assert_eq!(h.counts.iter().sum::<usize>(), 1500);
    // Few values give the floor of 5, and an enormous spread the ceiling of 60.
    let h = histogram(&[1., 2., 3., 4., 5., 6., 7., 8.], 0, None, None, None).unwrap();
    assert_eq!(h.counts.len(), 5);
    assert!(h.rule.contains("held to 5"), "{}", h.rule);
    // 100 000 values over 1 to 100 000: the width is 2 x 50 000 / 46.4159 = 2154.4, so 47 bins. Not held.
    let v: Vec<f64> = (1..=100_000).map(f64::from).collect();
    assert_eq!(histogram(&v, 0, None, None, None).unwrap().counts.len(), 47);
    // A thin tail makes the range huge against the quartiles, and then the ceiling holds: 1000 values 1 to 1000 and one
    // value of 1e9. IQR is about 500, h = 2 x 500 / 10.0 = 100, and the range over it is 1e7 bins, held to 60.
    let mut v: Vec<f64> = (1..=1000).map(f64::from).collect();
    v.push(1e9);
    let h = histogram(&v, 0, None, None, None).unwrap();
    assert_eq!(h.counts.len(), 60);
    assert!(h.rule.contains("held to 60"), "{}", h.rule);
}

#[test]
fn bins_can_be_asked_for() {
    let v: Vec<f64> = (1..=1500).map(f64::from).collect();
    let h = histogram(&v, 0, Some(7), None, None).unwrap();
    assert_eq!(h.counts.len(), 7);
    assert!(h.rule.starts_with("Bins asked for: 7."), "{}", h.rule);
    assert_eq!(h.counts.iter().sum::<usize>(), 1500);
    assert!(histogram(&v, 0, Some(0), None, None).is_err());
    assert!(histogram(&v, 0, Some(10_001), None, None).is_err());
}

#[test]
fn the_limits_give_the_counts_outside_and_the_answer() {
    let v: Vec<f64> = (1..=10).map(f64::from).collect();
    // Below 2.5: 1, 2. Above 8: 9, 10.
    let h = histogram(&v, 0, None, Some(2.5), Some(8.)).unwrap();
    assert_eq!((h.below, h.above, h.outside()), (2, 2, 4));
    assert_eq!(h.status(), Some(Status::Crossed));
    assert_eq!(h.exit(), 3);
    let words = h.limits_words().unwrap();
    assert!(words.starts_with("FAIL.") && words.contains("below the lower limit 2.5: 2 of 10 (20.0 %)") && words.contains("above the upper limit 8: 2 of 10 (20.0 %)") && words.contains("4 outside"), "{words}");
    // A value on a limit is inside.
    let h = histogram(&v, 0, None, Some(1.), Some(10.)).unwrap();
    assert_eq!((h.outside(), h.status(), h.exit()), (0, Some(Status::Held), 0));
    assert!(h.limits_words().unwrap().starts_with("PASS."));
    // One side only.
    let h = histogram(&v, 0, None, None, Some(9.5)).unwrap();
    assert_eq!((h.below, h.above, h.cp, h.cpk), (0, 1, None, None), "Cp and Cpk need both limits");
    // With both limits there are Cp and Cpk, from the capability that the rest of Entropy uses.
    let h = histogram(&v, 0, None, Some(-5.), Some(16.)).unwrap();
    let c = entropy::capability::capability(&v, None, Some(-5.), Some(16.)).unwrap();
    assert_eq!((h.cp, h.cpk), (c.cp, c.cpk));
    assert!(h.cp.is_some());
    // No limits: no answer.
    assert_eq!(histogram(&v, 0, None, None, None).unwrap().status(), None);
    // A lower limit above the upper is refused.
    assert!(histogram(&v, 0, None, Some(5.), Some(1.)).is_err());
}

#[test]
fn cells_that_were_not_read_never_pass_a_limit() {
    let nan = f64::NAN;
    // Nothing outside, one cell not read: not checked, and the exit code 5.
    let h = histogram(&[1., 2., 3., nan], 1, None, Some(0.), Some(10.)).unwrap();
    assert_eq!(h.status(), Some(Status::NotChecked));
    assert_eq!(h.exit(), 5);
    assert!(h.limits_words().unwrap().starts_with("Not checked."), "{:?}", h.limits_words());
    // A value outside fails, whatever else was not read.
    let h = histogram(&[1., 2., 30., nan], 1, None, Some(0.), Some(10.)).unwrap();
    assert_eq!((h.status(), h.exit()), (Some(Status::Crossed), 3));
    // An empty cell is not a cell that was not read.
    let h = histogram(&[1., 2., 3., nan], 0, None, Some(0.), Some(10.)).unwrap();
    assert_eq!((h.status(), h.exit(), h.empty), (Some(Status::Held), 0, 1));
    // Without limits cells not read still give 5.
    assert_eq!(histogram(&[1., 2., 3., nan], 1, None, None, None).unwrap().exit(), 5);
}

#[test]
fn a_column_that_does_not_vary_is_one_bin_and_says_so() {
    for v in [vec![5., 5., 5., 5.], vec![5.]] {
        let h = histogram(&v, 0, None, Some(1.), Some(9.)).unwrap();
        assert_eq!(h.counts, [v.len()]);
        assert_eq!((h.width, h.edges.clone()), (0., vec![5., 5.]));
        assert!(h.notes.iter().any(|n| n.contains("All values are equal, so there is one bin and no spread")), "{:?}", h.notes);
        assert!(h.rule.contains("one bin"));
        assert!(h.cp.is_none() && h.cpk.is_none(), "no index from no spread");
        assert_eq!(h.sd, if v.len() == 1 { None } else { Some(0.) });
        assert_eq!(h.to_json("x")["bins"][0]["count"], v.len());
        assert!(h.summary_line().contains(&format!("n {}", v.len())));
        assert!(h.mean.is_finite() && h.median.is_finite());
    }
    // And with a bins override: still one bin.
    assert_eq!(histogram(&[2., 2., 2.], 0, Some(9), None, None).unwrap().counts, [3]);
    // The values of nothing are refused, not divided.
    assert!(histogram(&[f64::NAN], 1, None, None, None).is_err());
    assert!(histogram(&[], 0, None, None, None).is_err());
}

#[test]
fn a_million_values_answer_within_two_seconds() {
    // A fixed pseudo-random sequence (a linear congruential generator), roughly normal as the sum of four.
    let mut s = 12345u64;
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    let v: Vec<f64> = (0..1_000_000).map(|_| next() + next() + next() + next()).collect();
    let t = std::time::Instant::now();
    let h = histogram(&v, 0, None, Some(0.5), Some(3.5)).unwrap();
    let took = t.elapsed();
    assert!(took.as_secs_f64() < 2., "took {took:?}");
    assert_eq!(h.counts.iter().sum::<usize>(), 1_000_000);
    assert!(h.counts.len() >= 5 && h.counts.len() <= 60);
}

// ---- the command ---------------------------------------------------------------------------------------------------

#[cfg(feature = "sql")]
mod command {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entropy-hist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(d: &Path, name: &str, text: &str) -> String {
        std::fs::write(d.join(name), text).unwrap();
        d.join(name).to_string_lossy().into_owned()
    }

    fn entropy(d: &Path, args: &[&str]) -> (i32, String, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_entropy")).args(args).current_dir(d).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    }

    #[test]
    fn hist_prints_the_bins_and_the_summary() {
        let d = folder("print");
        let t = put(&d, "h.csv", "lot,x (mm)\nA,0\nA,1\nA,1\nA,2\nA,3\nA,4\nA,4\n");
        let (code, out, err) = entropy(&d, &["hist", &t, "x", "--bins", "4"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("Bins asked for: 4") && out.contains("left-closed and right-open"), "{out}");
        assert!(out.contains("[0, 1)") && out.contains("[3, 4]"), "{out}");
        assert!(out.contains("n 7, mean 2.1428") && out.contains("median 2") && out.contains("min 0, max 4") && out.contains("No cell was left out"), "{out}");
        // By the rule.
        let (code, out, _) = entropy(&d, &["hist", &t, "x"]);
        assert_eq!(code, 0);
        assert!(out.contains("Freedman-Diaconis rule"), "{out}");
        // JSON.
        let (code, out, _) = entropy(&d, &["hist", &t, "x", "--bins", "4", "--json"]);
        assert_eq!(code, 0);
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["n"], 7);
        assert_eq!(j["bins"].as_array().unwrap().iter().map(|b| b["count"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 1, 3]);
        assert_eq!(j["bins"][3]["includes_upper_edge"], true);
        assert!(j["limits"].is_null());
        // Words are not binned, and nothing is guessed.
        let (code, _, err) = entropy(&d, &["hist", &t, "lot"]);
        assert_eq!(code, 2);
        assert!(err.contains("holds words"), "{err}");
        assert_eq!(entropy(&d, &["hist", &t, "x", "--bins", "0"]).0, 2);
        assert_eq!(entropy(&d, &["hist", &t, "nope"]).0, 2);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn hist_says_three_when_values_are_outside_and_five_when_cells_were_not_read() {
        let d = folder("codes");
        let t = put(&d, "h.csv", "x\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n");
        let (code, out, _) = entropy(&d, &["hist", &t, "x", "--lsl", "2.5", "--usl", "8"]);
        assert_eq!(code, 3, "{out}");
        assert!(out.contains("FAIL.") && out.contains("below the lower limit 2.5: 2 of 10 (20.0 %)") && out.contains("Cp ") && out.contains("Cpk "), "{out}");
        let (code, out, _) = entropy(&d, &["hist", &t, "x", "--lsl", "0", "--usl", "11"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("PASS."), "{out}");
        // Two cells with words in a column of numbers.
        let w = put(&d, "w.csv", "x\n1\n2\n3\nabc\n4\n5\n6\n7\n8\noops\n9\n");
        let (code, out, _) = entropy(&d, &["hist", &w, "x", "--lsl", "0", "--usl", "11"]);
        assert_eq!(code, 5, "{out}");
        assert!(out.contains("Not checked.") && out.contains("2 cells were not read"), "{out}");
        assert!(out.contains("n 9,") && out.contains("2 cells were not numbers: 2 not read, 0 empty"), "{out}");
        let (code, out, _) = entropy(&d, &["hist", &w, "x"]);
        assert_eq!(code, 5, "{out}");
        // A value outside beats cells that were not read.
        let (code, _, _) = entropy(&d, &["hist", &w, "x", "--usl", "5"]);
        assert_eq!(code, 3);
        let j = entropy(&d, &["hist", &w, "x", "--lsl", "0", "--usl", "11", "--json"]).1;
        let j: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!((j["not_read"].as_u64(), j["result"].as_str()), (Some(2), Some("Not checked")));
        // A limit that is not a number, and limits the wrong way round.
        assert_eq!(entropy(&d, &["hist", &t, "x", "--lsl", "low"]).0, 2);
        assert_eq!(entropy(&d, &["hist", &t, "x", "--lsl", "9", "--usl", "1"]).0, 2);
        // Limits of checks.toml are used when none is given.
        put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.x]\nleast = 2.5\nmost = 8.0\n");
        let (code, out, err) = entropy(&d, &["hist", &t, "x"]);
        assert_eq!(code, 3, "{out}{err}");
        assert!(out.contains("Limits from") && out.contains("FAIL."), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }
}
