//! The box plot and the bar chart of the picked column in the side panel (jobs 38 and 39): drawn, said in words, and
//! copied as text. The numbers and the words are the engine's (`entropy::boxplot`, `entropy::bars`), so the window, the copied
//! text, the report and `entropy box` and `entropy bars` say the same.

use entropy::bars::Order;
use entropy::sheet::short;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, relative};
use quarter_kit::{Kind, button, c, small_title};

use crate::state::{Entropy, Show, Table};

/// How many places a ring can stand at across a track.
pub(crate) const RING_PLACES: usize = 500;

/// Where the rings of the outliers stand on a track from `lo` to `hi`, from 0 to 1. Every outlier has a ring. Outliers that
/// lie within one place of each other share one, so a column of a million outliers draws at most `RING_PLACES` + 1 rings.
pub(crate) fn rings(outliers: &[f64], lo: f64, hi: f64) -> Vec<f32> {
    let at = |v: f64| if hi > lo { ((v - lo) / (hi - lo)).clamp(0., 1.) as f32 } else { 0.5 };
    let mut places: Vec<usize> = outliers.iter().filter(|v| v.is_finite()).map(|v| (at(*v) * RING_PLACES as f32).round() as usize).collect();
    places.sort_unstable();
    places.dedup();
    places.into_iter().map(|p| p as f32 / RING_PLACES as f32).collect()
}

impl Entropy {
    /// The box plot of the picked column, with one box for each group chosen under Compare groups.
    pub(crate) fn box_of(t: &Table) -> Result<entropy::boxplot::BoxPlot, String> {
        let by = t.groups.as_ref().map(|g| g.0).filter(|g| *g != t.picked);
        entropy::boxplot::boxplot(&t.sheet, t.picked, by)
    }

    /// The bar chart. Of a column of numbers with a group chosen under Compare groups: the rows of each group, or the mean of
    /// the column in each. Otherwise of the picked column itself: the rows of each word, or of each value of a column of codes.
    pub(crate) fn bars_of(t: &Table) -> Result<entropy::bars::Bars, String> {
        let k = t.sheet.columns.get(t.picked).ok_or("There is no column")?;
        match t.groups.as_ref().map(|g| g.0).filter(|g| *g != t.picked) {
            Some(g) if k.numbers().is_some() => entropy::bars::bars(&t.sheet, g, t.bars_mean.then_some(t.picked), t.bars_order),
            _ => entropy::bars::bars(&t.sheet, t.picked, None, t.bars_order),
        }
    }

    /// Whether the bars can be means: the picked column holds numbers and a group is chosen.
    fn bars_can_mean(t: &Table) -> bool {
        t.sheet.columns.get(t.picked).is_some_and(|k| k.numbers().is_some()) && t.groups.as_ref().is_some_and(|g| g.0 != t.picked)
    }

    /// Works out the box plot and the bar chart when they are on. They change with the groups as well as with the column.
    pub(crate) fn group_charts(t: &mut Table, show: Show) {
        let here = show == Show::Plot && t.over != Some(t.picked);
        t.boxes = (t.box_on && here).then(|| Self::box_of(t));
        t.bars = (t.bars_on && here).then(|| Self::bars_of(t));
    }

