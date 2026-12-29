//! Files of test systems as a table (job 6): TDMS of LabVIEW and STDF V4 of chip testers. Read by the published layouts (NI, TDMS File
//! Format Internal Structure; Teradyne, STDF Specification V4, whose words on every field and flag stand in the source of pystdf). What is not
//! known here is refused or said, never guessed.

use std::collections::{BTreeMap, HashMap};

use crate::cli::{fail, flags};
use crate::tidy::Raw;

/// What was read: the table, what a person should know, and why it may not be the whole file.
pub(super) struct Got {
    pub raw: Raw,
    pub notes: Vec<String>,
    pub open: Vec<String>,
}

/// What the table has for a reading that went wrong, such as a timeout or NaN. To every reader here it is a blank cell that needs a reason,
/// and never an empty one, see `leftout::few`. NaN itself would not do: it parses as a number.
const WRONG: &str = "null";

/// The note for the readings that are written as [`WRONG`].
fn wrong_words(n: usize) -> Option<String> {
    (n > 0).then(|| format!("{n} {} no valid value and {} written as {WRONG}. The capability of that column is Not checked until you give a reason for leaving {} out", if n == 1 { "reading has" } else { "readings have" }, if n == 1 { "is" } else { "are" }, if n == 1 { "it" } else { "them" }))
}

/// Bytes taken one after the other. A read behind the end is an error and never a zero.
struct Bytes<'a> {
    b: &'a [u8],
    at: usize,
    big: bool,
}

macro_rules! number {
    ($name:ident, $t:ty, $n:literal) => {
        fn $name(&mut self) -> Result<$t, String> {
            let x: [u8; $n] = self.take($n)?.try_into().map_err(|_| "a number is cut".to_string())?;
            Ok(if self.big { <$t>::from_be_bytes(x) } else { <$t>::from_le_bytes(x) })
        }
    };
}

