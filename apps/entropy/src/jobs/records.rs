//! Records that people write and sign, kept as a text file and held against what such a record needs: the complaint with its 8D or CAPA
//! steps (job 108), and the test plan, protocol or work instruction with its revisions (job 124). Nothing is judged for the person who
//! signs: what is missing, late or against itself is said.

use std::path::Path;

use chrono::NaiveDate;
use quarter_report::{Cell, Part, Report, Sign, Signer, Source, Table, Worst};

use super::dash;
use crate::cli::{fail, flags};
use crate::sheet::short;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Good,
    Open,
    Bad,
}

struct Point {
    step: String,
    state: State,
    says: String,
}

fn word(s: State) -> &'static str {
    match s { State::Good => "done", State::Open => "open", State::Bad => "FAIL" }
}

fn day(what: &str, s: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| format!("{what} \"{s}\" is no date like 2026-12-24"))
}

/// Prints the points and what they come to: 0 all done, 1 something is wrong or late, 5 something is open.
fn sum(all: &[Point]) -> i32 {
    all.iter().for_each(|p| println!("  {:<5} {}: {}", word(p.state), p.step, p.says));
    let count = |s: State| all.iter().filter(|p| p.state == s).count();
    println!("{} done, {} open, {} FAIL.", count(State::Good), count(State::Open), count(State::Bad));
    if count(State::Bad) > 0 { 1 } else if count(State::Open) > 0 { 5 } else { 0 }
}

/// The points as a page, with room for a signature. A person signs, no program does.
fn page(title: String, summary: String, tables: Vec<Table>, all: &[Point], file: &str, bytes: &[u8], last: &str) -> String {
    let mut parts = vec![Part::Table(Table { title: "What is done and what is open".into(), head: ["Step", "State", "What it says"].map(String::from).to_vec(), rows: all.iter().map(|p| vec![Cell::from(p.step.as_str()), Cell::from(word(p.state)), Cell::from(p.says.as_str())]).collect() })];
    parts.extend(tables.into_iter().filter(|t| !t.rows.is_empty()).map(Part::Table));
    let own = if all.iter().any(|p| p.state == State::Bad) { (Worst::Crossed, "Something is wrong or late".to_string()) } else if all.iter().any(|p| p.state == State::Open) { (Worst::Open, "Not everything is done".to_string()) } else { (Worst::Held, "Every step is done".to_string()) };
    // What is open stands in the list at the top too, which says otherwise that nothing was left unchecked.
    let skipped = all.iter().filter(|p| p.state == State::Open).map(|p| (p.step.clone(), p.says.trim_end_matches('.').to_string())).collect();
    let r = Report { title, skipped, made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")), date: quarter_report::today(), summary, parts, sources: vec![Source { name: crate::tidy_cli::base(file), sha256: quarter_report::sha256(bytes) }], last_word: last.into(), own: Some(own), sign: Some(Sign { signers: ["Prepared by", "Approved by"].map(|role| Signer { role: role.into(), ..Signer::default() }).to_vec() }), ..Report::default() };
    quarter_report::page::page(&r)
}

fn write(to: &str, text: &str) {
    crate::lists_out::write_new(Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}.");
}

// ---------------------------------------------------------------- 108

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Capa {
    number: String,
    customer: String,
    part: String,
    received: String,
    problem: String,
    #[serde(default)]
    extent: String,
    #[serde(default)]
    team: Vec<String>,
    #[serde(default)]
    containment: Vec<Action>,
    #[serde(default)]
    cause: Cause,
    #[serde(default)]
    corrective: Vec<Action>,
    #[serde(default)]
    proof: Proof,
    #[serde(default)]
    preventive: Vec<Action>,
    #[serde(default)]
    answered: String,
    #[serde(default)]
    closed: String,
    #[serde(default)]
    closed_by: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    action: String,
    owner: String,
    due: String,
    #[serde(default)]
    done: String,
}

#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Cause {
    why: String,
    evidence: String,
    /// Why it was not found before it left.
    escape: String,
    escape_evidence: String,
}

#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Proof {
    /// A question over files that has to answer yes: the fix works in the numbers.
    question: String,
    files: Vec<String>,
    seen: String,
    says: String,
}

