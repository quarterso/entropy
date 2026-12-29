//! Models held against each other by their numbers (job 75): for classes the share that is right, precision, recall and F1 of each class
//! and the table of what was taken for what; for numbers the mean error, the root of the mean square, the largest and R squared. Every
//! prediction is of a row that its model never saw, and all of them can be written down and counted again. And the settings of one kind,
//! tried on folds (job 79).

use crate::cli::{column_at, fail, flags, say_doubt, stopped_by_gap};
use crate::learn::{self, Contest, Split};
use crate::sheet::{Sheet, short};
use crate::tidy::Raw;

/// How often each class (row) was taken for each class (column).
fn confusion(c: &Contest, told: &[f64]) -> Vec<Vec<usize>> {
    let k = c.classes.len();
    let mut m = vec![vec![0; k]; k];
    for (t, p) in c.truth.iter().zip(told).filter(|x| x.0.is_finite() && x.1.is_finite()) {
        m[*t as usize][*p as usize] += 1;
    }
    m
}

/// Precision, recall and F1 of the class at `i`. None where nothing is there to divide by.
pub(super) fn of_class(m: &[Vec<usize>], i: usize) -> (Option<f64>, Option<f64>, Option<f64>) {
    let hit = m[i][i] as f64;
    let (said, there) = (m.iter().map(|r| r[i]).sum::<usize>() as f64, m[i].iter().sum::<usize>() as f64);
    let part = |of: f64| (of > 0.).then(|| hit / of);
    // 2 tp / (2 tp + fp + fn), which is there as soon as the class is in the truth or was said.
    (part(said), part(there), (said + there > 0.).then(|| 2. * hit / (said + there)))
}

pub(super) struct Task {
    pub sheet: Sheet,
    pub target: usize,
    pub from: Vec<String>,
}

/// The table with its column to tell and the columns to tell it from. None: not read whole, which was said.
pub(super) fn table(file: &str, target: &str, from: Option<&str>) -> Option<Task> {
    let sheet = crate::rules::read_words_in(std::path::Path::new(file), crate::cli::sheet_asked()).map(crate::cli::chosen).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    crate::cli::say_table(file, &sheet);
    let target = column_at(&sheet, file, target);
    if stopped_by_gap(&sheet, &[]) {
        return None;
    }
    say_doubt(&sheet, &[]);
    let from = match from {
        Some(f) => f.split(',').map(|x| sheet.columns[column_at(&sheet, file, x.trim())].name.clone()).collect(),
        None => learn::useful(&sheet, target).into_iter().map(|i| sheet.columns[i].name.clone()).collect(),
    };
    Some(Task { sheet, target, from })
}

