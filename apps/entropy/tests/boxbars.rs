//! Jobs 38 and 39: the box plot and the bar chart. The quartiles, whiskers, outliers and means are worked out by hand in the
//! comments, from the sorted values with type 7 (rank 1 + (n - 1) p). A second test holds them against Python's own
//! `statistics` module on the test computer. Then harsh input: words, all empty, one value, ten thousand categories, a million values,
//! a cut file, a planted outlier, and the commands `entropy box` and `entropy bars`.

use entropy::bars::{Order, bars};
use entropy::boxplot::{METHOD, boxplot, one};
use entropy::sheet::Sheet;

/// Thirty rows of four machines, in the order C, A, D, B in which they first come. A holds 6 7 15 36 39 40 41 42 43 47 49
/// and one cell "abc"; B holds 1 to 9 and 100; C holds -50 10 10 10 11 12; D has one row with no number. One row has the
/// number 5 and no machine.
const MACHINES: &str = "machine,thickness (mm)\nC,-50\nA,6\nD,\nB,1\nC,10\nA,7\nB,2\nC,10\nA,15\nB,3\nC,10\nA,36\nB,4\nC,11\nA,39\nB,5\nC,12\nA,40\nB,6\n,5\nA,41\nB,7\nA,abc\nA,42\nB,8\nA,43\nB,9\nA,47\nB,100\nA,49\n";

fn sheet(text: &str) -> Sheet {
    Sheet::read(text.as_bytes()).unwrap()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-12 * b.abs().max(1.), "{a} is not {b}");
}

#[test]
fn quartiles_whiskers_and_outliers_by_hand() {
    // n 11, ranks 1 + 10 p: Q1 at rank 3.5, between 15 and 36: 25.5. The median at rank 6: 40. Q3 at rank 8.5: 42.5.
    // IQR 17, fences 0 and 68: no outlier, the whiskers end at the least and the most value.
    let a = one("A", &[49., 6., 7., 15., 36., 39., 40., 41., 42., 43., 47.]).unwrap();
    assert_eq!((a.n, a.min, a.max, a.low, a.high), (11, 6., 49., 6., 49.));
    near(a.q1, 25.5);
    near(a.median, 40.);
    near(a.q3, 42.5);
    assert!(a.outliers.is_empty());
    near(a.mean, 365. / 11.);
    // n 10, ranks 1 + 9 p: Q1 at rank 3.25, 3 + 0.25 = 3.25. The median at rank 5.5: 5.5. Q3 at rank 7.75: 7.75. IQR 4.5,
    // fences -3.5 and 14.5: 100 is an outlier, and the upper whisker stops at 9. The sum is 145.
    let b = one("B", &[1., 2., 3., 4., 5., 6., 7., 8., 9., 100.]).unwrap();
    near(b.q1, 3.25);
    near(b.median, 5.5);
    near(b.q3, 7.75);
    assert_eq!((b.low, b.high, b.outliers.clone()), (1., 9., vec![100.]));
    near(b.mean, 14.5);
    // Ties and an outlier on each side. Sorted -50 10 10 10 11 12, ranks 1 + 5 p: Q1 at rank 2.25, 10. The median at rank
    // 3.5, 10. Q3 at rank 4.75, 10 + 0.75 x 1 = 10.75. IQR 0.75, fences 8.875 and 11.875: -50 and 12 are outliers, and the
    // whiskers end at 10 and 11. The sum is 3.
    let c = one("C", &[10., -50., 10., 12., 10., 11.]).unwrap();
    near(c.q1, 10.);
    near(c.median, 10.);
    near(c.q3, 10.75);
    assert_eq!((c.low, c.high, c.outliers.clone()), (10., 11., vec![-50., 12.]));
    near(c.mean, 0.5);
    // What is not finite is left out, and nothing is no box.
    assert_eq!(one("x", &[f64::NAN, 1., f64::INFINITY, 2.]).map(|b| b.n), Some(2));
    assert!(one("x", &[f64::NAN]).is_none());
}

/// The outliers of the box plot are the ones that `entropy outliers` finds with its default rule: the same quartiles, the
/// same fences.
#[test]
fn the_outliers_are_those_of_the_iqr_rule() {
    let v = [10., -50., 10., 12., 10., 11., 10.5, 10.2, 10.4, 9.9];
    let b = one("v", &v).unwrap();
    let found = entropy::tidy::find(&v, &entropy::tidy::Rule::Iqr(1.5)).unwrap();
    let mut theirs: Vec<f64> = found.out.iter().map(|i| v[*i]).collect();
    theirs.sort_by(f64::total_cmp);
    assert_eq!(b.outliers, theirs);
    assert!(METHOD.contains("type 7") && METHOD.contains("1.5 x IQR"), "{METHOD}");
}

