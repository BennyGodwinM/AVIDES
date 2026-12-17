//! Constrained airfoil design after Campbell, "An Approach to Constrained Aerodynamic Design
//! with Application to Airfoils", NASA TP-3260 (1992).
//!
//! What is taken from the paper, and what is not:
//!
//! * The idea that a design carries flow constraints (lift, pitching moment) and geometric
//!   constraints (maximum thickness) at once, with a one-sided pitching-moment constraint
//!   (Campbell: "no more negative than -0.15", pp. 8 to 9).
//! * The composite drag objective that charges the pitching moment as trim drag,
//!   `cd~ = cd + c1 |cm|` (Eq. 18, p. 16; `c1` depends on the stability of the aircraft and is
//!   "on the order of 0.01"). Default [`DesignSpec::c1`] = 0.01.
//! * The successive constraint release (SCR) strategy (pp. 15 to 17): start with the one-sided
//!   moment constraint at 0, release it step by step while the constraints are met, and stop at
//!   the first minimum of `cd~` ([`scr_sweep`]).
//!
//! What is not: Campbell's inverse method works on target pressure distributions with the DISC
//! surface-curvature update and an Euler/boundary-layer solver (transonic, wave drag, glove
//! constraints, Eq. 1 to 17). That machinery needs a CFD code and is out of scope. Here the
//! shape is the CST vector, the analysis is the screening model in [`crate::model`] and the
//! optimizer is the SLSQP in `acd-opt`, so the result is a *direct* constrained optimisation with
//! Campbell's constraint set and objective, not a reproduction of DISC.
use crate::geometry::{Airfoil, Cst};
use crate::model::{cd0_estimate, Conditions, CD_CL_K, VISCOUS_LIFT_FACTOR};
use crate::panel::PanelSolution;
use crate::{AirfoilError, Result};
use acd_opt::slsqp::{minimize, Eval, Grad, Options, Problem, Status};

#[derive(Clone, Debug)]
pub struct DesignSpec {
    /// Design lift coefficient (met by solving the angle of attack).
    pub cl: f64,
    /// Maximum thickness bounds, chord fraction. Equal values give an equality in effect.
    pub t_c_min: f64,
    pub t_c_max: f64,
    /// One-sided pitching-moment constraint: `cm >= cm_min` (cm about the quarter chord).
    pub cm_min: f64,
    /// Trim-drag weight in Campbell Eq. 18.
    pub c1: f64,
    /// Geometric limits that stand in for Campbell's local-thickness and leading-edge-radius
    /// constraints: maximum camber (chord fraction) and the chordwise position of maximum
    /// thickness. Without them the screening model, which has no penalty for adverse pressure
    /// gradients, drives the shape to unrealistic reflexed camber.
    pub camber_max: f64,
    pub x_t_max: f64,
    /// Optional floor on the estimated maximum lift coefficient.
    pub cl_max_min: Option<f64>,
    pub conditions: Conditions,
    /// Bernstein order per surface (coefficients per surface = order + 1).
    pub order: usize,
    /// NACA designation used for the starting shape.
    pub start: String,
}

impl Default for DesignSpec {
    fn default() -> Self {
        Self {
            cl: 0.5,
            t_c_min: 0.12,
            t_c_max: 0.15,
            cm_min: -0.10,
            c1: 0.01,
            camber_max: 0.05,
            x_t_max: 0.45,
            cl_max_min: None,
            conditions: Conditions::default(),
            order: 5,
            start: "2412".into(),
        }
    }
}

const NPAN: usize = 61;

/// Everything the design step needs from one shape.
#[derive(Clone, Debug)]
pub struct Eval1 {
    pub t_c: f64,
    pub x_t: f64,
    pub alpha_deg: f64,
    pub cm: f64,
    pub cd: f64,
    /// Campbell Eq. 18 composite drag.
    pub cd_tilde: f64,
    pub cl_max: f64,
    pub camber: f64,
    pub min_gap: f64,
}

fn thickness_peak(c: &Cst) -> (f64, f64) {
    // Sample, then refine the peak with a parabola through its neighbours (smooth in the coefficients).
    let n = 400;
    let th = |i: usize| {
        let x = i as f64 / n as f64;
        c.y_upper(x) - c.y_lower(x)
    };
    let (mut bi, mut bt) = (1, f64::MIN);
    for i in 1..n {
        let t = th(i);
        if t > bt {
            bt = t;
            bi = i;
        }
    }
    let (a, b, d) = (th(bi - 1), th(bi), th(bi + 1));
    let den = a - 2.0 * b + d;
    if den < -1e-14 {
        let s = 0.5 * (a - d) / den;
        (b - 0.25 * (a - d) * s, (bi as f64 + s) / n as f64)
    } else {
        (b, bi as f64 / n as f64)
    }
}

