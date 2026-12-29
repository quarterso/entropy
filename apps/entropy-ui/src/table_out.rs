//! What a table and its fit say, as a page and a workbook: for the one table that is open, not only for a comparison.

use std::path::Path;

use entropy::fit::MODELS;
use entropy::sheet::Sheet as Data;
use gpui::Context;
use quarter_kit::report::{As, keep_unless};
use quarter_report::{Answer, Cell, Part, Report, Source, Table as Sheet, Verdict, today};

use crate::state::{Entropy, Show, Table};

/// The most rows of values that a sheet of a workbook holds under its names.
const SHEET_ROWS: usize = 1_048_575;

/// The report of one table: what each column is like, and the curve that was fitted with the points that it left out.
pub fn table_report(t: &Table) -> Report {
    let rows = t.sheet.rows;
    let mut r = Report {
        title: t.name.clone(),
        made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
        date: today(),
        summary: format!("{rows} rows, {} columns.{}", t.sheet.columns.len(), if crate::state::example_of(t).is_some() { " Example data made by Entropy, not a measurement." } else { "" }),
        unproven: entropy::unproven(),
        sentences: true,
        last_word: "This report says what the table is like and what the fitted curve is. Whether the data are good enough is for the engineer.".into(),
        ..Report::default()
    };
    // The hash of the bytes that were read when the file was opened. Read again now, they may be other bytes.
    if let Some(p) = t.file() {
        if let Some(h) = &t.hash {
            r.sources.push(Source { name: crate::state::name_of(p), sha256: h.clone() });
        } else if let Ok(hash) = quarter_report::sha256_file(p) {
            r.sources.push(Source { name: crate::state::name_of(p), sha256: hash });
        }
    }
    // The file is gone, or cannot be read any more: what stands here is of the bytes above.
    if let Some(why) = &t.behind.old {
        r.not_read.push(format!("{why}. The values here are from before"));
    }
    // What the reader did not read, or read only in part, is not checked. The rest of its notes are said aside.
    for n in &t.sheet.notes {
        if n.contains("not read") || n.starts_with("Only the first") || n.starts_with("The file may not be whole") {
            r.not_read.push(n.clone());
        } else {
            r.aside.push(n.clone());
        }
    }
    r.only_unread = true;
    // The checks of the file, as the window shows them: what failed, what was not checked, what passed.
    match &t.checks {
        Some(Ok((file, all))) => {
            r.places = vec!["Column".into()];
            for f in all {
                let answer = if f.not_checked { Answer::NotChecked(f.detail.clone()) } else if f.holds { Answer::Held } else { Answer::Crossed };
                r.verdicts.push(Verdict { place: vec![f.column.clone().unwrap_or_else(|| "Table".into())], what: f.rule.clone(), value: None, found: f.detail.clone(), least: None, most: None, unit: String::new(), answer });
            }
            r.settings.push(("Checks".into(), file.display().to_string()));
            if t.learned {
                r.how.push(entropy::rules::LEARNED.to_string());
            }
            r.how.extend(t.listed.clone());
        }
        Some(Err(e)) => r.not_read.push(format!("The checks could not be read, so nothing of them was checked: {e}")),
        None => {}
    }
    // The parts by serial, the worst first.
    if let Some(p) = &t.parts {
        // Checks that all passed are no pass of the lot while a part of it is not checked.
        if p.open() {
            r.skipped.extend(p.unchecked());
        }
        if p.open() && !r.places.is_empty() {
            r.verdicts.push(Verdict { place: vec!["Table".into()], what: "every part was checked".into(), value: None, found: p.line(), least: None, most: None, unit: String::new(), answer: Answer::NotChecked(p.line()) });
        }
        r.parts.extend(p.report());
        if p.own {
            r.settings.push(("Part column".into(), format!("{}, chosen in the window and not in checks.toml", p.column)));
        }
    }
    // What the table is: the question that made it, units that a person changed.
    if !t.question.is_empty() && t.question.trim() != t.first.trim() {
        r.settings.push(("Query".into(), t.question.clone()));
    }
    if (t.cap.is_some() || t.hist.is_some() || t.mean.is_some())
        && let Some(w) = Entropy::limits_said(t)
    {
        r.settings.push(("Limits".into(), format!("{}: {w}", t.sheet.columns.get(t.picked).map_or("column", |k| k.name.as_str()))));
    }
    for (c, u) in &t.units {
        r.settings.push((format!("Unit of {c}"), format!("{c} shown converted; the source has {u}")));
    }
    // What each column is like.
    let head = ["Column", "Unit", "Values", "Empty", "Least", "Most", "Mean", "Spread", "What stands out"].map(String::from).to_vec();
    let mut table = Sheet { title: "Columns".into(), head, rows: vec![] };
    for (c, s) in t.sheet.columns.iter().zip(t.about.iter()) {
        if c.numbers().is_none() {
            r.skipped.push((format!("Column {}", c.name), format!("it holds words, so only {} different ones were counted and no number was worked out", s.words)));
            continue;
        }
        let n = |v: f64| Cell::Value(v, "");
        table.rows.push(vec![c.name.as_str().into(), c.unit.as_str().into(), n(s.count as f64), n(s.missing as f64), n(s.least), n(s.most), n(s.mean), n(s.spread), s.odd.join(" ").into()]);
    }
    r.parts.push(Part::Table(table));
    // The curve, the points that it left out, and the rule.
    if let (Some(m), Some(Ok(f))) = (t.model.map(|m| &MODELS[m]), &t.fit) {
        let (xu, yu) = (t.over.map_or("", |o| t.sheet.columns[o].unit.as_str()), t.sheet.columns[t.picked].unit.as_str());
        r.parts.push(Part::Head("Curve fit".into()));
        let mut facts = vec![("Model".to_string(), m.name.to_string()), ("Formula".into(), m.formula.to_string())];
        facts.push(("y".into(), t.sheet.columns[t.picked].name.clone()));
        facts.push(("x".into(), t.over.map_or_else(|| "the row number".to_string(), |o| t.sheet.columns[o].name.clone())));
        // The window fits at most a hundred thousand points.
        if let Some((x, _)) = Entropy::pair(t) {
            if let Some(said) = crate::state::Part::of(m.name, x.len()).words(x.len()) {
                facts.push(("Thinned".into(), said));
            }
        }
        for (i, ((n, v), w)) in m.numbers.iter().zip(&f.numbers).zip(&f.within).enumerate() {
            let u = entropy::fitwords::unit_of(m.name, i, xu, yu);
            facts.push((n.to_string(), format!("{} ± {}{}", entropy::sheet::short(*v), entropy::sheet::short(*w), if u.is_empty() { String::new() } else { format!(" {u}") })));
        }
        if let Some((l, v)) = entropy::fitwords::time_constant(m.name, &f.numbers, xu) {
            facts.push((l.to_string(), v));
        }
        facts.push(("R²".into(), f.r_squared()));
        facts.push(("Points".into(), f.points.to_string()));
        r.parts.push(Part::Facts(facts));
        if !t.fit_out.is_empty() {
            let rows: Vec<String> = t.fit_out.iter().map(|i| (i + 1).to_string()).collect();
            let n = t.fit_out.len();
            r.parts.push(Part::Text(format!("{n} {} left out of the fit because {} far from the curve: row {}. {}", if n == 1 { "point was" } else { "points were" }, if n == 1 { "it stands" } else { "they stand" }, rows.join(", "), entropy::robust::RULE)));
        } else if t.keep_outliers {
            r.parts.push(Part::Text("Every point is fitted, also those that stand far from the curve.".into()));
        }
        r.how.push(entropy::robust::RULE.to_string());
        // The fit against its limits from the checks of the file: one verdict for each limit, or Not checked when there is none.
        if let Some(lines) = Entropy::fit_judged(t) {
            if r.places.is_empty() {
                r.places = vec!["Column".into()];
            }
            let name = t.sheet.columns[t.picked].name.clone();
            for l in &lines {
                r.parts.push(Part::Text(l.words()));
                let (answer, value, found, least, most) = match &l.judgement {
                    entropy::mean::Judgement::NotChecked(w) => (Answer::NotChecked(format!("{w}.")), None, String::new(), None, None),
                    j => {
                        let shown = format!("{} {}", if l.what == "R²" { "R²" } else { "residual" }, entropy::sheet::short(l.value.unwrap_or(f64::NAN)));
                        let (lo, hi) = if l.least { (l.limit, None) } else { (None, l.limit) };
                        (if matches!(j, entropy::mean::Judgement::Pass { .. }) { Answer::Held } else { Answer::Crossed }, l.value, shown, lo, hi)
                    }
                };
                let yu = if l.least { String::new() } else { yu.to_string() };
                r.verdicts.push(Verdict { place: vec![name.clone()], what: format!("Fit: {}", l.what), value, found, least, most, unit: yu, answer });
            }
            r.margins = true;
            r.how.push(format!("Fit: R² must be at least the limit fit_r2 and the residual standard deviation at most fit_residual (checks.toml). Nothing is passed with fewer than {} points, with points left out of the fit, or when the residuals keep one side over long stretches; a miss is a FAIL in all of these cases. Without a limit it says Not checked.", entropy::fitcheck::ENOUGH));
        }
        // The points with the curve, for the workbook.
        if let Some((x, y)) = Entropy::pair(t) {
            if x.len() > SHEET_ROWS {
                r.parts.push(Part::Text(format!("The points of the fit are not listed: {} are more than a sheet of a workbook holds.", x.len())));
            } else {
                let mut points = Sheet { title: "Fit points".into(), head: ["Row", "x", "y", "Curve", "Left out"].map(String::from).to_vec(), rows: vec![] };
                for (i, (a, b)) in x.iter().zip(&y).enumerate() {
                    points.rows.push(vec![Cell::Value((i + 1) as f64, ""), Cell::Value(*a, ""), Cell::Value(*b, ""), Cell::Value(m.value(&f.numbers, *a), ""), if t.fit_out.contains(&i) { "yes".into() } else { Cell::Empty }]);
                }
                r.parts.push(Part::Sheet(points));
            }
        }
    }
    // A curve that was chosen and is not in the report, or its limits would be missing without a word.
    match (t.model.map(|m| MODELS[m].name), &t.fit) {
        (Some(m), None) => r.skipped.push(("Curve fit".into(), if Entropy::pair(t).is_some() { format!("{m} is chosen and not fitted yet. Open Curves, wait for the fit and save again") } else { format!("{m} is chosen, and the column or the x-axis holds no numbers") })),
        (Some(m), Some(Err(e))) => r.skipped.push(("Curve fit".into(), format!("{m} was not fitted: {e}"))),
        _ => {}
    }
    groups_part(&mut r, t);
    // The control chart, when the window shows one.
    if let Some(Ok(k)) = &t.control {
        r.parts.push(Part::Head("Control chart".into()));
        r.parts.push(Part::Text(format!("{}. {}", k.first_line(), k.checked())));
        r.parts.push(Part::Facts(k.limits()));
        let mut points = Sheet { title: "Control chart points".into(), head: ["Point", "First row", "Value", "Centre", "Upper limit", "Lower limit", "Run rules broken"].map(String::from).to_vec(), rows: vec![] };
        for (i, p) in k.points.iter().enumerate() {
            let rules: Vec<String> = k.hits.iter().filter(|h| h.point == i).map(|h| format!("{}: {}", k.panels[h.panel].name, h.rules.iter().map(|x| format!("rule {x}")).collect::<Vec<_>>().join(", "))).collect();
            let a = &k.panels[0];
            points.rows.push(vec![p.label.as_str().into(), Cell::Value(p.row as f64, ""), Cell::Value(a.y[i], ""), Cell::Value(a.center[i], ""), Cell::Value(a.ucl[i], ""), Cell::Value(a.lcl[i], ""), if rules.is_empty() { Cell::Empty } else { rules.join("; ").into() }]);
        }
        if k.points.len() <= SHEET_ROWS {
            r.parts.push(Part::Sheet(points));
        } else {
            r.parts.push(Part::Text(format!("The points of the control chart are not listed: {} are more than a sheet of a workbook holds.", k.points.len())));
        }
        // With limits that are held the later readings pass or fail, as on the command line.
        if let Some(h) = &k.held {
            r.parts.push(Part::Text(h.limits.notes().join(" ")));
            if r.places.is_empty() {
                r.places = vec!["Column".into()];
            }
            let line = k.first_line();
            let answer = match k.word() {
                Some("PASS") => Answer::Held,
                Some("FAIL") => Answer::Crossed,
                _ => Answer::NotChecked(line.trim_start_matches("Not checked: ").to_string()),
            };
            let name = Entropy::taken(t).map(|x| x.name).unwrap_or_default();
            r.verdicts.push(Verdict { place: vec![name], what: "Control chart: later readings against held limits".into(), value: None, found: line, least: None, most: None, unit: String::new(), answer });
        }
        r.how.push(format!("Control chart: limits are three times the spread within ({}) from the centre line. {}", k.method.words(), k.checked()));
        r.aside.extend(Entropy::taken(t).map(|x| x.notes()).unwrap_or_default().into_iter().map(|n| format!("Control chart: {n}")));
    }
    if let Some(Err(e)) = &t.control {
        r.skipped.push(("Control chart".into(), e.trim_start_matches("Not checked: ").into()));
    }
    // The capability, when the window shows it: PASS or FAIL with the margin to 1.33, or Not checked with the reason.
    if let Some(res) = &t.cap {
        // Several columns that are taken together are all named.
        let across = Entropy::taken(t).ok().filter(|x| x.across.is_some()).map(|x| x.name);
        let name = across.as_deref().unwrap_or_else(|| t.sheet.columns.get(t.picked).map_or("column", |k| k.name.as_str()));
        let req = Entropy::required(t).unwrap_or(entropy::capability::REQUIRED);
        if r.places.is_empty() {
            r.places = vec!["Column".into()];
        }
        r.parts.push(Part::Head("Capability".into()));
        let (answer, value, found) = match res {
            Ok(c) => {
                r.parts.push(Part::Facts(c.facts()));
                for n in &c.notes {
                    r.aside.push(format!("Capability of {name}: {n}"));
                }
                let (word, said) = Entropy::cap_said(t, c, req);
                r.parts.push(Part::Text(said.clone()));
                if let Some(Ok(s)) = &t.study {
                    r.parts.push(Part::Text(s.stable_words()));
                    if s.unused() {
                        r.aside.push(format!("Capability of {name}: {}", entropy::points_stay::UNUSED));
                    }
                    r.parts.push(Part::Text(s.normal_words()));
                    r.parts.extend(s.curve_words().into_iter().map(Part::Text));
                    r.parts.push(Part::List(s.indices.iter().map(|i| i.words()).collect()));
                }
                let index = match &t.study {
                    Some(Ok(s)) => s.judged().1,
                    _ => c.cpk.zip(c.ppk).map(|(a, b)| a.min(b)),
                };
                match (word, index) {
                    // The line of the table says it too, because a table is often read alone.
                    ("PASS", Some(i)) => (Answer::Held, Some(i), match &t.study {
                        Some(Ok(s)) => format!("{i:.2}{}", s.stays().map(|w| format!(", and {}", entropy::points_stay::stay_words(&s.control, w).trim_end_matches('.'))).unwrap_or_default()),
                        _ => format!("{i:.2}"),
                    }),
                    ("FAIL", Some(i)) if i < req => (Answer::Crossed, Some(i), if c.outside > 0 { format!("{i:.2}, and {} of {} values beyond the limits", c.outside, c.count) } else { format!("{i:.2}") }),
                    // A value beyond a limit was seen, whatever the index is.
                    ("FAIL", _) => (Answer::Crossed, None, said.trim_start_matches("FAIL. ").to_string()),
                    _ => (Answer::NotChecked(said.trim_start_matches("Not checked: ").trim_end_matches(" The indices are shown, and nothing is called good or bad.").to_string()), None, String::new()),
                }
            }
            Err(e) => {
                r.parts.push(Part::Text(format!("Not checked: {e}.")));
                (Answer::NotChecked(format!("{e}.")), None, String::new())
            }
        };
        r.margins = true;
        r.verdicts.push(Verdict { place: vec![name.to_string()], what: match &t.study { Some(Ok(s)) => format!("Capability: {}", s.judged().0), _ => "Capability: smaller of Cpk and Ppk".into() }, value, found, least: Some(req), most: None, unit: String::new(), answer });
        r.how.push(format!("Capability: Cp and Cpk use the spread within subgroups (the pooled deviation with c4, or by choice the average range over d2 or the average deviation over c4) or, for single readings, the average moving range over 1.128; Pp and Ppk use the sample standard deviation. The smaller of Cpk and Ppk is held against {req}. Nothing is passed when a point of the control chart is beyond 3 sigma, until a named person says why it stays. That is not accepted when a point is too far out, when there are too many, or when the mean or the spread changes during the study, each at 1 in 20. Nothing is passed with fewer than {} values, with a cell that holds a word or a mark such as NaN or a dash, with more than 1 empty cell in 20 readings, or with values that are clearly not normal; those say Not checked. A reason that you type for the rows counts in their place. A value beyond a limit is a FAIL in all of these cases. Without a limit, on a table that was not read whole or that Entropy changed, and on rows in different units, nothing is judged.", entropy::capability::ENOUGH));
        if let Some(Ok(s)) = &t.study && s.curve.is_some() {
            r.how.push(format!("{name} was judged by the {}, and not by Cp and Cpk, which assume a normal curve. The control chart of the study holds the normal scores of the values.", s.judged().0));
        }
    }
    // The mean against its target, when the window shows it: PASS when the target is inside the 95 % interval, FAIL with how far outside.
    if let Some(res) = &t.mean {
        let k = t.sheet.columns.get(t.picked);
        let name = k.map_or("column", |k| k.name.as_str());
        let unit = k.map_or(String::new(), |k| k.unit.clone());
        if r.places.is_empty() {
            r.places = vec!["Column".into()];
        }
        r.parts.push(Part::Head("Mean".into()));
        let (answer, value, found, least, most) = match res {
            Ok(m) => {
                r.parts.push(Part::Facts(m.facts()));
                r.parts.push(Part::Text(m.words()));
                for n in &m.notes {
                    r.aside.push(format!("Mean of {name}: {n}"));
                }
                match m.judge() {
                    entropy::mean::Judgement::Pass { .. } => (Answer::Held, m.target, format!("mean {}", entropy::sheet::short(m.mean)), Some(m.low), Some(m.high)),
                    entropy::mean::Judgement::Fail { .. } => (Answer::Crossed, m.target, format!("mean {}", entropy::sheet::short(m.mean)), Some(m.low), Some(m.high)),
                    entropy::mean::Judgement::NotChecked(w) => (Answer::NotChecked(format!("{w}.")), None, String::new(), None, None),
                }
            }
            Err(e) => {
                r.parts.push(Part::Text(format!("Not checked: {e}.")));
                (Answer::NotChecked(format!("{e}.")), None, String::new(), None, None)
            }
        };
        r.margins = true;
        r.verdicts.push(Verdict { place: vec![name.to_string()], what: "Mean: target inside the 95 % interval".into(), value, found, least, most, unit, answer });
        r.how.push(format!("Mean: the 95 % interval of the mean is the mean plus and minus Student's t (n - 1 degrees of freedom) times the standard deviation over the square root of n. The target (target = in checks.toml) passes when it is inside the interval, and the margin is its distance to the nearer end; outside fails. Nothing is judged with fewer than {} values, with cells that have no value (up to 1 empty or n/a cell in 20 readings is counted and named, and more of them, a word, or a mark such as NaN or a dash need a reason), with no spread, or without a target; those say Not checked.", entropy::mean::ENOUGH));
    }
    // Normality, when the window shows it: PASS, FAIL with the margin to p = 0.05, or Not checked with the reason.
    if let Some(res) = &t.norm {
        let name = t.sheet.columns.get(t.picked).map_or("column", |k| k.name.as_str());
        if r.places.is_empty() {
            r.places = vec!["Column".into()];
        }
        r.parts.push(Part::Head("Normality".into()));
        let alpha = entropy::normality::ALPHA;
        let (answer, value, found) = match res {
            Ok(n) => {
                r.parts.push(Part::Facts(n.facts()));
                let j = n.judge();
                r.parts.push(Part::Text(n.words()));
                for note in &n.notes {
                    r.aside.push(format!("Normality of {name}: {note}"));
                }
                match &j {
                    entropy::normality::Judgement::Pass { p, .. } => (Answer::Held, Some(*p), format!("p = {p:.3}")),
                    entropy::normality::Judgement::Fail { p, .. } => (Answer::Crossed, Some(*p), format!("p = {p:.3}")),
                    entropy::normality::Judgement::NotChecked(w) => (Answer::NotChecked(format!("{w}.")), None, String::new()),
                }
            }
            Err(e) => {
                r.parts.push(Part::Text(format!("Not checked: {e}.")));
                (Answer::NotChecked(format!("{e}.")), None, String::new())
            }
        };
        r.margins = true;
        r.verdicts.push(Verdict { place: vec![name.to_string()], what: "Normality: p-value of Jarque-Bera".into(), value, found, least: Some(alpha), most: None, unit: String::new(), answer });
        r.how.push(format!("Normality: Jarque-Bera, from the skewness and kurtosis of the values; the p-value is exp(-JB / 2). A p-value above {alpha} passes (no sign of non-normal values; a test cannot prove it), at or below fails. Nothing is judged with fewer than {} values, with cells that have no value (up to 1 empty or n/a cell in 20 readings is counted and named, and more of them, a word, or a mark such as NaN or a dash need a reason), or without spread; those say Not checked.", entropy::normality::ENOUGH));
    }
    // The histogram, when the window shows one.
    if let Some(Ok(h)) = &t.hist {
        let name = t.sheet.columns.get(t.picked).map_or("column", |k| k.name.as_str());
        r.parts.push(Part::Head("Histogram".into()));
        r.parts.push(Part::Text(format!("{name}: {}. Bins include their left edge and not their right one; the last bin includes the maximum.", h.rule)));
        let mut bins = Sheet { title: "Histogram bins".into(), head: ["Bin", "From", "To", "Count"].map(String::from).to_vec(), rows: vec![] };
        for i in 0..h.counts.len() {
            bins.rows.push(vec![h.bin_label(i).as_str().into(), Cell::Value(h.edges[i], ""), Cell::Value(h.edges[i + 1], ""), Cell::Value(h.counts[i] as f64, "")]);
        }
        r.parts.push(Part::Table(bins));
        r.parts.push(Part::Facts(h.facts()));
        if let Some(s) = h.status() {
            if r.places.is_empty() {
                r.places = vec!["Column".into()];
            }
            let answer = match s {
                entropy::histogram::Status::Held => Answer::Held,
                entropy::histogram::Status::Crossed => Answer::Crossed,
                // The reason that the window shows. Cells that were not read are counted.
                entropy::histogram::Status::NotChecked if h.held.is_some() => Answer::NotChecked(format!("{}.", h.held.as_deref().unwrap_or_default())),
                entropy::histogram::Status::NotChecked if h.unreadable == 0 && !h.gaps.is_empty() => Answer::NotChecked(format!("{}.", h.gaps.join("; "))),
                entropy::histogram::Status::NotChecked => Answer::NotChecked(format!("{} not read, so no value of them was held against a limit.", if h.unreadable == 1 { "1 cell was".to_string() } else { format!("{} cells were", h.unreadable) })),
            };
            let found = if h.held.is_some() { String::new() } else { h.limits_words().unwrap_or_default().trim_start_matches(s.word()).trim_start_matches(". ").to_string() };
            r.verdicts.push(Verdict { place: vec![name.to_string()], what: "Histogram: values outside the limits".into(), value: h.held.is_none().then(|| h.outside() as f64), found, least: None, most: None, unit: String::new(), answer });
        }
        for n in &h.notes {
            r.aside.push(format!("Histogram of {name}: {n}"));
        }
        r.how.push(format!("Histogram: {}. A value is outside a limit when it is below the lower or above the upper limit; a value on a limit is inside. Cells that are not numbers are counted and named, never binned and never taken for zero.", h.rule));
    }
    // The box plot, when the window shows one: each box in words and as a table, the method, and what was left out.
    match &t.boxes {
        Some(Ok(p)) => {
            r.parts.push(Part::Head("Box plot".into()));
            // As facts, so that the result copied as text has them too.
            let mut facts = vec![("Box plot".to_string(), p.headline()), ("Method".into(), format!("{}.", entropy::boxplot::METHOD))];
            facts.extend(p.boxes.iter().map(|b| ("Box".to_string(), p.box_line(b))));
            let left = p.left_out_words();
            if !left.is_empty() {
                facts.push(("Left out".into(), left));
            }
            r.parts.push(Part::Facts(facts));
            let mut boxes = Sheet { title: "Boxes".into(), head: ["Box", "n", "Min", "Q1", "Median", "Q3", "Max", "Whisker low", "Whisker high", "Outliers", "Mean"].map(String::from).to_vec(), rows: vec![] };
            for b in &p.boxes {
                boxes.rows.push(vec![b.name.as_str().into(), Cell::Value(b.n as f64, ""), Cell::Value(b.min, ""), Cell::Value(b.q1, ""), Cell::Value(b.median, ""), Cell::Value(b.q3, ""), Cell::Value(b.max, ""), Cell::Value(b.low, ""), Cell::Value(b.high, ""), Cell::Value(b.outliers.len() as f64, ""), Cell::Value(b.mean, "")]);
            }
            r.parts.push(Part::Table(boxes));
            r.aside.extend(p.notes.iter().map(|n| format!("Box plot of {}: {n}", p.column)));
            r.how.push(format!("Box plot: {}.", entropy::boxplot::METHOD));
        }
        Some(Err(e)) => r.skipped.push(("Box plot".into(), e.clone())),
        None => {}
    }
    // The bar chart, when the window shows one.
    match &t.bars {
        Some(Ok(b)) => {
            r.parts.push(Part::Head("Bar chart".into()));
            let mut facts = vec![("Bar chart".to_string(), b.headline())];
            facts.extend(b.bars.iter().map(|x| ("Bar".to_string(), format!("{}: {}", x.name, b.label(x)))));
            let left = b.left_out_words();
            if !left.is_empty() {
                facts.push(("Left out".into(), left));
            }
            r.parts.push(Part::Facts(facts));
            let mut bars = Sheet { title: "Bars".into(), head: [b.category.as_str(), "Rows", if b.value.is_some() { "n in the mean" } else { "Share of the rows" }, if b.value.is_some() { "Mean" } else { "" }].into_iter().filter(|h| !h.is_empty()).map(String::from).collect(), rows: vec![] };
            for x in &b.bars {
                let mut row: Vec<Cell> = vec![x.name.as_str().into(), Cell::Value(x.rows as f64, "")];
                match &b.value {
                    Some(_) => row.extend([Cell::Value(x.n as f64, ""), x.mean.map_or(Cell::Text("no number".into()), |m| Cell::Value(m, ""))]),
                    None => row.push(Cell::Text(format!("{:.1} %", 100. * x.rows as f64 / (b.rows - b.no_category).max(1) as f64))),
                }
                bars.rows.push(row);
            }
            r.parts.push(Part::Table(bars));
            r.aside.extend(b.notes.iter().map(|n| format!("Bar chart of {}: {n}", b.category)));
        }
        Some(Err(e)) => r.skipped.push(("Bar chart".into(), e.clone())),
        None => {}
    }
    r.how.push("Each column is summed up from the cells that are numbers. A value is said to stand out when it lies outside 1.5 times the interquartile range from the quartiles.".into());
    r
}

