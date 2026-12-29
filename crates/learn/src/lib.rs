//! Models from tables. Somebody names the column to tell and the columns to tell it from. Several kinds of models are
//! built and held against each other on rows that they never saw, beside the simplest guess there is. All of it runs on
//! this computer, and the same table gives the same models each time.

mod c;
mod kinds;
mod tree;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

pub use kinds::{Kind, Settings};
use kinds::{Aim, Made, train, train_with};

/// A column as it comes. Numbers that are missing are NaN, and words that are missing are the empty word.
#[derive(Debug, Clone, PartialEq)]
pub enum Values {
    Numbers(Vec<f64>),
    Words { rows: Vec<u32>, words: Vec<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub values: Values,
}

impl Column {
    fn len(&self) -> usize {
        match &self.values { Values::Numbers(v) => v.len(), Values::Words { rows, .. } => rows.len() }
    }
}

/// How rows are kept apart for the test.
#[derive(Debug, Clone, PartialEq)]
pub enum Split {
    /// By chance.
    Mixed,
    /// The rows are in the order of time: each test is on rows behind those that it learned from.
    Later,
    /// All rows with the same value of this column stay together, such as those of one flight.
    Together(String),
}

/// One with more rows learns from this many of them, taken by chance.
pub const MOST: usize = 50_000;
/// Words of a column beyond these count as one.
const WORDS: usize = 30;
pub const CLASSES: usize = 20;
const FOLDS: usize = 5;

/// Numbers by chance that are the same each time.
#[derive(Clone)]
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1)
    }
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    /// From 0 to 1.
    pub(crate) fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub(crate) fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// What a column was like where the model learned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Input {
    Number { name: String, middle: f64, least: f64, most: f64, gaps: bool },
    /// The words that stand for themselves. Any other counts as "another one".
    Words { name: String, words: Vec<String> },
}

impl Input {
    pub fn name(&self) -> &str {
        match self { Input::Number { name, .. } | Input::Words { name, .. } => name }
    }
    /// How many numbers it becomes.
    fn wide(&self) -> usize {
        match self { Input::Number { gaps, .. } => 1 + usize::from(*gaps), Input::Words { words, .. } => words.len() }
    }
}

/// Rows as numbers, one after the other.
pub(crate) struct Grid {
    pub wide: usize,
    pub cells: Vec<f64>,
}

impl Grid {
    pub(crate) fn row(&self, i: usize) -> &[f64] {
        &self.cells[i * self.wide..(i + 1) * self.wide]
    }
    pub(crate) fn rows(&self) -> usize {
        self.cells.len().checked_div(self.wide).unwrap_or(0)
    }
}

fn learn_inputs(columns: &[&Column], rows: &[usize]) -> Vec<Input> {
    columns.iter().map(|c| match &c.values {
        Values::Numbers(v) => {
            let mut there: Vec<f64> = rows.iter().map(|r| v[*r]).filter(|x| x.is_finite()).collect();
            there.sort_by(f64::total_cmp);
            Input::Number { name: c.name.clone(), middle: there.get(there.len() / 2).copied().unwrap_or(0.), least: there.first().copied().unwrap_or(0.), most: there.last().copied().unwrap_or(0.), gaps: there.len() < rows.len() && !there.is_empty() }
        }
        Values::Words { rows: at, words } => {
            let mut n: HashMap<u32, usize> = HashMap::new();
            rows.iter().for_each(|r| *n.entry(at[*r]).or_default() += 1);
            let mut n: Vec<(usize, &String)> = n.into_iter().map(|(w, n)| (n, &words[w as usize])).collect();
            n.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
            Input::Words { name: c.name.clone(), words: n.into_iter().take(WORDS).map(|x| x.1.clone()).collect() }
        }
    }).collect()
}

fn grid(inputs: &[Input], columns: &[&Column], rows: &[usize]) -> Grid {
    let wide = inputs.iter().map(Input::wide).sum();
    let mut cells = vec![0.; wide * rows.len()];
    let mut at = 0;
    for (i, c) in inputs.iter().zip(columns) {
        match (i, &c.values) {
            (Input::Number { middle, gaps, .. }, Values::Numbers(v)) => for (n, r) in rows.iter().enumerate() {
                let x = v[*r];
                cells[n * wide + at] = if x.is_finite() { x.clamp(-1e100, 1e100) } else { *middle };
                if *gaps && !x.is_finite() { cells[n * wide + at + 1] = 1. }
            },
            (Input::Words { words, .. }, Values::Words { rows: w, words: theirs }) => {
                let place: Vec<Option<usize>> = theirs.iter().map(|t| words.iter().position(|x| x == t)).collect();
                for (n, r) in rows.iter().enumerate() {
                    if let Some(k) = place[w[*r] as usize] { cells[n * wide + at + k] = 1. }
                }
            }
            // The kinds were made the same before.
            _ => {}
        }
        at += i.wide();
    }
    Grid { wide, cells }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Score {
    /// For numbers: how far off on the average, and the root of the mean square. For classes: the part that is wrong,
    /// and the same with each class counting alike.
    pub off: f64,
    pub hard: f64,
    /// For numbers: the part of the ups and downs that it explains (R²). For classes: the part that is right.
    pub good: f64,
}

#[derive(Debug, Clone)]
pub struct Trial {
    pub kind: Kind,
    pub score: Score,
    /// How the tests differ among each other: the spread of `off`.
    pub spread: f64,
    /// For each row of the table what was told of it by a model that never saw it: a number, or the place of a class.
    /// NaN for rows that were in no test.
    pub told: Vec<f64>,
    pub seconds: f64,
}

#[derive(Debug, Clone)]
pub struct Contest {
    pub target: String,
    pub inputs: Vec<String>,
    /// Empty for numbers.
    pub classes: Vec<String>,
    /// The simplest guess first, then the others, the best of them first.
    pub trials: Vec<Trial>,
    /// What is true, as `told` has it.
    pub truth: Vec<f64>,
    /// How many rows took part.
    pub rows: usize,
    /// What a person should know before they believe it.
    pub doubts: Vec<String>,
    /// How much worse the best one gets without each column, the most first. In the unit of `off`.
    pub weights: Vec<(String, f64)>,
}

/// A model that is ready to be used. Kept as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub quarter: u32,
    pub kind: Kind,
    pub target: String,
    pub classes: Vec<String>,
    pub inputs: Vec<Input>,
    pub rows: usize,
    /// Its score on rows that it never saw.
    pub score: Score,
    pub(crate) made: Made,
}