#[test]
fn one_box_for_each_machine_with_what_was_left_out_counted() {
    let s = sheet(MACHINES);
    let p = boxplot(&s, 1, Some(0)).unwrap();
    assert_eq!((p.column.as_str(), p.unit.as_str(), p.by.as_deref()), ("thickness", "mm", Some("machine")));
    // The order in which the machines first come. D has no number, so it has no box, and is named.
    assert_eq!(p.boxes.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["C", "A", "B"]);
    assert_eq!(p.empty_groups, ["D"]);
    assert_eq!(p.boxes.iter().map(|b| b.n).collect::<Vec<_>>(), [6, 11, 10]);
    near(p.boxes[1].q1, 25.5);
    near(p.boxes[2].q3, 7.75);
    assert_eq!(p.boxes[0].outliers, [-50., 12.]);
    // "abc" was not read, D's cell is empty, and the 5 has no machine.
    assert_eq!((p.rows, p.not_read, p.empty, p.no_group, p.left_out()), (30, 1, 1, 1, 3));
    assert_eq!(p.exit(), 5);
    let text = p.text();
    for want in [METHOD, "thickness (mm) by machine", "Q1 25.5", "median 40", "Q3 42.5", "outliers -50, 12", "1 cell was not a number and was not read", "1 cell was empty", "1 row has a number and no machine", "D has no number, so it has no box"] {
        assert!(text.contains(want), "{want}:\n{text}");
    }
    // Each box is drawn in signs as well: the ends of the whiskers, the box and the median.
    assert!(text.lines().any(|l| l.contains('[') && l.contains(']') && l.contains('#') && l.contains('o')), "{text}");
}

#[test]
fn one_box_for_the_whole_column() {
    // All 28 numbers. Sorted: -50 1 2 3 4 5 5 6 6 7 7 8 9 10 10 10 11 12 15 36 39 40 41 42 43 47 49 100. Ranks 1 + 27 p:
    // Q1 at rank 7.75, 5 + 0.75 x 1 = 5.75. The median at rank 14.5, 10. Q3 at rank 21.25, 39 + 0.25 = 39.25. IQR 33.5,
    // fences -44.5 and 89.5: -50 and 100 are outliers, the whiskers end at 1 and 49. The sum is 3 + 365 + 145 + 5 = 518.
    let p = boxplot(&sheet(MACHINES), 1, None).unwrap();
    assert_eq!(p.boxes.len(), 1);
    let b = &p.boxes[0];
    assert_eq!((b.name.as_str(), b.n, b.low, b.high, b.outliers.clone()), ("thickness", 28, 1., 49., vec![-50., 100.]));
    near(b.q1, 5.75);
    near(b.median, 10.);
    near(b.q3, 39.25);
    near(b.mean, 18.5);
    // The row with no machine is in it, so only the two cells that are no number are left out.
    assert_eq!((p.no_group, p.left_out()), (0, 2));
    let j = p.to_json();
    assert_eq!(j["boxes"][0]["q1"], 5.75);
    assert_eq!(j["boxes"][0]["outliers"], serde_json::json!([-50., 100.]));
    assert_eq!((j["not_read"].as_u64(), j["empty"].as_u64()), (Some(1), Some(1)));
    assert!(j["method"].as_str().is_some_and(|m| m == METHOD));
}

/// A wrong value that is planted among the others must stand out: 9 typed as 900 in machine B.
#[test]
fn a_planted_wrong_value_is_an_outlier_and_the_whisker_stops_before_it() {
    let p = boxplot(&sheet(&MACHINES.replace("B,9\n", "B,900\n")), 1, Some(0)).unwrap();
    let b = p.boxes.iter().find(|b| b.name == "B").unwrap();
    assert_eq!((b.high, b.outliers.clone()), (8., vec![100., 900.]), "{b:?}");
    assert!(p.text().contains("outliers 100, 900"), "{}", p.text());
}

#[test]
fn every_failure_has_words() {
    let s = sheet(MACHINES);
    let said = |r: Result<entropy::boxplot::BoxPlot, String>| r.expect_err("no box plot");
    // A column of words.
    let e = said(boxplot(&s, 0, None));
    assert!(e.contains("machine holds words") && e.contains("column of numbers"), "{e}");
    // No number at all.
    let e = said(boxplot(&sheet("id,x\n1,\n2,NA\n3,\n"), 1, None));
    assert!(e.contains("x has no numbers") && e.contains("3 cells"), "{e}");
    // One number only.
    let e = said(boxplot(&sheet("id,x\n1,\n2,7.5\n3,\n"), 1, None));
    assert!(e.contains("only one number") && e.contains("row 2") && e.contains("at least two"), "{e}");
    // Its own groups.
    let e = said(boxplot(&s, 1, Some(1)));
    assert!(e.contains("itself"), "{e}");
    // Ten thousand groups.
    let many: String = std::iter::once("id,v\n".to_string()).chain((0..10_000).map(|i| format!("k{i},{}\n", i % 7))).collect();
    let e = said(boxplot(&sheet(&many), 1, Some(0)));
    assert!(e.contains("id has 10000 different values") && e.contains("at most 40"), "{e}");
    // A group of one value is drawn as a line, and said.
    let p = boxplot(&sheet("g,x\na,1\na,2\na,3\nb,5\n"), 1, Some(0)).unwrap();
    assert!(p.notes.iter().any(|n| n.contains("b has one value")), "{:?}", p.notes);
}

