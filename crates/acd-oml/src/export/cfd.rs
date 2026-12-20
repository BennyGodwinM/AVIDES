//! The builder's reference wing for the SU2 and OpenFOAM Gmsh geometry: its real sections (twist,
//! camber, library or file airfoils, every planform kink) replace the single trapezoid with a
//! NACA 00xx section, and the scalar wing numbers of the model (span, area, chords, sweep,
//! thickness, mean chord, centre of gravity) are set from the same wing so the force
//! coefficients refer to the geometry that was meshed.

use crate::mesh::section_row;
use crate::model::{Airframe, SurfaceRole};
use acd_tools::model::{LoftRing, WingLoft};
use acd_tools::AircraftModel;

/// Points per side of each section outline.
const POINTS: usize = 28;

/// The half wing of the airframe's reference wing and its scalar numbers, applied to `m`.
/// Returns why the builder wing cannot be used (no wing, a canted or yawed one) and leaves `m`
/// unchanged then.
pub fn apply_builder_wing(m: &mut AircraftModel, af: &Airframe) -> Result<(), String> {
    let sum = crate::config::Summary::of(af);
    let s = af
        .surfaces
        .iter()
        .find(|s| Some(&s.name) == sum.reference.as_ref())
        .ok_or("the configuration has no reference wing")?;
    if s.role != SurfaceRole::Wing && s.role != SurfaceRole::RearWing {
        return Err("the reference surface is not a wing".into());
    }
    if s.vertical || s.cant_deg.abs() > 1e-9 || s.yaw_deg != 0.0 || !s.symmetric {
        return Err("the CFD geometry needs a symmetric wing without cant or yaw".into());
    }
    let mut half = Vec::new();
    for q in &s.sections {
        let pts = s.outline_at(q.y, POINTS);
        let le = pts
            .iter()
            .enumerate()
            .min_by(|a, b| a.1[0].total_cmp(&b.1[0]))
            .map(|(i, _)| i)
            .unwrap_or(pts.len() / 2);
        let ring = section_row(s, q.y, false, &pts);
        let rel = |p: &[f64; 3]| {
            [
                p[0] - s.root_le[0],
                p[1] - s.root_le[1],
                p[2] - s.root_le[2],
            ]
        };
        let mut upper: Vec<[f64; 3]> = ring[..=le].iter().map(rel).collect();
        let mut lower: Vec<[f64; 3]> = ring[le..].iter().map(rel).collect();
        // Close the trailing edge: both ends at their mean.
        let te = {
            let (a, b) = (upper[0], *lower.last().unwrap());
            [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ]
        };
        upper[0] = te;
        *lower.last_mut().unwrap() = te;
        half.push(LoftRing { upper, lower });
    }
    let first = s.sections.first().unwrap();
    let last = s.sections.last().unwrap();
    let semi = s.semi_span().max(1e-9);
    m.span = sum.b_ref;
    m.area = sum.s_ref;
    m.aspect_ratio = sum.aspect_ratio;
    m.root_chord = first.chord;
    m.tip_chord = last.chord;
    m.taper = last.chord / first.chord.max(1e-9);
    m.mac = sum.mac_ref;
    m.sweep_le_deg = ((last.x_le - first.x_le) / semi).atan().to_degrees();
    m.thickness_ratio = s.interp(0.0, |q| q.tc);
    m.cg_x = sum.x_ac_ref - 0.25 * sum.mac_ref + m.cg_frac_mac * sum.mac_ref - s.root_le[0];
    m.wing_loft = Some(WingLoft { half });
    Ok(())
}

/// Lay out the airframe of a solved project like `acd oml` does (the builder's configuration
/// applies when the project has one) and apply its reference wing to `m`.
pub fn project_builder_wing(
    m: &mut AircraftModel,
    p: &acd_core::Project,
    sol: &acd_core::Solution,
) -> Result<(), String> {
    let ov = crate::Overrides::from_project(p)?;
    let inp = crate::OmlInputs::from_solution(p, sol, ov).ok_or(
        "no feasible design point: cannot lay out the wing for the CFD geometry (run `acd run` for details)",
    )?;
    let d = crate::design::design(&inp);
    apply_builder_wing(m, &d.airframe)
}
