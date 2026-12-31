//! How Entropy looks: its first page, a table with its curves, and what there is to say about a column.

use entropy::by_part::Answer;
use entropy::fit::MODELS;
use entropy::sample::{BOM, SAMPLES};
use entropy::sheet::{Cells, short};
use gpui::{AnyElement, Context, Div, FontWeight, Render, Role, SharedString, Stateful, Window, canvas, div, fill, point, prelude::*, px, relative, size};
use quarter_kit::FollowsFocus;
use quarter_kit::chart::INKS;
use quarter_kit::{Kind, button, c, control, icon, icon_button, key_text, small_title};

use crate::state::{Entropy, Page, Show, Table};

/// Five digits are enough to read; the rest is in the table.
fn neat(v: f64) -> String {
    if v == 0. || !v.is_finite() {
        return short(v);
    }
    let k = 10f64.powf(4. - v.abs().log10().floor());
    short((v * k).round() / k)
}

/// The most parts that the list on the page shows, and the most columns to choose from. A saved report has all parts.
const MOST_PARTS: usize = 200;
const MOST_COLUMNS: usize = 60;

/// One icon for each example.
fn sample_icon(id: &str) -> &'static str {
    match id {
        "motor" => "cpu",
        "cooling" => "flask-conical",
        _ => "ruler",
    }
}

/// The grey fill of a quiet control, and what it turns to under the pointer.
pub fn soft(t: &quarter_shell::theme::Theme) -> gpui::Hsla {
    c(quarter_kit::tokens::colour(t, "fill"))
}

pub fn soft_hover(t: &quarter_shell::theme::Theme) -> gpui::Hsla {
    c(quarter_kit::tokens::colour(t, "fill_hover"))
}

/// The white of a pill that stands on the grey.
pub fn pill_white(t: &quarter_shell::theme::Theme) -> gpui::Hsla {
    c(quarter_kit::tokens::colour(t, "pill"))
}

/// A page of the work area: regions with room between them and around them, on the window grey.
pub fn page(t: &quarter_shell::theme::Theme) -> Div {
    quarter_kit::dock::page(t).gap(px(quarter_kit::scale::GAP)).flex_1().min_h_0().min_w_0()
}

