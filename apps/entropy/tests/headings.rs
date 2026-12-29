//! A person copies a heading from the file. "diameter (mm)" names the column as well as "diameter" does, on the command line and in
//! checks.toml. A name that fits two columns is refused, and both are named: nothing is taken in silence.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

/// 40 diameters round 10.0 (9.8, 9.9, 10.1, 10.2 again and again), a length in mm beside the same one in inch, and a date.
fn parts() -> String {
    "time (UTC),diameter (mm),length (mm),length (in),station\n".to_string() + &(0..40).map(|i| {
        let l = 25.4 * (1. + f64::from(i % 3) / 10.);
        format!("2026-12-01 10:{i:02}:00,{},{l:.2},{:.1},A\n", [9.8, 9.9, 10.1, 10.2][i as usize % 4], l / 25.4)
    }).collect::<String>()
}

#[test]
fn a_command_takes_the_heading_as_the_file_has_it_or_the_name_without_its_unit() {
    let d = folder("headings");
    let f = put(&d, "parts.csv", &parts());
    let run = |c: &str| entropy(&d, &["capability", &f, c, "--least", "9", "--most", "11"]);
    let bare = run("diameter");
    assert!(bare.0 != 2 && bare.1.contains("Cpk"), "{}{}", bare.1, bare.2);
    for c in ["diameter (mm)", "Diameter (mm)", "diameter [mm]", " diameter (mm) "] {
        assert_eq!(run(c), bare, "{c}");
    }
    // Other commands find a column in the same way.
    for a in [&["mean", "diameter (mm)"][..], &["hist", "diameter (mm)"], &["percentile", "diameter (mm)"], &["tolerance", "diameter (mm)", "--coverage", "0.9", "--confidence", "0.95"]] {
        let (code, o, e) = entropy(&d, &[&[a[0], f.as_str()][..], &a[1..]].concat());
        assert!(code != 2, "{a:?}: {o}{e}");
    }
    // A wrong unit is no slip to pass over: it says what the file has.
    let (code, o, e) = run("diameter (in)");
    assert!(code == 2 && o.is_empty() && e.contains("has no column diameter (in). There is a column named diameter in mm. The columns are: time (UTC), diameter (mm), length (mm), length (in), station"), "{o}{e}");
}

#[test]
fn a_name_that_fits_two_columns_is_refused_with_both_and_the_whole_heading_is_taken() {
    let d = folder("two-headings");
    let f = put(&d, "parts.csv", &parts());
    let run = |c: &str| entropy(&d, &["mean", &f, c, "--target", "1.1"]);
    let (code, o, e) = run("length");
    assert!(code == 2 && o.is_empty() && e.contains("length fits 2 columns: \"length (mm)\" and \"length (in)\", so it is not clear which is meant. Write the whole heading"), "{o}{e}");
    // 14 x 1, 13 x 1.1 and 13 x 1.2 inch: mean 43.9 / 40 = 1.0975, and 27.8765 mm.
    for (c, mean, code) in [("length (in)", 1.0975, 0), ("length (mm)", 27.8765, 1)] {
        let (got, o, e) = run(c);
        assert_eq!(got, code, "{c}: {o}{e}");
        near(field(&o, "Mean"), mean, 1e-3, c);
    }
    // One of the two has no unit, so its heading alone does not tell them apart.
    let f = put(&d, "none.csv", "n,span,span (V)\n1,1,2\n2,2,3\n3,3,5\n");
    let (code, _, e) = entropy(&d, &["mean", &f, "span"]);
    assert!(code == 2 && e.contains("span fits 2 columns: \"span\" and \"span (V)\", so it is not clear which is meant. Give the columns different names in the file first"), "{e}");
    let (code, o, e) = entropy(&d, &["mean", &f, "span (V)"]);
    assert!(code != 2, "{o}{e}");
    // The same heading twice stays refused, whichever way it is written.
    let f = put(&d, "same.csv", "n,span (V),span (V)\n1,1,2\n2,2,3\n3,3,5\n");
    for c in ["span", "span (V)"] {
        let (code, _, e) = entropy(&d, &["mean", &f, c]);
        assert!(code == 2 && e.contains("not clear which is meant"), "{c}: {e}");
    }
}

#[test]
fn checks_take_the_heading_of_the_file_too() {
    let d = folder("headings-checks");
    put(&d, "parts.csv", &parts());
    let check = |rules: &str| {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n{rules}"));
        entropy(&d, &["check", "parts.csv"])
    };
    for key in ["diameter", "\"diameter (mm)\""] {
        let (code, o, e) = check(&format!("[table.column.{key}]\nleast = 9\nmost = 11\n"));
        assert_eq!(code, 0, "{key}: {o}{e}");
        let (code, o, e) = check(&format!("[table.column.{key}]\nmost = 10.15\n"));
        assert!(code == 1 && o.contains("diameter ≤ 10.15. 10 rows failed."), "{key}: {o}{e}");
    }
    // Each length by its whole heading, and neither by the name that both have.
    let (code, o, e) = check("[table.column.\"length (in)\"]\nmost = 1.2\n[table.column.\"length (mm)\"]\nleast = 25\n");
    assert_eq!(code, 0, "{o}{e}");
    let (code, o, e) = check("[table.column.\"length (in)\"]\nmost = 1.1\n");
    assert!(code == 1 && o.contains("length (in) ≤ 1.1. 13 rows failed."), "{o}{e}");
    let (code, o, e) = check("[table.column.length]\nmost = 30\n");
    assert!(code == 5 && o.contains("which column is length") && o.contains("length (mm)") && o.contains("length (in)"), "{o}{e}");
    // A date is counted in seconds inside, and its heading says UTC.
    let (code, o, e) = check("[table.column.\"time (UTC)\"]\nrises = true\n");
    assert_eq!(code, 0, "{o}{e}");
    // The heading without quotes is no TOML, and the answer says how to write it.
    let (code, o, e) = check("[table.column.diameter (mm)]\nmost = 11\n");
    assert!(code == 2 && (o + &e).contains("Put the name of the column in quotes: [table.column.\"diameter (mm)\"]"), "{code}");
}

