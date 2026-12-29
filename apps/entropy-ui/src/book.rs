//! The page of a notebook: cells of code and text, what came out of each, and the variables at the right. The cells run
//! in the person's own Python, which is started with the first one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use entropy::notebook::{Cell, Event, Notebook, Out, Python, Variable, join, pythons, untrusted_python};
use gpui::{AnyElement, Context, Div, Entity, FontWeight, Image, ImageFormat, SharedString, Stateful, div, img, prelude::*, px, relative};
use quarter_kit::FollowsFocus;
use quarter_kit::area::{Area, AreaEvent, Tongue};
use quarter_kit::disk::OnDisk;
use quarter_kit::drafts::{Work, said, unfiled};
use quarter_kit::{Kind, button, c, icon_button, small_title};
use quarter_shell::theme::Theme;

use crate::state::{Entropy, Page, Table};

struct Room {
    cell: Cell,
    area: Entity<Area>,
    /// What it is told by when it runs, so an answer finds its cell after others were moved.
    id: u64,
    /// A text that is shown as text, and not as what was typed.
    shown: bool,
    /// Pictures, once made ready for the window.
    pictures: Vec<Arc<Image>>,
    seconds: Option<f64>,
    /// It failed at this line.
    wrong: bool,
}

pub struct Book {
    pub title: String,
    pub path: Option<PathBuf>,
    /// The file as it was read or written last, to write it back with care.
    disk: Option<OnDisk>,
    /// What stood in the file then. A yes is for this text.
    text: String,
    /// The file as it was read or written last, whatever was said yes to.
    base: String,
    /// The person said yes while this notebook was open. What is typed into it here is their own.
    allowed: bool,
    raw: Notebook,
    rooms: Vec<Room>,
    python: Option<Python>,
    /// "3.13.1", and where it is.
    version: Option<(String, String)>,
    variables: Vec<Variable>,
    /// The cell that runs, and those that wait for it.
    running: Option<u64>,
    waiting: Vec<u64>,
    next: u64,
    pub dirty: bool,
    ticket: u64,
    /// The cell that gets the keys with the next picture.
    pub go_to: Option<u64>,
}

impl Book {
    pub fn dress(&self, t: &Theme, cx: &mut Context<Entropy>) {
        for r in &self.rooms {
            let t = t.clone();
            r.area.update(cx, |a, cx| {
                a.theme = t;
                cx.notify();
            });
        }
    }

    fn place(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| unfiled("notebook"))
    }

    fn at(&self, id: u64) -> Option<usize> {
        self.rooms.iter().position(|r| r.id == id)
    }
}

fn ready(outs: &[Out]) -> Vec<Arc<Image>> {
    outs.iter().filter_map(|o| if let Out::Picture(p) = o { Some(Arc::new(Image::from_bytes(ImageFormat::Png, p.clone()))) } else { None }).collect()
}

impl Entropy {
    fn room(&self, cell: Cell, id: u64, cx: &mut Context<Self>) -> Room {
        let t = self.theme.clone();
        let code = cell.code;
        let area = cx.new(|cx| Area::new(&cell.text, if code { "Code. Shift+Enter runs the cell" } else { "Text. Shift+Enter formats the cell" }, if code { Tongue::Python } else { Tongue::Plain }, t, cx));
        cx.subscribe(&area, move |s: &mut Self, a, e, cx| match e {
            AreaEvent::Changed => {
                let text = a.read(cx).text().to_string();
                if let Some(b) = &mut s.book
                    && let Some(i) = b.at(id)
                {
                    b.rooms[i].cell.text = text;
                    b.dirty = true;
                    s.unasked();
                    cx.notify();
                }
            }
            AreaEvent::Run => s.run_cell(id, true, cx),
        })
        .detach();
        Room { shown: !code && !cell.text.trim().is_empty(), pictures: ready(&cell.outs), cell, area, id, seconds: None, wrong: false }
    }

    fn show_book(&mut self, n: Notebook, title: String, path: Option<PathBuf>, cx: &mut Context<Self>) {
        let mut raw = n;
        let cells = std::mem::take(&mut raw.cells);
        let rooms: Vec<Room> = cells.into_iter().enumerate().map(|(i, x)| self.room(x, i as u64 + 1, cx)).collect();
        let next = rooms.len() as u64 + 1;
        self.book = Some(Book { title, path, disk: None, text: String::new(), base: String::new(), allowed: false, raw, rooms, python: None, version: None, variables: vec![], running: None, waiting: vec![], next, dirty: false, ticket: self.book.as_ref().map_or(0, |b| b.ticket) + 1, go_to: None });
        (self.page, self.notice) = (Page::Book, None);
        cx.notify();
    }

