//! Post-optimal sensitivities by the envelope theorem:
//! `df*/dp = df/dp + sum_i lambda_i dg_i/dp`, with the partials taken by central differences of
//! the physics at the fixed optimum (the design variables do not move).

use crate::problem::Sizing;
use acd_core::Project;
use serde_json::{json, Value};

/// Dotted paths and values of every numeric (float) input the Python engine exposes:
/// `aero.*`, `propulsion.*`, `masses.*`, `constraints.<i>.*`, `mission.<i>.*`.
pub fn parameters(p: &Project) -> Vec<(String, f64)> {
    let v = serde_json::to_value(p).unwrap_or(Value::Null);
    let mut out = Vec::new();
    let mut leaves = |prefix: String, o: &Value| {
        if let Some(m) = o.as_object() {
            for (k, x) in m {
                if let Value::Number(n) = x {
                    if n.is_f64() {
                        out.push((format!("{prefix}.{k}"), n.as_f64().unwrap_or(0.0)));
                    }
                }
            }
        }
    };
    for sec in ["aero", "propulsion", "masses"] {
        leaves(sec.to_string(), &v[sec]);
    }
    for sec in ["mission", "constraints"] {
        for (i, item) in v[sec].as_array().into_iter().flatten().enumerate() {
            leaves(format!("{sec}.{i}"), item);
        }
    }
    out
}

fn with_value(p: &Project, path: &str, value: f64) -> Option<Project> {
    let mut v = serde_json::to_value(p).ok()?;
    let mut cur = &mut v;
    for part in path.split('.') {
        cur = match part.parse::<usize>() {
            Ok(i) => cur.get_mut(i)?,
            Err(_) => cur.get_mut(part)?,
        };
    }
    *cur = json!(value);
    serde_json::from_value(v).ok()
}

/// One entry per parameter, sorted by decreasing absolute elasticity. `active` holds the row
/// indices with multipliers `lam` (scaled space); `phys` converts to the physical objective.
pub fn sensitivities(
    p: &Project,
    prob: &Sizing,
    x_phys: (f64, f64),
    active: &[usize],
    lam: &[f64],
    phys: f64,
    f_star: f64,
) -> Vec<Value> {
    let mut out = Vec::new();
    for (path, v) in parameters(p) {
        let h = if v != 0.0 { 1e-5 * v.abs() } else { 1e-6 };
        let eval = |val: f64| -> Option<(f64, Vec<f64>)> {
            let p2 = with_value(p, &path, val)?;
            let q = prob.with_project(&p2)?;
            let e = q.eval_physical(x_phys.0, x_phys.1)?;
            Some((e.f, e.g))
        };
        let d = match (eval(v + h), eval(v - h)) {
            (Some((fp, gp)), Some((fm, gm))) => {
                let mut d = (fp - fm) / (2.0 * h);
                for (c, &i) in active.iter().enumerate() {
                    d += lam[c] * (gp[i] - gm[i]) / (2.0 * h);
                }
                Some(d * phys)
            }
            _ => None,
        };
        out.push(json!({
            "param": path,
            "value": v,
            "derivative": d,
            "elasticity": d.and_then(|d| (f_star != 0.0).then(|| d * v / f_star)),
        }));
    }
    out.sort_by(|a, b| {
        let k = |x: &Value| x["elasticity"].as_f64().map_or(0.0, f64::abs);
        k(b).total_cmp(&k(a))
    });
    out
}
