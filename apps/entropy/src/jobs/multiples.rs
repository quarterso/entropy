//! Many small pictures in one (jobs 43 and 44): `multiples` draws one chart for each group, all with the same axes; `matrix`
//! draws every column over every other, and a heat map of how they go together.

use super::esc;
use crate::cli::{fail, flags};
use crate::quality_cli::{label, nums, open_as, plural};
use crate::sheet::{nothing, short};

const MOST: usize = 200_000;

/// The least and the largest number, made a little apart when they are one.
fn range(v: impl Iterator<Item = f64>) -> (f64, f64) {
    let (a, b) = v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    if b > a { (a, b) } else { (a - 0.5, a + 0.5) }
}

/// A place on the picture: left, top, width and height.
#[derive(Clone, Copy)]
struct Frame(f64, f64, f64, f64);

impl Frame {
    fn draw(self, out: &mut String, points: &[(f64, f64)], xr: (f64, f64), yr: (f64, f64), line: bool) {
        let Frame(left, top, w, h) = self;
        *out += &format!("<rect x=\"{left}\" y=\"{top}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#999\"/>\n");
        let at = |p: &(f64, f64)| (left + (p.0 - xr.0) / (xr.1 - xr.0) * w, top + h - (p.1 - yr.0) / (yr.1 - yr.0) * h);
        if line && points.len() > 1 {
            let pts: Vec<String> = points.iter().map(at).map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
            *out += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#135\"/>\n", pts.join(" "));
        } else {
            for (x, y) in points.iter().map(at) {
                *out += &format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"2\" fill=\"#135\"/>\n");
            }
        }
    }
}

fn text(out: &mut String, x: f64, y: f64, anchor: &str, words: &str) {
    *out += &format!("<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\">{}</text>\n", esc(words));
}

fn save(to: &str, w: f64, h: f64, body: &str) {
    let page = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"11\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>\n{body}</svg>\n");
    crate::lists_out::write_new(std::path::Path::new(to), page.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}.");
}

