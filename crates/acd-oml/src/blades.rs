//! Propeller blade data for the OML: radial stations from a propeller design (`acd-prop`) that
//! replace the flat rotor disk with real lofted blades.
//!
//! This crate does not depend on `acd-prop` and does no file IO here: the caller hands in a
//! [`BladeSet`], built by hand or read from the `blade.json` that `acd prop --out` writes
//! (schema `acd-prop-blade/1`, see [`BladeSet::from_blade_json`]).

use crate::design::Design;
use crate::model::{Rotor, RotorKind, V3};
use serde::{Deserialize, Serialize};

/// One radial station of a blade. Lengths in metres, `beta_deg` measured from the plane of
/// rotation about the quarter-chord pitch axis, `t_c` the thickness ratio.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BladeSection {
    pub r: f64,
    pub chord: f64,
    pub beta_deg: f64,
    pub t_c: f64,
}

/// Blade stations of one propeller. Blade count is taken from the airframe rotor, not from here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BladeSet {
    /// Blade tip radius the stations were designed for (m).
    pub radius: f64,
    pub hub_radius: f64,
    /// Blades of the source design (informational).
    #[serde(default)]
    pub n_blades: usize,
    pub sections: Vec<BladeSection>,
}

impl BladeSet {
    /// Parse the `acd-prop-blade/1` JSON written by `acd prop --out dir` (`blade.json`).
    pub fn from_blade_json(text: &str) -> Result<BladeSet, String> {
        #[derive(Deserialize)]
        struct Raw {
            schema: String,
            #[serde(default)]
            n_blades: usize,
            radius: f64,
            hub_radius: f64,
            sections: Vec<BladeSection>,
        }
        let r: Raw = serde_json::from_str(text).map_err(|e| format!("blade data: {e}"))?;
        if r.schema != "acd-prop-blade/1" {
            return Err(format!("unsupported blade schema `{}`", r.schema));
        }
        let s = BladeSet {
            radius: r.radius,
            hub_radius: r.hub_radius,
            n_blades: r.n_blades,
            sections: r.sections,
        };
        s.validate()?;
        Ok(s)
    }

    /// At least two stations with increasing radius, positive chord and a positive tip radius.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.radius > 0.0) || !self.radius.is_finite() {
            return Err("blade data: radius must be positive".into());
        }
        if self.sections.len() < 2 {
            return Err("blade data: need at least two stations".into());
        }
        for w in self.sections.windows(2) {
            if !(w[1].r > w[0].r) {
                return Err("blade data: station radii must increase".into());
            }
        }
        if self
            .sections
            .iter()
            .any(|s| !(s.chord >= 0.0) || !s.r.is_finite() || !s.beta_deg.is_finite())
        {
            return Err("blade data: every station needs a non-negative chord".into());
        }
        Ok(())
    }

    /// Outermost station radius (m), before any scaling to the airframe rotor.
    pub fn tip_r(&self) -> f64 {
        self.sections.last().map(|s| s.r).unwrap_or(self.radius)
    }
}

impl BladeSet {
    /// Stations as `(r/R, chord/R, beta_deg, t/c)` with R the blade tip radius. Scaling the blade
    /// uniformly to another rotor radius leaves these ratios unchanged.
    pub fn nondimensional(&self) -> Vec<(f64, f64, f64, f64)> {
        let t = self.tip_r();
        self.sections
            .iter()
            .map(|s| (s.r / t, s.chord / t, s.beta_deg, s.t_c))
            .collect()
    }
}

/// Planform outline of blade `j` (0-based) of rotor `r` in world coordinates: leading edge from
/// root to tip, then trailing edge from tip to root. The blade is scaled so the tip lands on the
/// rotor radius and placed at the rotor's current tilt, like the meshed blade. Used by the 2D
/// views (SVG drawing, UI).
pub fn planform(r: &Rotor, set: &BladeSet, j: u32) -> Vec<V3> {
    let rows = crate::mesh::blade_rows(set, r.radius / set.tip_r(), 8);
    // The airfoil outline starts at the trailing edge; its middle point is the leading edge.
    let le = rows.iter().map(|row| row[row.len() / 2]);
    let te = rows.iter().rev().map(|row| row[0]);
    le.chain(te)
        .map(|p| crate::mesh::blade_to_world(r, j, r.blades.max(1), p))
        .collect()
}

impl Design {
    /// Replace the disks of the propeller and tilting rotors by lofted blades from `set`. Stations
    /// are scaled uniformly (radius, chord, thickness) when the airframe rotor radius differs from
    /// the blade design; this and the blade count used are added to the report notes. Returns the
    /// number of rotors affected (0 leaves the model unchanged).
    pub fn set_propeller(&mut self, set: BladeSet) -> Result<usize, String> {
        set.validate()?;
        let hits: Vec<(String, f64, u32)> = self
            .airframe
            .rotors
            .iter()
            .filter(|r| matches!(r.kind, RotorKind::Propeller | RotorKind::Tilting))
            .map(|r| (r.name.clone(), r.radius, r.blades))
            .collect();
        if hits.is_empty() {
            self.report.notes.push(
                "Propeller blades given but the airframe has no propeller rotor: disks unchanged."
                    .into(),
            );
            return Ok(0);
        }
        for (name, radius, blades) in &hits {
            let k = radius / set.tip_r();
            let mut s = format!(
                "{name}: {blades} lofted blades from {} stations replace the disk.",
                set.sections.len()
            );
            if (k - 1.0).abs() > 1e-3 {
                s += &format!(
                    " Blade design radius {:.3} m scaled by {k:.3} to the airframe rotor radius {radius:.3} m (chord and thickness scale with it).",
                    set.tip_r()
                );
            }
            if set.n_blades != 0 && set.n_blades != *blades as usize {
                s += &format!(
                    " Source design has {} blades; the airframe rotor count is used.",
                    set.n_blades
                );
            }
            self.report.notes.push(s);
        }
        self.airframe.blades = Some(set);
        Ok(hits.len())
    }
}
