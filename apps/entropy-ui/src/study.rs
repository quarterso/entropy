//! The capability study in the side panel: what a subgroup is, and the boxes for the limits. The control chart, the capability
//! and the histogram all take their values here, so the window never shows two different Cpk for one column.

use entropy::capability::{Capability, Within};
use entropy::capstudy::{Shape, Study, ppm_words, study_with, used};
use entropy::capstudy_page::{Head, page};
use entropy::curves::{Ask, How};
use entropy::histogram::{Histogram, histogram, of_sheet};
use entropy::points_stay::{Marked, UNUSED, labels, named, values};
use entropy::sheet::{Sheet, short};
use entropy::study_kept::{Kept, Limits, key, mark, read, sensible, write};
use entropy::subgroups::{By, Taken, alike, take};
use gpui::{AnyElement, Context, Entity, SharedString, div, prelude::*, px, relative};
use quarter_kit::c;
use quarter_kit::input::{Input, InputEvent};
use quarter_shell::theme::Theme;
use std::path::{Path, PathBuf};

use crate::state::{Entropy, Show, Table, limits_of};

/// What a subgroup is, as it was chosen in the window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Sub {
    /// The column that is chosen under Compare groups. Without one the values are single readings.
    #[default]
    Groups,
    /// So many rows that follow each other. A typed text that is no whole number is 0, which gives an error and no single readings.
    Size(usize),
    /// The columns that are named alike (x1, x2, x3), with one subgroup in each row.
    Row,
}

/// What gave the subgroups, by its names: a column, or the columns across a row.
#[derive(Debug, Clone, PartialEq)]
pub enum Gave {
    Column(String),
    Row(Vec<String>),
}

/// The subgroups cannot be taken from the file any more, and no person has chosen others yet. Until then no answer is worked out from
/// them: single readings have other control limits and another Cpk, and could pass where the subgroups fail.
#[derive(Debug, Clone, PartialEq)]
pub struct Lost {
    pub gave: Gave,
    pub why: String,
}

/// Names in words. Of many columns the first and the last one are named, and how many they are.
fn listed(names: &[String]) -> String {
    match names {
        [first, .., last] if names.len() > 5 => format!("{first} to {last} ({} columns)", names.len()),
        all => all.join(", "),
    }
}

/// What gives the subgroups of a table, or gave them when the file does not have it any more. None: single readings, or so many rows.
pub(crate) fn gave(t: &Table) -> Option<Gave> {
    if let Some(l) = &t.lost {
        return Some(l.gave.clone());
    }
    let name = |i: usize| t.sheet.columns.get(i).map(|k| k.name.clone());
    match t.sub {
        Sub::Size(_) => None,
        // A column that is shown in another unit than the others belongs to them by the units of the file.
        Sub::Row => {
            let now = alike(&t.sheet, t.picked);
            let all = if now.is_empty() { t.source.as_ref().map(|s| alike(s, t.picked)).unwrap_or_default() } else { now };
            Some(all.into_iter().filter_map(name).collect::<Vec<String>>()).filter(|v| !v.is_empty()).map(Gave::Row)
        }
        Sub::Groups => t.groups.as_ref().map(|g| g.0).filter(|g| *g != t.picked).and_then(name).map(Gave::Column),
    }
}

/// Gives a table that was read again the subgroups of the old one, found by their names. What is not there any more is lost, and never
/// becomes single readings by itself. It is looked for again each time, so a heading that comes back gives them again.
pub(crate) fn subgroups_again(old: &Table, new: &mut Table) {
    new.waiting = old.waiting.clone();
    found_again(old, new);
    waiting_again(new);
}

fn found_again(old: &Table, new: &mut Table) {
    let Some(gave) = gave(old) else { return };
    match gave {
        Gave::Row(names) => across_again(new, names),
        Gave::Column(name) => {
            // The place that the tab found already, for two columns of one name. Subgroups that were lost come back only with a name that is there once.
            let named: Vec<usize> = (0..new.sheet.columns.len()).filter(|i| new.sheet.columns[*i].name == name).collect();
            let at = if old.lost.is_none() { new.groups.as_ref().map(|g| g.0) } else { named.first().copied().filter(|_| named.len() == 1) };
            let why = match at {
                Some(i) if i != new.picked => {
                    (new.sub, new.groups, new.lost) = (Sub::Groups, Some((i, None)), None);
                    return;
                }
                Some(_) => format!("the column {name} gave the subgroups, and it is the one that is shown now. Choose the subgroups again"),
                None if named.is_empty() => format!("the column {name} gave the subgroups, and it is not in the file any more. Choose the subgroups again"),
                None => format!("the column {name} gave the subgroups, and it is not sure any more which column that is. Choose the subgroups again"),
            };
            (new.sub, new.groups, new.lost) = (Sub::Groups, None, Some(Lost { gave: Gave::Column(name), why }));
        }
    }
}

/// Takes the subgroups across these columns, when they are the ones that are alike beside the column that is shown, no fewer and no more.
/// Otherwise they are lost: with one more column they are other subgroups, and a person has to say so.
fn across_again(t: &mut Table, names: Vec<String>) {
    let mut more: Vec<String> = alike(&t.sheet, t.picked).into_iter().map(|i| t.sheet.columns[i].name.clone()).collect();
    let mut all = true;
    // One for one, since a join can give two columns of one name.
    for n in &names {
        match more.iter().position(|m| m == n) {
            Some(i) => _ = more.remove(i),
            None => all = false,
        }
    }
    if all && more.is_empty() {
        (t.sub, t.lost) = (Sub::Row, None);
        return;
    }
    let why = if all {
        format!("the subgroups were taken across {}, and the row has {} in the same unit now too. Choose the subgroups again", listed(&names), listed(&more))
    } else {
        format!("the subgroups were taken across {}, and these are not all there in one unit any more. Choose the subgroups again", listed(&names))
    };
    (t.sub, t.lost) = (Sub::Groups, Some(Lost { gave: Gave::Row(names), why }));
}

/// A column is shown in another unit. `gave`: what gave the subgroups before. Columns across a row are all taken still, or they are lost: the
/// others that are in one unit never go on without it. When all are in one unit again they are not lost any more.
pub(crate) fn unit_shown(t: &mut Table, gave: Option<Gave>) {
    if let Some(Gave::Row(names)) = gave {
        across_again(t, names);
    }
}

/// The columns that wait count again when one of them is shown. A lost column of subgroups holds every column back already.
fn waiting_again(t: &mut Table) {
    let now = t.sheet.columns.get(t.picked).map(|k| k.name.clone()).unwrap_or_default();
    if t.lost.is_none()
        && let Some(i) = t.waiting.iter().position(|w| w.contains(&now))
    {
        let names = t.waiting.remove(i);
        across_again(t, names);
    }
}

/// The columns across a row that give the subgroups now, by their names.
pub(crate) fn row_names(t: &Table) -> Option<Vec<String>> {
    match gave(t) {
        Some(Gave::Row(names)) if t.lost.is_none() => Some(names),
        _ => None,
    }
}

/// Another column is shown than one of `names`, which gave the subgroups across a row. They wait until one of them is shown again. The new column
/// may have no columns beside it that are named alike.
pub(crate) fn row_left(t: &mut Table, names: Option<Vec<String>>) {
    if t.sub == Sub::Row {
        t.waiting.extend(names);
        if alike(&t.sheet, t.picked).is_empty() {
            t.sub = Sub::Groups;
        }
    }
}

/// Another column is shown. The columns across a row were subgroups of themselves and of no other column, so what was lost with them holds
/// back only them. It is kept for them, because a look at another column is no choice.
pub(crate) fn column_shown(t: &mut Table) {
    t.lost = match t.lost.take() {
        Some(Lost { gave: Gave::Row(names), .. }) => {
            t.waiting.push(names);
            None
        }
        other => other,
    };
    waiting_again(t);
}

impl Table {
    /// A person says what a subgroup is. Only this ends what was lost.
    pub(crate) fn choose(&mut self, to: Sub) {
        (self.sub, self.lost, self.waiting) = (to, None, vec![]);
    }
}

/// What the text in the box for the subgroup size means. An empty box ends only a size.
fn sized(text: &str, now: Sub) -> Sub {
    match text.trim() {
        "" if matches!(now, Sub::Size(_)) => Sub::Groups,
        "" => now,
        t => Sub::Size(t.parse().unwrap_or(0)),
    }
}

/// A limit in another unit without the last digits that only the multiplication made: 0.99 cm is 9.9 mm, and not 9.900000000000002.
fn tidy(v: f64) -> f64 {
    format!("{v:.11e}").parse().unwrap_or(v)
}

/// Where the studies are kept: beside the settings of Entropy. A test has a file of its own.
fn studies() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("entropy-studies-{}.json", std::process::id())));
    }
    Some(quarter_kit::settings::quarter_dir()?.join("Entropy").join("studies.json"))
}

/// What was typed for a column of a file before.
pub fn kept(file: Option<&Path>, sheet: &Sheet, column: usize) -> Kept {
    let found = || read(&studies()?, &key(file?, &sheet.table, &sheet.columns.get(column)?.name));
    found().unwrap_or_default()
}

/// What was typed for the picked column before: beside the settings for a file, and in its tab for a table that is none.
pub(crate) fn typed_before(t: &Table) -> Kept {
    match t.file() {
        Some(f) => kept(Some(f), &t.sheet, t.picked),
        None => t.sheet.columns.get(t.picked).and_then(|k| t.aside.get(&k.name)).cloned().unwrap_or_default(),
    }
}

/// The boxes of the study. They always show what was typed for the column in front.
pub struct Boxes {
    pub least: Entity<Input>,
    pub most: Entity<Input>,
    pub target: Entity<Input>,
    pub required: Entity<Input>,
    /// Why the rows without a value are left out.
    pub why: Entity<Input>,
    /// Why points beyond 3 sigma stay, and who looked at them.
    pub points_why: Entity<Input>,
    pub points_who: Entity<Input>,
    /// The rows that give the control limits.
    pub held: Entity<Input>,
    /// So many rows that follow each other are a subgroup.
    pub size: Entity<Input>,
}

impl Boxes {
    pub fn new(theme: &Theme, cx: &mut Context<Entropy>) -> Boxes {
        let mut one = |hint: &str| {
            let b = cx.new(|cx| Input::new(hint, theme.clone(), cx));
            cx.subscribe(&b, |s: &mut Entropy, _, e, cx| {
                if matches!(e, InputEvent::Changed) {
                    s.typed_in(cx);
                }
            })
            .detach();
            b
        };
        Boxes { least: one("Lower limit"), most: one("Upper limit"), target: one("Target"), required: one("1.33"), why: one("Why they are left out"), points_why: one("What was checked"), points_who: one("Name"), held: one("25, or 2026-12-14"), size: one("5") }
    }

    fn all(&self) -> [&Entity<Input>; 9] {
        [&self.least, &self.most, &self.target, &self.required, &self.why, &self.held, &self.points_why, &self.points_who, &self.size]
    }

    pub fn dress(&self, t: &Theme, cx: &mut Context<Entropy>) {
        for b in self.all() {
            let t = t.clone();
            b.update(cx, |i, _| i.theme = t);
        }
    }
}

impl Entropy {
    /// Puts what was typed for the column in front into the boxes, where it is not there already.
    pub(crate) fn fill_boxes(&mut self, cx: &mut Context<Self>) {
        let k = self.tables.get(self.front).map(|t| t.typed.clone()).unwrap_or_default();
        for (b, text) in self.boxes.all().into_iter().zip([&k.least, &k.most, &k.target, &k.required, &k.left_out, &k.held, &k.points_why, &k.points_who]) {
            if b.read(cx).text() != text.as_str() {
                b.update(cx, |b, cx| b.set(text, cx));
            }
        }
        // A text that means the size already stays as it was typed.
        let now = self.tables.get(self.front).map(|t| t.sub).unwrap_or_default();
        if sized(self.boxes.size.read(cx).text(), now) != now {
            let text = if let Sub::Size(n) = now { n.to_string() } else { String::new() };
            self.boxes.size.update(cx, |b, cx| b.set(&text, cx));
        }
    }

