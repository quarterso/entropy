//! The page of a capability study: one file of HTML with its pictures in it, to print, sign and hand in. It says the answer
//! first, then whether the process is stable, then the numbers and how they were worked out. On paper the charts are side by side, and
//! so are the tables under them.

use crate::capstudy::{Beyond, Curve, LEVEL, Study, place, ppm};
use crate::chart_svg::{Pane, draw};
use crate::sheet::short;

/// What stands on the page beside the numbers. What is empty is a line to write on.
#[derive(Debug, Clone, Default)]
pub struct Head {
    pub file: String,
    pub sha256: String,
    /// Where the limits come from, in words.
    pub limits: String,
    pub part: String,
    pub gauge: String,
    pub who: String,
    pub date: String,
    pub made_by: String,
}

fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const LEFT: f64 = 80.;
const WIDE: f64 = 430.;
const HIGH: f64 = 230.;
const TOP: f64 = 40.;

fn start(title: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 680 {}\" font-family=\"sans-serif\" font-size=\"11\">\n<title>{1}</title>\n<text x=\"{LEFT}\" y=\"18\" font-size=\"14\">{1}</text>\n<rect x=\"{LEFT}\" y=\"{TOP}\" width=\"{WIDE}\" height=\"{HIGH}\" fill=\"none\" stroke=\"#444\"/>\n", TOP + HIGH + 40., esc(title))
}

/// The ends of an axis, with a little room at both.
fn room(all: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = all.filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let by = if hi > lo { (hi - lo) * 0.04 } else { lo.abs().max(1.) * 0.5 };
    (lo - by, hi + by)
}

/// The bars, the limits and the target, and the two normal curves.
fn histogram(s: &Study) -> String {
    let h = &s.hist;
    let marks: Vec<(&str, f64)> = [("lower limit", s.cap.least), ("upper limit", s.cap.most), ("target", s.target)].into_iter().filter_map(|(n, v)| Some((n, v?))).collect();
    let (lo, hi) = room(h.edges.iter().copied().chain(marks.iter().map(|m| m.1)));
    let x = |v: f64| LEFT + (v - lo) / (hi - lo) * WIDE;
    let n = s.used.len() as f64;
    let bell = |v: f64, sd: f64| n * h.width * (-0.5 * ((v - s.cap.mean) / sd).powi(2)).exp() / (sd * (2. * std::f64::consts::PI).sqrt());
    // The heights of each curve at 201 places: the two normal ones, or the fitted one in their place.
    let places: Vec<f64> = (0..=200).map(|i| lo + (hi - lo) * f64::from(i) / 200.).collect();
    let curves: Vec<(&str, String, Vec<f64>)> = match &s.curve {
        Some(c) => vec![("#2e7d5b", format!("{} curve", c.held.family.name()), places.iter().map(|v| if *v <= 0. && c.held.family.positive() { 0. } else { n * h.width * c.held.family.log_likelihood(c.held.params, &[*v]).exp() }).collect())],
        None => [("#2e7d5b", "normal, SD overall", s.cap.overall), ("#8a5a00", "normal, SD within", s.cap.within)].into_iter().filter(|c| c.2 > 0. && h.width > 0.).map(|(ink, name, sd)| (ink, name.to_string(), places.iter().map(|v| bell(*v, sd)).collect())).collect(),
    };
    let tallest = h.counts.iter().map(|c| *c as f64).fold(1., f64::max);
    let highest = curves.iter().flat_map(|c| c.2.iter().copied()).filter(|v| v.is_finite()).fold(tallest, f64::max);
    // A fitted curve can rise without end at 0. It is cut at twice the tallest bar.
    let top = 1.05 * if s.curve.is_some() { highest.min(tallest * 2.) } else { highest };
    let y = |v: f64| TOP + HIGH - v.min(top) / top * HIGH;
    let mut out = start(&format!("Histogram of {}", s.name));
    for (i, c) in h.counts.iter().enumerate() {
        let (a, b) = (x(h.edges[i]), x(h.edges[i + 1]));
        out += &format!("<rect class=\"bar\" x=\"{a:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#9db7d8\" stroke=\"#2f5f9e\"/>\n", y(*c as f64), (b - a).max(1.), TOP + HIGH - y(*c as f64));
    }
    for (ink, _, high) in &curves {
        let points: Vec<String> = places.iter().zip(high).map(|(v, k)| format!("{:.1},{:.1}", x(*v), y(*k))).collect();
        out += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{ink}\"/>\n", points.join(" "));
    }
    for (i, (name, v)) in marks.iter().enumerate() {
        let (ink, dash) = if *name == "target" { ("#444", " stroke-dasharray=\"5\"") } else { ("#c0392b", "") };
        out += &format!("<line class=\"limit\" x1=\"{0:.1}\" x2=\"{0:.1}\" y1=\"{TOP}\" y2=\"{1}\" stroke=\"{ink}\" stroke-width=\"2\"{dash}/>\n", x(*v), TOP + HIGH);
        out += &format!("<text x=\"{}\" y=\"{}\" fill=\"{ink}\">{name} {}</text>\n", LEFT + WIDE + 8., TOP + 14. + 16. * i as f64, esc(&short(*v)));
    }
    for (i, (ink, name, _)) in curves.iter().enumerate() {
        out += &format!("<text x=\"{}\" y=\"{}\" fill=\"{ink}\">{}</text>\n", LEFT + WIDE + 8., TOP + 80. + 16. * i as f64, esc(name));
    }
    out += &format!("<text x=\"{LEFT}\" y=\"{0}\">{1}</text>\n<text x=\"{2}\" y=\"{0}\" text-anchor=\"end\">{3}</text>\n<text x=\"{4}\" y=\"{0}\" text-anchor=\"middle\">{5}</text>\n", TOP + HIGH + 16., esc(&short(lo)), LEFT + WIDE, esc(&short(hi)), LEFT + WIDE / 2., esc(&s.unit));
    out + "</svg>\n"
}

