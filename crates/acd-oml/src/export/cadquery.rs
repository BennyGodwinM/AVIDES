//! The airframe as section outlines for the CadQuery hook (`acd tools run cadquery`).
//!
//! Every lifting surface gets one airfoil outline per planform station, placed in aircraft
//! coordinates by the same function the triangle mesh and the smooth STEP loft use
//! (`mesh::section_row`), so the CadQuery solids follow the same sections as the rest of the OML.
//! A mirrored surface whose two root sections coincide (every wing and tail without cant) is one
//! loft from the left tip through the root to the right tip, so there is no seam at the root; a
//! canted V-tail is two lofts that CadQuery fuses.

use crate::airfoil;
use crate::mesh::section_row;
use crate::model::{Airframe, Surface};
use acd_tools::tools::cadquery::{CadBody, CadCase, CadStation, CadSurface};

/// Points per side of the airfoil outline (2 n + 1 points per section).
const N_CHORD: usize = 30;

fn rows(s: &Surface, mirror: bool) -> Vec<Vec<[f64; 3]>> {
    s.sections
        .iter()
        .map(|q| {
            let pts = airfoil::outline(q.tc, q.camber, q.camber_pos, N_CHORD);
            section_row(s, q.y, mirror, &pts)
        })
        .collect()
}

fn same(a: &[[f64; 3]], b: &[[f64; 3]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9))
}

fn surface(s: &Surface) -> CadSurface {
    let right = rows(s, false);
    let lofts = if s.symmetric && !s.vertical {
        let left = rows(s, true);
        if same(&left[0], &right[0]) {
            // left tip ... root (shared), then the right half
            let mut one: Vec<_> = left.into_iter().skip(1).rev().collect();
            one.extend(right);
            vec![one]
        } else {
            vec![right, left]
        }
    } else {
        vec![right]
    };
    CadSurface {
        name: s.name.clone(),
        symmetric: s.symmetric,
        vertical: s.vertical,
        cant: s.cant_deg.abs() > 1e-9,
        area_m2: s.area(),
        span_m: s.span(),
        lofts,
    }
}

/// Overall (length, span, height) of the section outlines and body stations only (no rotors or
/// gear), m: what the solids' bounding box is compared with.
fn extents(a: &Airframe, surfaces: &[CadSurface]) -> [f64; 3] {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    let mut put = |p: [f64; 3]| {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    };
    for s in surfaces {
        for p in s.lofts.iter().flatten().flatten() {
            put(*p);
        }
    }
    for b in &a.bodies {
        let offs = if b.symmetric && b.y.abs() > 1e-9 {
            vec![b.y, -b.y]
        } else {
            vec![b.y]
        };
        for s in &b.sections {
            for y in &offs {
                put([s.x, y + s.width / 2.0, s.zc + s.height / 2.0]);
                put([s.x, y - s.width / 2.0, s.zc - s.height / 2.0]);
            }
        }
    }
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

/// The section outlines of every surface and body, with the AVIDES numbers to compare with.
pub fn cad_case(a: &Airframe) -> CadCase {
    let surfaces: Vec<CadSurface> = a.surfaces.iter().map(surface).collect();
    CadCase {
        extents_m: extents(a, &surfaces),
        surfaces,
        bodies: a
            .bodies
            .iter()
            .map(|b| CadBody {
                name: b.name.clone(),
                y: b.y,
                symmetric: b.symmetric,
                length_m: b.length(),
                volume_m3: b.volume(),
                stations: b
                    .sections
                    .iter()
                    .map(|s| CadStation {
                        x: s.x,
                        width: s.width,
                        height: s.height,
                        zc: s.zc,
                        n: s.n,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Lay out the airframe of a solved project like `acd oml` does and return its [`cad_case`]
/// (the `[oml]` table of the project applies).
pub fn project_cad_case(
    p: &acd_core::Project,
    sol: &acd_core::Solution,
) -> Result<CadCase, String> {
    let ov = crate::Overrides::from_project(p)?;
    let inp = crate::OmlInputs::from_solution(p, sol, ov).ok_or(
        "no feasible design point: cannot lay out an airframe for the CadQuery export (run `acd run` for details)",
    )?;
    let d = crate::design::design(&inp);
    Ok(cad_case(&d.airframe))
}
