//! Small dense convex QP solver (primal active set).
//!
//! `min 0.5 z'Hz + q'z  subject to  a_i . z <= b_i`, with `H` positive definite and a feasible
//! starting point. Dimensions here are a handful of variables, so dense Gaussian elimination is
//! the right tool.

/// Solve `M x = r` by Gaussian elimination with partial pivoting; `None` if singular.
pub fn solve_dense(mut m: Vec<Vec<f64>>, mut r: Vec<f64>) -> Option<Vec<f64>> {
    let n = r.len();
    for c in 0..n {
        let p = (c..n).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
        if m[p][c].abs() < 1e-13 {
            return None;
        }
        m.swap(c, p);
        r.swap(c, p);
        for k in c + 1..n {
            let f = m[k][c] / m[c][c];
            if f != 0.0 {
                let pivot_row = m[c].clone();
                for (mk, pv) in m[k].iter_mut().zip(&pivot_row).skip(c) {
                    *mk -= f * pv;
                }
                r[k] -= f * r[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for c in (0..n).rev() {
        let s: f64 = (c + 1..n).map(|j| m[c][j] * x[j]).sum();
        x[c] = (r[c] - s) / m[c][c];
    }
    Some(x)
}

pub struct QpResult {
    pub z: Vec<f64>,
    /// Multipliers, one per constraint row (zero for inactive rows), `>= 0`.
    pub mu: Vec<f64>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Primal active-set QP from the feasible point `z0`. Returns the best point found when the
/// iteration cap is hit (it is always feasible).
pub fn solve(h: &[Vec<f64>], q: &[f64], a: &[Vec<f64>], b: &[f64], z0: &[f64]) -> QpResult {
    let n = q.len();
    let m = a.len();
    let mut z = z0.to_vec();
    let mut w: Vec<usize> = Vec::new();
    // Start with constraints that are exactly tight at z0 (and independent) active.
    for i in 0..m {
        if (b[i] - dot(&a[i], &z)).abs() < 1e-12 && w.len() < n {
            w.push(i);
            if kkt(h, q, a, &w, &z).is_none() {
                w.pop();
            }
        }
    }
    let mut mu = vec![0.0; m];
    for _ in 0..(20 * (m + n) + 50) {
        let Some((p, lam)) = kkt(h, q, a, &w, &z) else {
            w.pop();
            continue;
        };
        let pn = p.iter().fold(0.0f64, |s, v| s.max(v.abs()));
        if pn < 1e-11 {
            // Multipliers: grad + sum lam_i a_i = 0 with lam_i >= 0 for a_i z <= b_i.
            let mut worst = (0usize, -1e-10);
            for (k, &l) in lam.iter().enumerate() {
                if l < worst.1 {
                    worst = (k, l);
                }
            }
            if worst.1 >= -1e-10 {
                for (k, &i) in w.iter().enumerate() {
                    mu[i] = lam[k].max(0.0);
                }
                return QpResult { z, mu };
            }
            w.remove(worst.0);
            continue;
        }
        let mut alpha = 1.0;
        let mut block = None;
        for i in 0..m {
            if w.contains(&i) {
                continue;
            }
            let ap = dot(&a[i], &p);
            if ap > 1e-13 {
                let t = (b[i] - dot(&a[i], &z)).max(0.0) / ap;
                if t < alpha {
                    alpha = t;
                    block = Some(i);
                }
            }
        }
        for k in 0..n {
            z[k] += alpha * p[k];
        }
        if let Some(i) = block {
            w.push(i);
        }
    }
    for (k, &i) in w.iter().enumerate() {
        if let Some((_, lam)) = kkt(h, q, a, &w, &z) {
            mu[i] = lam[k].max(0.0);
        }
    }
    QpResult { z, mu }
}

/// Equality-constrained step `p` for the working set, and its multipliers.
fn kkt(
    h: &[Vec<f64>],
    q: &[f64],
    a: &[Vec<f64>],
    w: &[usize],
    z: &[f64],
) -> Option<(Vec<f64>, Vec<f64>)> {
    let n = q.len();
    let k = w.len();
    let mut m = vec![vec![0.0; n + k]; n + k];
    let mut r = vec![0.0; n + k];
    for i in 0..n {
        for j in 0..n {
            m[i][j] = h[i][j];
        }
        r[i] = -(dot(&h[i], z) + q[i]);
    }
    for (c, &i) in w.iter().enumerate() {
        for j in 0..n {
            m[n + c][j] = a[i][j];
            m[j][n + c] = a[i][j];
        }
    }
    let s = solve_dense(m, r)?;
    // Unknowns are (p, mu') with grad + H p + A' mu' = 0, so lam = mu'.
    Some((s[..n].to_vec(), s[n..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_qp() {
        // min 0.5 |z - (2,2)|^2 s.t. z <= 1 (both)
        let h = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        let q = vec![-2.0, -2.0];
        let a = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        let b = vec![1.0, 1.0];
        let r = solve(&h, &q, &a, &b, &[0.0, 0.0]);
        assert!((r.z[0] - 1.0).abs() < 1e-9 && (r.z[1] - 1.0).abs() < 1e-9);
        assert!((r.mu[0] - 1.0).abs() < 1e-9);
    }
}
