//! Link between the vertical-lift sizing and the OML (outer mold line) rotor data.
//!
//! There is one set of rotor fields: `[oml.rotorcraft]` in a project file is a [`VtolProject`] (the format
//! of `acd vtol`), and the OML reads its counts, roles (a `tilt` group gets the tilt pivots), radii, blade
//! counts, mounts and `stowed_in_cruise` from it. [`from_project_toml`] lifts that table out of a project
//! file so `acd vtol --oml project.toml` sizes exactly what the OML draws, and [`check`] lists where the
//! project and the sized rotors disagree. Nothing is copied: a radius given in the table is used by
//! `rotorcraft::size` as it is, and the groups without one share the rest of the disk area.

use crate::rotorcraft::{RotorRole, VtolError, VtolProject, VtolSolution};

/// Relative difference above which a radius or disk loading is reported.
const TOL: f64 = 0.05;

/// The `[oml.rotorcraft]` table of a project file as a `VtolProject`, with the project's own
/// `[layout] disk_loading` (N/m2) when it has one.
pub fn from_project_toml(text: &str) -> Result<(VtolProject, Option<f64>), VtolError> {
    let v: toml::Value = toml::from_str(text)?;
    let table = v
        .get("oml")
        .and_then(|o| o.get("rotorcraft"))
        .ok_or_else(|| VtolError::Invalid("the project has no [oml.rotorcraft] table".into()))?;
    let layout_dl = v
        .get("layout")
        .and_then(|l| l.get("disk_loading"))
        .and_then(|d| d.as_float().or_else(|| d.as_integer().map(|i| i as f64)));
    let p = VtolProject::from_toml(
        &toml::to_string(table).map_err(|e| VtolError::Invalid(e.to_string()))?,
    )?;
    Ok((p, layout_dl))
}

/// Mismatches between the OML rotor data and the sized rotors, as report lines (empty when consistent).
pub fn check(p: &VtolProject, s: &VtolSolution, layout_disk_loading: Option<f64>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(dl) = layout_disk_loading {
        if (dl - p.disk_loading).abs() > 0.01 * p.disk_loading {
            out.push(format!(
                "[layout] disk_loading {dl:.0} N/m2 differs from [oml.rotorcraft] disk_loading {:.0} N/m2; the OML rotors use the latter",
                p.disk_loading
            ));
        }
    }
    for g in &p.rotors {
        if g.role == RotorRole::Cruise {
            continue;
        }
        if let (Some(r), true) = (g.radius_m, s.rotor_radius_m > 0.0) {
            let d = (r - s.rotor_radius_m) / s.rotor_radius_m;
            if d.abs() > TOL {
                out.push(format!(
                    "group '{}': radius_m {r:.2} m is {:+.0} % from the equal-radius lifting rotor {:.2} m at disk loading {:.0} N/m2; the other lifting groups get {:.2} m",
                    g.name,
                    100.0 * d,
                    s.rotor_radius_m,
                    p.disk_loading,
                    s.groups
                        .iter()
                        .zip(&p.rotors)
                        .find(|(_, q)| q.role != RotorRole::Cruise && q.radius_m.is_none())
                        .and_then(|(z, _)| z.radius_m)
                        .unwrap_or(r)
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with both `[layout]` (disk loading 500) and `[oml.rotorcraft]` (disk loading 600).
    const BOTH: &str = include_str!("../../../examples/oml_rotorcraft_tiltrotor.toml");

    #[test]
    fn reads_the_oml_table_and_flags_layout_disk_loading() {
        let (p, dl) = from_project_toml(BOTH).unwrap();
        assert_eq!(p.rotors[0].role, RotorRole::Tilt);
        assert_eq!(p.rotors[0].blades, Some(3));
        assert_eq!(dl, Some(500.0));
        let s = crate::rotorcraft::size(&p).unwrap();
        let m = check(&p, &s, dl);
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(m[0].contains("[layout] disk_loading"));
        assert!(check(&p, &s, Some(600.0)).is_empty());
    }

    #[test]
    fn given_radius_far_from_the_sized_one_is_reported() {
        let (p, _) = from_project_toml(BOTH).unwrap();
        let r0 = crate::rotorcraft::size(&p).unwrap().rotor_radius_m;
        let mut p2 = p.clone();
        p2.rotors[0].radius_m = Some(r0);
        let s = crate::rotorcraft::size(&p2).unwrap();
        assert!(check(&p2, &s, None).is_empty());
        // A second, free group makes the fixed radius differ from the shared one.
        let mut p4 = p.clone();
        p4.rotors[0].radius_m = Some(0.5 * r0);
        let mut g = p4.rotors[0].clone();
        g.name = "aft".into();
        g.radius_m = None;
        p4.rotors.push(g);
        let s4 = crate::rotorcraft::size(&p4).unwrap();
        let m = check(&p4, &s4, None);
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(m[0].contains("proprotor"));
    }

    #[test]
    fn missing_table_is_an_error() {
        assert!(from_project_toml("name = \"x\"\n").is_err());
    }
}
