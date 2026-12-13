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

#[test]
fn multistart_finds_one_optimum_and_is_reproducible() {
    let p = fighter();
    let r = acd_opt::run(&p, &json!({"multistart": 4})).unwrap();
    assert_eq!(r["multistart"]["feasible"], 4);
    assert_eq!(r["multistart"]["distinct_optima"], 1);
    assert_eq!(r["status"], "optimal");
    let one = acd_opt::run(&p, &json!({})).unwrap();
    let (a, b) = (
        r["design"]["w0"].as_f64().unwrap(),
        one["design"]["w0"].as_f64().unwrap(),
    );
    assert!((a - b).abs() < 1e-8 * b);
    let again = acd_opt::run(&p, &json!({"multistart": 4})).unwrap();
    assert_eq!(r["multistart"]["runs"], again["multistart"]["runs"]);
}

#[test]
fn multistart_on_every_example_keeps_the_best_feasible_design() {
    // Whatever the starts do, the reported design is the best feasible one and still optimal.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let Ok(p) = Project::from_toml(&std::fs::read_to_string(&path).unwrap()) else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Ok(one) = acd_opt::run(&p, &json!({})) else {
            continue;
        };
        let ms = acd_opt::run(&p, &json!({"multistart": 6, "seed": 3})).unwrap();
        let (a, b) = (
            ms["design"]["w0"].as_f64().unwrap(),
            one["design"]["w0"].as_f64().unwrap(),
        );
        assert!(
            a <= b * (1.0 + 1e-9) || ms["design"]["objective"] != one["design"]["objective"],
            "{name}: {a} vs {b}"
        );
        assert!(
            ms["multistart"]["feasible"].as_u64().unwrap() >= 1,
            "{name}"
        );
    }
}

fn set(p: &Project, path: &str, v: f64) -> Project {
    let mut j = serde_json::to_value(p).unwrap();
    let mut cur = &mut j;
    for part in path.split('.') {
        cur = match part.parse::<usize>() {
            Ok(i) => cur.get_mut(i).unwrap(),
            Err(_) => cur.get_mut(part).unwrap(),
        };
    }
    *cur = json!(v);
    serde_json::from_value(j).unwrap()
}

#[test]
fn payload_elasticity_is_exactly_one() {
    let r = acd_opt::run(&fighter(), &json!({})).unwrap();
    let s = r["sensitivities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["param"] == "masses.payload")
        .unwrap();
    assert!(
        (s["elasticity"].as_f64().unwrap() - 1.0).abs() < 1e-6,
        "{s}"
    );
}

#[test]
fn sensitivities_match_reoptimization() {
    // Envelope-theorem derivatives against central differences of the re-optimized takeoff weight.
    let p = fighter();
    let r = acd_opt::run(&p, &json!({})).unwrap();
    let w0 = r["design"]["w0"].as_f64().unwrap();
    for (param, rel) in [
        ("constraints.0.distance", 1e-3),
        ("aero.cd0", 1e-3),
        ("masses.wing_mass_per_area", 1e-3),
        ("constraints.0.mu", 1e-2),
    ] {
        let s = r["sensitivities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["param"] == param)
            .unwrap();
        let v = s["value"].as_f64().unwrap();
        let opts = json!({"sensitivities": false});
        let hi = acd_opt::run(&set(&p, param, v * (1.0 + rel)), &opts).unwrap()["design"]["w0"]
            .as_f64()
            .unwrap();
        let lo = acd_opt::run(&set(&p, param, v * (1.0 - rel)), &opts).unwrap()["design"]["w0"]
            .as_f64()
            .unwrap();
        let fd = (hi - lo) / (2.0 * rel * v);
        let d = s["derivative"].as_f64().unwrap();
        assert!(
            (d - fd).abs() <= 2e-3 * fd.abs() + 1e-6 * w0,
            "{param}: envelope {d} vs reoptimized {fd}"
        );
    }
}
