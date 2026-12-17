//! Runs the real AVL and XFOIL when they are installed (on PATH); otherwise each test returns
//! early. CI does not install them, a developer machine can (`acd tools` shows detection).

use acd_tools::tool::{find_executable, path_dirs};
use acd_tools::*;
use std::sync::atomic::AtomicBool;

fn model() -> AircraftModel {
    let inp = ModelInputs {
        sweep_le_deg: 5.0,
        airfoil_naca: "2412".into(),
        speed_ms: 70.0,
        ..Default::default()
    };
    AircraftModel::new("Real", 16.0, 1100.0, &inp).unwrap()
}

fn installed(id: ToolId) -> bool {
    find_executable(tool_for(id).executable_names(), None, &path_dirs())
        .1
        .is_some()
}

fn run(id: ToolId) -> ToolResult {
    let mut s = ToolSettings::default();
    s.config_mut(id).timeout_s = 120;
    s.airfoil.alpha_end_deg = 18.0;
    run_blocking(id, &model(), &s, &AtomicBool::new(false), |_| {}).unwrap()
}

#[test]
fn avl_real_run() {
    if !installed(ToolId::Avl) {
        return;
    }
    let r = run(ToolId::Avl);
    let x = &r.extra;
    // a conventional tail-aft layout must be statically stable and weathercock-stable
    assert!(x["cm_alpha_per_rad"] < 0.0, "{x:?}");
    assert!(
        x["cn_beta_per_rad"] > 0.0 && x["cl_beta_per_rad"] < 0.0,
        "{x:?}"
    );
    assert!(
        x["static_margin"] > 0.0 && x["static_margin"] < 1.0,
        "{x:?}"
    );
    assert!((4.0..7.0).contains(&x["cl_alpha_per_rad"]), "{x:?}");
    assert!(x["cm_q"] < 0.0 && x["cl_p"] < 0.0);
}

#[test]
fn xfoil_real_run() {
    if !installed(ToolId::Xfoil) {
        return;
    }
    let r = run(ToolId::Xfoil);
    let x = &r.extra;
    assert!((1.3..2.0).contains(&x["cl_max"]), "{x:?}");
    assert!((0.09..0.13).contains(&x["cl_alpha_per_deg"]), "{x:?}");
    assert!((-3.0..-1.0).contains(&x["alpha_zero_lift_deg"]), "{x:?}");
    assert!(x["cd_min"] > 0.003 && x["cd_min"] < 0.012);
}

/// The design-level estimate in acd-core and AVL agree on the neutral point of the same
/// wing-plus-tails geometry (fuselage term off, since the AVL model has no fuselage).
#[test]
fn avl_matches_the_design_level_neutral_point() {
    if !installed(ToolId::Avl) {
        return;
    }
    let (ar, taper) = (8.0, 0.6);
    let inp = ModelInputs {
        aspect_ratio: ar,
        taper,
        sweep_le_deg: 0.0,
        speed_ms: 60.0,
        cg_frac_mac: 0.25,
        tail_arm_span_frac: 0.5,
        htail_volume: 0.7,
        vtail_volume: 0.04,
        ..Default::default()
    };
    let m = AircraftModel::new("Cross", 16.0, 1100.0, &inp).unwrap();
    let r = {
        let s = ToolSettings::default();
        run_blocking(ToolId::Avl, &m, &s, &AtomicBool::new(false), |_| {}).unwrap()
    };
    let xnp_avl = (r.extra["neutral_point_x_m"] - m.x_mac_le()) / m.mac;
    // quarter-chord sweep of a wing with straight leading edge
    let tan_c4 = -0.25 * (m.root_chord - m.tip_chord) / (m.span / 2.0);
    let st = acd_core::stability::StabilityInputs {
        aspect_ratio: ar,
        taper,
        sweep_quarter_deg: tan_c4.atan().to_degrees(),
        mach: 0.18,
        htail_volume: 0.7,
        vtail_volume: 0.04,
        fuselage_length_m: m.span,
        fuselage_diameter_m: 1e-6,
        tail_arm_fuselage_frac: 0.5,
        tail_efficiency: 1.0,
        tail_sweep_quarter_deg: 0.0,
        ..Default::default()
    };
    let rep = acd_core::stability::analyse(&st, m.area).unwrap();
    assert!(
        (rep.neutral_point_mac - xnp_avl).abs() < 0.04,
        "design-level {:.3} vs AVL {:.3} (fractions of MAC)",
        rep.neutral_point_mac,
        xnp_avl
    );
}