#[test]
fn a_file_that_was_not_read_whole_is_never_a_clean_answer() {
    // A line with too many cells, and a file whose last number has no line end after it.
    for (text, why) in [(format!("{MACHINES}A,1,2\n"), "not read"), (MACHINES.trim_end().to_string(), "line end")] {
        let s = sheet(&text);
        let p = boxplot(&s, 1, None).unwrap();
        assert!(p.not_whole && p.exit() == 5, "{why}");
        assert!(p.notes.iter().any(|n| n.contains(why)), "{why}: {:?}", p.notes);
        let b = bars(&s, 0, Some(1), Order::Largest).unwrap();
        assert!(b.not_whole && b.exit() == 5, "{why}");
        assert!(b.notes.iter().any(|n| n.contains(why)), "{why}: {:?}", b.notes);
    }
    // The same file read whole and without gaps says 0.
    let p = boxplot(&sheet("x\n1\n2\n3\n4\n"), 0, None).unwrap();
    assert_eq!((p.exit(), p.left_out()), (0, 0));
}

#[test]
fn a_million_values() {
    // 0 to 999999: Q1 at rank 1 + 999999 / 4 = 250000.75, which is 249999.75; the median 499999.5; Q3 749999.25.
    let text: String = std::iter::once("x\n".to_string()).chain((0..1_000_000u64).map(|i| format!("{}\n", (i * 7919) % 1_000_000))).collect();
    let p = boxplot(&sheet(&text), 0, None).unwrap();
    let b = &p.boxes[0];
    near(b.q1, 249_999.75);
    near(b.median, 499_999.5);
    near(b.q3, 749_999.25);
    assert!(b.outliers.is_empty());
    assert_eq!(b.n, 1_000_000);
}

#[test]
fn counts_of_each_machine_in_the_order_asked() {
    let s = sheet(MACHINES);
    let names = |o: Order| bars(&s, 0, None, o).unwrap().bars.iter().map(|b| (b.name.clone(), b.rows)).collect::<Vec<_>>();
    let pair = |v: &[(&str, usize)]| v.iter().map(|(a, b)| (a.to_string(), *b)).collect::<Vec<_>>();
    assert_eq!(names(Order::Largest), pair(&[("A", 12), ("B", 10), ("C", 6), ("D", 1)]));
    assert_eq!(names(Order::Smallest), pair(&[("D", 1), ("C", 6), ("B", 10), ("A", 12)]));
    assert_eq!(names(Order::Name), pair(&[("A", 12), ("B", 10), ("C", 6), ("D", 1)]));
    assert_eq!(names(Order::File), pair(&[("C", 6), ("A", 12), ("D", 1), ("B", 10)]));
    let b = bars(&s, 0, None, Order::Largest).unwrap();
    // The row with the 5 has no machine.
    assert_eq!((b.rows, b.no_category, b.left_out(), b.exit()), (30, 1, 1, 5));
    let text = b.text();
    for want in ["Rows for each machine, largest first", "A", "12 (41.4 %)", "1 row has no machine"] {
        assert!(text.contains(want), "{want}:\n{text}");
    }
    assert!(text.lines().any(|l| l.starts_with("  A") && l.contains('#')), "{text}");
}

#[test]
fn the_mean_of_each_machine_with_its_count() {
    let s = sheet(MACHINES);
    let b = bars(&s, 0, Some(1), Order::Largest).unwrap();
    // A: 365 / 11 from 11 of its 12 rows ("abc" is no number). B: 145 / 10. C: 3 / 6. D: no number, so it stands last.
    let got: Vec<(&str, usize, usize)> = b.bars.iter().map(|x| (x.name.as_str(), x.n, x.rows)).collect();
    assert_eq!(got, [("A", 11, 12), ("B", 10, 10), ("C", 6, 6), ("D", 0, 1)]);
    near(b.bars[0].mean.unwrap(), 365. / 11.);
    near(b.bars[1].mean.unwrap(), 14.5);
    near(b.bars[2].mean.unwrap(), 0.5);
    assert_eq!(b.bars[3].mean, None);
    assert_eq!((b.no_category, b.no_number, b.left_out()), (1, 2, 3));
    let small: Vec<String> = bars(&s, 0, Some(1), Order::Smallest).unwrap().bars.into_iter().map(|x| x.name).collect();
    assert_eq!(small, ["C", "B", "A", "D"], "no number stands last either way");
    let text = b.text();
    for want in ["Mean of thickness (mm) for each machine, largest first", "33.18182", "n 11 of 12 rows", "D", "no number", "2 rows with a machine have no number in thickness", "1 row has no machine"] {
        assert!(text.contains(want), "{want}:\n{text}");
    }
    let j = b.to_json();
    assert_eq!(j["bars"][1]["mean"], 14.5);
    assert_eq!(j["bars"][3]["mean"], serde_json::Value::Null);
    assert_eq!(j["order"], "largest");
}

