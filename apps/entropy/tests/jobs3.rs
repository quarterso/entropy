//! Rows 69, 71, 35, 8, 143, 66, 65, 95, 72 and 107. Each test starts at a file and runs the command a person runs. The expected
//! numbers were worked out apart from Entropy, with python3 (math, fractions, statistics; chance curves by Simpson's rule).
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// The line of the output that begins with `label`.
fn line<'a>(o: &'a str, label: &str) -> &'a str {
    o.lines().map(str::trim_start).find(|l| l.starts_with(label)).unwrap_or_else(|| panic!("no line {label:?} in:\n{o}"))
}

/// The normal equations in fractions, and Student's t by Simpson's rule (5 degrees of freedom).
#[test]
fn row_69_regression_with_two_predictors() {
    let d = folder("j69");
    let f = put(&d, "r.csv", "y,x1,x2\n12.1,1,5\n11.2,2,3\n17.0,3,6\n13.9,4,2\n22.2,5,7\n19.8,6,4\n27.1,7,8\n25.9,8,6\n");
    let (code, o, e) = entropy(&d, &["regress", &f, "y", "--on", "x1,x2"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "intercept: coefficient"), 3.762108, 1e-5, "a");
    near(field(&o, "x1: coefficient"), 1.809537, 1e-5, "b1");
    near(field(&o, "x2: coefficient"), 1.316093, 1e-5, "b2");
    near(after(line(&o, "x1:"), "std error "), 0.0355393, 1e-6, "se1");
    near(after(line(&o, "x1:"), "t = "), 50.9165, 1e-3, "t1");
    near(after(line(&o, "x2:"), "95 % interval "), 1.205912, 1e-5, "low");
    near(after(line(&o, "x2:"), "VIF "), 1.247044, 1e-5, "vif");
    assert!(o.contains("R squared 0.99919, adjusted 0.99886"), "{o}");
    near(after(&o, "F = "), 3072.1036, 0.01, "F");
}

#[test]
fn row_69_what_cannot_be_fitted_is_not_checked() {
    let d = folder("j69b");
    for (name, text) in [
        ("sum.csv", "y,x1,x2\n1,1,2\n3,2,4\n2,3,6\n5,4,8\n4,5,10\n"),
        ("blank.csv", "y,x1,x2\n1,1,2\n3,,4\n2,3,7\n5,4,8\n4,5,10\n"),
        ("few.csv", "y,x1,x2\n1,1,2\n3,2,4\n2,3,7\n"),
        ("exact.csv", "y,x1,x2\n3,1,2\n6,2,4\n10,3,7\n12,4,8\n15,5,10\n"),
        ("flat.csv", "y,x1,x2\n1,1,2\n3,1,4\n2,1,7\n5,1,8\n4,1,10\n"),
    ] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["regress", &f, "y", "--on", "x1,x2"]);
        assert_eq!(code, 5, "{name}: {o}{e}");
        assert!(o.contains("Not checked"), "{name}: {o}");
    }
}

/// Line 0.08 + 1.977143 conc, s = 0.166476, t(4) = 2.776445. The backwards interval is the root of the quadratic in x.
#[test]
fn row_71_prediction_and_calibration_backwards() {
    let d = folder("j71");
    let f = put(&d, "c.csv", "conc,signal\n1,2.1\n2,3.9\n3,6.2\n4,7.8\n5,10.1\n6,11.9\n");
    let (code, o, e) = entropy(&d, &["predict", &f, "conc", "signal", "--at", "3.5"]);
    assert_eq!(code, 0, "{o}{e}");
    let l = line(&o, "At x = 3.5");
    near(after(l, ": y = "), 7., 1e-6, "y");
    near(after(l, "interval "), 6.500754, 1e-5, "low");
    near(after(l, " to "), 7.499246, 1e-5, "high");
    let (code, o, e) = entropy(&d, &["predict", &f, "conc", "signal", "--reading", "8"]);
    assert_eq!(code, 0, "{o}{e}");
    let l = line(&o, "Reading y = 8");
    near(after(l, ": x = "), 4.005780, 1e-5, "x");
    near(after(l, "interval "), 3.752877, 1e-4, "low");
    near(after(l, " to "), 4.261853, 1e-4, "high");
    for asked in [["--at", "6.5"], ["--reading", "20"]] {
        let (code, o, _) = entropy(&d, &["predict", &f, "conc", "signal", asked[0], asked[1]]);
        assert_eq!(code, 5, "{o}");
        assert!(o.contains("Not checked"), "{o}");
    }
    // A parabola that turns reaches one reading twice.
    let f = put(&d, "p.csv", "conc,signal\n1,4\n2,7.1\n3,7.9\n4,7\n5,4.1\n");
    let (code, o, _) = entropy(&d, &["predict", &f, "conc", "signal", "--model", "parabola", "--reading", "6"]);
    assert!(code == 5 && o.contains("2 places"), "{code} {o}");
}

