use acd_core::project::Project;
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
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
        "layout_box_wing.toml",
        "layout_joined_wing.toml",
        "layout_blended_wing_body.toml",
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
