//! Rotors from rotorcraft data (`[oml.rotorcraft]`, src/rotors.rs).
use acd_core::project::Project;
use acd_core::rotorcraft::{self, VtolProject};
use acd_oml::rotors::{disc_gap, fuselage_gap, lift_wing_gap, min_rotor_gap};
use acd_oml::*;

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), rel)).unwrap()
}

fn run(layout: &str, rotorcraft: &str) -> (Design, VtolProject) {
    let p = Project::from_toml(&read(layout)).unwrap();
    let vp = VtolProject::from_toml(&read(rotorcraft)).unwrap();
    let sol = acd_core::solve::solve(&p);
    let ov = Overrides {
        rotorcraft: Some(vp.clone()),
        ..Default::default()
    };
    let inp = OmlInputs::from_solution(&p, &sol, ov).expect("feasible");
    (design(&inp), vp)
}

fn lift_cruise() -> (Design, VtolProject) {
    run(
        "examples/layout_vtol_lift_plus_cruise.toml",
        "examples-vtol/evtol_lift_cruise.toml",
    )
}

fn tiltrotor() -> (Design, VtolProject) {
    run(
        "examples/layout_vtol_tiltrotor.toml",
        "examples-vtol/tiltrotor.toml",
    )
}

fn count(d: &Design, k: RotorKind) -> usize {
    d.airframe.rotors.iter().filter(|r| r.kind == k).count()
}

#[test]
fn lift_cruise_counts_radii_and_no_overlap() {
    let (d, vp) = lift_cruise();
    let sol = rotorcraft::size(&vp).unwrap();
    assert_eq!(count(&d, RotorKind::Lift), 8);
    assert_eq!(count(&d, RotorKind::Propeller), 1);
    assert_eq!(count(&d, RotorKind::Tilting), 0);
    for r in d
        .airframe
        .rotors
        .iter()
        .filter(|r| r.kind == RotorKind::Lift)
    {
        assert!((r.radius - sol.rotor_radius_m).abs() < 1e-9);
        assert_eq!(r.axis_hover, [0.0, 0.0, 1.0]);
        assert_eq!(r.axis_cruise, [0.0, 0.0, 1.0]);
        assert!(r.pivot.is_none());
    }
    // Pairwise, brute force, in both configurations.
    let rs = &d.airframe.rotors;
    for i in 0..rs.len() {
        for j in i + 1..rs.len() {
            let g = disc_gap(
                rs[i].hub,
                rs[i].axis_hover,
                rs[i].radius,
                rs[j].hub,
                rs[j].axis_hover,
                rs[j].radius,
            );
            assert!(g > 0.0, "{} and {} overlap by {g}", rs[i].name, rs[j].name);
        }
    }
    assert!(min_rotor_gap(rs, false).unwrap().0 > 0.0);
    // Clear of the fuselage and of the wing.
    let fus = d.airframe.fuselage().unwrap().max_width() / 2.0;
    assert!(fuselage_gap(rs, fus).unwrap() > 0.0);
    assert!(lift_wing_gap(rs, &d.airframe.surfaces[0]).unwrap() > 0.0);
    // Symmetric about the centreline.
    let right = rs
        .iter()
        .filter(|r| r.kind == RotorKind::Lift && r.hub[1] > 0.0)
        .count();
    assert_eq!(right, 4);
}

#[test]
fn lift_cruise_notes_report_loading_and_spacing() {
    let (d, _) = lift_cruise();
    let n = d.report.notes.join("\n");
    assert!(n.contains("Rotors from rotorcraft data"), "{n}");
    assert!(n.contains("Disk loading"), "{n}");
    assert!(n.contains("Rotor spacing in hover configuration"), "{n}");
    assert!(n.contains("fuselage side"), "{n}");
    assert!(n.contains("wing planform"), "{n}");
    assert!(!n.contains("discs overlap"), "{n}");
    assert!(d.report.lines.iter().any(|l| l.group == "Rotors"));
}

