//! The builder's wing in the SU2 and OpenFOAM Gmsh scripts, and (when `gmsh` is installed) a real
//! surface-plus-volume mesh of it.

use acd_oml::config::{self, AirfoilSpec, Spec};
use acd_oml::export::cfd::apply_builder_wing;
use acd_tools::tools::{openfoam, su2};
use acd_tools::*;

fn model() -> AircraftModel {
    let mut cfg = config::starter();
    for c in &mut cfg.components {
        if let Spec::Wing(w) = &mut c.spec {
            if w.role == acd_oml::SurfaceRole::Wing {
                w.airfoil = Some(AirfoilSpec::naca("Clark Y"));
            }
        }
    }
    let af = cfg.to_airframe();
    let mut m = AircraftModel::new(
        "Builder",
        10.0,
        900.0,
        &ModelInputs {
            speed_ms: 60.0,
            ..Default::default()
        },
    )
    .unwrap();
    apply_builder_wing(&mut m, &af).unwrap();
    m
}

#[test]
fn both_scripts_loft_the_builder_sections() {
    let m = model();
    let loft = m.wing_loft.as_ref().expect("loft");
    assert!(loft.half.len() >= 2);
    let cfd = CfdOptions::default();
    let su = su2::geo_script(&m, &cfd);
    assert!(su.contains("ThruSections"), "{su}");
    let of = openfoam::wing_stl_geo(&m, &cfd);
    assert!(of.contains("ThruSections"));
    // The Clark Y point at the root leading edge region shows in the script.
    let p = loft.half[0].upper[0];
    assert!(su.contains(&format!("{:.6}", p[0])) || su.contains(&format!("{:.5}", p[0])));
}

#[test]
fn gmsh_meshes_the_su2_geometry() {
    let (_, Some(g)) =
        acd_tools::tool::find_executable(&["gmsh"], None, &acd_tools::tool::path_dirs())
    else {
        eprintln!("gmsh not installed: skipped");
        return;
    };
    let m = model();
    let cfd = CfdOptions {
        chord_elements: 10,
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("cfdwing{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("wing.geo"), su2::geo_script(&m, &cfd)).unwrap();
    let out = std::process::Command::new(g)
        .current_dir(&dir)
        .args([
            "-3", "wing.geo", "-o", "wing.su2", "-format", "su2", "-v", "1",
        ])
        .output()
        .unwrap();
    let ok = out.status.success() && dir.join("wing.su2").exists();
    let txt =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "gmsh failed: {txt}");
}
