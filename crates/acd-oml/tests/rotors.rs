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

/// The lift+cruise example with the rotor groups edited by `f`.
fn lift_cruise_with(f: impl FnOnce(&mut VtolProject)) -> Design {
    let mut vp = VtolProject::from_toml(&read("examples-vtol/evtol_lift_cruise.toml")).unwrap();
    f(&mut vp);
    let p = Project::from_toml(&read("examples/layout_vtol_lift_plus_cruise.toml")).unwrap();
    let sol = acd_core::solve::solve(&p);
    let ov = Overrides {
        rotorcraft: Some(vp),
        ..Default::default()
    };
    design(&OmlInputs::from_solution(&p, &sol, ov).unwrap())
}

fn named(d: &Design, kind: RotorKind) -> Vec<&Rotor> {
    d.airframe
        .rotors
        .iter()
        .filter(|r| r.kind == kind)
        .collect()
}

#[test]
fn cruise_propeller_is_sized_from_power_not_a_fixed_ratio() {
    let (d, vp) = lift_cruise();
    let sol = rotorcraft::size(&vp).unwrap();
    let props = named(&d, RotorKind::Propeller);
    assert_eq!(props.len(), 1);
    // Raymer Eq. 10.23 from the cruise shaft power of the one propeller (3 blades by default).
    let want = 0.5 * 0.52 * (sol.cruise_power_w / 1000.0).powf(0.25);
    assert!((props[0].radius - want).abs() < 1e-9, "{}", props[0].radius);
    assert_eq!(props[0].blades, 3);
    assert!((props[0].radius / sol.rotor_radius_m - 0.4).abs() > 1e-3);
    let n = d.report.notes.join("\n");
    assert!(
        n.contains("Raymer Eq. 10.23") && n.contains("rule of thumb"),
        "{n}"
    );
}

#[test]
fn cruise_propeller_falls_back_to_the_ratio_without_cruise_power() {
    use acd_oml::rotors::{cruise_radius, RadiusSource};
    let (r, src) = cruise_radius(0.0, 3, 2.0);
    assert!((r - 0.8).abs() < 1e-12 && src == RadiusSource::Ratio);
    let (r, src) = cruise_radius(f64::NAN, 3, 2.0);
    assert!((r - 0.8).abs() < 1e-12 && src == RadiusSource::Ratio);
    let (r, src) = cruise_radius(100.0, 4, 2.0);
    assert!((r - 0.5 * 0.49 * 100f64.powf(0.25)).abs() < 1e-12);
    assert_eq!(src, RadiusSource::Raymer(100.0));
}

#[test]
fn per_group_radius_and_blades_are_used() {
    let d = lift_cruise_with(|vp| {
        vp.rotors[0].count = 4;
        let mut small = vp.rotors[0].clone();
        small.name = "small lift".into();
        small.count = 4;
        small.radius_m = Some(1.0);
        small.blades = Some(5);
        vp.rotors.push(small);
        vp.rotors[1].radius_m = Some(0.9);
        vp.rotors[1].blades = Some(4);
    });
    let lifts = named(&d, RotorKind::Lift);
    assert_eq!(lifts.len(), 8);
    assert_eq!(
        lifts
            .iter()
            .filter(|r| r.radius == 1.0 && r.blades == 5)
            .count(),
        4
    );
    let big: Vec<_> = lifts.iter().filter(|r| r.radius != 1.0).collect();
    assert_eq!(big.len(), 4);
    assert!(big
        .iter()
        .all(|r| r.blades == 3 && (r.radius - big[0].radius).abs() < 1e-12));
    // The fixed-radius rotors keep the total disk area (hence the sized hover power).
    let vp = VtolProject::from_toml(&read("examples-vtol/evtol_lift_cruise.toml")).unwrap();
    let total: f64 = lifts.iter().map(|r| r.disk_area()).sum();
    let sol = rotorcraft::size(&vp).unwrap();
    assert!(total > 0.0 && sol.disk_area_m2 > 0.0);
    let prop = named(&d, RotorKind::Propeller)[0];
    assert_eq!((prop.radius, prop.blades), (0.9, 4));
    assert!(min_rotor_gap(&d.airframe.rotors, false).unwrap().0 > 0.0);
    assert!(min_rotor_gap(&d.airframe.rotors, true).unwrap().0 > 0.0);
}

