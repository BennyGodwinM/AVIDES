//! Zero-lift wave drag of a slender area distribution and its area-rule optimization.
//!
//! Slender-body theory (von Karman 1936; Ward 1949; Jones 1956) gives the Mach 1 wave drag of a
//! body with cross-section area `S(x)`, `S = 0` at both ends, as
//! `D/q = -(1/2 pi) Int Int S''(x) S''(xi) ln|x - xi| dx dxi`.
//! With `x = (l/2)(1 - cos t)`, `u = cos t` and `S(t) = sum A_n sin(n t)` the Hilbert-transform
//! form of that integral (Glauert's integral) reduces to
//!
//! `D/q = -(2/l^2) Int_{-1}^{1} C(u) B'(u) / sqrt(1 - u^2) du`,
//! `C = sum n A_n T_n(u)`, `B = sum n A_n U_(n-1)(u)` (Chebyshev polynomials),
//!
//! a quadratic form in the `A_n` that Gauss-Chebyshev quadrature evaluates exactly. It is not
//! the diagonal `sum n A_n^2` of the lifting-line analogy. Checks: the Sears-Haack body
//! (`A_1 = 3/4 A_max`, `A_3 = -1/4 A_max`) gives `D/q = 9 pi/2 (A_max/l)^2`, Raymer 6th ed.
//! Eq. 12.44; and a body with a fifth harmonic agrees with a direct numerical double integral
//! (see the tests). Finite drag needs a non-blunt nose and tail: `sum n A_n = 0` and
//! `sum (-1)^(n+1) n A_n = 0` (the area then grows like `x^1.5` at the ends). Every body this
//! module builds satisfies them.
//!
//! Area-rule optimization: the wing, tail and nacelle area stays fixed and the body area is
//! reshaped (coke-bottled) to minimize `D/q` at the same total volume, subject to a minimum body
//! area (cockpit, inlet duct, engine, fuel). It is a small quadratic program in the `A_n`.
//!
//! Limits: Mach 1 normal cuts only (supersonic Mach-plane cuts and the Harris code average
//! several; Raymer Fig. 12.28), no lift-dependent wave drag, and the Fourier basis smooths sharp
//! features in the table (the fit residual is reported).

// Dense small-matrix numerics read best with index loops.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::PI;

/// Fourier terms used when the input does not say.
pub const DEFAULT_TERMS: usize = 10;
/// Grid points for the least-squares fit and the minimum-area constraints.
const GRID: usize = 240;

/// Symmetric matrix `Q` with `D/q = a'Qa / l^2` (see the module notes), by Gauss-Chebyshev
/// quadrature, exact for the polynomial integrand.
fn quad_form(terms: usize) -> Vec<Vec<f64>> {
    let nodes = 2 * terms + 8;
    let mut m = vec![vec![0.0; terms]; terms];
    for k in 0..nodes {
        let t = (k as f64 + 0.5) * PI / nodes as f64;
        let w = PI / nodes as f64;
        let (s, c) = (t.sin(), t.cos());
        // n T_n(u) and n U'_(n-1)(u) at u = cos t.
        let tn: Vec<f64> = (1..=terms)
            .map(|n| n as f64 * (n as f64 * t).cos())
            .collect();
        let bu: Vec<f64> = (1..=terms)
            .map(|n| {
                let n = n as f64;
                let d = -(n * (n * t).cos() * s - (n * t).sin() * c) / (s * s * s);
                n * d
            })
            .collect();
        for i in 0..terms {
            for j in 0..terms {
                m[i][j] -= 2.0 * w * tn[i] * bu[j];
            }
        }
    }
    (0..terms)
        .map(|i| (0..terms).map(|j| 0.5 * (m[i][j] + m[j][i])).collect())
        .collect()
}