    /// Takes what stands in the boxes for the column in front, works everything out again and keeps it.
    fn typed_in(&mut self, cx: &mut Context<Self>) {
        let [least, most, target, required, left_out, held, points_why, points_who, size] = self.boxes.all().map(|b| b.read(cx).text().to_string());
        let Some(t) = self.tables.get_mut(self.front) else { return };
        let sub = sized(&size, t.sub);
        if sub != t.sub {
            t.choose(sub);
        }
        let now = t.sheet.columns.get(t.picked).map(|k| k.unit.clone()).unwrap_or_default();
        // The unit is the one of the first limit that is typed. While there is one, the others are in it too.
        let unit = if t.typed.has_limits() { t.typed.unit.clone() } else { now };
        // A reason is for the rows that are shown when it is typed, and for no others.
        let left_rows = if left_out == t.typed.left_out { t.typed.left_rows.clone() } else { take(&t.sheet, t.picked, &Self::by(t)).or_else(|_| take(&t.sheet, t.picked, &By::Single)).map(|x| x.left).unwrap_or_default() };
        let left_of = if left_out == t.typed.left_out { t.typed.left_of.clone() } else { Self::readings(t) };
        // Rows that are typed take the place of a file of limits.
        let held_file = if held == t.typed.held { t.typed.held_file.clone() } else { String::new() };
        // A reason for points beyond 3 sigma is for the ones that are shown when it is typed, and for no others.
        let (points, points_values) = match &t.study {
            Some(Ok(s)) if points_why != t.typed.points_why => (labels(&s.control), values(&s.control)),
            _ => (t.typed.points.clone(), t.typed.points_values.clone()),
        };
        let points_date = if (&points_why, &points_who) == (&t.typed.points_why, &t.typed.points_who) { t.typed.points_date.clone() } else { quarter_report::today() };
        t.typed = Kept { unit, least, most, target, required, left_out, left_rows, left_of, held, held_file, points_why, points_who, points, points_values, points_date, ..t.typed.clone() };
        self.keep_typed(cx);
        self.draw(cx);
        cx.notify();
    }

