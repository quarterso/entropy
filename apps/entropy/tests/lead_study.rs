//! The whole capability study: the published numbers of a real data set, and the cases that must not pass.
#![cfg(feature = "sql")]

mod gaps_common;

use entropy::capstudy::{Study, limits_of_cpk, study};
use entropy::sheet::Sheet;
use entropy::subgroups::{By, take};
use gaps_common::{GAPS, entropy, folder, long, put};

/// 100 weights of filled drink cans, in the order of
/// https://support.sas.com/documentation/cdl/en/qcug/67522/HTML/default/qcug_capability_sect006.htm
const CANS: [f64; 100] = [
    12.07, 12.02, 12.00, 12.01, 11.98, 11.96, 12.04, 12.05, 12.01, 11.97, 12.03, 12.03, 12.00, 12.04, 11.96, 12.02, 12.06, 12.00, 12.02, 11.91, 12.05, 11.98, 11.91, 12.01, 12.06, 12.02, 12.05, 11.90, 12.07, 11.98,
    12.02, 12.11, 12.00, 11.99, 11.95, 11.98, 12.05, 12.00, 12.10, 12.04, 12.06, 12.04, 11.99, 12.06, 11.99, 12.07, 11.96, 11.97, 12.00, 11.97, 12.09, 11.99, 11.95, 11.99, 11.99, 11.96, 11.94, 12.03, 12.09, 12.03,
    11.99, 12.00, 12.05, 12.04, 12.05, 12.01, 11.97, 11.93, 12.00, 11.97, 12.13, 12.07, 12.00, 11.96, 11.99, 11.97, 12.05, 11.94, 11.99, 12.02, 11.95, 11.99, 11.91, 12.06, 12.03, 12.06, 12.05, 12.04, 12.03, 11.98,
    12.05, 12.05, 12.11, 11.96, 12.00, 11.96, 11.96, 12.00, 12.01, 11.98,
];

fn cans() -> String {
    std::iter::once("weight (oz)\n".to_string()).chain(CANS.iter().map(|v| format!("{v:.2}\n"))).collect()
}

/// The same cans with these values in these rows.
fn cans_with(new: &[(usize, f64)]) -> String {
    let mut v = CANS;
    new.iter().for_each(|(row, x)| v[row - 1] = *x);
    std::iter::once("weight (oz)\n".to_string()).chain(v.iter().map(|v| format!("{v:.2}\n"))).collect()
}

/// What a named person writes about points beyond 3 sigma.
fn signed(points: &str) -> [&str; 6] {
    ["--points-stay", points, "--because", "part and gauge checked again, same value", "--who", "A. Smith"]
}

