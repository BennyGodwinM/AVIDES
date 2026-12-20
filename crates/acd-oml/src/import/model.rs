//! Imported AVL / OpenVSP / XFLR5 models as an [`Airframe`]: the surfaces (with roles, sections,
//! twist and NACA 4-digit airfoil parameters) and bodies that `acd_tools::import` read, in the
//! layout model's conventions (x aft, y right, z up; a mirrored surface holds one half with `y`
//! from the root outward; a vertical surface runs along +z with `y` as its height above the root).
//!
//! The airframe has no masses, rotors or gear: it is the outer geometry only, for drawing, the
//! exports in [`crate::export`] and as a reference next to a laid-out design.

use crate::model::*;
use acd_tools::import::{ImportedBody, ImportedModel, ImportedRole, ImportedSurface, WingSection};

/// Thickness ratio used where a section's airfoil is not a NACA 4-digit one.
const DEFAULT_TC: f64 = 0.12;

/// The airframe of an imported model, and notes on what was assumed.
pub fn airframe(m: &ImportedModel) -> (Airframe, Vec<String>) {
    let mut notes = Vec::new();
    let mut af = Airframe {
        name: m.name.clone(),
        ..Default::default()
    };
    let mut assumed_foil = false;
    for s in &m.surfaces {
        if s.sections.len() < 2 {
            continue;
        }
        surface(s, &mut af, &mut notes, &mut assumed_foil);
    }
    if assumed_foil {
        notes.push(format!(
            "sections whose airfoil is not a NACA 4-digit or a readable coordinate file use t/c {DEFAULT_TC}, no camber"
        ));
    }
    let len = |b: &ImportedBody| match (b.sections.first(), b.sections.last()) {
        (Some(a), Some(z)) => z.x - a.x,
        _ => 0.0,
    };
    let longest = m
        .bodies
        .iter()
        .enumerate()
        .max_by(|a, b| len(a.1).total_cmp(&len(b.1)))
        .map(|(i, _)| i);
    for (i, b) in m.bodies.iter().enumerate() {
        if b.sections.len() < 2 || b.sections.iter().all(|q| q.width <= 0.0 || q.height <= 0.0) {
            continue;
        }
        af.bodies.push(Body {
            name: b.name.clone(),
            role: if Some(i) == longest && b.y.abs() < 1e-6 {
                BodyRole::Fuselage
            } else {
                BodyRole::Pod
            },
            y: b.y,
            symmetric: false,
            sections: b
                .sections
                .iter()
                .map(|q| BodySection {
                    x: q.x,
                    width: q.width,
                    height: q.height,
                    zc: q.zc,
                    n: q.n,
                })
                .collect(),
        });
    }
    (af, notes)
}

fn role(r: ImportedRole) -> SurfaceRole {
    match r {
        ImportedRole::Wing => SurfaceRole::Wing,
        ImportedRole::Canard => SurfaceRole::Canard,
        ImportedRole::HorizontalTail => SurfaceRole::HorizontalTail,
        ImportedRole::VerticalTail => SurfaceRole::VerticalTail,
        ImportedRole::RearWing => SurfaceRole::RearWing,
        ImportedRole::Winglet => SurfaceRole::Winglet,
    }
}

fn lerp(a: &WingSection, b: &WingSection, t: f64) -> WingSection {
    let l = |p: f64, q: f64| p + (q - p) * t;
    WingSection {
        y: l(a.y, b.y),
        chord: l(a.chord, b.chord),
        x_le: l(a.x_le, b.x_le),
        z: l(a.z, b.z),
        airfoil: if t < 0.5 {
            a.airfoil.clone()
        } else {
            b.airfoil.clone()
        },
        twist: l(a.twist, b.twist),
        foil: if t < 0.5 { a.foil } else { b.foil },
    }
}

