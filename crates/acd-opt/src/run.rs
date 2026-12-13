//! Single-objective solve and post-optimal analysis: the native counterpart of
//! `acd_mdo.optimize.run` (without studies; see `Skipped` in the result).

use crate::linalg::{dot, nnqp, norm2};
use crate::problem::{ObjKind, Objective, OptError, RowKind, Sizing, StartPoint};
use crate::slsqp::{minimize, Options, Problem, Status};
use acd_core::units::{parse_quantity, Dim};
use acd_core::Project;
use serde_json::{json, Value};
use std::time::Instant;

pub const ACTIVE_TOL: f64 = 1e-4;

#[derive(Clone, Debug)]
pub struct Config {
    pub objective: Objective,
    pub tol: f64,
    pub max_iter: usize,
    pub ws_bounds: Option<(f64, f64)>,
    pub loading_bounds: Option<(f64, f64)>,
    pub multistart: usize,
    pub sensitivities: bool,
    pub seed: u64,
    /// Option names the native engine does not act on (studies); reported in the result.
    pub skipped: Vec<String>,
}

fn quantity(v: &Value, dim: Option<Dim>) -> Result<f64, OptError> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| OptError::Options("bad number".into())),
        Value::String(s) => match dim {
            Some(d) => parse_quantity(s, d),
            None => s
                .trim()
                .parse::<f64>()
                .map_err(|_| acd_core::units::UnitError::Parse(s.clone())),
        }
        .map_err(|e| OptError::Options(e.to_string())),
        _ => Err(OptError::Options(format!(
            "expected a number or quantity, got {v}"
        ))),
    }
}

fn pair(v: &Value, dim: Option<Dim>, what: &str) -> Result<(f64, f64), OptError> {
    match v.as_array().map(Vec::as_slice) {
        Some([a, b]) => Ok((quantity(a, dim)?, quantity(b, dim)?)),
        _ => Err(OptError::Options(format!(
            "{what} must be a list of two values"
        ))),
    }
}

impl Config {
    /// Read the `[mdo]` table (as JSON) the way the Python engine does. Options that change the
    /// problem and are not implemented here (extra design variables, geometry, cost, other
    /// optimizers) are errors; studies are recorded in `skipped`.
    pub fn from_options(p: &Project, o: &Value) -> Result<Config, OptError> {
        let empty = serde_json::Map::new();
        let map = o.as_object().unwrap_or(&empty);
        let mut c = Config {
            objective: Objective {
                terms: vec![(ObjKind::from(p.objective), 1.0)],
            },
            tol: 1e-10,
            max_iter: 300,
            ws_bounds: None,
            loading_bounds: None,
            multistart: 0,
            sensitivities: true,
            seed: 0,
            skipped: vec![],
        };
        for (k, v) in map {
            match k.as_str() {
                "objective" => {
                    let terms: Vec<(String, f64)> = match v {
                        Value::String(s) => vec![(s.clone(), 1.0)],
                        Value::Object(m) => m
                            .iter()
                            .map(|(k, w)| (k.clone(), w.as_f64().unwrap_or(f64::NAN)))
                            .collect(),
                        _ => {
                            return Err(OptError::Options(
                                "objective must be a name or a table of {name = weight}".into(),
                            ))
                        }
                    };
                    let mut out = Vec::new();
                    for (name, w) in terms {
                        let kind = ObjKind::parse(&name).ok_or_else(|| {
                            if name == "cost" {
                                OptError::Unsupported(
                                    "objective 'cost' (use the Python engine)".into(),
                                )
                            } else {
                                OptError::Options(format!("unknown objective '{name}'"))
                            }
                        })?;
                        if !(w >= 0.0) {
                            return Err(OptError::Options(format!(
                                "objective weight for '{name}' must be a non-negative number"
                            )));
                        }
                        out.push((kind, w));
                    }
                    if !out.iter().any(|t| t.1 > 0.0) {
                        return Err(OptError::Options(
                            "at least one objective weight must be positive".into(),
                        ));
                    }
                    c.objective = Objective { terms: out };
                }
                "tol" => {
                    c.tol = v
                        .as_f64()
                        .ok_or_else(|| OptError::Options("tol must be a number".into()))?
                }
                "maxiter" => {
                    c.max_iter = v
                        .as_u64()
                        .ok_or_else(|| OptError::Options("maxiter must be an integer".into()))?
                        as usize
                }
                "multistart" => {
                    c.multistart = v
                        .as_u64()
                        .ok_or_else(|| OptError::Options("multistart must be an integer".into()))?
                        as usize
                }
                "seed" => c.seed = v.as_u64().unwrap_or(0),
                "ws_bounds" => c.ws_bounds = Some(pair(v, Some(Dim::WingLoading), "ws_bounds")?),
                "loading_bounds" => c.loading_bounds = Some(pair(v, None, "loading_bounds")?),
                "optimizer" => {
                    if v.as_str() != Some("SLSQP") {
                        return Err(OptError::Unsupported(format!(
                            "optimizer {v} (the native engine is SLSQP)"
                        )));
                    }
                }
                "sensitivities" => c.sensitivities = v.as_bool().unwrap_or(true),
                "check_totals" | "workers" => {}
                "design_variables" => {
                    if v.as_array().is_some_and(|a| !a.is_empty()) {
                        return Err(OptError::Unsupported("design_variables".into()));
                    }
                }
                "geometry" | "cost" => return Err(OptError::Unsupported(format!("[mdo.{k}]"))),
                "pareto" | "parametric" => {
                    if !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty()) {
                        c.skipped.push(k.clone());
                    }
                }
                other => {
                    return Err(OptError::Options(format!(
                        "unknown [mdo] option(s): {other}"
                    )))
                }
            }
        }
        Ok(c)
    }
}