/// `(D/q)` of a body of length `l` given its Fourier coefficients `a[n-1] = A_n` (m2).
pub fn dq_fourier(l: f64, a: &[f64]) -> f64 {
    let q = quad_form(a.len());
    let mut s = 0.0;
    for i in 0..a.len() {
        for j in 0..a.len() {
            s += a[i] * q[i][j] * a[j];
        }
    }
    s / (l * l)
}

/// Area at `x` (from the nose) of a Fourier body of length `l`.
pub fn area_fourier(l: f64, a: &[f64], x: f64) -> f64 {
    let c = (1.0 - 2.0 * x / l).clamp(-1.0, 1.0);
    let t = c.acos();
    a.iter()
        .enumerate()
        .map(|(i, v)| v * ((i + 1) as f64 * t).sin())
        .sum()
}

/// Linear interpolation of a station table (clamped at the ends).
fn interp(x: &[f64], y: &[f64], at: f64) -> f64 {
    if at <= x[0] {
        return y[0];
    }
    for i in 1..x.len() {
        if at <= x[i] {
            let t = (at - x[i - 1]) / (x[i] - x[i - 1]);
            return y[i - 1] + t * (y[i] - y[i - 1]);
        }
    }
    y[y.len() - 1]
}

/// Solve the dense system `m z = r` by Gaussian elimination with partial pivoting.
fn solve_dense(mut m: Vec<Vec<f64>>, mut r: Vec<f64>) -> Option<Vec<f64>> {
    let n = r.len();
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
        if m[p][c].abs() < 1e-13 {
            return None;
        }
        m.swap(c, p);
        r.swap(c, p);
        for i in c + 1..n {
            let f = m[i][c] / m[c][c];
            if f != 0.0 {
                for k in c..n {
                    m[i][k] -= f * m[c][k];
                }
                r[i] -= f * r[c];
            }
        }
    }
    let mut z = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| m[i][k] * z[k]).sum();
        z[i] = (r[i] - s) / m[i][i];
    }
    Some(z)
}

/// Quadratic program `min 1/2 a'Ha - f'a` with `E a = e` and `G a >= g` by an active-set walk:
/// solve the equality problem on the working set, add the most violated inequality, drop one
/// whose multiplier is negative. Returns `None` if the KKT system is singular or no solution is
/// found in the iteration cap (infeasible constraints).
fn qp(
    h: &[Vec<f64>],
    f: &[f64],
    eq: &[(Vec<f64>, f64)],
    ineq: &[(Vec<f64>, f64)],
) -> Option<Vec<f64>> {
    let n = f.len();
    let mut work: Vec<usize> = vec![];
    for _ in 0..4 * ineq.len() + 50 {
        let rows: Vec<&(Vec<f64>, f64)> = eq.iter().chain(work.iter().map(|&k| &ineq[k])).collect();
        let m = rows.len();
        let mut k = vec![vec![0.0; n + m]; n + m];
        let mut r = vec![0.0; n + m];
        for i in 0..n {
            k[i][..n].copy_from_slice(&h[i]);
            r[i] = f[i];
        }
        for (j, row) in rows.iter().enumerate() {
            for i in 0..n {
                k[i][n + j] = -row.0[i];
                k[n + j][i] = row.0[i];
            }
            r[n + j] = row.1;
        }
        let z = solve_dense(k, r)?;
        let a = &z[..n];
        // Drop a constraint pulling the wrong way.
        let neg = work
            .iter()
            .enumerate()
            .map(|(j, _)| (j, z[n + eq.len() + j]))
            .filter(|&(_, l)| l < -1e-9)
            .min_by(|p, q| p.1.total_cmp(&q.1));
        if let Some((j, _)) = neg {
            work.remove(j);
            continue;
        }
        let worst = ineq
            .iter()
            .enumerate()
            .filter(|(k, _)| !work.contains(k))
            .map(|(k, (row, g))| (k, g - row.iter().zip(a).map(|(p, q)| p * q).sum::<f64>()))
            .filter(|&(_, v)| v > 1e-9)
            .max_by(|p, q| p.1.total_cmp(&q.1));
        match worst {
            Some((k, _)) => work.push(k),
            None => return Some(a.to_vec()),
        }
    }
    None
}

