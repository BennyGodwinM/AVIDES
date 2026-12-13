//! `[installation]` end to end: the sample project parses, solves and produces a report.
use acd_core::{propulsion_install::analyze, solve, Project};

#[test]
fn installation_sample_reports() {
    let text = include_str!("data/installation_fighter.toml");
    let p = Project::from_toml(text).unwrap();
    let r = analyze(&p, &solve(&p)).unwrap();
    assert_eq!(r.conditions.len(), 2);
    assert!(r
        .conditions
        .iter()
        .all(|c| c.installed_fraction < 1.0 && c.installed_fraction > 0.7));
    let rub = r.rubber.as_ref().unwrap();
    assert!((rub.thrust_kn * 1000.0 - r.thrust_per_engine_n).abs() < 1e-6);
    assert!(r.inlet.as_ref().unwrap().capture_area_m2 > 0.0);
    assert!(r.render().contains("Rubber engine"));
}

#[test]
fn bad_installation_value_is_rejected() {
    let text = include_str!("data/installation_fighter.toml")
        .replace("bleed_fraction = 0.02", "bleed_fraction = 0.9");
    assert!(Project::from_toml(&text).is_err());
}
