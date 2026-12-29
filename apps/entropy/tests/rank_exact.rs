//! The p of Mann and Whitney: exact for small groups without equal values, and the words say which it is.
#![cfg(feature = "sql")]

mod close_common;

use close_common::*;
use entropy::groups::{by_order, compare};

/// The water that passes through 10 membranes at term and 5 between 12 and 26 weeks (Hollander and Wolfe 1973, page 69). The
/// help page of R's wilcox.test prints W = 35 and p = 0.1272 for one side, so 0.2544 for two. Counting all 3003 orders in python3
/// gives 2 x 382 / 3003 = 0.254412.
const TERM: [f64; 10] = [0.80, 0.83, 1.89, 1.04, 1.45, 1.38, 1.91, 1.64, 0.73, 1.46];
const EARLY: [f64; 5] = [1.15, 0.88, 0.90, 0.74, 1.21];

fn file(a: &[f64], b: &[f64]) -> String {
    let rows = |name: &str, v: &[f64]| v.iter().map(|x| format!("{x},{name}\n")).collect::<String>();
    format!("v,g\n{}{}", rows("a", a), rows("b", b))
}

#[test]
fn the_exact_p_is_the_published_one() {
    for (a, b) in [(&TERM[..], &EARLY[..]), (&EARLY[..], &TERM[..])] {
        let (p, exact) = by_order(a, b);
        assert!(exact);
        near(p / 2., 0.1272, 5e-5, "one side, as printed");
        near(p, 2. * 382. / 3003., 1e-12, "counted");
    }
}

/// By hand: 2 of 20 orders of three and three are as far out as fully apart, 2 of 252 of five and five, and 7 of 20 on one side
/// for 1, 3, 5 against 2, 4, 6.
#[test]
fn small_groups_by_hand() {
    near(by_order(&[1., 2., 3.], &[4., 5., 6.]).0, 0.1, 1e-12, "three and three");
    near(by_order(&[1., 2., 3., 4., 5.], &[6., 7., 8., 9., 10.]).0, 2. / 252., 1e-12, "five and five");
    near(by_order(&[1., 3., 5.], &[2., 4., 6.]).0, 0.7, 1e-12, "mixed");
}

/// The largest groups that are counted, 49 and 49. b lies 21 above a, both in steps of 2, so U = 1 + ... + 38 = 741. All C(98, 49)
/// orders in whole numbers in python3 give 0.000959574715298921. The normal curve has 0.00111.
#[test]
fn at_the_edge_of_the_exact_count() {
    let a: Vec<f64> = (0..49).map(|i| f64::from(i) * 2.).collect();
    let b: Vec<f64> = a.iter().map(|x| x + 21.).collect();
    for (p, exact) in [by_order(&a, &b), by_order(&b, &a)] {
        assert!(exact && (p / 0.000_959_574_715_298_921 - 1.).abs() < 1e-10, "{p}");
    }
    let more: Vec<f64> = (0..50).map(|i| f64::from(i) * 2.).collect();
    assert!(!by_order(&more, &b).1, "50 values are not counted");
}

/// Equal values: a = 1 2 2 3 and b = 2 3 3 4 have the ranks 1, 3 3 3, 6 6 6, 8, so U = 13 - 10 = 3 and with the half taken off -4.5.
/// The variance is 16 / 12 x (9 - 48 / 56) = 10.857143, z = -1.365698 and p = 0.172034.
#[test]
fn equal_values_take_the_normal_curve() {
    let (p, exact) = by_order(&[1., 2., 2., 3.], &[2., 3., 3., 4.]);
    assert!(!exact);
    near(p, 0.172_033_709, 1e-8, "with ties");
}

#[test]
fn the_words_say_which_it_is() {
    let said = |a: &[f64], b: &[f64]| compare(&[("a".to_string(), a.to_vec()), ("b".to_string(), b.to_vec())]).unwrap().words.join(" ");
    assert!(said(&TERM, &EARLY).contains("(Mann-Whitney, exact)"), "{}", said(&TERM, &EARLY));
    let w = said(&[1., 2., 2., 3.], &[2., 3., 3., 4.]);
    assert!(w.contains("(Mann-Whitney, normal approximation)") && !w.contains("exact)"), "{w}");
    // One wild value hides the difference from the t-test, so the two tests disagree.
    let low: Vec<f64> = (0..10).map(f64::from).collect();
    let mut high: Vec<f64> = (1..10).map(|i| 100. + f64::from(i)).collect();
    high.push(1e6);
    assert!(said(&low, &high).contains("(p < 0.001, Mann-Whitney, exact)"), "{}", said(&low, &high));
    assert!(include_str!("../../../docs/guide/entropy.md").contains("Its p-value is exact if both groups have fewer than 50 values and no value occurs twice."));
}

