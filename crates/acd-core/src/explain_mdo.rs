//! Deterministic explanation of an OpenMDAO (or native) optimizer result.
//!
//! Companion to [`crate::explain`]: pure functions over the result JSON that `acd mdo --json`
//! and the OpenMDAO tab produce. Nothing is re-solved and no finite differences are taken. Costs
//! come only from the Lagrange multipliers the optimizer reported; when none were reported the
//! text says "sensitivity not reported" instead of inventing a number. Values are SI.

use serde::Serialize;
use serde_json::Value;

/// Relative tolerance for "sits on its bound".
const BOUND_TOL: f64 = 1e-6;
/// Suggested widening, as a fraction of the current bound span.
const WIDEN: f64 = 0.25;

/// The constraint-diagram design point to compare against (SI).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DiagramPoint {
    pub ws: f64,
    pub loading: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct BoundNote {
    pub variable: String,
    pub side: String,
    pub value: f64,
    pub bound: f64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActiveNote {
    pub name: String,
    pub kind: String,
    pub multiplier: Option<f64>,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MdoExplanation {
    pub headline: String,
    pub bounds: Vec<BoundNote>,
    pub active: Vec<ActiveNote>,
    pub vs_diagram: Option<String>,
    pub suggestions: Vec<String>,
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn g(x: f64) -> String {
    format!("{x:.4}")
}

/// Design-variable value: the design block (OpenMDAO) or the entry's own `value` (native).
fn dv_value(result: &Value, dv: &Value, param: &str) -> Option<f64> {
    f(dv, "value").or_else(|| {
        result
            .get("design")
            .and_then(|d| d.get("design_variables"))
            .and_then(|m| m.get(param))
            .and_then(Value::as_f64)
    })
}

fn bounds(result: &Value, out: &mut Vec<BoundNote>) {
    let Some(dvs) = result.get("design_variables").and_then(Value::as_array) else {
        return;
    };
    for dv in dvs {
        let Some(param) = s(dv, "param") else {
            continue;
        };
        let (Some(lo), Some(hi)) = (f(dv, "lower"), f(dv, "upper")) else {
            continue;
        };
        let Some(x) = dv_value(result, dv, param) else {
            continue;
        };
        let tol = BOUND_TOL * (1.0 + x.abs().max(hi - lo));
        let side = if x <= lo + tol {
            "lower"
        } else if x >= hi - tol {
            "upper"
        } else {
            continue;
        };
        let bound = if side == "lower" { lo } else { hi };
        out.push(BoundNote {
            variable: param.to_string(),
            side: side.to_string(),
            value: x,
            bound,
            text: format!(
                "{param} sits on its {side} bound ({}). The optimizer wanted to go further, so the bound, not the physics, limits this design; its multiplier is not reported, so the gain from moving it is unknown.",
                g(bound)
            ),
        });
    }
}

fn multiplier_of(result: &Value, name: &str, row: &Value) -> Option<f64> {
    f(row, "multiplier").or_else(|| {
        result
            .get("active")
            .and_then(Value::as_array)?
            .iter()
            .find(|a| s(a, "name") == Some(name))
            .and_then(|a| f(a, "multiplier"))
    })
}

fn active(result: &Value, out: &mut Vec<ActiveNote>) {
    let Some(rows) = result.get("constraints").and_then(Value::as_array) else {
        return;
    };
    for r in rows {
        if r.get("active").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let name = s(r, "name").unwrap_or("?").to_string();
        let kind = s(r, "kind").unwrap_or("").to_string();
        let m = multiplier_of(result, &name, r);
        let text = match m {
            Some(m) if m.abs() > 0.0 => format!(
                "{name} is active. Multiplier {} (objective units per unit of normalised margin), so tightening it by 1 percent costs about {} and relaxing it by 1 percent saves about the same, to first order.",
                g(m),
                g(m.abs() * 0.01)
            ),
            Some(_) => format!(
                "{name} is active but its multiplier is zero: it touches the limit without costing the objective."
            ),
            None => format!("{name} is active; sensitivity not reported."),
        };
        out.push(ActiveNote {
            name,
            kind,
            multiplier: m,
            text,
        });
    }
}

fn versus(result: &Value, diagram: Option<DiagramPoint>) -> Option<String> {
    let design = result.get("design")?;
    let (ws, ld) = (f(design, "ws")?, f(design, "loading")?);
    let pt = diagram.or_else(|| {
        let r = result.get("reference")?.get("rust")?;
        Some(DiagramPoint {
            ws: f(r, "ws")?,
            loading: f(r, "loading")?,
        })
    })?;
    let rel = |a: f64, b: f64| {
        if b != 0.0 {
            100.0 * (a - b) / b.abs()
        } else {
            0.0
        }
    };
    let mut t = format!(
        "The optimizer chose W/S {:.2} N/m2 ({:+.1} percent vs the diagram's {:.2}) and loading {} ({:+.1} percent vs {}).",
        ws,
        rel(ws, pt.ws),
        pt.ws,
        g(ld),
        rel(ld, pt.loading),
        g(pt.loading)
    );
    if let Some(imp) = result
        .get("reference")
        .and_then(|r| f(r, "objective_rel_improvement"))
    {
        t.push_str(&format!(
            " Objective change vs the diagram point: {:+.2} percent (positive is better).",
            100.0 * imp
        ));
    }
    if rel(ws, pt.ws).abs() < 0.5 && rel(ld, pt.loading).abs() < 0.5 {
        t.push_str(" The two agree: the optimizer confirms the diagram's design point.");
    } else {
        t.push_str(" They differ because the optimizer also moves the design variables listed in the result, which the diagram holds fixed.");
    }
    Some(t)
}

/// Explain an optimizer result. `diagram` is the constraint-diagram design point when the caller
/// has solved the project; otherwise the result's own `reference.rust` is used if present.
pub fn explain_mdo(result: &Value, diagram: Option<DiagramPoint>) -> MdoExplanation {
    let status = s(result, "status").unwrap_or("unknown");
    let mut b = Vec::new();
    bounds(result, &mut b);
    let mut a = Vec::new();
    active(result, &mut a);
    let mut sug = Vec::new();
    for n in &b {
        sug.push(format!(
            "Widen the {} bound of {} (now {}) by about {:.0} percent of its span and rerun; if the variable moves, the old bound was costing you.",
            n.side,
            n.variable,
            g(n.bound),
            WIDEN * 100.0
        ));
    }
    let mut ranked: Vec<&ActiveNote> = a.iter().filter(|n| n.multiplier.is_some()).collect();
    ranked.sort_by(|x, y| {
        y.multiplier
            .unwrap_or(0.0)
            .abs()
            .total_cmp(&x.multiplier.unwrap_or(0.0).abs())
    });
    if let Some(top) = ranked.first().filter(|n| n.multiplier != Some(0.0)) {
        sug.push(format!(
            "Relaxing {} pays off most among the active constraints.",
            top.name
        ));
    }
    let headline = match status {
        "optimal" => format!(
            "Optimal: {} design variable(s) on a bound, {} active constraint(s).",
            b.len(),
            a.len()
        ),
        "infeasible" => "Infeasible: no design met every constraint; the notes below describe the closest point.".to_string(),
        other => format!(
            "Status {other}: the optimality (KKT) check was not satisfied, so treat the numbers below as indicative."
        ),
    };
    if b.is_empty() && a.is_empty() {
        sug.push(
            "Nothing is binding: the optimum is interior, so widening bounds will not help.".into(),
        );
    }
    MdoExplanation {
        headline,
        bounds: b,
        active: a,
        vs_diagram: versus(result, diagram),
        suggestions: sug,
    }
}

/// Plain-text rendering for the CLI and the app.
pub fn to_text(e: &MdoExplanation) -> String {
    let mut t = format!("{}\n", e.headline);
    let mut sect = |title: &str, items: Vec<&str>| {
        if !items.is_empty() {
            t.push_str(&format!("\n{title}\n"));
            for i in items {
                t.push_str(&format!("  - {i}\n"));
            }
        }
    };
    sect(
        "Design variables on bounds",
        e.bounds.iter().map(|n| n.text.as_str()).collect(),
    );
    sect(
        "Active constraints",
        e.active.iter().map(|n| n.text.as_str()).collect(),
    );
    sect(
        "Versus the constraint diagram",
        e.vs_diagram.as_deref().into_iter().collect(),
    );
    sect(
        "Suggestions",
        e.suggestions.iter().map(String::as_str).collect(),
    );
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
            "status": "optimal",
            "design": {"ws": 3000.0, "loading": 0.30, "design_variables": {"geometry.aspect_ratio": 10.0, "geometry.sweep": 0.2}},
            "design_variables": [
                {"param": "ws"}, {"param": "loading"},
                {"param": "geometry.aspect_ratio", "lower": 6.0, "upper": 10.0},
                {"param": "geometry.sweep", "lower": 0.0, "upper": 0.6}
            ],
            "constraints": [
                {"name": "takeoff", "kind": "loading", "active": true, "multiplier": 120.0},
                {"name": "cruise", "kind": "loading", "active": true},
                {"name": "stall", "kind": "wing_loading", "active": false, "multiplier": 0.0}
            ],
            "reference": {"rust": {"ws": 2800.0, "loading": 0.31, "objective": 5000.0}, "objective_rel_improvement": 0.03}
        })
    }

    #[test]
    fn finds_bounds_and_active_constraints() {
        let e = explain_mdo(&fixture(), None);
        assert_eq!(e.bounds.len(), 1);
        assert_eq!(e.bounds[0].variable, "geometry.aspect_ratio");
        assert_eq!(e.bounds[0].side, "upper");
        assert_eq!(e.active.len(), 2);
        assert!(e.headline.starts_with("Optimal"));
        assert!(e.suggestions.iter().any(|s| s.contains("Widen the upper")));
    }

    #[test]
    fn never_invents_a_cost() {
        let e = explain_mdo(&fixture(), None);
        let cruise = e.active.iter().find(|n| n.name == "cruise").unwrap();
        assert_eq!(cruise.multiplier, None);
        assert!(cruise.text.contains("sensitivity not reported"));
        let to = e.active.iter().find(|n| n.name == "takeoff").unwrap();
        assert!(to.text.contains("1.2000"));
        assert!(e.suggestions.iter().any(|s| s.contains("takeoff")));
    }

    #[test]
    fn compares_with_diagram_point() {
        let e = explain_mdo(&fixture(), None);
        let v = e.vs_diagram.unwrap();
        assert!(v.contains("+7.1 percent"), "{v}");
        assert!(v.contains("+3.00 percent"));
        let same = explain_mdo(
            &fixture(),
            Some(DiagramPoint {
                ws: 3000.0,
                loading: 0.30,
            }),
        );
        assert!(same.vs_diagram.unwrap().contains("agree"));
        let mut r = fixture();
        r.as_object_mut().unwrap().remove("reference");
        assert!(explain_mdo(&r, None).vs_diagram.is_none());
    }

    #[test]
    fn interior_optimum_and_text() {
        let r = json!({"status": "feasible", "design": {"ws": 1.0, "loading": 1.0}, "design_variables": [], "constraints": []});
        let e = explain_mdo(&r, None);
        assert!(e.headline.contains("KKT"));
        assert!(to_text(&e).contains("interior"));
        let full = to_text(&explain_mdo(&fixture(), None));
        assert!(full.contains("Design variables on bounds"));
        assert!(full.contains("Suggestions"));
    }
}