#[test]
fn a_column_of_numbers_is_a_category_of_codes() {
    // SECOM writes pass as -1 and fail as 1.
    let s = sheet("result,x\n-1,1\n1,2\n-1,3\n-1,4\n,5\n");
    let b = bars(&s, 0, None, Order::Name).unwrap();
    assert_eq!(b.bars.iter().map(|x| (x.name.as_str(), x.rows)).collect::<Vec<_>>(), [("-1", 3), ("1", 1)]);
    assert_eq!(b.no_category, 1);
    let b = bars(&s, 0, Some(1), Order::Largest).unwrap();
    assert_eq!(b.bars.iter().map(|x| x.mean).collect::<Vec<_>>(), [Some(8. / 3.), Some(2.)]);
    // And groups of a box plot.
    let p = boxplot(&s, 1, Some(0)).unwrap();
    assert_eq!(p.boxes.iter().map(|b| (b.name.as_str(), b.n)).collect::<Vec<_>>(), [("-1", 3), ("1", 1)]);
    // 0.1 + 0.2 and 0.3 are two values, and each is named so that it can be told apart.
    let s = sheet("c,x\n0.30000000000000004,1\n0.3,2\n");
    assert_eq!(bars(&s, 0, None, Order::Name).unwrap().bars.len(), 2);
}

#[test]
fn every_failure_of_the_bars_has_words() {
    let s = sheet(MACHINES);
    let said = |r: Result<entropy::bars::Bars, String>| r.expect_err("no bars");
    let e = said(bars(&s, 1, Some(0), Order::Largest));
    assert!(e.contains("machine holds words, so it has no mean"), "{e}");
    let e = said(bars(&s, 1, Some(1), Order::Largest));
    assert!(e.contains("itself"), "{e}");
    let many: String = std::iter::once("id,v\n".to_string()).chain((0..10_000).map(|i| format!("k{i},{}\n", i % 7))).collect();
    let e = said(bars(&sheet(&many), 0, None, Order::Largest));
    assert!(e.contains("id has 10000 different values") && e.contains("at most 100") && e.contains("Histogram"), "{e}");
    // A column of numbers that is a measurement, not a code.
    let e = said(bars(&sheet(&"x\n".to_string().add_rows(10_000)), 0, None, Order::Largest));
    assert!(e.contains("x has 10000 different values"), "{e}");
    let e = said(bars(&sheet("c,x\n,1\n,2\n"), 0, None, Order::Largest));
    assert!(e.contains("c is empty in every row"), "{e}");
    let e = said(bars(&sheet("c,x,y\na,,1\nb,NA,2\n"), 0, Some(1), Order::Largest));
    assert!(e.contains("x has no number in any row with a c"), "{e}");
    // One category only: a chart of one bar, and said.
    let b = bars(&sheet("c,x\na,1\na,2\n"), 0, None, Order::Largest).unwrap();
    assert!(b.notes.iter().any(|n| n.contains("one category")), "{:?}", b.notes);
    assert!(Order::parse("largest") == Ok(Order::Largest) && Order::parse("file") == Ok(Order::File));
    let e = Order::parse("biggest").unwrap_err();
    assert!(e.contains("largest, smallest, name or file"), "{e}");
}

trait Rows {
    fn add_rows(self, n: usize) -> String;
}

impl Rows for String {
    /// The numbers 1 to n, one to a row.
    fn add_rows(mut self, n: usize) -> String {
        (1..=n).for_each(|i| self += &format!("{i}.5\n"));
        self
    }
}