impl Entropy {
    fn bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        quarter_kit::menu::keep(&self.menu, &t, quarter_kit::menu::menus(crate::state::COMMANDS.iter().filter(|(id, _, _)| self.in_menu(id)).map(|(id, title, _)| (*id, *title, self.key_of(id, cx)))), cx);
        // The same top bar on every page, as in every app: the mark, the name in the Quarter lettering and the menus.
        // Start and Settings are on the rail.
        div().flex().flex_1().min_w_0().items_center().gap_1()
            .child(quarter_kit::titlebar::lead(&t, "entropy", "Entropy", self.menu.clone()))
            .child(div().flex_1())
            .when(self.jobs > 0, |d| d.child(quarter_kit::busy(&t, "entropy", self.jobs, cx)))
            .when(self.page != Page::Home, |d| d.child(control(icon_button(&t, "open-table", "folder-open", format!("Open file   {}", key_text(&self.key_of("file.open", cx))), false, cx.listener(|s, _, _, cx| s.ask_open(cx))), cx)))
            .child(div().w(px(6.)))
            .into_any_element()
    }

    /// The one rail at the left of every page of Entropy, as in every app: Start, Examples, what can be made (each with a
    /// sign of its own), the tables that are open, and Settings at the foot.
    fn rail(&self, window: &Window, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let home = self.page == Page::Home;
        let tool = |id: &'static str, name: &'static str, words: &'static str, on: bool, go: fn(&mut Entropy, &mut Context<Entropy>)| {
            quarter_kit::pieces::rail_item(t, id, name, words, on, cx.listener(move |s, _, _, cx| go(s, cx))).into_any_element()
        };
        let mut tools = vec![
            tool("rail-lists", "columns-2", "Compare two lists", self.page == Page::Lists, |s, cx| s.begin_lists(cx)),
            tool("rail-units", "cpu", "Boards from Voltage", self.page == Page::Units, |s, cx| if s.units.is_some() { s.page = Page::Units; cx.notify() } else { s.ask_units(cx) }),
            tool("rail-book", "book-open", "Notebook", self.page == Page::Book, |s, cx| if s.book.is_some() { s.page = Page::Book; cx.notify() } else { s.new_book(cx) }),
            tool("rail-flow", "list-tree", "Pipeline", self.page == Page::Flow, |s, cx| if s.pipe.is_some() { s.page = Page::Flow; cx.notify() } else { s.new_flow(cx) }),
            tool("rail-clean", "layers", "Clean a table step by step", self.page == Page::Clean, |s, cx| s.begin_clean(cx)),
            tool("rail-analyses", "grid-3x3", "All analyses", self.page == Page::Analyses, |s, cx| s.begin_analyses(cx)),
            tool("rail-server", "link", "Connect to Postgres", false, |s, cx| s.ask_server(cx)),
        ];
        // The tables that are open: one place, so Start never hides work.
        if !self.tables.is_empty() {
            tools.push(div().h(px(quarter_kit::scale::S3)).into_any_element());
            tools.push(tool("rail-open", "database", "Tables that are open", self.page == Page::Table, |s, cx| { s.page = Page::Table; s.draw(cx); cx.notify() }));
        }
        let (me, gear) = (cx.entity().downgrade(), cx.entity().downgrade());
        quarter_kit::pieces::app_rail(t, window, home, tools, None, move |_, _, cx| _ = me.update(cx, |s, cx| { s.page = Page::Home; cx.notify() }), move |_, cx| _ = gear.update(cx, |s, cx| s.settings("look", cx)))
    }

    fn first_page(&self, window: &Window, cx: &Context<Self>) -> Div {
        use quarter_kit::pieces::{examples_page, examples_shown, recent_by_day, tile_card, welcome_with};
        let t = &self.theme;
        let opener = cx.entity().downgrade();
        let recent = recent_by_day(t, &self.recent, |f| match f.extension().and_then(|e| e.to_str()) {
            Some("ipynb") => ("book-open", "Notebook".into()),
            Some("flow") => ("list-tree", "Pipeline".into()),
            _ => ("database", "Table".into()),
        }, move |f, _, cx| _ = opener.update(cx, |s, cx| s.open(f, cx)));
        // The same start as every app: Start, one line, the main button in blue and the other grey, Recent below.
        // What can be made is on the rail, each with a sign of its own.
        let main = if examples_shown(window) {
            examples_page(t, "Tables to open, and two lists to compare. Your files stay on this computer.", div().pt_4().flex().flex_wrap().max_w(px(720.)).gap(px(quarter_kit::scale::S3))
                .child(tile_card(t, "bom", BOM.0, format!("{} First you choose a folder for the two files.", BOM.1), "columns-2").on_click(cx.listener(|s, _, _, cx| s.ask_boms(cx))))
                .children(SAMPLES.iter().map(|x| tile_card(t, x.id, x.title, x.about, sample_icon(x.id)).on_click(cx.listener(move |s, _, _, cx| s.open_sample(x, cx))))))
            .into_any_element()
        } else {
            welcome_with(t, "Open a table and see what is in it, or see what changed between two versions of a list. The examples are made-up data.", [
                button(t, "open", "Open file…", Some("folder-open"), Kind::Primary, cx.listener(|s, _, _, cx| s.ask_open(cx))).into_any_element(),
                button(t, "start-example", "Try fitting a curve", Some("flask-conical"), Kind::Quiet, cx.listener(|s, _, _, cx| s.open_sample(crate::state::worked(), cx))).debug_selector(|| "start-example".into()).into_any_element(),
                button(t, "start-compare", "Compare two lists…", Some("columns-2"), Kind::Quiet, cx.listener(|s, _, _, cx| s.begin_lists(cx))).debug_selector(|| "start-compare".into()).into_any_element(),
                button(t, "start-compare-example", "Try comparing example lists…", Some("flask-conical"), Kind::Quiet, cx.listener(|s, _, _, cx| s.ask_boms(cx))).debug_selector(|| "start-compare-example".into()).into_any_element(),
                button(t, "start-clean-example", "Try cleaning a table", Some("flask-conical"), Kind::Quiet, cx.listener(|s, _, _, cx| s.clean_example(cx))).debug_selector(|| "start-clean-example".into()).into_any_element(),
                button(t, "start-analyses", "Choose an analysis…", Some("grid-3x3"), Kind::Quiet, cx.listener(|s, _, _, cx| s.begin_analyses(cx))).debug_selector(|| "start-analyses".into()).into_any_element(),
                button(t, "sql", "New SQL query", Some("database"), Kind::Quiet, cx.listener(|s, _, _, cx| s.new_question("", cx))).into_any_element(),
            ], recent)
            .into_any_element()
        };
        // With work open, its tabs stay above the start page: the way back to a table is its tab (gate blocker 8).
        div().flex().flex_col().flex_1().min_h_0().w_full().bg(c(t.bg)).when(self.start_shows_tabs(), |d| d.child(div().flex_none().px_2().pt_2().child(self.tabs(cx)))).child(div().flex().flex_1().min_h_0().child(main))
    }

    /// Whether the start page shows the tabs: when a table, a notebook, a pipeline, a comparison or boards are open.
    pub fn start_shows_tabs(&self) -> bool {
        !self.tables.is_empty() || self.book.is_some() || self.pipe.is_some() || self.lists.is_some() || self.units.is_some() || self.clean.is_some()
    }

    /// The values of a column as small bars, from the least to the most.
    fn bars(v: Vec<u32>, ink: gpui::Hsla) -> impl IntoElement {
        canvas(|_, _, _| (), move |b, (), w, _| {
            let most = v.iter().copied().max().unwrap_or(0).max(1) as f32;
            let wide = f32::from(b.size.width) / v.len().max(1) as f32;
            for (i, n) in v.iter().enumerate().filter(|x| *x.1 > 0) {
                let h = (f32::from(b.size.height) * (*n as f32 / most).sqrt()).max(1.);
                w.paint_quad(fill(gpui::Bounds::new(point(b.left() + px(i as f32 * wide), b.bottom() - px(h)), size(px((wide - 0.5).max(0.5)), px(h))), ink));
            }
        })
        .size_full()
    }

    /// The tabs: every table and question, the notebook and the pipeline.
    pub fn tabs(&self, cx: &Context<Self>) -> quarter_kit::follow::Follow {
        let t = &self.theme;
        let shape = |id: gpui::ElementId, name: String, glyph: &'static str, on: bool| quarter_kit::tabs::tab(t, id, SharedString::from(name.clone()), on).child(icon(glyph, 14., c(t.ink_2))).child(div().max_w(px(210.)).truncate().child(name));
        div().id("tabs").flex().flex_none().items_center().gap_1().px_2().py_1p5().bg(c(t.surface)).rounded(px(quarter_kit::dock::RADIUS)).overflow_x_scroll().follows_focus()
            .children(self.tables.iter().enumerate().map(|(i, x)| {
                shape(("tab", i).into(), x.name.clone(), if x.file().is_some() { "database" } else { "search" }, self.page == Page::Table && i == self.front)
                    .child(quarter_kit::tabs::close(t, ("tab-x", i)).on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.close(i, cx);
                    })))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        (s.front, s.page) = (i, Page::Table);
                        s.draw(cx);
                        cx.notify();
                    }))
            }))
            .children(self.book.as_ref().map(|b| shape("tab-book".into(), b.title.clone(), "book-open", self.page == Page::Book).child(quarter_kit::tabs::close(t, "book-x").on_click(cx.listener(|s, _, _, cx| {
                cx.stop_propagation();
                s.close_book(cx);
            }))).on_click(cx.listener(|s, _, _, cx| {
                s.page = Page::Book;
                cx.notify();
            }))))
            .children(self.pipe.as_ref().map(|p| shape("tab-flow".into(), p.title.clone(), "list-todo", self.page == Page::Flow).child(quarter_kit::tabs::close(t, "flow-x").on_click(cx.listener(|s, _, _, cx| {
                cx.stop_propagation();
                s.close_flow(cx);
            }))).on_click(cx.listener(|s, _, _, cx| {
                s.page = Page::Flow;
                cx.notify();
            }))))
            .children(self.lists.as_ref().map(|l| shape("tab-lists".into(), l.title(), "columns-2", self.page == Page::Lists).child(quarter_kit::tabs::close(t, "lists-x").on_click(cx.listener(|s, _, _, cx| {
                cx.stop_propagation();
                s.close_lists(cx);
            }))).on_click(cx.listener(|s, _, _, cx| {
                s.page = Page::Lists;
                cx.notify();
            }))))
            .children(self.units.as_ref().map(|u| shape("tab-units".into(), u.title(), "list-todo", self.page == Page::Units).child(icon_button(t, "units-x", "x", "Close", false, cx.listener(|s, _, _, cx| {
                cx.stop_propagation();
                s.close_units(cx);
            }))).on_click(cx.listener(|s, _, _, cx| {
                s.page = Page::Units;
                cx.notify();
            }))))
            .children(self.clean.as_ref().map(|k| shape("tab-clean".into(), k.title(), "layers", self.page == Page::Clean).on_click(cx.listener(|s, _, _, cx| {
                s.page = Page::Clean;
                cx.notify();
            }))))
            .child(icon_button(t, "tab-new", "plus", format!("New SQL query   {}", key_text(&self.key_of("file.new-question", cx))), false, cx.listener(|s, _, _, cx| s.new_question("", cx))))
    }

    /// The question over its table: what stands here is what is shown below.
    fn question(&self, d: &Table, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        // The filled pill is for the one main action: Run leads only when there is something to run.
        let typed = d.ask.as_ref().is_some_and(|a| !a.read(cx).text().trim().is_empty());
        quarter_kit::dock::region(t).flex().flex_col().flex_none()
            .child(div().flex().items_center().gap_2().px_3().py_3()
                .child({
                    // One very round white pill on the soft shadow. A query of several lines rounds less, so that it stays a box.
                    let tall = d.ask.as_ref().is_some_and(|a| a.read(cx).text().contains('\n'));
                    quarter_kit::pieces::search_pill(t, div().id("ask").max_h(px(200.)).overflow_y_scroll().children(d.ask.clone())).h_auto().min_h(px(40.)).py(px(6.)).when(tall, |p| p.rounded(px(20.)))
                })
                .child(if d.running { button(t, "ask-stop", "Stop", Some("square"), Kind::Quiet, cx.listener(|s, _, _, cx| s.stop_query(s.front, cx))) } else { button(t, "ask-run", "Run", Some("play"), if typed { Kind::Primary } else { Kind::Quiet }, cx.listener(|s, _, _, cx| s.ask(s.front, cx))) }))
            .child(match &d.said {
                // "120 rows, 2 columns" of a file only says what the Columns head says; what a query took is new, and is said.
                // So is the answer to Run on the question a file or an example was opened with, or Run seems to do nothing.
                Ok(x) if x.ends_with(" ms") || x.ends_with("as opened") || x.ends_with("as read from the file") =>div().px_4().pb_2().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(x.clone()),
                Ok(_) => div(),
                Err(e) => div().flex().items_start().gap_2().px_3().py_2().mx_2().mb_2().rounded_lg().bg(c(t.removed_bg)).text_color(c(t.removed_ink)).child(icon("circle-x", 15., c(t.removed_edge))).child(div().flex_1().min_w_0().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.45)).child(e.clone())),
            })
            // The files behind an answer changed. A tab of a file says it by itself and is read again.
            .children(d.behind.old.as_ref().filter(|_| d.file().is_none()).map(|why| div().debug_selector(|| "answer-old".into()).flex().items_start().gap_2().px_3().py_2().mx_2().mb_2().rounded_lg().bg(c(t.changed_bg)).child(icon("alert", 15., c(t.changed_edge))).child(div().flex_1().min_w_0().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.45)).child(format!("{why}.")))))
    }

    /// A query tab with no answer yet: a query to begin with, or the way to a first table.
    fn empty_query(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let (line, action) = match self.sql.tables.first() {
            Some(x) => {
                let q = self.sql.starter(&x.name);
                let put = q.clone();
                let run = button(t, "query-first", "Run this query", Some("play"), Kind::Quiet, cx.listener(move |s, _, _, cx| {
                    if let Some(a) = s.table().and_then(|t| t.ask.clone()) {
                        a.update(cx, |a, cx| a.set(&put, cx));
                        s.ask(s.front, cx);
                    }
                }));
                (format!("Type a query above and click Run. Use the names of the tables on the left, for example: {q}"), run.debug_selector(|| "query-first".into()).into_any_element())
            }
            None => {
                let open = button(t, "query-open", "Open file…", Some("folder-open"), Kind::Primary, cx.listener(|s, _, _, cx| s.ask_open(cx)));
                let example = button(t, "query-example", "Try an example", Some("flask-conical"), Kind::Quiet, cx.listener(|s, _, _, cx| s.open_sample(crate::state::worked(), cx)));
                ("There is no table to query yet. Open a file or an example first. Its name in SQL then appears on the left.".to_string(), div().flex().gap_2().child(open).child(example).into_any_element())
            }
        };
        quarter_kit::dock::region(t).flex().flex_1().child(quarter_kit::message(t, "database", "SQL query", &[line], Some(action)))
    }

    /// What to do next, over an example.
    fn next_line(&self, d: &Table) -> Option<Div> {
        let t = &self.theme;
        let words = crate::state::next_step(d)?;
        Some(div().debug_selector(|| "next-step".into()).flex().flex_none().items_start().gap_2().px_4().py_2().rounded(px(12.)).bg(soft(t)).child(icon("info", 15., c(t.ink_2))).child(div().flex_1().min_w_0().line_height(relative(1.4)).child(words)))
    }

    /// Everything in one room: the files at the left, the tabs in the middle, and what is known about the one in front.
    fn work_page(&self, window: &Window, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        // Models has its own list of columns. In a narrow window it takes the room of the panels at both sides,
        // but never of the box for the address of a server.
        let room = self.page == Page::Table && self.show == Show::Models && self.sql.address.is_none() && window.viewport_size().width < px(1300.);
        let middle = match (self.page, self.table()) {
            (Page::Book, _) => self.book_page(cx),
            (Page::Flow, _) => self.flow_page(cx),
            (_, Some(d)) => {
                let empty = d.sheet.columns.is_empty();
                quarter_kit::dock::split(&t).flex_1().min_w_0().min_h_0()
                    .child(quarter_kit::dock::split(&t).flex_col().flex_1().min_w_0().min_h_0().child(self.question(d, cx)).children(self.next_line(d)).child(if empty { self.empty_query(cx) } else { self.middle(d, window, cx) }))
                    .when(!empty && !room, |x| x.child(div().flex().flex_col().flex_none().w(px(310.)).min_h_0().gap_1p5().child(self.columns(d, cx)).child(self.side(d, cx))))
            }
            _ => div(),
        };
        page(t).when(!room && (!self.sql.tables.is_empty() || self.sql.address.is_some()), |p| p.child(self.explorer(cx))).child(quarter_kit::dock::split(&t).flex_col().flex_1().min_w_0().min_h_0().child(self.tabs(cx)).child(middle))
    }

    fn columns(&self, d: &Table, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        quarter_kit::dock::region(t).flex().flex_col().flex_none().max_h(relative(0.52)).min_h_0()
            .child(div().flex().items_center().justify_between().px_3().pt_2().pb_1().child(small_title(t, "Columns")).child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(format!("{} rows", d.sheet.rows))))
            .child(div().id("columns").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_1p5().pb_2().children(d.sheet.columns.iter().enumerate().map(|(i, k)| {
                let (on, over, number) = (d.picked == i, d.over == Some(i), k.numbers().is_some());
                let at = d.drawn.iter().position(|x| *x == i);
                let about = &d.about[i];
                let warn = !about.odd.is_empty() || (over && !d.steps.is_empty());
                quarter_kit::reach(t, div().id(("col", i))).role(Role::ListItem).aria_label(SharedString::from(k.name.clone())).aria_selected(on).flex().flex_none().items_center().gap_3().h(px(48.)).px_2().rounded(px(12.)).cursor_pointer().when(on, |d| d.bg(c(t.surface_selected))).when(!on, |d| d.hover(|h| h.bg(c(t.surface_hover))))
                    .child(if over {
                        // The x-axis is not drawn as a curve: a small "x", not a check that cannot be ticked.
                        div().flex().flex_none().items_center().justify_center().size(px(18.)).rounded_full().bg(soft_hover(t)).text_size(px(quarter_kit::scale::NOTE)).font_weight(FontWeight::SEMIBOLD).text_color(c(t.ink_2)).child("x").into_any_element()
                    } else {
                        let ink = at.map_or(c(t.line_strong), |n| c(INKS[n % INKS.len()]));
                        div().id(("draw", i)).role(Role::CheckBox).aria_label(SharedString::from(format!("Draw {}", k.name))).aria_selected(at.is_some()).flex().flex_none().items_center().justify_center().size(px(18.)).rounded_full().bg(soft_hover(t)).when(at.is_some(), |d| d.bg(ink)).when(at.is_some(), |d| d.child(icon("check", 11., quarter_kit::palette::on_accent()))).when(!number, |d| d.opacity(0.25))
                            .when(number && !over, |d| d.on_click(cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.change(cx, |t| if t.drawn.contains(&i) { t.drawn.retain(|x| *x != i) } else { t.drawn.push(i) });
                            }))).into_any_element()
                    })
                    .child(div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::MEDIUM).child(k.name.clone())).child(div().truncate().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(match &k.cells {
                        Cells::Words { .. } => format!("{} different values", about.words),
                        _ if over => "x-axis".into(),
                        _ if k.dates => "dates".into(),
                        _ => format!("{} to {} {}", neat(about.least), neat(about.most), k.unit),
                    })))
                    .when(warn, |d| d.child(div().flex_none().size(px(6.)).rounded_full().bg(c(t.changed_edge))))
                    .when(number, |d| d.child(div().flex_none().w(px(64.)).h(px(24.)).child(Self::bars(about.bars.clone(), c(t.ink).opacity(0.2)).into_any_element())))
                    .on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| {
                        t.picked = i;
                        if number && t.over != Some(i) && !t.drawn.contains(&i) {
                            t.drawn.push(i);
                        }
                    })))
            })))
            // Many notes scroll, so that they never push the columns out of the panel.
            .when(!d.sheet.notes.is_empty(), |x| x.child(div().id("column-notes").flex_none().max_h(px(130.)).overflow_y_scroll().follows_focus().m_2().p_3().rounded_lg().bg(soft(t)).children(d.sheet.notes.iter().map(|n| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).line_height(relative(1.4)).child(n.clone())))))
    }

    fn middle(&self, d: &Table, window: &Window, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let order = [Show::Plot, Show::Rows, Show::Spectrum, Show::Models];
        let at = order.iter().position(|x| *x == self.show).unwrap_or(0);
        let mut glide = self.slide.get();
        glide.go(at as f32, cx);
        self.slide.set(glide);
        let me = cx.entity().downgrade();
        // In the smallest windows the four tabs stand closer, so that the last one is not cut off.
        let wide = if window.viewport_size().width < px(1000.) { 76. } else { 88. };
        let track = quarter_kit::pieces::text_segments(t, "show", &["Curves", "Rows", "Spectrum", "Models"], at, glide.now(window), wide, move |i, _, cx| _ = me.update(cx, |s, cx| {
            s.show = order[i];
            s.draw(cx);
            cx.notify();
        }));
        let legend: Vec<(SharedString, gpui::Hsla)> = self.chart.read(cx).curves.iter().map(|x| (x.name.clone(), x.ink)).collect();
        let body: AnyElement = match self.show {
            Show::Rows => {
                let (sheet, order) = (d.sheet.clone(), d.order.clone());
                div().flex().flex_col().flex_1().min_h_0().child(self.grid("data", d.sheet.columns.iter().map(|c| (c.name.clone(), if c.dates { String::new() } else { c.unit.clone() }, c.numbers().is_some())).collect(), d.sorted, cx)).child(self.rows(d.sheet.rows, self.scroll.clone(), &self.bar, cx, move |_, i| { let r = order.get(i).copied().unwrap_or(0) as usize; sheet.columns.iter().map(|c| (sheet.shown(c, r), c.numbers().is_some())).collect() })).into_any_element()
            }
            Show::Models => self.models_page(d, cx),
            // An empty chart says nothing: what is missing, and the way on.
            Show::Spectrum if d.sheet.columns.get(d.picked).is_none_or(|k| k.numbers().is_none()) => quarter_kit::message(t, "alert", "No spectrum", &["The selected column holds words. Select a column of numbers on the right.".into()], None).into_any_element(),
            Show::Plot if d.drawn.is_empty() && d.control.is_none() => quarter_kit::message(t, "database", "No curve is drawn", &["Tick a column of numbers on the right to draw it. A column of words has no curve: see Rows.".into()], Some(button(t, "to-rows", "Show rows", None, Kind::Quiet, cx.listener(|s, _, _, cx| {
                s.show = Show::Rows;
                s.draw(cx);
                cx.notify();
            })).into_any_element())).into_any_element(),
            _ => div().flex_1().min_h_0().px_1().pb_1().child(self.chart.clone()).into_any_element(),
        };
        quarter_kit::dock::region(t).flex().flex_col().flex_1().min_w_0().min_h_0().overflow_hidden().debug_selector(|| "work-middle".into())
            .child(div().flex().flex_none().flex_wrap().items_center().gap_1().px_3().py_2().child(div().flex_none().debug_selector(|| "show-tabs".into()).child(track)).child(div().flex_1()).when(!matches!(self.show, Show::Rows | Show::Models), |x| x.children(legend.into_iter().map(|(n, ink)| div().flex().items_center().gap_2().pl_4().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(div().size(px(8.)).rounded_full().bg(ink)).child(n))))
                // The report has what stands on this page. The models have their own Save.
                .when(self.show != Show::Models, |x| x.child(button(t, "save-report", "Save report…", Some("file-text"), Kind::Quiet, cx.listener(|s, _, _, cx| s.save_table(quarter_kit::report::As::Page, cx))).debug_selector(|| "save-report".into())))
                .when(self.show != Show::Models, |x| x.child(button(t, "save-excel", "Export to Excel…", None, Kind::Quiet, cx.listener(|s, _, _, cx| s.save_table(quarter_kit::report::As::Excel, cx))).debug_selector(|| "save-excel".into()))))
            .children(self.parts(d, cx))
            .children(self.held(d, cx))
            .child(body)
    }

    /// Which parts are good and which are bad, the worst first, and the column that names them. A click on a part goes to its row.
    fn parts(&self, d: &Table, cx: &Context<Self>) -> Option<Div> {
        let t = &self.theme;
        // Most tables are no lots. There is a box only where the checks name a part column, or once a person asked for it.
        let choice = Self::may_have_parts(d);
        if d.parts.is_none() && !(choice && (d.parts_pick || d.part_by.is_some())) {
            return None;
        }
        let small = |ink: &str, text: String| div().pl(px(23.)).line_height(relative(1.4)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(ink)).child(text);
        let tone = match &d.parts {
            // A table that fails is never green, also when every part is good.
            Some(p) if p.count(Answer::Bad) > 0 || p.table_fails => 2,
            Some(p) if p.no_list.is_some() || p.count(Answer::Good) < p.list.len() || p.list.is_empty() => 1,
            Some(_) => 0,
            None => 1,
        };
        let said = d.parts.as_ref().map_or_else(|| if d.part_by.is_some() { "The parts are being listed.".to_string() } else { "Choose the column that names the parts, such as serial.".to_string() }, |p| p.line());
        let head = div().flex().items_center().gap_2()
            .when(d.parts.is_some(), |x| x.child(icon(["circle-check", "alert", "circle-x"][tone], 15., c([t.added_edge, t.changed_edge, t.removed_edge][tone]))))
            .child(div().flex_1().min_w_0().line_height(relative(1.4)).font_weight(FontWeight::MEDIUM).child(said))
            .when(choice, |x| x.child(quarter_kit::pieces::chip(t, "part-column", d.parts.as_ref().map_or_else(|| "Part column".to_string(), |p| format!("Part column: {}", p.column)), d.parts_pick).debug_selector(|| "part-column".into()).on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.parts_pick = !t.parts_pick)))))
            .when(d.parts.as_ref().is_some_and(|p| !p.list.is_empty()), |x| x.child(quarter_kit::pieces::chip(t, "parts-open", if d.parts_open { "Hide list" } else { "Show list" }, false).debug_selector(|| "parts-open".into()).on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.parts_open = !t.parts_open)))));
        let mut rows = vec![head.into_any_element()];
        if d.parts_pick && choice {
            // The checks are held against the table as it was read, so its columns are the ones to choose from.
            let sheet = d.source.as_deref().unwrap_or(&d.sheet);
            let mut chips: Vec<AnyElement> = sheet.columns.iter().take(MOST_COLUMNS).enumerate().map(|(i, k)| {
                let name = k.name.clone();
                let on = d.parts.as_ref().is_some_and(|p| p.column == name);
                let seen = format!("part-by-{name}");
                quarter_kit::pieces::chip(t, ("part-by", i), name.clone(), on).debug_selector(move || seen).on_click(cx.listener(move |s, _, _, cx| s.choose_part(Some(name.clone()), cx))).into_any_element()
            }).collect();
            if d.part_by.is_some() {
                chips.push(quarter_kit::pieces::chip(t, "part-by-checks", "As in checks.toml", false).on_click(cx.listener(|s, _, _, cx| s.choose_part(None, cx))).into_any_element());
            }
            rows.push(div().id("part-columns").flex().flex_none().flex_wrap().gap_1().pl(px(23.)).py_1().max_h(px(100.)).overflow_y_scroll().follows_focus().children(chips).into_any_element());
            rows.push(small(t.ink_3, format!("The choice is for this tab only. To keep it, write part = \"NAME\" under files in checks.toml.{}", if sheet.columns.len() > MOST_COLUMNS { format!(" The first {MOST_COLUMNS} of {} columns are shown.", sheet.columns.len()) } else { String::new() })).into_any_element());
        }
        if let Some(p) = &d.parts {
            let notes = p.notes();
            rows.extend(notes.iter().take(4).map(|n| small(t.ink_2, n.clone()).into_any_element()));
            if notes.len() > 4 {
                rows.push(small(t.ink_3, format!("and {} more in the saved report", notes.len() - 4)).into_any_element());
            }
            if d.parts_open && !p.list.is_empty() {
                let mut list: Vec<AnyElement> = p.list.iter().take(MOST_PARTS).enumerate().map(|(i, x)| {
                    let row = x.row;
                    let ink = match x.result { Answer::Good => t.added_ink, Answer::Bad => t.removed_ink, Answer::NotChecked => t.changed_ink };
                    let why = match x.misses.first() {
                        Some(m) => format!("{}{}", m.words(), if x.misses.len() > 1 { format!(" and {} more", x.misses.len() - 1) } else { String::new() }),
                        None => {
                            let more = (x.why.len() + x.why_more).saturating_sub(1);
                            format!("{}{}", x.why.first().map_or("", String::as_str), if more > 0 { format!(" and {more} more") } else { String::new() })
                        }
                    };
                    quarter_kit::reach(t, div().id(("part", i))).role(Role::ListItem).aria_label(SharedString::from(format!("{}, {}. {why}", x.part, x.result.word()))).debug_selector(move || format!("part-{i}")).flex().flex_none().items_start().gap_2().py(px(2.)).pl(px(23.)).pr_1().rounded_md().cursor_pointer().hover(|h| h.bg(c(t.surface_hover)))
                        .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(x.part.clone())).child(div().flex_none().text_color(c(ink)).child(x.result.word()))
                        .child(div().flex_1().min_w_0().line_height(relative(1.4)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(why))
                        .on_click(cx.listener(move |s, _, _, cx| s.show_row(row, cx))).into_any_element()
                }).collect();
                if p.list.len() > MOST_PARTS {
                    list.push(small(t.ink_3, format!("and {} more in the saved report", p.list.len() - MOST_PARTS)).into_any_element());
                }
                rows.push(div().id("parts-list").debug_selector(|| "parts-list".into()).flex().flex_col().flex_none().max_h(px(170.)).overflow_y_scroll().follows_focus().children(list).into_any_element());
            }
        }
        let back = if d.parts.is_some() { c([t.added_bg, t.changed_bg, t.removed_bg][tone]) } else { soft(t) };
        Some(div().debug_selector(|| "parts-box".into()).flex().flex_none().flex_col().mx_3().mb_2().px_3().py_2().rounded_lg().bg(back).children(rows))
    }

    /// The column of the parts can be chosen for a file that has checks. Without a limit no part can be judged.
    fn may_have_parts(d: &Table) -> bool {
        d.path.is_some() && matches!(d.checks, Some(Ok(_)))
    }

    /// What has to hold for this table, and what does not. A table with nothing wrong takes one line.
    fn held(&self, d: &Table, cx: &Context<Self>) -> Option<Div> {
        let t = &self.theme;
        // The way to the list of parts is a small button in this line. Its place is taken by the box, once there is one.
        let ask = Self::may_have_parts(d) && d.parts.is_none() && !d.parts_pick && d.part_by.is_none();
        let ask = || ask.then(|| quarter_kit::pieces::chip(t, "part-column", "List parts", false).debug_selector(|| "part-column".into()).on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.parts_pick = true))));
        // Not checked is neither a pass nor a failure: it is amber, with its own words, and red is for what failed.
        // The whole sentence, wrapped: the reason and what to do stand at its end.
        let line = |tone: u8, text: String| div().flex().items_start().gap_2().child(icon(["circle-check", "alert", "circle-x"][tone as usize], 15., c([t.added_edge, t.changed_edge, t.removed_edge][tone as usize]))).child(div().flex_1().min_w_0().line_height(relative(1.4)).font_weight(FontWeight::MEDIUM).child(text)).children(ask()).children(d.file().is_some().then(|| icon_button(t, "checks-again", "refresh-cw", "Run the checks again", false, cx.listener(|s, _, _, cx| s.check_again(cx)))));
        let (good, rows) = match d.checks.as_ref()? {
            Err(e) => (2, vec![line(2, format!("Could not read the checks. {}", by_name(e))).into_any_element()]),
            Ok((_, all)) => {
                let bad: Vec<_> = all.iter().filter(|f| !f.holds).collect();
                let tone = if bad.iter().any(|f| !f.not_checked) { 2 } else if bad.is_empty() { 0 } else { 1 };
                let mut v = vec![line(tone, format!("{}.", entropy::rules::sum(all))).into_any_element()];
                if d.learned {
                    v.push(div().pl(px(23.)).line_height(relative(1.4)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).debug_selector(|| "limits-learned".into()).child(entropy::rules::LEARNED).into_any_element());
                }
                if let Some(w) = &d.listed {
                    v.push(div().pl(px(23.)).line_height(relative(1.4)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).debug_selector(|| "serials-note".into()).child(w.clone()).into_any_element());
                }
                v.extend(bad.iter().take(6).enumerate().map(|(i, f)| {
                    let row = f.rows.first().copied();
                    div().id(("held", i)).role(Role::ListItem).aria_label(SharedString::from(f.rule.clone())).flex().flex_none().items_start().gap_2().py(px(2.)).pl(px(23.)).pr_1().rounded_md().when(row.is_some(), |d| quarter_kit::reach(t, d).cursor_pointer().hover(|h| h.bg(c(t.surface_hover))))
                        .child(div().flex_none().child(f.rule.clone())).child(div().flex_1().min_w_0().line_height(relative(1.4)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(if f.not_checked { format!("Not checked. {}", f.detail) } else { f.detail.clone() }))
                        .on_click(cx.listener(move |s, _, _, cx| if let Some(r) = row { s.show_row(r, cx) })).into_any_element()
                }));
                if bad.len() > 6 {
                    v.push(div().pl(px(23.)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("and {} more", bad.len() - 6)).into_any_element());
                }
                (tone, v)
            }
        };
        Some(div().flex().flex_none().flex_col().mx_3().mb_2().px_3().py_2().rounded_lg().bg(c([t.added_bg, t.changed_bg, t.removed_bg][good as usize])).children(rows))
    }

    fn side(&self, d: &Table, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let Some(k) = d.sheet.columns.get(d.picked) else { return div() };
        let s = &d.about[d.picked];
        let pair = |a: &str, b: String| div().flex().items_baseline().gap_2().py(px(1.5)).child(div().flex_none().w(px(116.)).text_color(c(t.ink_3)).child(a.to_string())).child(div().flex_1().min_w_0().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).child(b));
        let unit = |v: f64| if k.unit.is_empty() { neat(v) } else { format!("{} {}", neat(v), k.unit) };
        let mut odd = s.odd.clone();
        if d.over == Some(d.picked) {
            odd.extend(d.steps.iter().cloned());
        }
        let chip = |id: SharedString, name: &'static str, on: bool| -> Stateful<Div> { quarter_kit::pieces::chip(t, id, name, on) };
        // In Curves, once a fit is chosen, the fit and its result come before the statistics: they are why a person chose it.
        let fit_first = self.show == Show::Plot && d.model.is_some() && k.numbers().is_some() && d.over != Some(d.picked);
        let mut stash: Vec<AnyElement> = vec![];
        let mut body: Vec<AnyElement> = vec![
            div().flex().items_baseline().gap_2().child(div().text_size(px(quarter_kit::scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(k.name.clone())).child(div().text_color(c(t.ink_3)).child(k.unit.clone())).into_any_element(),
        ];
        macro_rules! put {
            ($x:expr) => {
                if fit_first { stash.push($x) } else { body.push($x) }
            };
        }
        if !odd.is_empty() {
            let (n, open) = (odd.len(), self.odd_open);
            body.push(div().flex().child(quarter_kit::reach(t, div().id("odd")).role(Role::Button).aria_label("Things to look at").flex().items_center().gap_2().h(px(28.)).px_3().rounded_full().cursor_pointer().bg(c(t.changed_bg)).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.changed_ink)).child(icon("alert", 14., c(t.changed_edge))).child(if n == 1 { "1 thing to look at".to_string() } else { format!("{n} things to look at") }).on_click(cx.listener(|s, _, _, cx| {
                s.odd_open = !s.odd_open;
                cx.notify();
            }))).into_any_element());
            if open {
                body.extend(odd.into_iter().map(|o| div().p_2().rounded_lg().bg(c(t.changed_bg)).line_height(relative(1.4)).text_color(c(t.changed_ink)).child(o).into_any_element()));
            }
        }
        if k.numbers().is_some() && s.count > 0 {
            body.push(div().flex_none().h(px(56.)).min_h(px(56.)).child(Self::bars(s.bars.clone(), c(t.ink).opacity(0.25)).into_any_element()).into_any_element());
            let tile = |a: &str, b: String, u: &str| div().flex().flex_col().flex_1().min_w_0().p(px(10.)).rounded(px(12.)).bg(c(t.surface_sunken)).child(div().truncate().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(a.to_string())).child(div().flex().items_baseline().gap_1().child(div().truncate().text_size(px(quarter_kit::scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(b)).child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(u.to_string())));
            put!(div().flex().flex_col().gap_2()
                // Two to a row: three cut a value such as 9.9961 mm down to "9.99…".
                .child(div().flex().gap_2().child(tile("Mean", neat(s.mean), &k.unit)).child(tile("Median", neat(s.middle), &k.unit)))
                .child(div().flex().gap_2().child(tile("Std dev", neat(s.spread), &k.unit)).child(tile("Values", s.count.to_string(), "")))
                .child(div().flex().gap_2().child(tile("Min", neat(s.least), &k.unit)).child(tile("Max", neat(s.most), &k.unit)))
                .into_any_element());
            if d.over != Some(d.picked) {
                let p = d.picked;
                put!(div().flex().child(chip("over".into(), "Use as x-axis", false).on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| { t.over = Some(p); t.drawn.retain(|x| *x != p); if let Some(n) = t.drawn.first() { t.picked = *n } })))).into_any_element());
            } else if !k.dates {
                // The sorted readings of a list with one column became the axis by themselves, and nothing said why there was no capability.
                let p = d.picked;
                put!(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("This column is the x-axis, so it has no control chart, capability (Cpk) or tests.").into_any_element());
                put!(div().flex().child(chip("over-none".into(), "Do not use as x-axis", false).debug_selector(|| "over-none".into()).on_click(cx.listener(move |s, _, _, cx| {
                    s.show = Show::Plot;
                    s.change(cx, |t| {
                        (t.over, t.steps) = (None, vec![]);
                        if !t.drawn.contains(&p) { t.drawn.insert(0, p) }
                    })
                }))).into_any_element());
            }
        } else {
            body.push(div().child(pair("Values", s.count.to_string())).child(pair("Unique", s.words.to_string())).child(pair("Empty", s.missing.to_string())).into_any_element());
        }
        if self.show == Show::Spectrum && k.numbers().is_some() {
            body.push(div().pt_2().child(small_title(t, "Strongest frequencies")).into_any_element());
            let u = if d.over.is_some_and(|o| d.sheet.columns[o].unit == "s") { " Hz" } else { "" };
            match &d.spectrum {
                Some(Ok(x)) if x.peaks.is_empty() => body.push(div().text_color(c(t.ink_2)).child("No peak above the noise.").into_any_element()),
                Some(Ok(x)) => body.push(div().children(x.peaks.iter().map(|(f, h)| pair(&format!("{}{u}", short((f * 1e3).round() / 1e3)), unit((h * 1e6).round() / 1e6)))).child(div().pt_1().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(format!("Amplitude of a sine wave (peak, not RMS). Welch's method: {}, Hann window, {}.", if x.pieces == 1 { "1 segment".to_string() } else { format!("{} segments", x.pieces) }, match d.over.map(|o| d.sheet.columns[o].unit.as_str()) { Some("s") => format!("{} samples per second", short(x.rate.round())), Some(u) if !u.is_empty() => format!("{} samples per {u}", neat(x.rate)), _ => format!("{} samples per unit of the x-axis", neat(x.rate)) }))).into_any_element()),
                Some(Err(e)) => body.push(div().text_color(c(t.removed_ink)).child(format!("No spectrum: {e}.")).into_any_element()),
                None => {}
            }
        }
        // The same numbers in another unit of the same kind. Not dates: they are named from their seconds.
        if let Some((_, kind)) = quarter_units::units(&k.unit).filter(|u| k.numbers().is_some() && !k.dates && !k.unit.contains("Nm") && u.1 != quarter_units::Kind::NUMBER && u.1 != quarter_units::Kind::HEAT) {
            const ALL: &[&str] = &["µm", "mm", "cm", "m", "km", "in", "ft", "µs", "ms", "s", "min", "h", "g", "kg", "lb", "N", "kN", "lbf", "Pa", "kPa", "MPa", "bar", "psi", "mV", "V", "kV", "µA", "mA", "A", "mW", "W", "kW", "hp", "J", "kJ", "Wh", "kWh", "Hz", "kHz", "MHz", "m/s", "km/h", "mph", "kt", "rpm"];
            let others: Vec<&'static str> = ALL.iter().copied().filter(|u| *u != k.unit && quarter_units::units(u).is_some_and(|x| x.1 == kind)).collect();
            if !others.is_empty() {
                let p = d.picked;
                put!(div().flex().flex_wrap().items_center().gap_1p5().child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child("In")).children(others.into_iter().map(|u| chip(SharedString::from(format!("unit {u}")), u, false).debug_selector(move || format!("unit {u}")).on_click(cx.listener(move |s, _, _, cx| s.convert(p, u, cx))))).into_any_element());
            }
        }
        // Columns of a few words are groups. With a box plot, a bar chart, a control chart or a capability on, so are columns of a few codes (-1 and 1 for
        // pass and fail, station 1, 2, 3): numbers that repeat, so that a measurement is not offered. A code that rises and
        // is the x-axis is offered too. The words come first, then the codes with the fewest values, up to 100 of them, as many
        // as a bar chart draws. With no chart on, the list is the one of words up to 40 that it was before the charts.
        let charts = d.box_on || d.bars_on || d.control_on || d.cap_on;
        let (words, chips) = if charts { (100, 12) } else { (40, 8) };
        let mut by: Vec<usize> = (0..d.sheet.columns.len()).filter(|i| match d.sheet.columns[*i].numbers() {
            None => (2..=words).contains(&d.about[*i].words),
            Some(_) => charts && *i != d.picked && (2..=100).contains(&d.about[*i].values) && d.about[*i].values * 2 <= d.about[*i].count,
        }).collect();
        by.sort_by_key(|i| (d.sheet.columns[*i].numbers().is_some(), if d.sheet.columns[*i].numbers().is_some() { d.about[*i].values } else { 0 }));
        let more = if charts { by.len().saturating_sub(chips) } else { 0 };
        // The column chosen stays in the list, also past the last chip, or when the chart that offered it is off again.
        if let Some(g) = d.groups.as_ref().map(|g| g.0).filter(|g| *g != d.picked) {
            let at = by.iter().position(|i| *i == g).unwrap_or_else(|| { by.push(g); by.len() - 1 });
            if at >= chips {
                by.swap(at, chips - 1);
            }
        }
        if k.numbers().is_some() && d.over != Some(d.picked) && !by.is_empty() {
            body.push(div().pt_2().child(small_title(t, "Compare groups")).into_any_element());
            if more > 0 {
                body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(format!("{more} more {} of few values could be groups. The first {chips} are shown: columns of words, then those of numbers with the fewest values.", if more == 1 { "column" } else { "columns" })).into_any_element());
            }
            body.push(div().flex().flex_wrap().gap_1p5().children(by.into_iter().take(chips).map(|i| {
                let on = d.groups.as_ref().is_some_and(|g| g.0 == i);
                let name = d.sheet.columns[i].name.clone();
                quarter_kit::pieces::chip(t, ("by", i), name, on).debug_selector(move || format!("by {i}"))
                    .on_click(cx.listener(move |s, _, _, cx| if on { s.change(cx, |t| { t.groups = None; t.choose(Default::default()); }) } else { s.change(cx, |t| t.choose(Default::default())); s.by_group(i, cx) }))
            })).into_any_element());
            let old = d.behind.old.as_deref();
            match d.groups.as_ref().map(|g| &g.1) {
                // The comparison is of the values from before.
                Some(Some(_)) if old.is_some() => body.push(div().text_color(c(t.changed_ink)).line_height(relative(1.4)).child(format!("Not checked: {}.", old.unwrap_or_default())).into_any_element()),
                Some(Some(Ok(a))) => {
                    let wide = a.groups.iter().flat_map(|g| [g.within.0, g.within.1]).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
                    let at = |v: f64| if wide.1 > wide.0 { ((v - wide.0) / (wide.1 - wide.0)) as f32 } else { 0.5 };
                    // Each group with its mean and the confidence interval of it.
                    body.push(div().flex().flex_col().gap_1().children(a.groups.iter().take(40).map(|g| div().flex().items_center().gap_2().child(div().flex_none().w(px(74.)).truncate().text_size(px(quarter_kit::scale::LABEL)).child(g.name.clone())).child(div().relative().flex_1().h(px(16.)).rounded_sm().bg(c(t.surface_sunken)).child(div().absolute().top(px(6.)).h(px(4.)).rounded_full().left(relative(at(g.within.0) * 0.94 + 0.03)).w(relative((at(g.within.1) - at(g.within.0)) * 0.94)).bg(c(t.action).opacity(0.45))).child(div().absolute().top(px(3.)).left(relative(at(g.mean) * 0.94 + 0.03)).h(px(10.)).w(px(2.)).bg(c(t.action)))).child(div().flex_none().w(px(66.)).font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).child(neat(g.mean))))).into_any_element());
                    body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Mean of each group. The bar is its 95 % confidence interval.").into_any_element());
                    if a.groups.len() > 40 {
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(format!("Only the first 40 of {} groups are shown.", a.groups.len())).into_any_element());
                    }
                    body.extend(a.words.iter().map(|w| div().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.45)).text_color(c(t.ink_2)).child(w.clone()).into_any_element()));
                }
                Some(Some(Err(e))) => body.push(div().text_color(c(t.removed_ink)).child(format!("{e}.")).into_any_element()),
                Some(None) => body.push(div().text_color(c(t.ink_3)).child("Calculating…").into_any_element()),
                None => {}
            }
        }
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Curve fit")).into_any_element());
            body.push(div().flex().flex_wrap().gap(px(6.)).children(MODELS.iter().enumerate().map(|(i, m)| {
                let on = d.model == Some(i);
                chip(SharedString::from(format!("model {i}")), m.name, on).debug_selector(move || format!("model {i}")).w(px(86.)).justify_center().px_1().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.model = if on { None } else { Some(i) })))
            })).into_any_element());
            if let Some(m) = d.model.map(|m| &MODELS[m]) {
                body.push(div().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).child(m.formula).into_any_element());
                match &d.fit {
                    Some(Ok(f)) => {
                        let (xu, yu) = (d.over.map_or("", |o| d.sheet.columns[o].unit.as_str()), d.sheet.columns[d.picked].unit.as_str());
                        // The two numbers a person came for first, as tiles; the parameters under them, on a soft fill.
                        let stat = |a: String, b: String| div().flex().flex_col().flex_1().min_w_0().p(px(10.)).rounded(px(12.)).bg(c(t.surface_sunken)).child(div().truncate().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(a)).child(div().truncate().text_size(px(quarter_kit::scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(b));
                        // A parameter is a short name and its value with the spread, which may take two lines.
                        let param = |a: &str, b: String| div().flex().items_baseline().gap_2().py(px(1.5)).child(div().flex_none().w(px(20.)).text_color(c(t.ink_3)).child(a.to_string())).child(div().flex_1().min_w_0().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).child(b));
                        let tau = entropy::fitwords::time_constant(m.name, &f.numbers, xu);
                        body.push(div().flex().gap_2().children(tau.map(|(l, v)| stat(l.to_string(), v.to_string()))).child(stat("R²".to_string(), f.r_squared().to_string())).into_any_element());
                        body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).children(m.numbers.iter().zip(f.numbers.iter().zip(&f.within)).enumerate().map(|(i, (n, (v, w)))| param(n, format!("{} ± {}{}", short(*v), short((w * 10f64.powf(2. - w.abs().max(1e-300).log10().floor())).round() / 10f64.powf(2. - w.abs().max(1e-300).log10().floor())), { let u = entropy::fitwords::unit_of(m.name, i, xu, yu); if u.is_empty() { u } else { format!(" {u}") } })))).child(pair("Residual standard deviation", unit(f.off))).into_any_element());
                        // Which points these are, where they are not all.
                        if let Some(said) = crate::state::Part::of(m.name, d.sheet.rows).words(d.sheet.rows) {
                            body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).line_height(relative(1.4)).child(format!("Thinned: {said}.")).into_any_element());
                        }
                        if !d.fit_out.is_empty() || d.keep_outliers {
                            let (n, keep) = (d.fit_out.len(), d.keep_outliers);
                            let rows: Vec<String> = d.fit_out.iter().take(6).map(|i| (i + 1).to_string()).collect();
                            let said = if keep { "Every point is fitted, also those that stand far from the curve.".to_string() } else { format!("{n} {} left out of the fit because {} far from the curve (row {}{}).", if n == 1 { "point was" } else { "points were" }, if n == 1 { "it stands" } else { "they stand" }, rows.join(", "), if n > 6 { ", …" } else { "" }) };
                            body.push(div().flex().flex_col().gap_1().child(div().text_color(c(t.changed_ink)).child(said)).child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(entropy::robust::RULE)).child(button(t, "fit-outliers", if keep { "Leave them out" } else { "Put them back" }, None, Kind::Quiet, cx.listener(|s, _, _, cx| s.change(cx, |t| { t.keep_outliers = !t.keep_outliers; (t.fit, t.fit_out) = (None, vec![]); })))).into_any_element());
                        }
                        body.extend(f.doubts.iter().map(|o| div().flex().items_start().gap_2().p_2().rounded_lg().bg(c(t.changed_bg)).child(div().pt(px(1.)).child(icon("alert", 15., c(t.changed_edge)))).child(div().flex_1().min_w_0().text_size(px(quarter_kit::scale::LABEL)).line_height(relative(1.4)).child(o.clone())).into_any_element()));
                        // The fit against its limits (fit_r2, fit_residual of the checks): PASS, FAIL with the margin, or Not checked.
                        for l in Self::fit_judged(d).unwrap_or_default() {
                            let bad = matches!(l.judgement, entropy::mean::Judgement::Fail { .. });
                            body.push(div().text_color(c(if bad { t.removed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(l.words()).into_any_element());
                        }
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(m.plus_minus()).into_any_element());
                        body.push(button(t, "copy-fit", "Copy result", Some("copy"), Kind::Quiet, cx.listener(|s, _, _, cx| {
                            if s.may_write(cx) && let Some(w) = s.table().and_then(Entropy::fit_words) {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(w));
                                s.say("Result copied.", true, cx);
                            }
                        })).into_any_element());
                    }
                    Some(Err(e)) => body.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("{e}.")).into_any_element()),
                    None => body.push(div().text_color(c(t.ink_3)).child("Calculating…").into_any_element()),
                }
            }
        }
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.extend(self.subgroup_section(d, cx));
            body.extend(self.limits_section(d, cx));
            body.extend(self.left_section(d));
            body.extend(self.points_section(d));
        }
        // A control chart of the column, with the run rules.
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Control chart")).into_any_element());
            let on = d.control_on;
            body.push(div().flex().child(chip(SharedString::from("control chart"), "Control chart", on).px_3().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.control_on = !on)))).into_any_element());
            if on {
                body.extend(self.held_section(d, cx));
            }
            match &d.control {
                Some(Ok(ctl)) => {
                    let said = ctl.first_line();
                    body.push(div().text_color(c(if !ctl.hits.is_empty() { t.removed_ink } else if ctl.unsettled() { t.changed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(said).into_any_element());
                    body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).children(ctl.limits().into_iter().map(|(a, b)| pair(&a, b).into_any_element())).into_any_element());
                    for h in ctl.hits.iter().take(8) {
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_2)).line_height(relative(1.4)).child(ctl.where_is(h)).into_any_element());
                    }
                    if ctl.hits.len() > 8 {
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("and {} more.", ctl.hits.len() - 8)).into_any_element());
                    }
                    body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(ctl.checked()).into_any_element());
                    body.extend(ctl.notes.iter().map(|n| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(n.clone()).into_any_element()));
                }
                Some(Err(e)) => body.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("{e}.")).into_any_element()),
                None => body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Draws the column with its centre line, its limits and the Western Electric run rules. With subgroups, X-bar and range are drawn.").into_any_element()),
            }
        }
        // Capability: is the process good enough for its limits. PASS, FAIL with the margin, or Not checked with the reason.
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Capability")).into_any_element());
            let on = d.cap_on;
            body.push(div().flex().child(chip(SharedString::from("capability"), "Capability", on).px_3().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.cap_on = !on)))).into_any_element());
            if on {
                body.extend(self.curve_section(d, cx));
            }
            match &d.cap {
                Some(Ok(cap)) => {
                    let required = Self::required(d).unwrap_or(entropy::capability::REQUIRED);
                    let (word, said) = Self::cap_said(d, cap, required);
                    body.push(div().text_color(c(if word == "FAIL" { t.removed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(said).into_any_element());
                    body.extend(self.study_section(d, cx));
                    body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).children(cap.facts().into_iter().map(|(a, b)| pair(&a, b).into_any_element())).into_any_element());
                    body.extend(cap.notes.iter().map(|n| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(n.clone()).into_any_element()));
                }
                Some(Err(e)) => body.push(div().text_color(c(t.ink_2)).line_height(relative(1.4)).child(format!("Not checked: {e}.")).into_any_element()),
                None => body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Holds the column against the limits that you type, or those of the checks of the file: Cp, Cpk, Pp, Ppk, and PASS or FAIL against the required index with the margin. With fewer than 30 values, a cell that holds a word or a mark such as NaN or a dash, more than 1 empty cell in 20 readings, values that are not normal, or no limit, it says Not checked and why. A value beyond a limit is a FAIL, also with few values or values that are not normal.").into_any_element()),
            }
        }
        // The mean with its 95 % interval, against the target of the checks: PASS, FAIL with the margin, or Not checked with the reason.
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Mean")).into_any_element());
            let on = d.mean_on;
            body.push(div().flex().child(chip(SharedString::from("mean"), "Mean on target", on).px_3().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.mean_on = !on)))).into_any_element());
            match &d.mean {
                Some(Ok(m)) => {
                    let bad = matches!(m.judge(), entropy::mean::Judgement::Fail { .. });
                    body.push(div().text_color(c(if bad { t.removed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(m.words()).into_any_element());
                    body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).children(m.facts().into_iter().map(|(a, b)| pair(&a, b).into_any_element())).into_any_element());
                    for n in &m.notes {
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(n.clone()).into_any_element());
                    }
                }
                Some(Err(e)) => body.push(div().text_color(c(t.ink_2)).line_height(relative(1.4)).child(format!("Not checked: {e}.")).into_any_element()),
                None => body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("The mean with its 95 % interval, held against the target that you type, or the one of the checks of the file (target = in checks.toml): PASS when the target is inside, FAIL with how far outside, or Not checked with the reason (fewer than 5 values, a row that is not a number, no spread, no target). A few empty cells are counted and named, and the answer stays.").into_any_element()),
            }
        }
        // Normality: are the values normal. PASS (no sign they are not), FAIL with the margin, or Not checked with the reason.
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Normality")).into_any_element());
            let on = d.norm_on;
            body.push(div().flex().child(chip(SharedString::from("normality"), "Normality", on).px_3().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.norm_on = !on)))).into_any_element());
            match &d.norm {
                Some(Ok(n)) => {
                    let j = n.judge();
                    let bad = matches!(j, entropy::normality::Judgement::Fail { .. });
                    body.push(div().text_color(c(if bad { t.removed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(n.words()).into_any_element());
                    body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).children(n.facts().into_iter().map(|(a, b)| pair(&a, b).into_any_element())).into_any_element());
                    for note in &n.notes {
                        body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(note.clone()).into_any_element());
                    }
                }
                Some(Err(e)) => body.push(div().text_color(c(t.ink_2)).line_height(relative(1.4)).child(format!("Not checked: {e}.")).into_any_element()),
                None => body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Tests whether the values are normal (Jarque-Bera): PASS when there is no sign they are not, FAIL with the margin, or Not checked with the reason (fewer than 30 values, a row that is not a number, no spread). A few empty cells are counted and named, and the answer stays.").into_any_element()),
            }
        }
        // A histogram of the column: bars of counts, the limits of the checks as lines, and the summary under it.
        if self.show == Show::Plot && k.numbers().is_some() && d.over != Some(d.picked) {
            body.push(div().pt_2().child(small_title(t, "Histogram")).into_any_element());
            let on = d.hist_on;
            body.push(div().flex().gap_2().child(chip(SharedString::from("histogram"), "Histogram", on).px_3().on_click(cx.listener(move |s, _, _, cx| s.change(cx, |t| t.hist_on = !on)))).into_any_element());
            match &d.hist {
                Some(Ok(h)) => {
                    let label = |text: String| div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child(text).into_any_element();
                    let top = h.counts.iter().copied().max().unwrap_or(1).max(1) as f32;
                    let span = (h.max - h.min).max(f64::MIN_POSITIVE);
                    let mut chart = div().relative().flex().items_end().gap(px(1.)).h(px(120.)).p_2().rounded(px(12.)).bg(c(t.surface_sunken));
                    for (i, n) in h.counts.iter().enumerate() {
                        let bar = div().id(("bin", i)).flex_1().min_w_0().h(px(104. * *n as f32 / top)).rounded_t_sm().bg(c(t.action)).aria_label(SharedString::from(format!("{}: {n}", h.bin_label(i))));
                        chart = chart.child(bar);
                    }
                    for limit in [h.least, h.most].into_iter().flatten() {
                        let at = (limit - h.min) / span;
                        if (0. ..=1.).contains(&at) {
                            chart = chart.child(div().absolute().top(px(4.)).bottom(px(4.)).left(relative(at as f32 * 0.94 + 0.03)).w(px(2.)).bg(c(t.removed_edge)));
                        }
                    }
                    body.push(chart.into_any_element());
                    body.push(label(format!("{} bins, from {} to {}. {}.", h.counts.len(), short(h.min), short(h.max), h.rule)));
                    body.push(label("A bin includes its left edge and not its right one. The last bin includes the maximum.".to_string()));
                    body.push(div().flex().gap_2()
                        .child(chip(SharedString::from("fewer bins"), "Fewer bins", false).px_3().on_click(cx.listener({ let n = h.counts.len(); move |s, _, _, cx| s.change(cx, |t| t.hist_bins = Some(n.saturating_sub(1).max(1))) })))
                        .child(chip(SharedString::from("more bins"), "More bins", false).px_3().on_click(cx.listener({ let n = h.counts.len(); move |s, _, _, cx| s.change(cx, |t| t.hist_bins = Some((n + 1).min(entropy::histogram::BINS_CEILING))) })))
                        .child(chip(SharedString::from("rule bins"), "By the rule", d.hist_bins.is_none()).px_3().on_click(cx.listener(|s, _, _, cx| s.change(cx, |t| t.hist_bins = None)))).into_any_element());
                    body.push(div().text_color(c(t.ink_2)).line_height(relative(1.4)).child(h.summary_line()).into_any_element());
                    if let Some(w) = h.limits_words() {
                        let bad = h.status() != Some(entropy::histogram::Status::Held);
                        body.push(div().text_color(c(if bad { t.removed_ink } else { t.ink_2 })).line_height(relative(1.4)).child(w).into_any_element());
                    }
                    if let (Some(cp), Some(cpk)) = (h.cp, h.cpk) {
                        body.push(div().flex().flex_col().p_3().rounded(px(12.)).bg(c(t.surface_sunken)).child(pair("Cp", format!("{cp:.3}"))).child(pair("Cpk", format!("{cpk:.3}"))).into_any_element());
                    }
                    body.extend(h.notes.iter().map(|n| label(n.clone())));
                }
                Some(Err(e)) => body.push(div().text_color(c(t.removed_ink)).line_height(relative(1.4)).child(format!("{e}.")).into_any_element()),
                None => body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Shows how the values of this column are spread: bars of counts. The limits that you type, or those of the checks of the file, are drawn as lines.").into_any_element()),
            }
        }
        // The box plot and the bar chart: a column of words has its counts here too, and a box plot says why it has none.
        if self.show == Show::Plot && d.over != Some(d.picked) {
            body.extend(self.box_section(d, cx));
            body.extend(self.bars_section(d, cx));
        }
        body.extend(stash);
        let limits = self.checks_section(d, cx);
        if d.path.is_some() && (d.checks.is_none() || !limits.is_empty()) {
            body.push(div().pt_2().child(small_title(t, "Checks")).into_any_element());
            body.push(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.4)).child("Define limits once. Entropy then checks every file of this kind when it opens.").into_any_element());
            body.extend(limits);
        }
        if d.path.is_some() {
            body.push(button(t, "clean-this", "Clean this table…", Some("layers"), Kind::Quiet, cx.listener(|s, _, _, cx| s.clean_front(cx))).into_any_element());
        }
        if d.path.is_some() && d.checks.is_none() {
            body.push(button(t, "write-checks", "Create checks from this table", Some("shield-check"), Kind::Quiet, cx.listener(|s, _, _, cx| s.write_checks(cx))).into_any_element());
        }
        quarter_kit::dock::region(t).flex().flex_col().flex_1().min_h_0().child(div().id("side").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().p_4().gap_2p5().children(body))
    }
}

