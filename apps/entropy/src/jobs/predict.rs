//! Prediction from a fitted curve, and the curve run backwards as a calibration curve (job 71). The interval is the 95 %
//! prediction interval of one new reading; backwards, it is every x at which that interval holds the reading.

use crate::cli::{fail, flags};
use crate::groups::t_for;
use crate::quality_cli::{num, open};
use crate::sheet::short;

struct Curve {
    logged: bool,
    mid: f64,
    wide: f64,
    b: Vec<f64>,
    inv: Vec<Vec<f64>>,
    t: f64,
    var: f64,
}

impl Curve {
    fn powers(&self, x: f64) -> Vec<f64> {
        let u = ((if self.logged { x.ln() } else { x }) - self.mid) / self.wide;
        (0..self.b.len()).map(|k| u.powi(k as i32)).collect()
    }
    fn at(&self, x: f64) -> f64 {
        self.powers(x).iter().zip(&self.b).map(|(u, b)| u * b).sum()
    }
    /// Half the width of the prediction interval at x.
    fn half(&self, x: f64) -> f64 {
        let z = self.powers(x);
        let lean: f64 = (0..z.len()).map(|i| (0..z.len()).map(|j| z[i] * self.inv[i][j] * z[j]).sum::<f64>()).sum();
        self.t * (self.var * (1. + lean)).sqrt()
    }
    /// The numbers of the curve in x itself (or in ln x), not in the centred and scaled one.
    fn plain(&self) -> Vec<f64> {
        let n = self.b.len();
        let choose = |k: usize, j: usize| (0..j).fold(1.0_f64, |c, i| c * (k - i) as f64 / (i + 1) as f64);
        (0..n).map(|j| (j..n).map(|k| self.b[k] / self.wide.powi(k as i32) * choose(k, j) * (-self.mid).powi((k - j) as i32)).sum::<f64>()).collect()
    }
}

