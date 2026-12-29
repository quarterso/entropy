//! Rows of a measurement that cannot be used: an empty cell, n/a, a word such as OVER, or a value in no subgroup. They are listed
//! with what stands in them. A few cells that are empty or n/a are counted and named, and the study goes on. For anything else, also for
//! NaN and a dash, it goes on only after a person said that the rows are left out, and why.

use crate::sheet::{Sheet, no_value};
use crate::subgroups::{Across, Split};
use crate::tidy::rows_full;

/// The rows that give no value, in groups of one reason, in words: "rows 3, 7-9 (empty or n/a), row 12 ("OVER")". Empty when every
/// row is used. `at` is the measurement, `across` the columns of a row where there are several.
pub fn list(s: &Sheet, at: usize, values: &[f64], split: Option<&Split>, across: Option<&Across>) -> String {
    let mut all: Vec<(String, Vec<usize>)> = vec![];
    for (i, v) in values.iter().enumerate() {
        let inside = split.is_none_or(|x| x.groups.get(i).is_some_and(|g| *g > 0));
        if v.is_finite() && inside {
            continue;
        }
        let (row, k) = across.map_or((i, at), |a| a.place(i));
        let name = s.columns.get(k).map_or("", |c| c.name.as_str());
        let mut why = if v.is_finite() {
            "in no subgroup".to_string()
        } else if !v.is_nan() {
            "not a finite number".to_string()
        } else {
            // A word may be a reading that was out of range, so it is shown as it stands. Excel writes n/a as an error too.
            match s.kept.get(name).and_then(|x| x.get(&row)) {
                Some(text) if !no_value(text.trim()) => format!("\"{text}\""),
                Some(_) => "empty or n/a".to_string(),
                None => s.blank_words(name, row).unwrap_or_else(|| "empty or n/a".to_string()),
            }
        };
        if across.is_some() {
            why = format!("{why} in {name}");
        }
        match all.iter_mut().find(|x| x.0 == why) {
            Some(x) => x.1.push(row),
            None => all.push((why, vec![row])),
        }
    }
    all.iter().map(|(why, rows)| format!("{} ({why})", rows_full(rows))).collect::<Vec<_>>().join(", ")
}

/// Up to one reading in so many can be empty without a reason: 6 of 125.
pub const ONE_IN: usize = 20;

/// Why a few empty cells hold nothing back, in the place of the reason of a person.
pub const FEW: &str = "the cells are empty or n/a, and they are at most 1 in 20 readings";

/// Whether every value that is missing is an empty cell or n/a, and there are at most 1 in [`ONE_IN`] of them. A word such as OVER may be a
/// reading that was out of range, NaN, a dash and null may be one that went wrong, and a value in no subgroup was measured, so none of them
/// is an empty cell. False when none is missing.
pub fn few(s: &Sheet, at: usize, values: &[f64], split: Option<&Split>, across: Option<&Across>) -> bool {
    let columns = across.map_or(vec![at], |a| a.columns.clone());
    // Cells that hold something that is no number. Only the error #N/A of Excel among them says that there is no value.
    let words = |k: &usize| s.columns.get(*k).is_none_or(|c| c.odd > s.kept.get(&c.name).map_or(0, |x| x.values().filter(|t| no_value(t.trim())).count()));
    if columns.iter().any(words) {
        return false;
    }
    let mut empty = 0;
    for (i, v) in values.iter().enumerate() {
        let inside = split.is_none_or(|x| x.groups.get(i).is_some_and(|g| *g > 0));
        if v.is_finite() && inside {
            continue;
        }
        let (row, k) = across.map_or((i, at), |a| a.place(i));
        let Some(c) = s.columns.get(k) else { return false };
        if !v.is_nan() || s.blank_words(&c.name, row).is_some() || s.kept.get(&c.name).and_then(|x| x.get(&row)).is_some_and(|t| !no_value(t.trim())) {
            return false;
        }
        empty += 1;
    }
    empty > 0 && empty * ONE_IN <= values.len()
}

/// The end of a result over some of the readings: how many of them have no value, and why the result stays. Empty when none is missing.
pub fn missing_words(left: usize, all: usize, excused: Option<&str>) -> String {
    match excused {
        Some(FEW) if left > 0 => format!(" {left} of {all} readings {} no value (empty or n/a) and {} not used.", if left == 1 { "has" } else { "have" }, if left == 1 { "is" } else { "are" }),
        Some(why) if left > 0 => format!(" {left} of {all} readings {} left out. Reason: {why}.", if left == 1 { "was" } else { "were" }),
        _ => String::new(),
    }
}

