//! Post-solution analysis for the native engine, mirroring `python/acd_mdo/optimize.py`:
//! constraint table with Lagrange multipliers, KKT residuals, post-optimal sensitivities
//! (envelope theorem) and a derivative cross-check.

use super::*;
use acd_opt::{fd, nnls::nnls};

const ACTIVE_TOL: f64 = 1e-4;

/// Everything the analysis needs from the finished solve.
pub(super) struct Inputs<'s, 'a> {
    pub prob: &'s Sizing<'a>,
    pub x: &'s [f64],
    pub g: &'s [f64],
    pub names: &'s [String],
    pub ws_cap: f64,
    pub cap_driver: Option<String>,
    pub required: &'s [Option<f64>],
    pub sensitivities: bool,
    pub check: bool,
}

pub(super) struct Analysis {
    pub constraints: Value,
    pub kkt: Value,
    pub kkt_satisfied: bool,
    pub objective_scale: f64,
    pub sensitivities: Option<Value>,
    pub derivative_check: Option<Value>,
}

fn scales(prob: &Sizing, n: usize) -> Vec<f64> {
    let mut sc = vec![1.0; n];
    sc[0] = prob.ws_ref;
    sc[1] = prob.loading_ref;
    sc
}

pub(super) fn analyse(i: &Inputs) -> Analysis {
    let prob = i.prob;
    let n = i.x.len();
    let sc = scales(prob, n);
    let j = fd::jacobian(|x: &[f64]| prob.eval_all(x), i.x, 2e-5);
    let scale_row = |r: &Vec<f64>| -> Vec<f64> { r.iter().zip(&sc).map(|(v, s)| v * s).collect() };
    let gf = scale_row(&j[0]);
    let m = i.names.len() + 1; // loading constraints plus the wing-loading cap
                               // Selected design checks (`[mdo.check_constraints]`) are the last constraints.
    let first_check = prob.n_g - prob.checks.len();
    let rows: Vec<usize> = (0..m).chain(first_check..prob.n_g).collect();
    let active: Vec<usize> = rows
        .iter()
        .copied()
        .filter(|&k| i.g[k] > -ACTIVE_TOL)
        .collect();
    let mut cols: Vec<Vec<f64>> = active.iter().map(|&k| scale_row(&j[1 + k])).collect();
    let (lo, hi) = prob.bounds();
    let mut bounds = Vec::new();
    for k in 0..n {
        let y = i.x[k] / sc[k];
        let (yl, yh) = (lo[k] / sc[k], hi[k] / sc[k]);
        let tol = ACTIVE_TOL * y.abs().max(1.0);
        let mut e = vec![0.0; n];
        // The wing-loading cap is both a constraint and the bound on W/S: count it once.
        let covered = k == 0 && i.ws_cap.is_finite() && hi[0] >= i.ws_cap * (1.0 - 1e-9);
        if y >= yh - tol && !covered {
            e[k] = 1.0;
            cols.push(e.clone());
            bounds.push((k, "upper"));
        }
        if y <= yl + tol {
            e[k] = -1.0;
            cols.push(e);
            bounds.push((k, "lower"));
        }
    }
    let neg_gf: Vec<f64> = gf.iter().map(|v| -v).collect();
    let lam = if cols.is_empty() {
        vec![]
    } else {
        nnls(&cols, &neg_gf)
    };
    let mut resid = gf.clone();
    for (c, l) in cols.iter().zip(&lam) {
        for (r, v) in resid.iter_mut().zip(c) {
            *r += l * v;
        }
    }
    let norm = |v: &[f64]| v.iter().map(|a| a * a).sum::<f64>().sqrt();
    let gnorm = norm(&gf).max(f64::MIN_POSITIVE);
    let gnorm = if norm(&gf) == 0.0 { 1.0 } else { gnorm };
    let stationarity = norm(&resid) / gnorm;
    let max_violation = rows.iter().fold(0.0f64, |a, &k| a.max(i.g[k]));
    let complementarity = active
        .iter()
        .enumerate()
        .map(|(p, &k)| (lam[p] * i.g[k]).abs())
        .fold(0.0, f64::max);
    let satisfied = stationarity < 1e-3 && max_violation < 1e-6;
    // Physical scale of the objective: f_phys = f * ref / weight for a single objective.
    let phys = if prob.w.len() == 1 && prob.w[0].1 > 0.0 {
        prob.refs[0] / prob.w[0].1
    } else {
        1.0
    };
    let mut table = Vec::new();
    for &k in &rows {
        let pos = active.iter().position(|&a| a == k);
        let mult = pos.map_or(0.0, |p| lam[p]) * phys;
        let is_check = k >= first_check;
        let mut e = json!({
            "name": if is_check { prob.checks[k - first_check].0.clone() } else if k < i.names.len() { i.names[k].clone() } else { i.cap_driver.clone().unwrap_or_else(|| "wing loading".into()) },
            "kind": if is_check { "check" } else if k < i.names.len() { "loading" } else { "wing_loading" },
            "g": i.g[k],
            "active": pos.is_some(),
            "multiplier": mult,
        });
        if is_check {
            if let Some(ws_max) = prob.checks[k - first_check].1 {
                e["ws_max"] = json!(ws_max);
                e["margin_percent"] = json!(-100.0 * i.g[k] / (1.0 + i.g[k]));
            } else {
                // Stability rows are `value / bound - 1` (or `1 - value / bound`): relative margin.
                e["margin_percent"] = json!(-100.0 * i.g[k]);
            }
        } else if k < i.names.len() {
            if let Some(req) = i.required.get(k).copied().flatten() {
                e["required"] = json!(req);
                if req > 0.0 {
                    e["margin_percent"] = json!(100.0 * (i.x[1] - req) / req);
                }
            }
        } else if i.ws_cap.is_finite() {
            e["ws_max"] = json!(i.ws_cap);
            e["margin_percent"] = json!(-100.0 * i.g[k] / (1.0 + i.g[k]));
        }
        table.push(e);
    }
    let var_name = |k: usize| match k {
        0 => "ws".to_string(),
        1 => "loading".to_string(),
        _ => prob.dvs[k - 2].path.clone(),
    };
    let kkt = json!({
        "stationarity": stationarity,
        "max_violation": max_violation,
        "complementarity": complementarity,
        "active_bounds": bounds.iter().map(|(k, s)| json!({"variable": var_name(*k), "side": s})).collect::<Vec<_>>(),
        "satisfied": satisfied,
    });
    let lam_g: Vec<(usize, f64)> = active
        .iter()
        .enumerate()
        .map(|(p, &k)| (k, lam[p]))
        .collect();
    Analysis {
        constraints: Value::Array(table),
        kkt,
        kkt_satisfied: satisfied,
        objective_scale: phys,
        sensitivities: i.sensitivities.then(|| sensitivities(i, &lam_g, phys)),
        derivative_check: i.check.then(|| derivative_check(i, &j)),
    }
}