#[test]
fn tiltrotor_axes_pivot_and_range() {
    let (d, vp) = tiltrotor();
    let sol = rotorcraft::size(&vp).unwrap();
    let c = acd_core::rotorcraft_ext::tilt_corridor(&vp, sol.gross_weight_n, 21).unwrap();
    let lo = c
        .rows
        .iter()
        .filter_map(|r| r.tilt_min_deg)
        .fold(f64::NAN, f64::min);
    let hi = c
        .rows
        .iter()
        .filter_map(|r| r.tilt_max_deg)
        .fold(f64::NAN, f64::max);
    let tilts: Vec<&Rotor> = d
        .airframe
        .rotors
        .iter()
        .filter(|r| r.kind == RotorKind::Tilting)
        .collect();
    assert_eq!(tilts.len(), 2);
    assert_eq!(count(&d, RotorKind::Lift), 0);
    for r in &tilts {
        assert_eq!(r.axis_hover, [0.0, 0.0, 1.0]);
        assert_eq!(r.axis_cruise, [1.0, 0.0, 0.0]);
        assert_eq!(r.tilt_axis, Some([0.0, 1.0, 0.0]));
        assert_eq!(r.pivot, Some(r.hub));
        let tr = r.tilt_range_deg.unwrap();
        assert!((tr[0] - lo).abs() < 1e-9 && (tr[1] - hi).abs() < 1e-9);
        assert!(tr[0] <= tr[1] && tr[1] <= 90.0 + 1e-9);
        assert!((r.radius - sol.rotor_radius_m).abs() < 1e-9);
    }
    assert!(tilts[0].hub[1] > 0.0 && tilts[1].hub[1] < 0.0);
    assert!((tilts[0].hub[1] + tilts[1].hub[1]).abs() < 1e-9);
    // Nacelles exist at the pivots and the pivot pin is meshed.
    let nac = d
        .airframe
        .bodies
        .iter()
        .filter(|b| b.role == BodyRole::Nacelle)
        .count();
    assert_eq!(nac, 2);
    let parts = mesh::airframe_parts(&d.airframe, true, false);
    assert_eq!(
        parts
            .iter()
            .filter(|p| p.name.starts_with("Tilt pivot"))
            .count(),
        2
    );
    assert!(parts
        .iter()
        .all(|p| p.mesh.v.iter().all(|v| v.iter().all(|c| c.is_finite()))));
    // Discs are clear in hover and cruise configuration.
    assert!(min_rotor_gap(&d.airframe.rotors, false).unwrap().0 > 0.0);
    assert!(min_rotor_gap(&d.airframe.rotors, true).unwrap().0 > 0.0);
    let n = d.report.notes.join("\n");
    assert!(n.contains("tilt range"), "{n}");
}

#[test]
fn quad_tilt_and_mixed_groups_do_not_overlap() {
    // Four tilt rotors and two lift rotors plus a pusher, from the tiltrotor file with edited groups.
    let mut vp = VtolProject::from_toml(&read("examples-vtol/tiltrotor.toml")).unwrap();
    vp.rotors[0].count = 4;
    let mut extra = vp.rotors[0].clone();
    extra.name = "lift".into();
    extra.count = 2;
    extra.role = rotorcraft::RotorRole::Lift;
    let mut push = vp.rotors[0].clone();
    push.name = "pusher".into();
    push.count = 3;
    push.role = rotorcraft::RotorRole::Cruise;
    vp.rotors.push(extra);
    vp.rotors.push(push);
    let p = Project::from_toml(&read("examples/layout_vtol_tiltrotor.toml")).unwrap();
    let sol = acd_core::solve::solve(&p);
    let ov = Overrides {
        rotorcraft: Some(vp),
        ..Default::default()
    };
    let d = design(&OmlInputs::from_solution(&p, &sol, ov).unwrap());
    assert_eq!(count(&d, RotorKind::Tilting), 4);
    assert_eq!(count(&d, RotorKind::Lift), 2);
    assert_eq!(count(&d, RotorKind::Propeller), 3);
    for cruise in [false, true] {
        let g = min_rotor_gap(&d.airframe.rotors, cruise).unwrap();
        assert!(g.0 > 0.0, "{cruise}: {g:?}");
    }
}

#[test]
fn without_rotorcraft_section_nothing_changes() {
    let p = Project::from_toml(&read("examples/layout_vtol_tiltrotor.toml")).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap();
    let d = design(&inp);
    assert_eq!(count(&d, RotorKind::Tilting), 2);
    assert!(d
        .airframe
        .rotors
        .iter()
        .all(|r| r.pivot.is_none() && r.tilt_range_deg.is_none()));
    assert!(!d.report.notes.join("\n").contains("rotorcraft data"));
}

#[test]
fn oml_rotorcraft_table_in_the_example_projects() {
    for (file, kind, n) in [
        (
            "examples/oml_rotorcraft_tiltrotor.toml",
            RotorKind::Tilting,
            2,
        ),
        (
            "examples/oml_rotorcraft_lift_cruise.toml",
            RotorKind::Lift,
            8,
        ),
    ] {
        let p = Project::from_toml(&read(file)).unwrap();
        let ov = Overrides::from_project(&p).unwrap();
        assert!(ov.rotorcraft.is_some(), "{file}");
        let sol = acd_core::solve::solve(&p);
        let d = design(&OmlInputs::from_solution(&p, &sol, ov).unwrap());
        assert_eq!(count(&d, kind), n, "{file}");
        assert!(min_rotor_gap(&d.airframe.rotors, false).unwrap().0 > 0.0);
    }
}
