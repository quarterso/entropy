//! The page that cleans a table step by step: type a step, see how many rows it left, remove it again. The steps are saved
//! as a small file and run on the next data file. The engine is `entropy::steps`; the file that was read is never changed.

use std::path::{Path, PathBuf};

use entropy::sheet::Sheet;
use entropy::steps::{self, Run, Step};
use entropy::tidy::Raw;
use gpui::{Context, Div, Entity, FontWeight, PathPromptOptions, SharedString, div, prelude::*, px, relative};
use quarter_kit::FollowsFocus;
use quarter_kit::input::{Input, InputEvent};
use quarter_kit::{Kind, button, c, icon_button, scale, small_title};
use quarter_shell::theme::Theme;

use crate::state::{Entropy, Page, Table, name_of};

/// The largest table that is cleaned in the window: the steps run again after each change.
const MOST: u64 = 64 << 20;
/// The rows and columns of the result that are shown on the page.
const SHOWN_ROWS: usize = 30;
const SHOWN_COLUMNS: usize = 8;

pub struct Clean {
    /// The name of the data.
    name: String,
    /// The data file. None for the example.
    data: Option<PathBuf>,
    raw: Raw,
    steps: Vec<String>,
    /// The file of steps, once it was opened or saved.
    file: Option<PathBuf>,
    /// The steps as they were opened or saved last.
    saved: Vec<String>,
    input: Entity<Input>,
    run: Run,
    /// Why the typed step was not added.
    wrong: Option<String>,
    /// How many tables were shown as a tab, for their names.
    shown: usize,
    /// What a run on a folder did, a line for each file.
    folder: Vec<String>,
}

/// The other table of a join: beside the steps, then beside the data. The example has its own.
fn load(name: &str, file: Option<&Path>, data: Option<&Path>) -> Result<Raw, String> {
    if data.is_none() && name == steps::EXAMPLE_OTHER_NAME {
        return Raw::read(steps::EXAMPLE_OTHER.as_bytes());
    }
    let dirs = [file.and_then(Path::parent), data.and_then(Path::parent)];
    let at = dirs.iter().flatten().map(|d| d.join(name)).find(|p| p.is_file()).ok_or("the file is not beside the steps or the data")?;
    Raw::read(&quarter_kit::disk::read_whole(&at, MOST)?)
}

impl Clean {
    pub fn title(&self) -> String {
        format!("Clean {}", self.name)
    }

    pub fn unsaved(&self) -> bool {
        self.steps != self.saved
    }

    pub fn dress(&self, t: &Theme, cx: &mut Context<Entropy>) {
        let t = t.clone();
        self.input.update(cx, |i, cx| {
            i.theme = t;
            cx.notify();
        });
    }

    fn rerun(&mut self) {
        let (file, data) = (self.file.clone(), self.data.clone());
        self.run = steps::run(&self.raw, &self.steps, &|name| load(name, file.as_deref(), data.as_deref()));
    }
}

fn read_data(path: &Path) -> Result<Raw, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "xlsx" | "xlsm" | "parquet" | "sqlite" | "db") {
        return Err(format!("steps run on text tables such as CSV. Save this .{ext} file as CSV first"));
    }
    Raw::read(&quarter_kit::disk::read_whole(path, MOST)?)
}

impl Entropy {
    /// From the rail: the steps that are open, else the table in front, else the example.
    pub fn begin_clean(&mut self, cx: &mut Context<Self>) {
        if self.clean.is_some() {
            self.page = Page::Clean;
            return cx.notify();
        }
        if self.table().is_some_and(|t| t.path.is_some()) { self.clean_front(cx) } else { self.clean_example(cx) }
    }

    /// Cleans the file of the table in front. Steps that are open run on it: this is how they go on to the next data file.
    pub fn clean_front(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.table().and_then(|t| t.path.clone()) else { return self.clean_example(cx) };
        self.clean_data(path, cx);
    }

    fn clean_data(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let raw = match read_data(&path) {
            Ok(r) => r,
            Err(e) => return self.say(format!("Could not open {} for cleaning: {e}.", name_of(&path)), false, cx),
        };
        // The steps of the example are not carried over to a file, unless somebody changed them.
        let keep = self.clean.as_ref().is_some_and(|k| k.data.is_some() || k.unsaved());
        if !keep {
            self.clean = None;
        }
        self.start(name_of(&path), Some(path), raw, cx);
    }

