//! Design of experiments for the native engine: `[mdo] doe = { method, samples, parameters }`.
//!
//! Mirrors `doe` in `python/acd_mdo/optimize.py`: the model is evaluated (no optimization) at
//! sampled wing loading, thrust or power loading, `design_variables` and extra `parameters`;
//! each row records the blended objective, every objective's value, the takeoff weight, the worst
//! constraint violation and feasibility, and the result ranks standardized linear main effects.
//! Sample points differ from SciPy's (different random streams), so results agree statistically,
//! not row for row; `grid` is identical and `sobol` is the same sequence up to its scrambling.

use super::{apply_dvs, boundary, parse_dvs, Dv, MdoError, Project, Sizing};
use serde_json::{json, Value};

pub(super) const METHODS: [&str; 4] = ["lhs", "sobol", "random", "grid"];

pub(super) struct Spec {
    pub method: &'static str,
    pub samples: usize,
    /// Extra project parameters to sample, as `{param, lower, upper}` objects.
    pub parameters: Vec<Value>,
}

/// The validated `doe` option, `None` when absent or empty.
pub(super) fn parse(opts: &Value) -> Result<Option<Spec>, String> {
    let Some(d) = opts.get("doe").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let Some(d) = d.as_object() else {
        return Err("doe must be a table".into());
    };
    if d.is_empty() {
        return Ok(None);
    }
    let name = d.get("method").and_then(Value::as_str).unwrap_or("lhs");
    let Some(method) = METHODS.iter().find(|m| **m == name) else {
        return Err(format!("doe.method must be one of {METHODS:?}"));
    };
    let n = d.get("samples").and_then(Value::as_i64).unwrap_or(50);
    if !(2..=5000).contains(&n) {
        return Err("doe.samples must be between 2 and 5000".into());
    }
    let parameters = match d.get("parameters") {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return Err("doe.parameters must be a list".into()),
    };
    Ok(Some(Spec {
        method,
        samples: n as usize,
        parameters,
    }))
}

/// Design variables plus the DOE's extra parameters, parsed together.
pub(super) fn all_dvs(p: &Project, opts: &Value, spec: &Spec) -> Result<Vec<Dv>, String> {
    let mut list = opts
        .get("design_variables")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    list.extend(spec.parameters.iter().cloned());
    parse_dvs(p, &json!({ "design_variables": list }))
}

/// Largest loading any W/S on the constraint envelope needs (the Python `max_required`).
fn max_required(prob: &Sizing, ws_lo: f64, ws_hi: f64) -> f64 {
    let p = prob.p;
    let r = &prob.res;
    (0..200)
        .filter_map(|i| {
            let ws = ws_lo + (ws_hi - ws_lo) * f64::from(i) / 199.0;
            r.layout
                .apply_floor(boundary(
                    p.method,
                    &r.constraints,
                    &r.aero,
                    &p.propulsion,
                    ws,
                ))
                .required
        })
        .fold(0.0, f64::max)
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// `n` points in the unit cube (rows of `d`), for the chosen method.
fn unit_samples(method: &str, n: usize, d: usize, seed: u64) -> Result<Vec<Vec<f64>>, String> {
    Ok(match method {
        "grid" => {
            if d == 0 {
                return Err("a grid needs at least one variable".into());
            }
            let per = ((n as f64).powf(1.0 / d as f64).round() as usize).max(2);
            // 2 levels per variable is the minimum; more variables than the sample cap allows
            // would be a huge (or overflowing) grid.
            let total = u32::try_from(d)
                .ok()
                .and_then(|e| per.checked_pow(e))
                .filter(|&t| t <= 100_000)
                .ok_or_else(|| {
                    format!("a grid over {d} variables has too many points; use lhs or sobol")
                })?;
            (0..total)
                .map(|k| {
                    let mut rem = k;
                    let mut row = vec![0.0; d];
                    // First variable slowest (NumPy meshgrid indexing 'ij').
                    for j in (0..d).rev() {
                        row[j] = (rem % per) as f64 / (per - 1) as f64;
                        rem /= per;
                    }
                    row
                })
                .collect()
        }
        "sobol" => {
            if d > acd_opt::sobol::MAX_DIM {
                return Err(format!(
                    "sobol sampling of more than {} variables needs the Python engine",
                    acd_opt::sobol::MAX_DIM
                ));
            }
            acd_opt::sobol::sobol(n, d, Some(seed))
        }
        "random" => {
            let mut g = Lcg(seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407));
            (0..n).map(|_| (0..d).map(|_| g.next()).collect()).collect()
        }
        _ => acd_opt::surrogate::latin_hypercube(n, &vec![(0.0, 1.0); d], seed, false),
    })
}

