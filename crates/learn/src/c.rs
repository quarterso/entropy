//! A model as C: one header that a board can take as it is.

use std::fmt::Write;

use crate::kinds::{FAR, Made};
use crate::{Input, Model};

/// A name that C takes. Two that become the same get a number.
fn name(s: &str, taken: &mut Vec<String>) -> String {
    let mut o: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect::<String>().split('_').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_");
    if o.is_empty() || o.starts_with(|c: char| c.is_ascii_digit()) { o.insert(0, 'x') }
    const OWN: &[&str] = &["auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while", "bool", "class", "new", "this"];
    if OWN.contains(&o.as_str()) { o.push('_') }
    let mut out = o.clone();
    let mut n = 2;
    while taken.contains(&out) { out = format!("{o}_{n}"); n += 1 }
    taken.push(out.clone());
    out
}

fn number(v: f64) -> String {
    let v = v.clamp(-3e38, 3e38) as f32;
    let s = format!("{v:?}");
    if s.contains(['.', 'e']) { format!("{s}f") } else { format!("{s}.0f") }
}

/// The largest float that is `v` or less. A cut is written so: then every float is on the same side of it in C as
/// in the model. The nearest float can be the next value above the cut, which would then go left.
fn below(v: f64) -> f64 {
    let f = v.clamp(-3e38, 3e38) as f32;
    f64::from(if f64::from(f) > v { f.next_down() } else { f })
}

/// Numbers in lines that can be read.
fn list(v: impl Iterator<Item = String>) -> String {
    let mut out = String::new();
    let mut long = 0;
    for x in v {
        if long + x.len() > 100 { out.push_str("\n    "); long = 0 }
        long += x.len() + 2;
        let _ = write!(out, "{x}, ");
    }
    out
}

fn whole(v: &[i64]) -> (&'static str, usize) {
    if v.iter().all(|x| i16::try_from(*x).is_ok()) { ("int16_t", 2) } else { ("int32_t", 4) }
}

