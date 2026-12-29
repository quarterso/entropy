//! The kinds of models, and how each learns.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::tree::{Grow, Steps, Tree, grow};
use crate::{Dice, Grid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// The mean, or the class that is there most often. What every other one has to beat.
    Plain,
    Line,
    Tree,
    Forest,
    Boosted,
    Net,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    Number,
    Class(usize),
}

impl Aim {
    fn many(self) -> usize {
        match self { Aim::Number => 1, Aim::Class(k) => k }
    }
}

impl Kind {
    pub(crate) fn all(_: Aim) -> Vec<Kind> {
        vec![Kind::Plain, Kind::Line, Kind::Tree, Kind::Forest, Kind::Boosted, Kind::Net]
    }

    pub fn name(self) -> &'static str {
        match self { Kind::Plain => "Baseline", Kind::Line => "Linear model", Kind::Tree => "Decision tree", Kind::Forest => "Random forest", Kind::Boosted => "Boosted trees", Kind::Net => "Small neural network" }
    }

    pub fn about(self) -> &'static str {
        match self {
            Kind::Plain => "Always predicts the mean, or the most common class. A useful model has to be better than this",
            Kind::Line => "One weight for each column. Easy to check, and very small",
            Kind::Tree => "A sequence of yes or no decisions. Easy to read",
            Kind::Forest => "The mean of many decision trees. Works well without tuning",
            Kind::Boosted => "Each tree corrects the errors of the trees before it. Often the best for tables",
            Kind::Net => "Two small layers. Good for smooth relations, but needs more rows",
        }
    }

    /// The word for a command line.
    pub fn word(self) -> &'static str {
        match self { Kind::Plain => "plain", Kind::Line => "line", Kind::Tree => "tree", Kind::Forest => "forest", Kind::Boosted => "boosted", Kind::Net => "net" }
    }

    pub fn of(word: &str) -> Option<Kind> {
        Kind::all(Aim::Number).into_iter().find(|k| k.word() == word)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// For each output: a weight for each input, and one that always counts.
    pub w: Vec<f64>,
    pub inputs: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Made {
    Plain(f64),
    /// `w` as in a layer.
    Line { mean: Vec<f64>, wide: Vec<f64>, out: Layer, classes: bool },
    /// The sum of what the trees say, on top of `start`, or their mean.
    Trees { start: Vec<f64>, trees: Vec<Tree>, mean: bool, classes: bool },
    Net { mean: Vec<f64>, wide: Vec<f64>, layers: Vec<Layer>, up: f64, by: f64, classes: bool },
}

/// How far from its mean an input of a net counts. Beyond, nobody knows what a net says.
pub const FAR: f64 = 8.;

/// The first of the largest.
pub fn largest(v: &[f64]) -> usize {
    v.iter().enumerate().fold((0, f64::NEG_INFINITY), |b, (i, x)| if *x > b.1 { (i, *x) } else { b }).0
}

impl Layer {
    fn new(inputs: usize, outputs: usize, dice: &mut Dice) -> Layer {
        let size = (6. / (inputs + outputs) as f64).sqrt();
        Layer { w: (0..outputs * (inputs + 1)).map(|i| if i % (inputs + 1) == inputs { 0. } else { (dice.part() * 2. - 1.) * size }).collect(), inputs }
    }
    fn outputs(&self) -> usize {
        self.w.len() / (self.inputs + 1)
    }
    fn go(&self, x: &[f64], out: &mut Vec<f64>) {
        out.clear();
        out.extend(self.w.chunks_exact(self.inputs + 1).map(|w| w[self.inputs] + x.iter().zip(w).map(|(a, b)| a * b).sum::<f64>()));
    }
}

impl Made {
    fn out(&self, row: &[f64], x: &mut Vec<f64>, y: &mut Vec<f64>) {
        match self {
            Made::Plain(v) => { y.clear(); y.push(*v) }
            Made::Line { mean, wide, out, .. } => {
                x.clear();
                x.extend(row.iter().zip(mean).zip(wide).map(|((r, m), w)| (r - m) / w));
                out.go(x, y);
            }
            Made::Trees { start, trees, mean, .. } => {
                y.clear();
                y.extend(start);
                for t in trees {
                    let l = t.leaf(row);
                    match t.of { Some(k) => y[k as usize] += t.leaves[l], None => { let m = y.len(); y.iter_mut().zip(&t.leaves[l * m..]).for_each(|(a, b)| *a += b) } }
                }
                if *mean { let n = trees.len().max(1) as f64; y.iter_mut().for_each(|v| *v /= n) }
            }
            Made::Net { mean, wide, layers, up, by, .. } => {
                x.clear();
                x.extend(row.iter().zip(mean).zip(wide).map(|((r, m), w)| ((r - m) / w).clamp(-FAR, FAR)));
                for (i, l) in layers.iter().enumerate() {
                    l.go(x, y);
                    if i + 1 < layers.len() { y.iter_mut().for_each(|v| *v = v.max(0.)) }
                    std::mem::swap(x, y);
                }
                std::mem::swap(x, y);
                if y.len() == 1 { y[0] = y[0] * by + up }
            }
        }
    }

    pub fn tell(&self, g: &Grid) -> Vec<f64> {
        let classes = matches!(self, Made::Line { classes: true, .. } | Made::Trees { classes: true, .. } | Made::Net { classes: true, .. });
        let (mut x, mut y) = (vec![], vec![]);
        (0..g.rows()).map(|r| { self.out(g.row(r), &mut x, &mut y); if classes { largest(&y) as f64 } else { y[0] } }).collect()
    }

    /// A file can be changed by anybody, so every place in it is looked at before it is used.
    pub fn whole(&self, cells: usize, classes: usize) -> Result<(), String> {
        let many = classes.max(1);
        let layer = |l: &Layer, inputs: usize| l.inputs == inputs && l.w.len() % (inputs + 1) == 0 && !l.w.is_empty() && l.w.iter().all(|x| x.is_finite());
        let sizes = |a: &[f64], b: &[f64]| a.len() == cells && b.len() == cells && b.iter().all(|x| *x > 0. && x.is_finite());
        let fine = match self {
            Made::Plain(v) => v.is_finite() && (classes == 0 || *v >= 0. && (*v as usize) < classes),
            Made::Line { mean, wide, out, classes: c } => sizes(mean, wide) && layer(out, cells) && out.outputs() == many && *c == (classes > 0),
            Made::Trees { start, trees, classes: c, .. } => start.len() == many && *c == (classes > 0) && trees.iter().all(|t| {
                let each = if t.of.is_some() { 1 } else { many };
                let leaves = t.leaves.len() / each;
                // Only forward, so no tree goes in a ring.
                let next = |from: usize, to: i32| if to < 0 { (-(to as i64)) as usize <= leaves } else { to as usize > from && (to as usize) < t.nodes.len() };
                leaves > 0 && t.leaves.len() % each == 0 && t.of.is_none_or(|k| (k as usize) < many) && t.nodes.iter().enumerate().all(|(i, n)| (n.cell as usize) < cells && next(i, n.left) && next(i, n.right))
            }),
            Made::Net { mean, wide, layers, classes: c, .. } => {
                let mut inputs = cells;
                sizes(mean, wide) && *c == (classes > 0) && !layers.is_empty() && layers.iter().all(|l| { let f = layer(l, inputs); inputs = if f { l.outputs() } else { 0 }; f }) && inputs == many
            }
        };
        if fine { Ok(()) } else { Err("the model in this file is damaged".into()) }
    }
}

/// What of a kind can be set. None: as it is set here for every table.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Settings {
    /// How many questions one behind the other a tree may ask.
    pub deep: Option<usize>,
    /// How many rows a leaf has at least.
    pub least: Option<usize>,
    /// How much of what each boosted tree says is taken.
    pub rate: Option<f64>,
    /// How strongly the weights of the linear model are held back.
    pub hold: Option<f64>,
}