/// The equalities every body must meet: closed ends and the total volume.
fn body_equalities(l: f64, terms: usize, volume: f64) -> Vec<(Vec<f64>, f64)> {
    let n1: Vec<f64> = (1..=terms).map(|n| n as f64).collect();
    let n2: Vec<f64> = (1..=terms)
        .map(|n| if n % 2 == 1 { n as f64 } else { -(n as f64) })
        .collect();
    let mut v = vec![0.0; terms];
    v[0] = PI * l / 4.0; // Int sin(t) dx = (pi l / 4) A_1; the other terms integrate to zero
    vec![(n1, 0.0), (n2, 0.0), (v, volume)]
}

/// Grid angles with their `x` weights `(l/2) sin t dt`.
fn grid(l: f64) -> Vec<(f64, f64)> {
    (0..GRID)
        .map(|j| {
            let t = (j as f64 + 0.5) * PI / GRID as f64;
            (t, 0.5 * l * t.sin() * PI / GRID as f64)
        })
        .collect()
}

/// Least-squares Fourier body through a station table with closed ends and the table volume.
/// Returns the coefficients and the RMS residual as a fraction of the maximum table area.
pub fn fit_body(x: &[f64], area: &[f64], terms: usize) -> Result<(Vec<f64>, f64), String> {
    if terms < 4 {
        return Err("at least 4 Fourier terms are needed".into());
    }
    let l = x[x.len() - 1] - x[0];
    let volume: f64 = x
        .windows(2)
        .zip(area.windows(2))
        .map(|(xs, a)| 0.5 * (a[0] + a[1]) * (xs[1] - xs[0]))
        .sum();
    let g = grid(l);
    let mut h = vec![vec![0.0; terms]; terms];
    let mut f = vec![0.0; terms];
    for &(t, w) in &g {
        let s = interp(x, area, x[0] + 0.5 * l * (1.0 - t.cos()));
        for i in 0..terms {
            let bi = ((i + 1) as f64 * t).sin();
            f[i] += w * bi * s;
            for j in 0..terms {
                h[i][j] += w * bi * ((j + 1) as f64 * t).sin();
            }
        }
    }
    let a = qp(&h, &f, &body_equalities(l, terms, volume), &[])
        .ok_or("the Fourier fit of the area table is singular")?;
    let amax = area.iter().cloned().fold(0.0, f64::max);
    let mut sq = 0.0;
    for &(t, w) in &g {
        let s = interp(x, area, x[0] + 0.5 * l * (1.0 - t.cos()));
        let m: f64 = a
            .iter()
            .enumerate()
            .map(|(i, v)| v * ((i + 1) as f64 * t).sin())
            .sum();
        sq += w * (s - m) * (s - m);
    }
    Ok((a, (sq / l).sqrt() / amax))
}

/// Result of [`optimize_body`].
#[derive(Clone, Debug, PartialEq)]
pub struct Optimized {
    /// Optimized total-area Fourier coefficients.
    pub coeffs: Vec<f64>,
    /// `(D/q)` of the fitted baseline and of the optimized body, m2.
    pub dq_baseline: f64,
    pub dq_optimized: f64,
    /// Fit RMS residual as a fraction of the maximum table area.
    pub fit_residual: f64,
    /// Fourier coefficients of the baseline fit.
    pub baseline_coeffs: Vec<f64>,
}