    pub fn copy_box(&mut self, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        match self.table().and_then(|t| t.boxes.as_ref()) {
            Some(Ok(p)) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(p.text()));
                self.say("Box plot copied as text.", true, cx);
            }
            _ => self.say("There is no box plot to copy.", false, cx),
        }
    }

    pub fn copy_bars(&mut self, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        match self.table().and_then(|t| t.bars.as_ref()) {
            Some(Ok(b)) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(b.text()));
                self.say("Bar chart copied as text.", true, cx);
            }
            _ => self.say("There is no bar chart to copy.", false, cx),
        }
    }

    /// The box plot in the side panel: a box for each group on one scale, the method, each box in words, what was left out.
    pub(crate) fn box_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text);
        let mut out = vec![div().pt_2().child(small_title(t, "Box plot")).into_any_element()];
        let on = d.box_on;
        out.push(div().flex().child(quarter_kit::pieces::chip(t, "box plot", "Box plot", on).px_3().debug_selector(|| "box-chip".into()).on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.box_on = !on)))).into_any_element());
        match &d.boxes {
            Some(Ok(p)) => {
                let (lo, hi) = p.span();
                let at = |v: f64| if hi > lo { ((v - lo) / (hi - lo)) as f32 } else { 0.5 };
                let place = |v: f64| relative(at(v) * 0.94 + 0.03);
                let wide = |a: f64, b: f64| relative(((at(b) - at(a)) * 0.94).max(0.004));
                let mut rows = div().flex().flex_col().gap_1().p_2().rounded(px(12.)).bg(c(t.surface_sunken));
                let mut shared = false;
                // The n beside each box is as wide as the longest one, so that it is never cut and the boxes stay on one scale.
                let n_wide = p.boxes.iter().map(|b| format!("n {}", b.n).len()).max().unwrap_or(3) as f32 * 0.62 * quarter_kit::scale::LABEL + 4.;
                for (i, b) in p.boxes.iter().enumerate() {
                    let mut track = div().relative().flex_1().min_w_0().h(px(18.))
                        // The whisker, its two ends, the box from Q1 to Q3, and the median across it.
                        .child(div().absolute().top(px(8.)).h(px(2.)).left(place(b.low)).w(wide(b.low, b.high)).bg(c(t.ink_3)))
                        .child(div().absolute().top(px(4.)).h(px(10.)).w(px(1.)).left(place(b.low)).bg(c(t.ink_3)))
                        .child(div().absolute().top(px(4.)).h(px(10.)).w(px(1.)).left(place(b.high)).bg(c(t.ink_3)))
                        .child(div().absolute().top(px(2.)).h(px(14.)).left(place(b.q1)).w(wide(b.q1, b.q3)).rounded_sm().bg(c(t.action).opacity(0.3)).border_1().border_color(c(t.action)))
                        .child(div().absolute().top(px(1.)).h(px(16.)).w(px(2.)).left(place(b.median)).bg(c(t.action)));
                    let r = rings(&b.outliers, lo, hi);
                    shared |= r.len() < b.outliers.len();
                    for r in r {
                        track = track.child(div().absolute().top(px(6.)).size(px(6.)).rounded_full().left(relative(r * 0.94 + 0.03)).border_1().border_color(c(t.removed_edge)));
                    }
                    let name = { let n = format!("box {i}"); move || n };
                    rows = rows.child(div().id(("box", i)).debug_selector(name).aria_label(SharedString::from(p.box_line(b))).flex().items_center().gap_2()
                        .child(div().flex_none().w(px(74.)).text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.3)).debug_selector({ let n = format!("box {i} name"); move || n }).child(b.name.clone()))
                        .child(track)
                        .child(div().flex_none().w(px(n_wide)).whitespace_nowrap().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(format!("n {}", b.n))));
                }
                out.push(rows.into_any_element());
                out.push(label(format!("From {} to {}{}. The box is Q1 to Q3 with the median; a ring is an outlier.{}", short(lo), short(hi), if p.unit.is_empty() { String::new() } else { format!(" {}", p.unit) }, if shared { " Outliers that lie very close together share one ring. The lines below give the outliers of each box and how many there are." } else { "" })).into_any_element());
                out.push(label(format!("{}.", entropy::boxplot::METHOD)).debug_selector(|| "box-method".into()).into_any_element());
                out.extend(p.boxes.iter().map(|b| div().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).line_height(relative(1.4)).child(p.box_line(b)).into_any_element()));
                let left = p.left_out_words();
                if !left.is_empty() {
                    out.push(div().text_color(c(t.changed_ink)).line_height(relative(1.4)).child(left).into_any_element());
                }
                out.extend(p.notes.iter().map(|n| label(n.clone()).into_any_element()));
                out.push(button(t, "copy-box", "Copy result", Some("copy"), Kind::Quiet, cx.listener(|s, _, _, cx| s.copy_box(cx))).debug_selector(|| "copy-box".into()).into_any_element());
            }
            Some(Err(e)) => out.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).debug_selector(|| "box-said".into()).child(format!("{e}.")).into_any_element()),
            None => out.push(label("Shows the median, the quartiles, the whiskers and the outliers of the column, with n. With it on, a column of words or of a few codes chosen under Compare groups gives one box for each group.".into()).into_any_element()),
        }
        out
    }

    /// The bar chart in the side panel: counts or means, in the order asked, with what was left out.
    pub(crate) fn bars_section(&self, d: &Table, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = &self.theme;
        let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text);
        let chip = |id: SharedString, words: SharedString, on: bool| quarter_kit::pieces::chip(t, id.clone(), words, on).px_3().debug_selector(move || id.to_string());
        let mut out = vec![div().pt_2().child(small_title(t, "Bar chart")).into_any_element()];
        let on = d.bars_on;
        out.push(div().flex().child(chip("bars-chip".into(), "Bar chart".into(), on).on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.bars_on = !on)))).into_any_element());
        if on {
            if Self::bars_can_mean(d) {
                let value = d.sheet.columns.get(d.picked).map_or(String::new(), |k| k.name.clone());
                out.push(div().flex().flex_wrap().gap_1p5()
                    .child(chip("bars-count".into(), "Count".into(), !d.bars_mean).on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.bars_mean = false))))
                    .child(chip("bars-mean".into(), format!("Mean of {value}").into(), d.bars_mean).on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.bars_mean = true))))
                    .into_any_element());
            }
            out.push(div().flex().flex_wrap().gap_1p5().children(Order::ALL.into_iter().map(|o| {
                chip(format!("bars-order {}", o.flag()).into(), o.button().into(), d.bars_order == o).on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.bars_order = o)))
            })).into_any_element());
        }
        match &d.bars {
            Some(Ok(b)) => {
                let heights: Vec<Option<f64>> = b.bars.iter().map(|x| b.height(x)).collect();
                let (lo, hi) = heights.iter().flatten().fold((0f64, 0f64), |(a, z), h| (a.min(*h), z.max(*h)));
                let at = |v: f64| if hi > lo { ((v - lo) / (hi - lo)) as f32 } else { 0. };
                out.push(label(b.headline()).into_any_element());
                let mut rows = div().flex().flex_col().gap_1().p_2().rounded(px(12.)).bg(c(t.surface_sunken));
                for (i, (x, h)) in b.bars.iter().zip(&heights).enumerate() {
                    let mut track = div().relative().flex_1().min_w_0().h(px(16.));
                    if let Some(h) = h {
                        let (a, z) = (at(0f64.min(*h)), at(0f64.max(*h)));
                        track = track.child(div().absolute().top(px(2.)).h(px(12.)).left(relative(a)).w(relative((z - a).max(0.004))).rounded_sm().bg(c(if *h < 0. { t.removed_edge } else { t.action })));
                    }
                    let name = { let n = format!("bar {i}"); move || n };
                    // The number of a bar stands on its own line under it, as wide as the bar and the space for its name, so that
                    // the count beside a mean is never cut. A label too long for the line wraps.
                    let line = div().flex().items_center().gap_2()
                        .child(div().flex_none().w(px(74.)).text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.3)).debug_selector({ let n = format!("bar {i} name"); move || n }).child(x.name.clone()))
                        .child(track);
                    let number = div().pl(px(82.)).child(div().debug_selector({ let n = format!("bar {i} label"); move || n }).font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).text_color(c(t.ink_2)).child(b.label(x)));
                    rows = rows.child(div().id(("bar", i)).debug_selector(name).aria_label(SharedString::from(format!("{}: {}", x.name, b.label(x)))).flex().flex_col().child(line).child(number));
                }
                out.push(rows.into_any_element());
                let left = b.left_out_words();
                if !left.is_empty() {
                    out.push(div().text_color(c(t.changed_ink)).line_height(relative(1.4)).child(left).into_any_element());
                }
                out.extend(b.notes.iter().map(|n| label(n.clone()).into_any_element()));
                out.push(button(t, "copy-bars", "Copy result", Some("copy"), Kind::Quiet, cx.listener(|s, _, _, cx| s.copy_bars(cx))).debug_selector(|| "copy-bars".into()).into_any_element());
            }
            Some(Err(e)) => out.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).debug_selector(|| "bars-said".into()).child(format!("{e}.")).into_any_element()),
            None => out.push(label("Shows how many rows each word of the column has. For a column of numbers with a column of words or of a few codes chosen under Compare groups: the rows of each group, or the mean of the column in each with its count.".into()).into_any_element()),
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The thirty rows of the tests of the engine: machines C, A, D and B in that order, "abc" in A, no number in D, and a
    /// 5 with no machine.
    const MACHINES: &str = "machine,thickness (mm)\nC,-50\nA,6\nD,\nB,1\nC,10\nA,7\nB,2\nC,10\nA,15\nB,3\nC,10\nA,36\nB,4\nC,11\nA,39\nB,5\nC,12\nA,40\nB,6\n,5\nA,41\nB,7\nA,abc\nA,42\nB,8\nA,43\nB,9\nA,47\nB,100\nA,49\n";

    fn file(name: &str, text: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("entropy-charts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(format!("{name}.csv"));
        std::fs::write(&f, text).unwrap();
        (dir, f)
    }

    fn open<'a>(f: &std::path::Path, cx: &'a mut gpui::TestAppContext) -> (gpui::Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        let f = f.to_path_buf();
        let (s, cx) = cx.add_window_view(move |window, cx| Entropy::new(vec![f], window, cx));
        cx.run_until_parked();
        (s, cx)
    }

    fn clipboard(cx: &mut gpui::VisualTestContext) -> String {
        cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default()
    }

    /// Scrolls the side panel until what is called `name` is in the window, and clicks it, as a person does.
    pub(crate) fn click(name: &'static str, cx: &mut gpui::VisualTestContext) {
        let high = cx.update(|w, _| w.viewport_size().height);
        let mut step = gpui::px(-240.);
        for _ in 0..60 {
            let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn"));
            let y = b.center().y;
            if y > gpui::px(8.) && y < high - gpui::px(40.) {
                cx.simulate_click(b.center(), gpui::Modifiers::none());
                cx.run_until_parked();
                return;
            }
            // Under the window: scroll down; over it: up.
            let down = y >= high - gpui::px(40.);
            if (down && step > gpui::px(0.)) || (!down && step < gpui::px(0.)) {
                step = -step;
            }
            let at = gpui::point(b.center().x, high * 0.7);
            cx.simulate_event(gpui::ScrollWheelEvent { position: at, delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), step)), ..Default::default() });
            cx.run_until_parked();
        }
        panic!("{name} could not be scrolled into the window");
    }

    /// Job 38 in the window: pick thickness, choose machine under Compare groups, click "Box plot". The boxes are those of
    /// the engine (worked out by hand there): C, A and B, with D named for having no number. Each box is drawn, the method
    /// is said, and Copy result puts the plot as text on the clipboard. Copy the result as text (Ctrl+Shift+C) puts it in
    /// the whole result as well.
    #[gpui::test]
    fn a_box_plot_of_each_machine_is_drawn_said_and_copied(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("boxes", MACHINES);
        let (s, cx) = open(&f, cx);
        assert_eq!(s.read_with(cx, |s, _| s.tables[0].picked), 1, "thickness is picked");
        s.update(cx, |s, cx| s.by_group(0, cx));
        cx.run_until_parked();
        click("box-chip", cx);
        let (names, q1, empty) = s.read_with(cx, |s, _| {
            let p = s.tables[0].boxes.clone().expect("the box plot is on").expect("and worked out");
            (p.boxes.iter().map(|b| b.name.clone()).collect::<Vec<_>>(), p.boxes[1].q1, p.empty_groups.clone())
        });
        assert_eq!((names, q1, empty), (vec!["C".to_string(), "A".into(), "B".into()], 25.5, vec!["D".to_string()]));
        for i in 0..3 {
            assert!(cx.debug_bounds(["box 0", "box 1", "box 2"][i]).is_some(), "box {i} is drawn");
        }
        assert!(cx.debug_bounds("box-method").is_some(), "the method is said");
        click("copy-box", cx);
        let text = clipboard(cx);
        for want in [entropy::boxplot::METHOD, "Q1 25.5", "outliers -50, 12", "D has no number, so it has no box"] {
            assert!(text.contains(want), "{want}: {text}");
        }
        assert!(s.read_with(cx, |s, _| s.notice.clone()).is_some_and(|(n, good)| good && n.contains("copied")));
        // Without the groups it is one box of all 28 numbers.
        s.update(cx, |s, cx| s.change(cx, |t| t.groups = None));
        let n = s.read_with(cx, |s, _| s.tables[0].boxes.clone().unwrap().unwrap().boxes.iter().map(|b| b.n).collect::<Vec<_>>());
        assert_eq!(n, [28]);
        s.update_in(cx, |s, w, cx| { let f = s.focus.clone(); w.focus(&f, cx) });
        cx.simulate_keystrokes("ctrl-shift-c");
        cx.run_until_parked();
        let all = clipboard(cx);
        assert!(all.contains("Box plot") && all.contains(entropy::boxplot::METHOD) && all.contains("Q1 5.75"), "{all}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Job 39 in the window: the bars of the machines, counted, then the mean of thickness in each with its count, in each
    /// order a person can ask for, and copied.
    #[gpui::test]
    fn the_bars_of_each_machine_are_drawn_in_the_order_asked_and_copied(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("bars", MACHINES);
        let (s, cx) = open(&f, cx);
        s.update(cx, |s, cx| s.by_group(0, cx));
        cx.run_until_parked();
        click("bars-chip", cx);
        let names = |s: &gpui::Entity<Entropy>, cx: &mut gpui::VisualTestContext| s.read_with(cx, |s, _| s.tables[0].bars.clone().expect("on").expect("worked out").bars.iter().map(|b| (b.name.clone(), b.rows, b.mean)).collect::<Vec<_>>());
        let got = names(&s, cx);
        assert_eq!(got.iter().map(|g| (g.0.as_str(), g.1)).collect::<Vec<_>>(), [("A", 12), ("B", 10), ("C", 6), ("D", 1)]);
        assert!(got.iter().all(|g| g.2.is_none()), "counts, not means");
        click("bars-mean", cx);
        let got = names(&s, cx);
        assert_eq!(got.iter().map(|g| (g.0.as_str(), g.2)).collect::<Vec<_>>(), [("A", Some(365. / 11.)), ("B", Some(14.5)), ("C", Some(0.5)), ("D", None)]);
        click("bars-order name", cx);
        assert_eq!(names(&s, cx).iter().map(|g| g.0.as_str()).collect::<String>(), "ABCD");
        click("bars-order file", cx);
        assert_eq!(names(&s, cx).iter().map(|g| g.0.as_str()).collect::<String>(), "CADB");
        click("bars-order smallest", cx);
        assert_eq!(names(&s, cx).iter().map(|g| g.0.as_str()).collect::<String>(), "CBAD", "no number stands last");
        for i in 0..4 {
            assert!(cx.debug_bounds(["bar 0", "bar 1", "bar 2", "bar 3"][i]).is_some(), "bar {i} is drawn");
        }
        // Review: the count beside each mean is not cut off. Each label is as wide as its text, or wraps onto more lines. The
        // test window lays out each sign 0.6 of the size of the text wide, as a mono font does.
        let b = s.read_with(cx, |s, _| s.tables[0].bars.clone().unwrap().unwrap());
        let size = quarter_kit::scale::LABEL;
        for (i, x) in b.bars.iter().enumerate() {
            let r = cx.debug_bounds(["bar 0 label", "bar 1 label", "bar 2 label", "bar 3 label"][i]).unwrap_or_else(|| panic!("bar {i} label is not drawn"));
            let (wide, high) = (f32::from(r.size.width), f32::from(r.size.height));
            let lines = (high / (size * 1.4)).round().max(1.);
            let need = b.label(x).chars().count() as f32 * 0.6 * size;
            assert!(wide * lines >= need - 0.5, "bar {i}: \"{}\" needs {need} px and has {wide} px on {lines} line(s)", b.label(x));
        }
        click("copy-bars", cx);
        let text = clipboard(cx);
        for want in ["Mean of thickness (mm) for each machine, smallest first", "n 11 of 12 rows", "no number", "1 row has no machine"] {
            assert!(text.contains(want), "{want}: {text}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A column of words has counts and no box, and the window says why. A column of ten thousand values is refused in words.
    #[gpui::test]
    fn the_window_says_why_there_is_no_box_and_no_bars(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("words", MACHINES);
        let (s, cx) = open(&f, cx);
        s.update(cx, |s, cx| s.change(cx, |t| { t.picked = 0; t.box_on = true; t.bars_on = true; }));
        cx.run_until_parked();
        let (said, counts) = s.read_with(cx, |s, _| { let t = &s.tables[0]; (t.boxes.clone().unwrap().unwrap_err(), t.bars.clone().unwrap().unwrap().bars.len()) });
        assert!(said.contains("machine holds words"), "{said}");
        assert_eq!(counts, 4, "a column of words is counted");
        assert!(cx.debug_bounds("box-said").is_some(), "the reason is drawn");
        let many: String = std::iter::once("id,v\n".to_string()).chain((0..10_000).map(|i| format!("k{i},{}\n", i % 7))).collect();
        let (dir2, f2) = file("many", &many);
        let (s, cx) = open(&f2, cx);
        s.update(cx, |s, cx| s.change(cx, |t| { t.picked = 0; t.bars_on = true; }));
        cx.run_until_parked();
        let said = s.read_with(cx, |s, _| s.tables[0].bars.clone().unwrap().unwrap_err());
        assert!(said.contains("10000 different values") && said.contains("at most 100"), "{said}");
        assert!(cx.debug_bounds("bars-said").is_some(), "the reason is drawn");
        // A column of one number has no box, and says so.
        let (dir3, f3) = file("one", "id,x\n1,\n2,7.5\n3,\n");
        let (s, cx) = open(&f3, cx);
        // Nothing can be drawn, so the table opens on Rows; Curves (Ctrl+1) shows the side panel with the box plot.
        s.update_in(cx, |s, w, cx| s.command("view.curves", w, cx));
        s.update(cx, |s, cx| s.change(cx, |t| { t.picked = 1; t.box_on = true; }));
        cx.run_until_parked();
        let said = s.read_with(cx, |s, _| s.tables[0].boxes.clone().unwrap().unwrap_err());
        assert!(said.contains("only one number"), "{said}");
        for d in [dir, dir2, dir3] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Review: a ring stands for every outlier, however many there are. Here 10000 values are 10, so Q1 and Q3 are 10 and the
    /// IQR is 0: every other value is an outlier. 1000 lie from 0 to 1, 500 more are 0, and one is 1000, the highest.
    #[test]
    fn every_outlier_has_a_ring() {
        let mut v: Vec<f64> = vec![10.; 10_000];
        v.extend((0..1000).map(|i| i as f64 / 1000.));
        v.extend(std::iter::repeat_n(0., 500));
        v.push(1000.);
        let b = entropy::boxplot::one("x", &v).unwrap();
        assert_eq!((b.q1, b.q3, b.outliers.len()), (10., 10., 1501));
        let r = rings(&b.outliers, b.min, b.max);
        assert!(r.len() <= RING_PLACES + 1, "{} rings", r.len());
        for o in &b.outliers {
            let at = ((o - b.min) / (b.max - b.min)) as f32;
            assert!(r.iter().any(|x| (x - at).abs() <= 1. / RING_PLACES as f32), "{o} has no ring");
        }
    }

    /// Review: a column of numbers that holds a few codes (station 1 and 2) can be the groups in the window, as it can on the
    /// command line: one box for each code, and the mean in each with its count. The codes stand first and rise, so the window
    /// takes them for the x-axis, and they are offered all the same. The control chart and capability take the codes as
    /// subgroups too: 4, 5, 6 and 9, 7, 8 have a pooled deviation of 1 with 4 degrees of freedom, so sigma is 1 / c4(5) = 1.063846
    /// and Cpk against 0 and 20 is 6.5 / (3 x 1.063846) = 2.0366. As single readings it would be another number.
    #[gpui::test]
    fn a_column_of_codes_can_be_the_groups(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("codes", "station,x\n1,4\n1,5\n1,6\n2,9\n2,7\n2,8\n");
        let (s, cx) = open(&f, cx);
        assert_eq!(s.read_with(cx, |s, _| (s.tables[0].picked, s.tables[0].over)), (1, Some(0)));
        click("box-chip", cx);
        // Back to the top of the panel, as a person scrolls: the chip of the groups is above the box plot.
        let at = gpui::point(cx.debug_bounds("box-chip").unwrap().center().x, cx.update(|w, _| w.viewport_size().height) * 0.7);
        cx.simulate_event(gpui::ScrollWheelEvent { position: at, delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(10_000.))), ..Default::default() });
        cx.run_until_parked();
        click("by 0", cx);
        let groups = s.read_with(cx, |s, _| match &s.tables[0].groups { Some((0, Some(Ok(a)))) => a.groups.iter().map(|g| g.name.clone()).collect::<Vec<_>>(), g => panic!("{g:?}") });
        assert_eq!(groups, ["1", "2"]);
        let boxes = s.read_with(cx, |s, _| s.tables[0].boxes.clone().unwrap().unwrap().boxes.iter().map(|b| (b.name.clone(), b.n)).collect::<Vec<_>>());
        assert_eq!(boxes, [("1".to_string(), 3), ("2".into(), 3)]);
        click("bars-chip", cx);
        click("bars-mean", cx);
        let means = s.read_with(cx, |s, _| s.tables[0].bars.clone().unwrap().unwrap().bars.iter().map(|b| (b.name.clone(), b.mean, b.n)).collect::<Vec<_>>());
        assert_eq!(means, [("2".to_string(), Some(8.), 3), ("1".into(), Some(5.), 3)]);
        s.update(cx, |s, cx| s.change(cx, |t| t.control_on = true));
        cx.run_until_parked();
        let (control, cap) = s.read_with(cx, |s, _| {
            let t = &s.tables[0];
            (t.control.clone().expect("on").expect("worked out"), Entropy::cap_with(t, Some(0.), Some(20.)).unwrap())
        });
        assert_eq!(control.kind, entropy::control::Kind::Subgroups);
        assert_eq!(control.points.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["subgroup 1", "subgroup 2"]);
        assert!((control.sigma - 1.063846).abs() < 1e-5 && (cap.within - control.sigma).abs() < 1e-12, "{} {}", control.sigma, cap.within);
        assert!((cap.cpk.unwrap() - 2.0366).abs() < 1e-3, "{:?}", cap.cpk);
        // The report of the window has the two subgroups, and nothing is said of single values.
        let page = s.read_with(cx, |s, _| crate::table_out::table_report(&s.tables[0]).plain());
        assert!(page.contains("X-bar") && !page.contains("single values"), "{page}");
        // With every chart off again, the column that is chosen stays in the list, so that it can be taken off.
        s.update(cx, |s, cx| s.change(cx, |t| { t.box_on = false; t.bars_on = false; t.control_on = false; }));
        cx.run_until_parked();
        assert!(cx.debug_bounds("by 0").is_some(), "the chosen column is still offered");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Second review: with no chart on, Compare groups is as it was before the charts: columns of up to 40 words, and no
    /// numbers. With a chart on, a column of numbers is offered only when its values repeat. A measurement is no group.
    #[gpui::test]
    fn a_measurement_is_not_offered_as_groups(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let rows: String = (0..45).map(|i| format!("{},{},{},k{i}\n", (i * 7) % 47, i % 3, 100.5 - i as f64)).collect();
        let (dir, f) = file("measured", &format!("x,lane,y,id\n{rows}"));
        let (s, cx) = open(&f, cx);
        assert_eq!(s.read_with(cx, |s, _| (s.tables[0].picked, s.tables[0].over)), (0, None));
        let offered = |cx: &mut gpui::VisualTestContext| ["by 1", "by 2", "by 3"].map(|n| cx.debug_bounds(n).is_some());
        assert_eq!(offered(cx), [false, false, false], "no chart: no codes, and no column of 45 words");
        click("box-chip", cx);
        assert_eq!(offered(cx), [true, false, true], "a chart: the code and the words, not the measurement");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Second review: a long name of a box or a bar is not cut off. It wraps under itself, so names with the same start can
    /// be told apart.
    #[gpui::test]
    fn a_long_name_of_a_box_or_a_bar_is_not_cut(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let names = ["Reflow oven north, shift one", "REFLOW_OVEN_NORTH_SHIFT_TWO"];
        let (dir, f) = file("long", &format!("line,v\n\"{a}\",1\n\"{a}\",2\n{b},3\n{b},4\n", a = names[0], b = names[1]));
        let (s, cx) = open(&f, cx);
        s.update(cx, |s, cx| s.by_group(0, cx));
        cx.run_until_parked();
        click("box-chip", cx);
        click("bars-chip", cx);
        click("bars-order file", cx);
        let size = quarter_kit::scale::LABEL;
        for (at, name) in [("box 0 name", names[0]), ("box 1 name", names[1]), ("bar 0 name", names[0]), ("bar 1 name", names[1])] {
            let r = cx.debug_bounds(at).unwrap_or_else(|| panic!("{at} is not drawn"));
            let (wide, high) = (f32::from(r.size.width), f32::from(r.size.height));
            let lines = (high / (size * 1.3)).round().max(1.);
            let need = name.chars().count() as f32 * 0.6 * size;
            assert!(wide * lines >= need - 0.5, "{at}: \"{name}\" needs {need} px and has {wide} px on {lines} line(s)");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Second review: a table of mostly words that is cut says so under the box plot and the bar chart, and in the copy.
    #[gpui::test]
    fn a_cut_table_of_words_says_so_in_the_window(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("cutwords", "serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\nA102,S1,ann,pass,3");
        let (s, cx) = open(&f, cx);
        assert_eq!(s.read_with(cx, |s, _| s.tables[0].picked), 4, "value is picked");
        s.update(cx, |s, cx| s.by_group(1, cx));
        cx.run_until_parked();
        click("box-chip", cx);
        click("bars-chip", cx);
        let (boxes, bars) = s.read_with(cx, |s, _| (s.tables[0].boxes.clone().unwrap().unwrap(), s.tables[0].bars.clone().unwrap().unwrap()));
        for (notes, whole) in [(boxes.notes, !boxes.not_whole), (bars.notes, !bars.not_whole)] {
            assert!(!whole && notes.iter().any(|n| n.contains("without a line end")), "{notes:?}");
        }
        click("copy-box", cx);
        let text = clipboard(cx);
        assert!(text.contains("without a line end"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Third review: the cut table says so on every page of the window that judges it, at the top of the table and in the
    /// report, not only on the two charts.
    #[gpui::test]
    fn a_cut_table_of_words_is_not_judged_in_the_window(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("cutjudged", "serial,station,operator,result,value\nA100,S1,ann,pass,1.5\nA101,S2,bob,fail,2.5\nA102,S1,ann,pass,3");
        let (s, cx) = open(&f, cx);
        s.read_with(cx, |s, _| {
            let (t, why) = (&s.tables[0], "without a line end");
            assert_eq!(t.picked, 4, "value is picked");
            for (page, said) in [("control", Entropy::control_of(t).err()), ("capability", Entropy::cap_with(t, Some(0.), Some(10.)).err()), ("normality", Entropy::norm_of(t).err()), ("mean", Entropy::mean_of(t).err())] {
                assert!(said.as_deref().is_some_and(|e| e.contains(why)), "{page}: {said:?}");
            }
            let gaps = Entropy::hist_of(t).unwrap().gaps;
            assert!(gaps.iter().any(|g| g.contains(why)), "histogram: {gaps:?}");
            assert!(t.sheet.notes.iter().any(|n| n.contains(why)), "over the table: {:?}", t.sheet.notes);
            let not_read = crate::table_out::table_report(t).not_read;
            assert!(not_read.iter().any(|n| n.contains(why)), "report: {not_read:?}");
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Third review: a column of dates is named by its dates, and another unit would move them. No unit is offered for it.
    #[gpui::test]
    fn a_column_of_dates_is_offered_no_other_unit(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (dir, f) = file("units", "t (s),day\n1,2026-01-01\n2,2026-01-02\n4,2026-01-03\n");
        let (s, cx) = open(&f, cx);
        s.update(cx, |s, cx| s.change(cx, |t| { t.over = None; t.picked = 0; }));
        cx.run_until_parked();
        assert!(cx.debug_bounds("unit h").is_some(), "seconds can be hours");
        s.update(cx, |s, cx| s.change(cx, |t| t.picked = 1));
        cx.run_until_parked();
        assert!(s.read_with(cx, |s, _| s.tables[0].sheet.columns[1].dates), "the reader takes the column for dates");
        assert!(cx.debug_bounds("unit h").is_none(), "a date cannot");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Real use in the window: the UCI SECOM data (1567 runs of a semiconductor line), which we did not make. It is on the
    /// test computer only, so it is ignored elsewhere. Open secom_labels.data, click "Bar chart" and "Copy result"; open secom.data,
    /// click "Box plot" and "Copy result". Run: lt.sh real-try "-p entropy-ui --bin entropy-app secom -- --include-ignored --nocapture" kernel/samples/real-try
    #[gpui::test]
    #[ignore = "the SECOM folder is on the test computer only"]
    fn the_secom_data_in_the_window(cx: &mut gpui::TestAppContext) {
        let at = std::path::Path::new("/home/worker/kernel/samples/real-try/entropy/secom");
        if !at.join("secom.data").exists() {
            println!("no SECOM folder here: nothing was opened");
            return;
        }
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = open(&at.join("secom_labels.data"), cx);
        let (picked, over) = s.read_with(cx, |s, _| (s.tables[0].picked, s.tables[0].over));
        println!("secom_labels.data: picked column {picked}, x-axis {over:?}");
        click("bars-chip", cx);
        click("copy-bars", cx);
        let text = clipboard(cx);
        println!("== Bar chart, copied from the window\n{text}");
        assert!(text.contains("1463 (93.4 %)") && text.contains("104 (6.6 %)"), "{text}");
        let (s, cx) = open(&at.join("secom.data"), cx);
        println!("secom.data: picked column {}", s.read_with(cx, |s, _| s.tables[0].picked));
        click("box-chip", cx);
        click("copy-box", cx);
        let text = clipboard(cx);
        println!("== Box plot, copied from the window\n{text}");
        assert!(text.contains(entropy::boxplot::METHOD) && text.contains("Box plot of Column 1"), "{text}");
    }

    /// The buttons call the functions that the tests call.
    #[test]
    fn the_buttons_copy_and_the_side_panel_draws_both() {
        let src = include_str!("charts.rs").split("#[cfg(test)]").next().unwrap();
        assert!(src.contains("s.copy_box(cx)") && src.contains("s.copy_bars(cx)"), "the copy buttons");
        let view = include_str!("view.rs").split("#[cfg(test)]").next().unwrap();
        assert!(view.contains("self.box_section(d, cx)") && view.contains("self.bars_section(d, cx)"), "the side panel");
        assert!(!view.contains("A box plot is not there yet"), "the old words");
    }
}
