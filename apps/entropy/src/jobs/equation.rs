//! A curve from an equation that the engineer writes, such as a*exp(-x/b)+c, fitted by least squares (Levenberg-Marquardt)
//! with the standard errors of its numbers. x is the x column; every other name that is not a function is a number to find.

use crate::cli::{fail, flags};
use crate::quality_cli::{label, open};
use crate::sheet::short;

/// One step of the equation, worked from left to right on a stack of numbers.
#[derive(Debug, Clone)]
pub(super) enum Op {
    Number(f64),
    X,
    Unknown(usize),
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Neg,
    Call(fn(f64) -> f64),
}

#[derive(Debug)]
pub(super) struct Equation {
    ops: Vec<Op>,
    /// The names of the numbers to find, in the order in which they are first written.
    pub names: Vec<String>,
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    ops: Vec<Op>,
    names: Vec<String>,
    deep: usize,
}

fn function(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "exp" => f64::exp,
        "ln" => f64::ln,
        "log10" => f64::log10,
        "sqrt" => f64::sqrt,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "atan" => f64::atan,
        "tanh" => f64::tanh,
        "abs" => f64::abs,
        _ => return None,
    })
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn take(&mut self, c: u8) -> bool {
        let here = self.peek() == Some(c);
        if here {
            self.at += 1;
        }
        here
    }

    fn sum(&mut self) -> Result<(), String> {
        self.deep += 1;
        if self.deep > 60 {
            return Err("the equation is nested too deep".into());
        }
        self.product()?;
        loop {
            let op = if self.take(b'+') { Op::Add } else if self.take(b'-') { Op::Sub } else { break };
            self.product()?;
            self.ops.push(op);
        }
        self.deep -= 1;
        Ok(())
    }

    fn product(&mut self) -> Result<(), String> {
        self.signed()?;
        loop {
            let op = if self.take(b'*') { Op::Mul } else if self.take(b'/') { Op::Div } else { break };
            self.signed()?;
            self.ops.push(op);
        }
        Ok(())
    }

    /// -x^2 is -(x^2), and 2^-x is read as it is written.
    fn signed(&mut self) -> Result<(), String> {
        if self.take(b'-') {
            self.signed()?;
            self.ops.push(Op::Neg);
            return Ok(());
        }
        self.value()?;
        if self.take(b'^') {
            self.signed()?;
            self.ops.push(Op::Pow);
        }
        Ok(())
    }

    fn value(&mut self) -> Result<(), String> {
        let Some(c) = self.peek() else { return Err("the equation ends where a number or a name is expected".into()) };
        let start = self.at;
        if c == b'(' {
            self.at += 1;
            self.sum()?;
            return if self.take(b')') { Ok(()) } else { Err("a bracket is not closed".into()) };
        }
        if c.is_ascii_digit() || c == b'.' {
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.at += 1;
            }
            // 1e-3
            if matches!(self.text.get(self.at), Some(b'e' | b'E')) {
                let mut k = self.at + 1;
                if matches!(self.text.get(k), Some(b'+' | b'-')) {
                    k += 1;
                }
                if self.text.get(k).is_some_and(u8::is_ascii_digit) {
                    self.at = k;
                    while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
                        self.at += 1;
                    }
                }
            }
            let word = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
            let v: f64 = word.parse().map_err(|_| format!("\"{word}\" is no number"))?;
            self.ops.push(Op::Number(v));
            return Ok(());
        }
        if c.is_ascii_alphabetic() {
            while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                self.at += 1;
            }
            let word = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
            if let Some(f) = function(&word) {
                if !self.take(b'(') {
                    return Err(format!("{word} needs a bracket: {word}(x)"));
                }
                self.sum()?;
                if !self.take(b')') {
                    return Err("a bracket is not closed".into());
                }
                self.ops.push(Op::Call(f));
            } else if word == "x" {
                self.ops.push(Op::X);
            } else if word == "pi" {
                self.ops.push(Op::Number(std::f64::consts::PI));
            } else {
                let i = self.names.iter().position(|n| *n == word).unwrap_or_else(|| {
                    self.names.push(word);
                    self.names.len() - 1
                });
                self.ops.push(Op::Unknown(i));
            }
            return Ok(());
        }
        Err(format!("\"{}\" is not expected here", c as char))
    }
}

impl Equation {
    pub fn read(text: &str) -> Result<Equation, String> {
        let text = text.trim();
        let text = text.strip_prefix("y =").or_else(|| text.strip_prefix("y=")).unwrap_or(text);
        let mut r = Reader { text: text.as_bytes(), at: 0, ops: vec![], names: vec![], deep: 0 };
        r.sum()?;
        if r.peek().is_some() {
            return Err(format!("\"{}\" is left over. Write * between two things that are multiplied", String::from_utf8_lossy(&r.text[r.at..])));
        }
        Ok(Equation { ops: r.ops, names: r.names })
    }

