//! End-to-end tests of the Rust -> Python/OpenMDAO bridge.
//!
//! They need Python with the engine requirements installed. Without them the tests print a
//! note and pass, unless `ACD_REQUIRE_ENGINE=1` (set in CI), which makes a missing engine fail.

use acd_core::{solve, Project};
use acd_mdo::{doctor, options_from_toml, run, EngineConfig};

const FIGHTER: &str = include_str!("../../../examples/fighter.toml");
const TURBOPROP: &str = include_str!("../../../examples/turboprop_trainer.toml");

fn engine_available() -> bool {
    match doctor(&EngineConfig::default()) {
        Ok(v) => {
            eprintln!("engine: {v}");
            true
        }
        Err(e) => {
            if std::env::var("ACD_REQUIRE_ENGINE").as_deref() == Ok("1") {
                panic!("OpenMDAO engine required but unavailable: {e}");
            }
            eprintln!("skipping: {e}");
            false
        }
    }
}

#[test]
fn openmdao_matches_rust_optimum_for_both_examples() {
    if !engine_available() {
        return;
    }
    for text in [FIGHTER, TURBOPROP] {
        let p = Project::from_toml(text).unwrap();
        let s = solve(&p);
        let d = s.design.as_ref().unwrap();
        let opts = serde_json::json!({ "check_totals": true, "multistart": 2 });
        let r = run(&p, opts, Some(&s), None, None, &EngineConfig::default()).unwrap();
        assert_eq!(r["status"], "optimal", "{}", r["summary_text"]);
        let w0 = r["design"]["w0"].as_f64().unwrap();
        assert!(
            (w0 - d.sized.w0).abs() / d.sized.w0 < 1e-6,
            "OpenMDAO {w0} vs Rust {}",
            d.sized.w0
        );
        let ws = r["design"]["ws"].as_f64().unwrap();
        assert!((ws - d.ws).abs() / d.ws < 1e-4);
        let parity = r["reference"]["physics_parity"]["objective_rel_diff"]
            .as_f64()
            .unwrap();
        assert!(
            parity < 1e-12,
            "physics differ between Rust and Python: {parity}"
        );
        assert_eq!(r["derivative_check"]["ok"], true);
        // Every constraint the Rust engine calls active must also be active in OpenMDAO.
        for name in &d.active {
            let c = r["constraints"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["name"] == name.as_str())
                .unwrap();
            assert_eq!(c["active"], true, "{name}");
        }
    }
}

