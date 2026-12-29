//! Rows 28, 33, 34, 36, 41, 42, 58, 62, 86, 90, 105 and 121. Each test starts at a file and runs the command a person runs.
//! The expected numbers were worked out apart from Entropy, with python3 (math, statistics; the t tail by Simpson's rule).
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

fn column(name: &str, v: &[i32]) -> String {
    format!("{name}\n{}\n", v.iter().map(i32::to_string).collect::<Vec<_>>().join("\n"))
}

fn lines(path: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.starts_with('#')).map(str::to_string).collect()
}

/// Solder: A, B, D pass first, C fails and passes a retest: 3 of 4. Test: B fails: 3 of 4. RTY 0.75 x 0.75 = 56.25 %.
#[test]
fn row_121_rolled_throughput_yield() {
    let d = folder("j121");
    let f = put(&d, "t.csv", "serial,step,result\nA,solder,pass\nB,solder,pass\nC,solder,fail\nD,solder,pass\nC,solder,pass\nA,test,pass\nB,test,fail\nC,test,pass\nD,test,pass\n");
    let (code, o, e) = entropy(&d, &["rty", &f, "--step", "step", "--serial", "serial", "--result", "result"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("first pass 75 % (3 of 4)") && o.contains("Rolled throughput yield 56.25 % over 2 steps."), "{o}");
    let f = put(&d, "b.csv", "serial,step,result\nA,solder,pass\nB,solder,\n");
    let (code, o, _) = entropy(&d, &["rty", &f, "--step", "step", "--serial", "serial", "--result", "result"]);
    assert!(code == 5 && !o.contains("Rolled"), "{code} {o}");
}

/// splitmix64 with seed 7 orders 8 runs as 1,4,5,2,6,0,3,7 (worked out in python3).
#[test]
fn row_90_randomised_run_sheet() {
    let d = folder("j90");
    let (code, o, e) = entropy(&d, &["runsheet", "temp=lo,hi", "time=5,10", "--replicates", "2", "--seed", "7", "--to", "r.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d.join("r.csv")), [
        "run,standard_order,replicate,temp,time", "1,2,1,hi,5", "2,1,2,lo,5", "3,2,2,hi,5", "4,3,1,lo,10",
        "5,3,2,lo,10", "6,1,1,lo,5", "7,4,1,hi,10", "8,4,2,hi,10",
    ]);
    let (code, _, _) = entropy(&d, &["runsheet", "temp=lo,hi", "--seed", "7", "--to", "r.csv"]);
    assert_eq!(code, 2, "a sheet that is there is not written over");
}

/// Seed 3 picks the places 2, 4, 7 and 8 (from 0) of 10, worked out in python3.
#[test]
fn row_33_random_sample() {
    let d = folder("j33");
    let f = put(&d, "s.csv", &column("id", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
    let (code, o, e) = entropy(&d, &["sample", &f, "--n", "4", "--seed", "3", "--to", "out.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(lines(&d.join("out.csv")), ["id", "3", "5", "8", "9"]);
    assert_eq!(entropy(&d, &["sample", &f, "--n", "11", "--seed", "3", "--to", "x.csv"]).0, 2);
}

/// Mean 10, sd / sqrt(6) = 0.0288675, 5 df. Margin 0.1: each one-sided p = 0.0090. Margin 0.02: 0.26.
#[test]
fn row_62_equivalence() {
    let d = folder("j62");
    let f = put(&d, "e.csv", "v\n9.9\n10.1\n10.0\n9.95\n10.05\n10.0\n");
    let (code, o, e) = entropy(&d, &["equivalence", &f, "v", "--target", "10", "--margin", "0.1"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("p = 0.009"), "{o}");
    let (code, o, _) = entropy(&d, &["equivalence", &f, "v", "--target", "10", "--margin", "0.02"]);
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("p = 0.26"), "{o}");
}

/// y is x two rows later: r at lag 2 is 0.6933, the largest (python3).
#[test]
fn row_86_cross_correlation() {
    let d = folder("j86");
    let x = [1, 4, 2, 8, 5, 7, 3, 9, 6, 2, 8, 1];
    let y = [0, 0, 1, 4, 2, 8, 5, 7, 3, 9, 6, 2];
    let body: String = x.iter().zip(y).map(|(x, y)| format!("{x},{y}\n")).collect();
    let f = put(&d, "x.csv", &format!("x,y\n{body}"));
    let (code, o, e) = entropy(&d, &["xcorr", &f, "x", "y"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Largest: r = 0.6933 at lag 2: y follows x by 2 rows."), "{o}");
}

/// For 1..10: r1 = 0.7, r2 = 0.4121.
#[test]
fn row_42_lag_and_autocorrelation_plot() {
    let d = folder("j42");
    let f = put(&d, "a.csv", &column("v", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
    let (code, o, e) = entropy(&d, &["acf", &f, "v", "--svg", "a.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("0.7000") && o.contains("0.4121"), "{o}");
    let svg = std::fs::read_to_string(d.join("a.svg")).unwrap();
    assert!(svg.contains("Lag plot of v") && svg.contains("Autocorrelation of v"), "{svg}");
}

/// Filliben positions for 7 values: intercept 6.142857, slope 3.726732, r 0.9706.
#[test]
fn row_41_probability_plot() {
    let d = folder("j41");
    let f = put(&d, "p.csv", &column("v", &[9, 2, 4, 12, 4, 7, 5]));
    let (code, o, e) = entropy(&d, &["probplot", &f, "v", "--svg", "p.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("value = 6.142857 + 3.726732 x") && o.contains("r = 0.9706"), "{o}");
    assert!(d.join("p.svg").exists());
}

/// Kruskal-Wallis on 1..15 in three groups: H = 12.5, p = 0.0019. Friedman: rank sums 7, 11, 18, Q = 10.333, p = 0.0057.
/// Sign test, 8 up and 1 down: p = 20 / 512 = 0.039.
#[test]
fn row_58_rank_tests() {
    let d = folder("j58");
    let body: String = (1..=15).map(|i| format!("{i},{}\n", ["a", "b", "c"][(i - 1) / 5])).collect();
    let f = put(&d, "k.csv", &format!("v,g\n{body}"));
    let (code, o, e) = entropy(&d, &["ranks", &f, "v", "--by", "g"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("H = 12.5 with 2") && o.contains("p = 0.0019"), "{o}");
    let f = put(&d, "f.csv", "a,b,c\n1,2,3\n1,2,3\n1,2,3\n1,2,3\n1,2,3\n2,1,3\n");
    let (code, o, e) = entropy(&d, &["ranks", &f, "--friedman", "a,b,c"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("Q = 10.33333 with 2") && o.contains("p = 0.0057"), "{o}");
    let f = put(&d, "s.csv", "b,a\n1,2\n1,2\n1,2\n1,2\n1,2\n1,2\n1,2\n1,2\n2,1\n5,5\n");
    let (code, o, e) = entropy(&d, &["ranks", &f, "--sign", "b,a"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("a above b in 8 rows, below in 1, equal in 1"), "{o}");
    assert!(o.contains("p = 0.039"), "{o}");
}

/// 1..12: median 6.5, 2 runs where 7 are expected (p 0.0012), 1 run up where 7.67 are expected: clustering and a trend.
#[test]
fn row_36_run_chart() {
    let d = folder("j36");
    let f = put(&d, "r.csv", &column("v", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]));
    let (code, o, e) = entropy(&d, &["runchart", &f, "v", "--svg", "r.svg"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("Runs about the median: 2, expected 7.") && o.contains("Pattern at 5 %: clustering, trend."), "{o}");
    assert!(d.join("r.svg").exists());
}

/// red 5, blue 3, green 1, pink 1: under 2 are green and pink, which become Other (2).
#[test]
fn row_28_levels() {
    let d = folder("j28");
    let f = put(&d, "c.csv", "c\nred\nred\nred\nred\nred\nblue\nblue\nblue\ngreen\npink\n");
    let (code, o, e) = entropy(&d, &["levels", &f, "c", "--merge-under", "2", "--order", "blue,red,Other", "--to", "m.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("Merged into Other: green, pink."), "{o}");
    let t = lines(&d.join("m.csv"));
    assert!(t[0] == "c,c_order" && t[1] == "blue,1" && t[3] == "blue,1" && t[4] == "red,2" && t[9] == "Other,3" && t[10] == "Other,3", "{t:?}");
    for (name, text) in [("n.csv", "c\nred\nNA\n"), ("h.csv", "c\n"), ("b.csv", "c\nred\n\nred\n")] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["levels", &f, "c"]);
        assert_eq!(code, 5, "{name}: {o}{e}");
    }
}

/// AQL 1 %, LTPD 5 %, alpha 5 %, beta 10 %: n = 132, c = 3 (binomial sums in python3: 0.9557 and 0.0992).
#[test]
fn row_105_sampling_plan() {
    let d = folder("j105");
    let base = ["sampling", "--aql", "1%", "--ltpd", "5%"];
    let (code, o, e) = entropy(&d, &base);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("inspect 132 items") && o.contains("3 or fewer") && o.contains("0.9557") && o.contains("0.0992"), "{o}");
    let with = |n: &str, found: &str| entropy(&d, &[&base[..], &["--inspected", n, "--found", found]].concat()).0;
    assert_eq!((with("132", "3"), with("132", "4"), with("20", "0")), (0, 1, 5));
}

/// Rules, a stop by the exit code, and what was not checked said.
#[test]
fn row_34_checks_stop_the_line() {
    let d = folder("j34");
    put(&d, "checks.toml", "[[table]]\nfiles = \"in*.csv\"\n\n[table.column.v]\nmost = 10\n");
    let good = put(&d, "in1.csv", "v\n1\n2\n");
    let bad = put(&d, "in2.csv", "v\n1\n11\n");
    let blank = put(&d, "in3.csv", "v,w\n1,1\n,1\n");
    let (g, b, n) = (entropy(&d, &["check", &good]), entropy(&d, &["check", &bad]), entropy(&d, &["check", &blank]));
    assert_eq!((g.0, b.0, n.0), (0, 1, 5), "{g:?}\n{b:?}\n{n:?}");
    assert!(n.1.contains("not checked"), "{}", n.1);
}

#[cfg(unix)]
#[test]
fn check_learn_does_not_write_through_a_link() {
    let d = folder("jlink");
    let f = put(&d, "t.csv", "v\n1\n2\n3\n");
    let outside = folder("jlink-out").join("target");
    std::os::unix::fs::symlink(&outside, d.join("checks.toml")).unwrap();
    let (code, o, e) = entropy(&d, &["check", "--learn", &f]);
    assert_eq!(code, 2, "{o}{e}");
    assert!(!outside.exists());
}

/// Eight readings of 0.1 have a tiny variance in floating point: it is still no variation.
#[test]
fn rows_42_62_86_refuse_constant_values() {
    let d = folder("jflat");
    let f = put(&d, "f.csv", &format!("x,y,z\n{}{}", "0.1,3.3,1\n".repeat(7), "0.1,3.3,2\n"));
    for args in [&["acf", &f, "x", "--svg", "a.svg"][..], &["equivalence", &f, "x", "--target", "0.1", "--margin", "1"], &["xcorr", &f, "x", "z"], &["xcorr", &f, "z", "y"]] {
        let (code, o, e) = entropy(&d, args);
        assert_eq!(code, 5, "{args:?}: {o}{e}");
    }
}

#[test]
fn row_121_refuses_a_table_that_entropy_changed() {
    let d = folder("j121c");
    let f = put(&d, "t.csv", "# entropy changed this table: rows left out\nserial,step,result\nA,solder,pass\n");
    let (code, o, e) = entropy(&d, &["rty", &f, "--step", "step", "--serial", "serial", "--result", "result"]);
    assert!(code == 5 && !o.contains("Rolled"), "{code} {o}{e}");
}

/// A table of words alone is checked, and a blank line in a one-column table is a blank cell: neither passes unseen.
#[test]
fn row_34_words_and_blank_lines() {
    let d = folder("j34w");
    put(&d, "checks.toml", "[[table]]\nfiles = \"w*.csv\"\n\n[table.column.r]\none_of = [\"pass\"]\n\n[[table]]\nfiles = \"n*.csv\"\n\n[table.column.v]\nmost = 10\n");
    let good = put(&d, "w1.csv", "s,r\nA,pass\n");
    let bad = put(&d, "w2.csv", "s,r\nA,fail\n");
    let gap = put(&d, "n1.csv", "v\n1\n\n2\n");
    let end = put(&d, "n2.csv", "v\n1\n2\n\n");
    let code = |f: &str| entropy(&d, &["check", f]).0;
    assert_eq!((code(&good), code(&bad), code(&gap), code(&end)), (0, 1, 5, 0));
}

/// Two long serials and 007 beside 7 are different units: one fails, one passes, 50 %.
#[test]
fn row_121_serials_are_names() {
    let d = folder("j121s");
    for (name, a, b) in [("l.csv", "1000000000000001", "1000000000000002"), ("z.csv", "007", "7")] {
        let f = put(&d, name, &format!("serial,step,result\n{a},1,0\n{b},1,1\n"));
        let (code, o, e) = entropy(&d, &["rty", &f, "--step", "step", "--serial", "serial", "--result", "result"]);
        assert_eq!(code, 0, "{o}{e}");
        assert!(o.contains("first pass 50 % (1 of 2)"), "{o}");
    }
}

#[test]
fn row_34_a_column_of_na_is_empty() {
    let d = folder("j34na");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n\n[table.column.r]\nempty = 0\n");
    let f = put(&d, "a.csv", "s,r\nA,NA\nB,NA\n");
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert!(code == 1 || code == 5, "{code} {o}{e}");
}

#[test]
fn row_34_na_in_a_text_column_of_a_numeric_table_is_not_checked() {
    let d = folder("j34mix");
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n\n[table.column.r]\nempty = 0\n");
    let f = put(&d, "a.csv", "v,w,r\n1,1,ok\n2,2,NA\n3,3,ok\n");
    let (code, o, e) = entropy(&d, &["check", &f]);
    assert_eq!(code, 5, "{o}{e}");
}

/// Rows whose group is N/A have no group. They were a group of their own, with its own rank and one more degree of freedom.
#[test]
fn a_row_without_a_group_is_no_group() {
    let d = folder("nogroup");
    let body: String = (1..=15).map(|i| format!("{i},{}\n", ["a", "b", "N/A"][(i - 1) / 5])).collect();
    let f = put(&d, "k.csv", &format!("v,g\n{body}"));
    for args in [&["ranks", f.as_str(), "v", "--by", "g"][..], &["assume", f.as_str(), "v", "--for", "groups", "--by", "g"]] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 5 && o.contains("row 11 has no group"), "{args:?}: {code} {o}{e}");
    }
}