    pub fn value(&self, p: &[f64], x: f64) -> f64 {
        let mut s: Vec<f64> = Vec::with_capacity(16);
        for op in &self.ops {
            let v = match op {
                Op::Number(v) => *v,
                Op::X => x,
                Op::Unknown(i) => p[*i],
                Op::Neg => -s.pop().unwrap_or(f64::NAN),
                Op::Call(f) => f(s.pop().unwrap_or(f64::NAN)),
                two => {
                    let (b, a) = (s.pop().unwrap_or(f64::NAN), s.pop().unwrap_or(f64::NAN));
                    match two {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div => a / b,
                        _ => a.powf(b),
                    }
                }
            };
            s.push(v);
        }
        s.pop().unwrap_or(f64::NAN)
    }
}

/// The inverse of a small matrix by Gauss and Jordan. None when it has none.
fn inverse(mut a: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut out: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect()).collect();
    for col in 0..n {
        let pivot = (col..n).max_by(|i, j| a[*i][col].abs().total_cmp(&a[*j][col].abs()))?;
        if !(a[pivot][col].abs() > 1e-12) {
            return None;
        }
        a.swap(col, pivot);
        out.swap(col, pivot);
        let d = a[col][col];
        a[col].iter_mut().for_each(|v| *v /= d);
        out[col].iter_mut().for_each(|v| *v /= d);
        for row in 0..n {
            if row != col {
                let f = a[row][col];
                for k in 0..n {
                    a[row][k] -= f * a[col][k];
                    out[row][k] -= f * out[col][k];
                }
            }
        }
    }
    Some(out)
}

#[derive(Debug)]
pub(super) struct Found {
    pub numbers: Vec<f64>,
    /// The standard error of each. None when the data do not settle the numbers one by one.
    pub errors: Option<Vec<f64>>,
    pub squares: f64,
    pub settled: bool,
}

/// J'J and J'r at `p`, scaled to a diagonal of ones, with the scales.
fn normal(e: &Equation, p: &[f64], x: &[f64], y: &[f64]) -> (Vec<Vec<f64>>, Vec<f64>, Vec<f64>) {
    let k = p.len();
    let (mut jj, mut jr) = (vec![vec![0.; k]; k], vec![0.; k]);
    let mut q = p.to_vec();
    for (x, y) in x.iter().zip(y) {
        let r = y - e.value(p, *x);
        let d: Vec<f64> = (0..k).map(|i| {
            let h = 1e-6 * p[i].abs().max(1e-4);
            q[i] = p[i] + h;
            let up = e.value(&q, *x);
            q[i] = p[i] - h;
            let down = e.value(&q, *x);
            q[i] = p[i];
            (up - down) / (2. * h)
        }).collect();
        for i in 0..k {
            jr[i] += d[i] * r;
            for j in 0..k {
                jj[i][j] += d[i] * d[j];
            }
        }
    }
    let scale: Vec<f64> = (0..k).map(|i| { let v: f64 = jj[i][i]; if v > 0. { v.sqrt() } else { 1. } }).collect();
    for i in 0..k {
        jr[i] /= scale[i];
        for j in 0..k {
            jj[i][j] /= scale[i] * scale[j];
        }
    }
    (jj, jr, scale)
}