/// The sampled loading range: `loading_bounds`, else 0.001 to 3 times the largest required loading
/// on the constraint envelope, with the top capped at 1.5 times that (as the OpenMDAO engine does).
pub(super) fn loading_range(prob: &Sizing) -> (f64, f64) {
    let max_req = max_required(prob, prob.p.sweep.ws_min.0, prob.ws_hi);
    let (l_lo, l_hi) = prob
        .loading_bounds
        .unwrap_or((1e-3 * max_req, 3.0 * max_req));
    (l_lo, l_hi.min(1.5 * max_req))
}

/// Run the DOE on `prob` (the main sizing problem, refs and loading reference already set).
/// `dvs` are the design variables plus the extra parameters, in that order.
pub(super) fn run(
    prob: &Sizing,
    spec: &Spec,
    dvs: &[Dv],
    seed: u64,
    range: Option<(f64, f64)>,
    progress: &mut Option<&mut dyn FnMut(usize, f64, f64, f64) -> bool>,
) -> Result<Value, MdoError> {
    let p = prob.p;
    let (ws_lo, ws_hi) = (p.sweep.ws_min.0, p.sweep.ws_max.0);
    // The loading range comes from the envelope scan, which stops at the wing-loading cap.
    let (l_lo, l_hi) = range.unwrap_or_else(|| loading_range(prob));
    let mut lo = vec![ws_lo, l_lo];
    let mut hi = vec![ws_hi, l_hi];
    for d in dvs {
        lo.push(d.lo);
        hi.push(d.hi);
    }
    if l_lo.is_nan() || l_hi.is_nan() || l_lo >= l_hi {
        return Err(MdoError::Engine(
            "doe: the loading range is empty (check loading_bounds)".into(),
        ));
    }
    let d = lo.len();
    let unit = unit_samples(spec.method, spec.samples, d, seed).map_err(MdoError::Options)?;
    let names: Vec<String> = ["ws".to_string(), "loading".to_string()]
        .into_iter()
        .chain(dvs.iter().map(|v| v.path.clone()))
        .collect();
    let total = unit.len();
    let mut rows: Vec<Value> = Vec::with_capacity(total);
    // (x values, objective) of the rows that evaluated, for the effects.
    let mut ok: Vec<(Vec<f64>, f64)> = Vec::new();
    for (i, u) in unit.iter().enumerate() {
        let x: Vec<f64> = u
            .iter()
            .zip(lo.iter().zip(&hi))
            .map(|(u, (a, b))| a + u * (b - a))
            .collect();
        let xs: serde_json::Map<String, Value> = names
            .iter()
            .zip(&x)
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        let evaluated = evaluate(prob, dvs, &x);
        let row = match evaluated {
            Some(e) => {
                ok.push((x.clone(), e.objective));
                let outputs: serde_json::Map<String, Value> = prob
                    .w
                    .iter()
                    .zip(&e.values)
                    .map(|((k, _), v)| ((*k).to_string(), json!(v)))
                    .collect();
                json!({
                    "x": xs, "objective": e.objective, "outputs": outputs, "w0": e.w0,
                    "violation": e.violation, "feasible": e.violation < 1e-6,
                })
            }
            None => {
                json!({"x": xs, "objective": null, "outputs": {}, "w0": null, "violation": null, "feasible": false})
            }
        };
        rows.push(row);
        if let Some(cb) = progress.as_mut() {
            if !cb(i + 1, ok.last().map_or(f64::NAN, |o| o.1), x[0], x[1]) {
                return Err(MdoError::Cancelled);
            }
        }
    }
    let finite: Vec<&(Vec<f64>, f64)> = ok.iter().filter(|(_, f)| f.is_finite()).collect();
    let mut effects: Vec<(f64, Value)> = Vec::new();
    if finite.len() >= 3 {
        let n = finite.len() as f64;
        let y: Vec<f64> = finite.iter().map(|r| r.1).collect();
        let my = y.iter().sum::<f64>() / n;
        let sy = (y.iter().map(|v| (v - my).powi(2)).sum::<f64>() / n).sqrt();
        for (j, name) in names.iter().enumerate() {
            let xj: Vec<f64> = finite.iter().map(|r| r.0[j]).collect();
            let mx = xj.iter().sum::<f64>() / n;
            let sx = (xj.iter().map(|v| (v - mx).powi(2)).sum::<f64>() / n).sqrt();
            let (c, slope) = if sx > 0.0 && sy > 0.0 {
                let cov = xj
                    .iter()
                    .zip(&y)
                    .map(|(a, b)| (a - mx) * (b - my))
                    .sum::<f64>()
                    / n;
                let c = cov / (sx * sy);
                // polyfit slope * sd(x) / sd(y), which equals the correlation for a linear fit.
                (c, cov / (sx * sx) * sx / sy)
            } else {
                (0.0, 0.0)
            };
            effects.push((
                slope.abs(),
                json!({"param": name, "correlation": c, "standardized_effect": slope}),
            ));
        }
        effects.sort_by(|a, b| b.0.total_cmp(&a.0));
    }
    let feasible: Vec<&Value> = rows
        .iter()
        .filter(|r| r["feasible"] == true && r["objective"].as_f64().is_some_and(f64::is_finite))
        .collect();
    let best = feasible
        .iter()
        .min_by(|a, b| {
            a["objective"]
                .as_f64()
                .unwrap_or(f64::INFINITY)
                .total_cmp(&b["objective"].as_f64().unwrap_or(f64::INFINITY))
        })
        .map(|r| (*r).clone());
    let all_feasible = rows.iter().filter(|r| r["feasible"] == true).count();
    Ok(json!({
        "method": spec.method,
        "samples": rows.len(),
        "feasible": all_feasible,
        "variables": names.iter().zip(lo.iter().zip(&hi))
            .map(|(k, (a, b))| json!({"param": k, "lower": a, "upper": b})).collect::<Vec<_>>(),
        "best": best,
        "effects": effects.into_iter().map(|e| e.1).collect::<Vec<_>>(),
        "rows": rows,
    }))
}