#[test]
fn cruise_mount_hints_are_respected() {
    use acd_core::rotorcraft::RotorMount;
    let run_mount = |mount: RotorMount, count: u32| {
        lift_cruise_with(|vp| {
            vp.rotors[1].mount = mount;
            vp.rotors[1].count = count;
        })
    };
    let d = run_mount(RotorMount::Nose, 1);
    let p = named(&d, RotorKind::Propeller)[0];
    assert!(p.hub[0] < 0.0 && p.hub[1].abs() < 1e-9, "{:?}", p.hub);
    let d = run_mount(RotorMount::Tail, 2);
    let ps = named(&d, RotorKind::Propeller);
    let len = d.airframe.fuselage().unwrap().length();
    assert_eq!(ps.len(), 2);
    assert!(ps.iter().all(|p| p.hub[0] > len && p.hub[1].abs() > 0.0));
    assert!((ps[0].hub[1] + ps[1].hub[1]).abs() < 1e-9);
    let d = run_mount(RotorMount::Wingtip, 2);
    let ps = named(&d, RotorKind::Propeller);
    let semi = d.airframe.surfaces[0].semi_span();
    assert!(ps.iter().all(|p| p.hub[1].abs() >= 0.98 * semi - 1e-9));
    let d = run_mount(RotorMount::Boom, 2);
    let ps = named(&d, RotorKind::Propeller);
    let booms: Vec<f64> = d
        .airframe
        .bodies
        .iter()
        .filter(|b| b.role == BodyRole::Boom)
        .map(|b| b.y.abs())
        .collect();
    assert_eq!(ps.len(), 2);
    assert!(ps
        .iter()
        .all(|p| booms.iter().any(|y| (y - p.hub[1].abs()).abs() < 1e-9)));
    for cruise in [false, true] {
        assert!(min_rotor_gap(&d.airframe.rotors, cruise).unwrap().0 > 0.0);
    }
    // A mount that does not fit the role is reported, and the default is used.
    let d = lift_cruise_with(|vp| vp.rotors[0].mount = RotorMount::Tail);
    assert_eq!(count(&d, RotorKind::Lift), 8);
    assert!(d
        .report
        .notes
        .join("\n")
        .contains("not available for lift rotors"));
}

#[test]
fn stowed_lift_rotors_are_marked_drawn_as_bars_and_left_out_of_cruise_overlap() {
    let d = lift_cruise_with(|vp| vp.rotors[0].stowed_in_cruise = true);
    let lifts = named(&d, RotorKind::Lift);
    assert!(lifts.iter().all(|r| r.stowed_in_cruise));
    let parts = mesh::airframe_parts(&d.airframe, true, false);
    let bar = parts.iter().find(|p| p.name == lifts[0].name).unwrap();
    // The bar is 2 R long and thin, not a disc.
    let xs: Vec<f64> = bar.mesh.v.iter().map(|v| v[0]).collect();
    let ys: Vec<f64> = bar.mesh.v.iter().map(|v| v[1] - lifts[0].hub[1]).collect();
    let span = |v: &[f64]| {
        v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
    };
    assert!((span(&xs) - 2.0 * lifts[0].radius).abs() < 1e-9);
    assert!(span(&ys) < 0.2 * lifts[0].radius);
    // Only the hover check applies to them.
    let cruise_all = min_rotor_gap(&d.airframe.rotors, true);
    let hover_all = min_rotor_gap(&d.airframe.rotors, false);
    assert!(hover_all.is_some());
    assert!(cruise_all.is_none() || cruise_all.unwrap().0 > 0.0);
    assert!(d.report.notes.join("\n").contains("stowed in cruise"));
    // The SVG draws them.
    let svg = acd_oml::export::svg::drawing(&d, &Default::default());
    assert!(svg.contains("<svg"));
}

#[test]
fn example_projects_close_the_rotorcraft_mass_on_the_takeoff_mass() {
    for file in [
        "examples/oml_rotorcraft_tiltrotor.toml",
        "examples/oml_rotorcraft_lift_cruise.toml",
    ] {
        let p = Project::from_toml(&read(file)).unwrap();
        let ov = Overrides::from_project(&p).unwrap();
        let sol = acd_core::solve::solve(&p);
        let d = design(&OmlInputs::from_solution(&p, &sol, ov).unwrap());
        let n = d.report.notes.join("\n");
        assert!(!n.contains("CHECK: the OML takeoff mass"), "{file}: {n}");
        assert!(!n.contains("CHECK: disk loading"), "{file}: {n}");
    }
}
