//! Trees: each asks one column at a time whether it is above a number. One of them, many that are averaged, and many
//! where each learns what those before it got wrong.

use serde::{Deserialize, Serialize};

use crate::{Dice, Grid};

const BINS: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub cell: u32,
    /// Left when the cell is this or less.
    pub cut: f64,
    /// The next node, or below 0 a leaf: -1 is the first one.
    pub left: i32,
    pub right: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    /// Without a node there is one leaf.
    pub nodes: Vec<Node>,
    /// The values of the leaves one after the other: one each, or one for each class.
    pub leaves: Vec<f64>,
    /// For one class alone.
    pub of: Option<u32>,
}

impl Tree {
    pub fn leaf(&self, row: &[f64]) -> usize {
        let mut at = if self.nodes.is_empty() { -1 } else { 0 };
        while at >= 0 {
            let n = &self.nodes[at as usize];
            at = if row[n.cell as usize] <= n.cut { n.left } else { n.right };
        }
        (-at - 1) as usize
    }
}

/// The cells of each column as a few steps, which is what makes it fast.
pub struct Steps {
    cuts: Vec<Vec<f64>>,
    /// By column, and in it by row.
    codes: Vec<u8>,
    rows: usize,
}

impl Steps {
    pub fn new(g: &Grid) -> Steps {
        let rows = g.rows();
        let mut codes = vec![0u8; rows * g.wide];
        let cuts = (0..g.wide).map(|c| {
            let jump = rows.div_ceil(20_000).max(1);
            let mut v: Vec<f64> = (0..rows).step_by(jump).map(|r| g.cells[r * g.wide + c]).collect();
            v.sort_by(f64::total_cmp);
            let between = |a: f64, b: f64| a + (b - a) / 2.;
            let mut cuts: Vec<f64> = vec![];
            let mut distinct = v.clone();
            distinct.dedup();
            if distinct.len() <= BINS {
                cuts = distinct.windows(2).map(|w| between(w[0], w[1])).collect();
            } else {
                for b in 1..BINS {
                    let i = b * v.len() / BINS;
                    if let Some(next) = v[i..].iter().find(|x| **x > v[i - 1]) { cuts.push(between(v[i - 1], *next)) }
                }
                cuts.dedup();
            }
            for r in 0..rows {
                let x = g.cells[r * g.wide + c];
                codes[c * rows + r] = cuts.partition_point(|k| x > *k) as u8;
            }
            cuts
        }).collect();
        Steps { cuts, codes, rows }
    }
}

pub struct Grow {
    pub deep: usize,
    /// Rows that a leaf has at least.
    pub least: usize,
    /// How many columns each question may choose from.
    pub some: usize,
    /// Holds leaves with few rows back.
    pub hold: f64,
}

/// Grows one tree. `g` has `many` sums to fit for each row, and `h` how much a row counts.
pub fn grow(s: &Steps, g: &[f64], h: &[f64], many: usize, mut rows: Vec<u32>, o: &Grow, of: Option<u32>, dice: &mut Dice) -> Tree {
    let mut t = Tree { nodes: vec![], leaves: vec![], of };
    split(s, g, h, many, &mut rows, o, 0, &mut t, dice);
    t
}

