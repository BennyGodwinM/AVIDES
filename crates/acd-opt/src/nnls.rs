//! Non-negative least squares (Lawson and Hanson, 1974): `min |A x - b|` subject to `x >= 0`.
//!
//! Used to recover Lagrange multipliers from the KKT stationarity condition. The problems are
//! tiny (a handful of active constraints), so the inner least-squares uses normal equations.

/// Solve `min |A x - b|_2, x >= 0`. `a` is given as columns (each of length `b.len()`).
/// Returns `x` (one entry per column).
pub fn nnls(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = a.len();
    let dot = |u: &[f64], v: &[f64]| u.iter().zip(v).map(|(p, q)| p * q).sum::<f64>();
    let mut x = vec![0.0; n];
    let mut passive = vec![false; n];
    let tol = 1e-12 * (1.0 + b.iter().map(|v| v.abs()).fold(0.0, f64::max));
    for _ in 0..(10 * n.max(1) + 20) {
        // Negative gradient w = A^T (b - A x).
        let r: Vec<f64> = (0..b.len())
            .map(|i| b[i] - (0..n).map(|j| a[j][i] * x[j]).sum::<f64>())
            .collect();
        let w: Vec<f64> = (0..n).map(|j| dot(&a[j], &r)).collect();
        let Some((t, wt)) = (0..n)
            .filter(|&j| !passive[j])
            .map(|j| (j, w[j]))
            .max_by(|p, q| p.1.total_cmp(&q.1))
        else {
            break;
        };
        if wt <= tol {
            break;
        }
        passive[t] = true;
        loop {
            let s = solve_passive(a, b, &passive);
            if (0..n).all(|j| !passive[j] || s[j] > 0.0) {
                x = s;
                break;
            }
            let alpha = (0..n)
                .filter(|&j| passive[j] && s[j] <= 0.0)
                .map(|j| x[j] / (x[j] - s[j]))
                .fold(f64::INFINITY, f64::min);
            for j in 0..n {
                x[j] += alpha * (s[j] - x[j]);
                if passive[j] && x[j].abs() < 1e-14 {
                    x[j] = 0.0;
                    passive[j] = false;
                }
            }
        }
    }
    x
}

/// Unconstrained least squares over the passive columns (zero elsewhere).
fn solve_passive(a: &[Vec<f64>], b: &[f64], passive: &[bool]) -> Vec<f64> {
    let idx: Vec<usize> = (0..a.len()).filter(|&j| passive[j]).collect();
    let m = idx.len();
    let mut out = vec![0.0; a.len()];
    if m == 0 {
        return out;
    }
    let mut g = vec![vec![0.0; m + 1]; m];
    for (p, &i) in idx.iter().enumerate() {
        for (q, &j) in idx.iter().enumerate() {
            g[p][q] = a[i].iter().zip(&a[j]).map(|(u, v)| u * v).sum();
        }
        g[p][p] += 1e-14 * (1.0 + g[p][p]);
        g[p][m] = a[i].iter().zip(b).map(|(u, v)| u * v).sum();
    }
    for c in 0..m {
        let piv = (c..m)
            .max_by(|&p, &q| g[p][c].abs().total_cmp(&g[q][c].abs()))
            .unwrap_or(c);
        g.swap(c, piv);
        let d = g[c][c];
        if d.abs() < 1e-300 {
            continue;
        }
        for r in 0..m {
            if r != c {
                let f = g[r][c] / d;
                let pivot_row = g[c].clone();
                for (cell, v) in g[r].iter_mut().zip(&pivot_row).skip(c) {
                    *cell -= f * v;
                }
            }
        }
    }
    for (p, &i) in idx.iter().enumerate() {
        out[i] = if g[p][p].abs() < 1e-300 {
            0.0
        } else {
            g[p][m] / g[p][p]
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconstrained_solution_when_positive() {
        let a = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        let x = nnls(&a, &[2.0, 3.0]);
        assert!((x[0] - 2.0).abs() < 1e-10 && (x[1] - 3.0).abs() < 1e-10);
    }

    #[test]
    fn clamps_negative_components() {
        let a = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        let x = nnls(&a, &[2.0, -3.0]);
        assert!((x[0] - 2.0).abs() < 1e-10 && x[1] == 0.0);
    }

    #[test]
    fn matches_known_overdetermined_case() {
        // Columns (1,1,1) and (0,1,2); b = (1,0,-1) -> LS solution (1,-1) is infeasible, so x1 = 0.
        let a = vec![vec![1.0, 1.0, 1.0], vec![0.0, 1.0, 2.0]];
        let x = nnls(&a, &[1.0, 0.0, -1.0]);
        assert!((x[0] - 0.0).abs() < 1e-9 && x[1] == 0.0, "{x:?}");
    }
}
