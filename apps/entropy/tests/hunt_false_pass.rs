//! Inputs that gave a PASS, or an exit code of 0, where the data did not show it. Each test also holds a good input that still passes.

mod close_common;
use close_common::*;

/// Three temperatures, of which the second was not written down. The largest of the two that are there is 30, and that says nothing about
/// the one that is missing. With 25 in its place the largest is 30 of three, and it is at most 80.
#[cfg(feature = "sql")]
#[test]
fn a_tile_does_not_pass_over_a_blank_cell() {
    let d = folder("tile-blank");
    let dash = |sql: &str, most: &str| format!("title = \"T\"\nfiles = [\"runs.csv\"]\n[[tile]]\ntitle = \"Hottest\"\nsql = \"{sql}\"\nmost = {most}\n");
    let page = |name: &str| std::fs::read_to_string(d.join(name)).unwrap();
    put(&d, "runs.csv", "t,temp\n0,20\n1,\n2,30\n");
    put(&d, "dash.toml", &dash("select max(temp) from runs", "80"));
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "blank.html"]);
    let html = page("blank.html");
    assert!(code == 5 && html.contains("Not checked, at most 80") && html.contains("1 of 3 cells of temp in runs are blank") && !html.contains("PASS"), "{code} {o}{e}{html}");
    // A value over the limit was seen, so this stays a FAIL.
    put(&d, "dash.toml", &dash("select max(temp) from runs", "25"));
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "over.html"]);
    assert!(code != 0 && page("over.html").contains("FAIL, at most 25"), "{code} {o}{e}");
    // The blank cell is in a column that the question does not ask for, or the question says that it leaves the blank cells out.
    for (k, sql) in ["select max(t) from runs", "select max(temp) from runs where temp is not null", "select count(*) from runs where temp is null"].iter().enumerate() {
        put(&d, "dash.toml", &dash(sql, "80"));
        let name = format!("fine{k}.html");
        let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", &name]);
        assert!(code == 0 && page(&name).contains("PASS, at most 80"), "{sql}: {code} {o}{e}");
    }
    put(&d, "runs.csv", "t,temp\n0,20\n1,25\n2,30\n");
    put(&d, "dash.toml", &dash("select max(temp) from runs", "80"));
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "whole.html"]);
    assert!(code == 0 && page("whole.html").contains("PASS, at most 80"), "{code} {o}{e}");
    // Nothing is over a limit of inf, so it is none.
    put(&d, "dash.toml", &dash("select max(temp) from runs", "inf"));
    let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "inf.html"]);
    assert!(code == 2 && e.contains("not nan or inf"), "{code} {o}{e}");
}

/// Which blank cells count. The blank temp stands in the row of station B, whose state is off. A question about station A never sees it. The
/// last temperature is 30, in a row of its own. The verdict of the row at t = 1 was not written down either, and it may be a fail.
#[cfg(feature = "sql")]
#[test]
fn a_tile_counts_the_blank_cells_of_the_rows_that_it_asks_for() {
    let d = folder("tile-rows");
    put(&d, "runs.csv", "t,station,state,temp,verdict\n0,A,on,20,pass\n1,B,off,,\n2,A,on,30,pass\n");
    let go = |sql: &str| {
        put(&d, "dash.toml", &format!("title = \"T\"\nfiles = [\"runs.csv\"]\n[[tile]]\ntitle = \"One\"\nsql = '''{sql}'''\nmost = 80\n"));
        let _ = std::fs::remove_file(d.join("page.html"));
        let (code, o, e) = entropy(&d, &["dashboard", "dash.toml", "--to", "page.html"]);
        (code, format!("{o}{e}{}", std::fs::read_to_string(d.join("page.html")).unwrap()))
    };
    for sql in [
        "select max(temp) from runs where station = 'A'",
        "select max(r.temp) from runs as r where r.station = 'A' and r.state = 'on' -- the furnace",
        "select count(*) from runs where state = 'on' and temp > 80",
        "select temp from runs order by t desc limit 1",
        "select count(temp) from runs",
        "select max(coalesce(temp, 0)) from runs",
        "select max(t) as temp from runs",
        "select count(*) from runs where state = 'temp'",
    ] {
        let (code, said) = go(sql);
        assert!(code == 0 && said.contains("PASS, at most 80"), "{sql}: {code} {said}");
    }
    for (sql, says) in [
        ("select max(temp) from runs where station = 'B' or t = 0", "1 of 2 cells of temp in runs are blank"),
        ("select count(*) from runs where temp > 80", "1 of 1 cells of temp in runs are blank"),
        ("select count(*) from runs where verdict = 'fail'", "1 of 1 cells of verdict in runs are blank"),
        ("select max(\"temp\") from runs", "1 of 3 cells of temp in runs are blank"),
        ("select max(runs.temp) from runs", "1 of 3 cells of temp in runs are blank"),
        ("select case when temp > 80 then 99 else 0 end from runs order by t limit 1", "1 of 3 cells of temp in runs are blank"),
    ] {
        let (code, said) = go(sql);
        assert!(code == 5 && said.contains(says) && said.contains("Not checked, at most 80"), "{sql}: {code} {said}");
    }
}

/// The check of a pipeline is a verdict too: "no more than 80" was passed over the temperature that nobody wrote down.
#[cfg(feature = "sql")]
#[test]
fn a_pipeline_does_not_pass_a_check_over_a_blank_cell() {
    let d = folder("flow-blank");
    let go = |check: &str, table: &str| {
        put(&d, "runs.csv", table);
        put(&d, "f.flow", &format!("name = \"x\"\n[[step]]\nname = \"limit\"\nfrom = [\"runs.csv\"]\ncheck = \"{check}\"\n"));
        let (code, o, e) = entropy(&d, &["flow", "f.flow"]);
        (code, o + &e)
    };
    let (blank, whole) = ("t,temp\n0,20\n1,\n2,30\n", "t,temp\n0,20\n1,25\n2,30\n");
    for check in ["select max(temp) <= 80 from runs", "select count(*) = 0 from runs where temp > 80"] {
        let (code, said) = go(check, blank);
        assert!(code == 1 && said.contains("cells of temp in runs are blank") && !said.contains("Passed"), "{check}: {code} {said}");
        assert_eq!(go(check, whole).0, 0, "{check}");
    }
    let (code, said) = go("select max(temp) <= 80 from runs where temp is not null", blank);
    assert_eq!(code, 0, "{said}");
}

