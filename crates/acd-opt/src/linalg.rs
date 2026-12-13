//! Tiny dense linear algebra for the SQP subproblems (n is a handful, m a few dozen).

pub type Mat = Vec<Vec<f64>>;

pub fn identity(n: usize) -> Mat {
    (0..n)
        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect()
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn mat_vec(a: &Mat, x: &[f64]) -> Vec<f64> {
    a.iter().map(|r| dot(r, x)).collect()
}

pub fn norm_inf(a: &[f64]) -> f64 {
    a.iter().fold(0.0_f64, |m, v| m.max(v.abs()))
}

pub fn norm2(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// Cholesky factor `L` (lower) of a symmetric positive definite matrix, or `None`.
pub fn cholesky(a: &Mat) -> Option<Mat> {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            if i == j {
                let d = a[i][i] - s;
                if !(d > 1e-300) {
                    return None;
                }
                l[i][i] = d.sqrt();
            } else {
                l[i][j] = (a[i][j] - s) / l[j][j];
            }
        }
    }
    Some(l)
}

/// Solve `L L^T x = b`.
pub fn chol_solve(l: &Mat, b: &[f64]) -> Vec<f64> {
    let n = l.len();
    let mut y = vec![0.0; n];
    for i in 0..n {
        let s: f64 = (0..i).map(|k| l[i][k] * y[k]).sum();
        y[i] = (b[i] - s) / l[i][i];
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| l[k][i] * x[k]).sum();
        x[i] = (y[i] - s) / l[i][i];
    }
    x
}

/// Gaussian elimination with partial pivoting. Returns `None` for a singular system.
pub fn solve(a: &Mat, b: &[f64]) -> Option<Vec<f64>> {
    let n = a.len();
    let mut m: Mat = a.to_vec();
    let mut x = b.to_vec();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
        if !(m[p][c].abs() > 1e-300) {
            return None;
        }
        m.swap(c, p);
        x.swap(c, p);
        for r in c + 1..n {
            let f = m[r][c] / m[c][c];
            if f != 0.0 {
                for k in c..n {
                    m[r][k] -= f * m[c][k];
                }
                x[r] -= f * x[c];
            }
        }
    }
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| m[i][k] * x[k]).sum();
        x[i] = (x[i] - s) / m[i][i];
    }
    Some(x)
}

/// Minimise `0.5 l^T M l + r^T l` over `l >= 0` for symmetric positive semidefinite `M`
/// (Lawson-Hanson style active-set method; exact in finitely many steps).
pub fn nnqp(m: &Mat, r: &[f64]) -> Vec<f64> {
    let n = r.len();
    let scale = (0..n).fold(1e-300_f64, |s, i| s.max(m[i][i].abs()));
    let reg = 1e-12 * scale;
    let tol_w = 1e-13 * (scale + norm_inf(r));
    let mut lam = vec![0.0; n];
    let mut passive = vec![false; n];
    let grad = |lam: &[f64]| -> Vec<f64> { (0..n).map(|i| dot(&m[i], lam) + r[i]).collect() };
    for _ in 0..(20 * n + 50) {
        let w = grad(&lam);
        let cand = (0..n)
            .filter(|&i| !passive[i] && w[i] < -tol_w)
            .min_by(|&i, &j| w[i].total_cmp(&w[j]));
        let Some(j) = cand else { break };
        passive[j] = true;
        for _ in 0..(4 * n + 10) {
            let idx: Vec<usize> = (0..n).filter(|&i| passive[i]).collect();
            if idx.is_empty() {
                break;
            }
            let a: Mat = idx
                .iter()
                .map(|&i| {
                    idx.iter()
                        .map(|&k| m[i][k] + if i == k { reg } else { 0.0 })
                        .collect()
                })
                .collect();
            let rhs: Vec<f64> = idx.iter().map(|&i| -r[i]).collect();
            let Some(z) = solve(&a, &rhs) else {
                passive[j] = false;
                break;
            };
            if z.iter().all(|&v| v > 0.0) {
                for (t, &i) in idx.iter().enumerate() {
                    lam[i] = z[t];
                }
                break;
            }
            let mut alpha = 1.0_f64;
            for (t, &i) in idx.iter().enumerate() {
                if z[t] <= 0.0 {
                    let d = lam[i] - z[t];
                    if d > 0.0 {
                        alpha = alpha.min(lam[i] / d);
                    }
                }
            }
            for (t, &i) in idx.iter().enumerate() {
                lam[i] += alpha * (z[t] - lam[i]);
            }
            for &i in &idx {
                if lam[i] <= 1e-14 {
                    lam[i] = 0.0;
                    passive[i] = false;
                }
            }
        }
    }
    lam
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_and_factors() {
        let a = vec![vec![4.0, 1.0], vec![1.0, 3.0]];
        let x = solve(&a, &[1.0, 2.0]).unwrap();
        assert!((4.0 * x[0] + x[1] - 1.0).abs() < 1e-14);
        let l = cholesky(&a).unwrap();
        let y = chol_solve(&l, &[1.0, 2.0]);
        assert!((x[0] - y[0]).abs() < 1e-14 && (x[1] - y[1]).abs() < 1e-14);
    }

    #[test]
    fn nnqp_matches_hand_solution() {
        // min 0.5(l0^2 + l1^2) + (-1) l0 + (1) l1  ->  l = (1, 0)
        let m = identity(2);
        let l = nnqp(&m, &[-1.0, 1.0]);
        assert!((l[0] - 1.0).abs() < 1e-9 && l[1] == 0.0);
    }
}
