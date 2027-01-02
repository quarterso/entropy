//! Pictures for a document and figures for a paper (jobs 47 and 48): axes with ticks and names, error bars, a size in millimetres, and
//! SVG or PDF as lines and letters, or PNG with its dots per inch. Every figure is a list of plain shapes, which each format writes.
//! `figure` draws points and lines, also against a second y axis on the right; `histchart` and `boxchart` draw the bins and the boxes
//! that `entropy hist` and `entropy box` work out, so the chart and the numbers agree.

use std::path::Path;

use crate::cli::{fail, flags, stopped_by_units};
use crate::quality_cli::{label, nums, open_as, plural};
use crate::sheet::short;

/// Points of a printer for each millimetre.
const MM: f64 = 72. / 25.4;
const MOST: usize = 50_000;
/// Colours that are told apart in print and by people who do not see red and green alike (Okabe and Ito).
const INKS: [(u8, u8, u8); 5] = [(0, 0, 0), (0, 114, 178), (213, 94, 0), (0, 158, 115), (204, 121, 167)];

/// Places are in points from the left and from the top.
pub(super) enum Shape {
    Line { points: Vec<(f64, f64)>, wide: f64, ink: (u8, u8, u8), dash: bool },
    Dot { x: f64, y: f64, r: f64, ink: (u8, u8, u8), full: bool },
    Box { x: f64, y: f64, w: f64, h: f64, ink: (u8, u8, u8) },
    /// `at` is 0 for a text that begins at x, 0.5 for one about it and 1 for one that ends there. `up`: turned to read from below.
    Text { x: f64, y: f64, at: f64, size: f64, up: bool, words: String },
}

pub(super) struct Page {
    pub w: f64,
    pub h: f64,
    pub shapes: Vec<Shape>,
}

fn svg(p: &Page) -> String {
    let hex = |c: &(u8, u8, u8)| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.3}mm\" height=\"{:.3}mm\" viewBox=\"0 0 {:.3} {:.3}\" font-family=\"Helvetica, Arial, sans-serif\">\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n", p.w / MM, p.h / MM, p.w, p.h);
    for shape in &p.shapes {
        s += &match shape {
            Shape::Line { points, wide, ink, dash } => format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{wide}\"{}/>\n", points.iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect::<Vec<_>>().join(" "), hex(ink), if *dash { " stroke-dasharray=\"3 2\"" } else { "" }),
            Shape::Dot { x, y, r, ink, full } => format!("<circle cx=\"{x:.3}\" cy=\"{y:.3}\" r=\"{r}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.6\"/>\n", if *full { hex(ink) } else { "#ffffff".into() }, hex(ink)),
            Shape::Box { x, y, w, h, ink } => format!("<rect x=\"{x:.3}\" y=\"{y:.3}\" width=\"{w:.3}\" height=\"{h:.3}\" fill=\"#d9d9d9\" stroke=\"{}\" stroke-width=\"0.6\"/>\n", hex(ink)),
            Shape::Text { x, y, at, size, up, words } => format!("<text x=\"{x:.3}\" y=\"{y:.3}\" font-size=\"{size}\" text-anchor=\"{}\"{}>{}</text>\n", if *at == 0. { "start" } else if *at == 1. { "end" } else { "middle" }, if *up { format!(" transform=\"rotate(-90 {x:.3} {y:.3})\"") } else { String::new() }, super::esc(words)),
        };
    }
    s + "</svg>\n"
}

/// The page as SVG, for a page of HTML.
pub(super) fn drawn(p: &Page) -> String {
    svg(p)
}

/// The widths of the letters of Helvetica from the space to ~, in thousandths of the size (Adobe's font metrics).
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667,
    778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn wide(words: &str, size: f64) -> f64 {
    words.chars().map(|c| f64::from((c as usize).checked_sub(32).and_then(|i| WIDTHS.get(i)).copied().unwrap_or(556))).sum::<f64>() / 1000. * size
}