#[test]
fn mdo_table_drives_studies_and_outputs_are_written() {
    if !engine_available() {
        return;
    }
    let p = Project::from_toml(TURBOPROP).unwrap();
    let opts = options_from_toml(TURBOPROP).unwrap();
    let dir = std::env::temp_dir().join(format!("acd-mdo-test-{}", std::process::id()));
    let r = run(
        &p,
        opts,
        None,
        Some(&dir),
        Some("si"),
        &EngineConfig::default(),
    )
    .unwrap();
    assert!(r["pareto"]["points"].as_array().unwrap().len() >= 5);
    assert_eq!(r["parametric"].as_array().unwrap().len(), 2);
    for f in [
        "mdo.json",
        "mdo_report.html",
        "mdo_pareto.csv",
        "mdo_parametric.csv",
        "mdo_sensitivities.csv",
    ] {
        assert!(dir.join(f).is_file(), "{f} missing");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn engine_errors_come_back_as_messages() {
    if !engine_available() {
        return;
    }
    let mut p = Project::from_toml(FIGHTER).unwrap();
    p.masses.engine_specific = 0.5;
    let e = run(
        &p,
        serde_json::json!({}),
        None,
        None,
        None,
        &EngineConfig::default(),
    )
    .unwrap_err();
    assert!(e.to_string().contains("no feasible point"), "{e}");
    let p = Project::from_toml(FIGHTER).unwrap();
    let e = run(
        &p,
        serde_json::json!({ "optimizer": "magic" }),
        None,
        None,
        None,
        &EngineConfig::default(),
    )
    .unwrap_err();
    assert!(e.to_string().contains("optimizer must be"), "{e}");
}

/// Every example, through the real bridge: OpenMDAO and the Rust engine must agree.
#[test]
fn every_example_agrees_with_the_rust_engine() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    names.sort();
    assert!(
        names.len() >= 20,
        "expected the full example set, found {}",
        names.len()
    );
    for path in names {
        let text = std::fs::read_to_string(&path).unwrap();
        let p = Project::from_toml(&text).unwrap();
        let s = solve(&p);
        let Some(d) = s.design.as_ref() else { continue };
        let opts = serde_json::json!({ "check_totals": false, "sensitivities": false });
        let r = run(&p, opts, Some(&s), None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let w0 = r["design"]["w0"].as_f64().unwrap();
        let tol = if matches!(p.weight_model, acd_core::weights::WeightModel::Simple) {
            1e-6
        } else {
            1e-5
        };
        assert!(
            (w0 - d.sized.w0).abs() / d.sized.w0 < tol,
            "{}: OpenMDAO {w0} vs Rust {}",
            path.display(),
            d.sized.w0
        );
        let parity = r["reference"]["physics_parity"]["objective_rel_diff"]
            .as_f64()
            .unwrap();
        assert!(
            parity < 1e-7,
            "{}: physics differ between Rust and Python: {parity}",
            path.display()
        );
    }
}

/// Run `f` on its own thread and fail the test if it has not finished within `secs` (a hung engine must not hang CI).
fn with_timeout<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(std::time::Duration::from_secs(secs))
        .unwrap_or_else(|_| panic!("timed out after {secs} s (engine hung)"))
}

#[test]
fn live_run_reports_progress_and_the_design_point() {
    with_timeout(180, live_run_reports_progress_and_the_design_point_body);
}

fn live_run_reports_progress_and_the_design_point_body() {
    if !engine_available() {
        return;
    }
    use std::sync::atomic::AtomicBool;
    let p = Project::from_toml(FIGHTER).unwrap();
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    let opts = serde_json::json!({ "multistart": 3, "workers": 1 });
    let r = acd_mdo::run_live(
        &p,
        opts,
        None,
        None,
        None,
        &EngineConfig::default(),
        &cancel,
        &mut |e| events.push(e),
    )
    .unwrap();
    assert!(matches!(r["status"].as_str(), Some("optimal" | "feasible")));
    let names: Vec<&str> = events
        .iter()
        .filter_map(|e| {
            if let acd_mdo::Progress::Stage { name, .. } = e {
                Some(name.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(names.first(), Some(&"optimize"));
    assert!(names.contains(&"multistart") && names.contains(&"analysis"));
    assert!(events
        .iter()
        .any(|e| matches!(e, acd_mdo::Progress::Iteration { ws: Some(_), .. })));
    let ws = r["design"]["ws"].as_f64().unwrap();
    let design_ws = events
        .iter()
        .find_map(|e| {
            if let acd_mdo::Progress::Design { ws, .. } = e {
                Some(*ws)
            } else {
                None
            }
        })
        .unwrap();
    assert!((ws - design_ws).abs() < 1e-9);
    assert!(matches!(
        events.last(),
        Some(acd_mdo::Progress::Done { .. })
    ));
}

#[test]
fn live_run_can_be_cancelled_quickly() {
    with_timeout(120, live_run_can_be_cancelled_quickly_body);
}

fn live_run_can_be_cancelled_quickly_body() {
    if !engine_available() {
        return;
    }
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    let p = Project::from_toml(FIGHTER).unwrap();
    // A timer also raises the flag, so the test exercises the cancel path even if no jobs event ever arrives
    // (slow process start-up on CI runners); the log below shows what the engine did when a run hangs.
    let cancel: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
    let t0 = Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        cancel.store(true, Ordering::Relaxed);
        eprintln!("[{:>6.1}s] timer raised cancel", t0.elapsed().as_secs_f64());
    });
    let mut cancelled_at: Option<Instant> = None;
    let opts = serde_json::json!({ "multistart": 60, "workers": 2 });
    let r = acd_mdo::run_live(
        &p,
        opts,
        None,
        None,
        None,
        &EngineConfig::default(),
        cancel,
        &mut |e| {
            eprintln!("[{:>6.1}s] {e:?}", t0.elapsed().as_secs_f64());
            if matches!(e, acd_mdo::Progress::Jobs { .. }) && cancelled_at.is_none() {
                cancelled_at = Some(Instant::now());
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    eprintln!(
        "[{:>6.1}s] run_live returned {r:?}",
        t0.elapsed().as_secs_f64()
    );
    assert!(matches!(r, Err(acd_mdo::MdoError::Cancelled)), "{r:?}");
    assert!(t0.elapsed().as_secs() < 100, "cancel took too long");
}

/// The native optimizer must reach the same optimum as OpenMDAO on every example it supports.
#[test]
fn native_engine_matches_openmdao_on_every_example() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compared = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let p = Project::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let Some(d) = solve(&p).design else { continue };
        let slow = serde_json::json!({ "check_totals": false, "sensitivities": false, "multistart": 3, "objective": "cost" });
        let py = run(&p, slow, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let native = run(
            &p,
            serde_json::json!({ "engine": "native", "multistart": 3, "objective": "cost" }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap();
        if native["engine"] != "native" {
            eprintln!(
                "{}: fell back: {}",
                path.display(),
                native["native_fallback"]
            );
            continue;
        }
        let (a, b) = (
            native["design"]["ws"].as_f64().unwrap(),
            py["design"]["ws"].as_f64().unwrap(),
        );
        let (a, b) = if (a - b).abs() / b < 1e-3 {
            (1.0, 1.0)
        } else {
            (
                native["design"]["w0"].as_f64().unwrap(),
                py["design"]["w0"].as_f64().unwrap(),
            )
        };
        assert!(
            (a - b).abs() / b < 1e-4,
            "{}: native {a} vs OpenMDAO {b} (Rust {})",
            path.display(),
            d.sized.w0
        );
        compared += 1;
    }
    assert!(compared >= 10, "only {compared} examples compared");
}

/// A user design variable (aero.cd0 within +-20 %) gives the same optimum natively and in OpenMDAO.
#[test]
fn native_design_variable_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compared = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten().take(40) {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let p = Project::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if solve(&p).design.is_none() || p.aero_buildup.is_some() || p.aero_cfd.is_some() {
            continue;
        }
        let cd0 = p.aero.cd0;
        let dv =
            serde_json::json!([{ "param": "aero.cd0", "lower": 0.8 * cd0, "upper": 1.2 * cd0 }]);
        let py = run(
            &p,
            serde_json::json!({ "check_totals": false, "sensitivities": false, "design_variables": dv }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let native = run(
            &p,
            serde_json::json!({ "engine": "native", "design_variables": dv }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap();
        assert_eq!(
            native["engine"],
            "native",
            "{}: {}",
            path.display(),
            native["native_fallback"]
        );
        let (a, b) = (
            native["design"]["w0"].as_f64().unwrap(),
            py["design"]["w0"].as_f64().unwrap(),
        );
        assert!(
            (a - b).abs() / b < 1e-4,
            "{}: native {a} vs OpenMDAO {b}",
            path.display()
        );
        compared += 1;
        if compared >= 6 {
            break;
        }
    }
    assert!(compared >= 3, "only {compared} examples compared");
}

/// Native epsilon-constraint Pareto fronts match OpenMDAO's.
#[test]
fn native_pareto_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compared = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let p = Project::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if solve(&p).design.is_none() {
            continue;
        }
        let pareto =
            serde_json::json!({ "objectives": ["takeoff_weight", "wing_area"], "points": 5 });
        let base =
            serde_json::json!({ "check_totals": false, "sensitivities": false, "pareto": pareto });
        let py = run(&p, base, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let native = run(
            &p,
            serde_json::json!({ "engine": "native", "pareto": pareto }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap();
        assert_eq!(
            native["engine"],
            "native",
            "{}: {}",
            path.display(),
            native["native_fallback"]
        );
        let (pf, nf) = (
            py["pareto"]["points"].as_array().unwrap(),
            native["pareto"]["points"].as_array().unwrap(),
        );
        assert_eq!(pf.len(), nf.len());
        for (a, b) in pf.iter().zip(nf) {
            if a["feasible"] != true {
                continue;
            }
            let (x, y) = (
                a["takeoff_weight"].as_f64().unwrap(),
                b["takeoff_weight"].as_f64().unwrap(),
            );
            // Native may beat OpenMDAO's point (never meaningfully worse) and must be feasible.
            assert!(
                y <= x * (1.0 + 2e-3),
                "{}: native {y} vs OpenMDAO {x}",
                path.display()
            );
            assert_eq!(
                b["feasible"],
                true,
                "{}: native point infeasible",
                path.display()
            );
        }
        compared += 1;
        if compared >= 5 {
            break;
        }
    }
    assert!(compared >= 3, "only {compared} examples compared");
}

/// Native parametric studies (re-optimise per parameter value) match OpenMDAO's.
#[test]
fn native_parametric_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compared = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let p = Project::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if solve(&p).design.is_none() || p.aero_buildup.is_some() || p.aero_cfd.is_some() {
            continue;
        }
        let cd0 = p.aero.cd0;
        let study =
            serde_json::json!([{ "param": "aero.cd0", "values": [0.9 * cd0, cd0, 1.1 * cd0] }]);
        let base = serde_json::json!({ "check_totals": false, "sensitivities": false, "parametric": study });
        let py = run(&p, base, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let native = run(
            &p,
            serde_json::json!({ "engine": "native", "parametric": study }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap();
        assert_eq!(
            native["engine"],
            "native",
            "{}: {}",
            path.display(),
            native["native_fallback"]
        );
        let (pr, nr) = (
            py["parametric"][0]["rows"].as_array().unwrap(),
            native["parametric"][0]["rows"].as_array().unwrap(),
        );
        assert_eq!(pr.len(), nr.len());
        for (a, b) in pr.iter().zip(nr) {
            let (x, y) = (a["w0"].as_f64().unwrap(), b["w0"].as_f64().unwrap());
            assert!(
                (x - y).abs() / x < 1e-4,
                "{}: native {y} vs OpenMDAO {x}",
                path.display()
            );
        }
        compared += 1;
        if compared >= 5 {
            break;
        }
    }
    assert!(compared >= 3, "only {compared} examples compared");
}

/// Multipliers, KKT status, derivative check and the top post-optimal sensitivities of the
/// native engine agree with OpenMDAO on the examples where both converge.
#[test]
fn native_analysis_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut compared = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "toml") {
            continue;
        }
        let p = Project::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if solve(&p).design.is_none() {
            continue;
        }
        let py = run(
            &p,
            serde_json::json!({ "check_totals": false }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let nat = run(
            &p,
            serde_json::json!({ "engine": "native" }),
            None,
            None,
            None,
            &EngineConfig::default(),
        )
        .unwrap();
        if nat["engine"] != "native" || py["status"] != "optimal" || nat["status"] == "infeasible" {
            eprintln!(
                "{}: skipped ({} / {})",
                path.display(),
                nat["engine"],
                py["status"]
            );
            continue;
        }
        let name = path.display().to_string();
        assert_eq!(
            nat["derivative_check"]["ok"], true,
            "{name}: {}",
            nat["derivative_check"]
        );
        assert_eq!(
            nat["kkt"]["satisfied"],
            true,
            "{name}: {}\nnative ws {} loading {}; py ws {}\n{}",
            nat["kkt"],
            nat["design"]["ws"],
            nat["design"]["loading"],
            py["design"]["ws"],
            nat["constraints"]
        );
        // Multipliers agree on every constraint. They are per unit of margin normalised by the
        // starting loading, which differs slightly between the two engines' scans, hence 1 %.
        let scale = py["design"]["objective"]
            .as_f64()
            .unwrap_or(1.0)
            .abs()
            .max(1e-9);
        for c in py["constraints"].as_array().unwrap() {
            let n = c["name"].as_str().unwrap();
            let Some(d) = nat["constraints"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["name"] == n)
            else {
                continue;
            };
            let (a, b) = (
                c["multiplier"].as_f64().unwrap(),
                d["multiplier"].as_f64().unwrap(),
            );
            assert!(
                (a - b).abs() <= 1e-2 * a.abs().max(b.abs()).max(scale * 1e-6),
                "{name}: multiplier of {n}: OpenMDAO {a} vs native {b}"
            );
        }
        // Top sensitivities (those that matter) agree.
        let sens = |r: &serde_json::Value, k: &str| {
            r["sensitivities"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["param"] == k)
                .and_then(|s| s["derivative"].as_f64())
        };
        let mut matched = 0;
        for s in py["sensitivities"].as_array().unwrap().iter().take(12) {
            let k = s["param"].as_str().unwrap();
            let a = s["derivative"].as_f64().unwrap();
            if let Some(b) = sens(&nat, k) {
                assert!(
                    (a - b).abs() <= 5e-3 * a.abs().max(b.abs()).max(1e-12),
                    "{name}: d f / d {k}: OpenMDAO {a} vs native {b}"
                );
                matched += 1;
            } else {
                // Derived coefficients (layout factors, statistical a/c) are Python-only.
                continue;
            }
        }
        assert!(
            matched >= 3,
            "{name}: only {matched} sensitivities compared"
        );
        compared += 1;
    }
    assert!(compared >= 8, "only {compared} examples compared");
}

/// Wing-geometry design variables (aspect ratio, sweep, thickness with wave drag) give the same
/// optimum natively and in OpenMDAO.
#[test]
fn native_geometry_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let text = include_str!("../../../examples/mdo_geometry_fighter.toml");
    let p = Project::from_toml(text).unwrap();
    let opts = options_from_toml(text).unwrap();
    let mut slow = opts.clone();
    slow["check_totals"] = serde_json::json!(false);
    slow["sensitivities"] = serde_json::json!(false);
    let py = run(&p, slow, None, None, None, &EngineConfig::default()).unwrap();
    let mut fast = opts;
    fast["engine"] = serde_json::json!("native");
    let nat = run(&p, fast, None, None, None, &EngineConfig::default()).unwrap();
    assert_eq!(nat["engine"], "native", "{}", nat["native_fallback"]);
    let (a, b) = (
        nat["design"]["w0"].as_f64().unwrap(),
        py["design"]["w0"].as_f64().unwrap(),
    );
    assert!(
        (a - b).abs() / b < 5e-3,
        "native {a} vs OpenMDAO {b}: {} / {}",
        nat["design"],
        py["design"]
    );
    for k in ["aspect_ratio", "sweep", "thickness"] {
        let (a, b) = (
            nat["design"]["geometry"][k].as_f64().unwrap(),
            py["design"]["geometry"][k].as_f64().unwrap(),
        );
        assert!(
            (a - b).abs() <= 1e-3 * b.abs().max(1e-3),
            "{k}: native {a} vs OpenMDAO {b}"
        );
    }
}

const GEOMETRY_STRUCTURES: &str =
    include_str!("../../../python/tests/data/projects/mdo_geometry_structures.toml");

fn engines(p: &Project, opts: &serde_json::Value) -> (serde_json::Value, serde_json::Value) {
    let mut slow = opts.clone();
    slow["check_totals"] = serde_json::json!(true);
    slow["sensitivities"] = serde_json::json!(false);
    let py = run(p, slow, None, None, None, &EngineConfig::default()).unwrap();
    let mut fast = opts.clone();
    fast["engine"] = serde_json::json!("native");
    let nat = run(p, fast, None, None, None, &EngineConfig::default()).unwrap();
    assert_eq!(nat["engine"], "native", "{}", nat["native_fallback"]);
    (py, nat)
}

/// `[structures] use_in_sizing` with geometry design variables: the wing box follows the design
/// vector's aspect ratio, sweep and t/c, in OpenMDAO (complex step) and natively (finite
/// differences), and both reach the same interior optimum.
#[test]
fn native_structures_box_follows_geometry_like_openmdao() {
    if !engine_available() {
        return;
    }
    let p = Project::from_toml(GEOMETRY_STRUCTURES).unwrap();
    let all = options_from_toml(GEOMETRY_STRUCTURES).unwrap();
    let mut ar_only = all.clone();
    ar_only["design_variables"] = serde_json::json!([
        { "param": "geometry.aspect_ratio", "lower": 1.0, "upper": 8.0 }
    ]);
    for (name, opts, keys) in [
        ("AR only", ar_only, vec!["aspect_ratio"]),
        (
            "AR, sweep, t/c",
            all,
            vec!["aspect_ratio", "sweep", "thickness"],
        ),
    ] {
        let (py, nat) = engines(&p, &opts);
        assert_eq!(py["derivative_check"]["ok"], true, "{name}");
        let (a, b) = (
            nat["design"]["w0"].as_f64().unwrap(),
            py["design"]["w0"].as_f64().unwrap(),
        );
        assert!(
            (a - b).abs() / b < 1e-5,
            "{name}: native {a} vs OpenMDAO {b}: {} / {}",
            nat["design"],
            py["design"]
        );
        eprintln!("{name}: w0 native {a} OpenMDAO {b}");
        for k in keys {
            let (a, b) = (
                nat["design"]["geometry"][k].as_f64().unwrap(),
                py["design"]["geometry"][k].as_f64().unwrap(),
            );
            eprintln!("{name}: {k} native {a} OpenMDAO {b}");
            assert!(
                (a - b).abs() <= 1e-4 * b.abs().max(1e-3),
                "{name} {k}: native {a} vs OpenMDAO {b}"
            );
        }
        let ar = py["design"]["geometry"]["aspect_ratio"].as_f64().unwrap();
        assert!(
            ar > 1.5 && ar < 7.5,
            "{name}: aspect ratio {ar} is not interior"
        );
    }
}

/// With the geometry equal to its reference and the box values equal to the geometry, the coupled
/// engines reproduce the Rust solve of the same project (no geometry table), so the coupling adds
/// nothing but the dependence on the design vector.
#[test]
fn geometry_coupling_reproduces_the_rust_solve_at_the_project_values() {
    if !engine_available() {
        return;
    }
    let p = Project::from_toml(GEOMETRY_STRUCTURES).unwrap();
    let rust = solve(&p).design.unwrap().sized.w0;
    let mut opts = options_from_toml(GEOMETRY_STRUCTURES).unwrap();
    opts["design_variables"] = serde_json::json!([]);
    opts["geometry"]["wave_drag"] = serde_json::json!(false);
    let (py, nat) = engines(&p, &opts);
    for (who, r) in [("OpenMDAO", &py), ("native", &nat)] {
        let w0 = r["design"]["w0"].as_f64().unwrap();
        eprintln!("{who} {w0} vs Rust solve {rust}");
        assert!(
            (w0 - rust).abs() / rust < 1e-6,
            "{who} {w0} vs Rust solve {rust}"
        );
    }
}

/// The coupled geometry and structures problem runs natively with the raymer method too, and
/// reaches the OpenMDAO optimum.
#[test]
fn native_geometry_with_structures_outside_mattingly_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let text = format!("method = \"raymer\"\n{GEOMETRY_STRUCTURES}");
    let p = Project::from_toml(&text).unwrap();
    let opts = options_from_toml(&text).unwrap();
    let mut nat_opts = opts.clone();
    nat_opts["engine"] = serde_json::json!("native");
    let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default()).unwrap();
    assert_eq!(nat["engine"], "native", "{}", nat["native_fallback"]);
    let py = run(&p, opts, None, None, None, &EngineConfig::default()).unwrap();
    let (a, b) = (
        nat["design"]["w0"].as_f64().unwrap(),
        py["design"]["w0"].as_f64().unwrap(),
    );
    assert!((a - b).abs() / b < 5e-3, "native W0 {a} vs OpenMDAO {b}");
}

/// `[mdo] cost` options, `ws_bounds` and `loading_bounds` no longer need OpenMDAO: the native
/// optimizer reaches the same optimum as OpenMDAO with them, and reports engine = native.
#[test]
fn native_cost_options_and_bounds_match_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::from_toml(&std::fs::read_to_string(dir.join("class_fighter.toml")).unwrap())
        .unwrap();
    let base = solve(&p).design.expect("class_fighter is feasible");
    let cases = [
        (
            "cost override",
            serde_json::json!({ "objective": "cost", "cost": { "quantity": 500.0, "material_factor": 1.3, "flight_test_aircraft": 6.0 } }),
        ),
        (
            "blend with cost override",
            serde_json::json!({ "objective": { "takeoff_weight": 1.0, "cost": 0.5 }, "cost": { "quantity": 120.0 } }),
        ),
        (
            "ws_bounds as quantities",
            serde_json::json!({ "objective": "takeoff_weight", "ws_bounds": ["40 psf", "120 psf"] }),
        ),
        (
            "ws_bounds as numbers",
            serde_json::json!({ "objective": "takeoff_weight", "ws_bounds": [2000.0, 5500.0] }),
        ),
        (
            "loading_bounds",
            serde_json::json!({ "objective": "takeoff_weight", "loading_bounds": [0.1 * base.loading, 3.0 * base.loading] }),
        ),
    ];
    for (name, extra) in cases {
        let mut py_opts = extra.clone();
        py_opts["check_totals"] = false.into();
        py_opts["sensitivities"] = false.into();
        let py = run(&p, py_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: OpenMDAO: {e}"));
        let mut nat_opts = extra.clone();
        nat_opts["engine"] = "native".into();
        let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: native: {e}"));
        assert_eq!(
            nat["engine"], "native",
            "{name}: fell back: {}",
            nat["native_fallback"]
        );
        let get = |r: &serde_json::Value, k: &str| r["design"][k].as_f64().unwrap();
        for k in ["w0", "ws"] {
            let (a, b) = (get(&nat, k), get(&py, k));
            assert!(
                (a - b).abs() / b.abs() < 2e-3,
                "{name}: {k} native {a} vs OpenMDAO {b}"
            );
        }
    }
}

/// A grid DOE is deterministic, so native and OpenMDAO must sample the same points and agree on
/// every converged one. Where the native sizing does not close it records no objective, while
/// OpenMDAO reports a non-physical weight; both must call such a point infeasible.
#[test]
fn native_grid_doe_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::from_toml(&std::fs::read_to_string(dir.join("class_fighter.toml")).unwrap())
        .unwrap();
    let extra = serde_json::json!({
        "objective": "takeoff_weight",
        "doe": { "method": "grid", "samples": 64,
                 "parameters": [{ "param": "aero.cd0", "lower": 0.018, "upper": 0.03 }] }
    });
    let mut py_opts = extra.clone();
    py_opts["check_totals"] = false.into();
    py_opts["sensitivities"] = false.into();
    let py = run(&p, py_opts, None, None, None, &EngineConfig::default()).unwrap();
    let mut nat_opts = extra.clone();
    nat_opts["engine"] = "native".into();
    let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default()).unwrap();
    assert_eq!(
        nat["engine"], "native",
        "fell back: {}",
        nat["native_fallback"]
    );
    let (nr, pr) = (
        nat["doe"]["rows"].as_array().unwrap(),
        py["doe"]["rows"].as_array().unwrap(),
    );
    assert_eq!(nr.len(), pr.len());
    let mut compared = 0;
    for (n, q) in nr.iter().zip(pr) {
        for k in ["ws", "loading", "aero.cd0"] {
            let (a, b) = (n["x"][k].as_f64().unwrap(), q["x"][k].as_f64().unwrap());
            assert!(
                (a - b).abs() <= 1e-9 * b.abs().max(1e-12),
                "{k}: {a} vs {b}"
            );
        }
        match n["objective"].as_f64() {
            Some(a) => {
                let b = q["objective"].as_f64().unwrap();
                assert!((a - b).abs() <= 1e-6 * b.abs(), "objective {a} vs {b}");
                assert_eq!(n["feasible"], q["feasible"], "feasible at {}", n["x"]);
                compared += 1;
            }
            None => assert_eq!(q["feasible"], false, "native has no value at {}", n["x"]),
        }
    }
    assert!(compared >= 20, "only {compared} converged points compared");
    assert_eq!(nat["doe"]["feasible"], py["doe"]["feasible"]);
}

/// The native engine writes the same output files as the OpenMDAO one (`--out`), so the browser
/// build can offer them for download. No Python needed.
#[test]
fn native_run_writes_report_and_csv_tables() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::from_toml(&std::fs::read_to_string(dir.join("class_fighter.toml")).unwrap())
        .unwrap();
    let out = std::env::temp_dir().join(format!("acd-native-out-{}", std::process::id()));
    let opts = serde_json::json!({
        "engine": "native", "objective": "takeoff_weight",
        "pareto": { "objectives": ["takeoff_weight", "fuel_weight"], "points": 4 },
        "doe": { "method": "lhs", "samples": 12 }
    });
    let r = run(
        &p,
        opts,
        None,
        Some(&out),
        Some("imperial"),
        &EngineConfig::default(),
    )
    .unwrap();
    assert_eq!(r["engine"], "native");
    let sum = r["summary_text"].as_str().unwrap();
    assert!(
        sum.contains(" lb") && sum.contains("psf") && !sum.contains(" kg"),
        "{sum}"
    );
    for f in [
        "mdo.json",
        "mdo_report.html",
        "mdo_constraints.csv",
        "mdo_sensitivities.csv",
        "mdo_pareto.csv",
        "mdo_doe.csv",
    ] {
        let t = std::fs::read_to_string(out.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert!(!t.is_empty(), "{f} is empty");
        assert!(r["written"].as_array().unwrap().iter().any(|n| n == f));
    }
    let html = std::fs::read_to_string(out.join("mdo_report.html")).unwrap();
    assert!(
        html.contains(" lb")
            && html.contains("Weight buildup")
            && html.contains("Constraint analysis")
    );
    let _ = std::fs::remove_dir_all(out);
}

/// Wing geometry now runs natively with every method, a drag buildup and a CFD polar or response
/// surface. Fixed planforms (with a reference planform that differs, so the scaling is active)
/// must give the same optimum as OpenMDAO.
#[test]
fn native_geometry_with_methods_buildup_and_cfd_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let load = |name: &str, method: Option<&str>| {
        let mut t = std::fs::read_to_string(dir.join(name)).unwrap();
        if let Some(m) = method {
            t = format!("method = \"{m}\"\n{t}");
        }
        Project::from_toml(&t).unwrap()
    };
    let light = serde_json::json!({ "aspect_ratio": 8.0, "sweep": 25.0, "thickness": 0.12, "ref_aspect_ratio": 6.5, "ref_thickness": 0.14 });
    let cases = [
        (
            "buildup",
            load("aero_buildup_fighter.toml", None),
            serde_json::json!({ "aspect_ratio": 3.0, "sweep": 35.0, "thickness": 0.05, "wave_drag": false }),
        ),
        (
            "cfd polar",
            load("aero_cfd_fighter.toml", None),
            serde_json::json!({ "aspect_ratio": 3.0, "sweep": 35.0, "thickness": 0.05, "ref_aspect_ratio": 3.5, "ref_thickness": 0.06 }),
        ),
        (
            "cfd surrogate",
            load("aero_cfd_surrogate_fighter.toml", None),
            serde_json::json!({ "aspect_ratio": 3.0, "sweep": 35.0, "thickness": 0.05 }),
        ),
        (
            "nicolai",
            load("class_light.toml", Some("nicolai")),
            light.clone(),
        ),
        (
            "torenbeek",
            load("class_light.toml", Some("torenbeek")),
            light.clone(),
        ),
        ("raymer", load("class_light.toml", Some("raymer")), light),
    ];
    for (name, p, geometry) in cases {
        let extra = serde_json::json!({ "objective": "takeoff_weight", "geometry": geometry });
        let mut py_opts = extra.clone();
        py_opts["check_totals"] = false.into();
        py_opts["sensitivities"] = false.into();
        let py = run(&p, py_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: OpenMDAO: {e}"));
        let mut nat_opts = extra.clone();
        nat_opts["engine"] = "native".into();
        let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: native: {e}"));
        assert_eq!(
            nat["engine"], "native",
            "{name}: fell back: {}",
            nat["native_fallback"]
        );
        for k in ["w0", "ws"] {
            let (a, b) = (
                nat["design"][k].as_f64().unwrap(),
                py["design"][k].as_f64().unwrap(),
            );
            assert!(
                (a - b).abs() / b.abs() < 1e-6,
                "{name}: {k} native {a} vs OpenMDAO {b}"
            );
        }
    }
}

/// Derived parameters (resolved layout factors, landing-roll options) and parametric values with
/// units run natively and agree with OpenMDAO.
#[test]
fn native_derived_parameters_and_unit_values_match_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::from_toml(&std::fs::read_to_string(dir.join("class_light.toml")).unwrap())
        .unwrap();
    let cases = [
        (
            "layout factor variables",
            serde_json::json!({ "objective": "takeoff_weight", "design_variables": [
                { "param": "layout.wing_mass_factor", "lower": 0.8, "upper": 1.2 },
                { "param": "layout.cd0_factor", "lower": 0.9, "upper": 1.1 } ] }),
        ),
        (
            "layout parametric",
            serde_json::json!({ "parametric": [
                { "param": "layout.k1_factor", "values": [0.9, 1.0, 1.1] },
                { "param": "layout.delta_cd0", "values": [0.0, 0.004] } ] }),
        ),
        (
            "quantity values",
            serde_json::json!({ "parametric": [
                { "param": "constraints.0.distance", "values": ["1200 ft", "1500 ft", 600.0] } ] }),
        ),
    ];
    for (name, extra) in cases {
        let mut py_opts = extra.clone();
        py_opts["check_totals"] = false.into();
        py_opts["sensitivities"] = false.into();
        let py = run(&p, py_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: OpenMDAO: {e}"));
        let mut nat_opts = extra.clone();
        nat_opts["engine"] = "native".into();
        let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default())
            .unwrap_or_else(|e| panic!("{name}: native: {e}"));
        assert_eq!(
            nat["engine"], "native",
            "{name}: fell back: {}",
            nat["native_fallback"]
        );
        let close = |a: f64, b: f64| (a - b).abs() / b.abs() < 2e-3;
        if let Some(rows) = nat["parametric"].as_array().filter(|r| !r.is_empty()) {
            for (sn, sp) in rows.iter().zip(py["parametric"].as_array().unwrap()) {
                for (a, b) in sn["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(sp["rows"].as_array().unwrap())
                {
                    let (x, y) = (a["w0"].as_f64().unwrap(), b["w0"].as_f64().unwrap());
                    assert!(close(x, y), "{name}: native {x} vs OpenMDAO {y}");
                }
            }
        } else {
            let (a, b) = (
                nat["design"]["w0"].as_f64().unwrap(),
                py["design"]["w0"].as_f64().unwrap(),
            );
            assert!(close(a, b), "{name}: native W0 {a} vs OpenMDAO {b}");
        }
    }
}

/// A DOE inside a parametric study runs natively: per parameter value, the same grid is sampled
/// and the feasible count and best sample match OpenMDAO.
#[test]
fn native_doe_inside_parametric_matches_openmdao() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::from_toml(&std::fs::read_to_string(dir.join("class_fighter.toml")).unwrap())
        .unwrap();
    let cd0 = p.aero.cd0;
    let extra = serde_json::json!({
        "objective": "takeoff_weight",
        "parametric": [{ "param": "aero.cd0", "values": [0.9 * cd0, cd0, 1.1 * cd0] }],
        "doe": { "method": "grid", "samples": 36 }
    });
    let mut py_opts = extra.clone();
    py_opts["check_totals"] = false.into();
    py_opts["sensitivities"] = false.into();
    let py = run(&p, py_opts, None, None, None, &EngineConfig::default()).unwrap();
    let mut nat_opts = extra.clone();
    nat_opts["engine"] = "native".into();
    let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default()).unwrap();
    assert_eq!(
        nat["engine"], "native",
        "fell back: {}",
        nat["native_fallback"]
    );
    let (nr, pr) = (
        nat["parametric"][0]["rows"].as_array().unwrap(),
        py["parametric"][0]["rows"].as_array().unwrap(),
    );
    assert_eq!(nr.len(), 3);
    for (a, b) in nr.iter().zip(pr) {
        assert_eq!(a["doe"]["samples"], b["doe"]["samples"]);
        assert_eq!(a["doe"]["feasible"], b["doe"]["feasible"], "feasible count");
        let (x, y) = (
            a["doe"]["best"]["takeoff_weight"].as_f64(),
            b["doe"]["best"]["takeoff_weight"].as_f64(),
        );
        match (x, y) {
            (Some(x), Some(y)) => assert!((x - y).abs() / y < 1e-6, "best {x} vs {y}"),
            (None, None) => {}
            other => panic!("best differs: {other:?}"),
        }
    }
}

/// Post-optimal sensitivities cover the same parameters as OpenMDAO's, including the ones a
/// project file leaves implicit: resolved layout factors, takeoff and landing-roll defaults and
/// the statistical weight coefficients; and the elasticities agree.
#[test]
fn native_sensitivities_cover_derived_parameters() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in [
        "class_light",
        "weights_raymer",
        "weights_roskam",
        "mdo_geometry_fighter",
    ] {
        let p =
            Project::from_toml(&std::fs::read_to_string(dir.join(format!("{name}.toml"))).unwrap())
                .unwrap();
        let sens = |engine: &str| {
            let opts = serde_json::json!({ "engine": engine, "check_totals": false });
            let r = run(&p, opts, None, None, None, &EngineConfig::default()).unwrap();
            assert_eq!(
                engine == "native",
                r["engine"] == "native",
                "{name}: {}",
                r["native_fallback"]
            );
            r["sensitivities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    (
                        s["param"].as_str().unwrap().to_string(),
                        s["elasticity"].as_f64(),
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let (py, nat) = (sens("python"), sens("native"));
        let missing: Vec<&String> = py.keys().filter(|k| !nat.contains_key(*k)).collect();
        assert!(missing.is_empty(), "{name}: native lacks {missing:?}");
        for (k, e) in &py {
            let (Some(a), Some(Some(b))) = (e, nat.get(k)) else {
                continue;
            };
            if a.abs() < 1e-3 && b.abs() < 1e-3 {
                continue;
            }
            assert!(
                (a - b).abs() <= 0.02 * a.abs().max(b.abs()).max(0.05),
                "{name} {k}: OpenMDAO {a} vs native {b}"
            );
        }
    }
}

/// Geometry design variables move the stall limit (sweep changes CLmax), so the W/S upper bound
/// must not be frozen at the starting planform's cap: native reaches OpenMDAO's optimum on a
/// light aircraft whose optimum sweeps to the lower bound.
#[test]
fn native_geometry_variables_reach_openmdao_optimum_on_light_aircraft() {
    if !engine_available() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for method in ["raymer", "nicolai"] {
        let text = format!(
            "method = \"{method}\"\n{}",
            std::fs::read_to_string(dir.join("class_light.toml")).unwrap()
        );
        let p = Project::from_toml(&text).unwrap();
        let extra = serde_json::json!({
            "objective": "takeoff_weight",
            "geometry": { "aspect_ratio": 8.0, "sweep": 25.0, "thickness": 0.12, "ar_exponent": 0.785 },
            "design_variables": [
                { "param": "geometry.aspect_ratio", "lower": 6.0, "upper": 10.0 },
                { "param": "geometry.sweep", "lower": 0.0, "upper": 55.0 },
                { "param": "geometry.thickness", "lower": 0.09, "upper": 0.15 } ]
        });
        let mut py_opts = extra.clone();
        py_opts["check_totals"] = false.into();
        py_opts["sensitivities"] = false.into();
        let py = run(&p, py_opts, None, None, None, &EngineConfig::default()).unwrap();
        let mut nat_opts = extra.clone();
        nat_opts["engine"] = "native".into();
        let nat = run(&p, nat_opts, None, None, None, &EngineConfig::default()).unwrap();
        assert_eq!(nat["engine"], "native", "{}", nat["native_fallback"]);
        for k in ["w0", "ws"] {
            let (a, b) = (
                nat["design"][k].as_f64().unwrap(),
                py["design"][k].as_f64().unwrap(),
            );
            assert!(
                (a - b).abs() / b < 1e-4,
                "{method}: {k} native {a} vs OpenMDAO {b}"
            );
        }
    }
}
