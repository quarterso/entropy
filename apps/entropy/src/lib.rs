//! Entropy by Quarter: the data science app.
//!
//! First slice: [`tables`] compares two data files by key through the engine
//! (the real `quarter` CLI today), and [`runs`] compares two runs' metrics files
//! with per-metric deltas and an honest noise note.

/// The fit moved to its own crate, so that Voltage uses the same one. The path `entropy::fit` stays.
pub use quarter_fit as fit;

/// The most that is read of a file, a log or a table: more would fill the memory. A larger one is refused with both sizes.
pub const LARGEST_FILE: u64 = 2 << 30;

/// The command line, for `entropy` and for the window's program when it is started with `--cli`.
#[cfg(feature = "sql")]
pub mod cli;
pub mod explain;
#[cfg(feature = "sql")]
mod blanks;
pub mod analyses;
pub mod bars;
pub mod boxplot;
pub mod by_part;
pub mod capability;
pub mod capstudy;
pub mod capstudy_page;
#[cfg(feature = "sql")]
mod capstudy_cli;
pub mod control;
pub mod correlation;
pub mod curves;
pub mod fitcheck;
pub mod fitwords;
pub mod flow;
pub mod offers;
pub mod gauge_out;
pub mod groups;
pub mod held;
pub mod histogram;
pub mod johnson;
#[cfg(feature = "sql")]
mod jobs;
pub mod leftout;
pub mod listed;
pub mod lists;
pub mod lists_out;
pub mod mean;
mod mixed;
pub mod normality;
pub mod notebook;
pub mod parts;
pub mod points_stay;
pub mod quantiles;
pub mod reshape;
#[cfg(feature = "sql")]
pub mod learn;
pub mod dist;
pub mod quality;
pub mod chart_svg;
pub mod quality2;
#[cfg(feature = "sql")]
pub mod quality2_cli;
#[cfg(feature = "sql")]
pub mod quality_cli;
pub mod robust;
pub mod summary;
pub mod rule_edit;
pub mod rules;
pub mod runs;
pub mod sample;
pub mod sample_size;
pub mod sheet;
pub mod spectrum;
pub mod stats;
pub mod steps;
pub mod study_kept;
pub mod subgroups;
pub mod sweep;
pub mod tables;
#[cfg(feature = "sql")]
mod taken;
pub mod tidy;
pub mod tidy_cli;
pub mod units;
pub mod units_out;
pub mod workbook;
#[cfg(feature = "sql")]
pub mod xlsx_out;
pub mod yields;

use quarter_shell::{accent, base_palette, AppInfo, Capability, Palette};

pub fn app() -> AppInfo {
    AppInfo { name: "Entropy", discipline: "data science", accent: accent::ENTROPY }
}

/// The base commands plus this discipline's first ones.
pub fn palette() -> Palette {
    let mut p = base_palette();
    p.register("entropy.compare-tables", "Compare two tables by key", Capability::Compare).expect("unique");
    p.register("entropy.run-compare", "Which metrics moved between two training runs", Capability::Runs).expect("unique");
    p.register("entropy.checkpoint-notebook", "Checkpoint a notebook and its data", Capability::Checkpoints).expect("unique");
    p
}

#[cfg(test)]
mod tests {
    #[test]
    fn registers_its_commands() {
        assert!(super::palette().len() > 3);
        assert!(super::palette().get("entropy.compare-tables").is_some());
    }
}

/// Readers that no real file has proven, with what is not known: it stands at the top of every page (quarter_report).
pub fn unproven() -> Vec<(String, String)> {
    vec![
        ("Parquet and SQLite files".into(), "read by the SQL engine, and no real file of them was held against a second program".into()),
    ]
}
