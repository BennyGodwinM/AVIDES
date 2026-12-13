//! Robust design by sample-average approximation.
//!
//! For a candidate wing loading `W/S` the smallest loading that is feasible in a share
//! `reliability` of the samples is the `reliability` quantile of the per-sample required loadings
//! (samples whose boundary does not exist there count as infeasible). The design is then built
//! at that `(W/S, loading)`; its mass is evaluated on every sample and the robust objective
//! (mean, mean + k sigma, or a percentile) is minimised over `W/S` by a grid scan and a
//! golden-section refinement. All samples are common random numbers, so the objective is smooth
//! in `W/S` and the result is reproducible. A second, independent sample set validates the answer.

use crate::model::{Binder, Prepared};
use crate::sampling;
use crate::spec::{RobustObjective, UncertaintySpec};
use crate::stats::{self, Summary};
use crate::study::{self, DesignOut, Progress, RunOptions, StudyError};
use acd_core::Project;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurvePoint {
    pub ws: f64,
    pub loading: Option<f64>,
    pub objective: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RobustResult {
    pub reliability: f64,
    pub objective: String,
    pub ws: f64,
    pub loading: f64,
    /// Feasibility probability on the optimisation samples.
    pub p_feasible: f64,
    /// Feasibility probability on an independent validation sample set, with its 95 % interval.
    pub p_validation: f64,
    pub p_validation_ci: (f64, f64),
    pub mass: Summary,
    pub objective_value: f64,
    pub nominal: DesignOut,
    /// Feasibility probability of the nominal minimum-mass design on the optimisation samples.
    pub nominal_p_feasible: f64,
    /// Robust objective minus the nominal minimum mass, as a percentage of the latter.
    pub mass_penalty_pct: f64,
    pub curve: Vec<CurvePoint>,
    pub samples: usize,
    pub seed: u64,
}

fn objective_of(kind: RobustObjective, m: &[f64]) -> f64 {
    match kind {
        RobustObjective::Mean => stats::mean(m),
        RobustObjective::MeanKSigma { k } => stats::mean(m) + k * stats::sd(m),
        RobustObjective::Percentile { p } => stats::quantile(&stats::sorted_finite(m), p),
    }
}

struct Eval {
    loading: f64,
    objective: f64,
    masses: Vec<f64>,
}

/// Candidate `(ws)`: loading at the target reliability and the robust objective there.
fn evaluate_ws(
    binder: &Binder,
    xs: &[Vec<f64>],
    ws: f64,
    reliability: f64,
    kind: RobustObjective,
) -> Option<Eval> {
    let mut req: Vec<f64> = xs
        .par_iter()
        .map(|x| {
            binder
                .apply(x)
                .and_then(|pp| Prepared::new(&pp).required(ws).0)
                .unwrap_or(f64::INFINITY)
        })
        .collect();
    req.sort_by(|a, b| a.total_cmp(b));
    let k = ((reliability * req.len() as f64).ceil() as usize).clamp(1, req.len());
    let l = req[k - 1];
    if !l.is_finite() {
        return None;
    }
    let loading = l * (1.0 + 1e-9);
    let masses: Vec<f64> = xs
        .par_iter()
        .filter_map(|x| {
            let pp = binder.apply(x)?;
            Prepared::new(&pp).size(ws, loading).map(|s| s.w0)
        })
        .collect();
    if masses.len() < 2 {
        return None;
    }
    Some(Eval {
        loading,
        objective: objective_of(kind, &masses),
        masses,
    })
}

fn feasible_share(binder: &Binder, xs: &[Vec<f64>], ws: f64, loading: f64) -> usize {
    xs.par_iter()
        .filter(|x| {
            binder.apply(x).is_some_and(|pp| {
                let pr = Prepared::new(&pp);
                ws <= pr.cap
                    && pr
                        .required(ws)
                        .0
                        .is_some_and(|r| r <= loading * (1.0 + 1e-12))
            })
        })
        .count()
}

pub fn find(
    p: &Project,
    spec: &UncertaintySpec,
    opts: &RunOptions,
    prog: Option<&Progress>,
) -> Result<RobustResult, StudyError> {
    spec.validate()?;
    let n = opts.samples.unwrap_or(spec.samples).max(10);
    let seed = opts.seed.unwrap_or(spec.seed);
    let reliability = opts.reliability.unwrap_or(spec.reliability);
    let su = study::setup(p, spec, 80)?;
    let cancelled = || prog.is_some_and(|p| p.is_cancelled());

    let nominal_pp = su
        .binder
        .apply(&su.binder.nominal)
        .ok_or_else(|| StudyError::Failed("nominal project could not be rebuilt".into()))?;
    let nominal_pr = Prepared::new(&nominal_pp);
    let nom = nominal_pr.optimum(&su.grid).ok_or_else(|| {
        StudyError::Failed("the nominal project has no feasible design point".into())
    })?;

    let draw = |s: u64| -> Result<Vec<Vec<f64>>, StudyError> {
        let set = sampling::draw(spec, &su.dists, n, s)?;
        Ok((0..n).map(|i| set.row(i).to_vec()).collect())
    };
    let xs = draw(seed)?;

    let g = 41usize;
    let (a, b) = (p.sweep.ws_min.0, p.sweep.ws_max.0);
    let grid: Vec<f64> = (0..g)
        .map(|i| a + (b - a) * i as f64 / (g - 1) as f64)
        .collect();
    if let Some(pg) = prog {
        pg.set_stage("Robust design: scanning W/S", g + 30);
    }
    let mut curve = Vec::new();
    let mut vals = Vec::new();
    for &ws in &grid {
        if cancelled() {
            return Err(StudyError::Cancelled);
        }
        let e = evaluate_ws(&su.binder, &xs, ws, reliability, spec.robust_objective);
        curve.push(CurvePoint {
            ws,
            loading: e.as_ref().map(|e| e.loading),
            objective: e.as_ref().map(|e| e.objective),
        });
        vals.push(e.map_or(f64::INFINITY, |e| e.objective));
        if let Some(pg) = prog {
            pg.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    let (bi, bv) = vals
        .iter()
        .enumerate()
        .min_by(|x, y| x.1.total_cmp(y.1))
        .map(|(i, v)| (i, *v))
        .unwrap();
    if !bv.is_finite() {
        return Err(StudyError::Failed(format!(
            "no design reaches {:.1} % reliability with these distributions; widen the sweep or reduce the spread",
            reliability * 100.0
        )));
    }
    let (mut lo, mut hi) = (grid[bi.saturating_sub(1)], grid[(bi + 1).min(g - 1)]);
    let gr = 0.618_033_988_749_895;
    let f = |ws: f64| -> f64 {
        evaluate_ws(&su.binder, &xs, ws, reliability, spec.robust_objective)
            .map_or(f64::INFINITY, |e| e.objective)
    };
    let (mut c, mut d) = (hi - gr * (hi - lo), lo + gr * (hi - lo));
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..24 {
        if cancelled() {
            return Err(StudyError::Cancelled);
        }
        if fc < fd {
            hi = d;
            d = c;
            fd = fc;
            c = hi - gr * (hi - lo);
            fc = f(c);
        } else {
            lo = c;
            c = d;
            fc = fd;
            d = lo + gr * (hi - lo);
            fd = f(d);
        }
        if let Some(pg) = prog {
            pg.done.fetch_add(1, Ordering::Relaxed);
        }
    }
    let mut ws = 0.5 * (lo + hi);
    if f(ws) > bv {
        ws = grid[bi];
    }
    let e = evaluate_ws(&su.binder, &xs, ws, reliability, spec.robust_objective)
        .ok_or_else(|| StudyError::Failed("robust point lost during refinement".into()))?;

    let in_sample = feasible_share(&su.binder, &xs, ws, e.loading);
    let nominal_in = feasible_share(&su.binder, &xs, nom.ws, nom.loading);
    let xv = draw(seed ^ 0x7A11_DA7E_5EED_0001)?;
    let val = feasible_share(&su.binder, &xv, ws, e.loading);

    Ok(RobustResult {
        reliability,
        objective: spec.robust_objective.label(),
        ws,
        loading: e.loading,
        p_feasible: in_sample as f64 / n as f64,
        p_validation: val as f64 / n as f64,
        p_validation_ci: stats::wilson(val, n),
        mass: Summary::of(&e.masses),
        objective_value: e.objective,
        nominal: DesignOut {
            ws: nom.ws,
            loading: nom.loading,
            w0: nom.sized.w0,
            fuel: nom.sized.fuel,
            empty: nom.sized.empty,
            driver: nom.driver.clone(),
        },
        nominal_p_feasible: nominal_in as f64 / n as f64,
        mass_penalty_pct: 100.0 * (e.objective - nom.sized.w0) / nom.sized.w0,
        curve,
        samples: n,
        seed,
    })
}