/// A reason that says something: a dash or a dot is none.
pub fn reason(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.chars().filter(|c| c.is_alphabetic()).count() < 3 {
        return Err("say in a few words why the rows are left out, such as: gauge not connected".into());
    }
    Ok(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_named_with_what_stands_in_it() {
        let s = Sheet::read(b"id,x\n1,5.5\n2,\n3,6.5\n4,n/a\n5,\n6,7.5\n7,OVER\n8,5.5\n9,6.5\n10,7.5\n11,5.5\n12,6.5\n").unwrap();
        let v = s.columns[1].numbers().unwrap().to_vec();
        assert_eq!(list(&s, 1, &v, None, None), "rows 2, 4, 5 (empty or n/a), row 7 (\"OVER\")");
        assert_eq!(list(&s, 1, &[1., 2.], None, None), "");
    }

    /// 1 of 20 is few, and 1 of 19 is not. One word among empty cells is enough to ask.
    #[test]
    fn a_few_empty_cells_are_few_and_a_word_is_never() {
        let of = |rows: usize, cells: &[(usize, &str)]| {
            let text: String = (1..=rows).map(|i| format!("{i},{}\n", cells.iter().find(|c| c.0 == i).map_or(format!("{}.5", i % 7), |c| c.1.to_string()))).collect();
            let s = Sheet::read(format!("id,x\n{text}").as_bytes()).unwrap();
            let v = s.columns[1].numbers().unwrap().to_vec();
            few(&s, 1, &v, None, None)
        };
        assert!(of(20, &[(8, "")]) && of(20, &[(8, "n/a")]) && of(40, &[(8, ""), (30, "N/A")]) && of(40, &[(8, "N/a"), (30, "#N/A")]));
        // Every other mark of a blank cell may be a reading that went wrong.
        for mark in ["NaN", "nan", "NAN", "nAn", "-", "--", "null", "NULL", "None", "NA"] {
            assert!(!of(40, &[(8, mark)]) && !of(125, &[(8, ""), (30, mark)]), "{mark}");
        }
        assert!(!of(19, &[(8, "")]) && !of(40, &[(8, ""), (9, ""), (30, "")]));
        assert!(!of(40, &[(8, "OVER")]) && !of(125, &[(8, ""), (30, "OVER")]) && !of(40, &[]));
    }

    /// The list shows what stands in the cell: 2 and 5 are empty or n/a, and the others are not.
    #[test]
    fn a_mark_is_named_as_it_stands() {
        let text: String = (1..=20).map(|i| format!("{i},{}\n", match i { 2 => "N/A", 5 => "", 7 => "NaN", 9 => "--", 11 => "NaN", _ => "2.5" })).collect();
        let s = Sheet::read(format!("id,x\n{text}").as_bytes()).unwrap();
        let v = s.columns[1].numbers().unwrap().to_vec();
        assert_eq!(list(&s, 1, &v, None, None), "rows 2, 5 (empty or n/a), rows 7, 11 (\"NaN\"), row 9 (\"--\")");
        assert_eq!((s.columns[1].odd, s.blanks.get("id")), (0, None));
        // Two columns of one name share their marks, and none is lost.
        let mut all = std::collections::HashMap::new();
        crate::sheet::keep_marks(&mut all, "x", vec![0, 7]);
        crate::sheet::keep_marks(&mut all, "x", vec![1, 0, 0, 2]);
        assert_eq!(all["x"], [1, 7, 0, 2]);
    }

    /// The value of row 8 was measured, and only its lot is empty.
    #[test]
    fn a_value_in_no_subgroup_is_no_empty_cell() {
        let text: String = (1..=40).map(|i| format!("{},{}.5\n", if i == 8 { String::new() } else { format!("L{}", i / 5) }, i % 7)).collect();
        let s = Sheet::read(format!("lot,x\n{text}").as_bytes()).unwrap();
        let split = crate::subgroups::of_column(&s, 0).unwrap();
        let v = s.columns[1].numbers().unwrap().to_vec();
        assert!(!few(&s, 1, &v, Some(&split), None) && !list(&s, 1, &v, Some(&split), None).is_empty());
    }

    #[test]
    fn a_dot_is_no_reason() {
        assert!(reason("").is_err() && reason(" . ").is_err() && reason("n/a").is_err());
        assert_eq!(reason(" gauge not connected "), Ok("gauge not connected".to_string()));
    }
}
