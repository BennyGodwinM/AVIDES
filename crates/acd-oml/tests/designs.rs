use acd_core::project::Project;
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    // The automatic layout: the examples also carry a seeded [configuration] (see below).
    p.configuration = None;
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

fn check(d: &Design) {
    let r = &d.report;
    let s = &r.stability;
    assert!(s.margin_aft.is_finite());
    assert!(
        (s.margin_aft - s.target_margin).abs() < 0.01
            || !r.notes.iter().all(|n| !n.contains("Static margin")),
        "SM {} vs {}",
        s.margin_aft,
        s.target_margin
    );
    assert!(d.airframe.surfaces[0].area() > 0.0);
    let parts = mesh::airframe_parts(&d.airframe, true, true);
    assert!(parts
        .iter()
        .all(|p| p.mesh.v.iter().all(|v| v.iter().all(|c| c.is_finite()))));
}

#[test]
fn fighter() {
    let d = run("fighter.toml");
    check(&d);
    println!(
        "{:#?}",
        d.report
            .lines
            .iter()
            .map(|l| format!("{} {} {:.3} {}", l.group, l.name, l.value, l.unit))
            .collect::<Vec<_>>()
    );
    println!("{:?}", d.report.notes);
}
#[test]
fn trainer() {
    check(&run("turboprop_trainer.toml"));
}
#[test]
fn light_twin() {
    check(&run("light_twin_far23.toml"));
}
#[test]
fn airlifter() {
    check(&run("tactical_airlifter.toml"));
}
#[test]
fn male() {
    check(&run("male_uav.toml"));
}
#[test]
fn tiltrotor() {
    check(&run("layout_vtol_tiltrotor.toml"));
}
#[test]
fn lift_cruise() {
    check(&run("layout_vtol_lift_plus_cruise.toml"));
}
#[test]
fn canard() {
    check(&run("layout_canard.toml"));
}
#[test]
fn flying_wing() {
    check(&run("layout_flying_wing.toml"));
}
#[test]
fn twin_boom() {
    check(&run("layout_twin_boom.toml"));
}
#[test]
fn all_classes_run() {
    for f in [
        "class_bomber.toml",
        "class_fighter.toml",
        "class_light.toml",
        "class_patrol.toml",
        "class_trainer.toml",
        "class_transport.toml",
        "class_uas_hale.toml",
        "class_uas_male.toml",
        "class_uas_tactical.toml",
        "layout_tandem.toml",
        "layout_stol.toml",
        "layout_vstol_vectored.toml",
    ] {
        check(&run(f));
    }
}

#[test]
fn airlifter_gear_loads_stay_in_range() {
    let d = run("tactical_airlifter.toml");
    let g = &d.report.gear;
    assert!(g.nose_load_fwd_cg <= 0.20, "{g:?}");
    assert!(g.nose_load_aft_cg >= 0.05, "{g:?}");
}

#[test]
fn configuration_replaces_the_automatic_geometry() {
    use acd_oml::config::Configuration;
    let path = format!("{}/../../examples/fighter.toml", env!("CARGO_MANIFEST_DIR"));
    let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let auto = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
    // Seed the builder from the automatic layout: the same geometry comes back.
    let mut cfg = Configuration::from_airframe(&auto.airframe);
    // No input errors (duplicate names from the automatic layout would drop parts from the build).
    assert!(
        cfg.validate().iter().all(|i| !i.error),
        "{:?}",
        cfg.validate()
    );
    assert_eq!(cfg.to_airframe().gear.len(), auto.airframe.gear.len());
    p.configuration = Some(cfg.to_value().unwrap());
    // The table survives a save and reload of the project file.
    let again = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
    assert_eq!(Configuration::from_project(&again).unwrap().unwrap(), cfg);
    let same = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
    for (a, b) in auto
        .airframe
        .surfaces
        .iter()
        .zip(same.airframe.surfaces.iter())
    {
        assert!((a.area() - b.area()).abs() < 1e-6, "{}", a.name);
    }
    let e0 = auto.report.extents;
    let e1 = same.report.extents;
    assert!((e0.0 - e1.0).abs() < 1e-6 && (e0.1 - e1.1).abs() < 1e-6);
    // Editing a component changes the built design: a longer tail arm moves the neutral point aft.
    let ht = cfg
        .components
        .iter_mut()
        .find(|c| {
            c.name.to_lowercase().contains("horizontal") || c.name.to_lowercase().contains("tail")
        })
        .expect("a tail component");
    ht.origin[0] += 1.0;
    p.configuration = Some(cfg.to_value().unwrap());
    let moved = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
    assert!(moved.report.stability.x_np >= same.report.stability.x_np - 1e-9);
    assert!(moved.report.stability.tail_arm > same.report.stability.tail_arm);
}

