//! Sequential quadratic programming in the style of SLSQP (Kraft 1988): BFGS Lagrangian
//! Hessian (Powell damping), a convex QP at every step with the bounds as linear rows, an
//! elastic relaxation when the linearised constraints are inconsistent, and an l1 merit
//! function line search.
//!
//! Problem form: `min f(x)  s.t.  g(x) <= 0,  lower <= x <= upper`. Gradients are analytic when
//! the problem provides them, else central differences ([`fd_grad`]). An evaluation that returns
//! `None` (physics undefined there, closure diverged) is treated as a failed trial point and the
//! line search backtracks.

use crate::linalg::*;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct Eval {
    pub f: f64,
    /// Inequality values, feasible when `<= 0`.
    pub g: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Grad {
    pub df: Vec<f64>,
    /// `dg[i][j] = d g_i / d x_j`.
    pub dg: Vec<Vec<f64>>,
}

pub trait Problem {
    fn n(&self) -> usize;
    fn m(&self) -> usize;
    fn lower(&self) -> Vec<f64>;
    fn upper(&self) -> Vec<f64>;
    fn eval(&self, x: &[f64]) -> Option<Eval>;
    /// Analytic gradient if known; the default is central differences.
    fn grad(&self, x: &[f64]) -> Option<Grad> {
        fd_grad(self, x)
    }
}

/// Central-difference gradient honouring the bounds (one-sided where a side is out of range or
/// cannot be evaluated).
pub fn fd_grad<P: Problem + ?Sized>(p: &P, x: &[f64]) -> Option<Grad> {
    let (lo, hi) = (p.lower(), p.upper());
    let n = p.n();
    let e0 = p.eval(x)?;
    let mut df = vec![0.0; n];
    let mut dg = vec![vec![0.0; n]; p.m()];
    for j in 0..n {
        let h = 1e-6 * x[j].abs().max(1.0);
        let mut xp = x.to_vec();
        let mut xm = x.to_vec();
        xp[j] = (x[j] + h).min(hi[j]);
        xm[j] = (x[j] - h).max(lo[j]);
        let ep = if xp[j] > x[j] { p.eval(&xp) } else { None };
        let em = if xm[j] < x[j] { p.eval(&xm) } else { None };
        let (a, b, ha, hb) = match (&ep, &em) {
            (Some(a), Some(b)) => (a, b, xp[j] - x[j], x[j] - xm[j]),
            (Some(a), None) => (a, &e0, xp[j] - x[j], 0.0),
            (None, Some(b)) => (&e0, b, 0.0, x[j] - xm[j]),
            (None, None) => return None,
        };
        let w = ha + hb;
        df[j] = (a.f - b.f) / w;
        for i in 0..dg.len() {
            dg[i][j] = (a.g[i] - b.g[i]) / w;
        }
    }
    Some(Grad { df, dg })
}

#[derive(Clone, Debug)]
pub struct Options {
    pub tol: f64,
    pub max_iter: usize,
    /// Constraint violation accepted at the solution.
    pub feas_tol: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tol: 1e-10,
            max_iter: 300,
            feas_tol: 1e-9,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Converged,
    MaxIterations,
    LineSearchFailed,
    /// The starting point could not be evaluated.
    BadStart,
}

#[derive(Clone, Debug)]
pub struct Solution {
    pub x: Vec<f64>,
    pub f: f64,
    pub g: Vec<f64>,
    /// Multipliers of `g_i <= 0` (non-negative).
    pub lambda: Vec<f64>,
    pub iterations: usize,
    pub status: Status,
    pub max_violation: f64,
}

impl Solution {
    pub fn success(&self, feas_tol: f64) -> bool {
        self.status == Status::Converged && self.max_violation <= feas_tol
    }
}

const RHO: f64 = 1e4;

struct Qp {
    d: Vec<f64>,
    lam_g: Vec<f64>,
}

/// Solve the elastic QP for the step `d` and the constraint multipliers.
fn solve_qp(
    b_chol: &Mat,
    gf: &[f64],
    gj: &Mat,
    g: &[f64],
    x: &[f64],
    lo: &[f64],
    hi: &[f64],
) -> Qp {
    let n = x.len();
    let m = g.len();
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut rhs: Vec<f64> = Vec::new();
    for i in 0..m {
        let mut a = gj[i].clone();
        if g[i] > 0.0 {
            a.push(g[i]);
            rhs.push(0.0);
        } else {
            a.push(0.0);
            rhs.push(-g[i]);
        }
        rows.push(a);
    }
    for j in 0..n {
        let mut up = vec![0.0; n + 1];
        up[j] = 1.0;
        rows.push(up);
        rhs.push(hi[j] - x[j]);
        let mut dn = vec![0.0; n + 1];
        dn[j] = -1.0;
        rows.push(dn);
        rhs.push(x[j] - lo[j]);
    }
    let mut xi_up = vec![0.0; n + 1];
    xi_up[n] = 1.0;
    rows.push(xi_up);
    rhs.push(1.0);
    let mut xi_dn = vec![0.0; n + 1];
    xi_dn[n] = -1.0;
    rows.push(xi_dn);
    rhs.push(0.0);

    let hinv = |v: &[f64]| -> Vec<f64> {
        let mut out = chol_solve(b_chol, &v[..n]);
        out.push(v[n] / RHO);
        out
    };
    let mut q = gf.to_vec();
    q.push(-RHO);
    let ha: Vec<Vec<f64>> = rows.iter().map(|a| hinv(a)).collect();
    let hq = hinv(&q);
    let k = rows.len();
    let mut mm = vec![vec![0.0; k]; k];
    for i in 0..k {
        for j in 0..=i {
            let v = dot(&rows[i], &ha[j]);
            mm[i][j] = v;
            mm[j][i] = v;
        }
    }
    let r: Vec<f64> = (0..k).map(|i| dot(&rows[i], &hq) + rhs[i]).collect();
    let lam = nnqp(&mm, &r);
    let mut t = q.clone();
    for (a, &l) in rows.iter().zip(&lam) {
        if l != 0.0 {
            for c in 0..=n {
                t[c] += l * a[c];
            }
        }
    }
    let z = hinv(&t);
    Qp {
        d: z[..n].iter().map(|v| -v).collect(),
        lam_g: lam[..m].to_vec(),
    }
}

fn violation(g: &[f64]) -> f64 {
    g.iter().fold(0.0_f64, |m, &v| m.max(v))
}

fn merit(e: &Eval, mu: &[f64]) -> f64 {
    e.f + e
        .g
        .iter()
        .zip(mu)
        .map(|(&g, &m)| m * g.max(0.0))
        .sum::<f64>()
}

pub fn minimize<P: Problem + ?Sized>(p: &P, x0: &[f64], o: &Options) -> Solution {
    let n = p.n();
    let m = p.m();
    let (lo, hi) = (p.lower(), p.upper());
    let mut x: Vec<f64> = x0
        .iter()
        .zip(lo.iter().zip(&hi))
        .map(|(&v, (&l, &h))| v.clamp(l, h))
        .collect();
    let Some(mut e) = p.eval(&x) else {
        return Solution {
            x,
            f: f64::NAN,
            g: vec![],
            lambda: vec![0.0; m],
            iterations: 0,
            status: Status::BadStart,
            max_violation: f64::INFINITY,
        };
    };
    let mut b = identity(n);
    let mut mu = vec![0.0; m];
    let mut lam = vec![0.0; m];
    let mut status = Status::MaxIterations;
    let mut iters = 0;
    let mut resets = 0;
    for it in 0..o.max_iter {
        iters = it + 1;
        let Some(gr) = p.grad(&x) else {
            status = Status::LineSearchFailed;
            break;
        };
        let chol = cholesky(&b).unwrap_or_else(|| {
            b = identity(n);
            cholesky(&b).unwrap()
        });
        let qp = solve_qp(&chol, &gr.df, &gr.dg, &e.g, &x, &lo, &hi);
        lam = qp.lam_g.clone();
        let d = qp.d;
        let dn = norm_inf(&d);
        let viol = violation(&e.g).max(0.0);
        if dn <= o.tol.max(1e-9) && viol <= o.feas_tol {
            status = Status::Converged;
            break;
        }
        for i in 0..m {
            mu[i] = lam[i].abs().max(0.5 * (mu[i] + lam[i].abs()));
        }
        let phi0 = merit(&e, &mu);
        let dphi = dot(&gr.df, &d)
            - e.g
                .iter()
                .zip(&mu)
                .map(|(&g, &u)| u * g.max(0.0))
                .sum::<f64>();
        let dphi = if dphi < -1e-16 { dphi } else { -1e-16 };
        let mut alpha = 1.0;
        let mut accepted = None;
        for _ in 0..40 {
            let xn: Vec<f64> = (0..n)
                .map(|j| (x[j] + alpha * d[j]).clamp(lo[j], hi[j]))
                .collect();
            if let Some(en) = p.eval(&xn) {
                if merit(&en, &mu) <= phi0 + 1e-4 * alpha * dphi + 1e-14 * phi0.abs() {
                    accepted = Some((xn, en));
                    break;
                }
            }
            alpha *= 0.5;
        }
        let Some((xn, en)) = accepted else {
            if resets < 3 && b != identity(n) {
                b = identity(n);
                resets += 1;
                continue;
            }
            status = Status::LineSearchFailed;
            break;
        };
        // BFGS update with the Lagrangian gradient difference.
        let Some(gn) = p.grad(&xn) else {
            x = xn;
            e = en;
            status = Status::LineSearchFailed;
            break;
        };
        let lag = |gr: &Grad| -> Vec<f64> {
            (0..n)
                .map(|j| gr.df[j] + (0..m).map(|i| lam[i] * gr.dg[i][j]).sum::<f64>())
                .collect()
        };
        let (l0, l1) = (lag(&gr), lag(&gn));
        let s: Vec<f64> = (0..n).map(|j| xn[j] - x[j]).collect();
        let y: Vec<f64> = (0..n).map(|j| l1[j] - l0[j]).collect();
        let bs = mat_vec(&b, &s);
        let sbs = dot(&s, &bs);
        let sy = dot(&s, &y);
        if sbs > 1e-300 {
            let theta = if sy >= 0.2 * sbs {
                1.0
            } else {
                0.8 * sbs / (sbs - sy)
            };
            let yt: Vec<f64> = (0..n)
                .map(|j| theta * y[j] + (1.0 - theta) * bs[j])
                .collect();
            let sy2 = dot(&s, &yt);
            if sy2 > 1e-300 {
                for i in 0..n {
                    for j in 0..n {
                        b[i][j] += yt[i] * yt[j] / sy2 - bs[i] * bs[j] / sbs;
                    }
                }
            }
        }
        let df = (en.f - e.f).abs();
        let v_new = violation(&en.g).max(0.0);
        let step = norm_inf(&s);
        x = xn;
        e = en;
        if df <= 1e-2 * o.tol * e.f.abs().max(1.0) && step <= 1e-6 && v_new <= o.feas_tol {
            // Last QP was at the previous point; refresh multipliers at the new one below.
            status = Status::Converged;
            if let Some(g2) = p.grad(&x) {
                let chol = cholesky(&b).unwrap_or_else(|| cholesky(&identity(n)).unwrap());
                lam = solve_qp(&chol, &g2.df, &g2.dg, &e.g, &x, &lo, &hi).lam_g;
            }
            break;
        }
    }
    let mv = violation(&e.g).max(0.0);
    Solution {
        x,
        f: e.f,
        g: e.g,
        lambda: lam,
        iterations: iters,
        status,
        max_violation: mv,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Projection of a point onto a half-space.
    struct Quad;
    impl Problem for Quad {
        fn n(&self) -> usize {
            2
        }
        fn m(&self) -> usize {
            1
        }
        fn lower(&self) -> Vec<f64> {
            vec![-10.0; 2]
        }
        fn upper(&self) -> Vec<f64> {
            vec![10.0; 2]
        }
        fn eval(&self, x: &[f64]) -> Option<Eval> {
            Some(Eval {
                f: (x[0] - 1.0).powi(2) + (x[1] - 2.5).powi(2),
                g: vec![x[0] + x[1] - 2.0],
            })
        }
    }

    #[test]
    fn linear_inequality_active() {
        let s = minimize(&Quad, &[5.0, 5.0], &Options::default());
        assert_eq!(s.status, Status::Converged);
        // Projection of (1, 2.5) onto x0 + x1 <= 2 is (0.25, 1.75); multiplier 2 * 0.75 = 1.5.
        assert!(
            (s.x[0] - 0.25).abs() < 1e-7 && (s.x[1] - 1.75).abs() < 1e-7,
            "{:?}",
            s.x
        );
        assert!((s.lambda[0] - 1.5).abs() < 1e-5, "{:?}", s.lambda);
    }

    /// Rosenbrock inside the unit disc: the textbook SQP test (optimum on the circle).
    struct RosenDisc;
    impl Problem for RosenDisc {
        fn n(&self) -> usize {
            2
        }
        fn m(&self) -> usize {
            1
        }
        fn lower(&self) -> Vec<f64> {
            vec![-2.0, -2.0]
        }
        fn upper(&self) -> Vec<f64> {
            vec![0.5, 2.0]
        }
        fn eval(&self, x: &[f64]) -> Option<Eval> {
            Some(Eval {
                f: 100.0 * (x[1] - x[0] * x[0]).powi(2) + (1.0 - x[0]).powi(2),
                g: vec![x[0] * x[0] + x[1] * x[1] - 1.0],
            })
        }
    }

    #[test]
    fn rosenbrock_disc_with_bound() {
        let s = minimize(&RosenDisc, &[-1.0, 1.0], &Options::default());
        // Bound x0 <= 0.5 is active: x = (0.5, 0.25), f = 0.25.
        assert!(
            (s.x[0] - 0.5).abs() < 1e-7 && (s.x[1] - 0.25).abs() < 1e-6,
            "{:?} {:?}",
            s.x,
            s.status
        );
        assert!((s.f - 0.25).abs() < 1e-8);
    }

    struct Infeasible;
    impl Problem for Infeasible {
        fn n(&self) -> usize {
            1
        }
        fn m(&self) -> usize {
            1
        }
        fn lower(&self) -> Vec<f64> {
            vec![0.0]
        }
        fn upper(&self) -> Vec<f64> {
            vec![4.0]
        }
        fn eval(&self, x: &[f64]) -> Option<Eval> {
            // Starts infeasible: needs x >= 2; the solver must walk into the feasible region.
            Some(Eval {
                f: x[0],
                g: vec![2.0 - x[0]],
            })
        }
    }

    #[test]
    fn recovers_from_infeasible_start() {
        let s = minimize(&Infeasible, &[0.1], &Options::default());
        assert!(s.success(1e-9), "{:?}", s);
        assert!((s.x[0] - 2.0).abs() < 1e-8);
        assert!((s.lambda[0] - 1.0).abs() < 1e-6);
    }
}