const STRUCTURAL: [&str; 15] = [
    "name",
    "type",
    "kind",
    "lapse",
    "military",
    "class",
    "composite",
    "variable_sweep",
    "lift_system",
    "source",
    "configuration",
    "model",
    "ref_aspect_ratio",
    "ref_sweep",
    "ref_thickness",
];

/// Dotted paths and values of every numeric project scalar (the sections `python/acd_mdo` exposes).
fn parameters(p: &Project) -> Vec<(String, f64)> {
    let Ok(v) = serde_json::to_value(p) else {
        return vec![];
    };
    let mut out = Vec::new();
    fn walk(v: &Value, path: &str, out: &mut Vec<(String, f64)>) {
        match v {
            Value::Number(n) if n.is_f64() => {
                if let Some(x) = n.as_f64() {
                    out.push((path.to_string(), x));
                }
            }
            Value::Object(m) => {
                for (k, c) in m {
                    if !STRUCTURAL.contains(&k.as_str()) {
                        walk(c, &format!("{path}.{k}"), out);
                    }
                }
            }
            Value::Array(a) => {
                for (idx, c) in a.iter().enumerate() {
                    walk(c, &format!("{path}.{idx}"), out);
                }
            }
            _ => {}
        }
    }
    for sec in [
        "aero",
        "propulsion",
        "masses",
        "layout",
        "weight_model",
        "mission",
        "constraints",
    ] {
        if let Some(c) = v.get(sec) {
            walk(c, sec, &mut out);
        }
    }
    let mut out: Vec<(String, f64)> = out
        .into_iter()
        .map(|(k, x)| (k.trim_start_matches('.').to_string(), x))
        .collect();
    // Values the OpenMDAO engine also exposes although the project file leaves them unset: the
    // resolved layout factors, landing-roll options at their defaults, and the geometry table.
    let mut extra: Vec<String> = [
        "cd0_factor",
        "k1_factor",
        "cl_max_clean_factor",
        "cl_max_takeoff_factor",
        "cl_max_landing_factor",
        "delta_cd0",
        "fixed_fraction_factor",
        "wing_mass_factor",
        "empty_weight_factor",
    ]
    .iter()
    .map(|k| format!("layout.{k}"))
    .collect();
    // Lift + cruise derives the fraction from hover power; the other systems hold a number.
    if v["layout"]["lift_system"] != "lift_plus_cruise" {
        extra.push("layout.lift_system_fraction".into());
    }
    if let Some(cs) = v.get("constraints").and_then(Value::as_array) {
        for (i, c) in cs.iter().enumerate() {
            let keys: &[&str] = match c["type"].as_str() {
                Some("takeoff_roll") => &[
                    "altitude",
                    "beta",
                    "cdr",
                    "liftoff_speed_factor",
                    "mu",
                    "rotation_time",
                ],
                Some("landing_roll") => &[
                    "altitude",
                    "beta",
                    "cdr",
                    "touchdown_speed_factor",
                    "decel_g",
                    "free_roll_time",
                    "braking_mu",
                    "reverse_thrust",
                    "chute_cd",
                ],
                Some("hover_floor") => &["beta", "cdr"],
                _ => &[],
            };
            extra.extend(keys.iter().map(|k| format!("constraints.{i}.{k}")));
        }
    }
    extra.extend(["weight_model.a", "weight_model.b", "weight_model.c"].map(String::from));
    if v["mdo"].get("geometry").is_some() {
        for k in [
            "aspect_ratio",
            "sweep",
            "thickness",
            "wing_cd0_share",
            "kappa",
            "ar_exponent",
            "xcm",
        ] {
            extra.push(format!("geometry.{k}"));
        }
    }
    out.retain(|(k, _)| k != "layout.stol_distance");
    let mut base = v.clone();
    for path in extra {
        if out.iter().any(|(k, _)| *k == path) {
            continue;
        }
        if let Some(x) = super::param_start(&mut base, p, &path) {
            out.push((path, x));
        }
    }
    out
}

