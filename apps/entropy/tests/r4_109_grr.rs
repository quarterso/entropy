//! Job 109, round 4: `entropy grr`, a gauge R&R study with a verdict (crossed, ANOVA, balanced). Every data set is small and its
//! ANOVA is worked by hand in the comment above it; no web page was used. Components (crossed, with r readings, p parts, o
//! operators): repeatability = MS_rep, interaction = (MS_int - MS_rep) / r, operator = (MS_op - MS_int) / (p r), part =
//! (MS_part - MS_int) / (o r). When the interaction is pooled (its F test has p above 0.25) MS_int is replaced by the pooled
//! (SS_int + SS_rep) / (df_int + df_rep) in all of them and the interaction component is 0.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

fn study(rows: &[(&str, &str, &[f64])]) -> String {
    let mut s = String::from("part,operator,reading\n");
    for (p, o, v) in rows {
        for x in *v {
            s += &format!("{p},{o},{x}\n");
        }
    }
    s
}

fn run(d: &std::path::Path, name: &str, text: &str, extra: &[&str]) -> (i32, String, String) {
    let f = put(d, name, text);
    let mut a = vec!["grr", f.as_str(), "--part", "part", "--operator", "operator", "--value", "reading"];
    a.extend_from_slice(extra);
    entropy(d, &a)
}

/// The value after a row label of the ANOVA table, by column (df, SS, MS).
fn anova(o: &str, source: &str) -> [f64; 3] {
    let l = o.lines().find(|l| l.trim_start().starts_with(source)).unwrap_or_else(|| panic!("no {source} in\n{o}"));
    let w: Vec<&str> = l.trim_start()[source.len()..].split_whitespace().collect();
    let n = w.len();
    [w[n - 3].parse().unwrap(), w[n - 2].parse().unwrap(), w[n - 1].parse().unwrap()]
}

/// A variance component: the last line that begins with the name and has a number next (the ANOVA table has lines of the same names).
fn comp(o: &str, name: &str) -> f64 {
    o.lines().filter_map(|l| l.trim_start().strip_prefix(name)).filter_map(|r| r.split_whitespace().next()?.parse().ok()).last().unwrap_or_else(|| panic!("no component {name} in\n{o}"))
}

/// Parts 1 to 3, operators A and B, 2 readings: P1 A 10 12, P1 B 12 14, P2 A 20 22, P2 B 21 23, P3 A 30 32, P3 B 33 35.
/// Cell means 11 13 21 22 31 34; part means 12 21.5 32.5; operator means 21 (A) and 23 (B); grand mean 22.
/// SS_part = o r sum (pm - G)^2 = 4 (100 + 0.25 + 110.25) = 842; SS_op = p r sum (om - G)^2 = 6 (1 + 1) = 12;
/// SS_cells = r sum (cm - G)^2 = 2 (121 + 81 + 1 + 0 + 81 + 144) = 856, so SS_int = 856 - 842 - 12 = 2 (the residuals of the cells are
/// 0 0 0.5 -0.5 -0.5 0.5, 2 * 1 = 2); SS_rep = 6 cells * 2 = 12 (each pair differs by 2, deviations +-1).
/// df 2 1 2 6; MS 421 12 1 2. F_int = 1 / 2 = 0.5, and for d1 = 2 P(F > f) = (1 + 2 f / 6)^-3 = 1.1666667^-3 = 0.62975 > 0.25: pooled.
/// Pooled MS = (2 + 12) / 8 = 1.75. Repeatability 1.75, operator (12 - 1.75) / 6 = 1.708333, part (421 - 1.75) / 4 = 104.8125,
/// interaction 0. GRR = 3.458333, total = 108.270833. %GRR study = sqrt(3.458333 / 108.270833) = 17.872 %. Tolerance 60 with 6 sigmas:
/// 6 * sqrt(3.458333) / 60 = 6 * 1.859660 / 60 = 18.597 %. ndc = 1.41 * sqrt(104.8125 / 3.458333) = 1.41 * 5.50509 = 7.76 -> 7.
const A: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 12.]), ("1", "B", &[12., 14.]), ("2", "A", &[20., 22.]), ("2", "B", &[21., 23.]), ("3", "A", &[30., 32.]), ("3", "B", &[33., 35.])];

