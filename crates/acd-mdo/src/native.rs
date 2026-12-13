//! Native (pure Rust) optimizer: no Python, no subprocess. Runs on iOS and is much faster to start.
//!
//! Solves the same problem as `python/acd_mdo` for the core case: design variables `ws` and
//! `loading`, any weighted blend of takeoff / empty / fuel weight, wing area and installed
//! thrust, every constraint of the diagram (all methods and layouts), and the weight closure.
//! Gradients are fourth-order central differences of the engine's own physics (accurate to
//! about 1e-10); the optimizer is `acd_opt::slsqp`.
//!
//! [`unsupported`] says why a run needs the Python engine instead (extra design variables,
//! Pareto and parametric studies, other optimizers).

use crate::MdoError;
use acd_core::atmosphere::G0;
use acd_core::methods::{boundary, max_wing_loading};
use acd_core::sizing::size_with;
use acd_core::Project;
use acd_opt::slsqp::{minimize_with, Eval, Grad, Options, Problem, Status};
use serde_json::{json, Value};
use std::time::Instant;

const KNOWN: [&str; 7] = [
    "takeoff_weight",
    "empty_weight",
    "fuel_weight",
    "wing_area",
    "installed",
    "cost",
    "x",
];

/// Why this run cannot use the native engine, or `None` when it can.
pub fn unsupported(p: &Project, opts: &Value) -> Option<String> {
    let o = opts.as_object()?;
    let busy = |k: &str| match o.get(k) {
        None | Some(Value::Null) => false,
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => true,
    };
    for (k, why) in [
        ("pareto", "Pareto studies"),
        ("parametric", "parametric studies"),
        ("cost", "cost options passed outside the project"),
        ("geometry", "geometry variables"),
        ("ws_bounds", "custom wing-loading bounds"),
        ("loading_bounds", "custom loading bounds"),
    ] {
        if busy(k) {
            return Some(format!("{why} still need the Python engine"));
        }
    }
    if let Err(why) = parse_dvs(p, opts) {
        return Some(why);
    }
    if let Some(opt) = o.get("optimizer").and_then(Value::as_str) {
        if opt != "SLSQP" {
            return Some(format!("optimizer {opt} needs the Python engine"));
        }
    }
    weights(p, opts).err()
}

fn weights(p: &Project, opts: &Value) -> Result<Vec<(&'static str, f64)>, String> {
    let spec = match opts.get("objective") {
        Some(v) if !v.is_null() => v.clone(),
        _ => serde_json::to_value(p.objective).map_err(|e| e.to_string())?,
    };
    let pairs: Vec<(String, f64)> = match spec {
        Value::String(s) => vec![(s, 1.0)],
        Value::Object(m) => m
            .into_iter()
            .map(|(k, v)| (k, v.as_f64().unwrap_or(-1.0)))
            .collect(),
        _ => return Err("objective must be a name or a table".into()),
    };
    let mut out = Vec::new();
    for (k, w) in pairs {
        let name = KNOWN[..6]
            .iter()
            .find(|n| **n == k)
            .ok_or(format!("unknown objective '{k}'"))?;
        if w < 0.0 {
            return Err(format!("objective weight for '{k}' must be non-negative"));
        }
        out.push((*name, w));
    }
    if !out.iter().any(|(_, w)| *w > 0.0) {
        return Err("at least one objective weight must be positive".into());
    }
    Ok(out)
}

/// A user design variable: a numeric project parameter (SI) between `lo` and `hi`.
#[derive(Clone, Debug)]
struct Dv {
    path: String,
    lo: f64,
    hi: f64,
    start: f64,
}

fn json_slot<'a>(v: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    let mut cur = v;
    for t in path.split('.') {
        cur = match t.parse::<usize>() {
            Ok(i) if cur.is_array() => cur.get_mut(i)?,
            _ => cur.get_mut(t)?,
        };
    }
    Some(cur)
}