pub fn evaluate(c: &Cst, spec: &DesignSpec) -> Result<Eval1> {
    let af = c.to_airfoil("cst", NPAN)?;
    let ps = PanelSolution::solve(&af)?;
    let (p0, p4) = (ps.at(0.0), ps.at(4.0));
    let a_inv = (p4.cl - p0.cl) / 4.0;
    // Viscous-corrected lift is VISCOUS_LIFT_FACTOR times the panel lift (see `model`).
    let alpha = (spec.cl / VISCOUS_LIFT_FACTOR - p0.cl) / a_inv;
    let cm = ps.at(alpha).cm_c4;
    let (t_c, x_t) = thickness_peak(c);
    let cl0 = VISCOUS_LIFT_FACTOR * p0.cl;
    let cd = cd0_estimate(t_c, x_t, &spec.conditions) + CD_CL_K * (spec.cl - cl0).powi(2);
    let cd_tilde = cd + spec.c1 * (cm * cm + 1e-8).sqrt();
    let cl_max = crate::model::cl_max_estimate(t_c, cl0, spec.conditions.reynolds);
    let min_gap = (1..=40)
        .map(|i| {
            let x = 0.02 * i as f64;
            c.y_upper(x) - c.y_lower(x)
        })
        .fold(f64::MAX, f64::min);
    let camber = (1..=100)
        .map(|i| {
            let x = 0.01 * i as f64;
            (0.5 * (c.y_upper(x) + c.y_lower(x))).abs()
        })
        .fold(0.0, f64::max);
    Ok(Eval1 {
        camber,
        t_c,
        x_t,
        alpha_deg: alpha,
        cm,
        cd,
        cd_tilde,
        cl_max,
        min_gap,
    })
}

struct Prob<'a> {
    spec: &'a DesignSpec,
    cm_min: f64,
    n: usize,
}

impl Prob<'_> {
    fn shape(&self, x: &[f64]) -> Cst {
        let k = self.n / 2;
        Cst {
            upper: x[..k].to_vec(),
            lower: x[k..].to_vec(),
            dz_te: 0.0,
        }
    }
    fn all(&self, x: &[f64]) -> Vec<f64> {
        let big = 1.0;
        match evaluate(&self.shape(x), self.spec) {
            Ok(e) => {
                let mut v = vec![
                    e.cd_tilde,
                    self.spec.t_c_min - e.t_c,
                    e.t_c - self.spec.t_c_max,
                    self.cm_min - e.cm,
                    -e.min_gap,
                    e.camber - self.spec.camber_max,
                    e.x_t - self.spec.x_t_max,
                ];
                if let Some(m) = self.spec.cl_max_min {
                    v.push(m - e.cl_max);
                }
                v
            }
            Err(_) => vec![big; 7 + usize::from(self.spec.cl_max_min.is_some())],
        }
    }
}

impl Problem for Prob<'_> {
    fn n(&self) -> usize {
        self.n
    }
    fn n_ineq(&self) -> usize {
        6 + usize::from(self.spec.cl_max_min.is_some())
    }
    fn bounds(&self) -> (Vec<f64>, Vec<f64>) {
        let k = self.n / 2;
        let mut lo = vec![-0.8; self.n];
        let mut hi = vec![0.8; self.n];
        // Round nose: upper A0 positive, lower A0 negative (LE radius = A0^2/2 > 0).
        lo[0] = 0.05;
        hi[k] = -0.02;
        (lo, hi)
    }
    fn eval(&mut self, x: &[f64]) -> Eval {
        let v = self.all(x);
        Eval {
            f: v[0],
            g: v[1..].to_vec(),
            h: vec![],
        }
    }
    fn grad(&mut self, x: &[f64]) -> Grad {
        let jac = acd_opt::fd::jacobian(|p| self.all(p), x, 1e-3);
        Grad {
            df: jac[0].clone(),
            dg: jac[1..].to_vec(),
            dh: vec![],
        }
    }
}

#[derive(Clone, Debug)]
pub struct DesignResult {
    pub cst: Cst,
    pub initial: Eval1,
    pub result: Eval1,
    pub feasible: bool,
    pub iterations: usize,
    pub n_eval: usize,
    pub status: String,
    pub cm_floor: f64,
}

fn start_vector(spec: &DesignSpec) -> Result<Vec<f64>> {
    let af = crate::geometry::naca(&spec.start, 80, true)?;
    let c = Cst::fit(&af, spec.order)?;
    let mut x = c.upper;
    x.extend(c.lower);
    Ok(x)
}