    /// The example table with its steps.
    pub fn clean_example(&mut self, cx: &mut Context<Self>) {
        if self.clean.as_ref().is_some_and(Clean::unsaved) {
            (self.page, self.notice) = (Page::Clean, None);
            return self.say("Save the steps first. The example would replace them.", false, cx);
        }
        let Ok(raw) = Raw::read(steps::EXAMPLE_DATA.as_bytes()) else { return };
        self.clean = None;
        self.start("example boards".into(), None, raw, cx);
        if let Some(k) = &mut self.clean {
            k.steps = steps::EXAMPLE_STEPS.iter().map(|s| s.to_string()).collect();
            k.saved = k.steps.clone();
            k.rerun();
        }
    }

    fn start(&mut self, name: String, data: Option<PathBuf>, raw: Raw, cx: &mut Context<Self>) {
        match &mut self.clean {
            Some(k) => {
                (k.name, k.data, k.raw, k.wrong) = (name, data, raw, None);
                k.folder = vec![];
                k.rerun();
            }
            None => {
                let theme = self.theme.clone();
                let input = cx.new(|cx| Input::new("A step, such as: keep rows where speed > 5", theme, cx));
                cx.subscribe(&input, |s: &mut Entropy, _, e, cx| {
                    if matches!(e, InputEvent::Enter { .. }) {
                        s.add_step(cx);
                    }
                })
                .detach();
                let run = steps::run(&raw, &[], &|_| Err(String::new()));
                self.clean = Some(Clean { name, data, raw, steps: vec![], file: None, saved: vec![], input, run, wrong: None, shown: 0, folder: vec![] });
            }
        }
        (self.page, self.notice) = (Page::Clean, None);
        cx.notify();
    }

    pub fn add_step(&mut self, cx: &mut Context<Self>) {
        let Some(k) = &mut self.clean else { return };
        let typed = k.input.read(cx).text().trim().to_string();
        if typed.is_empty() {
            return;
        }
        if k.run.stopped.is_some() {
            k.wrong = Some("Remove the step that no longer applies first. The new step would not run.".into());
            return cx.notify();
        }
        // With the whole names of the columns, so that the saved step stops at a column in another unit.
        let line = match Step::parse(&typed).and_then(|s| s.whole_names(&k.run.raw)) {
            Ok(s) => s.line(),
            Err(e) => {
                k.wrong = Some(format!("Not added: {e}."));
                return cx.notify();
            }
        };
        k.steps.push(line);
        k.rerun();
        if let Some(why) = k.run.stopped.clone() {
            k.steps.pop();
            k.rerun();
            k.wrong = Some(format!("Not added. {why}"));
        } else {
            k.wrong = None;
            k.input.update(cx, |i, cx| i.set("", cx));
        }
        cx.notify();
    }

    fn remove_step(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(k) = &mut self.clean else { return };
        if i >= k.steps.len() {
            return;
        }
        // It goes back into the box, so that it can be changed and added again.
        let line = k.steps.remove(i);
        k.input.update(cx, |b, cx| b.set(&line, cx));
        k.wrong = None;
        k.rerun();
        cx.notify();
    }

