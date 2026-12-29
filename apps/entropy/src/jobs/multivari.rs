//! Two pictures for finding a cause (job 45): the multi-vari chart, which shows whether the variation lies inside the pieces,
//! between them or between the times, and the cause-and-effect diagram (fishbone) of a list of causes.

use super::esc;
use crate::cli::{fail, flags};
use crate::quality::mean_sd;
use crate::quality_cli::{label, nums, open_as, plural};
use crate::sheet::{nothing, short};

fn text(out: &mut String, x: f64, y: f64, anchor: &str, words: &str) {
    *out += &format!("<text x=\"{x:.1}\" y=\"{y:.1}\" text-anchor=\"{anchor}\">{}</text>\n", esc(words));
}

fn stroke(out: &mut String, a: (f64, f64), b: (f64, f64), colour: &str, class: &str) {
    *out += &format!("<line class=\"{class}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{colour}\"/>\n", a.0, a.1, b.0, b.1);
}

fn save(to: &str, w: f64, h: f64, body: &str) {
    let page = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"11\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>\n{body}</svg>\n");
    crate::lists_out::write_new(std::path::Path::new(to), page.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}.");
}

pub(super) fn multivari(args: &[String]) -> i32 {
    const U: &str = "usage: entropy multivari FILE VALUECOLUMN --by PIECE,TIME[,MACHINE] --svg NEW.svg   (the smallest family first)";
    let (set, plain) = flags(args, &["--by", "--svg"]);
    let ([file, value], Some(by), Some(svg)) = (plain.as_slice(), set.get("--by"), set.get("--svg")) else { fail(U) };
    let by = super::listed(by, U);
    if !(2..=3).contains(&by.len()) {
        fail("--by takes 2 or 3 columns, the smallest family first");
    }
    let wanted: Vec<&str> = std::iter::once(value.as_str()).chain(by.iter().copied()).collect();
    let Some((s, ix)) = open_as(file, &wanted, false) else { return 5 };
    if let Some(c) = &s.changed {
        println!("note: this table was changed by Entropy ({c}).");
    }
    let v = nums(&s, ix[0]);
    // The path of each piece from the largest family down, in the order in which they come, with its readings.
    let mut pieces: Vec<(Vec<String>, Vec<f64>)> = vec![];
    let mut place = std::collections::HashMap::<Vec<String>, usize>::new();
    let mut left = 0;
    for (r, x) in v.iter().enumerate() {
        let path: Vec<String> = ix[1..].iter().rev().map(|i| {
            let c = &s.columns[*i];
            // A column of dates is kept as the seconds since its first one, which says nothing under a picture.
            let from = s.starts.iter().find(|x| c.dates && x.0 == c.name).map(|x| x.1);
            match (from, c.numbers().and_then(|v| v.get(r)).filter(|x| x.is_finite())) {
                (Some(from), Some(x)) => { let t = from + x; crate::tidy::iso(t, t.rem_euclid(86_400.) != 0., false) }
                _ => s.group(c, r).trim().to_string(),
            }
        }).collect();
        if !x.is_finite() || path.iter().any(|w| nothing(w)) {
            left += 1;
            continue;
        }
        let at = *place.entry(path.clone()).or_insert(pieces.len());
        if at == pieces.len() {
            pieces.push((path, vec![]));
        }
        pieces[at].1.push(*x);
    }
    if pieces.len() < 2 {
        println!("Not checked: there are not two pieces to compare.");
        return 5;
    }
    if pieces.len() > 300 {
        fail(&format!("{} pieces are too many for one picture (the most is 300). Take fewer rows", pieces.len()));
    }
    // Pieces of one family stand together, families in the order in which they first come.
    let depth = by.len();
    let mut order: Vec<Vec<String>> = vec![];
    for q in &pieces {
        for d in 1..depth {
            if !order.iter().any(|o| o[..] == q.0[..d]) {
                order.push(q.0[..d].to_vec());
            }
        }
    }
    let rank = |p: &[String]| order.iter().position(|o| o[..] == *p).unwrap_or(0);
    pieces.sort_by_key(|q| (1..depth).map(|d| rank(&q.0[..d])).collect::<Vec<_>>());
    let all: Vec<f64> = pieces.iter().flat_map(|q| q.1.iter().copied()).collect();
    let grand = mean_sd(&all).0;
    // The sum of squares of each family inside the next larger one. They add up to the whole.
    let within: f64 = pieces.iter().map(|q| { let m = mean_sd(&q.1).0; q.1.iter().map(|x| (x - m).powi(2)).sum::<f64>() }).sum();
    let mean_of = |p: &[String]| { let v: Vec<f64> = pieces.iter().filter(|q| q.0.starts_with(p)).flat_map(|q| q.1.iter().copied()).collect(); (mean_sd(&v).0, v.len() as f64) };
    let mut families: Vec<(String, f64)> = vec![(format!("inside one {}", s.columns[ix[1]].name), within)];
    for d in (1..=depth).rev() {
        let mut paths: Vec<&[String]> = pieces.iter().map(|q| &q.0[..d]).collect();
        paths.dedup();
        let ss = paths.iter().map(|p| { let (m, n) = mean_of(p); let over = if d == 1 { grand } else { mean_of(&p[..d - 1]).0 }; n * (m - over).powi(2) }).sum::<f64>();
        let own = &s.columns[ix[1 + depth - d]].name;
        families.push((if d == 1 { format!("between one {own} and another") } else { format!("between one {own} and another in the same {}", s.columns[ix[2 + depth - d]].name) }, ss));
    }
    let total: f64 = families.iter().map(|f| f.1).sum();
    if !(total > 0.) || !total.is_finite() || super::flat(&all) {
        println!("Not checked: the values do not vary, or are too large.");
        return 5;
    }
    // The picture: a line from the least to the most reading of each piece, its mean, and the means of a family joined.
    let (low, high) = all.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    let (edge, top, tall) = (70., 40., 300.);
    let y = |x: f64| top + tall - (x - low) / (high - low) * tall;
    let mut out = String::new();
    let mut x = edge + 15.;
    text(&mut out, edge, 20., "start", &format!("{}: a line is one {}, a dot its mean, a square the mean of one {}", label(&s.columns[ix[0]]), s.columns[ix[1]].name, s.columns[ix[2]].name));
    text(&mut out, edge - 6., top + 4., "end", &short(high));
    text(&mut out, edge - 6., top + tall + 4., "end", &short(low));
    let mut squares: Vec<(Vec<String>, f64, f64)> = vec![];
    let mut k = 0;
    while k < pieces.len() {
        let family = &pieces[k].0[..depth - 1];
        let n = pieces[k..].iter().take_while(|q| q.0[..depth - 1] == *family).count();
        let begin = x;
        let mut before: Option<(f64, f64)> = None;
        for q in &pieces[k..k + n] {
            let (a, b) = q.1.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
            let at = (x, y(mean_sd(&q.1).0));
            stroke(&mut out, (x, y(a)), (x, y(b)), "#135", "piece");
            if let Some(b) = before {
                stroke(&mut out, b, at, "#999", "join");
            }
            out += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3\" fill=\"#135\"/>\n", at.0, at.1);
            text(&mut out, x, top + tall + 18., "middle", q.0.last().map_or("", String::as_str));
            before = Some(at);
            x += 26.;
        }
        let (mid, m) = ((begin + x - 26.) / 2., mean_of(family).0);
        out += &format!("<rect class=\"family\" x=\"{:.1}\" y=\"{:.1}\" width=\"8\" height=\"8\" fill=\"#c60\"/>\n", mid - 4., y(m) - 4.);
        text(&mut out, mid, top + tall + 34., "middle", family.last().map_or("", String::as_str));
        if depth == 3 && k + n < pieces.len() && pieces[k + n].0[0] != family[0] || depth == 3 && k + n == pieces.len() {
            text(&mut out, x - 13., top + tall + 50., "end", &format!("{} {}", s.columns[ix[3]].name, family[0]));
            stroke(&mut out, (x - 5., top), (x - 5., top + tall + 50.), "#bbb", "part");
        }
        // The squares of the same largest family are joined.
        if let Some(b) = squares.last().filter(|b| b.0[..depth - 2] == family[..depth - 2]) {
            stroke(&mut out, (b.1, b.2), (mid, y(m)), "#c60", "families");
        }
        squares.push((family.to_vec(), mid, y(m)));
        x += 18.;
        k += n;
    }
    save(svg, x + 30., top + tall + 70., &out);
    println!("{} pieces, {} readings, mean {}.", pieces.len(), all.len(), short(grand));
    families.iter().for_each(|f| println!("  {}: {:.1} % of the variation", f.0, 100. * f.1 / total));
    let most = families.iter().fold(&families[0], |a, b| if b.1 > a.1 { b } else { a });
    println!("Look first for a cause that acts {}.", most.0);
    println!("The shares are of the sum of squares of these readings, not tests: with few pieces a family can look large by luck.");
    if pieces.iter().all(|q| q.1.len() == 1) {
        println!("Not checked: every piece was read once, so nothing is known of the variation inside one.");
        return 5;
    }
    if left > 0 {
        println!("Not checked: {} no value or no family, and {} not in the picture.", plural(left, "row has", "rows have"), if left == 1 { "is" } else { "are" });
        return 5;
    }
    0
}