fn feasible(e: &Eval1, spec: &DesignSpec, cm_floor: f64) -> bool {
    let tol = 2e-4;
    e.t_c >= spec.t_c_min - tol
        && e.t_c <= spec.t_c_max + tol
        && e.cm >= cm_floor - 1e-3
        && e.min_gap >= -1e-4
        && e.camber <= spec.camber_max + 5e-4
        && e.x_t <= spec.x_t_max + 5e-3
        && spec.cl_max_min.is_none_or(|m| e.cl_max >= m - 1e-3)
}

/// Solve the constrained problem with the pitching-moment floor at `cm_floor`, from `x0`.
pub fn design_from(
    spec: &DesignSpec,
    cm_floor: f64,
    x0: &[f64],
) -> Result<(DesignResult, Vec<f64>)> {
    if spec.t_c_min > spec.t_c_max || spec.t_c_min <= 0.0 {
        return Err(AirfoilError::Invalid(
            "t_c_min must be in (0, t_c_max]".into(),
        ));
    }
    let n = x0.len();
    let mut p = Prob {
        spec,
        cm_min: cm_floor,
        n,
    };
    let k = n / 2;
    let init = evaluate(&Cst::new(x0[..k].to_vec(), x0[k..].to_vec(), 0.0)?, spec)?;
    let out = minimize(
        &mut p,
        x0,
        &Options {
            max_iter: 150,
            tol: 1e-7,
            verbose: false,
        },
    );
    let cst = Cst::new(out.x[..k].to_vec(), out.x[k..].to_vec(), 0.0)?;
    let res = evaluate(&cst, spec)?;
    let ok = feasible(&res, spec, cm_floor);
    Ok((
        DesignResult {
            cst,
            initial: init,
            result: res,
            feasible: ok,
            iterations: out.iterations,
            n_eval: out.n_eval,
            status: match out.status {
                Status::Converged => "converged".into(),
                Status::MaxIter => "max iterations".into(),
                Status::LineSearchFailed => "line search failed".into(),
            },
            cm_floor,
        },
        out.x,
    ))
}

/// Constrained design with the pitching-moment floor at `spec.cm_min`.
pub fn design(spec: &DesignSpec) -> Result<DesignResult> {
    let x0 = start_vector(spec)?;
    Ok(design_from(spec, spec.cm_min, &x0)?.0)
}

#[derive(Clone, Debug)]
pub struct ScrRow {
    pub cm_floor: f64,
    pub cd_tilde: f64,
    pub cd: f64,
    pub cm: f64,
    pub feasible: bool,
}

/// Successive constraint release (Campbell pp. 15 to 17): the one-sided pitching-moment
/// constraint starts at 0 and is released in `steps` equal increments toward `spec.cm_min`;
/// the sweep stops at the first feasible minimum of `cd~` (Campbell: "this process continues as
/// long as the resulting values of cd~ are decreasing"). Returns the rows and the best design.
pub fn scr_sweep(spec: &DesignSpec, steps: usize) -> Result<(Vec<ScrRow>, DesignResult)> {
    scr_sweep_from(spec, steps, &start_vector(spec)?)
}

/// `scr_sweep` from a given CST start vector (upper then lower coefficients).
pub fn scr_sweep_from(
    spec: &DesignSpec,
    steps: usize,
    x0: &[f64],
) -> Result<(Vec<ScrRow>, DesignResult)> {
    let steps = steps.max(1);
    let mut x = x0.to_vec();
    let mut rows: Vec<ScrRow> = vec![];
    let mut best: Option<DesignResult> = None;
    for s in 0..=steps {
        let floor = spec.cm_min * s as f64 / steps as f64;
        let (d, xn) = design_from(spec, floor, &x)?;
        x = xn;
        rows.push(ScrRow {
            cm_floor: floor,
            cd_tilde: d.result.cd_tilde,
            cd: d.result.cd,
            cm: d.result.cm,
            feasible: d.feasible,
        });
        if d.feasible {
            let better = best
                .as_ref()
                .is_none_or(|b| d.result.cd_tilde < b.result.cd_tilde - 1e-7);
            if better {
                best = Some(d);
            } else {
                break;
            }
        }
    }
    let best = best.ok_or_else(|| {
        AirfoilError::Invalid(
            "no feasible design even with the moment constraint released to cm_min; relax the thickness or lift constraint".into(),
        )
    })?;
    Ok((rows, best))
}

impl DesignResult {
    pub fn airfoil(&self, name: &str, n: usize) -> Result<Airfoil> {
        self.cst.to_airfoil(name, n)
    }
}