struct Task<'a> {
    columns: Vec<&'a Column>,
    aim: Aim,
    truth: Vec<f64>,
    classes: Vec<String>,
    /// Rows of the table that can be learned from.
    rows: Vec<usize>,
    /// Rows without a value to learn: blank, NA and the like. They are left out.
    unlabelled: usize,
}

/// Whether a word of the column to predict says that there is no value: the words that Entropy takes for a blank cell in a column
/// of numbers, but None, which is what a table of faults says of a good part. NA can be a place or a missing one, and is left out:
/// that is said with its name.
fn nothing(s: &str) -> bool {
    let s = s.trim();
    s.is_empty() || matches!(s, "-" | "--" | "NA" | "N/A" | "n/a" | "null" | "NULL" | "#N/A") || s.eq_ignore_ascii_case("nan")
}

/// Makes a task out of a table, or says in words why that cannot be.
fn task<'a>(all: &'a [Column], target: &str, from: &[String]) -> Result<Task<'a>, String> {
    let find = |n: &str| all.iter().find(|c| c.name == n).ok_or_else(|| format!("there is no column {n}"));
    let y = find(target)?;
    if from.iter().any(|f| f == target) { return Err(format!("{target} cannot be predicted from itself")) }
    let columns = from.iter().map(|n| find(n)).collect::<Result<Vec<_>, _>>()?;
    if columns.is_empty() { return Err("no column is selected as input".into()) }
    let n = y.len();
    let (aim, truth, classes) = match &y.values {
        Values::Numbers(v) => (Aim::Number, v.clone(), vec![]),
        Values::Words { rows, words } => {
            let mut count = vec![0usize; words.len()];
            rows.iter().for_each(|r| count[*r as usize] += 1);
            let mut used: Vec<usize> = (0..words.len()).filter(|w| count[*w] > 0 && !nothing(&words[*w])).collect();
            used.sort_by(|a, b| count[*b].cmp(&count[*a]).then(words[*a].cmp(&words[*b])));
            if used.len() > CLASSES { return Err(format!("{target} has {} different values. Up to {CLASSES} are supported", used.len())) }
            if used.len() < 2 {
                let left = (0..words.len()).any(|w| count[w] > 0 && !words[w].trim().is_empty() && nothing(&words[w]));
                return Err(format!("{target} is always the same, so there is nothing to learn{}", if left { ". Rows that say NA, null or - were left out: if that is a class, give it another word" } else { "" }));
            }
            let mut place = vec![f64::NAN; words.len()];
            used.iter().enumerate().for_each(|(i, w)| place[*w] = i as f64);
            (Aim::Class(used.len()), rows.iter().map(|r| place[*r as usize]).collect(), used.iter().map(|w| words[*w].clone()).collect())
        }
    };
    let mut rows: Vec<usize> = (0..n).filter(|r| truth[*r].is_finite()).collect();
    let unlabelled = n - rows.len();
    if rows.len() > MOST {
        Dice::new(1).shuffle(&mut rows);
        rows.truncate(MOST);
        rows.sort_unstable();
    }
    if rows.len() < 20 { return Err(format!("{} rows have a value for {target}. At least 20 are needed", rows.len())) }
    if matches!(aim, Aim::Number) && rows.iter().all(|r| truth[*r] == truth[rows[0]]) { return Err(format!("{target} is always the same, so there is nothing to learn")) }
    Ok(Task { columns, aim, truth, classes, rows, unlabelled })
}

