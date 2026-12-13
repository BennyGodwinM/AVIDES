//! Blade geometry hand-off to the OML/CAD code and to rotor tools.
//!
//! Schema `acd-prop-blade/1` (JSON): one entry per radial station with the chord, the section
//! twist about the pitch axis, thickness ratio and the leading-edge position. Coordinates: x along
//! the blade span from the hub axis, y in the plane of rotation (positive toward the leading edge
//! side of the blade when it rotates counter-clockwise seen from the front), z along the thrust
//! axis. The pitch axis is the straight quarter-chord line; each section is rotated about it by
//! `beta_deg` measured from the plane of rotation.
use crate::blade::Propeller;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub r: f64,
    pub chord: f64,
    pub beta_deg: f64,
    pub t_c: f64,
    /// Leading and trailing edge points in the blade frame (m): (x, y, z).
    pub leading_edge: [f64; 3],
    pub trailing_edge: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BladeExport {
    pub schema: String,
    pub n_blades: usize,
    pub radius: f64,
    pub hub_radius: f64,
    pub pitch_offset_deg: f64,
    pub sections: Vec<Section>,
}

/// Blade sections with the propeller's pitch offset applied.
pub fn blade_export(p: &Propeller) -> BladeExport {
    let sections = p
        .blade
        .stations
        .iter()
        .map(|s| {
            let beta = (s.beta_deg + p.pitch_offset_deg).to_radians();
            // Quarter-chord on the pitch axis (y = 0, z = 0); chord line rotated by beta from the
            // plane of rotation: leading edge forward (+z for positive beta is the thrust side).
            let (sb, cb) = beta.sin_cos();
            let le = [s.r, 0.25 * s.chord * cb, 0.25 * s.chord * sb];
            let te = [s.r, -0.75 * s.chord * cb, -0.75 * s.chord * sb];
            Section {
                r: s.r,
                chord: s.chord,
                beta_deg: s.beta_deg + p.pitch_offset_deg,
                t_c: s.t_c,
                leading_edge: le,
                trailing_edge: te,
            }
        })
        .collect();
    BladeExport {
        schema: "acd-prop-blade/1".into(),
        n_blades: p.blade.n_blades,
        radius: p.blade.radius,
        hub_radius: p.blade.hub_radius,
        pitch_offset_deg: p.pitch_offset_deg,
        sections,
    }
}
