//! SQP optimizer in the SLSQP family (see the crate docs).

use crate::qp;

/// Per-iteration callback: `(iteration, x, f, violation) -> keep_going`.
pub type IterCallback<'a> = dyn FnMut(usize, &[f64], f64, f64) -> bool + 'a;

/// QP step result: step, inequality multipliers, equality multipliers, elastic slack.
type Step = (Vec<f64>, Vec<f64>, Vec<f64>, f64);

/// `min f(x)  s.t.  g(x) <= 0,  h(x) = 0,  lo <= x <= hi`.
pub trait Problem {
    fn n(&self) -> usize;
    /// Number of inequality constraints `g`.
    fn n_ineq(&self) -> usize {
        0
    }
    /// Number of equality constraints `h`.
    fn n_eq(&self) -> usize {
        0
    }
    /// Lower and upper bounds (use `f64::NEG_INFINITY` / `f64::INFINITY` for none).
    fn bounds(&self) -> (Vec<f64>, Vec<f64>);
    /// Objective, inequality and equality values.
    fn eval(&mut self, x: &[f64]) -> Eval;
    /// Gradient and Jacobians (rows = constraints).
    fn grad(&mut self, x: &[f64]) -> Grad;
}

#[derive(Clone, Debug, Default)]
pub struct Eval {
    pub f: f64,
    pub g: Vec<f64>,
    pub h: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Grad {
    pub df: Vec<f64>,
    pub dg: Vec<Vec<f64>>,
    pub dh: Vec<Vec<f64>>,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub max_iter: usize,
    /// Convergence tolerance on the step and the constraint violation.
    pub tol: f64,
    /// Called after every accepted iteration with `(iteration, x, f, violation)`; return `false` to cancel.
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_iter: 300,
            tol: 1e-9,
            verbose: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Converged,
    MaxIter,
    /// The line search could not find an improving step (usually an inconsistent problem).
    LineSearchFailed,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub x: Vec<f64>,
    pub f: f64,
    pub g: Vec<f64>,
    pub h: Vec<f64>,
    /// Multipliers for `g` (>= 0) and `h`.
    pub lambda_g: Vec<f64>,
    pub lambda_h: Vec<f64>,
    pub violation: f64,
    pub iterations: usize,
    pub n_eval: usize,
    pub status: Status,
    /// Objective after each accepted iteration.
    pub history: Vec<f64>,
}

fn violation(e: &Eval) -> f64 {
    e.g.iter().map(|v| v.max(0.0)).sum::<f64>() + e.h.iter().map(|v| v.abs()).sum::<f64>()
}

fn clip(x: &mut [f64], lo: &[f64], hi: &[f64]) {
    for i in 0..x.len() {
        x[i] = x[i].clamp(lo[i], hi[i]);
    }
}

pub fn minimize<P: Problem>(p: &mut P, x0: &[f64], opt: &Options) -> Outcome {
    minimize_with(p, x0, opt, &mut |_, _, _, _| true)
}

/// Like [`minimize`], with a per-iteration callback `(iter, x, f, violation) -> keep_going`.
pub fn minimize_with<P: Problem>(
    p: &mut P,
    x0: &[f64],
    opt: &Options,
    cb: &mut IterCallback,
) -> Outcome {
    let n = p.n();
    let (lo, hi) = p.bounds();
    let mut x = x0.to_vec();
    clip(&mut x, &lo, &hi);
    let mut n_eval = 1;
    let mut e = p.eval(&x);
    let mut gr = p.grad(&x);
    let mut b: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| f64::from(i == j)).collect())
        .collect();
    let (mg, mh) = (e.g.len(), e.h.len());
    let mut lam_g = vec![0.0; mg];
    let mut lam_h = vec![0.0; mh];
    let mut merit_mu = 1.0f64;
    let mut history = vec![e.f];
    let mut status = Status::MaxIter;
    let mut iters = 0;
    for it in 1..=opt.max_iter {
        iters = it;
        let (d, lg, lh, infeas_t) = qp_step(&b, &gr, &e, &x, &lo, &hi, merit_mu);
        lam_g = lg;
        lam_h = lh;
        let dn = d.iter().fold(0.0f64, |s, v| s.max(v.abs()));
        let viol = violation(&e);
        let scale = 1.0 + x.iter().fold(0.0f64, |s, v| s.max(v.abs()));
        if dn <= opt.tol * scale && viol <= opt.tol.max(1e-9) * 10.0 {
            status = Status::Converged;
            break;
        }
        // Penalty large enough that the step is a descent direction of the merit function.
        let lmax = lam_g
            .iter()
            .chain(&lam_h)
            .fold(0.0f64, |s, v| s.max(v.abs()));
        merit_mu = merit_mu.max(1.5 * lmax + 1.0);
        let df_d: f64 = gr.df.iter().zip(&d).map(|(a, b)| a * b).sum();
        let phi0 = e.f + merit_mu * viol;
        let dir = df_d - merit_mu * (viol - infeas_t.min(viol));
        let mut alpha = 1.0;
        let mut accepted = None;
        for _ in 0..30 {
            let mut xn: Vec<f64> = x.iter().zip(&d).map(|(a, b)| a + alpha * b).collect();
            clip(&mut xn, &lo, &hi);
            let en = p.eval(&xn);
            n_eval += 1;
            let phi = en.f + merit_mu * violation(&en);
            if phi.is_finite() && phi <= phi0 + 1e-4 * alpha * dir.min(0.0) {
                accepted = Some((xn, en, alpha));
                break;
            }
            alpha *= 0.5;
        }
        let Some((xn, en, alpha)) = accepted else {
            if dn <= 1e-6 * scale {
                status = Status::Converged;
            } else if b
                .iter()
                .enumerate()
                .any(|(i, r)| r.iter().enumerate().any(|(j, &v)| v != f64::from(i == j)))
            {
                // Reset the Hessian once and retry.
                b = (0..n)
                    .map(|i| (0..n).map(|j| f64::from(i == j)).collect())
                    .collect();
                continue;
            } else {
                status = Status::LineSearchFailed;
            }
            break;
        };
        let grn = p.grad(&xn);
        // Damped BFGS on the Lagrangian gradient difference.
        let lag = |g: &Grad| -> Vec<f64> {
            let mut v = g.df.clone();
            for (l, row) in lam_g.iter().zip(&g.dg) {
                for k in 0..n {
                    v[k] += l * row[k];
                }
            }
            for (l, row) in lam_h.iter().zip(&g.dh) {
                for k in 0..n {
                    v[k] += l * row[k];
                }
            }
            v
        };
        let (l0, l1) = (lag(&gr), lag(&grn));
        let s: Vec<f64> = xn.iter().zip(&x).map(|(a, b)| a - b).collect();
        let y: Vec<f64> = l1.iter().zip(&l0).map(|(a, b)| a - b).collect();
        bfgs(&mut b, &s, &y);
        let _ = alpha;
        x = xn;
        e = en;
        gr = grn;
        history.push(e.f);
        if !cb(it, &x, e.f, violation(&e)) {
            break;
        }
    }
    let violation = violation(&e);
    Outcome {
        f: e.f,
        g: e.g,
        h: e.h,
        x,
        lambda_g: lam_g,
        lambda_h: lam_h,
        violation,
        iterations: iters,
        n_eval,
        status,
        history,
    }
}