#[allow(clippy::too_many_arguments)]
fn split(s: &Steps, g: &[f64], h: &[f64], many: usize, rows: &mut [u32], o: &Grow, deep: usize, t: &mut Tree, dice: &mut Dice) -> i32 {
    let mut whole = vec![0f64; many + 1];
    for r in rows.iter() {
        let r = *r as usize;
        (0..many).for_each(|k| whole[k] += g[r * many + k]);
        whole[many] += h[r];
    }
    let worth = |x: &[f64]| x[..many].iter().map(|v| v * v).sum::<f64>() / (x[many] + o.hold);
    let mut best: Option<(f64, usize, usize)> = None;
    if deep < o.deep && rows.len() >= o.least * 2 {
        let wide = s.cuts.len();
        let mut columns: Vec<usize> = (0..wide).collect();
        if o.some < wide {
            dice.shuffle(&mut columns);
            // One that is the same everywhere is no choice, so the others are there in case.
        }
        let base = worth(&whole);
        // How far the rows here lie from their mean, in the unit of a gain. A gain counts when it is more than
        // rounding beside this, in whatever unit the column is written: a fixed number left small units unsplit.
        let spread: f64 = rows.iter().map(|r| (0..many).map(|k| (g[*r as usize * many + k] - whole[k] / rows.len() as f64).powi(2)).sum::<f64>()).sum();
        // Where all rows say the same, that is nothing either, and the sums themselves still round.
        let rounding = 1e-10 * spread + 1e-13 * base;
        let step = many + 2;
        let mut sums = vec![0f64; BINS * step];
        let mut looked = 0;
        for c in columns {
            if looked >= o.some { break }
            let cuts = s.cuts[c].len();
            if cuts == 0 { continue }
            sums[..(cuts + 1) * step].fill(0.);
            let codes = &s.codes[c * s.rows..(c + 1) * s.rows];
            for r in rows.iter() {
                let r = *r as usize;
                let x = &mut sums[codes[r] as usize * step..][..step];
                for k in 0..many { x[k] += g[r * many + k] }
                x[many] += h[r];
                x[many + 1] += 1.;
            }
            let (mut left, mut n, mut filled) = (vec![0f64; many + 1], 0f64, 0);
            for b in 0..cuts {
                let x = &sums[b * step..][..step];
                (0..=many).for_each(|k| left[k] += x[k]);
                n += x[many + 1];
                if x[many + 1] > 0. { filled += 1 }
                if n < o.least as f64 || rows.len() as f64 - n < o.least as f64 { continue }
                let right: Vec<f64> = (0..=many).map(|k| whole[k] - left[k]).collect();
                let gain = worth(&left) + worth(&right) - base;
                if gain > rounding && best.is_none_or(|x| gain > x.0) { best = Some((gain, c, b)) }
            }
            if filled > 0 { looked += 1 }
        }
    }
    let Some((_, c, b)) = best else {
        t.leaves.extend(whole[..many].iter().map(|v| v / (whole[many] + o.hold).max(1e-12)));
        return -((t.leaves.len() / many) as i32);
    };
    let codes = &s.codes[c * s.rows..(c + 1) * s.rows];
    // Those that go left first. The order inside stays, so the same data gives the same tree.
    rows.sort_by_key(|r| codes[*r as usize] as usize > b);
    let at = rows.partition_point(|r| codes[*r as usize] as usize <= b);
    let me = t.nodes.len();
    t.nodes.push(Node { cell: c as u32, cut: s.cuts[c][b], left: 0, right: 0 });
    let (a, z) = rows.split_at_mut(at);
    let left = split(s, g, h, many, a, o, deep + 1, t, dice);
    let right = split(s, g, h, many, z, o, deep + 1, t, dice);
    (t.nodes[me].left, t.nodes[me].right) = (left, right);
    me as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One column of 0, 1, 2 …, each in a step of its own.
    fn line(rows: usize) -> Steps {
        Steps { cuts: vec![(0..rows - 1).map(|i| i as f64 + 0.5).collect()], codes: (0..rows).map(|i| i as u8).collect(), rows }
    }

    fn cuts(told: &[f64]) -> usize {
        let n = told.len();
        let o = Grow { deep: 6, least: 1, some: 1, hold: 0. };
        grow(&line(n), told, &vec![1.; n], 1, (0..n as u32).collect(), &o, None, &mut Dice::new(1)).nodes.len()
    }

    #[test]
    fn where_all_rows_say_the_same_there_is_no_cut() {
        // Sums of 0.1 round, so each way to part them seems to gain a little.
        for unit in [1., 1e-9, 1e9, -3.7] {
            assert_eq!(cuts(&vec![0.1 * unit; 60]), 0, "{unit}");
            let two: Vec<f64> = (0..60).map(|i| if i < 20 { 0.1 * unit } else { 0.7 * unit }).collect();
            assert_eq!(cuts(&two), 1, "one step is one cut, in the unit {unit}");
        }
    }
}