/// 400 parts after the fix, one of them bad and one that nobody looked at. 1 of 400 is 0.25 %, but the part without an entry was counted
/// as good. With the entry it is 0.25 % of parts that were all looked at.
#[cfg(feature = "sql")]
#[test]
fn a_proof_does_not_count_a_blank_cell_as_good() {
    let d = folder("proof-blank");
    let act = |s: &str| format!("[[{s}]]\naction = \"a\"\nowner = \"Ada\"\ndue = \"2026-11-20\"\ndone = \"2026-11-19\"\n");
    let record = format!("number = \"C-1\"\ncustomer = \"K\"\npart = \"P\"\nreceived = \"2026-11-01\"\nproblem = \"open joints\"\nextent = \"9 parts\"\nteam = [\"Ada\"]\nanswered = \"2026-12-01\"\nclosed = \"2026-12-02\"\nclosed_by = \"Ada\"\n{}[cause]\nwhy = \"w\"\nevidence = \"e\"\nescape = \"s\"\nescape_evidence = \"f\"\n{}[proof]\nquestion = \"select 100.0 * sum(bad) / count(*) < 0.5 from after\"\nfiles = [\"after.csv\"]\nseen = \"2026-11-25\"\n{}", act("containment"), act("corrective"), act("preventive"));
    put(&d, "c.toml", &record);
    let after = |blank: bool| format!("serial,bad\n{}", (1..=400).map(|i| format!("{i},{}\n", if i == 9 { "1" } else if i == 10 && blank { "" } else { "0" })).collect::<String>());
    put(&d, "after.csv", &after(true));
    let (code, o, e) = entropy(&d, &["capa", "c.toml", "--on", "2026-12-20"]);
    assert!(code != 0 && o.contains("open  D6 proof: 1 of 400 cells of bad in after are blank"), "{code} {o}{e}");
    put(&d, "after.csv", &after(false));
    let (code, o, e) = entropy(&d, &["capa", "c.toml", "--on", "2026-12-20"]);
    assert!(code == 0 && o.contains("is true in after.csv"), "{code} {o}{e}");
}

/// The sentence behind an if is a verdict. The largest of 20, nothing and 30 is not known to be at most 80.
#[cfg(feature = "sql")]
#[test]
fn a_report_says_that_its_yes_left_a_blank_cell_out() {
    let d = folder("write-blank");
    put(&d, "r.md", "files: runs.csv\n{{ if select max(temp) <= 80 from runs }}It holds.{{ else }}It does not.{{ end }}\n");
    put(&d, "runs.csv", "t,temp\n0,20\n1,\n2,30\n");
    let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "blank.md"]);
    let text = std::fs::read_to_string(d.join("blank.md")).unwrap();
    assert!(code == 5 && o.contains("1 of 3 cells of temp in runs are blank") && text.contains("Careful: 1 of 3 cells of temp"), "{code} {o}{e}{text}");
    // The same the other way round: the good sentence stands behind the else.
    put(&d, "other.md", "files: runs.csv\n{{ if select max(temp) > 80 from runs }}Too hot.{{ else }}It holds.{{ end }}\n");
    let (code, o, e) = entropy(&d, &["write", "other.md", "--to", "other-made.md"]);
    assert!(code == 5 && o.contains("1 of 3 cells of temp in runs are blank"), "{code} {o}{e}");
    put(&d, "runs.csv", "t,temp\n0,20\n1,25\n2,30\n");
    let (code, o, e) = entropy(&d, &["write", "r.md", "--to", "whole.md"]);
    let text = std::fs::read_to_string(d.join("whole.md")).unwrap();
    assert!(code == 0 && text.contains("It holds.") && !text.contains("Careful"), "{code} {o}{e}{text}");
}

/// Five runs of five readings, 10, 11, 12, 11 and 10 A with a small step for each run, so all lie from 0 to 13 A. In the second run the
/// middle reading was not written down: the largest of the other four is 11.1, and the one that is missing may have been over 13.
#[cfg(feature = "sql")]
#[test]
fn a_run_with_a_blank_reading_is_not_inside_of_its_limits() {
    let d = folder("runs-blank");
    std::fs::create_dir(d.join("runs")).unwrap();
    for (k, more) in [0_f64, 0.1, 0.05, 0.12, 0.02].into_iter().enumerate() {
        put(&d.join("runs"), &format!("run{}.csv", k + 1), &[10_f64, 11., 12., 11., 10.].iter().enumerate().fold("time (s),amps (A)\n".to_string(), |s, (i, v)| s + &format!("{i},{:.2}\n", *v + more)));
    }
    let go = |to: &str| entropy(&d, &["testruns", "runs", "--least", "0", "--most", "13", "--to", to]);
    let (code, o, e) = go("whole.html");
    assert!(code == 0 && std::fs::read_to_string(d.join("whole.html")).unwrap().contains("Nothing was left unchecked"), "{code} {o}{e}");
    put(&d.join("runs"), "run2.csv", "time (s),amps (A)\n0,10.10\n1,11.10\n2,\n3,11.10\n4,10.10\n");
    let (code, o, e) = go("blank.html");
    assert!(code == 5 && o.contains("Not checked: run2.csv: 1 of 5 cells of amps (A) have no number"), "{code} {o}{e}");
    let page = std::fs::read_to_string(d.join("blank.html")).unwrap();
    assert!(page.matches(">inside</td>").count() == 4 && page.contains("<td class=\"open\">Not checked</td>"), "{page}");
    // A reading beyond the limit was seen in that run, so it is a FAIL.
    put(&d.join("runs"), "run2.csv", "time (s),amps (A)\n0,10.10\n1,14\n2,\n3,11.10\n4,10.10\n");
    let (code, o, e) = go("over.html");
    assert!(code == 1 && o.contains("outside of the limits"), "{code} {o}{e}");
}