const FORM: &str = r#"# A complaint and its 8D or CAPA steps. Dates are written like 2026-12-24. Leave done empty until it is done.
number = "C-001"
customer = ""
part = ""
received = ""
problem = ""          # what is wrong, against which requirement, how often
extent = ""           # how many parts have it, and where they are
team = []
answered = ""         # the day the customer got the answer
closed = ""
closed_by = ""

[[containment]]       # keeps the bad parts away from use, at once
action = ""
owner = ""
due = ""
done = ""

[cause]
why = ""              # why it came about
evidence = ""         # what shows that this is the cause
escape = ""           # why it was not found before it left
escape_evidence = ""

[[corrective]]        # takes the cause away
action = ""
owner = ""
due = ""
done = ""

[proof]               # that the fix works, in numbers from after the fix
question = ""         # answers yes or no, such as: select 100.0 * sum(bad) / count(*) < 0.5 from after
files = []
seen = ""
says = ""

[[preventive]]        # keeps it from coming back, here and in like parts
action = ""
owner = ""
due = ""
done = ""
"#;

/// The actions of one step, and the day of the last one when all are done.
fn actions(step: &str, none: &str, list: &[Action], from: NaiveDate, on: NaiveDate, out: &mut Vec<Point>) -> Result<Option<NaiveDate>, String> {
    if list.is_empty() {
        out.push(Point { step: step.into(), state: State::Open, says: none.into() });
        return Ok(None);
    }
    let (mut last, mut whole): (Option<NaiveDate>, bool) = (None, true);
    for a in list {
        if [&a.action, &a.owner, &a.due].iter().any(|s| s.trim().is_empty()) {
            out.push(Point { step: step.into(), state: State::Open, says: format!("an action needs its words, an owner and a due date: \"{}\"", a.action) });
            whole = false;
            continue;
        }
        let due = day("the due date", &a.due)?;
        let who = format!("{} ({})", a.action, a.owner);
        if a.done.trim().is_empty() {
            whole = false;
            out.push(if on > due { Point { step: step.into(), state: State::Bad, says: format!("{who}: was due {due} and is not done") } } else { Point { step: step.into(), state: State::Open, says: format!("{who}: due {due}") } });
            continue;
        }
        let done = day("the day done", &a.done)?;
        if done < from || done > on {
            whole = false;
            out.push(Point { step: step.into(), state: State::Bad, says: format!("{who}: done {done} lies before the complaint of {from} or after {on}") });
            continue;
        }
        last = last.max(Some(done));
        out.push(Point { step: step.into(), state: State::Good, says: format!("{who}: done {done}{}", if done > due { format!(", late, it was due {due}") } else { String::new() }) });
    }
    Ok(if whole { last } else { None })
}

