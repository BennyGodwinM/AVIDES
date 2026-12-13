//! The native optimizer against the Rust engine's golden optima (the same fixtures
//! `python/tests/test_parity.py` holds the OpenMDAO engine to).

use acd_core::Project;
use serde_json::{json, Value};
use std::path::Path;

fn golden_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python/tests/data/golden")
}

fn goldens() -> Vec<(String, Value)> {
    let mut v: Vec<_> = std::fs::read_dir(golden_dir())
        .unwrap()
        .filter_map(|e| {
            let p = e.ok()?.path();
            (p.extension()? == "json").then(|| {
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                (
                    name,
                    serde_json::from_str::<Value>(&std::fs::read_to_string(&p).unwrap()).unwrap(),
                )
            })
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(1e-300)
}

#[test]
fn optimum_matches_golden_design_points() {
    let mut worst_ws = 0.0_f64;
    let mut worst_w0 = 0.0_f64;
    let mut checked = 0;
    let mut failures = Vec::new();
    for (name, g) in goldens() {
        let p: Project = match serde_json::from_value(g["project"].clone()) {
            Ok(p) => p,
            Err(e) => {
                failures.push(format!("{name}: project does not load: {e}"));
                continue;
            }
        };
        let d = &g["design"];
        let r = acd_opt::run(&p, &json!({}));
        if d.is_null() {
            assert!(
                r.is_err(),
                "{name}: golden has no feasible design but the native engine returned one"
            );
            continue;
        }
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        checked += 1;
        let (ws, l, w0) = (
            r["design"]["ws"].as_f64().unwrap(),
            r["design"]["loading"].as_f64().unwrap(),
            r["design"]["w0"].as_f64().unwrap(),
        );
        let (gws, gl, gw0) = (
            d["ws"].as_f64().unwrap(),
            d["loading"].as_f64().unwrap(),
            d["w0"].as_f64().unwrap(),
        );
        // The gradient optimizer must not do worse than the Rust 1-D search (to the closure tolerance),
        // and must land on the same design point.
        let tol_w0 = if p.weight_model.is_simple() {
            1e-7
        } else {
            1e-6
        };
        let (e_ws, e_l, e_w0) = (rel(ws, gws), rel(l, gl), (w0 - gw0) / gw0);
        worst_ws = worst_ws.max(e_ws);
        worst_w0 = worst_w0.max(e_w0.abs());
        if e_w0 > tol_w0 || e_ws > 1e-4 || e_l > 1e-4 {
            failures.push(format!("{name}: ws {ws} vs {gws} ({e_ws:.2e}), loading {l} vs {gl} ({e_l:.2e}), w0 {w0} vs {gw0} ({e_w0:.2e})"));
        }
        let active: Vec<&str> = r["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["active"] == true)
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        for a in d["active"].as_array().unwrap() {
            if !active.contains(&a.as_str().unwrap()) {
                failures.push(format!(
                    "{name}: golden active constraint {a} not active natively ({active:?})"
                ));
            }
        }
        assert_ne!(r["status"], "infeasible", "{name}");
    }
    eprintln!(
        "checked {checked} goldens; worst ws rel {worst_ws:.2e}, worst w0 rel {worst_w0:.2e}"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
