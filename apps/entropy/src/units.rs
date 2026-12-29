//! Measurements of several units, handed over by Voltage: worst unit, spread, capability and yield.
//!
//! Entropy reports the verdict of every row as Voltage gave it, with its doubt, and never decides PASS or FAIL again from a
//! value and its limits. Value and limits are used only for the spread, the margin and the order. What Voltage did not
//! check stays not checked, and Entropy adds its own reasons beside it: a file that is old, a unit handed over twice, one
//! capture under two units, a signal held against other limits than in the other units.

use std::path::{Path, PathBuf};

use quarter_link::handover::{self, Row, State, Verdict, FLAGS};

/// Values needed before capability is given (NIST/SEMATECH e-Handbook, 6.1.6).
pub const ENOUGH: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Voltage held every limit of the unit, and Entropy found nothing against the file.
    Passed,
    /// Voltage found a limit crossed, in a file that is fresh.
    Crossed,
    Open,
}

/// One row of one unit, and Entropy's own reason why it does not count, beside Voltage's.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub row: Row,
    pub open: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// The serial, or else the unit's name.
    pub label: String,
    pub files: Vec<String>,
    pub serial: Option<String>,
    pub revision: Option<String>,
    pub condition: Option<String>,
    pub by: String,
    /// Its rows may count: the file is fresh and the unit was handed over once.
    pub trusted: bool,
    /// Why the unit as a whole is not checked.
    pub why: Vec<String>,
    pub lines: Vec<Line>,
    pub status: Status,
    /// Every file it is made of, the handover file first: as shown, and its SHA-256.
    pub sources: Vec<(String, String)>,
}

/// The unit nearest to a limit.
#[derive(Debug, Clone, PartialEq)]
pub struct Worst {
    pub unit: String,
    pub value: f64,
    /// To the nearest limit, in the unit of the signal. Below 0 beyond it.
    pub margin: f64,
    /// Of the tolerance, or of the one limit when there is only one.
    pub percent: Option<f64>,
}

/// One signal and quantity over the units of a pool.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub signal: String,
    pub quantity: String,
    pub unit: String,
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// The values that count, by unit.
    pub values: Vec<(String, f64)>,
    pub mean: Option<f64>,
    /// Sample standard deviation, n - 1.
    pub s: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub worst: Option<Worst>,
    pub held: usize,
    pub crossed: usize,
    pub open: usize,
    /// "Pp", "Ppk", or the one-sided index, or why there is none.
    pub capability: Result<Vec<(&'static str, f64)>, String>,
    /// Why the whole signal is not checked.
    pub why: Option<String>,
    /// The requirement its limit checks, when the units name the same one: "PWR-001".
    pub requirement: Option<String>,
}

/// Units of one product and revision under one condition. Others are never pooled with them.
#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    /// The board design. A serial is unique only inside one product, so two products are never pooled.
    pub product: Option<String>,
    pub revision: Option<String>,
    pub condition: Option<String>,
    pub units: Vec<Unit>,
    pub groups: Vec<Group>,
    pub notes: Vec<String>,
}

