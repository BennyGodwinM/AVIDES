//! The FLOWUnsteady rotor-on-wing case: geometry read from a laid-out tiltrotor.
use acd_core::project::Project;
use acd_oml::export::flowunsteady::project_flowu_case;

fn project(file: &str) -> (Project, acd_core::Solution) {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    (p, sol)
}

#[test]
fn tiltrotor_case_has_two_symmetric_wingtip_rotors() {
    let (p, sol) = project("oml_rotorcraft_tiltrotor.toml");
    let c = project_flowu_case(&p, &sol).unwrap();
    assert_eq!(c.rotors.len(), 2);
    // radius and blade count of the rotorcraft group, left and right of the wing
    for r in &c.rotors {
        assert_eq!(r.blades, 3);
        assert!(r.radius_m > 1.0 && r.radius_m < 6.0, "{}", r.radius_m);
        assert!(r.spanpos.abs() > 0.5 && r.spanpos.abs() <= 1.02);
        // hover tip speed 230 m/s of the group over the radius
        let rpm = r.rpm.unwrap();
        assert!((rpm * 2.0 * std::f64::consts::PI / 60.0 * r.radius_m - 230.0).abs() < 1e-6);
    }
    assert!((c.rotors[0].spanpos + c.rotors[1].spanpos).abs() < 1e-9);
    assert!(c.rotors[0].spanpos < 0.0);
    let area = 0.5 * (c.root_chord_m + c.tip_chord_m) * c.wing_span_m;
    assert!((area / c.wing_area_m2 - 1.0).abs() < 1e-6);
}

#[test]
fn project_without_wing_mounted_rotors_is_refused() {
    let (p, sol) = project("layout_vtol_tiltrotor.toml");
    // no [oml.rotorcraft]: the class tables give no rotor on the wing, or no tip speed
    match project_flowu_case(&p, &sol) {
        Err(e) => assert!(e.contains("rotor"), "{e}"),
        Ok(c) => assert!(c.rotors.iter().all(|r| r.rpm.is_none())),
    }
}