fn judge(c: &Capa, dir: &Path, on: NaiveDate) -> Result<Vec<Point>, String> {
    let from = day("received", &c.received)?;
    if from > on {
        return Err(format!("the complaint was received {from}, after {on}"));
    }
    let mut out = vec![];
    let mut point = |step: &str, state: State, says: String| out.push(Point { step: step.into(), state, says });
    let empty = |s: &str| s.trim().is_empty();
    point("D1 team", if c.team.is_empty() { State::Open } else { State::Good }, if c.team.is_empty() { "nobody is named".into() } else { c.team.join(", ") });
    let gaps: Vec<&str> = [("number", &c.number), ("customer", &c.customer), ("part", &c.part), ("problem", &c.problem), ("extent", &c.extent)].iter().filter(|x| empty(x.1)).map(|x| x.0).collect();
    point("D2 problem", if gaps.is_empty() { State::Good } else { State::Open }, if gaps.is_empty() { format!("{}. Extent: {}", c.problem, c.extent) } else { format!("not said: {}", gaps.join(", ")) });
    actions("D3 containment", "nothing says how the bad parts are kept from use", &c.containment, from, on, &mut out)?;
    for (step, why, evidence, what) in [("D4 cause", &c.cause.why, &c.cause.evidence, "why it came about"), ("D4 escape", &c.cause.escape, &c.cause.escape_evidence, "why it was not found before it left")] {
        out.push(match (empty(why), empty(evidence)) {
            (true, _) => Point { step: step.into(), state: State::Open, says: format!("not said {what}") },
            (_, true) => Point { step: step.into(), state: State::Open, says: format!("{why}. Without evidence this is a guess") },
            _ => Point { step: step.into(), state: State::Good, says: format!("{why}. Evidence: {evidence}") },
        });
    }
    let fixed = actions("D5 corrective action", "there is no fix", &c.corrective, from, on, &mut out)?;
    // The proof is asked of the numbers, and they have to be from after the fix.
    let proof = if empty(&c.proof.seen) || empty(&c.proof.question) && empty(&c.proof.says) {
        (State::Open, "nothing shows yet that the fix works".to_string())
    } else {
        let seen = day("the day of the proof", &c.proof.seen)?;
        match fixed {
            None => (State::Open, "there is a proof, but the fix is not done".into()),
            Some(f) if seen < f => (State::Bad, format!("the proof is from {seen}, before the fix of {f}, so it shows nothing of it")),
            Some(_) if seen > on => (State::Bad, format!("the proof is from {seen}, after {on}")),
            Some(_) if empty(&c.proof.question) => (State::Good, format!("{} (seen {seen}, in the words of a person, with no numbers asked here)", c.proof.says)),
            // "select true" is true whatever the parts do.
            Some(_) if c.proof.files.is_empty() => (State::Open, "the question of the proof names no files, so it was asked of no numbers".into()),
            Some(_) => {
                let q = &c.proof.question;
                let asked = dash::open(dir, &c.proof.files).and_then(|o| {
                    if let Some((_, why)) = o.broken().next() {
                        return Err(why.to_string());
                    }
                    let a = o.ask(q, 2)?;
                    // Asked before the gap, which sees a file that was replaced meanwhile.
                    let unjudged = o.unjudged(q);
                    Ok((o.gap(q).or(unjudged), crate::blanks::blanks(&o.lake, q), a))
                });
                match asked {
                    Err(e) => (State::Open, format!("the question could not be asked: {e}")),
                    // Half a file, or a table that Entropy changed, proves nothing, for the fix or against it.
                    Ok((Some(why), _, _)) => (State::Open, why),
                    Ok((None, holes, a)) => match (a.columns.as_slice(), a.rows) {
                        ([x], 1) if x.kind == "Boolean" && a.notes.is_empty() => match &x.cells {
                            // A part with a blank cell was not looked at, and the sum leaves it out as if it were good.
                            quarter_query::Cells::Numbers(v) if v[0] == 1. && !holes.is_empty() => (State::Open, holes.join("; ")),
                            quarter_query::Cells::Numbers(v) if v[0] == 1. => (State::Good, format!("{} is true in {} (seen {seen}){}", c.proof.question, c.proof.files.join(", "), a.remarks.iter().map(|r| format!(". {r}")).collect::<String>())),
                            quarter_query::Cells::Numbers(v) if v[0] == 0. => (State::Bad, format!("{} is NOT true in {}", c.proof.question, c.proof.files.join(", "))),
                            _ => (State::Open, format!("{} has no answer", c.proof.question)),
                        },
                        _ => (State::Open, format!("the question has to answer yes or no{}", a.notes.first().map_or(String::new(), |n| format!(": {n}")))),
                    },
                }
            }
        }
    };
    out.push(Point { step: "D6 proof".into(), state: proof.0, says: proof.1 });
    actions("D7 prevention", "nothing keeps it from coming back", &c.preventive, from, on, &mut out)?;
    let all_done = out.iter().all(|p| p.state == State::Good);
    let end = if empty(&c.answered) {
        (State::Open, "the customer has no answer yet".to_string())
    } else {
        let answered = day("answered", &c.answered)?;
        if answered < from || answered > on {
            (State::Bad, format!("answered {answered} lies before the complaint of {from} or after {on}"))
        } else if empty(&c.closed) {
            (State::Open, format!("the customer was answered {answered}, and the record is not closed"))
        } else {
            let closed = day("closed", &c.closed)?;
            if empty(&c.closed_by) {
                (State::Bad, format!("closed {closed}, and nobody is named who closed it"))
            } else if closed < answered || closed > on {
                (State::Bad, format!("closed {closed} lies before the answer of {answered} or after {on}"))
            } else if !all_done {
                (State::Bad, format!("closed {closed} by {} while a step above is not done", c.closed_by))
            } else {
                (State::Good, format!("answered {answered}, closed {closed} by {}", c.closed_by))
            }
        }
    };
    out.push(Point { step: "D8 closing".into(), state: end.0, says: end.1 });
    Ok(out)
}