/// What the window says under Compare groups: each group with its mean and the interval of it, and the sentences below. A comparison that
/// was asked for and not made is said too.
fn groups_part(r: &mut Report, t: &Table) {
    let Some((by, answer)) = &t.groups else { return };
    let shown = t.sheet.columns.get(t.picked).filter(|k| k.numbers().is_some() && *by != t.picked && t.over != Some(t.picked));
    let (Some(what), Some(by)) = (shown, t.sheet.columns.get(*by)) else { return };
    let title = format!("Compare groups: {} by {}", what.name, by.name);
    // The comparison is of the values from before.
    if let Some(why) = &t.behind.old {
        return r.skipped.push((title, why.clone()));
    }
    match answer {
        Some(Ok(a)) => {
            let named = |w: &str| if what.unit.is_empty() { w.to_string() } else { format!("{w} ({})", what.unit) };
            let rows = a.groups.iter().map(|g| vec![Cell::from(g.name.as_str()), Cell::Value(g.count as f64, ""), Cell::Value(g.mean, ""), Cell::Value(g.within.0, ""), Cell::Value(g.within.1, "")]).collect();
            r.parts.push(Part::Head(title));
            r.parts.push(Part::Table(Sheet { title: "Groups".into(), head: vec!["Group".to_string(), "n".into(), named("Mean"), named("95 % interval from"), named("95 % interval to")], rows }));
            r.parts.extend(a.words.iter().cloned().map(Part::Text));
        }
        Some(Err(e)) => match e.strip_prefix("Not checked: ") {
            Some(why) => r.skipped.push((title, why.to_string())),
            // Too many groups, as subgroups can be, or too few values: that is said, and nothing of the table is open for it.
            None => r.parts.extend([Part::Head(title), Part::Text(format!("{e}."))]),
        },
        None => r.skipped.push((title, "the comparison was not ready when this was saved. Wait for it and save again".into())),
    }
}