/// Python's `statistics.quantiles` with the inclusive method is type 7, written by others. On the test computer it works out the
/// quartiles, fences, whiskers and means of 14 columns, and they must be ours to 12 digits. Ignored where Python is not.
#[test]
#[ignore = "needs python3, as on the test computer: cargo test -p entropy --test boxbars -- --include-ignored"]
fn the_same_numbers_as_python() {
    let dir = std::env::temp_dir().join(format!("entropy-boxbars-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Columns of 2 to 1001 values with ties, negatives and far values, from a fixed sequence.
    let mut x: u64 = 12345;
    let mut next = || { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) as f64 / 2f64.powi(31) };
    let mut columns: Vec<Vec<f64>> = vec![];
    for n in [2usize, 3, 4, 5, 7, 10, 11, 28, 50, 99, 100, 101, 500, 1001] {
        columns.push((0..n).map(|i| { let u = next(); if i % 13 == 5 { (u * 1000.).round() - 500. } else if i % 4 == 0 { (u * 10.).round() } else { u * 3. - 1. } }).collect());
    }
    let file = dir.join("columns.txt");
    std::fs::write(&file, columns.iter().map(|c| c.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\n")).unwrap();
    let py = "import sys, statistics as st\nfor line in open(sys.argv[1]):\n    d = [float(x) for x in line.split(',')]\n    q1, m, q3 = st.quantiles(d, n=4, method='inclusive')\n    lo, hi = q1 - 1.5 * (q3 - q1), q3 + 1.5 * (q3 - q1)\n    inside = [x for x in d if lo <= x <= hi]\n    out = sorted(x for x in d if x < lo or x > hi)\n    print(repr(q1), repr(st.median(d)), repr(q3), repr(min(inside)), repr(max(inside)), len(out), repr(st.fmean(d)))\n";
    let o = std::process::Command::new("python3").args(["-I", "-c", py]).arg(&file).output().expect("python3 runs");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let theirs = String::from_utf8(o.stdout).unwrap();
    let mut seen = 0;
    for (c, line) in columns.iter().zip(theirs.lines()) {
        let t: Vec<f64> = line.split(' ').map(|v| v.parse().unwrap()).collect();
        let b = one("c", c).unwrap();
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.);
        let ours = [b.q1, b.median, b.q3, b.low, b.high, b.outliers.len() as f64, b.mean];
        assert!(ours.iter().zip(&t).all(|(a, b)| close(*a, *b)), "n {}: ours {ours:?}, Python {t:?}", c.len());
        seen += 1;
    }
    assert_eq!(seen, columns.len());
    // The means of the bars, by group, against Python as well.
    let s = sheet(MACHINES);
    let b = bars(&s, 0, Some(1), Order::Name).unwrap();
    let py = "import statistics as st\nprint(repr(st.fmean([6,7,15,36,39,40,41,42,43,47,49])), repr(st.fmean([1,2,3,4,5,6,7,8,9,100])), repr(st.fmean([-50,10,10,10,11,12])))";
    let o = std::process::Command::new("python3").args(["-I", "-c", py]).output().unwrap();
    let t: Vec<f64> = String::from_utf8(o.stdout).unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect();
    assert_eq!(b.bars.iter().take(3).map(|x| x.mean.unwrap()).collect::<Vec<_>>(), t);
    let _ = std::fs::remove_dir_all(dir);
}

/// Third review: the box plot, the bar chart and Compare groups agree. None, NA, null, - and ? in a column of words are
/// categories of their own, and the charts say so. Only an empty cell is no category.
#[test]
fn na_and_its_kin_are_categories_of_their_own_and_said() {
    let s = sheet("machine,v\nA,1\nNA,2\n-,3\nA,4\nNone,5\n?,6\n,7\n");
    let want = ["A", "NA", "-", "None", "?"];
    let b = bars(&s, 0, None, Order::File).unwrap();
    assert_eq!(b.bars.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), want);
    assert_eq!((b.no_category, b.exit()), (1, 5));
    let p = boxplot(&s, 1, Some(0)).unwrap();
    assert_eq!(p.boxes.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), want);
    assert_eq!((p.no_group, p.exit()), (1, 5));
    assert_eq!(entropy::groups::split(&s, 0, 1).iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), want);
    let said = "NA, -, None and ? are kept as categories of their own, not as empty cells.";
    for notes in [&b.notes, &p.notes] {
        assert!(notes.iter().any(|n| n.contains(said)), "{notes:?}");
    }
    // One such word, and nothing left out: a polarity of + and - ends with 0, and says that - is kept.
    let s = sheet("polarity,v\n+,1\n+,2\n-,3\n-,4\n");
    let b = bars(&s, 0, None, Order::File).unwrap();
    assert_eq!((b.bars.len(), b.exit()), (2, 0));
    assert!(b.notes.iter().any(|n| n.contains("- is kept as a category of its own, not as an empty cell.")), "{:?}", b.notes);
    assert_eq!(boxplot(&s, 1, Some(0)).unwrap().exit(), 0);
    // A word that only holds NA inside it is a category like any other, and nothing is said of it.
    let b = bars(&sheet("machine,v\nNAB,1\nNAB,2\n"), 0, None, Order::Largest).unwrap();
    assert_eq!((b.bars.len(), b.no_category), (1, 0));
    assert!(!b.notes.iter().any(|n| n.contains("kept as")), "{:?}", b.notes);
}

/// Review: a column of dates as the categories is named by its dates, not by the seconds since the first one.
#[test]
fn a_category_of_dates_is_named_by_its_dates() {
    let s = sheet("day,v\n2026-01-01,1\n2026-01-02,2\n2026-01-02,3\n");
    assert!(s.columns[0].dates, "the reader takes the column for dates");
    let b = bars(&s, 0, None, Order::Name).unwrap();
    assert_eq!(b.bars.iter().map(|x| (x.name.as_str(), x.rows)).collect::<Vec<_>>(), [("2026-01-01", 1), ("2026-01-02", 2)]);
    let p = boxplot(&s, 1, Some(0)).unwrap();
    assert_eq!(p.boxes.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["2026-01-01", "2026-01-02"]);
}

/// Review: past twenty outliers, the words name the lowest and the highest, so the high ones are never hidden.
#[test]
fn the_words_of_a_box_name_the_highest_outliers_too() {
    let mut v: Vec<String> = (0..200).map(|i| format!("{}", 100. + i as f64 * 0.01)).collect();
    v.extend((0..25).map(|i| i.to_string()));
    v.extend(["1000", "1001", "1002"].map(String::from));
    let text = format!("x\n{}\n", v.join("\n"));
    let p = boxplot(&sheet(&text), 0, None).unwrap();
    assert_eq!(p.boxes[0].outliers.len(), 28);
    let line = p.box_line(&p.boxes[0]);
    assert!(line.contains("1000, 1001, 1002"), "{line}");
    assert!(line.contains("0, 1, 2"), "{line}");
}

