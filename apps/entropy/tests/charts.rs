//! Histogram, box plot and second-axis charts. Each test starts at a file and runs the command a person runs. The expected
//! numbers were worked out by hand, as the comments show, and are read back from the places in the SVG.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

fn read(d: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(d.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn lines(svg: &str, start: &str) -> Vec<String> {
    svg.lines().filter(|l| l.starts_with(start)).map(String::from).collect()
}

fn attr(line: &str, name: &str) -> f64 {
    let at = line.find(&format!(" {name}=\"")).unwrap_or_else(|| panic!("{name} in {line}")) + name.len() + 3;
    line[at..].split('"').next().unwrap().trim_end_matches("mm").parse().unwrap()
}

/// The ticks of one y axis, by the anchor of their words: (place, value). The words stand 2.4 points below their place.
fn ticks(svg: &str, anchor: &str) -> Vec<(f64, f64)> {
    lines(svg, "<text").iter().filter(|l| l.contains(&format!("\"{anchor}\""))).filter_map(|l| l[l.find('>').unwrap() + 1..].split('<').next().unwrap().parse().ok().map(|v| (attr(l, "y") - 2.4, v))).collect()
}

fn value(ticks: &[(f64, f64)], y: f64) -> f64 {
    let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
    a.1 + (y - a.0) / (b.0 - a.0) * (b.1 - a.1)
}

fn png_size(d: &std::path::Path, name: &str) -> (u32, u32) {
    let b = std::fs::read(d.join(name)).unwrap();
    assert!(b.starts_with(b"\x89PNG"), "{name}");
    let side = |at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    (side(16), side(20))
}

/// 1 2 2 3 3 3 4 4 5 9 in 4 bins of width (9 - 1) / 4 = 2: 1 to 3 holds 1 2 2, 3 to 5 holds 3 3 3 4 4, then 5, then 9.
#[test]
fn a_histogram_has_the_bins_and_counts_by_hand() {
    let d = folder("charts-hist");
    put(&d, "t.csv", "v\n1\n2\n2\n3\n3\n3\n4\n4\n5\n9\n");
    let (code, o, e) = entropy(&d, &["histchart", "t.csv", "v", "--bins", "4", "--lsl", "2", "--usl", "8", "--title", "Spread & <all>", "--to", "h.svg", "--png", "h.png"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("10 values in 4 bins") && o.contains("Counts: 1 to 3: 3, 3 to 5: 5, 5 to 7: 1, 7 to 9: 1."), "{o}");
    let svg = read(&d, "h.svg");
    assert!(svg.contains(">Spread &amp; &lt;all&gt;<") && svg.contains(">count<") && svg.contains(">v<"), "{svg}");
    let bars = lines(&svg, "<rect x=");
    assert_eq!(bars.len(), 4, "{svg}");
    let y = ticks(&svg, "end");
    for (bar, n) in bars.iter().zip([3., 5., 1., 1.]) {
        near(value(&y, attr(bar, "y")), n, 0.01, "top of a bar");
        near(value(&y, attr(bar, "y") + attr(bar, "height")), 0., 0.01, "foot of a bar");
    }
    // The bars stand side by side, all as wide.
    for p in bars.windows(2) {
        near(attr(&p[0], "x") + attr(&p[0], "width"), attr(&p[1], "x"), 0.01, "no room between bars");
        near(attr(&p[0], "width"), attr(&p[1], "width"), 0.01, "width");
    }
    assert_eq!(lines(&svg, "<polyline").iter().filter(|l| l.contains("stroke-dasharray")).count(), 2);
    // 85 by 60 mm at 300 dots per inch: 1004 by 709.
    assert_eq!(png_size(&d, "h.png"), (1004, 709));
    // All the same: one bar that can be seen. A blank is said.
    put(&d, "same.csv", "v,w\n7,1\n7,2\n,3\n");
    let (code, o, e) = entropy(&d, &["histchart", "same.csv", "v", "--to", "s.svg"]);
    assert!(code == 5 && o.contains("2 values in 1 bin"), "{code} {o}{e}");
    let bars = lines(&read(&d, "s.svg"), "<rect x=");
    assert!(bars.len() == 1 && attr(&bars[0], "width") > 5., "{bars:?}");
}

/// A: 1 to 8 and 30. Quartiles at places 3, 5 and 7, so 3, 5, 7; fences 3 - 6 and 7 + 6, so the whiskers go from 1 to 8 and 30 is
/// beyond. B: 10 12 14 16: quartiles at places 1.75, 2.5 and 3.25, so 11.5, 13 and 14.5.
#[test]
fn a_box_chart_has_the_quartiles_by_hand() {
    let d = folder("charts-box");
    put(&d, "t.csv", "g,v\nA,1\nA,2\nA,3\nA,4\nA,5\nA,6\nA,7\nA,8\nA,30\nB,10\nB,12\nB,14\nB,16\n");
    let (code, o, e) = entropy(&d, &["boxchart", "t.csv", "v", "--by", "g", "--to", "b.svg"]);
    assert_eq!(code, 0, "{o}{e}");
    assert!(o.contains("A: median 5, quartiles 3 and 7, whiskers 1 to 8, 1 outlier.") && o.contains("B: median 13, quartiles 11.5 and 14.5, whiskers 10 to 16, 0 outliers."), "{o}");
    let svg = read(&d, "b.svg");
    let y = ticks(&svg, "end");
    let boxes = lines(&svg, "<rect x=");
    assert_eq!(boxes.len(), 2, "{svg}");
    for (b, (low, high)) in boxes.iter().zip([(3., 7.), (11.5, 14.5)]) {
        near(value(&y, attr(b, "y")), high, 0.01, "top of a box");
        near(value(&y, attr(b, "y") + attr(b, "height")), low, 0.01, "foot of a box");
    }
    let dots = lines(&svg, "<circle");
    assert_eq!(dots.len(), 1);
    near(value(&y, attr(&dots[0], "cy")), 30., 0.01, "the outlier");
    assert!(svg.contains(">A<") && svg.contains(">B<") && svg.contains(">g<"), "{svg}");
}

/// 3.1 mA is over 2000 uA and 3.1 is under it. With a limit neither chart is drawn, as `entropy hist` judges nothing then. Without a
/// limit the chart is drawn with a note, and the same rows in one unit are drawn with the limit.
#[test]
fn rows_in_two_units_are_not_drawn_with_a_limit() {
    let d = folder("charts-units");
    put(&d, "two.csv", "board,Iq,Iq_unit\n1,900,uA\n2,3.1,mA\n3,850,uA\n");
    put(&d, "one.csv", "board,Iq,Iq_unit\n1,900,uA\n2,910,uA\n3,850,uA\n");
    for chart in ["histchart", "boxchart"] {
        for limit in ["--lsl", "--usl"] {
            let (code, o, e) = entropy(&d, &[chart, "two.csv", "Iq", limit, "2000", "--to", "no.svg", "--png", "no.png"]);
            assert_eq!(code, 5, "{chart} {limit}: {o}{e}");
            assert!(o.contains("Not checked: Iq is not in one unit: the column Iq_unit gives") && !o.contains("Wrote"), "{chart} {limit}: {o}");
            assert!(!d.join("no.svg").exists() && !d.join("no.png").exists(), "{chart} {limit}");
        }
        let to = format!("{chart}-two.svg");
        let (code, o, e) = entropy(&d, &[chart, "two.csv", "Iq", "--to", &to]);
        assert!(code == 0 && o.contains("note: Iq is not in one unit") && d.join(&to).exists(), "{chart}: {code} {o}{e}");
        let to = format!("{chart}-one.svg");
        let (code, o, e) = entropy(&d, &[chart, "one.csv", "Iq", "--usl", "2000", "--to", &to]);
        assert!(code == 0 && o.contains("Dashed: the upper limit 2000.") && d.join(&to).exists(), "{chart}: {code} {o}{e}");
    }
}

/// The left axis is for a (10 20 30), the right one for b (1000 3000 2000).
#[test]
fn a_second_y_axis_has_a_scale_of_its_own() {
    let d = folder("charts-right");
    put(&d, "t.csv", "x,a,b\n1,10,1000\n2,20,3000\n3,30,2000\n");
    let (code, o, e) = entropy(&d, &["figure", "t.csv", "x", "a", "--right", "b", "--line", "--title", "Two", "--to", "f.svg", "--png", "f.png"]);
    assert_eq!(code, 0, "{o}{e}");
    let svg = read(&d, "f.svg");
    assert!(svg.contains(">a, left axis<") && svg.contains(">b, right axis<") && svg.contains(">Two<"), "{svg}");
    let (left, right) = (ticks(&svg, "end"), ticks(&svg, "start"));
    assert!(left.len() >= 3 && right.len() >= 3, "{left:?} {right:?}");
    // The first circle of each column is its sign in the key.
    let dots: Vec<f64> = lines(&svg, "<circle").iter().map(|l| attr(l, "cy")).collect();
    assert_eq!(dots.len(), 8);
    for (y, want) in dots[1..4].iter().zip([10., 20., 30.]) {
        near(value(&left, *y), want, 0.05, "left");
    }
    for (y, want) in dots[5..8].iter().zip([1000., 3000., 2000.]) {
        near(value(&right, *y), want, 5., "right");
    }
    png_size(&d, "f.png");
    // With means it is refused, and a second file that is there stops both.
    assert_eq!(entropy(&d, &["figure", "t.csv", "x", "a", "--right", "b", "--mean", "sd", "--to", "m.svg"]).0, 2);
    assert_eq!(entropy(&d, &["figure", "t.csv", "x", "a", "--to", "n.svg", "--png", "f.png"]).0, 2);
    assert!(!d.join("m.svg").exists() && !d.join("n.svg").exists());
}

#[test]
fn the_shipped_example_draws() {
    let d = folder("charts-example");
    let file = example("charts/run.csv");
    for (args, to) in [(&["histchart", &file, "diameter"][..], "h.png"), (&["boxchart", &file, "diameter", "--by", "line"][..], "b.png"), (&["figure", &file, "time", "force", "--right", "temp"][..], "f.png")] {
        let (code, o, e) = entropy(&d, &[args, &["--to", to]].concat());
        assert_eq!(code, 0, "{o}{e}");
        png_size(&d, to);
    }
}