pub fn write(m: &Model, title: &str) -> String {
    let n = name(title, &mut vec![]);
    let up = n.to_uppercase();
    let mut o = String::new();
    let mut fields = vec![];
    let fields: Vec<String> = m.inputs.iter().map(|i| name(i.name(), &mut fields)).collect();
    let mut room = 0;
    let mut body = String::new();
    let cells: usize = m.inputs.iter().map(Input::wide).sum();
    let mut floats = |o: &mut String, what: &str, v: &[f64]| { room += v.len() * 4; let _ = writeln!(o, "static const float {n}_{what}[{}] = {{\n    {}\n}};", v.len(), list(v.iter().map(|x| number(*x)))); };
    let many = m.classes.len().max(1);
    let answer = if m.classes.is_empty() { "    return y[0];\n".to_string() } else { format!("    int best = 0;\n    for (int i = 1; i < {many}; i++) if (y[i] > y[best]) best = i;\n    return best;\n") };
    match &m.made {
        Made::Plain(v) => body.push_str(&if m.classes.is_empty() { format!("    (void)in;\n    return {};\n", number(*v)) } else { format!("    (void)in;\n    return {};\n", *v as usize) }),
        Made::Line { mean, wide, out, .. } => {
            floats(&mut o, "mean", mean);
            floats(&mut o, "wide", wide);
            floats(&mut o, "weight", &out.w);
            let _ = write!(body, "    float x[{cells}], y[{many}];\n    {n}_cells(in, x);\n    for (int i = 0; i < {many}; i++) {{\n        const float *w = {n}_weight + i * {};\n        y[i] = w[{cells}];\n        for (int k = 0; k < {cells}; k++) y[i] += w[k] * (x[k] - {n}_mean[k]) / {n}_wide[k];\n    }}\n{answer}", cells + 1);
        }
        Made::Net { mean, wide, layers, up: add, by, .. } => {
            floats(&mut o, "mean", mean);
            floats(&mut o, "wide", wide);
            for (i, l) in layers.iter().enumerate() { floats(&mut o, &format!("layer{i}"), &l.w) }
            let size = layers.iter().map(|l| l.w.len() / (l.inputs + 1)).chain([cells]).max().unwrap_or(1);
            let far = number(FAR);
            let _ = write!(body, "    static const float *const layers[{0}] = {{ {1} }};\n    static const int sizes[{2}] = {{ {cells}, {3} }};\n    float x[{size}], y[{size}];\n    {n}_cells(in, x);\n    for (int k = 0; k < {cells}; k++) {{\n        x[k] = (x[k] - {n}_mean[k]) / {n}_wide[k];\n        if (x[k] > {far}) x[k] = {far};\n        if (x[k] < -{far}) x[k] = -{far};\n    }}\n    for (int l = 0; l < {0}; l++) {{\n        const float *w = layers[l];\n        for (int i = 0; i < sizes[l + 1]; i++, w += sizes[l] + 1) {{\n            y[i] = w[sizes[l]];\n            for (int k = 0; k < sizes[l]; k++) y[i] += w[k] * x[k];\n        }}\n        if (l + 1 < {0}) for (int i = 0; i < sizes[l + 1]; i++) x[i] = y[i] > 0.0f ? y[i] : 0.0f;\n    }}\n", layers.len(), layers.iter().enumerate().map(|(i, _)| format!("{n}_layer{i}")).collect::<Vec<_>>().join(", "), layers.len() + 1, layers.iter().map(|l| (l.w.len() / (l.inputs + 1)).to_string()).collect::<Vec<_>>().join(", "));
            body.push_str(&if m.classes.is_empty() { format!("    return y[0] * {} + {};\n", number(*by), number(*add)) } else { answer });
        }
        Made::Trees { start, trees, mean, .. } => {
            let (mut cell, mut cut, mut left, mut right, mut root, mut of, mut leaves) = (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
            for t in trees {
                let each = if t.of.is_some() { 1 } else { many };
                // Leaves of all trees stand in one row, so their places move on.
                let (nodes, before) = (cut.len() as i64, leaves.len() as i64);
                let go = |x: i32| if x >= 0 { i64::from(x) + nodes } else { -(before + (i64::from(-x) - 1) * each as i64) - 1 };
                root.push(if t.nodes.is_empty() { -before - 1 } else { nodes });
                of.push(t.of.map_or(-1, i64::from));
                for x in &t.nodes { cell.push(i64::from(x.cell)); cut.push(x.cut); left.push(go(x.left)); right.push(go(x.right)) }
                leaves.extend(&t.leaves);
            }
            if cut.is_empty() { cell.push(0); cut.push(0.); left.push(-1); right.push(-1) }
            let mut places = 0;
            for (what, v) in [("cell", &cell), ("left", &left), ("right", &right), ("root", &root), ("of", &of)] {
                let (kind, size) = whole(v);
                places += v.len() * size;
                let _ = writeln!(o, "static const {kind} {n}_{what}[{}] = {{\n    {}\n}};", v.len(), list(v.iter().map(|x| x.to_string())));
            }
            floats(&mut o, "cut", &cut.iter().map(|c| below(*c)).collect::<Vec<_>>());
            floats(&mut o, "leaf", &leaves);
            room += places;
            let _ = write!(body, "    float x[{cells}], y[{many}] = {{ {} }};\n    {n}_cells(in, x);\n    for (int t = 0; t < {}; t++) {{\n        long at = {n}_root[t];\n        while (at >= 0) at = x[{n}_cell[at]] <= {n}_cut[at] ? {n}_left[at] : {n}_right[at];\n        at = -at - 1;\n        if ({n}_of[t] >= 0) y[{n}_of[t]] += {n}_leaf[at];\n        else for (int i = 0; i < {many}; i++) y[i] += {n}_leaf[at + i];\n    }}\n{}{answer}", start.iter().map(|x| number(*x)).collect::<Vec<_>>().join(", "), trees.len(), if *mean { format!("    for (int i = 0; i < {many}; i++) y[i] /= {};\n", number(trees.len() as f64)) } else { String::new() });
        }
    }
    let uses = !matches!(m.made, Made::Plain(_));
    let mut head = String::new();
    let score = if m.classes.is_empty() { format!("a mean absolute error of {}", number(m.score.off).trim_end_matches('f')) } else { format!("{:.1} % correct rows", m.score.good * 100.) };
    let safe = |s: &str| s.replace("*/", "* /").replace(['\n', '\r'], " ");
    let _ = write!(head, "/* {} from {}. Made by Entropy.\n *\n * {}, trained on {} rows. Test on rows not used for training: {score}.\n * It is valid only within the range of the training data.\n * It needs about {} bytes of flash, no heap memory and no library.\n */\n#ifndef {up}_H\n#define {up}_H\n\n#include <stdint.h>\n\n", safe(&m.target), safe(&m.inputs.iter().map(Input::name).collect::<Vec<_>>().join(", ")), m.kind.name(), m.rows, room);
    let mut names = vec![];
    for (i, f) in m.inputs.iter().zip(&fields) {
        if let Input::Words { words, .. } = i {
            let _ = writeln!(head, "enum {{ {} }};", words.iter().enumerate().map(|(k, w)| format!("{} = {k}", name(&format!("{n} {f} {w}"), &mut names).to_uppercase())).collect::<Vec<_>>().join(", "));
        }
    }
    if !m.classes.is_empty() {
        let _ = writeln!(head, "/* Possible results. */\nenum {{ {} }};", m.classes.iter().enumerate().map(|(k, w)| format!("{} = {k}", name(&format!("{n} is {w}"), &mut names).to_uppercase())).collect::<Vec<_>>().join(", "));
    }
    let _ = writeln!(head, "\ntypedef struct {{");
    for (i, f) in m.inputs.iter().zip(&fields) {
        let _ = match i {
            Input::Number { name, least, most, .. } => writeln!(head, "    float {f}; /* {}: training range {} to {}. NAN if there is no value. */", safe(name), number(*least).trim_end_matches('f'), number(*most).trim_end_matches('f')),
            Input::Words { name, .. } => writeln!(head, "    int {f}; /* {}: one of the values above, or -1 for any different value. */", safe(name)),
        };
    }
    let _ = writeln!(head, "}} {n}_input;\n");
    let mut fill = String::new();
    if uses {
        let _ = writeln!(fill, "static inline void {n}_cells(const {n}_input *in, float *x) {{\n    for (int i = 0; i < {cells}; i++) x[i] = 0.0f;");
        let mut at = 0;
        for (i, f) in m.inputs.iter().zip(&fields) {
            let _ = match i {
                // Only a number that is none, or without end, leaves something when it is taken from itself. Both count
                // as none, as they do where the model is used in Entropy.
                Input::Number { middle, gaps, .. } => writeln!(fill, "    x[{at}] = in->{f} - in->{f} == 0.0f ? in->{f} : {};{}", number(*middle), if *gaps { format!("\n    x[{}] = in->{f} - in->{f} == 0.0f ? 0.0f : 1.0f;", at + 1) } else { String::new() }),
                Input::Words { words, .. } => writeln!(fill, "    if (in->{f} >= 0 && in->{f} < {}) x[{at} + in->{f}] = 1.0f;", words.len()),
            };
            at += i.wide();
        }
        fill.push_str("}\n\n");
    }
    format!("{head}{o}\n{fill}static inline {} {n}_predict(const {n}_input *in) {{\n{body}}}\n\n#endif\n", if m.classes.is_empty() { "float" } else { "int" })
}