fn show(o: Option<f64>) -> String {
    o.map_or("-".into(), |x| format!("{x:.3}"))
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy models FILE --tell COLUMN [--from A,B] [--test mixed|later|COLUMN] [--to PREDICTIONS.csv]";
    let (set, plain) = flags(args, &["--tell", "--from", "--test", "--to"]);
    let ([file], Some(target)) = (plain.as_slice(), set.get("--tell")) else { fail(U) };
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let Some(t) = table(file, target, set.get("--from").copied()) else { return 5 };
    let split = match set.get("--test").copied() { None | Some("mixed") => Split::Mixed, Some("later") => Split::Later, Some(c) => Split::Together(t.sheet.columns[column_at(&t.sheet, file, c)].name.clone()) };
    let name = t.sheet.columns[t.target].name.clone();
    let c = learn::contest(&learn::columns(&t.sheet), &name, &t.from, &split, &std::sync::atomic::AtomicBool::new(false), &|_| {}).unwrap_or_else(|e| fail(&format!("{e}."))).unwrap_or_else(|| fail("stopped"));
    println!("{name} from {}, {} rows. Each row was told by a model that never saw it.", t.from.join(", "), c.rows);
    if c.classes.is_empty() {
        println!("  {:<21} {:>12} {:>12} {:>12} {:>8}", "model", "mean error", "RMSE", "largest", "R2");
        for x in &c.trials {
            let most = c.truth.iter().zip(&x.told).filter(|p| p.0.is_finite() && p.1.is_finite()).map(|p| (p.0 - p.1).abs()).fold(0., f64::max);
            println!("  {:<21} {:>12} {:>12} {:>12} {:>8.4}", x.kind.name(), short(x.score.off), short(x.score.hard), short(most), x.score.good);
        }
        println!("Mean error: the mean of the distances, without their sign. RMSE: the root of the mean square. The best stands behind the baseline.");
    } else {
        println!("  {:<21} {:>8} {:>10} {:>8} {:>8}", "model", "correct", "precision", "recall", "F1");
        for x in &c.trials {
            let m = confusion(&c, &x.told);
            let each: Vec<_> = (0..c.classes.len()).map(|i| of_class(&m, i)).collect();
            // A class that was never said has no precision. It counts as 0 in the mean, as in scikit-learn, and does not vanish.
            let mean = |f: &dyn Fn(&(Option<f64>, Option<f64>, Option<f64>)) -> Option<f64>| format!("{:.3}", each.iter().map(|e| f(e).unwrap_or(0.)).sum::<f64>() / each.len() as f64);
            println!("  {:<21} {:>8.3} {:>10} {:>8} {:>8}", x.kind.name(), x.score.good, mean(&|e| e.0), mean(&|e| e.1), mean(&|e| e.2));
        }
        println!("Precision, recall and F1 are the plain means over the classes, so a rare class counts as much as a common one.");
        let best = &c.trials[1];
        let m = confusion(&c, &best.told);
        println!("{}, each class:", best.kind.name());
        for (i, class) in c.classes.iter().enumerate() {
            let (p, r, f) = of_class(&m, i);
            let taken: Vec<String> = c.classes.iter().zip(&m[i]).filter(|x| *x.1 > 0).map(|(w, n)| format!("{n} as {w}")).collect();
            println!("  {class}: precision {}, recall {}, F1 {}; {} rows, taken {}", show(p), show(r), show(f), m[i].iter().sum::<usize>(), taken.join(", "));
        }
    }
    c.doubts.iter().for_each(|d| println!("careful: {d}"));
    if let Some(to) = set.get("--to") {
        let word = |v: f64| if c.classes.is_empty() { v.to_string() } else { c.classes[v as usize].clone() };
        let names = ["row".to_string(), name].into_iter().chain(c.trials.iter().map(|x| x.kind.word().to_string())).collect();
        // Where the column has null or a dash, nothing was learned and nothing is predicted. The word says why the cell has no value.
        let wrong = |r: usize| t.sheet.wrong_word(&t.sheet.columns[t.target], r).unwrap_or_default();
        let cell = |r: usize, v: f64| if v.is_finite() { word(v) } else { wrong(r) };
        let rows = (0..c.truth.len()).map(|r| [(r + 1).to_string(), cell(r, c.truth[r])].into_iter().chain(c.trials.iter().map(|x| cell(r, x.told[r]))).collect()).collect();
        let raw = Raw { names, rows, delim: ',', history: vec![], unended: false };
        crate::lists_out::write_new(std::path::Path::new(to), raw.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: what each model told of each row.");
    }
    0
}

/// The settings of a kind tried on folds (job 79).
pub(super) fn tune(args: &[String]) -> i32 {
    const U: &str = "usage: entropy tune FILE --tell COLUMN --kind line|tree|forest|boosted SETTING=V1,V2[,...] [SETTING=...] [--from A,B] [--test mixed|COLUMN] [--save X.model]   (settings: hold for line; deep and least for tree and forest; deep, least and rate for boosted)";
    const MOST: usize = 60;
    let (set, plain) = flags(args, &["--tell", "--kind", "--from", "--test", "--save"]);
    let ([file, grid @ ..], Some(target), Some(kind)) = (plain.as_slice(), set.get("--tell"), set.get("--kind")) else { fail(U) };
    let kind = learn::Kind::of(kind).filter(|k| !learn::Settings::of(*k).is_empty()).unwrap_or_else(|| fail(&format!("--kind {kind} has no settings to try. {U}")));
    let known = learn::Settings::of(kind);
    if grid.is_empty() {
        fail(U);
    }
    let mut tries = vec![learn::Settings::default()];
    let mut seen: Vec<&str> = vec![];
    for g in grid {
        let Some((name, values)) = g.split_once('=') else { fail(U) };
        if !known.contains(&name) || seen.contains(&name) {
            fail(&format!("{name} is no setting of {}, or stands twice. Its settings are {}", kind.name(), known.join(", ")));
        }
        seen.push(name);
        let bad = |v: &str| -> ! { fail(&format!("{name}={v} does not go: deep is from 1 to 30, least from 1 to 100000, rate above 0 to 1, hold from 0 to 1000")) };
        let mut next = vec![];
        for t in &tries {
            for v in values.split(',').map(str::trim) {
                let mut s = *t;
                match name {
                    "deep" => s.deep = Some(v.parse::<usize>().ok().filter(|x| (1..=30).contains(x)).unwrap_or_else(|| bad(v))),
                    "least" => s.least = Some(v.parse::<usize>().ok().filter(|x| (1..=100_000).contains(x)).unwrap_or_else(|| bad(v))),
                    "rate" => s.rate = Some(v.parse::<f64>().ok().filter(|x| *x > 0. && *x <= 1.).unwrap_or_else(|| bad(v))),
                    _ => s.hold = Some(v.parse::<f64>().ok().filter(|x| (0. ..=1000.).contains(x)).unwrap_or_else(|| bad(v))),
                }
                if next.contains(&s) {
                    fail(&format!("{name}={v} stands twice"));
                }
                next.push(s);
            }
        }
        tries = next;
    }
    if tries.len() > MOST {
        fail(&format!("these are {} combinations, and the most is {MOST}", tries.len()));
    }
    crate::tidy_cli::free(set.get("--save").copied(), file);
    let Some(t) = table(file, target, set.get("--from").copied()) else { return 5 };
    let split = match set.get("--test").copied() { None | Some("mixed") => Split::Mixed, Some("later") => Split::Later, Some(c) => Split::Together(t.sheet.columns[column_at(&t.sheet, file, c)].name.clone()) };
    let name = t.sheet.columns[t.target].name.clone();
    let r = learn::tune(&learn::columns(&t.sheet), &name, &t.from, &split, kind, &tries, &std::sync::atomic::AtomicBool::new(false)).unwrap_or_else(|e| fail(&format!("{e}.")));
    let classes = !r.model.classes.is_empty();
    let what = if classes { "wrong, each class alike" } else { "RMSE" };
    println!("{} for {name} from {}: {} rows in {} folds, {} settings.", kind.name(), t.from.join(", "), r.rows, r.folds, tries.len());
    for (i, (s, score, spread)) in r.tries.iter().enumerate() {
        println!("  {:<32} {what} {} (between folds +-{}){}", s.text(), short(score.hard), short(*spread), if i == r.best { "  best" } else { "" });
    }
    println!("Best: {}.", r.tries[r.best].0.text());
    println!("Score of this choice on rows that it was not made on: {what} {}, {}.", short(r.honest.hard), learn::say(&r.honest, classes, &t.sheet.columns[t.target].unit));
    println!("The settings were chosen again without each fold, and that fold was told with them. The score in the table above is too good, because the best was chosen by it.");
    let other: Vec<String> = r.chosen.iter().filter(|c| **c != r.best).map(|c| r.tries[*c].0.text()).collect();
    if !other.is_empty() {
        println!("note: without one of the folds {} of {} choices were others ({}), so the settings are nearly as good as one another.", other.len(), r.folds, other.join("; "));
    }
    if tries.len() > 1 {
        // The end of a list says that the best may lie behind it.
        let best = r.tries[r.best].0;
        let ends = [("deep", best.deep.map(|x| x as f64), tries.iter().filter_map(|t| t.deep.map(|x| x as f64)).collect::<Vec<_>>()), ("least", best.least.map(|x| x as f64), tries.iter().filter_map(|t| t.least.map(|x| x as f64)).collect()), ("rate", best.rate, tries.iter().filter_map(|t| t.rate).collect()), ("hold", best.hold, tries.iter().filter_map(|t| t.hold).collect())];
        for (n, b, all) in ends {
            let (low, high) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
            if let Some(b) = b.filter(|b| low < high && (*b == low || *b == high)) {
                println!("note: the best {n} ({b}) is at the end of what was tried, so a better one may lie beyond.");
            }
        }
    }
    if let Some(to) = set.get("--save") {
        crate::lists_out::write_new(std::path::Path::new(to), r.model.text().as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("The model with the best settings, built from all rows, is in {to}. Use it with entropy tell.");
    }
    0
}