struct Evaluated {
    objective: f64,
    values: Vec<f64>,
    w0: f64,
    violation: f64,
}

/// The model at one sample, `None` when the weight closure diverges or a variable cannot be applied.
fn evaluate(prob: &Sizing, dvs: &[Dv], x: &[f64]) -> Option<Evaluated> {
    let (ws, loading) = (x[0], x[1]);
    let run = |s: &Sizing| -> Option<Evaluated> {
        let pt = s.point(ws, loading);
        if !pt.ok {
            return None;
        }
        let (sized, _) = s.raw(ws, loading)?;
        let objective = s.blend(&pt.values);
        let violation = pt.margins.iter().copied().fold(0.0, f64::max);
        Some(Evaluated {
            objective,
            values: pt.values,
            w0: sized.w0,
            violation,
        })
    };
    if dvs.is_empty() {
        return run(prob);
    }
    let t: Vec<f64> = dvs
        .iter()
        .zip(&x[2..])
        .map(|(d, v)| (v - d.lo) / (d.hi - d.lo))
        .collect();
    let p2 = apply_dvs(prob.p, dvs, &t)?;
    let mut inner = Sizing::build(&p2, prob.w.clone()).ok()?;
    inner.refs = prob.refs.clone();
    inner.loading_ref = prob.loading_ref;
    inner.ws_ref = prob.ws_ref;
    inner.n_g = prob.n_g;
    inner.loading_bounds = prob.loading_bounds;
    run(&inner)
}