pub(super) fn capa(args: &[String]) -> i32 {
    const U: &str = "usage: entropy capa RECORD.toml [--on DATE] [--to PAGE.html] [--trust]   or   entropy capa --new RECORD.toml";
    let (set, plain) = flags(args, &["--new", "--on", "--to"]);
    if let Some(new) = set.get("--new") {
        if !plain.is_empty() || set.len() > 1 {
            fail(U);
        }
        write(new, FORM);
        return 0;
    }
    let [file] = plain.as_slice() else { fail(U) };
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let bytes = quarter_report::read_file(file.as_str(), 16 << 20).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let text = std::str::from_utf8(&bytes).unwrap_or_else(|_| fail(&format!("{file} is not UTF-8 text")));
    let c: Capa = toml::from_str(text).unwrap_or_else(|e| fail(&format!("{file}: {}", e.message())));
    let on = set.get("--on").map_or_else(|| chrono::Local::now().date_naive(), |d| day("--on", d).unwrap_or_else(|e| fail(&e)));
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let all = judge(&c, at.parent().unwrap_or(Path::new(".")), on).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    println!("Complaint {} of {}, part {}, received {}, as of {on}:", c.number, c.customer, c.part, c.received);
    let code = sum(&all);
    if let Some(to) = set.get("--to") {
        write(to, &page(format!("Complaint {}", c.number), format!("{}, part {}, received {}, as of {on}. {}", c.customer, c.part, c.received, c.problem), vec![], &all, file, &bytes, "Whether the cause is the right one and the answer is good enough, a person decides."));
    }
    code
}

// ---------------------------------------------------------------- 124

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    number: String,
    title: String,
    /// plan, protocol or instruction.
    kind: String,
    purpose: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    safety: String,
    #[serde(default)]
    equipment: Vec<String>,
    #[serde(default)]
    requirement: Vec<Need>,
    #[serde(default)]
    step: Vec<Step>,
    #[serde(default)]
    revision: Vec<Revision>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Need {
    id: String,
    text: String,
    least: Option<f64>,
    most: Option<f64>,
    #[serde(default)]
    unit: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    id: String,
    #[serde(rename = "do")]
    act: String,
    #[serde(default)]
    covers: Vec<String>,
    #[serde(default)]
    uses: Vec<String>,
    /// What counts as good, in words, where it is no number.
    #[serde(default)]
    expect: String,
    least: Option<f64>,
    most: Option<f64>,
    #[serde(default)]
    unit: String,
    #[serde(default)]
    samples: u32,
    #[serde(default)]
    record: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    rev: String,
    date: String,
    by: String,
    why: String,
    /// The SHA-256 of all that stands above the revisions.
    sha256: String,
}

const PLAN: &str = r#"# A test plan, a protocol or a work instruction. Its revisions stand at the end, and entropy testplan --revise writes them.
number = "TP-001"
title = ""
kind = "plan"         # plan, protocol or instruction
purpose = ""
scope = ""
safety = ""
equipment = ["DMM-1"]

[[requirement]]
id = "R1"
text = "The rail stays inside of its limits"
least = 3.2
most = 3.4
unit = "V"

[[step]]
id = "1"
do = "Measure the rail at full load"
covers = ["R1"]
uses = ["DMM-1"]
least = 3.2
most = 3.4
unit = "V"
samples = 5
record = "volts"
"#;

/// The text above the revisions, without the blank lines at its end.
fn body(text: &str) -> &str {
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if l.trim() == "[[revision]]" {
            return text[..at].trim_end();
        }
        at += l.len();
    }
    text.trim_end()
}

/// Whether all of the plan but its revisions stands above them. What stands behind them is in no SHA-256, so a change of it would not be seen.
fn above(text: &str) -> bool {
    let read = |t: &str| toml::from_str::<toml::Table>(t).ok().map(|mut t| { t.remove("revision"); toml::Value::Table(t) });
    read(text).is_some_and(|all| read(body(text)).is_some_and(|b| same(&all, &b)))
}