fn parse_dvs(p: &Project, opts: &Value) -> Result<Vec<Dv>, String> {
    let Some(list) = opts.get("design_variables").and_then(Value::as_array) else {
        return Ok(vec![]);
    };
    let mut base = serde_json::to_value(p).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for d in list {
        let path = d
            .get("param")
            .and_then(Value::as_str)
            .ok_or("design variable without a param")?;
        let (lo, hi) = (
            d.get("lower").and_then(Value::as_f64),
            d.get("upper").and_then(Value::as_f64),
        );
        let (Some(lo), Some(hi)) = (lo, hi) else {
            return Err(format!(
                "design variable '{path}': bounds with units need the Python engine"
            ));
        };
        if lo >= hi {
            return Err(format!("design variable '{path}' needs lower < upper"));
        }
        let start = json_slot(&mut base, path)
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("design variable '{path}' is not a numeric Rust project field (geometry and derived parameters need the Python engine)"))?;
        out.push(Dv {
            path: path.to_string(),
            lo,
            hi,
            start: start.clamp(lo, hi),
        });
    }
    Ok(out)
}

fn apply_dvs(p: &Project, dvs: &[Dv], z: &[f64]) -> Option<Project> {
    let mut v = serde_json::to_value(p).ok()?;
    for (d, t) in dvs.iter().zip(z) {
        *json_slot(&mut v, &d.path)? = serde_json::json!(d.lo + t * (d.hi - d.lo));
    }
    serde_json::from_value(v).ok()
}

struct Sizing<'a> {
    p: &'a Project,
    res: acd_core::project::Resolved,
    w: Vec<(&'static str, f64)>,
    refs: Vec<f64>,
    loading_ref: f64,
    ws_hi: f64,
    ws_cap: f64,
    n_g: usize,
    dvs: Vec<Dv>,
    cost_in: acd_core::cost::CostInputs,
    vmax: f64,
    mmax: f64,
    propeller: bool,
}

impl<'a> Sizing<'a> {
    fn build(p: &'a Project, w: Vec<(&'static str, f64)>) -> Result<Sizing<'a>, MdoError> {
        let res = p.resolve();
        let (ws_cap, _) = max_wing_loading(p.method, &res.constraints, &res.aero, &p.propulsion);
        Ok(Sizing {
            p,
            res,
            w,
            refs: vec![],
            loading_ref: 1.0,
            ws_hi: p.sweep.ws_max.0.min(ws_cap).max(p.sweep.ws_min.0 * 1.0001),
            ws_cap,
            n_g: 0,
            dvs: vec![],
            cost_in: p
                .cost_inputs()
                .map_err(|e| MdoError::Options(e.to_string()))?,
            vmax: acd_core::cost::max_speed_kmh(&p.constraints),
            mmax: acd_core::cost::max_mach(&p.constraints),
            propeller: p.propulsion.is_propeller(),
        })
    }
}

struct Point {
    values: Vec<f64>,
    margins: Vec<f64>,
    ok: bool,
}