pub(super) fn solve(e: &Equation, x: &[f64], y: &[f64], start: &[f64]) -> Option<Found> {
    let squares = |p: &[f64]| x.iter().zip(y).map(|(x, y)| (y - e.value(p, *x)).powi(2)).sum::<f64>();
    let mut p = start.to_vec();
    let mut s = squares(&p);
    if !s.is_finite() {
        return None;
    }
    let (mut damp, mut settled) = (1e-3_f64, false);
    for _ in 0..500 {
        let (jj, jr, scale) = normal(e, &p, x, y);
        let mut a = jj.clone();
        (0..a.len()).for_each(|i| a[i][i] += damp);
        let Some(inv) = inverse(a) else {
            damp *= 10.;
            continue;
        };
        let next: Vec<f64> = (0..p.len()).map(|i| p[i] + inv[i].iter().zip(&jr).map(|(a, b)| a * b).sum::<f64>() / scale[i]).collect();
        let t = squares(&next);
        if t.is_finite() && t <= s {
            let small = s - t <= 1e-12 * s.max(1e-30);
            (p, s, damp) = (next, t, (damp / 10.).max(1e-9));
            if small {
                settled = true;
                break;
            }
        } else {
            damp *= 10.;
            if damp > 1e12 {
                // No step in any direction makes it smaller.
                settled = true;
                break;
            }
        }
    }
    let (jj, _, scale) = normal(e, &p, x, y);
    let free = x.len().saturating_sub(p.len());
    let errors = inverse(jj).filter(|_| free > 0).map(|inv| (0..p.len()).map(|i| (inv[i][i].max(0.) * s / free as f64).sqrt() / scale[i]).collect());
    Some(Found { numbers: p, errors, squares: s, settled })
}

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy equation FILE XCOLUMN YCOLUMN --equation \"a*exp(-x/b)+c\" [--start a=1,b=2,c=0] [--to NEW.csv]";
    let (set, plain) = flags(args, &["--equation", "--start", "--to"]);
    let ([file, xc, yc], Some(text)) = (plain.as_slice(), set.get("--equation")) else { fail(U) };
    let to = set.get("--to").copied();
    crate::tidy_cli::free(to, file);
    let e = Equation::read(text).unwrap_or_else(|why| fail(&why));
    if e.names.is_empty() {
        fail("the equation has no number to find. Write a name for each, such as a*x+b");
    }
    let mut start = vec![1.; e.names.len()];
    for item in set.get("--start").copied().unwrap_or("").split(',').filter(|x| !x.trim().is_empty()) {
        let Some((name, v)) = item.split_once('=') else { fail("--start is written as a=1,b=2") };
        let Some(i) = e.names.iter().position(|n| n == name.trim()) else { fail(&format!("the equation has no {}", name.trim())) };
        start[i] = v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or_else(|| fail(&format!("{name} needs a number to start from")));
    }
    let Some((s, ix)) = open(file, &[xc.as_str(), yc.as_str()]) else { return 5 };
    let (Some(x), Some(y)) = (super::all_numbers(&s, ix[0]), super::all_numbers(&s, ix[1])) else { return 5 };
    if x.len() <= e.names.len() {
        println!("Not checked: {} points for {} numbers. More points than numbers are needed.", x.len(), e.names.len());
        return 5;
    }
    let Some(found) = solve(&e, &x, &y, &start) else {
        println!("Not checked: the equation has no value at the start for some x. Give other start values with --start.");
        return 5;
    };
    println!("{} = {text}, x = {}, {} points.", label(&s.columns[ix[1]]), label(&s.columns[ix[0]]), x.len());
    let t = crate::fit::t95((x.len() - e.names.len()) as f64);
    for (i, (name, v)) in e.names.iter().zip(&found.numbers).enumerate() {
        match &found.errors {
            Some(err) => println!("  {name} = {} ± {}", short(*v), short(err[i] * t)),
            None => println!("  {name} = {}", short(*v)),
        }
    }
    let mean = y.iter().sum::<f64>() / y.len() as f64;
    let all: f64 = y.iter().map(|v| (v - mean).powi(2)).sum();
    if all > 0. {
        println!("R² {:.5}. Residual standard deviation {}.", 1. - found.squares / all, short((found.squares / (x.len() - e.names.len()) as f64).sqrt()));
    }
    println!("±: approximate 95 % confidence interval, if the equation describes the data and the errors are independent, normal and of one size.");
    println!("The search starts at the given values and can stop at a curve that is not the best one. Look at the residuals, or start elsewhere.");
    let mut code = 0;
    if found.errors.is_none() {
        println!("Not checked: the data do not settle the numbers one by one (two of them may do the same thing), so there are no intervals.");
        code = 5;
    }
    if !found.settled {
        println!("Not checked: the search did not come to rest. Give other start values with --start.");
        code = 5;
    }
    if let Some(to) = to {
        let mut out = "x,y,fitted,residual\n".to_string();
        for (x, y) in x.iter().zip(&y) {
            let f = e.value(&found.numbers, *x);
            out += &format!("{x},{y},{f},{}\n", y - f);
        }
        crate::lists_out::write_new(std::path::Path::new(to), out.as_bytes()).unwrap_or_else(|why| fail(&format!("{to}: {why}")));
        println!("Wrote {to}: x, y, the curve and what is left over.");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_falling_exponential_is_found_again() {
        let e = Equation::read("y = a*exp(-x/b) + c").unwrap();
        assert_eq!(e.names, ["a", "b", "c"]);
        let x: Vec<f64> = (0..30).map(|i| f64::from(i) * 0.2).collect();
        let y: Vec<f64> = x.iter().map(|x| 5. * (-x / 1.5).exp() + 2.).collect();
        let f = solve(&e, &x, &y, &[1., 1., 0.]).unwrap();
        assert!(f.settled && f.numbers.iter().zip([5., 1.5, 2.]).all(|(a, b)| (a - b).abs() < 1e-4), "{f:?}");
    }

    #[test]
    fn powers_and_signs_are_read_as_written() {
        let e = Equation::read("-x^2 + 2^-x").unwrap();
        assert_eq!(e.value(&[], 2.), -3.75);
        assert!(Equation::read("2 a").is_err() && Equation::read("exp x").is_err() && Equation::read("(x").is_err());
    }
}
