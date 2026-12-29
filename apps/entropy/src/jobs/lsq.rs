//! Least squares with several columns, by Gram-Schmidt done twice.

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub(super) struct Solved {
    pub b: Vec<f64>,
    /// The inverse of X'X.
    pub inv: Vec<Vec<f64>>,
}

/// The b that brings X b nearest to y, where `cols` are the columns of X. Err(i): column i is (nearly) a sum of those before
/// it, so its number cannot be told apart from theirs.
pub(super) fn solve(cols: &[Vec<f64>], y: &[f64]) -> Result<Solved, usize> {
    let k = cols.len();
    let mut q: Vec<Vec<f64>> = vec![];
    let mut r = vec![vec![0.; k]; k];
    for (j, col) in cols.iter().enumerate() {
        let mut v = col.clone();
        let size = dot(&v, &v).sqrt();
        for _ in 0..2 {
            for (i, qi) in q.iter().enumerate() {
                let d = dot(&v, qi);
                r[i][j] += d;
                v.iter_mut().zip(qi).for_each(|(v, q)| *v -= d * q);
            }
        }
        let rest = dot(&v, &v).sqrt();
        if !(rest > 1e-8 * size) || !rest.is_finite() {
            return Err(j);
        }
        r[j][j] = rest;
        v.iter_mut().for_each(|v| *v /= rest);
        q.push(v);
    }
    let back = |rhs: &[f64]| {
        let mut x = vec![0.; k];
        for i in (0..k).rev() {
            x[i] = (rhs[i] - (i + 1..k).map(|j| r[i][j] * x[j]).sum::<f64>()) / r[i][i];
        }
        x
    };
    let qty: Vec<f64> = q.iter().map(|q| dot(q, y)).collect();
    let b = back(&qty);
    // The columns of the inverse of R.
    let rinv: Vec<Vec<f64>> = (0..k).map(|c| { let mut e = vec![0.; k]; e[c] = 1.; back(&e) }).collect();
    let inv: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| (0..k).map(|c| rinv[c][i] * rinv[c][j]).sum::<f64>()).collect()).collect();
    Ok(Solved { b, inv })
}