/// Review: in the signs, an outlier that falls on the box or on a whisker is moved out beside it, not dropped. Machine C has
/// two outliers, -50 and 12, and 12 lands on the left end of its box.
#[test]
fn every_outlier_has_its_sign() {
    let p = boxplot(&sheet(MACHINES), 1, Some(0)).unwrap();
    for b in &p.boxes {
        let line = p.signs(b);
        assert_eq!(line.matches('o').count(), b.outliers.len(), "{}: {line}", b.name);
    }
}

/// Review: a .data file of mostly words is read, as the window reads it. The SQL engine read it before .data was taken as text.
#[test]
fn a_dot_data_file_of_words_is_read() {
    let d = std::env::temp_dir().join(format!("entropy-boxbars-words-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("parts.data");
    std::fs::write(&f, "serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\nA102,S1,ann,pass,3.5\n").unwrap();
    let s = entropy::rules::read(&f).unwrap();
    assert_eq!((s.rows, s.columns.len()), (3, 5));
    assert_eq!(s.columns[4].numbers().unwrap(), [1.5, 2.5, 3.5]);
    let _ = std::fs::remove_dir_all(d);
}

/// Second review: Compare groups keeps a group that is called None, NA or -, as it did before the charts came. Such a word is
/// often a level of its own: an additive of None, a polarity of + and -. An empty cell is still no group.
#[test]
fn compare_groups_keeps_a_group_named_none_or_minus() {
    let mut lost = vec![];
    for (a, b) in [("None", "Zinc"), ("+", "-"), ("NA", "B"), ("?", "B"), ("null", "B"), ("N/A", "B"), ("--", "B")] {
        let got = entropy::groups::split(&sheet(&format!("g,v\n{b},1\n{b},2\n{a},3\n{a},4\n,9\n")), 0, 1);
        if got != [(b.to_string(), vec![1., 2.]), (a.to_string(), vec![3., 4.])] {
            lost.push(format!("{a} and {b}: {got:?}"));
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

/// A workbook of one sheet. "d:46023" is a day, "n:5" a number, anything else is words.
fn xlsx(rows: &[&[&str]]) -> Vec<u8> {
    use std::io::Write;
    let rels = |b: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{b}</Relationships>");
    let cells = |y: usize, r: &[&str]| r.iter().enumerate().map(|(x, s)| {
        let at = format!("{}{}", entropy::workbook::letters(x), y + 1);
        match s.split_once(':') {
            Some(("d", v)) => format!("<c r=\"{at}\" s=\"1\"><v>{v}</v></c>"),
            Some(("n", v)) => format!("<c r=\"{at}\"><v>{v}</v></c>"),
            _ => format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{s}</t></is></c>"),
        }
    }).collect::<String>();
    let data: String = rows.iter().enumerate().map(|(y, r)| format!("<row r=\"{}\">{}</row>", y + 1, cells(y, r))).collect();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [
        ("_rels/.rels", rels("<Relationship Id=\"a\" Type=\"http://x/officeDocument\" Target=\"xl/workbook.xml\"/>")),
        ("xl/workbook.xml", "<workbook xmlns:r=\"r\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"s1\"/></sheets></workbook>".into()),
        ("xl/_rels/workbook.xml.rels", rels("<Relationship Id=\"s1\" Type=\"http://x/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"st\" Type=\"http://x/styles\" Target=\"/xl/styles.xml\"/>")),
        ("xl/styles.xml", "<styleSheet><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/></cellXfs></styleSheet>".into()),
        ("xl/worksheets/sheet1.xml", format!("<worksheet><sheetData>{data}</sheetData></worksheet>")),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// Second review: an Excel column of dates names its bars, boxes and groups by its dates. The window reads a workbook with
/// lists::table. Here two columns have the same header, and each keeps its own dates. 46023 is 1 January 2026.
#[test]
fn an_excel_column_of_dates_is_named_by_its_dates() {
    let bytes = xlsx(&[
        &["date", "date", "at", "v"],
        &["d:46023", "d:46054", "d:46023.3541666667", "n:1"],
        &["d:46024", "d:46054", "d:46023.3541666667", "n:2"],
        &["d:46024", "d:46055", "d:46023.5", "n:3"],
    ]);
    let book = entropy::workbook::Book::read("w.xlsx", &bytes).unwrap();
    let s = entropy::lists::table(&book.pages[0]);
    assert!(s.columns[..3].iter().all(|c| c.dates), "three columns of dates");
    let names = |at: usize| bars(&s, at, None, Order::Name).unwrap().bars.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(0), ["2026-01-01", "2026-01-02"]);
    assert_eq!(names(1), ["2026-02-01", "2026-02-02"]);
    assert_eq!(names(2), ["2026-01-01T08:30:00", "2026-01-01T12:00:00"]);
    assert_eq!(entropy::groups::split(&s, 1, 3).iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["2026-02-01", "2026-02-02"]);
    assert_eq!(boxplot(&s, 3, Some(0)).unwrap().boxes.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["2026-01-01", "2026-01-02"]);
}

/// Second review: an outlier beside a box that sits at the end of the drawing has its sign too. Ten values are 10, so the
/// box is at 10, next to one end of the line, with one outlier beyond it.
#[test]
fn an_outlier_beside_a_box_at_the_end_of_the_drawing_has_its_sign() {
    for (low, high) in [("9", "1000"), ("-1000", "11")] {
        let p = boxplot(&sheet(&format!("x\n{low}\n{}{high}\n", "10\n".repeat(10))), 0, None).unwrap();
        assert_eq!(p.boxes[0].outliers.len(), 2);
        let line = p.signs(&p.boxes[0]);
        assert_eq!(line.matches('o').count(), 2, "{low} and {high}: {line}");
    }
}

mod command {
    use super::MACHINES;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("entropy-boxbars-{name}-{}", std::process::id()));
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
    fn box_prints_each_box_with_its_method() {
        let d = folder("box");
        let t = put(&d, "m.csv", MACHINES);
        let (code, out, err) = entropy(&d, &["box", &t, "thickness", "--by", "machine"]);
        assert_eq!(code, 5, "cells were left out: {out}{err}");
        for want in [entropy::boxplot::METHOD, "Q1 25.5", "median 40", "outliers -50, 12", "1 row has a number and no machine"] {
            assert!(out.contains(want), "{want}: {out}");
        }
        let (code, out, _) = entropy(&d, &["box", &t, "thickness", "--json"]);
        assert_eq!(code, 5);
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!((j["boxes"][0]["q1"].as_f64(), j["boxes"][0]["n"].as_u64()), (Some(5.75), Some(28)));
        let w = put(&d, "w.csv", "x\n1\n2\n3\n4\n");
        assert_eq!(entropy(&d, &["box", &w, "x"]).0, 0, "nothing was left out");
        // Failures say what is wrong, and end with 2.
        for (args, want) in [(vec!["box", &t, "machine"], "holds words"), (vec!["box", &t, "nope"], "no column nope"), (vec!["box", &t, "thickness", "--by", "nope"], "no column nope"), (vec!["box", &t, "thickness", "--by", "thickness"], "itself")] {
            let (code, _, err) = entropy(&d, &args);
            assert_eq!(code, 2, "{args:?}");
            assert!(err.contains(want), "{want}: {err}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// The UCI data sets end in .data: numbers with spaces between them and no names. The command line sent them to the SQL
    /// engine, which took the spaces for part of one column and the first line for its name; the window read them right.
    #[test]
    fn a_dot_data_file_is_read_as_the_window_reads_it() {
        let d = folder("dotdata");
        let t = put(&d, "runs.data", "3030.93 2564 1\n3095.78 2465.14 -1\nNaN 2559.94 -1\n2988.72 2479.9 1\n");
        let (code, out, err) = entropy(&d, &["box", &t, "Column 1"]);
        assert_eq!(code, 5, "one cell is NaN: {out}{err}");
        assert!(out.contains("Box plot of Column 1: 3 numbers of 4 rows") && out.contains("1 cell was empty"), "{out}{err}");
        let (code, out, err) = entropy(&d, &["bars", &t, "Column 3", "--mean", "Column 2"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("Mean of Column 2 for each Column 3"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Review: `entropy box` reads a table of mostly words (serial, station, operator, result, value), as `entropy bars` and
    /// the window do. That is the usual shape of one box for each station.
    #[test]
    fn box_reads_a_table_of_mostly_words() {
        let d = folder("boxwords");
        let t = put(&d, "parts.csv", "serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\nA102,S1,ann,pass,3.5\n");
        let (code, out, err) = entropy(&d, &["box", &t, "value", "--by", "station"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("Box plot of value by station: 2 boxes, 3 numbers of 3 rows"), "{out}");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Second review: a table of mostly words that is cut or damaged never gives a clean box plot or bar chart. Each file
    /// says what is wrong and ends with 5. The reader of lists reads these, not the reader of measurements.
    #[test]
    fn a_cut_or_damaged_table_of_words_is_never_a_clean_answer() {
        let d = folder("cutwords");
        let top = "serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\n";
        let mut clean = vec![];
        for (name, rest, why) in [
            ("number", "A102,S1,ann,pass,3", "without a line end"),
            ("word", "A102,S1,ann,pa", "without a line end"),
            ("quote", "A102,S1,ann,pass,3.5\nA103,S2,\"bob,fail,4.5\nA104,S1,ann,pass,5.5\n", "inside a quoted cell"),
            ("short", "A102,S1\nA103,S2,bob,pass,4.5\n", "another number of cells"),
            ("long", "A102,S1,ann,pass,3,5\nA103,S2,bob,pass,4.5\n", "another number of cells"),
        ] {
            let t = put(&d, &format!("{name}.csv"), &format!("{top}{rest}"));
            for args in [vec!["box", &t, "value", "--by", "station"], vec!["bars", &t, "station"]] {
                let (code, out, err) = entropy(&d, &args);
                if code != 5 || !out.contains(why) {
                    clean.push(format!("{name} {}: exit {code}, {:?}", args[0], out.lines().last().unwrap_or(&err)));
                }
            }
        }
        assert!(clean.is_empty(), "{clean:#?}");
        // Whole files stay clean: Windows line ends, and an empty cell more at the end of a line.
        for (name, text) in [("crlf", format!("{top}A102,S1,ann,pass,3.5\n").replace('\n', "\r\n")), ("comma", format!("{top}A102,S1,ann,pass,3.5,\n"))] {
            let t = put(&d, &format!("{name}.csv"), &text);
            let (code, out, err) = entropy(&d, &["box", &t, "value", "--by", "station"]);
            assert_eq!(code, 0, "{name}: {out}{err}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Third review: a table of mostly words that is cut or damaged says so on every command that answers for it, not only
    /// on the box plot and the bar chart. A .data file of words is read by the reader of lists.
    #[test]
    fn a_cut_or_damaged_table_of_words_is_never_judged() {
        let d = folder("judged");
        std::fs::write(d.join(entropy::rules::FILE), "[[table]]\nfiles = \"*.data\"\n[table.column.value]\nleast = 0\nmost = 10\n").unwrap();
        let head = "serial,station,operator,result,note,value,temp\n";
        let rows: String = (0..32).map(|i| format!("A{i},S{},ann,{},ok,{},{}\n", 1 + i % 2, if i % 8 == 0 { "fail" } else { "pass" }, 1.5 + (i % 7) as f64 * 0.5, 20 + i % 5)).collect();
        let commands: [&[&str]; 12] = [
            &["capability", "", "value", "--least", "0", "--most", "10"],
            &["normality", "", "value"],
            &["mean", "", "value", "--target", "3"],
            &["control", "", "value"],
            &["percentile", "", "value"],
            &["correlate", "", "value", "temp"],
            &["fitcheck", "", "temp", "value", "--r2", "0", "--residual", "100"],
            &["hist", "", "value", "--lsl", "0", "--usl", "10"],
            &["check", ""],
            &["learn", "", "--tell", "result"],
            &["yield", "", "--serial", "serial", "--result", "result"],
            &["tolerance", "", "value", "--coverage", "0.95", "--confidence", "0.95"],
        ];
        let run = |name: &str, text: String| {
            let t = put(&d, name, &text);
            commands.map(|c| {
                let args: Vec<&str> = c.iter().map(|a| if a.is_empty() { t.as_str() } else { *a }).collect();
                let (code, out, err) = entropy(&d, &args);
                (c[0], code, format!("{out}{err}"))
            })
        };
        let mut clean = vec![];
        for (name, rest, why) in [
            ("cut", "A32,S1,ann,pass,ok,3.5,2", "without a line end"),
            ("quote", "A32,S1,ann,pass,\"ok,3.5,20\n", "inside a quoted cell"),
            ("short", "A32,S1\nA33,S2,bob,pass,ok,3.5,20\n", "another number of cells"),
        ] {
            for (command, code, said) in run(&format!("{name}.data"), format!("{head}{rows}{rest}")) {
                if code != 5 || !said.contains(why) {
                    clean.push(format!("{name} {command}: exit {code}, {:?}", said.lines().last()));
                }
            }
        }
        assert!(clean.is_empty(), "{clean:#?}");
        // The whole file is judged as before.
        for (command, code, said) in run("whole.data", format!("{head}{rows}")) {
            assert!(code == 0 || code == 1, "{command}: exit {code}, {said}");
            assert!(!said.contains("may not be whole"), "{command}: {said}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn bars_print_counts_or_means_in_the_order_asked() {
        let d = folder("bars");
        let t = put(&d, "m.csv", MACHINES);
        let (code, out, err) = entropy(&d, &["bars", &t, "machine"]);
        assert_eq!(code, 5, "{out}{err}");
        assert!(out.contains("Rows for each machine, largest first") && out.find("  A").unwrap() < out.find("  B").unwrap(), "{out}");
        let (code, out, _) = entropy(&d, &["bars", &t, "machine", "--mean", "thickness", "--sort", "name", "--json"]);
        assert_eq!(code, 5);
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["bars"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect::<Vec<_>>(), ["A", "B", "C", "D"]);
        assert_eq!(j["bars"][1]["mean"], 14.5);
        let (code, out, _) = entropy(&d, &["bars", &t, "machine", "--mean", "thickness", "--sort", "file"]);
        assert_eq!(code, 5);
        assert!(out.contains("Mean of thickness (mm) for each machine, as in the file"), "{out}");
        let w = put(&d, "w.csv", "c,x\na,1\nb,2\na,3\n");
        assert_eq!(entropy(&d, &["bars", &w, "c"]).0, 0, "every row is in a bar");
        for (args, want) in [(vec!["bars", &t, "machine", "--sort", "biggest"], "largest, smallest, name or file"), (vec!["bars", &t, "machine", "--mean", "machine"], "itself"), (vec!["bars", &t, "thickness", "--mean", "machine"], "holds words")] {
            let (code, _, err) = entropy(&d, &args);
            assert_eq!(code, 2, "{args:?}");
            assert!(err.contains(want), "{want}: {err}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