pub(super) fn fishbone(args: &[String]) -> i32 {
    const U: &str = "usage: entropy fishbone CAUSES.csv --effect WORDS --svg NEW.svg   (columns category and cause, and why for what lies behind a cause)";
    let (set, plain) = flags(args, &["--effect", "--svg"]);
    let ([file], Some(effect), Some(svg)) = (plain.as_slice(), set.get("--effect"), set.get("--svg")) else { fail(U) };
    let Some(raw) = super::standard::table(file) else { return 5 };
    let [category, cause] = ["category", "cause"].map(|n| super::standard::column(&raw, file, n));
    let why = raw.names.iter().position(|n| n.eq_ignore_ascii_case("why"));
    // Each category with its causes, and what lies behind each.
    let mut bones: Vec<(String, Vec<(String, Vec<String>)>)> = vec![];
    for (r, row) in raw.rows.iter().enumerate() {
        let (a, b) = (row[category].trim(), row[cause].trim());
        if a.is_empty() || b.is_empty() {
            println!("Not checked: row {} has no category or no cause.", r + 1);
            return 5;
        }
        let i = bones.iter().position(|x| x.0 == a).unwrap_or_else(|| {
            bones.push((a.to_string(), vec![]));
            bones.len() - 1
        });
        let list = &mut bones[i].1;
        let j = list.iter().position(|x| x.0 == b).unwrap_or_else(|| {
            list.push((b.to_string(), vec![]));
            list.len() - 1
        });
        if let Some(w) = why.map(|w| row[w].trim()).filter(|w| !w.is_empty()) {
            list[j].1.push(w.to_string());
        }
    }
    if bones.is_empty() {
        println!("Not checked: the list has no causes.");
        return 5;
    }
    let lines = bones.iter().map(|b| b.1.iter().map(|c| 1 + c.1.len()).sum::<usize>()).max().unwrap_or(1);
    if bones.len() > 12 || lines > 30 {
        fail("the picture takes up to 12 categories and 30 causes in each. Leave out those that were ruled out");
    }
    // Two categories stand at each place of the spine, one above and one below.
    let places = bones.len().div_ceil(2);
    let (wide, tall) = (300., 40. + 18. * lines as f64);
    let spine = 60. + tall;
    let end = 40. + places as f64 * wide + 60.;
    let mut out = String::new();
    stroke(&mut out, (40., spine), (end, spine), "#135", "spine");
    out += &format!("<path d=\"M{end:.1} {:.1}L{:.1} {spine:.1}L{end:.1} {:.1}Z\" fill=\"#135\"/>\n", spine - 8., end + 16., spine + 8.);
    out += &format!("<text class=\"effect\" x=\"{:.1}\" y=\"{:.1}\" font-size=\"15\">{}</text>\n", end + 22., spine + 5., esc(effect));
    for (i, (name, causes)) in bones.iter().enumerate() {
        let foot = 40. + (i / 2 + 1) as f64 * wide;
        let up = if i % 2 == 0 { -1. } else { 1. };
        // The bone leans 80 to the left over its height.
        let at = |far: f64| (foot - 80. * far / tall, spine + up * far);
        stroke(&mut out, at(0.), at(tall), "#135", "bone");
        let head = at(tall);
        out += &format!("<text class=\"category\" x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"bold\">{}</text>\n", head.0, head.1 + if up < 0. { -8. } else { 18. }, esc(name));
        let mut far = tall - 18.;
        for (cause, behind) in causes {
            let p = at(far);
            stroke(&mut out, (p.0 - 60., p.1), p, "#999", "cause");
            text(&mut out, p.0 - 64., p.1 + 4., "end", cause);
            far -= 18.;
            for w in behind {
                let p = at(far);
                text(&mut out, p.0 - 50., p.1 + 4., "end", &format!("because: {w}"));
                far -= 18.;
            }
        }
    }
    let room = 60. + 9. * effect.chars().count() as f64;
    save(svg, end + room, 2. * spine, &out);
    println!("{} categories and {} causes of: {}.", bones.len(), bones.iter().map(|b| b.1.len()).sum::<usize>(), effect.trim());
    println!("The picture is a list of what may be the cause. It shows none of them to be it: test each against data.");
    0
}