/// One finished optimization.
pub struct Run {
    pub x: Vec<f64>,
    pub f: f64,
    pub g: Vec<f64>,
    pub lambda: Vec<f64>,
    pub status: Status,
    pub iterations: usize,
    pub max_violation: f64,
}

pub fn solve_from(prob: &Sizing, x0: &[f64], cfg: &Config) -> Run {
    let o = Options {
        tol: cfg.tol,
        max_iter: cfg.max_iter,
        ..Options::default()
    };
    let mut s = minimize(prob, x0, &o);
    let mut iterations = s.iterations;
    // SLSQP can stall just short of tolerance; a warm restart re-linearises (as the Python engine does).
    for _ in 0..2 {
        if s.success(1e-8) {
            break;
        }
        let again = minimize(prob, &s.x, &o);
        iterations += again.iterations;
        if again.status == Status::BadStart {
            break;
        }
        s = again;
    }
    Run {
        x: s.x,
        f: s.f,
        g: s.g,
        lambda: s.lambda,
        status: s.status,
        iterations,
        max_violation: s.max_violation,
    }
}

/// Optimize a project and analyse the optimum. Returns a JSON document shaped like the Python
/// engine's result (the fields that apply).
pub fn run(p: &Project, options: &Value) -> Result<Value, OptError> {
    let t0 = Instant::now();
    let cfg = Config::from_options(p, options)?;
    let (prob, start) = Sizing::new(p, cfg.objective.clone(), cfg.ws_bounds, cfg.loading_bounds)?;
    let x0 = [start.ws / prob.ws_ref, start.loading / prob.l_ref];
    let mut best = solve_from(&prob, &x0, &cfg);
    let ms = (cfg.multistart > 0).then(|| multistart(&prob, &start, &cfg, &mut best));
    let seconds = t0.elapsed().as_secs_f64();
    let mut r = report(p, &prob, &start, &cfg, &best, seconds)?;
    if let Some(ms) = ms {
        r["multistart"] = ms;
    }
    Ok(r)
}

/// Deterministic generator (SplitMix64), so a seed reproduces the same starts on every platform.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Latin-hypercube sample of `n` points in the box `[lo, hi]`.
pub fn latin_hypercube(n: usize, lo: &[f64], hi: &[f64], seed: u64) -> Vec<Vec<f64>> {
    let mut rng = Rng(seed);
    let d = lo.len();
    let mut pts = vec![vec![0.0; d]; n];
    for j in 0..d {
        let mut perm: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let k = (rng.next() * (i + 1) as f64) as usize;
            perm.swap(i, k.min(i));
        }
        for (i, &pi) in perm.iter().enumerate() {
            let u = (pi as f64 + rng.next()) / n as f64;
            pts[i][j] = lo[j] + u * (hi[j] - lo[j]);
        }
    }
    pts
}