    fn pick_clean_data(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Run the steps on this table".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(p) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| s.clean_data(p, cx)).ok();
        })
        .detach();
    }

    /// The steps on every table of a folder, into a folder "cleaned" inside it. No file is written over.
    fn pick_clean_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Run the steps on this folder".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(from) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| s.clean_folder(from, cx)).ok();
        })
        .detach();
    }

    pub(crate) fn clean_folder(&mut self, from: PathBuf, cx: &mut Context<Self>) {
        let Some(k) = &self.clean else { return };
        if k.steps.is_empty() {
            return self.say("There is no step to run.", false, cx);
        }
        let (lines, file) = (k.steps.clone(), k.file.clone());
        self.jobs += 1;
        let work = cx.background_spawn(async move {
            let to = from.join("cleaned");
            let done = steps::on_folder(&lines, &from, &to, &|name| load(name, file.as_deref(), Some(&from.join("any.csv"))));
            (to, done)
        });
        cx.spawn(async move |this, cx| {
            let (to, done) = work.await;
            this.update(cx, |s, cx| {
                s.jobs -= 1;
                let Some(k) = &mut s.clean else { return };
                k.folder = match done {
                    Ok((said, all)) => {
                        let head = format!("Run on a folder. {} New tables are in {}.", if all { "All files were written." } else { "Not every file was written or checked: read the lines." }, to.display());
                        std::iter::once(head).chain(said).collect()
                    }
                    Err(e) => vec![format!("Not run: {e}.")],
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn open_steps(&mut self, cx: &mut Context<Self>) {
        if self.clean.as_ref().is_some_and(Clean::unsaved) {
            return self.ask_drop("Open other steps?", "The steps on this page are in no file and are lost. Save them first to keep them.", "Open", cx, |s, _, cx| s.pick_steps(cx));
        }
        self.pick_steps(cx);
    }

    fn pick_steps(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Open steps".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let Some(p) = p.into_iter().next() else { return };
            this.update(cx, |s, cx| {
                let text = quarter_kit::disk::read_whole(&p, 1 << 20).map(|b| String::from_utf8_lossy(&b).into_owned());
                let lines = match text {
                    Ok(t) => steps::lines_of(&t),
                    Err(e) => return s.say(format!("Could not open {}: {e}.", name_of(&p)), false, cx),
                };
                if lines.is_empty() {
                    return s.say(format!("{} holds no step.", name_of(&p)), false, cx);
                }
                if let Some(k) = &mut s.clean {
                    (k.steps, k.saved, k.file, k.wrong) = (lines.clone(), lines, Some(p), None);
                    k.rerun();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_steps(&mut self, cx: &mut Context<Self>) {
        let Some(k) = &self.clean else { return };
        if k.steps.is_empty() {
            return self.say("There is no step to save.", false, cx);
        }
        let dir = quarter_kit::save::dir(k.file.as_deref().or(k.data.as_deref()));
        let rx = cx.prompt_for_new_path(&dir, Some("clean.steps"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let p = quarter_kit::save::with_extension(p, "steps");
            this.update(cx, |s, cx| {
                let Some(k) = &mut s.clean else { return };
                // Never over the data, whatever its name ends with.
                if k.data.as_deref() == Some(p.as_path()) {
                    return s.say("Not saved: that is the data file. Choose a different name.", false, cx);
                }
                match std::fs::write(&p, steps::file_of(&k.steps)) {
                    Ok(()) => {
                        quarter_kit::save::used(&p);
                        k.saved = k.steps.clone();
                        let told = format!("Saved {}.", p.display());
                        k.file = Some(p);
                        s.say(told, true, cx);
                    }
                    Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn save_cleaned(&mut self, cx: &mut Context<Self>) {
        let Some(k) = &self.clean else { return };
        let dir = quarter_kit::save::dir(k.data.as_deref());
        let rx = cx.prompt_for_new_path(&dir, Some("cleaned.csv"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let p = quarter_kit::save::with_extension(p, "csv");
            this.update(cx, |s, cx| {
                let Some(k) = &s.clean else { return };
                if k.run.stopped.is_some() {
                    return s.say("Not saved: a step did not run, so the table is not finished.", false, cx);
                }
                let text = k.run.table(&k.name, k.raw.rows.len());
                match entropy::lists_out::write_new(&p, text.as_bytes()) {
                    Ok(()) => {
                        quarter_kit::save::used(&p);
                        s.say(format!("Saved {}. The file that was read is not changed.", p.display()), true, cx);
                    }
                    Err(e) => s.say(format!("Not saved: {e}."), false, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// The result as a table in a tab, to plot and to check.
    fn show_cleaned(&mut self, cx: &mut Context<Self>) {
        let Some(k) = &mut self.clean else { return };
        let text = k.run.table(&k.name, k.raw.rows.len());
        k.shown += 1;
        let name = format!("Cleaned {} {}", k.name, k.shown);
        match Sheet::read(text.as_bytes()) {
            Ok(s) => self.put(Table::new(name, None, s), cx),
            Err(e) => self.say(format!("Could not show the result: {e}."), false, cx),
        }
    }

    pub fn clean_page(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let Some(k) = &self.clean else { return div().flex_1() };
        let note = |text: String, ink: &'static str| div().flex_none().text_size(px(scale::LABEL)).line_height(relative(1.4)).text_color(c(ink)).child(text);
        let file = k.file.as_deref().map_or_else(|| "not saved in a file".to_string(), name_of);
        let head = div().flex().flex_col().flex_none().gap_2().px_4().py_3()
            .child(div().text_size(px(scale::TITLE)).font_weight(FontWeight::SEMIBOLD).child(k.title()))
            .child(note(format!("{} rows in, {} rows out. Steps: {file}. The file that was read is never changed.", k.raw.rows.len(), k.run.raw.rows.len()), t.ink_2))
            .child(div().flex().flex_wrap().gap_2()
                .child(button(t, "clean-data", "Run on other data…", Some("folder-open"), Kind::Quiet, cx.listener(|s, _, _, cx| s.pick_clean_data(cx))))
                .child(button(t, "clean-folder", "Run on a folder…", Some("folder-open"), Kind::Quiet, cx.listener(|s, _, _, cx| s.pick_clean_folder(cx))))
                .child(button(t, "clean-open", "Open steps…", Some("folder-open"), Kind::Quiet, cx.listener(|s, _, _, cx| s.open_steps(cx))))
                .child(button(t, "clean-save", "Save steps…", Some("save"), Kind::Quiet, cx.listener(|s, _, _, cx| s.save_steps(cx))))
                .child(button(t, "clean-show", "Show result", Some("chart-line"), Kind::Quiet, cx.listener(|s, _, _, cx| s.show_cleaned(cx))))
                .child(button(t, "clean-table", "Save table…", Some("download"), Kind::Primary, cx.listener(|s, _, _, cx| s.save_cleaned(cx)))));

        let mut body: Vec<gpui::AnyElement> = k.folder.iter().map(|l| note(l.clone(), t.ink_2).into_any_element()).collect();
        body.push(small_title(t, "Steps").into_any_element());
        if k.steps.is_empty() {
            body.push(note("No step yet. Type one below and press Enter.".into(), t.ink_3).into_any_element());
        }
        for (i, line) in k.steps.iter().enumerate() {
            let done = k.run.done.get(i);
            let counted = done.map_or_else(|| "not run".to_string(), |d| format!("{} rows before, {} after", d.before, d.after));
            body.push(div().id(SharedString::from(format!("step {i}"))).flex().flex_none().items_start().gap_3()
                .child(div().flex_1().min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(format!("{}. {line}", i + 1)))
                    .child(note(counted, t.ink_3))
                    .children(done.into_iter().flat_map(|d| d.said.iter()).map(|s| note(s.clone(), if s.starts_with("Not checked") { t.changed_ink } else { t.ink_2 }))))
                .child(icon_button(t, ("step-x", i), "x", "Remove this step", false, cx.listener(move |s, _, _, cx| s.remove_step(i, cx))))
                .into_any_element());
        }
        if let Some(why) = &k.run.stopped {
            body.push(note(why.clone(), t.removed_ink).into_any_element());
        }
        body.push(div().flex().flex_none().items_center().gap_2()
            .child(quarter_kit::pieces::field(t, k.input.clone(), "", false))
            .child(button(t, "step-add", "Add step", Some("plus"), Kind::Quiet, cx.listener(|s, _, _, cx| s.add_step(cx))))
            .into_any_element());
        if let Some(why) = &k.wrong {
            body.push(note(why.clone(), t.removed_ink).into_any_element());
        }
        body.push(div().flex().flex_col().flex_none().gap_1().children(steps::FORMS.iter().map(|f| note(f.to_string(), t.ink_3))).into_any_element());

        // What the table is now.
        let r = &k.run.raw;
        let cell = |text: String| div().flex_none().w(px(130.)).pr_2().truncate().text_size(px(scale::LABEL)).child(text);
        let line = |cells: &[String]| div().flex().flex_none().h(px(scale::TABLE_ROW)).children(cells.iter().take(SHOWN_COLUMNS).map(|x| cell(x.clone())));
        body.push(small_title(t, "Table now").into_any_element());
        body.push(line(&r.names).font_weight(FontWeight::SEMIBOLD).into_any_element());
        for row in r.rows.iter().take(SHOWN_ROWS) {
            body.push(line(row).into_any_element());
        }
        if r.rows.len() > SHOWN_ROWS || r.names.len() > SHOWN_COLUMNS {
            body.push(note(format!("The first {} of {} rows and {} of {} columns are shown. Show result has all.", SHOWN_ROWS.min(r.rows.len()), r.rows.len(), SHOWN_COLUMNS.min(r.names.len()), r.names.len()), t.ink_3).into_any_element());
        }

        quarter_kit::dock::region(t).flex().flex_col().flex_1().min_h_0().min_w_0()
            .child(head)
            .child(div().id("clean").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_4().pb_4().gap_2().children(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_example_is_cleaned_and_a_step_is_added_and_removed(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| s.clean_example(cx));
        let rows = |s: &Entropy| s.clean.as_ref().map(|k| (k.run.raw.rows.len(), k.steps.len(), k.run.stopped.clone()));
        assert_eq!(s.read_with(cx, |s, _| rows(s)), Some((2, 5, None)));
        s.update(cx, |s, cx| {
            let input = s.clean.as_ref().unwrap().input.clone();
            input.update(cx, |i, cx| i.set("keep rows where rows > 3", cx));
            s.add_step(cx);
        });
        assert_eq!(s.read_with(cx, |s, _| rows(s)), Some((2, 6, None)));
        s.update(cx, |s, cx| s.remove_step(5, cx));
        assert_eq!(s.read_with(cx, |s, _| rows(s)), Some((2, 5, None)));
    }
}