/// Twenty readings of 10 +- 0.1 have the mean 10 and the standard deviation 0.1 sqrt(20 / 19) = 0.1026, so the limits are 9.692 and 10.308.
/// The reading of 12 is far outside, and it was written under "w100" or under no name, so it was left out and the standard was in control.
#[test]
fn a_reading_of_a_standard_written_another_way_is_not_left_out_in_silence() {
    let d = folder("std-name");
    let base: String = (0..22).map(|i| format!("2026-01-{:02},W100,{},ann\n", i + 1, if i % 4 < 2 { "10.1" } else { "9.9" })).collect();
    let go = |more: &str| {
        let f = put(&d, "r.csv", &format!("at,standard,value,by\n{base}{more}"));
        entropy(&d, &["checkstd", &f, "--baseline", "20", "--standard", "W100"])
    };
    // Another standard in the same record is another matter.
    let (code, o, e) = go("2026-01-23,ring,5.01,ann\n");
    assert!(code == 0 && o.contains("In control: 2 readings"), "{code} {o}{e}");
    for (name, says) in [("w100", "row 23 is a reading of w100, which may be W100"), ("W-100", "row 23 is a reading of W-100"), ("", "row 23 does not say which standard")] {
        let (code, o, e) = go(&format!("2026-01-23,{name},12,ann\n"));
        assert!(code == 5 && o.contains(says) && !o.contains("In control"), "{name}: {code} {o}{e}");
    }
    // Two masses, 1.0 g and 10 g, are not one name written in two ways.
    let f = put(&d, "g.csv", &format!("at,standard,value,by\n{}2026-01-23,1.0 g,1.02,ann\n", base.replace("W100", "10 g")));
    let (code, o, e) = entropy(&d, &["checkstd", &f, "--baseline", "20", "--standard", "10 g"]);
    assert!(code == 0 && o.contains("In control: 2 readings"), "{code} {o}{e}");
    // Under its own name it is out of control, whatever else is open.
    let (code, o, e) = go("2026-01-23,W100,12,ann\n2026-01-24,w100,10,ann\n");
    assert!(code == 1 && o.contains("outside: reading 23"), "{code} {o}{e}");
}

/// The log ends before the last good calibration, so it holds no part that the gauge read in the days that count. No accepted part changes
/// in an empty list, and that says nothing.
#[test]
fn a_log_without_a_reading_in_the_days_that_count_judges_no_part() {
    let d = folder("impact-empty");
    let ask = |rows: &str| {
        let f = put(&d, "log.csv", &format!("gauge,at,part,value,least,most\n{rows}"));
        entropy(&d, &["calimpact", &f, "--gauge", "m1", "--good", "2026-03-01", "--found", "2026-03-04", "--error", "0.05"])
    };
    let (code, o, e) = ask("m1,2026-02-01,p1,10.02,10,10.1\n");
    assert!(code == 5 && o.contains("0 readings between") && o.contains("no reading by m1 between the two days") && !o.contains("No accepted part"), "{code} {o}{e}");
    // 10.08 less 0.05 is 10.03, inside of 10 to 10.1.
    let (code, o, e) = ask("m1,2026-02-01,p1,10.02,10,10.1\nm1,2026-03-02,p2,10.08,10,10.1\n");
    assert!(code == 0 && o.contains("No accepted part changes"), "{code} {o}{e}");
}

/// The eight runs of the experiment again as the new runs. The model was made of them, so they lie inside and confirm nothing. A run that
/// was made after it, 34 at both high settings where 31 +- 4.8 is expected, does.
#[test]
fn the_runs_of_an_experiment_do_not_confirm_it() {
    let d = folder("confirm-self");
    let runs = "y,a,b\n10,5,1\n12,5,1\n20,9,1\n22,9,1\n14,5,2\n16,5,2\n30,9,2\n32,9,2\n";
    let f = put(&d, "x.csv", runs);
    let copy = put(&d, "copy.csv", runs);
    let new = put(&d, "new.csv", "y,a,b\n34,9,2\n");
    let turned = put(&d, "turned.csv", "a,b,y\n9,2,32\n9,2,30\n5,2,16\n5,2,14\n9,1,22\n9,1,20\n5,1,12\n5,1,10\n");
    for same in [&f, &copy, &turned] {
        let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b", "--confirm", same]);
        assert!(code == 5 && o.contains("holds the runs of the experiment itself") && !o.contains("agree with the model"), "{code} {o}{e}");
    }
    let (code, o, e) = entropy(&d, &["effects", &f, "y", "--on", "a,b", "--confirm", &new]);
    assert!(code == 0 && o.contains("agree with the model"), "{code} {o}{e}");
}

/// Twenty five readings of 10 from a gauge that is stuck, on a master part of 12. They break no rule, have no trend, and the bias of 2 has no
/// t because nothing varies, so the gauge was STABLE. The twenty readings about 10 of the good gauge are those of row 112.
#[test]
fn a_gauge_that_is_stuck_is_not_stable() {
    let d = folder("stuck");
    let f = put(&d, "stuck.csv", &format!("v\n{}", "10\n".repeat(25)));
    for more in [&["--reference", "12"][..], &[]] {
        let (code, o, e) = entropy(&d, &[&["stability", f.as_str(), "v"][..], more].concat());
        assert!(code == 5 && o.contains("Not checked: the readings do not vary") && !o.contains("STABLE"), "{code} {o}{e}");
    }
    let good = put(&d, "good.csv", "v\n10.02\n9.91\n9.96\n10\n10.07\n10\n9.92\n10.02\n9.94\n10.06\n9.99\n10.09\n9.99\n9.95\n9.93\n9.98\n10.02\n10.06\n10.01\n9.96\n");
    let (code, o, e) = entropy(&d, &["stability", &good, "v"]);
    assert!(code == 0 && o.contains("STABLE:"), "{code} {o}{e}");
}

