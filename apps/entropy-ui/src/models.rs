//! Models: pick what to tell and from what, build all kinds at once, and see which is the best on rows that it never
//! saw, where it is wrong, and what it looks at.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use entropy::learn::{self, Contest, Kind as Sort, Model, Split, Trial};
use entropy::sheet::{Cells, short};
use gpui::{AnyElement, Bounds, Context, Div, FontWeight, Pixels, Role, SharedString, canvas, div, fill, point, prelude::*, px, relative, size};
use quarter_kit::FollowsFocus;
use quarter_kit::{Kind, button, c, icon, small_title};
use quarter_shell::theme::AppId;

use crate::state::{Entropy, Show, Table};

/// How rows are tested, as it is picked in the window.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Test {
    #[default]
    Mixed,
    Later,
    Together(usize),
}

#[derive(Default)]
pub struct Learn {
    pub target: Option<usize>,
    pub from: BTreeSet<usize>,
    pub test: Test,
    /// Stops what runs, and says how far it is.
    run: Option<(Arc<AtomicBool>, Arc<Mutex<String>>)>,
    out: Option<Result<Arc<Contest>, String>>,
    picked: usize,
}

impl Drop for Learn {
    fn drop(&mut self) {
        if let Some((stop, _)) = &self.run {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Learn {
    /// What runs and what came out was about other numbers or another question.
    pub fn stale(&mut self) {
        if let Some((stop, _)) = self.run.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.out = None;
    }
}

impl Entropy {
    fn learn_change(&mut self, f: impl FnOnce(&mut Learn), cx: &mut Context<Self>) {
        if let Some(t) = self.tables.get_mut(self.front) { f(&mut t.learn) }
        cx.notify();
    }

    fn tell_this(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        // A training for another column would end in an answer to a question that is no longer asked.
        if t.learn.target != Some(i) {
            t.learn.stale();
        }
        t.learn.target = Some(i);
        t.learn.from = learn::useful(&t.sheet, i).into_iter().collect();
        // What came out before was about another question.
        t.learn.out = None;
        // A recording says by its time that its rows follow each other.
        if t.learn.test == Test::Mixed && t.over.is_some_and(|o| t.sheet.columns[o].numbers().is_some()) && t.sheet.columns[i].numbers().is_some() { t.learn.test = Test::Later }
        cx.notify();
    }

    pub fn build_models(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tables.get_mut(self.front) else { return };
        let Some(target) = t.learn.target else { return };
        let name = |i: usize| t.sheet.columns[i].name.clone();
        let (tell, from) = (name(target), t.learn.from.iter().map(|i| name(*i)).collect::<Vec<_>>());
        let split = match t.learn.test { Test::Mixed => Split::Mixed, Test::Later => Split::Later, Test::Together(i) => Split::Together(name(i)) };
        let (stop, said) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(String::new())));
        t.learn.run = Some((stop.clone(), said.clone()));
        t.learn.out = None;
        let sheet = t.sheet.clone();
        let (mine, words) = (stop.clone(), said);
        let work = cx.background_spawn(async move {
            learn::contest(&learn::columns(&sheet), &tell, &from, &split, &stop, &|s| *words.lock().unwrap_or_else(|e| e.into_inner()) = s)
        });
        cx.spawn(async move |this, cx| {
            let out = work.await;
            this.update(cx, |s, cx| {
                // The table may be another one by now, or closed.
                let Some(t) = s.tables.iter_mut().find(|t| t.learn.run.as_ref().is_some_and(|r| Arc::ptr_eq(&r.0, &mine))) else { return };
                t.learn.run = None;
                t.learn.out = match out { Ok(None) => None, Ok(Some(c)) => Some(Ok(Arc::new(c))), Err(e) => Some(Err(e)) };
                t.learn.picked = 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
        // While it works, the words about how far it is are new a few times a second.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let goes = this.update(cx, |s, cx| { cx.notify(); s.tables.iter().any(|t| t.learn.run.is_some()) });
            if !matches!(goes, Ok(true)) { break }
        })
        .detach();
        cx.notify();
    }

    /// Builds the picked kind from all rows, and gives it to `then`.
    fn finish(&mut self, then: impl FnOnce(&mut Self, Model, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        let Some((sheet, c, kind)) = self.table().and_then(|t| { let c = t.learn.out.as_ref()?.as_ref().ok()?; Some((t.sheet.clone(), c.clone(), c.trials.get(t.learn.picked)?.kind)) }) else { return };
        self.jobs += 1;
        let work = cx.background_spawn(async move { learn::build(&learn::columns(&sheet), &c, kind, &AtomicBool::new(false)) });
        cx.spawn(async move |this, cx| {
            let out = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                match out { Ok(Some(m)) => then(s, m, cx), Ok(None) => {} Err(e) => s.say(format!("{e}."), false, cx) }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn near(&self) -> PathBuf {
        self.table().and_then(|t| t.path.as_ref()?.parent().map(PathBuf::from)).or(self.recent.first().and_then(|p| p.parent().map(PathBuf::from))).unwrap_or_default()
    }

    fn save_model(&mut self, as_c: bool, cx: &mut Context<Self>) {
        let dir = quarter_kit::save::dir(Some(&self.near()));
        let plain: String = self.table().and_then(|t| Some(t.sheet.columns[t.learn.target?].name.clone())).unwrap_or_default().chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        let rx = cx.prompt_for_new_path(&dir, Some(&format!("{plain}_model.{}", if as_c { "h" } else { "model" })));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(to))) = rx.await else { return };
            let to = quarter_kit::save::with_extension(to, if as_c { "h" } else { "model" });
            quarter_kit::save::used(&to);
            this.update(cx, |s, cx| {
                // The dialog can stay open for long, and the file of the table may be another one by now.
                if !s.may_write_model(cx) {
                    return;
                }
                if s.table().is_none_or(|t| !matches!(t.learn.out, Some(Ok(_)))) {
                    return s.say("Not saved: the table was read again, so this model is not of it any more. Train the models again, then save.", false, cx);
                }
                s.finish(move |s, m, cx| {
                    let name = to.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    match quarter_link::whole(&to, if as_c { m.c(&name) } else { m.text() }) {
                        Ok(()) if as_c => {
                            // Kernel shows it where it will be used, if it is on this computer.
                            let kernel = quarter_link::cards_dir().map(|d| quarter_link::installed(&d)).unwrap_or_default().into_iter().find(|a| a.app == AppId::Kernel);
                            let opened = kernel.is_some_and(|k| quarter_link::open(&k, &to, None).is_ok());
                            s.say(format!("{} saved as C code in {}{}. It needs no library and no heap memory.", m.kind.name(), to.display(), if opened { " and opened in Kernel" } else { "" }), true, cx);
                        }
                        Ok(()) => s.say(format!("{} saved in {}. To use it, open a table, then open this file. It predicts {} for that table.", m.kind.name(), to.display(), m.target), true, cx),
                        Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                    }
                }, cx);
            }).ok();
        })
        .detach();
    }

    /// Whether the values in front do not count any more. Predictions beside them would be a new tab, where they count again.
    fn too_old_to_predict(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(why) = self.table().and_then(|t| t.behind.old.clone()) else { return false };
        self.say(format!("No predictions were made. {why}."), false, cx);
        true
    }

    /// The table with what the picked model told of each row when it did not know it.
    fn with_told(&mut self, cx: &mut Context<Self>) {
        if self.too_old_to_predict(cx) {
            return;
        }
        let Some((name, sheet, behind, c, i)) = self.table().and_then(|t| Some((t.name.clone(), t.sheet.clone(), t.behind.passed_on(), t.learn.out.as_ref()?.as_ref().ok()?.clone(), t.learn.picked))) else { return };
        let Some(t) = c.trials.get(i) else { return };
        let s = learn::with_told(&sheet, &c.target, &c.classes, &t.told);
        self.put(Table { behind, ..Table::new(format!("{name}, predicted"), None, s) }, cx);
        self.show = Show::Rows;
    }

    /// A saved model was opened: it tells its column for the table in front.
    pub fn use_model(&mut self, f: &std::path::Path, cx: &mut Context<Self>) {
        if self.too_old_to_predict(cx) {
            return;
        }
        let Some((name, sheet, behind)) = self.table().map(|t| (t.name.clone(), t.sheet.clone(), t.behind.passed_on())) else { return self.say("Open the table for this model first.", false, cx) };
        let m = match quarter_report::read_text(f, entropy::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|t| Model::read(&t)) { Ok(m) => m, Err(e) => return self.say(format!("{}: {e}.", f.display()), false, cx) };
        match m.tell(&learn::columns(&sheet)) {
            Ok(t) => {
                let s = learn::with_told(&sheet, &m.target, &m.classes, &t.values);
                self.put(Table { behind, ..Table::new(format!("{name}, predicted"), None, s) }, cx);
                self.show = Show::Rows;
                let fine = t.doubts.is_empty();
                self.say(if fine { format!("{} predicted {} for {} rows.", m.kind.name(), m.target, t.values.len()) } else { format!("Warning: {}", t.doubts.join(" ")) }, fine, cx);
            }
            Err(e) => self.say(format!("This model does not fit the table: {e}."), false, cx),
        }
    }

    // ---------- how it looks

    pub fn models_page(&self, d: &Table, cx: &Context<Self>) -> AnyElement {
        let t = &self.theme;
        let l = &d.learn;
        let pick = |on: bool| quarter_kit::pieces::radio(t, on);
        let columns = d.sheet.columns.iter().enumerate().map(|(i, k)| {
            let (tell, from) = (l.target == Some(i), l.from.contains(&i));
            div().id(("learn", i)).role(Role::ListItem).aria_label(SharedString::from(k.name.clone())).flex().flex_none().items_center().gap_2().h(px(26.)).px_1p5().rounded_md().when(tell, |x| x.bg(c(t.surface_selected))).when(!tell, |x| x.hover(|h| h.bg(c(t.surface_hover))))
                .child(quarter_kit::reach(t, div().id(("learn-from", i))).role(Role::CheckBox).aria_label("Use as input").aria_selected(from).flex().flex_none().items_center().justify_center().size(px(16.)).rounded_full().bg(crate::view::soft(t)).when(from, |x| x.bg(c(t.action)).child(icon("check", 11., quarter_kit::palette::on_accent()))).when(tell, |x| x.opacity(0.)).cursor_pointer()
                    .on_click(cx.listener(move |s, _, _, cx| s.learn_change(|l| if l.target != Some(i) { if !l.from.remove(&i) { l.from.insert(i); } }, cx))))
                .child(div().flex_1().min_w_0().truncate().when(tell, |x| x.font_weight(FontWeight::SEMIBOLD).text_color(c(t.ink))).child(k.name.clone()))
                .child(quarter_kit::reach(t, div().id(("learn-tell", i))).role(Role::RadioButton).aria_label("Predict this column").aria_selected(tell).flex().flex_none().items_center().gap_1p5().px_1().cursor_pointer().child(pick(tell)).on_click(cx.listener(move |s, _, _, cx| s.tell_this(i, cx))))
        });
        // Groups that can stay together: words, or numbers with few values, such as the number of a flight.
        let groups: Vec<usize> = (0..d.sheet.columns.len()).filter(|i| l.target != Some(*i)).filter(|i| match &d.sheet.columns[*i].cells { Cells::Words { words, .. } => (4..=2000).contains(&words.len()) && words.len() * 3 < d.sheet.rows, Cells::Numbers(v) => { let mut s = BTreeSet::new(); let few = v.iter().take(20_000).filter(|x| x.is_finite()).all(|x| { s.insert(x.to_bits()); s.len() <= 200 }); few && s.len() >= 3 && s.len() * 10 < v.len() } }).take(4).collect();
        let test = |id: String, name: String, about: &'static str, to: Test| {
            let on = l.test == to;
            quarter_kit::reach(t, div().id(SharedString::from(id))).role(Role::RadioButton).aria_selected(on).flex().flex_none().items_start().gap_2().px_1p5().py_1().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover))).child(div().pt_0p5().child(pick(on))).child(div().flex_1().min_w_0().child(div().truncate().child(name)).child(div().text_size(px(quarter_kit::scale::NOTE)).line_height(relative(1.35)).text_color(c(t.ink_3)).child(about)))
                .on_click(cx.listener(move |s, _, _, cx| s.learn_change(|l| l.test = to, cx)))
        };
        let ready = l.target.is_some() && !l.from.is_empty();
        let left = div().flex().flex_col().flex_none().w(px(248.)).min_h_0()
            .child(div().flex().justify_between().px_3().pb_1().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child("input").child("predict"))
            .child(div().id("learn-columns").flex().flex_col().flex_1().min_h(px(80.)).overflow_y_scroll().follows_focus().px_1p5().children(columns))
            .child(div().flex().flex_col().flex_none().px_1p5().pt_3().child(div().px_1p5().child(small_title(t, "Test data")))
                .child(test("t-mixed".into(), "Random rows".into(), "If the rows are independent", Test::Mixed))
                .child(test("t-later".into(), "Later rows".into(), "For time series: train on the earlier rows", Test::Later))
                .children(groups.into_iter().map(|i| test(format!("t-{i}"), format!("Grouped by {}", d.sheet.columns[i].name), "Rows of one group stay together", Test::Together(i)))))
            .child(div().flex_none().p_2().child(match &l.run {
                Some((stop, said)) => { let stop = stop.clone(); div().flex().items_center().gap_2().child(button(t, "learn-stop", "Stop", Some("square"), Kind::Quiet, move |_, _, _| stop.store(true, Ordering::Relaxed))).child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(said.lock().map(|s| s.clone()).unwrap_or_default())) }
                None => div().child(button(t, "learn-go", "Train models", Some("sparkles"), if ready { Kind::Primary } else { Kind::Quiet }, cx.listener(move |s, _, _, cx| if ready { s.build_models(cx) } else { s.say(if s.table().is_some_and(|t| t.learn.target.is_some()) { "Tick at least one column to learn from." } else { "Select the column to predict first." }, false, cx) })))
            }));
        let right: AnyElement = match &l.out {
            Some(Ok(k)) => self.contest_view(d, k, cx),
            Some(Err(e)) => div().p_4().text_color(c(t.removed_ink)).child(format!("{e}.")).into_any_element(),
            None => div().p_4().child(div().flex().items_start().gap_3().p_4().rounded(px(18.)).bg(crate::view::soft(t)).text_color(c(t.ink_2)).line_height(relative(1.5))
                .child(quarter_kit::pieces::icon_tile(t, "sparkles").bg(crate::view::pill_white(t)))
                .child(div().flex().flex_col().flex_1().min_w_0().gap_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(t.ink)).child("Predict one column from the others"))
                    .child("For example, the current from throttle and load, or whether a motor fails. Select the column to predict on the left. Entropy trains a linear model, decision trees and a small neural network, and tests each on rows that were not used for training.")
                    .child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child("Everything runs on this computer. You can save a model, or export it as C code for a microcontroller.")))).into_any_element(),
        };
        div().flex().flex_1().min_h_0().child(left).child(div().id("learn-out").debug_selector(|| "models-out".into()).flex().flex_col().flex_1().min_w_0().min_h_0().overflow_y_scroll().follows_focus().child(right)).into_any_element()
    }

    fn contest_view(&self, d: &Table, k: &Arc<Contest>, cx: &Context<Self>) -> AnyElement {
        let t = &self.theme;
        let l = &d.learn;
        let classes = !k.classes.is_empty();
        let unit = d.sheet.columns.iter().find(|x| x.name == k.target).map(|x| x.unit.clone()).unwrap_or_default();
        let worst = k.trials.iter().map(|x| x.score.off).fold(0., f64::max).max(1e-300);
        let rows = k.trials.iter().enumerate().map(|(i, x)| {
            let (on, best) = (l.picked == i, i == 1);
            quarter_kit::reach(t, div().id(("trial", i))).role(Role::ListItem).aria_label(x.kind.name()).aria_selected(on).flex().flex_none().items_center().gap_3().h(px(32.)).px_2().rounded_md().cursor_pointer().when(on, |r| r.bg(c(t.surface_selected))).when(!on, |r| r.hover(|h| h.bg(c(t.surface_hover))))
                .child(div().flex().flex_none().items_center().gap_1p5().w(px(150.)).when(best, |r| r.font_weight(FontWeight::SEMIBOLD)).child(x.kind.name()).when(best, |r| r.child(icon("circle-check", 13., c(t.added_edge)))))
                // Short is good: the part that is wrong.
                .child(div().flex_1().min_w(px(60.)).h(px(8.)).rounded_full().bg(c(t.surface_sunken)).child(div().h_full().rounded_full().w(relative((x.score.off / worst).clamp(0.01, 1.) as f32)).bg(c(if x.kind == Sort::Plain { t.line_strong } else { t.action }))))
                .child(div().flex_none().w(px(190.)).text_size(px(quarter_kit::scale::LABEL)).child(learn::say(&x.score, classes, &unit)))
                .on_click(cx.listener(move |s, _, _, cx| s.learn_change(|l| l.picked = i, cx)))
        });
        let Some(x) = k.trials.get(l.picked) else { return div().into_any_element() };
        let most = k.weights.first().map_or(0., |w| w.1).max(1e-300);
        let worth = div().flex().flex_col().flex_1().min_w(px(200.)).gap_1().child(small_title(t, "Importance of each column")).children(k.weights.iter().take(10).map(|(n, w)| div().flex().items_center().gap_2().child(div().flex_none().w(px(110.)).truncate().text_size(px(quarter_kit::scale::LABEL)).child(n.clone())).child(div().flex_1().h(px(7.)).rounded_full().bg(c(t.surface_sunken)).child(div().h_full().rounded_full().bg(c(t.action)).w(relative((w / most).clamp(0., 1.) as f32)))))).child(div().pt_1().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Increase of the error of the best model when this column is shuffled."));
        div().flex().flex_col().p_3().gap_2()
            .child(div().flex().items_baseline().gap_2().child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} from {} {}", k.target, k.inputs.len(), if k.inputs.len() == 1 { "column" } else { "columns" }))).child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("{} rows. Each score is from rows that were not used for training.", k.rows))))
            .children(k.doubts.iter().map(|o| div().flex().items_start().gap_2().p_2().rounded_lg().bg(c(t.changed_bg)).child(div().pt(px(1.)).child(icon("alert", 15., c(t.changed_edge)))).child(div().flex_1().min_w_0().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).child(o.clone()))))
            .child(div().flex().flex_col().children(rows))
            .child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("{}.", x.kind.about())))
            .child(div().flex().flex_wrap().gap_1p5().child(button(t, "learn-told", "Show predictions in table", Some("columns-2"), Kind::Quiet, cx.listener(|s, _, _, cx| s.with_told(cx)))).child(button(t, "learn-save", "Save model…", Some("save"), Kind::Quiet, cx.listener(|s, _, _, cx| s.save_model(false, cx)))).child(button(t, "learn-c", "Export as C…", Some("cpu"), Kind::Quiet, cx.listener(|s, _, _, cx| s.save_model(true, cx)))))
            .child(div().flex().flex_wrap().gap_4().pt_1().child(if classes { self.mixed_up(k, x) } else { self.beside_truth(k, x, &unit) }).child(worth))
            .into_any_element()
    }

    /// Each row as a point: what is true, and what was told. On the line it was right.
    fn beside_truth(&self, k: &Contest, x: &Trial, unit: &str) -> Div {
        let t = &self.theme;
        let jump = (k.truth.len() / 3000).max(1);
        let dots: Vec<(f64, f64)> = k.truth.iter().copied().zip(x.told.iter().copied()).step_by(jump).filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
        let (lo, hi) = dots.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let wide = (hi - lo).max(1e-300);
        let (ink, line) = (c(t.action).opacity(0.45), c(t.line_strong));
        let picture = canvas(|_, _, _| (), move |b: Bounds<Pixels>, (), w, _| {
            let at = |v: f64| ((v - lo) / wide).clamp(-0.03, 1.03) as f32;
            for i in 0..60 {
                let p = i as f32 / 60.;
                w.paint_quad(fill(Bounds::new(point(b.left() + b.size.width * p, b.bottom() - b.size.height * p), size(px(2.), px(1.))), line));
            }
            for (a, o) in &dots {
                w.paint_quad(fill(Bounds::new(point(b.left() + b.size.width * at(*a) - px(1.5), b.bottom() - b.size.height * at(*o) - px(1.5)), size(px(3.), px(3.))), ink).corner_radii(px(1.5)));
            }
        }).size_full();
        div().flex().flex_col().flex_none().gap_1().child(small_title(t, "Predicted over actual")).child(div().w(px(260.)).h(px(260.)).p_2().rounded_lg().bg(crate::view::soft(t)).overflow_hidden().child(picture)).child(div().flex().justify_between().w(px(260.)).text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(format!("{} {unit}", short(lo))).child("actual").child(format!("{} {unit}", short(hi))))
    }

    /// Which class was taken for which.
    fn mixed_up(&self, k: &Contest, x: &Trial) -> Div {
        let t = &self.theme;
        let n = k.classes.len().min(8);
        let mut count = vec![0usize; n * n];
        for (a, b) in k.truth.iter().zip(&x.told).filter(|p| p.0.is_finite() && p.1.is_finite()) {
            if (*a as usize) < n && (*b as usize) < n { count[*a as usize * n + *b as usize] += 1 }
        }
        let cell = |s: String| div().flex().items_center().justify_center().w(px(62.)).h(px(26.)).text_size(px(quarter_kit::scale::LABEL)).child(div().truncate().child(s));
        div().flex().flex_col().flex_none().gap_1().child(small_title(t, "Confusion matrix"))
            .child(div().flex().child(div().w(px(92.))).children((0..n).map(|i| cell(k.classes[i].clone()).text_color(c(t.ink_3)))))
            .children((0..n).map(|a| {
                let all: usize = count[a * n..(a + 1) * n].iter().sum();
                div().flex().child(div().flex().items_center().w(px(92.)).pr_2().text_size(px(quarter_kit::scale::LABEL)).child(div().truncate().child(k.classes[a].clone()))).children((0..n).map(|b| {
                    let v = count[a * n + b];
                    let part = v as f32 / all.max(1) as f32;
                    cell(v.to_string()).rounded(px(3.)).bg(c(if a == b { t.added_edge } else { t.removed_edge }).opacity(if v == 0 { 0.03 } else { 0.1 + 0.5 * part }))
                }))
            }))
            .child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child("Rows: actual. Columns: predicted."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_open::{dir, export, open};

    /// A filled cell is no reading, also in a table that got predictions. Its tab has no file and no question, so the file that was
    /// exported from it began with the names, and the command line judged it as measured. The same for predictions on an answer in SQL.
    #[gpui::test]
    fn predictions_on_a_changed_table_are_exported_as_changed(cx: &mut gpui::TestAppContext) {
        let dir = dir("predicted");
        let file = dir.join("lot.csv");
        let done = "1 blank cell was filled (mean)";
        let note = format!("{} {done}\n", entropy::tidy::CHANGED);
        let rows: String = (1..=200).map(|i| format!("{i},{}\n", 2 * i + i % 2)).collect();
        std::fs::write(&file, format!("{note}load,amps\n{rows}")).unwrap();
        let (s, cx) = open(vec![file], cx);
        let (sheet, question) = s.read_with(cx, |s, _| (s.tables[0].sheet.clone(), s.tables[0].question.clone()));
        let plain = learn::columns(&sheet);
        let k = learn::contest(&plain, "amps", &["load".into()], &Split::Mixed, &AtomicBool::new(false), &|_| {}).unwrap().unwrap();
        let model = dir.join("amps.model");
        std::fs::write(&model, learn::build(&plain, &k, Sort::Line, &AtomicBool::new(false)).unwrap().unwrap().text()).unwrap();
        s.update(cx, |s, cx| {
            let l = &mut s.tables[0].learn;
            (l.out, l.picked) = (Some(Ok(Arc::new(k))), 1);
            s.with_told(cx);
        });
        let told = export(&s, &dir.join("told.csv"), cx);
        assert!(told.starts_with(&note) && told.contains("amps, predicted"), "{told}");
        assert_eq!(entropy::sheet::Sheet::read(told.as_bytes()).unwrap().changed.as_deref(), Some(done));
        // Rows of the same file, asked for in SQL, and a saved model used on them.
        s.update(cx, |s, cx| s.new_question(&format!("{question} where load > 4"), cx));
        cx.run_until_parked();
        s.read_with(cx, |s, _| {
            let t = &s.tables[2];
            assert_eq!((t.sheet.rows, t.sheet.changed.as_deref()), (196, Some(done)), "{:?}", t.said);
            assert!(Entropy::cap_with(t, None, Some(1000.)).is_err_and(|e| e.contains("changed by Entropy")));
        });
        s.update(cx, |s, cx| s.use_model(&model, cx));
        let used = export(&s, &dir.join("used.csv"), cx);
        assert!(used.starts_with(&note) && used.contains("amps, predicted"), "{used}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// So many minutes ago.
    fn ago(minutes: u64) -> Option<std::time::SystemTime> {
        std::time::SystemTime::now().checked_sub(Duration::from_secs(minutes * 60))
    }

    /// The answer of a query in tab 1 that came from a server 9 minutes ago, and models that were trained on it.
    fn trained<'a>(name: &str, cx: &'a mut gpui::TestAppContext) -> (PathBuf, gpui::Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        let dir = dir(name);
        let file = dir.join("lot.csv");
        let rows: String = (1..=200).map(|i| format!("{i},{}\n", 2 * i + i % 2)).collect();
        std::fs::write(&file, format!("load,amps\n{rows}")).unwrap();
        let (s, cx) = open(vec![file], cx);
        s.update(cx, |s, cx| s.new_question("select load, amps from lot", cx));
        cx.run_until_parked();
        let sheet = s.read_with(cx, |s, _| s.tables[1].sheet.clone());
        let k = learn::contest(&learn::columns(&sheet), "amps", &["load".into()], &Split::Later, &AtomicBool::new(false), &|_| {}).unwrap().unwrap();
        s.update(cx, |s, _| {
            let t = &mut s.tables[1];
            (t.learn.out, t.learn.picked) = (Some(Ok(Arc::new(k))), 1);
            (t.learn.target, t.learn.from, t.learn.test) = (Some(1), BTreeSet::from([0]), Test::Later);
            t.behind.server = ago(9);
        });
        (dir, s, cx)
    }

    /// Predictions stand in a tab of their own beside the values from the server. That tab never got old, so the old values could pass there.
    #[gpui::test]
    fn predictions_get_old_with_the_result_of_a_server(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = trained("predicted-old", cx);
        s.update(cx, |s, cx| {
            s.with_told(cx);
            s.look_at_files(false, cx);
            assert!(s.front == 2 && s.tables[2].behind.old.is_none() && s.may_write(cx));
            s.tables[2].behind.server = s.tables[2].behind.server.and_then(|at| at.checked_sub(Duration::from_secs(120)));
            s.look_at_files(false, cx);
            assert!(s.tables[2].behind.old.as_ref().is_some_and(|w| w.ends_with("Run the query again, then make the predictions again")));
            assert!(!s.may_write(cx));
            // And no new ones are made from a result that is old.
            s.front = 1;
            s.tables[1].behind.server = ago(11);
            s.look_at_files(false, cx);
            s.with_told(cx);
            assert!(s.tables.len() == 3 && s.notice.as_ref().is_some_and(|n| n.0.starts_with("No predictions were made.")), "{:?}", s.notice);
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    /// After 10 minutes the models on a result of a server could not be saved any more, and Run threw them away with every choice.
    #[gpui::test]
    fn a_model_outlives_the_age_of_its_result(cx: &mut gpui::TestAppContext) {
        let (dir, s, cx) = trained("model-old", cx);
        let to = dir.join("amps.model");
        s.update(cx, |s, cx| {
            s.tables[1].behind.server = ago(11);
            s.look_at_files(false, cx);
            assert!(s.tables[1].behind.old.is_some() && !s.may_write(cx));
            s.save_model(false, cx);
        });
        cx.simulate_new_path_selection(|_| Some(to.clone()));
        cx.run_until_parked();
        assert!(to.exists(), "{:?}", s.read_with(cx, |s, _| s.notice.clone()));
        // Run again: the choices stay, and the models are to be trained on the new rows.
        s.update(cx, |s, cx| {
            (s.tables[1].model, s.tables[1].keep_outliers) = (Some(0), true);
            s.ask(1, cx);
        });
        cx.run_until_parked();
        s.update(cx, |s, cx| {
            let t = &mut s.tables[1];
            assert!(t.behind.old.is_none() && t.model == Some(0) && t.keep_outliers);
            assert!(t.learn.target == Some(1) && t.learn.from == BTreeSet::from([0]) && t.learn.test == Test::Later && t.learn.out.is_none());
            // A file behind the result that changed still stops it, also after the age did.
            t.behind.server = ago(11);
            s.look_at_files(false, cx);
            assert!(s.may_write_model(cx));
            std::fs::write(dir.join("lot.csv"), "load,amps\n1,2\n").unwrap();
            assert!(!s.may_write_model(cx) && !s.may_write_model(cx));
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}