impl Pool {
    pub fn count(&self, s: Status) -> usize {
        self.units.iter().filter(|u| u.status == s).count()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Units {
    pub pools: Vec<Pool>,
    /// Files that are no handover for Entropy, with the reason.
    pub refused: Vec<(String, String)>,
}

impl Units {
    pub fn count(&self, s: Status) -> usize {
        self.pools.iter().map(|p| p.count(s)).sum()
    }

    /// 3 a unit crossed a limit, 5 something was not checked, 0 every unit passed: as every Quarter command. A crossed limit
    /// counts only in a file that is fresh: an old file gives no FAIL and no PASS.
    pub fn exit(&self) -> i32 {
        if self.count(Status::Crossed) > 0 {
            3
        } else if !self.refused.is_empty() || self.count(Status::Open) > 0 || self.pools.iter().any(|p| p.groups.iter().any(|g| g.why.is_some())) {
            5
        } else {
            0
        }
    }
}

/// The yield, both ways, and one line that says which is which: "Yield 60.0 % (3 of 5 passed); 75.0 % of the 4
/// checked". A board that was not checked is not a pass in the first, and is left out of the second.
pub fn yield_words(passed: usize, crossed: usize, open: usize) -> (String, String) {
    let all = passed + crossed + open;
    let checked = passed + crossed;
    let pc = |n: usize, of: usize| if of == 0 { "0 %".to_string() } else { quarter_report::text(100. * n as f64 / of as f64, "%") };
    let first = format!("Yield {} ({passed} of {all} passed)", pc(passed, all));
    let second = match (open, checked) {
        (0, _) => "; every board was checked".to_string(),
        (_, 0) => "; none was checked".to_string(),
        _ => format!("; {} of the {checked} checked", pc(passed, checked)),
    };
    let how = "The first yield counts every board, and one that was not checked as not passed. The second counts only the boards that were checked: those that passed or crossed a limit.";
    (format!("{first}{second}"), how.to_string())
}

/// The same beside files that were not read. Nobody knows what those boards would have said, so with one of them it is never "every
/// board was checked". They are called files, because the name of a board stands in the file that was not read.
pub fn yield_read(passed: usize, crossed: usize, open: usize, not_read: usize) -> (String, String) {
    let (said, how) = yield_words(passed, crossed, open);
    let files = match not_read {
        0 => return (said, how),
        1 => "1 file was not read".to_string(),
        n => format!("{n} files were not read"),
    };
    if passed + crossed + open == 0 {
        return (format!("No board was read; {files}"), "A file that was not read is in no yield.".into());
    }
    let said = said.strip_suffix("; every board was checked").map(|y| format!("{y} of the boards that were read")).unwrap_or(said);
    (format!("{said}; {files}"), format!("{how} A file that was not read counts in neither."))
}

/// The name of a measurement as Voltage shows it: "CH1 Peak to peak".
pub fn signal_name(g: &Group) -> String {
    match &g.requirement {
        Some(r) => format!("{} {} ({r})", g.signal, handover::quantity_name(&g.quantity)),
        None => format!("{} {}", g.signal, handover::quantity_name(&g.quantity)),
    }
}

/// A value as Voltage shows it beside its limits: "44.4 µs".
pub fn value_text(v: f64, g: &Group) -> String {
    quarter_report::beside(v, &g.low.into_iter().chain(g.high).collect::<Vec<_>>(), &g.unit)
}

/// The worst board and its value, or "all equal" when every board gave the same value: then none is worst.
pub fn worst_words(g: &Group) -> String {
    if g.values.len() > 1 && g.min.is_some() && g.min == g.max {
        return format!("all equal, {}", value_text(g.min.unwrap_or_default(), g));
    }
    g.worst.as_ref().map_or_else(|| "none".to_string(), |w| format!("{}  {}", w.unit, value_text(w.value, g)))
}

/// The highest, lowest, peak to peak, rise and fall, and the worst pulse of a capture: extremes of one capture, not samples of
/// a process.
const EXTREMES: [&str; 9] = ["highest", "lowest", "peak_to_peak", "rise", "fall", "positive_width", "negative_width", "overshoot", "undershoot"];

/// One file that was read.
struct Entry {
    file: String,
    sum: String,
    read: handover::Read,
}

fn key(r: &Row) -> (String, String) {
    (r.signal.clone(), r.quantity.clone())
}

fn named(k: &(String, String)) -> String {
    format!("{} {}", k.0, k.1)
}

fn range(low: Option<f64>, high: Option<f64>, unit: &str) -> String {
    match quarter_report::limits::range(low, high, unit) {
        r if r.is_empty() => "no limit".into(),
        r => r,
    }
}

/// Where a source of a handover file lies, as it is shown.
fn beside(file: &str, path: &str) -> String {
    Path::new(file).parent().map_or_else(|| path.to_string(), |d| d.join(path).display().to_string())
}

/// Reads the handover files and pools them: units of one revision under one condition together, and no others.
pub fn pool(files: &[PathBuf]) -> Units {
    let mut u = Units::default();
    let (mut seen, mut entries) = (vec![], vec![]);
    for f in files {
        let shown = f.display().to_string();
        // The same file named twice is one file.
        let same = std::fs::canonicalize(f).unwrap_or_else(|_| f.clone());
        if seen.contains(&same) {
            continue;
        }
        seen.push(same);
        match handover::read(f) {
            Err(e) => u.refused.push((shown, e)),
            Ok(r) if !r.handover.for_app.eq_ignore_ascii_case("Entropy") => u.refused.push((shown, format!("It was made for {}, not for Entropy.", r.handover.for_app))),
            Ok(r) if r.handover.what != "measured" => u.refused.push((shown, format!("It holds \"{}\". Entropy reads measurements of units here.", r.handover.what))),
            Ok(r) => entries.push(Entry { sum: handover::file_sums(f).map(|s| s.0).unwrap_or_default(), file: shown, read: r }),
        }
    }
    // Pools by product, revision and condition, in the order they came.
    let mut pools: Vec<((Option<String>, Option<String>, Option<String>), Vec<Entry>)> = vec![];
    for e in entries {
        let at = (e.read.handover.product.clone(), e.read.handover.revision.clone(), e.read.handover.condition.clone());
        match pools.iter_mut().find(|p| p.0 == at) {
            Some(p) => p.1.push(e),
            None => pools.push((at, vec![e])),
        }
    }
    let mut made: Vec<(Pool, Vec<Vec<Entry>>)> = vec![];
    for ((product, revision, condition), es) in pools {
        // A unit is its serial, or else its name: a retest of the same board is the same unit.
        let mut ids: Vec<(String, Vec<Entry>)> = vec![];
        for e in es {
            let h = &e.read.handover;
            let id = h.serial.clone().or_else(|| h.unit_name.clone()).unwrap_or_else(|| Path::new(&e.file).file_stem().map_or(e.file.clone(), |s| s.to_string_lossy().into_owned()));
            match ids.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1.push(e),
                None => ids.push((id, vec![e])),
            }
        }
        let mut pool = Pool { product, revision, condition, units: vec![], groups: vec![], notes: vec![] };
        let mut kept = vec![];
        for (label, es) in ids {
            pool.units.push(unit(label, &es, &mut pool.notes));
            kept.push(es);
        }
        made.push((pool, kept));
    }
    same_captures(&mut made);
    u.pools = made.into_iter().map(|(mut p, _)| {
        judge(&mut p);
        p
    }).collect();
    u
}

fn unit(label: String, es: &[Entry], notes: &mut Vec<String>) -> Unit {
    let h = &es[0].read.handover;
    let mut x = Unit { label, files: es.iter().map(|e| e.file.clone()).collect(), serial: h.serial.clone(), revision: h.revision.clone(), condition: h.condition.clone(), by: h.by.clone(), trusted: true, why: vec![], lines: vec![], status: Status::Open, sources: vec![] };
    for e in es {
        x.sources.push((e.file.clone(), e.sum.clone()));
        x.sources.extend(e.read.handover.sources.iter().map(|s| (beside(&e.file, &s.path), s.sha256.clone())));
        x.lines.extend(e.read.handover.rows.iter().map(|r| Line { row: r.clone(), open: None }));
        if !e.read.not_read.is_empty() {
            notes.push(format!("{} has lines that this Entropy does not read: {}. They were left out.", e.file, e.read.not_read.join(", ")));
            // What they say may be a limit or a doubt. A limit that was crossed stays crossed.
            x.why.push(format!("It has lines that this Entropy does not read: {}. Update Entropy to have them read.", e.read.not_read.join(", ")));
        }
        // A capture that could not be read is a measurement that nobody held. A picture is none, and the power budget is not handed over.
        for s in e.read.handover.skipped.iter().filter(|s| [".csv", ".tsv"].iter().any(|x| s.path.to_lowercase().ends_with(x)) && !s.why.contains("power budget")) {
            x.why.push(format!("{} was not measured: {}.", s.path, s.why.trim_end_matches('.')));
        }
        // Voltage held them all the same, so this changes no status.
        notes.extend(e.read.handover.warnings().map(|(path, w)| format!("{}, {path}: {w}", x.label)));
        if !e.read.endings.is_empty() {
            notes.push(format!("{}: {} differ from when they were measured only in their line endings.", e.file, e.read.endings.join(", ")));
        }
    }
    if es.len() > 1 {
        x.trusted = false;
        x.why.push(format!("It was handed over {} times: {}. A retest is the same unit, not another one. Keep the file of the test that counts.", es.len(), x.files.join(", ")));
    } else if es[0].read.state != State::Fresh {
        x.trusted = false;
        x.why.extend(es[0].read.reasons());
    }
    // A flag that this Entropy does not know may change how the row is read.
    for l in &mut x.lines {
        if let Some(f) = l.row.flags.iter().find(|f| !FLAGS.contains(&f.as_str())) {
            l.open = Some(format!("The flag \"{f}\" is not known to this Entropy, so the row is not checked."));
        }
    }
    // Two rows of one signal in one unit: nobody can tell which one is the signal.
    let keys: Vec<(String, String)> = x.lines.iter().map(|l| key(&l.row)).collect();
    let froms: Vec<Vec<String>> = keys.iter().map(|k| x.lines.iter().zip(&keys).filter(|(_, o)| *o == k).map(|(l, _)| l.row.from.clone()).collect()).collect();
    for (i, l) in x.lines.iter_mut().enumerate() {
        if froms[i].len() > 1 && l.open.is_none() {
            l.open = Some(format!("{} stands twice in this unit ({}). Name them apart in limits.txt, with the file before the limit, such as rail*.csv: {}.", named(&keys[i]), froms[i].join(", "), l.row.signal));
        }
    }
    x
}

/// One capture under two units: the classic mistake of a copied file. Its rows count in neither unit.
fn same_captures(made: &mut [(Pool, Vec<Vec<Entry>>)]) {
    // The sum of every capture, with its pool, unit and path.
    let mut all: Vec<(String, usize, usize, String)> = vec![];
    for (p, (_, es)) in made.iter().enumerate() {
        for (u, list) in es.iter().enumerate() {
            for e in list {
                let h = &e.read.handover;
                for c in &h.captures {
                    if let Some(s) = h.sources.iter().find(|s| s.path == c.path) {
                        all.push((s.sha256.clone(), p, u, c.path.clone()));
                    }
                }
            }
        }
    }
    for (sum, p, u, path) in &all {
        let others: Vec<String> = all.iter().filter(|o| o.0 == *sum && (o.1, o.2) != (*p, *u)).map(|o| format!("{}'s {}", made[o.1].0.units[o.2].label, o.3)).collect();
        if others.is_empty() {
            continue;
        }
        let why = format!("{path} is the same capture as {}, byte for byte (SHA-256 {}). One capture cannot be two units.", others.join(" and "), &sum[..12]);
        for l in made[*p].0.units[*u].lines.iter_mut().filter(|l| l.row.from == *path) {
            l.open.get_or_insert_with(|| why.clone());
        }
    }
}

/// Status of every unit, and the groups of the pool.
fn judge(p: &mut Pool) {
    let mut keys: Vec<(String, String)> = p.units.iter().filter(|u| u.trusted).flat_map(|u| u.lines.iter().map(|l| key(&l.row))).collect();
    keys.sort();
    keys.dedup();
    // A unit without a signal that the others have is not checked.
    for u in p.units.iter_mut().filter(|u| u.trusted) {
        for k in &keys {
            if !u.lines.iter().any(|l| key(&l.row) == *k) {
                u.why.push(format!("It has no row for {} that the other units have.", named(k)));
            }
        }
        if u.lines.is_empty() {
            u.why.push("It has no rows: no limit was held.".into());
        }
    }
    for k in &keys {
        // The same limits in every unit, compared as held, not by the sum of limits.txt.
        let mut limits: Vec<(String, Option<f64>, Option<f64>, String)> = vec![];
        for u in p.units.iter().filter(|u| u.trusted) {
            for l in u.lines.iter().filter(|l| key(&l.row) == *k) {
                limits.push((u.label.clone(), l.row.low, l.row.high, l.row.unit.clone()));
            }
        }
        let differ = limits.iter().any(|x| (x.1, x.2, &x.3) != (limits[0].1, limits[0].2, &limits[0].3));
        let why = differ.then(|| format!("Units held against different limits: {}.", limits.iter().map(|x| format!("{} {}", x.0, range(x.1, x.2, &x.3))).collect::<Vec<_>>().join(", ")));
        if let Some(w) = &why {
            for u in &mut p.units {
                for l in u.lines.iter_mut().filter(|l| key(&l.row) == *k) {
                    l.open.get_or_insert_with(|| w.clone());
                }
            }
        }
        let first = limits.first().cloned().unwrap_or_default();
        let g = group(p, k, first.1, first.2, first.3, why);
        p.groups.push(g);
    }
    for u in &mut p.units {
        let counts = |l: &Line| l.open.is_none();
        u.status = if !u.trusted {
            Status::Open
        } else if u.lines.iter().any(|l| counts(l) && l.row.verdict == Verdict::Crossed) {
            Status::Crossed
        } else if !u.why.is_empty() || u.lines.is_empty() || u.lines.iter().any(|l| !counts(l) || l.row.verdict != Verdict::Held) {
            Status::Open
        } else {
            Status::Passed
        };
    }
    let mut by: Vec<&str> = p.units.iter().map(|u| u.by.as_str()).collect();
    by.sort();
    by.dedup();
    if by.len() > 1 {
        p.notes.push(format!("The units were measured by different versions: {}. A change in between can change a number.", by.join(", ")));
    }
}

fn group(p: &Pool, k: &(String, String), low: Option<f64>, high: Option<f64>, unit: String, why: Option<String>) -> Group {
    let (mut values, mut held, mut crossed, mut open) = (vec![], 0, 0, 0);
    for u in &p.units {
        let lines: Vec<&Line> = u.lines.iter().filter(|l| key(&l.row) == *k).collect();
        if u.trusted {
            for l in &lines {
                if let (None, Some(v), false) = (&l.open, l.row.value, l.row.flags.iter().any(|f| f == "seen-part")) {
                    values.push((u.label.clone(), v));
                }
            }
        }
        let fine = |l: &&Line| l.open.is_none();
        match lines.as_slice() {
            _ if !u.trusted => open += 1,
            [l] if fine(l) && l.row.verdict == Verdict::Held => held += 1,
            ls if ls.iter().any(|l| fine(l) && l.row.verdict == Verdict::Crossed) => crossed += 1,
            _ => open += 1,
        }
    }
    let n = values.len();
    let mean = (n > 0).then(|| values.iter().map(|v| v.1).sum::<f64>() / n as f64);
    let s = mean.filter(|_| n > 1).map(|m| (values.iter().map(|v| (v.1 - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt());
    let min = values.iter().map(|v| v.1).reduce(f64::min);
    let max = values.iter().map(|v| v.1).reduce(f64::max);
    let worst = values.iter().filter_map(|(u, v)| {
        let margins = low.map(|l| v - l).into_iter().chain(high.map(|h| h - v));
        let margin = margins.reduce(f64::min)?;
        let percent = match (low, high) {
            (Some(l), Some(h)) if h > l => Some(100. * margin / (h - l)),
            (Some(x), None) | (None, Some(x)) if x != 0. => Some(100. * margin / x.abs()),
            _ => None,
        };
        Some(Worst { unit: u.clone(), value: *v, margin, percent })
    }).fold(None::<Worst>, |best, w| if best.as_ref().is_some_and(|b| b.margin <= w.margin) { best } else { Some(w) });
    let capability = match (mean, s) {
        _ if why.is_some() => Err("not checked: the units were held against different limits".to_string()),
        _ if EXTREMES.contains(&k.1.as_str()) || k.1.ends_with(" worst cycle") => Err("not checked: the highest, lowest, peak to peak and rise of a capture are extremes of one capture, not repeated samples of a process".into()),
        _ if low.is_none() && high.is_none() => Err("not checked: there is no limit".into()),
        _ if n < ENOUGH => Err(format!("not checked: {n} values, about {ENOUGH} needed")),
        (Some(m), Some(s)) if s > 0. => Ok(match (low, high) {
            (Some(l), Some(h)) => vec![("Pp", (h - l) / (6. * s)), ("Ppk", (h - m).min(m - l) / (3. * s))],
            (None, Some(h)) => vec![("Ppu", (h - m) / (3. * s))],
            (Some(l), None) => vec![("Ppl", (m - l) / (3. * s))],
            (None, None) => unreachable!("refused above"),
        }),
        _ => Err("not checked: the values do not spread, so no index can be worked out".into()),
    };
    // The requirement, when every unit that names one names the same.
    let named: Vec<&String> = p.units.iter().flat_map(|u| u.lines.iter().filter(|l| key(&l.row) == *k).filter_map(|l| l.row.requirement.as_ref())).collect();
    let requirement = named.first().filter(|r| named.iter().all(|x| x == *r)).map(|r| (*r).clone());
    Group { signal: k.0.clone(), quantity: k.1.clone(), unit, low, high, values, mean, s, min, max, worst, held, crossed, open, capability, why, requirement }
}