#[test]
fn row_109_anova_pooling_components_percentages_ndc_and_a_verdict_that_is_not_a_pass() {
    let d = folder("109a");
    let (code, o, e) = run(&d, "a.csv", &study(A), &[]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(anova(&o, "Part x operator"), [2., 2., 1.]);
    assert_eq!(anova(&o, "Part "), [2., 842., 421.]);
    assert_eq!(anova(&o, "Operator"), [1., 12., 12.]);
    assert_eq!(anova(&o, "Repeatability (within)"), [6., 12., 2.]);
    near(after(&o, "F = "), 0.5, 1e-9, "F");
    near(after(&o, "F = 0.5, p = "), 0.63, 6e-3, "p of the interaction");
    assert!(o.contains("the interaction is pooled (its sum of squares goes into repeatability)") && o.contains("above 0.25"), "{o}");
    near(comp(&o, "Repeatability"), 1.75, 1e-9, "repeatability");
    near(comp(&o, "Operator"), 1.708333, 1e-5, "operator");
    near(comp(&o, "Interaction"), 0., 0., "interaction");
    near(comp(&o, "Part to part"), 104.8125, 1e-6, "part");
    near(comp(&o, "Gauge R&R"), 3.458333, 1e-5, "grr");
    near(comp(&o, "Total"), 108.270833, 1e-3, "total");
    assert!(o.contains("%GRR of the study variation   17.87 %") && o.contains("not given (no --tolerance)"), "{o}");
    assert!(o.contains("Distinct categories (ndc)     7 "), "{o}");
    assert!(o.contains("Not a PASS: 17.87 % of the study variation is between 10 % and 30 %: may be acceptable, your decision.") && o.contains("only one there is"), "{o}");
    // With a tolerance of 60 the percentage of the tolerance is larger (18.60 %), and the verdict says that it uses it.
    let (code, o, _) = run(&d, "a2.csv", &study(A), &["--tolerance", "60"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("%GRR of the tolerance         18.60 %") && o.contains("6 sigmas, the default"), "{o}");
    assert!(o.contains("Not a PASS: 18.60 % of the tolerance is between 10 % and 30 %") && o.contains("larger of the two percentages"), "{o}");
}

/// The same noise and operators with the parts 100 and 200 further up (P2 +100, P3 +200): SS_int 2, SS_op 12, SS_rep 12 as before.
/// Part means 12 121.5 232.5, grand 122: SS_part = 4 (110^2 + 0.5^2 + 110.5^2) = 97242, MS_part 48621. Pooled MS 1.75, part
/// (48621 - 1.75) / 4 = 12154.8125, GRR 3.458333, total 12158.270833, %GRR = sqrt(3.458333 / 12158.270833) = 1.686 %,
/// ndc = 1.41 * sqrt(12154.8125 / 3.458333) = 83.6 -> 83. Under 10 %, but 3 parts are too few for a PASS. A tolerance of 60 gives 18.60 % of the tolerance, which is the larger,
/// so it is not a PASS; a tolerance of 600 gives 1.86 %, larger than 1.686, and that one is used.
#[test]
fn row_109_the_percentage_that_the_verdict_uses_is_said_and_three_parts_never_pass() {
    let d = folder("109b");
    let b: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 12.]), ("1", "B", &[12., 14.]), ("2", "A", &[120., 122.]), ("2", "B", &[121., 123.]), ("3", "A", &[230., 232.]), ("3", "B", &[233., 235.])];
    let (code, o, e) = run(&d, "b.csv", &study(b), &[]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(anova(&o, "Part "), [2., 97242., 48621.]);
    near(comp(&o, "Part to part"), 12154.8125, 1e-2, "part (printed with 7 digits)");
    assert!(o.contains("%GRR of the study variation   1.69 %") && o.contains("(ndc)     83 "), "{o}");
    assert!(o.contains("Not checked: 1.69 % of the study variation is under 10 %, but 3 parts and 12 readings are too few") && !o.contains("PASS"), "{o}");
    let (code, o, _) = run(&d, "b2.csv", &study(b), &["--tolerance", "60"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not a PASS: 18.60 % of the tolerance"), "{o}");
    let (code, o, _) = run(&d, "b3.csv", &study(b), &["--tolerance", "600"]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: 1.86 % of the tolerance is under 10 %") && !o.contains("PASS"), "{o}");
    // The sigmas of the person are used and said: 5.15 sigmas of 600: 5.15 * 1.85966 / 600 = 1.596 %, under the study's 1.686 %.
    let (_, o, _) = run(&d, "b4.csv", &study(b), &["--tolerance", "600", "--sigmas", "5.15"]);
    assert!(o.contains("%GRR of the tolerance         1.60 %") && o.contains("5.15 sigmas of the gauge") && !o.contains("the default"), "{o}");
    assert!(o.contains("Not checked: 1.69 % of the study variation"), "{o}");
}

/// Five parts at 100 to 500, operator A reads +0 and +2, B +1 and +3: 20 readings. Cell means +1 and +2, so no interaction. SS_part =
/// 4 (200^2 + 100^2 + 0 + 100^2 + 200^2) = 400000 on 4, SS_op = 10 (0.5^2 + 0.5^2) = 5 on 1, SS_rep = 10 cells * 2 = 20 on 10. Pooled MS =
/// 20 / 14 = 1.428571, operator (5 - 1.428571) / 10 = 0.357143, GRR 1.785714, part (100000 - 1.428571) / 4 = 24999.642857.
/// %GRR = sqrt(1.785714 / 25001.428571) = 0.845 %: PASS. Of a tolerance of 600: 6 * 1.336306 / 600 = 1.336 %: PASS on the larger one.
#[test]
fn row_109_five_parts_and_twenty_readings_can_pass() {
    let d = folder("109p");
    let v: Vec<(String, &str, Vec<f64>)> = (1..=5).flat_map(|p| { let b = f64::from(p) * 100.; [(p.to_string(), "A", vec![b, b + 2.]), (p.to_string(), "B", vec![b + 1., b + 3.])] }).collect();
    let all: Vec<(&str, &str, &[f64])> = v.iter().map(|(p, o, x)| (p.as_str(), *o, x.as_slice())).collect();
    let (code, o, e) = run(&d, "p.csv", &study(&all), &[]);
    assert_eq!(code, 0, "{o}{e}");
    assert_eq!(anova(&o, "Part "), [4., 400000., 100000.]);
    near(comp(&o, "Gauge R&R"), 1.785714, 1e-5, "grr");
    assert!(o.contains("\nPASS. 0.85 % of the study variation is under 10 %"), "{o}");
    let (code, o, _) = run(&d, "p.csv", &study(&all), &["--tolerance", "600"]);
    assert!(code == 0 && o.contains("\nPASS. 1.34 % of the tolerance is under 10 %") && o.contains("larger of the two percentages"), "{o}");
    // Four of the five parts: 16 readings, no PASS.
    let (code, o, _) = run(&d, "p4.csv", &study(&all[..8]), &[]);
    assert!(code == 5 && o.contains("4 parts and 16 readings are too few") && !o.contains("PASS"), "{o}");
    // Readings copied seven times over, with values that do not add up exactly: still no spread, and no PASS.
    let c: Vec<(String, &str, Vec<f64>)> = (1..=9).flat_map(|p| { let b = f64::from(p) * 100.1; [(p.to_string(), "A", vec![b; 7]), (p.to_string(), "B", vec![b + 0.1; 7])] }).collect();
    let c: Vec<(&str, &str, &[f64])> = c.iter().map(|(p, o, x)| (p.as_str(), *o, x.as_slice())).collect();
    let (code, o, _) = run(&d, "copied.csv", &study(&c), &[]);
    assert!(code == 5 && o.contains("are identical") && !o.contains("PASS"), "{o}");
}

/// P1 A 10 12, P1 B 12 14, P2 A 11 13, P2 B 13 15, P3 A 12 14, P3 B 14 16: the parts differ by 1 each, operator B reads 2 higher.
/// Cell means 11 13 12 14 13 15; part means 12 13 14, operator means 12 (A) and 14 (B), grand 13. SS_part = 4 (1 + 0 + 1) = 8, SS_op = 6 (1 + 1) = 12,
/// SS_cells = 2 (4 + 0 + 1 + 1 + 0 + 4) = 20 so SS_int = 0, SS_rep = 12. Pooled MS = 12 / 8 = 1.5. Part (4 - 1.5) / 4 = 0.625, operator
/// (12 - 1.5) / 6 = 1.75, repeatability 1.5: GRR 3.25, total 3.875, %GRR = sqrt(3.25 / 3.875) = 91.58 %: FAIL. ndc = 1.41 * sqrt(0.625 / 3.25) = 0.62 -> 0.
#[test]
fn row_109_fail_over_thirty_percent() {
    let d = folder("109c");
    let c: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 12.]), ("1", "B", &[12., 14.]), ("2", "A", &[11., 13.]), ("2", "B", &[13., 15.]), ("3", "A", &[12., 14.]), ("3", "B", &[14., 16.])];
    let (code, o, e) = run(&d, "c.csv", &study(c), &[]);
    assert_eq!(code, 1, "{o}{e}");
    assert_eq!(anova(&o, "Part "), [2., 8., 4.]);
    assert_eq!(anova(&o, "Part x operator"), [2., 0., 0.]);
    near(comp(&o, "Part to part"), 0.625, 1e-9, "part");
    near(comp(&o, "Operator"), 1.75, 1e-9, "operator");
    assert!(o.contains("%GRR of the study variation   91.58 %") && o.contains("(ndc)     0 ") && o.contains("FAIL. 91.58 % of the study variation is over 30 %"), "{o}");
}