/// The place between a and b where `f` changes from at most 0 to above it, or back.
fn edge(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let first = f(a) <= 0.;
    for _ in 0..100 {
        let m = a + (b - a) / 2.;
        if (f(m) <= 0.) == first { a = m } else { b = m }
    }
    a + (b - a) / 2.
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy predict FILE XCOLUMN YCOLUMN [--model line|parabola|cubic|log] (--at X | --reading Y)";
    let (set, plain) = flags(args, &["--model", "--at", "--reading"]);
    let [file, xname, yname] = plain.as_slice() else { fail(U) };
    let (at, reading) = (num(&set, "--at"), num(&set, "--reading"));
    if at.is_some() == reading.is_some() {
        fail(U);
    }
    let model = set.get("--model").copied().unwrap_or("line").to_lowercase();
    let (terms, logged, formula) = match model.as_str() {
        "line" => (2, false, "a + b x"),
        "parabola" => (3, false, "a + b x + c x^2"),
        "cubic" => (4, false, "a + b x + c x^2 + d x^3"),
        "log" => (2, true, "a + b ln x"),
        _ => fail("--model is line, parabola, cubic or log"),
    };
    let Some((s, ix)) = open(file, &[xname.as_str(), yname.as_str()]) else { return 5 };
    let Some(x) = super::all_numbers(&s, ix[0]) else { return 5 };
    let Some(y) = super::all_numbers(&s, ix[1]) else { return 5 };
    let (xn, yn) = (crate::quality_cli::label(&s.columns[ix[0]]), crate::quality_cli::label(&s.columns[ix[1]]));
    let n = x.len();
    if n < terms + 1 {
        println!("Not checked: {n} points. A {model} needs at least {}.", terms + 1);
        return 5;
    }
    if logged && (x.iter().any(|v| *v <= 0.) || at.is_some_and(|v| v <= 0.)) {
        println!("Not checked: the log model needs x above 0.");
        return 5;
    }
    if super::flat(&x) || super::flat(&y) {
        println!("Not checked: {} does not vary.", if super::flat(&x) { &xn } else { &yn });
        return 5;
    }
    let v: Vec<f64> = x.iter().map(|x| if logged { x.ln() } else { *x }).collect();
    let mid = v.iter().sum::<f64>() / n as f64;
    let wide = v.iter().fold(0., |w: f64, v| w.max((v - mid).abs()));
    let cols: Vec<Vec<f64>> = (0..terms).map(|k| v.iter().map(|v| ((v - mid) / wide).powi(k as i32)).collect()).collect();
    let Ok(fit) = super::lsq::solve(&cols, &y) else {
        println!("Not checked: too few different x values for a {model}.");
        return 5;
    };
    let df = (n - terms) as f64;
    let mut c = Curve { logged, mid, wide, b: fit.b, inv: fit.inv, t: t_for(0.05, df), var: 0. };
    let sse: f64 = x.iter().zip(&y).map(|(x, y)| (y - c.at(*x)).powi(2)).sum();
    let ym = y.iter().sum::<f64>() / n as f64;
    let sst: f64 = y.iter().map(|y| (y - ym).powi(2)).sum();
    c.var = sse / df;
    let exact = sse <= 1e-20 * sst;
    println!("{yn} = {formula}, x is {xn}: {}.", c.plain().iter().zip(["a", "b", "c", "d"]).map(|(v, k)| format!("{k} = {}", short(*v))).collect::<Vec<_>>().join(", "));
    println!("{n} points, residual standard deviation {}. Check that the residuals show no pattern (entropy fitcheck).", short(c.var.sqrt()));
    let lo = x.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if let Some(x0) = at {
        if x0 < lo || x0 > hi {
            println!("Not checked: x = {} is outside the data ({} to {}), and the fit is not used there.", short(x0), short(lo), short(hi));
            return 5;
        }
        let f = c.at(x0);
        if exact {
            println!("At x = {}: y = {}. No interval: the points lie exactly on the curve, so they give no measure of scatter.", short(x0), short(f));
            return 5;
        }
        println!("At x = {}: y = {}, 95 % prediction interval {} to {}", short(x0), short(f), short(f - c.half(x0)), short(f + c.half(x0)));
        return 0;
    }
    let y0 = reading.unwrap_or(0.);
    let steps = 4000;
    let mut grid: Vec<f64> = (0..=steps).map(|i| if i == steps { hi } else { lo + (hi - lo) * i as f64 / steps as f64 }).collect();
    let off = |x: f64| c.at(x) - y0;
    let mut roots: Vec<f64> = vec![];
    for w in grid.windows(2) {
        let (a, b) = (off(w[0]), off(w[1]));
        if a == 0. {
            roots.push(w[0]);
        } else if a * b < 0. {
            roots.push(edge(&off, w[0], w[1]));
        }
    }
    if off(hi) == 0. {
        roots.push(hi);
    }
    if roots.is_empty() {
        println!("Not checked: the curve does not reach {yn} = {} between x = {} and {}.", short(y0), short(lo), short(hi));
        return 5;
    }
    if roots.len() > 1 {
        println!("Not checked: the curve reaches {} at {} places (x = {}), so one reading does not give one x.", short(y0), roots.len(), roots.iter().map(|r| short(*r)).collect::<Vec<_>>().join(", "));
        return 5;
    }
    let x0 = roots[0];
    if exact {
        println!("Reading y = {}: x = {}. No interval: the points lie exactly on the curve, so they give no measure of scatter.", short(y0), short(x0));
        return 5;
    }
    let out = |x: f64| (c.at(x) - y0).abs() - c.half(x);
    grid.push(x0);
    grid.sort_by(f64::total_cmp);
    let inside: Vec<bool> = grid.iter().map(|x| out(*x) <= 0.).collect();
    let pieces = (0..grid.len()).filter(|i| inside[*i] && (*i == 0 || !inside[*i - 1])).count();
    if pieces != 1 {
        println!("Not checked: y = {} reads as x = {}, and other parts of the curve also come within the scatter of it.", short(y0), short(x0));
        return 5;
    }
    let first = inside.iter().position(|i| *i).unwrap_or(0);
    let last = inside.iter().rposition(|i| *i).unwrap_or(0);
    let low = (first > 0).then(|| edge(&out, grid[first - 1], grid[first]));
    let high = (last + 1 < grid.len()).then(|| edge(&out, grid[last], grid[last + 1]));
    let from = low.map_or_else(|| format!("{} or less (the data ends there)", short(lo)), short);
    let to = high.map_or_else(|| format!("{} or more (the data ends there)", short(hi)), short);
    println!("Reading y = {}: x = {}, 95 % interval {from} to {to}", short(y0), short(x0));
    if low.is_some() && high.is_some() { 0 } else { 5 }
}