/// The sorted values against the places that a normal curve gives them (Filliben's medians). Normal values lie on the line.
fn probability(s: &Study) -> String {
    if let Some(c) = &s.curve {
        return probability_of(s, c);
    }
    let mut v = s.used.clone();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    // Of a long column every so many values are drawn, and always both ends.
    let step = n.div_ceil(1000).max(1);
    let dots: Vec<(f64, f64)> = (0..n).filter(|i| i % step == 0 || i + 1 == n).map(|i| (v[i], place(i, n))).collect();
    let (z0, z1) = room(dots.iter().map(|d| d.1));
    let ends = [s.cap.mean + z0 * s.cap.overall, s.cap.mean + z1 * s.cap.overall];
    let (lo, hi) = room(dots.iter().map(|d| d.0).chain(ends));
    let x = |a: f64| LEFT + (a - lo) / (hi - lo) * WIDE;
    let y = |a: f64| TOP + HIGH - (a - z0) / (z1 - z0) * HIGH;
    let mut out = start("Normal probability plot");
    out += &format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#777\"/>\n", x(ends[0]), y(z0), x(ends[1]), y(z1));
    for (a, b) in &dots {
        out += &format!("<circle class=\"value\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"2.2\" fill=\"#2f5f9e\"/>\n", x(*a), y(*b));
    }
    for (share, z) in [("1 %", -2.326), ("10 %", -1.282), ("50 %", 0.), ("90 %", 1.282), ("99 %", 2.326)] {
        if z > z0 && z < z1 {
            out += &format!("<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{share}</text>\n", LEFT - 6., y(z) + 4.);
        }
    }
    out += &format!("<text x=\"{LEFT}\" y=\"{0}\">{1}</text>\n<text x=\"{2}\" y=\"{0}\" text-anchor=\"end\">{3}</text>\n<text x=\"{4}\" y=\"{0}\" text-anchor=\"middle\">{5}</text>\n", TOP + HIGH + 16., esc(&short(lo)), LEFT + WIDE, esc(&short(hi)), LEFT + WIDE / 2., esc(&s.unit));
    if step > 1 {
        out += &format!("<text x=\"{LEFT}\" y=\"{}\">Every {step}th of {n} values is drawn.</text>\n", TOP + HIGH + 32.);
    }
    out + "</svg>\n"
}

