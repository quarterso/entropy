//! Small jobs of the job list, one command in each file. They share what is here: reading numbers without a gap, a
//! seeded shuffle and a plain picture. Exit codes: 0 answered (or nothing found), 1 found or FAIL, 2 refused, 5 not checked.

mod acf;
mod equivalence;
mod levels;
mod probplot;
mod ranks;
mod rty;
mod runchart;
mod runsheet;
mod sample;
mod sampling;
mod lsq;
mod regress;
mod predict;
mod plot;
mod dictionary;
mod power;
mod anova2;
mod life;
mod logistic;
mod distfit;
mod resample;
mod t2;
mod nonnormal;
mod plans;
mod design;
mod effects;
mod optimum;
mod filter;
mod pca;
mod forecast;
mod multiples;
mod machine;
mod subsets;
mod study;
mod standard;
mod caldates;
mod multivari;
mod track;
mod flatten;
mod fetch;
mod testfile;
mod questions;
mod models;
mod figure;
mod dash;
mod livetext;
mod assume;
mod arima;
mod records;
mod testruns;
mod python;
mod keepsake;
mod report;
mod papers;
mod origin;
mod catalog;
mod xcorr;
mod peaks;
mod equation;
mod survival;

use crate::cli::fail;
use crate::sheet::{Sheet, short};

/// The jobs whose files can name a server, which somebody else may have written.
const ASKS: [&str; 5] = ["ask", "capa", "dashboard", "serve", "write"];
static TRUST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the person said yes, for this run, to whatever the file names.
fn trust() -> bool {
    TRUST.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn run(cmd: &str, args: &[String]) -> i32 {
    let mut args = args.to_vec();
    if ASKS.contains(&cmd) && args.iter().any(|a| a == "--trust") {
        args.retain(|a| a != "--trust");
        TRUST.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let args = args.as_slice();
    match cmd {
        "acf" => acf::run(args),
        "peaks" => peaks::run(args),
        "equation" => equation::run(args),
        "survival" => survival::run(args),
        "equivalence" => equivalence::run(args),
        "levels" => levels::run(args),
        "probplot" => probplot::run(args),
        "ranks" => ranks::run(args),
        "rty" => rty::run(args),
        "runchart" => runchart::run(args),
        "runsheet" => runsheet::run(args),
        "sample" => sample::run(args),
        "sampling" => sampling::run(args),
        "regress" => regress::run(args),
        "predict" => predict::run(args),
        "plot" => plot::run(args),
        "dictionary" => dictionary::run(args),
        "power" => power::run(args),
        "anova2" => anova2::run(args),
        "life" => life::run(args),
        "logistic" => logistic::run(args),
        "distfit" => distfit::run(args),
        "resample" => resample::run(args),
        "t2" => t2::run(args),
        "nonnormal" => nonnormal::run(args),
        "plans" => plans::run(args),
        "design" => design::run(args),
        "effects" => effects::run(args),
        "optimum" => optimum::run(args),
        "filter" => filter::run(args),
        "pca" => pca::pca(args),
        "cluster" => pca::cluster(args),
        "forecast" => forecast::run(args),
        "multiples" => multiples::multiples(args),
        "matrix" => multiples::matrix(args),
        "machine" => machine::run(args),
        "subsets" => subsets::run(args),
        "grrx" => study::grrx(args),
        "emp" => study::emp(args),
        "checkstd" => standard::run(args),
        "caldue" => caldates::due(args),
        "calimpact" => caldates::impact(args),
        "multivari" => multivari::multivari(args),
        "fishbone" => multivari::fishbone(args),
        "track" => track::track(args),
        "sweep" => track::sweep(args),
        "flatten" => flatten::run(args),
        "fetch" => fetch::run(args),
        "testfile" => testfile::run(args),
        "ask" => questions::ask(args),
        "put" => questions::put(args),
        "models" => models::run(args),
        "tune" => models::tune(args),
        "picture" => figure::picture(args),
        "figure" => figure::figure(args),
        "histchart" => figure::histchart(args),
        "boxchart" => figure::boxchart(args),
        "dashboard" => dash::dashboard(args),
        "serve" => dash::serve(args),
        "write" => livetext::run(args),
        "assume" => assume::run(args),
        "arima" => arima::run(args),
        "capa" => records::capa(args),
        "testplan" => records::testplan(args),
        "testruns" => testruns::run(args),
        "notebook" => python::notebook(args),
        "pins" => python::pinned(args),
        "versions" => keepsake::run(args),
        "report" => report::run(args),
        "papers" => papers::run(args),
        "derive" => origin::derive(args),
        "origin" => origin::origin(args),
        "catalog" => catalog::run(args),
        _ => xcorr::run(args),
    }
}

/// The numbers of a column, every one of them. A blank or a word is never left out in silence: it is named, and None.
fn all_numbers(s: &Sheet, at: usize) -> Option<Vec<f64>> {
    let c = &s.columns[at];
    let Some(v) = c.numbers() else {
        println!("Not checked: {} holds something that is no number.", c.name);
        return None;
    };
    if let Some(i) = v.iter().position(|x| !x.is_finite()) {
        println!("Not checked: row {} of {} is blank or no number.", i + 1, c.name);
        return None;
    }
    Some(v.to_vec())
}

/// The SHA-256 of a file that another file names. One that is no plain file, such as /dev/zero or a pipe, would be read without an end.
fn sum_of(path: &std::path::Path) -> Result<String, String> {
    if !path.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("it is no plain file, so it is not read".into());
    }
    quarter_report::sha256_file(path).map_err(|e| e.to_string())
}

/// Every value the same. Said by comparing them: a variance of eight 0.1s is not exactly 0 in floating point.
fn flat(v: &[f64]) -> bool {
    v.windows(2).all(|w| w[0] == w[1])
}

fn whole(set: &std::collections::HashMap<&str, &str>, k: &str) -> Option<u64> {
    set.get(k).map(|v| v.parse::<u64>().unwrap_or_else(|_| fail(&format!("{k} needs a whole number, not \"{v}\""))))
}

/// splitmix64: the same seed gives the same order on every machine.
fn shuffle(n: usize, seed: u64) -> Vec<usize> {
    let mut state = seed;
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        order.swap(i, (z % (i as u64 + 1)) as usize);
    }
    order
}