/// Two lots, 5 5 5 and 9 9 9. The spread within a lot is 0, so both limits are the mean of 7 and neither lot was seen to be off it. A column
/// of one value has no limits either.
#[test]
fn a_control_chart_without_limits_does_not_pass() {
    let d = folder("control-flat");
    let lots = put(&d, "lots.csv", "x,lot\n5,A\n5,A\n5,A\n9,B\n9,B\n9,B\n");
    let one = put(&d, "one.csv", &format!("x\n{}", "7\n".repeat(12)));
    for args in [&["control", lots.as_str(), "x", "--by", "lot"][..], &["control", one.as_str(), "x"]] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 5 && o.starts_with("Not checked: the values do not vary") && !o.contains("No point breaks"), "{args:?}: {code} {o}{e}");
        let (code, o, e) = entropy(&d, &[args, &["--json"]].concat());
        assert!(code == 5 && o.contains("Not checked: the values do not vary"), "{args:?}: {code} {o}{e}");
    }
    let good = put(&d, "good.csv", "x\n10\n11\n10\n11\n10\n11\n10\n11\n10\n");
    let (code, o, e) = entropy(&d, &["control", &good, "x"]);
    assert!(code == 0 && o.starts_with("No point breaks a run rule."), "{code} {o}{e}");
}

/// One person, written as Ann and as ann, is one operator and one appraiser. Five parts from 100 to 500 read as +0 and +2, then +1 and +3, are
/// 0.85 % of the study variation (worked out in r4_109_grr.rs), and twenty items rated alike twice have a kappa of 1. With a second person
/// under the second name both pass.
#[test]
fn one_person_written_two_ways_is_not_two() {
    let d = folder("one-person");
    let study = |second: &str| (1..=5).map(|p| format!("{p},Ann,{}\n{p},Ann,{}\n{p},{second},{}\n{p},{second},{}\n", 100 * p, 100 * p + 2, 100 * p + 1, 100 * p + 3)).collect::<String>();
    let calls = |second: &str| (1..=20).map(|i| { let w = if i % 2 == 0 { "good" } else { "bad" }; format!("{i},Ann,{w}\n{i},{second},{w}\n") }).collect::<String>();
    for (second, want) in [("ann", 5), ("Bob", 0)] {
        let f = put(&d, "grr.csv", &format!("part,operator,reading\n{}", study(second)));
        let (code, o, e) = entropy(&d, &["grr", &f, "--part", "part", "--operator", "operator", "--value", "reading"]);
        assert!(code == want && o.contains("PASS.") == (want == 0) && o.contains("differ only in capitals") == (want == 5), "{second}: {code} {o}{e}");
        // The expanded study: 2 for the readings and 0.5 for the operators of 25002, which is 1 % of the study.
        let (code, o, e) = entropy(&d, &["grrx", &f, "--part", "part", "--by", "operator", "--value", "reading"]);
        assert!(code == want && o.contains("PASS.") == (want == 0) && o.contains("differ only in capitals") == (want == 5), "{second}: {code} {o}{e}");
        let (_, o, e) = entropy(&d, &["emp", &f, "--part", "part", "--operator", "operator", "--value", "reading"]);
        assert!(o.contains("differ only in capitals") == (want == 5), "{second}: {o}{e}");
        let f = put(&d, "calls.csv", &format!("item,who,call\n{}", calls(second)));
        let (code, o, e) = entropy(&d, &["agreement", &f, "--item", "item", "--appraiser", "who", "--rating", "call"]);
        assert!(code == want && o.contains("PASS.") == (want == 0) && o.contains("differ only in capitals") == (want == 5), "{second}: {code} {o}{e}");
    }
}

/// Two runs that were called the same, or inside of a limit, where the files do not say so.
#[test]
fn runs_are_not_the_same_where_a_unit_or_a_limit_is_not_there() {
    let d = folder("runs-same");
    let go = |a: &str, b: &str, end: &str| {
        let (fa, fb) = (put(&d, &format!("a.{end}"), a), put(&d, &format!("b.{end}"), b));
        let (code, o, e) = entropy(&d, &["runs", "--a", &fa, "--b", &fb]);
        (code, o + &e)
    };
    let ms = "name,value,unit,high\nlatency,40,ms,50\n";
    // 40 ms and a bare 40.
    let (code, said) = go(ms, "name,value\nlatency,40\n", "csv");
    assert!(code == 5 && said.contains("side A gives the unit ms, and side B gives none"), "{code} {said}");
    assert_eq!(go(ms, ms, "csv").0, 0);
    // The low limit of 0.95 was cut to 0.9, and 0.92 is over that.
    let acc = |end: &str| format!("name,value,low\nloss,0.1,\nacc,0.92,{end}");
    let (code, said) = go("name,value\nloss,0.1\nacc,0.92\n", &acc("0.9"), "csv");
    assert!(code == 5 && said.contains("line end"), "{code} {said}");
    assert_eq!(go("name,value\nloss,0.1\nacc,0.92\n", &acc("0.9\n"), "csv").0, 0);
    // The same cut right before the limit.
    let (code, said) = go("name,value\nloss,0.1\nacc,0.92\n", &acc(""), "csv");
    assert!(code == 5 && said.contains("line end"), "{code} {said}");
    // A limit of "nan" in JSON, and a loss that broke down in both runs.
    let (code, said) = go("{\"acc\": 0.9}\n", "{\"acc\": {\"value\": 0.9, \"high\": \"nan\"}}\n", "json");
    assert!(code == 2 && said.contains("high is not a number"), "{code} {said}");
    let broken = "{\"loss\": \"NaN\", \"acc\": 0.9, \"model\": \"resnet\"}\n";
    let (code, said) = go(broken, broken, "json");
    assert!(code == 5 && said.contains("unchecked loss"), "{code} {said}");
}