/// Solve from Latin-hypercube starts (in parallel) and keep the best feasible optimum in `best`.
/// A start where the physics is undefined is pulled toward the envelope point until it evaluates.
fn multistart(prob: &Sizing, start: &StartPoint, cfg: &Config, best: &mut Run) -> Value {
    use rayon::prelude::*;
    let (lo, hi) = (prob.lower(), prob.upper());
    let mut hi_s = hi.clone();
    hi_s[1] = hi[1].min(1.5 * start.max_required / prob.l_ref);
    let pts = latin_hypercube(cfg.multistart, &lo, &hi_s, cfg.seed);
    let x_env = [start.ws / prob.ws_ref, start.loading / prob.l_ref];
    let runs: Vec<(Vec<f64>, Run)> = pts
        .into_par_iter()
        .map(|x0| {
            let mut x = x0.clone();
            for _ in 0..40 {
                if prob.eval(&x).is_some() {
                    break;
                }
                for (xj, e) in x.iter_mut().zip(x_env) {
                    *xj = 0.5 * (*xj + e);
                }
            }
            (x0, solve_from(prob, &x, cfg))
        })
        .collect();
    let feasible = |r: &Run| r.status != Status::BadStart && r.max_violation < 1e-6;
    let mut feas: Vec<f64> = Vec::new();
    let mut table = Vec::new();
    for (x0, r) in &runs {
        let ok = feasible(r);
        if ok {
            feas.push(r.f);
            if r.f < best.f - 1e-12 {
                *best = Run {
                    x: r.x.clone(),
                    f: r.f,
                    g: r.g.clone(),
                    lambda: r.lambda.clone(),
                    status: r.status,
                    iterations: best.iterations + r.iterations,
                    max_violation: r.max_violation,
                };
            }
        }
        table.push(json!({
            "start": {"ws": x0[0] * prob.ws_ref, "loading": x0[1] * prob.l_ref},
            "objective": r.f,
            "feasible": ok,
            "success": r.status == Status::Converged,
            "end": {"ws": r.x[0] * prob.ws_ref, "loading": r.x[1] * prob.l_ref},
        }));
    }
    feas.sort_by(f64::total_cmp);
    let mut distinct: Vec<f64> = Vec::new();
    for f in &feas {
        if distinct
            .last()
            .is_none_or(|l| (f - l).abs() > 1e-5 * f.abs().max(1.0))
        {
            distinct.push(*f);
        }
    }
    json!({
        "starts": cfg.multistart,
        "feasible": feas.len(),
        "distinct_optima": distinct.len(),
        "spread": if feas.is_empty() { Value::Null } else { json!(feas[feas.len() - 1] - feas[0]) },
        "runs": table,
    })
}

