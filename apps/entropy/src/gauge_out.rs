//! A gauge study as a page and as a workbook, and the reader of a wide gauge table: one row for each part, and one column for each
//! operator and trial (A1, A2, B1, B2).
//!
//! The shares: a contribution is a variance over the total variance, and these add up to 100 %. A share of the study variation is a
//! standard deviation over the total one, so it is the root of the contribution, and these do not add up. A share of the tolerance
//! is `sigmas` standard deviations over the tolerance. The upper limit of the ranges is D4 times the average range, with
//! D4 = 1 + 3 d3 / d2 (NIST/SEMATECH e-Handbook, 6.3.2.1).

use std::collections::BTreeSet;

use quarter_report::{Answer, Cell, Curve, Part, Plot, Report, Table, Verdict, Worst};

use crate::control::{D2, D3};
use crate::groups::p_value;
use crate::quality::{Grr, KEEP_AT};
use crate::sheet::short;

/// Words before a number that say which trial it is, and nothing of the operator.
const TRIAL: [&str; 10] = ["trial", "trials", "replicate", "repeat", "rep", "reading", "measurement", "run", "try", "t"];
const BETWEEN: &str = " _-.:/#";

/// One column of a wide table: whose readings it holds, and the which-th.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub operator: String,
    pub trial: u32,
}

/// "A1" is operator A, trial 1. "Operator B Trial 2" is operator B, trial 2. None when the name does not say both, or when the
/// trial stands first: in "Trial 1 Op 2" the last number is the operator.
fn split_name(name: &str) -> Option<Place> {
    let t = name.trim();
    let digits = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let trial = t[t.len() - digits..].parse::<u32>().ok()?;
    let ends = |s: &str| s.trim_end_matches(|c: char| BETWEEN.contains(c)).to_string();
    let mut rest = ends(&t[..t.len() - digits]);
    // The last word goes when it means a trial. A letter that stands alone is an operator, except a T behind something else.
    loop {
        let from = rest.rfind(|c: char| !c.is_ascii_alphabetic()).map_or(0, |i| i + rest[i..].chars().next().map_or(1, char::len_utf8));
        let word = rest[from..].to_ascii_lowercase();
        if !TRIAL.contains(&word.as_str()) || (word == "t" && from == 0) {
            break;
        }
        rest = ends(&rest[..from]);
    }
    let other = |w: &str| w.len() > 1 && TRIAL.contains(&w.to_ascii_lowercase().as_str());
    (!rest.is_empty() && !rest.split(|c: char| !c.is_ascii_alphabetic()).any(other)).then_some(Place { operator: rest, trial })
}

/// Whose readings each column holds, from its name. Every operator needs the same trials: a column that is gone would make a study
/// that is not balanced.
pub fn places(names: &[String]) -> Result<Vec<Place>, String> {
    let mut all: Vec<Place> = vec![];
    for n in names {
        let p = split_name(n).ok_or_else(|| format!("the name of the column {n} does not say the operator and then the trial. Name the columns like A1, A2, B1, B2, or name the ones with readings: --readings A1,A2,B1,B2. A table with one reading in each row needs --operator COLUMN and --value COLUMN"))?;
        if let Some(i) = all.iter().position(|q| *q == p) {
            return Err(format!("the columns {} and {n} are both operator {}, trial {}", names[i], p.operator, p.trial));
        }
        all.push(p);
    }
    let of = |who: &str| all.iter().filter(|p| p.operator == who).map(|p| p.trial).collect::<BTreeSet<u32>>();
    let words = |t: &BTreeSet<u32>| t.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    if let Some(first) = all.first() {
        let want = of(&first.operator);
        if let Some(p) = all.iter().find(|p| of(&p.operator) != want) {
            return Err(format!("operator {} has the trials {} and operator {} has {}. A study needs the same trials for every operator", first.operator, words(&want), p.operator, words(&of(&p.operator))));
        }
    }
    Ok(all)
}

/// The average range of the repeated readings, its upper limit, and the cells (part, operator, range) beyond it. None with more than 10
/// readings in a cell, for which there is no constant here.
pub fn ranges(cells: &[Vec<Vec<f64>>]) -> Option<(f64, f64, Vec<(usize, usize, f64)>)> {
    let k = cells.first()?.first()?.len();
    let (d2, d3) = (*D2.get(k.checked_sub(2)?)?, *D3.get(k - 2)?);
    let range = |c: &[f64]| c.iter().copied().fold(f64::NEG_INFINITY, f64::max) - c.iter().copied().fold(f64::INFINITY, f64::min);
    let all: Vec<(usize, usize, f64)> = cells.iter().enumerate().flat_map(|(p, row)| row.iter().enumerate().map(move |(o, c)| (p, o, range(c)))).collect();
    let mean = all.iter().map(|x| x.2).sum::<f64>() / all.len() as f64;
    let top = mean * (1. + 3. * d3 / d2);
    Some((mean, top, all.into_iter().filter(|x| x.2 > top).collect()))
}

