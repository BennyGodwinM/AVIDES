//! The uncertainty study: sample the inputs, solve every sample, summarise.

use crate::dist::Dist;
use crate::model::{Binder, Optimum, Perturbed, Prepared};
use crate::sampling::{self, SampleSet};
use crate::spec::{SpecError, UncertaintySpec};
use crate::stats::{self, Summary};
use acd_core::constraints::Limit;
use acd_core::Project;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error)]
pub enum StudyError {
    #[error(transparent)]
    Spec(#[from] SpecError),
    #[error("{0}")]
    Failed(String),
    #[error("cancelled")]
    Cancelled,
}

/// Shared progress and cancellation flag for background runs.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
    stage: Mutex<String>,
}

impl Progress {
    pub fn new() -> Arc<Progress> {
        Arc::new(Progress::default())
    }
    pub fn stage(&self) -> String {
        self.stage.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn set_stage(&self, s: &str, total: usize) {
        if let Ok(mut g) = self.stage.lock() {
            *g = s.to_string();
        }
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(1);
        (self.done.load(Ordering::Relaxed) as f32 / t as f32).clamp(0.0, 1.0)
    }
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    pub samples: Option<usize>,
    pub seed: Option<u64>,
    pub reliability: Option<f64>,
    /// Override the fixed design point to test: `(W/S in N/m2, loading)`.
    pub design_point: Option<(f64, f64)>,
    /// Also compute Saltelli/Jansen Sobol indices (needs independent inputs).
    pub sobol: bool,
    /// Keep the per-sample tables in the result (histograms, scatter plots).
    pub keep_raw: bool,
    /// Points of the W/S axis for the envelope bands (default 80).
    pub envelope_points: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InputSummary {
    pub name: String,
    pub dist: String,
    pub nominal: f64,
    pub mean: f64,
    pub sd: f64,
    pub p05: f64,
    pub p95: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesignOut {
    pub ws: f64,
    pub loading: f64,
    pub w0: f64,
    pub fuel: f64,
    pub empty: f64,
    pub driver: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub ws: Vec<f64>,
    /// Required loading percentiles over the samples; null where fewer than that share of samples is feasible.
    pub p05: Vec<Option<f64>>,
    pub p50: Vec<Option<f64>>,
    pub p95: Vec<Option<f64>>,
    /// Fraction of samples for which the boundary exists at this W/S.
    pub p_feasible: Vec<f64>,
    pub nominal: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Heatmap {
    pub ws: Vec<f64>,
    pub loading: Vec<f64>,
    /// `p[i * ws.len() + j]`: probability that `(ws[j], loading[i])` satisfies every constraint.
    pub p: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FixedResult {
    pub ws: f64,
    pub loading: f64,
    /// "user" (project or command line) or "nominal optimum".
    pub source: String,
    pub p_feasible: f64,
    pub ci95: (f64, f64),
    /// Probability that each constraint alone is violated at the fixed point.
    pub violation: Vec<(String, f64)>,
    pub mass: Summary,
    pub fuel: Summary,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SensitivityRow {
    pub name: String,
    pub spearman_mass: f64,
    pub spearman_loading: f64,
    /// Spearman with the feasibility margin `loading - required(ws)` of the fixed design.
    pub spearman_margin: f64,
    /// First-order share of mass variance (binned, valid for correlated inputs).
    pub s1_mass: f64,
    /// Mean mass over the lowest and highest 10 percent of this input (tornado ends).
    pub mass_low: f64,
    pub mass_high: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SobolRow {
    pub name: String,
    pub first: f64,
    pub total: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConvergencePoint {
    pub n: usize,
    pub mean_mass: f64,
    pub ci_low: f64,
    pub ci_high: f64,
    pub p_feasible: f64,
    pub p_ci_low: f64,
    pub p_ci_high: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Raw {
    pub names: Vec<String>,
    /// Inputs, `x[i * names.len() + k]`.
    pub x: Vec<f64>,
    pub w0: Vec<f64>,
    pub fuel: Vec<f64>,
    pub loading: Vec<f64>,
    pub ws: Vec<f64>,
    /// Index into `StudyResult::drivers`, -1 when the sample has no design.
    pub driver: Vec<i32>,
    pub feasible: Vec<bool>,
    pub fixed_w0: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudyResult {
    pub name: String,
    pub objective: String,
    pub axis_label: String,
    pub sampling: String,
    pub samples: usize,
    pub seed: u64,
    pub reliability: f64,
    pub invalid_samples: usize,
    pub no_design_samples: usize,
    pub inputs: Vec<InputSummary>,
    pub nominal: DesignOut,
    pub mass: Summary,
    pub fuel: Summary,
    pub loading: Summary,
    pub ws: Summary,
    /// (constraint, probability it drives the minimum-mass design), most likely first.
    pub drivers: Vec<(String, f64)>,
    pub fixed: FixedResult,
    pub envelope: Envelope,
    pub heatmap: Heatmap,
    pub sensitivity: Vec<SensitivityRow>,
    pub sobol: Option<Vec<SobolRow>>,
    pub convergence: Vec<ConvergencePoint>,
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<Raw>,
}

pub(crate) struct Setup {
    pub binder: Binder,
    pub dists: Vec<Dist>,
    pub grid: Vec<f64>,
}

pub(crate) fn setup(
    p: &Project,
    spec: &UncertaintySpec,
    env_points: usize,
) -> Result<Setup, SpecError> {
    if spec.inputs.is_empty() {
        return Err(SpecError::Invalid(
            "no uncertain inputs are defined (add [[uncertainty.inputs]] entries or pick a preset)"
                .into(),
        ));
    }
    let binder = Binder::new(p, &spec.inputs)?;
    let mut dists = Vec::new();
    for (k, inp) in spec.inputs.iter().enumerate() {
        let mut i = inp.clone();
        let (dlo, dhi) = binder.default_bounds[k];
        i.min = i.min.or(dlo);
        i.max = i.max.or(dhi);
        dists.push(i.distribution(binder.nominal[k])?);
    }
    let n = env_points.max(10);
    let (a, b) = (p.sweep.ws_min.0, p.sweep.ws_max.0);
    let grid = (0..n)
        .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
        .collect();
    Ok(Setup {
        binder,
        dists,
        grid,
    })
}

struct FixedOut {
    ok_each: Vec<bool>,
    feasible: bool,
    w0: Option<f64>,
    fuel: Option<f64>,
    margin: Option<f64>,
}

struct One {
    valid: bool,
    opt: Option<Optimum>,
    env: Vec<f64>,
    fixed: Option<FixedOut>,
    ok_names: Vec<String>,
}

fn eval_fixed(pr: &Prepared, ws0: f64, l0: f64) -> (FixedOut, Vec<String>) {
    let mut names = Vec::new();
    let mut ok_each = Vec::new();
    for c in &pr.cons {
        names.push(c.name.clone());
        let lim = acd_core::methods::evaluate(pr.p.method, c, &pr.aero, &pr.p.propulsion, ws0);
        ok_each.push(match lim {
            Limit::Loading(t) => t <= l0 * (1.0 + 1e-12),
            Limit::MaxWingLoading(w) => ws0 <= w * (1.0 + 1e-12),
            Limit::Impossible => false,
        });
    }
    if let Some((n, floor)) = &pr.lay.hover_floor {
        names.push(n.clone());
        ok_each.push(*floor <= l0 * (1.0 + 1e-12));
    }
    let feasible = ok_each.iter().all(|&b| b);
    let s = pr.size(ws0, l0);
    let margin = pr.required(ws0).0.map(|r| l0 - r);
    (
        FixedOut {
            ok_each,
            feasible,
            w0: s.as_ref().map(|s| s.w0),
            fuel: s.as_ref().map(|s| s.fuel),
            margin,
        },
        names,
    )
}

fn eval_one(binder: &Binder, x: &[f64], grid: &[f64], fixed: (f64, f64)) -> One {
    let Some(pp) = binder.apply(x) else {
        return One {
            valid: false,
            opt: None,
            env: vec![f64::INFINITY; grid.len()],
            fixed: None,
            ok_names: vec![],
        };
    };
    one_from(&pp, grid, fixed)
}

fn one_from(pp: &Perturbed, grid: &[f64], fixed: (f64, f64)) -> One {
    let pr = Prepared::new(pp);
    let env: Vec<f64> = grid
        .iter()
        .map(|&w| pr.required(w).0.unwrap_or(f64::INFINITY))
        .collect();
    let opt = pr.optimum(grid);
    let (f, names) = eval_fixed(&pr, fixed.0, fixed.1);
    One {
        valid: true,
        opt,
        env,
        fixed: Some(f),
        ok_names: names,
    }
}

fn check(prog: Option<&Progress>) -> Result<(), StudyError> {
    if prog.is_some_and(|p| p.is_cancelled()) {
        return Err(StudyError::Cancelled);
    }
    Ok(())
}

/// Run the study.
pub fn run(
    p: &Project,
    spec: &UncertaintySpec,
    opts: &RunOptions,
    prog: Option<&Progress>,
) -> Result<StudyResult, StudyError> {
    spec.validate()?;
    let n = opts.samples.unwrap_or(spec.samples).max(10);
    let seed = opts.seed.unwrap_or(spec.seed);
    let reliability = opts.reliability.unwrap_or(spec.reliability);
    let su = setup(p, spec, opts.envelope_points.unwrap_or(80))?;
    let d = su.binder.dim();
    let mut notes = Vec::new();

    // Nominal design (the same search as for each sample, so the two are comparable).
    let nominal_pp = su
        .binder
        .apply(&su.binder.nominal)
        .ok_or_else(|| StudyError::Failed("nominal project could not be rebuilt".into()))?;
    let nominal_pr = Prepared::new(&nominal_pp);
    let nom = nominal_pr.optimum(&su.grid).ok_or_else(|| {
        StudyError::Failed("the nominal project has no feasible design point".into())
    })?;
    let nominal = DesignOut {
        ws: nom.ws,
        loading: nom.loading,
        w0: nom.sized.w0,
        fuel: nom.sized.fuel,
        empty: nom.sized.empty,
        driver: nom.driver.clone(),
    };
    let (ws0, l0, source) = match (opts.design_point, &spec.design_point) {
        (Some((w, l)), _) => (w, l, "user"),
        (None, Some(dp)) => (dp.ws.0, dp.loading, "user"),
        _ => (nom.ws, nom.loading, "nominal optimum"),
    };
    if !(ws0 > 0.0 && l0 > 0.0) {
        return Err(StudyError::Failed(
            "the design point needs positive W/S and loading".into(),
        ));
    }

    if let Some(pg) = prog {
        pg.set_stage("Sampling and solving", n);
    }
    let set: SampleSet = sampling::draw(spec, &su.dists, n, seed)?;
    let mut results: Vec<One> = Vec::with_capacity(n);
    for lo in (0..n).step_by(128) {
        check(prog)?;
        let hi = (lo + 128).min(n);
        let chunk: Vec<One> = (lo..hi)
            .into_par_iter()
            .map(|i| eval_one(&su.binder, set.row(i), &su.grid, (ws0, l0)))
            .collect();
        results.extend(chunk);
        if let Some(pg) = prog {
            pg.done.store(hi, Ordering::Relaxed);
        }
    }

    let invalid = results.iter().filter(|r| !r.valid).count();
    let valid: Vec<usize> = (0..n).filter(|&i| results[i].valid).collect();
    let no_design = valid.iter().filter(|&&i| results[i].opt.is_none()).count();
    if valid.is_empty() {
        return Err(StudyError::Failed(
            "every sample produced an invalid project; check the distributions".into(),
        ));
    }
    if invalid > 0 {
        notes.push(format!(
            "{invalid} sample(s) produced an invalid project and were dropped."
        ));
    }
    if no_design > 0 {
        notes.push(format!(
            "{no_design} sample(s) had no feasible minimum-mass design (counted as infeasible at every point, left out of the mass statistics)."
        ));
    }

    // Per-sample vectors over the samples with a design.
    let with_opt: Vec<usize> = valid
        .iter()
        .copied()
        .filter(|&i| results[i].opt.is_some())
        .collect();
    let col = |f: &dyn Fn(&Optimum) -> f64| -> Vec<f64> {
        with_opt
            .iter()
            .map(|&i| f(results[i].opt.as_ref().unwrap()))
            .collect()
    };
    let w0 = col(&|o| o.sized.w0);
    let fuel = col(&|o| o.sized.fuel);
    let loading = col(&|o| o.loading);
    let wsv = col(&|o| o.ws);

    // Drivers.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for &i in &with_opt {
        let name = results[i]
            .opt
            .as_ref()
            .and_then(|o| o.driver.clone())
            .unwrap_or_else(|| "(none)".into());
        *counts.entry(name).or_default() += 1;
    }
    let mut drivers: Vec<(String, f64)> = counts
        .into_iter()
        .map(|(k, v)| (k, v as f64 / with_opt.len() as f64))
        .collect();
    drivers.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));

    // Fixed design.
    let names_fixed: Vec<String> = valid
        .iter()
        .map(|&i| results[i].ok_names.clone())
        .next()
        .unwrap_or_default();
    let nv = valid.len();
    let feas_n = valid
        .iter()
        .filter(|&&i| results[i].fixed.as_ref().is_some_and(|f| f.feasible))
        .count();
    let violation: Vec<(String, f64)> = names_fixed
        .iter()
        .enumerate()
        .map(|(k, nm)| {
            let c = valid
                .iter()
                .filter(|&&i| {
                    results[i]
                        .fixed
                        .as_ref()
                        .is_some_and(|f| f.ok_each.get(k) == Some(&false))
                })
                .count();
            (nm.clone(), c as f64 / nv as f64)
        })
        .collect();
    let fixed_w0: Vec<f64> = valid
        .iter()
        .filter_map(|&i| results[i].fixed.as_ref().and_then(|f| f.w0))
        .collect();
    let fixed_fuel: Vec<f64> = valid
        .iter()
        .filter_map(|&i| results[i].fixed.as_ref().and_then(|f| f.fuel))
        .collect();
    let fixed = FixedResult {
        ws: ws0,
        loading: l0,
        source: source.into(),
        p_feasible: feas_n as f64 / nv as f64,
        ci95: stats::wilson(feas_n, nv),
        violation,
        mass: Summary::of(&fixed_w0),
        fuel: Summary::of(&fixed_fuel),
    };

    // Envelope bands over W/S.
    let g = su.grid.len();
    let mut p05 = vec![None; g];
    let mut p50 = vec![None; g];
    let mut p95 = vec![None; g];
    let mut pf = vec![0.0; g];
    let fin = |x: f64| x.is_finite().then_some(x);
    let mut cols: Vec<Vec<f64>> = Vec::with_capacity(g);
    for j in 0..g {
        let mut c: Vec<f64> = valid.iter().map(|&i| results[i].env[j]).collect();
        c.sort_by(|a, b| a.total_cmp(b));
        pf[j] = c.iter().filter(|v| v.is_finite()).count() as f64 / nv as f64;
        // Infeasible samples sort last (infinite), so a percentile above the feasible share is null.
        let q = |p: f64| fin(stats::quantile(&c, p)).filter(|v| v.is_finite());
        p05[j] = q(0.05);
        p50[j] = q(0.50);
        p95[j] = q(0.95);
        cols.push(c);
    }
    let nominal_env: Vec<Option<f64>> = su.grid.iter().map(|&w| nominal_pr.required(w).0).collect();
    let envelope = Envelope {
        ws: su.grid.clone(),
        p05,
        p50,
        p95,
        p_feasible: pf,
        nominal: nominal_env,
    };

    // Probability of feasibility over (W/S, loading).
    let l_top = {
        let m = envelope
            .p95
            .iter()
            .chain(envelope.nominal.iter())
            .flatten()
            .fold(0.0_f64, |a, &b| a.max(b));
        let m = if m > 0.0 { m } else { l0 };
        p.sweep.loading_max.unwrap_or(1.4 * m).max(1.15 * l0)
    };
    let nl = 60usize;
    let l_grid: Vec<f64> = (1..=nl).map(|i| l_top * i as f64 / nl as f64).collect();
    let mut hp = vec![0.0; nl * g];
    for (j, c) in cols.iter().enumerate() {
        for (i, &l) in l_grid.iter().enumerate() {
            let cnt = c.partition_point(|&v| v <= l);
            hp[i * g + j] = cnt as f64 / nv as f64;
        }
    }
    let heatmap = Heatmap {
        ws: su.grid.clone(),
        loading: l_grid,
        p: hp,
    };

    // Sensitivities (over the samples that have a design).
    let xs_col = |k: usize| -> Vec<f64> { with_opt.iter().map(|&i| set.row(i)[k]).collect() };
    let margin: Vec<(usize, f64)> = with_opt
        .iter()
        .enumerate()
        .filter_map(|(r, &i)| {
            results[i]
                .fixed
                .as_ref()
                .and_then(|f| f.margin)
                .map(|m| (r, m))
        })
        .collect();
    let sensitivity: Vec<SensitivityRow> = (0..d)
        .map(|k| {
            let x = xs_col(k);
            let (lo, hi) = stats::conditional_ends(&x, &w0, 0.1);
            let xm: Vec<f64> = margin.iter().map(|&(r, _)| x[r]).collect();
            let mm: Vec<f64> = margin.iter().map(|&(_, m)| m).collect();
            SensitivityRow {
                name: su.binder.names[k].clone(),
                spearman_mass: stats::spearman(&x, &w0),
                spearman_loading: stats::spearman(&x, &loading),
                spearman_margin: if mm.len() > 8 {
                    stats::spearman(&xm, &mm)
                } else {
                    0.0
                },
                s1_mass: stats::first_order_binned(&x, &w0),
                mass_low: lo,
                mass_high: hi,
            }
        })
        .collect();

    // Convergence of the mean mass and of the feasibility probability.
    let mut convergence = Vec::new();
    let points = 20usize.min(n / 10).max(1);
    for c in 1..=points {
        let m = n * c / points;
        let ws_: Vec<f64> = (0..m)
            .filter_map(|i| results[i].opt.as_ref().map(|o| o.sized.w0))
            .collect();
        if ws_.len() < 2 {
            continue;
        }
        let mu = stats::mean(&ws_);
        let se = stats::sd(&ws_) / (ws_.len() as f64).sqrt();
        let (vn, fn_) = (0..m).fold((0usize, 0usize), |(v, f), i| {
            if results[i].valid {
                let ok = results[i].fixed.as_ref().is_some_and(|x| x.feasible);
                (v + 1, f + ok as usize)
            } else {
                (v, f)
            }
        });
        let (pl, ph) = stats::wilson(fn_, vn);
        convergence.push(ConvergencePoint {
            n: m,
            mean_mass: mu,
            ci_low: mu - 1.96 * se,
            ci_high: mu + 1.96 * se,
            p_feasible: fn_ as f64 / vn.max(1) as f64,
            p_ci_low: pl,
            p_ci_high: ph,
        });
    }

    // Optional Sobol indices.
    let sobol = if opts.sobol {
        if !spec.correlations.is_empty() {
            notes.push("Sobol indices were skipped: they assume independent inputs and this study declares correlations. Use the rank-correlation and binned first-order columns instead.".into());
            None
        } else {
            if let Some(pg) = prog {
                pg.set_stage("Sobol indices", 1);
            }
            check(prog)?;
            let n_s = (n / 2).clamp(256, 4096);
            let fallback = nominal.w0;
            let idx = stats::sobol_indices(d, n_s, seed ^ 0x50B0_1A55, |u| {
                let x: Vec<f64> = u.iter().zip(&su.dists).map(|(&u, dd)| dd.inv(u)).collect();
                match su.binder.apply(&x) {
                    Some(pp) => Prepared::new(&pp)
                        .optimum(&su.grid)
                        .map_or(fallback, |o| o.sized.w0),
                    None => fallback,
                }
            });
            Some(
                (0..d)
                    .map(|k| SobolRow {
                        name: su.binder.names[k].clone(),
                        first: idx.first[k],
                        total: idx.total[k],
                    })
                    .collect(),
            )
        }
    } else {
        None
    };

    let inputs: Vec<InputSummary> = (0..d)
        .map(|k| {
            let col: Vec<f64> = (0..n).map(|i| set.row(i)[k]).collect();
            let s = Summary::of(&col);
            InputSummary {
                name: su.binder.names[k].clone(),
                dist: spec.inputs[k].dist.label().to_string(),
                nominal: su.binder.nominal[k],
                mean: s.mean,
                sd: s.sd,
                p05: s.p05,
                p95: s.p95,
            }
        })
        .collect();

    if matches!(spec.sampling, crate::spec::Sampling::Lhs) {
        notes.push("Latin hypercube sampling: the convergence band uses the plain Monte Carlo formula and is conservative.".into());
    }
    if reliability != spec.reliability || opts.reliability.is_some() {
        notes.push(format!("Reliability target {:.1} %.", reliability * 100.0));
    }

    let drivers_idx: HashMap<&str, i32> = drivers
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.as_str(), i as i32))
        .collect();
    let raw = opts.keep_raw.then(|| Raw {
        names: su.binder.names.clone(),
        x: with_opt.iter().flat_map(|&i| set.row(i).to_vec()).collect(),
        w0: w0.clone(),
        fuel: fuel.clone(),
        loading: loading.clone(),
        ws: wsv.clone(),
        driver: with_opt
            .iter()
            .map(|&i| {
                let nm = results[i]
                    .opt
                    .as_ref()
                    .and_then(|o| o.driver.clone())
                    .unwrap_or_else(|| "(none)".into());
                *drivers_idx.get(nm.as_str()).unwrap_or(&-1)
            })
            .collect(),
        feasible: with_opt
            .iter()
            .map(|&i| results[i].fixed.as_ref().is_some_and(|f| f.feasible))
            .collect(),
        fixed_w0: with_opt
            .iter()
            .map(|&i| {
                results[i]
                    .fixed
                    .as_ref()
                    .and_then(|f| f.w0)
                    .unwrap_or(f64::NAN)
            })
            .collect(),
    });

    Ok(StudyResult {
        name: p.name.clone(),
        objective: p.objective.label().to_string(),
        axis_label: p.propulsion.axis_label().to_string(),
        sampling: spec.sampling.label().to_string(),
        samples: n,
        seed,
        reliability,
        invalid_samples: invalid,
        no_design_samples: no_design,
        inputs,
        nominal,
        mass: Summary::of(&w0),
        fuel: Summary::of(&fuel),
        loading: Summary::of(&loading),
        ws: Summary::of(&wsv),
        drivers,
        fixed,
        envelope,
        heatmap,
        sensitivity,
        sobol,
        convergence,
        notes,
        raw,
    })
}