fn report(
    p: &Project,
    prob: &Sizing,
    start: &StartPoint,
    cfg: &Config,
    best: &Run,
    seconds: f64,
) -> Result<Value, OptError> {
    let (ws, l) = prob.physical_x(&best.x);
    let pt = prob.point(ws, l).ok_or_else(|| {
        OptError::Infeasible(
            "the optimizer ended at a point where the design cannot be sized".into(),
        )
    })?;
    let s = &pt.sized;
    let viol = best.max_violation;
    let (lo, hi) = (prob.lower(), prob.upper());
    let gr = prob
        .grad(&best.x)
        .ok_or_else(|| OptError::Infeasible("no gradient at the optimum".into()))?;

    // Active set and Lagrange multipliers: non-negative least squares on the KKT condition.
    let active: Vec<usize> = (0..best.g.len())
        .filter(|&i| best.g[i] > -ACTIVE_TOL)
        .collect();
    let mut cols: Vec<Vec<f64>> = active.iter().map(|&i| gr.dg[i].clone()).collect();
    let mut bounds = Vec::new();
    let names = ["ws", "loading"];
    for j in 0..2 {
        let tol = ACTIVE_TOL * (best.x[j] * [prob.ws_ref, prob.l_ref][j]).abs().max(1.0)
            / [prob.ws_ref, prob.l_ref][j];
        let mut e = vec![0.0; 2];
        if best.x[j] >= hi[j] - tol {
            e[j] = 1.0;
            cols.push(e.clone());
            bounds.push((names[j], "upper"));
        }
        if best.x[j] <= lo[j] + tol {
            e[j] = -1.0;
            cols.push(e.clone());
            bounds.push((names[j], "lower"));
        }
    }
    let k = cols.len();
    let gf = &gr.df;
    let (lam, resid) = if k > 0 {
        let mm: Vec<Vec<f64>> = (0..k)
            .map(|i| (0..k).map(|j| dot(&cols[i], &cols[j])).collect())
            .collect();
        let r: Vec<f64> = (0..k).map(|i| dot(&cols[i], gf)).collect();
        let lam = nnqp(&mm, &r);
        let resid: Vec<f64> = (0..2)
            .map(|d| gf[d] + (0..k).map(|c| cols[c][d] * lam[c]).sum::<f64>())
            .collect();
        (lam, resid)
    } else {
        (vec![], gf.clone())
    };
    let gnorm = norm2(gf).max(f64::MIN_POSITIVE);
    let stationarity = norm2(&resid) / gnorm;
    let complementarity = active
        .iter()
        .enumerate()
        .map(|(c, &i)| (lam[c] * best.g[i]).abs())
        .fold(0.0_f64, f64::max);
    let satisfied = stationarity < 1e-3 && viol < 1e-6;

    // Physical scale of the objective for a single-term objective.
    let phys = if prob.objective.terms.len() == 1 {
        let (kind, w) = prob.objective.terms[0];
        prob.refs
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(1.0, |r| r.1)
            / w
    } else {
        1.0
    };

    let table: Vec<Value> = prob
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let pos = active.iter().position(|&a| a == i);
            let mult = pos.map_or(0.0, |c| lam[c]) * phys;
            let mut e = json!({
                "name": r.name,
                "kind": match r.kind { RowKind::Loading | RowKind::HoverFloor => "loading", RowKind::WingLoading { .. } => "wing_loading" },
                "g": best.g[i],
                "active": best.g[i] > -ACTIVE_TOL,
                "multiplier": mult,
            });
            match &r.kind {
                RowKind::Loading | RowKind::HoverFloor => {
                    let req = best.g[i] * prob.l_ref + l;
                    e["required"] = json!(req);
                    e["margin_percent"] = if req > 0.0 { json!(100.0 * (l - req) / req) } else { Value::Null };
                }
                RowKind::WingLoading { ws_max } => {
                    e["ws_max"] = json!(ws_max);
                    e["margin_percent"] = json!(-100.0 * best.g[i] / (1.0 + best.g[i]));
                }
            }
            e
        })
        .collect();

    let objective_values: serde_json::Map<String, Value> = prob
        .objective
        .terms
        .iter()
        .map(|(k, _)| (k.name().to_string(), json!(prob.physical(*k, s, ws, l))))
        .collect();
    let status = if viol < 1e-6 && satisfied {
        "optimal"
    } else if viol < 1e-6 {
        "feasible"
    } else {
        "infeasible"
    };
    let spec: serde_json::Map<String, Value> = prob
        .objective
        .terms
        .iter()
        .map(|(k, w)| (k.name().to_string(), json!(w)))
        .collect();
    let sens = if cfg.sensitivities {
        crate::sens::sensitivities(
            p,
            prob,
            (ws, l),
            &active,
            &lam[..active.len()],
            phys,
            best.f * phys,
        )
    } else {
        vec![]
    };
    Ok(json!({
        "sensitivities": sens,
        "engine": {"name": "acd-opt", "native": true},
        "project": p.name,
        "optimizer": "SLSQP (native)",
        "objective_spec": spec,
        "model": {
            "method": p.method.label(),
        },
        "status": status,
        "solver": {
            "success": best.status == Status::Converged && viol <= 1e-8,
            "iterations": best.iterations,
            "message": format!("{:?}", best.status),
            "seconds": seconds,
        },
        "design": {
            "ws": ws,
            "loading": l,
            "objective": objective_values,
            "w0": s.w0,
            "payload": s.payload,
            "fuel": s.fuel,
            "wing": s.wing,
            "engine": s.engine,
            "fixed": s.fixed,
            "lift_system": s.lift_system,
            "empty": s.empty,
            "wing_area": s.w0 * acd_core::atmosphere::G0 / ws,
            "installed": l * s.w0 * acd_core::atmosphere::G0,
            "fuel_fraction": s.mission.fuel_fraction,
        },
        "constraints": table,
        "kkt": {
            "stationarity": stationarity,
            "max_violation": viol,
            "complementarity": complementarity,
            "active_bounds": bounds.iter().map(|(v, s)| json!({"variable": v, "side": s})).collect::<Vec<_>>(),
            "satisfied": satisfied,
        },
        "objective_scale": phys,
        "start": {"ws": start.ws, "loading": start.loading},
        "skipped": cfg.skipped,
        "seconds": seconds,
    }))
}