/// Every change is the same under a tolerance of inf, and a run is always the same as itself.
#[test]
fn a_run_is_not_held_against_itself_or_a_tolerance_without_end() {
    let d = folder("runs-self");
    let (a, b) = (put(&d, "a.csv", "name,value\nacc,0.5\n"), put(&d, "b.csv", "name,value\nacc,0.9\n"));
    let (code, o, e) = entropy(&d, &["runs", "--a", &a, "--b", &b, "--abs-tol", "inf"]);
    assert!(code == 2 && e.contains("--abs-tol needs a number"), "{code} {o}{e}");
    let (code, o, e) = entropy(&d, &["runs", "--a", &a, "--b", "a.csv"]);
    assert!(code == 2 && e.contains("a.csv is given twice"), "{code} {o}{e}");
    assert_eq!(entropy(&d, &["runs", "--a", &a, "--b", &b, "--abs-tol", "0.5"]).0, 0);
}

/// 10 to 14 with one blank: Tukey's fences are about 7.5 and 17.5, so nothing that was read stands out, and the blank was passed over
/// with exit 0. The value that belongs there may be 60, which does.
#[test]
fn a_blank_cell_is_not_passed_as_no_outlier() {
    let d = folder("outlier-blank");
    let table = |last: &str| format!("id,x\n1,10\n2,11\n3,12\n4,12\n5,13\n6,13\n7,14\n8,14\n9,{last}\n");
    let go = |last: &str| {
        let f = put(&d, "o.csv", &table(last));
        let (code, o, e) = entropy(&d, &["outliers", &f, "x"]);
        (code, o + &e)
    };
    let (code, said) = go("");
    assert!(code == 5 && said.contains("Not checked: 1 of 9 cells of x is blank (row 9)"), "{code} {said}");
    // With a 10 the quartiles are 11 and 13, so the fences are 8 and 16. With a 12 they are 12 and 13, and the 10 is outside 10.5.
    let (code, said) = go("10");
    assert!(code == 0 && said.contains("No outlier by this rule."), "{code} {said}");
    assert_eq!((go("12").0, go("60").0), (1, 1));
}

/// A table with names and no rows had no missing value, no repeated row and columns of one type, all with exit 0.
#[test]
fn a_table_without_rows_is_not_clean() {
    let d = folder("no-rows");
    let (none, one) = (put(&d, "none.csv", "id,x\n"), put(&d, "one.csv", "id,x\n1,10\n2,11\n"));
    for cmd in ["missing", "dupes", "types"] {
        let (code, o, e) = entropy(&d, &[cmd, &none]);
        assert!(code == 5 && o.contains("Not checked: the table has names and no rows"), "{cmd}: {code} {o}{e}");
        assert_eq!(entropy(&d, &[cmd, &one]).0, 0, "{cmd}");
    }
}

/// Twelve readings of exactly 5 are a stuck sensor. With --run 20 there can be no such run in twelve rows, and it was exit 0.
#[test]
fn a_stuck_run_longer_than_the_table_is_not_checked() {
    let d = folder("stuck-long");
    let f = put(&d, "k.csv", &format!("v\n{}", "5.0\n".repeat(12)));
    let (code, o, e) = entropy(&d, &["drift", &f, "v", "--run", "20"]);
    assert!(code == 5 && o.contains("Not checked: 12 rows cannot hold 20 readings in a row"), "{code} {o}{e}");
    assert_eq!(entropy(&d, &["drift", &f, "v", "--run", "12"]).0, 1);
    // Twelve that go up and down between 5 and 6 are fine: no run of 12, and no line.
    let g = put(&d, "g.csv", &format!("v\n{}", "5.0\n6.0\n6.0\n5.0\n".repeat(3)));
    assert_eq!(entropy(&d, &["drift", &g, "v", "--run", "12"]).0, 0);
}

/// N has 10 and a blank in month 1. The sum 10 is of one of the two, and it was written with exit 0 and no word of it.
#[test]
fn a_sum_over_a_blank_cell_says_so() {
    let d = folder("pivot-blank");
    let go = |cell: &str, agg: &str| {
        let f = put(&d, "l.csv", &format!("region,month,sales\nN,1,10\nN,1,{cell}\nS,1,5\n"));
        let to = d.join(format!("{agg}{cell}.csv")).to_string_lossy().into_owned();
        let (code, o, e) = entropy(&d, &["pivot", &f, "--rows", "region", "--cols", "month", "--values", "sales", "--agg", agg, "--to", &to]);
        (code, o + &e)
    };
    let (code, said) = go("", "sum");
    assert!(code == 5 && said.contains("Not checked: 1 cell in sales is blank (row 2) and left out of the sums"), "{code} {said}");
    assert_eq!(go("30", "sum").0, 0);
    // A count is of the cells that hold something, so a blank takes nothing from it.
    assert_eq!(go("", "count").0, 0);
}

/// The largest of 20, nothing and 30 is written into a sentence as 30. It is the largest of two cells of three, and the report, the answer
/// of sql and the table of derive said nothing of it.
#[cfg(feature = "sql")]
#[test]
fn a_number_over_a_blank_cell_is_said_in_a_sentence_and_in_an_answer() {
    let d = folder("blank-said");
    put(&d, "r.md", "files: runs.csv\nThe most was {{ select max(temp) from runs }}.\n");
    put(&d, "t.md", "files: runs.csv\n{{ table select max(temp) as top from runs }}\n");
    let says = "1 of 3 cells of temp in runs are blank";
    put(&d, "runs.csv", "t,temp\n0,20\n1,\n2,30\n");
    for (from, to) in [("r.md", "r-blank.md"), ("t.md", "t-blank.md")] {
        let (code, o, e) = entropy(&d, &["write", from, "--to", to]);
        assert!(code == 5 && o.contains(says) && std::fs::read_to_string(d.join(to)).unwrap().contains(says), "{from}: {code} {o}{e}");
    }
    // An answer is no verdict: the code stays 0, and the blank cell is said.
    let q = "select max(temp) as top from runs";
    let (code, o, e) = entropy(&d, &["sql", q, "runs.csv"]);
    assert!(code == 0 && o.contains("30") && e.contains(says), "{code} {o}{e}");
    let (code, o, e) = entropy(&d, &["derive", q, "runs.csv", "--to", "top.csv"]);
    assert!(code == 0 && e.contains(says), "{code} {o}{e}");
    put(&d, "runs.csv", "t,temp\n0,20\n1,25\n2,30\n");
    for (from, to) in [("r.md", "r-whole.md"), ("t.md", "t-whole.md")] {
        let (code, o, e) = entropy(&d, &["write", from, "--to", to]);
        assert!(code == 0 && !o.contains("blank"), "{from}: {code} {o}{e}");
    }
    let (code, _, e) = entropy(&d, &["sql", q, "runs.csv"]);
    assert!(code == 0 && !e.contains("blank"), "{code} {e}");
}

