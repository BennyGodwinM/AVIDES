use acd_core::configurations::{compare, effects, knowledge, Choice};
use acd_core::layout::{LayoutKind, LiftSystem};
use acd_core::Project;

fn id<T: serde::Serialize>(v: T) -> String {
    serde_json::to_value(v)
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

fn base() -> Project {
    Project::from_toml(include_str!("../../../examples/class_transport.toml")).unwrap()
}

#[test]
fn every_option_is_cited_and_has_effects() {
    let kb = knowledge();
    for o in &kb.options {
        assert!(!o.summary.is_empty(), "{}/{}", o.group, o.id);
        assert!(!o.cons.is_empty(), "{}/{}", o.group, o.id);
        for p in o.pros.iter().chain(&o.cons).chain(&o.choose_when) {
            assert!(kb.books.contains_key(&p.book), "{}: {}", o.id, p.book);
            assert!(!p.loc.is_empty() && !p.text.is_empty(), "{}", o.id);
        }
        assert!(effects(&o.group, &o.id).is_some(), "{}/{}", o.group, o.id);
    }
    assert!(effects("tail", "nope").is_none());
}

#[test]
fn every_choice_the_app_offers_has_an_entry() {
    let kb = knowledge();
    for k in LayoutKind::all() {
        assert!(kb.find("arrangement", &id(k)).is_some(), "{k:?}");
    }
    for l in LiftSystem::all() {
        assert!(kb.find("lift_system", &id(l)).is_some(), "{l:?}");
    }
}

#[test]
fn parse_rejects_unknown_values() {
    assert!(Choice::parse("tail=t_tail,engines=2").is_ok());
    for bad in ["", "tail=x", "wing=high", "engines=0", "tail"] {
        assert!(Choice::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn comparison_sizes_each_case_on_the_same_requirements() {
    let p = base();
    let choices: Vec<Choice> = [
        "arrangement=flying_wing",
        "wing_position=high",
        "engine_mount=aft_fuselage",
    ]
    .iter()
    .map(|s| Choice::parse(s).unwrap())
    .collect();
    let c = compare(&p, &choices).unwrap();
    let base = c.baseline.metrics.unwrap();
    assert!(c.cases[0].metrics.unwrap().takeoff_mass != base.takeoff_mass);
    // The flying wing factors are from an airliner study, and its stability tail means nothing.
    let wing = &c.cases[0];
    assert!(wing.notes.iter().any(|n| n.contains("Mach 0.85")));
    assert!(wing.metrics.unwrap().htail_area.is_none());
    // Engine mount is drawing only, and the comparison has to say so.
    let mount = &c.cases[2];
    assert_eq!(mount.metrics.unwrap().takeoff_mass, base.takeoff_mass);
    assert!(mount.notes.iter().any(|n| n.contains("same numbers")));
    // The project given to the comparison is not changed.
    assert_eq!(p.layout.kind, LayoutKind::Conventional);
}

#[test]
fn high_wing_adds_wing_mass() {
    let mut p = base();
    p.oml = None;
    let (high, _) = Choice::parse("wing_position=high")
        .unwrap()
        .apply(&p)
        .unwrap();
    let r = high.resolve();
    assert!((r.layout.deltas.wing_mass_factor - 1.2).abs() < 1e-12);
}

#[test]
fn stability_says_when_its_method_does_not_apply() {
    let p = Project::from_toml(include_str!("../../../examples/class_light.toml")).unwrap();
    let flagged = |s: &acd_core::solve::Solution| {
        s.stability
            .as_ref()
            .unwrap()
            .notes
            .first()
            .is_some_and(|n| n.contains("does not apply"))
    };
    assert!(!flagged(&acd_core::solve(&p)));
    let mut wing = p.clone();
    wing.layout.kind = LayoutKind::FlyingWing;
    let s = acd_core::solve(&wing);
    assert!(flagged(&s) && s.notes.iter().any(|n| n.contains("does not apply")));
    assert!(flagged(&acd_core::solve_live(&wing)));
}

#[test]
fn a_new_choice_sets_the_builder_geometry_aside() {
    let p = base();
    assert!(p.configuration.is_some());
    let (canard, notes) = Choice::parse("arrangement=canard")
        .unwrap()
        .apply(&p)
        .unwrap();
    assert!(canard.configuration.is_none());
    assert!(notes.iter().any(|n| n.contains("builder geometry")));
}