/// splitmix64 as a source of draws: the same seed gives the same ones on every machine.
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A whole number below n.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// A number above 0 and below 1.
    fn even(&mut self) -> f64 {
        ((self.next() >> 12) as f64 + 0.5) / (1u64 << 52) as f64
    }
}

/// The column names in A,B,C, none of them empty.
fn listed<'a>(on: &'a str, usage: &str) -> Vec<&'a str> {
    let names: Vec<&str> = on.split(',').map(str::trim).collect();
    if names.iter().any(|n| n.is_empty()) { fail(usage) } else { names }
}

/// One panel of a picture: dots, lines through points, and names of the two axes.
struct Panel {
    title: String,
    x: String,
    y: String,
    dots: Vec<(f64, f64)>,
    lines: Vec<Vec<(f64, f64)>>,
}

fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Writes the panels one under the other into a new SVG file. A file that exists is never written over.
fn picture(to: &str, panels: &[Panel]) {
    let (w, h, left, plot_w, plot_h) = (760., 320., 90., 620., 230.);
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {}\" font-family=\"sans-serif\" font-size=\"11\">\n", h * panels.len() as f64);
    s += &format!("<rect width=\"{w}\" height=\"{}\" fill=\"#fff\"/>\n", h * panels.len() as f64);
    for (k, p) in panels.iter().enumerate() {
        let top = h * k as f64 + 40.;
        let all = || p.dots.iter().chain(p.lines.iter().flatten());
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for (x, y) in all() {
            (x0, x1, y0, y1) = (x0.min(*x), x1.max(*x), y0.min(*y), y1.max(*y));
        }
        if x1 <= x0 {
            x1 = x0 + 1.;
        }
        if y1 <= y0 {
            y1 = y0 + 1.;
        }
        let px = |x: f64| left + (x - x0) / (x1 - x0) * plot_w;
        let py = |y: f64| top + plot_h - (y - y0) / (y1 - y0) * plot_h;
        s += &format!("<text x=\"{left}\" y=\"{}\" font-size=\"14\">{}</text>\n", top - 14., esc(&p.title));
        s += &format!("<rect x=\"{left}\" y=\"{top}\" width=\"{plot_w}\" height=\"{plot_h}\" fill=\"none\" stroke=\"#999\"/>\n");
        s += &format!("<text x=\"{left}\" y=\"{0}\">{1}</text><text x=\"{2}\" y=\"{0}\" text-anchor=\"end\">{3}</text>\n", top + plot_h + 16., short(x0), left + plot_w, short(x1));
        s += &format!("<text x=\"{0}\" y=\"{1}\" text-anchor=\"end\">{2}</text><text x=\"{0}\" y=\"{3}\" text-anchor=\"end\">{4}</text>\n", left - 6., top + 10., short(y1), top + plot_h, short(y0));
        s += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n", left + plot_w / 2., top + plot_h + 30., esc(&p.x));
        s += &format!("<text x=\"10\" y=\"{}\">{}</text>\n", top + plot_h / 2., esc(&p.y));
        for line in &p.lines {
            let pts: Vec<String> = line.iter().map(|(x, y)| format!("{:.1},{:.1}", px(*x), py(*y))).collect();
            s += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#666\"/>\n", pts.join(" "));
        }
        for (x, y) in &p.dots {
            s += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"2.5\" fill=\"#135\"/>\n", px(*x), py(*y));
        }
    }
    s += "</svg>\n";
    crate::lists_out::write_new(std::path::Path::new(to), s.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}.");
}
