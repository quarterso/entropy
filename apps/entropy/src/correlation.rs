//! Covariance and correlation of columns (job 52): the sample covariance (divided by n - 1) and Pearson's r, in a matrix
//! for two or more columns. Only the rows where every named column has a number are used, the same rows in every cell,
//! and how many that is and how many were left out is always said. A column that does not vary has no correlation.

#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub names: Vec<String>,
    /// Rows where every column had a number.
    pub rows: usize,
    /// Rows of the table that were left out because a named column had no number there.
    pub left_out: usize,
    /// Sample covariance, `cov[i][j]`.
    pub cov: Vec<Vec<f64>>,
    /// Pearson's r, None where a column does not vary.
    pub r: Vec<Vec<Option<f64>>>,
}

/// The fewest rows from which a correlation is told: with two, r is always 1 or -1.
pub const ENOUGH: usize = 3;

pub fn matrix(names: &[String], cols: &[&[f64]]) -> Result<Matrix, String> {
    let n = cols.iter().map(|c| c.len()).min().unwrap_or(0);
    let keep: Vec<usize> = (0..n).filter(|i| cols.iter().all(|c| c[*i].is_finite())).collect();
    let rows = keep.len();
    if rows < ENOUGH {
        return Err(format!("{rows} {} where every column has a number, and {ENOUGH} are the least: with fewer, r is always 1 or -1", if rows == 1 { "row" } else { "rows" }));
    }
    let n_f = rows as f64;
    let mean: Vec<f64> = cols.iter().map(|c| {
        let m = keep.iter().map(|i| c[*i]).sum::<f64>() / n_f;
        // The second sum takes away what rounding left in the first.
        m + keep.iter().map(|i| c[*i] - m).sum::<f64>() / n_f
    }).collect();
    let k = cols.len();
    let mut cov = vec![vec![0.; k]; k];
    for a in 0..k {
        for b in a..k {
            let s: f64 = keep.iter().map(|i| (cols[a][*i] - mean[a]) * (cols[b][*i] - mean[b])).sum::<f64>() / (n_f - 1.);
            cov[a][b] = s;
            cov[b][a] = s;
        }
    }
    let r = (0..k).map(|a| (0..k).map(|b| {
        let d = (cov[a][a] * cov[b][b]).sqrt();
        // A column that does not vary: its variance is exactly 0 for equal numbers.
        if cov[a][a] > 0. && cov[b][b] > 0. && d.is_finite() { Some((cov[a][b] / d).clamp(-1., 1.)) } else { None }
    }).collect()).collect();
    Ok(Matrix { names: names.to_vec(), rows, left_out: n - rows, cov, r })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// x = 1 to 5, y = 2 4 5 4 5. Means 3 and 4. Sxx = 10, Syy = 6, Sxy = 4 + 0 + 0 + 0 + 2 = 6. Sample covariance 6 / 4 = 1.5,
    /// variances 2.5 and 1.5, r = 6 / sqrt(10 · 6) = 0.7745967.
    #[test]
    fn two_columns_by_hand() {
        let (x, y) = ([1., 2., 3., 4., 5.], [2., 4., 5., 4., 5.]);
        let m = matrix(&["x".into(), "y".into()], &[&x, &y]).unwrap();
        assert_eq!((m.rows, m.left_out), (5, 0));
        assert_eq!((m.cov[0][0], m.cov[0][1], m.cov[1][0], m.cov[1][1]), (2.5, 1.5, 1.5, 1.5));
        assert!((m.r[0][1].unwrap() - 0.774_596_669_241_483_4).abs() < 1e-12);
        assert_eq!((m.r[0][0], m.r[1][1]), (Some(1.), Some(1.)));
    }

    #[test]
    fn a_row_with_a_gap_is_left_out_of_every_cell_and_counted() {
        let (x, y) = ([1., 2., 3., 4., f64::NAN, 6.], [2., 4., 6., 8., 99., 12.]);
        let m = matrix(&["x".into(), "y".into()], &[&x, &y]).unwrap();
        assert_eq!((m.rows, m.left_out), (5, 1));
        assert!((m.r[0][1].unwrap() - 1.).abs() < 1e-12);
    }

    #[test]
    fn a_column_that_does_not_vary_has_no_correlation_and_too_few_rows_are_refused() {
        let m = matrix(&["x".into(), "k".into()], &[&[1., 2., 3.], &[5., 5., 5.]]).unwrap();
        assert_eq!((m.r[0][1], m.r[1][1], m.cov[1][1]), (None, None, 0.));
        assert!(matrix(&["x".into(), "y".into()], &[&[1., 2.], &[3., 4.]]).unwrap_err().contains("3 are the least"));
        assert!(matrix(&["x".into(), "y".into()], &[&[1., 2., 3.], &[f64::NAN, f64::NAN, 1.]]).is_err());
    }
}
