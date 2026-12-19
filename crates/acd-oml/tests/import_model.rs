//! Model import (acd_tools::import) into an airframe, and the round trip with our own `.vsp3` export.
use acd_core::project::Project;
use acd_oml::export::vsp3::vsp3;
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

/// Import a fixture of the acd-tools crate from disk (so AFILE / BFILE next to it are found).
fn fixture(name: &str) -> acd_tools::import::ImportedModel {
    let p = format!(
        "{}/../acd-tools/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    acd_tools::import::import_file(std::path::Path::new(&p)).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / a.abs().max(b.abs()).max(1e-9)
}

#[test]
fn own_vsp3_export_imports_back_with_the_same_wing() {
    for file in [
        "fighter.toml",
        "turboprop_trainer.toml",
        "tactical_airlifter.toml",
        "layout_canard.toml",
        "layout_twin_boom.toml",
        "layout_box_wing.toml",
    ] {
        let d = run(file);
        let a = &d.airframe;
        let text = vsp3(a);
        let m = acd_tools::import::import_text("x.vsp3", &text)
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let w = a.surface(SurfaceRole::Wing).expect("wing");
        assert!(
            rel(m.ref_span, w.span()) < 1e-3,
            "{file}: span {} {}",
            m.ref_span,
            w.span()
        );
        assert!(
            rel(m.ref_area, w.area()) < 1e-3,
            "{file}: area {} {}",
            m.ref_area,
            w.area()
        );
        assert!(rel(m.aspect_ratio, w.aspect_ratio()) < 1e-3, "{file}: AR");
        assert!(
            rel(m.ref_mac, w.mac().0) < 0.02,
            "{file}: MAC {} {}",
            m.ref_mac,
            w.mac().0
        );

        // the imported airframe: same surfaces and fuselage
        let (b, _notes) = acd_oml::import::model::airframe(&m);
        let w2 = b.surface(SurfaceRole::Wing).expect("imported wing");
        assert!(rel(w2.span(), w.span()) < 1e-3, "{file}");
        assert!(rel(w2.area(), w.area()) < 1e-3, "{file}");
        let le = |s: &Surface| s.root_le[0] + s.sections[0].x_le;
        assert!(
            (le(w2) - le(w)).abs() < 1e-3,
            "{file}: root leading edge {} {} ({} {} areas {} {})",
            le(w2),
            le(w),
            w2.name,
            w.name,
            w2.area(),
            w.area()
        );
        assert_eq!(b.surfaces.len(), a.surfaces.len(), "{file}: surface count");
        for s1 in &a.surfaces {
            let s2 = b
                .surfaces
                .iter()
                .find(|q| q.name == s1.name)
                .unwrap_or_else(|| panic!("{file}: surface {} lost", s1.name));
            assert_eq!(
                s1.role == SurfaceRole::Wing,
                s2.role == SurfaceRole::Wing,
                "{file}: {} role",
                s1.name
            );
            assert_eq!(s1.vertical, s2.vertical, "{file}: {}", s1.name);
            assert!(rel(s1.area(), s2.area()) < 2e-3, "{file}: {} area", s1.name);
            assert!(
                (s1.x_ac() - s2.x_ac()).abs() < 0.02,
                "{file}: {} x_ac",
                s1.name
            );
        }
        if let (Some(f1), Some(f2)) = (a.fuselage(), b.fuselage()) {
            assert!(
                rel(f1.length(), f2.length()) < 1e-3,
                "{file}: fuselage length"
            );
            assert!(
                rel(f1.volume(), f2.volume()) < 0.02,
                "{file}: fuselage volume"
            );
        } else {
            assert!(
                a.fuselage().is_none() || b.fuselage().is_some(),
                "{file}: fuselage lost"
            );
        }
        // twist and airfoil thickness survive
        let (t1, t2) = (w.sections.last().unwrap(), w2.sections.last().unwrap());
        assert!((t1.twist - t2.twist).abs() < 1e-3, "{file}: tip twist");
        assert!((t1.tc - t2.tc).abs() < 2e-3, "{file}: tip t/c");
    }
}

#[test]
fn airframe_json_round_trips_for_the_cli_file() {
    let d = run("turboprop_trainer.toml");
    let m = acd_tools::import::import_text("x.vsp3", &vsp3(&d.airframe)).unwrap();
    let (af, _) = acd_oml::import::model::airframe(&m);
    let json = serde_json::to_string_pretty(&af).unwrap();
    let back: Airframe = serde_json::from_str(&json).unwrap();
    assert_eq!(back.surfaces.len(), af.surfaces.len());
}

#[test]
fn avl_fixture_gives_wing_tails_and_reference_values() {
    let m = fixture("trainer.avl");
    assert_eq!(m.name, "Trainer fixture");
    assert!((m.ref_area - 16.0).abs() < 1e-9 && (m.ref_span - 10.0).abs() < 1e-9);
    // wing: 2 x 5 m half span, chords 2.0 -> 1.2 -> 0.8
    assert!(
        rel(
            m.aspect_ratio,
            100.0
                / m.surfaces[0]
                    .sections
                    .windows(2)
                    .map(|w| (w[0].chord + w[1].chord) * (w[1].y - w[0].y))
                    .sum::<f64>()
        ) < 1e-9
    );
    let (af, notes) = acd_oml::import::model::airframe(&m);
    let w = af.surface(SurfaceRole::Wing).unwrap();
    assert!(w.symmetric && !w.vertical);
    assert!((w.span() - 10.0).abs() < 1e-9);
    assert_eq!(w.sections.len(), 3);
    assert!((w.sections[0].twist - 2.0).abs() < 1e-9 && (w.sections[2].twist + 1.0).abs() < 1e-9);
    assert!((w.sections[0].camber - 0.02).abs() < 1e-9, "NACA 2412 root");
    assert!(af.surface(SurfaceRole::HorizontalTail).is_some());
    let v = af.surface(SurfaceRole::VerticalTail).unwrap();
    assert!(v.vertical && (v.semi_span() - 1.4).abs() < 1e-9);
    let f = af.fuselage().expect("BFILE body");
    assert!((f.length() - 7.0).abs() < 1e-6, "{}", f.length());
    assert!((f.max_width() - 1.2).abs() < 1e-6);
    assert!(notes.is_empty() || !notes.iter().any(|n| n.contains("error")));
}

#[test]
fn xflr5_fixture_gives_wing_elevator_fin_and_body() {
    let m = fixture("plane_xflr5.xml");
    assert_eq!(m.name, "XFLR5 fixture");
    let (af, _) = acd_oml::import::model::airframe(&m);
    let w = af.surface(SurfaceRole::Wing).unwrap();
    assert!((w.span() - 8.0).abs() < 1e-9);
    assert!((w.incidence_deg - 1.0).abs() < 1e-12);
    // the dihedral of the outer panel (5 deg) lifts the tip
    let tip = w.sections.last().unwrap();
    assert!(tip.z > 0.0 && (tip.z - (4.0 - 1.0) * 5.0_f64.to_radians().tan()).abs() < 1e-9);
    assert!(af.surface(SurfaceRole::HorizontalTail).is_some());
    assert!(af.surface(SurfaceRole::VerticalTail).unwrap().vertical);
    assert!(af.fuselage().is_some());
}

#[test]
fn vsp3_fixture_gives_wing_tail_fin_and_fuselage() {
    let m = fixture("plane.vsp3");
    let (af, _) = acd_oml::import::model::airframe(&m);
    let w = af.surface(SurfaceRole::Wing).unwrap();
    // two 2-degree panels of 3.5 m and 2 m: the projected half span is 5.5 cos 2 deg
    assert!((w.span() - 11.0 * 2.0_f64.to_radians().cos()).abs() < 1e-9 && w.symmetric);
    assert!((w.root_le[0] - 2.5).abs() < 1e-12);
    assert!(af.surface(SurfaceRole::HorizontalTail).is_some());
    assert!(af.surface(SurfaceRole::VerticalTail).unwrap().vertical);
    assert!((af.fuselage().unwrap().length() - 9.0).abs() < 1e-9);
}

#[test]
fn imported_airframe_is_usable_by_the_exports() {
    let m = fixture("trainer.avl");
    let (af, _) = acd_oml::import::model::airframe(&m);
    // the airframe goes through the same writers as a designed one
    assert!(export::vsp3::vsp3(&af).contains("<TypeName>Wing</TypeName>"));
    assert!(export::stl::binary(&af, true, true).len() > 84);
    assert!(export::step::step(&af, true, true).starts_with("ISO-10303-21;"));
}

#[test]
fn imported_models_become_builder_components_with_the_same_geometry() {
    use acd_oml::config::Configuration;
    for name in ["trainer.avl", "plane.vsp3", "plane_xflr5.xml"] {
        let p = format!(
            "{}/../acd-tools/tests/data/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        if !std::path::Path::new(&p).exists() {
            continue;
        }
        let m = fixture(name);
        let (af, _) = acd_oml::import::model::airframe(&m);
        let cfg = Configuration::from_airframe(&af);
        assert!(
            cfg.validate().iter().all(|i| !i.error),
            "{name}: {:?}",
            cfg.validate()
        );
        let built = cfg.to_airframe();
        assert_eq!(built.surfaces.len(), af.surfaces.len(), "{name}");
        for (a, b) in af.surfaces.iter().zip(built.surfaces.iter()) {
            assert!(rel(a.area(), b.area()) < 1e-6, "{name} {}", a.name);
            assert_eq!(a.sections.len(), b.sections.len(), "{name} {}", a.name);
        }
    }
}