impl<'a> Bytes<'a> {
    fn new(b: &'a [u8], big: bool) -> Bytes<'a> {
        Bytes { b, at: 0, big }
    }
    fn left(&self) -> usize {
        self.b.len() - self.at
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.left() {
            return Err(format!("it ends in the middle of a value, {n} bytes were expected and {} are there", self.left()));
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    number!(u8, u8, 1);
    number!(i8, i8, 1);
    number!(u16, u16, 2);
    number!(i16, i16, 2);
    number!(u32, u32, 4);
    number!(i32, i32, 4);
    number!(u64, u64, 8);
    number!(i64, i64, 8);
    number!(f32, f32, 4);
    number!(f64, f64, 8);
    /// A text of TDMS: its length in four bytes, then UTF-8.
    fn long_text(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    /// A text of STDF: its length in one byte. A record may end before it, and then it is not given.
    fn short_text(&mut self) -> Result<String, String> {
        if self.left() == 0 {
            return Ok(String::new());
        }
        let n = usize::from(self.u8()?);
        Ok(self.take(n)?.iter().map(|b| *b as char).collect::<String>().trim().to_string())
    }
}

// ---------- TDMS

const STRING: u32 = 0x20;
const TIME: u32 = 0x44;

/// How many bytes a value has. None for a type that is not read.
fn size(kind: u32) -> Option<usize> {
    Some(match kind {
        1 | 5 | 0x21 => 1,
        2 | 6 => 2,
        3 | 7 | 9 | 0x19 => 4,
        4 | 8 | 10 | 0x1A => 8,
        TIME => 16,
        _ => return None,
    })
}

fn moment(b: &mut Bytes) -> Result<String, String> {
    // Seconds since 1904 and a fraction of 2^64. The order of the two halves turns with the order of the bytes.
    let (part, whole) = if b.big { let w = b.i64()?; (b.u64()?, w) } else { let p = b.u64()?; (p, b.i64()?) };
    let nanos = (part as f64 / 18_446_744_073_709_551_616. * 1e9).min(999_999_999.) as u32;
    let t = whole.checked_sub(2_082_844_800).and_then(|s| chrono::DateTime::from_timestamp(s, nanos)).ok_or("a time that no calendar has")?;
    Ok(t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
}

fn value(b: &mut Bytes, kind: u32) -> Result<String, String> {
    Ok(match kind {
        1 => b.i8()?.to_string(),
        2 => b.i16()?.to_string(),
        3 => b.i32()?.to_string(),
        4 => b.i64()?.to_string(),
        5 => b.u8()?.to_string(),
        6 => b.u16()?.to_string(),
        7 => b.u32()?.to_string(),
        8 => b.u64()?.to_string(),
        9 | 0x19 => { let x = b.f32()?; if x.is_finite() { x.to_string() } else { String::new() } }
        10 | 0x1A => { let x = b.f64()?; if x.is_finite() { x.to_string() } else { String::new() } }
        STRING => b.long_text()?,
        0x21 => (b.u8()? != 0).to_string(),
        TIME => moment(b)?,
        k => return Err(format!("a value of type {k:#x}, which is not read here")),
    })
}

/// A value of a channel. [`value`] gives nothing for NaN and for an infinite number, and in a channel that is a reading that went wrong.
fn sample(b: &mut Bytes, kind: u32) -> Result<String, String> {
    value(b, kind).map(|v| if v.is_empty() { WRONG.to_string() } else { v })
}

#[derive(Clone, Default)]
struct Index {
    kind: u32,
    count: u64,
    /// All bytes of one chunk, for text only.
    bytes: u64,
}

#[derive(Default)]
struct Object {
    index: Option<Index>,
    props: BTreeMap<String, String>,
    cells: Vec<String>,
}

/// The names in a path: /'Group'/'Channel', where '' is one '.
fn names(path: &str) -> Vec<String> {
    let mut out = vec![];
    let mut it = path.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\'' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = it.next() {
            if c == '\'' {
                if it.peek() != Some(&'\'') {
                    break;
                }
                it.next();
            }
            s.push(c);
        }
        out.push(s);
    }
    out
}

/// One chunk of the raw data of a segment.
fn chunk(b: &mut Bytes, active: &[String], all: &mut HashMap<String, Object>, mixed: bool) -> Result<(), String> {
    let list: Vec<(&String, Index)> = active.iter().filter_map(|p| all.get(p).and_then(|o| o.index.clone()).filter(|i| i.count > 0).map(|i| (p, i))).collect();
    let mut put = |p: &String, v: String| if let Some(o) = all.get_mut(p) { o.cells.push(v) };
    if mixed {
        let n = list.first().map_or(0, |x| x.1.count);
        if list.iter().any(|x| x.1.count != n || x.1.kind == STRING) {
            return Err("interleaved channels of different lengths or of text".into());
        }
        for _ in 0..n {
            for (p, i) in &list {
                put(p, sample(b, i.kind)?);
            }
        }
        return Ok(());
    }
    for (p, i) in &list {
        if i.kind == STRING {
            let n = i.count as usize;
            let mut part = Bytes::new(b.take(i.bytes as usize)?, b.big);
            let ends = (0..n).map(|_| part.u32()).collect::<Result<Vec<u32>, _>>()?;
            let mut from = 0;
            for e in ends {
                let len = e.checked_sub(from).ok_or("the places of a text channel do not rise")?;
                put(p, String::from_utf8_lossy(part.take(len as usize)?).into_owned());
                from = e;
            }
        } else {
            for _ in 0..i.count {
                put(p, sample(b, i.kind)?);
            }
        }
    }
    Ok(())
}

fn tdms(bytes: &[u8], group: Option<&str>) -> Result<Got, String> {
    let (mut all, mut order, mut active) = (HashMap::<String, Object>::new(), Vec::<String>::new(), Vec::<String>::new());
    let (mut at, mut open) = (0usize, vec![]);
    while at < bytes.len() {
        let here = |e: String| format!("in the segment at byte {at}: {e}");
        if bytes.len() - at < 28 || &bytes[at..at + 4] != b"TDSm" {
            return Err(here("there is no beginning of a segment, so the file may be cut or damaged".into()));
        }
        // The mask is always in the small order. The rest follows what it says.
        let mask = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        let big = mask & 0x40 != 0;
        let mut h = Bytes::new(&bytes[at + 8..at + 28], big);
        let (version, next, raw_at) = (h.u32()?, h.u64()?, h.u64()?);
        if !matches!(version, 4712 | 4713) {
            return Err(here(format!("version {version} is not known here")));
        }
        if mask & 0x80 != 0 {
            return Err(here("raw values of DAQmx, which need the scales of the card. Open the file in LabVIEW or DIAdem and save scaled values".into()));
        }
        let body = &bytes[at + 28..];
        let unfinished = next == u64::MAX;
        let long = if unfinished { body.len() } else { usize::try_from(next).map_err(|_| here("a length that no file has".into()))? };
        if long > body.len() {
            return Err(here(format!("it has {long} bytes and only {} are there, so the file is cut", body.len())));
        }
        let raw_at = usize::try_from(raw_at).ok().filter(|r| *r <= long).ok_or_else(|| here("the values begin behind the end of the segment".into()))?;
        if mask & 0x04 != 0 {
            active.clear();
        }
        if mask & 0x02 != 0 {
            let mut m = Bytes::new(&body[..raw_at], big);
            for _ in 0..m.u32().map_err(here)? {
                let path = m.long_text().map_err(here)?;
                let mark = m.u32().map_err(here)?;
                if !all.contains_key(&path) {
                    order.push(path.clone());
                }
                let o = all.entry(path.clone()).or_default();
                match mark {
                    u32::MAX => {}
                    0 if o.index.is_none() => return Err(here(format!("{path} has the layout of an earlier segment, and there is none"))),
                    0 => {}
                    4713 | 4714 => return Err(here("raw values of DAQmx, which need the scales of the card. Open the file in LabVIEW or DIAdem and save scaled values".into())),
                    _ => {
                        let (kind, wide, count) = (m.u32().map_err(here)?, m.u32().map_err(here)?, m.u64().map_err(here)?);
                        if wide != 1 {
                            return Err(here(format!("{path} has {wide} dimensions, and TDMS knows one")));
                        }
                        if kind != STRING && size(kind).is_none() {
                            return Err(here(format!("{path} holds values of type {kind:#x}, which is not read here")));
                        }
                        let bytes = if kind == STRING { m.u64().map_err(here)? } else { 0 };
                        o.index = Some(Index { kind, count, bytes });
                    }
                }
                if mark != u32::MAX && !active.contains(&path) {
                    active.push(path.clone());
                } else if mark == u32::MAX {
                    active.retain(|a| *a != path);
                }
                for _ in 0..m.u32().map_err(here)? {
                    let name = m.long_text().map_err(here)?;
                    let kind = m.u32().map_err(here)?;
                    let v = value(&mut m, kind).map_err(here)?;
                    o.props.insert(name, v);
                }
            }
        }
        if mask & 0x08 != 0 {
            let data = &body[raw_at..long];
            let one: u64 = active.iter().filter_map(|p| all[p].index.as_ref()).map(|i| if i.kind == STRING { i.bytes } else { i.count.saturating_mul(size(i.kind).unwrap_or(0) as u64) }).fold(0, u64::saturating_add);
            if one == 0 && !data.is_empty() {
                return Err(here("values without a layout".into()));
            }
            if one > 0 {
                let whole = data.len() as u64 / one;
                if !unfinished && data.len() as u64 % one != 0 {
                    return Err(here("the values do not fill their layout, so the file is damaged".into()));
                }
                let mut b = Bytes::new(data, big);
                for _ in 0..whole {
                    chunk(&mut b, &active, &mut all, mask & 0x20 != 0).map_err(here)?;
                }
            }
        }
        if unfinished {
            open.push("the program that wrote the file did not close it, so the last values may be missing".into());
        }
        at += 28 + long;
    }
    // Channels with values, by their group.
    let mut groups: Vec<(String, Vec<(String, &Object)>)> = vec![];
    for p in &order {
        if let [g, c] = names(p).as_slice() && !all[p].cells.is_empty() {
            match groups.iter_mut().find(|x| x.0 == *g) {
                Some(x) => x.1.push((c.clone(), &all[p])),
                None => groups.push((g.clone(), vec![(c.clone(), &all[p])])),
            }
        }
    }
    let list = || groups.iter().map(|g| format!("\"{}\" ({} channels)", g.0, g.1.len())).collect::<Vec<_>>().join(", ");
    let (name, channels) = match (group, groups.len()) {
        (_, 0) => return Err("no channel has values".into()),
        (Some(g), _) => groups.iter().find(|x| x.0 == g).ok_or_else(|| format!("there is no group \"{g}\". The groups are {}", list()))?,
        (None, 1) => &groups[0],
        (None, _) => return Err(format!("the file has several groups. Choose one with --group: {}", list())),
    };
    let mut notes = vec![format!("group \"{name}\"")];
    for (c, o) in channels {
        // Raw counts of a card are no volts. The scales of a channel can also stand at its group or at the file.
        let above = [Some(*o), all.get(&format!("/'{}'", name.replace('\'', "''"))), all.get("/")];
        if above.into_iter().flatten().any(|o| o.props.get("NI_Number_Of_Scales").is_some_and(|n| n != "0") && o.props.get("NI_Scaling_Status").is_none_or(|s| s != "scaled")) {
            return Err(format!("the channel {c} holds unscaled values of a card, and its scales are not worked out here. Save scaled values from LabVIEW or DIAdem"));
        }
    }
    let rows = channels.iter().map(|c| c.1.cells.len()).max().unwrap_or(0);
    let head = |c: &(String, &Object)| c.1.props.get("unit_string").filter(|u| !u.trim().is_empty()).map_or(c.0.clone(), |u| format!("{} ({})", c.0, u.trim()));
    let mut columns: Vec<(String, Vec<String>)> = vec![];
    // The time of a waveform stands in the properties of its channel. One column of it, when all channels have the same.
    let step = |o: &Object| Some((o.props.get("wf_increment")?.parse::<f64>().ok().filter(|x| *x > 0.)?, o.props.get("wf_start_offset").and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.)));
    let steps: Vec<Option<(f64, f64)>> = channels.iter().map(|c| step(c.1)).collect();
    // A spectrum has steps too, and they are no seconds.
    let other = channels.iter().find_map(|c| c.1.props.get("wf_xunit_string").map(|u| u.trim()).filter(|u| !matches!(u.to_lowercase().as_str(), "" | "s" | "sec" | "second" | "seconds")));
    if let Some(u) = other {
        notes.push(format!("the steps of the waveforms are in {u} and not in seconds, so no column of them was made"));
    } else if let Some(Some((dt, from))) = steps.first().filter(|f| steps.iter().all(|s| s == *f)) {
        columns.push(("Time (s)".into(), (0..rows).map(|i| crate::tidy::num(from + dt * i as f64)).collect()));
        notes.push("the time is worked out from the start and the step of the waveforms".into());
    } else if steps.iter().any(Option::is_some) {
        notes.push("the channels have different steps of time, so no column of time was made".into());
    }
    if channels.iter().any(|c| c.1.cells.len() != rows) {
        notes.push(format!("the channels have different lengths ({}), and the short ones end with blanks", channels.iter().map(|c| format!("{} {}", c.0, c.1.cells.len())).collect::<Vec<_>>().join(", ")));
    }
    // A channel of text can hold the word itself.
    let wrong = channels.iter().filter(|c| c.1.index.as_ref().is_some_and(|i| i.kind != STRING)).flat_map(|c| &c.1.cells).filter(|v| v.as_str() == WRONG).count();
    notes.extend(wrong_words(wrong));
    columns.extend(channels.iter().map(|c| (head(c), c.1.cells.clone())));
    let mut seen = std::collections::BTreeSet::new();
    if let Some(c) = columns.iter().find(|c| !seen.insert(c.0.to_lowercase())) {
        return Err(format!("two channels are called {}", c.0));
    }
    let table = (0..rows).map(|r| columns.iter().map(|c| c.1.get(r).cloned().unwrap_or_default()).collect()).collect();
    Ok(Got { raw: Raw { names: columns.into_iter().map(|c| c.0).collect(), rows: table, delim: ',', history: vec![], unended: false }, notes, open })
}

// ---------- STDF

/// The limits, the unit and the name of a test, from its first record. Later records may leave them out.
#[derive(Clone, Default)]
struct Test {
    name: String,
    unit: String,
    low: Option<f32>,
    high: Option<f32>,
}

fn stdf(bytes: &[u8]) -> Result<Got, String> {
    let big = match bytes.get(..6) {
        Some([_, _, 0, 10, 1, 4]) => true,
        Some([_, _, 0, 10, 2, 4]) => false,
        Some([_, _, 0, 10, 0, _]) => return Err("numbers in the form of a VAX, which are not read here".into()),
        Some([_, _, 0, 10, _, v]) => return Err(format!("version {v} of STDF, and only version 4 is read here")),
        _ => return Err("it does not begin with the record of an STDF file".into()),
    };
    let names = ["part", "head", "site", "test", "name", "value", "unit", "low", "high", "result", "part_result", "hard_bin", "soft_bin"];
    let mut b = Bytes::new(bytes, big);
    let (mut tests, mut waiting, mut rows) = (HashMap::<u32, Test>::new(), BTreeMap::<(u8, u8), Vec<Vec<String>>>::new(), Vec::<Vec<String>>::new());
    let (mut notes, mut open, mut skipped) = (vec![], vec![], BTreeMap::<&str, usize>::new());
    let (mut parts, mut again, mut past, mut ended) = (0usize, 0usize, 0usize, false);
    while b.left() > 0 {
        let at = b.at;
        let here = |e: String| format!("in the record at byte {at}: {e}");
        let (long, kind, sub) = (b.u16().map_err(here)?, b.u8().map_err(here)?, b.u8().map_err(here)?);
        let mut r = Bytes::new(b.take(usize::from(long)).map_err(here)?, big);
        match (kind, sub) {
            (1, 10) => {
                let _ = r.take(15).map_err(here)?;
                let (lot, part, _, tester, job) = (r.short_text().map_err(here)?, r.short_text().map_err(here)?, r.short_text().map_err(here)?, r.short_text().map_err(here)?, r.short_text().map_err(here)?);
                notes.push(format!("lot {lot}, part type {part}, tester {tester}, program {job}"));
            }
            (1, 20) => ended = true,
            (15, 10) => {
                let (number, head, site, flag, parm) = (r.u32().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?);
                // Fields at the end that say nothing can be left out of a record.
                let result = if r.left() == 0 { f32::NAN } else { r.f32().map_err(here)? };
                let (text, _) = (r.short_text().map_err(here)?, r.short_text().map_err(here)?);
                let first = !tests.contains_key(&number);
                let t = tests.entry(number).or_default();
                if first {
                    t.name.clone_from(&text);
                }
                let mut now = t.clone();
                if !text.is_empty() {
                    now.name = text;
                }
                if r.left() > 0 {
                    let given = r.u8().map_err(here)?;
                    // The scales say how a tester shows the number. The number itself is in the plain unit.
                    let _ = r.take(r.left().min(3)).map_err(here)?;
                    let low = if r.left() >= 4 { Some(r.f32().map_err(here)?) } else { None };
                    let high = if r.left() >= 4 { Some(r.f32().map_err(here)?) } else { None };
                    let unit = r.short_text().map_err(here)?;
                    if given & 0x40 != 0 { now.low = None } else if given & 0x10 == 0 && low.is_some() { now.low = low }
                    if given & 0x80 != 0 { now.high = None } else if given & 0x20 == 0 && high.is_some() { now.high = high }
                    if !unit.is_empty() {
                        now.unit = unit;
                    }
                }
                if first {
                    *t = now.clone();
                }
                // Alarm, invalid, unreliable, timeout, not executed, aborted, and an error of scale, drift or oscillation: by the
                // specification such a result is not to be used.
                let good = flag & 0x3f == 0 && parm & 0x07 == 0 && result.is_finite();
                // The tester says that it passed, and the number is beyond the limits that stand beside it: one of the two is wrong, or other
                // limits were used.
                let beyond = now.low.is_some_and(|l| result < l) || now.high.is_some_and(|h| result > h);
                let word = if !good { "not checked" } else if flag & 0x40 != 0 { "no verdict" } else if flag & 0x80 != 0 { "FAIL" } else if beyond { "not checked" } else { "PASS" };
                past += usize::from(good && beyond && flag & 0xc0 == 0);
                let limit = |x: Option<f32>| x.filter(|x| x.is_finite()).map(|x| x.to_string()).unwrap_or_default();
                waiting.entry((head, site)).or_default().push(vec![String::new(), head.to_string(), site.to_string(), number.to_string(), now.name, if good { result.to_string() } else { WRONG.to_string() }, now.unit, limit(now.low), limit(now.high), word.into()]);
            }
            (15, 20) => {
                let (number, head, site, flag) = (r.u32().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?);
                // Bit 1 is not in use here. An alarm (bit 0) is.
                let word = if flag & 0x3d != 0 { "not checked" } else if flag & 0x40 != 0 { "no verdict" } else if flag & 0x80 != 0 { "FAIL" } else { "PASS" };
                waiting.entry((head, site)).or_default().push(vec![String::new(), head.to_string(), site.to_string(), number.to_string(), "functional test".into(), String::new(), String::new(), String::new(), String::new(), word.into()]);
            }
            (5, 10) => {
                let place = (r.u8().map_err(here)?, r.u8().map_err(here)?);
                if waiting.insert(place, vec![]).is_some_and(|w| !w.is_empty()) {
                    open.push(format!("a part on head {} site {} has no end, and its results were left out", place.0, place.1));
                }
            }
            (5, 20) => {
                let (head, site, flag, _, hard, soft) = (r.u8().map_err(here)?, r.u8().map_err(here)?, r.u8().map_err(here)?, r.u16().map_err(here)?, r.u16().map_err(here)?, r.u16().map_err(here)?);
                let (x, y) = if r.left() == 0 { (i16::MIN, i16::MIN) } else { (r.i16().map_err(here)?, r.i16().map_err(here)?) };
                let _ = r.take(r.left().min(4)).map_err(here)?;
                let id = r.short_text().map_err(here)?;
                parts += 1;
                again += usize::from(flag & 0x03 != 0);
                let id = if !id.is_empty() { id } else if x != -32768 && y != -32768 { format!("x{x} y{y}") } else { format!("no. {parts}") };
                let word = if flag & 0x14 != 0 { "not checked" } else if flag & 0x08 != 0 { "FAIL" } else { "PASS" };
                for mut w in waiting.remove(&(head, site)).unwrap_or_default() {
                    w[0].clone_from(&id);
                    w.extend([word.to_string(), hard.to_string(), if soft == u16::MAX { String::new() } else { soft.to_string() }]);
                    rows.push(w);
                }
            }
            (15, 15) => *skipped.entry("results of several pins (MPR)").or_default() += 1,
            // Sums and descriptions: nothing of them belongs into the table of results.
            (0, _) | (1, _) | (2, _) | (10, _) | (20, _) | (50, _) => {}
            _ => *skipped.entry("records of a kind that is not known here").or_default() += 1,
        }
    }
    if waiting.values().any(|w| !w.is_empty()) {
        open.push("the last parts have no end in the file, and their results were left out".into());
    }
    if again > 0 {
        open.push(format!("{again} parts were tested again and replace an earlier result of the same part. Both are in the table, so take the earlier rows out before you count"));
    }
    if past > 0 {
        open.push(format!("{past} results are a pass in the file and lie beyond the limits that the file gives, so they are written as not checked"));
    }
    if !ended {
        open.push("the last record of an STDF file (MRR) is missing, so the file may be cut".into());
    }
    open.extend(skipped.iter().map(|(k, n)| format!("{n} {k} were not read")));
    if rows.is_empty() {
        return Err("no part has a result".into());
    }
    notes.push(format!("{parts} parts"));
    // A functional test has no value, and its cell is empty.
    notes.extend(wrong_words(rows.iter().filter(|r| r[5].as_str() == WRONG).count()));
    Ok(Got { raw: Raw { names: names.map(String::from).to_vec(), rows, delim: ',', history: vec![], unended: false }, notes, open })
}

/// Reads such a file by its first bytes.
pub(super) fn read(file: &std::path::Path, group: Option<&str>) -> Result<Got, String> {
    let bytes = quarter_report::read_file(file, crate::LARGEST_FILE).map_err(|e| e.to_string())?;
    match bytes.get(..4) {
        Some(b"TDSm") => tdms(&bytes, group),
        Some(b"TDSh") => Err("this is the index of a TDMS file, and the values are in the .tdms beside it".into()),
        Some([_, _, 0, 10]) if group.is_some() => Err("--group goes with TDMS, and this is STDF".into()),
        Some([_, _, 0, 10]) => stdf(&bytes),
        Some([0x1f, 0x8b, ..]) => Err("the file is packed with gzip. Unpack it first".into()),
        _ => Err("it is neither TDMS nor STDF".into()),
    }
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy testfile FILE.tdms|FILE.stdf [--group NAME] --to NEW.csv";
    let (set, plain) = flags(args, &["--group", "--to"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    crate::tidy_cli::free(Some(*to), file);
    let got = read(std::path::Path::new(file.as_str()), set.get("--group").copied()).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    crate::lists_out::write_new(std::path::Path::new(to), got.raw.write(None).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {} rows and {} columns: {}.", got.raw.rows.len(), got.raw.names.len(), got.raw.names.join(", "));
    got.notes.iter().for_each(|n| println!("note: {n}."));
    println!("note: this reader follows the published layout of the format. It was not yet tried on files of real test systems, so compare a few values with the program that wrote the file.");
    got.open.iter().for_each(|o| println!("Not checked: {o}."));
    if got.open.is_empty() { 0 } else { 5 }
}
