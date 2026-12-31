//! The page of all analyses: pick one by its plain name, choose columns, run it. It starts this same program with `--cli`
//! and the words a person would type, so the window and the command line answer the same. `entropy::analyses` has the list.

use std::path::{Path, PathBuf};

use entropy::analyses::{self, Data, JOBS, Kind};
use gpui::{Context, Div, Entity, FontWeight, PathPromptOptions, SharedString, div, prelude::*, px, relative};
use quarter_kit::FollowsFocus;
use quarter_kit::input::Input;
use quarter_kit::{Kind as Look, button, c, scale, small_title};

use crate::state::{Entropy, Page, name_of};

/// The most lines of an answer that are shown. All of it can be copied.
const SHOWN: usize = 600;

#[derive(Default)]
pub struct Analyses {
    picked: Option<usize>,
    /// The table that is read, and the names of its columns.
    file: Option<PathBuf>,
    columns: Vec<String>,
    /// The file is the made-up one of the picked analysis.
    example: bool,
    /// One box for each field of the picked analysis.
    inputs: Vec<Entity<Input>>,
    running: bool,
    /// Counts the runs, so that only the last one is shown and each writes into its own folder.
    turn: u64,
    said: Option<String>,
    answer: String,
    made: Vec<PathBuf>,
}

fn work_dir(turn: u64) -> PathBuf {
    std::env::temp_dir().join(format!("entropy-analyses-{}", std::process::id())).join(turn.to_string())
}

/// The columns of a table as the commands name them: the name and its unit.
fn columns_of(path: &Path) -> Result<Vec<String>, String> {
    let bytes = quarter_kit::disk::read_whole(path, quarter_kit::disk::LARGEST_TABLE)?;
    let sheet = entropy::lists::read_any(&name_of(path), &bytes)?;
    Ok(sheet.columns.iter().map(|k| sheet.heading(k)).collect())
}

impl Analyses {
    pub fn dress(&self, t: &quarter_shell::theme::Theme, cx: &mut Context<Entropy>) {
        for i in &self.inputs {
            let t = t.clone();
            i.update(cx, |b, cx| {
                b.theme = t;
                cx.notify();
            });
        }
    }
}

impl Entropy {
    /// Opens the page, with the table in front when there is one.
    pub fn begin_analyses(&mut self, cx: &mut Context<Self>) {
        let front = self.table().and_then(|t| t.path.clone());
        if self.analyses.is_none() {
            self.analyses = Some(Analyses::default());
        }
        if let Some(path) = front.filter(|p| self.analyses.as_ref().is_some_and(|a| a.file.as_ref() != Some(p))) {
            if self.page == Page::Table {
                self.analyse_file(path, cx);
            }
        }
        (self.page, self.notice) = (Page::Analyses, None);
        cx.notify();
    }

