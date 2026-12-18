//! Validation of the OpenFOAM RANS path against a published case. Takes tens of minutes, so it
//! only runs when `AVIDES_VALIDATE_OPENFOAM=1` is set and an ESI OpenFOAM install and Gmsh exist.
//!
//! Reference: NASA Turbulence Modeling Resource, "2DN00: 2D NACA 0012 Airfoil Validation Case",
//! https://tmbwg.github.io/turbmodels/naca0012_val.html (M = 0.15, Re = 6 million per chord,
//! free transition not modelled). SST results on the 897x257 grid, from
//! https://tmbwg.github.io/turbmodels/naca0012_val_sst.html: CD(alpha 0) = 0.00809 (CFL3D),
//! 0.00808 (FUN3D), 0.00809 (NTS). Experiment (tripped, Ladson NASA TM 4074, 1988) is the
//! reference the page recommends for CD at this Reynolds number.
//!
//! The AVIDES tool models a wing, not an airfoil, so the case is a rectangular NACA 0012 wing
//! of aspect ratio 10 at Re = 6 million (chord 1.72 m at M = 0.15, sea level): its zero-lift
//! drag is the 2D section drag plus a small tip contribution, and is compared with the TMR value.
use acd_tools::settings::{ModelInputs, ToolSettings};
use acd_tools::{run_blocking, AircraftModel, ToolId};
use std::sync::atomic::AtomicBool;

#[test]
fn openfoam_naca0012_wing_against_tmr() {
    if std::env::var("AVIDES_VALIDATE_OPENFOAM").is_err()
        || acd_tools::tools::openfoam::install_bin_dirs().is_empty()
    {
        return;
    }
    let ar: f64 = std::env::var("AVIDES_VALIDATE_AR")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10.0);
    let inp = ModelInputs {
        aspect_ratio: ar,
        taper: 1.0,
        sweep_le_deg: 0.0,
        thickness_ratio: 0.12,
        airfoil_naca: "0012".into(),
        speed_ms: 51.0,
        altitude_m: 0.0,
        ..Default::default()
    };
    // area = span x chord = 10 c^2 with c = 1.72 m
    let m = AircraftModel::new("NACA0012", ar * 1.72 * 1.72, 1000.0, &inp).unwrap();
    let mut s = ToolSettings::default();
    s.openfoam.timeout_s = 19000;
    s.cfd.mach = 0.15;
    s.cfd.alphas_deg = vec![0.0];
    s.cfd.farfield_chords = 8.0;
    s.cfd.boundary_layer = true;
    s.cfd.iterations = std::env::var("AVIDES_VALIDATE_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    if let Some(y) = std::env::var("AVIDES_VALIDATE_YPLUS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.target_y_plus = y;
    }
    if let Some(c) = std::env::var("AVIDES_VALIDATE_CURV")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.curvature_levels = c;
    }
    if let Some(c) = std::env::var("AVIDES_VALIDATE_LE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.le_levels = c;
    }
    if let Some(c) = std::env::var("AVIDES_VALIDATE_TE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.te_levels = c;
    }
    if let Some(c) = std::env::var("AVIDES_VALIDATE_FAR")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.farfield_chords = c;
    }
    if let Some(c) = std::env::var("AVIDES_VALIDATE_MPI")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        s.cfd.mpi_ranks = c;
    }
    s.cfd.chord_elements = std::env::var("AVIDES_VALIDATE_CE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24);
    let r = run_blocking(ToolId::Openfoam, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let cd = r.extra["cd_a0p00"];
    println!(
        "NACA0012 AR10 Re 6e6: CD {cd:.5} (TMR 2D SST 0.00809); extras {:?}",
        r.extra
    );
    // Recorded result (OpenFOAM v2512, Gmsh 4.15.2, chord_elements 12, 400 iterations, about
    // 600 000 cells, 3 500 s): CD 0.01317, 63 % above the 2D reference 0.00809 (CL 0.0004,
    // forces steady to 0.07 %). The tool over-predicts drag at this mesh size, so this test
    // guards the recorded level (and a gross regression either way), it does not claim agreement.
    if std::env::var("AVIDES_VALIDATE_YPLUS").is_ok()
        || std::env::var("AVIDES_VALIDATE_LE").is_ok()
        || std::env::var("AVIDES_VALIDATE_AR").is_ok()
    {
        return; // exploratory run: the guard below is for the default settings
    }
    assert!(cd > 0.0081 && cd < 0.0150, "CD {cd}");
    assert!(r.extra["cl_a0p00"].abs() < 0.01, "{:?}", r.extra);
}