/// 25.4 mm less 1 inch is a number of nothing. Both columns keep their whole heading, so the units have to be read out of it.
#[test]
fn two_columns_that_keep_their_headings_are_still_in_two_units() {
    let d = folder("headings-units");
    let f = put(&d, "parts.csv", &parts());
    for a in [&["paired", f.as_str(), "length (mm)", "length (in)"][..], &["ranks", &f, "--sign", "length (mm),length (in)"]] {
        let (code, o, e) = entropy(&d, a);
        assert!(code == 5 && o.contains("not in one unit"), "{a:?}: {code} {o}{e}");
    }
    // The readings of a gauge study by the headings of the file.
    let wide = |b: &str| format!("part,A1 (mm),A2 (mm),B1 ({b}),B2 ({b}),A1 (in)\n") + &(0..10).map(|i| { let x = 10. + f64::from(i) / 10.; format!("P{i},{x:.2},{:.2},{:.2},{x:.2},{:.3}\n", x + 0.01, x - 0.01, x / 25.4) }).collect::<String>();
    let study = |b: &str| {
        let f = put(&d, "gauge.csv", &wide(b));
        entropy(&d, &["grr", &f, "--part", "part", "--readings", &format!("A1 (mm),A2 (mm),B1 ({b}),B2 ({b})")])
    };
    let (code, o, e) = study("mm");
    assert!(code != 2 && o.contains("A1 (mm) is trial 1"), "{code} {o}{e}");
    let (code, o, e) = study("in");
    assert!(code == 5 && o.contains("in mm and the column B1 in in"), "{code} {o}{e}");
}

/// The raw force reaches 130 N and the filtered one 104 N. A limit of 120 for "Force (N)" was held against the filtered one, and passed.
#[test]
fn a_raw_column_beside_its_filtered_one_is_the_one_that_is_named() {
    let d = folder("headings-filtered");
    let rows = |head: &str| format!("{head}\n") + &(0..40).map(|i| format!("{i},{},{}\n", if i == 20 { 130 } else { 100 + i % 5 }, 100 + i % 5)).collect::<String>();
    let f = put(&d, "force.csv", &rows("n,Force (N),Force (N) (filtered)"));
    let max = |c: &str| { let (code, o, e) = entropy(&d, &["mean", &f, c]); assert!(code != 2, "{c}: {o}{e}"); field(&o, "Mean") };
    // 40 values of 100 to 104 have the mean 102. The 130 in place of a 100 adds 30 / 40.
    near(max("Force (N)"), 102.75, 1e-3, "raw");
    near(max("Force"), 102.75, 1e-3, "raw by its name");
    near(max("Force (N) (filtered)"), 102., 1e-3, "filtered");
    let check = |key: &str| {
        put(&d, "checks.toml", &format!("[[table]]\nfiles = \"*.csv\"\n[table.column.{key}]\nmost = 120\n"));
        entropy(&d, &["check", "force.csv"])
    };
    for key in ["Force", "\"Force (N)\""] {
        let (code, o, e) = check(key);
        assert!(code == 1 && o.contains("Row 21 has 130."), "{key}: {code} {o}{e}");
    }
    let (code, o, e) = check("\"Force (N) (filtered)\"");
    assert_eq!(code, 0, "{o}{e}");
    // Alone, it is still taken by its whole heading.
    let f = put(&d, "alone.csv", &rows("n,x,Force (N) (filtered)"));
    for c in ["Force (N) (filtered)", "Force (N)", "Force"] {
        let (code, o, e) = entropy(&d, &["mean", &f, c]);
        assert!(code != 2 && (field(&o, "Mean") - 102.).abs() < 1e-3, "{c}: {o}{e}");
    }
    put(&d, "checks.toml", "[[table]]\nfiles = \"*.csv\"\n[table.column.\"Force (N) (filtered)\"]\nmost = 120\n");
    let (code, o, e) = entropy(&d, &["check", "alone.csv"]);
    assert_eq!(code, 0, "{o}{e}");
}

/// A testing machine writes the units in a row of their own: Strain in mm/mm and Strain in %.
#[test]
fn two_names_that_only_the_row_of_units_tells_apart_can_be_named() {
    let d = folder("headings-row");
    let f = put(&d, "pull.csv", &("Load,Strain,Strain\nN,mm/mm,%\n".to_string() + &(1..=40).map(|i| format!("{},{:.4},{:.2}\n", i * 10, f64::from(i) / 1e4, f64::from(i) / 100.)).collect::<String>()));
    // The mean of 1 to 40 is 20.5.
    for (c, mean) in [("Strain (mm/mm)", 0.00205), ("Strain (%)", 0.205), ("Load (N)", 205.), ("Load", 205.)] {
        let (code, o, e) = entropy(&d, &["mean", &f, c]);
        assert!(code != 2 && (field(&o, "Mean") / mean - 1.).abs() < 1e-3, "{c}: {o}{e}");
    }
    let (code, _, e) = entropy(&d, &["mean", &f, "Strain"]);
    assert!(code == 2 && e.contains("Strain fits 2 columns: \"Strain (mm/mm)\" and \"Strain (%)\""), "{e}");
}
