//! CPACS export and import: structure of the file and the round trip through the importer.
use acd_core::project::Project;
use acd_oml::export::cpacs;
use acd_oml::import::cpacs as import;
use acd_oml::*;
use std::collections::HashSet;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

const FILES: [&str; 4] = [
    "fighter.toml",
    "class_trainer.toml",
    "layout_box_wing.toml",
    "layout_vtol_tiltrotor.toml",
];

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!(
        (a - b).abs() <= tol * a.abs().max(b.abs()).max(1.0),
        "{what}: {a} vs {b}"
    );
}

#[test]
fn file_structure_and_references() {
    for f in FILES {
        let d = run(f);
        let xml = cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
        let doc = roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{f}: {e}"));
        let root = doc.root_element();
        assert_eq!(root.tag_name().name(), "cpacs");
        let ver = doc
            .descendants()
            .find(|n| n.has_tag_name("cpacsVersion"))
            .unwrap();
        assert_eq!(ver.text(), Some("3.4"));
        // uIDs unique
        let mut uids = HashSet::new();
        for n in doc.descendants().filter(|n| n.is_element()) {
            if let Some(u) = n.attribute("uID") {
                assert!(uids.insert(u.to_string()), "{f}: duplicate uID {u}");
            }
        }
        // every reference resolves
        for n in doc.descendants().filter(|n| n.is_element()) {
            if matches!(
                n.tag_name().name(),
                "airfoilUID"
                    | "profileUID"
                    | "fromSectionUID"
                    | "toSectionUID"
                    | "fromElementUID"
                    | "toElementUID"
            ) {
                let t = n.text().unwrap().trim();
                assert!(
                    uids.contains(t),
                    "{f}: {} -> {t} unresolved",
                    n.tag_name().name()
                );
            }
        }
        let n_wings = doc.descendants().filter(|n| n.has_tag_name("wing")).count();
        let n_fus = doc
            .descendants()
            .filter(|n| n.has_tag_name("fuselage"))
            .count();
        assert_eq!(n_wings, d.airframe.surfaces.len(), "{f}");
        assert_eq!(n_fus, d.airframe.bodies.len(), "{f}");
        assert!(doc.descendants().any(|n| n.has_tag_name("wingAirfoil")));
        assert!(doc.descendants().any(|n| n.has_tag_name("reference")));
    }
}

#[test]
fn round_trip_preserves_geometry() {
    for f in FILES {
        let a = run(f).airframe;
        let xml = cpacs::cpacs(&a, "2026-01-01T00:00:00Z");
        let b = import::airframe(&xml).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(a.surfaces.len(), b.surfaces.len(), "{f}");
        assert_eq!(a.bodies.len(), b.bodies.len(), "{f}");
        for (s, t) in a.surfaces.iter().zip(&b.surfaces) {
            let w = format!("{f} {}", s.name);
            assert_eq!(s.role, t.role, "{w}");
            assert_eq!(s.symmetric, t.symmetric, "{w}");
            assert_eq!(s.vertical, t.vertical, "{w}");
            assert_eq!(s.sections.len(), t.sections.len(), "{w}");
            close(s.span(), t.span(), 1e-6, &format!("{w} span"));
            close(s.area(), t.area(), 1e-6, &format!("{w} area"));
            close(s.aspect_ratio(), t.aspect_ratio(), 1e-6, &format!("{w} AR"));
            close(s.mac().0, t.mac().0, 1e-6, &format!("{w} MAC"));
            close(
                s.incidence_deg,
                t.incidence_deg,
                1e-6,
                &format!("{w} incidence"),
            );
            for k in 0..3 {
                close(s.root_le[k], t.root_le[k], 1e-6, &format!("{w} root_le"));
            }
            for (p, q) in s.sections.iter().zip(&t.sections) {
                close(p.chord, q.chord, 1e-6, &format!("{w} chord"));
                close(p.y, q.y, 1e-6, &format!("{w} y"));
                close(p.x_le, q.x_le, 1e-6, &format!("{w} x_le"));
                close(p.z, q.z, 1e-6, &format!("{w} z"));
                close(p.twist, q.twist, 1e-6, &format!("{w} twist"));
                // airfoil is re-fitted from the outline: loose
                assert!((p.tc - q.tc).abs() < 0.004, "{w} tc {} vs {}", p.tc, q.tc);
                assert!((p.camber - q.camber).abs() < 0.004, "{w} camber");
            }
        }
        for (s, t) in a.bodies.iter().zip(&b.bodies) {
            let w = format!("{f} {}", s.name);
            assert_eq!(s.role, t.role, "{w}");
            assert_eq!(s.symmetric, t.symmetric, "{w}");
            assert_eq!(s.sections.len(), t.sections.len(), "{w}");
            close(s.length(), t.length(), 1e-6, &format!("{w} length"));
            close(s.x_start(), t.x_start(), 1e-6, &format!("{w} x0"));
            close(s.y, t.y, 1e-6, &format!("{w} y"));
            close(s.volume(), t.volume(), 2e-3, &format!("{w} volume"));
            for (p, q) in s.sections.iter().zip(&t.sections) {
                close(p.width, q.width, 1e-5, &format!("{w} width"));
                close(p.height, q.height, 1e-5, &format!("{w} height"));
                close(p.zc, q.zc, 1e-5, &format!("{w} zc"));
                close(p.n, q.n, 2e-3, &format!("{w} n"));
            }
        }
        close(
            a.extents().0,
            b.extents().0,
            1e-3,
            &format!("{f} extents length"),
        );
        assert_eq!(a.rotors.len(), b.rotors.len(), "{f} rotors");
        assert_eq!(a.gear.len(), b.gear.len(), "{f} gear");
    }
}

