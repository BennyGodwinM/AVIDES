//! Mirrors the checks of `python/tests/test_optimize.py::test_fighter_optimum_and_analysis`.

use acd_core::Project;
use serde_json::json;
use std::path::Path;

fn fighter() -> Project {
    let t = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/fighter.toml"),
    )
    .unwrap();
    Project::from_toml(&t).unwrap()
}

#[test]
fn fighter_optimum_active_set_and_multipliers() {
    let r = acd_opt::run(&fighter(), &json!({})).unwrap();
    assert_eq!(r["status"], "optimal", "{}", r["kkt"]);
    let d = &r["design"];
    let sum =
        d["payload"].as_f64().unwrap() + d["fuel"].as_f64().unwrap() + d["empty"].as_f64().unwrap();
    assert!((sum - d["w0"].as_f64().unwrap()).abs() < 1e-9 * d["w0"].as_f64().unwrap());
    let cons = r["constraints"].as_array().unwrap();
    let active: Vec<&str> = cons
        .iter()
        .filter(|c| c["active"] == true)
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(active, ["Takeoff 1500 ft"]);
    let to = cons
        .iter()
        .find(|c| c["name"] == "Takeoff 1500 ft")
        .unwrap();
    assert!(to["multiplier"].as_f64().unwrap() > 0.0 && to["g"].as_f64().unwrap().abs() < 1e-6);
    assert!(cons
        .iter()
        .filter(|c| c["active"] == false)
        .all(|c| c["multiplier"] == 0.0));
    assert!(r["kkt"]["satisfied"] == true && r["kkt"]["stationarity"].as_f64().unwrap() < 1e-6);
}

#[test]
fn matches_rust_one_dimensional_search() {
    let p = fighter();
    let sol = acd_core::solve(&p);
    let d = sol.design.unwrap();
    let r = acd_opt::run(&p, &json!({})).unwrap();
    let w0 = r["design"]["w0"].as_f64().unwrap();
    assert!(
        (w0 - d.sized.w0).abs() / d.sized.w0 < 1e-7,
        "{w0} vs {}",
        d.sized.w0
    );
}

#[test]
fn blended_objective_and_option_errors() {
    let p = fighter();
    let r = acd_opt::run(
        &p,
        &json!({"objective": {"takeoff_weight": 1.0, "fuel_weight": 0.5}}),
    )
    .unwrap();
    assert!(r["design"]["objective"]["fuel_weight"].is_number());
    assert!(acd_opt::run(&p, &json!({"bogus": 1})).is_err());
    assert!(acd_opt::run(&p, &json!({"optimizer": "COBYLA"})).is_err());
    assert!(acd_opt::run(
        &p,
        &json!({"design_variables": [{"param": "aero.cd0", "lower": 0.01, "upper": 0.03}]})
    )
    .is_err());
    let r = acd_opt::run(
        &p,
        &json!({"pareto": {"objectives": ["takeoff_weight", "installed"], "points": 5}}),
    )
    .unwrap();
    assert_eq!(r["skipped"], json!(["pareto"]));
}