/// Runs the real Aviary (`pip install aviary`, found like `acd tools detect` does) on the
/// class_transport preset sized by AVIDES; returns early when no interpreter can import it.
#[test]
fn aviary_real_run() {
    let s0 = ToolSettings::default();
    let t = tool_for(ToolId::Aviary);
    if t.locate(s0.config(ToolId::Aviary), &path_dirs())
        .1
        .is_none()
    {
        return;
    }
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/class_transport.toml"),
    )
    .unwrap()
        + "\n[tools.inputs]\naspect_ratio = 9.0\ntaper = 0.28\nsweep_le_deg = 32.0\n[tools.aviary]\ntimeout_s = 900\n";
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = ToolSettings::from_project_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    let m = AircraftModel::from_project(&p, &sol, &s.inputs).unwrap();
    let r = run_blocking(ToolId::Aviary, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    assert!(
        !r.notes.iter().any(|n| n.contains("did NOT converge")),
        "{x:?} {:?}",
        r.notes
    );
    assert!((x["aviary_range_nmi"] - 2_500.0).abs() < 25.0, "{x:?}");
    assert!(
        (40_000.0..150_000.0).contains(&x["aviary_gross_mass_kg"]),
        "{x:?}"
    );
    assert!(x["aviary_fuel_burn_kg"] > 0.0 && x["aviary_block_time_min"] > 200.0);
}