/// Whether two values say the same. A nan is no number and so not equal to itself, but it is the same word in the plan.
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    use toml::Value::{Array, Float, Table};
    match (a, b) {
        (Float(a), Float(b)) => a == b || a.is_nan() && b.is_nan(),
        (Array(a), Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Table(a), Table(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

fn range(least: Option<f64>, most: Option<f64>, unit: &str) -> String {
    let u = if unit.is_empty() { String::new() } else { format!(" {unit}") };
    match (least, most) { (Some(a), Some(b)) => format!("{} to {}{u}", short(a), short(b)), (Some(a), None) => format!("at least {}{u}", short(a)), (None, Some(b)) => format!("at most {}{u}", short(b)), _ => String::new() }
}

/// What a plan lacks, or where it is against itself.
fn check(p: &Plan) -> Vec<Point> {
    let mut out = vec![];
    let mut say = |step: String, state: State, says: String| out.push(Point { step, state, says });
    let empty = |s: &str| s.trim().is_empty();
    let gaps: Vec<&str> = [("number", &p.number), ("title", &p.title), ("purpose", &p.purpose), ("scope", &p.scope), ("safety", &p.safety)].iter().filter(|x| empty(x.1)).map(|x| x.0).collect();
    if gaps.is_empty() { say("head".into(), State::Good, format!("{} {}: {}", p.kind, p.number, p.title)) } else { say("head".into(), State::Open, format!("not said: {}. Where there is nothing to say, write none", gaps.join(", "))) }
    let ids: Vec<&str> = p.requirement.iter().map(|r| r.id.as_str()).chain(p.step.iter().map(|s| s.id.as_str())).collect();
    for (i, id) in ids.iter().enumerate() {
        if empty(id) || ids[..i].contains(id) {
            say(format!("\"{id}\""), State::Bad, "this name is empty or stands twice, so nobody can point at it".into());
        }
    }
    // nan is TOML, and nothing is looser than it.
    let limits = p.requirement.iter().map(|r| (r.id.clone(), r.least, r.most)).chain(p.step.iter().map(|s| (format!("step {}", s.id), s.least, s.most)));
    for (name, least, most) in limits {
        if [least, most].into_iter().flatten().any(|x| !x.is_finite()) {
            say(name, State::Bad, "a limit of it is no number".into());
        }
    }
    if p.step.is_empty() {
        say("steps".into(), State::Open, "there is no step".into());
    }
    if p.kind != "instruction" && p.requirement.is_empty() {
        say("requirements".into(), State::Open, "a plan or protocol says which requirements it tests, and there is none".into());
    }
    for r in &p.requirement {
        let by: Vec<&Step> = p.step.iter().filter(|s| s.covers.contains(&r.id)).collect();
        if by.is_empty() {
            say(r.id.clone(), State::Bad, format!("no step tests it: {}", r.text));
        } else {
            say(r.id.clone(), State::Good, format!("tested by {}", by.iter().map(|s| format!("step {}", s.id)).collect::<Vec<_>>().join(", ")));
        }
        for s in by {
            if r.least.is_none() && r.most.is_none() {
                continue;
            }
            if s.least.is_none() && s.most.is_none() {
                say(format!("step {}", s.id), State::Open, format!("{} allows {}, and the step has no limits to hold it against", r.id, range(r.least, r.most, &r.unit)));
                continue;
            }
            // A step that accepts what the requirement does not is worse than none.
            let looser = r.least.is_some_and(|a| s.least.is_none_or(|b| b < a)) || r.most.is_some_and(|a| s.most.is_none_or(|b| b > a));
            if s.unit != r.unit {
                say(format!("step {}", s.id), State::Bad, format!("its limits are in \"{}\" and those of {} in \"{}\", so they are not compared", s.unit, r.id, r.unit));
            } else if looser {
                say(format!("step {}", s.id), State::Bad, format!("it accepts {}, and {} allows {}", range(s.least, s.most, &s.unit), r.id, range(r.least, r.most, &r.unit)));
            }
        }
    }
    for s in &p.step {
        let name = format!("step {}", s.id);
        if empty(&s.act) {
            say(name.clone(), State::Open, "it does not say what to do".into());
        }
        if s.least.zip(s.most).is_some_and(|(a, b)| a > b) {
            say(name.clone(), State::Bad, "its least is above its most".into());
        }
        if s.least.is_none() && s.most.is_none() && empty(&s.expect) {
            say(name.clone(), State::Open, "it does not say what counts as good: give least, most or expect".into());
        }
        for c in s.covers.iter().filter(|c| !p.requirement.iter().any(|r| r.id == **c)) {
            say(name.clone(), State::Bad, format!("it covers {c}, and there is no such requirement"));
        }
        for u in s.uses.iter().filter(|u| !p.equipment.contains(u)) {
            say(name.clone(), State::Bad, format!("it uses {u}, which is not in the list of equipment"));
        }
        if p.kind != "instruction" {
            if s.samples == 0 {
                say(name.clone(), State::Open, "it does not say how many samples".into());
            }
            if empty(&s.record) {
                say(name, State::Open, "it does not say what is recorded".into());
            }
        }
    }
    out
}

/// A, B ... Z, AA.
fn after(rev: &str) -> Option<String> {
    let mut b = rev.as_bytes().to_vec();
    if b.is_empty() || !b.iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    for i in (0..b.len()).rev() {
        if b[i] < b'Z' {
            b[i] += 1;
            return String::from_utf8(b).ok();
        }
        b[i] = b'A';
    }
    b.insert(0, b'A');
    String::from_utf8(b).ok()
}

/// The place where the text of a revision is kept: beside the plan.
fn shelf(at: &Path, rev: &str) -> std::path::PathBuf {
    at.with_file_name(format!("{}.rev-{rev}.toml", at.file_stem().unwrap_or_default().to_string_lossy()))
}

/// The lines that went and that came, by the longest run of lines that both have.
fn changed(old: &str, new: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    // The table below has a place for each pair of lines: two texts of a million short lines would fill any memory.
    if a.len().saturating_mul(b.len()) > 25_000_000 {
        return vec![format!("too much to show line by line: {} lines before and {} now", a.len(), b.len())];
    }
    let mut long = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            long[i][j] = if a[i] == b[j] { long[i + 1][j + 1] + 1 } else { long[i + 1][j].max(long[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || long[i + 1][j] >= long[i][j + 1]) {
            out.push(format!("- {}", a[i]));
            i += 1;
        } else {
            out.push(format!("+ {}", b[j]));
            j += 1;
        }
    }
    out
}

pub(super) fn testplan(args: &[String]) -> i32 {
    const U: &str = "usage: entropy testplan PLAN.toml [--to PAGE.html]   or   entropy testplan PLAN.toml --revise WHY --by WHO   or   entropy testplan --new PLAN.toml";
    let (set, plain) = flags(args, &["--new", "--to", "--revise", "--by"]);
    if let Some(new) = set.get("--new") {
        if !plain.is_empty() || set.len() > 1 {
            fail(U);
        }
        write(new, PLAN);
        return 0;
    }
    let [file] = plain.as_slice() else { fail(U) };
    if set.contains_key("--revise") != set.contains_key("--by") || set.contains_key("--revise") && set.contains_key("--to") {
        fail(U);
    }
    crate::tidy_cli::free(set.get("--to").copied(), file);
    let at = std::path::absolute(file.as_str()).unwrap_or_else(|e| fail(&e.to_string()));
    let text = quarter_report::read_text(&at, 16 << 20).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let p: Plan = toml::from_str(&text).unwrap_or_else(|e| fail(&format!("{file}: {}", e.message())));
    if !matches!(p.kind.as_str(), "plan" | "protocol" | "instruction") {
        fail(&format!("{file}: kind is plan, protocol or instruction, not \"{}\"", p.kind));
    }
    if !above(&text) {
        fail(&format!("{file}: something of the plan stands behind its revisions, where a change of it would not be seen. Move it above the first [[revision]]"));
    }
    let words = body(&text);
    let now = quarter_report::sha256(words.as_bytes());
    let mut all = check(&p);
    let last = p.revision.last();
    if let (Some(why), Some(by)) = (set.get("--revise"), set.get("--by")) {
        if why.trim().is_empty() || by.trim().is_empty() {
            fail(U);
        }
        if last.is_some_and(|l| l.sha256 == now) {
            fail(&format!("nothing changed since revision {}", last.map_or("", |l| l.rev.as_str())));
        }
        // What is against itself is not given out as a revision.
        if all.iter().any(|x| x.state != State::Good) {
            sum(&all);
            println!("Not revised: correct these first.");
            return if all.iter().any(|x| x.state == State::Bad) { 1 } else { 5 };
        }
        let rev = match last {
            None => "A".to_string(),
            Some(l) => after(&l.rev).unwrap_or_else(|| fail(&format!("the revision \"{}\" is not of the form A, B ... AA", l.rev))),
        };
        // JSON's text in quotes is a text of TOML too.
        let q = |s: &str| serde_json::to_string(s.trim()).unwrap_or_default();
        let row = format!("\n[[revision]]\nrev = {}\ndate = {}\nby = {}\nwhy = {}\nsha256 = {}\n", q(&rev), q(&quarter_report::today()), q(by), q(why), q(&now));
        let old = last.and_then(|l| quarter_report::read_text(shelf(&at, &l.rev), 16 << 20).ok().filter(|t| quarter_report::sha256(body(t).as_bytes()) == l.sha256));
        crate::lists_out::write_new(&shelf(&at, &rev), format!("{words}\n").as_bytes()).unwrap_or_else(|e| fail(&format!("{}: {e}", shelf(&at, &rev).display())));
        quarter_link::whole(&at, format!("{}\n{row}", text.trim_end())).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
        println!("Revision {rev} of {} {}: {why} ({by}). Its text is kept in {}.", p.kind, p.number, shelf(&at, &rev).display());
        match (last, old) {
            (Some(l), Some(old)) => {
                println!("Changed since revision {}:", l.rev);
                changed(body(&old), words).iter().for_each(|l| println!("  {l}"));
            }
            (Some(l), None) => println!("note: the text of revision {} is not beside the plan, or was changed, so what changed is not shown.", l.rev),
            _ => {}
        }
        return 0;
    }
    match last {
        None => all.push(Point { step: "revision".into(), state: State::Open, says: "it has none yet. Give one with --revise WHY --by WHO".into() }),
        Some(l) if l.sha256 == now => all.push(Point { step: "revision".into(), state: State::Good, says: format!("{} of {} by {}: {}", l.rev, l.date, l.by, l.why) }),
        Some(l) => all.push(Point { step: "revision".into(), state: State::Bad, says: format!("the text was changed after revision {}, and is no revision. Give it one with --revise WHY --by WHO", l.rev) }),
    }
    println!("{} {}: {}", p.kind, p.number, p.title);
    let code = sum(&all);
    if let Some(to) = set.get("--to") {
        let row = |v: Vec<String>| v.into_iter().map(Cell::from).collect::<Vec<Cell>>();
        let head = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        let tables = vec![
            Table { title: "Requirements".into(), head: head(&["Name", "Requirement", "Limits"]), rows: p.requirement.iter().map(|r| row(vec![r.id.clone(), r.text.clone(), range(r.least, r.most, &r.unit)])).collect() },
            Table { title: "Equipment".into(), head: head(&["Name"]), rows: p.equipment.iter().map(|e| row(vec![e.clone()])).collect() },
            Table { title: "Steps".into(), head: head(&["Step", "What to do", "Tests", "With", "Good when", "Samples", "Record", "Result and initials"]), rows: p.step.iter().map(|s| row(vec![s.id.clone(), s.act.clone(), s.covers.join(", "), s.uses.join(", "), [range(s.least, s.most, &s.unit), s.expect.clone()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". "), if s.samples > 0 { s.samples.to_string() } else { String::new() }, s.record.clone(), String::new()])).collect() },
            Table { title: "Revisions".into(), head: head(&["Revision", "Date", "By", "Why"]), rows: p.revision.iter().map(|r| row(vec![r.rev.clone(), r.date.clone(), r.by.clone(), r.why.clone()])).collect() },
        ];
        write(to, &page(format!("{} {}", p.number, p.title), format!("{}. Purpose: {}. Scope: {}. Safety: {}.", p.kind, p.purpose, p.scope, p.safety), tables, &all, file, text.as_bytes(), "Whether these are the right tests, a person decides and signs."));
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_long_texts_are_not_compared_line_by_line() {
        assert_eq!(changed("a\nb\n", "a\nc\n"), ["- b", "+ c"]);
        let long = "\n".repeat(1_000_000);
        assert_eq!(changed(&long, &long), ["too much to show line by line: 1000000 lines before and 1000000 now"]);
    }
}