impl Render for Entropy {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(f) = self.take_focus(cx) {
            window.focus(&f, cx);
        }
        let t = self.theme.clone();
        let bar = self.bar(cx);
        let me = cx.entity().downgrade();
        let notice = self.notice.clone().map(|(text, good)| {
            let id = SharedString::from(format!("notice {text}"));
            // A report or a workbook that was saved is opened from the sentence that says so.
            let action: Option<(&'static str, Box<dyn Fn(&mut Window, &mut gpui::App)>)> = quarter_kit::report::saved_for(&text).map(|p| ("Open", Box::new(move |_: &mut Window, cx: &mut gpui::App| cx.open_with_system(&p)) as Box<dyn Fn(&mut Window, &mut gpui::App)>));
            quarter_kit::pieces::toast(&t, id, if good { "circle-check" } else { "alert" }, text, action, Some(Box::new(move |_, cx| _ = me.update(cx, |s, cx| {
                s.notice = None;
                s.unasked();
                cx.notify();
            }))))
        });
        let body = match (self.page, &self.lists, &self.units) {
            (Page::Clean, ..) => self.clean_page(cx),
            (Page::Analyses, ..) => self.analyses_page(cx),
            (Page::Home, ..) => self.first_page(window, cx),
            (Page::Lists, Some(l), _) => self.lists_page(l, cx),
            (Page::Units, _, Some(u)) => self.units_page(u, cx),
            _ => self.work_page(window, cx),
        };
        let inside = div().size_full().flex().flex_col().child(quarter_kit::title_bar(&t, window, bar)).child(div().relative().flex().flex_1().min_h_0().bg(c(t.bg)).child(self.rail(window, cx)).child(body).children(notice)).child(quarter_kit::status::status_bar(&t, std::iter::empty(), std::iter::empty()));
        quarter_kit::frame(
            &t,
            window,
            div().id("entropy").role(Role::Application).aria_label("Entropy").key_context("Entropy").track_focus(&self.focus).on_key_down(cx.listener(|s, e, w, cx| s.key(e, w, cx))).on_drop(cx.listener(|s, p: &gpui::ExternalPaths, _, cx| s.open_all(p.paths().to_vec(), false, cx))).size_full().text_color(c(t.ink)).font_family(t.font_ui).text_size(px(quarter_kit::scale::BODY)).child(inside),
        )
    }
}