impl Settings {
    /// The names that a kind takes.
    pub fn of(kind: Kind) -> &'static [&'static str] {
        match kind {
            Kind::Plain | Kind::Net => &[],
            Kind::Line => &["hold"],
            Kind::Tree | Kind::Forest => &["deep", "least"],
            Kind::Boosted => &["deep", "least", "rate"],
        }
    }

    pub fn text(&self) -> String {
        let mut s = vec![];
        if let Some(x) = self.deep { s.push(format!("deep={x}")) }
        if let Some(x) = self.least { s.push(format!("least={x}")) }
        if let Some(x) = self.rate { s.push(format!("rate={x}")) }
        if let Some(x) = self.hold { s.push(format!("hold={x}")) }
        if s.is_empty() { "as it comes".into() } else { s.join(" ") }
    }
}

pub fn train(kind: Kind, aim: Aim, g: &Grid, y: &[f64], seed: u64, stop: &AtomicBool) -> Made {
    train_with(kind, aim, g, y, seed, stop, &Settings::default())
}

pub fn train_with(kind: Kind, aim: Aim, g: &Grid, y: &[f64], seed: u64, stop: &AtomicBool, set: &Settings) -> Made {
    let n = g.rows();
    let mut dice = Dice::new(seed);
    let classes = aim != Aim::Number;
    let mean = y.iter().sum::<f64>() / n.max(1) as f64;
    let plain = match aim {
        Aim::Number => mean,
        Aim::Class(k) => { let mut c = vec![0f64; k]; y.iter().for_each(|v| c[*v as usize] += 1.); largest(&c) as f64 }
    };
    match kind {
        Kind::Plain => Made::Plain(plain),
        Kind::Line => line(aim, g, y, mean, stop, set.hold.unwrap_or(1e-3)),
        Kind::Tree | Kind::Forest => {
            let many = aim.many();
            let t: Vec<f64> = match aim { Aim::Number => y.to_vec(), Aim::Class(k) => y.iter().flat_map(|v| (0..k).map(move |c| if c == *v as usize { 1. } else { 0. })).collect() };
            let (s, h) = (Steps::new(g), vec![1.; n]);
            let one = kind == Kind::Tree;
            let mut o = if one { Grow { deep: 6, least: (n / 100).clamp(5, 200), some: g.wide, hold: 0. } } else { Grow { deep: 14, least: if classes { 2 } else { 4 }, some: if classes { (g.wide as f64).sqrt().ceil() as usize } else { g.wide.div_ceil(2) }.max(1), hold: 0. } };
            o.deep = set.deep.unwrap_or(o.deep);
            o.least = set.least.unwrap_or(o.least);
            let trees = (0..if one { 1 } else { 100 }).map_while(|_| {
                if stop.load(Ordering::Relaxed) { return None }
                let rows = if one { (0..n as u32).collect() } else { (0..n.min(20_000)).map(|_| dice.below(n) as u32).collect() };
                Some(grow(&s, &t, &h, many, rows, &o, None, &mut dice))
            }).collect();
            Made::Trees { start: vec![0.; many], trees, mean: true, classes }
        }
        Kind::Boosted => boosted(aim, g, y, mean, &mut dice, stop, set),
        Kind::Net => net(aim, g, y, mean, &mut dice, stop),
    }
}

