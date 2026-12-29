//! Boards measured by Voltage, pooled: the worst unit, the spread and the yield. Every verdict is Voltage's own. Entropy
//! never decides PASS or FAIL again, and what Voltage could not check stays not checked.

use std::path::{Path, PathBuf};

use entropy::units::{Group, Pool, Status, Units};
use gpui::{Context, Div, FontWeight, PathPromptOptions, Role, SharedString, div, prelude::*, px};
use quarter_kit::FollowsFocus;
use quarter_kit::inputs::{Inputs, Look, say};
use quarter_kit::report::{As, keep_unless};
use quarter_kit::{Kind, button, c, icon, message, scale, small_title};
use quarter_link::handover::rests_on;

use crate::fresh::{Basis, opens};
use crate::state::{Entropy, Page};

/// The handovers of one folder, and what Entropy made of them.
pub struct UnitsView {
    pub folder: PathBuf,
    pub files: Vec<PathBuf>,
    /// None while they are read.
    pub units: Option<Units>,
    /// The handovers and all that the trust in them rests on, such as the captures, as they were before they were read.
    behind: Inputs,
    /// Those of them that could not be opened then. Nothing changes on the disk when another program lets a file go, so they are tried again.
    shut: Vec<PathBuf>,
    /// Why the boards do not count at the moment, in whole sentences. None: they are as they were read.
    old: Option<String>,
    looking: bool,
    /// One of the handovers is not there any more. Its board is Not read until the folder is opened anew.
    gone: bool,
    /// By this an answer that comes late is told from the one that is waited for.
    run: usize,
}

impl UnitsView {
    /// The boards, while they are those on the disk.
    pub fn shown(&self) -> Option<&Units> {
        self.units.as_ref().filter(|_| self.old.is_none())
    }

    /// Where a report is offered. Beside the captures of a board it would count as a file that came after the handover.
    fn report_folder(&self) -> &Path {
        let of_a_board = self.files.iter().any(|f| f.parent() == Some(self.folder.as_path()));
        self.folder.parent().filter(|_| of_a_board).unwrap_or(&self.folder)
    }