/// Which rows are learned from and which are tested, some times over.
fn folds(t: &Task, all: &[Column], split: &Split) -> Result<Vec<(Vec<usize>, Vec<usize>)>, String> {
    let n = t.rows.len();
    let of: Vec<usize> = match split {
        Split::Later => {
            let block = |i: usize| (i * (FOLDS + 1) / n).min(FOLDS);
            return Ok((1..=FOLDS).map(|f| ((0..n).filter(|i| block(*i) < f).map(|i| t.rows[i]).collect(), (0..n).filter(|i| block(*i) == f).map(|i| t.rows[i]).collect())).collect());
        }
        Split::Mixed => {
            let mut v: Vec<usize> = (0..n).map(|i| i % FOLDS).collect();
            Dice::new(2).shuffle(&mut v);
            v
        }
        Split::Together(name) => {
            let c = all.iter().find(|c| c.name == *name).ok_or_else(|| format!("there is no column {name}"))?;
            let key = |r: usize| match &c.values { Values::Numbers(v) => v[r].to_bits(), Values::Words { rows, .. } => u64::from(rows[r]) };
            let mut groups: BTreeMap<u64, usize> = BTreeMap::new();
            t.rows.iter().for_each(|r| *groups.entry(key(*r)).or_default() += 1);
            if groups.len() < 3 { return Err(format!("{name} has {} different values. Grouping needs at least 3", groups.len())) }
            // The largest first, each into the test that has the fewest rows so far.
            let mut order: Vec<(usize, u64)> = groups.into_iter().map(|(k, n)| (n, k)).collect();
            order.sort_by(|a, b| b.cmp(a));
            let mut full = vec![0usize; FOLDS.min(order.len())];
            let mut into = HashMap::new();
            for (n, k) in order {
                let f = (0..full.len()).min_by_key(|f| full[*f]).unwrap_or(0);
                full[f] += n;
                into.insert(k, f);
            }
            t.rows.iter().map(|r| into[&key(*r)]).collect()
        }
    };
    let many = of.iter().max().map_or(0, |m| m + 1);
    Ok((0..many).map(|f| ((0..n).filter(|i| of[*i] != f).map(|i| t.rows[i]).collect(), (0..n).filter(|i| of[*i] == f).map(|i| t.rows[i]).collect())).collect())
}

fn score(aim: Aim, truth: &[f64], told: &[f64]) -> Score {
    let p: Vec<(f64, f64)> = truth.iter().copied().zip(told.iter().copied()).filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
    let n = p.len().max(1) as f64;
    match aim {
        Aim::Number => {
            let mean = p.iter().map(|x| x.0).sum::<f64>() / n;
            let (mut off, mut sq, mut all) = (0., 0., 0.);
            for (a, b) in &p { (off, sq, all) = (off + (a - b).abs(), sq + (a - b).powi(2), all + (a - mean).powi(2)) }
            Score { off: off / n, hard: (sq / n).sqrt(), good: if all > 0. { 1. - sq / all } else { 0. } }
        }
        Aim::Class(k) => {
            let (mut count, mut wrong) = (vec![0f64; k], vec![0f64; k]);
            for (a, b) in &p { count[*a as usize] += 1.; if a != b { wrong[*a as usize] += 1. } }
            let off = wrong.iter().sum::<f64>() / n;
            let there: Vec<f64> = (0..k).filter(|c| count[*c] > 0.).map(|c| wrong[c] / count[c]).collect();
            Score { off, hard: there.iter().sum::<f64>() / there.len().max(1) as f64, good: 1. - off }
        }
    }
}

fn pick(v: &[f64], rows: &[usize]) -> Vec<f64> {
    rows.iter().map(|r| v[*r]).collect()
}

/// Builds all kinds and holds them against each other. `said` hears what goes on. None when it was stopped.
pub fn contest(all: &[Column], target: &str, from: &[String], split: &Split, stop: &AtomicBool, said: &(dyn Fn(String) + Sync)) -> Result<Option<Contest>, String> {
    let t = task(all, target, from)?;
    let folds = folds(&t, all, split)?;
    let kinds = Kind::all(t.aim);
    let total = t.truth.len();
    let jobs: Vec<(usize, usize)> = (0..kinds.len()).flat_map(|k| (0..folds.len()).map(move |f| (k, f))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::new());
    // Half of the computer stays free for the person.
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    std::thread::scope(|s| for _ in 0..hands {
        s.spawn(|| while let Some((k, f)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)).copied() {
            if stop.load(Ordering::Relaxed) { return }
            let began = std::time::Instant::now();
            let (learn, test) = &folds[f];
            let inputs = learn_inputs(&t.columns, learn);
            let m = train(kinds[k], t.aim, &grid(&inputs, &t.columns, learn), &pick(&t.truth, learn), (k * 100 + f) as u64, stop);
            let told = m.tell(&grid(&inputs, &t.columns, test));
            let mut d = done.lock().unwrap_or_else(|e| e.into_inner());
            d.push((k, f, told, began.elapsed().as_secs_f64()));
            said(format!("{} of {} tests", d.len(), jobs.len()));
        });
    });
    if stop.load(Ordering::Relaxed) { return Ok(None) }
    let done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut trials: Vec<Trial> = kinds.iter().enumerate().map(|(k, kind)| {
        let (mut told, mut seconds, mut offs) = (vec![f64::NAN; total], 0., vec![]);
        for (_, f, v, s) in done.iter().filter(|d| d.0 == k) {
            folds[*f].1.iter().zip(v).for_each(|(r, x)| told[*r] = *x);
            offs.push(score(t.aim, &pick(&t.truth, &folds[*f].1), v).off);
            seconds += s;
        }
        let mean = offs.iter().sum::<f64>() / offs.len().max(1) as f64;
        let spread = (offs.iter().map(|o| (o - mean).powi(2)).sum::<f64>() / (offs.len().max(2) - 1) as f64).sqrt();
        Trial { kind: *kind, score: score(t.aim, &t.truth, &told), spread, told, seconds }
    }).collect();
    // By the harder score: big mistakes, and small classes, count there.
    trials[1..].sort_by(|a, b| a.score.hard.total_cmp(&b.score.hard));
    let mut truth = vec![f64::NAN; total];
    t.rows.iter().for_each(|r| truth[*r] = t.truth[*r]);
    said("Importance of each column".into());
    let weights = weights(&t, &folds[folds.len() - 1], trials[1].kind, stop);
    if stop.load(Ordering::Relaxed) { return Ok(None) }
    let mut doubts = doubts(&t, &trials, &weights, split);
    if t.unlabelled > 0 {
        doubts.push(format!("{} of {total} rows have no value for {target} (blank, NA and the like). They were left out: nothing was learned from them, and they count as neither right nor wrong. If NA is a class here, give it another word.", t.unlabelled));
    }
    Ok(Some(Contest { target: target.into(), inputs: from.to_vec(), classes: t.classes, trials, truth, rows: t.rows.len(), doubts, weights }))
}

