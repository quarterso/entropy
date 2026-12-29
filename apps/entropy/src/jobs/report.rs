//! A report of a table with its numbers and how they were made (job 135): what each column holds, a fit, the checks of the file, the SHA-256
//! of what was read and the command that makes the report again. As a page or as a workbook of Excel.

use std::path::Path;

use quarter_report::{Cell, Curve, Part, Plot, Report, Source, Table, Worst};

use crate::cli::{column_at, fail, flags};
use crate::quality_cli::label;
use crate::sheet::{Cells, short};
use crate::{fit, rules, stats};

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy report FILE --to NEW.html|NEW.xlsx [--columns A,B] [--fit X,Y [--model Line]] [--title WORDS]";
    let (set, plain) = flags(args, &["--to", "--columns", "--fit", "--model", "--title"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    let kind = Path::new(to).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !matches!(kind.as_str(), "html" | "xlsx") || set.contains_key("--model") && !set.contains_key("--fit") {
        fail(U);
    }
    crate::tidy_cli::free(Some(*to), file);
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let sum = quarter_report::sha256_file(&at).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let s = rules::read_words_in(&at, crate::cli::sheet_asked()).map(crate::cli::chosen).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    crate::cli::say_table(file, &s);
    let columns: Vec<usize> = match set.get("--columns") {
        Some(c) => super::listed(c, U).iter().map(|n| column_at(&s, file, n)).collect(),
        None => (0..s.columns.len()).collect(),
    };
    let mut open: Vec<String> = vec![];
    open.extend(s.gap_words(&[]));
    let names: Vec<&str> = columns.iter().map(|i| s.columns[*i].name.as_str()).collect();
    open.extend(s.doubt_words(&names));
    let (mut numbers, mut words) = (vec![], vec![]);
    for i in &columns {
        let c = &s.columns[*i];
        let q = stats::summary(c);
        if matches!(c.cells, Cells::Words { .. }) {
            words.push(vec![Cell::from(c.name.as_str()), Cell::Shown(q.count as f64, q.count.to_string()), Cell::Shown(q.missing as f64, q.missing.to_string()), Cell::Shown(q.words as f64, q.words.to_string())]);
            continue;
        }
        let cell = |x: f64| if q.count == 0 { Cell::Empty } else { Cell::Shown(x, short(x)) };
        let shown = if c.dates { format!("{}, seconds since the first", c.name) } else { label(c) };
        numbers.push(vec![Cell::from(shown), Cell::Shown(q.count as f64, q.count.to_string()), Cell::Shown(q.missing as f64, q.missing.to_string()), cell(q.mean), if q.count > 1 { cell(q.spread) } else { Cell::Empty }, cell(q.least), cell(q.middle), cell(q.most)]);
        if c.odd > 0 {
            open.push(format!("{} cells of {} are no numbers and are not in its row", c.odd, c.name));
        }
    }
    let head = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    let mut parts = vec![];
    if !numbers.is_empty() {
        parts.push(Part::Table(Table { title: "Columns of numbers".into(), head: head(&["Column", "Values", "Blank", "Mean", "Standard deviation", "Least", "Median", "Most"]), rows: numbers }));
    }
    if !words.is_empty() {
        parts.push(Part::Table(Table { title: "Columns of words".into(), head: head(&["Column", "Values", "Blank", "Different words"]), rows: words }));
    }
    let mut how = vec!["The mean is the sum over the number of values. The standard deviation is that of a sample (divided by n - 1). The median is the middle value, or the mean of the two in the middle.".to_string(), "Blank cells are counted and are in no number. Rows are taken in the order of the file.".to_string()];
    let mut settings = vec![("Rows of the table".to_string(), s.rows.to_string())];
    // The page goes to people who do not see the file: it says that there is more in it.
    settings.extend(s.table_words().map(|w| ("Table of the file".to_string(), format!("Of {}, {w}.", crate::tidy_cli::base(file)))));
    if let Some(xy) = set.get("--fit") {
        let xy = super::listed(xy, U);
        let [x, y] = xy.as_slice() else { fail(U) };
        let (xc, yc) = (&s.columns[column_at(&s, file, x)], &s.columns[column_at(&s, file, y)]);
        let (Some(xv), Some(yv)) = (xc.numbers(), yc.numbers()) else { fail("a fit needs two columns of numbers") };
        let name = set.get("--model").copied().unwrap_or("Line");
        let m = fit::MODELS.iter().find(|m| m.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| fail(&format!("no model {name}. The models are {}", fit::MODELS.iter().map(|m| m.name).collect::<Vec<_>>().join(", "))));
        match fit::fit(m, xv, yv, None) {
            Err(e) => open.push(format!("the fit of {} over {}: {e}", yc.name, xc.name)),
            Ok(f) => {
                let mut points: Vec<(f64, f64)> = xv.iter().copied().zip(yv.iter().copied()).filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut facts: Vec<(String, String)> = m.numbers.iter().zip(f.numbers.iter().zip(&f.within)).map(|(n, (v, w))| (n.to_string(), format!("{} ± {}", short(*v), short(*w)))).collect();
                facts.extend([("R²".to_string(), f.r_squared()), ("Residual deviation".to_string(), short(f.off)), ("Points".to_string(), f.points.to_string())]);
                let (x, y): (Vec<f64>, Vec<f64>) = points.into_iter().unzip();
                let over = x.iter().map(|x| m.value(&f.numbers, *x)).collect();
                parts.push(Part::Curve(Curve { title: format!("{} over {}", yc.name, xc.name), aside: format!("{} = {}", yc.name, m.formula), x, y, facts, note: f.doubts.join(" "), plot: Some(Plot { x_label: xc.name.clone(), x_unit: xc.unit.clone(), y_label: yc.name.clone(), y_unit: yc.unit.clone(), name: "measured".into(), dots: true, over: vec![(m.name.to_string(), over)], zero: false }), ..Curve::default() }));
                how.push(format!("{} was fitted by least squares over every row with both numbers. No point was left out. Behind ± stands half of the 95 % confidence interval.", m.name));
                settings.push(("Fit".into(), format!("{} of {} over {}", m.name, yc.name, xc.name)));
            }
        }
    }
    // The checks that somebody wrote for this file.
    let mut worst = Worst::NoLimits;
    // What of them was not checked, each with its reason, also where another check fails.
    let mut skipped: Vec<(String, String)> = vec![];
    if let Some(found) = rules::held_parts(&at, &s, None) {
        match found {
            Err(e) => open.push(format!("the checks: {e}")),
            Ok(rules::Looked { at: path, findings: all, notes, parts: by_part }) => {
                worst = if all.iter().any(|f| !f.holds && !f.not_checked) { Worst::Crossed } else if all.iter().any(|f| f.not_checked) || by_part.iter().any(|(_, p)| p.open()) { Worst::Open } else { Worst::Held };
                parts.insert(0, Part::Table(Table { title: "Checks".into(), head: head(&["Check", "Result", "Detail"]), rows: all.iter().map(|f| vec![Cell::from(f.rule.as_str()), Cell::from(if f.not_checked { "Not checked" } else if f.holds { "PASS" } else { "FAIL" }), Cell::from(f.detail.as_str())]).collect() }));
                skipped.extend(all.iter().filter(|f| f.not_checked).map(|f| (f.rule.clone(), f.detail.trim_end_matches('.').to_string())));
                by_part.iter().filter(|(_, p)| p.open()).for_each(|(_, p)| skipped.extend(p.unchecked()));
                // The parts by serial stand right under the checks that judge them.
                if let Some((_, p)) = by_part.first() {
                    drop(parts.splice(1..1, p.report()));
                }
                how.push(format!("The checks stand in {}.", path.file_name().unwrap_or_default().to_string_lossy()));
                how.extend(notes);
            }
        }
    }
    if s.changed.is_some() {
        open.push("this table was changed by Entropy, so it is not what was measured".into());
    }
    if !open.is_empty() && worst != Worst::Crossed {
        worst = Worst::Open;
    }
    // The words of the command, so that somebody else can make the same report again.
    let quoted = |a: &str| if a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./,=:".contains(c)) { a.to_string() } else { format!("\"{a}\"") };
    let sheet = if crate::cli::sheet_asked().is_empty() { String::new() } else { format!(" --sheet {}", quoted(crate::cli::sheet_asked())) };
    settings.push(("Command".into(), format!("entropy report {}{sheet}", args.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" "))));
    how.extend(s.notes.iter().cloned());
    let words = match worst { Worst::Crossed => "A check does not hold", Worst::Open => "Not everything was checked", Worst::Held => "Every check holds", _ => "Nothing was asked of these numbers" };
    // One sheet that was named is not the whole file.
    let words = if worst == Worst::Held && !s.others.is_empty() { format!("Every check of {} holds", s.table) } else { words.to_string() };
    let name = crate::tidy_cli::base(file);
    let r = Report {
        title: set.get("--title").map_or_else(|| format!("Report of {name}"), |t| t.to_string()),
        made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
        date: quarter_report::today(),
        summary: format!("{} {} and {} {} of {name}.", s.rows, if s.rows == 1 { "row" } else { "rows" }, columns.len(), if columns.len() == 1 { "column" } else { "columns" }),
        not_read: open.clone(),
        sentences: true,
        skipped: skipped.clone(),
        parts,
        how,
        settings,
        sources: vec![Source { name, sha256: sum.clone() }],
        unproven: if matches!(at.extension().and_then(|e| e.to_str()), Some("parquet" | "sqlite" | "db")) { crate::unproven() } else { vec![] },
        own: Some((worst, words.clone())),
        last_word: "What these numbers mean for the product, a person decides.".into(),
        ..Report::default()
    };
    // The file that was summed is the file that was read.
    if quarter_report::sha256_file(&at).ok().as_deref() != Some(sum.as_str()) {
        fail(&format!("{file} changed while the report was made. Nothing was written"));
    }
    let bytes = if kind == "html" { quarter_report::page::page(&r).into_bytes() } else { quarter_report::book::book(&r).unwrap_or_else(|e| fail(&e)) };
    crate::lists_out::write_new(Path::new(to), &bytes).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {}", r.summary);
    println!("{words}. SHA-256 of {file}: {sum}");
    open.iter().for_each(|o| println!("Not checked: {o}."));
    skipped.iter().for_each(|(what, why)| println!("Not checked: {what}, {why}."));
    match worst { Worst::Crossed => 1, Worst::Open => 5, _ => 0 }
}