/// 10.0 and 10.1 against 10.05: the standard deviation is 0.0707, its error 0.05, and with a margin of 1 each t is 20 on 1 degree of freedom,
/// p = atan(1 / 20) / pi = 0.016. Two values were a PASS.
#[test]
fn two_values_are_too_few_to_be_equivalent() {
    let d = folder("equal-two");
    let two = put(&d, "two.csv", "v\n10.0\n10.1\n");
    let (code, o, e) = entropy(&d, &["equivalence", &two, "v", "--target", "10.05", "--margin", "1"]);
    assert!(code == 5 && o.contains("Not checked: 2 values, and this program passes from 5") && !o.contains("PASS"), "{code} {o}{e}");
    // Not shown stays not shown: a margin of 0.1 gives a t of 2, p = 0.148.
    assert_eq!(entropy(&d, &["equivalence", &two, "v", "--target", "10.05", "--margin", "0.1"]).0, 1);
    let five = put(&d, "five.csv", "v\n9.9\n10.0\n10.1\n10.0\n10.0\n");
    let (code, o, e) = entropy(&d, &["equivalence", &five, "v", "--target", "10", "--margin", "1"]);
    assert!(code == 0 && o.contains("PASS"), "{code} {o}{e}");
}

/// 4 of 40 are FAIL, which is the target of 10 %, 2 of 20 in each arm. One of the others was ABORTED, and it was counted as good.
#[test]
fn an_item_that_was_aborted_is_not_counted_as_good() {
    let d = folder("aborted");
    let rows = |last: &str| (0..40).map(|i| format!("{},{}\n", if i < 20 { "A" } else { "B" }, if i % 20 < 2 { "FAIL" } else if i == 39 { last } else { "PASS" })).collect::<String>();
    for (last, more, want) in [("ABORTED", "", 5), ("ABORTED", "pass,aborted", 0), ("pass", "", 0), ("FIAL", "PASS", 5)] {
        let f = put(&d, "a.csv", &format!("arm,result\n{}", rows(last)));
        for start in [vec!["rate", f.as_str(), "--target", "10%"], vec!["rate", f.as_str()], vec!["ab", f.as_str(), "--group", "arm"]] {
            let mut args = start;
            args.extend(["--result", "result", "--event", "FAIL"]);
            if !more.is_empty() {
                args.extend(["--good", more]);
            }
            let (code, o, e) = entropy(&d, &args);
            assert!(code == want && o.contains("was counted as no event") == (want == 5), "{args:?} {last}: {code} {o}{e}");
        }
    }
}

/// Five good runs, and a sixth as an .ods file that cannot be read. It was passed over without a word, with exit 0.
#[cfg(feature = "sql")]
#[test]
fn a_run_in_another_kind_of_workbook_is_not_passed_over() {
    let d = folder("runs-ods");
    std::fs::create_dir(d.join("runs")).unwrap();
    for (k, more) in [0_f64, 0.1, 0.05, 0.12, 0.02].into_iter().enumerate() {
        put(&d.join("runs"), &format!("run{}.csv", k + 1), &[10_f64, 11., 12., 11., 10.].iter().enumerate().fold("time (s),amps (A)\n".to_string(), |s, (i, v)| s + &format!("{i},{:.2}\n", *v + more)));
    }
    let go = |to: &str| entropy(&d, &["testruns", "runs", "--least", "0", "--most", "13", "--to", to]);
    assert_eq!(go("five.html").0, 0);
    put(&d.join("runs"), "run6.ods", "PK, and cut there");
    let (code, o, e) = go("six.html");
    assert!(code == 5 && o.contains("Not checked: run6.ods was not read"), "{code} {o}{e}");
}

/// The values 0, 7, 4, 1 and so on (7 t modulo 10) at 40 times one apart. With the times 12 to 16 lost, the rows are not equally spaced, and
/// without --time they were taken as if they were.
#[cfg(feature = "sql")]
#[test]
fn a_forecast_over_a_hole_in_time_is_not_given() {
    let d = folder("forecast-hole");
    let table = |lost: std::ops::Range<i32>| (0..40).filter(|t| !lost.contains(t)).fold("t,v\n".to_string(), |s, t| s + &format!("{t},{}\n", t * 7 % 10));
    let (whole, hole) = (put(&d, "whole.csv", &table(0..0)), put(&d, "hole.csv", &table(12..17)));
    let (forecast, arima) = (["--season", "1", "--ahead", "3"], ["--order", "1,0,0", "--ahead", "3"]);
    for (cmd, more) in [("forecast", forecast), ("arima", arima)] {
        let (code, o, e) = entropy(&d, &[&[cmd, hole.as_str(), "v"][..], &more[..]].concat());
        assert!(code == 5 && o.contains("There is no sample from") && !o.contains("Forecast,"), "{cmd}: {code} {o}{e}");
        let (_, o, e) = entropy(&d, &[&[cmd, whole.as_str(), "v"][..], &more[..]].concat());
        assert!(!o.contains("There is no sample"), "{cmd}: {o}{e}");
    }
    // One row apart the residuals of the whole table have r = -0.296, inside of 0.310.
    let (code, o, e) = entropy(&d, &["forecast", &whole, "v", "--season", "1", "--ahead", "3"]);
    assert!(code == 0 && o.contains("Forecast,"), "{code} {o}{e}");
}

