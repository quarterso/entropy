//! [`Units`] for a person and for a program: words for a terminal, JSON, and the page of `quarter_report`.

use quarter_link::handover::Verdict as Said;
use quarter_report::{text, Answer, Cell, Part, Report, Source, Table, Verdict};
use serde_json::{json, Value};

use crate::units::{Group, Line, Pool, Status, Unit, Units};

const HOW: &[&str] = &[
    "Each unit is one handover file that Voltage wrote beside the captures of one board. Every row is a limit as Voltage held it.",
    "The verdict of every row is Voltage's own, with the doubt it was held with. Entropy does not decide PASS or FAIL again from the value and the limits: it uses them only for the spread, the margin and the order.",
    "A unit passed when Voltage held every one of its limits and Entropy found nothing against its file. It crossed when Voltage found a limit crossed in a file that is fresh. Everything else is not checked, and stays in the count of units.",
    "A file is old when a capture changed, went, or came after it was written, or when the file itself was edited. An old file gives no PASS and no FAIL, and its values are left out of the spread.",
    "A unit is its serial, or else its name. The same unit handed over twice is a retest and counts once, as not checked. Units of another revision or condition are never pooled.",
    "The same capture under two units, found by its SHA-256, counts in neither. So does a signal held against other limits than in the other units, compared as held and not by the file of limits.",
    "Spread: mean and sample standard deviation (n - 1) of the values that count. The worst unit is the one nearest to a limit, or furthest beyond one.",
    "Capability: Pp and Ppk from the overall spread, Ppu or Ppl for one limit, only with 50 values or more (NIST/SEMATECH e-Handbook 6.1.6). They assume a process that is stable and normal, which is not checked here. Not given for the highest, lowest, peak to peak and rise of a capture, which are extremes of one capture.",
];

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn tag(s: Status) -> &'static str {
    match s {
        Status::Passed => "[PASS]       ",
        Status::Crossed => "[FAIL]       ",
        Status::Open => "[not checked]",
    }
}

fn word(s: Status) -> &'static str {
    match s {
        Status::Passed => "passed",
        Status::Crossed => "crossed",
        Status::Open => "not checked",
    }
}

fn head(p: &Pool) -> String {
    match (&p.revision, &p.condition) {
        (Some(r), Some(c)) => format!("Revision {r}, {c}: "),
        (Some(r), None) => format!("Revision {r}: "),
        (None, Some(c)) => format!("{c}: "),
        (None, None) => String::new(),
    }
}

fn range(g: &Group) -> String {
    match quarter_report::limits::range(g.low, g.high, &g.unit) {
        r if r.is_empty() => "no limit".into(),
        r => format!("limit {r}"),
    }
}

/// Why a row does not count: Voltage's reason, and Entropy's beside it.
fn reason(l: &Line) -> Option<String> {
    let voltage = (l.row.verdict == Said::NotChecked).then(|| l.row.why.clone()).filter(|w| !w.is_empty());
    match (voltage, &l.open) {
        (None, None) => None,
        (Some(v), None) => Some(v),
        (None, Some(e)) => Some(e.clone()),
        (Some(v), Some(e)) => Some(format!("{v} {e}")),
    }
}

fn unit_lines(u: &Unit) -> String {
    let mut s = String::new();
    match u.status {
        Status::Passed => s += &format!("{} {}\n", tag(u.status), u.label),
        Status::Crossed => {
            for l in u.lines.iter().filter(|l| l.open.is_none() && l.row.verdict == Said::Crossed) {
                let value = l.row.value.map_or(String::new(), |v| format!(" is {}", text(v, &l.row.unit)));
                s += &format!("{} {}: {} {}{value}, limit {}\n", tag(u.status), u.label, l.row.signal, l.row.quantity, quarter_report::limits::range(l.row.low, l.row.high, &l.row.unit));
            }
        }
        Status::Open => {
            let mut why: Vec<String> = u.why.clone();
            why.extend(u.lines.iter().filter_map(|l| reason(l).map(|r| format!("{} {}: {r}", l.row.signal, l.row.quantity))));
            if why.is_empty() {
                why.push("not every limit was held".into());
            }
            why.iter().for_each(|w| s += &format!("{} {}: {w}\n", tag(u.status), u.label));
        }
    }
    s
}