/// "The repeated readings of part 4 by operator B are 1.02 apart, and 0.879 is the most ...". None when every range is within its limit.
pub fn range_words(cells: &[Vec<Vec<f64>>], parts: &[String], operators: &[String]) -> Option<String> {
    let (_, top, out) = ranges(cells)?;
    let some: Vec<String> = out.iter().take(6).map(|(p, o, r)| format!("part {} by operator {} ({})", parts[*p], operators[*o], short(*r))).collect();
    (!some.is_empty()).then(|| format!("the repeated readings lie further apart than the upper limit of the ranges, {}, for {}{}. Look for a slip of the reading before you rely on the percentages", short(top), some.join("; "), if out.len() > 6 { format!("; and {} more", out.len() - 6) } else { String::new() }))
}

/// What the page is made of.
pub struct Study<'a> {
    pub g: &'a Grr,
    /// `cells[part][operator]` holds the repeated readings.
    pub cells: &'a [Vec<Vec<f64>>],
    pub parts: &'a [String],
    pub operators: &'a [String],
    /// What was measured, and its unit (may be empty).
    pub what: &'a str,
    pub unit: &'a str,
    pub tolerance: Option<f64>,
    pub sigmas: f64,
    /// The percentage that is judged, and of what.
    pub judged: (f64, &'a str),
    /// The answer, and the sentence of it.
    pub answer: Answer,
    pub said: &'a str,
}