/// The same for a fitted curve. The scale across is bent by the curve, so that its values lie on a straight line.
fn probability_of(s: &Study, c: &Curve) -> String {
    let dots = s.plot();
    let (z0, z1) = room(dots.iter().flat_map(|d| [d.0, d.1]));
    let x = |a: f64| LEFT + (a - z0) / (z1 - z0) * WIDE;
    let y = |a: f64| TOP + HIGH - (a - z0) / (z1 - z0) * HIGH;
    let mut out = start(&format!("Probability plot, {} curve", c.held.family.name()));
    out += &format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#777\"/>\n", x(z0), y(z0), x(z1), y(z1));
    for (a, b) in &dots {
        out += &format!("<circle class=\"value\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"2.2\" fill=\"#2f5f9e\"/>\n", x(*a), y(*b));
    }
    for (share, z) in [("1 %", -2.326), ("10 %", -1.282), ("50 %", 0.), ("90 %", 1.282), ("99 %", 2.326)] {
        if z > z0 && z < z1 {
            out += &format!("<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{share}</text>\n", LEFT - 6., y(z) + 4.);
            out += &format!("<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n", x(z), TOP + HIGH + 16., esc(&short(c.held.family.at_sigma(c.held.params, z))));
        }
    }
    out += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n", LEFT + WIDE / 2., TOP + HIGH + 32., esc(&s.unit));
    out + "</svg>\n"
}

fn charts(s: &Study) -> String {
    let c = &s.control;
    let panes: Vec<Pane> = c.panels.iter().enumerate().map(|(k, p)| Pane {
        name: p.name.to_string(),
        series: vec![p.y.clone()],
        lines: vec![("centre".into(), p.center.clone()), ("upper".into(), p.ucl.clone()), ("lower".into(), p.lcl.clone())],
        marks: c.hits.iter().filter(|h| h.panel == k).map(|h| (0, h.point)).collect(),
    }).collect();
    let end = |p: Option<&crate::control::Point>| p.map(|p| p.label.clone()).unwrap_or_default();
    let (first, last) = (end(c.points.first()), end(c.points.last()));
    draw(&format!("Control charts of {}{}", s.name, if s.curve.is_some() { ", as normal scores of the fitted curve" } else { "" }), "in the order of the file", (first.as_str(), last.as_str()), &panes)
}

fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let line = |cells: Vec<String>, tag: &str| format!("<tr>{}</tr>\n", cells.iter().map(|c| format!("<{tag}>{}</{tag}>", esc(c))).collect::<String>());
    format!("<table>\n{}{}</table>\n", line(head.iter().map(|h| h.to_string()).collect(), "th"), rows.iter().map(|r| line(r.clone(), "td")).collect::<String>())
}

fn list(items: &[String]) -> String {
    format!("<ul>\n{}</ul>\n", items.iter().map(|i| format!("<li>{}</li>\n", esc(i))).collect::<String>())
}

/// The page on paper: two columns, with the control charts on the left, the probability plot and the histogram on the right, and the
/// tables of numbers in one row under them.
const PRINT: &str = "@page{margin:10mm}
@media print{
body{margin:0;padding:0;max-width:none;font-size:7pt;line-height:1.2;display:grid;grid-template-columns:1fr 1fr;column-gap:6mm}
.all,.numbers{grid-column:1/3}
.left{grid-row:span 2}
.numbers{display:flex;justify-content:space-between;gap:5mm}
.numbers td,.numbers th{white-space:nowrap}
h1{font-size:13pt;margin:0}h2{font-size:9pt;margin:1.5mm 0 .5mm}h3{font-size:8pt;margin:1mm 0}
.answer{font-size:10pt;padding:1.5mm 3mm;margin:1.5mm 0}
p,ul,table{margin:.8mm 0}ul{padding-left:4mm}
th,td{padding:.15mm 3mm .15mm 0}
svg text{font-size:16px}
svg,table{break-inside:avoid}
}";