#[cfg(test)]
mod layout_tests {
    /// The shell is the same as in every app: the kit's start with the heading Start, the kit's rail beside every page
    /// with Settings once at its foot, and never Settings in the title bar.
    #[test]
    fn the_start_settings_and_rail_are_the_same_as_in_every_app() {
        let view = include_str!("view.rs").split("#[cfg(test)]").next().unwrap();
        assert!(view.contains("welcome_with("), "the kit's start page");
        assert!(view.contains("pieces::app_rail("), "the kit's rail");
        assert!(view.contains(".child(self.rail(window, cx)).child(body)"), "the rail beside every page");
        assert!(!view.contains("bar_buttons("), "Settings is not in the title bar");
    }

    /// One window from the kit, as in Kernel and Statics: the build at the bottom left in the kit's status bar, regions
    /// split by lines and not cards, every text a size of the one scale.
    #[test]
    fn the_window_is_one_layout_from_the_kit() {
        let sources: [(&str, &str); 11] = [
        ("analyse.rs", include_str!("analyse.rs")),
        ("book.rs", include_str!("book.rs")),
        ("charts.rs", include_str!("charts.rs")),
        ("clean.rs", include_str!("clean.rs")),
        ("flow.rs", include_str!("flow.rs")),
        ("lists.rs", include_str!("lists.rs")),
        ("main.rs", include_str!("main.rs")),
        ("models.rs", include_str!("models.rs")),
        ("sql.rs", include_str!("sql.rs")),
        ("state.rs", include_str!("state.rs")),
        ("view.rs", include_str!("view.rs")),
        ];
        let view = include_str!("view.rs").split("#[cfg(test)]").next().unwrap();
        assert!(view.contains("quarter_kit::status::status_bar("), "Entropy: the status bar, with the version");
        for (name, src) in sources {
            let src = src.split("#[cfg(test)]").next().unwrap();
            assert_eq!(quarter_kit::scale::off_scale(src), Vec::<String>::new(), "Entropy {name}");
            assert!(!src.contains("card(t)") && !src.contains("card(&t)"), "Entropy {name}: a card");
            assert!(!src.contains("In development"), "Entropy {name}: the version is said, not a word for it");
        }
    }
}

/// What is said of a file of checks, from its name on: the folders before it would fill the line.
fn by_name(e: &str) -> &str {
    e.find(entropy::rules::FILE).map_or(e, |at| &e[at..])
}

#[cfg(test)]
mod banner_tests {
    #[test]
    fn an_error_of_the_checks_begins_with_the_name_of_the_file() {
        assert_eq!(super::by_name("/home/a/very/deep/folder/checks.toml: line 3: unknown field"), "checks.toml: line 3: unknown field");
        assert_eq!(super::by_name("no such thing"), "no such thing");
    }
}
