//! Row 51: percentiles and quantiles of a column, in `entropy percentile FILE COLUMN [--p 5,25,50,75,95]`. One definition is
//! used and always said: type 7, linear interpolation between the closest ranks (R's and NumPy's default, Excel's
//! PERCENTILE.INC). Values are checked against hand values below. A column that was not read whole is Not checked.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The numbers after "P<p>", for each line that starts so.
fn got(out: &str) -> Vec<(String, String)> {
    out.lines().filter_map(|l| { let w: Vec<&str> = l.split_whitespace().collect(); (w.len() == 2 && w[0].starts_with('P')).then(|| (w[0].to_string(), w[1].to_string())) }).collect()
}

/// 15 20 35 40 50 (here in another order). Rank h = (n - 1) p / 100 + 1 with n = 5: p 25 is rank 2 (20), p 40 rank 2.6
/// (20 + 0.6 · 15 = 29, the value that Wikipedia's page "Percentile" gives for Excel's PERCENTILE.INC), p 50 rank 3 (35),
/// p 75 rank 4 (40), p 90 rank 4.6 (40 + 0.6 · 10 = 46), p 5 rank 1.2 (15 + 0.2 · 5 = 16), p 95 rank 4.8 (48).
#[test]
fn type_seven_against_hand_values() {
    let d = folder("51-hand");
    let f = put(&d, "x.csv", "x\n35\n15\n50\n20\n40\n");
    let (code, out, err) = entropy(&d, &["percentile", &f, "x", "--p", "25,40,50,75,90"]);
    assert_eq!(code, 0, "{out}{err}");
    let want: Vec<(String, String)> = [("P25", "20"), ("P40", "29"), ("P50", "35"), ("P75", "40"), ("P90", "46")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(got(&out), want, "{out}");
    assert!(out.contains("x: 5 values") && out.contains("Type 7: linear interpolation between the closest ranks"), "{out}");
    // Without --p: 5, 25, 50, 75 and 95.
    let (code, out, _) = entropy(&d, &["percentile", &f, "x"]);
    assert_eq!(code, 0, "{out}");
    let all: Vec<String> = got(&out).into_iter().map(|(a, b)| format!("{a}={b}")).collect();
    assert_eq!(all, ["P5=16", "P25=20", "P50=35", "P75=40", "P95=48"], "{out}");
}

/// 1 2 3 4: the median is rank 2.5 = 2.5, p 25 is rank 1.75 = 1.75, p 90 rank 3.7 = 3.7. The ends are the least and the most.
#[test]
fn an_even_count_and_the_ends() {
    let d = folder("51-even");
    let f = put(&d, "x.csv", "x\n1\n2\n3\n4\n");
    let (_, out, _) = entropy(&d, &["percentile", &f, "x", "--p", "0,25,50,90,100"]);
    let all: Vec<String> = got(&out).into_iter().map(|(a, b)| format!("{a}={b}")).collect();
    assert_eq!(all, ["P0=1", "P25=1.75", "P50=2.5", "P90=3.7", "P100=4"], "{out}");
}

/// Huge and tiny values, and a unit in the header.
#[test]
fn huge_values_keep_their_digits_and_the_unit_is_said() {
    let d = folder("51-huge");
    let f = put(&d, "x.csv", "mass (kg)\n1000000000000000\n2000000000000000\n3000000000000000\n");
    let (code, out, _) = entropy(&d, &["percentile", &f, "mass", "--p", "50"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("mass (kg): 3 values") && got(&out) == [("P50".to_string(), "2.00000e15".to_string())], "{out}");
}

/// Cells that were left out are said and the answer is Not checked (5): a blank, a cell that is no number, a line with a cell
/// too few, a file cut inside its last number.
#[test]
fn a_column_that_was_not_read_whole_is_not_checked() {
    let d = folder("51-gaps");
    let twelve = |odd: &str| format!("id,x\n{}12,{odd}\n", (0..12).map(|i| format!("{i},{}\n", 10 + i)).collect::<String>());
    for (name, text, says) in [
        ("blank.csv", twelve(""), "Not checked: 1 cell of x is blank or no number"),
        ("ovld.csv", twelve("OVLD"), "Not checked: 1 cell of x is blank or no number"),
        ("short.csv", "id,x\n1,5\n2\n3,7\n".to_string(), "Not checked: 1 line has a different number of cells"),
        ("cut.csv", "id,x\n1,5\n2,7".to_string(), "Not checked: the file ends right after the number in row 2"),
    ] {
        let f = put(&d, name, &text);
        let (code, out, err) = entropy(&d, &["percentile", &f, "x"]);
        assert_eq!(code, 5, "{name}: {out}{err}");
        assert!(out.contains(says), "{name}: {out}");
    }
}

#[test]
fn bad_input_is_refused() {
    let d = folder("51-bad");
    let f = put(&d, "x.csv", "x,w\n1,a\n2,b\n3,c\n");
    for (args, says) in [
        (vec!["percentile", &f, "x", "--p", "101"], "--p needs percentages"),
        (vec!["percentile", &f, "x", "--p", "abc"], "--p needs percentages"),
        (vec!["percentile", &f, "x", "--p", "-5"], "--p needs percentages"),
        (vec!["percentile", &f, "nope"], "has no column nope"),
        (vec!["percentile", &f, "w"], "holds no numbers"),
    ] {
        let (code, out, err) = entropy(&d, &args);
        assert_eq!(code, 2, "{args:?}: {out}{err}");
        assert!(err.contains(says) && !out.contains("Type 7"), "{args:?}: {out}{err}");
    }
    let e = put(&d, "empty.csv", "");
    assert_eq!(entropy(&d, &["percentile", &e, "x"]).0, 2);
}