fn group_line(g: &Group) -> String {
    let mut s = format!("{} {}, {}: ", g.signal, g.quantity, range(g));
    match (g.mean, g.min, g.max) {
        (Some(m), Some(lo), Some(hi)) => {
            s += &format!("{}, mean {}", plural(g.values.len(), "value", "values"), text(m, &g.unit));
            if let Some(sd) = g.s {
                s += &format!(", s {}", text(sd, &g.unit));
            }
            s += &format!(", lowest {}, highest {}.", text(lo, &g.unit), text(hi, &g.unit));
        }
        _ => s += "no values that count.",
    }
    if let Some(w) = &g.worst {
        let side = if w.margin >= 0. { "from the limit" } else { "beyond the limit" };
        let of = if g.low.is_some() && g.high.is_some() { "of the tolerance" } else { "of the limit" };
        s += &format!(" Worst {}, {} {side}", w.unit, text(w.margin.abs(), &g.unit));
        if let Some(p) = w.percent {
            s += &format!(", {:.1} % {of}", p.abs());
        }
        s += ".";
    }
    s += &format!(" Units: {} held, {} crossed, {} not checked.", g.held, g.crossed, g.open);
    match &g.capability {
        Ok(c) => s += &format!(" Capability: {}.", c.iter().map(|(n, v)| format!("{n} {}", text(*v, ""))).collect::<Vec<_>>().join(", ")),
        Err(e) => s += &format!(" Capability {e}."),
    }
    if let Some(w) = &g.why {
        s += &format!(" Not checked: {w}");
    }
    s
}

/// The versions that gave the verdicts.
fn by(u: &Units) -> Vec<String> {
    let mut v: Vec<String> = u.pools.iter().flat_map(|p| p.units.iter().map(|x| x.by.clone())).collect();
    v.sort();
    v.dedup();
    v
}

pub fn words(u: &Units) -> String {
    let mut s = String::new();
    for p in &u.pools {
        let n = p.units.len();
        let mut yields = crate::units::yield_words(p.count(Status::Passed), p.count(Status::Crossed), p.count(Status::Open)).0;
        // A board of a file that was not read may be one of this pool. The files are named below.
        if !u.refused.is_empty() {
            yields = yields.trim_end_matches("; every board was checked").to_string();
        }
        s += &format!(
            "{}{}. {} passed, {} crossed, {} not checked. {}.\n",
            head(p), plural(n, "unit", "units"), p.count(Status::Passed), p.count(Status::Crossed), p.count(Status::Open), yields
        );
        p.units.iter().for_each(|x| s += &unit_lines(x));
        p.groups.iter().for_each(|g| s += &format!("{}\n", group_line(g)));
        p.notes.iter().for_each(|n| s += &format!("[note]        {n}\n"));
    }
    if u.pools.len() > 1 {
        s += &format!("[note]        {} pools: units of another revision or condition are never pooled together.\n", u.pools.len());
    }
    u.refused.iter().for_each(|(f, why)| s += &format!("[not read]    {f}: {why}\n"));
    if !u.refused.is_empty() {
        let yields = if u.pools.is_empty() { "No board was read." } else { "The yields are of the boards that were read." };
        s += &format!("[note]        {} not read. {yields}\n", plural(u.refused.len(), "file was", "files were"));
    }
    let by = by(u);
    if !by.is_empty() {
        s += &format!("Verdicts as {} gave them. Entropy does not work them out again.\n", by.join(" and "));
    }
    s
}

fn row_json(l: &Line) -> Value {
    let r = &l.row;
    json!({"signal": r.signal, "quantity": r.quantity, "channel": r.channel, "from": r.from, "verdict": r.verdict.word(), "value": r.value, "unit": r.unit, "low": r.low, "high": r.high, "doubt": r.doubt, "flags": r.flags, "why": r.why, "entropy_why": l.open})
}

fn group_json(g: &Group) -> Value {
    let (capability, capability_why) = match &g.capability {
        Ok(c) => (Value::Object(c.iter().map(|(n, v)| (n.to_string(), json!(v))).collect()), Value::Null),
        Err(e) => (Value::Null, json!(e)),
    };
    let worst = g.worst.as_ref().map(|w| json!({"unit": w.unit, "value": w.value, "margin": w.margin, "percent": w.percent}));
    json!({
        "signal": g.signal, "quantity": g.quantity, "unit": g.unit, "low": g.low, "high": g.high,
        "values": g.values.iter().map(|(u, v)| json!({"unit": u, "value": v})).collect::<Vec<_>>(),
        "mean": g.mean, "s": g.s, "lowest": g.min, "highest": g.max, "worst": worst,
        "held": g.held, "crossed": g.crossed, "not_checked": g.open, "capability": capability, "capability_why": capability_why, "why": g.why,
    })
}