    fn analyse_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match columns_of(&path) {
            Ok(columns) => {
                let Some(a) = &mut self.analyses else { return };
                (a.file, a.columns, a.example) = (Some(path), columns, false);
                (a.said, a.answer, a.made) = (None, String::new(), vec![]);
                // What was entered named columns of the other table.
                for i in &a.inputs {
                    i.update(cx, |b, cx| b.set("", cx));
                }
                cx.notify();
            }
            Err(e) => self.say(format!("Could not open {}: {e}.", name_of(&path)), false, cx),
        }
    }

    pub fn pick_analysis(&mut self, n: usize, cx: &mut Context<Self>) {
        let Some(job) = JOBS.get(n) else { return };
        let theme = self.theme.clone();
        let inputs: Vec<Entity<Input>> = job.fields.iter().map(|f| {
            let t = theme.clone();
            cx.new(|cx| Input::new(f.label, t, cx))
        }).collect();
        let Some(a) = &mut self.analyses else { return };
        (a.picked, a.inputs, a.said, a.answer, a.made, a.running) = (Some(n), inputs, None, String::new(), vec![], false);
        a.turn += 1;
        // The made-up table of another analysis is not this one's.
        if a.example {
            (a.file, a.columns, a.example) = (None, vec![], false);
        }
        cx.notify();
    }

    /// Writes the made-up table of the picked analysis, fills the form and runs it.
    pub fn analysis_example(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &mut self.analyses else { return };
        let Some(job) = a.picked.map(|n| &JOBS[n]) else { return };
        if job.data != Data::None {
            a.turn += 1;
            let dir = work_dir(a.turn);
            let path = dir.join(format!("example-{}.csv", job.command));
            let text = analyses::example(job.data);
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &text)) {
                return self.say(format!("The example could not be written: {e}."), false, cx);
            }
            a.columns = text.lines().next().unwrap_or_default().split(',').map(String::from).collect();
            (a.file, a.example) = (Some(path), true);
        }
        for (i, f) in a.inputs.iter().zip(job.fields) {
            i.update(cx, |b, cx| b.set(f.example, cx));
        }
        cx.notify();
    }

    fn set_field(&mut self, field: usize, value: &str, cx: &mut Context<Self>) {
        let Some(a) = &self.analyses else { return };
        let Some(job) = a.picked.map(|n| &JOBS[n]) else { return };
        let (Some(input), Some(f)) = (a.inputs.get(field), job.fields.get(field)) else { return };
        let was = input.read(cx).text().to_string();
        let new = match f.kind {
            // A column is put in or taken out of the list.
            Kind::Columns | Kind::Each => {
                let mut all: Vec<&str> = was.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
                match all.iter().position(|x| *x == value) {
                    Some(i) => _ = all.remove(i),
                    None => all.push(value),
                }
                all.join(",")
            }
            _ if was == value => String::new(),
            _ => value.to_string(),
        };
        input.update(cx, |b, cx| b.set(&new, cx));
        cx.notify();
    }

    pub fn run_analysis(&mut self, cx: &mut Context<Self>) {
        let Some(a) = &mut self.analyses else { return };
        let Some(job) = a.picked.map(|n| &JOBS[n]) else { return };
        if a.running {
            return;
        }
        a.turn += 1;
        let turn = a.turn;
        let dir = work_dir(turn);
        let values: Vec<String> = a.inputs.iter().map(|i| i.read(cx).text().to_string()).collect();
        let file = a.file.as_ref().map(|p| p.to_string_lossy().into_owned());
        let out = |ending: &str| dir.join(format!("{}.{ending}", job.command)).to_string_lossy().into_owned();
        let words = match analyses::words(job, file.as_deref(), &values, &out) {
            Ok(w) => w,
            Err(e) => {
                (a.said, a.answer, a.made) = (Some(format!("Not run. {e}.")), String::new(), vec![]);
                return cx.notify();
            }
        };
        let files: Vec<PathBuf> = job.fields.iter().filter_map(|f| if let Kind::Out(e) = f.kind { Some(PathBuf::from(out(e))) } else { None }).collect();
        (a.running, a.said, a.answer, a.made) = (true, None, String::new(), vec![]);
        self.jobs += 1;
        let work = cx.background_spawn(async move {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            std::process::Command::new(me).arg("--cli").args(&words).current_dir(&dir).output().map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let done = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                let Some(a) = &mut s.analyses else { return };
                // Another analysis or another run was asked meanwhile.
                if a.turn != turn {
                    return;
                }
                a.running = false;
                match done {
                    Ok(o) => {
                        a.said = Some(analyses::said(o.status.code()).to_string());
                        let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                        text.push_str(&String::from_utf8_lossy(&o.stderr));
                        a.answer = text;
                        a.made = files.into_iter().filter(|f| f.is_file()).collect();
                    }
                    Err(e) => a.said = Some(format!("Not run: {e}.")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_analysis_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(p) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| s.analyse_file(p, cx)).ok();
        })
        .detach();
    }

    /// Keeps a file that an analysis made, such as a chart, where the person says. It was made in a temporary folder.
    fn keep_made(&mut self, made: PathBuf, cx: &mut Context<Self>) {
        let Some(a) = &self.analyses else { return };
        let data = a.file.clone().filter(|_| !a.example);
        let dir = quarter_kit::save::dir(data.as_deref());
        let name = name_of(&made);
        let ending = made.extension().unwrap_or_default().to_string_lossy().into_owned();
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let p = quarter_kit::save::with_extension(p, &ending);
            this.update(cx, |s, cx| {
                // Never over the data that was read.
                if data.as_deref() == Some(p.as_path()) {
                    return s.say("Not saved: that is the data file. Choose a different name.", false, cx);
                }
                match std::fs::copy(&made, &p) {
                    Ok(_) => {
                        quarter_kit::save::used(&p);
                        s.say(format!("Saved {}.", p.display()), true, cx);
                    }
                    Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn analyses_page(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let Some(a) = &self.analyses else { return div().flex_1() };
        let note = |text: String, ink: &'static str| div().flex_none().text_size(px(scale::LABEL)).line_height(relative(1.4)).text_color(c(ink)).child(text);
        let chip = |id: SharedString, text: String, on: bool| {
            quarter_kit::reach(t, div().id(id)).flex_none().px_2().py_1().rounded(px(8.)).cursor_pointer().text_size(px(scale::LABEL))
                .bg(if on { c(t.surface_selected) } else { crate::view::soft(t) }).child(text)
        };

        // The list, by group.
        let mut groups: Vec<&str> = vec![];
        for j in JOBS {
            if !groups.contains(&j.group) {
                groups.push(j.group);
            }
        }
        let mut list: Vec<gpui::AnyElement> = vec![];
        for g in groups {
            list.push(div().flex_none().pt_2().px_2().child(small_title(t, g)).into_any_element());
            for (n, j) in JOBS.iter().enumerate().filter(|x| x.1.group == g) {
                let on = a.picked == Some(n);
                list.push(quarter_kit::reach(t, div().id(("job", n))).flex_none().px_2().py_1().rounded(px(8.)).cursor_pointer().when(on, |d| d.bg(c(t.surface_selected))).when(!on, |d| d.hover(|h| h.bg(c(t.surface_hover)))).child(j.name).on_click(cx.listener(move |s, _, _, cx| s.pick_analysis(n, cx))).into_any_element());
            }
        }

        let mut body: Vec<gpui::AnyElement> = vec![];
        match a.picked.map(|n| &JOBS[n]) {
            None => body.push(note("Pick an analysis on the left. Each one has an example that runs as it is.".into(), t.ink_2).into_any_element()),
            Some(job) => {
                body.push(div().flex_none().text_size(px(scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(job.name).into_any_element());
                body.push(note(job.about.into(), t.ink_2).into_any_element());
                if job.data != Data::None {
                    let which = match &a.file {
                        Some(_) if a.example => "Table: made-up example data".to_string(),
                        Some(f) => format!("Table: {}", name_of(f)),
                        None => "No table yet.".to_string(),
                    };
                    body.push(note(which, t.ink_2).into_any_element());
                }
                body.push(div().flex().flex_none().flex_wrap().gap_2()
                    .when(job.data != Data::None, |d| d.child(button(t, "analyse-open", "Open file…", Some("folder-open"), Look::Quiet, cx.listener(|s, _, _, cx| s.pick_analysis_file(cx)))))
                    .child(button(t, "analyse-example", "Use example", Some("flask-conical"), Look::Quiet, cx.listener(|s, _, _, cx| s.analysis_example(cx))))
                    .into_any_element());
                for (i, (f, input)) in job.fields.iter().zip(&a.inputs).enumerate() {
                    if matches!(f.kind, Kind::Out(_)) {
                        continue;
                    }
                    let now = input.read(cx).text().to_string();
                    let label = if f.needed { f.label.to_string() } else { format!("{} (may be left empty)", f.label) };
                    body.push(div().pt_1().child(note(label, t.ink_3)).into_any_element());
                    let choices: Vec<String> = match f.kind {
                        Kind::Column | Kind::Columns | Kind::Each => a.columns.clone(),
                        Kind::Choice(all) => all.iter().filter(|x| !x.is_empty()).map(|x| x.to_string()).collect(),
                        Kind::Switch => vec!["yes".to_string()],
                        _ => vec![],
                    };
                    if !matches!(f.kind, Kind::Switch | Kind::Choice(_)) {
                        body.push(div().flex().flex_none().max_w(px(460.)).child(quarter_kit::pieces::field(t, input.clone(), "", false)).into_any_element());
                    }
                    if !choices.is_empty() {
                        let chips: Vec<_> = choices.into_iter().enumerate().map(|(k, x)| {
                            let on = now.split(',').any(|y| y.trim() == x);
                            chip(SharedString::from(format!("choice {i} {k}")), x.clone(), on).on_click(cx.listener(move |s, _, _, cx| s.set_field(i, &x, cx)))
                        }).collect();
                        body.push(div().flex().flex_none().flex_wrap().gap_1().children(chips).into_any_element());
                    }
                }
                body.push(div().flex().flex_none().pt_2().child(button(t, "analyse-run", if a.running { "Running…" } else { "Run" }, Some("play"), Look::Primary, cx.listener(|s, _, _, cx| s.run_analysis(cx)))).into_any_element());
            }
        }
        if let Some(said) = &a.said {
            body.push(div().pt_2().font_weight(FontWeight::MEDIUM).child(said.clone()).into_any_element());
        }
        if !a.made.is_empty() {
            let open: Vec<_> = a.made.iter().enumerate().flat_map(|(i, f)| {
                let (path, ending) = (f.clone(), f.extension().unwrap_or_default().to_string_lossy().to_lowercase());
                let table = ending == "csv";
                let what = if table { "new table".to_string() } else { ending.to_uppercase() };
                let kept = f.clone();
                [
                    button(t, ("made", i), SharedString::from(format!("Open {what}")), Some(if table { "database" } else { "chart-line" }), Look::Quiet, cx.listener(move |s, _, _, cx| {
                        if table { s.open(path.clone(), cx) } else { cx.open_with_system(&path) }
                    })).into_any_element(),
                    button(t, ("keep", i), SharedString::from(format!("Save {what} as…")), Some("save"), Look::Quiet, cx.listener(move |s, _, _, cx| s.keep_made(kept.clone(), cx))).into_any_element(),
                ]
            }).collect();
            body.push(div().flex().flex_none().flex_wrap().gap_2().children(open).into_any_element());
        }
        if !a.answer.is_empty() {
            let all = a.answer.clone();
            body.push(div().flex().flex_none().child(button(t, "analyse-copy", "Copy answer", Some("copy"), Look::Quiet, cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(all.clone()))))).into_any_element());
            body.push(div().flex().flex_col().flex_none().font_family(t.font_mono).text_size(px(scale::LABEL)).children(a.answer.lines().take(SHOWN).map(|l| div().child(l.to_string()))).into_any_element());
            if a.answer.lines().count() > SHOWN {
                body.push(note(format!("The first {SHOWN} lines are shown. Copy answer has all."), t.ink_3).into_any_element());
            }
        }

        quarter_kit::dock::region(t).flex().flex_1().min_h_0().min_w_0()
            .child(div().id("analyses-list").flex().flex_col().flex_none().w(px(260.)).min_h_0().overflow_y_scroll().follows_focus().p_2().children(list))
            .child(div().id("analyses-form").flex().flex_col().flex_1().min_w_0().min_h_0().overflow_y_scroll().follows_focus().p_4().gap_2().children(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn an_example_fills_the_form_and_a_column_is_chosen(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        let n = JOBS.iter().position(|j| j.command == "correlate").unwrap();
        s.update(cx, |s, cx| {
            s.begin_analyses(cx);
            s.pick_analysis(n, cx);
            s.analysis_example(cx);
            s.set_field(0, "before", cx);
        });
        let typed = s.read_with(cx, |s, cx| s.analyses.as_ref().map(|a| a.inputs[0].read(cx).text().to_string()));
        assert_eq!(typed.as_deref(), Some("diameter,length"));
    }
}