/// Minimize `(D/q)` by reshaping the body: `area` is the total table, `wing` the part of it that
/// stays (wing, tails, nacelles), `min_body` the smallest body area allowed at each station.
/// The total volume is kept.
pub fn optimize_body(
    x: &[f64],
    area: &[f64],
    wing: &[f64],
    min_body: &[f64],
    terms: usize,
) -> Result<Optimized, String> {
    let l = x[x.len() - 1] - x[0];
    let (base, resid) = fit_body(x, area, terms)?;
    let volume: f64 = x
        .windows(2)
        .zip(area.windows(2))
        .map(|(xs, a)| 0.5 * (a[0] + a[1]) * (xs[1] - xs[0]))
        .sum();
    let h: Vec<Vec<f64>> = quad_form(terms)
        .into_iter()
        .map(|r| r.into_iter().map(|v| 2.0 * v / (l * l)).collect())
        .collect();
    // The Fourier body grows like x^1.5 at the ends, so a wing with a little area there cannot
    // be matched exactly: allow 0.1 % of the largest area.
    let tol = 1e-3 * area.iter().cloned().fold(0.0, f64::max);
    let ineq: Vec<(Vec<f64>, f64)> = grid(l)
        .iter()
        .map(|&(t, _)| {
            let xs = x[0] + 0.5 * l * (1.0 - t.cos());
            let row: Vec<f64> = (1..=terms).map(|n| (n as f64 * t).sin()).collect();
            (row, interp(x, wing, xs) + interp(x, min_body, xs) - tol)
        })
        .collect();
    let opt = qp(
        &h,
        &vec![0.0; terms],
        &body_equalities(l, terms, volume),
        &ineq,
    )
    .ok_or("the area-rule optimization found no feasible body: the minimum body areas leave no room at this volume")?;
    Ok(Optimized {
        dq_baseline: dq_fourier(l, &base),
        dq_optimized: dq_fourier(l, &opt),
        fit_residual: resid,
        baseline_coeffs: base,
        coeffs: opt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supersonic::sears_haack_dq;

    fn sh_table(n: usize, l: f64, amax: f64) -> (Vec<f64>, Vec<f64>) {
        let x: Vec<f64> = (0..n).map(|i| l * i as f64 / (n - 1) as f64).collect();
        let a = x
            .iter()
            .map(|&xi| {
                let t = 2.0 * xi / l - 1.0;
                amax * (1.0 - t * t).max(0.0).powf(1.5)
            })
            .collect();
        (x, a)
    }

    #[test]
    fn sears_haack_coefficients_reproduce_raymer_eq_12_44() {
        // S = A_max sin^3 t = A_max (3 sin t - sin 3t) / 4
        let (l, amax) = (10.0, 1.0);
        let a = [0.75 * amax, 0.0, -0.25 * amax];
        assert!((dq_fourier(l, &a) - sears_haack_dq(amax, l)).abs() < 1e-12);
    }

    // Independent checks of the quadratic form, l = 1. Direct numerical double integral
    // -(1/2 pi) Int Int S'' S'' ln|x - xi| (midpoint rule in t, N = 1000, 2000, 4000, numpy)
    // gave 32.36, 32.74, 32.94 for A = {1: 1, 3: -0.2, 5: -0.08}, still rising toward the
    // converged Glauert-form value 33.175 (200000-point quadrature of the same integral in
    // Hilbert-transform form, numpy). For A = {1: 0.6, 3: -0.2} the double integral gave 9.048.
    #[test]
    fn quadratic_form_matches_numerical_double_integral() {
        assert!((dq_fourier(1.0, &[0.6, 0.0, -0.2]) - 9.0478).abs() < 2e-3);
        let d5 = dq_fourier(1.0, &[1.0, 0.0, -0.2, 0.0, -0.08]);
        assert!((d5 - 33.175).abs() < 0.01, "{d5}");
    }

    #[test]
    fn fit_recovers_sears_haack_and_its_drag() {
        let (x, a) = sh_table(41, 10.0, 1.0);
        let (c, resid) = fit_body(&x, &a, 8).unwrap();
        assert!(resid < 0.01, "{resid}");
        let dq = dq_fourier(10.0, &c);
        assert!((dq / sears_haack_dq(1.0, 10.0) - 1.0).abs() < 0.03, "{dq}");
    }

    #[test]
    fn optimum_without_wing_is_the_sears_haack_body() {
        // Same volume and length as a cylinder-ish body: the optimum must be Sears-Haack.
        let l = 10.0;
        let (x, _) = sh_table(41, l, 1.0);
        let a: Vec<f64> = x
            .iter()
            .map(|&xi| {
                let t = (2.0 * xi / l - 1.0).abs();
                if t > 0.8 {
                    (1.0 - t) / 0.2
                } else {
                    1.0
                }
            })
            .collect();
        let vol: f64 = x
            .windows(2)
            .zip(a.windows(2))
            .map(|(xs, v)| 0.5 * (v[0] + v[1]) * (xs[1] - xs[0]))
            .sum();
        let zero = vec![0.0; x.len()];
        let o = optimize_body(&x, &a, &zero, &zero, 12).unwrap();
        let amax_sh = 16.0 * vol / (3.0 * PI * l);
        let dq_sh = sears_haack_dq(amax_sh, l);
        assert!(
            (o.dq_optimized / dq_sh - 1.0).abs() < 0.01,
            "{} vs {dq_sh}",
            o.dq_optimized
        );
        assert!(o.dq_baseline > o.dq_optimized);
    }

    #[test]
    fn wing_bump_is_waisted_out_and_drag_falls_but_not_below_sears_haack() {
        let l = 12.0;
        let (x, body) = sh_table(49, l, 1.2);
        let wing: Vec<f64> = x
            .iter()
            .map(|&xi| {
                let t = (xi - 0.55 * l) / 2.0;
                0.6 * (-t * t).exp()
            })
            .collect();
        let total: Vec<f64> = body.iter().zip(&wing).map(|(b, w)| b + w).collect();
        let zero = vec![0.0; x.len()];
        let o = optimize_body(&x, &total, &wing, &zero, 12).unwrap();
        assert!(o.dq_optimized < o.dq_baseline);
        let vol: f64 = x
            .windows(2)
            .zip(total.windows(2))
            .map(|(xs, v)| 0.5 * (v[0] + v[1]) * (xs[1] - xs[0]))
            .sum();
        let dq_sh = sears_haack_dq(16.0 * vol / (3.0 * PI * l), l);
        assert!(
            o.dq_optimized >= dq_sh * 0.999,
            "{} {dq_sh}",
            o.dq_optimized
        );
        // body (total less wing) never negative, volume kept
        for &xi in &x {
            let b = area_fourier(l, &o.coeffs, xi) - interp(&x, &wing, xi);
            assert!(b > -2e-3, "{b} at {xi}");
        }
        let v_opt = PI * l / 4.0 * o.coeffs[0];
        assert!((v_opt / vol - 1.0).abs() < 1e-9);
    }

    #[test]
    fn minimum_body_area_raises_the_optimum_drag() {
        let l = 12.0;
        let (x, body) = sh_table(49, l, 1.2);
        let wing = vec![0.0; x.len()];
        let min0 = vec![0.0; x.len()];
        let o0 = optimize_body(&x, &body, &wing, &min0, 12).unwrap();
        // Engine bay: at least 0.9 m2 of body from 40 % to 80 % of the length.
        let min1: Vec<f64> = x
            .iter()
            .map(|&xi| {
                if (0.4 * l..=0.8 * l).contains(&xi) {
                    0.9
                } else {
                    0.0
                }
            })
            .collect();
        let o1 = optimize_body(&x, &body, &wing, &min1, 12).unwrap();
        assert!(o1.dq_optimized > o0.dq_optimized);
        // Impossible: more area required than the volume holds.
        let big = vec![5.0; x.len()];
        assert!(optimize_body(&x, &body, &wing, &big, 12).is_err());
    }
}