/// Every part is the same: P1 to P3 each A 10 12, B 12 14. Part means all 12, so MS_part = 0 and the part component (0 - 1.5) / 4 = -0.375
/// is negative: set to 0 and said. SS_op = 12, SS_int = 0, pooled MS 1.5, operator 1.75, GRR 3.25 = total, 100 %, FAIL.
#[test]
fn row_109_a_negative_component_is_set_to_zero_and_said() {
    let d = folder("109d");
    let same: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 12.]), ("1", "B", &[12., 14.]), ("2", "A", &[10., 12.]), ("2", "B", &[12., 14.]), ("3", "A", &[10., 12.]), ("3", "B", &[12., 14.])];
    let (code, o, e) = run(&d, "s.csv", &study(same), &[]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("note: the part component came out negative (-0.375) and is set to 0."), "{o}");
    near(comp(&o, "Part to part"), 0., 0., "part");
    near(comp(&o, "Gauge R&R"), 3.25, 1e-9, "grr");
    assert!(o.contains("%GRR of the study variation   100.00 %") && o.contains("FAIL. 100.00 %"), "{o}");
}

/// A strong interaction, kept: P1 A 10 12, P1 B 20 22, P2 A 20 22, P2 B 10 12, P3 A 15 17, P3 B 15 17. Cell means 11 21 21 11 16 16; part,
/// operator and grand means all 16, so SS_part = SS_op = 0; SS_cells = 2 (25 + 25 + 25 + 25) = 200 = SS_int (df 2, MS 100); SS_rep = 12 (MS 2).
/// F_int = 50, P(F > 50) = (1 + 2 * 50 / 6)^-3 = 17.6667^-3 = 0.00018 < 0.25: kept. Interaction (100 - 2) / 2 = 49, repeatability 2,
/// operator (0 - 100) / 6 = -16.67 -> 0, part (0 - 100) / 4 = -25 -> 0. GRR 51 = total: 100 %.
#[test]
fn row_109_a_strong_interaction_is_kept() {
    let d = folder("109e");
    let k: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 12.]), ("1", "B", &[20., 22.]), ("2", "A", &[20., 22.]), ("2", "B", &[10., 12.]), ("3", "A", &[15., 17.]), ("3", "B", &[15., 17.])];
    let (code, o, e) = run(&d, "k.csv", &study(k), &[]);
    assert_eq!(code, 1, "{o}{e}");
    assert_eq!(anova(&o, "Part x operator"), [2., 200., 100.]);
    near(after(&o, "F = "), 50., 1e-9, "F");
    assert!(o.contains("It is not here, so the interaction is kept as a component."), "{o}");
    near(comp(&o, "Interaction"), 49., 1e-9, "interaction");
    near(comp(&o, "Repeatability"), 2., 1e-9, "repeatability");
    near(comp(&o, "Gauge R&R"), 51., 1e-9, "grr");
    assert!(o.contains("the operator component came out negative (-16.6666") && o.contains("the part component came out negative (-25)"), "{o}");
}