/// The report of a study. The caller adds the title, the source and the settings.
pub fn report(s: &Study) -> Report {
    let g = s.g;
    let head = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let number = |v: f64| Cell::Shown(v, short(v));
    let percent = |v: f64| Cell::Shown(v, format!("{v:.2}"));
    let mean = |c: &[f64]| c.iter().sum::<f64>() / c.len() as f64;

    let mut columns = head(&["Source", "Variance", "Contribution (%)", "Standard deviation", "Study variation (%)"]);
    if s.tolerance.is_some() {
        columns.push("Tolerance (%)".into());
    }
    let shares = [("Gauge R&R", g.grr), ("  Repeatability", g.repeat), ("  Reproducibility", g.operator + g.interaction), ("    Operator", g.operator), ("    Part x operator", g.interaction), ("Part to part", g.part), ("Total", g.total)]
        .into_iter()
        .map(|(name, v)| {
            let mut row = vec![Cell::from(name), number(v), percent(100. * v / g.total), number(v.sqrt()), percent(100. * (v / g.total).sqrt())];
            row.extend(s.tolerance.map(|t| percent(100. * s.sigmas * v.sqrt() / t)));
            row
        })
        .collect();
    let anova = g.table.iter().map(|t| {
        let int = t.source == "Part x operator";
        vec![Cell::from(t.source), number(t.df), number(t.ss), number(t.ms), if int { number(g.f_int) } else { Cell::Empty }, if int { Cell::from(p_value(g.p_int)) } else { Cell::Empty }]
    }).collect();

    let by_part: Vec<Vec<f64>> = s.cells.iter().map(|row| row.iter().map(|c| mean(c)).collect()).collect();
    let names: Vec<String> = s.operators.iter().map(|o| format!("Operator {o}")).collect();
    let mut averages: Vec<Vec<Cell>> = s.parts.iter().zip(&by_part).map(|(p, row)| std::iter::once(Cell::from(p.as_str())).chain(row.iter().map(|v| number(*v))).chain([number(mean(row))]).collect()).collect();
    let of_operator: Vec<f64> = (0..names.len()).map(|o| by_part.iter().map(|row| row[o]).sum::<f64>() / by_part.len() as f64).collect();
    averages.push(std::iter::once(Cell::from("All parts")).chain(of_operator.iter().map(|v| number(*v))).chain([number(mean(&of_operator))]).collect());
    let average_head = std::iter::once("Part".to_string()).chain(names.iter().cloned()).chain(["All operators".to_string()]).collect();
    let readings = s.parts.iter().zip(s.cells).flat_map(|(p, row)| s.operators.iter().zip(row).map(move |(o, c)| [Cell::from(p.as_str()), Cell::from(o.as_str())].into_iter().chain(c.iter().map(|v| Cell::Shown(*v, short(*v)))).collect::<Vec<Cell>>())).collect();
    let readings_head = ["Part".to_string(), "Operator".to_string()].into_iter().chain((1..=g.reps).map(|i| format!("Reading {i}"))).collect();

    let mut parts = vec![
        Part::Facts(vec![
            ("Parts".into(), g.parts.to_string()),
            ("Operators".into(), g.operators.to_string()),
            ("Readings of each part by each operator".into(), g.reps.to_string()),
            ("Distinct categories (ndc)".into(), format!("{} (5 or more is the usual wish)", g.ndc.floor())),
        ]),
        Part::Table(Table { title: "Where the spread comes from".into(), head: columns, rows: shares }),
        Part::Text("The contributions add up to 100 %. The shares of the study variation are their roots and do not add up.".into()),
        Part::Table(Table { title: "ANOVA".into(), head: head(&["Source", "df", "Sum of squares", "Mean square", "F", "p"]), rows: anova }),
        Part::Text(format!("The interaction of part and operator is pooled into repeatability when its p-value is above {}. Here it is {}.", short(KEEP_AT), if g.pooled { "pooled" } else { "kept" })),
    ];
    parts.extend(g.negative.iter().map(|(n, v)| Part::Text(format!("The {n} component came out negative ({}) and is set to 0.", short(*v)))));
    let plot = |y: &str, name: &str, x: &str, over: Vec<(String, Vec<f64>)>| Plot { x_label: x.into(), y_label: y.into(), y_unit: s.unit.into(), name: name.into(), dots: true, over, ..Plot::default() };
    let up_to = |n: usize| (1..=n).map(|i| i as f64).collect::<Vec<f64>>();
    if names.len() <= 3 {
        parts.push(Part::Curve(Curve {
            title: "Averages of the operators, part by part".into(),
            x: up_to(by_part.len()),
            y: by_part.iter().map(|row| mean(row)).collect(),
            note: "Lines that run together: the operators agree. Lines that cross: an operator reads some parts differently.".into(),
            plot: Some(plot("Average", "all operators", "Part, in the order of the table", names.iter().enumerate().map(|(o, n)| (n.clone(), by_part.iter().map(|row| row[o]).collect())).collect())),
            ..Curve::default()
        }));
    } else {
        parts.push(Part::Text("The averages are drawn for up to 3 operators. For more they stand in the table of averages.".into()));
    }
    if let Some((middle, top, _)) = ranges(s.cells) {
        // All parts of the first operator, then all of the second, as such a chart is usually read.
        let y: Vec<f64> = (0..names.len()).flat_map(|o| s.cells.iter().map(move |row| &row[o])).map(|c| c.iter().copied().fold(f64::NEG_INFINITY, f64::max) - c.iter().copied().fold(f64::INFINITY, f64::min)).collect();
        let n = y.len();
        parts.push(Part::Curve(Curve {
            title: "Ranges of the repeated readings".into(),
            x: up_to(n),
            y,
            facts: vec![("Average range".into(), short(middle)), ("Upper limit".into(), short(top))],
            note: range_words(s.cells, s.parts, s.operators).map_or("Every range is within its limit.".to_string(), |w| format!("{}{}.", w[..1].to_uppercase(), &w[1..])),
            plot: Some(plot("Range", "range", &format!("All parts of operator {}, then of the next", s.operators.join(", ")), vec![("average".into(), vec![middle; n]), ("upper limit".into(), vec![top; n])])),
            ..Curve::default()
        }));
    }
    parts.push(Part::Table(Table { title: "Averages".into(), head: average_head, rows: averages }));
    parts.push(Part::Table(Table { title: "Readings".into(), head: readings_head, rows: readings }));

    let worst = match &s.answer { Answer::Held => Worst::Held, Answer::Crossed => Worst::Crossed, Answer::NotChecked(_) => Worst::Open };
    Report {
        summary: format!("Gauge R&R (crossed, ANOVA) of {}: {} parts, {} operators, {} readings each.", s.what, g.parts, g.operators, g.reps),
        verdicts: vec![Verdict {
            place: vec![],
            what: format!("Gauge R&R as a share of {}", s.judged.1),
            value: Some(s.judged.0),
            found: format!("{:.2} %", s.judged.0),
            least: None,
            most: Some(if s.answer == Answer::Crossed { 30. } else { 10. }),
            unit: "%".into(),
            answer: s.answer.clone(),
        }],
        parts,
        how: vec![
            "Analysis of variance of a crossed, balanced study: every operator measured every part the same number of times. The variances follow from the mean squares.".into(),
            format!("The share of the study variation is the standard deviation of the gauge over that of all readings.{}", if s.tolerance.is_some() { format!(" The share of the tolerance is {} standard deviations of the gauge over the tolerance.", short(s.sigmas)) } else { String::new() }),
            "Under 10 % is a PASS, from 10 % to 30 % is for a person to decide, and over 30 % is a FAIL. These are the usual bands.".into(),
            "Distinct categories are 1.41 times the standard deviation of the parts over that of the gauge, cut to a whole number.".into(),
            "The upper limit of the ranges is the average range times 1 + 3 d3 / d2.".into(),
        ],
        own: Some((worst, s.said.to_string())),
        last_word: "Whether the parts stand for the whole production, and whether the gauge is good enough for its job, a person decides.".into(),
        ..Report::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_name_says_operator_and_trial() {
        let p = |n: &str| split_name(n).map(|p| (p.operator, p.trial));
        for (name, who, trial) in [("A1", "A", 1), ("Operator B Trial 2", "Operator B", 2), ("Ann_3", "Ann", 3), ("Bruno T2", "Bruno", 2), ("1-2", "1", 2), ("T1", "T", 1), ("Op 1 rep 10", "Op 1", 10), ("Jörg run 1", "Jörg", 1)] {
            assert_eq!(p(name), Some((who.to_string(), trial)), "{name}");
        }
        // The trial first, no operator, no trial, no number that fits.
        for name in ["Trial 1 Op 2", "Reading 1", "12", "Remark", "", "A99999999999"] {
            assert_eq!(p(name), None, "{name}");
        }
    }
}