/// The most cells of a table that are put into the workbook of a report.
const MOST_CELLS: usize = 5_000_000;

/// The rows of the table as a sheet of the workbook, since the summaries alone are not the table. What the sheet cannot
/// hold is said in its place, never cut.
pub fn data_sheet(s: &Data) -> Sheet {
    let none = |why: String| Sheet { title: "Data".into(), head: vec!["Note".into()], rows: vec![vec![format!("The rows are not in this workbook: {why}. Save them with File, Export table, as CSV.").into()]] };
    let (rows, cols) = (s.rows, s.columns.len());
    if rows > 1_048_575 || cols > 16_384 || rows.saturating_mul(cols) > MOST_CELLS {
        return none(format!("the table has {rows} rows and {cols} columns, more than are put into a report"));
    }
    // As a file writes them: times as times, and a column with a cell such as 00123 or <0.5 as text.
    let entropy::sheet::Exported { columns, times, marks, .. } = s.exported(|_| false);
    let mut out: Vec<Vec<Cell>> = (0..rows).map(|_| Vec::with_capacity(cols)).collect();
    for (k, c) in columns.iter().enumerate() {
        let from = times.iter().find(|t| t.0 == k).map(|t| t.1);
        for (i, row) in out.iter_mut().enumerate() {
            row.push(match &c.cells {
                quarter_query::Cells::Numbers(v) => match (v.get(i).copied().filter(|x| !x.is_nan()), from) {
                    (None, _) => Cell::Empty,
                    (Some(x), Some(from)) => chrono::DateTime::from_timestamp_micros(((from + x) * 1e6).round() as i64).map_or(Cell::Empty, |d| d.naive_utc().format("%Y-%m-%d %H:%M:%S%.f").to_string().into()),
                    (Some(x), None) if x.is_finite() => Cell::Value(x, ""),
                    (Some(x), None) => x.to_string().into(),
                },
                quarter_query::Cells::Words(v) => v.get(i).filter(|w| !w.is_empty()).map_or(Cell::Empty, |w| w.as_str().into()),
            });
        }
    }
    // An empty cell would not say that a reading went wrong.
    for (column, row, word) in marks {
        out[row][column] = word.into();
    }
    if out.iter().flatten().any(|c| matches!(c, Cell::Text(t) if t.chars().count() > 32_000)) {
        return none("a cell holds more than 32,000 letters".into());
    }
    let title = if s.gap_words(&[]).is_some() { "Data (not whole)" } else { "Data" };
    Sheet { title: title.into(), head: columns.into_iter().map(|c| c.name).collect(), rows: out }
}

