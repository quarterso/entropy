//! The page of a pipeline: its steps as boxes that wait for each other, what each one said, and the runs before.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use entropy::flow::{self, Ask, Flow, Kept, Leave, Record, Run, State};
use gpui::{Context, Div, Entity, FontWeight, PathBuilder, Role, canvas, div, point, prelude::*, px, relative};
use quarter_kit::FollowsFocus;
use quarter_kit::area::{Area, AreaEvent, Tongue};
use quarter_kit::disk::OnDisk;
use quarter_kit::drafts::{Work, said};
use quarter_kit::{Kind, button, c, icon, small_title};
use quarter_shell::theme::Theme;

use crate::state::{Entropy, Page, name_of};

pub struct Pipe {
    pub title: String,
    pub disk: OnDisk,
    /// The text of the file as it was read or saved last.
    base: String,
    text: Entity<Area>,
    flow: Result<Flow, String>,
    /// How it stands now, or how the run that was picked ended.
    now: Vec<Record>,
    runs: Vec<Run>,
    picked: usize,
    stop: Option<Arc<AtomicBool>>,
    /// It runs by itself at its times, as long as the app is open. The number is that of the switching on, so that one
    /// that was switched off and on again does not run twice.
    watch: Option<u64>,
    pub dirty: bool,
}

pub const FIRST: &str = r#"name = "First pipeline"
# every = "day 06:30"

[[step]]
name = "make"
run = ">example_raw.csv echo motor,amps&& >>example_raw.csv echo M1,4.2&& >>example_raw.csv echo M2,-1"

[[step]]
name = "clean"
needs = ["make"]
from = ["example_raw.csv"]
sql = "select * from example_raw where amps > 0"
to = "example_clean.csv"

[[step]]
name = "no minus"
needs = ["clean"]
from = ["example_clean.csv"]
check = "select count(*) = 0 from example_clean where amps < 0"
"#;

/// A file in this folder that the example pipeline would write over.
fn in_the_way(dir: &Path) -> Option<&'static str> {
    ["example_raw.csv", "example_clean.csv"].into_iter().find(|f| dir.join(f).exists())
}

fn ask() -> Ask {
    Arc::new(entropy::flow::ask_files)
}

/// "Sun 14 Dec, 06:30".
fn moment(s: u64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(s as i64, 0).single().map_or(String::new(), |t| t.format("%a %-d %b, %H:%M").to_string())
}

fn waiting(f: &Result<Flow, String>) -> Vec<Record> {
    f.as_ref().map(|f| f.steps.iter().map(|s| Record { name: s.name.clone(), state: State::Waiting, tries: 0, seconds: 0., said: String::new() }).collect()).unwrap_or_default()
}

fn time(s: f64) -> String {
    if s < 10. { format!("{s:.1} s") } else if s < 120. { format!("{s:.0} s") } else { format!("{:.0} min", s / 60.) }
}

impl Pipe {
    pub fn dress(&self, t: &Theme, cx: &mut Context<Entropy>) {
        let t = t.clone();
        self.text.update(cx, |a, cx| {
            a.theme = t;
            cx.notify();
        });
    }
}

impl Entropy {
    pub fn open_flow(&mut self, f: PathBuf, cx: &mut Context<Self>) {
        // The one that is open is put in front: it is not read again over a run or over what was typed.
        if self.pipe.as_ref().is_some_and(|p| p.disk.path == f) {
            (self.page, self.notice) = (Page::Flow, None);
            self.wake_flow(cx);
            return cx.notify();
        }
        // Another one would take its place and end its run.
        if self.flow_running() {
            self.page = Page::Flow;
            return self.say("This pipeline is still running. Stop it before you open another one.", false, cx);
        }
        // What was typed into another one is saved before this one takes its place.
        if self.pipe.as_ref().is_some_and(|p| p.dirty) && !self.save_flow(cx) {
            return;
        }
        self.stop_flow();
        match OnDisk::read(&f) {
            Ok((disk, text)) => {
                self.remember(&f);
                let theme = self.theme.clone();
                let area = cx.new(|cx| Area::new(&text, "", Tongue::Toml, theme, cx));
                cx.subscribe(&area, |s: &mut Self, a, e, cx| match e {
                    AreaEvent::Changed => {
                        let text = a.read(cx).text().to_string();
                        if let Some(p) = &mut s.pipe {
                            p.flow = Flow::read_text(&text);
                            p.dirty = true;
                            if p.stop.is_none() {
                                p.now = waiting(&p.flow);
                            }
                        }
                        s.sure.clear();
                        cx.notify();
                    }
                    AreaEvent::Run => s.run_flow(cx),
                })
                .detach();
                let flow = Flow::read_text(&text);
                let runs = flow::history(&f, 60);
                self.pipe = Some(Pipe { title: name_of(&f), disk, text: area, now: runs.first().map_or_else(|| waiting(&flow), |r| r.steps.clone()), flow, runs, picked: 0, stop: None, watch: None, dirty: false, base: text.clone() });
                (self.page, self.notice) = (Page::Flow, None);
                // What was typed into it last time and not saved.
                if let Some(found) = self.drafts.find(&f, &text)
                    && let Some(p) = &mut self.pipe
                {
                    p.text.update(cx, |a, cx| a.set(&found.text, cx));
                    p.flow = Flow::read_text(&found.text);
                    p.now = waiting(&p.flow);
                    p.dirty = true;
                    if found.moved_on {
                        p.disk.behind();
                    }
                    self.notice = Some(said(&p.title, found.moved_on));
                }
            }
            Err(e) => self.say(format!("Could not open {}: {e}.", name_of(&f)), false, cx),
        }
        cx.notify();
    }