fn of(text: &str, at: usize, by: &By, least: f64, most: f64) -> Study {
    let s = Sheet::read(text.as_bytes()).unwrap();
    study(&take(&s, at, by).unwrap(), Some(least), Some(most), None, 1.33).unwrap()
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

/// Published at .../qcug_capability_sect006.htm (mean 12.0093, SD 0.04695269, Anderson-Darling 0.457672) and, with the limits 11.95
/// and 12.05, at https://support.sas.com/documentation/cdl/en/qcug/67522/HTML/default/qcug_capability_sect007.htm: 7 % below and 16 %
/// above, Pp 0.354967 with the 95 % limits 0.305565 and 0.404288, Ppk 0.288943 with 0.212210 and 0.365677.
#[test]
fn the_published_numbers_of_the_cans() {
    let s = of(&cans(), 0, &By::Single, 11.95, 12.05);
    near(s.cap.mean, 12.0093, 1e-6);
    near(s.cap.overall, 0.04695269, 1e-7);
    let index = |name: &str| s.indices.iter().find(|i| i.name == name).unwrap().clone();
    let pp = index("Pp");
    near(pp.value, 0.354967, 1e-6);
    near(pp.limits.unwrap().0, 0.305565, 1e-5);
    near(pp.limits.unwrap().1, 0.404288, 1e-5);
    near(index("PPL").value, 0.420991, 1e-6);
    near(index("PPU").value, 0.288943, 1e-6);
    let ppk = index("Ppk");
    near(ppk.value, 0.288943, 1e-6);
    near(ppk.limits.unwrap().0, 0.212210, 1e-5);
    near(ppk.limits.unwrap().1, 0.365677, 1e-5);
    assert_eq!(limits_of_cpk(ppk.value, 100, 99., 0.95), ppk.limits.unwrap());
    // Ours has the factor for small samples; without it, it is the published statistic.
    near(s.normal.unwrap().0 / (1. + 0.75 / 100. + 2.25 / 10_000.), 0.457672, 1e-5);
    assert_eq!((s.seen.below.unwrap().round(), s.seen.above.unwrap().round()), (70_000., 160_000.));
    assert_eq!((s.word, s.unstable.is_none(), s.exit()), ("FAIL", true, 1));
}

/// The ppm of a normal curve through the 105 part gaps, below 240 and above 270: 80698 and 230926 with the overall deviation, 53688
/// and 198780 with the pooled one. Worked out with python3 (math.erfc), not published.
#[test]
fn the_ppm_that_are_expected() {
    let s = of(&long(), 1, &By::Column(0), 240., 270.);
    let (all, within) = (s.overall.unwrap(), s.within.unwrap());
    near(all.below.unwrap(), 80_698., 2.);
    near(all.above.unwrap(), 230_926., 2.);
    near(within.below.unwrap(), 53_688., 2.);
    near(within.above.unwrap(), 198_780., 2.);
}

/// A good ordinary file gets PASS, and the exit code, the words, the page and the JSON agree. Cpk 1.7002 and Ppk 1.7088 by python3.
#[test]
fn a_good_process_passes_on_every_side() {
    let d = folder("lead-study-good");
    let f = put(&d, "cans.csv", &cans());
    let (code, out, err) = entropy(&d, &["study", &f, "weight", "--least", "11.75", "--most", "12.25", "--target", "12", "--to", "study.html", "--part", "Can <7>"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.starts_with("PASS.") && out.contains("Stable: yes"), "{out}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    assert!(page.contains("<div class=\"answer\">PASS.") && page.contains("Stable: yes"), "{page}");
    for want in ["Individuals", "Moving range", "Normal probability plot", "Histogram of weight", "Anderson-Darling", "Expected, SD overall", "SHA-256", "Can &lt;7&gt;", "lower limit 11.75 (typed)", "95 % limits", "Ppk"] {
        assert!(page.contains(want), "no {want} on the page");
    }
    assert_eq!((page.matches("<svg").count(), page.matches("</svg>").count(), page.matches("class=\"value\"").count()), (3, 3, 100));
    assert!(!page.contains("NaN") && !page.contains("<script") && !page.contains("src="), "one file, with nothing from elsewhere");
    let (code, out, _) = entropy(&d, &["study", &f, "weight", "--least", "11.75", "--most", "12.25", "--json"]);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!((code, j["result"].as_str(), j["stable"].as_bool()), (0, Some("PASS"), Some(true)));
    // A page that is there is not written over.
    let (code, _, err) = entropy(&d, &["study", &f, "weight", "--least", "11.75", "--most", "12.25", "--to", "study.html"]);
    assert!(code == 2 && err.contains("already exists"), "{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// Sample 10 lies 30 higher than it was. Its mean is beyond 3 sigma, and no value is beyond 170 or 350. The indices alone would pass
/// (Cpk 2.4262, Ppk 1.9758 by python3). The study gives no PASS, on any side, and the command for the indices gives none either.
#[test]
fn an_unstable_process_gets_no_pass() {
    let d = folder("lead-study-jump");
    let text: String = std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |v| format!("{},{}\n", i + 1, if i == 9 { v + 30 } else { *v })))).collect();
    let f = put(&d, "gaps.csv", &text);
    let ask = ["study", f.as_str(), "gap", "--by", "sample", "--least", "170", "--most", "350"];
    let (code, out, err) = entropy(&d, &[&ask[..], &["--to", "study.html"]].concat());
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.starts_with("Not checked: the process is not stable: subgroup 10") && !out.contains("PASS."), "{out}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    assert!(page.contains("<div class=\"answer\">Not checked: the process is not stable") && page.contains("Stable: no"), "{page}");
    let (_, out, _) = entropy(&d, &[&ask[..], &["--json"]].concat());
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!((j["result"].as_str(), j["stable"].as_bool()), (Some("Not checked"), Some(false)));
    // The command for the indices said PASS with exit code 0 here, and only the note said that the process is not stable. Now it gives the
    // answer of the study, and the note stays.
    let (code, out, _) = entropy(&d, &["capability", &f, "gap", "--by", "sample", "--least", "170", "--most", "350"]);
    assert!(out.contains("note: the process is not stable"), "{out}");
    assert!(code == 5 && out.contains("\nNot checked: the process is not stable: subgroup 10") && !out.contains("PASS."), "{code} {out}");
    // A named person cannot let it stay: chance does not put a point that far out.
    for job in ["study", "capability"] {
        let ask = [job, f.as_str(), "gap", "--by", "sample", "--least", "170", "--most", "350"];
        let (code, out, err) = entropy(&d, &[&ask[..], &signed("10")].concat());
        let line = out.lines().find(|l| l.starts_with("Not checked")).unwrap_or_default();
        assert!(code == 5 && line.starts_with("Not checked: the process is not stable: subgroup 10") && !out.contains("PASS."), "{job}: {code} {out}{err}");
        // By python3: the mean is 4.38 sigma out. 21 means and 21 ranges are looked at, and 1 - 0.95^(1/42) is beyond 3.234.
        assert!(line.contains("The mean of subgroup 10 is 4.38 sigma from the mean of all values, and with 42 means and ranges chance goes beyond 3.23 in only 1 study in 20"), "{job}: {line}");
    }
    // A part beyond a limit was seen: that is a FAIL, stable or not.
    let s = of(&text, 1, &By::Column(0), 170., 285.);
    assert!(s.word == "FAIL" && s.unstable.is_some(), "{}", s.said);
    let _ = std::fs::remove_dir_all(d);
}