/// Runs the real Aviary turboprop mission (shipped `large_turboprop_freighter`, IPOPT through
/// pyOptSparse) on examples/class_patrol_aviary.toml; returns early when no interpreter can import
/// `aviary`, or when that interpreter has no pyOptSparse with IPOPT. Whether Aviary's optimizer
/// converges is not asserted (the shipped mission is sensitive to the wing, payload and speed, see
/// docs/external-tools/index.md); what is asserted is that the run produced every number, the
/// comparison file and an honest note: the "did NOT converge" note appears exactly when the
/// result says so.
#[test]
fn aviary_prop_real_run() {
    let s0 = ToolSettings::default();
    let t = tool_for(ToolId::Aviary);
    let Some(py) = t.locate(s0.config(ToolId::Aviary), &path_dirs()).1 else {
        return;
    };
    let ipopt = std::process::Command::new(&py)
        .args(["-c", "from pyoptsparse import OPT; OPT('IPOPT')"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !ipopt {
        return;
    }
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/class_patrol_aviary.toml"),
    )
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = ToolSettings::from_project_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    let mut m = AircraftModel::from_project(&p, &sol, &s.inputs).unwrap();
    m.attach_propeller(&s).unwrap();
    let r = run_blocking(ToolId::Aviary, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    for k in [
        "gross_mass_kg",
        "empty_mass_kg",
        "fuel_burn_kg",
        "range_nmi",
        "block_time_min",
    ] {
        assert!(x[&format!("aviary_{k}")] > 0.0, "{k}: {x:?}");
        assert!(x[&format!("avides_{k}")] > 0.0, "{k}: {x:?}");
    }
    let csv = std::fs::read_to_string(r.workdir.join("aviary_comparison.csv")).unwrap();
    let converged = csv.contains(",true,");
    assert_eq!(
        converged,
        !r.notes.iter().any(|n| n.contains("did NOT converge")),
        "{:?}",
        r.notes
    );
    if converged {
        assert!((x["aviary_range_nmi"] - 2_020.0).abs() < 25.0, "{x:?}");
    }
}

/// Runs the real pyNastran (`pip install pyNastran`, found like `acd tools detect` does) on the
/// deck the MYSTRAN tool writes for the class_transport preset; returns early when no
/// interpreter can import it.
#[test]
fn pynastran_real_run() {
    let s0 = ToolSettings::default();
    let t = tool_for(ToolId::Pynastran);
    if t.locate(s0.config(ToolId::Pynastran), &path_dirs())
        .1
        .is_none()
    {
        return;
    }
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/class_transport.toml"),
    )
    .unwrap()
        + "\n[tools.inputs]\naspect_ratio = 9.0\ntaper = 0.28\nsweep_le_deg = 32.0\n";
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = ToolSettings::from_project_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    let m = AircraftModel::from_project(&p, &sol, &s.inputs).unwrap();
    let r = run_blocking(ToolId::Pynastran, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.extra["checks_failed"], 0.0, "{:?}", r.notes);
    assert_eq!(r.extra["cards_grid"], (m.stations().len()) as f64);
}

/// Runs the real CCBlade (`pip install wisdem`, found like `acd tools detect` does) on the
/// propeller of examples/class_light_ccblade.toml; returns early when no interpreter can import
/// `wisdem.ccblade`. The blade is a fixed design and the same solver family, so CCBlade must agree
/// with the AVIDES forward-flight points to within a few percent.
#[test]
fn ccblade_real_run() {
    let s0 = ToolSettings::default();
    let t = tool_for(ToolId::Ccblade);
    if t.locate(s0.config(ToolId::Ccblade), &path_dirs())
        .1
        .is_none()
    {
        return;
    }
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/class_light_ccblade.toml"),
    )
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = ToolSettings::from_project_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    let mut m = AircraftModel::from_project(&p, &sol, &s.inputs).unwrap();
    m.attach_propeller(&s).unwrap();
    let r = run_blocking(ToolId::Ccblade, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    // CCBlade has no rotation correction, so it must agree with AVIDES switched to the same
    // physics at every point including the static one (the Du-Selig augmentation adds +37 percent
    // thrust there; see docs/external-tools/index.md).
    for pt in ["design", "takeoff", "climb", "static"] {
        for q in ["thrust_n", "power_w"] {
            let (a, b) = (
                x[&format!("avides_plain_{pt}_{q}")],
                x[&format!("ccblade_{pt}_{q}")],
            );
            assert!(
                (b / a - 1.0).abs() < 0.05,
                "{pt} {q}: AVIDES without augmentation {a} CCBlade {b}"
            );
        }
    }
    for pt in ["design", "takeoff", "climb"] {
        for q in ["thrust_n", "power_w", "eta"] {
            let (a, b) = (
                x[&format!("avides_{pt}_{q}")],
                x[&format!("ccblade_{pt}_{q}")],
            );
            assert!(
                (b / a - 1.0).abs() < 0.06,
                "{pt} {q}: AVIDES {a} CCBlade {b}"
            );
        }
    }
}

#[test]
fn openfoam_real_run() {
    // Needs an ESI OpenFOAM package install (the Ubuntu 24.04 `openfoam` 1912 package cannot run
    // function objects) and Gmsh; skipped otherwise. A coarse mesh: screening numbers only.
    if acd_tools::tools::openfoam::install_bin_dirs().is_empty()
        || find_executable(&["gmsh"], None, &path_dirs()).1.is_none()
    {
        return;
    }
    let mut s = ToolSettings::default();
    s.openfoam.timeout_s = 1500;
    s.cfd.alphas_deg = vec![0.0, 4.0];
    s.cfd.chord_elements = 6;
    s.cfd.farfield_chords = 4.0;
    s.cfd.iterations = 120;
    let r = run_blocking(
        ToolId::Openfoam,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let x = &r.extra;
    assert!(x["cl_a4p00"] > x["cl_a0p00"] + 0.1, "{x:?}");
    assert!(
        x["cl_alpha_per_deg"] > 0.04 && x["cl_alpha_per_deg"] < 0.13,
        "{x:?}"
    );
    assert!(x["cd_a0p00"] > 0.0 && x["y_plus_avg"] > 0.0, "{x:?}");
}

#[test]
fn openfoam_layered_real_run() {
    // snappyHexMesh prism layers: needs the same ESI install and Gmsh as above; skipped otherwise.
    if acd_tools::tools::openfoam::install_bin_dirs().is_empty()
        || find_executable(&["gmsh"], None, &path_dirs()).1.is_none()
    {
        return;
    }
    let mut s = ToolSettings::default();
    s.openfoam.timeout_s = 3000;
    s.cfd.alphas_deg = vec![0.0, 4.0];
    s.cfd.chord_elements = 12;
    s.cfd.curvature_levels = 0; // keeps the mesh near 50 000 cells so the test takes minutes
    s.cfd.farfield_chords = 5.0;
    s.cfd.iterations = 200;
    s.cfd.boundary_layer = true;
    let r = run_blocking(
        ToolId::Openfoam,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let x = &r.extra;
    assert!(x["layer_coverage_pct"] > 50.0, "{x:?}");
    assert!(x["cl_a4p00"] > x["cl_a0p00"] + 0.1, "{x:?}");
    assert!(
        x["y_plus_median"] > 10.0 && x["y_plus_median"] < 150.0,
        "{x:?}"
    );
}

/// Runs the real RCAIDE (`pip install RCAIDE_LEADS`, found like `acd tools detect` does) on the
/// class_transport_rcaide example; returns early when no interpreter can import it. Takes about
/// six minutes.
#[test]
fn rcaide_real_run() {
    let s0 = ToolSettings::default();
    let t = tool_for(ToolId::Rcaide);
    if t.locate(s0.config(ToolId::Rcaide), &path_dirs())
        .1
        .is_none()
    {
        return;
    }
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/class_transport_rcaide.toml"),
    )
    .unwrap();
    let p = acd_core::Project::from_toml(&text).unwrap();
    let s = ToolSettings::from_project_toml(&text).unwrap();
    let sol = acd_core::solve(&p);
    let m = AircraftModel::from_project(&p, &sol, &s.inputs).unwrap();
    let r = run_blocking(ToolId::Rcaide, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    assert!(
        !r.notes.iter().any(|n| n.contains("did NOT converge")),
        "{x:?} {:?}",
        r.notes
    );
    assert!((x["rcaide_range_nmi"] - 2_500.0).abs() < 25.0, "{x:?}");
    assert!(x["rcaide_fuel_burn_kg"] > 0.0 && x["rcaide_block_time_min"] > 200.0);
    assert!((5.0..30.0).contains(&x["rcaide_cruise_ld"]), "{x:?}");
}

/// The generated FLOWUnsteady skeleton must be valid Julia syntax (placeholders are strings, not
/// bare markers). Needs only `julia`, not FLOWUnsteady; returns early when julia is not on PATH.
#[test]
fn flowunsteady_skeleton_parses_in_real_julia() {
    use acd_tools::tools::flowunsteady::{FlowuCase, FlowuRotor};
    let Some(julia) = find_executable(&["julia", "julia.exe"], None, &path_dirs()).1 else {
        return;
    };
    for transition in [false, true] {
        let mut m = model();
        m.flowunsteady = Some(FlowuCase {
            transition,
            wing_span_m: 12.0,
            wing_area_m2: 16.0,
            root_chord_m: 1.6,
            tip_chord_m: 1.0,
            rotors: vec![FlowuRotor {
                name: "r".into(),
                radius_m: 1.0,
                blades: 3,
                spanpos: 0.5,
                xpos: -0.5,
                zpos: 0.0,
                rpm: None,
                tip_speed_ms: None,
            }],
            ..Default::default()
        });
        let deck = tool_for(ToolId::Flowunsteady)
            .build_deck(&m, &ToolConfig::default())
            .unwrap();
        let dir = std::env::temp_dir().join(format!(
            "acd-flowu-parse-{}-{transition}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("case.jl");
        std::fs::write(&file, &deck.files[0].1).unwrap();
        let out = std::process::Command::new(&julia)
        .args(["--startup-file=no", "-e"])
        .arg("ex = Meta.parseall(read(ARGS[1], String)); bad = [e for e in ex.args if e isa Expr && e.head in (:error, :incomplete)]; isempty(bad) || (println(first(bad)); exit(1))")
        .arg(&file)
        .output()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