pub fn json(u: &Units) -> Value {
    let pools: Vec<Value> = u.pools.iter().map(|p| json!({
        "revision": p.revision, "condition": p.condition,
        "units": p.units.iter().map(|x| json!({"label": x.label, "status": word(x.status), "serial": x.serial, "files": x.files, "by": x.by, "trusted": x.trusted, "why": x.why, "rows": x.lines.iter().map(row_json).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "groups": p.groups.iter().map(group_json).collect::<Vec<_>>(),
        "passed": p.count(Status::Passed), "crossed": p.count(Status::Crossed), "not_checked": p.count(Status::Open), "notes": p.notes,
    })).collect();
    json!({"made_by": format!("Entropy {}", env!("CARGO_PKG_VERSION")), "pools": pools, "not_read": u.refused.iter().map(|(f, w)| json!({"file": f, "why": w})).collect::<Vec<_>>(), "exit_code": u.exit()})
}

fn answer(x: &Unit, l: &Line) -> Answer {
    if !x.trusted {
        return Answer::NotChecked(x.why.join(" "));
    }
    if let Some(e) = &l.open {
        return Answer::NotChecked(e.clone());
    }
    match l.row.verdict {
        Said::Held => Answer::Held,
        Said::Crossed => Answer::Crossed,
        Said::NotChecked => Answer::NotChecked(l.row.why.clone()),
    }
}

fn number(v: Option<f64>, unit: &str) -> Cell {
    v.map_or(Cell::Empty, |v| Cell::Shown(v, text(v, unit)))
}

pub fn report(u: &Units) -> Report {
    let all = u.count(Status::Passed) + u.count(Status::Crossed) + u.count(Status::Open);
    let (yields, how) = crate::units::yield_read(u.count(Status::Passed), u.count(Status::Crossed), u.count(Status::Open), u.refused.len());
    let mut r = Report {
        title: "Measurements of several boards".into(),
        made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
        date: quarter_report::today(),
        summary: format!("{yields}. {how} {} in {}: {} passed, {} crossed, {} not checked.", plural(all, "board", "boards"), plural(u.pools.len(), "pool", "pools"), u.count(Status::Passed), u.count(Status::Crossed), u.count(Status::Open)),
        places: vec!["Board".into(), "Signal".into()],
        not_read: u.refused.iter().map(|(f, w)| format!("{f}: {w}")).collect(),
        how: HOW.iter().map(|h| h.to_string()).collect(),
        last_word: format!("Verdicts as {} gave them. Entropy does not work them out again. Whether the units are good enough is the engineer's decision.", by(u).join(" and ")),
        ..Report::default()
    };
    for p in &u.pools {
        let title = match head(p).trim_end_matches(": ") { "" => "Units".to_string(), h => format!("Units: {h}") };
        r.parts.push(Part::Head(title));
        let mut groups = Table { title: "Signals".into(), head: ["Signal", "Limit", "Values", "Mean", "s", "Lowest", "Highest", "Worst board", "Margin", "Held", "Crossed", "Not checked", "Capability"].map(String::from).into(), rows: vec![] };
        for g in &p.groups {
            let worst = g.worst.as_ref().filter(|_| !crate::units::worst_words(g).starts_with("all equal"));
            let limit = quarter_report::limits::range(g.low, g.high, &g.unit);
            groups.rows.push(vec![
                crate::units::signal_name(g).into(), if limit.is_empty() { "no limit".into() } else { limit.into() }, Cell::Value(g.values.len() as f64, ""),
                number(g.mean, &g.unit), number(g.s, &g.unit), number(g.min, &g.unit), number(g.max, &g.unit),
                crate::units::worst_words(g).into(), number(worst.map(|w| w.margin), &g.unit),
                Cell::Value(g.held as f64, ""), Cell::Value(g.crossed as f64, ""), Cell::Value(g.open as f64, ""),
                match &g.capability { Ok(c) => c.iter().map(|(n, v)| format!("{n} {}", text(*v, ""))).collect::<Vec<_>>().join(", ").into(), Err(e) => e.as_str().into() },
            ]);
        }
        r.parts.push(Part::Table(groups));
        let mut units = Table { title: "Boards".into(), head: ["Board", "Serial", "Status", "Revision", "Condition", "Measured by", "Why"].map(String::from).into(), rows: vec![] };
        for x in &p.units {
            units.rows.push(vec![x.label.as_str().into(), x.serial.clone().unwrap_or_default().into(), word(x.status).into(), x.revision.clone().unwrap_or_default().into(), x.condition.clone().unwrap_or_default().into(), x.by.as_str().into(), x.why.join(" ").into()]);
            for l in &x.lines {
                r.verdicts.push(Verdict { place: vec![x.label.clone(), l.row.signal.clone()], what: quarter_link::handover::quantity_name(&l.row.quantity), value: l.row.value, found: l.row.value.map_or(String::new(), |v| text(v, &l.row.unit)), least: l.row.low, most: l.row.high, unit: l.row.unit.clone(), answer: answer(x, l) });
            }
            r.not_read.extend(x.why.iter().map(|w| format!("{}: {w}", x.label)));
            r.sources.extend(x.sources.iter().map(|(name, sha256)| Source { name: name.clone(), sha256: sha256.clone() }));
        }
        r.parts.push(Part::Table(units));
        if !p.notes.is_empty() {
            r.parts.push(Part::List(p.notes.clone()));
        }
    }
    r
}