#[test]
fn row_35_scatter_and_line_pictures() {
    let d = folder("j35");
    let f = put(&d, "a.csv", "t,v\n1,5\n2,7\n3,6\n4,9\n");
    let (code, o, e) = entropy(&d, &["plot", &f, "t", "v", "--svg", "s.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    let svg = std::fs::read_to_string(d.join("s.svg")).unwrap();
    assert_eq!((svg.matches("<circle").count(), svg.matches("<polyline").count()), (4, 0), "{svg}");
    assert!(svg.contains("v over t") && o.contains("4 points drawn."), "{o}{svg}");
    // The lowest and the highest value stand at the corners of the frame: left 90, width 620, top 40, height 230.
    assert!(svg.contains("cx=\"90.0\" cy=\"270.0\"") && svg.contains("cx=\"710.0\" cy=\"40.0\""), "{svg}");
    let (code, o, e) = entropy(&d, &["plot", &f, "v", "--line", "--svg", "l.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    let svg = std::fs::read_to_string(d.join("l.svg")).unwrap();
    assert_eq!((svg.matches("<circle").count(), svg.matches("<polyline").count()), (0, 1), "{svg}");
    assert!(svg.contains("v over row"), "{svg}");
    assert_eq!(entropy(&d, &["plot", &f, "t", "v", "--svg", "s.svg"]).0, 2, "a picture that is there is not written over");
    // A blank row breaks the line, and is said.
    let f = put(&d, "b.csv", "t,v\n1,5\n2,7\n3,\n4,9\n5,8\n");
    let (code, o, e) = entropy(&d, &["plot", &f, "t", "v", "--line", "--svg", "g.svg"]);
    assert_eq!(code, 5, "{o}{e}");
    assert_eq!(std::fs::read_to_string(d.join("g.svg")).unwrap().matches("<polyline").count(), 2);
    assert!(o.contains("1 row has no number"), "{o}");
}

#[test]
fn row_8_a_folder_of_files_is_one_table() {
    let d = folder("j8");
    let runs = d.join("runs");
    std::fs::create_dir_all(&runs).unwrap();
    put(&runs, "b.csv", "id,v\n3,7\n");
    put(&runs, "a.csv", "id,v\n1,5\n2,6\n");
    put(&runs, ".hidden", "x\n");
    put(&runs, "readme.md", "notes\n");
    let (code, o, e) = entropy(&d, &["stack", "runs", "--to", "all.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let text = std::fs::read_to_string(d.join("all.csv")).unwrap();
    let rows: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(rows, ["id,v,source", "1,5,a.csv", "2,6,a.csv", "3,7,b.csv"]);
    // A workbook in the folder is not read, and that is said, in the answer and in the new table.
    put(&runs, "c.xlsx", "not read");
    let (code, o, e) = entropy(&d, &["stack", "runs", "--to", "some.csv"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("c.xlsx"), "{o}");
    let text = std::fs::read_to_string(d.join("some.csv")).unwrap();
    assert!(text.starts_with("# entropy changed this table:") && text.contains("c.xlsx"), "{text}");
    for name in ["d.xlsb", "e.zip", "f.csv.gz"] {
        put(&runs, name, "not read");
    }
    let (code, o, e) = entropy(&d, &["stack", "runs", "--to", "more.csv"]);
    assert_eq!(code, 5, "{o}{e}");
    assert!(o.contains("d.xlsb") && o.contains("e.zip") && o.contains("f.csv.gz"), "{o}");
    // An earlier stack in the folder would count its rows twice.
    std::fs::copy(d.join("all.csv"), runs.join("all.csv")).unwrap();
    let (code, _, e) = entropy(&d, &["stack", "runs", "--to", "again.csv"]);
    assert!(code == 2 && e.contains("counted twice") && !d.join("again.csv").exists(), "{code} {e}");
}

#[test]
fn row_143_a_data_dictionary_keeps_the_descriptions() {
    let d = folder("j143");
    let f = put(&d, "p.csv", "part,mass [g],note\nA,5,x\nB,,x\nC,7.5,\n");
    let (code, o, e) = entropy(&d, &["dictionary", &f, "--to", "dict.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let text = std::fs::read_to_string(d.join("dict.csv")).unwrap();
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["column,unit,kind,rows,blank,distinct,min,max,examples,description", "part,,text,3,0,3,,,A | B | C,", "mass,g,number,3,1,2,5,7.5,5 | 7.5,", "note,,text,3,1,1,,,x,"]
    );
    // A person writes two descriptions. The table then loses a column and gets one.
    let old = text.replace("A | B | C,", "A | B | C,\"the part, by letter\"").replace("x,\n", "x,what was seen\n");
    std::fs::write(d.join("dict.csv"), old).unwrap();
    let f = put(&d, "p2.csv", "part,mass [g],by\nA,5,3\n");
    let (code, o, e) = entropy(&d, &["dictionary", &f, "--keep", "dict.csv", "--to", "dict2.csv"]);
    assert_eq!(code, 0, "{o}{e}");
    let text = std::fs::read_to_string(d.join("dict2.csv")).unwrap();
    assert!(text.contains("\"the part, by letter\"") && !text.contains("what was seen"), "{text}");
    assert!(o.contains("no such column: note.") && o.contains("Without a description: mass, by."), "{o}");
    assert_eq!(entropy(&d, &["dictionary", &f, "--to", "dict2.csv"]).0, 2, "a file that is there is not written over");
}

/// The noncentral t as an integral over the chi-square density, in python3: 0.5 sd needs 34 values (power 0.80778), or 64 in
/// each of two groups (0.80146); 20 values give 0.56450. Rates of 10 % and 20 %: 199 in each group (0.80007).
#[test]
fn row_66_power_and_sample_size() {
    let d = folder("j66");
    for (args, want) in [
        (vec!["power", "one", "--diff", "1", "--sd", "2"], "n = 34 (power 80.78 %)"),
        (vec!["power", "two", "--diff", "1", "--sd", "2"], "n = 64 in each group (power 80.15 %)"),
        (vec!["power", "one", "--diff", "1", "--sd", "2", "--n", "20"], "With n = 20: power 56.45 %."),
        (vec!["power", "proportions", "--p1", "10%", "--p2", "20%"], "n = 199 in each group (power 80.01 %)"),
    ] {
        let (code, o, e) = entropy(&d, &args);
        assert_eq!(code, 0, "{o}{e}");
        assert!(o.contains(want), "{want}: {o}");
    }
    for args in [
        vec!["power", "one", "--diff", "0", "--sd", "2"],
        vec!["power", "one", "--diff", "1", "--sd", "0"],
        vec!["power", "one", "--diff", "1,5", "--sd", "2"],
        vec!["power", "proportions", "--p1", "10", "--p2", "20%"],
        vec!["power", "two", "--diff", "1", "--sd", "2", "--n", "1"],
    ] {
        assert_eq!(entropy(&d, &args).0, 2, "{args:?}");
    }
    let (code, o, _) = entropy(&d, &["power", "one", "--diff", "0.0001", "--sd", "1"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}

/// Sums of squares by the textbook formulas in python3, and the F tail as an integral of the beta density.
#[test]
fn row_65_two_way_anova_with_variance_components() {
    let d = folder("j65");
    let f = put(&d, "a.csv", "y,op,part\n10,a,x\n12,a,x\n15,a,y\n17,a,y\n11,a,z\n12,a,z\n13,b,x\n14,b,x\n22,b,y\n21,b,y\n12,b,z\n15,b,z\n");
    let (code, o, e) = entropy(&d, &["anova2", &f, "y", "--by", "op,part"]);
    assert_eq!(code, 1, "{o}{e}");
    for want in [
        "op: SS 33.33333, df 1, MS 33.33333, F = 20, p = 0.0042",
        "part: SS 108.5, df 2, MS 54.25, F = 32.55, p < 0.001",
        "interaction: SS 7.166667, df 2, MS 3.583333, F = 2.15, p = 0.2",
        "error: SS 10, df 6, MS 1.666667",
        "component op: 4.958333, 24.5 %",
        "component part: 12.66667, 62.6 %",
        "component interaction: 0.9583333, 4.7 %",
        "component error: 1.666667, 8.2 %",
    ] {
        assert!(o.contains(want), "{want}: {o}");
    }
    // One row short of balance, a blank value and identical repeats are not judged.
    for (name, text) in [
        ("short.csv", "y,op,part\n1,a,x\n2,a,x\n3,a,y\n4,a,y\n5,b,x\n6,b,x\n7,b,y\n"),
        ("blank.csv", "y,op,part\n1,a,x\n,a,y\n3,b,x\n4,b,y\n"),
        ("same.csv", "y,op,part\n1,a,x\n1,a,x\n3,a,y\n3,a,y\n5,b,x\n5,b,x\n9,b,y\n9,b,y\n"),
    ] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["anova2", &f, "y", "--by", "op,part"]);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}{e}");
    }
}

/// The likelihood maximised by Newton's method with numeric slopes in python3, and its curvature for the intervals.
#[test]
fn row_95_weibull_with_units_still_running() {
    let d = folder("j95");
    let body: String = [105, 190, 240, 300, 330, 410, 450].iter().map(|t| format!("{t},failed\n")).collect();
    let f = put(&d, "l.csv", &format!("hours,state\n{body}500,running\n500,running\n500,running\n"));
    let status = ["--status", "state", "--failed", "failed", "--running", "running"];
    let mut args = vec!["life", f.as_str(), "hours", "--at", "300"];
    args.extend(status);
    let (code, o, e) = entropy(&d, &args);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("10 units, 7 failed, 3 still running."), "{o}");
    near(field(&o, "Weibull shape"), 2.087155, 1e-4, "shape");
    near(field(&o, "Weibull scale"), 449.8872, 1e-2, "scale");
    near(after(line(&o, "Weibull shape"), "interval "), 1.089155, 1e-3, "shape low");
    near(after(line(&o, "Weibull shape"), " to "), 3.999628, 1e-3, "shape high");
    near(after(line(&o, "Weibull scale"), "interval "), 314.8614, 0.05, "scale low");
    near(field(&o, "B10 life:"), 153.0552, 1e-2, "B10");
    near(field(&o, "Mean life:"), 398.4802, 1e-2, "mean");
    near(after(&o, "Reliability at 300: "), 0.6510, 1e-4, "R");
    // A status that is neither word, a blank one and a single failure are not judged.
    for (name, text) in [
        ("typo.csv", "hours,state\n1,failed\n2,faild\n3,running\n"),
        ("blank.csv", "hours,state\n1,failed\n2,\n3,failed\n"),
        ("one.csv", "hours,state\n1,failed\n2,running\n3,running\n"),
    ] {
        let f = put(&d, name, text);
        let mut args = vec!["life", f.as_str(), "hours"];
        args.extend(status);
        let (code, o, e) = entropy(&d, &args);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}{e}");
    }
}

/// Newton's method on the two parameters in python3.
#[test]
fn row_72_logistic_regression_for_pass_or_fail() {
    let d = folder("j72");
    let results = ["fail", "fail", "fail", "pass", "fail", "pass", "fail", "pass", "pass", "pass"];
    let body: String = results.iter().enumerate().map(|(i, r)| format!("{},{r}\n", i + 1)).collect();
    let f = put(&d, "l.csv", &format!("dose,result\n{body}"));
    let (code, o, e) = entropy(&d, &["logistic", &f, "result", "--event", "pass", "--on", "dose", "--at", "7"]);
    assert_eq!(code, 0, "{o}{e}");
    near(field(&o, "intercept: coefficient"), -3.721882, 1e-4, "b0");
    near(field(&o, "dose: coefficient"), 0.676706, 1e-5, "b1");
    near(after(line(&o, "dose:"), "std error "), 0.397905, 1e-4, "se");
    near(after(line(&o, "dose:"), "odds ratio "), 1.967386, 1e-4, "odds");
    assert!(line(&o, "dose:").contains("p = 0.089"), "{o}");
    assert!(o.contains("with 1 degrees of freedom, p = 0.023.") && o.contains("for 8 of the 10 rows"), "{o}");
    let l = line(&o, "At dose = 7");
    near(after(l, "chance of pass "), 0.7340, 1e-4, "p");
    near(after(l, "interval "), 0.2648, 1e-4, "low");
    near(after(l, " to "), 0.9548, 1e-4, "high");
    // Results that the column splits apart have no finite fit; a third word and a blank are not judged.
    for (name, text) in [
        ("apart.csv", "dose,result\n1,fail\n2,fail\n3,fail\n4,pass\n5,pass\n6,pass\n"),
        ("touch.csv", "dose,result\n1,fail\n2,fail\n3,fail\n3,pass\n4,pass\n5,pass\n"),
        ("third.csv", "dose,result\n1,fail\n2,pass\n3,maybe\n4,pass\n5,fail\n"),
        ("blank.csv", "dose,result\n1,fail\n2,pass\n3,\n4,pass\n5,fail\n"),
    ] {
        let f = put(&d, name, text);
        let (code, o, e) = entropy(&d, &["logistic", &f, "result", "--event", "pass", "--on", "dose"]);
        assert!(code == 5 && o.contains("Not checked"), "{name}: {code} {o}{e}");
    }
}

/// Data made from known curves: 40 normal quantiles (mean 1, sd 2), 40 exponential quantiles (mean 3), and two tight clumps.
/// AIC and distance of the first two worked out in python3: normal 171.70 and 0.0163, exponential 169.19 and 0.0157.
#[test]
fn row_107_names_the_distribution_that_fits() {
    let d = folder("j107");
    let z: [f64; 20] = [0.0313, 0.0941, 0.1573, 0.2211, 0.2858, 0.3518, 0.4193, 0.4888, 0.5607, 0.6357, 0.7144, 0.7978, 0.8871, 0.9842, 1.0916, 1.2133, 1.3563, 1.5341, 1.7805, 2.2414];
    let body: String = z.iter().flat_map(|z| [1. + 2. * z, 1. - 2. * z]).map(|v| format!("{v:.4}\n")).collect();
    let f = put(&d, "n.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["distfit", &f, "v"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("is not rejected: normal.") && o.contains("AIC 171.70") && o.contains("distance 0.0163"), "{o}");
    assert!(o.contains("lognormal, exponential and Weibull are not tried"), "{o}");
    let body: String = (1..=40).map(|i| format!("{:.4}\n", -3. * (1. - (i as f64 - 0.5) / 40.).ln())).collect();
    let f = put(&d, "e.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["distfit", &f, "v"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("is not rejected: exponential.") && line(&o, "exponential:").contains("AIC 169.19"), "{o}");
    assert!(line(&o, "exponential:").contains("distance 0.0157"), "{o}");
    let body: String = (0..20).map(|i| format!("{:.2}\n{:.2}\n", -10. + 0.01 * i as f64, 10. + 0.01 * i as f64)).collect();
    let f = put(&d, "two.csv", &format!("v\n{body}"));
    let (code, o, e) = entropy(&d, &["distfit", &f, "v"]);
    assert_eq!(code, 1, "{o}{e}");
    assert!(o.contains("None of these fits"), "{o}");
    let f = put(&d, "few.csv", "v\n1\n2\n3\n");
    let (code, o, _) = entropy(&d, &["distfit", &f, "v"]);
    assert!(code == 5 && o.contains("Not checked"), "{code} {o}");
}
