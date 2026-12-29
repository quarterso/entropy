//! The picture of a control chart (`--svg NEW.svg` of `entropy chart` and `entropy stability`): panels one under the other, each with
//! its values, its centre line, its limits and a red mark on every signal. The numbers come from the chart; nothing is worked out here.

use crate::sheet::short;

pub struct Pane {
    pub name: String,
    /// The values, one series or two (a CUSUM has an upper and a lower sum).
    pub series: Vec<Vec<f64>>,
    /// A name and its height at each point: the centre and the limits.
    pub lines: Vec<(String, Vec<f64>)>,
    /// The points (from 0) of a series (from 0) that are signals.
    pub marks: Vec<(usize, usize)>,
}

fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `ticks` names the first and the last point.
pub fn draw(title: &str, axis: &str, ticks: (&str, &str), panes: &[Pane]) -> String {
    let (w, left, plot_w, plot_h, gap) = (860., 80., 610., 220., 50.);
    let h = 40. + panes.len() as f64 * (plot_h + gap) + 20.;
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"11\">\n<title>{0}</title>\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>\n<text x=\"{left}\" y=\"20\" font-size=\"14\">{0}</text>\n", esc(title));
    for (k, p) in panes.iter().enumerate() {
        let top = 50. + k as f64 * (plot_h + gap);
        let all = || p.series.iter().flatten().chain(p.lines.iter().flat_map(|l| l.1.iter())).copied().filter(|v| v.is_finite());
        let (mut lo, mut hi) = (all().fold(f64::INFINITY, f64::min), all().fold(f64::NEG_INFINITY, f64::max));
        if !(hi > lo) {
            let half = lo.abs().max(1.) / 2.;
            (lo, hi) = (lo - half, hi + half);
        }
        let n = p.series.iter().map(Vec::len).max().unwrap_or(0);
        let x = |i: usize| left + 8. + (plot_w - 16.) * if n > 1 { i as f64 / (n - 1) as f64 } else { 0.5 };
        // Halves first: the span of two huge numbers does not overflow.
        let y = |v: f64| top + 8. + (plot_h - 16.) * (1. - (v / 2. - lo / 2.) / (hi / 2. - lo / 2.));
        let path = |v: &[f64]| v.iter().enumerate().filter(|(_, v)| v.is_finite()).map(|(i, v)| format!("{:.1},{:.1}", x(i), y(*v))).collect::<Vec<_>>().join(" ");
        s += &format!("<text x=\"{left}\" y=\"{:.1}\">{}</text>\n<rect x=\"{left}\" y=\"{top:.1}\" width=\"{plot_w}\" height=\"{plot_h}\" fill=\"none\" stroke=\"#444\"/>\n", top - 5., esc(&p.name));
        s += &format!("<text x=\"{0}\" y=\"{1:.1}\" text-anchor=\"end\">{2}</text>\n<text x=\"{0}\" y=\"{3:.1}\" text-anchor=\"end\">{4}</text>\n", left - 6., top + 12., esc(&short(hi)), top + plot_h - 4., esc(&short(lo)));
        // Names of the lines on the right, moved apart where two lines lie close together.
        let mut names: Vec<(f64, String)> = vec![];
        for (name, at) in &p.lines {
            let dash = if name.starts_with("centre") || name.starts_with("target") { "" } else { " stroke-dasharray=\"5\"" };
            s += &format!("<polyline class=\"line\" points=\"{}\" fill=\"none\" stroke=\"#777\"{dash}/>\n", path(at));
            if let Some(v) = at.last() {
                names.push((y(*v) + 4., format!("{name} {}", short(*v))));
            }
        }
        names.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut last = f64::NEG_INFINITY;
        for (at, name) in names {
            last = at.max(last + 12.);
            s += &format!("<text x=\"{}\" y=\"{last:.1}\">{}</text>\n", left + plot_w + 6., esc(&name));
        }
        for (j, v) in p.series.iter().enumerate() {
            let ink = if j == 0 { "#2f5f9e" } else { "#2e7d5b" };
            s += &format!("<polyline class=\"values\" points=\"{}\" fill=\"none\" stroke=\"{ink}\"/>\n", path(v));
            if n <= 200 {
                for (i, v) in v.iter().enumerate().filter(|(_, v)| v.is_finite()) {
                    s += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"2\" fill=\"{ink}\"/>\n", x(i), y(*v));
                }
            }
        }
        for (j, i) in &p.marks {
            if let Some(v) = p.series.get(*j).and_then(|v| v.get(*i)).filter(|v| v.is_finite()) {
                s += &format!("<circle class=\"signal\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"4.5\" fill=\"none\" stroke=\"#c0392b\" stroke-width=\"2\"/>\n", x(*i), y(*v));
            }
        }
        s += &format!("<text x=\"{left}\" y=\"{0:.1}\">{1}</text>\n<text x=\"{2}\" y=\"{0:.1}\" text-anchor=\"middle\">{3}</text>\n<text x=\"{4}\" y=\"{0:.1}\" text-anchor=\"end\">{5}</text>\n", top + plot_h + 14., esc(ticks.0), left + plot_w / 2., esc(axis), left + plot_w, esc(ticks.1));
    }
    s + "</svg>\n"
}