/// How much worse a model gets when one column is mixed up among the rows of the test.
fn weights(t: &Task, (learn, test): &(Vec<usize>, Vec<usize>), kind: Kind, stop: &AtomicBool) -> Vec<(String, f64)> {
    let inputs = learn_inputs(&t.columns, learn);
    let m = train(kind, t.aim, &grid(&inputs, &t.columns, learn), &pick(&t.truth, learn), 7, stop);
    let test: Vec<usize> = test.iter().copied().take(4000).collect();
    let truth = pick(&t.truth, &test);
    let whole = grid(&inputs, &t.columns, &test);
    let base = score(t.aim, &truth, &m.tell(&whole)).off;
    let mut at = 0;
    let mut out: Vec<(String, f64)> = inputs.iter().map(|i| {
        let wide = i.wide();
        let worse = (0..3).map(|k| {
            let mut order: Vec<usize> = (0..test.len()).collect();
            Dice::new(50 + k).shuffle(&mut order);
            let mut g = Grid { wide: whole.wide, cells: whole.cells.clone() };
            for (r, from) in order.iter().enumerate() {
                for c in at..at + wide { g.cells[r * g.wide + c] = whole.cells[from * whole.wide + c] }
            }
            score(t.aim, &truth, &m.tell(&g)).off - base
        }).sum::<f64>() / 3.;
        at += wide;
        (i.name().to_string(), worse.max(0.))
    }).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

fn doubts(t: &Task, trials: &[Trial], weights: &[(String, f64)], split: &Split) -> Vec<String> {
    let mut out = vec![];
    let (plain, best) = (&trials[0].score, &trials[1].score);
    let n = t.rows.len();
    if best.hard >= plain.hard * 0.97 {
        out.push(match t.aim {
            Aim::Number => "No model is clearly better than always predicting the mean. These columns may not be related to it.".into(),
            Aim::Class(_) => "No model is clearly better than the baseline. These columns may not be related to it.".into(),
        });
    }
    // Too good is the sign of a column that knows the answer.
    let rest: f64 = weights.iter().skip(1).map(|w| w.1).sum();
    if best.good > 0.999 && n >= 30 && let Some((who, _)) = weights.first().filter(|w| w.1 > 8. * rest) {
        out.push(format!("This result is almost too good. Check whether {who} is calculated from the column to predict, or is known only afterwards. If so, the model is of no use for new rows."));
    }
    if n < 200 {
        out.push(format!("There are only {n} rows. The scores can change a lot with different rows."));
    }
    if let Aim::Class(k) = t.aim {
        let mut count = vec![0usize; k];
        t.rows.iter().for_each(|r| count[t.truth[*r] as usize] += 1);
        let few = count.iter().copied().min().unwrap_or(0);
        if few < 20 {
            out.push(format!("Of {} there are only {few} rows, too few to learn this value well.", t.classes[count.iter().position(|c| *c == few).unwrap_or(0)]));
        }
        if count[0] as f64 > n as f64 * 0.8 {
            out.push(format!("{} % of the rows are {}. Check how many of the remaining rows are recognized, not only the total share of correct rows.", (count[0] as f64 / n as f64 * 100.).round(), t.classes[0]));
        }
    }
    // The same row in the part to learn from and in the test is an answer that was given away.
    let g = grid(&learn_inputs(&t.columns, &t.rows), &t.columns, &t.rows);
    let mut seen: HashMap<Vec<u64>, usize> = HashMap::new();
    (0..g.rows()).for_each(|i| *seen.entry(g.row(i).iter().map(|x| x.to_bits()).collect()).or_default() += 1);
    let twice: usize = seen.values().filter(|c| **c > 1).map(|c| c - 1).sum();
    if twice * 10 > n && *split == Split::Mixed {
        out.push(format!("{twice} of {n} rows are duplicates, so the test rows may contain training rows. Keep the rows of one run together."));
    }
    // Neighbours in a recording are almost the same, and a mixed test asks about the neighbour.
    if *split == Split::Mixed && matches!(t.aim, Aim::Number) {
        let y: Vec<f64> = t.rows.iter().map(|r| t.truth[*r]).collect();
        let mean = y.iter().sum::<f64>() / n as f64;
        let all: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
        let near: f64 = y.windows(2).map(|w| (w[0] - mean) * (w[1] - mean)).sum();
        if all > 0. && near / all > 0.9 {
            out.push("Neighboring rows are almost the same, as in a recording. Test on later rows, or keep the rows of one run together. Otherwise the scores are too good.".into());
        }
    }
    out
}

/// Builds one kind from all rows, to be used.
pub fn build(all: &[Column], c: &Contest, kind: Kind, stop: &AtomicBool) -> Result<Option<Model>, String> {
    let t = task(all, &c.target, &c.inputs)?;
    let inputs = learn_inputs(&t.columns, &t.rows);
    let made = train(kind, t.aim, &grid(&inputs, &t.columns, &t.rows), &pick(&t.truth, &t.rows), 11, stop);
    if stop.load(Ordering::Relaxed) { return Ok(None) }
    let score = c.trials.iter().find(|x| x.kind == kind).map(|x| x.score.clone()).ok_or("this kind took no part")?;
    Ok(Some(Model { quarter: 1, kind, target: c.target.clone(), classes: t.classes, inputs, rows: t.rows.len(), score, made }))
}

/// Settings of one kind, held against each other on folds.
#[derive(Debug, Clone)]
pub struct Tuned {
    /// Each setting with its score on every row, told by a model that never saw it, and how `hard` spreads among the folds. In the order given.
    pub tries: Vec<(Settings, Score, f64)>,
    /// The place of the best: the smallest `hard`.
    pub best: usize,
    /// The score of the whole way of choosing: for each fold the settings were chosen on the others alone. The score of the best try is
    /// too good, because it was chosen for being good on these very rows.
    pub honest: Score,
    /// What was chosen for each fold.
    pub chosen: Vec<usize>,
    pub folds: usize,
    pub rows: usize,
    /// Built from all rows with the best settings. Its score is the honest one.
    pub model: Model,
}

/// Tries settings of a kind on folds, and again without each fold in turn, so that the score is one of rows that nothing was chosen on.
pub fn tune(all: &[Column], target: &str, from: &[String], split: &Split, kind: Kind, tries: &[Settings], stop: &AtomicBool) -> Result<Tuned, String> {
    if tries.is_empty() { return Err("no settings to try".into()) }
    if *split == Split::Later { return Err("settings are tried on folds that change places, and rows in the order of time cannot do that. Test with a column that keeps the rows of one run together".into()) }
    let t = task(all, target, from)?;
    let folds = folds(&t, all, split)?;
    let n = folds.len();
    let told = |learn: &[usize], test: &[usize], s: &Settings, seed: u64| {
        let inputs = learn_inputs(&t.columns, learn);
        train_with(kind, t.aim, &grid(&inputs, &t.columns, learn), &pick(&t.truth, learn), seed, stop, s).tell(&grid(&inputs, &t.columns, test))
    };
    // For each setting: every row told by a model that learned from the other folds.
    let mut scores = vec![];
    let total = t.truth.len();
    for s in tries {
        let (mut out, mut hards) = (vec![f64::NAN; total], vec![]);
        for (f, (learn, test)) in folds.iter().enumerate() {
            let v = told(learn, test, s, f as u64);
            hards.push(score(t.aim, &pick(&t.truth, test), &v).hard);
            test.iter().zip(&v).for_each(|(r, x)| out[*r] = *x);
        }
        let mean = hards.iter().sum::<f64>() / n as f64;
        let spread = (hards.iter().map(|h| (h - mean).powi(2)).sum::<f64>() / (n.max(2) - 1) as f64).sqrt();
        scores.push((*s, score(t.aim, &t.truth, &out), spread));
    }
    let least = |v: &[f64]| v.iter().enumerate().fold((0, f64::INFINITY), |b, (i, x)| if *x < b.1 { (i, *x) } else { b }).0;
    let best = least(&scores.iter().map(|s| s.1.hard).collect::<Vec<_>>());
    // The same choice made without fold f, and then asked about fold f.
    let (mut out, mut chosen) = (vec![f64::NAN; total], vec![]);
    for (f, (rest, last)) in folds.iter().enumerate() {
        let taken = if tries.len() == 1 { 0 } else {
            least(&tries.iter().map(|s| {
                let mut inner = vec![f64::NAN; total];
                for (g, (_, test)) in folds.iter().enumerate().filter(|x| x.0 != f) {
                    let held: std::collections::HashSet<usize> = test.iter().copied().collect();
                    let learn: Vec<usize> = rest.iter().copied().filter(|r| !held.contains(r)).collect();
                    let v = told(&learn, test, s, (f * n + g) as u64);
                    test.iter().zip(&v).for_each(|(r, x)| inner[*r] = *x);
                }
                score(t.aim, &t.truth, &inner).hard
            }).collect::<Vec<_>>())
        };
        let v = told(rest, last, &tries[taken], f as u64);
        last.iter().zip(&v).for_each(|(r, x)| out[*r] = *x);
        chosen.push(taken);
    }
    let honest = score(t.aim, &t.truth, &out);
    let inputs = learn_inputs(&t.columns, &t.rows);
    let made = train_with(kind, t.aim, &grid(&inputs, &t.columns, &t.rows), &pick(&t.truth, &t.rows), 11, stop, &tries[best]);
    if stop.load(Ordering::Relaxed) { return Err("stopped".into()) }
    let model = Model { quarter: 1, kind, target: target.into(), classes: t.classes.clone(), inputs, rows: t.rows.len(), score: honest.clone(), made };
    Ok(Tuned { tries: scores, best, honest, chosen, folds: n, rows: t.rows.len(), model })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    /// A number for each row, or the place of a class.
    pub values: Vec<f64>,
    /// What a person should know of these rows.
    pub doubts: Vec<String>,
}

impl Model {
    pub fn read(text: &str) -> Result<Model, String> {
        let m: Model = serde_json::from_str(text).map_err(|e| format!("this is not an Entropy model: {e}"))?;
        if m.quarter != 1 { return Err("it was saved by a newer version of Entropy".into()) }
        m.made.whole(m.inputs.iter().map(Input::wide).sum(), m.classes.len())?;
        Ok(m)
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Tells the column of other rows. The columns are found by their names.
    pub fn tell(&self, all: &[Column]) -> Result<Told, String> {
        let mut doubts = vec![];
        let columns = self.inputs.iter().map(|i| {
            let c = all.iter().find(|c| c.name == i.name()).ok_or_else(|| format!("the table has no column {}", i.name()))?;
            match (i, &c.values) {
                (Input::Number { least, most, name, .. }, Values::Numbers(v)) => {
                    let room = (most - least) * 0.02;
                    let out = v.iter().filter(|x| x.is_finite() && (**x < least - room || **x > most + room)).count();
                    if out > 0 { doubts.push(format!("{name} is outside the range of the training data in {out} of {} rows.", v.len())) }
                    let empty = v.iter().filter(|x| !x.is_finite()).count();
                    if empty > 0 { doubts.push(format!("{name} is empty in {empty} of {} rows. The middle value of the training data is used there.", v.len())) }
                }
                (Input::Words { words, name }, Values::Words { rows, words: theirs }) => {
                    let empty = rows.iter().filter(|r| theirs[**r as usize].trim().is_empty()).count();
                    let new = rows.iter().map(|r| &theirs[*r as usize]).filter(|w| !w.trim().is_empty() && !words.contains(w)).count();
                    if new > 0 && words.len() < WORDS { doubts.push(format!("{name} has values that were not in the training data in {new} of {} rows.", rows.len())) }
                    if empty > 0 { doubts.push(format!("{name} is empty in {empty} of {} rows.", rows.len())) }
                }
                _ => return Err(format!("{} contains {} here, but the model was trained on {}", i.name(), if matches!(c.values, Values::Numbers(_)) { "numbers" } else { "words" }, if matches!(i, Input::Number { .. }) { "numbers" } else { "words" })),
            }
            Ok(c)
        }).collect::<Result<Vec<_>, String>>()?;
        let rows: Vec<usize> = (0..columns.first().map_or(0, |c| c.len())).collect();
        Ok(Told { values: self.made.tell(&grid(&self.inputs, &columns, &rows)), doubts })
    }

    /// The model as C: one header with no memory taken and no library but math.h, for a board or a program.
    pub fn c(&self, name: &str) -> String {
        c::write(self, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(name: &str, v: Vec<f64>) -> Column {
        Column { name: name.into(), values: Values::Numbers(v) }
    }

    fn words(name: &str, v: &[&str]) -> Column {
        let mut w: Vec<String> = vec![];
        let rows = v.iter().map(|x| match w.iter().position(|y| y == x) { Some(i) => i as u32, None => { w.push(x.to_string()); w.len() as u32 - 1 } }).collect();
        Column { name: name.into(), values: Values::Words { rows, words: w } }
    }

    fn noise(d: &mut Dice) -> f64 {
        (0..6).map(|_| d.part() - 0.5).sum::<f64>()
    }

    /// A motor: the current follows the square of the throttle and the load, and says nothing about the day.
    fn motors(n: usize) -> Vec<Column> {
        let mut d = Dice::new(5);
        let t: Vec<f64> = (0..n).map(|_| d.part()).collect();
        let l: Vec<f64> = (0..n).map(|_| d.part() * 3.).collect();
        let kind: Vec<&str> = (0..n).map(|_| if d.part() < 0.5 { "old" } else { "new" }).collect();
        let amps = (0..n).map(|i| 2. + 20. * t[i] * t[i] + 4. * l[i] * t[i] + if kind[i] == "old" { 3. } else { 0. } + 0.2 * noise(&mut d)).collect();
        let hot: Vec<&str> = (0..n).map(|i| if t[i] * l[i] > 1.2 { "hot" } else if t[i] < 0.2 { "cold" } else { "fine" }).collect();
        let day = (0..n).map(|_| d.part() * 7.).collect();
        vec![numbers("throttle", t), numbers("load", l), words("kind", &kind), numbers("day", day), numbers("amps", amps), words("state", &hot)]
    }

    fn from(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn go(all: &[Column], target: &str, f: &[&str], split: Split) -> Contest {
        contest(all, target, &from(f), &split, &AtomicBool::new(false), &|_| {}).unwrap().unwrap()
    }

    #[test]
    fn a_number_is_learned_and_the_best_kind_comes_first() {
        let all = motors(1500);
        let c = go(&all, "amps", &["throttle", "load", "kind", "day"], Split::Mixed);
        let plain = &c.trials[0];
        assert_eq!((plain.kind, plain.score.good.abs() < 0.02), (Kind::Plain, true));
        assert!(c.trials[1].score.good > 0.985 && c.trials[1].score.off < 0.5, "{:?}", c.trials.iter().map(|t| (t.kind, t.score.clone())).collect::<Vec<_>>());
        // Every kind learns something here, also the line.
        assert!(c.trials[1..].iter().all(|t| t.score.good > 0.85), "{:?}", c.trials.iter().map(|t| (t.kind, t.score.good)).collect::<Vec<_>>());
        assert_eq!(c.weights[0].0, "throttle");
        assert!(c.weights.iter().find(|w| w.0 == "day").unwrap().1 < 0.05 * c.weights[0].1, "{:?}", c.weights);
        assert!(c.doubts.is_empty(), "{:?}", c.doubts);
        // The same again gives the same.
        let d = go(&all, "amps", &["throttle", "load", "kind", "day"], Split::Mixed);
        assert_eq!(c.trials[1].told.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), d.trials[1].told.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
    }

    #[test]
    fn classes_are_learned_and_a_model_is_kept_and_used() {
        let all = motors(1500);
        let c = go(&all, "state", &["throttle", "load", "kind"], Split::Mixed);
        assert_eq!(c.classes.len(), 3);
        assert!(c.trials[1].score.good > 0.96 && c.trials[0].score.good < 0.75, "{:?}", c.trials.iter().map(|t| (t.kind, t.score.clone())).collect::<Vec<_>>());
        for t in &c.trials[1..] {
            let m = build(&all, &c, t.kind, &AtomicBool::new(false)).unwrap().unwrap();
            let again = Model::read(&m.text()).unwrap();
            let told = again.tell(&all).unwrap();
            let right = told.values.iter().zip(&c.truth).filter(|x| x.0 == x.1).count();
            assert!(right as f64 > 1500. * 0.8 && told.doubts.is_empty(), "{:?}: {right}", t.kind);
            assert_eq!(told, m.tell(&all).unwrap());
        }
        let m = build(&all, &c, c.trials[1].kind, &AtomicBool::new(false)).unwrap().unwrap();
        assert!(m.tell(&all[1..]).unwrap_err().contains("no column throttle"));
        let odd = vec![numbers("throttle", vec![5., 0.5]), numbers("load", vec![1., f64::NAN]), words("kind", &["brand new", "old"])];
        let d = m.tell(&odd).unwrap();
        assert_eq!((d.values.len(), d.doubts.len()), (2, 3), "{:?}", d.doubts);
        let wrong = vec![words("throttle", &["a"]), numbers("load", vec![1.]), words("kind", &["old"])];
        assert!(m.tell(&wrong).unwrap_err().contains("trained on numbers"));
        assert!(Model::read("{}").is_err() && Model::read(&m.text().replacen("\"quarter\":1", "\"quarter\":2", 1)).unwrap_err().contains("newer"));
    }

    #[test]
    fn what_is_too_good_or_worth_nothing_is_said() {
        let mut all = motors(400);
        let Values::Numbers(amps) = &all[4].values else { panic!() };
        let copy = numbers("milliamps", amps.iter().map(|a| a * 1000.).collect());
        all.push(copy);
        let c = go(&all, "amps", &["milliamps", "day"], Split::Mixed);
        assert!(c.doubts.iter().any(|d| d.contains("too good") && d.contains("milliamps")), "{:?} {:?}", c.doubts, c.trials[1].score);
        let c = go(&all, "amps", &["day"], Split::Mixed);
        assert!(c.doubts.iter().any(|d| d.contains("not be related")), "{:?}", c.doubts);
    }

    #[test]
    fn a_recording_is_tested_on_later_rows_or_by_its_runs() {
        // Each run has its own height that nothing here explains. Mixed up, a neighbour gives it away.
        let mut d = Dice::new(9);
        let (mut run, mut time, mut y) = (vec![], vec![], vec![]);
        for r in 0..12 {
            let height = 10. * d.part();
            for i in 0..100 { run.push(format!("r{r}")); time.push((r * 100 + i) as f64); y.push(height + 0.01 * noise(&mut d)) }
        }
        let run: Vec<&str> = run.iter().map(String::as_str).collect();
        let all = vec![words("run", &run), numbers("time", time), numbers("y", y)];
        let good = |s| go(&all, "y", &["time"], s);
        let mixed = good(Split::Mixed);
        assert!(mixed.trials[1].score.good > 0.9 && mixed.doubts.iter().any(|d| d.contains("recording")), "{:?}", mixed.doubts);
        assert!(good(Split::Together("run".into())).trials[1].score.good < 0.6);
        let later = good(Split::Later);
        assert!(later.trials[1].score.good < 0.6 && later.trials[1].told[..100].iter().all(|x| x.is_nan()) && later.trials[1].told[1100].is_finite());
    }

    #[test]
    fn what_cannot_be_learned_is_refused_in_words() {
        let all = motors(60);
        let e = |t: &str, f: &[&str]| contest(&all, t, &from(f), &Split::Mixed, &AtomicBool::new(false), &|_| {}).unwrap_err();
        assert!(e("amps", &["amps"]).contains("itself") && e("amps", &[]).contains("no column") && e("x", &["amps"]).contains("no column x"));
        let same = vec![numbers("a", vec![1.; 30]), numbers("b", (0..30).map(f64::from).collect())];
        assert!(contest(&same, "a", &from(&["b"]), &Split::Mixed, &AtomicBool::new(false), &|_| {}).unwrap_err().contains("always the same"));
        assert!(contest(&same[..], "b", &from(&["a"]), &Split::Together("a".into()), &AtomicBool::new(false), &|_| {}).unwrap_err().contains("at least 3"));
        assert!(contest(&all, "amps", &from(&["load"]), &Split::Mixed, &AtomicBool::new(true), &|_| {}).unwrap().is_none());
        // Empty cells everywhere, and numbers without end, bring nothing down.
        let mut gaps = motors(80);
        if let Values::Numbers(v) = &mut gaps[0].values { (0..80).step_by(3).for_each(|i| v[i] = f64::NAN); v[1] = f64::INFINITY; v[2] = 1e300 }
        let c = go(&gaps, "amps", &["throttle", "load"], Split::Mixed);
        assert!(c.trials.iter().all(|t| t.told.iter().all(|x| x.is_finite())), "{:?}", c.trials.iter().map(|t| (t.kind, t.score.clone())).collect::<Vec<_>>());
    }

    /// The C does what the model does, with the real compiler.
    #[test]
    fn the_c_tells_the_same() {
        use std::process::Command;
        if !Command::new("cc").arg("--version").output().is_ok_and(|o| o.status.success()) { return println!("SKIPPED: no C compiler here") }
        let all = motors(600);
        let dir = std::env::temp_dir().join(format!("quarter-learn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for target in ["amps", "state"] {
            let c = go(&all, target, &["throttle", "load", "kind"], Split::Mixed);
            for t in &c.trials {
                let m = build(&all, &c, t.kind, &AtomicBool::new(false)).unwrap().unwrap();
                std::fs::write(dir.join("m.h"), m.c("motor 1")).unwrap();
                let (Values::Numbers(a), Values::Numbers(b), Values::Words { rows, words }) = (&all[0].values, &all[1].values, &all[2].values) else { panic!() };
                let rows: String = (0..200).map(|i| format!("{{{:?}f, {:?}f, {}}},", a[i] as f32, b[i] as f32, format!("MOTOR_1_KIND_{}", words[rows[i] as usize].to_uppercase()))).collect();
                std::fs::write(dir.join("m.c"), format!("#include <stdio.h>\n#include \"m.h\"\nstatic const motor_1_input rows[] = {{{rows}}};\nint main(void) {{ for (int i = 0; i < 200; i++) printf(\"%.9g\\n\", (double)motor_1_predict(&rows[i])); return 0; }}\n")).unwrap();
                let o = Command::new("cc").args(["-std=c99", "-Wall", "-Wextra", "-Werror", "-O1", "-o", "m", "m.c", "-lm"]).current_dir(&dir).output().unwrap();
                assert!(o.status.success(), "{:?}: {}", t.kind, String::from_utf8_lossy(&o.stderr).chars().take(1500).collect::<String>());
                let said = String::from_utf8(Command::new(dir.join("m")).output().unwrap().stdout).unwrap();
                let told = m.tell(&all).unwrap().values;
                let off = said.lines().zip(&told).filter(|(s, t)| { let s: f64 = s.parse().unwrap(); if target == "amps" { (s - *t).abs() > 0.02 } else { s != **t } }).count();
                assert!(said.lines().count() == 200 && off <= 1, "{target} {:?}: {off} of 200 differ", t.kind);
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Every tenth of 200 rows has NA for its state and every tenth a blank: 40 rows teach nothing and are not judged. There are
    /// three states, and NA was a fourth.
    #[test]
    fn a_missing_label_is_no_class() {
        let mut all = motors(200);
        let state: Vec<String> = { let Values::Words { rows, words } = &all[5].values else { panic!() }; rows.iter().enumerate().map(|(i, r)| match i % 10 { 0 => "NA".into(), 5 => String::new(), _ => words[*r as usize].clone() }).collect() };
        all[5] = words("state", &state.iter().map(String::as_str).collect::<Vec<_>>());
        let c = go(&all, "state", &["throttle", "load"], Split::Mixed);
        let mut classes = c.classes.clone();
        classes.sort();
        assert_eq!((classes, c.rows), (vec!["cold".to_string(), "fine".into(), "hot".into()], 160));
        assert!(c.trials.iter().all(|t| t.told[0].is_nan() && t.told[5].is_nan() && t.told[1].is_finite()));
        assert!(c.doubts.iter().any(|d| d.starts_with("40 of 200 rows have no value for state")), "{:?}", c.doubts);
    }

    /// None is no fault, and that is an answer: with None and Overheat there are two classes, and all 200 rows are used.
    #[test]
    fn none_is_a_class() {
        let mut all = motors(200);
        let load: Vec<&str> = (0..200).map(|i| if i % 2 == 0 { "None" } else { "Overheat" }).collect();
        all[5] = words("state", &load);
        let c = go(&all, "state", &["throttle", "load"], Split::Mixed);
        let mut classes = c.classes.clone();
        classes.sort();
        assert_eq!((classes, c.rows), (vec!["None".to_string(), "Overheat".into()], 200));
        assert!(!c.doubts.iter().any(|d| d.contains("have no value")), "{:?}", c.doubts);
    }

    /// The middle of the training data stands in for an empty cell, and that is said.
    #[test]
    fn an_empty_input_cell_is_said() {
        let all = motors(200);
        let c = go(&all, "amps", &["throttle", "load", "kind"], Split::Mixed);
        let m = build(&all, &c, c.trials[1].kind, &AtomicBool::new(false)).unwrap().unwrap();
        let d = m.tell(&[numbers("throttle", vec![0.9, 0.5]), numbers("load", vec![f64::NAN, 1.]), words("kind", &["old", ""])]).unwrap();
        assert_eq!(d.doubts, ["load is empty in 1 of 2 rows. The middle value of the training data is used there.", "kind is empty in 1 of 2 rows."]);
    }
}