/// The mean and the spread of each cell. One that is always the same has none, and is not divided by it.
fn scale(g: &Grid) -> (Vec<f64>, Vec<f64>) {
    let n = g.rows().max(1) as f64;
    let mean: Vec<f64> = (0..g.wide).map(|c| (0..g.rows()).map(|r| g.row(r)[c]).sum::<f64>() / n).collect();
    let wide = (0..g.wide).map(|c| { let s = ((0..g.rows()).map(|r| (g.row(r)[c] - mean[c]).powi(2)).sum::<f64>() / n).sqrt(); if s > 1e-12 * mean[c].abs().max(1e-30) && s.is_finite() { s } else { 1. } }).collect();
    (mean, wide)
}

fn scaled(g: &Grid, mean: &[f64], wide: &[f64]) -> Grid {
    let mut cells = g.cells.clone();
    cells.chunks_exact_mut(g.wide.max(1)).for_each(|r| r.iter_mut().zip(mean).zip(wide).for_each(|((x, m), w)| *x = (*x - m) / w));
    Grid { wide: g.wide, cells }
}

fn softmax(v: &mut [f64]) {
    let most = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    v.iter_mut().for_each(|x| *x = (*x - most).exp());
    let sum: f64 = v.iter().sum();
    v.iter_mut().for_each(|x| *x /= sum);
}