/// 9, 10, 11 five times and then the same `step` higher, five times.
fn stepped(step: f64) -> String {
    (0..30).fold("x\n".to_string(), |s, i| s + &format!("{:.1}\n", 9. + f64::from(i % 3) + if i < 15 { 0. } else { step }))
}

/// The command for the indices and the study give one answer about a point beyond 3 sigma. The mean is 10 + step / 2, and the outer values
/// lie 1 + step / 2 from it. The 29 moving ranges add to 18 + 18 + (step - 2), so the spread within is (34 + step) / 29 / 1.128.
/// Step 5.1: 3.55 / (39.1 / 32.712) = 2.970 sigma, inside. Step 5.2: 3.60 / (39.2 / 32.712) = 3.004 sigma, beyond: rows 1, 4, 7, 10 and 13 and
/// rows 18, 21, 24, 27 and 30. Against 0 and 26 the smaller of Cpk and Ppk is 1.536 and 1.515 (python3), so only the chart differs.
/// Step 6: Cpk 13 / (3 x 1.22279) = 3.544 and Ppk 13 / (3 x 3.16228) = 1.370. Against 0 and 25 Ppk is 12 / 9.48683 = 1.265, a FAIL.
#[test]
fn a_point_beyond_3_sigma_makes_a_pass_of_the_indices_not_checked() {
    let d = folder("lead-study-step");
    let ask = |step: f64, most: &str, more: &[&str]| {
        let f = put(&d, "t.csv", &stepped(step));
        let limits = ["x", "--least", "0", "--most", most];
        let (code, out, err) = entropy(&d, &[&["capability", f.as_str()][..], &limits, more].concat());
        let (study, _, _) = entropy(&d, &[&["study", f.as_str()][..], &limits].concat());
        (code, study, out + &err)
    };
    let (code, study, out) = ask(5.1, "26", &[]);
    assert!((code, study) == (0, 0) && out.contains("\nPASS. The smaller of Cpk and Ppk is 1.54") && !out.contains("not stable") && !out.contains("entropy study"), "{code} {study} {out}");
    let (code, study, out) = ask(5.2, "26", &[]);
    assert!((code, study) == (5, 5) && !out.contains("PASS."), "{code} {study} {out}");
    assert!(out.contains("\nNot checked: the process is not stable: row 1, beyond 3 sigma; row 4, beyond 3 sigma") && out.contains(" and 7 more. Find the cause first"), "{out}");
    assert!(out.contains("note: the process is not stable") && out.contains("(Cpk 3.50, Ppk 1.52)"), "the indices are still shown: {out}");
    // An index that is named is held to the same rule.
    for index in ["smaller", "cpk", "ppk"] {
        let (code, _, out) = ask(6., "26", &["--index", index]);
        assert!(code == 5 && out.contains("\nNot checked: the process is not stable: row 1") && !out.contains("PASS."), "{index}: {code} {out}");
    }
    // A FAIL stays a FAIL, stable or not, and the note is still there.
    let (code, study, out) = ask(6., "25", &[]);
    assert!((code, study) == (1, 1) && out.contains("\nFAIL. The smaller of Cpk and Ppk is 1.26, 0.07 below") && out.contains("note: the process is not stable"), "{code} {study} {out}");
    // Ten points of 30 are more than chance gives, so a reason that names all of them changes nothing. A FAIL stays one with it, too.
    let all = signed("1, 4, 7, 10, 13, 18, 21, 24, 27, 30");
    for (step, most, want) in [(5.2, "26", 5), (6., "25", 1)] {
        let f = put(&d, "t.csv", &stepped(step));
        for job in ["study", "capability"] {
            let (code, out, err) = entropy(&d, &[&[job, f.as_str(), "x", "--least", "0", "--most", most][..], &all].concat());
            assert!(code == want && !out.contains("PASS."), "{job} {step}: {code} {out}{err}");
            assert!(if want == 5 { out.contains("10 of 30 points are beyond 3 sigma, and chance gives 2 or more in less than 1 study in 20") } else { out.contains("FAIL. The smaller of Cpk and Ppk is 1.26, 0.07 below") }, "{job} {step}: {out}");
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Three reasons hold back a PASS of the study and not one of the command. It says so in a note.
/// - The first six samples of the gaps: 6 points, against 100 and 420 Cpk 4.580 and Ppk 3.966.
/// - The 105 gaps in subgroups of 15: no chart of ranges, against 170 and 350 Cpk 2.216 and Ppk 2.128.
/// - 9.00, 11.00, 9.01, 11.01 to 9.14, 11.14: two clumps. The moving ranges are 15 times 2.00 and 14 times 1.99, so within is 57.86 / 29 /
///   1.128 = 1.76877, and against 0 and 20 Cpk is (20 - 10.07) / 5.30631 = 1.871. No value is 1 sigma from the mean. Jarque and Bera see no
///   sign (p = 0.084), and Anderson and Darling do (4.71, p under 0.001).
///
/// The indices and the two tests by python3.
#[test]
fn the_command_says_for_what_the_study_would_hold_its_pass_back() {
    let d = folder("lead-study-notes");
    let six: String = long().lines().take(31).map(|l| format!("{l}\n")).collect();
    let clumps = (0..30).fold("gap\n".to_string(), |s, i| s + &format!("{:.2}\n", if i % 2 == 0 { 9. } else { 11. } + 0.01 * f64::from(i / 2)));
    let (long, wide, two) = (long(), ["--size", "15"], ["--by", "sample"]);
    let cases: [(&str, &str, &[&str], [&str; 2], &str); 3] = [
        ("six.csv", six.as_str(), &two, ["100", "420"], "the control chart has 6 points, and 10 are the least"),
        ("wide.csv", long.as_str(), &wide, ["170", "350"], "the subgroups have more than 10 values, so there is no chart of their ranges"),
        ("clumps.csv", clumps.as_str(), &[], ["0", "20"], "the values are not normal (Anderson-Darling, p < 0.001)"),
    ];
    for (name, text, by, [least, most], why) in cases {
        let f = put(&d, name, text);
        let ask = |job: &str| entropy(&d, &[&[job, f.as_str(), "gap", "--least", least, "--most", most][..], by].concat());
        let (code, out, err) = ask("study");
        assert!(code == 5 && out.starts_with(&format!("Not checked: {why}")), "{name}: {code} {out}{err}");
        let (code, out, err) = ask("capability");
        assert!(code == 0 && out.contains("\nPASS. The smaller of Cpk and Ppk is "), "{name}: {code} {out}{err}");
        assert!(out.contains(&format!("note: {why}")) && out.contains("The study (entropy study) gives no PASS for this reason."), "{name}: {out}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Six samples of five are too few points to call a process stable, and thirty values are enough for the rest.
#[test]
fn too_few_points_are_not_called_stable() {
    let text: String = long().lines().take(31).map(|l| format!("{l}\n")).collect();
    let s = of(&text, 1, &By::Column(0), 100., 420.);
    assert_eq!((s.word, s.exit()), ("Not checked", 5));
    assert!(s.said.contains("6 points"), "{}", s.said);
    // Nothing was seen that is not stable, so the page does not say no.
    assert!(s.stable().is_none() && s.stable_words().starts_with("Stable: not shown."), "{}", s.stable_words());
    assert!(s.to_json()["stable"].is_null());
    // Twelve good readings: 30 is what is missing, and it is said at once.
    let few: String = cans().lines().take(13).map(|l| format!("{l}\n")).collect();
    let s = of(&few, 0, &By::Single, 11.75, 12.25);
    assert!(s.word == "Not checked" && s.said.contains("12 values") && s.stable() == Some(true), "{}", s.said);
}

/// The jump in one reading of a hundred: the answer names it. With 12.20 in row 2 it is 3.81 sigma out. Chance goes beyond 3.47 in only 1
/// study in 20, so no reason is accepted, and the answer no longer says how often chance does it. With 12.17 it is 3.25 sigma out, a
/// person may say why it stays, and the answer says how often chance alone does that (python3 for both).
#[test]
fn a_long_chart_says_what_chance_does() {
    let text = cans().replacen("12.02\n", "12.20\n", 1);
    let s = of(&text, 0, &By::Single, 11.0, 13.0);
    assert_eq!((s.word, s.stable()), ("Not checked", Some(false)), "{}", s.said);
    // This was "1 point in 370" until a person could sign. That sentence now stands only where chance is a fair explanation.
    assert!(s.said.contains("row 2, beyond 3 sigma") && s.said.contains("Row 2 is 3.81 sigma from the mean, and with 100 points chance goes beyond 3.47 in only 1 study in 20"), "{}", s.said);
    assert!(s.stable_words().starts_with("Stable: no. ") && s.stable_words().contains("100 points") && !s.stable_words().contains("1 point in 370"), "{}", s.stable_words());
    let s = of(&cans_with(&[(2, 12.17)]), 0, &By::Single, 11.0, 13.0);
    assert_eq!((s.word, s.stable()), ("Not checked", None), "{}", s.said);
    assert!(s.said.starts_with("Not checked: 1 of 100 points is beyond 3 sigma, and nobody has said why it stays: row 2 (3.25 sigma)."), "{}", s.said);
    assert!(s.stable_words().starts_with("Stable: not shown. 1 of 100 points is beyond 3 sigma: row 2.") && s.stable_words().contains("1 point in 370") && s.stable_words().contains("--points-stay \"2\""), "{}", s.stable_words());
}

/// How many good files the rule of one point stops. Drawn with python3 (random.gauss, limits from the values themselves as here): 0.234 of
/// 40,000 studies with 100 single readings, 0.122 with 50, and 0.147 with 25 subgroups of 5, the ranges counted. The page gives the number for limits
/// that are known, 1 - (1 - 0.0027)^n and so on: 24 % for 100 readings and, with 0.00461 for a range of 5, 14 % for 21 subgroups.
#[test]
fn the_page_says_how_many_good_studies_get_no_pass() {
    // 12.17 in place of 12.20: the number stands only where a person may sign, and 12.20 is too far out for that.
    let s = of(&cans_with(&[(2, 12.17)]), 0, &By::Single, 11.0, 13.0);
    assert!(s.stable_words().contains("up to about 24 % of the studies of a stable process with as many points have one"), "{}", s.stable_words());
    // The jump of 30 in sample 10, as above.
    let text: String = std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |v| format!("{},{}\n", i + 1, if i == 9 { v + 30 } else { *v })))).collect();
    let s = of(&text, 1, &By::Column(0), 170., 350.);
    // This jump is too far out, so the answer has no word on chance. The number of such a chart is the same as before.
    assert!(s.control.points.len() == 21 && !s.stable_words().contains("% of the studies"), "{}", s.stable_words());
    near(entropy::capstudy::false_alarms(&s.control), 0.14, 5e-3);
    // With subgroups the answer says that a range is out more often. The cans in fives with 0.07 more in rows 11 to 15: subgroup 3 is
    // 3.173 sigma out, under the 3.220 of 40 means and ranges (python3). 1 - 0.9973^20 x 0.99539^20 = 0.136.
    let higher: Vec<(usize, f64)> = (11..=15).map(|r| (r, CANS[r - 1] + 0.07)).collect();
    let s = of(&cans_with(&higher), 0, &By::Size(5), 11.75, 12.25);
    assert!(s.stable_words().contains("is there, and a range more often, so up to about 14 % of the studies") && s.stable_words().contains("the log for this subgroup"), "{}", s.stable_words());
    let rate = |n: usize| {
        let v: Vec<f64> = (0..n).map(|i| f64::from(i as u32 % 7)).collect();
        entropy::capstudy::false_alarms(&entropy::control::control(&v, None, &[]).unwrap())
    };
    // At or a little above what was drawn, and never below it.
    for (n, drawn) in [(10, 0.0202), (50, 0.1223), (100, 0.2336), (200, 0.4164)] {
        assert!(rate(n) >= drawn && rate(n) < drawn + 0.01, "{n}: {}", rate(n));
    }
    // A stable study has nothing to explain.
    assert!(!of(&cans(), 0, &By::Single, 11.0, 13.0).stable_words().contains("% of the studies"));
}

/// The cans with 12.17 in row 2. By python3: it is 3.25 sigma from the mean, Cpk is 1.628 and Ppk 1.607, and no other check sees more than
/// chance (the mean moves: p = 0.30 and 0.98, the spread changes: p = 0.94). The study and the command for the indices give one answer:
/// Not checked until somebody signs, and then a PASS with the reason and the name in its first line.
#[test]
fn a_named_person_can_say_why_a_point_stays() {
    let d = folder("lead-study-signed");
    let f = put(&d, "cans.csv", &cans_with(&[(2, 12.17)]));
    let ask = |job: &str, more: &[&str]| entropy(&d, &[&[job, f.as_str(), "weight", "--least", "11.75", "--most", "12.25"][..], more].concat());
    let open = "Not checked: 1 of 100 points is beyond 3 sigma, and nobody has said why it stays: row 2 (3.25 sigma). The indices are shown, and nothing is called good or bad.";
    let stay = "PASS. The smaller of Cpk and Ppk is 1.61, 0.28 above the 1.33 asked for. 1 of 100 points is beyond 3 sigma and stays: row 2. A. Smith looked at it: part and gauge checked again, same value.";
    for job in ["study", "capability"] {
        let (code, out, err) = ask(job, &[]);
        assert!(code == 5 && out.lines().any(|l| l == open) && !out.contains("PASS."), "{job}: {code} {out}{err}");
        let (code, out, err) = ask(job, &signed("2"));
        assert!(code == 0 && out.lines().any(|l| l == stay), "{job}: {code} {out}{err}");
    }
    assert!(ask("capability", &[]).1.contains("note: 1 of 100 points is beyond 3 sigma: row 2. There is no PASS then, here or in the study (entropy study), until a named person says why it stays."));
    let (_, out, _) = ask("study", &[&signed("row 2")[..], &["--to", "study.html"]].concat());
    assert!(out.starts_with(stay) && out.contains("Stable: accepted by A. Smith, not shown by the chart alone. 1 of 100 points is beyond 3 sigma: row 2 (3.25 sigma). Reason: part and gauge checked again, same value. The chart shows no other sign beyond chance. That is no proof that there is none."), "{out}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    for want in ["Points beyond 3 sigma that stay", "row 2", "12.17", "3.25 sigma", "Reason: part and gauge checked again, same value.", "Name: A. Smith", "Date: 2", "until a named person says why it stays"] {
        assert!(page.contains(want), "{want}: {page}");
    }
    let (_, out, _) = ask("study", &[&signed("2")[..], &["--json"]].concat());
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(j["result"] == "PASS" && j["stable"].is_null(), "{j:#}");
    let s = &j["points_stay"];
    assert!(s["rows"] == serde_json::json!([2]) && s["values"] == serde_json::json!([12.17]) && s["who"] == "A. Smith" && s["reason"] == "part and gauge checked again, same value", "{s:#}");
    near(s["sigmas"][0].as_f64().unwrap(), 3.25, 5e-3);
    // Without a signature there is nothing under that name, and the point is still named.
    let (_, out, _) = ask("study", &["--json"]);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(j["points_stay"].is_null() && j["stable"].is_null() && j["points_beyond_3_sigma"] == serde_json::json!(["row 2"]), "{j:#}");
    // The same with subgroups, where a mean or a range can be out. By python3: 0.07 more in rows 11 to 15 puts the mean of subgroup 3 at 3.17
    // sigma, and 12.17 and 11.88 in rows 38 and 39 put the range of subgroup 8 at 3.61.
    let higher: Vec<(usize, f64)> = (11..=15).map(|r| (r, CANS[r - 1] + 0.07)).collect();
    for (new, name, far) in [(higher, "3", "subgroup 3 (3.17 sigma)"), (vec![(38, 12.17), (39, 11.88)], "8", "subgroup 8 (range 3.61 sigma)")] {
        let f = put(&d, "fives.csv", &cans_with(&new));
        let ask = |more: &[&str]| entropy(&d, &[&["study", f.as_str(), "weight", "--size", "5", "--least", "11.75", "--most", "12.25"][..], more].concat());
        let (code, out, err) = ask(&[]);
        assert!(code == 5 && out.contains(&format!("nobody has said why it stays: {far}.")), "{code} {out}{err}");
        let (code, out, err) = ask(&signed(name));
        assert!(code == 0 && out.contains(&format!("1 of 20 points is beyond 3 sigma and stays: subgroup {name}. A. Smith looked at it")), "{code} {out}{err}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A reason counts for exactly the points that it names, and only with words and a name. It changes nothing else.
#[test]
fn a_signature_counts_for_its_own_points_only() {
    let d = folder("lead-study-signed-other");
    let f = put(&d, "cans.csv", &cans_with(&[(2, 12.17)]));
    let on = |f: &str, job: &str, more: &[&str]| entropy(&d, &[&[job, f, "weight", "--least", "11.75", "--most", "12.25"][..], more].concat());
    for job in ["study", "capability"] {
        for (points, given) in [("3", "row 3"), ("2, 3", "rows 2 and 3")] {
            let (code, out, err) = on(&f, job, &signed(points));
            assert!(code == 5 && out.contains(&format!("Not checked: the reason was given for {given}, and the point beyond 3 sigma is row 2.")) && !out.contains("PASS."), "{job} {points}: {code} {out}{err}");
        }
        for bad in [&["--points-stay", "2", "--because", "part checked"][..], &["--points-stay", "2", "--because", ".", "--who", "A. Smith"], &["--points-stay", "2", "--who", "A. Smith"], &["--points-stay", "2", "--because", "part checked", "--who", "."]] {
            let (code, out, err) = on(&f, job, bad);
            assert!(code == 2 && (out + &err).contains("--points-stay needs --because with a few words on what was checked, and --who with the name of the person who looked"), "{job} {bad:?}: {code} {err}");
        }
        assert_eq!(on(&f, job, &["--because", "part checked"]).0, 2, "a reason for no point");
        // No point is beyond 3 sigma: the PASS is the one without a reason, and it says that the reason was not used.
        let (code, out, err) = on(&put(&d, "good.csv", &cans()), job, &signed("2"));
        assert!(code == 0 && out.lines().any(|l| l == "PASS. The smaller of Cpk and Ppk is 1.70, 0.37 above the 1.33 asked for."), "{job}: {code} {out}{err}");
        assert!(out.contains("note: no point is beyond 3 sigma, so the reason for points that stay was not used."), "{job}: {out}");
    }
    // A word in place of a reading in another row holds the PASS back as before, also when the point is signed (row 2 is 3.21 sigma out then).
    let over: String = cans_with(&[(2, 12.17)]).lines().enumerate().map(|(i, l)| if i == 12 { "OVER\n".to_string() } else { format!("{l}\n") }).collect();
    let (code, out, err) = on(&put(&d, "over.csv", &over), "study", &signed("2"));
    assert!(code == 5 && out.starts_with("Not checked: 1 row") && !out.contains("PASS."), "{code} {out}{err}");
    let _ = std::fs::remove_dir_all(d);
}

/// A reason for a point says nothing about the shape of the values. The squares of 0/60, 13/60, 26/60 and so on (13 more each time, less 60
/// where it goes over) added to 10, with 11.30 in row 1. By python3: row 1 is 3.081 sigma out, under the 3.335 of 60 points, and no other check
/// sees more than chance (the mean moves: p = 0.41 and 0.97, the spread changes: p = 0.92). Against 8 and 14 Cpk is 2.525 and Ppk 2.455. Jarque
/// and Bera see no clear sign (6.82, under 9.21), and Anderson and Darling do (1.90, p = 0.0001). The study and the command for the indices both
/// say Not checked, signed or not.
#[test]
fn a_signature_does_not_make_values_normal() {
    let d = folder("lead-study-signed-skewed");
    let text = (0..60).fold("x\n".to_string(), |s, i| s + &format!("{:.2}\n", if i == 0 { 11.3 } else { 10. + (f64::from(i * 13 % 60) / 60.).powi(2) }));
    let f = put(&d, "skewed.csv", &text);
    for job in ["study", "capability"] {
        let ask = |more: &[&str]| entropy(&d, &[&[job, f.as_str(), "x", "--least", "8", "--most", "14"][..], more].concat());
        let (code, out, err) = ask(&[]);
        assert!(code == 5 && out.contains("Not checked: 1 of 60 points is beyond 3 sigma, and nobody has said why it stays: row 1 (3.08 sigma)."), "{job}: {code} {out}{err}");
        let (code, out, err) = ask(&signed("1"));
        assert!(code == 5 && out.contains("Not checked: the values are not normal (Anderson-Darling, p < 0.001), and Cpk assumes normal values.") && !out.lines().any(|l| l.trim_start().starts_with("PASS")), "{job}: {code} {out}{err}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Where the chart shows more than chance explains no reason is accepted. The numbers by python3, and in every file the indices are above
/// 1.33:
/// - too far: 12.20 in row 2 is 3.81 sigma out, and the limit of 100 points is 3.474.
/// - too many: 12.17 in row 2 and 12.18 in row 40 are 3.15 and 3.35 sigma out. Two of 100 come in 0.030 of the good studies.
/// - the mean moves: 12.18 in row 2, and rows 81 to 100 are each 0.05 higher. Only row 2 is out (3.27), and von Neumann's p is 0.032.
/// - the spread changes: rows 81 to 100 are 2.1 times as far from 12. Only row 83 is out (3.37), and Bartlett's p is 0.023.
/// - the gaps with 310 in place of 280 in sample 7: its mean is inside, its range is out, and that reading is 3.81 sigma from the mean, with
///   3.487 as the limit of 105 readings.
#[test]
fn a_signature_is_refused_when_the_chart_shows_more_than_chance() {
    let d = folder("lead-study-refused");
    let mut moved: Vec<(usize, f64)> = (81..=100).map(|r| (r, CANS[r - 1] + 0.05)).collect();
    moved.push((2, 12.18));
    let wide = [11.89, 11.98, 11.83, 12.13, 12.06, 12.13, 12.11, 12.08, 12.06, 11.96, 12.11, 12.11, 12.11, 11.92, 12.00, 11.92, 11.92, 12.00, 12.02, 11.96];
    let spread: Vec<(usize, f64)> = wide.iter().enumerate().map(|(i, v)| (81 + i, *v)).collect();
    assert_eq!(GAPS[6][0], 280);
    let gaps: String = std::iter::once("weight,sample\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().enumerate().map(move |(k, v)| format!("{},{}\n", if (i, k) == (6, 0) { 310 } else { *v }, i + 1)))).collect();
    let (cans, sample) = (["--least", "11.75", "--most", "12.25"], ["--least", "170", "--most", "350", "--by", "sample"]);
    let cases: [(&str, String, &str, &[&str], &str); 5] = [
        ("far", cans_with(&[(2, 12.20)]), "2", &cans, "row 2, beyond 3 sigma. Find the cause first, then measure again. Row 2 is 3.81 sigma from the mean, and with 100 points chance goes beyond 3.47 in only 1 study in 20"),
        ("many", cans_with(&[(2, 12.17), (40, 12.18)]), "2, 40", &cans, "Find the cause first, then measure again. 2 of 100 points are beyond 3 sigma, and chance gives 2 or more in less than 1 study in 20"),
        ("mean", cans_with(&moved), "2", &cans, "row 2, beyond 3 sigma. Find the cause first, then measure again. The mean moves during the study (p = 0.032)"),
        ("spread", cans_with(&spread), "83", &cans, "Find the cause first, then measure again. The spread changes during the study (p = 0.023)"),
        ("reading", gaps, "7", &sample, "Find the cause first, then measure again. A reading in subgroup 7 is 3.81 sigma from the mean, and with 105 readings chance goes beyond 3.49 in only 1 study in 20"),
    ];
    for (name, text, points, more, why) in cases {
        let f = put(&d, &format!("{name}.csv"), &text);
        for job in ["study", "capability"] {
            for sign in [&[] as &[&str], &signed(points)] {
                let (code, out, err) = entropy(&d, &[&[job, f.as_str(), "weight"][..], more, sign].concat());
                let line = out.lines().find(|l| l.starts_with("Not checked: the process is not stable: ")).unwrap_or_default();
                assert!(code == 5 && line.ends_with(&format!("{why}. The indices are shown, and nothing is called good or bad.")) && !out.contains("PASS."), "{name} {job} {sign:?}: {code} {out}{err}");
                if job == "study" {
                    assert!(out.contains("Stable: no. The process is not stable: ") && !out.contains("1 point in 370"), "{name}: {out}");
                    assert_eq!(out.contains("The reason of A. Smith does not change this."), !sign.is_empty(), "{name}: {out}");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The page names the rows that were left out and the reason, and without a reason a word in place of a reading passes nothing.
#[test]
fn the_page_names_the_rows_that_were_left_out() {
    let d = folder("lead-study-left");
    let text = |cell: &str| cans().lines().enumerate().map(|(i, l)| if i == 12 { format!("{cell}\n") } else { format!("{l}\n") }).collect::<String>();
    let f = put(&d, "cans.csv", &text("OVER"));
    let ask = ["study", f.as_str(), "weight", "--least", "11.75", "--most", "12.25"];
    let (code, out, err) = entropy(&d, &ask);
    assert!(code == 5 && out.starts_with("Not checked: 1 row") && out.contains("Stable: not shown. 1 of 100 readings"), "{code} {out}{err}");
    let f = put(&d, "empty.csv", &text("n/a"));
    let ask = ["study", f.as_str(), "weight", "--least", "11.75", "--most", "12.25"];
    let (code, out, err) = entropy(&d, &[&ask[..], &["--leave-out", "scale was off", "--to", "study.html"]].concat());
    assert_eq!(code, 0, "{out}{err}");
    let first = out.lines().next().unwrap_or_default();
    assert!(first.starts_with("PASS.") && first.ends_with("1 of 100 readings was left out by the person who made this study."), "{out}");
    let page = std::fs::read_to_string(d.join("study.html")).unwrap();
    assert!(page.contains("<h2>Rows left out</h2>") && page.contains("row 12 (empty or n/a)") && page.contains("Reason: scale was off"), "{page}");
    let _ = std::fs::remove_dir_all(d);
}