impl Entropy {
    /// Save report… and Export to Excel… for the table that is open.
    pub fn write_table(&mut self, kind: As, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return self.say("There is no table open.", false, cx) };
        // The report has what is switched on, also when it is saved from a view that does not draw it, such as Rows.
        Entropy::judge(t, Show::Plot);
        t.settle();
        let (mut r, name) = (table_report(t), t.name.clone());
        if kind == As::Excel {
            r.parts.push(Part::Sheet(data_sheet(t.source.as_deref().unwrap_or(&t.sheet))));
        }
        let folder = t.file().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        // A query has no file that the report could name, and a workbook may be open beside it.
        let mut basis = t.behind.basis();
        keep_unless(&r, kind, &folder, &name, move |s: &mut Self, to| crate::sql::not_over(to, &s.open_files()).or_else(|| basis.moved()), cx, |s: &mut Self, text, good, cx| s.say(text, good, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let mut text = "time (min),temperature (°C),note\n".to_string();
        for i in 0..21 {
            text += &format!("{i},{},ok\n", if i == 10 { 40. } else { 20. + 0.1 * f64::from(i % 3) });
        }
        let mut t = Table::new("cooling.csv".into(), None, Data::read(text.as_bytes()).unwrap());
        let (x, y) = (t.sheet.columns[0].numbers().unwrap().to_vec(), t.sheet.columns[1].numbers().unwrap().to_vec());
        let r = entropy::robust::without_outliers(&MODELS[0], &x, &y).unwrap();
        (t.model, t.fit, t.fit_out) = (Some(0), Some(Ok(r.fit)), r.left_out);
        t
    }

    /// A curve was chosen, and the report was saved before it was fitted, as from Rows: the page did not have it and did not say so.
    #[test]
    fn a_chosen_curve_that_is_not_in_the_report_is_said() {
        let skipped = |t: &Table| table_report(t).skipped.into_iter().find(|s| s.0 == "Curve fit").map(|s| s.1);
        let mut t = table();
        assert_eq!(skipped(&t), None);
        t.fit = None;
        assert!(skipped(&t).is_some_and(|w| w.contains("not fitted yet") && w.contains("Open Curves")));
        t.fit = Some(Err("too few points".into()));
        assert!(skipped(&t).is_some_and(|w| w.contains("too few points")));
        t.model = None;
        t.fit = None;
        assert_eq!(skipped(&t), None);
    }

    #[test]
    fn checks_that_could_not_be_read_are_not_called_a_file_that_was_not_read() {
        let mut t = table();
        t.checks = Some(Err("line 2 is no check".into()));
        let r = table_report(&t);
        let open = r.not_checked();
        assert!(open.iter().any(|o| o.kind == "Not read" && o.what == "The checks could not be read, so nothing of them was checked") && open.iter().all(|o| o.kind != "File not read"), "{open:#?}");
        let whole = r.whole_text();
        assert_eq!(whole.matches("line 2 is no check").count(), 1, "{whole}");
    }

    /// Finding of 25 December: the panel said that two lots differ, and the saved report was silent about it. Lot B has one reading OVER.
    #[test]
    fn the_report_has_the_comparison_of_two_groups() {
        let mut t = Table::new("lots.csv".into(), None, Data::read(b"lot,x (mm)\nA,10\nA,10.1\nA,9.9\nA,10\nA,10.1\nB,12\nB,12.1\nB,11.9\nB,12\nB,OVER\n").unwrap());
        (t.picked, t.over) = (1, None);
        assert!(!table_report(&t).whole_text().contains("Compare groups"), "nothing on screen, nothing in the report");
        // Not ready yet.
        t.groups = Some((0, None));
        assert!(table_report(&t).skipped.iter().any(|s| s.0 == "Compare groups: x by lot" && s.1.contains("save again")));
        let a = entropy::groups::of_sheet(&t.sheet, 0, 1);
        let words = a.clone().unwrap().words;
        assert!(words[0].starts_with("Mean of B is") && words.last().is_some_and(|w| w == "Left out of B: 1 of 5 readings (not a number or empty)."), "{words:?}");
        t.groups = Some((0, Some(a)));
        let r = table_report(&t);
        assert!(r.skipped.iter().all(|s| !s.0.starts_with("Compare groups")), "{:?}", r.skipped);
        let text = r.whole_text();
        for want in words.iter().map(String::as_str).chain(["Compare groups: x by lot", "Mean (mm)", "95 % interval from (mm)"]) {
            assert!(text.contains(want), "{want}: {text}");
        }
        let rows = r.parts.iter().find_map(|p| if let Part::Table(s) = p && s.title == "Groups" { Some(s.rows.clone()) } else { None }).unwrap();
        assert_eq!(rows.iter().map(|r| (r[0].clone(), r[1].clone())).collect::<Vec<_>>(), [(Cell::from("A"), Cell::Value(5., "")), (Cell::from("B"), Cell::Value(4., ""))]);
        assert!(quarter_report::book::book(&r).is_ok());
        // One that was not made is under Not checked, with the reason. Too few values is an answer, and nothing is open for it.
        t.groups = Some((0, Some(Err("Not checked: x is not in one unit".into()))));
        assert!(table_report(&t).skipped.contains(&("Compare groups: x by lot".to_string(), "x is not in one unit".to_string())));
        t.groups = Some((0, Some(Err("B has 1 value. Each group needs at least 2".into()))));
        let r = table_report(&t);
        assert!(r.skipped.iter().all(|s| !s.0.starts_with("Compare groups")) && r.whole_text().contains("B has 1 value. Each group needs at least 2."));
    }

    /// The file behind the table is gone. The comparison on the screen is of the values from before, so the report does not give it as a result.
    #[test]
    fn a_comparison_of_an_older_file_is_not_reported() {
        let mut t = Table::new("lots.csv".into(), None, Data::read(b"lot,x (mm)\nA,10\nA,10.1\nA,9.9\nB,12\nB,12.1\nB,11.9\n").unwrap());
        (t.picked, t.over) = (1, None);
        let a = entropy::groups::of_sheet(&t.sheet, 0, 1);
        let words = a.clone().unwrap().words;
        t.groups = Some((0, Some(a)));
        assert!(table_report(&t).whole_text().contains(&words[0]) && table_report(&t).not_read.is_empty());
        t.behind.old = Some("lots.csv is no longer there".into());
        let r = table_report(&t);
        assert!(r.skipped.contains(&("Compare groups: x by lot".to_string(), "lots.csv is no longer there".to_string())), "{:?}", r.skipped);
        assert!(!r.whole_text().contains(&words[0]) && r.not_read == ["lots.csv is no longer there. The values here are from before"]);
    }

    /// The limit in the checks may be 0.05 or 5 when neither the heading nor the rule says %, so the window takes none of the two.
    #[test]
    fn a_limit_without_a_unit_is_not_held_against_percentages() {
        use entropy::workbook::{Page, Row, Value};
        let row = |at: u32, v: Value| Row { at, hidden: false, formulas: vec![], cells: vec![(0, Value::Text(format!("S{at}").into())), (1, v)] };
        let head = Row { at: 1, hidden: false, formulas: vec![], cells: vec![(0, Value::Text("part".into())), (1, Value::Text("yield".into()))] };
        let p = Page { rows: vec![head, row(2, Value::Percent(0.85)), row(3, Value::Percent(0.86)), row(4, Value::Percent(0.87))], ..Page::default() };
        let mut t = Table::new("y.xlsx".into(), Some("/nowhere/y.xlsx".into()), entropy::lists::table(&p));
        t.picked = 1;
        assert_eq!((t.sheet.columns[1].unit.as_str(), t.sheet.columns[1].numbers().unwrap()), ("%", &[85., 86., 87.][..]));
        let mut limits = |checks: &str| {
            t.rules = Some(Some(Ok(("checks.toml".into(), entropy::rules::Rules::read(checks).unwrap().tables))));
            crate::state::limits_of(&t, &t.sheet.columns[1])
        };
        assert!(limits("[[table]]\nfiles = \"*\"\n[table.column.yield]\nleast = 0.9\n").unwrap_err().contains("unit = \"%\""));
        assert_eq!(limits("[[table]]\nfiles = \"*\"\n[table.column.yield]\nleast = 90\nunit = \"%\"\n"), Ok((Some(90.), None)));
    }

    /// The workbook holds the rows themselves: numbers as numbers, serials with their zeros, an empty cell as empty.
    #[test]
    fn the_workbook_of_a_table_holds_its_rows() {
        let s = Data::read(b"serial,volts (V),note\n007,1.5,ok\n012,,=A1\n").unwrap();
        let d = data_sheet(&s);
        assert_eq!((d.title.as_str(), d.head), ("Data", vec!["serial".to_string(), "volts (V)".to_string(), "note".to_string()]));
        assert_eq!(d.rows, vec![vec![Cell::from("007"), Cell::Value(1.5, ""), Cell::from("ok")], vec![Cell::from("012"), Cell::Empty, Cell::from("=A1")]]);
    }

    /// A reading that went wrong keeps its word in the workbook of a report, beside an empty cell that stays empty.
    #[test]
    fn the_workbook_of_a_table_keeps_a_mark() {
        let s = Data::read(b"id,volts (V)\n1,1.5\n2,null\n3,\n4,2.5\n").unwrap();
        let rows = data_sheet(&s).rows;
        assert_eq!(rows.iter().map(|r| r[1].clone()).collect::<Vec<_>>(), [Cell::Value(1.5, ""), Cell::from("null"), Cell::Empty, Cell::Value(2.5, "")]);
    }

    /// A table that is open can be handed in: its columns, what stands out, the curve and the points left out of it, and what
    /// was not looked at, all on the page and in the workbook.
    #[test]
    fn one_open_table_makes_a_report_with_its_fit_and_what_was_left_out() {
        let r = table_report(&table());
        assert_eq!(r.title, "cooling.csv");
        let page = quarter_report::page::page(&r);
        for want in ["Curve fit", "a + b x", "1 point was left out", "row 11", "interquartile", "note", "Not checked"] {
            assert!(page.contains(want), "{want}: {page}");
        }
        assert!(quarter_report::book::book(&r).is_ok());
        assert!(r.skipped.iter().any(|s| s.0.contains("note")), "a column of words is not summed up: {:?}", r.skipped);
        assert!(page.contains("temperature") && page.contains("time"), "y and x are named: {page}");
    }

    /// A table with a control chart on screen hands in the chart: the first line in the shared words, the rules that were
    /// checked, and the points with their limits for the workbook.
    #[test]
    fn a_control_chart_on_screen_is_in_the_report() {
        let mut t = table();
        t.picked = 1;
        assert!(table_report(&t).parts.iter().all(|p| !matches!(p, Part::Head(h) if h == "Control chart")), "no chart on screen, none in the report");
        t.control = Some(Entropy::control_of(&t));
        let r = table_report(&t);
        let page = quarter_report::page::page(&r);
        for want in ["Control chart", "points break a run rule. First: row", "row 8, 8 in a row on one side", "Western Electric rules checked", "Not checked: Nelson"] {
            assert!(page.contains(want), "{want}: {page}");
        }
        assert!(quarter_report::book::book(&r).is_ok());
    }

    /// The window judges nothing on a table that was not read whole, as the command line does: a line with too few cells, a
    /// last number with no line end. The same table without the fault is judged, so the fault is what stops it.
    #[test]
    fn a_table_that_was_not_read_whole_is_never_passed_in_the_window() {
        let rows: String = (0..40).map(|i| { let p = (i as f64 + 0.5) / 40.; format!("{},{:.4}\n", i + 1, 10. + 0.1 * (p / (1. - p)).ln()) }).collect();
        let whole = format!("id,x\n{rows}");
        let open = |text: &str| { let mut t = Table::new("lots.csv".into(), None, Data::read(text.as_bytes()).unwrap()); t.picked = 1; t };
        let t = open(&whole);
        assert!(Entropy::cap_with(&t, Some(8.), Some(12.)).is_ok() && Entropy::norm_of(&t).is_ok() && Entropy::mean_of(&t).is_ok() && Entropy::control_of(&t).is_ok());
        for (text, why) in [(format!("{whole}41\n"), "line 42"), (whole.trim_end().to_string(), "no line end")] {
            let mut t = open(&text);
            for said in [Entropy::cap_with(&t, Some(8.), Some(12.)).err(), Entropy::norm_of(&t).err(), Entropy::mean_of(&t).err(), Entropy::control_of(&t).err()] {
                assert!(said.as_ref().is_some_and(|w| w.contains(why)), "{why}: {said:?}");
            }
            let h = Entropy::hist_of(&t).unwrap();
            assert!(!h.gaps.is_empty(), "{why}");
            t.cap = Some(Entropy::cap_with(&t, Some(8.), Some(12.)));
            t.control = Some(Entropy::control_of(&t));
            let r = table_report(&t);
            let v = r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap();
            assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains(why)), "{:?}", v.answer);
            assert!(r.skipped.iter().any(|s| s.0 == "Control chart" && s.1.contains(why)), "{:?}", r.skipped);
        }
    }

    /// A table with a histogram on screen hands in the bins, the summary and the answer for the limits in the shared words.
    #[test]
    fn a_histogram_on_screen_is_in_the_report() {
        let mut t = Table::new("lots.csv".into(), None, Data::read(b"x\n1\n2\n2\n3\n4\n9\nabc\n").unwrap());
        t.picked = 0;
        assert!(table_report(&t).parts.iter().all(|p| !matches!(p, Part::Head(h) if h == "Histogram")), "no histogram on screen, none in the report");
        t.hist = Some(Entropy::hist_of(&t));
        let r = table_report(&t);
        let page = quarter_report::page::page(&r);
        for want in ["Histogram", "Freedman-Diaconis", "left edge", "Standard deviation", "Cells not read"] {
            assert!(page.contains(want), "{want}: {page}");
        }
        assert!(r.verdicts.iter().all(|v| v.what != "Histogram: values outside the limits"), "no limits, no verdict");
        // With limits: 9 is above 5, and so it fails; with the limit far away one cell was not read, so it is not checked.
        for (most, answer) in [(5., "FAIL"), (50., "Not checked")] {
            t.hist = None;
            let mut h = entropy::histogram::histogram(&[1., 2., 2., 3., 4., 9., f64::NAN], 1, None, Some(0.), Some(most)).unwrap();
            h.notes.clear();
            t.hist = Some(Ok(h));
            let r = table_report(&t);
            let v = r.verdicts.iter().find(|v| v.what == "Histogram: values outside the limits").expect("a verdict");
            assert_eq!(v.answer.word(), answer, "{v:?}");
            assert!(quarter_report::page::page(&r).contains(answer));
        }
        assert!(quarter_report::book::book(&table_report(&t)).is_ok());
    }

    /// Gate blocker 4. A file with lines that were not read and a check that failed: the page said only "N rows, K
    /// columns", and passed for a table that the window marked red.
    #[test]
    fn the_report_says_what_was_not_read_and_what_the_checks_found() {
        let s = Data::read(b"time,amps\n1,12\n2,50\n3\n4,20\n").unwrap();
        let mut t = Table::new("bench.csv".into(), None, s);
        let fail = entropy::rules::Finding { column: Some("amps".into()), rule: "amps ≤ 40".into(), holds: false, not_checked: false, detail: "Row 2: 50.".into(), rows: vec![1] };
        let open = entropy::rules::Finding { column: None, rule: "every line of the file was read".into(), holds: false, not_checked: true, detail: "1 line was not read.".into(), rows: vec![] };
        t.checks = Some(Ok(("checks.toml".into(), vec![fail, open])));
        let r = table_report(&t);
        assert!(r.not_read.iter().any(|n| n.contains("not read")), "{:?}", r.not_read);
        assert!(r.verdicts.iter().any(|v| v.answer == Answer::Crossed && v.what == "amps ≤ 40"), "{:?}", r.verdicts);
        assert!(r.verdicts.iter().any(|v| matches!(v.answer, Answer::NotChecked(_))), "{:?}", r.verdicts);
        let page = quarter_report::page::page(&r);
        assert!(page.contains("amps ≤ 40") && page.contains("FAIL"), "{page}");
        // A hash taken when the file was opened is the one that is cited.
        let mut t = Table::new("bench.csv".into(), Some("/no/such/file.csv".into()), Data::read(b"a\n1\n2\n").unwrap());
        t.hash = Some("ab".repeat(32));
        assert_eq!(table_report(&t).sources[0].sha256, "ab".repeat(32));
    }

    /// 3.1 mA is over 2000 uA and 3.1 is under it: `entropy hist iq.csv Iq --usl 2000` says Not checked, and so do the window and
    /// its report. The same for a table that Entropy changed. The same rows in one unit still pass, and fail.
    #[test]
    fn a_histogram_over_two_units_or_of_a_changed_table_is_not_checked() {
        let open = |text: &str, most: &str| {
            let mut t = Table::new("iq.csv".into(), None, Data::read(text.as_bytes()).unwrap());
            t.picked = t.sheet.columns.iter().position(|c| c.name == "Iq").unwrap();
            t.typed.most = most.into();
            t.hist = Some(Entropy::hist_of(&t));
            t
        };
        let answer = |t: &Table| table_report(t).verdicts.into_iter().find(|v| v.what.starts_with("Histogram")).unwrap().answer;
        let mixed = open("board,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n", "2000");
        assert!(matches!(answer(&mixed), Answer::NotChecked(w) if w.contains("Iq_unit")), "{:?}", answer(&mixed));
        assert_eq!(mixed.hist.as_ref().unwrap().as_ref().unwrap().exit(), 5);
        let changed = open(&format!("{} 1 row was left out\nboard,Iq\n1,900\n2,850\n", entropy::tidy::CHANGED), "2000");
        assert!(matches!(answer(&changed), Answer::NotChecked(w) if w.contains("changed by Entropy")), "{:?}", answer(&changed));
        let one = "board,Iq,Iq_unit\n1,900,uA\n2,910,uA\n3,850,uA\n";
        assert_eq!(answer(&open(one, "2000")), Answer::Held);
        assert_eq!(answer(&open(one, "905")), Answer::Crossed);
    }

    /// Columns that are taken together, in a table that Entropy changed and that ends inside its last number. Without a limit nothing
    /// is held back, and the summary said "No cell was left out."
    #[test]
    fn a_histogram_across_columns_says_that_the_file_is_cut_also_in_a_changed_table() {
        let hist = |text: &str, most: &str| {
            let mut t = Table::new("g.csv".into(), None, Data::read(text.as_bytes()).unwrap());
            (t.picked, t.sub) = (1, crate::study::Sub::Row);
            t.typed.most = most.into();
            assert!(Entropy::taken(&t).unwrap().across.is_some(), "the columns are taken together");
            Entropy::hist_of(&t).unwrap()
        };
        let rows = "sample,g1,g2\n1,10,11\n2,12,13\n3,14,1";
        let top = format!("{} 1 row was left out\n", entropy::tidy::CHANGED);
        for text in [rows.to_string(), format!("{top}{rows}")] {
            let h = hist(&text, "");
            assert!(h.dropped == 1 && h.summary_line().contains("no line end") && !h.summary_line().contains("No cell was left out"), "{}", h.summary_line());
        }
        // With a limit the changed table is held back, and the cut is said as well.
        let h = hist(&format!("{top}{rows}"), "20");
        assert!(h.exit() == 5 && h.held.as_ref().is_some_and(|w| w.contains("changed by Entropy")) && h.summary_line().contains("no line end"), "{h:?}");
        // A whole file has all of its cells, changed or not. Only the unchanged one is judged.
        for (text, exit) in [(format!("{rows}5\n"), 0), (format!("{top}{rows}5\n"), 5)] {
            assert!(hist(&text, "").summary_line().ends_with("No cell was left out."), "{text}");
            assert_eq!(hist(&text, "20").exit(), exit, "{text}");
        }
    }

    /// The mean, the normality, the control chart, the capability and the fit all say why a table that Entropy changed is not
    /// judged. The same rows without the line on top are judged.
    #[test]
    fn a_changed_table_is_judged_by_nothing_in_the_window() {
        let dir = std::env::temp_dir().join(format!("entropy-ui-changed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"*.csv\"\n[table.column.y]\nleast = 0\nmost = 100\ntarget = 31\nfit_r2 = 0.9\n").unwrap();
        let rows: String = (1..=30).map(|i| format!("{i},{}\n", 2 * i + i % 2)).collect();
        let open = |top: &str| {
            let mut t = Table::new("y.csv".into(), Some(dir.join("y.csv")), Data::read(format!("{top}x,y\n{rows}").as_bytes()).unwrap());
            (t.picked, t.over) = (1, Some(0));
            let (x, y) = (t.sheet.columns[0].numbers().unwrap().to_vec(), t.sheet.columns[1].numbers().unwrap().to_vec());
            t.fit = Some(Ok(entropy::fit::fit(&MODELS[0], &x, &y, None).unwrap()));
            t
        };
        let all = |t: &Table| [Entropy::mean_of(t).err(), Entropy::norm_of(t).err(), Entropy::control_of(t).err(), Entropy::cap_of(t).err()];
        let whole = open("");
        assert_eq!(all(&whole), [None, None, None, None]);
        assert!(matches!(Entropy::fit_judged(&whole).unwrap()[0].judgement, entropy::mean::Judgement::Pass { .. }));
        let changed = open(&format!("{} 2 rows were left out\n", entropy::tidy::CHANGED));
        for why in all(&changed) {
            assert!(why.as_ref().is_some_and(|w| w.contains("changed by Entropy")), "{why:?}");
        }
        assert!(matches!(&Entropy::fit_judged(&changed).unwrap()[0].judgement, entropy::mean::Judgement::NotChecked(w) if w.contains("changed by Entropy")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A table with a capability on screen hands in the answer in the shared words: PASS or FAIL with the margin, and Not
    /// checked with its reason, never a pass for what was not looked at.
    #[test]
    fn a_capability_on_screen_is_in_the_report_with_its_margin() {
        let text = format!("x\n{}", (0..30).map(|i| format!("{}\n", 9 + i % 3)).collect::<String>());
        let mut t = Table::new("lots.csv".into(), None, Data::read(text.as_bytes()).unwrap());
        t.picked = 0;
        assert!(table_report(&t).verdicts.iter().all(|v| !v.what.starts_with("Capability")), "nothing on screen, nothing in the report");
        t.cap = Some(Entropy::cap_with(&t, Some(4.), Some(16.)));
        let r = table_report(&t);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap();
        assert_eq!(v.answer, Answer::Held);
        assert!((v.margin().unwrap().amount - 0.3916).abs() < 1e-3, "{:?}", v.margin());
        let page = quarter_report::page::page(&r);
        assert!(page.contains("PASS") && page.contains("Capability") && page.contains("above the 1.33"), "{page}");
        t.cap = Some(Entropy::cap_with(&t, Some(7.), Some(13.)));
        let r = table_report(&t);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap();
        assert_eq!(v.answer, Answer::Crossed);
        assert!((v.margin().unwrap().amount + 0.4692).abs() < 1e-3);
        assert!(quarter_report::page::page(&r).contains("FAIL"));
        // No limit: Not checked, with the reason, and no margin.
        t.cap = Some(Entropy::cap_with(&t, None, None));
        let r = table_report(&t);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains("no limit")), "{:?}", v.answer);
        assert!(v.margin().is_none());
        assert!(quarter_report::page::page(&r).contains("Not checked"));
        // Too few values: Not checked. Three of them beyond a limit: FAIL, as the study says of them.
        let mut few = Table::new("few.csv".into(), None, Data::read(b"x\n1\n2\n3\n4\n").unwrap());
        few.picked = 0;
        few.cap = Some(Entropy::cap_with(&few, Some(0.), Some(1.)));
        let r = table_report(&few);
        assert_eq!(r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap().answer, Answer::Crossed);
        let page = quarter_report::page::page(&r);
        assert!(page.contains("FAIL. 3 of 4 values are beyond the limits."));
        // The method under it does not say that 4 values are never judged.
        assert!(page.contains("Nothing is passed with fewer than 30 values") && page.contains("A value beyond a limit is a FAIL in all of these cases.") && !page.contains("Nothing is judged with fewer than 30 values, with rows"), "{page}");
        few.cap = Some(Entropy::cap_with(&few, Some(0.), Some(5.)));
        let r = table_report(&few);
        assert!(matches!(&r.verdicts.iter().find(|v| v.what.starts_with("Capability")).unwrap().answer, Answer::NotChecked(w) if w.contains("4 values")));
        assert!(quarter_report::book::book(&r).is_ok());
    }

    /// A table with normality on screen hands in the answer: PASS and FAIL with the margin to 0.05, Not checked with its reason.
    #[test]
    fn a_normality_on_screen_is_in_the_report_with_its_margin() {
        let text = |v: Vec<u32>| format!("x\n{}", v.iter().map(|i| format!("{i}\n")).collect::<String>());
        let mut t = Table::new("whole.csv".into(), None, Data::read(text((1..=30).collect()).as_bytes()).unwrap());
        t.picked = 0;
        assert!(table_report(&t).verdicts.iter().all(|v| !v.what.starts_with("Normality")), "nothing on screen, nothing in the report");
        t.norm = Some(Entropy::norm_of(&t));
        let r = table_report(&t);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Normality")).unwrap();
        assert_eq!(v.answer, Answer::Held);
        assert!((v.margin().unwrap().amount - 0.3549).abs() < 1e-3, "{:?}", v.margin());
        assert!(quarter_report::page::page(&r).contains("PASS"));
        let mut t = Table::new("hundred.csv".into(), None, Data::read(text((1..=100).collect()).as_bytes()).unwrap());
        t.picked = 0;
        t.norm = Some(Entropy::norm_of(&t));
        let r = table_report(&t);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Normality")).unwrap();
        assert_eq!(v.answer, Answer::Crossed);
        assert!(v.margin().unwrap().amount < 0., "{:?}", v.margin());
        assert!(quarter_report::page::page(&r).contains("FAIL"));
        let mut few = Table::new("few.csv".into(), None, Data::read(b"x\n1\n2\n3\n4\n5\n").unwrap());
        few.picked = 0;
        few.norm = Some(Entropy::norm_of(&few));
        let r = table_report(&few);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Normality")).unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains("5 values")), "{:?}", v.answer);
        assert!(v.margin().is_none());
        assert!(quarter_report::book::book(&r).is_ok());
    }

    /// A table with the mean on screen hands in the answer: the target is the value, the interval its limits, so the margin
    /// is the distance to the nearer end (positive inside, negative outside). Not checked has no margin.
    #[test]
    fn a_mean_on_screen_is_in_the_report_with_its_margin() {
        let text = format!("x\n{}", (1..=30).map(|i| format!("{i}\n")).collect::<String>());
        let mut t = Table::new("whole.csv".into(), None, Data::read(text.as_bytes()).unwrap());
        t.picked = 0;
        assert!(table_report(&t).verdicts.iter().all(|v| !v.what.starts_with("Mean")), "nothing on screen, nothing in the report");
        let nums = t.sheet.columns[0].numbers().unwrap().to_vec();
        let mut got = |g: Option<f64>| {
            t.mean = Some(entropy::mean::mean(&nums, g));
            table_report(&t)
        };
        let r = got(Some(13.));
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Mean")).unwrap();
        assert_eq!(v.answer, Answer::Held);
        assert!((v.margin().unwrap().amount - 0.787_247).abs() < 1e-5, "{:?}", v.margin());
        assert!(quarter_report::page::page(&r).contains("PASS"));
        let r = got(Some(12.));
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Mean")).unwrap();
        assert_eq!(v.answer, Answer::Crossed);
        assert!((v.margin().unwrap().amount + 0.212_753).abs() < 1e-5, "{:?}", v.margin());
        assert!(quarter_report::page::page(&r).contains("FAIL"));
        let r = got(None);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Mean")).unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains("no target")), "{:?}", v.answer);
        assert!(v.margin().is_none());
        assert!(quarter_report::book::book(&r).is_ok());
        let mut few = Table::new("few.csv".into(), None, Data::read(b"x\n1\n2\n3\n").unwrap());
        few.picked = 0;
        few.mean = Some(Entropy::mean_of(&few));
        let r = table_report(&few);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Mean")).unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(_)) && v.margin().is_none());
    }

    /// NIST StRD Norris on screen with its fit: the limits of checks.toml give a verdict each, with the margin to the limit
    /// (R² 0.999993745883712 less 0.9999, and 1 less the residual 0.884796396144373); a stricter R² (0.999995) crosses by 0.00000125412;
    /// no limit, or a point left out, is Not checked and has no margin.
    #[test]
    fn a_fit_on_screen_is_in_the_report_with_its_margin_to_each_limit() {
        let dir = std::env::temp_dir().join(format!("entropy-fitcheck-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../entropy/examples/fitcheck/ozone.csv")).unwrap();
        std::fs::write(dir.join("ozone.csv"), &data).unwrap();
        let open = |checks: &str, left_out: Vec<usize>| {
            std::fs::write(dir.join("checks.toml"), checks).unwrap();
            let mut t = Table::new("ozone.csv".into(), Some(dir.join("ozone.csv")), Data::read(&data).unwrap());
            let (x, y) = (t.sheet.columns[0].numbers().unwrap().to_vec(), t.sheet.columns[1].numbers().unwrap().to_vec());
            let r = entropy::robust::without_outliers(&MODELS[0], &x, &y).unwrap();
            (t.model, t.fit, t.picked, t.over, t.fit_out) = (Some(0), Some(Ok(r.fit)), 1, Some(0), if left_out.is_empty() { r.left_out } else { left_out });
            table_report(&t)
        };
        let both = "[[table]]\nfiles = \"ozone.csv\"\n[table.column.reading]\nfit_r2 = 0.9999\nfit_residual = 1.0\n";
        let r = open(both, vec![]);
        let fits: Vec<_> = r.verdicts.iter().filter(|v| v.what.starts_with("Fit")).collect();
        assert_eq!(fits.len(), 2, "{:?}", r.verdicts);
        assert!(fits.iter().all(|v| v.answer == Answer::Held));
        assert!((fits[0].margin().unwrap().amount - 0.000_093_746).abs() < 1e-8, "{:?}", fits[0].margin());
        assert!((fits[1].margin().unwrap().amount - 0.115_203_604).abs() < 1e-7, "{:?}", fits[1].margin());
        assert!(quarter_report::page::page(&r).contains("PASS") && quarter_report::book::book(&r).is_ok());
        let r = open("[[table]]\nfiles = \"ozone.csv\"\n[table.column.reading]\nfit_r2 = 0.999995\n", vec![]);
        let v = r.verdicts.iter().find(|v| v.what == "Fit: R²").unwrap();
        assert_eq!(v.answer, Answer::Crossed);
        assert!((v.margin().unwrap().amount + 0.000_001_254_116).abs() < 1e-11, "{:?}", v.margin());
        assert!(quarter_report::page::page(&r).contains("FAIL"));
        let r = open("[[table]]\nfiles = \"ozone.csv\"\n[table.column.reading]\nunit = \"ppb\"\n", vec![]);
        let v = r.verdicts.iter().find(|v| v.what.starts_with("Fit")).unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains("no limit")) && v.margin().is_none(), "{:?}", v.answer);
        let r = open(both, vec![3]);
        let v = r.verdicts.iter().find(|v| v.what == "Fit: R²").unwrap();
        assert!(matches!(&v.answer, Answer::NotChecked(w) if w.contains("left out")) && v.margin().is_none(), "{:?}", v.answer);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The window holds no limit in millivolts against a column in volts, passes no fit over rows that are not numbers, and says
    /// when the checks cannot be used.
    #[test]
    fn hunt_the_window_holds_no_limit_over_another_unit_or_unread_rows() {
        let dir = std::env::temp_dir().join(format!("entropy-ui-hunt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"*.csv\"\n[table.column.ripple]\nunit = \"mV\"\nmost = 40\ntarget = 1200\nfit_residual = 5\n[table.column.y]\nfit_r2 = 0.99\n").unwrap();
        let rows: String = (1..=30).map(|i| format!("{i},{}\n", 1.1 + 0.1 * f64::from(i % 3))).collect();
        let mut t = Table::new("r.csv".into(), Some(dir.join("r.csv")), Data::read(format!("t,ripple (V)\n{rows}").as_bytes()).unwrap());
        (t.picked, t.over) = (1, Some(0));
        let why = Entropy::cap_of(&t).unwrap_err();
        assert!(why.contains("in mV") && why.contains("in V"), "{why}");
        assert!(Entropy::mean_of(&t).unwrap_err().contains("in mV"));
        let h = Entropy::hist_of(&t).unwrap();
        assert!(h.most.is_none() && h.notes.iter().any(|n| n.starts_with("Not checked") && n.contains("in mV")), "{:?}", h.notes);
        let fitted = |t: &Table| {
            let (x, y) = (t.sheet.columns[0].numbers().unwrap().to_vec(), t.sheet.columns[1].numbers().unwrap().to_vec());
            Some(Ok(entropy::fit::fit(&MODELS[0], &x, &y, None).unwrap()))
        };
        t.fit = fitted(&t);
        let lines = Entropy::fit_judged(&t).unwrap();
        assert!(matches!(&lines[0].judgement, entropy::mean::Judgement::NotChecked(w) if w.contains("in mV")), "{:?}", lines);
        // Rows 26 to 30 of y read OVLD.
        let mut rows: String = (1..=25).map(|i| format!("{i},{}\n", 2. * f64::from(i) + if i % 2 == 0 { 0.1 } else { -0.1 })).collect();
        (26..=30).for_each(|i| rows += &format!("{i},OVLD\n"));
        let mut t = Table::new("f.csv".into(), Some(dir.join("f.csv")), Data::read(format!("x,y\n{rows}").as_bytes()).unwrap());
        (t.picked, t.over) = (1, Some(0));
        t.fit = fitted(&t);
        let lines = Entropy::fit_judged(&t).unwrap();
        assert!(matches!(&lines[0].judgement, entropy::mean::Judgement::NotChecked(w) if w.contains("26, 27, 28, 29, 30")), "{:?}", lines);
        // Checks without their last line end are not used, and that is said.
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"*.csv\"\n[table.column.x]\nmost = 5").unwrap();
        t.picked = 0;
        assert!(Entropy::cap_of(&t).unwrap_err().contains("line end"));
        assert!(Entropy::mean_of(&t).unwrap_err().contains("line end"));
        assert!(Entropy::hist_of(&t).unwrap().notes.iter().any(|n| n.contains("line end")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