/// The whole page.
pub fn page(s: &Study, head: &Head) -> String {
    let unit = |v: f64| if s.unit.is_empty() { short(v) } else { format!("{} {}", short(v), s.unit) };
    let blank = |v: &str| if v.trim().is_empty() { "______________________".to_string() } else { v.to_string() };
    let ink = match s.word { "PASS" => "#1e7a46", "FAIL" => "#b3261e", _ => "#8a5a00" };
    let mut out = format!("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Capability study: {0}</title>\n<style>\nbody{{font:15px/1.5 system-ui,sans-serif;color:#1b1b1b;max-width:880px;margin:32px auto;padding:0 20px}}\nh1{{font-size:24px;margin:0 0 4px}}\nh2{{font-size:17px;margin:28px 0 6px}}\ntable{{border-collapse:collapse;margin:8px 0}}\nth,td{{border-bottom:1px solid #ddd;padding:4px 18px 4px 0;text-align:left;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}}\n.answer{{border-left:6px solid {ink};padding:10px 16px;margin:16px 0;font-size:18px;font-weight:600}}\nsvg{{width:100%;height:auto;overflow:visible}}\n{PRINT}\n</style>\n</head>\n<body>\n<div class=\"all\">\n<h1>Capability study: {0}</h1>\n<div class=\"answer\">{1}</div>\n", esc(&s.name), esc(&s.said));
    let row = |a: &str, x: String, b: &str, y: String| vec![a.to_string(), x, b.to_string(), y];
    out += &table(&["", "", "", ""], &[
        row("Part", blank(&head.part), "Lower limit", s.cap.least.map_or("none".into(), unit)),
        row("Characteristic", if s.unit.is_empty() { s.name.clone() } else { format!("{} ({})", s.name, s.unit) }, "Upper limit", s.cap.most.map_or("none".into(), unit)),
        row("Gauge", blank(&head.gauge), "Target", s.target.map_or("none".into(), unit)),
        row("Made by", blank(&head.who), "Required index", short(s.required)),
        row("Date", head.date.clone(), "Limits from", head.limits.clone()),
    ]);
    out += &format!("</div>\n<div class=\"left\">\n<h2>1. Is the process stable?</h2>\n<p><b>{}</b></p>\n", esc(&s.stable_words()));
    out += &charts(s);
    let breaks: Vec<String> = s.control.hits.iter().take(20).map(|h| s.control.where_is(h)).collect();
    if !breaks.is_empty() {
        out += &list(&breaks);
        if s.control.hits.len() > breaks.len() {
            out += &format!("<p>and {} more.</p>\n", s.control.hits.len() - breaks.len());
        }
    }
    if let Some(w) = s.stays() {
        // A table of the points, so that a customer sees what was let through, how far out it is, and who did it.
        let rows: Vec<Vec<String>> = s.far().iter().map(|f| vec![f.point.clone(), f.chart.to_string(), unit(f.value), f.distance()]).collect();
        out += &format!("<h3>Points beyond 3 sigma that stay</h3>\n{}<p>Reason: {}.<br>Name: {}<br>Date: {}</p>\n", table(&["Point", "Chart", "Value", "Distance"], &rows), esc(&w.reason), esc(&w.who), esc(&w.date));
    } else if s.unused() {
        out += "<p>No point is beyond 3 sigma, so the reason for points that stay was not used.</p>\n";
    }
    out += &table(&["Control chart", ""], &s.control.limits().into_iter().map(|(a, b)| vec![a, b]).collect::<Vec<_>>());
    out += &format!("</div>\n<div>\n<h2>2. Are the values normal?</h2>\n<p>{}</p>\n", esc(&s.normal_words()));
    out += &probability(s);
    if s.curve.is_some() || s.no_curve.is_some() {
        out += &format!("<h3>The fitted curve</h3>\n{}", list(&s.curve_words()));
    }
    out += "</div>\n<div>\n<h2>3. Is it good enough for the limits?</h2>\n";
    out += &histogram(s);
    out += "</div>\n<div class=\"numbers\">\n<div>\n";
    out += &table(&["", ""], &[vec!["Values".into(), s.used.len().to_string()], vec!["Mean".into(), unit(s.cap.mean)], vec!["SD within".into(), unit(s.cap.within)], vec!["SD overall".into(), unit(s.cap.overall)]]);
    out += "</div>\n<div>\n";
    let low = format!("{:.0} % limits", LEVEL * 100.);
    if let Some(c) = &s.curve {
        out += &format!("<p>Pp and Ppk by the <b>{}</b> on a {} curve.</p>\n", esc(c.how.words()), esc(c.held.family.name()));
        let other = c.held.by(c.how.other());
        let both = [("Pp", other.pp), ("PPL", other.ppl), ("PPU", other.ppu), ("Ppk", other.ppk)];
        let head = format!("{}, not judged", c.how.other().words());
        out += &table(&["Index", c.how.words(), head.as_str()], &s.indices.iter().map(|i| vec![i.name.to_string(), format!("{:.3}", i.value), both.iter().find(|b| b.0 == i.name).and_then(|b| b.1).map_or(String::new(), |v| format!("{v:.3}"))]).collect::<Vec<_>>());
    } else {
        out += &table(&["Index", "Value", low.as_str(), "Method of the limits"], &s.indices.iter().map(|i| vec![i.name.to_string(), format!("{:.3}", i.value), i.limits.map_or(String::new(), |(a, b)| format!("{a:.3} to {b:.3}")), i.by().unwrap_or_default().to_string()]).collect::<Vec<_>>());
    }
    let cell = |v: Option<f64>| v.map_or("no limit".to_string(), ppm);
    let row = |name: &str, b: &Beyond| vec![name.to_string(), cell(b.below), cell(b.above), ppm(b.total())];
    let mut rows = vec![row("Seen", &s.seen)];
    rows.extend(s.overall.as_ref().map(|b| row(if s.curve.is_some() { "Expected, fitted curve" } else { "Expected, SD overall" }, b)));
    rows.extend(s.within.as_ref().map(|b| row("Expected, SD within", b)));
    out += "</div>\n<div>\n";
    out += &table(&["Parts per million", "Below", "Above", "Together"], &rows);
    out += &format!("<p>What is expected holds for a process that is stable and {}, and for no other.</p>\n", if s.curve.is_some() { "follows the fitted curve" } else { "normal" });
    out += "</div>\n</div>\n<div class=\"all\">\n";
    if let Some(w) = &s.rows_left_out {
        out += &format!("<h2>Rows left out</h2>\n<p>{}</p>\n", esc(w));
    }
    // The rows that were left out have their own part, and are said once.
    let mut how: Vec<String> = s.cap.notes.iter().filter(|n| Some(*n) != s.rows_left_out.as_ref()).cloned().collect();
    how.push(s.control.checked());
    how.push(format!("Stable means no point beyond 3 sigma on the chart of the values, and with subgroups on the chart of the ranges, with {} points or more. A point beyond 3 sigma on the chart of the values, and with subgroups on the chart of the ranges, gives no PASS until a named person says why it stays. That is not accepted when a point is too far out, when there are too many, or when the mean or the spread changes during the study, each at 1 in 20.", crate::capstudy::ENOUGH_POINTS));
    if s.curve.is_none() {
        how.push(format!("The {low} of Cp and Pp come from the chi-square curve, those of Cpk and Ppk from Bissell's formula. The spread within has {} degrees of freedom, the overall one {}.", short(s.cap.free), s.used.len().saturating_sub(1)));
    }
    how.push("PASS needs a stable process, or a named person who says why the points beyond 3 sigma stay. It needs 30 values or more (50 for a fitted curve), and the smaller of Cpk and Ppk, or the Ppk of the curve by the method that is named, at or above the required index. FAIL: a value is beyond a limit, or that index is too low. Anything else is Not checked.".into());
    out += &format!("<h2>How it was worked out</h2>\n{}", list(&how));
    out += &format!("<h2>Source</h2>\n<p>{}<br>SHA-256 {}<br>{}</p>\n", esc(&head.file), esc(if head.sha256.is_empty() { "not known: this table is no file" } else { head.sha256.as_str() }), esc(&head.made_by));
    out += "<p>Whether the gauge was good enough and the parts were taken fairly is for the engineer. Signature: ______________________</p>\n</div>\n</body>\n</html>\n";
    out
}