#[test]
fn row_109_an_unbalanced_study_is_not_checked_and_says_what_is_missing() {
    let d = folder("109f");
    let mut s = study(A);
    s.truncate(s.trim_end().rfind('\n').unwrap() + 1);
    let (code, o, _) = run(&d, "u.csv", &s, &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("Not checked: the study is not balanced") && o.contains("part 3 by operator B has 1 of 2 readings") && !o.contains("PASS"), "{o}");
    // A part that one operator did not measure at all.
    let (code, o, _) = run(&d, "u2.csv", &study(&A[..5]), &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("part 3 by operator B has 0 of 2 readings"), "{o}");
}

#[test]
fn row_109_gaps_no_spread_and_too_little_are_not_checked_and_never_a_pass() {
    let d = folder("109g");
    let full = study(A);
    // A blank reading, a word, a blank part.
    for (name, text, says) in [
        ("blank.csv", full.replacen(",A,12\n", ",A,\n", 1), "row 2 has a blank part or operator, or a reading that is blank or no number"),
        ("word.csv", full.replacen(",A,12\n", ",A,oops\n", 1), "row 2 has a blank part"),
        ("nopart.csv", full.replacen("1,A,12\n", ",A,12\n", 1), "row 2 has a blank part"),
    ] {
        let (code, o, e) = run(&d, name, &text, &[]);
        assert_eq!(code, 5, "{name}: {o}{e}");
        assert!(o.contains(says) && !o.contains("PASS"), "{name}: {o}");
    }
    // Every reading equal.
    let eq: &[(&str, &str, &[f64])] = &[("1", "A", &[5., 5.]), ("1", "B", &[5., 5.]), ("2", "A", &[5., 5.]), ("2", "B", &[5., 5.])];
    let (code, o, _) = run(&d, "eq.csv", &study(eq), &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("all readings are equal") && !o.contains("PASS") && !o.contains("ndc"), "{o}");
    // Repeats identical in every cell, parts different: repeatability 0 cannot be trusted.
    let copy: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 10.]), ("1", "B", &[10., 10.]), ("2", "A", &[20., 20.]), ("2", "B", &[20., 20.])];
    let (code, o, _) = run(&d, "copy.csv", &study(copy), &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("the repeated readings of every part by every operator are identical") && !o.contains("PASS"), "{o}");
    // One operator, one part, one reading.
    let one_op: &[(&str, &str, &[f64])] = &[("1", "A", &[10., 11.]), ("2", "A", &[20., 21.])];
    let (code, o, _) = run(&d, "oneop.csv", &study(one_op), &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("at least 2 parts and 2 operators, and there are 2 parts and 1 operators"), "{o}");
    let single: &[(&str, &str, &[f64])] = &[("1", "A", &[10.]), ("1", "B", &[11.]), ("2", "A", &[20.]), ("2", "B", &[21.])];
    let (code, o, _) = run(&d, "single.csv", &study(single), &[]);
    assert_eq!(code, 5, "{o}");
    assert!(o.contains("at least 2 readings of each part by each operator, and there is 1"), "{o}");
    let (code, o, e) = run(&d, "none.csv", "part,operator,reading\n", &[]);
    assert!(code == 5 || code == 2, "{code} {o}{e}");
}