/// Four against four fully apart have p = 2 / 70 = 0.0286, a difference. With one pair the other way round it is 4 / 70 = 0.0571, just
/// too much. Three against three have 0.1 at the best, so they are no evidence of anything.
#[test]
fn the_command_answers_for_two_small_groups() {
    let d = folder("ranks");
    let ask = |text: String| {
        let f = put(&d, "k.csv", &text);
        entropy(&d, &["ranks", &f, "v", "--by", "g"])
    };
    let (code, o, e) = ask(file(&[1., 2., 3., 4.], &[5., 6., 7., 8.]));
    assert!(code == 1 && o.contains("Mann-Whitney U = 0 for a. The p-value is exact.") && o.contains("p = 0.029"), "{o}{e}");
    let (code, o, _) = ask(file(&[1., 2., 3., 5.], &[4., 6., 7., 8.]));
    assert!(code == 0 && o.contains("U = 1 for a") && o.contains("p = 0.057"), "{o}");
    let (code, o, _) = ask(file(&[1., 2., 3.], &[4., 5., 6.]));
    assert!(code == 5 && o.contains("no difference can be shown"), "{o}");
    let (code, o, _) = ask(file(&[1., 1., 2., 3.], &[5., 6., 7., 8.]));
    assert!(code == 5 && o.contains("With equal values both groups need 5 or more"), "{o}");
    let (code, o, _) = ask(file(&[2.; 6], &[2.; 6]));
    assert!(code == 5 && o.contains("all values are the same"), "{o}");
    let (code, o, e) = ask(file(&[1., 2., 3., 4.], &[5., 6., 7., 8.]).replace("6,b", ",b"));
    assert!(code == 5, "an empty cell: {o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// One more value in the middle of 45 has p = 1, and 46 places are enough to show a difference at 5 % (2 / 46 = 0.043). So the average of
/// one group was a second group, and "no difference is shown" was the answer.
#[test]
fn an_average_is_no_second_group() {
    let d = folder("ranks-summary");
    let ask = |last: &str| {
        let text = (1..=45).fold("v,g\n".to_string(), |s, i| s + &format!("{i},a\n")) + &format!("22.5,{last}\n");
        let f = put(&d, "k.csv", &text);
        entropy(&d, &["ranks", &f, "v", "--by", "g"])
    };
    let (code, o, e) = ask("Average");
    assert!(code == 5 && o.contains("Not checked: row 46 is named Average in the column g"), "{o}{e}");
    let (code, o, e) = ask("b");
    assert!(code == 0 && o.contains("no difference is shown"), "{o}{e}");
    let _ = std::fs::remove_dir_all(d);
}

/// Five pairs that all go up are too few for the sign test, and six have p = 2 / 64 = 0.03125. So the average of five pairs was the sixth,
/// and a difference was shown. Four blocks are too few for Friedman, and five in one order have Q = 0.2 x (25 + 100 + 225) - 60 = 10 with
/// p = exp(-5) = 0.0067: the average of four was the fifth.
#[test]
fn an_average_is_no_pair_and_no_block() {
    let d = folder("ranks-pairs");
    let ask = |rows: usize, last: &str, test: [&str; 2]| {
        let text = (1..=rows).fold("id,a,b,c\n".to_string(), |s, i| s + &format!("{i},{i}.1,{i}.2,{i}.3\n")) + &format!("{last},3.1,3.2,3.3\n");
        let f = put(&d, "p.csv", &text);
        entropy(&d, &["ranks", &f, test[0], test[1]])
    };
    for (rows, test) in [(5, ["--sign", "a,b"]), (4, ["--friedman", "a,b,c"])] {
        for name in ["Average", "Mean of 5"] {
            let (code, o, e) = ask(rows, name, test);
            assert!(code == 5 && o.contains(&format!("Not checked: row {} is named {name} in the column id", rows + 1)) && !o.contains("is shown"), "{test:?}: {code} {o}{e}");
        }
        let (code, o, e) = ask(rows, &(rows + 1).to_string(), test);
        assert!(code == 1 && o.contains("a difference is shown"), "{test:?}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// 900 uA before and 3.1 mA after: the current went up in every row, and as numbers it went down, so a difference was shown the wrong way
/// round. Friedman ranks the numbers of a row in the same way.
#[test]
fn columns_in_different_units_are_not_ranked() {
    let d = folder("ranks-units");
    let ask = |head: &str, row: &dyn Fn(usize) -> String, test: [&str; 2]| {
        let text = (1..=6).fold(format!("id,{head}\n"), |s, i| s + &format!("{i},{}\n", row(i)));
        let f = put(&d, "p.csv", &text);
        entropy(&d, &["ranks", &f, test[0], test[1]])
    };
    let (sign, friedman) = (["--sign", "before,after"], ["--friedman", "before,after,later"]);
    for (head, test) in [("before,before_unit,after,after_unit", sign), ("before,unit,after,unit", sign), ("before,before_unit,after,after_unit,later,later_unit", friedman), ("before,unit,after,unit,later,unit", friedman)] {
        let row = |i: usize, after: String| format!("90{i},uA,{after}{}", if test == friedman { format!(",95{i},uA") } else { String::new() });
        let (code, o, e) = ask(head, &|i| row(i, format!("3.{i},mA")), test);
        assert!(code == 5 && o.contains("Not checked: the columns are not in one unit: uA in before") && o.contains("mA in after") && !o.contains("is shown"), "{head}: {code} {o}{e}");
        let (code, o, e) = ask(head, &|i| row(i, format!("92{i},uA")), test);
        assert!(code == 1 && o.contains("a difference is shown"), "{head}: {code} {o}{e}");
    }
    let _ = std::fs::remove_dir_all(d);
}