    /// Asks where the new one shall be, since its steps run in that folder.
    pub fn new_flow(&mut self, cx: &mut Context<Self>) {
        let dir = quarter_kit::save::dir(None);
        let rx = cx.prompt_for_new_path(&dir, Some("pipeline.flow"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let p = quarter_kit::save::with_extension(p, "flow");
            quarter_kit::save::used(&p);
            let taken = p.parent().and_then(in_the_way).filter(|_| !p.exists());
            let made = match taken {
                _ if p.exists() => Ok(()),
                Some(f) => Err(std::io::Error::other(format!("this folder has a {f}, which the example pipeline would write over. Choose another folder"))),
                None => std::fs::write(&p, FIRST),
            };
            this.update(cx, |s, cx| match made {
                Ok(()) => s.open_flow(p, cx),
                Err(e) => s.say(format!("Not created: {e}."), false, cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn save_flow(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = &mut self.pipe else { return false };
        let text = p.text.read(cx).text().to_string();
        match p.disk.write(&text) {
            Ok(()) => {
                p.dirty = false;
                self.drafts.done(&p.disk.path);
                p.base = text;
                self.sure.clear();
            }
            Err(e) => {
                self.say(format!("{e}."), false, cx);
                return false;
            }
        }
        cx.notify();
        true
    }

    /// The pipeline when it is not saved.
    pub fn flow_work(&self, cx: &gpui::App) -> Option<Work> {
        let p = self.pipe.as_ref().filter(|p| p.dirty)?;
        Some(Work { file: p.disk.path.clone(), text: p.text.read(cx).text().to_string(), was: p.base.clone() })
    }

    pub fn close_flow(&mut self, cx: &mut Context<Self>) {
        if self.pipe.as_ref().is_some_and(|p| p.dirty) {
            return self.ask_unsaved("the pipeline".into(), cx, |s, a, _, cx| match a {
                0 => {
                    if s.save_flow(cx) {
                        s.drop_flow(cx);
                    }
                }
                1 => s.drop_flow(cx),
                _ => {}
            });
        }
        if self.flow_running() {
            return self.ask_drop("Close the pipeline?", "It is still running. Closing stops the run.", "Close", cx, |s, _, cx| s.drop_flow(cx));
        }
        self.drop_flow(cx);
    }

    fn drop_flow(&mut self, cx: &mut Context<Self>) {
        self.stop_flow();
        if let Some(p) = &self.pipe {
            self.drafts.done(&p.disk.path);
        }
        self.pipe = None;
        if self.page == Page::Flow {
            self.page = if !self.tables.is_empty() { Page::Table } else if self.book.is_some() { Page::Book } else { Page::Home };
        }
        cx.notify();
    }

    /// Whether the pipeline runs now: closing would end it before its record is kept.
    pub fn flow_running(&self) -> bool {
        self.pipe.as_ref().is_some_and(|p| p.stop.is_some())
    }

    pub fn stop_flow(&mut self) {
        if let Some(s) = self.pipe.as_ref().and_then(|p| p.stop.as_ref()) {
            s.store(true, Ordering::Relaxed);
        }
    }

    /// Shows the file as it is now, when somebody else changed it and nothing here would be lost. True when it did. A
    /// schedule stops then: what it would run next was not looked at.
    pub fn wake_flow(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.pipe.as_mut().filter(|p| !p.dirty && p.stop.is_none() && p.disk.changed()) else { return false };
        let Ok((disk, text)) = OnDisk::read(&p.disk.path) else { return false };
        (p.disk, p.flow) = (disk, Flow::read_text(&text));
        p.base.clone_from(&text);
        p.now = waiting(&p.flow);
        p.text.update(cx, |a, cx| if a.text() != text { a.load(&text, cx) });
        if p.watch.take().is_some() {
            self.say("The schedule stopped: the pipeline changed on disk. Look at it, then start the schedule again.", false, cx);
        }
        cx.notify();
        true
    }

    pub fn run_flow(&mut self, cx: &mut Context<Self>) {
        self.go_flow(false, cx);
    }

    /// `said`: the person has just said yes to the text that is shown. That holds for this run, also where it is not kept.
    fn go_flow(&mut self, said: bool, cx: &mut Context<Self>) {
        if self.wake_flow(cx) {
            return self.say("The pipeline changed on disk and is shown now. Nothing was run. Look at it, then press Run again.", false, cx);
        }
        if self.pipe.as_ref().is_some_and(|p| p.stop.is_some()) || (self.pipe.as_ref().is_some_and(|p| p.dirty) && !self.save_flow(cx)) {
            return;
        }
        // A command is a program that the file brings. It runs only where the person said that it may.
        let Some(p) = &mut self.pipe else { return };
        let (file, shown) = (p.disk.path.clone(), p.text.read(cx).text().to_string());
        if let Some(commands) = p.flow.as_ref().ok().filter(|_| !said).and_then(|f| flow::needs_trust(f, &file, &shown)) {
            p.watch = None;
            let text = format!("It runs: {}. Trust only what you know. {}", commands.join("  |  "), flow::trust_words(&file));
            return self.ask_drop("Trust this pipeline and run its commands?", &text, "Trust and run", cx, move |s, _, cx| {
                // Another pipeline may have been opened while the question stood.
                if s.pipe.as_ref().is_none_or(|p| p.disk.path != file) {
                    return;
                }
                // Or its text, which is another question then.
                if s.pipe.as_ref().is_some_and(|p| p.text.read(cx).text() != shown) {
                    return s.run_flow(cx);
                }
                match flow::trust(&file, &shown) {
                    Ok(_) => s.go_flow(true, cx),
                    Err(e) => s.say(e, false, cx),
                }
            });
        }
        let leave = p.flow.as_ref().map(|f| Leave::all(f, &file)).unwrap_or_default();
        let open = leave.open(&file, Kept::mine().as_ref());
        if !open.is_empty() {
            p.watch = None;
            return self.ask_drop("Let this pipeline go on?", &open.words(), "Run", cx, move |s, _, cx| {
                // Another pipeline or another text may stand here by now, or it runs already.
                if s.pipe.as_ref().is_some_and(|p| p.disk.path == file && p.stop.is_none() && p.text.read(cx).text() == shown) {
                    // A yes to a server is kept, so that it is asked once. One that cannot be kept holds for this run.
                    if let Some(k) = Kept::mine().filter(|_| !open.servers.is_empty()) {
                        let _ = k.allow(&open.servers);
                    }
                    s.start_flow(leave, cx);
                }
            });
        }
        self.start_flow(leave, cx);
    }

    /// Runs the steps, after [`Self::run_flow`] has seen that they may. `leave` is what the person allowed.
    pub(crate) fn start_flow(&mut self, leave: Leave, cx: &mut Context<Self>) {
        let Some(p) = &mut self.pipe else { return };
        let f = match &p.flow {
            Ok(f) => f.clone(),
            Err(e) => { let e = format!("The pipeline cannot run: {e}."); return self.say(e, false, cx) }
        };
        let stop: Arc<AtomicBool> = Arc::default();
        (p.stop, p.now) = (Some(stop.clone()), waiting(&p.flow));
        let file = p.disk.path.clone();
        self.jobs += 1;
        let (tx, mut rx) = futures_channel::mpsc::unbounded();
        let path = file.clone();
        std::thread::spawn(move || {
            let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            let news = tx.clone();
            let r = flow::run_with(&f, &dir, &ask(), &stop, &leave, &mut |all| _ = news.unbounded_send(Err(all.to_vec())));
            let kept = flow::keep(&path, &r).and(Kept::mine().map_or(Ok(()), |k| k.note(&path, &f, &r)));
            let _ = tx.unbounded_send(Ok((r, kept)));
        });
        cx.spawn(async move |this, cx| {
            use futures_util::StreamExt;
            while let Some(m) = rx.next().await {
                let done = this.update(cx, |s, cx| {
                    let Some(p) = s.pipe.as_mut().filter(|p| p.disk.path == file) else {
                        if m.is_ok() { s.jobs = s.jobs.saturating_sub(1) }
                        return m.is_ok();
                    };
                    match m {
                        Err(all) => p.now = all,
                        Ok((r, kept)) => {
                            (p.now, p.stop, p.picked) = (r.steps.clone(), None, 0);
                            p.runs.insert(0, r);
                            s.jobs = s.jobs.saturating_sub(1);
                            if let Err(e) = kept {
                                s.say(format!("The record of this run was not saved: {e}."), false, cx);
                            }
                            cx.notify();
                            return true;
                        }
                    }
                    cx.notify();
                    false
                });
                if !matches!(done, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// When it runs next by itself, in seconds since 1970.
    fn flow_next(p: &Pipe) -> Option<u64> {
        let f = p.flow.as_ref().ok().filter(|f| !f.every.is_empty())?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        flow::next(&f.every, p.runs.first().map(|r| r.began), now, i64::from(chrono::Local::now().offset().local_minus_utc() / 60))
    }

    /// Runs it at its times while the app is open. Looks once every few seconds, and only while it is switched on.
    fn watch_flow(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.pipe else { return };
        self.watches += 1;
        let id = self.watches;
        p.watch = if p.watch.is_some() { None } else { Some(id) };
        if p.watch.is_some() {
            let file = p.disk.path.clone();
            let time = |p: &Pipe| p.flow.as_ref().map(|f| f.every.clone()).unwrap_or_default();
            let (mut at, mut every, mut told) = (Self::flow_next(p), time(p), false);
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    let go_on = this.update(cx, |s, cx| {
                        s.wake_flow(cx);
                        let Some(p) = s.pipe.as_ref().filter(|p| p.disk.path == file && p.watch == Some(id)) else { return false };
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                        // Somebody gave it another time.
                        if p.flow.is_ok() && time(p) != every {
                            (at, every) = (Self::flow_next(p), time(p));
                        }
                        if p.stop.is_none() && at.is_some_and(|a| a <= now) {
                            // Half-typed commands are not saved and run because a clock says so.
                            if p.dirty || p.flow.is_err() {
                                if !told {
                                    told = true;
                                    s.say("A scheduled run is due, but the pipeline is not saved. It runs as soon as you save it.", false, cx);
                                }
                                return true;
                            }
                            told = false;
                            s.run_flow(cx);
                            at = None;
                        } else if p.stop.is_none() && at.is_none() {
                            at = Self::flow_next(p);
                        }
                        true
                    });
                    if !matches!(go_on, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }
        cx.notify();
    }

    // ---------- drawing

    pub fn flow_page(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let Some(p) = &self.pipe else { return div() };
        let busy = p.stop.is_some();
        let every = p.flow.as_ref().map(|f| f.every.clone()).unwrap_or_default();
        let head = div().flex().flex_none().items_center().gap_2().px_4().py_3()
            .child(div().text_size(px(quarter_kit::scale::BODY)).font_weight(FontWeight::SEMIBOLD).child(p.flow.as_ref().map_or_else(|_| p.title.clone(), |f| f.name.clone())))
            .child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(if every.is_empty() { "No schedule".to_string() } else { let e = format!("Every {}", every.strip_prefix("day ").map_or(every.clone(), |h| format!("day at {h}"))); match Self::flow_next(p).filter(|_| p.watch.is_some()) { Some(n) => format!("{e}, next {}", moment(n)), None => e } }))
            .child(div().flex_1())
            .when(!every.is_empty(), |d| d.child(button(t, "flow-watch", if p.watch.is_some() { "Stop schedule" } else { "Start schedule" }, Some("clock"), Kind::Quiet, cx.listener(|s, _, _, cx| s.watch_flow(cx)))))
            .child(if busy { button(t, "flow-stop", "Stop", Some("square"), Kind::Quiet, cx.listener(|s, _, _, cx| { s.stop_flow(); cx.notify() })) } else { button(t, "flow-run", "Run", Some("play"), Kind::Primary, cx.listener(|s, _, _, cx| s.run_flow(cx))) });
        let map = match &p.flow {
            Ok(f) => self.flow_map(f, p, cx),
            Err(e) => div().flex().items_start().gap_2().m_3().p_3().rounded_lg().bg(c(t.removed_bg)).text_color(c(t.removed_ink)).child(icon("circle-x", 16., c(t.removed_edge))).child(div().flex_1().line_height(relative(1.4)).child(format!("{e}."))),
        };
        let runs = quarter_kit::dock::region(t).flex().flex_col().flex_none().h(px(280.))
            .child(div().px_3().pt_2().pb_1().child(small_title(t, "Runs")))
            .child(div().id("flow-runs").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_3().pb_2()
                .when(p.runs.is_empty(), |d| d.child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child("No runs yet.")))
                .child({
                    // The runs by day, newest first, in the kit's timeline: a dot in its colour, the time, a grey line and the length of
                    // the run. A row can be picked, and the one shown sits on the grey fill.
                    use chrono::TimeZone;
                    let today = chrono::Local::now().date_naive();
                    let me = cx.entity().downgrade();
                    let mut days: Vec<(chrono::NaiveDate, Vec<quarter_kit::pieces::Event>)> = vec![];
                    for (i, r) in p.runs.iter().enumerate() {
                        let Some(when) = chrono::Local.timestamp_opt(r.began as i64, 0).single() else { continue };
                        let line = match r.steps.iter().filter(|s| s.state != State::Done).count() { 0 => format!("{} steps", r.steps.len()), n => format!("{n} of {} steps not completed", r.steps.len()) };
                        let mut e = quarter_kit::pieces::Event::new(when.format("%H:%M").to_string(), line, time(r.seconds));
                        e.ink = Some(if r.ok { t.added_edge } else { t.removed_edge });
                        e.id = Some(gpui::SharedString::from(format!("flow-r {i}")));
                        e.selected = !busy && i == p.picked;
                        let me = me.clone();
                        e.pick = Some(std::rc::Rc::new(move |_, cx| _ = me.update(cx, |s, cx| {
                            if let Some(p) = s.pipe.as_mut().filter(|p| p.stop.is_none())
                                && let Some(r) = p.runs.get(i)
                            {
                                (p.picked, p.now) = (i, r.steps.clone());
                            }
                            cx.notify();
                        })));
                        match days.last_mut() {
                            Some((d, v)) if *d == when.date_naive() => v.push(e),
                            _ => days.push((when.date_naive(), vec![e])),
                        }
                    }
                    quarter_kit::pieces::timeline(t, days.into_iter().map(|(d, v)| (quarter_kit::pieces::day_name(d, today), v)).collect())
                }));
        // What the steps said: those that went wrong first, they are why a person looks.
        let mut said: Vec<&Record> = p.now.iter().filter(|r| r.state != State::Waiting).collect();
        said.sort_by_key(|r| !matches!(r.state, State::Failed | State::Stopped));
        let words = quarter_kit::dock::region(t).flex().flex_col().flex_1().min_h_0()
            .child(div().px_3().pt_2().pb_1().child(small_title(t, "Output of the steps")))
            .child(div().id("flow-said").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_3().pb_3().gap_2().children(said.into_iter().map(|r| {
                // The end of a long output says most. What is left out before it is said.
                let cut = r.said.lines().count().saturating_sub(30);
                div().child(div().font_weight(FontWeight::MEDIUM).child(format!("{}{}", r.name, if r.tries > 1 { format!(", {} tries", r.tries) } else { String::new() }))).when(cut > 0, |d| d.child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("… {cut} earlier lines not shown")))).children(r.said.lines().skip(cut).map(|l| div().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).text_color(c(if r.state == State::Failed { t.removed_ink } else { t.ink_2 })).child(l.to_string())))
            })));
        let text = quarter_kit::dock::region(t).flex().flex_col().flex_none().w(relative(0.34)).min_w(px(300.)).min_h_0().child(div().flex().items_center().px_3().pt_2().pb_1().child(div().flex_1().child(small_title(t, p.title.clone()))).when(p.dirty, |d| d.child(div().size(px(7.)).rounded_full().bg(c(t.action))))).child(div().id("flow-text").flex_1().min_h_0().overflow_y_scroll().follows_focus().px_3().pb_3().child(p.text.clone()));
        crate::view::page(t)
            .child(quarter_kit::dock::split(&t).flex_col().flex_1().min_w_0().min_h_0().child(quarter_kit::dock::region(t).flex().flex_col().flex_none().w_full().min_w_0().max_h(relative(0.5)).overflow_hidden().child(head).child(div().id("flow-map").w_full().min_w_0().overflow_scroll().child(map))).child(words).child(runs))
            .child(text)
    }

    /// The steps in columns, with a line from each to those that wait for it.
    fn flow_map(&self, f: &Flow, p: &Pipe, cx: &Context<Self>) -> Div {
        const W: f32 = 176.;
        const H: f32 = 50.;
        const GAP: (f32, f32) = (46., 12.);
        let t = &self.theme;
        let col = f.order().unwrap_or_default();
        let mut used: Vec<usize> = vec![];
        let place: Vec<(f32, f32)> = col.iter().map(|k| {
            if used.len() <= *k {
                used.resize(k + 1, 0);
            }
            used[*k] += 1;
            (*k as f32 * (W + GAP.0), (used[*k] - 1) as f32 * (H + GAP.1))
        }).collect();
        let (wide, high) = (used.len() as f32 * (W + GAP.0) - GAP.0, used.iter().copied().max().unwrap_or(1) as f32 * (H + GAP.1) - GAP.1);
        let lines: Vec<((f32, f32), (f32, f32))> = f.steps.iter().enumerate().flat_map(|(i, s)| s.needs.iter().filter_map(|n| f.steps.iter().position(|o| o.name == *n)).map(|j| ((place[j].0 + W, place[j].1 + H / 2.), (place[i].0, place[i].1 + H / 2.))).collect::<Vec<_>>()).collect();
        let ink = c(t.line_strong);
        div().p_4().child(
            div().relative().w(px(wide)).h(px(high))
                .child(canvas(|_, _, _| (), move |b, (), w, _| for (a, z) in &lines {
                    let on = |p: &(f32, f32)| b.origin + point(px(p.0), px(p.1));
                    let mut path = PathBuilder::stroke(px(1.6));
                    let bend = px((z.0 - a.0) / 2.);
                    let (s, e) = (on(a), on(z));
                    path.move_to(s);
                    path.cubic_bezier_to(e, point(s.x + bend, s.y), point(e.x - bend, e.y));
                    if let Ok(p) = path.build() {
                        w.paint_path(p, ink);
                    }
                }).absolute().size_full())
                .children(f.steps.iter().enumerate().map(|(i, s)| {
                    let r = p.now.iter().find(|r| r.name == s.name);
                    let state = r.map_or(State::Waiting, |r| r.state);
                    let (edge, glyph) = match state { State::Done => (t.added_edge, "circle-check"), State::Failed => (t.removed_edge, "circle-x"), State::Running => (t.action, "play"), State::Skipped | State::Stopped => (t.changed_edge, "minus"), State::Waiting => (t.line_strong, "clock") };
                    let what = if !s.run.is_empty() { s.run.clone() } else if !s.sql.is_empty() { format!("SQL to {}", s.to) } else { "a check".into() };
                    div().absolute().left(px(place[i].0)).top(px(place[i].1)).w(px(W)).h(px(H)).px_2().flex().items_center().gap_2().rounded_lg().bg(match state { State::Running => crate::view::pill_white(t), State::Failed => c(t.removed_bg), _ => crate::view::soft(t) }).when(state == State::Running, |d| d.shadow(quarter_kit::float_shadow(t)))
                        .child(if state == State::Running { quarter_kit::busy_mark("entropy", 16., c(t.action), cx) } else { icon(glyph, 16., c(edge)) })
                        .child(div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::MEDIUM).child(s.name.clone())).child(div().truncate().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(match r.filter(|r| r.seconds > 0.) { Some(r) => format!("{}, {what}", time(r.seconds)), None => what })))
                })),
        )
    }
}

#[cfg(test)]
mod example_tests {
    use super::*;

    /// The example wrote raw.csv and clean.csv, names that a folder of measurements holds. It writes only files of its
    /// own names now, and is not made where one of them is.
    #[test]
    fn the_example_writes_only_its_own_files() {
        let f = Flow::read_text(FIRST).unwrap();
        assert!(f.steps.iter().all(|s| s.to.is_empty() || s.to.starts_with("example_")), "{FIRST}");
        assert!(!FIRST.replace("example_raw.csv", "").replace("example_clean.csv", "").contains(".csv"), "{FIRST}");
        let d = std::env::temp_dir().join(format!("entropy-example-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("raw.csv"), "mine").unwrap();
        assert_eq!(in_the_way(&d), None);
        std::fs::write(d.join("example_clean.csv"), "mine").unwrap();
        assert_eq!(in_the_way(&d), Some("example_clean.csv"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