#[test]
fn import_reports_bad_input() {
    assert!(import::airframe("<a>").unwrap_err().contains("XML"));
    assert!(import::airframe("<x/>")
        .unwrap_err()
        .contains("not a CPACS"));
    assert!(import::airframe("<cpacs><vehicles/></cpacs>")
        .unwrap_err()
        .contains("model"));
}

#[test]
fn foreign_file_without_toolspecific_guesses_roles() {
    let a = run("fighter.toml").airframe;
    let xml = cpacs::cpacs(&a, "t");
    let a0 = xml.find("<toolspecific>").unwrap();
    let b0 = xml.find("</toolspecific>").unwrap() + "</toolspecific>".len();
    let stripped = format!("{}{}", &xml[..a0], &xml[b0..]);
    let b = import::airframe(&stripped).unwrap();
    assert!(b.surface(SurfaceRole::Wing).is_some());
    assert!(b.fuselage().is_some());
    close(
        b.surface(SurfaceRole::Wing).unwrap().span(),
        a.surface(SurfaceRole::Wing).unwrap().span(),
        1e-6,
        "span",
    );
}

#[test]
fn ui_import_text_reads_cpacs_by_name_or_root() {
    use acd_oml::import::cpacs_model::{import_text, is_cpacs_file};
    let d = run("class_trainer.toml");
    let xml = cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
    for name in ["model.cpacs", "Model.CPACS.XML", "x.xml"] {
        assert!(is_cpacs_file(name, &xml), "{name}");
        let m = import_text(name, &xml).unwrap();
        close(
            m.ref_area,
            d.airframe.surface(SurfaceRole::Wing).unwrap().area(),
            1e-6,
            name,
        );
    }
    assert!(!is_cpacs_file("plane.xml", "<airplane></airplane>"));
    assert!(import_text("a.avl", "garbage").is_err());
}

#[test]
fn import_with_mass_items_sizes_to_that_takeoff_mass() {
    use acd_oml::import::cpacs_model::import_text;
    for file in ["fighter.toml", "class_transport.toml"] {
        let d = run(file);
        let xml = cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
        let m = import_text("m.cpacs", &xml).unwrap();
        let w0 = m.total_mass_kg.expect("mass items");
        close(w0, d.airframe.total_mass(), 1e-6, "mass");
        let p = Project::from_toml(&acd_tools::import::to_project_toml(&m)).unwrap();
        let sized = acd_core::solve::solve(&p)
            .design
            .expect("feasible")
            .sized
            .w0;
        close(sized, w0, 0.02, file);
    }
}

#[test]
fn a_cpacs_file_becomes_builder_components_with_the_same_geometry() {
    use acd_oml::config::Configuration;
    for f in FILES {
        let d = run(f);
        let xml = cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
        let (m, exact) =
            acd_oml::import::cpacs_model::import_text_with_airframe("model.cpacs", &xml).unwrap();
        let af = exact.unwrap_or_else(|| panic!("{f}: no exact airframe"));
        assert!(
            m.surfaces.is_empty(),
            "the model keeps only the reference wing summary"
        );
        let cfg = Configuration::from_airframe(&af);
        let errs: Vec<_> = cfg.validate().into_iter().filter(|i| i.error).collect();
        assert!(errs.is_empty(), "{f}: {errs:?}");
        let built = cfg.to_airframe();
        assert_eq!(built.surfaces.len(), af.surfaces.len(), "{f}");
        assert_eq!(built.bodies.len(), af.bodies.len(), "{f}");
        for (a, b) in af.surfaces.iter().zip(built.surfaces.iter()) {
            close(a.area(), b.area(), 1e-6, &format!("{f} {}", a.name));
        }
        // Mass items the file carries stay in the configuration.
        assert_eq!(cfg.masses.len(), af.masses.len(), "{f}");
    }
}

#[test]
fn other_formats_have_no_separate_airframe() {
    let text = include_str!("../../acd-tools/tests/data/trainer.avl");
    let (_, exact) =
        acd_oml::import::cpacs_model::import_text_with_airframe("trainer.avl", text).unwrap();
    assert!(exact.is_none());
}