fn line(aim: Aim, g: &Grid, y: &[f64], middle: f64, stop: &AtomicBool, hold: f64) -> Made {
    let (mean, wide) = scale(g);
    let z = scaled(g, &mean, &wide);
    let (n, d) = (z.rows(), z.wide);
    let Aim::Class(k) = aim else {
        // (ZᵀZ + a little) w = Zᵀy. The little keeps columns that say the same from running away.
        let (mut a, mut b) = (vec![0f64; d * d], vec![0f64; d]);
        for (r, t) in (0..n).map(|r| (z.row(r), y[r] - middle)) {
            for i in 0..d {
                b[i] += r[i] * t;
                for j in 0..=i { a[i * d + j] += r[i] * r[j] }
            }
        }
        (0..d).for_each(|i| a[i * d + i] += hold * n as f64);
        let mut w = solve(a, b, d);
        w.push(middle);
        return Made::Line { mean, wide, out: Layer { w, inputs: d }, classes: false };
    };
    let mut out = Layer { w: vec![0.; k * (d + 1)], inputs: d };
    let mut step = Adam::new(out.w.len(), 0.1);
    let mut p = vec![];
    for _ in 0..300 {
        if stop.load(Ordering::Relaxed) { break }
        let mut s: Vec<f64> = out.w.iter().enumerate().map(|(i, w)| if i % (d + 1) == d { 0. } else { w * hold }).collect();
        for r in 0..n {
            let x = z.row(r);
            out.go(x, &mut p);
            softmax(&mut p);
            p[y[r] as usize] -= 1.;
            for (c, e) in p.iter().enumerate() {
                let s = &mut s[c * (d + 1)..][..d + 1];
                let e = e / n as f64;
                x.iter().zip(s.iter_mut()).for_each(|(x, s)| *s += e * x);
                s[d] += e;
            }
        }
        step.take(&mut out.w, &s);
    }
    Made::Line { mean, wide, out, classes: true }
}

/// For a matrix of which the lower half is given.
fn solve(mut a: Vec<f64>, mut b: Vec<f64>, d: usize) -> Vec<f64> {
    for i in 0..d {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| a[i * d + k] * a[j * d + k]).sum();
            let x = a[i * d + j] - s;
            a[i * d + j] = if i == j { x.max(1e-300).sqrt() } else { x / a[j * d + j] };
        }
    }
    for i in 0..d {
        let s: f64 = (0..i).map(|k| a[i * d + k] * b[k]).sum();
        b[i] = (b[i] - s) / a[i * d + i];
    }
    for i in (0..d).rev() {
        let s: f64 = (i + 1..d).map(|k| a[k * d + i] * b[k]).sum();
        b[i] = (b[i] - s) / a[i * d + i];
    }
    b.iter().map(|x| if x.is_finite() { *x } else { 0. }).collect()
}

