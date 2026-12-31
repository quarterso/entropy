//! Entropy by Quarter: the window. Tables of measurements, plots, fits, and SQL over files.
//!
//! `entropy-app [FILE]` opens a table. `entropy-app OLD NEW`, or a folder with two lists in it, says what changed between
//! them. The engines live in `apps/entropy` and `crates/query`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analyse;
mod book;
mod charts;
mod clean;
#[cfg(test)]
mod first_open;
mod flow;
mod fresh;
mod lists;
mod models;
mod state;
mod study;
mod table_out;
mod sql;
mod units;
mod view;
#[cfg(test)]
mod first_run;
#[cfg(test)]
mod hunt_tests;
#[cfg(test)]
mod lot_tests;

use std::path::PathBuf;

use gpui::{App, WindowOptions, prelude::*, px, size};
use quarter_settings::Page;
use state::Entropy;

pub const PAGES: &[Page] = &[Page { id: "about", title: "About", icon: "info", sections: &[] }];

fn main() {
    quarter_kit::timing::start();
    // `Entropy.exe --cli ...` is the command line of Entropy: the engine is shipped once, in this program, and the small
    // `cli\entropy.exe` beside it passes its words on to here. No window opens.
    if std::env::args_os().nth(1).is_some_and(|a| a == "--cli") {
        quarter_launch::use_parent_console();
        entropy::cli::run(std::env::args().skip(2).collect())
    }
    // Kernel and Hub ask what changed in a file of ours as `entropy-app --explain NAME BEFORE AFTER`: answered, no window.
    let asked: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = quarter_explain::serve(&asked, entropy::explain::parts, None) {
        std::process::exit(code);
    }
    env_logger::init();
    if let Some(d) = quarter_kit::settings::quarter_dir() {
        quarter_kit::crash::watch(d.join("Entropy"), "Entropy", env!("CARGO_PKG_VERSION"));
    }
    let files: Vec<PathBuf> = std::env::args_os().skip(1).filter_map(|f| std::path::absolute(f).ok()).collect();
    gpui_platform::application().with_assets(quarter_kit::Assets(&[])).run(move |cx: &mut App| {
        if let Err(e) = quarter_kit::load_fonts(cx) {
            eprintln!("entropy: the fonts did not load: {e}");
        }
        quarter_kit::settings::init("Entropy", PAGES, cx);
        quarter_kit::status::set_app_version(env!("CARGO_PKG_VERSION"));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = quarter_kit::place::window_bounds("Entropy", size(px(1360.), px(860.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(bounds), window_min_size: Some(size(px(960.), px(600.))), ..quarter_kit::window_options("Entropy", "quarter.entropy") },
            move |window, cx| {
                cx.new(|cx| {
                    quarter_kit::place::remember("Entropy", window, cx);
                    Entropy::new(files, window, cx)
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod save_tests {
    /// Every save dialog of this app starts where the kit says (next to the open file, then where the last file was used) and
    /// what it writes goes through the kit for its ending: one helper for all apps, in crates/kit/src/save.rs.
    #[test]
    fn every_save_dialog_starts_where_the_kit_says_and_adds_its_ending() {
        for (name, src) in [("models.rs", include_str!("models.rs")), ("book.rs", include_str!("book.rs")), ("flow.rs", include_str!("flow.rs")), ("sql.rs", include_str!("sql.rs")), ("study.rs", include_str!("study.rs")), ("clean.rs", include_str!("clean.rs"))] {
            let src = src.split("#[cfg(test)]").next().unwrap();
            assert_eq!(src.matches("prompt_for_new_path(").count(), src.matches("quarter_kit::save::dir(").count(), "{name}: a dialog starts somewhere else");
            assert!(src.contains("quarter_kit::save::with_extension(") || src.contains("quarter_kit::save::with_one_of(") || src.contains("with_type(") || src.contains("with_end("), "{name}: no ending is added");
        }
    }
}
