//! The builder's lifting surfaces in the AVL deck: the deck text always, and the real AVL run
//! (compared with the lattice solver on the same surfaces) when `avl` is installed.

use acd_oml::config::{self, AirfoilSpec, Spec};
use acd_oml::export::avl::lattice_case;
use acd_oml::model::{Control, ControlKind};
use acd_tools::tool::{find_executable, path_dirs};
use acd_tools::*;
use std::sync::atomic::AtomicBool;

fn configured() -> config::Configuration {
    let mut cfg = config::starter();
    for c in &mut cfg.components {
        if let Spec::Wing(w) = &mut c.spec {
            if w.role == acd_oml::SurfaceRole::Wing {
                w.airfoil = Some(AirfoilSpec::naca("Clark Y"));
                w.controls = vec![
                    Control {
                        name: "flap".into(),
                        kind: ControlKind::Flap,
                        y0: 0.1,
                        y1: 0.55,
                        chord_frac: 0.25,
                        deflection_deg: 0.0,
                    },
                    Control {
                        name: "aileron".into(),
                        kind: ControlKind::Aileron,
                        y0: 0.6,
                        y1: 0.95,
                        chord_frac: 0.25,
                        deflection_deg: 0.0,
                    },
                ];
            }
        }
    }
    cfg
}

fn model_with(cfg: &config::Configuration) -> AircraftModel {
    let inp = ModelInputs {
        speed_ms: 60.0,
        ..Default::default()
    };
    let mut m = AircraftModel::new("Builder", 10.0, 900.0, &inp).unwrap();
    m.lattice = Some(lattice_case(&cfg.to_airframe()));
    m
}

#[test]
fn the_deck_carries_every_surface_airfoil_and_control() {
    let cfg = configured();
    let m = model_with(&cfg);
    let l = m.lattice.as_ref().unwrap();
    assert!(
        l.surfaces.len() >= 3,
        "wing, tail and fin: {}",
        l.surfaces.len()
    );
    assert!(!l.airfoil_files.is_empty(), "the Clark Y goes in as a file");
    let g = acd_tools::tools::avl::avl_geometry(&m);
    assert!(g.contains("AFILE") && g.contains("NACA"), "{g}");
    assert!(
        g.contains("CONTROL\nflap 1.0 0.7500")
            && g.contains("CONTROL\naileron 1.0 0.7500 0.0 0.0 0.0 -1.0")
    );
    // The flap and aileron stations were inserted: more sections than the planform has.
    assert!(g.matches("SECTION").count() > 6);
}

fn installed() -> bool {
    find_executable(
        acd_tools::tool_for(ToolId::Avl).executable_names(),
        None,
        &path_dirs(),
    )
    .1
    .is_some()
}

#[test]
fn avl_runs_the_builder_surfaces_and_agrees_with_the_lattice_solver() {
    if !installed() {
        return;
    }
    let cfg = configured();
    let af = cfg.to_airframe();
    let m = model_with(&cfg);
    let mut s = ToolSettings::default();
    s.config_mut(ToolId::Avl).timeout_s = 120;
    let r = run_blocking(ToolId::Avl, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let x = &r.extra;
    assert!(r
        .notes
        .iter()
        .any(|n| n.contains("lifting surfaces of the AVIDES airframe")));
    assert!(x["cm_alpha_per_rad"] < 0.0, "{x:?}");
    // Same surfaces in the vortex-lattice solver of the builder (no camber twist trick needed
    // for the slope): the lift-curve slopes agree to a few percent.
    let (surfs, _) = config::vlm_surfaces(&af);
    let sum = config::Summary::of(&af);
    let cond = acd_vlm::Condition {
        alpha_deg: 2.0,
        sref: sum.s_ref,
        cref: sum.mac_ref,
        bref: sum.b_ref,
        xref: [m.cg_stability_x(), 0.0, 0.0],
    };
    let st = acd_vlm::stability(&surfs, &cond).unwrap();
    // The neutral point and static margin are in the airframe's own axes and MAC, not the sizing
    // wing's: both solvers agree on them.
    assert!(
        (x["static_margin"] - st.static_margin).abs() < 0.06,
        "AVL margin {} vs lattice {}",
        x["static_margin"],
        st.static_margin
    );
    let (a, b) = (x["cl_alpha_per_rad"], st.cl_alpha);
    assert!((a - b).abs() / b < 0.12, "AVL {a} vs lattice {b}");
}