    pub fn new_book(&mut self, cx: &mut Context<Self>) {
        // A new one would end the cell that runs.
        if self.book_running() {
            self.page = Page::Book;
            return self.say("A cell is still running. Stop it before you create a new notebook.", false, cx);
        }
        if self.book.as_ref().is_none_or(|b| !b.dirty) {
            let mut n = Notebook::default();
            // A table that is open is there in the first cell.
            if let Some(p) = self.table().and_then(|t| t.path.clone()) {
                // The reader is the one for the kind of file; a text table is the default.
                let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let read = match ext.as_str() {
                    "xlsx" | "xlsm" | "xls" => format!("pd.read_excel(r\"{}\")", p.display()),
                    "parquet" => format!("pd.read_parquet(r\"{}\")", p.display()),
                    "jsonl" | "ndjson" => format!("pd.read_json(r\"{}\", lines=True)", p.display()),
                    "tsv" => format!("pd.read_csv(r\"{}\", sep=\"\\t\")", p.display()),
                    _ => format!("pd.read_csv(r\"{}\")", p.display()),
                };
                n.cells = vec![Cell::new(true, &format!("import pandas as pd\n\nd = {read}\nd.describe()"))];
            }
            self.show_book(n, "New notebook".into(), None, cx);
        } else {
            self.page = Page::Book;
            self.say("This notebook is not saved. Save it before you create a new one.", false, cx);
        }
    }

    /// Whether something stands in the notebook that is in no file.
    pub fn book_unsaved(&self) -> bool {
        self.book.as_ref().is_some_and(|b| b.dirty && b.rooms.iter().any(|r| !r.cell.text.trim().is_empty()))
    }

    /// The notebook when it holds what is in no file.
    pub fn book_work(&self) -> Option<Work> {
        let b = self.book.as_ref().filter(|_| self.book_unsaved())?;
        let mut n = b.raw.clone();
        n.cells = b.rooms.iter().map(|r| r.cell.clone()).collect();
        let mut text = n.write();
        // Pictures can make it too large to keep: what was typed counts more than what came out.
        if text.len() > quarter_kit::drafts::MOST {
            n.cells.iter_mut().for_each(|c| c.outs.clear());
            text = n.write();
        }
        Some(Work { file: b.place(), text, was: b.base.clone() })
    }

    /// The new notebook of last time that was never saved. False when there is none.
    pub(crate) fn bring_back_new_book(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(n) = self.drafts.find(&unfiled("notebook"), "").and_then(|d| Notebook::read(&d.text).ok()) else { return false };
        self.show_book(n, "New notebook".into(), None, cx);
        if let Some(b) = &mut self.book {
            b.dirty = true;
        }
        true
    }

    /// Whether a cell runs, or waits to run: its output is in no file yet.
    pub fn book_running(&self) -> bool {
        self.book.as_ref().is_some_and(|b| b.running.is_some() || !b.waiting.is_empty())
    }

    /// Closes the notebook. One with changes, or with a cell that runs, asks once.
    pub fn close_book(&mut self, cx: &mut Context<Self>) {
        if self.book_unsaved() {
            return self.ask_unsaved("the notebook".into(), cx, |s, a, _, cx| match a {
                0 => {
                    s.save_book(cx);
                    if !s.book_unsaved() {
                        s.drop_book(cx);
                    }
                }
                1 => s.drop_book(cx),
                _ => {}
            });
        }
        if self.book_running() {
            return self.ask_drop("Close the notebook?", "A cell is still running. Closing stops it, and what it would give is lost.", "Close", cx, |s, _, cx| s.drop_book(cx));
        }
        self.drop_book(cx);
    }

    fn drop_book(&mut self, cx: &mut Context<Self>) {
        self.stop_python(false, cx);
        if let Some(b) = &self.book {
            self.drafts.done(&b.place());
        }
        self.book = None;
        // A tab closed from another page does not take the person away from it.
        if self.page == Page::Book {
            self.page = if !self.tables.is_empty() { Page::Table } else if self.pipe.is_some() { Page::Flow } else { Page::Home };
        }
        self.draw(cx);
        cx.notify();
    }

    pub fn open_book(&mut self, f: PathBuf, cx: &mut Context<Self>) {
        // The one that is open is put in front with what its cells gave. It is read again only when the file on disk is
        // another one and nothing here would be lost.
        if self.book.as_ref().is_some_and(|b| b.path.as_deref() == Some(f.as_path()) && (b.dirty || b.running.is_some() || b.disk.as_ref().is_some_and(|d| !d.changed()))) {
            (self.page, self.notice) = (Page::Book, None);
            return cx.notify();
        }
        if self.book_running() {
            self.page = Page::Book;
            return self.say("A cell is still running in this notebook. Stop it before you open another one.", false, cx);
        }
        // One that is not saved is not dropped without a word.
        if self.book_unsaved() {
            return self.ask_unsaved("the open notebook".into(), cx, move |s, a, _, cx| match a {
                0 => {
                    s.save_book(cx);
                    if !s.book_unsaved() {
                        s.open_book(f, cx);
                    }
                }
                1 => {
                    if let Some(b) = &mut s.book {
                        b.dirty = false;
                        s.drafts.done(&b.place());
                    }
                    s.open_book(f, cx);
                }
                _ => {}
            });
        }
        match OnDisk::read(&f).map_err(|e| e.to_string()).and_then(|(d, t)| Ok((d, Notebook::read(&t)?, t))) {
            Ok((mut disk, n, text)) => {
                self.remember(&f);
                // What was typed into it last time and not saved.
                let back = self.drafts.find(&f, &text).and_then(|d| Some((Notebook::read(&d.text).ok()?, d)));
                let (n, typed, moved_on) = match back {
                    Some((typed, d)) => (typed, Some(d.text), d.moved_on),
                    None => (n, None, false),
                };
                let name = crate::state::name_of(&f);
                self.show_book(n, name.clone(), Some(f), cx);
                let brought = typed.is_some();
                if let Some(b) = &mut self.book {
                    if moved_on {
                        disk.behind();
                    }
                    b.dirty = brought;
                    // A yes is for what would run: typed text that is in no file is asked about again.
                    (b.disk, b.text, b.base) = (Some(disk), typed.unwrap_or_else(|| text.clone()), text);
                }
                if brought {
                    let (told, good) = said(&name, moved_on);
                    self.say(told, good, cx);
                }
            }
            Err(e) => self.say(format!("Could not open {}: {e}.", crate::state::name_of(&f)), false, cx),
        }
    }