pub(super) fn multiples(args: &[String]) -> i32 {
    const U: &str = "usage: entropy multiples FILE [XCOLUMN] YCOLUMN --by GROUP --svg NEW.svg [--line]";
    let line = args.iter().any(|a| a == "--line");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--line").cloned().collect();
    let (set, plain) = flags(&rest, &["--by", "--svg"]);
    let (Some(by), Some(svg)) = (set.get("--by").copied(), set.get("--svg")) else { fail(U) };
    let (file, wanted): (&str, Vec<&str>) = match plain.as_slice() {
        [file, y] => (file.as_str(), vec![by, y.as_str()]),
        [file, x, y] => (file.as_str(), vec![by, y.as_str(), x.as_str()]),
        _ => fail(U),
    };
    let Some((s, ix)) = open_as(file, &wanted, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let y = nums(&s, ix[1]);
    let x = ix.get(2).map(|i| nums(&s, *i));
    let mut groups: Vec<(String, Vec<(f64, f64)>)> = vec![];
    // Without an x column the points of a group are counted from 1, also over a row that is left out.
    let mut seen: Vec<usize> = vec![];
    let mut left = 0usize;
    for r in 0..y.len() {
        let w = s.group(&s.columns[ix[0]], r).trim().to_string();
        if nothing(&w) {
            left += 1;
            continue;
        }
        let g = groups.iter().position(|g| g.0 == w).unwrap_or_else(|| {
            groups.push((w.clone(), vec![]));
            seen.push(0);
            groups.len() - 1
        });
        seen[g] += 1;
        let at = x.map_or(seen[g] as f64, |x| x[r]);
        if at.is_finite() && y[r].is_finite() {
            groups[g].1.push((at, y[r]));
        } else {
            left += 1;
        }
    }
    let drawn: usize = groups.iter().map(|g| g.1.len()).sum();
    if drawn == 0 {
        println!("Not checked: no row has a group and numbers to draw.");
        return 5;
    }
    if groups.len() > 60 || drawn > MOST {
        fail(&format!("{} groups and {drawn} points are too many for one picture (the most are 60 and {MOST})", groups.len()));
    }
    let xr = range(groups.iter().flat_map(|g| g.1.iter().map(|p| p.0)));
    let yr = range(groups.iter().flat_map(|g| g.1.iter().map(|p| p.1)));
    let across = (groups.len() as f64).sqrt().ceil() as usize;
    let down = groups.len().div_ceil(across);
    let (cw, ch) = (240., 190.);
    let (w, h) = (across as f64 * cw + 60., down as f64 * ch + 60.);
    let (xname, yname) = (ix.get(2).map_or("order in the group".to_string(), |i| if s.columns[*i].dates { format!("{}, seconds since the first", s.columns[*i].name) } else { label(&s.columns[*i]) }), label(&s.columns[ix[1]]));
    let mut out = String::new();
    text(&mut out, 60., 18., "start", &format!("{yname} over {xname}, by {}. Every chart has the same axes.", s.columns[ix[0]].name));
    for (k, (name, points)) in groups.iter().enumerate() {
        let f = Frame(60. + (k % across) as f64 * cw, 50. + (k / across) as f64 * ch, cw - 50., ch - 50.);
        text(&mut out, f.0, f.1 - 5., "start", &format!("{name} (n = {})", points.len()));
        text(&mut out, f.0 - 4., f.1 + 9., "end", &short(yr.1));
        text(&mut out, f.0 - 4., f.1 + f.3, "end", &short(yr.0));
        text(&mut out, f.0, f.1 + f.3 + 13., "start", &short(xr.0));
        text(&mut out, f.0 + f.2, f.1 + f.3 + 13., "end", &short(xr.1));
        f.draw(&mut out, points, xr, yr, line);
    }
    save(svg, w, h, &out);
    println!("{} charts with the same axes, {drawn} points.", groups.len());
    let empty: Vec<&str> = groups.iter().filter(|g| g.1.is_empty()).map(|g| g.0.as_str()).collect();
    if !empty.is_empty() {
        println!("Nothing to draw for {}.", empty.join(", "));
    }
    if left > 0 {
        println!("Not checked: {} no group or no number, and {} not in the picture.", plural(left, "row has", "rows have"), if left == 1 { "is" } else { "are" });
        return 5;
    }
    0
}

/// White at 0, blue towards 1 and red towards -1.
fn colour(r: f64) -> String {
    let far = |full: f64| (255. - (255. - full) * r.abs()).round() as u8;
    let (a, b, c) = if r >= 0. { (far(40.), far(100.), far(200.)) } else { (far(200.), far(60.), far(40.)) };
    format!("#{a:02x}{b:02x}{c:02x}")
}

pub(super) fn matrix(args: &[String]) -> i32 {
    const U: &str = "usage: entropy matrix FILE --on A,B[,C...] --svg NEW.svg";
    let (set, plain) = flags(args, &["--on", "--svg"]);
    let ([file], Some(on), Some(svg)) = (plain.as_slice(), set.get("--on"), set.get("--svg")) else { fail(U) };
    let on = super::listed(on, U);
    let k = on.len();
    if !(2..=15).contains(&k) {
        fail("--on needs from 2 to 15 columns");
    }
    let Some((s, ix)) = open_as(file, &on, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let cols: Vec<&[f64]> = ix.iter().map(|i| nums(&s, *i)).collect();
    let names: Vec<String> = ix.iter().map(|i| label(&s.columns[*i])).collect();
    let m = match crate::correlation::matrix(&names, &cols) {
        Ok(m) => m,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    let keep: Vec<usize> = (0..s.rows).filter(|r| cols.iter().all(|c| c.get(*r).is_some_and(|x| x.is_finite()))).collect();
    let circles = keep.len() * k * (k - 1);
    if circles > MOST {
        fail(&format!("{} rows of {k} columns make {circles} points, too many for one picture (the most is {MOST}). Take a sample with entropy sample", keep.len()));
    }
    let ranges: Vec<(f64, f64)> = cols.iter().map(|c| range(keep.iter().map(|r| c[*r]))).collect();
    let (cell, gap, edge) = (130., 10., 60.);
    let side = k as f64 * (cell + gap);
    let (w, h) = (side + 2. * edge, 2. * side + 3. * edge);
    let mut out = String::new();
    text(&mut out, edge, 20., "start", &format!("Each column over every other, {} rows", keep.len()));
    for i in 0..k {
        for j in 0..k {
            let f = Frame(edge + j as f64 * (cell + gap), edge / 2. + i as f64 * (cell + gap), cell, cell);
            if i == j {
                f.draw(&mut out, &[], ranges[j], ranges[i], false);
                text(&mut out, f.0 + cell / 2., f.1 + cell / 2., "middle", &names[i]);
                text(&mut out, f.0 + cell / 2., f.1 + cell / 2. + 16., "middle", &format!("{} to {}", short(ranges[i].0), short(ranges[i].1)));
            } else {
                let points: Vec<(f64, f64)> = keep.iter().map(|r| (cols[j][*r], cols[i][*r])).collect();
                f.draw(&mut out, &points, ranges[j], ranges[i], false);
            }
        }
    }
    let top = side + 2. * edge;
    text(&mut out, edge, top - 24., "start", "Pearson's r: blue rises together, red goes against, white has no straight line between them");
    let mut flat = vec![];
    for i in 0..k {
        text(&mut out, edge + i as f64 * (cell + gap) + cell / 2., top - 8., "middle", &names[i]);
        for j in 0..k {
            let (x, y) = (edge + j as f64 * (cell + gap), top + i as f64 * (cell + gap));
            let (fill, words) = match m.r[i][j] {
                Some(r) => (colour(r), format!("{r:.3}")),
                None => ("#dddddd".to_string(), "none".to_string()),
            };
            out += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"{cell}\" height=\"{cell}\" fill=\"{fill}\"/>\n");
            out += &format!("<rect x=\"{}\" y=\"{}\" width=\"60\" height=\"18\" fill=\"#fff\"/>\n", x + cell / 2. - 30., y + cell / 2. - 13.);
            text(&mut out, x + cell / 2., y + cell / 2., "middle", &words);
        }
        if m.r[i][i].is_none() {
            flat.push(names[i].as_str());
        }
    }
    save(svg, w, h, &out);
    println!("{k} columns, {} rows with a number in each.", keep.len());
    for i in 0..k {
        for j in i + 1..k {
            println!("  {} and {}: r = {}", names[i], names[j], m.r[i][j].map_or("none".to_string(), |r| format!("{r:.4}")));
        }
    }
    println!("r sees straight lines only. A curve or two clumps can hide behind any value: look at the points.");
    if !flat.is_empty() {
        println!("Not checked: {} does not vary, so it has no correlation.", flat.join(", "));
    }
    if m.left_out > 0 {
        println!("Not checked: {} no number in one of these columns, and {} not in the picture.", plural(m.left_out, "row has", "rows have"), if m.left_out == 1 { "is" } else { "are" });
    }
    if flat.is_empty() && m.left_out == 0 { 0 } else { 5 }
}