impl Sizing<'_> {
    fn raw(&self, ws: f64, loading: f64) -> Option<(acd_core::sizing::Sized, Vec<Option<f64>>)> {
        let p = self.p;
        let r = &self.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        let s = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            loading,
        )?;
        Some((s, b.per_constraint.into_iter().map(|(_, v)| v).collect()))
    }

    fn point(&self, ws: f64, loading: f64) -> Point {
        let mut margins = Vec::with_capacity(self.n_g);
        let r = &self.res;
        let p = self.p;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        for (_, v) in &b.per_constraint {
            margins.push(match v {
                Some(req) => (req - loading) / self.loading_ref,
                None => 1.0,
            });
        }
        margins.push(if self.ws_cap.is_finite() {
            ws / self.ws_cap - 1.0
        } else {
            -1.0
        });
        let sized = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            loading,
        );
        let (values, ok) = match &sized {
            Some(s) => (self.objective_values(s, ws, loading), true),
            None => (vec![0.0; self.w.len()], false),
        };
        margins.push(if ok { -1.0 } else { 1.0 });
        Point {
            values,
            margins,
            ok,
        }
    }

    fn objective_values(&self, s: &acd_core::sizing::Sized, ws: f64, loading: f64) -> Vec<f64> {
        self.w
            .iter()
            .map(|(k, _)| match *k {
                "takeoff_weight" => s.w0,
                "empty_weight" => s.empty,
                "fuel_weight" => s.fuel,
                "wing_area" => s.w0 * G0 / ws,
                "cost" => {
                    acd_core::cost::estimate(
                        &self.cost_in,
                        s.empty,
                        self.vmax,
                        self.mmax,
                        loading * s.w0 * G0,
                        self.propeller,
                    )
                    .per_aircraft
                }
                _ => loading * s.w0 * G0,
            })
            .collect()
    }

    fn blend(&self, values: &[f64]) -> f64 {
        self.w
            .iter()
            .zip(values)
            .zip(&self.refs)
            .map(|(((_, w), v), r)| w * v / r)
            .sum()
    }

    fn eval_all(&self, x: &[f64]) -> Vec<f64> {
        if self.dvs.is_empty() {
            return self.eval_xy(x[0], x[1]);
        }
        let bad = || {
            let mut v = vec![10.0];
            v.extend(vec![1.0; self.n_g]);
            v
        };
        let Some(p2) = apply_dvs(self.p, &self.dvs, &x[2..]) else {
            return bad();
        };
        let Ok(mut inner) = Sizing::build(&p2, self.w.clone()) else {
            return bad();
        };
        inner.refs = self.refs.clone();
        inner.loading_ref = self.loading_ref;
        inner.n_g = self.n_g;
        inner.eval_xy(x[0], x[1])
    }

    fn eval_xy(&self, ws: f64, loading: f64) -> Vec<f64> {
        let pt = self.point(ws, loading);
        let f = if pt.ok { self.blend(&pt.values) } else { 10.0 };
        let mut v = vec![f];
        v.extend(pt.margins);
        v
    }
}

impl Problem for Sizing<'_> {
    fn n(&self) -> usize {
        2 + self.dvs.len()
    }
    fn n_ineq(&self) -> usize {
        self.n_g
    }
    fn bounds(&self) -> (Vec<f64>, Vec<f64>) {
        let k = self.dvs.len();
        let mut lo = vec![self.p.sweep.ws_min.0, 0.01 * self.loading_ref];
        let mut hi = vec![self.ws_hi, 20.0 * self.loading_ref];
        lo.extend(vec![0.0; k]);
        hi.extend(vec![1.0; k]);
        (lo, hi)
    }
    fn eval(&mut self, x: &[f64]) -> Eval {
        let v = self.eval_all(x);
        Eval {
            f: v[0],
            g: v[1..].to_vec(),
            h: vec![],
        }
    }
    fn grad(&mut self, x: &[f64]) -> Grad {
        let this: &Sizing = self;
        let j = acd_opt::fd::jacobian(|x: &[f64]| this.eval_all(x), x, 1e-4);
        Grad {
            df: j[0].clone(),
            dg: j[1..].to_vec(),
            dh: vec![],
        }
    }
}

