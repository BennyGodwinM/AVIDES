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
