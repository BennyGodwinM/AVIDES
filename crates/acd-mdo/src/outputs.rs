//! Result files for an optimizer run: `mdo.json`, `mdo_report.html` and the CSV tables.
//!
//! The OpenMDAO engine writes these in Python (`python/acd_mdo/report.py`); this module builds
//! the same set from the result JSON in Rust, so the native optimizer (the only engine in the
//! browser) can save and download them too. The CSV tables have the same columns as the Python
//! ones. The HTML report holds the design point, weight buildup, constraint table, KKT status,
//! sensitivities and any Pareto, parametric and DOE tables, with units following `units`.

use acd_core::units::{Dim, UnitSystem};
use serde_json::Value;
use std::fmt::Write as _;

/// Every output file as `(name, text)`; the optional tables appear only when the result has them.
pub fn files(result: &Value, project: &str, units: UnitSystem) -> Vec<(String, String)> {
    let mut out = vec![
        (
            "mdo.json".to_string(),
            serde_json::to_string_pretty(result).unwrap_or_default(),
        ),
        (
            "mdo_report.html".into(),
            html_report(result, project, units),
        ),
        ("mdo_constraints.csv".into(), constraints_csv(result)),
        ("mdo_sensitivities.csv".into(), sensitivities_csv(result)),
    ];
    if result.get("pareto").is_some_and(|p| p.is_object()) {
        out.push(("mdo_pareto.csv".into(), pareto_csv(result)));
    }
    if result
        .get("parametric")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        out.push(("mdo_parametric.csv".into(), parametric_csv(result)));
    }
    if result
        .pointer("/doe/rows")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        out.push(("mdo_doe.csv".into(), doe_csv(result)));
    }
    out
}

/// Write [`files`] into `dir` (created if needed); returns the file names.
pub fn write(
    result: &Value,
    project: &str,
    units: UnitSystem,
    dir: &std::path::Path,
) -> std::io::Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    let mut names = vec![];
    for (name, text) in files(result, project, units) {
        std::fs::write(dir.join(&name), text)?;
        names.push(name);
    }
    Ok(names)
}