fn label(p: &Project, path: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    if parts.len() >= 3 && (parts[0] == "constraints" || parts[0] == "mission") {
        if let Ok(idx) = parts[1].parse::<usize>() {
            if let Ok(v) = serde_json::to_value(p) {
                if let Some(n) = v[parts[0]][idx]["name"].as_str() {
                    return format!("{n}: {}", parts[2..].join("."));
                }
            }
        }
    }
    path.to_string()
}

/// A [`Sizing`] on `p` with the same scaling, variables and constraint layout as `base`.
fn clone_on<'b>(base: &Sizing, p: &'b Project) -> Option<Sizing<'b>> {
    let mut s = Sizing::build(p, base.w.clone()).ok()?;
    s.dvs = base.dvs.clone();
    s.refs = base.refs.clone();
    s.loading_ref = base.loading_ref;
    s.ws_ref = base.ws_ref;
    s.n_g = base.n_g;
    s.cap = base.cap;
    Some(s)
}

/// Post-optimal `d f* / d p` for every parameter that is not a design variable:
/// `df/dp + sum lambda_i dg_i/dp` at the optimum (envelope theorem).
fn sensitivities(i: &Inputs, lam: &[(usize, f64)], phys: f64) -> Value {
    let base = i.prob;
    let f_star = {
        let v = base.eval_all(i.x);
        v[0] * phys
    };
    let dvp: Vec<&str> = base.dvs.iter().map(|d| d.path.as_str()).collect();
    let mut out = Vec::new();
    for (path, v) in parameters(base.p) {
        if dvp.contains(&path.as_str()) {
            continue;
        }
        let h = 1e-3 * v.abs().max(1e-6);
        let eval_at = |val: f64| -> Option<Vec<f64>> {
            let q = set_param(base.p, &path, val)?;
            let s = clone_on(base, &q)?;
            let r = s.eval_all(i.x);
            (r[0] != 10.0).then_some(r)
        };
        let (Some(a1), Some(m1), Some(a2), Some(m2)) = (
            eval_at(v + h),
            eval_at(v - h),
            eval_at(v + 2.0 * h),
            eval_at(v - 2.0 * h),
        ) else {
            continue;
        };
        let d = |k: usize| (8.0 * (a1[k] - m1[k]) - (a2[k] - m2[k])) / (12.0 * h);
        let mut df = d(0);
        for &(k, l) in lam {
            df += l * d(1 + k);
        }
        df *= phys;
        out.push(json!({
            "param": path,
            "label": label(base.p, &path),
            "value": v,
            "derivative": df,
            "elasticity": if f_star != 0.0 { json!(df * v / f_star) } else { Value::Null },
        }));
    }
    out.sort_by(|a, b| {
        let e = |x: &Value| x["elasticity"].as_f64().unwrap_or(0.0).abs();
        e(b).total_cmp(&e(a))
    });
    Value::Array(out)
}