/// Some rows are kept back, and show when to stop.
fn keep_back(n: usize, dice: &mut Dice) -> (Vec<u32>, Vec<u32>) {
    let mut v: Vec<u32> = (0..n as u32).collect();
    dice.shuffle(&mut v);
    let back = v.split_off(n - n / 8);
    (v, back)
}

fn boosted(aim: Aim, g: &Grid, y: &[f64], mean: f64, dice: &mut Dice, stop: &AtomicBool, set: &Settings) -> Made {
    let rate = set.rate.unwrap_or(0.08);
    let (n, many) = (g.rows(), aim.many());
    let s = Steps::new(g);
    let start: Vec<f64> = match aim {
        Aim::Number => vec![mean],
        Aim::Class(k) => { let mut c = vec![1f64; k]; y.iter().for_each(|v| c[*v as usize] += 1.); c.iter().map(|x| (x / (n + k) as f64).ln()).collect() }
    };
    let (learn, back) = keep_back(n, dice);
    let o = Grow { deep: set.deep.unwrap_or(5), least: set.least.unwrap_or((n / 500).clamp(5, 50)), some: g.wide, hold: 1. };
    let mut now: Vec<f64> = (0..n).flat_map(|_| start.iter().copied()).collect();
    let (mut trees, mut best, mut kept): (Vec<Tree>, f64, usize) = (vec![], f64::INFINITY, 0);
    let (mut a, mut h) = (vec![0f64; n], vec![1f64; n]);
    for round in 0..400 {
        if stop.load(Ordering::Relaxed) { break }
        // All classes of one round learn from the same state.
        let before = if many > 1 { now.clone() } else { vec![] };
        let some: Vec<u32> = learn.iter().copied().filter(|_| dice.part() < 0.8).collect();
        for c in 0..many {
            match aim {
                Aim::Number => (0..n).for_each(|r| a[r] = y[r] - now[r]),
                Aim::Class(k) => {
                    let mut p = vec![0f64; k];
                    for r in 0..n {
                        p.copy_from_slice(&before[r * k..(r + 1) * k]);
                        softmax(&mut p);
                        a[r] = if y[r] as usize == c { 1. } else { 0. } - p[c];
                        h[r] = (p[c] * (1. - p[c])).max(1e-6);
                    }
                }
            }
            let mut t = grow(&s, &a, &h, 1, some.clone(), &o, Some(c as u32), dice);
            t.leaves.iter_mut().for_each(|v| *v = v.clamp(-1e12, 1e12) * rate);
            (0..n).for_each(|r| now[r * many + c] += t.leaves[t.leaf(g.row(r))]);
            trees.push(t);
        }
        let off: f64 = back.iter().map(|r| {
            let r = *r as usize;
            match aim { Aim::Number => (y[r] - now[r]).powi(2), Aim::Class(k) => { let mut p = now[r * k..(r + 1) * k].to_vec(); softmax(&mut p); -p[y[r] as usize].max(1e-12).ln() } }
        }).sum();
        if off < best * 0.9999 { (best, kept) = (off, round + 1) } else if round + 1 - kept > 25 { break }
    }
    trees.truncate(kept.max(1) * many);
    Made::Trees { start, trees, mean: false, classes: aim != Aim::Number }
}

/// Steps that fit their size to each weight.
struct Adam {
    m: Vec<f64>,
    v: Vec<f64>,
    n: i32,
    rate: f64,
}

impl Adam {
    fn new(n: usize, rate: f64) -> Adam {
        Adam { m: vec![0.; n], v: vec![0.; n], n: 0, rate }
    }
    fn take(&mut self, w: &mut [f64], g: &[f64]) {
        self.n += 1;
        let (a, b) = (1. - 0.9f64.powi(self.n), 1. - 0.999f64.powi(self.n));
        for i in 0..w.len() {
            self.m[i] = 0.9 * self.m[i] + 0.1 * g[i];
            self.v[i] = 0.999 * self.v[i] + 0.001 * g[i] * g[i];
            w[i] -= self.rate * (self.m[i] / a) / ((self.v[i] / b).sqrt() + 1e-8);
        }
    }
}

