//! Validation of the airfoil module. Published reference values are quoted from memory of
//! Abbott and von Doenhoff, *Theory of Wing Sections* (1959), which is not in the project
//! library: they were NOT checked against the book here, so the tolerances are deliberately wide.
use acd_airfoil::design::{design, scr_sweep, DesignSpec};
use acd_airfoil::geometry::{naca, Cst};
use acd_airfoil::model::{analyse, Conditions};
use acd_airfoil::panel::PanelSolution;

fn cond(re: f64) -> Conditions {
    Conditions {
        reynolds: re,
        x_transition: 0.35,
    }
}

#[test]
fn naca4_geometry() {
    let af = naca("2412", 100, true).unwrap();
    let m = af.metrics();
    assert!((m.t_c - 0.12).abs() < 2e-3, "t/c {}", m.t_c);
    assert!((m.camber - 0.02).abs() < 1e-3);
    assert!((m.x_camber - 0.4).abs() < 0.03);
    // Closed trailing edge, Selig order (upper surface first).
    assert!(af.y[1] > 0.0 && (af.x[0] - 1.0).abs() < 1e-12 && af.y[0].abs() < 1e-9);
    assert!(naca("12", 50, true).is_err());
    assert!(naca("2012", 50, true).is_err());
}

#[test]
fn naca5_23012_geometry() {
    let af = naca("23012", 100, true).unwrap();
    let m = af.metrics();
    assert!((m.t_c - 0.12).abs() < 2e-3);
    // The 230 mean line peaks near x = 0.2 with about 1.8 % camber.
    assert!((m.camber - 0.0184).abs() < 1.5e-3, "{}", m.camber);
    assert!(naca("23112", 50, true).is_err());
}

#[test]
fn dat_roundtrip() {
    let af = naca("4415", 60, true).unwrap();
    let back = acd_airfoil::geometry::Airfoil::from_dat(&af.to_dat()).unwrap();
    assert_eq!(back.x.len(), af.x.len());
    assert!((back.metrics().t_c - af.metrics().t_c).abs() < 1e-5);
}

#[test]
fn cst_fit_reproduces_naca() {
    let af = naca("2412", 100, true).unwrap();
    let c = Cst::fit(&af, 5).unwrap();
    let (t, _) = c.max_thickness();
    assert!((t - 0.12).abs() < 1.5e-3, "{t}");
    for x in [0.05, 0.2, 0.5, 0.8] {
        assert!((c.y_upper(x) - af.surface_y(x, true)).abs() < 1.5e-3, "{x}");
        assert!(
            (c.y_lower(x) - af.surface_y(x, false)).abs() < 1.5e-3,
            "{x}"
        );
    }
    // Round nose: radius about 0.0158 for NACA 2412 (1.1019 t^2 = 0.0159).
    assert!((c.le_radius() - 0.0159).abs() < 0.004, "{}", c.le_radius());
}

#[test]
fn panel_thin_airfoil_theory() {
    // NACA 0012 inviscid: cl_alpha = 2 pi (1 + 0.77 t/c) = 6.86 /rad (Abbott, Eq. for thick sections).
    let af = naca("0012", 100, true).unwrap();
    let ps = PanelSolution::solve(&af).unwrap();
    let a = (ps.at(4.0).cl - ps.at(0.0).cl) / 4.0 * 180.0 / std::f64::consts::PI;
    assert!((a - 6.86).abs() < 0.2, "{a}");
    assert!(ps.at(0.0).cl.abs() < 1e-3);
    // Circulation lift and pressure-integrated lift agree.
    assert!((ps.at(5.0).cl - ps.cl_pressure(5.0)).abs() < 0.01);
    // Symmetric: stagnation point cp = 1 at 0 deg lies on the nose.
    let cp = ps.cp(0.0);
    assert!(cp.iter().cloned().fold(f64::MIN, f64::max) > 0.97);
}