/// Large numbers with small noise: the study of B with 1000000 added keeps its components, as the sums are taken about the grand mean.
#[test]
fn row_109_nearly_equal_large_numbers_keep_their_digits() {
    let d = folder("109h");
    let add: Vec<(&str, &str, Vec<f64>)> = A.iter().map(|(p, o, v)| (*p, *o, v.iter().map(|x| x + 1_000_000.).collect())).collect();
    let rows: Vec<(&str, &str, &[f64])> = add.iter().map(|(p, o, v)| (*p, *o, v.as_slice())).collect();
    let (code, o, e) = run(&d, "big.csv", &study(&rows), &[]);
    assert_eq!(code, 5, "{o}{e}");
    near(comp(&o, "Gauge R&R"), 3.458333, 1e-4, "grr");
    near(comp(&o, "Part to part"), 104.8125, 1e-4, "part");
}

#[test]
fn row_109_names_that_do_not_exist_or_stand_twice() {
    let d = folder("109i");
    let f = put(&d, "a.csv", &study(A));
    for a in [
        vec!["grr", f.as_str(), "--part", "part", "--operator", "nope", "--value", "reading"],
        vec!["grr", f.as_str(), "--part", "part", "--operator", "part", "--value", "reading"],
        vec!["grr", f.as_str(), "--part", "part", "--operator", "operator"],
        vec!["grr", f.as_str(), "--part", "part", "--operator", "operator", "--value", "part"],
        vec!["grr", f.as_str(), "--part", "part", "--operator", "operator", "--value", "reading", "--tolerance", "0"],
        vec!["grr", f.as_str(), "--part", "part", "--operator", "operator", "--value", "reading", "--sigmas", "-1"],
    ] {
        let (code, _, e) = entropy(&d, &a);
        assert_eq!(code, 2, "{a:?}: {e}");
    }
    let twice = put(&d, "twice.csv", "part,operator,reading,reading\n1,A,1,2\n");
    let (code, _, e) = entropy(&d, &["grr", &twice, "--part", "part", "--operator", "operator", "--value", "reading"]);
    assert_eq!(code, 2, "{e}");
    let ch = put(&d, "ch.csv", &format!("# entropy changed this table: 1 row was left out.\n{}", study(A)));
    let (code, o, _) = entropy(&d, &["grr", &ch, "--part", "part", "--operator", "operator", "--value", "reading"]);
    assert_eq!(code, 5, "{o}");
}

#[test]
fn row_109_a_cut_file_is_never_answered() {
    let d = folder("109j");
    cut_everywhere(&d, "a.csv", &study(A), &["grr", "@", "--part", "part", "--operator", "operator", "--value", "reading"]);
}