/// Seven units failed by 450 h and three ran to 500 h. How many work at 900 h was answered with exit 0.
#[cfg(feature = "sql")]
#[test]
fn a_reliability_past_the_longest_time_is_not_checked() {
    let d = folder("life-past");
    let f = put(&d, "l.csv", "hours,state\n105,failed\n190,failed\n240,failed\n300,failed\n330,failed\n410,failed\n450,failed\n500,running\n500,running\n500,running\n");
    let go = |at: &str| entropy(&d, &["life", &f, "hours", "--status", "state", "--failed", "failed", "--running", "running", "--at", at]);
    let (code, o, e) = go("900");
    assert!(code == 5 && o.contains("Not checked: that is past the longest time in the file, 500"), "{code} {o}{e}");
    assert_eq!(go("300").0, 0);
    assert_eq!(go("500").0, 0);
    // Shape 2.087155 and scale 449.8872: half have failed by 449.8872 x 0.693147^(1 / 2.087155) = 377.4, and 90 % by 449.8872 x
    // 2.302585^(1 / 2.087155) = 670.9, which is past the 500.
    for (share, want) in [("50", 0), ("90", 5)] {
        let (code, o, e) = entropy(&d, &["life", &f, "hours", "--status", "state", "--failed", "failed", "--running", "running", "--b", share]);
        assert_eq!(code, want, "{share}: {o}{e}");
    }
}

/// amps = 5 + 3 a, learned from a of 0 to 0.99. At a of 40, and where a is blank, the model was asked for what it never saw: exit 0.
#[cfg(feature = "sql")]
#[test]
fn a_prediction_outside_of_the_training_data_is_not_checked() {
    let d = folder("tell-far");
    put(&d, "old.csv", &(0..200_i32).fold("a,amps\n".to_string(), |s, i| { let a = f64::from(i % 100) / 100.; s + &format!("{a:.2},{:.2}\n", 5. + 3. * a) }));
    let (code, o, e) = entropy(&d, &["learn", "old.csv", "--tell", "amps", "--from", "a", "--kind", "line", "--save", "amps.model"]);
    assert_eq!(code, 0, "{o}{e}");
    for (cell, want, says) in [("0.4", 0, ""), ("40", 5, "outside the range of the training data"), ("", 5, "is empty in 1 of 3 rows")] {
        put(&d, "new.csv", &format!("serial,a\n1,0.5\n2,{cell}\n3,0.6\n"));
        let (code, o, e) = entropy(&d, &["tell", "amps.model", "new.csv"]);
        assert!(code == want && e.contains(says) && e.contains("Not checked") == (want == 5) && o.lines().count() == 4, "{cell}: {code} {o}{e}");
    }
}

/// The same 40 rows with the times 12 to 16 lost: a lag of one row is six times as long there.
#[cfg(feature = "sql")]
#[test]
fn a_lag_over_a_hole_in_time_is_not_given() {
    let d = folder("lag-hole");
    let table = |lost: std::ops::Range<i32>| (0..40).filter(|t| !lost.contains(t)).fold("t,v,w\n".to_string(), |s, t| s + &format!("{t},{},{}\n", t * 7 % 10, t * 3 % 10));
    let (whole, hole) = (put(&d, "whole.csv", &table(0..0)), put(&d, "hole.csv", &table(12..17)));
    for (cmd, more) in [("acf", &["v", "--svg", "a.svg"][..]), ("xcorr", &["v", "w"][..])] {
        let (code, o, e) = entropy(&d, &[&[cmd, hole.as_str()][..], more].concat());
        assert!(code == 5 && o.contains("There is no sample from"), "{cmd}: {code} {o}{e}");
        let (code, o, e) = entropy(&d, &[&[cmd, whole.as_str()][..], more].concat());
        assert_eq!(code, 0, "{cmd}: {o}{e}");
    }
}

/// A column that the command works on is no clock: how long each of 12 parts took, called time, goes up and down as it likes. Beside another
/// column it is none either, and a temperature T that falls is none. The rows of all of them were taken as they stand before.
#[cfg(feature = "sql")]
#[test]
fn a_time_that_was_measured_is_not_the_clock_of_the_rows() {
    let d = folder("cycle-time");
    // Times 0, 7, 4, 1 and so on, and a T of 20 to 29 that falls once, from row 6 to row 7.
    let body: String = (0..12).map(|i| format!("{},{},{}\n", i * 7 % 10, i * 3 % 11, if i < 6 { 20 + i } else { 18 + i })).collect();
    let f = put(&d, "c.csv", &format!("time,v,T\n{body}"));
    for (k, column) in ["time", "v", "T"].into_iter().enumerate() {
        let (code, o, e) = entropy(&d, &["acf", &f, column, "--svg", &format!("{k}.svg")]);
        assert_eq!(code, 0, "{column}: {o}{e}");
    }
    let g = put(&d, "g.csv", &format!("v,T\n{}", (0..12).map(|i| format!("{},{}\n", i * 3 % 11, if i < 6 { 20 + i } else { 18 + i })).collect::<String>()));
    let (code, o, e) = entropy(&d, &["acf", &g, "v", "--svg", "g.svg"]);
    assert_eq!(code, 0, "{o}{e}");
}