    pub fn title(&self) -> String {
        format!("Boards in {}", self.folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }
}

/// The handover files that Voltage wrote in a folder: beside the captures of each board, one or two folders down.
pub fn handovers(folder: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut look = vec![(folder.to_path_buf(), 0)];
    while let Some((d, depth)) = look.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            // The listing knows a folder already, and only a handover is asked for itself: this is done at every look of the clock.
            // A link to a folder is not followed.
            if e.file_type().map_or_else(|_| p.is_dir(), |t| t.is_dir()) {
                if depth < 2 {
                    look.push((p, depth + 1));
                }
            } else if e.file_name().to_string_lossy().starts_with("measured") && quarter_link::handover::named(&p) && p.is_file() {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The handovers to read again: those that are there, and those that the page has. One that is gone is then "Not read", and its board
/// does not fall off the page as if it had never been one of them.
fn with_the_known(mut found: Vec<PathBuf>, known: &[PathBuf]) -> Vec<PathBuf> {
    found.extend(known.iter().cloned());
    found.sort();
    found.dedup();
    found
}

/// The first handover in the folder that the page does not have. Its board is in no yield, so nothing is saved without it.
fn came_later(folder: &Path, known: &[PathBuf]) -> Option<String> {
    let new = handovers(folder).into_iter().find(|f| !known.contains(f))?;
    let board = new.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
    Some(format!("{board} came into the folder after the boards were read"))
}

/// The yield both ways, as the saved report has it: what passed of all the boards, and of those that were checked. It names how many
/// files were not read.
pub fn yield_words(u: &Units) -> (String, String) {
    entropy::units::yield_read(u.count(Status::Passed), u.count(Status::Crossed), u.count(Status::Open), u.refused.len())
}

/// Why a unit is not a pass, in words: Entropy's reasons for the whole unit, then each row that Voltage did not check
/// with Voltage's own reason, then Entropy's reason for a row. Empty for a unit that passed.
pub fn reasons(x: &entropy::units::Unit) -> String {
    let rows = x.lines.iter().filter_map(|l| {
        let voltage = (l.row.verdict == quarter_link::handover::Verdict::NotChecked).then(|| format!("{} {}: {}", l.row.signal, l.row.quantity.replace('_', " "), if l.row.why.is_empty() { "not checked by Voltage" } else { l.row.why.trim_end_matches('.') }));
        let crossed = (l.row.verdict == quarter_link::handover::Verdict::Crossed).then(|| format!("{} {} crossed its limit", l.row.signal, l.row.quantity.replace('_', " ")));
        match (voltage.or(crossed), &l.open) {
            (None, None) => None,
            (Some(v), None) => Some(format!("{v}.")),
            (None, Some(e)) => Some(e.clone()),
            (Some(v), Some(e)) => Some(format!("{v}. {e}")),
        }
    });
    x.why.iter().cloned().chain(rows).collect::<Vec<_>>().join(" ")
}


/// The capability of a signal in plain words, never cut off: why there is none, or the indexes.
pub fn capability(g: &Group) -> String {
    let extreme = ["highest", "lowest", "peak_to_peak", "rise"].contains(&g.quantity.as_str());
    match &g.capability {
        Ok(v) => v.iter().map(|(n, x)| format!("{n} {x:.2}")).collect::<Vec<_>>().join(", "),
        Err(_) if g.why.is_some() => "No capability: the boards were held against different limits.".into(),
        Err(_) if extreme => format!("No capability for {}: each board gives one value of one capture, not a spread of a process.", quarter_link::handover::quantity_name(&g.quantity).to_lowercase()),
        Err(_) if g.low.is_none() && g.high.is_none() => "No capability: there is no limit.".into(),
        Err(_) if g.values.len() < entropy::units::ENOUGH => format!("Too few boards for capability: {} of the about {} needed.", g.values.len(), entropy::units::ENOUGH),
        Err(_) => "No capability: every board gave the same value.".into(),
    }
}

/// The name over a pool: its product, revision and condition with the first letter large, or "Boards". The first letter
/// may take more than one byte.
fn pool_name(p: &Pool) -> String {
    let named = [p.product.clone(), p.revision.as_ref().map(|r| format!("revision {r}")), p.condition.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let mut letters = named.chars();
    letters.next().map_or_else(|| "Boards".into(), |first| first.to_uppercase().chain(letters).collect())
}

impl Entropy {
    /// The boards Voltage handed over last open at once. The first time, or with Other folder, it asks for the folder.
    pub fn ask_units(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = quarter_link::cards_dir().and_then(|c| quarter_link::handover::last_boards(&c)).filter(|f| !handovers(f).is_empty()) {
            return self.open_units(f, cx);
        }
        self.pick_units(cx);
    }

    pub fn pick_units(&mut self, cx: &mut Context<Self>) {
        // The folder above the boards: it holds one folder for each board, as Voltage hands them over.
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Pick the folder that holds one folder for each board".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(dir) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| s.open_units(dir, cx)).ok();
        })
        .detach();
    }

    /// Reads every handover under `folder` and pools them, away from the window.
    pub fn open_units(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let files = handovers(&folder);
        if files.is_empty() {
            return self.say(format!("{} has no measured.quarter.txt. In Voltage, check the captures of each board and press Hand over. Then pick the folder that holds one folder for each board.", folder.display()), false, cx);
        }
        let one = files.len() == 1 && files[0].parent() == Some(folder.as_path());
        self.read_units(folder, files, cx);
        (self.page, self.notice) = (Page::Units, None);
        if one {
            self.say("This is the folder of one board. To pool several, pick the folder above it, which holds one folder for each board.", false, cx);
        }
    }

    fn read_units(&mut self, folder: PathBuf, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let run = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.units = Some(UnitsView { folder, files: files.clone(), units: None, behind: Inputs::default(), shut: vec![], old: None, looking: false, gone: false, run });
        let work = cx.background_spawn(async move {
            // The handovers come first, and then what each of them names.
            let behind = Inputs::of(files.iter().cloned().chain(files.iter().flat_map(|f| rests_on(f))));
            let held = || files.iter().flat_map(|f| rests_on(f)).filter(|f| f.is_file() && !opens(f)).collect::<Vec<_>>();
            let mut shut = held();
            let units = entropy::units::pool(&files);
            shut.extend(held());
            let gone = files.iter().any(|f| !f.exists());
            (behind, shut, units, gone)
        });
        cx.spawn(async move |this, cx| {
            let (behind, shut, units, gone) = work.await;
            this.update(cx, |s, cx| {
                if let Some(v) = s.units.as_mut().filter(|v| v.run == run) {
                    (v.behind, v.shut, v.units, v.gone) = (behind, shut, Some(units), gone);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Reads them again in the same folder, because something changed there or a person asks for it. The page in front stays, and so does a
    /// board whose handover is gone.
    pub(crate) fn read_units_again(&mut self, cx: &mut Context<Self>) {
        let Some(files) = self.units.as_ref().map(|v| handovers(&v.folder)) else { return };
        self.read_units_of(files, cx);
    }

    /// The same with the handovers that were found in the folder.
    fn read_units_of(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(v) = self.units.as_mut() else { return };
        if files.is_empty() {
            v.old = Some(format!("{} has no handover from Voltage any more.", v.folder.display()));
            return cx.notify();
        }
        let (folder, files) = (v.folder.clone(), with_the_known(files, &v.files));
        self.read_units(folder, files, cx);
    }

    /// Looks whether the boards are still those on the disk. When a file behind them changed they are Not checked at once, and they are read
    /// again as soon as nobody writes there. A board that came into the folder is read too: no file of it is behind the page yet, so the folder
    /// is listed. Many boards have many files, so all of it is done away from the window, one look at a time. `now`: without waiting for a
    /// second look.
    pub(crate) fn look_at_boards(&mut self, now: bool, cx: &mut Context<Self>) {
        let Some(v) = self.units.as_mut().filter(|v| v.units.is_some() && !v.looking) else { return };
        v.looking = true;
        let (run, mut behind, shut, folder) = (v.run, v.behind.clone(), v.shut.clone(), v.folder.clone());
        let work = cx.background_spawn(async move {
            let look = if now { behind.look_now() } else { behind.look() };
            (behind, look, !shut.is_empty() && shut.iter().all(|f| opens(f)), handovers(&folder))
        });
        cx.spawn(async move |this, cx| {
            let (behind, look, free, found) = work.await;
            this.update(cx, |s, cx| {
                let Some(v) = s.units.as_mut().filter(|v| v.run == run) else { return };
                (v.looking, v.behind) = (false, behind);
                let more = found.iter().any(|f| !v.files.contains(f));
                match look {
                    Look::Same if !free && !more => {}
                    Look::Moving(all) => {
                        // Without a name: a file is as it was at first, and what is shown was withdrawn already.
                        if !all.is_empty() {
                            v.old = Some(if all.len() > 4 { format!("{} files of the boards changed on disk.", all.len()) } else { say(&all) });
                        }
                        cx.notify();
                    }
                    _ => s.read_units_of(found, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn close_units(&mut self, cx: &mut Context<Self>) {
        self.units = None;
        if self.page == Page::Units {
            self.page = Page::Home;
        }
        cx.notify();
    }

    pub fn write_units(&mut self, kind: As, cx: &mut Context<Self>) {
        let Some(v) = self.units.as_ref() else { return };
        if let Some(why) = v.old.as_ref().map(|w| format!("Not saved: {w} Save when the boards are shown again.")) {
            return self.say(why, false, cx);
        }
        let Some(u) = v.units.as_ref() else { return self.say("The boards are still being read. Save when they are shown.", false, cx) };
        let mut basis = Basis(vec![v.behind.clone()], vec![], None);
        let late = came_later(&v.folder, &v.files);
        if late.is_some() || basis.moved().is_some() {
            self.read_units_again(cx);
            let none = self.units.as_ref().and_then(|v| v.old.clone());
            let why = none.or(late.map(|l| format!("{l}. The boards are being read again. Save when they are shown."))).unwrap_or_else(|| "a handover, or a file that it was made from, changed on disk after it was read. The boards are being read again. Save when they are shown.".into());
            return self.say(format!("Not saved: {why}"), false, cx);
        }
        let report = entropy::units_out::report(u);
        let folder = v.report_folder().to_path_buf();
        let (boards, known) = (v.folder.clone(), v.files.clone());
        let late = move || came_later(&boards, &known).map(|l| format!("{l}. What was to be saved is without it. Save it again"));
        keep_unless(&report, kind, &folder, &v.title(), move |s: &mut Self, to| crate::sql::not_over(to, &s.open_files()).or_else(|| basis.moved()).or_else(late), cx, |s, text, good, cx| s.say(text, good, cx));
    }

    pub fn units_page(&self, v: &UnitsView, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        if let Some(why) = &v.old {
            let again = button(t, "units-again", "Read again", Some("refresh-cw"), Kind::Quiet, cx.listener(|s, _, _, cx| {
                s.notice = None;
                s.read_units_again(cx);
            }));
            let lines = [why.clone(), "The boards are read again when nobody writes there any more.".to_string()];
            return quarter_kit::dock::region(t).flex().flex_1().child(message(t, "alert", "Not checked", &lines, Some(again.into_any_element())));
        }
        let Some(u) = v.shown() else {
            return quarter_kit::dock::region(t).flex().flex_1().child(message(t, "list-todo", "Reading the boards", &[format!("{} handovers from Voltage", v.files.len())], None));
        };
        let (ink, sign) = match u.exit() {
            3 => (t.removed_ink, "x"),
            0 => (t.added_ink, "check"),
            _ => (t.changed_ink, "alert"),
        };
        let head = div().flex().flex_none().items_center().gap_3().px_4().py(px(scale::S2))
            .child(icon(sign, 18., c(ink)))
            .child(div().flex_1().min_w_0()
                .child(div().text_size(px(scale::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(c(ink)).child(yield_words(u).0))
                .child(div().text_size(px(scale::LABEL)).text_color(c(t.ink_2)).child(yield_words(u).1))
                .child(div().text_size(px(scale::LABEL)).text_color(c(t.ink_3)).child(format!("{}. The verdicts are Voltage's. Entropy does not decide a pass again; not checked stays not checked.", v.folder.display()))))
            .child(button(t, "units-other", "Other folder…", Some("folder-open"), Kind::Quiet, cx.listener(|s, _, _, cx| s.pick_units(cx))))
            .child(button(t, "units-again", "Read again", Some("refresh-cw"), Kind::Quiet, cx.listener(|s, _, _, cx| {
                s.notice = None;
                s.read_units_again(cx);
            })))
            .child(button(t, "units-report", "Save report…", Some("file-text"), Kind::Primary, cx.listener(|s, _, _, cx| s.write_units(As::Page, cx))));
        let mut body: Vec<gpui::AnyElement> = vec![];
        for (pi, p) in u.pools.iter().enumerate() {
            body.push(self.pool(pi, p).into_any_element());
        }
        for (f, why) in &u.refused {
            body.push(div().px_4().py(px(scale::S1)).text_size(px(scale::LABEL)).text_color(c(t.changed_ink)).child(format!("Not read: {f}. {why}")).into_any_element());
        }
        if v.gone {
            body.push(div().px_4().py(px(scale::S1)).text_size(px(scale::LABEL)).text_color(c(t.ink_2)).child("If a board was taken away on purpose, open the folder again with Other folder.").into_any_element());
        }
        quarter_kit::dock::region(t).flex().flex_col().flex_1().min_h_0()
            .child(head)
            .child(div().id("units").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().children(body))
    }

    fn pool(&self, pi: usize, p: &Pool) -> Div {
        let t = &self.theme;
        let named = pool_name(p);
        let cell = |w: f32| div().flex_none().w(px(w)).pr_3().truncate();
        let head = div().flex().flex_none().items_center().h(px(scale::TABLE_ROW)).px_4()
            .child(cell(220.).child(small_title(t, "Signal")))
            .child(cell(150.).child(small_title(t, "Limit")))
            .child(cell(190.).child(small_title(t, "Worst board")))
            .child(cell(190.).child(small_title(t, "Mean ± spread")))
            .child(div().flex_1().min_w_0().child(small_title(t, "Boards")));
        let row = |gi: usize, g: &Group| {
            let limit = quarter_report::limits::range(g.low, g.high, &g.unit);
            let worst = entropy::units::worst_words(g);
            let spread = match (g.mean, g.s) {
                (Some(m), Some(s)) => format!("{} ± {}", quarter_report::text(m, &g.unit), quarter_report::text(s, &g.unit)),
                (Some(m), None) => quarter_report::text(m, &g.unit),
                _ => "none".into(),
            };
            let cap = [g.why.clone(), Some(capability(g))].into_iter().flatten().collect::<Vec<_>>().join(" ");
            let ink = if g.crossed > 0 { t.removed_ink } else if g.open > 0 || g.why.is_some() { t.changed_ink } else { t.ink };
            // The words about capability stand whole under the numbers, never cut off.
            div().id(SharedString::from(format!("group {pi} {gi}"))).role(Role::ListItem).flex().flex_col().flex_none().px_4().py(px(scale::S1))
                .child(div().flex().items_center().min_h(px(scale::TABLE_ROW))
                    .child(cell(220.).text_color(c(ink)).child(entropy::units::signal_name(g)))
                    .child(cell(150.).text_color(c(t.ink_2)).child(if limit.is_empty() { "no limit".into() } else { limit }))
                    .child(cell(190.).font_family(t.font_mono).text_size(px(scale::LABEL)).child(worst))
                    .child(cell(190.).font_family(t.font_mono).text_size(px(scale::LABEL)).child(spread))
                    .child(div().flex_1().min_w_0().child(format!("{} held, {} crossed, {} not checked", g.held, g.crossed, g.open))))
                .child(div().text_size(px(scale::LABEL)).text_color(c(t.ink_3)).child(cap))
        };
        let unit = |ui: usize, x: &entropy::units::Unit, why: String| {
            let (label, status) = (x.label.as_str(), x.status);
            let (ink, word) = match status {
                Status::Passed => (t.added_ink, "passed"),
                Status::Crossed => (t.removed_ink, "crossed"),
                Status::Open => (t.changed_ink, "not checked"),
            };
            div().id(SharedString::from(format!("unit {pi} {ui}"))).role(Role::ListItem).flex().flex_col().flex_none().px_4().py(px(scale::S1))
                .child(div().flex().items_center().min_h(px(scale::ROW))
                    .child(cell(220.).child(label.to_string()))
                    .child(cell(110.).font_weight(FontWeight::SEMIBOLD).text_color(c(ink)).child(word))
                    .child(cell(120.).text_color(c(t.ink_2)).child(x.revision.clone().map_or_else(|| "no revision".into(), |r| format!("revision {r}"))))
                    .child(div().flex_1().min_w_0().text_color(c(t.ink_2)).child(x.condition.clone().unwrap_or_else(|| "no condition given".into()))))
                .when(!why.is_empty(), |d| d.child(div().text_size(px(scale::LABEL)).text_color(c(t.ink_2)).child(why)))
        };
        div().flex().flex_col().flex_none()
            .child(div().px_4().pt(px(scale::S4)).pb(px(scale::S2)).text_size(px(scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(format!("{named}: {} boards", p.units.len())))
            .child(head)
            .children(p.groups.iter().enumerate().map(|(gi, g)| row(gi, g)))
            .child(div().px_4().pt(px(scale::S4)).pb(px(scale::S1)).child(small_title(t, "Boards")))
            .children(p.units.iter().enumerate().map(|(ui, x)| unit(ui, x, reasons(x))))
            .children(p.notes.iter().map(|n| div().px_4().py(px(scale::S1)).text_size(px(scale::LABEL)).text_color(c(t.changed_ink)).child(n.clone())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of the yield count only what passed. What was not checked is said beside it, never counted as passed.
    #[test]
    fn the_yield_never_counts_not_checked_as_passed() {
        let mut u = Units::default();
        let unit = |label: &str, status: Status| entropy::units::Unit { label: label.into(), files: vec![], serial: None, revision: None, condition: None, by: "Voltage".into(), trusted: true, why: vec![], lines: vec![], status, sources: vec![] };
        u.pools.push(Pool { product: None, revision: None, condition: None, units: vec![unit("a", Status::Passed), unit("b", Status::Open), unit("c", Status::Crossed)], groups: vec![], notes: vec![] });
        assert_eq!(yield_words(&u).0, "Yield 33.3 % (1 of 3 passed); 50.0 % of the 2 checked");
        // The headline does not leave out a file that was not read.
        u.refused.push(("d/measured.quarter.txt".into(), "It is not there.".into()));
        assert_eq!(yield_words(&u).0, "Yield 33.3 % (1 of 3 passed); 50.0 % of the 2 checked; 1 file was not read");
    }

    /// A unit that Voltage could not check says why, in Voltage's words: the reason is not lost on the way.
    #[test]
    fn the_reason_of_voltage_stays_with_the_unit() {
        use quarter_link::handover::{Row, Verdict};
        let row = |q: &str, verdict: Verdict, why: &str| entropy::units::Line { row: Row { signal: "CH1".into(), quantity: q.into(), channel: "CH1".into(), from: "rail.csv".into(), verdict, value: None, unit: "V".into(), low: None, high: None, doubt: None, flags: vec![], why: why.into(), requirement: None }, open: None };
        let x = entropy::units::Unit { label: "SN-0005".into(), files: vec![], serial: None, revision: None, condition: None, by: "Voltage".into(), trusted: true, why: vec![], lines: vec![row("mean", Verdict::NotChecked, "The file gives CH1 no unit."), row("peak_to_peak", Verdict::Held, "")], status: Status::Open, sources: vec![] };
        assert_eq!(reasons(&x), "CH1 mean: The file gives CH1 no unit.");
    }

    fn group(quantity: &str, unit: &str, n: usize) -> Group {
        Group { signal: "CH1".into(), quantity: quantity.into(), unit: unit.into(), low: None, high: Some(1e-4), values: (0..n).map(|i| (format!("u{i}"), 4e-5)).collect(), mean: Some(4.444e-5), s: None, min: None, max: None, worst: None, held: n, crossed: 0, open: 0, capability: Err("not checked: 4 values, about 50 needed".into()), why: None, requirement: None }
    }

    /// A value and its name read as in Voltage: 44.4 µs and Rise time, not 4.444e-5 s and rise.
    #[test]
    fn values_and_names_read_as_in_voltage() {
        let g = group("rise", "s", 4);
        assert_eq!(entropy::units::value_text(4.444e-5, &g), "44.4 µs");
        assert_eq!(quarter_link::handover::quantity_name(&g.quantity), "Rise time");
    }

    /// Why there is no capability, in plain words that stand whole.
    #[test]
    fn capability_is_said_in_plain_words() {
        assert_eq!(capability(&group("mean", "V", 4)), "Too few boards for capability: 4 of the about 50 needed.");
        assert!(capability(&group("rise", "s", 60)).starts_with("No capability for rise time: each board gives one value"));
    }

    /// The tab and the saved report's file are named for boards.
    #[test]
    fn the_page_is_named_for_boards() {
        let mut v = UnitsView { folder: PathBuf::from("/tmp/five-boards"), files: vec![], units: None, behind: Inputs::default(), shut: vec![], old: None, looking: false, gone: false, run: 0 };
        assert_eq!(v.title(), "Boards in five-boards");
        // A report goes above the boards, and never beside the captures of one.
        v.files = vec!["/tmp/five-boards/1/measured.quarter.txt".into()];
        assert_eq!(v.report_folder(), Path::new("/tmp/five-boards"));
        v.files = vec!["/tmp/five-boards/measured.quarter.txt".into()];
        assert_eq!(v.report_folder(), Path::new("/tmp"));
    }

    /// A product whose name begins with a letter of two bytes ended the window.
    #[test]
    fn a_product_that_begins_with_any_letter_names_its_pool() {
        let pool = |product: Option<&str>| Pool { product: product.map(String::from), revision: None, condition: None, units: vec![], groups: vec![], notes: vec![] };
        assert_eq!(pool_name(&pool(Some("ölpumpe"))), "Ölpumpe");
        assert_eq!(pool_name(&pool(None)), "Boards");
    }

    /// A sync program takes the handover of a failed board away for some seconds. The other boards alone would all have passed.
    #[test]
    fn a_board_whose_handover_is_gone_stays_on_the_page() {
        let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(with_the_known(p(&["b/1", "b/4"]), &p(&["b/1", "b/3"])), p(&["b/1", "b/3", "b/4"]));
        assert!(quarter_link::handover::read(Path::new("/no/such/folder/measured.quarter.txt")).is_err(), "it counts as not read");
    }

    /// Voltage writes one handover beside the captures of each board. They are found one or two folders down.
    #[test]
    fn the_handovers_of_a_folder_of_boards_are_found() {
        let d = std::env::temp_dir().join(format!("entropy-ui-units-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for b in ["board-01", "board-02"] {
            std::fs::create_dir_all(d.join(b)).unwrap();
            std::fs::write(d.join(b).join("measured.quarter.txt"), "quarter handover 1\n").unwrap();
            std::fs::write(d.join(b).join("rail.csv"), "t,v\n").unwrap();
        }
        let found = handovers(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(found.iter().map(|f| f.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["board-01", "board-02"]);
    }
}
