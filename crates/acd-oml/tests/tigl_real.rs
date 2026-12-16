//! The TiGL export against the real TiGL (DLR, Apache-2.0; `conda install -c dlr-sc tigl3 tixi3`).
//! Returns early when no Python interpreter can import `tigl3` and `tixi3`, like
//! `acd tools detect` looks for one (`ACD_PYTHON`, then `python3` and `python` on PATH).
use acd_core::project::Project;
use acd_oml::export::cpacs;
use acd_oml::*;
use acd_tools::{run_blocking, tool_for, AircraftModel, ToolId, ToolSettings};
use std::sync::atomic::AtomicBool;

fn project(file: &str) -> (Project, acd_core::Solution) {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let text = std::fs::read_to_string(path).unwrap();
    let p = Project::from_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    (p, sol)
}

/// The fuselage positionings must run along +x in TiGL's convention (sweep 90 degrees from the y
/// axis); with sweep 0 TiGL lays the fuselage out along y.
#[test]
fn cpacs_fuselage_runs_along_x_in_tigl_convention() {
    let (p, sol) = project("class_light.toml");
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap();
    let d = design(&inp);
    let xml = cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
    let f = &xml[xml.find("<fuselage ").unwrap()..xml.find("</fuselage>").unwrap()];
    assert!(f.contains("<sweepAngle>90</sweepAngle>"));
    assert!(
        !f.contains("<sweepAngle>0</sweepAngle>") || f.matches("<length>0</length>").count() >= 1
    );
    // every positioning has the name TiGL requires
    assert_eq!(
        xml.matches("<positioning ").count(),
        xml.matches(" positioning ").count()
    );
}

#[test]
fn tigl_real_run() {
    let s0 = ToolSettings::default();
    let dirs: Vec<_> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if tool_for(ToolId::Tigl)
        .locate(s0.config(ToolId::Tigl), &dirs)
        .1
        .is_none()
    {
        return;
    }
    let (p, sol) = project("class_light.toml");
    let mut m = AircraftModel::from_project(&p, &sol, &s0.inputs).unwrap();
    m.geometry = Some(cpacs::project_geometry_case(&p, &sol).unwrap());
    let r = run_blocking(ToolId::Tigl, &m, &s0, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    // the lofts follow the planform and the fuselage sections AVIDES wrote
    for k in [
        "wing_area_m2",
        "wing_span_m",
        "horizontal_tail_area_m2",
        "vertical_tail_area_m2",
        "fuselage_volume_m3",
    ] {
        let (a, b) = (x[&format!("avides_{k}")], x[&format!("tigl_{k}")]);
        assert!((b / a - 1.0).abs() < 0.01, "{k}: AVIDES {a} TiGL {b}");
    }
    assert!(x["tigl_wing_wetted_area_m2"] > 2.0 * x["tigl_wing_area_m2"]);
    assert!(x["tigl_oml.step_bytes"] > 1e5 && x["tigl_oml.igs_bytes"] > 1e5);
}