/// A model learned from a of 0 to 9.9, asked for 1,250 between semicolons. It is read as 1.25, which is inside, and may be 1250.
#[cfg(feature = "sql")]
#[test]
fn a_prediction_for_a_number_that_can_be_read_in_two_ways_is_not_checked() {
    let d = folder("tell-doubt");
    put(&d, "old.csv", &(0..200_i32).fold("a,amps\n".to_string(), |s, i| { let a = f64::from(i % 100) / 10.; s + &format!("{a:.1},{:.2}\n", 5. + 3. * a) }));
    let (code, o, e) = entropy(&d, &["learn", "old.csv", "--tell", "amps", "--from", "a", "--kind", "line", "--save", "amps.model"]);
    assert_eq!(code, 0, "{o}{e}");
    put(&d, "new.csv", "serial;a\n1;1,250\n2;1,300\n");
    let (code, o, e) = entropy(&d, &["tell", "amps.model", "new.csv"]);
    assert!(code == 5 && e.contains("The other way, 1,250 is 1250") && e.contains("Not checked"), "{code} {o}{e}");
    put(&d, "new.csv", "serial,a\n1,1.25\n2,1.3\n");
    let (code, o, e) = entropy(&d, &["tell", "amps.model", "new.csv"]);
    assert_eq!(code, 0, "{o}{e}");
}

/// 1,250 between semicolons was read as 1.25, and may be 1250. The box and the mean of it ended with 0.
#[test]
fn a_chart_of_numbers_that_can_be_read_in_two_ways_is_not_checked() {
    let d = folder("chart-doubt");
    let doubt = put(&d, "doubt.csv", "kind;rpm\na;1,250\na;1,300\nb;1,275\nb;1,325\n");
    let sure = put(&d, "sure.csv", "kind,rpm\na,1250\na,1300\nb,1275\nb,1325\n");
    for args in [["box", "rpm", "--by", "kind"], ["bars", "kind", "--mean", "rpm"]] {
        let go = |f: &str, json: bool| {
            let mut all = vec![args[0], f, args[1], args[2], args[3]];
            all.extend(json.then_some("--json"));
            entropy(&d, &all)
        };
        for json in [false, true] {
            let (code, o, e) = go(&doubt, json);
            assert!(code == 5 && o.contains("The other way, 1,250 is 1250"), "{args:?}: {code} {o}{e}");
            let (code, o, e) = go(&sure, json);
            assert_eq!(code, 0, "{args:?}: {o}{e}");
        }
    }
    // A count of the rows reads no number of rpm.
    assert_eq!(entropy(&d, &["bars", &doubt, "kind"]).0, 0);
}

/// 1, 1000 and 3: the limits come from the ranges of the same three, so none of them can lie outside, and eight in a row cannot be seen.
#[test]
fn a_control_chart_of_a_handful_does_not_pass() {
    let d = folder("control-few");
    let few = put(&d, "few.csv", "x\n1\n1000\n3\n");
    for more in [&["--json"][..], &[]] {
        let (code, o, e) = entropy(&d, &[&["control", few.as_str(), "x"][..], more].concat());
        assert!(code == 5 && o.contains("Not checked: 3 readings") && !o.contains("No point breaks"), "{code} {o}{e}");
    }
    let eight = put(&d, "eight.csv", "x\n10\n11\n10\n11\n10\n11\n10\n11\n");
    let (code, o, e) = entropy(&d, &["control", &eight, "x"]);
    assert!(code == 0 && o.starts_with("No point breaks a run rule."), "{code} {o}{e}");
}

/// A limit of inf or nan is no limit: "--residual inf" passed every fit, and "--required -inf" every process.
#[test]
fn a_limit_that_is_no_number_is_refused() {
    let d = folder("limit-inf");
    let f = put(&d, "t.csv", &(0..30_i32).fold("t,x\n".to_string(), |s, i| s + &format!("{i},{}\n", 9 + i % 3)));
    for args in [
        &["fitcheck", f.as_str(), "t", "x", "--residual", "inf"][..],
        &["fitcheck", f.as_str(), "t", "x", "--r2", "nan"],
        &["capability", f.as_str(), "x", "--least", "7", "--most", "13", "--required", "-inf"],
        &["capability", f.as_str(), "x", "--least", "7", "--most", "inf"],
        &["mean", f.as_str(), "x", "--target", "nan"],
    ] {
        let (code, o, e) = entropy(&d, args);
        assert!(code == 2 && e.contains("needs a number") && !o.contains("PASS"), "{args:?}: {code} {o}{e}");
    }
}

/// 10.08 mm, less the error of 0.05, is inside of 10 to 10.1 mm. With the limits in inches, or in nothing, that was never asked.
#[test]
fn a_reading_is_not_held_against_a_limit_of_another_unit() {
    let d = folder("impact-unit");
    let ask = |head: &str| {
        let f = put(&d, "log.csv", &format!("gauge,at,part,{head}\nm1,2026-03-02,p2,10.08,10,10.1\n"));
        entropy(&d, &["calimpact", &f, "--gauge", "m1", "--good", "2026-03-01", "--found", "2026-03-04", "--error", "0.05"])
    };
    for head in ["value (mm),least (in),most (in)", "value (mm),least (mm),most"] {
        let (code, o, e) = ask(head);
        assert!(code == 5 && o.contains("do not have the same unit") && !o.contains("No accepted part"), "{head}: {code} {o}{e}");
    }
    let (code, o, e) = ask("value (mm),least (mm),most (mm)");
    assert!(code == 0 && o.contains("No accepted part changes"), "{code} {o}{e}");
}

/// One lot, written as A and as a: its spread is held against itself, and no difference of lots was looked for.
#[test]
fn spreads_of_one_group_written_two_ways_are_not_compared() {
    let d = folder("spreads-case");
    let ask = |second: &str| {
        let f = put(&d, "t.csv", &format!("g,x\nA,1\nA,2\nA,3\nA,4\nA,5\n{second},2\n{second},4\n{second},6\n{second},8\n{second},10\n"));
        entropy(&d, &["spreads", &f, "x", "--by", "g"])
    };
    let (code, o, e) = ask("a");
    assert!(code == 5 && o.contains("differ only in capitals") && !o.contains("No difference of spreads"), "{code} {o}{e}");
    // The worked example of r4_59_spreads.rs.
    let (code, o, e) = ask("B");
    assert!(code == 0 && o.contains("No difference of spreads"), "{code} {o}{e}");
}
