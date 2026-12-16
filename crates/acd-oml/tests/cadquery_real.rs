//! The CadQuery export against the real CadQuery (Apache-2.0; `pip install cadquery`, which brings
//! OpenCASCADE). Returns early when no Python interpreter can import `cadquery`, like
//! `acd tools detect` looks for one (`ACD_PYTHON`, then `python3` and `python` on PATH).
use acd_core::project::Project;
use acd_oml::export::cadquery;
use acd_tools::{run_blocking, tool_for, AircraftModel, ToolId, ToolSettings};
use std::sync::atomic::AtomicBool;

fn project(file: &str) -> (Project, acd_core::Solution) {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let text = std::fs::read_to_string(path).unwrap();
    let p = Project::from_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    (p, sol)
}

/// A symmetric wing without cant is one loft through both tips (no seam at the root); the
/// outlines are closed at the trailing edge and in order, 2n + 1 points each.
#[test]
fn cad_case_lofts_a_symmetric_wing_in_one_piece() {
    let (p, sol) = project("class_light.toml");
    let c = cadquery::project_cad_case(&p, &sol).unwrap();
    let wing = &c.surfaces[0];
    assert!(wing.symmetric && !wing.cant);
    assert_eq!(wing.lofts.len(), 1);
    let loft = &wing.lofts[0];
    // tip, ..., root, ..., tip: y runs monotonically from -semi-span to +semi-span
    let y = |o: &Vec<[f64; 3]>| o.iter().map(|q| q[1]).sum::<f64>() / o.len() as f64;
    assert!(loft.windows(2).all(|w| y(&w[0]) < y(&w[1])));
    assert!((y(&loft[0]) + y(loft.last().unwrap())).abs() < 1e-6);
    for o in loft {
        assert_eq!(o.len() % 2, 1);
        let (a, b) = (o[0], o[o.len() - 1]);
        assert!(
            (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9),
            "open trailing edge"
        );
    }
    // the section extents are the airframe's, without rotors and gear
    assert!((c.extents_m[1] - wing.span_m).abs() < 1e-6);
}

#[test]
fn cadquery_real_run() {
    let s0 = ToolSettings::default();
    let dirs: Vec<_> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if tool_for(ToolId::Cadquery)
        .locate(s0.config(ToolId::Cadquery), &dirs)
        .1
        .is_none()
    {
        return;
    }
    let (p, sol) = project("class_light.toml");
    let mut m = AircraftModel::from_project(&p, &sol, &s0.inputs).unwrap();
    m.cad = Some(cadquery::project_cad_case(&p, &sol).unwrap());
    let r = run_blocking(ToolId::Cadquery, &m, &s0, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    for k in [
        "wing_area_m2",
        "wing_span_m",
        "horizontal_tail_area_m2",
        "vertical_tail_area_m2",
        "fuselage_volume_m3",
        "fuselage_length_m",
    ] {
        let (a, b) = (x[&format!("avides_{k}")], x[&format!("cadquery_{k}")]);
        assert!((b / a - 1.0).abs() < 0.01, "{k}: AVIDES {a} CadQuery {b}");
    }
    // one watertight solid whose volume is less than the sum of the parts (they overlap)
    assert_eq!(x["union_single_valid_solid"], 1.0);
    assert!(x["cadquery_union_volume_m3"] < x["cadquery_union_component_volume_sum_m3"]);
    assert!(x["cadquery_oml.step_bytes"] > 1e4 && x["cadquery_oml.stl_bytes"] > 1e4);
}
