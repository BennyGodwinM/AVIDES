//! The lifting surfaces of an airframe for the AVL deck (`acd_tools::tools::avl::LatticeCase`):
//! every station of every surface in aircraft axes, the real airfoil of each station (a NACA
//! 4-digit code, or a coordinate file for library, file and blended sections) and the hinged
//! control surfaces. Surfaces AVL cannot take (yawed ones) are left out and listed.

use crate::model::{Airframe, ControlKind};
use acd_tools::tools::avl::{
    LatticeAirfoil, LatticeCase, LatticeControl, LatticeSection, LatticeSurface,
};

fn naca_code(tc: f64, camber: f64, pos: f64) -> String {
    format!(
        "{}{}{:02}",
        (camber * 100.0).round() as i32,
        (pos * 10.0).round() as i32,
        (tc * 100.0).round() as i32
    )
}

pub fn lattice_case(af: &Airframe) -> LatticeCase {
    let mut case = LatticeCase::default();
    let sum = crate::config::Summary::of(af);
    case.s_ref = sum.s_ref;
    case.mac = sum.mac_ref;
    case.span = sum.b_ref;
    // The reference MAC's leading edge: its quarter chord is the wing's aerodynamic centre.
    case.x_mac_le = sum.x_ac_ref - 0.25 * sum.mac_ref;
    for s in &af.surfaces {
        if s.yaw_deg != 0.0 {
            case.skipped.push(format!("{} (yawed surface)", s.name));
            continue;
        }
        if s.sections.len() < 2 {
            continue;
        }
        let real = s.profiles.len() == s.sections.len();
        let c = s.cant_deg.to_radians();
        let mut sections = Vec::new();
        for (i, q) in s.sections.iter().enumerate() {
            let (y, z) = if s.vertical {
                (s.root_le[1], s.root_le[2] + q.y)
            } else {
                (
                    s.root_le[1] + q.y * c.cos() - q.z * c.sin(),
                    s.root_le[2] + q.z * c.cos() + q.y * c.sin(),
                )
            };
            let airfoil = if real {
                let p = &s.profiles[i];
                let at = case
                    .airfoil_files
                    .iter()
                    .position(|(_, t)| *t == p.to_dat());
                let file = match at {
                    Some(k) => case.airfoil_files[k].0.clone(),
                    None => {
                        let f = format!("airfoil_{}.dat", case.airfoil_files.len() + 1);
                        case.airfoil_files.push((f.clone(), p.to_dat()));
                        f
                    }
                };
                LatticeAirfoil::File(file)
            } else if s.vertical {
                LatticeAirfoil::Naca(naca_code(q.tc, 0.0, 0.4))
            } else {
                LatticeAirfoil::Naca(naca_code(q.tc, q.camber, q.camber_pos))
            };
            sections.push(LatticeSection {
                x: s.root_le[0] + q.x_le,
                y,
                z,
                chord: q.chord,
                twist_deg: q.twist + s.incidence_deg,
                airfoil,
            });
        }
        // Axis position (y for a wing, z for a fin) of a fraction of the semi-span.
        let semi = s.semi_span();
        let axis = |frac: f64| {
            let y = frac * semi;
            let k = s
                .sections
                .iter()
                .position(|q| q.y >= y - 1e-9)
                .unwrap_or(s.sections.len() - 1);
            if k == 0 {
                return if s.vertical {
                    sections[0].z
                } else {
                    sections[0].y
                };
            }
            let (a, b) = (&s.sections[k - 1], &s.sections[k]);
            let t = ((y - a.y) / (b.y - a.y).max(1e-12)).clamp(0.0, 1.0);
            let (pa, pb) = if s.vertical {
                (sections[k - 1].z, sections[k].z)
            } else {
                (sections[k - 1].y, sections[k].y)
            };
            pa + (pb - pa) * t
        };
        let controls = s
            .controls
            .iter()
            .map(|k| LatticeControl {
                name: k.name.clone(),
                y0: axis(k.y0),
                y1: axis(k.y1),
                hinge: 1.0 - k.chord_frac,
                sign_dup: if k.kind == ControlKind::Aileron {
                    -1.0
                } else {
                    1.0
                },
            })
            .collect();
        case.surfaces.push(LatticeSurface {
            name: s.name.clone(),
            symmetric: s.symmetric && !s.vertical,
            sections,
            controls,
        });
    }
    case
}

/// Lay out the airframe of a solved project like `acd oml` does (the builder's configuration
/// applies when the project has one) and return its [`lattice_case`].
pub fn project_lattice_case(
    p: &acd_core::Project,
    sol: &acd_core::Solution,
) -> Result<LatticeCase, String> {
    let ov = crate::Overrides::from_project(p)?;
    let inp = crate::OmlInputs::from_solution(p, sol, ov).ok_or(
        "no feasible design point: cannot lay out an airframe for the AVL deck (run `acd run` for details)",
    )?;
    let d = crate::design::design(&inp);
    Ok(lattice_case(&d.airframe))
}