/// The page as a PDF of one leaf, with the letters of Helvetica, which every reader of PDF brings.
fn pdf(p: &Page) -> Result<Vec<u8>, String> {
    let mut c: Vec<u8> = vec![];
    let colour = |c: &(u8, u8, u8)| format!("{:.3} {:.3} {:.3}", f64::from(c.0) / 255., f64::from(c.1) / 255., f64::from(c.2) / 255.);
    // From the bottom here, from the top there.
    let up_to = |y: f64| p.h - y;
    for shape in &p.shapes {
        match shape {
            Shape::Line { points, wide, ink, dash } => {
                c.extend(format!("{} RG {wide} w {} d\n", colour(ink), if *dash { "[3 2] 0" } else { "[] 0" }).bytes());
                for (i, (x, y)) in points.iter().enumerate() {
                    c.extend(format!("{x:.3} {:.3} {}\n", up_to(*y), if i == 0 { "m" } else { "l" }).bytes());
                }
                c.extend(b"S\n");
            }
            Shape::Dot { x, y, r, ink, full } => {
                // Four curves make a circle, with this part of the radius as their reach.
                let (k, y) = (r * 0.5523, up_to(*y));
                c.extend(format!("{0} RG {1} rg 0.6 w [] 0 d {2:.3} {3:.3} m {2:.3} {4:.3} {5:.3} {6:.3} {7:.3} {6:.3} c {8:.3} {6:.3} {9:.3} {4:.3} {9:.3} {3:.3} c {9:.3} {10:.3} {8:.3} {11:.3} {7:.3} {11:.3} c {5:.3} {11:.3} {2:.3} {10:.3} {2:.3} {3:.3} c b\n", colour(ink), if *full { colour(ink) } else { "1 1 1".into() }, x + r, y, y + k, x + k, y + r, x, x - k, x - r, y - k, y - r).bytes());
            }
            Shape::Box { x, y, w, h, ink } => c.extend(format!("{} RG 0.851 0.851 0.851 rg 0.6 w [] 0 d {x:.3} {:.3} {w:.3} {h:.3} re B\n", colour(ink), up_to(y + h)).bytes()),
            Shape::Text { x, y, at, size, up, words } => {
                let back = wide(words, *size) * at;
                let place = if *up { format!("0 1 -1 0 {x:.3} {:.3}", up_to(*y) - back) } else { format!("1 0 0 1 {:.3} {:.3}", x - back, up_to(*y)) };
                c.extend(format!("BT 0 0 0 rg /F1 {size} Tf {place} Tm (").bytes());
                for ch in words.chars().filter(|c| !c.is_control()) {
                    let b = match ch {
                        ' '..='~' | '\u{a0}'..='\u{ff}' => ch as u32 as u8,
                        '\u{2212}' | '\u{2013}' => 0x96,
                        '\u{3bc}' => 0xb5,
                        _ => return Err(format!("the sign {ch} in \"{words}\" is not in the letters of a plain PDF. Write the figure as SVG, or give other words with --xlabel and --ylabel")),
                    };
                    if matches!(b, b'(' | b')' | b'\\') {
                        c.push(b'\\');
                    }
                    c.push(b);
                }
                c.extend(b") Tj ET\n");
            }
        }
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let parts: [Vec<u8>; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>", p.w, p.h).into_bytes(),
        [format!("<< /Length {} >>\nstream\n", c.len()).into_bytes(), c, b"\nendstream".to_vec()].concat(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    let mut at = vec![];
    for (i, part) in parts.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(part);
        out.extend(b"\nendobj\n");
    }
    let table = out.len();
    out.extend(b"xref\n0 6\n0000000000 65535 f \n");
    for a in at {
        out.extend(format!("{a:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").bytes());
    Ok(out)
}

fn crc(b: &[u8]) -> u32 {
    !b.iter().fold(u32::MAX, |c, x| (0..8).fold(c ^ u32::from(*x), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}

/// An SVG as a PNG. `across` is its width in dots, or what its own size gives at `dpi`.
fn png(svg: &str, width_mm: Option<f64>, dpi: f64) -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let mut o = usvg::Options::default();
    // The letters come with the program, so the picture is the same on every computer.
    let fonts = o.fontdb_mut();
    fonts.load_font_data(include_bytes!("../../../../crates/kit/assets/fonts/Geist-Regular.ttf").to_vec());
    fonts.set_sans_serif_family("Geist");
    fonts.set_serif_family("Geist");
    o.font_family = "Geist".into();
    // A drawing can name a file on this computer as its picture. It is not read: it would go into the PNG unseen.
    o.image_href_resolver.resolve_string = Box::new(|_: &str, _: &usvg::Options| None);
    if svg.contains("<image") {
        return Err("it has a picture inside, which is not drawn here. Only lines, shapes and letters are".into());
    }
    let tree = usvg::Tree::from_str(svg, &o).map_err(|e| format!("it is no SVG that can be drawn: {e}"))?;
    // usvg counts 96 to the inch.
    let (w, h) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let scale = width_mm.map_or(1., |mm| mm / 25.4 * 96. / w) * dpi / 96.;
    let (pw, ph) = ((w * scale).round() as u32, (h * scale).round() as u32);
    if pw == 0 || ph == 0 || u64::from(pw) * u64::from(ph) > 200_000_000 {
        return Err(format!("the picture would have {pw} x {ph} dots. Choose another width or fewer dots per inch"));
    }
    let mut map = tiny_skia::Pixmap::new(pw, ph).ok_or("the picture is too large")?;
    map.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale as f32, scale as f32), &mut map.as_mut());
    let b = map.encode_png().map_err(|e| e.to_string())?;
    // How many dots a metre has, right behind the first part of 13 bytes, so that a document takes the picture in its real size.
    let metre = ((dpi / 0.0254).round() as u32).to_be_bytes();
    let part = [&b"pHYs"[..], &metre, &metre, &[1]].concat();
    let (head, rest) = b.split_at(33);
    Ok([head, &9u32.to_be_bytes(), &part, &crc(&part).to_be_bytes(), rest].concat())
}

fn ending(to: &str) -> String {
    Path::new(to).extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn write(to: &str, bytes: &[u8]) {
    crate::lists_out::write_new(Path::new(to), bytes).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
}

/// A size or a number of dots that a person gave, inside of what makes sense.
fn between(set: &std::collections::HashMap<&str, &str>, k: &str, low: f64, high: f64) -> Option<f64> {
    crate::quality_cli::num(set, k).map(|x| if (low..=high).contains(&x) { x } else { fail(&format!("{k} is from {low} to {high}")) })
}

/// Any chart that Entropy wrote as SVG, as a PNG for a document (job 47).
pub(super) fn picture(args: &[String]) -> i32 {
    const U: &str = "usage: entropy picture CHART.svg --to NEW.png [--width MM] [--dpi 300]";
    let (set, plain) = flags(args, &["--to", "--width", "--dpi"]);
    let ([file], Some(to)) = (plain.as_slice(), set.get("--to")) else { fail(U) };
    if ending(to) != "png" {
        fail("the new picture ends in .png");
    }
    crate::tidy_cli::free(Some(*to), file);
    let (width, dpi) = (between(&set, "--width", 5., 2000.), between(&set, "--dpi", 36., 2400.).unwrap_or(300.));
    let text = quarter_report::read_text(file.as_str(), 64 << 20).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let b = png(&text, width, dpi).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    write(to, &b);
    let side = |at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    println!("Wrote {to}: {} x {} dots, {:.1} x {:.1} mm at {dpi} dots per inch.", side(16), side(20), f64::from(side(16)) / dpi * 25.4, f64::from(side(20)) / dpi * 25.4);
    0
}

/// Round numbers inside a range, about `want` of them: steps of 1, 2 or 5 times a power of ten.
fn ticks(a: f64, b: f64, want: f64) -> Vec<f64> {
    let raw = (b - a) / want;
    let ten = 10f64.powf(raw.log10().floor());
    let step = ten * [1., 2., 5., 10.].into_iter().find(|m| m * ten >= raw * 0.999_999).unwrap_or(10.);
    let (from, to) = ((a / step - 1e-9).ceil() as i64, (b / step + 1e-9).floor() as i64);
    (from..=to).map(|i| i as f64 * step).collect()
}

/// A range with a little room at both ends.
fn roomy(v: impl Iterator<Item = f64>) -> (f64, f64) {
    let (a, b) = v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    let room = if b > a { (b - a) * 0.04 } else { a.abs().max(1.) * 0.05 };
    (a - room, b + room)
}

/// The names of the ticks say as many digits as their step needs.
fn named(t: &[f64]) -> Vec<String> {
    let step = if t.len() > 1 { t[1] - t[0] } else { 1. };
    let far = t.iter().fold(0f64, |m, v| m.max(v.abs()));
    if far >= 1e6 || step < 1e-5 {
        t.iter().map(|v| short(*v)).collect()
    } else {
        let d = (-step.log10().floor()).clamp(0., 8.) as usize;
        t.iter().map(|v| format!("{:.d$}", if *v == 0. { 0. } else { *v })).collect()
    }
}

const TICK: f64 = 7.;
const BLACK: (u8, u8, u8) = INKS[0];
const LIMIT: (u8, u8, u8) = INKS[2];

fn words(x: f64, y: f64, at: f64, size: f64, up: bool, words: &str) -> Shape {
    Shape::Text { x, y, at, size, up, words: words.to_string() }
}

fn stroke(points: Vec<(f64, f64)>) -> Shape {
    Shape::Line { points, wide: 0.6, ink: BLACK, dash: false }
}

/// The options that every chart has.
const SHARED: [&str; 7] = ["--to", "--png", "--title", "--xlabel", "--ylabel", "--width", "--height"];

/// Where a chart is written, and how large it is.
struct Out<'a> {
    to: &'a str,
    png: Option<&'a str>,
    kind: String,
    w: f64,
    h: f64,
    dpi: f64,
}

/// The files and the size that a person asked for. A file that is there is never written over, and that is seen before
/// anything is written, so there is no half of a pair.
fn out<'a>(set: &std::collections::HashMap<&'a str, &'a str>, file: &str, usage: &str) -> Out<'a> {
    let Some(to) = set.get("--to").copied() else { fail(usage) };
    let kind = ending(to);
    if !matches!(kind.as_str(), "svg" | "pdf" | "png") {
        fail("the figure ends in .svg, .pdf or .png");
    }
    crate::tidy_cli::free(Some(to), file);
    let png = set.get("--png").copied();
    if let Some(p) = png {
        if ending(p) != "png" || p == to {
            fail("--png is a second file of its own that ends in .png");
        }
        crate::tidy_cli::free(Some(p), file);
    }
    let (w, h, dpi) = (between(set, "--width", 30., 400.).unwrap_or(85.) * MM, between(set, "--height", 25., 400.).unwrap_or(60.) * MM, between(set, "--dpi", 36., 2400.).unwrap_or(300.));
    Out { to, png, kind, w, h, dpi }
}

/// Writes the page, and says what was written. `what` says what is in it, such as "5 points".
fn save(o: &Out, page: &Page, what: &str) {
    let dots = |d: f64| format!(", {d} dots per inch");
    let as_png = || png(&svg(page), None, o.dpi).unwrap_or_else(|e| fail(&e));
    let bytes = match o.kind.as_str() {
        "svg" => svg(page).into_bytes(),
        "pdf" => pdf(page).unwrap_or_else(|e| fail(&e)),
        _ => as_png(),
    };
    let second = o.png.map(|p| (p, as_png()));
    write(o.to, &bytes);
    println!("Wrote {}: {:.1} x {:.1} mm, {what}{}.", o.to, o.w / MM, o.h / MM, if o.kind == "png" { dots(o.dpi) } else { ", lines and letters that stay sharp at every size".into() });
    if let Some((p, b)) = second {
        write(p, &b);
        println!("Wrote {p}: {:.1} x {:.1} mm{}.", o.w / MM, o.h / MM, dots(o.dpi));
    }
}

/// The title over the chart, and the room that it takes.
fn title(shapes: &mut Vec<Shape>, set: &std::collections::HashMap<&str, &str>, middle: f64) -> f64 {
    match set.get("--title").filter(|t| !t.trim().is_empty()) {
        Some(t) => {
            shapes.push(words(middle, 11., 0.5, 9., false, t));
            13.
        }
        None => 0.,
    }
}

/// The plot area of a chart with a y axis at the left: the axes, the ticks of y and both names. Gives left, top, right,
/// bottom and the shapes. `below` is the room under the plot.
struct Area {
    l: f64,
    t: f64,
    r: f64,
    b: f64,
    y0: f64,
    y1: f64,
    shapes: Vec<Shape>,
}

impl Area {
    #[allow(clippy::too_many_arguments)]
    fn new(o: &Out, set: &std::collections::HashMap<&str, &str>, y: (f64, f64), ty: &[f64], below: f64, xname: &str, yname: &str) -> Area {
        let ny = named(ty);
        let l = ny.iter().map(|n| wide(n, TICK)).fold(0., f64::max) + 20.;
        let (r, b) = (o.w - 8., o.h - below);
        let mut shapes = vec![];
        let t = 6. + title(&mut shapes, set, (l + r) / 2.);
        if r - l < 30. || b - t < 25. {
            fail("the figure is too small for its axes. Give a larger --width or --height");
        }
        let a = Area { l, t, r, b, y0: y.0, y1: y.1, shapes: vec![] };
        shapes.push(stroke(vec![(l, t), (l, b), (r, b)]));
        for (v, n) in ty.iter().zip(&ny) {
            shapes.push(stroke(vec![(l - 3., a.py(*v)), (l, a.py(*v))]));
            shapes.push(words(l - 5., a.py(*v) + 2.4, 1., TICK, false, n));
        }
        shapes.push(words((l + r) / 2., o.h - 5., 0.5, 8., false, set.get("--xlabel").copied().unwrap_or(xname)));
        shapes.push(words(9., (t + b) / 2., 0.5, 8., true, set.get("--ylabel").copied().unwrap_or(yname)));
        Area { shapes, ..a }
    }

    fn py(&self, v: f64) -> f64 {
        self.b - (v - self.y0) / (self.y1 - self.y0) * (self.b - self.t)
    }
}

/// The lower and the upper limit that were given.
fn limits(set: &std::collections::HashMap<&str, &str>) -> (Option<f64>, Option<f64>) {
    let (low, high) = (crate::quality_cli::num(set, "--lsl"), crate::quality_cli::num(set, "--usl"));
    if let (Some(l), Some(u)) = (low, high)
        && l >= u
    {
        fail("the lower limit is not below the upper limit");
    }
    (low, high)
}

/// Rows in different units cannot be held against a limit: with one the chart is not drawn, and this is true. Without one a note says it.
fn units_apart(s: &crate::sheet::Sheet, c: &crate::sheet::Column, limited: bool) -> bool {
    if limited {
        return stopped_by_units(s, &[&c.name]);
    }
    if let Some(why) = s.mixed_units(c) {
        println!("note: {why}");
    }
    false
}

/// A histogram as a chart: the bins of `entropy hist`, the counts from 0, and the limits as dashed lines.
pub(super) fn histchart(args: &[String]) -> i32 {
    const U: &str = "usage: entropy histchart FILE COLUMN --to NEW.svg|NEW.pdf|NEW.png [--png NEW.png] [--bins N] [--lsl X] [--usl Y] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]";
    let known = [&SHARED[..], &["--dpi", "--bins", "--lsl", "--usl"]].concat();
    let (set, plain) = flags(args, &known);
    let [file, column] = plain.as_slice() else { fail(U) };
    let o = out(&set, file, U);
    let bins = set.get("--bins").map(|b| b.parse::<usize>().unwrap_or_else(|_| fail("--bins needs a whole number")));
    let (low, high) = limits(&set);
    let Some((s, ix)) = open_as(file, &[column], false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let c = &s.columns[ix[0]];
    let values = nums(&s, ix[0]);
    if units_apart(&s, c, low.is_some() || high.is_some()) {
        return 5;
    }
    let h = crate::histogram::histogram(values, c.odd, bins, None, None).unwrap_or_else(|e| fail(&e));
    let k = h.counts.len();
    // All values the same: one bar of a width that can be seen.
    let flat = h.max == h.min;
    let half = if flat { h.min.abs().max(1.) * 0.02 } else { 0. };
    let ends = [h.edges[0] - half, h.edges[k] + half];
    let (x0, x1) = roomy(ends.into_iter().chain(low).chain(high));
    let top = *h.counts.iter().max().unwrap_or(&1) as f64 * 1.05;
    // At least up to 5, so that no tick is half a row.
    let ty = ticks(0., top.max(5.), 5.);
    let mut a = Area::new(&o, &set, (0., top.max(5.)), &ty, 26., &label(c), "count");
    let (l, t, r, b) = (a.l, a.t, a.r, a.b);
    let px = |v: f64| l + (v - x0) / (x1 - x0) * (r - l);
    let tx = ticks(x0, x1, 5.);
    for (v, n) in tx.iter().zip(named(&tx)) {
        a.shapes.push(stroke(vec![(px(*v), b), (px(*v), b + 3.)]));
        a.shapes.push(words(px(*v), b + 11., 0.5, TICK, false, &n));
    }
    for (i, n) in h.counts.iter().enumerate() {
        let (from, to) = if flat { (ends[0], ends[1]) } else { (h.edges[i], h.edges[i + 1]) };
        if *n > 0 {
            let y = a.py(*n as f64);
            a.shapes.push(Shape::Box { x: px(from), y, w: px(to) - px(from), h: b - y, ink: BLACK });
        }
    }
    for (v, what) in [(low, "lower limit"), (high, "upper limit")] {
        if let Some(v) = v {
            a.shapes.push(Shape::Line { points: vec![(px(v), t), (px(v), b)], wide: 0.8, ink: LIMIT, dash: true });
            println!("Dashed: the {what} {}.", short(v));
        }
    }
    let page = Page { w: o.w, h: o.h, shapes: a.shapes };
    save(&o, &page, &format!("{} in {}", plural(h.n, "value", "values"), plural(k, "bin", "bins")));
    println!("{}.", h.rule.trim_end_matches('.'));
    let each: Vec<String> = h.counts.iter().enumerate().map(|(i, n)| format!("{} to {}: {n}", short(h.edges[i]), short(h.edges[i + 1]))).collect();
    println!("Counts: {}.", each.join(", "));
    if h.not_numbers() > 0 {
        println!("Not checked: {} no number (a blank, or a word), and {} not in the chart.", plural(h.not_numbers(), "cell has", "cells have"), if h.not_numbers() == 1 { "is" } else { "are" });
        return 5;
    }
    0
}

/// Box plots as a chart: the boxes of `entropy box`, one for each group.
pub(super) fn boxchart(args: &[String]) -> i32 {
    const U: &str = "usage: entropy boxchart FILE COLUMN --to NEW.svg|NEW.pdf|NEW.png [--png NEW.png] [--by GROUPCOLUMN] [--lsl X] [--usl Y] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]";
    let known = [&SHARED[..], &["--dpi", "--by", "--lsl", "--usl"]].concat();
    let (set, plain) = flags(args, &known);
    let [file, column] = plain.as_slice() else { fail(U) };
    let o = out(&set, file, U);
    let (low, high) = limits(&set);
    let by = set.get("--by").copied();
    let wanted: Vec<&str> = std::iter::once(column.as_str()).chain(by).collect();
    let Some((s, ix)) = open_as(file, &wanted, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let p = crate::boxplot::boxplot(&s, ix[0], ix.get(1).copied()).unwrap_or_else(|e| fail(&e));
    if units_apart(&s, &s.columns[ix[0]], low.is_some() || high.is_some()) {
        return 5;
    }
    let n = p.boxes.len();
    let (least, most) = p.span();
    let (y0, y1) = roomy([least, most].into_iter().chain(low).chain(high));
    let slot = (o.w - 50.) / n as f64;
    // Names that do not fit side by side are turned to read from below.
    let longest = p.boxes.iter().map(|b| wide(&b.name, TICK)).fold(0., f64::max);
    let turned = longest > slot - 2.;
    let below = if turned { longest + 26. } else { 26. };
    let yname = label(&s.columns[ix[0]]);
    let mut a = Area::new(&o, &set, (y0, y1), &ticks(y0, y1, 5.), below, p.by.as_deref().unwrap_or(""), &yname);
    let (l, t, r, b) = (a.l, a.t, a.r, a.b);
    let slot = (r - l) / n as f64;
    let width = (slot * 0.6).min(40.);
    for (i, q) in p.boxes.iter().enumerate() {
        let x = l + slot * (i as f64 + 0.5);
        for (from, to) in [(q.low, q.q1), (q.q3, q.high)] {
            a.shapes.push(stroke(vec![(x, a.py(from)), (x, a.py(to))]));
        }
        for end in [q.low, q.high] {
            a.shapes.push(stroke(vec![(x - width / 4., a.py(end)), (x + width / 4., a.py(end))]));
        }
        a.shapes.push(Shape::Box { x: x - width / 2., y: a.py(q.q3), w: width, h: a.py(q.q1) - a.py(q.q3), ink: BLACK });
        a.shapes.push(Shape::Line { points: vec![(x - width / 2., a.py(q.median)), (x + width / 2., a.py(q.median))], wide: 1.4, ink: BLACK, dash: false });
        for v in &q.outliers {
            let y = a.py(*v);
            a.shapes.push(Shape::Dot { x, y, r: 1.8, ink: BLACK, full: false });
        }
        a.shapes.push(if turned { words(x + 2.4, b + 5., 1., TICK, true, &q.name) } else { words(x, b + 11., 0.5, TICK, false, &q.name) });
    }
    for (v, what) in [(low, "lower limit"), (high, "upper limit")] {
        if let Some(v) = v {
            let y = a.b - (v - y0) / (y1 - y0) * (b - t);
            a.shapes.push(Shape::Line { points: vec![(l, y), (r, y)], wide: 0.8, ink: LIMIT, dash: true });
            println!("Dashed: the {what} {}.", short(v));
        }
    }
    let page = Page { w: o.w, h: o.h, shapes: a.shapes };
    let drawn: usize = p.boxes.iter().map(|q| q.n).sum();
    save(&o, &page, &format!("{} in {}", plural(drawn, "value", "values"), plural(n, "box", "boxes")));
    for q in &p.boxes {
        println!("{}: median {}, quartiles {} and {}, whiskers {} to {}, {}.", q.name, short(q.median), short(q.q1), short(q.q3), short(q.low), short(q.high), plural(q.outliers.len(), "outlier", "outliers"));
    }
    println!("The box spans the quartiles, the thick line is the median, the whiskers end at the last value within 1.5 box heights, and a ring is a value beyond that.");
    for note in &p.notes {
        println!("note: {note}");
    }
    let missing = p.left_out();
    if missing > 0 {
        println!("Not checked: {} no number or no group (a blank, or a word), and {} not in the chart.", plural(missing, "row has", "rows have"), if missing == 1 { "is" } else { "are" });
    }
    if missing > 0 || p.not_whole { 5 } else { 0 }
}

struct Series {
    name: String,
    /// x, y and how far the error bar goes to each side.
    points: Vec<(f64, f64, Option<f64>)>,
}

pub(super) fn figure(args: &[String]) -> i32 {
    const U: &str = "usage: entropy figure FILE XCOLUMN YCOLUMN[,YCOLUMN2...] --to NEW.svg|NEW.pdf|NEW.png [--error COLUMN[,COLUMN2...] | --mean sd|se|ci] [--line] [--fit] [--right COLUMN] [--png NEW.png] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]";
    let (line, fit) = (args.iter().any(|a| a == "--line"), args.iter().any(|a| a == "--fit"));
    let rest: Vec<String> = args.iter().filter(|a| *a != "--line" && *a != "--fit").cloned().collect();
    let known = [&SHARED[..], &["--dpi", "--error", "--mean", "--right"]].concat();
    let (set, plain) = flags(&rest, &known);
    let [file, x, y] = plain.as_slice() else { fail(U) };
    let o = out(&set, file, U);
    let (w, h) = (o.w, o.h);
    let right = set.get("--right").copied().filter(|r| !r.is_empty());
    let ys = super::listed(y, U);
    let errors = set.get("--error").map_or(vec![], |e| super::listed(e, U));
    let mean = set.get("--mean").copied();
    if ys.len() > INKS.len() || !errors.is_empty() && (errors.len() != ys.len() || mean.is_some()) || mean.is_some_and(|m| !matches!(m, "sd" | "se" | "ci")) {
        fail(&format!("up to {} columns for y, and one --error column for each of them, or --mean sd, se or ci. {U}", INKS.len()));
    }
    if right.is_some() && (!errors.is_empty() || mean.is_some() || ys.len() >= INKS.len()) {
        fail(&format!("--right takes one column, with no --error and no --mean, and at most {} columns on the left. {U}", INKS.len() - 1));
    }
    let wanted: Vec<&str> = std::iter::once(x.as_str()).chain(ys.iter().copied()).chain(errors.iter().copied()).chain(right).collect();
    let Some((s, ix)) = open_as(file, &wanted, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let xs = nums(&s, ix[0]);
    let (mut left, mut alone, mut series) = (0usize, 0usize, vec![]);
    // The column of the right axis comes last, and is the last series.
    let on_left = ys.len();
    for k in 0..on_left + usize::from(right.is_some()) {
        let at = if k < on_left { 1 + k } else { wanted.len() - 1 };
        let c = &s.columns[ix[at]];
        let v = nums(&s, ix[at]);
        let err = (!errors.is_empty()).then(|| nums(&s, ix[1 + ys.len() + k]));
        let mut points: Vec<(f64, f64, Option<f64>)> = vec![];
        for r in 0..v.len() {
            let e = err.map(|e| e[r]);
            // An error bar that is blank or below 0 is no bar of length 0.
            if !xs[r].is_finite() || !v[r].is_finite() || e.is_some_and(|e| !(e >= 0.) || !e.is_finite()) {
                left += 1;
            } else {
                points.push((xs[r], v[r], e));
            }
        }
        if let Some(what) = mean {
            points.sort_by(|a, b| a.0.total_cmp(&b.0));
            points = points.chunk_by(|a, b| a.0 == b.0).map(|g| {
                let n = g.len() as f64;
                let m = g.iter().map(|p| p.1).sum::<f64>() / n;
                if g.len() < 2 {
                    alone += 1;
                    return (g[0].0, m, None);
                }
                let sd = (g.iter().map(|p| (p.1 - m).powi(2)).sum::<f64>() / (n - 1.)).sqrt();
                (g[0].0, m, Some(match what { "sd" => sd, "se" => sd / n.sqrt(), _ => sd / n.sqrt() * crate::groups::t_for(0.05, n - 1.) }))
            }).collect();
        }
        series.push(Series { name: label(c), points });
    }
    let drawn: usize = series.iter().map(|s| s.points.len()).sum();
    if series.iter().any(|s| s.points.is_empty()) {
        println!("Not checked: a column has no row with numbers to draw.");
        return 5;
    }
    if drawn > MOST {
        fail(&format!("{drawn} points are too many for one figure (the most is {MOST}). Take a sample with entropy sample"));
    }
    let all = || series.iter().flat_map(|s| s.points.iter());
    let (x0, x1) = roomy(all().map(|p| p.0));
    let span = |of: &[Series]| roomy(of.iter().flat_map(|s| s.points.iter()).flat_map(|p| [p.1 - p.2.unwrap_or(0.), p.1 + p.2.unwrap_or(0.)]));
    let (y0, y1) = span(&series[..on_left]);
    let (z0, z1) = if right.is_some() { span(&series[on_left..]) } else { (y0, y1) };
    let (tx, ty) = (ticks(x0, x1, 5.), ticks(y0, y1, 5.));
    let tz = if right.is_some() { ticks(z0, z1, 5.) } else { vec![] };
    let (nx, ny, nz) = (named(&tx), named(&ty), named(&tz));
    let size = TICK;
    let mut shapes = vec![];
    let l = ny.iter().map(|n| wide(n, size)).fold(0., f64::max) + 20.;
    let r = if right.is_some() { w - nz.iter().map(|n| wide(n, size)).fold(0., f64::max) - 20. } else { w - 8. };
    let under = title(&mut shapes, &set, (l + r) / 2.);
    let key = if series.len() > 1 { 9. * series.len() as f64 + 2. } else { 0. };
    let (t, b) = (6. + under + key, h - 26.);
    if r - l < 30. || b - t < 25. {
        fail("the figure is too small for its axes. Give a larger --width or --height");
    }
    let px = |v: f64| l + (v - x0) / (x1 - x0) * (r - l);
    let on = |v: f64, from: f64, to: f64| b - (v - from) / (to - from) * (b - t);
    shapes.push(stroke(vec![(l, t), (l, b), (r, b)]));
    for (v, n) in tx.iter().zip(&nx) {
        shapes.push(stroke(vec![(px(*v), b), (px(*v), b + 3.)]));
        shapes.push(words(px(*v), b + 11., 0.5, size, false, n));
    }
    for (v, n) in ty.iter().zip(&ny) {
        shapes.push(stroke(vec![(l - 3., on(*v, y0, y1)), (l, on(*v, y0, y1))]));
        shapes.push(words(l - 5., on(*v, y0, y1) + 2.4, 1., size, false, n));
    }
    let xname = set.get("--xlabel").map_or_else(|| if s.columns[ix[0]].dates { format!("{}, seconds since the first", s.columns[ix[0]].name) } else { label(&s.columns[ix[0]]) }, |x| x.to_string());
    let yname = set.get("--ylabel").map_or_else(|| series[..on_left].iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(", "), |y| y.to_string());
    shapes.push(words((l + r) / 2., h - 5., 0.5, 8., false, &xname));
    shapes.push(words(9., (t + b) / 2., 0.5, 8., true, &yname));
    if right.is_some() {
        shapes.push(stroke(vec![(r, t), (r, b)]));
        for (v, n) in tz.iter().zip(&nz) {
            shapes.push(stroke(vec![(r, on(*v, z0, z1)), (r + 3., on(*v, z0, z1))]));
            shapes.push(words(r + 5., on(*v, z0, z1) + 2.4, 0., size, false, n));
        }
        shapes.push(words(w - 4., (t + b) / 2., 0.5, 8., true, &series[on_left].name));
    }
    for (k, q) in series.iter().enumerate() {
        let ink = INKS[k];
        let (from, to) = if k < on_left { (y0, y1) } else { (z0, z1) };
        let py = |v: f64| on(v, from, to);
        if series.len() > 1 {
            let y = 8. + under + 9. * k as f64;
            let side = if right.is_none() { "" } else if k < on_left { ", left axis" } else { ", right axis" };
            shapes.push(Shape::Dot { x: l + 6., y: y - 2.4, r: 1.8, ink, full: k % 2 == 0 });
            shapes.push(words(l + 12., y, 0., size, false, &format!("{}{side}", q.name)));
        }
        if line && q.points.len() > 1 {
            shapes.push(Shape::Line { points: q.points.iter().map(|p| (px(p.0), py(p.1))).collect(), wide: 0.8, ink, dash: false });
        }
        for p in &q.points {
            if let Some(e) = p.2 {
                let (x, low, high) = (px(p.0), py(p.1 - e), py(p.1 + e));
                for points in [vec![(x, low), (x, high)], vec![(x - 2., low), (x + 2., low)], vec![(x - 2., high), (x + 2., high)]] {
                    shapes.push(Shape::Line { points, wide: 0.6, ink, dash: false });
                }
            }
        }
        shapes.extend(q.points.iter().map(|p| Shape::Dot { x: px(p.0), y: py(p.1), r: 1.8, ink, full: k % 2 == 0 }));
        if fit {
            let (a, v): (Vec<f64>, Vec<f64>) = q.points.iter().map(|p| (p.0, p.1)).unzip();
            match crate::quality2::line(&a, &v) {
                Ok(f) => {
                    let (from, to) = a.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(*x), h.max(*x)));
                    let at = |x: f64| (px(x), py(f.intercept + f.slope * x));
                    shapes.push(Shape::Line { points: vec![at(from), at(to)], wide: 0.8, ink, dash: true });
                    println!("Dashed: the straight line {} = {} + {} x, by least squares{}.", q.name, short(f.intercept), short(f.slope), if mean.is_some() { " through the means" } else { "" });
                }
                Err(e) => println!("note: no line was drawn for {}: {e}.", q.name),
            }
        }
    }
    let page = Page { w, h, shapes };
    save(&o, &page, &format!("{drawn} points"));
    match mean {
        Some("sd") => println!("For the caption: means, with error bars of one standard deviation to each side."),
        Some("se") => println!("For the caption: means, with error bars of one standard error to each side."),
        Some(_) => println!("For the caption: means, with error bars of the 95 % confidence interval (Student's t)."),
        None if !errors.is_empty() => println!("For the caption: error bars from {}. Say there what they are: the file does not.", errors.join(", ")),
        None => {}
    }
    if alone > 0 {
        println!("note: {} only one reading, and no error bar.", plural(alone, "mean has", "means have"));
    }
    if left > 0 {
        println!("Not checked: {} no number to draw (a blank, a word, or an error below 0), and {} not in the figure.", plural(left, "point has", "points have"), if left == 1 { "is" } else { "are" });
        return 5;
    }
    0
}