#[test]
fn every_layout_round_trips_through_the_builder() {
    use acd_oml::config::Configuration;
    for f in [
        "fighter.toml",
        "class_light.toml",
        "class_transport.toml",
        "layout_canard.toml",
        "layout_tandem.toml",
        "layout_box_wing.toml",
        "layout_flying_wing.toml",
        "layout_blended_wing_body.toml",
        "layout_twin_boom.toml",
        "layout_vtol_tiltrotor.toml",
        "layout_vtol_lift_plus_cruise.toml",
        "oml_rotorcraft_tiltrotor.toml",
    ] {
        let d = run(f);
        let cfg = Configuration::from_airframe(&d.airframe);
        let errs: Vec<_> = cfg.validate().into_iter().filter(|i| i.error).collect();
        assert!(errs.is_empty(), "{f}: {errs:?}");
        let af = cfg.to_airframe();
        assert_eq!(af.surfaces.len(), d.airframe.surfaces.len(), "{f}");
        assert_eq!(af.bodies.len(), d.airframe.bodies.len(), "{f}");
        assert_eq!(af.rotors.len(), d.airframe.rotors.len(), "{f}");
        assert_eq!(af.gear.len(), d.airframe.gear.len(), "{f}");
        for (a, b) in d.airframe.surfaces.iter().zip(af.surfaces.iter()) {
            assert!(
                (a.area() - b.area()).abs() < 1e-6 * a.area().max(1.0),
                "{f} {}",
                a.name
            );
            assert_eq!(a.vertical, b.vertical, "{f} {}", a.name);
        }
        // The analysis runs on every layout without panicking.
        let s = acd_oml::config::Summary::of(&af);
        assert!(s.total_wetted > 0.0, "{f}");
        let _ = acd_oml::config::aero_buildup(&af, 0.3, 0.0);
        let _ = acd_oml::config::neutral_point(&af, s.x_ac_ref);
    }
}

#[test]
fn three_surface_cruciform_and_parasol_build() {
    use acd_oml::inputs::{TailKind, WingPos};
    let mut p =
        acd_core::Project::from_toml(include_str!("../../../examples/class_light.toml")).unwrap();
    p.configuration = None;
    p.layout.kind = acd_core::layout::LayoutKind::ThreeSurface;
    let mut t = toml::value::Table::new();
    t.insert("tail".into(), toml::Value::String("cruciform".into()));
    t.insert(
        "wing_position".into(),
        toml::Value::String("parasol".into()),
    );
    p.oml = Some(toml::Value::Table(t));
    let o = acd_oml::Overrides::from_project(&p).unwrap();
    assert_eq!(
        (o.tail, o.wing_position),
        (Some(TailKind::Cruciform), Some(WingPos::Parasol))
    );
    let sol = acd_core::solve(&p);
    let inputs = acd_oml::OmlInputs::from_solution(&p, &sol, o).expect("inputs");
    let d = acd_oml::design(&inputs);
    let roles: Vec<_> = d.airframe.surfaces.iter().map(|s| s.role).collect();
    use acd_oml::SurfaceRole as R;
    assert!(
        roles.contains(&R::Canard),
        "three-surface has a canard: {roles:?}"
    );
    assert!(
        roles.contains(&R::HorizontalTail) && roles.contains(&R::VerticalTail),
        "and an aft tail: {roles:?}"
    );
}

#[test]
fn builder_geometry_drives_the_fuel_gear_and_cg_checks() {
    use acd_oml::config::Configuration;
    for f in [
        "fighter.toml",
        "class_light.toml",
        "class_transport.toml",
        "layout_canard.toml",
    ] {
        let path = format!("{}/../../examples/{f}", env!("CARGO_MANIFEST_DIR"));
        let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
        let sol = acd_core::solve::solve(&p);
        let auto = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
        let mut cfg = Configuration::from_airframe(&auto.airframe);
        p.configuration = Some(cfg.to_value().unwrap());
        let same = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
        // Seeded from the automatic layout, the builder's checks reproduce the automatic ones.
        let (a, b) = (&auto.report.gear, &same.report.gear);
        assert!(!b.items.is_empty(), "{f}: gear table");
        assert!(
            (a.wheelbase - b.wheelbase).abs() < 0.02 * a.wheelbase.max(1.0),
            "{f}"
        );
        assert!((a.track - b.track).abs() < 0.02 * a.track.max(1.0), "{f}");
        // Tip-back differs a little: the builder check uses the CG with the gear's own mass in it,
        // the automatic gear was placed with the CG before the gear existed.
        assert!((a.tipback_deg - b.tipback_deg).abs() < 6.0, "{f}");
        let (fa, fb) = (&auto.report.fuel, &same.report.fuel);
        assert!(
            (fa.wing_capacity_m3 - fb.wing_capacity_m3).abs()
                < 0.15 * fa.wing_capacity_m3.max(0.05),
            "{f}: {} vs {}",
            fa.wing_capacity_m3,
            fb.wing_capacity_m3
        );
        assert!(
            same.report
                .notes
                .iter()
                .any(|n| n.contains("gear is checked as placed")),
            "{f}"
        );
        // A longer main-gear leg changes the geometry checks: raise the wheels' ground contact.
        for c in &mut cfg.components {
            if let acd_oml::config::Spec::Gear(g) = &mut c.spec {
                g.wheel_offset[2] -= 0.3;
            }
        }
        p.configuration = Some(cfg.to_value().unwrap());
        let taller = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
        assert!(taller.report.gear.height > b.height + 0.25, "{f}");
        // Builder mass items move the CG and the allowed range moves with it.
        let (fwd0, aft0) = (
            auto.report.stability.x_cg_fwd,
            auto.report.stability.x_cg_aft,
        );
        assert!(
            (same.report.stability.x_cg_aft - aft0).abs() < 1e-9,
            "{f}: seeded masses keep the CG range"
        );
        let mut shifted = auto.airframe.masses.clone();
        for m in &mut shifted {
            m.x += 0.4;
        }
        cfg.masses = shifted;
        p.configuration = Some(cfg.to_value().unwrap());
        let moved = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
        let s = &moved.report.stability;
        assert!((s.x_cg_aft - (aft0 + 0.4)).abs() < 1e-6, "{f}");
        assert!((s.x_cg_fwd - (fwd0 + 0.4)).abs() < 1e-6, "{f}");
    }
}