/// Cross-check the gradients the solver used against an independent estimate
/// (second-order central differences at a different step).
fn derivative_check(i: &Inputs, used: &[Vec<f64>]) -> Value {
    let prob = i.prob;
    let n = i.x.len();
    let mut worst = (0.0f64, None::<String>);
    let mut worst_abs = 0.0f64;
    let rows = used.len();
    let centre = prob.eval_all(i.x);
    let mut skipped = 0usize;
    let sc = scales(prob, n);
    for c in 0..n {
        let step = 1e-4 * i.x[c].abs().max(1.0);
        let at = |d: f64| {
            let mut xp = i.x.to_vec();
            xp[c] += d;
            prob.eval_all(&xp)
        };
        let (fp, fm, fp2, fm2) = (at(step), at(-step), at(2.0 * step), at(-2.0 * step));
        let name = match c {
            0 => "ws".to_string(),
            1 => "loading".to_string(),
            k => prob.dvs[k - 2].path.clone(),
        };
        for r in 0..rows {
            // A margin pinned at its infeasible sentinel (1.0) is a cliff, not a smooth function.
            if r > 0
                && centre[r] != 1.0
                && (fp[r] == 1.0 || fm[r] == 1.0 || fp2[r] == 1.0 || fm2[r] == 1.0)
            {
                skipped += 1;
                continue;
            }
            // Compare in the solver's O(1) scaled variables, with an absolute floor on tiny slopes.
            let other = (8.0 * (fp[r] - fm[r]) - (fp2[r] - fm2[r])) / (12.0 * step) * sc[c];
            let mine = used[r][c] * sc[c];
            let err = (mine - other).abs();
            let mag = mine.abs().max(other.abs());
            let rel = err / mag.max(1e-3);
            worst_abs = worst_abs.max(err);
            if rel > worst.0 {
                let of = if r == 0 {
                    "objective".to_string()
                } else {
                    format!("constraint {}", r - 1)
                };
                worst = (rel, Some(format!("d {of} / d {name}")));
            }
        }
    }
    json!({
        "method": "4th-order central FD (solver, step 2e-5) vs 4th-order central FD at step 1e-4",
        "max_relative_error": worst.0,
        "max_absolute_error": worst_abs,
        "worst": worst.1,
        "pairs": rows * n - skipped,
        "skipped_at_cliff": skipped,
        "ok": worst.0 < 1e-3,
    })
}