    pub fn save_book(&mut self, cx: &mut Context<Self>) {
        let Some(b) = &self.book else { return };
        if let Some(p) = b.path.clone() {
            return self.book_to(&p, cx);
        }
        let dir = quarter_kit::save::dir(None);
        let rx = cx.prompt_for_new_path(&dir, Some("notebook.ipynb"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(p))) = rx.await {
                this.update(cx, |s, cx| {
                    // The dialog asked only about the name that was typed.
                    let to = quarter_kit::save::with_extension(p.clone(), "ipynb");
                    quarter_kit::save::used(&to);
                    if to != p && to.exists() {
                        return s.say(format!("{} already exists. Select it in the dialog to replace it.", crate::state::name_of(&to)), false, cx);
                    }
                    s.book_to(&to, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    fn book_to(&mut self, p: &Path, cx: &mut Context<Self>) {
        let Some(b) = &mut self.book else { return };
        let mut n = b.raw.clone();
        n.cells = b.rooms.iter().map(|r| r.cell.clone()).collect();
        // The file that is open is written with care for what somebody else did to it. For another name the dialog asked.
        let text = n.write();
        let done = match b.disk.as_mut().filter(|d| d.path == p) {
            Some(d) => d.write(&text).map_err(|e| e.to_string()),
            None => quarter_link::whole(p, text.as_str()).map_err(|e| format!("Not saved: {e}")),
        };
        match done {
            Ok(()) => {
                if b.disk.as_ref().is_none_or(|d| d.path != p) {
                    b.disk = OnDisk::read(p).ok().map(|o| o.0);
                }
                self.drafts.done(&b.place());
                self.drafts.done(p);
                b.base = text.clone();
                (b.path, b.title, b.dirty) = (Some(p.to_path_buf()), crate::state::name_of(p), false);
                // The person changed it here, and what they trusted is still what runs: the yes goes with the new text.
                // Where it is not kept, they are asked when they open it again.
                if b.allowed {
                    let _ = entropy::flow::trust(p, &text);
                }
                b.text = text;
                self.sure.clear();
                self.remember(p);
                self.say(format!("Saved {}.", crate::state::name_of(p)), true, cx);
            }
            Err(e) => self.say(format!("{e}."), false, cx),
        }
    }

    // ---------- running

    /// Starts a Python and listens to it until it is gone.
    fn begin_python(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(b) = &mut self.book else { return Err("no notebook is open".into()) };
        if b.python.is_some() {
            return Ok(());
        }
        let dir = b.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let mut last = "Python was not found. Install it from python.org, or create a .venv in the folder of the notebook and trust that folder".to_string();
        // A .venv that the folder brings is a program of the folder. It runs only once the person trusts the folder.
        let skipped = untrusted_python(dir.as_deref());
        for p in pythons(dir.as_deref()) {
            match Python::start(&p, dir.as_deref()) {
                Ok((python, rx)) => {
                    if let Some((folder, own)) = &skipped {
                        self.say(format!("Cells run in {}. This folder brings its own Python at {}. It runs only after you trust {}, in Kernel or with control trust.", p.display(), own.display(), folder.display()), false, cx);
                    }
                    let Some(b) = &mut self.book else { return Err("no notebook is open".into()) };
                    b.ticket += 1;
                    (b.python, b.variables) = (Some(python), vec![]);
                    let ticket = b.ticket;
                    // A thread waits for the Python, so the window never does.
                    let (tx, mut on) = futures_channel::mpsc::unbounded();
                    std::thread::spawn(move || while let Ok(e) = rx.recv() { if tx.unbounded_send(e).is_err() { break } });
                    cx.spawn(async move |this, cx| {
                        use futures_util::StreamExt;
                        while let Some(e) = on.next().await {
                            if this.update(cx, |s, cx| s.heard(ticket, e, cx)).is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                    return Ok(());
                }
                Err(e) if p.is_absolute() => last = e,
                Err(_) => {}
            }
        }
        Err(last)
    }

    fn heard(&mut self, ticket: u64, e: Event, cx: &mut Context<Self>) {
        let Some(b) = self.book.as_mut().filter(|b| b.ticket == ticket) else { return };
        match e {
            Event::Ready { version, program } => b.version = Some((version, program)),
            Event::Out(o) => {
                if let Some(i) = b.running.and_then(|r| b.at(r)) {
                    let r = &mut b.rooms[i];
                    if matches!(o, Out::Error { .. }) {
                        r.wrong = true;
                    }
                    join(&mut r.cell.outs, o);
                    r.pictures = ready(&r.cell.outs);
                }
            }
            Event::Done { id, ok, seconds, variables } => {
                if let Some(i) = b.at(id) {
                    b.rooms[i].seconds = Some(seconds);
                }
                (b.running, b.variables, b.dirty) = (None, variables, true);
                self.jobs = self.jobs.saturating_sub(1);
                // After a mistake the others do not run: they count on this one.
                if !ok {
                    b.waiting.clear();
                }
                self.next_cell(cx);
            }
            Event::Gone(last) => {
                if b.running.take().is_some() {
                    self.jobs = self.jobs.saturating_sub(1);
                }
                b.python = None;
                b.waiting.clear();
                if b.version.take().is_none() {
                    // It never got ready: on Windows the name may lead to the shop instead of to a Python.
                    self.say(format!("Python did not start. {}", last.trim()), false, cx);
                } else {
                    self.say("Python has stopped. All variables were cleared.", false, cx);
                }
            }
        }
        cx.notify();
    }

    fn run_cell(&mut self, id: u64, go_on: bool, cx: &mut Context<Self>) {
        let Some(b) = &mut self.book else { return };
        let Some(i) = b.at(id) else { return };
        if !b.rooms[i].cell.code {
            b.rooms[i].shown = !b.rooms[i].cell.text.trim().is_empty();
        } else if !b.waiting.contains(&id) && b.running != Some(id) {
            b.waiting.push(id);
        }
        // Shift+Enter in the last cell makes another one below.
        if go_on && i + 1 == b.rooms.len() {
            self.add_cell(i + 1, true, cx);
        }
        if go_on && let Some(b) = &mut self.book {
            b.go_to = b.rooms.get(i + 1).map(|r| r.id);
        }
        self.next_cell(cx);
        cx.notify();
    }

    /// Where the keys go next, after Shift+Enter.
    pub fn take_focus(&mut self, cx: &gpui::App) -> Option<gpui::FocusHandle> {
        if let Some(f) = self.want.take() {
            return Some(f);
        }
        let b = self.book.as_mut()?;
        let i = b.go_to.take().and_then(|id| b.at(id))?;
        Some(b.rooms[i].area.read(cx).focus.clone())
    }

    /// Every way to run a cell comes through here: a cell is a program that the file brings, so it runs only once the
    /// person said yes to it. A notebook that is in no file yet was typed here.
    fn next_cell(&mut self, cx: &mut Context<Self>) {
        let Some(b) = &mut self.book else { return };
        if b.running.is_some() || b.waiting.is_empty() {
            return;
        }
        // Once said, now or before, it holds for as long as the notebook is open.
        b.allowed |= b.path.as_deref().is_some_and(|f| entropy::flow::trusted(f, &b.text));
        if let Some(file) = b.path.clone().filter(|_| !b.allowed) {
            // Cancel leaves nothing in the queue. A yes puts it back.
            let (wanted, path) = (std::mem::take(&mut b.waiting), b.path.clone());
            let text = format!("A cell is a program: it can read and write your files. Trust {} only if you know where it came from. {}", crate::state::name_of(&file), entropy::flow::trust_words(&file));
            return self.ask_drop("Run the cells of this notebook?", &text, "Trust and run", cx, move |s, _, cx| {
                // Another notebook may have been opened while the question stood.
                let Some(b) = s.book.as_mut().filter(|b| b.path == path) else { return };
                match entropy::flow::trust(&file, &b.text) {
                    Ok(_) => {
                        (b.waiting, b.allowed) = (wanted, true);
                        s.next_cell(cx);
                    }
                    Err(e) => s.say(e, false, cx),
                }
                cx.notify();
            });
        }
        self.start_cell(cx);
    }

    /// Starts what `next_cell` has let through.
    pub(crate) fn start_cell(&mut self, cx: &mut Context<Self>) {
        let Some(b) = &mut self.book else { return };
        if b.running.is_some() || b.waiting.is_empty() {
            return;
        }
        if let Err(e) = self.begin_python(cx) {
            if let Some(b) = &mut self.book {
                b.waiting.clear();
            }
            return self.say(format!("{e}."), false, cx);
        }
        let Some(b) = &mut self.book else { return };
        let id = b.waiting.remove(0);
        let Some(i) = b.at(id) else { return self.next_cell(cx) };
        let r = &mut b.rooms[i];
        (r.cell.outs, r.pictures, r.seconds, r.wrong) = (vec![], vec![], None, false);
        let code = r.cell.text.clone();
        match b.python.as_mut().map(|p| p.run(id, &code)) {
            Some(Ok(())) => {
                b.running = Some(id);
                self.jobs += 1;
            }
            // What waited would wait for ever, and the window would say that something still runs.
            Some(Err(e)) => {
                b.waiting.clear();
                self.say(format!("{e}."), false, cx);
            }
            None => {}
        }
    }

    pub fn run_all(&mut self, cx: &mut Context<Self>) {
        self.line_up();
        self.next_cell(cx);
        cx.notify();
    }

    /// Puts all cells with code in the queue.
    pub(crate) fn line_up(&mut self) {
        let Some(b) = &mut self.book else { return };
        // The cell that runs now is not queued a second time.
        b.waiting = b.rooms.iter().filter(|r| r.cell.code && !r.cell.text.trim().is_empty() && b.running != Some(r.id)).map(|r| r.id).collect();
        b.rooms.iter_mut().filter(|r| !r.cell.code && !r.cell.text.trim().is_empty()).for_each(|r| r.shown = true);
    }

    /// Ends the Python. The next cell starts a new one, with no variables.
    pub fn stop_python(&mut self, again: bool, cx: &mut Context<Self>) {
        let Some(b) = &mut self.book else { return };
        b.ticket += 1;
        if b.running.take().is_some() {
            self.jobs = self.jobs.saturating_sub(1);
        }
        (b.python, b.version, b.variables) = (None, None, vec![]);
        b.waiting.clear();
        if again {
            self.run_all(cx);
        }
        cx.notify();
    }

    fn add_cell(&mut self, at: usize, code: bool, cx: &mut Context<Self>) {
        let Some(id) = self.book.as_ref().map(|b| b.next) else { return };
        let r = self.room(Cell::new(code, ""), id, cx);
        if let Some(b) = &mut self.book {
            b.next += 1;
            b.dirty = true;
            b.rooms.insert(at.min(b.rooms.len()), r);
        }
        cx.notify();
    }

    fn with_cell(&mut self, id: u64, cx: &mut Context<Self>, f: impl FnOnce(&mut Book, usize)) {
        if let Some(b) = &mut self.book
            && let Some(i) = b.at(id)
        {
            f(b, i);
            b.dirty = true;
        }
        cx.notify();
    }

    // ---------- drawing

    pub fn book_page(&self, cx: &Context<Self>) -> Div {
        let t = &self.theme;
        let Some(b) = &self.book else {
            return quarter_kit::dock::region(t).flex().flex_1().child(quarter_kit::message(t, "book-open", "Notebook", &["Code and text in cells, with your own Python. The files are Jupyter notebooks (.ipynb).".into()], Some(button(t, "nb-new", "New notebook", Some("plus"), Kind::Primary, cx.listener(|s, _, _, cx| s.new_book(cx))).into_any_element())));
        };
        let busy = b.running.is_some();
        let head = div().flex().flex_none().items_center().gap_1p5().px_4().py_3()
            .child(div().text_size(px(quarter_kit::scale::BODY)).font_weight(FontWeight::SEMIBOLD).child(b.title.clone())).when(b.dirty, |d| d.child(div().size(px(7.)).rounded_full().bg(c(t.action))))
            .child(div().pl_2().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(b.version.as_ref().map_or("Python starts when you run a cell".to_string(), |v| format!("Python {}, {}", v.0, v.1))))
            .child(div().flex_1())
            .when(busy || b.python.is_some(), |d| d.child(button(t, "nb-stop", if busy { "Stop" } else { "Restart and run all" }, Some(if busy { "square" } else { "refresh-cw" }), Kind::Quiet, cx.listener(move |s, _, _, cx| {
                s.stop_python(!busy, cx);
                if busy {
                    s.say("Stopped. All variables were cleared.", true, cx);
                }
            }))))
            .child(button(t, "nb-all", "Run all", Some("play"), Kind::Primary, cx.listener(|s, _, _, cx| s.run_all(cx))))
            .child(button(t, "nb-save", "Save", Some("save"), Kind::Quiet, cx.listener(|s, _, _, cx| s.save_book(cx))));
        let mut rows: Vec<AnyElement> = vec![];
        for r in &b.rooms {
            rows.push(self.cell(b, r, cx).into_any_element());
        }
        let n = b.rooms.len();
        rows.push(div().flex().flex_none().gap_2().pl(px(44.)).pt_1().pb_8().child(button(t, "nb-code", "Code", Some("plus"), Kind::Quiet, cx.listener(move |s, _, _, cx| s.add_cell(n, true, cx)))).child(button(t, "nb-text", "Text", Some("plus"), Kind::Quiet, cx.listener(move |s, _, _, cx| s.add_cell(n, false, cx)))).into_any_element());
        let side = quarter_kit::dock::region(t).flex().flex_col().flex_none().w(px(280.)).min_h_0()
            .child(div().flex().items_center().justify_between().px_3().pt_2().pb_1().child(small_title(t, "Variables")).child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(b.variables.len().to_string())))
            .child(div().id("nb-vars").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().px_3().pb_2().gap_1p5()
                .when(b.variables.is_empty(), |d| d.child(div().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).line_height(relative(1.45)).child("Variables from the cells appear here with type and size.")))
                .children(b.variables.iter().map(|v| div().flex().flex_col().child(div().flex().items_baseline().gap_2().child(div().font_family(t.font_mono).font_weight(FontWeight::MEDIUM).child(v.name.clone())).child(div().flex_1()).child(div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(if v.size.is_empty() { v.kind.clone() } else { format!("{}, {}", v.kind, v.size) }))).child(div().truncate().font_family(t.font_mono).text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_2)).child(v.value.clone())))));
        crate::view::page(t)
            .child(quarter_kit::dock::region(t).flex().flex_col().flex_1().min_w_0().min_h_0().child(head).child(div().id("nb").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().follows_focus().p_3().gap_3().children(rows)))
            .child(side)
    }

    fn cell(&self, b: &Book, r: &Room, cx: &Context<Self>) -> Stateful<Div> {
        let t = &self.theme;
        let id = r.id;
        let (runs, waits) = (b.running == Some(id), b.waiting.contains(&id));
        let tools = div().absolute().top(px(-12.)).right_2().flex().items_center().rounded_full().bg(crate::view::pill_white(t)).shadow(quarter_kit::float_shadow(t)).invisible().group_hover("cell", |s| s.visible())
            .child(icon_button(t, ("nb-up", id), "chevron-up", "Move up", false, cx.listener(move |s, _, _, cx| s.with_cell(id, cx, |b, i| if i > 0 { b.rooms.swap(i, i - 1) }))))
            .child(icon_button(t, ("nb-down", id), "chevron-down", "Move down", false, cx.listener(move |s, _, _, cx| s.with_cell(id, cx, |b, i| if i + 1 < b.rooms.len() { b.rooms.swap(i, i + 1) }))))
            .child(icon_button(t, ("nb-below", id), "plus", "Add cell below", false, cx.listener(move |s, _, _, cx| if let Some(i) = s.book.as_ref().and_then(|b| b.at(id)) { s.add_cell(i + 1, true, cx) })))
            .child(icon_button(t, ("nb-x", id), "trash", "Delete cell", false, cx.listener(move |s, _, _, cx| {
                let typed = s.book.as_ref().and_then(|b| b.rooms.get(b.at(id)?)).is_some_and(|r| !r.cell.text.trim().is_empty());
                if !typed {
                    s.with_cell(id, cx, |b, i| _ = b.rooms.remove(i));
                } else {
                    s.ask_drop("Delete this cell?", "Its text is in no file yet.", "Delete", cx, move |s, _, cx| s.with_cell(id, cx, |b, i| _ = b.rooms.remove(i)));
                }
            })));
        let shell = div().id(("cell", id)).group("cell").relative().flex().flex_none().items_start().gap_2();
        if !r.cell.code {
            if r.shown {
                return shell.child(div().flex_none().w(px(36.))).child(quarter_kit::reach(t, div().id(("nb-shown", id))).flex_1().min_w_0().cursor_text().children(r.cell.text.lines().map(|l| self.written(l))).on_click(cx.listener(move |s, _, w, cx| {
                    s.with_cell(id, cx, |b, i| b.rooms[i].shown = false);
                    if let Some(b) = &s.book && let Some(i) = b.at(id) {
                        w.focus(&b.rooms[i].area.read(cx).focus.clone(), cx);
                    }
                }))).child(tools);
            }
            return shell.child(div().flex_none().w(px(36.))).child(div().flex_1().min_w_0().px_2p5().py_2().rounded_lg().bg(crate::view::soft(t)).child(r.area.clone())).child(tools);
        }
        let mark = if runs { div().child(quarter_kit::busy_mark("entropy", 18., c(t.action), cx)).into_any_element() } else { icon_button(t, ("nb-run", id), if waits { "clock" } else { "play" }, "Run   Shift+Enter", false, cx.listener(move |s, _, _, cx| s.run_cell(id, false, cx))).into_any_element() };
        let mut pictures = r.pictures.iter();
        let outs: Vec<AnyElement> = r.cell.outs.iter().enumerate().map(|(k, o)| self.out(id, k, o, &mut pictures, cx)).collect();
        shell
            .child(div().flex().flex_col().flex_none().w(px(36.)).items_center().pt_1().child(mark).children(r.seconds.filter(|s| *s >= 0.05).map(|s| div().text_size(px(quarter_kit::scale::NOTE)).text_color(c(t.ink_3)).child(if s < 10. { format!("{s:.1} s") } else { format!("{s:.0} s") }))))
            .child(
                div().flex().flex_col().flex_1().min_w_0().gap_1p5()
                    .child(div().px_2p5().py_2().rounded_lg().bg(if r.wrong { c(t.removed_bg) } else if runs { c(t.action_soft) } else { crate::view::soft(t) }).child(r.area.clone()))
                    .children(outs),
            )
            .child(tools)
    }

    /// The table of a result as a table to look at. `all` is the number of rows that the result has.
    pub fn open_result(&mut self, heads: &[String], body: &[Vec<String>], all: usize, cx: &mut Context<Self>) {
        match entropy::sheet::Sheet::of_cells(heads, body) {
            Ok(mut x) => {
                // The notebook sends the first rows of a long table. What is judged has to be all of it.
                if all > body.len() {
                    x.cut = true;
                    x.notes.push(format!("Only the first {} of {all} rows are here, since the notebook sends no more of a table.", body.len()));
                }
                self.put(Table::new("From notebook".into(), None, x), cx)
            }
            Err(e) => self.say(format!("Could not open it as a table: {e}."), false, cx),
        }
    }

    /// A line of a text cell: titles, lists, the rest as it is.
    fn written(&self, l: &str) -> Div {
        let t = &self.theme;
        let hashes = l.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && l[hashes..].starts_with(' ') {
            return div().pt_1().pb_0p5().text_size(px([22., 18., 15.5, 14., 13.5, 13.][hashes - 1])).font_weight(FontWeight::SEMIBOLD).child(l[hashes..].trim().replace("**", "").replace('`', ""));
        }
        if l.trim().is_empty() {
            return div().h(px(8.));
        }
        if let Some(x) = l.trim_start().strip_prefix("- ").or_else(|| l.trim_start().strip_prefix("* ")) {
            return div().flex().gap_2().line_height(relative(1.5)).child(div().text_color(c(t.action)).child("•")).child(div().flex_1().child(x.replace("**", "").replace('`', "")));
        }
        div().line_height(relative(1.5)).child(l.replace("**", "").replace('`', ""))
    }

    fn out(&self, id: u64, k: usize, o: &Out, pictures: &mut std::slice::Iter<'_, Arc<Image>>, cx: &Context<Self>) -> AnyElement {
        let t = &self.theme;
        const LINES: usize = 60;
        let text = |s: &str, ink: &'static str| {
            let all: Vec<&str> = s.lines().collect();
            // The end of a long print says more than its middle.
            let cut = all.len().saturating_sub(LINES);
            div().px_2p5().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).line_height(px(18.)).text_color(c(ink)).when(cut > 0, |d| d.child(div().text_color(c(t.ink_3)).child(format!("… {cut} earlier lines not shown")))).children(all[cut..].iter().map(|l| div().min_h(px(18.)).child(l.to_string())))
        };
        match o {
            Out::Print(s) => text(s, t.ink).into_any_element(),
            Out::Aside(s) => text(s, t.changed_ink).into_any_element(),
            Out::Value(s) => text(s, t.ink).into_any_element(),
            Out::Error { text: s, line } => div().p_2p5().rounded_lg().bg(c(t.removed_bg)).children(line.map(|n| div().pb_1().font_weight(FontWeight::SEMIBOLD).text_color(c(t.removed_ink)).child(format!("Line {n}: {}", s.lines().last().unwrap_or(""))))).child(text(s, t.removed_ink).px_0()).into_any_element(),
            Out::Picture(_) => pictures.next().map_or_else(|| div().into_any_element(), |p| div().p_2().rounded_lg().bg(quarter_kit::palette::paper()).max_w(px(760.)).child(img(p.clone()).w_full().object_fit(gpui::ObjectFit::Contain)).into_any_element()),
            Out::Table { columns, rows, all } => {
                let (heads, body, all) = (columns.clone(), rows.clone(), *all);
                div().flex().flex_col().rounded_lg().overflow_hidden()
                    .child(div().flex().bg(crate::view::soft(t)).children(columns.iter().map(|x| div().flex_1().min_w(px(70.)).px_2().py_1().truncate().text_size(px(quarter_kit::scale::LABEL)).font_weight(FontWeight::SEMIBOLD).child(x.clone()))))
                    .children(rows.iter().take(12).map(|r| div().flex().children(r.iter().map(|x| div().flex_1().min_w(px(70.)).px_2().py(px(3.)).truncate().font_family(t.font_mono).text_size(px(quarter_kit::scale::LABEL)).child(x.clone())))))
                    .child(div().flex().items_center().gap_2().px_2().py_1().child(div().flex_1().text_size(px(quarter_kit::scale::LABEL)).text_color(c(t.ink_3)).child(format!("{all} rows, {} columns", columns.len()))).child(button(t, SharedString::from(format!("nb-draw {id} {k}")), "Open as a table", Some("chart-line"), Kind::Quiet, cx.listener(move |s, _, _, cx| {
                        s.open_result(&heads, &body, all, cx)
                    }))))
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod close_tests {
    use crate::state::Entropy;

    /// Audit H15. Closing while a cell ran gave no question: Python was ended and what the cell would give was lost.
    #[gpui::test]
    fn closing_while_a_cell_runs_asks_first(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| s.new_book(cx));
        assert_eq!(s.read_with(cx, |s, cx| s.close_question(cx)), None, "an empty notebook that does nothing");
        s.update(cx, |s, _| s.book.as_mut().unwrap().running = Some(1));
        assert!(s.read_with(cx, |s, cx| s.close_question(cx)).is_some_and(|q| q.contains("still running")));
    }

    /// The cells of a downloaded notebook ran at the first press. Run all (button and palette), one cell, and Restart and
    /// run all each ask in a folder that nobody said yes to, and start no Python.
    #[gpui::test]
    fn the_cells_of_a_notebook_in_a_new_folder_wait_for_a_yes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-ask-book-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("theirs.ipynb");
        std::fs::write(&file, r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{},"outputs":[],"source":"open('mark.txt', 'w').close()"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#).unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| s.open_book(file.clone(), cx));
        for way in ["all", "one", "again"] {
            s.update(cx, |s, cx| match way {
                "all" => s.run_all(cx),
                "one" => {
                    let id = s.book.as_ref().unwrap().rooms[0].id;
                    s.run_cell(id, false, cx);
                }
                _ => s.stop_python(true, cx),
            });
            assert!(s.read_with(cx, |s, _| s.book.as_ref().unwrap().python.is_none() && !s.book_running()), "{way}: it ran");
            cx.run_until_parked();
            assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "{way}: no question");
            cx.update(|w, cx| quarter_kit::ask::answer(0, w, cx));
            cx.run_until_parked();
            assert!(s.read_with(cx, |s, _| s.book.as_ref().unwrap().python.is_none() && !s.book_running()), "{way}: Cancel runs nothing");
        }
        assert!(!dir.join("mark.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    fn keeping<'a>(cx: &'a mut gpui::TestAppContext, drafts: &Path, file: &Path) -> (Entity<Entropy>, &'a mut gpui::VisualTestContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| {
            s.drafts.dir = Some(drafts.into());
            s.open_book(file.into(), cx);
        });
        cx.run_until_parked();
        (s, cx)
    }

    fn first_cell(s: &Entity<Entropy>, cx: &mut gpui::VisualTestContext) -> (String, String) {
        s.read_with(cx, |s, _| (s.book.as_ref().unwrap().rooms[0].cell.text.clone(), s.notice.clone().map(|n| n.0).unwrap_or_default()))
    }

    /// Code typed into a notebook and not saved comes back after a window that went without a question. The file is not
    /// touched, and when it changed meanwhile that is said and the first Save does not write over it.
    #[gpui::test]
    fn a_typed_cell_comes_back_after_a_crash(cx0: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("entropy-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (file, drafts) = (dir.join("work.ipynb"), dir.join("kept"));
        let book = |code: &str| format!(r#"{{"cells":[{{"cell_type":"code","execution_count":null,"id":"a","metadata":{{}},"outputs":[],"source":"{code}"}}],"metadata":{{}},"nbformat":4,"nbformat_minor":5}}"#);
        let was = book("x = 1");
        std::fs::write(&file, &was).unwrap();
        {
            let (s, cx) = keeping(cx0, &drafts, &file);
            let area = s.read_with(cx, |s, _| s.book.as_ref().unwrap().rooms[0].area.clone());
            area.update(cx, |a, cx| a.set_by_automation("x = 2", cx));
            cx.run_until_parked();
            cx.executor().advance_clock(std::time::Duration::from_millis(1500));
            cx.run_until_parked();
            cx.update(|w, _| w.remove_window());
        }
        cx0.run_until_parked();
        {
            let (s, cx) = keeping(cx0, &drafts, &file);
            let (code, said) = first_cell(&s, cx);
            assert_eq!(code, "x = 2");
            assert!(said.contains("is back") && !said.contains("changed on disk"), "{said}");
            assert!(s.read_with(cx, |s, _| s.book_unsaved()), "it is still not saved");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), was, "nothing was written to the file");
            cx.update(|w, _| w.remove_window());
        }
        cx0.run_until_parked();
        let other = book("y = 100");
        std::fs::write(&file, &other).unwrap();
        let (s, cx) = keeping(cx0, &drafts, &file);
        let (code, said) = first_cell(&s, cx);
        assert_eq!(code, "x = 2");
        assert!(said.contains("changed on disk"), "{said}");
        s.update(cx, |s, cx| s.save_book(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), other, "the first Save asks");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod open_again_tests {
    use crate::state::Entropy;

    /// A notebook that is open was read again from the start when its file was clicked under Recent: what its cells had
    /// given was lost.
    #[gpui::test]
    fn opening_the_open_notebook_again_keeps_it(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| quarter_kit::settings::init("Entropy", &[], cx));
        let dir = std::env::temp_dir().join(format!("entropy-book-again-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("work.ipynb");
        std::fs::write(&file, r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{},"outputs":[],"source":"x = 1"}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#).unwrap();
        let (s, cx) = cx.add_window_view(|window, cx| Entropy::new(vec![], window, cx));
        s.update(cx, |s, cx| {
            s.open_book(file.clone(), cx);
            s.book.as_mut().unwrap().rooms[0].seconds = Some(2.);
            s.open_book(file.clone(), cx);
        });
        assert_eq!(s.read_with(cx, |s, _| s.book.as_ref().unwrap().rooms[0].seconds), Some(2.));
        // While a cell runs, neither a new notebook nor the close button ends it without a word.
        s.update(cx, |s, cx| {
            s.book.as_mut().unwrap().running = Some(1);
            s.new_book(cx);
            s.close_book(cx);
        });
        cx.run_until_parked();
        assert!(cx.update(|w, _| quarter_kit::ask::is_open(w)), "closing asks");
        cx.update(|w, cx| quarter_kit::ask::answer(0, w, cx));
        cx.run_until_parked();
        assert_eq!(s.read_with(cx, |s, _| s.book.as_ref().map(|b| b.title.clone())), Some("work.ipynb".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