fn net(aim: Aim, g: &Grid, y: &[f64], mean: f64, dice: &mut Dice, stop: &AtomicBool) -> Made {
    let (at, wide) = scale(g);
    let mut z = scaled(g, &at, &wide);
    z.cells.iter_mut().for_each(|x| *x = x.clamp(-FAR, FAR));
    let n = z.rows();
    let by = (y.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n.max(1) as f64).sqrt().max(1e-300);
    let (learn, back) = keep_back(n, dice);
    let mut order = learn;
    let mut layers = vec![Layer::new(z.wide, 32, dice), Layer::new(32, 16, dice), Layer::new(16, aim.many(), dice)];
    let mut steps: Vec<Adam> = layers.iter().map(|l| Adam::new(l.w.len(), 3e-3)).collect();
    let mut best = (f64::INFINITY, layers.clone(), 0usize);
    // What goes wrong at the end, and how bad it is.
    let wrong = |out: &mut Vec<f64>, r: usize| match aim {
        Aim::Number => { let e = out[0] - (y[r] - mean) / by; out[0] = e; e * e }
        Aim::Class(_) => { softmax(out); let l = -out[y[r] as usize].max(1e-12).ln(); out[y[r] as usize] -= 1.; l }
    };
    let rounds = (1_500_000 / n.max(1)).clamp(8, 300);
    let mut x: Vec<Vec<f64>> = vec![vec![]; 4];
    let batch = 32.min(order.len().max(1));
    for round in 0..rounds {
        if stop.load(Ordering::Relaxed) { break }
        dice.shuffle(&mut order);
        for some in order.chunks(batch) {
            let mut g: Vec<Vec<f64>> = layers.iter().map(|l| l.w.iter().map(|w| w * 1e-5).collect()).collect();
            for r in some {
                let r = *r as usize;
                x[0].clear();
                x[0].extend_from_slice(z.row(r));
                for (i, l) in layers.iter().enumerate() {
                    let (a, b) = x.split_at_mut(i + 1);
                    l.go(&a[i], &mut b[0]);
                    if i + 1 < layers.len() { b[0].iter_mut().for_each(|v| *v = v.max(0.)) }
                }
                let mut e = x[3].clone();
                wrong(&mut e, r);
                for (i, l) in layers.iter().enumerate().rev() {
                    let mut before = vec![0f64; l.inputs];
                    for (o, e) in e.iter().enumerate().filter(|e| *e.1 != 0.) {
                        let (w, g) = (&l.w[o * (l.inputs + 1)..][..l.inputs + 1], &mut g[i][o * (l.inputs + 1)..][..l.inputs + 1]);
                        let e1 = e / some.len() as f64;
                        for k in 0..l.inputs { g[k] += e1 * x[i][k]; before[k] += e * w[k] }
                        g[l.inputs] += e1;
                    }
                    // Where the layer before was cut off at 0, nothing goes back.
                    if i > 0 { before.iter_mut().zip(&x[i]).for_each(|(b, x)| if *x <= 0. { *b = 0. }) }
                    e = before;
                }
            }
            layers.iter_mut().zip(&mut steps).zip(&g).for_each(|((l, s), g)| s.take(&mut l.w, g));
        }
        let m = Made::Net { mean: vec![0.; z.wide], wide: vec![1.; z.wide], layers: layers.clone(), up: 0., by: 1., classes: false };
        let (mut a, mut b) = (vec![], vec![]);
        let off: f64 = back.iter().map(|r| { m.out(z.row(*r as usize), &mut a, &mut b); wrong(&mut b, *r as usize) }).sum();
        if off < best.0 * 0.999 { best = (off, layers.clone(), round) } else if round - best.2 > 20 { break }
    }
    Made::Net { mean: at, wide, layers: best.1, up: mean, by, classes: aim != Aim::Number }
}