fn cell(v: &Value) -> String {
    let s = match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn row(cells: &[Value]) -> String {
    let mut s = cells.iter().map(cell).collect::<Vec<_>>().join(",");
    s.push('\n');
    s
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn arr<'a>(r: &'a Value, key: &str) -> &'a [Value] {
    r.get(key).and_then(Value::as_array).map_or(&[], |v| v)
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

pub fn constraints_csv(r: &Value) -> String {
    let mut s = row(&[
        "name",
        "kind",
        "g",
        "active",
        "multiplier",
        "required",
        "ws_max",
        "margin_percent",
    ]
    .map(text));
    for c in arr(r, "constraints") {
        s += &row(&[
            "name",
            "kind",
            "g",
            "active",
            "multiplier",
            "required",
            "ws_max",
            "margin_percent",
        ]
        .map(|k| get(c, k).clone()));
    }
    s
}

pub fn sensitivities_csv(r: &Value) -> String {
    let mut s = row(&[
        "param",
        "label",
        "value_si",
        "d_objective_d_param",
        "elasticity",
    ]
    .map(text));
    for q in arr(r, "sensitivities") {
        s += &row(&[
            get(q, "param").clone(),
            get(q, "label").clone(),
            get(q, "value").clone(),
            get(q, "derivative").clone(),
            get(q, "elasticity").clone(),
        ]);
    }
    s
}

pub fn pareto_csv(r: &Value) -> String {
    let objs = r
        .pointer("/pareto/objectives")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let name = |i: usize| {
        objs.get(i)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let (a, b) = (name(0), name(1));
    let mut s = row(&[
        text(&a),
        text(&b),
        text("ws"),
        text("loading"),
        text("feasible"),
    ]);
    for q in r
        .pointer("/pareto/points")
        .and_then(Value::as_array)
        .map_or(&[][..], |v| v)
    {
        s += &row(&[
            get(q, &a).clone(),
            get(q, &b).clone(),
            get(q, "ws").clone(),
            get(q, "loading").clone(),
            get(q, "feasible").clone(),
        ]);
    }
    s
}

pub fn doe_csv(r: &Value) -> String {
    let rows = r
        .pointer("/doe/rows")
        .and_then(Value::as_array)
        .map_or(&[][..], |v| v);
    let names: Vec<String> = arr(&r["doe"], "variables")
        .iter()
        .filter_map(|v| v["param"].as_str().map(String::from))
        .collect();
    let keys: Vec<String> = rows
        .first()
        .and_then(|q| q["outputs"].as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let mut head: Vec<Value> = names.iter().chain(&keys).map(|k| text(k)).collect();
    head.extend(["w0", "violation", "feasible"].map(text));
    let mut s = row(&head);
    for q in rows {
        let mut c: Vec<Value> = names.iter().map(|k| get(&q["x"], k).clone()).collect();
        c.extend(keys.iter().map(|k| get(&q["outputs"], k).clone()));
        c.extend(["w0", "violation", "feasible"].map(|k| get(q, k).clone()));
        s += &row(&c);
    }
    s
}

pub fn parametric_csv(r: &Value) -> String {
    let mut s = row(&[
        "param",
        "value_si",
        "objective",
        "w0",
        "ws",
        "loading",
        "active",
        "feasible",
    ]
    .map(text));
    for st in arr(r, "parametric") {
        for q in arr(st, "rows") {
            let obj = q["objective"]
                .as_object()
                .map(|o| {
                    o.values()
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .unwrap_or_default();
            let active = arr(q, "active")
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(";");
            s += &row(&[
                get(st, "param").clone(),
                get(q, "value").clone(),
                text(&obj),
                get(q, "w0").clone(),
                get(q, "ws").clone(),
                get(q, "loading").clone(),
                text(&active),
                get(q, "feasible").clone(),
            ]);
        }
    }
    s
}

// ---------------------------------------------------------------------------------------- HTML

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn g(v: &Value, digits: usize) -> String {
    match v.as_f64() {
        None => String::new(),
        Some(x) => {
            let x = if x.abs() < 10f64.powi(-(digits as i32) - 2) {
                0.0
            } else {
                x
            };
            if x == 0.0 {
                return "0".into();
            }
            let e = x.abs().log10().floor() as i32;
            if e < -4 || e >= digits as i32 {
                format!("{:.*e}", digits.saturating_sub(1), x)
            } else {
                let dec = (digits as i32 - 1 - e).max(0) as usize;
                let t = format!("{x:.dec$}");
                if t.contains('.') {
                    t.trim_end_matches('0').trim_end_matches('.').to_string()
                } else {
                    t
                }
            }
        }
    }
}

fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let mut s = String::from("<table><thead><tr>");
    for h in head {
        let _ = write!(s, "<th>{}</th>", esc(h));
    }
    s += "</tr></thead><tbody>";
    for r in rows {
        s += "<tr>";
        for c in r {
            let _ = write!(s, "<td>{}</td>", esc(c));
        }
        s += "</tr>";
    }
    s + "</tbody></table>"
}

fn objective_text(name: &str, v: f64, u: UnitSystem, axis: &str) -> String {
    match name {
        "cost" => format!("${:.2} M per aircraft (2012 USD)", v / 1e6),
        "takeoff_weight" | "empty_weight" | "fuel_weight" => u.fmt(Dim::Mass, v),
        "wing_area" => u.fmt(Dim::Area, v),
        _ if axis.starts_with('T') => u.fmt(Dim::Force, v),
        _ => match u {
            UnitSystem::Si => format!("{:.2} kW", v / 1000.0),
            UnitSystem::Imperial => format!("{:.0} hp", v / 745.699_872),
        },
    }
}

fn label(s: &str) -> String {
    s.replace('_', " ")
}

pub fn html_report(r: &Value, project: &str, u: UnitSystem) -> String {
    let d = &r["design"];
    let axis = r["axis_label"]
        .as_str()
        .or_else(|| r.pointer("/design/axis_label").and_then(Value::as_str))
        .unwrap_or("T/W");
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let status = r["status"].as_str().unwrap_or("");
    let engine = match r["engine"].as_str() {
        Some("native") => "native Rust SLSQP".to_string(),
        _ => format!(
            "OpenMDAO {}",
            r.pointer("/engine/openmdao")
                .and_then(Value::as_str)
                .unwrap_or("")
        ),
    };
    let mut h = String::new();
    let _ = write!(
        h,
        "<!DOCTYPE html><html><head><meta charset='utf-8'><title>{} : optimization</title>\
<style>body{{font:14px/1.45 system-ui,sans-serif;max-width:980px;margin:24px auto;padding:0 16px;color:#1b1b1b}}\
table{{border-collapse:collapse;margin:8px 0 18px;width:100%}}td,th{{border-bottom:1px solid #e3e3e3;padding:4px 8px;text-align:left}}\
th{{background:#f6f6f6}}.ok{{color:#1a7f37}}.bad{{color:#b42318}}</style></head><body><h1>{}</h1>\
<p>{} · {} · status <b class='{}'>{}</b> · {:.0} ms</p>",
        esc(project),
        esc(project),
        esc(&engine),
        esc(r["optimizer"].as_str().unwrap_or("")),
        if status == "optimal" { "ok" } else { "bad" },
        esc(status),
        1000.0 * n(r, "seconds"),
    );
    // Design point.
    let mut rows: Vec<Vec<String>> = vec![];
    // The OpenMDAO engine reports `design.objective` as {name: value}; the native one lists
    // `objective.values` as [{name, value}] and keeps a normalised number in `design.objective`.
    let mut objs: Vec<(String, f64)> = vec![];
    if let Some(o) = d["objective"].as_object() {
        objs.extend(o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))));
    } else {
        objs.extend(
            arr(&r["objective"], "values")
                .iter()
                .filter_map(|q| Some((q["name"].as_str()?.to_string(), q["value"].as_f64()?))),
        );
    }
    for (k, v) in &objs {
        rows.push(vec![
            format!("Objective: {}", label(k)),
            objective_text(k, *v, u, axis),
        ]);
    }
    rows.push(vec![
        "Wing loading W/S".into(),
        u.fmt(Dim::WingLoading, n(d, "ws")),
    ]);
    rows.push(vec![axis.into(), format!("{:.4}", n(d, "loading"))]);
    rows.push(vec!["Takeoff weight".into(), u.fmt(Dim::Mass, n(d, "w0"))]);
    rows.push(vec![
        "Wing area".into(),
        u.fmt(Dim::Area, n(d, "wing_area")),
    ]);
    rows.push(vec![
        format!(
            "Installed SL static {}",
            if axis.starts_with('T') {
                "thrust"
            } else {
                "power"
            }
        ),
        objective_text("installed", n(d, "installed"), u, axis),
    ]);
    if let Some(dv) = r["design_variables"].as_object() {
        for (k, v) in dv {
            rows.push(vec![k.clone(), g(v, 5)]);
        }
    }
    h += "<h2>Design point</h2>";
    h += &table(&["Quantity", "Value"], &rows);
    // Weight buildup.
    let w0 = n(d, "w0").max(1e-9);
    let mut rows: Vec<Vec<String>> = vec![];
    for k in [
        "payload",
        "fuel",
        "wing",
        "engine",
        "fixed",
        "lift_system",
        "growth",
    ] {
        if let Some(m) = d.get(k).and_then(Value::as_f64) {
            if (k != "lift_system" && k != "growth") || m != 0.0 {
                let mut name = label(k);
                name[..1].make_ascii_uppercase();
                rows.push(vec![name, u.fmt(Dim::Mass, m), format!("{:.3}", m / w0)]);
            }
        }
    }
    rows.push(vec!["Takeoff".into(), u.fmt(Dim::Mass, w0), "1.000".into()]);
    h += "<h2>Weight buildup</h2>";
    h += &table(&["Item", "Mass", "Fraction of W0"], &rows);
    // Constraints.
    let cons = arr(r, "constraints");
    let rows: Vec<Vec<String>> = cons
        .iter()
        .filter(|c| {
            matches!(
                c["kind"].as_str(),
                Some("loading" | "wing_loading" | "max_wing_loading")
            ) || c["active"].as_bool() == Some(true)
        })
        .map(|c| {
            let active = c["active"].as_bool() == Some(true);
            vec![
                c["name"].as_str().unwrap_or("").into(),
                c["kind"].as_str().unwrap_or("").into(),
                if let Some(x) = c["required"].as_f64() {
                    format!("{x:.4}")
                } else if let Some(x) = c["ws_max"].as_f64() {
                    u.fmt(Dim::WingLoading, x)
                } else {
                    String::new()
                },
                g(&c["margin_percent"], 3),
                if active { "yes".into() } else { String::new() },
                if active {
                    g(&c["multiplier"], 4)
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    h += "<h2>Constraint analysis</h2><p>g ≤ 0 is feasible. λ is the Lagrange multiplier in objective units per unit of normalised margin; only active constraints carry one.</p>";
    h += &table(
        &[
            "Constraint",
            "Kind",
            "Required / limit",
            "Margin %",
            "Active",
            "λ",
        ],
        &rows,
    );
    let k = &r["kkt"];
    let _ = write!(
        h,
        "<p>KKT: stationarity residual {:.2e}, max violation {:.2e}, complementarity {:.2e}.</p>",
        n(k, "stationarity"),
        n(k, "max_violation"),
        n(k, "complementarity")
    );
    // Sensitivities.
    let sens: Vec<Vec<String>> = arr(r, "sensitivities")
        .iter()
        .filter(|s| s["elasticity"].as_f64().is_none_or(|e| e.abs() > 1e-9))
        .map(|s| {
            vec![
                s["label"].as_str().unwrap_or("").into(),
                g(&s["value"], 5),
                g(&s["derivative"], 4),
                g(&s["elasticity"], 3),
            ]
        })
        .collect();
    if !sens.is_empty() {
        h += "<h2>Post-optimal sensitivities</h2><p>Change in the optimum objective per unit change of each input (envelope theorem). Elasticity is the % change in objective per 1% change in the input. Inputs are in SI.</p>";
        h += &table(
            &["Input", "Value (SI)", "d objective / d input", "Elasticity"],
            &sens,
        );
    }
    if let Some(p) = r.get("pareto").filter(|p| p.is_object()) {
        let objs: Vec<&str> = arr(p, "objectives")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if let [a, b] = objs[..] {
            let rows: Vec<Vec<String>> = arr(p, "points")
                .iter()
                .map(|q| {
                    vec![
                        g(&q[a], 6),
                        g(&q[b], 6),
                        u.fmt(Dim::WingLoading, n(q, "ws")),
                        format!("{:.4}", n(q, "loading")),
                        if q["feasible"].as_bool() == Some(true) {
                            "yes"
                        } else {
                            "no"
                        }
                        .into(),
                    ]
                })
                .collect();
            let _ = write!(h, "<h2>Pareto front: {} vs {}</h2>", esc(a), esc(b));
            h += &table(&[a, b, "W/S", axis, "feasible"], &rows);
        }
    }
    for st in arr(r, "parametric") {
        let rows: Vec<Vec<String>> = arr(st, "rows")
            .iter()
            .map(|q| {
                let obj = q["objective"]
                    .as_object()
                    .map(|o| o.values().map(|v| g(v, 6)).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                let act = arr(q, "active")
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                vec![
                    g(&q["value"], 5),
                    obj,
                    u.fmt(Dim::Mass, n(q, "w0")),
                    u.fmt(Dim::WingLoading, n(q, "ws")),
                    format!("{:.4}", n(q, "loading")),
                    if q["feasible"].as_bool() == Some(true) {
                        act
                    } else {
                        format!("{act} (infeasible)")
                    },
                ]
            })
            .collect();
        let _ = write!(
            h,
            "<h2>Parametric study: {}</h2>",
            esc(st["label"].as_str().unwrap_or(""))
        );
        h += &table(
            &["Value (SI)", "Objective", "W0", "W/S", axis, "Active"],
            &rows,
        );
    }
    if let Some(doe) = r.get("doe").filter(|d| d.is_object()) {
        let rows: Vec<Vec<String>> = arr(doe, "effects")
            .iter()
            .map(|e| {
                vec![
                    e["param"].as_str().unwrap_or("").into(),
                    g(&e["standardized_effect"], 3),
                    g(&e["correlation"], 3),
                ]
            })
            .collect();
        let _ = write!(
            h,
            "<h2>Design of experiments</h2><p>{} of {} samples feasible ({}).</p>",
            doe["feasible"],
            doe["samples"],
            esc(doe["method"].as_str().unwrap_or(""))
        );
        h += &table(&["Variable", "Standardized effect", "Correlation"], &rows);
    }
    h + "</body></html>"
}

/// The console summary of a result, in `u`, in the layout of the OpenMDAO engine's (`report.summary`).
pub fn summary(r: &Value, project: &str, u: UnitSystem) -> String {
    let d = &r["design"];
    let axis = r["axis_label"].as_str().unwrap_or("T/W");
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let engine = if r["engine"] == "native" {
        "native SLSQP".to_string()
    } else {
        format!(
            "OpenMDAO {}",
            r.pointer("/engine/openmdao")
                .and_then(Value::as_str)
                .unwrap_or("")
        )
    };
    let mut l = vec![format!(
        "{project}: {engine}, status {}",
        r["status"].as_str().unwrap_or("").to_uppercase()
    )];
    let obj: Vec<String> = match r["objective"]["values"].as_array() {
        Some(v) => v
            .iter()
            .filter_map(|q| Some((q["name"].as_str()?, q["value"].as_f64()?)))
            .map(|(k, x)| format!("{} = {}", label(k), objective_text(k, x, u, axis)))
            .collect(),
        None => vec![],
    };
    if !obj.is_empty() {
        l.push(format!("  objective      {}", obj.join(", ")));
    }
    l.push(format!(
        "  W/S            {}",
        u.fmt(Dim::WingLoading, n(d, "ws"))
    ));
    // 1 W/N = 0.0059652 hp/lbf.
    if u == UnitSystem::Imperial && axis.starts_with("P/W") {
        l.push(format!(
            "  {:<14} {:.4}",
            "P/W (hp/lbf)",
            n(d, "loading") * 0.005_965_2
        ));
    } else {
        l.push(format!("  {axis:<14} {:.4}", n(d, "loading")));
    }
    l.push(format!("  takeoff weight {}", u.fmt(Dim::Mass, n(d, "w0"))));
    l.push(format!(
        "  wing area      {}",
        u.fmt(Dim::Area, n(d, "wing_area"))
    ));
    l.push(format!(
        "  buildup        fuel {} | wing {} | engine {} | other {}",
        u.fmt(Dim::Mass, n(d, "fuel")),
        u.fmt(Dim::Mass, n(d, "wing")),
        u.fmt(Dim::Mass, n(d, "engine")),
        u.fmt(Dim::Mass, n(d, "fixed"))
    ));
    for q in arr(r, "design_variables") {
        if let (Some(k), Some(v)) = (q["param"].as_str(), q["value"].as_f64()) {
            l.push(format!("  {k:<14} {v:.5}"));
        }
    }
    let act: Vec<String> = arr(r, "constraints")
        .iter()
        .filter(|c| c["active"] == true)
        .map(|c| {
            format!(
                "{} (λ={})",
                c["name"].as_str().unwrap_or(""),
                g(&c["multiplier"], 4)
            )
        })
        .collect();
    l.push(format!(
        "  active         {}",
        if act.is_empty() {
            "none (unconstrained minimum)".to_string()
        } else {
            act.join(", ")
        }
    ));
    let k = &r["kkt"];
    l.push(format!(
        "  KKT            stationarity {:.2e}, max violation {:.2e}",
        n(k, "stationarity"),
        n(k, "max_violation")
    ));
    if let Some(dc) = r.get("derivative_check").filter(|v| v.is_object()) {
        l.push(format!(
            "  derivatives    max rel. error {:.1e} over {} pairs ({})",
            n(dc, "max_relative_error"),
            dc["pairs"],
            if dc["ok"] == true { "ok" } else { "CHECK" }
        ));
    }
    let top: Vec<String> = arr(r, "sensitivities")
        .iter()
        .filter_map(|s| Some((s["label"].as_str()?, s["elasticity"].as_f64()?)))
        .take(5)
        .map(|(lab, e)| format!("{lab} e={e:+.3}"))
        .collect();
    if !top.is_empty() {
        l.push(format!("  top drivers    {}", top.join("; ")));
    }
    if let Some(doe) = r.get("doe").filter(|d| d.is_object()) {
        let eff: Vec<String> = arr(doe, "effects")
            .iter()
            .take(4)
            .map(|e| {
                format!(
                    "{} {:+.2}",
                    e["param"].as_str().unwrap_or(""),
                    n(e, "standardized_effect")
                )
            })
            .collect();
        l.push(format!(
            "  doe            {}/{} feasible ({}); main effects: {}",
            doe["feasible"],
            doe["samples"],
            doc_method(doe),
            eff.join("; ")
        ));
    }
    l.push(format!(
        "  time           {:.0} ms",
        1000.0 * n(r, "seconds")
    ));
    l.join("\n")
}

fn doc_method(d: &Value) -> &str {
    d["method"].as_str().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "status": "optimal", "engine": "native", "optimizer": "SLSQP", "seconds": 0.01,
            "design": { "objective": {"takeoff_weight": 13208.95}, "ws": 2517.0, "loading": 1.06, "w0": 13208.95,
                        "wing_area": 51.4, "installed": 138056.5, "fuel": 3942.6, "wing": 1543.9, "engine": 1759.7,
                        "fixed": 3962.7, "lift_system": 0.0 },
            "design_variables": {},
            "constraints": [{"name": "Takeoff, 1500 ft", "kind": "loading", "g": -0.28, "active": false,
                             "multiplier": 0.0, "required": 0.76, "margin_percent": 39.9}],
            "kkt": {"stationarity": 1e-14, "max_violation": 0.0, "complementarity": 0.0},
            "sensitivities": [{"param": "a", "label": "A <x>", "value": 1.0, "derivative": 2.0, "elasticity": 0.5}],
            "pareto": {"objectives": ["takeoff_weight", "fuel_weight"],
                       "points": [{"takeoff_weight": 1.0, "fuel_weight": 2.0, "ws": 3.0, "loading": 4.0, "feasible": true}]},
            "doe": {"method": "grid", "samples": 1, "feasible": 1,
                    "variables": [{"param": "ws"}],
                    "effects": [{"param": "ws", "standardized_effect": 0.5, "correlation": 0.4}],
                    "rows": [{"x": {"ws": 3.0}, "outputs": {"takeoff_weight": 1.0}, "w0": 1.0, "violation": 0.0, "feasible": true}] }
        })
    }

    #[test]
    fn summary_follows_units() {
        let si = summary(&sample(), "demo", UnitSystem::Si);
        let im = summary(&sample(), "demo", UnitSystem::Imperial);
        assert!(si.starts_with("demo: native SLSQP, status OPTIMAL"));
        assert!(si.contains("takeoff weight") && si.contains("kg"));
        assert!(
            im.contains("lb") && im.contains("psf") && !im.contains("kg"),
            "{im}"
        );
        assert!(im.contains("top drivers    A <x> e=+0.500"));
    }

    #[test]
    fn writes_the_python_file_set() {
        let f = files(&sample(), "demo", UnitSystem::Si);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "mdo.json",
                "mdo_report.html",
                "mdo_constraints.csv",
                "mdo_sensitivities.csv",
                "mdo_pareto.csv",
                "mdo_doe.csv"
            ]
        );
    }

    #[test]
    fn csv_quotes_and_columns() {
        let f = files(&sample(), "demo", UnitSystem::Si);
        let c = &f
            .iter()
            .find(|(n, _)| n == "mdo_constraints.csv")
            .unwrap()
            .1;
        assert!(c.starts_with("name,kind,g,active,multiplier,required,ws_max,margin_percent\n"));
        assert!(c.contains("\"Takeoff, 1500 ft\",loading,-0.28,False,0.0,0.76,,39.9"));
        let d = &f.iter().find(|(n, _)| n == "mdo_doe.csv").unwrap().1;
        assert_eq!(
            d.lines().next().unwrap(),
            "ws,takeoff_weight,w0,violation,feasible"
        );
    }

    #[test]
    fn html_follows_units_and_escapes() {
        let si = html_report(&sample(), "a<b", UnitSystem::Si);
        let im = html_report(&sample(), "a<b", UnitSystem::Imperial);
        assert!(si.contains("a&lt;b") && si.contains("A &lt;x&gt;"));
        assert!(si.contains("13209.0 kg") || si.contains("kg"));
        assert!(im.contains("lb") && !im.contains("13209.0 kg"));
    }
}