/// Run the native optimizer. `opts` is the `[mdo]` table (JSON). Errors with
/// [`MdoError::Options`] if the run needs the Python engine (see [`unsupported`]).
pub fn run_native(
    p: &Project,
    opts: &Value,
    mut progress: Option<&mut dyn FnMut(usize, f64, f64, f64) -> bool>,
) -> Result<Value, MdoError> {
    if let Some(why) = unsupported(p, opts) {
        return Err(MdoError::Options(why));
    }
    let t0 = Instant::now();
    let w = weights(p, opts).map_err(MdoError::Options)?;
    let dvs = parse_dvs(p, opts).map_err(MdoError::Options)?;
    let t_start: Vec<f64> = dvs
        .iter()
        .map(|d| (d.start - d.lo) / (d.hi - d.lo))
        .collect();
    let p0 = apply_dvs(p, &dvs, &t_start).ok_or_else(|| {
        MdoError::Options("could not apply the design variables to the project".into())
    })?;
    let p = &p0;
    let mut prob = Sizing::build(p, w)?;
    prob.dvs = dvs.clone();
    let (lo, hi) = (p.sweep.ws_min.0, prob.ws_hi);
    // Starting point: best sized design on the constraint envelope (200-point scan).
    let mut best: Option<(f64, f64, f64)> = None;
    let mut scan: Vec<(f64, f64)> = Vec::new();
    let mut first: Option<Vec<f64>> = None;
    let blend_raw = |pr: &Sizing, vals: &[f64], refs: &[f64]| -> f64 {
        pr.w.iter()
            .zip(vals)
            .zip(refs)
            .map(|(((_, w), v), r)| w * v / r)
            .sum()
    };
    for i in 0..200 {
        let ws = lo + (hi - lo) * i as f64 / 199.0;
        let r = &prob.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        let Some(req) = b.required else { continue };
        let Some(s) = size_with(
            &p.masses,
            &p.weight_model,
            &r.layout,
            &p.mission,
            &r.aero,
            ws,
            req,
        ) else {
            continue;
        };
        let vals = prob.objective_values(&s, ws, req);
        let refs = first
            .get_or_insert_with(|| vals.iter().map(|v| v.abs().max(1e-12)).collect())
            .clone();
        let f = blend_raw(&prob, &vals, &refs);
        scan.push((ws, req));
        if best.is_none_or(|(_, _, bf)| f < bf) {
            best = Some((ws, req, f));
        }
    }
    let (ws0, l0, _) = best.ok_or_else(|| MdoError::Engine("no feasible point on the constraint envelope; the requirements cannot all be met with this weight model".into()))?;
    let (s0, _) = prob
        .raw(ws0, l0)
        .ok_or_else(|| MdoError::Engine("weight closure diverged at the starting point".into()))?;
    prob.refs = prob
        .objective_values(&s0, ws0, l0)
        .iter()
        .map(|v| v.abs().max(1e-12))
        .collect();
    prob.loading_ref = l0.max(1e-9);
    prob.n_g = prob.point(ws0, l0).margins.len();
    let tol = opts
        .get("tol")
        .and_then(Value::as_f64)
        .unwrap_or(1e-10)
        .max(1e-12);
    let maxiter = opts.get("maxiter").and_then(Value::as_u64).unwrap_or(300) as usize;
    let options = Options {
        max_iter: maxiter,
        tol: tol.max(1e-9),
        verbose: false,
    };
    let mut cancelled = false;
    // The main start, then `multistart` more spread along the feasible envelope.
    let extra = opts.get("multistart").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut starts = vec![(ws0, l0)];
    for k in 0..extra.min(scan.len().saturating_sub(1)) {
        let i = (k * 2 + 1) * scan.len() / (2 * extra.min(scan.len()));
        starts.push(scan[i.min(scan.len() - 1)]);
    }
    let mut best_out: Option<acd_opt::Outcome> = None;
    let mut starts_run = 0;
    for (w, l) in starts {
        let mut x0 = vec![w, l];
        x0.extend(&t_start);
        let o = minimize_with(&mut prob, &x0, &options, &mut |it, x, f, _| {
            let keep = progress.as_mut().is_none_or(|cb| cb(it, f, x[0], x[1]));
            cancelled |= !keep;
            keep
        });
        if cancelled {
            return Err(MdoError::Cancelled);
        }
        starts_run += 1;
        let better = match &best_out {
            None => true,
            Some(b) => (o.violation < 1e-6) && (b.violation >= 1e-6 || o.f < b.f),
        };
        if better {
            best_out = Some(o);
        }
    }
    let out = best_out.expect("at least one start");
    // Report on the project with the optimal design variables applied.
    let p_final = apply_dvs(p, &dvs, &out.x[2..])
        .ok_or_else(|| MdoError::Engine("could not apply the optimal design variables".into()))?;
    let p = &p_final;
    let mut fin = Sizing::build(p, prob.w.clone())?;
    fin.refs = prob.refs.clone();
    fin.loading_ref = prob.loading_ref;
    let prob = fin;
    let cap_driver = max_wing_loading(
        p.method,
        &prob.res.constraints,
        &prob.res.aero,
        &p.propulsion,
    )
    .1;
    let dv_out: Vec<Value> = dvs
        .iter()
        .zip(&out.x[2..])
        .map(|(d, t)| json!({"param": d.path, "value": d.lo + t * (d.hi - d.lo), "lower": d.lo, "upper": d.hi, "at_bound": *t < 1e-6 || *t > 1.0 - 1e-6}))
        .collect();
    let (ws, loading) = (out.x[0], out.x[1]);
    let (s, per) = prob
        .raw(ws, loading)
        .ok_or_else(|| MdoError::Engine("weight closure diverged at the optimum".into()))?;
    let vals = prob.objective_values(&s, ws, loading);
    let objective = prob.blend(&vals);
    let names: Vec<String> = {
        let r = &prob.res;
        let b = r.layout.apply_floor(boundary(
            p.method,
            &r.constraints,
            &r.aero,
            &p.propulsion,
            ws,
        ));
        b.per_constraint.into_iter().map(|(n, _)| n).collect()
    };
    let mut active = Vec::new();
    for (i, n) in names.iter().enumerate() {
        if out.g[i] > -1e-6 {
            active.push(json!({"name": n, "kind": "loading", "multiplier": out.lambda_g[i] / prob.loading_ref}));
        }
    }
    let k = names.len();
    if out.g[k] > -1e-6 {
        active.push(json!({"name": cap_driver.clone().unwrap_or_else(|| "wing loading".into()), "kind": "max_wing_loading", "multiplier": out.lambda_g[k]}));
    }
    let feasible = out.violation < 1e-6;
    let status = if feasible && out.status == Status::Converged {
        "optimal"
    } else if feasible {
        "feasible"
    } else {
        "infeasible"
    };
    let _ = per;
    let design = json!({
        "ws": ws, "loading": loading, "w0": s.w0, "empty": s.empty, "fuel": s.fuel, "wing": s.wing,
        "engine": s.engine, "fixed": s.fixed, "lift_system": s.lift_system,
        "wing_area": s.w0 * G0 / ws, "installed": loading * s.w0 * G0, "objective": objective * 1.0,
    });
    let secs = t0.elapsed().as_secs_f64();
    Ok(json!({
        "engine": "native",
        "status": status,
        "optimizer": "SLSQP (native Rust)",
        "design": design,
        "objective": {"blend": objective, "values": prob.w.iter().zip(&vals).map(|((k, w), v)| json!({"name": k, "weight": w, "value": v})).collect::<Vec<_>>()},
        "active": active,
        "design_variables": dv_out,
        "iterations": out.iterations,
        "starts": starts_run,
        "evaluations": out.n_eval,
        "history": out.history,
        "seconds": secs,
        "summary_text": format!(
            "native SLSQP: {status} after {} iterations ({:.0} ms)\n  W/S = {ws:.2} N/m2, loading = {loading:.4}, W0 = {:.1} kg, wing area = {:.2} m2",
            out.iterations, secs * 1e3, s.w0, s.w0 * G0 / ws
        ),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rust_envelope_optimum() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "toml") {
                continue;
            }
            let Ok(p) = Project::from_toml(&std::fs::read_to_string(&path).unwrap()) else {
                continue;
            };
            let Some(d) = acd_core::solve::solve(&p).design else {
                continue;
            };
            let opts = json!({});
            if unsupported(&p, &opts).is_some() {
                continue;
            }
            let r = run_native(&p, &opts, None).unwrap();
            let ours = r["design"]["w0"].as_f64().unwrap();
            let theirs = d.sized.w0;
            let (obj_ours, obj_theirs) = (r["objective"]["blend"].as_f64().unwrap(), 1.0);
            let _ = (obj_ours, obj_theirs);
            assert!(r["status"] != "infeasible", "{path:?}");
            assert!(
                ours <= theirs * (1.0 + 1e-3),
                "{path:?}: native {ours} vs rust {theirs}"
            );
            n += 1;
        }
        assert!(n >= 3, "only {n} examples compared");
    }
}