    /// Keeps what was typed, for a table that is a file.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get(self.front) else { return };
        let (Some(file), Some(k), Some(at)) = (t.file(), t.sheet.columns.get(t.picked), studies()) else { return };
        if let Err(e) = write(&at, &key(file, &t.sheet.table, &k.name), &t.typed) {
            self.say(format!("The limits were not kept: {e}"), false, cx);
        }
    }

    /// The limits and the target that were typed, in the unit on screen.
    pub(crate) fn typed_limits(t: &Table) -> Result<Limits, String> {
        let k = t.sheet.columns.get(t.picked).ok_or("There is no column")?;
        Self::limits_in(t, &k.unit)
    }

    /// The same in another unit of the column, such as the one that its file has.
    fn limits_in(t: &Table, unit: &str) -> Result<Limits, String> {
        if !t.typed.has_limits() || t.typed.unit == unit {
            return t.typed.limits(1.);
        }
        match (quarter_units::units(&t.typed.unit), quarter_units::units(unit)) {
            (Some(a), Some(b)) if a.1 == b.1 && a.1 != quarter_units::Kind::HEAT => t.typed.limits(a.0 / b.0),
            _ => {
                let said = |u: &str| if u.is_empty() { "no unit".to_string() } else { u.to_string() };
                Err(format!("the limits were typed in {} and the column is in {}, so they are not compared. Empty the lower limit, the upper limit and the target, then type them again", said(&t.typed.unit), said(unit)))
            }
        }
    }

    /// The smallest Cpk and Ppk that pass.
    pub(crate) fn required(t: &Table) -> Result<f64, String> {
        t.typed.required()
    }

    fn by(t: &Table) -> By {
        match t.sub {
            Sub::Size(n) => By::Size(n),
            Sub::Row => By::Row(alike(&t.sheet, t.picked)),
            Sub::Groups => t.groups.as_ref().map(|g| g.0).filter(|g| *g != t.picked).map_or(By::Single, By::Column),
        }
    }

    /// The mark of the readings of the picked column, and of those that are named like it, as the file has them: another unit on the screen
    /// makes no other readings of them.
    fn readings(t: &Table) -> String {
        let s = t.source.as_ref().unwrap_or(&t.sheet);
        let all = alike(s, t.picked);
        mark(s, if all.is_empty() { std::slice::from_ref(&t.picked) } else { &all })
    }

    /// The reason that was typed is for these rows of these readings. The next file under the same name can have a word in the same row, and
    /// nobody has looked at that one.
    fn meant(t: &Table, left: &str) -> bool {
        left == t.typed.left_rows && (left.is_empty() || t.typed.left_out.trim().is_empty() || t.typed.left_of == Self::readings(t))
    }

    /// The values of the picked column with their subgroups. A column that gives no subgroups is an error, and never single
    /// readings in its place.
    pub(crate) fn taken(t: &Table) -> Result<Taken, String> {
        if let Some(l) = &t.lost {
            return Err(l.why.clone());
        }
        let mut x = take(&t.sheet, t.picked, &Self::by(t))?;
        // Single readings have one way only, the moving range.
        if x.split.is_some() {
            x.within = Within::named(&t.typed.within)?;
        }
        // A reason that says nothing, or that was typed for other rows or readings, leaves the study Not checked.
        if Self::meant(t, &x.left) {
            let _ = x.leave_out(&t.typed.left_out);
        }
        Ok(x)
    }

    /// The picked column alone, for the mean, the test of normality and the histogram, which know no subgroups. A reason that was typed for
    /// the rows of the study counts for its rows too, so that the answers about one column agree.
    pub(crate) fn single(t: &Table) -> Result<Taken, String> {
        let mut one = take(&t.sheet, t.picked, &By::Single)?;
        if Self::meant(t, &one.left) {
            let _ = one.leave_out(&t.typed.left_out);
        } else if !one.left.is_empty() && let Ok(x) = Self::taken(t) && x.columns.contains(&t.picked) {
            one.excused = x.excused;
        }
        Ok(one)
    }

    /// The rows without a value that the answers on screen speak of: those of the study, or of the column alone when only its mean or its
    /// test of normality is shown.
    fn left_of(t: &Table) -> Result<Taken, String> {
        if t.control_on || t.cap_on || t.hist_on { Self::taken(t) } else { Self::single(t) }
    }

    /// The limits for the values that are taken: each one that is typed, and for the others what the checks of the file give.
    /// Columns that are taken together must have the same ones.
    pub(crate) fn limits_taken(t: &Table) -> Result<(Option<f64>, Option<f64>), String> {
        let k = t.sheet.columns.get(t.picked).ok_or("There is no column")?;
        let (least, most, target) = Self::typed_limits(t)?;
        let mut out = (least, most);
        if least.is_none() || most.is_none() {
            let first = limits_of(t, k)?;
            if let By::Row(all) = Self::by(t) {
                for i in all {
                    if limits_of(t, &t.sheet.columns[i])? != first {
                        return Err(format!("{} and {} have different limits in checks.toml, so they are not one measurement", k.name, t.sheet.columns[i].name));
                    }
                }
            }
            out = (least.or(first.0), most.or(first.1));
        }
        sensible((out.0, out.1, target))?;
        Ok(out)
    }

    /// Where the limits come from, for the page and the window. None without a limit.
    pub(crate) fn limits_said(t: &Table) -> Option<String> {
        let (least, most) = Self::limits_taken(t).ok()?;
        let typed = Self::typed_limits(t).ok()?;
        let unit = t.sheet.columns.get(t.picked).map(|k| k.unit.clone()).filter(|u| !u.is_empty()).map(|u| format!(" {u}")).unwrap_or_default();
        let from = |typed: bool| if typed { "typed" } else { "from checks.toml" };
        let mut all = vec![];
        if let Some(v) = least {
            all.push(format!("lower limit {}{unit} ({})", short(v), from(typed.0.is_some())));
        }
        if let Some(v) = most {
            all.push(format!("upper limit {}{unit} ({})", short(v), from(typed.1.is_some())));
        }
        if let Some(v) = typed.2 {
            all.push(format!("target {}{unit} (typed)", short(v)));
        }
        (least.is_some() || most.is_some()).then(|| all.join(", "))
    }

    /// The histogram of the values that are taken, with the limits and the Cp and Cpk of the capability.
    pub(crate) fn hist_of(t: &Table) -> Result<Histogram, String> {
        let k = t.sheet.columns.get(t.picked).ok_or("There is no column")?;
        // Limits that cannot be taken leave the picture without them, and the reason is said under it.
        let (least, most, why) = match Self::limits_taken(t) {
            Ok((least, most)) => (least, most, None),
            Err(why) => (None, None, Some(why)),
        };
        let taken = Self::taken(t);
        let mut h = match &taken {
            Ok(Taken { across: Some(a), columns, .. }) => {
                let mut h = histogram(&a.values, a.odd, t.hist_bins, least, most)?;
                if h.has_limits() {
                    h.dropped += h.empty;
                }
                // Lines that are gone leave a value outside a limit outside, and are said with limits and without, as in `of_sheet`.
                let names: Vec<&str> = columns.iter().filter_map(|i| t.sheet.columns.get(*i)).map(|k| k.name.as_str()).collect();
                if let Some(w) = t.sheet.gap_words(&names).or_else(|| t.sheet.doubt_words(&names)) {
                    h.dropped += 1;
                    h.gaps.push(w);
                }
                // In a changed table or in different units nothing is judged.
                let mixed = || columns.iter().filter_map(|i| t.sheet.columns.get(*i)).find_map(|k| t.sheet.mixed_units(k));
                if let Some(why) = t.sheet.changed_words().or_else(mixed) {
                    h.hold(why);
                }
                h
            }
            _ => of_sheet(&t.sheet, k, t.hist_bins, least, most)?,
        };
        match &taken {
            Ok(x) if x.across.is_some() => h.leave_out(x),
            _ => h.leave_out(&Self::single(t)?),
        }
        if least.is_some() && most.is_some() && h.held.is_none() && Self::by(t) != By::Single {
            match taken.and_then(|x| x.capability(least, most)) {
                Ok(c) => {
                    (h.cp, h.cpk) = (c.cp, c.cpk);
                    if c.no_subgroup > 0 {
                        h.notes.push(format!("Cp and Cpk are worked out without {}.", if c.no_subgroup == 1 { "1 row that has a value and no subgroup".to_string() } else { format!("{} rows that have a value and no subgroup", c.no_subgroup) }));
                    }
                }
                Err(e) => {
                    (h.cp, h.cpk) = (None, None);
                    h.notes.push(format!("Cp and Cpk were not worked out: {e}."));
                }
            }
        }
        // The picture is of the picked column alone then, and nothing is judged on it.
        if let Some(l) = &t.lost {
            if h.has_limits() {
                h.hold(l.why.clone());
            } else {
                h.notes.push(format!("Not checked: {}.", l.why));
            }
        }
        if let Some(old) = &t.behind.old {
            h.hold(old.clone());
        }
        h.notes.extend(why.map(|w| format!("Not checked: {w}.")));
        Ok(h)
    }

    /// The whole capability study of the values that are taken.
    pub(crate) fn study_of(t: &Table) -> Result<Study, String> {
        let mut x = Self::taken(t)?;
        Self::whole(t, &x.columns)?;
        // The study compares the points and their values, so a reason that was typed for different ones does not count.
        x.signed = t.typed.signed();
        let (least, most) = Self::limits_taken(t)?;
        let shape = match Ask::named(&t.typed.curve)? {
            None => None,
            Some(ask) => match &t.found {
                Some((v, a, Some(found))) if *a == ask && *v == used(&x) => Some(Shape { found: found.clone(), how: How::named(&t.typed.how)? }),
                _ => return Err("the curve is being fitted and tested, and the answer comes in a moment".into()),
            },
        };
        study_with(&x, least, most, Self::typed_limits(t)?.2, Self::required(t)?, shape.as_ref())
    }

    /// The values and the curve that have to be fitted for the study on screen. None when nothing is missing.
    pub(crate) fn curve_wanted(t: &Table) -> Option<(Vec<f64>, Ask)> {
        if t.study.is_none() {
            return None;
        }
        let ask = Ask::named(&t.typed.curve).ok()??;
        let v = used(&Self::taken(t).ok()?);
        (!t.found.as_ref().is_some_and(|f| f.0 == v && f.1 == ask)).then_some((v, ask))
    }

    /// The curve for values that are not normal, and the method for its Pp and Ppk. Shown under Capability.
    pub(crate) fn curve_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text).into_any_element();
        let chip = |id: &'static str, name: &'static str, on: bool, set: fn(&mut Kept, &str), to: &'static str| {
            quarter_kit::pieces::chip(t, SharedString::from(id), name, on).debug_selector(move || id.to_string()).on_click(cx.listener(move |s, _, _, cx| {
                s.change(cx, |t| set(&mut t.typed, to));
                s.keep_typed(cx);
            }))
        };
        let now = d.typed.curve.as_str();
        let mut out = vec![
            label("Curve of the values. Take another one than the normal curve for a size that is skewed by nature, such as flatness or runout.".into()),
            div().flex().flex_wrap().gap_1p5().children([("curve-normal", "Normal", ""), ("curve-closest", "Closest that fits", "closest"), ("curve-lognormal", "Lognormal", "lognormal"), ("curve-exponential", "Exponential", "exponential"), ("curve-weibull", "Weibull", "weibull")].map(|(id, name, to)| chip(id, name, now == to, |k, v| k.curve = v.to_string(), to))).into_any_element(),
        ];
        if !now.is_empty() {
            let how = How::named(&d.typed.how).unwrap_or_default();
            out.push(label("Method for Pp and Ppk of a fitted curve".into()));
            out.push(div().flex().flex_wrap().gap_1p5().children([("how-percentile", "Percentile (ISO 22514-2)", "", How::Percentile), ("how-zscore", "Z-score", "zscore", How::ZScore)].map(|(id, name, to, is)| chip(id, name, how == is, |k, v| k.how = v.to_string(), to))).into_any_element());
            out.push(label(entropy::curves::WHEN.to_string()));
        }
        out
    }

    /// The probability plot of the study: a dot for each value, and the line on which values of the curve lie.
    fn plot_of(&self, s: &Study) -> AnyElement {
        let t = &self.theme;
        let all = s.plot();
        let step = all.len().div_ceil(300).max(1);
        let dots: Vec<(f64, f64)> = all.iter().enumerate().filter(|(i, _)| i % step == 0 || i + 1 == all.len()).map(|x| *x.1).collect();
        let (lo, hi) = dots.iter().flat_map(|d| [d.0, d.1]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let at = |v: f64| relative(if hi > lo { ((v - lo) / (hi - lo)) as f32 * 0.92 + 0.03 } else { 0.5 });
        let mut plot = div().relative().h(px(160.)).rounded(px(12.)).bg(c(t.surface_sunken)).debug_selector(|| "study-plot".into());
        for i in 0..=60 {
            let v = lo + (hi - lo) * f64::from(i) / 60.;
            plot = plot.child(div().absolute().size(px(1.5)).left(at(v)).bottom(at(v)).bg(c(t.ink_3)));
        }
        for (a, b) in dots {
            plot = plot.child(div().absolute().size(px(4.)).rounded_full().left(at(a)).bottom(at(b)).bg(c(t.action)));
        }
        plot.into_any_element()
    }

    /// PASS, FAIL or Not checked for the capability, and the whole sentence. The window, the report and the page of the study say
    /// the same.
    pub(crate) fn cap_said(t: &Table, cap: &Capability, required: f64) -> (&'static str, String) {
        match &t.study {
            Some(Ok(s)) => (s.word, s.said.clone()),
            Some(Err(e)) => ("Not checked", format!("Not checked: {e}.")),
            None => {
                let j = cap.judge(required);
                (j.word(), j.words(required))
            }
        }
    }

    /// What the study says beside the indices, and the button that saves its page.
    pub(crate) fn study_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let Some(Ok(s)) = &d.study else { return vec![] };
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text).into_any_element();
        let mut out = vec![label(s.stable_words()), label(s.normal_words())];
        out.push(self.plot_of(s));
        out.push(label(format!("Probability plot against the {} curve. Values that follow it are on the dotted line.", s.curve.as_ref().map_or("normal", |c| c.held.family.name()))));
        out.extend(s.curve_words().into_iter().filter(|w| w != entropy::curves::WHEN).map(label));
        // With a fitted curve there are no confidence limits, and its indices stand in the words above.
        out.extend(s.indices.iter().filter(|i| i.limits.is_some()).map(|i| label(i.words())));
        out.push(label(format!("Parts per million seen: {}", ppm_words(&s.seen))));
        if let Some(b) = &s.overall {
            out.push(label(format!("Expected of a stable process that follows this curve: {}", ppm_words(b))));
        }
        if s.curve.is_some() {
            out.push(label("The indices in the box below are those of a normal curve. They are not judged.".into()));
        }
        out.push(div().flex().child(quarter_kit::button(t, "save-study", "Save study…", Some("file-text"), quarter_kit::Kind::Quiet, cx.listener(|s, _, _, cx| s.save_study(cx))).debug_selector(|| "save-study".into())).into_any_element());
        out
    }

    /// Writes the page of the study: the one to print, sign and hand in.
    pub(crate) fn save_study(&mut self, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(t) = self.tables.get_mut(self.front) else { return };
        Self::judge(t, Show::Plot);
        let mut basis = t.behind.basis();
        let made = match &t.study {
            Some(Ok(s)) => {
                let head = Head {
                    file: t.name.clone(),
                    sha256: t.hash.clone().unwrap_or_default(),
                    limits: Self::limits_said(t).unwrap_or_default(),
                    date: quarter_report::today(),
                    made_by: format!("Entropy {}", env!("CARGO_PKG_VERSION")),
                    ..Default::default()
                };
                Ok((page(s, &head), s.name.clone()))
            }
            Some(Err(e)) => Err(format!("Not saved: {e}.")),
            None => Err("Switch on Capability first.".to_string()),
        };
        let folder = t.file().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let (text, column) = match made {
            Ok(x) => x,
            Err(why) => return self.say(why, false, cx),
        };
        let plain: String = column.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let dir = quarter_kit::save::dir(Some(&folder));
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{plain}-study.html")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            // The dialog asked only about the name that was typed.
            let to = quarter_kit::save::with_extension(p.clone(), "html");
            quarter_kit::save::used(&to);
            this.update(cx, |s, cx| {
                if to != p && to.exists() {
                    return s.say(format!("{} already exists. Select it in the dialog to replace it.", crate::state::name_of(&to)), false, cx);
                }
                if let Some(why) = crate::sql::not_over(&to, &s.open_files()).or_else(|| basis.moved()) {
                    return s.say(format!("Not saved: {why}."), false, cx);
                }
                match quarter_link::whole(&to, text) {
                    Ok(()) => s.say(format!("Study saved in {}.", to.display()), true, cx),
                    Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// The boxes for the limits, the target and the required index: shown when a capability, a histogram or a mean asks for them.
    pub(crate) fn limits_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        if !(d.cap_on || d.hist_on || d.mean_on) {
            return vec![];
        }
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text).into_any_element();
        let unit = if d.typed.has_limits() { d.typed.unit.clone() } else { d.sheet.columns.get(d.picked).map(|k| k.unit.clone()).unwrap_or_default() };
        let mut out = vec![
            div().pt_2().child(quarter_kit::small_title(t, "Limits")).into_any_element(),
            self.limit_box("Lower limit", "box-least", &self.boxes.least, &unit),
            self.limit_box("Upper limit", "box-most", &self.boxes.most, &unit),
            self.limit_box("Target", "box-target", &self.boxes.target, &unit),
            self.limit_box("Required index", "box-required", &self.boxes.required, ""),
        ];
        let now = Self::required(d).ok();
        out.push(div().flex().gap_1p5().children([("required-133", "1.33", 1.33), ("required-167", "1.67", 1.67)].map(|(id, text, v)| {
            quarter_kit::pieces::chip(t, SharedString::from(id), text, now == Some(v)).debug_selector(move || id.to_string()).on_click(cx.listener(move |s, _, _, cx| {
                s.change(cx, |t| t.typed.required = text.to_string());
                s.keep_typed(cx);
            }))
        })).into_any_element());
        match Self::typed_limits(d).and_then(|_| Self::limits_taken(d)).and_then(|_| Self::required(d)) {
            Err(e) => out.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("Not checked: {e}.")).into_any_element()),
            Ok(_) => out.push(label(Self::limits_said(d).map_or("No limit yet.".to_string(), |w| format!("Used: {w}.")))),
        }
        out.push(label(Self::kept_words(d).into()));
        out.extend(self.keep_section(d, d.cap_on || d.hist_on, cx));
        out
    }

    /// Where the limits that are typed are kept, and the way to a check for a table that has no button for it.
    fn kept_words(d: &Table) -> &'static str {
        if d.path.is_some() {
            "Kept on this computer for this file and column. An empty box takes the limit from checks.toml, if there is one."
        } else if d.book.is_some() {
            "Kept on this computer for this sheet and column. Only the first sheet of a workbook takes limits from checks.toml here. To keep a check for this sheet, save it with Export table as CSV, open that file and type the limits there."
        } else {
            "This table is no file of its own, so the limits are kept until its tab is closed. To keep a check, save the table with Export table as CSV, open that file and type the limits there."
        }
    }

    /// A box with its name before it.
    fn limit_box(&self, name: &'static str, id: &'static str, b: &Entity<Input>, unit: &str) -> AnyElement {
        let t = &self.theme;
        div().flex().items_center().gap_2().child(div().flex_none().w(px(104.)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(name)).child(quarter_kit::pieces::field(t, b.clone(), unit, false).debug_selector(move || id.to_string())).into_any_element()
    }

    /// The columns whose limits are kept in the file of checks: all that are one measurement across a row, and otherwise the picked one.
    fn kept_for(t: &Table, across: bool) -> Vec<usize> {
        let row = if across && t.sub == Sub::Row { alike(&t.sheet, t.picked) } else { vec![] };
        if row.is_empty() { vec![t.picked] } else { row }
    }

    fn names_of(t: &Table, columns: &[usize]) -> String {
        listed(&columns.iter().filter_map(|i| t.sheet.columns.get(*i)).map(|k| k.name.clone()).collect::<Vec<String>>())
    }

    /// The button that writes the limits of the column into the file of checks. Only a tab that stands for its file has it. `across`: the
    /// answers beside it hold the columns across a row against these limits, so all of them get the limits.
    fn keep_section(&self, d: &Table, across: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let Some(file) = &d.path else { return vec![] };
        let to = match &d.checked_by {
            Some(Ok((at, _))) => at.display().to_string(),
            _ => format!("checks.toml beside {}", crate::state::name_of(file)),
        };
        vec![
            div().flex().child(quarter_kit::button(t, "keep-limits", "Keep in checks.toml", Some("shield-check"), quarter_kit::Kind::Quiet, cx.listener(move |s, _, _, cx| s.keep_limits(across, cx))).debug_selector(|| "keep-limits".into())).into_any_element(),
            div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(format!("Writes the lower and the upper limit of {} into {to}. Every later file of this kind is then checked when it is opened, here and by entropy check.", Self::names_of(d, &Self::kept_for(d, across)))).into_any_element(),
        ]
    }

    /// The boxes for the lower and the upper limit under Checks, for a column of numbers whose limits are not asked for above.
    pub(crate) fn checks_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(k) = d.sheet.columns.get(d.picked).filter(|k| d.path.is_some() && k.numbers().is_some() && !k.dates) else { return vec![] };
        if self.show == Show::Plot && d.over != Some(d.picked) && (d.cap_on || d.hist_on || d.mean_on) {
            return vec![];
        }
        let t = &self.theme;
        let unit = if d.typed.has_limits() { &d.typed.unit } else { &k.unit };
        let mut out = vec![
            div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(format!("Limits for {}", k.name)).into_any_element(),
            self.limit_box("Lower limit", "box-least", &self.boxes.least, unit),
            self.limit_box("Upper limit", "box-most", &self.boxes.most, unit),
        ];
        out.extend(Self::typed_limits(d).err().map(|e| div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("Not checked: {e}.")).into_any_element()));
        out.extend(self.keep_section(d, false, cx));
        out
    }

    /// Writes the limits that were typed for the picked column into the checks of its file, and runs the checks. `across`: for every column
    /// that is taken together with it across a row.
    pub(crate) fn keep_limits(&mut self, across: bool, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(t) = self.table() else { return };
        let Some(file) = t.path.as_deref() else { return self.say("Checks are kept beside a file. Open a CSV or Excel file, then type its limits.", false, cx) };
        if t.check.is_some() {
            return self.say("The checks are being run. Press the button again when their answer is there.", false, cx);
        }
        // The checks are of the file, so the limits are written in its units.
        let s = t.source.as_ref().unwrap_or(&t.sheet);
        let columns = Self::kept_for(t, across);
        let names = Self::names_of(t, &columns);
        let limit = |i: &usize| -> Result<(usize, Option<f64>, Option<f64>), String> {
            let k = s.columns.get(*i).ok_or("there is no column")?;
            let (least, most, _) = Self::limits_in(t, &k.unit)?;
            let [least, most] = [least, most].map(|v| if t.typed.unit == k.unit { v } else { v.map(tidy) });
            Ok((*i, least, most))
        };
        let kept = match &t.behind.old {
            Some(why) => Err(why.clone()),
            None => columns.iter().map(limit).collect::<Result<Vec<_>, String>>().and_then(|all| entropy::rule_edit::keep_all(file, s, &all, &t.checked_by)),
        };
        // Also when it failed: then somebody else may have changed them.
        self.check_files(cx);
        match kept {
            Ok(p) => self.say(format!("Kept in {} for files named \"{}\": the limits of {names}.", p.at.display(), p.files), true, cx),
            Err(e) => self.say(format!("Not kept: {}.", e.trim_end_matches('.')), false, cx),
        }
    }

    /// The rows that have no value, and the box for the reason why they are left out. Shown when there are any.
    pub(crate) fn left_section(&self, d: &Table) -> Vec<AnyElement> {
        let t = &self.theme;
        if !(d.control_on || d.cap_on || d.hist_on || d.mean_on || d.norm_on) {
            return vec![];
        }
        let Some(x) = Self::left_of(d).ok().filter(|x| !x.left.is_empty()) else { return vec![] };
        let words = match (&x.excused, d.typed.left_out.trim().is_empty()) {
            (Some(_), _) => "They are left out, and the page names them and the reason.".to_string(),
            (None, true) if x.few => format!("Up to 1 empty cell in {} readings does not hold back a PASS, and the page names the rows. Control limits that are held need a reason all the same. You can type it here.", entropy::leftout::ONE_IN),
            (None, true) if x.no_subgroup() > 0 => "Nothing is passed until these rows have a subgroup. Enter it in the file and open the file again, or type why the rows are left out.".to_string(),
            (None, true) => "Nothing is passed until you type why they are left out. A word such as OVER may be a reading that was out of range: then the part is bad, and it must not be left out.".to_string(),
            (None, false) if x.left != d.typed.left_rows => "This reason was typed for other rows. Type it again for these.".to_string(),
            (None, false) if !Self::meant(d, &x.left) => "This reason was typed for other readings. Look at these rows, then type it again.".to_string(),
            (None, false) => entropy::leftout::reason(&d.typed.left_out).err().unwrap_or_default(),
        };
        vec![
            div().pt_2().child(quarter_kit::small_title(t, "Rows left out")).into_any_element(),
            div().line_height(relative(1.4)).child(format!("Not used: {}.", x.left)).into_any_element(),
            div().flex().child(quarter_kit::pieces::field(t, self.boxes.why.clone(), "", false).debug_selector(|| "box-why".to_string())).into_any_element(),
            div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(if x.excuse().is_some() { t.ink_3 } else { t.changed_ink })).line_height(relative(1.4)).child(words).into_any_element(),
        ]
    }

    /// The points beyond 3 sigma of the study, and the boxes for the reason why they stay and for the name. Shown when there are any. Where
    /// the chart shows more than chance explains there are no boxes, because no reason changes the answer.
    pub(crate) fn points_section(&self, d: &Table) -> Vec<AnyElement> {
        let t = &self.theme;
        let Some(Ok(s)) = d.study.as_ref().filter(|_| d.cap_on) else { return vec![] };
        let label = |text: String, ink: &'static str| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(ink)).line_height(relative(1.4)).child(text).into_any_element();
        let title = || div().pt_2().child(quarter_kit::small_title(t, "Points beyond 3 sigma")).into_any_element();
        if s.marked == Marked::None {
            // A reason that is kept from an earlier file is not left unsaid.
            return if s.unused() { vec![title(), label(format!("{}{}", UNUSED[..1].to_uppercase(), &UNUSED[1..]), t.ink_3)] } else { vec![] };
        }
        let far: Vec<String> = s.far().iter().take(20).map(|f| format!("{}: {} {}, {}", f.point, f.chart, short(f.value), f.distance())).collect();
        let more = if s.far().len() > far.len() { format!(", and {} more", s.far().len() - far.len()) } else { String::new() };
        let mut out = vec![title(), div().line_height(relative(1.4)).child(format!("{}{more}.", far.join("; "))).into_any_element()];
        if let Marked::Refused(why) = &s.marked {
            out.push(label(format!("{why}. Find the cause first. No reason is accepted here."), t.changed_ink));
            return out;
        }
        let field = |b: &Entity<Input>, id: &'static str| div().flex().child(quarter_kit::pieces::field(t, b.clone(), "", false).debug_selector(move || id.to_string())).into_any_element();
        out.push(field(&self.boxes.points_why, "box-points-why"));
        out.push(field(&self.boxes.points_who, "box-points-who"));
        let (why, who) = (d.typed.points_why.trim().is_empty(), d.typed.points_who.trim().is_empty());
        out.push(match &s.marked {
            Marked::Stay if s.word == "PASS" => label("They stay, and the first line of the study gives the reason and the name.".into(), t.ink_3),
            // The PASS is held back by something else, or the index is too low.
            Marked::Stay => label("They stay, and the study gives the reason and the name.".into(), t.ink_3),
            Marked::Other(_) => label(format!("This reason was typed for different points or values. Look at {} and type the reason again.", named(&s.control)), t.changed_ink),
            _ if why && who => label("There is no PASS until a named person says why they stay. Look at the part, the gauge and the log. If you find a cause, remove it and measure again. If you find none, type what you checked and your name.".into(), t.changed_ink),
            _ => label("Type a few words on what was checked, and the name of the person who looked.".into(), t.changed_ink),
        });
        out
    }

    /// Where the control limits come from: all the rows, the first ones, or a file. Shown under the control chart.
    pub(crate) fn held_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text).into_any_element();
        let mut out = vec![
            label("Limits from the first rows. Type a number of rows, or a date for the rows before it. The rows after them are judged: PASS, FAIL or Not checked. Empty: the limits come from all rows, and nothing passes or fails.".into()),
            div().flex().child(quarter_kit::pieces::field(t, self.boxes.held.clone(), "", false).debug_selector(|| "box-held".to_string())).into_any_element(),
        ];
        if !d.typed.held_file.is_empty() {
            out.push(label(format!("Limits from the file {}.", d.typed.held_file)));
        }
        let mut row = div().flex().flex_wrap().gap_1p5().child(quarter_kit::button(t, "use-limits", "Use saved limits…", Some("file-text"), quarter_kit::Kind::Quiet, cx.listener(|s, _, _, cx| s.use_limits(cx))).debug_selector(|| "use-limits".into()));
        if !d.typed.held_file.is_empty() {
            row = row.child(quarter_kit::button(t, "drop-limits", "Stop using them", None, quarter_kit::Kind::Quiet, cx.listener(|s, _, _, cx| {
                s.change(cx, |t| t.typed.held_file = String::new());
                s.keep_typed(cx);
            })).debug_selector(|| "drop-limits".into()));
        } else if matches!(&d.control, Some(Ok(_))) {
            row = row.child(quarter_kit::button(t, "save-limits", "Save limits…", Some("file-text"), quarter_kit::Kind::Quiet, cx.listener(|s, _, _, cx| s.save_limits(cx))).debug_selector(|| "save-limits".into()));
        }
        out.push(row.into_any_element());
        out
    }

    /// Takes the control limits from a file that was saved before.
    pub(crate) fn use_limits(&mut self, cx: &mut Context<Self>) {
        let Some((asked, picked)) = self.tables.get(self.front).map(|t| (t.sheet.clone(), t.picked)) else { return };
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use limits".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(all))) = rx.await else { return };
            let Some(file) = all.into_iter().next() else { return };
            this.update(cx, |s, cx| {
                // Another tab or column may be in front by now, and these limits were asked for that one.
                if !s.tables.get(s.front).is_some_and(|t| std::sync::Arc::ptr_eq(&t.sheet, &asked) && t.picked == picked) {
                    return s.say("Not used: another table or column was chosen meanwhile.".to_string(), false, cx);
                }
                s.limits_from(&file, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Judges the column in front against the limits of this file.
    pub(crate) fn limits_from(&mut self, file: &Path, cx: &mut Context<Self>) {
        self.change(cx, |t| (t.typed.held, t.typed.held_file) = (String::new(), file.to_string_lossy().into_owned()));
        self.keep_typed(cx);
    }

    /// The control limits of the chart on screen, as the text of a file.
    fn limits_text(t: &Table) -> Result<(String, String), String> {
        let Some(Ok(k)) = &t.control else { return Err("there is no control chart".into()) };
        let x = Self::taken(t)?;
        x.only_readings()?;
        if let Some(why) = t.sheet.changed_words() {
            return Err(why);
        }
        let saved = entropy::held::Saved::of(k, &x, &t.name, t.hash.as_deref().unwrap_or_default(), &quarter_report::today())?;
        Ok((saved.text(), x.name))
    }

    /// Writes the control limits to a file, for the readings of another day.
    pub(crate) fn save_limits(&mut self, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let Some(t) = self.tables.get(self.front) else { return };
        let folder = t.file().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let mut basis = t.behind.basis();
        let (text, column) = match Self::limits_text(t) {
            Ok(x) => x,
            Err(why) => return self.say(format!("Not saved: {why}."), false, cx),
        };
        let plain: String = column.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let dir = quarter_kit::save::dir(Some(&folder));
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{plain}-limits.json")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            // The dialog asked only about the name that was typed.
            let to = quarter_kit::save::with_extension(p.clone(), "json");
            quarter_kit::save::used(&to);
            this.update(cx, |s, cx| {
                if to != p && to.exists() {
                    return s.say(format!("{} already exists. Select it in the dialog to replace it.", crate::state::name_of(&to)), false, cx);
                }
                if let Some(why) = crate::sql::not_over(&to, &s.open_files()).or_else(|| basis.moved()) {
                    return s.say(format!("Not saved: {why}."), false, cx);
                }
                match quarter_link::whole(&to, text) {
                    Ok(()) => s.say(format!("Limits saved in {}.", to.display()), true, cx),
                    Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// What a subgroup is: shown when a control chart, a capability or a histogram is on, because each of them asks.
    pub(crate) fn subgroup_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        if !(d.control_on || d.cap_on || d.hist_on) {
            return vec![];
        }
        let chip = |id: &'static str, name: String, on: bool, to: Sub| {
            quarter_kit::pieces::chip(t, SharedString::from(id), name, on).debug_selector(move || id.to_string()).on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.choose(to))))
        };
        let group = d.groups.as_ref().map(|g| g.0).filter(|g| *g != d.picked).and_then(|g| d.sheet.columns.get(g));
        let mut chips = vec![chip("sub-groups", group.map_or("Single readings".to_string(), |g| format!("By {}", g.name)), d.sub == Sub::Groups && d.lost.is_none(), Sub::Groups)];
        for (id, n) in [("sub-2", 2), ("sub-3", 3), ("sub-4", 4), ("sub-5", 5), ("sub-10", 10)] {
            chips.push(chip(id, format!("Every {n} rows"), d.sub == Sub::Size(n), Sub::Size(n)));
        }
        let row = alike(&d.sheet, d.picked);
        if let (Some(a), Some(b)) = (row.first(), row.last()) {
            chips.push(chip("sub-row", format!("Across {} to {} ({} columns)", d.sheet.columns[*a].name, d.sheet.columns[*b].name, row.len()), d.sub == Sub::Row, Sub::Row));
        }
        let mut out = vec![
            div().pt_2().child(quarter_kit::small_title(t, "Subgroups")).into_any_element(),
            div().flex().flex_wrap().gap_1p5().children(chips).into_any_element(),
            div().flex().items_center().gap_2().child(div().flex_none().w(px(104.)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child("Subgroup size")).child(quarter_kit::pieces::field(t, self.boxes.size.clone(), "rows", false).debug_selector(|| "box-size".to_string())).into_any_element(),
            div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Parts made together, one after the other. The spread within them gives the control limits, Cp and Cpk. To take them from a column, choose it under Compare groups.").into_any_element(),
        ];
        if let Some(l) = &d.lost {
            out.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("Not checked: {}.", l.why)).into_any_element());
        }
        if Self::by(d) != By::Single {
            let now = Within::named(&d.typed.within).unwrap_or_default();
            out.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child("Spread within subgroups from").into_any_element());
            out.push(div().flex().flex_wrap().gap_1p5().children([("within-pooled", "Pooled SD", "", Within::Usual), ("within-rbar", "R-bar", "rbar", Within::RangeBar), ("within-sbar", "S-bar", "sbar", Within::SdBar)].map(|(id, words, kept, how)| {
                quarter_kit::pieces::chip(t, SharedString::from(id), words, now == how).debug_selector(move || id.to_string()).on_click(cx.listener(move |s, _, _, cx| {
                    s.change(cx, |t| t.typed.within = kept.to_string());
                    s.keep_typed(cx);
                }))
            })).into_any_element());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charts::tests::click;

    /// The 21 samples of 5 part gaps of the SAS/QC example: https://support.sas.com/documentation/onlinedoc/qc/ex_code/132/shwxex4.html
    const GAPS: [[u32; 5]; 21] = [
        [255, 270, 268, 290, 267], [260, 240, 265, 262, 263], [238, 236, 260, 250, 256], [260, 242, 281, 254, 263], [268, 260, 279, 289, 269], [270, 249, 265, 253, 263], [280, 260, 256, 256, 243],
        [229, 266, 250, 243, 252], [250, 270, 245, 273, 262], [248, 258, 247, 266, 256], [280, 251, 252, 270, 287], [245, 253, 243, 279, 245], [268, 260, 289, 275, 273], [264, 286, 275, 271, 279],
        [271, 257, 263, 247, 247], [291, 250, 273, 265, 266], [228, 253, 240, 260, 264], [270, 260, 269, 245, 276], [259, 257, 246, 271, 257], [252, 244, 230, 266, 248], [254, 251, 239, 233, 263],
    ];

    fn open<'a>(name: &str, text: &str, cx: &'a mut gpui::TestAppContext) -> (std::path::PathBuf, gpui::Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-study-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("gaps.csv");
        std::fs::write(&f, text).unwrap();
        std::fs::write(dir.join("checks.toml"), "[[table]]\nfiles = \"gaps.csv\"\n[table.column.gap]\nleast = 240\nmost = 270\n").unwrap();
        let (s, cx) = cx.add_window_view(move |window, cx| Entropy::new(vec![f], window, cx));
        cx.run_until_parked();
        (dir, s, cx)
    }

    fn long() -> String {
        std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |v| format!("{},{v}\n", i + 1)))).collect()
    }

    /// Samples numbered 1 to 21 are subgroups in the window: Cp 0.40935 and Cpk 0.28200 (worked out by hand from the pooled
    /// deviation, 12.21454), in the capability and in the histogram. As single readings Cp was 0.369, with only a note.
    #[gpui::test]
    fn numbered_samples_are_subgroups_in_the_window(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = open("numbers", &long(), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on, t.control_on) = (1, true, true, true));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-4, "{a:?} {b}");
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let (cap, hist, control) = (t.cap.as_ref().unwrap().as_ref().unwrap(), t.hist.as_ref().unwrap().as_ref().unwrap(), t.control.as_ref().unwrap().as_ref().unwrap());
            near(cap.cp, 0.40935);
            near(cap.cpk, 0.28200);
            assert_eq!((hist.cp, hist.cpk), (cap.cp, cap.cpk), "one column, one Cpk");
            assert_eq!(control.points.len(), 21);
            assert_eq!(cap.judge(1.33).word(), "FAIL");
        });
        // By the average range Cpk is the published 0.26288 (within 1e-4), in the capability, the histogram and the chart.
        click("within-rbar", cx);
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let cap = t.cap.as_ref().unwrap().as_ref().unwrap();
            near(cap.cpk, 0.26288);
            assert_eq!(t.hist.as_ref().unwrap().as_ref().unwrap().cpk, cap.cpk);
            assert_eq!(t.control.as_ref().unwrap().as_ref().unwrap().sigma, cap.within);
            assert!(cap.notes.iter().any(|n| n.contains("R-bar")), "{:?}", cap.notes);
        });
        click("within-pooled", cx);
        // Every 5 rows are the same subgroups in this file, and give the same numbers.
        s.update(cx, |s, cx| s.change(cx, |t| t.sub = Sub::Size(5)));
        s.read_with(cx, |s, _| near(s.tables[0].cap.as_ref().unwrap().as_ref().unwrap().cpk, 0.28200));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A column that hardly repeats names no subgroups. The window says so, and shows no Cpk of single readings in its place.
    #[gpui::test]
    fn a_measurement_as_subgroups_gives_no_index(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("id,gap\n".to_string()).chain(GAPS.iter().flatten().enumerate().map(|(i, v)| format!("{},{v}\n", i + 1))).collect();
        let (dir, s, cx) = open("measured", &text, cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on) = (1, true, true));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            assert!(t.cap.as_ref().unwrap().as_ref().unwrap_err().contains("hardly repeat"));
            assert_eq!(t.hist.as_ref().unwrap().as_ref().unwrap().cpk, None);
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The same samples with one in each row, in five columns.
    #[gpui::test]
    fn samples_across_a_row_are_subgroups_in_the_window(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("sample,g1,g2,g3,g4,g5\n".to_string()).chain(GAPS.iter().enumerate().map(|(i, g)| format!("{},{},{},{},{},{}\n", i + 1, g[0], g[1], g[2], g[3], g[4]))).collect();
        let (dir, s, cx) = open("across", &text, cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.sub, t.control_on) = (1, Sub::Row, true)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("sub-row").is_some(), "the choice is drawn");
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let control = t.control.as_ref().unwrap().as_ref().unwrap();
            assert_eq!((control.points.len(), control.points[2].row), (21, 3));
            assert!((control.sigma - 12.21454).abs() < 1e-4, "{}", control.sigma);
            near(Entropy::cap_with(t, Some(240.), Some(270.)).unwrap().cpk.unwrap(), 0.28200);
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The limits beside an answer across a row are of every column in it. x1 alone got them, and x5 went unchecked in the next file.
    #[gpui::test]
    fn limits_across_a_row_are_kept_for_every_column(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("sample,g1,g2,g3,g4,g5\n".to_string()).chain(GAPS.iter().enumerate().map(|(i, g)| format!("{},{},{},{},{},{}\n", i + 1, g[0], g[1], g[2], g[3], g[4]))).collect();
        let (dir, s, cx) = open("keep-across", &text, cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.sub, t.hist_on) = (1, Sub::Row, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("200".into(), "300".into()));
        });
        cx.run_until_parked();
        click("keep-limits", cx);
        let rules = || entropy::rules::Rules::read(&std::fs::read_to_string(dir.join("checks.toml")).unwrap()).unwrap().tables.remove(0).column;
        let all = rules();
        assert!(["g1", "g2", "g3", "g4", "g5"].iter().all(|n| all.get(*n).is_some_and(|r| (r.least, r.most) == (Some(200.), Some(300.)))), "{all:?}");
        s.read_with(cx, |s, _| {
            assert!(s.notice.as_ref().is_some_and(|n| n.1 && n.0.starts_with("Kept in") && n.0.contains("the limits of g1, g2, g3, g4, g5.")), "{:?}", s.notice);
        });
        // As single readings the limits are of the picked column, and only it gets them.
        s.update(cx, |s, cx| s.change(cx, |t| (t.sub, t.typed.most) = (Sub::Groups, "310".into())));
        cx.run_until_parked();
        click("keep-limits", cx);
        let all = rules();
        assert_eq!(["g1", "g2", "g5"].map(|n| all.get(n).and_then(|r| r.most)), [Some(310.), Some(300.), Some(300.)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The export of the next minute has another heading over the lots. The Cpk by lot became one of single readings without a word.
    #[gpui::test]
    fn a_lost_column_of_subgroups_is_chosen_again_by_a_person(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = open("lost", &long(), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on) = (1, true, true));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        let cpk = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.tables[0].cap.as_ref().unwrap().as_ref().map(|c| c.cpk.unwrap()).map_err(String::clone));
        near(cpk(cx).unwrap(), 0.28200);
        let again = |text: String, cx: &mut gpui::VisualTestContext| {
            std::fs::write(dir.join("gaps.csv"), text).unwrap();
            s.update(cx, |s, cx| s.look_at_files(true, cx));
            cx.run_until_parked();
        };
        again(long().replace("sample,gap", "sample_no,gap"), cx);
        assert_eq!(cpk(cx).unwrap_err(), "the column sample gave the subgroups, and it is not in the file any more. Choose the subgroups again");
        s.read_with(cx, |s, _| {
            assert!(s.notice.as_ref().is_some_and(|n| !n.1 && n.0.contains("Not checked: the column sample gave the subgroups")), "{:?}", s.notice);
            assert_eq!(s.tables[0].hist.as_ref().unwrap().as_ref().unwrap().cpk, None);
        });
        // The heading is back, and so are its subgroups.
        again(long(), cx);
        near(cpk(cx).unwrap(), 0.28200);
        // It goes once more, and a person takes every 5 rows, which are the same samples.
        again(long().replace("sample,gap", "sample_no,gap"), cx);
        assert!(cpk(cx).is_err());
        click("sub-5", cx);
        near(cpk(cx).unwrap(), 0.28200);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A list with one column that is sorted: it became the x-axis by itself, and there was no way to its Cpk.
    #[gpui::test]
    fn a_sorted_column_can_be_taken_off_the_x_axis(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("gap\n".to_string()).chain((0..30).map(|i| format!("{}\n", 245 + i / 2))).collect();
        let (dir, s, cx) = open("axis", &text, cx);
        assert_eq!(s.read_with(cx, |s, _| (s.tables[0].over, s.tables[0].picked)), (Some(0), 0));
        click("over-none", cx);
        s.update(cx, |s, cx| s.change(cx, |t| t.cap_on = true));
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            assert!(t.over.is_none() && t.drawn == [0] && s.show == Show::Plot);
            assert!(t.cap.as_ref().is_some_and(|c| c.as_ref().is_ok_and(|c| c.cpk.is_some())), "{:?}", t.cap);
        });
        assert!(cx.debug_bounds("keep-limits").is_some() && cx.debug_bounds("over-none").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The readings are on the second sheet of a workbook, which has no button for a check. The words beside the limits say the way, and it
    /// works.
    #[gpui::test]
    fn a_later_sheet_says_the_way_to_a_check(cx: &mut gpui::TestAppContext) {
        let dir = crate::first_open::dir("sheet-check");
        let (book, csv) = (dir.join("bench.xlsx"), dir.join("lot.csv"));
        crate::hunt_tests::sheets(&book, &[("one", &[1., 3., 2.]), ("two", &[10., 12., 11., 10.])]);
        let (s, cx) = crate::first_open::open(vec![book], cx);
        s.update(cx, |s, cx| {
            s.front = s.tables.iter().position(|t| t.sheet.table == "two").unwrap();
            s.draw(cx);
        });
        s.read_with(cx, |s, _| {
            let t = &s.tables[s.front];
            assert!(t.path.is_none() && Entropy::kept_words(t).contains("Export table as CSV"));
        });
        crate::first_open::export(&s, &csv, cx);
        s.update(cx, |s, cx| s.open(csv.clone(), cx));
        cx.run_until_parked();
        s.update(cx, |s, cx| {
            s.show = Show::Plot;
            s.change(cx, |t| (t.picked, t.over, t.cap_on) = (0, None, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("5".into(), "15".into()));
        });
        cx.run_until_parked();
        assert_eq!(s.read_with(cx, |s, _| s.tables[s.front].path.clone()), Some(csv));
        click("keep-limits", cx);
        assert!(std::fs::read_to_string(dir.join("checks.toml")).is_ok_and(|t| t.contains("amps") && t.contains("15")), "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The next file has x4 as well, or x4 is shown in the unit of the others. The row took it in without a word, and the answer was one of
    /// other subgroups.
    #[gpui::test]
    fn a_row_of_subgroups_takes_in_no_column_by_itself(cx: &mut gpui::TestAppContext) {
        let rows = |head: &str, n: usize| -> String {
            std::iter::once(format!("{head}\n")).chain(GAPS.iter().map(|g| format!("{}\n", g[..n].iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")))).collect()
        };
        let (dir, s, cx) = open("row-grows", &rows("x1,x2,x3", 3), cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.sub, t.control_on) = (0, Sub::Row, true)));
        let again = |text: String, cx: &mut gpui::VisualTestContext| {
            std::fs::write(dir.join("gaps.csv"), text).unwrap();
            s.update(cx, |s, cx| s.look_at_files(true, cx));
            cx.run_until_parked();
        };
        // How many columns the chart is of, or why there is none.
        let chart = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            t.control.as_ref().unwrap().as_ref().map(|_| Entropy::taken(t).unwrap().columns.len()).map_err(String::clone)
        });
        let more: Result<usize, String> = Err("Not checked: the subgroups were taken across x1, x2, x3, and the row has x4 in the same unit now too. Choose the subgroups again".to_string());
        assert_eq!(chart(cx), Ok(3));
        again(rows("x1,x2,x3,x4", 4), cx);
        assert_eq!(chart(cx), more);
        // Without it they are the same subgroups as before.
        again(rows("x1,x2,x3", 3), cx);
        assert_eq!(chart(cx), Ok(3));
        again(rows("x1,x2,x3,x4", 4), cx);
        click("sub-row", cx);
        assert_eq!(chart(cx), Ok(4), "a person took all four");
        again(rows("x1 (mm),x2 (mm),x3 (mm),x4 (cm)", 4), cx);
        click("sub-row", cx);
        assert_eq!(chart(cx), Ok(3), "x4 is in another unit");
        s.update(cx, |s, cx| s.convert(3, "mm", cx));
        cx.run_until_parked();
        assert_eq!(chart(cx), more);
        s.update(cx, |s, cx| s.convert(3, "cm", cx));
        cx.run_until_parked();
        assert_eq!(chart(cx), Ok(3));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// x3 is not in the next file, and a person looks at another column and comes back. That is no choice of single readings.
    #[gpui::test]
    fn a_look_at_another_column_does_not_end_lost_subgroups(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("x1,x2,x3,y\n".to_string()).chain(GAPS.iter().map(|g| format!("{},{},{},{}\n", g[0], g[1], g[2], g[3]))).collect();
        let (dir, s, cx) = open("lost-look", &text, cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.sub, t.control_on) = (0, Sub::Row, true)));
        let show = |i: usize, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| s.change(cx, |t| t.picked = i));
            cx.run_until_parked();
        };
        let again = |text: &str, cx: &mut gpui::VisualTestContext| {
            std::fs::write(dir.join("gaps.csv"), text).unwrap();
            s.update(cx, |s, cx| s.look_at_files(true, cx));
            cx.run_until_parked();
        };
        // What the chart is of, or why there is none.
        let chart = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            t.control.as_ref().unwrap().as_ref().map(|_| Entropy::taken(t).unwrap().across.is_some()).map_err(String::clone)
        });
        assert_eq!(chart(cx), Ok(true));
        let less = text.replace("x3", "third");
        again(&less, cx);
        for i in [3, 1, 3, 0] {
            show(i, cx);
            match chart(cx) {
                Ok(across) => assert!(i == 3 && !across, "{i}"),
                Err(why) => assert!(i != 3 && why.starts_with("Not checked: the subgroups were taken across x1, x2, x3"), "{i}: {why}"),
            }
        }
        // It comes back while the other column is shown.
        show(3, cx);
        again(&text, cx);
        assert_eq!(chart(cx), Ok(false));
        show(0, cx);
        assert_eq!(chart(cx), Ok(true));
        // A person takes single readings, and they stay.
        again(&less, cx);
        assert!(chart(cx).is_err());
        click("sub-groups", cx);
        assert_eq!(chart(cx), Ok(false));
        show(3, cx);
        show(0, cx);
        assert_eq!(chart(cx), Ok(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Nothing is lost here. A look at y made single readings of the subgroups across x1, x2, x3, and those could pass.
    #[gpui::test]
    fn a_look_at_another_column_does_not_end_subgroups_across_a_row(cx: &mut gpui::TestAppContext) {
        let text: String = std::iter::once("x1 (mm),x2 (mm),x3 (mm),y,z1,z2\n".to_string()).chain(GAPS.iter().map(|g| format!("{},{},{},{},{},{}\n", g[0], g[1], g[2], g[3], g[4], g[0]))).collect();
        let (dir, s, cx) = open("row-look", &text, cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.sub, t.control_on) = (0, Sub::Row, true)));
        let show = |i: usize, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| s.change(cx, |t| t.picked = i));
            cx.run_until_parked();
        };
        // The columns that the chart is taken across, none for single readings, or why there is no chart.
        let chart = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            t.control.as_ref().unwrap().as_ref().map(|_| Entropy::taken(t).unwrap().across.map(|a| a.columns).unwrap_or_default()).map_err(String::clone)
        });
        let (x, z, none) = (vec![0, 1, 2], vec![4, 5], vec![]);
        assert_eq!(chart(cx).as_ref(), Ok(&x));
        // The columns z have subgroups of their own, and do not make x forget its own.
        for (i, want) in [(3, &none), (0, &x), (3, &none), (1, &x), (4, &z), (3, &none), (2, &x), (3, &none), (5, &z), (0, &x)] {
            show(i, cx);
            assert_eq!(chart(cx).as_ref(), Ok(want), "{i}");
        }
        // x1 in another unit than x2 and x3 gives no subgroups with them. A switch or a look at y makes no single readings of it.
        s.update(cx, |s, cx| s.convert(0, "cm", cx));
        assert!(chart(cx).is_err());
        s.update(cx, |s, cx| s.change(cx, |t| t.cap_on = true));
        assert!(chart(cx).is_err());
        show(3, cx);
        assert_eq!(chart(cx).as_ref(), Ok(&none));
        show(0, cx);
        assert!(chart(cx).unwrap_err().starts_with("Not checked: the subgroups were taken across x1, x2, x3"));
        s.update(cx, |s, cx| s.convert(0, "mm", cx));
        show(3, cx);
        show(0, cx);
        assert_eq!(chart(cx).as_ref(), Ok(&x));
        // A person takes single readings, and they stay.
        s.update(cx, |s, cx| s.change(cx, |t| t.choose(Sub::Groups)));
        show(3, cx);
        show(0, cx);
        assert_eq!(chart(cx).as_ref(), Ok(&none));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The units on the screen count, and not those of the file. x2 was shown in cm, and when the file was read again the chart was taken across
    /// x1 and x3 alone, without a word. The same came from x3 when it was put back into the unit of its file.
    #[gpui::test]
    fn another_unit_takes_no_column_out_of_a_row(cx: &mut gpui::TestAppContext) {
        let text = |unit: &str, rows: usize| std::iter::once(format!("x1 (mm),x2 (mm),x3 ({unit})\n")).chain(GAPS.iter().take(rows).map(|g| format!("{},{},{}\n", g[0], g[1], g[2]))).collect::<String>();
        let (dir, s, cx) = open("row-unit", &text("mm", 21), cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.sub, t.control_on) = (0, Sub::Row, true)));
        let show = |i: usize, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| s.change(cx, |t| t.picked = i));
            cx.run_until_parked();
        };
        let turn = |i: usize, unit: &str, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| s.convert(i, unit, cx));
            cx.run_until_parked();
        };
        let again = |text: String, cx: &mut gpui::VisualTestContext| {
            std::fs::write(dir.join("gaps.csv"), text).unwrap();
            s.update(cx, |s, cx| s.look_at_files(true, cx));
            cx.run_until_parked();
        };
        // The columns that the chart is taken across, or why there is no chart.
        let chart = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            t.control.as_ref().unwrap().as_ref().map(|_| Entropy::taken(t).unwrap().across.map(|a| a.columns).unwrap_or_default()).map_err(String::clone)
        });
        let lost = |cx: &mut gpui::VisualTestContext| chart(cx).is_err_and(|why| why.starts_with("Not checked: the subgroups were taken across x1, x2, x3"));
        let all = vec![0, 1, 2];
        assert_eq!(chart(cx).as_ref(), Ok(&all));
        show(1, cx);
        turn(1, "cm", cx);
        assert!(lost(cx), "{:?}", chart(cx));
        show(0, cx);
        assert!(lost(cx), "{:?}", chart(cx));
        again(text("mm", 20), cx);
        s.read_with(cx, |s, _| {
            assert_eq!((s.tables[0].sheet.rows, s.tables[0].sheet.columns[1].unit.as_str()), (20, "cm"));
            assert!(s.notice.as_ref().is_some_and(|n| !n.1 && n.0.contains("Not checked: the subgroups were taken across x1, x2, x3")), "{:?}", s.notice);
        });
        assert!(lost(cx), "{:?}", chart(cx));
        // All of them are in mm again, and nobody has to choose.
        show(1, cx);
        turn(1, "mm", cx);
        assert_eq!(chart(cx).as_ref(), Ok(&all));
        // x3 is in cm in the file. Shown in mm it belongs to the others, also when the file is read again, and in cm it does not.
        again(text("cm", 21), cx);
        assert!(lost(cx), "{:?}", chart(cx));
        show(2, cx);
        turn(2, "mm", cx);
        assert_eq!(chart(cx).as_ref(), Ok(&all));
        again(text("cm", 20), cx);
        assert_eq!(chart(cx).as_ref(), Ok(&all));
        turn(2, "cm", cx);
        assert!(lost(cx), "{:?}", chart(cx));
        show(0, cx);
        assert!(lost(cx), "{:?}", chart(cx));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A person types the limits into the boxes. Nothing of checks.toml is needed, a text that is no number is Not checked and
    /// not no limit, and the limits are there again when the file is opened again.
    #[gpui::test]
    fn limits_are_typed_and_kept(cx: &mut gpui::TestAppContext) {
        // 9, 10, 11 ten times. Against 4 and 16 Cpk is 1.7216 (worked out in capability.rs), above 1.67; against 5 and 15 it is
        // 5 / (3 x 1.161654) = 1.4347, above 1.33 and below 1.67.
        let text: String = std::iter::once("x\n".to_string()).chain((0..30).map(|i| format!("{}\n", 9 + i % 3))).collect();
        let (dir, s, cx) = open("typed", &text, cx);
        let word = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            match t.cap.as_ref().unwrap() { Ok(c) => c.judge(Entropy::required(t).unwrap()).word().to_string(), Err(e) => format!("Not checked: {e}") }
        });
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.cap_on, t.hist_on) = (0, true, true)));
        cx.run_until_parked();
        assert!(word(cx).contains("no limit"), "{}", word(cx));
        for (id, text) in [("box-least", "5"), ("box-most", "15")] {
            click(id, cx);
            cx.simulate_input(text);
            cx.run_until_parked();
        }
        assert_eq!(word(cx), "PASS");
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            near(t.cap.as_ref().unwrap().as_ref().unwrap().cpk.unwrap(), 1.4347);
            let h = t.hist.as_ref().unwrap().as_ref().unwrap();
            assert_eq!((h.least, h.most), (Some(5.), Some(15.)), "the histogram has the same limits");
            let page = crate::table_out::table_report(t).whole_text();
            assert!(page.contains("lower limit 5 (typed), upper limit 15 (typed)"), "{page}");
        });
        // The same numbers do not pass 1.67, in the window and on the page.
        click("required-167", cx);
        assert_eq!(word(cx), "FAIL");
        assert!(s.read_with(cx, |s, _| crate::table_out::table_report(&s.tables[0]).whole_text()).contains("below the 1.67"));
        // The file is opened again, in another window.
        let f = s.read_with(cx, |s, _| s.tables[0].path.clone().unwrap());
        let sheet = Sheet::read(text.as_bytes()).unwrap();
        let again = Table::new("gaps.csv".into(), Some(f), sheet);
        assert_eq!((again.typed.least.as_str(), again.typed.most.as_str(), again.typed.required.as_str()), ("5", "15", "1.67"));
        // A text that is no number, and a lower limit over the upper one.
        for bad in ["5,5", "20"] {
            s.update(cx, |s, cx| s.boxes.least.update(cx, |b, cx| b.set_by_automation(bad, cx)));
            cx.run_until_parked();
            assert!(word(cx).starts_with("Not checked"), "{bad}: {}", word(cx));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Forty readings around 10 with the word OVER in row 8. The study is Not checked until a reason is typed. Then it goes on, and
    /// the page names the row and the reason. For another file with the word in another row the reason does not count.
    #[gpui::test]
    fn a_row_is_left_out_only_with_a_reason(cx: &mut gpui::TestAppContext) {
        let text = |gap: usize| std::iter::once("id,x\n".to_string()).chain((0..40).map(|i| if i + 1 == gap { format!("{},OVER\n", i + 1) } else { format!("{},{}\n", i + 1, 9 + i % 3) })).collect::<String>();
        let (dir, s, cx) = open("why", &text(8), cx);
        s.update(cx, |s, cx| s.change(cx, |t| {
            (t.picked, t.cap_on, t.hist_on, t.control_on) = (1, true, true, true);
            (t.typed.least, t.typed.most) = ("4".into(), "16".into());
        }));
        cx.run_until_parked();
        let answers = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            (t.cap.as_ref().unwrap().as_ref().unwrap().judge(1.33).word(), t.hist.as_ref().unwrap().as_ref().unwrap().status().unwrap().word(), t.control.as_ref().unwrap().as_ref().unwrap().first_line().starts_with("Not checked"))
        });
        assert_eq!(answers(cx), ("Not checked", "Not checked", true));
        click("box-why", cx);
        cx.simulate_input("...");
        assert_eq!(answers(cx).0, "Not checked", "three dots are no reason");
        cx.simulate_input("gauge not connected");
        cx.run_until_parked();
        assert_eq!(answers(cx), ("PASS", "PASS", false));
        let page = s.read_with(cx, |s, _| crate::table_out::table_report(&s.tables[0]).whole_text());
        assert!(page.contains("row 8 (\"OVER\")") && page.contains("gauge not connected"), "{page}");
        // The same reason over other rows is none.
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text(9).as_bytes()).unwrap())));
        assert_eq!(answers(cx).0, "Not checked");
        // The same row over other readings, as the export of the next day has it under the same name: nobody looked at that row.
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text(8).replace("40,9\n", "40,10\n").as_bytes()).unwrap())));
        assert_eq!(answers(cx), ("Not checked", "Not checked", true));
        // The readings that it was typed for, read once more.
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text(8).as_bytes()).unwrap())));
        assert_eq!(answers(cx), ("PASS", "PASS", false));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A person types a limit under Checks and keeps it. It replaces the one in the file, and the answer of the checks is there after the press.
    /// In a folder without checks it begins the file, and the next file of that kind is judged when it is opened.
    #[gpui::test]
    fn a_limit_that_is_kept_judges_the_next_file(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = open("keep", &long(), cx);
        assert!(s.read_with(cx, |s, _| s.tables[0].picked == 1 && !s.tables[0].cap_on));
        click("box-most", cx);
        cx.simulate_input("280");
        cx.run_until_parked();
        click("keep-limits", cx);
        let text = std::fs::read_to_string(dir.join("checks.toml")).unwrap();
        assert_eq!(text, "[[table]]\nfiles = \"gaps.csv\"\n[table.column.gap]\nleast = 240\nmost = 280\n");
        let said = |s: &Entropy| {
            let t = &s.tables[s.front];
            assert!(t.check.is_none(), "the answer is there");
            t.checks.as_ref().unwrap().as_ref().unwrap().1.iter().filter(|f| f.column.as_deref() == Some("gap") && !f.holds).map(|f| f.rows.len()).sum::<usize>()
        };
        s.read_with(cx, |s, _| {
            assert!(s.notice.as_ref().is_some_and(|n| n.1 && n.0.starts_with("Kept in") && n.0.contains("gaps.csv")), "{:?}", s.notice);
            assert!(said(s) > 0);
        });

        let day = dir.join("day");
        std::fs::create_dir_all(day.join(".git")).unwrap();
        for (name, last) in [("run_1.csv", 5), ("run_2.csv", 50)] {
            std::fs::write(day.join(name), format!("id,gap\n1,3\n2,4\n3,{last}\n")).unwrap();
        }
        s.update(cx, |s, cx| s.open(day.join("run_1.csv"), cx));
        cx.run_until_parked();
        click("box-most", cx);
        cx.simulate_input("10");
        cx.run_until_parked();
        click("keep-limits", cx);
        assert!(std::fs::read_to_string(day.join("checks.toml")).unwrap().ends_with("[[table]]\nfiles = \"run_*.csv\"\n\n[table.column.gap]\nmost = 10\n"));
        s.read_with(cx, |s, _| assert_eq!(said(s), 0));
        s.update(cx, |s, cx| s.open(day.join("run_2.csv"), cx));
        cx.run_until_parked();
        s.read_with(cx, |s, _| assert_eq!(said(s), 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_limit_in_another_unit_has_no_digits_of_the_multiplication() {
        assert_eq!((tidy(0.99 * 10.), tidy(1.1 * 1.1), tidy(-0.), tidy(12345.)), (9.9, 1.21, 0., 12345.));
    }

    /// The 105 part gaps with row 57 empty and n/a in row 100. Without a reason the verdict stays, in the capability, the histogram, the
    /// report and the saved page, and each of them counts the two. Cpk 2.4223 and Ppk 2.1214 against 170 and 350 by python3. With a
    /// word in the place of the n/a nothing passes.
    #[gpui::test]
    fn two_empty_cells_do_not_end_the_verdict_in_the_window(cx: &mut gpui::TestAppContext) {
        let text = |cell: &str| std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().flatten().enumerate().map(|(i, v)| format!("{},{}\n", i / 5 + 1, match i + 1 { 57 => String::new(), 100 => cell.to_string(), _ => v.to_string() }))).collect::<String>();
        let (dir, s, cx) = open("empty", &text("n/a"), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on, t.control_on) = (1, true, true, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("170".into(), "350".into()));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        let answers = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let cap = t.cap.as_ref().unwrap().as_ref().unwrap();
            let (word, said) = Entropy::cap_said(t, cap, 1.33);
            (word, said, cap.judge(1.33).word(), t.hist.as_ref().unwrap().as_ref().unwrap().status().unwrap().word())
        });
        let (word, said, index, hist) = answers(cx);
        assert_eq!((word, index, hist), ("PASS", "PASS", "PASS"), "{said}");
        assert!(said.ends_with("2 of 105 readings have no value (empty or n/a) and are not used."), "{said}");
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let cap = t.cap.as_ref().unwrap().as_ref().unwrap();
            near(cap.cpk.unwrap(), 2.42231);
            near(cap.ppk.unwrap(), 2.12143);
            let control = t.control.as_ref().unwrap().as_ref().unwrap();
            assert!(control.left == 2 && !control.unsettled(), "{}", control.first_line());
            assert!(crate::table_out::table_report(t).whole_text().contains("rows 57, 100 (empty or n/a)"));
        });
        s.update(cx, |s, cx| s.save_study(cx));
        let to = dir.join("empty.html");
        cx.simulate_new_path_selection(|_| Some(to.clone()));
        cx.run_until_parked();
        let page = std::fs::read_to_string(&to).unwrap();
        assert!(page.contains(&said) && page.contains("rows 57, 100 (empty or n/a)"), "{page}");
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text("OVER").as_bytes()).unwrap())));
        let (word, said, index, hist) = answers(cx);
        assert_eq!((word, index, hist), ("Not checked", "Not checked", "Not checked"), "{said}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The same gaps with a target of 260: the mean and the test of normality give the answer that the capability and the histogram give, and
    /// each says how many cells are empty (python3 without rows 57 and 100: mean 259.84466, 95 % interval 257.08564 to 262.60368, p of
    /// Jarque-Bera 0.77236). NaN is no empty cell: all four are Not checked until the reason is typed, also when only the mean is shown.
    #[gpui::test]
    fn the_answers_about_one_column_agree(cx: &mut gpui::TestAppContext) {
        let text = |cell: &str| std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().flatten().enumerate().map(|(i, v)| format!("{},{}\n", i / 5 + 1, match i + 1 { 57 => String::new(), 100 => cell.to_string(), _ => v.to_string() }))).collect::<String>();
        let (dir, s, cx) = open("agree", &text(""), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on, t.hist_on, t.mean_on, t.norm_on) = (1, true, true, true, true));
            s.change(cx, |t| (t.typed.least, t.typed.most, t.typed.target) = ("170".into(), "350".into(), "260".into()));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        let words = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let (mean, norm) = (t.mean.as_ref().unwrap().as_ref().unwrap(), t.norm.as_ref().unwrap().as_ref().unwrap());
            let (cap, hist) = (t.cap.as_ref().unwrap().as_ref().unwrap(), t.hist.as_ref().unwrap().as_ref().unwrap());
            [cap.judge(1.33).word(), hist.status().unwrap().word(), mean.judge().word(), norm.judge().word()]
        });
        assert_eq!(words(cx), ["PASS"; 4]);
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let said = "2 of 105 readings have no value (empty or n/a) and are not used.";
            let (mean, norm) = (t.mean.as_ref().unwrap().as_ref().unwrap(), t.norm.as_ref().unwrap().as_ref().unwrap());
            near(mean.mean, 259.84466);
            assert!(mean.words().ends_with(said) && norm.words().ends_with(said), "{} {}", mean.words(), norm.words());
            assert!(t.hist.as_ref().unwrap().as_ref().unwrap().limits_words().unwrap().ends_with(said));
            let page = crate::table_out::table_report(t).whole_text();
            assert!(page.contains(&mean.words()) && page.contains(&norm.words()), "{page}");
            // The method lines of the capability, the mean and the test of normality say which cells need a reason.
            assert_eq!(page.matches("a mark such as NaN or a dash").count(), 3, "{page}");
        });
        let sheet = std::sync::Arc::new(Sheet::read(text("NaN").as_bytes()).unwrap());
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = sheet));
        cx.run_until_parked();
        assert_eq!(words(cx), ["Not checked"; 4]);
        // Only the mean is on screen, and the box for the reason is there too.
        s.update(cx, |s, cx| s.change(cx, |t| (t.cap_on, t.hist_on, t.norm_on) = (false, false, false)));
        cx.run_until_parked();
        click("box-why", cx);
        cx.simulate_input("gauge not connected");
        cx.run_until_parked();
        s.update(cx, |s, cx| s.change(cx, |t| (t.cap_on, t.hist_on, t.norm_on) = (true, true, true)));
        cx.run_until_parked();
        assert_eq!(words(cx), ["PASS"; 4]);
        s.read_with(cx, |s, _| assert!(s.tables[0].mean.as_ref().unwrap().as_ref().unwrap().words().ends_with("2 of 105 readings were left out. Reason: gauge not connected.")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A person types the subgroup size. 5 and 7 give the numbers of the 105 part gaps in subgroups of 5 and 7 (python3: Cpk 0.28200 and
    /// 0.25839). A text that is no size is Not checked and never single readings, and an empty box goes back to them.
    #[gpui::test]
    fn a_subgroup_size_is_typed(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = open("size", &long(), cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.cap_on) = (1, true)));
        cx.run_until_parked();
        let cpk = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.tables[0].cap.as_ref().unwrap().as_ref().map(|c| c.cpk.unwrap()).map_err(|e| e.clone()));
        let alone = cpk(cx).unwrap();
        click("box-size", cx);
        cx.simulate_input("5");
        cx.run_until_parked();
        near(cpk(cx).unwrap(), 0.28200);
        assert_eq!(s.read_with(cx, |s, _| s.tables[0].sub), Sub::Size(5));
        let set = |text: &'static str, cx: &mut gpui::VisualTestContext| {
            s.update(cx, |s, cx| s.boxes.size.update(cx, |b, cx| b.set_by_automation(text, cx)));
            cx.run_until_parked();
        };
        set("7", cx);
        near(cpk(cx).unwrap(), 0.25839);
        for bad in ["five", "2.5", "1", "0"] {
            set(bad, cx);
            assert!(cpk(cx).unwrap_err().contains("at least 2 rows"), "{bad}");
            assert_eq!(s.read_with(cx, |s, cx| s.boxes.size.read(cx).text().to_string()), bad, "the text stays to be corrected");
        }
        set("", cx);
        near(cpk(cx).unwrap(), alone);
        // A chip fills the box.
        click("sub-3", cx);
        assert_eq!(s.read_with(cx, |s, cx| s.boxes.size.read(cx).text().to_string()), "3");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The page of a study is saved from the window and says what the window says. Against 170 and 350 the index of the gaps is far
    /// above 1.33 also when sample 10 lies 30 higher, and then its mean is beyond 3 sigma (worked out with python3): the window,
    /// the report and the page all say Not checked, and none of them says PASS.
    #[gpui::test]
    fn the_study_is_saved_and_an_unstable_process_gets_no_pass(cx: &mut gpui::TestAppContext) {
        let text = |more: u32| std::iter::once("sample,gap\n".to_string()).chain(GAPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |v| format!("{},{}\n", i + 1, v + if i == 9 { more } else { 0 })))).collect::<String>();
        let (dir, s, cx) = open("page", &text(0), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on) = (1, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("170".into(), "350".into()));
            s.by_group(0, cx);
        });
        cx.run_until_parked();
        for (more, word, name) in [(0, "PASS", "good.html"), (30, "Not checked", "jump.html")] {
            s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text(more).as_bytes()).unwrap())));
            cx.run_until_parked();
            let said = s.read_with(cx, |s, _| {
                let t = &s.tables[0];
                let (now, said) = Entropy::cap_said(t, t.cap.as_ref().unwrap().as_ref().unwrap(), 1.33);
                assert_eq!(now, word, "{said}");
                assert!(crate::table_out::table_report(t).whole_text().contains(&said), "{said}");
                said
            });
            s.update(cx, |s, cx| s.save_study(cx));
            let to = dir.join(name);
            cx.simulate_new_path_selection(|_| Some(to.clone()));
            cx.run_until_parked();
            let page = std::fs::read_to_string(&to).unwrap();
            assert!(page.contains(&said) && page.contains("170") && page.contains("(typed)"), "{page}");
            assert_eq!(page.contains("<div class=\"answer\">PASS"), word == "PASS");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 100 weights of cans (https://support.sas.com/documentation/cdl/en/qcug/67522/HTML/default/qcug_capability_sect006.htm) with 12.17 in
    /// row 2, against 11.75 and 12.25. By python3 row 2 is 3.25 sigma from the mean and the smaller of Cpk and Ppk is 1.607. The study is Not
    /// checked until somebody types a reason and a name, and then the window, the report and the page say PASS with both. The reason is for
    /// that reading only: with 12.17 in row 40 (3.32 sigma), or 12.16 in row 2 (3.06 sigma), it does not count.
    #[gpui::test]
    fn a_named_person_says_in_the_window_why_a_point_stays(cx: &mut gpui::TestAppContext) {
        const CANS: [f64; 100] = [
            12.07, 12.02, 12.00, 12.01, 11.98, 11.96, 12.04, 12.05, 12.01, 11.97, 12.03, 12.03, 12.00, 12.04, 11.96, 12.02, 12.06, 12.00, 12.02, 11.91, 12.05, 11.98, 11.91, 12.01, 12.06, 12.02, 12.05, 11.90, 12.07, 11.98,
            12.02, 12.11, 12.00, 11.99, 11.95, 11.98, 12.05, 12.00, 12.10, 12.04, 12.06, 12.04, 11.99, 12.06, 11.99, 12.07, 11.96, 11.97, 12.00, 11.97, 12.09, 11.99, 11.95, 11.99, 11.99, 11.96, 11.94, 12.03, 12.09, 12.03,
            11.99, 12.00, 12.05, 12.04, 12.05, 12.01, 11.97, 11.93, 12.00, 11.97, 12.13, 12.07, 12.00, 11.96, 11.99, 11.97, 12.05, 11.94, 11.99, 12.02, 11.95, 11.99, 11.91, 12.06, 12.03, 12.06, 12.05, 12.04, 12.03, 11.98,
            12.05, 12.05, 12.11, 11.96, 12.00, 11.96, 11.96, 12.00, 12.01, 11.98,
        ];
        let text = |row: usize, new: f64| std::iter::once("id,weight\n".to_string()).chain(CANS.iter().enumerate().map(|(i, v)| format!("{},{:.2}\n", i + 1, if i + 1 == row { new } else { *v }))).collect::<String>();
        let (dir, s, cx) = open("stays", &text(2, 12.17), cx);
        s.update(cx, |s, cx| {
            s.change(cx, |t| (t.picked, t.cap_on) = (1, true));
            s.change(cx, |t| (t.typed.least, t.typed.most) = ("11.75".into(), "12.25".into()));
        });
        cx.run_until_parked();
        let answer = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            let (word, said) = Entropy::cap_said(t, t.cap.as_ref().unwrap().as_ref().unwrap(), 1.33);
            assert!(crate::table_out::table_report(t).whole_text().contains(&said), "{said}");
            (word, said)
        });
        let (word, said) = answer(cx);
        assert!(word == "Not checked" && said.contains("nobody has said why it stays: row 2 (3.25 sigma)"), "{said}");
        click("box-points-why", cx);
        cx.simulate_input("part and gauge checked again, same value");
        cx.run_until_parked();
        assert_eq!(answer(cx).0, "Not checked", "a reason needs a name");
        click("box-points-who", cx);
        cx.simulate_input("A. Smith");
        cx.run_until_parked();
        let (word, said) = answer(cx);
        let stay = "1 of 100 points is beyond 3 sigma and stays: row 2. A. Smith looked at it: part and gauge checked again, same value.";
        assert!(word == "PASS" && said == format!("PASS. The smaller of Cpk and Ppk is 1.61, 0.28 above the 1.33 asked for. {stay}"), "{said}");
        s.update(cx, |s, cx| s.save_study(cx));
        let to = dir.join("stays.html");
        cx.simulate_new_path_selection(|_| Some(to.clone()));
        cx.run_until_parked();
        let page = std::fs::read_to_string(&to).unwrap();
        assert!(page.contains(&said) && page.contains("Reason: part and gauge checked again, same value.") && page.contains("Name: A. Smith"), "{page}");
        // Another reading is out, or the same row has another value: the reason that is still in the box is not for it.
        for (row, new) in [(40, 12.17), (2, 12.16)] {
            s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text(row, new).as_bytes()).unwrap())));
            cx.run_until_parked();
            let (word, said) = answer(cx);
            assert!(word == "Not checked" && said.contains("the reason was given for row"), "{row}: {said}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Forty readings 10, 12, 10, 12 ... and then 16.32, which is just beyond 11 + 3 x 2 / 1.128 = 16.319149, the limit of the first 20
    /// (worked out by hand, see tests/held_limits.rs of the engine). The window and the report say FAIL, and without that reading PASS.
    /// Saved limits give the same answer, and a file of limits that was cut gives none.
    #[gpui::test]
    fn limits_of_the_first_rows_are_held_in_the_window(cx: &mut gpui::TestAppContext) {
        let text = |more: &str| std::iter::once("id,x\n".to_string()).chain((0..40).map(|i| format!("{},{}\n", i + 1, 10 + 2 * (i % 2)))).collect::<String>() + more;
        let (dir, s, cx) = open("held", &text("41,16.32\n42,12\n43,10\n"), cx);
        s.update(cx, |s, cx| s.change(cx, |t| (t.picked, t.control_on) = (1, true)));
        cx.run_until_parked();
        let line = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| match s.tables[0].control.as_ref().unwrap() { Ok(k) => k.first_line(), Err(e) => e.clone() });
        assert!(!line(cx).contains("FAIL") && !line(cx).contains("PASS"), "{}", line(cx));
        assert!(cx.debug_bounds("box-held").is_some(), "the box is drawn");
        s.update(cx, |s, cx| s.boxes.held.update(cx, |b, cx| b.set_by_automation("20", cx)));
        cx.run_until_parked();
        assert!(line(cx).starts_with("FAIL. 1 of 23 readings from row 21 on") && line(cx).contains("row 41, beyond 3 sigma"), "{}", line(cx));
        s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            near(t.control.as_ref().unwrap().as_ref().unwrap().panels[0].ucl[0], 16.319149);
            let r = crate::table_out::table_report(t);
            assert!(r.verdicts.iter().any(|v| v.what.starts_with("Control chart") && matches!(v.answer, quarter_report::Answer::Crossed)));
        });
        // Saved, and used again in the place of the typed rows.
        s.update(cx, |s, cx| s.save_limits(cx));
        let to = dir.join("limits.json");
        cx.simulate_new_path_selection(|_| Some(to.clone()));
        cx.run_until_parked();
        s.update(cx, |s, cx| s.change(cx, |t| t.sheet = std::sync::Arc::new(Sheet::read(text("").as_bytes()).unwrap())));
        assert!(line(cx).starts_with("PASS. None of 20 readings"), "{}", line(cx));
        s.update(cx, |s, cx| s.limits_from(&to, cx));
        cx.run_until_parked();
        assert!(line(cx).starts_with("PASS. None of 40 readings from row 1 on") && line(cx).contains("the first 20 rows of gaps.csv"), "{}", line(cx));
        s.read_with(cx, |s, _| assert!(s.tables[0].typed.held.is_empty()));
        let whole = std::fs::read_to_string(&to).unwrap();
        // Nobody clicks: the chart is judged again when the file of its limits changes, and again when it is as it was.
        let look = |cx: &mut gpui::VisualTestContext| {
            cx.executor().advance_clock(quarter_kit::inputs::EVERY);
            cx.run_until_parked();
        };
        std::fs::write(&to, &whole[..whole.len() / 2]).unwrap();
        look(cx);
        assert!(line(cx).starts_with("Not checked") && !line(cx).contains("PASS"), "{}", line(cx));
        std::fs::write(&to, &whole).unwrap();
        look(cx);
        assert!(line(cx).starts_with("PASS. None of 40 readings"), "{}", line(cx));
        std::fs::write(&to, &whole[..whole.len() / 2]).unwrap();
        s.update(cx, |s, cx| s.change(cx, |_| ()));
        assert!(line(cx).starts_with("Not checked") && !line(cx).contains("PASS"), "{}", line(cx));
        // A text that means no rows.
        s.update(cx, |s, cx| s.boxes.held.update(cx, |b, cx| b.set_by_automation("next week", cx)));
        cx.run_until_parked();
        assert!(line(cx).starts_with("Not checked") && line(cx).contains("no number of rows"), "{}", line(cx));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 100 lognormal quantiles exp(1 + 0.4 z): as normal values they are Not checked. By the closest curve Ppk is 1.8085 with
    /// percentiles and 1.3746 with Z-scores (by hand from the mean 1 and the deviation 0.397454 of the logarithms, see
    /// tests/curve_study.rs of the engine). So with 1.5 asked for the method decides, and the window and the report name it.
    #[gpui::test]
    fn values_that_are_not_normal_are_judged_by_a_curve_in_the_window(cx: &mut gpui::TestAppContext) {
        let text = std::iter::once("id,runout\n".to_string()).chain((0..100).map(|i| {
            let z = entropy::dist::norm_q((f64::from(i / 2) + 0.5) / 100. + 0.5) * if i % 2 == 0 { 1. } else { -1. };
            format!("{},{:.4}\n", i + 1, (1. + 0.4 * z).exp())
        })).collect::<String>();
        let (dir, s, cx) = open("curve", &text, cx);
        s.update(cx, |s, cx| s.change(cx, |t| {
            (t.picked, t.cap_on) = (1, true);
        }));
        s.update(cx, |s, cx| s.change(cx, |t| (t.typed.most, t.typed.required) = ("14".into(), "1.5".into())));
        cx.run_until_parked();
        let said = |cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| { let t = &s.tables[0]; Entropy::cap_said(t, t.cap.as_ref().unwrap().as_ref().unwrap(), 1.5).1 });
        assert!(said(cx).starts_with("Not checked") && said(cx).contains("not normal"), "{}", said(cx));
        click("curve-closest", cx);
        assert!(said(cx).starts_with("PASS. Ppk is 1.81 by the percentile method (ISO 22514-2) on a lognormal curve") && said(cx).contains("The methods disagree here"), "{}", said(cx));
        assert!(cx.debug_bounds("study-plot").is_some(), "the probability plot is drawn");
        click("how-zscore", cx);
        assert!(said(cx).starts_with("FAIL. Ppk is 1.37 by the Z-score method on a lognormal curve"), "{}", said(cx));
        s.read_with(cx, |s, _| {
            let r = crate::table_out::table_report(&s.tables[0]);
            assert!(r.verdicts.iter().any(|v| v.what == "Capability: Ppk by the Z-score method on a lognormal curve" && matches!(v.answer, quarter_report::Answer::Crossed)));
        });
        // A curve that the values reject gives no answer.
        click("curve-exponential", cx);
        assert!(said(cx).starts_with("Not checked: the curve that was asked for cannot be used"), "{}", said(cx));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Limits that were typed in millimetres hold in metres too: 0.005 m is not held against 4 as if it were 4 m.
    #[test]
    fn typed_limits_follow_the_unit() {
        let mut t = Table::new("x.csv".into(), None, Sheet::read(b"x (mm)\n5\n6\n5\n").unwrap());
        t.picked = 0;
        t.typed = Kept { unit: "mm".into(), least: "4".into(), most: "7".into(), ..Default::default() };
        assert_eq!(Entropy::limits_taken(&t), Ok((Some(4.), Some(7.))));
        let mut sheet = (*t.sheet).clone();
        sheet.columns[0].unit = "m".into();
        t.sheet = std::sync::Arc::new(sheet.clone());
        let (l, u) = Entropy::limits_taken(&t).unwrap();
        assert!((l.unwrap() - 0.004).abs() < 1e-12 && (u.unwrap() - 0.007).abs() < 1e-12);
        sheet.columns[0].unit = "V".into();
        t.sheet = std::sync::Arc::new(sheet);
        assert!(Entropy::limits_taken(&t).unwrap_err().contains("typed in mm"));
        // Typing over the old numbers keeps their unit, so the way out is said: "Type them again" alone changed nothing.
        assert!(Entropy::limits_taken(&t).unwrap_err().contains("Empty the lower limit, the upper limit and the target"));
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
}
