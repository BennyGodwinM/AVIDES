//! The `engine = "native"` path needs no Python.

use acd_core::{solve, Project};
use acd_mdo::{run, EngineConfig};

#[test]
fn native_engine_runs_through_the_bridge_without_python() {
    let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
    let s = solve(&p);
    let cfg = EngineConfig {
        python: Some("/nonexistent/python".into()),
        engine: None,
    };
    let r = run(
        &p,
        serde_json::json!({"engine": "native", "multistart": 2}),
        Some(&s),
        None,
        None,
        &cfg,
    )
    .unwrap();
    assert_eq!(r["status"], "optimal");
    assert_eq!(r["engine"]["native"], true);
    let w0 = r["design"]["w0"].as_f64().unwrap();
    let d = s.design.unwrap();
    assert!((w0 - d.sized.w0).abs() / d.sized.w0 < 1e-7);
    assert!(
        r["reference"]["objective_rel_improvement"]
            .as_f64()
            .unwrap()
            .abs()
            < 1e-7
    );
    assert!(r["summary_text"].as_str().unwrap().contains("ACTIVE"));
}

#[test]
fn bad_engine_name_is_an_options_error() {
    let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
    let e = run(
        &p,
        serde_json::json!({"engine": "x"}),
        None,
        None,
        None,
        &EngineConfig::default(),
    )
    .unwrap_err();
    assert!(matches!(e, acd_mdo::MdoError::Options(_)));
}