/// Powell-damped BFGS update of `b` for step `s` and gradient change `y`.
fn bfgs(b: &mut [Vec<f64>], s: &[f64], y: &[f64]) {
    let n = s.len();
    let bs: Vec<f64> = (0..n)
        .map(|i| (0..n).map(|j| b[i][j] * s[j]).sum())
        .collect();
    let sbs: f64 = s.iter().zip(&bs).map(|(a, b)| a * b).sum();
    let sy: f64 = s.iter().zip(y).map(|(a, b)| a * b).sum();
    if sbs <= 1e-30 {
        return;
    }
    let theta = if sy >= 0.2 * sbs {
        1.0
    } else {
        0.8 * sbs / (sbs - sy)
    };
    let r: Vec<f64> = (0..n)
        .map(|i| theta * y[i] + (1.0 - theta) * bs[i])
        .collect();
    let sr: f64 = s.iter().zip(&r).map(|(a, b)| a * b).sum();
    if sr <= 1e-30 {
        return;
    }
    for i in 0..n {
        for j in 0..n {
            b[i][j] += r[i] * r[j] / sr - bs[i] * bs[j] / sbs;
        }
    }
}

/// Elastic QP subproblem. Returns the step, multipliers, and the elastic slack (linearised
/// violation left after the step).
fn qp_step(
    b: &[Vec<f64>],
    gr: &Grad,
    e: &Eval,
    x: &[f64],
    lo: &[f64],
    hi: &[f64],
    rho: f64,
) -> Step {
    let n = x.len();
    let nz = n + 1;
    let mut h = vec![vec![0.0; nz]; nz];
    for i in 0..n {
        h[i][..n].copy_from_slice(&b[i]);
        h[i][i] += 1e-10;
    }
    h[n][n] = 1e-6;
    let mut q = gr.df.clone();
    q.push(rho.max(10.0) * 10.0);
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut rhs: Vec<f64> = Vec::new();
    let row = |v: &[f64], tc: f64| {
        let mut r = v.to_vec();
        r.push(tc);
        r
    };
    for (i, g) in e.g.iter().enumerate() {
        a.push(row(&gr.dg[i], -1.0));
        rhs.push(-g);
    }
    for (j, hv) in e.h.iter().enumerate() {
        a.push(row(&gr.dh[j], -1.0));
        rhs.push(-hv);
        let neg: Vec<f64> = gr.dh[j].iter().map(|v| -v).collect();
        a.push(row(&neg, -1.0));
        rhs.push(*hv);
    }
    let n_cons_rows = a.len();
    for k in 0..n {
        if hi[k].is_finite() {
            let mut r = vec![0.0; nz];
            r[k] = 1.0;
            a.push(r);
            rhs.push(hi[k] - x[k]);
        }
        if lo[k].is_finite() {
            let mut r = vec![0.0; nz];
            r[k] = -1.0;
            a.push(r);
            rhs.push(x[k] - lo[k]);
        }
    }
    let mut r = vec![0.0; nz];
    r[n] = -1.0;
    a.push(r);
    rhs.push(0.0);
    let t0 =
        e.g.iter()
            .copied()
            .chain(e.h.iter().map(|v| v.abs()))
            .fold(0.0f64, f64::max);
    let mut z0 = vec![0.0; nz];
    z0[n] = t0;
    let res = qp::solve(&h, &q, &a, &rhs, &z0);
    let _ = n_cons_rows;
    let mut it = res.mu.iter();
    let lg: Vec<f64> = (0..e.g.len()).map(|_| *it.next().unwrap()).collect();
    let lh: Vec<f64> = (0..e.h.len())
        .map(|_| it.next().unwrap() - it.next().unwrap())
        .collect();
    (res.z[..n].to_vec(), lg, lh, res.z[n])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct F<FF: Fn(&[f64]) -> Eval + 'static> {
        n: usize,
        lo: Vec<f64>,
        hi: Vec<f64>,
        ng: usize,
        nh: usize,
        f: FF,
    }
    impl<FF: Fn(&[f64]) -> Eval + 'static> Problem for F<FF> {
        fn n(&self) -> usize {
            self.n
        }
        fn n_ineq(&self) -> usize {
            self.ng
        }
        fn n_eq(&self) -> usize {
            self.nh
        }
        fn bounds(&self) -> (Vec<f64>, Vec<f64>) {
            (self.lo.clone(), self.hi.clone())
        }
        fn eval(&mut self, x: &[f64]) -> Eval {
            (self.f)(x)
        }
        fn grad(&mut self, x: &[f64]) -> Grad {
            let f = &self.f;
            let fun = |x: &[f64]| {
                let e = f(x);
                let mut v = vec![e.f];
                v.extend(e.g);
                v.extend(e.h);
                v
            };
            let j = crate::fd::jacobian(fun, x, 1e-3);
            Grad {
                df: j[0].clone(),
                dg: j[1..1 + self.ng].to_vec(),
                dh: j[1 + self.ng..].to_vec(),
            }
        }
    }

    #[test]
    fn hs71() {
        // Hock-Schittkowski 71: optimum f = 17.0140173 at (1, 4.743, 3.821, 1.379).
        let mut p = F {
            n: 4,
            lo: vec![1.0; 4],
            hi: vec![5.0; 4],
            ng: 1,
            nh: 1,
            f: |x: &[f64]| Eval {
                f: x[0] * x[3] * (x[0] + x[1] + x[2]) + x[2],
                g: vec![25.0 - x[0] * x[1] * x[2] * x[3]],
                h: vec![x.iter().map(|v| v * v).sum::<f64>() - 40.0],
            },
        };
        let o = minimize(&mut p, &[1.0, 5.0, 5.0, 1.0], &Options::default());
        assert_eq!(o.status, Status::Converged, "{o:?}");
        assert!((o.f - 17.0140173).abs() < 1e-5, "{}", o.f);
        assert!(o.violation < 1e-7);
    }

    #[test]
    fn rosenbrock_disk() {
        // Rosenbrock inside the unit disk: optimum near (0.7864, 0.6177).
        let mut p = F {
            n: 2,
            lo: vec![f64::NEG_INFINITY; 2],
            hi: vec![f64::INFINITY; 2],
            ng: 1,
            nh: 0,
            f: |x: &[f64]| Eval {
                f: (1.0 - x[0]).powi(2) + 100.0 * (x[1] - x[0] * x[0]).powi(2),
                g: vec![x[0] * x[0] + x[1] * x[1] - 1.0],
                h: vec![],
            },
        };
        let o = minimize(&mut p, &[-1.5, 1.5], &Options::default());
        assert!(
            (o.x[0] - 0.7864).abs() < 1e-3 && (o.x[1] - 0.6177).abs() < 1e-3,
            "{o:?}"
        );
    }

    #[test]
    fn infeasible_start_with_bounds() {
        // min x + y s.t. x*y >= 4, x,y in [0.5, 10]: optimum (2,2), f = 4.
        let mut p = F {
            n: 2,
            lo: vec![0.5; 2],
            hi: vec![10.0; 2],
            ng: 1,
            nh: 0,
            f: |x: &[f64]| Eval {
                f: x[0] + x[1],
                g: vec![4.0 - x[0] * x[1]],
                h: vec![],
            },
        };
        let o = minimize(&mut p, &[0.5, 0.5], &Options::default());
        assert!((o.f - 4.0).abs() < 1e-6, "{o:?}");
        assert!((o.lambda_g[0] - 1.0 / 2.0).abs() < 1e-4);
    }
}
