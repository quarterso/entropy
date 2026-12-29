//! Models from the tables of Entropy. How they are built lives in `quarter-learn`.

use quarter_learn::{Column as Plain, Values};

use crate::sheet::{Cells, Column, Sheet, short};

pub use quarter_learn::{Contest, Kind, Model, Score, Settings, Split, Told, Trial, Tuned, build, contest, tune};

/// The table as the models take it.
pub fn columns(s: &Sheet) -> Vec<Plain> {
    s.columns.iter().map(|c| Plain { name: c.name.clone(), values: match &c.cells { Cells::Numbers(v) => Values::Numbers(v.clone()), Cells::Words { rows, words } => Values::Words { rows: rows.clone(), words: words.clone() } } }).collect()
}

/// Columns that a model can learn `target` from at first: all others, without those where nearly every row has a word
/// of its own, such as a name or a number of a part.
pub fn useful(s: &Sheet, target: usize) -> Vec<usize> {
    (0..s.columns.len()).filter(|i| *i != target).filter(|i| match &s.columns[*i].cells {
        Cells::Numbers(v) => { let first = v.iter().find(|x| x.is_finite()); first.is_some_and(|f| v.iter().any(|x| x.is_finite() && x != f)) }
        Cells::Words { words, .. } => words.len() > 2 && words.len() * 3 < s.rows.max(1) * 2 && words.len() <= 400,
    }).collect()
}

/// The table with what a model told of each row, and for numbers with how far off that was.
pub fn with_told(s: &Sheet, target: &str, classes: &[String], told: &[f64]) -> Sheet {
    let mut out = s.clone();
    let name = |n: String| { let mut n = n; while s.columns.iter().any(|c| c.name == n) { n.push('\'') } n };
    let truth = s.columns.iter().find(|c| c.name == target);
    // Where the target has null or a dash, the new cells have no value because of it, and say so in a file that is written.
    let wrong: Vec<bool> = (0..s.rows).map(|r| truth.is_some_and(|t| s.wrong_word(t, r).is_some())).collect();
    let add = |out: &mut Sheet, name: String, unit: String, cells: Cells| {
        if let Cells::Numbers(v) = &cells {
            let marks = v.iter().zip(&wrong).map(|(x, w)| if x.is_nan() && *w { crate::sheet::mark("null") } else { 0 }).collect();
            crate::sheet::keep_marks(&mut out.blanks, &name, marks);
        }
        out.columns.push(Column { name, unit, cells, odd: 0, dates: false });
    };
    if classes.is_empty() {
        add(&mut out, name(format!("{target}, predicted")), truth.map(|t| t.unit.clone()).unwrap_or_default(), Cells::Numbers(told.to_vec()));
        if let Some(v) = truth.and_then(|t| t.numbers()) {
            add(&mut out, name(format!("{target}, error")), truth.map(|t| t.unit.clone()).unwrap_or_default(), Cells::Numbers(told.iter().zip(v).map(|(a, b)| a - b).collect()));
        }
    } else {
        let words = std::iter::once(String::new()).chain(classes.iter().cloned()).chain(wrong.contains(&true).then(|| "null".to_string())).collect();
        let none = |r: usize| if wrong.get(r).is_some_and(|w| *w) { classes.len() as u32 + 1 } else { 0 };
        add(&mut out, name(format!("{target}, predicted")), String::new(), Cells::Words { rows: told.iter().enumerate().map(|(r, x)| if x.is_finite() { *x as u32 + 1 } else { none(r) }).collect(), words });
    }
    out
}

/// "mean absolute error 0.31 A", "94.2 % correct".
pub fn say(s: &Score, classes: bool, unit: &str) -> String {
    let three = |v: f64| if v == 0. || !v.is_finite() { short(v) } else { let k = 10f64.powf(2. - v.abs().log10().floor()); short((v * k).round() / k) };
    if classes { format!("{:.1} % correct", s.good * 100.) } else { format!("mean absolute error {}{}{unit}", three(s.off), if unit.is_empty() { "" } else { " " }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 2 has no load, so nothing is told of it and there is no error. An export of the new columns says so.
    #[test]
    fn the_new_columns_say_the_mark_of_the_target() {
        let s = Sheet::read(b"load,state\n1,hot\nnull,-\n3,cold\n4,hot\n").unwrap();
        let t = with_told(&s, "load", &[], &[1., f64::NAN, 3., 4.]);
        assert_eq!((t.mark_word("load, predicted", 1), t.mark_word("load, error", 1), t.mark_word("load, error", 2)), (Some("null"), Some("null"), None));
        let t = with_told(&s, "state", &["cold".into(), "hot".into()], &[1., f64::NAN, 0., 1.]);
        let told = t.columns.last().unwrap();
        assert_eq!([told.text(0), told.text(1), told.text(2)], ["hot", "null", "cold"]);
    }

    #[test]
    fn a_table_becomes_a_task_and_gets_an_answer() {
        let text: String = (0..200).map(|i| format!("{i},{},{},part {i}\n", i % 7, if i % 7 > 3 { "hot" } else { "cold" })).collect();
        let s = Sheet::read(format!("time_s,load,state,serial\n{text}").as_bytes()).unwrap();
        let at = |n: &str| s.columns.iter().position(|c| c.name == n).unwrap();
        // A number of a part says nothing about the next one.
        assert_eq!(useful(&s, at("state")), [at("time_s"), at("load")]);
        let c = contest(&columns(&s), "state", &["load".into()], &Split::Mixed, &Default::default(), &|_| {}).unwrap().unwrap();
        assert_eq!(c.trials[1].score.good, 1.);
        let t = with_told(&s, "state", &c.classes, &c.trials[1].told);
        assert_eq!((t.columns.last().unwrap().name.as_str(), t.columns.last().unwrap().text(5)), ("state, predicted", "hot".into()));
        let t = with_told(&s, "load", &[], &[1.; 200]);
        assert_eq!((t.columns.len(), t.columns.last().unwrap().name.as_str(), t.columns.last().unwrap().text(3)), (s.columns.len() + 2, "load, error", "-2".into()));
        assert_eq!(say(&c.trials[1].score, true, ""), "100.0 % correct");
        assert_eq!(say(&Score { off: 0.31234, hard: 0., good: 0. }, false, "A"), "mean absolute error 0.312 A");
    }
}