/// The sections of `secs` (sorted by `y`) with `y >= 0`, the section at y = 0 interpolated.
fn clip_at_zero(secs: &[WingSection]) -> Vec<WingSection> {
    let mut out: Vec<WingSection> = Vec::new();
    for w in secs.windows(2) {
        if w[0].y < -1e-9 && w[1].y > 1e-9 {
            let t = -w[0].y / (w[1].y - w[0].y);
            let mut z = lerp(&w[0], &w[1], t);
            z.y = 0.0;
            out.push(z);
        }
    }
    out.extend(secs.iter().filter(|q| q.y >= -1e-9).cloned());
    out
}

fn symmetric_planform(secs: &[WingSection]) -> bool {
    let n = secs.len();
    let tol = |a: f64, b: f64| (a - b).abs() <= 0.01 * a.abs().max(b.abs()).max(1e-6);
    (0..n / 2).all(|i| {
        let (a, b) = (&secs[i], &secs[n - 1 - i]);
        tol(-a.y, b.y)
            && tol(a.chord, b.chord)
            && (a.x_le - b.x_le).abs() < 0.01 * a.chord.max(1e-6)
            && (a.z - b.z).abs() < 0.01 * a.chord.max(1e-6)
    })
}

fn surface(s: &ImportedSurface, af: &mut Airframe, notes: &mut Vec<String>, assumed: &mut bool) {
    let mut secs = s.sections.clone();
    let mut symmetric = s.mirrored;
    let mut root_y = 0.0;
    if s.vertical {
        symmetric = false;
        root_y = secs[0].y;
        let z0 = secs[0].z;
        for q in &mut secs {
            q.y = q.z - z0;
        }
        // x_le and z are made relative below; the vertical surface has no out-of-plane offset
    } else {
        let (ymin, ymax) = (secs[0].y, secs[secs.len() - 1].y);
        if s.mirrored {
            if ymax <= 1e-9 && ymin < -1e-9 {
                // the half given on the left: flip it
                secs.reverse();
                for q in &mut secs {
                    q.y = -q.y;
                }
            } else if ymin < -1e-9 {
                notes.push(format!(
                    "surface '{}' is mirrored but has sections on both sides: only y >= 0 kept",
                    s.name
                ));
                secs = clip_at_zero(&secs);
            }
            let y0 = secs[0].y;
            if y0 > 1e-9 {
                root_y = y0;
                for q in &mut secs {
                    q.y -= y0;
                }
            }
        } else if ymin < -1e-9 && ymax > 1e-9 && symmetric_planform(&secs) {
            symmetric = true;
            secs = clip_at_zero(&secs);
            notes.push(format!(
                "surface '{}' spans both sides and is symmetric: kept as one mirrored half",
                s.name
            ));
        } else {
            root_y = ymin;
            for q in &mut secs {
                q.y -= ymin;
            }
            if ymin < -1e-9 && ymax > 1e-9 {
                notes.push(format!(
                    "surface '{}' spans both sides and is not symmetric: kept as one piece",
                    s.name
                ));
            }
        }
    }
    let (x0, z0) = (secs[0].x_le, secs[0].z);
    let sections: Vec<Section> = secs
        .iter()
        .map(|q| {
            let foil = q.foil.unwrap_or_else(|| {
                *assumed = true;
                [DEFAULT_TC, 0.0, 0.4]
            });
            Section {
                y: q.y,
                chord: q.chord,
                x_le: q.x_le - x0,
                z: if s.vertical { 0.0 } else { q.z - z0 },
                twist: q.twist,
                tc: foil[0],
                camber: foil[1],
                camber_pos: foil[2],
            }
        })
        .collect();
    af.surfaces.push(Surface {
        controls: Vec::new(),
        fillet_m: 0.0,
        yaw_deg: 0.0,
        profiles: Vec::new(),
        name: s.name.clone(),
        role: role(s.role),
        root_le: [x0, root_y, z0],
        symmetric,
        vertical: s.vertical,
        cant_deg: 0.0,
        incidence_deg: s.incidence_deg,
        sections,
    });
}