#[test]
fn naca2412_against_published() {
    let a = analyse(&naca("2412", 100, true).unwrap(), &cond(6e6)).unwrap();
    // Abbott and von Doenhoff (recalled): alpha_L0 = -2.1 deg, cm_c/4 = -0.047, cl_alpha ~ 0.105 to
    // 0.11 /deg, cdmin ~ 0.006, cl_max ~ 1.7 (Re 6e6, smooth).
    assert!((a.alpha_l0_deg + 2.1).abs() < 0.5, "{}", a.alpha_l0_deg);
    assert!((a.cm_ac + 0.047).abs() < 0.01, "{}", a.cm_ac);
    assert!((a.cl_alpha - 0.108).abs() / 0.108 < 0.05, "{}", a.cl_alpha);
    assert!((a.cd0 - 0.006).abs() / 0.006 < 0.20, "{}", a.cd0);
    assert!((a.cl_max - 1.7).abs() / 1.7 < 0.15, "{}", a.cl_max);
}

#[test]
fn naca0012_against_published() {
    let a = analyse(&naca("0012", 100, true).unwrap(), &cond(6e6)).unwrap();
    // Recalled: cl_alpha 0.108 /deg, cdmin ~ 0.006, cl_max ~ 1.6 at Re 6e6.
    assert!(a.alpha_l0_deg.abs() < 0.05);
    assert!(a.cm_ac.abs() < 0.005);
    assert!((a.cl_alpha - 0.108).abs() / 0.108 < 0.05, "{}", a.cl_alpha);
    assert!((a.cd0 - 0.006).abs() / 0.006 < 0.20, "{}", a.cd0);
    assert!((a.cl_max - 1.6).abs() / 1.6 < 0.15, "{}", a.cl_max);
}

#[test]
fn naca23012_zero_lift_and_moment() {
    // Recalled: alpha_L0 = -1.1 deg, cm_c/4 = -0.014.
    let a = analyse(&naca("23012", 100, true).unwrap(), &cond(6e6)).unwrap();
    assert!((a.alpha_l0_deg + 1.1).abs() < 0.5, "{}", a.alpha_l0_deg);
    assert!((a.cm_ac + 0.014).abs() < 0.01, "{}", a.cm_ac);
}

#[test]
fn thickness_trends() {
    let thin = analyse(&naca("0009", 100, true).unwrap(), &cond(3e6)).unwrap();
    let thick = analyse(&naca("0018", 100, true).unwrap(), &cond(3e6)).unwrap();
    assert!(thick.cd0 > thin.cd0);
    assert!(thick.cl_alpha > thin.cl_alpha);
}

#[test]
fn design_meets_constraints() {
    let spec = DesignSpec::default();
    let d = design(&spec).unwrap();
    assert!(d.feasible, "{:?}", d.result);
    let r = &d.result;
    assert!(r.t_c >= spec.t_c_min - 5e-4 && r.t_c <= spec.t_c_max + 5e-4);
    assert!(r.cm >= spec.cm_min - 2e-3);
    assert!(r.camber <= spec.camber_max + 1e-3);
    // The design improves on the starting NACA 2412 for the composite objective, and the lift
    // constraint holds when the shape is re-analysed independently (alpha re-solved from the polar).
    assert!(r.cd_tilde < d.initial.cd_tilde);
    let af = d.airfoil("d", 100).unwrap();
    let ps = PanelSolution::solve(&af).unwrap();
    let cl = 0.91 * ps.at(r.alpha_deg).cl;
    assert!((cl - spec.cl).abs() < 0.03, "{cl}");
}

#[test]
fn design_respects_tight_moment_floor_and_reports_infeasible() {
    // A thickness the camber limit cannot carry at this cm/cl should not silently "succeed".
    let spec = DesignSpec {
        cl: 1.2,
        cm_min: -0.001,
        camber_max: 0.01,
        ..DesignSpec::default()
    };
    if let Ok(d) = design(&spec) {
        assert!(!d.feasible || d.result.cm >= spec.cm_min - 2e-3);
    }
}

#[test]
fn scr_sweep_returns_feasible_minimum() {
    let spec = DesignSpec::default();
    let (rows, best) = scr_sweep(&spec, 3).unwrap();
    assert!(!rows.is_empty());
    assert!(best.feasible);
    assert!(rows
        .iter()
        .filter(|r| r.feasible)
        .all(|r| r.cd_tilde >= best.result.cd_tilde - 1e-6));
}
