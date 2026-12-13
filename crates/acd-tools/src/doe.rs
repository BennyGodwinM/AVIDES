//! CFD design of experiments: run the SU2 tool over a Latin-hypercube of wing geometries and fit
//! the quadratic response surface (`acd_core::aero_cfd::Surrogate`) the optimizer uses when
//! aspect ratio, sweep and thickness vary. Sequential on purpose: each CFD run already uses the
//! machine, and one failed point should not discard the others.

use crate::error::ToolError;
use crate::model::AircraftModel;
use crate::settings::{ModelInputs, ToolSettings};
use crate::{run_blocking, RunEvent, ToolId};
use acd_core::aero_cfd::{n_terms, Surrogate};
use std::sync::atomic::AtomicBool;

/// Geometry variables of the surrogate, in the order used for the coefficients.
pub const VARS: [&str; 3] = ["aspect_ratio", "sweep", "thickness"];

/// Deterministic Latin hypercube in [0,1]^dims: every variable is stratified into `n` slots
/// and the slots are shuffled by a seeded generator (so a rerun gives the same design).
pub fn latin_hypercube(n: usize, dims: usize, seed: u64) -> Vec<Vec<f64>> {
    let mut state = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) as f64) / ((1u64 << 31) as f64)
    };
    let mut pts = vec![vec![0.0; dims]; n];
    for d in 0..dims {
        let mut slots: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = ((next() * (i + 1) as f64) as usize).min(i);
            slots.swap(i, j);
        }
        for (p, s) in pts.iter_mut().zip(slots) {
            p[d] = (s as f64 + next()) / n as f64;
        }
    }
    pts
}

impl AircraftModel {
    /// The same aircraft with another wing planform (area, masses and flight condition kept).
    /// `sweep_le_deg` is the leading-edge sweep.
    pub fn with_wing(
        &self,
        aspect_ratio: f64,
        sweep_le_deg: f64,
        thickness: f64,
    ) -> Result<AircraftModel, ToolError> {
        let inp = ModelInputs {
            aspect_ratio,
            taper: self.taper,
            sweep_le_deg,
            thickness_ratio: thickness,
            box_width_frac: self.box_width_frac,
            elastic_axis: self.elastic_axis,
            youngs_modulus_pa: self.youngs_modulus_pa,
            poisson: self.poisson,
            material_density: self.material_density,
            stiffness_factor: self.stiffness_factor,
            load_factor: self.load_factor,
            speed_ms: self.speed_ms,
            altitude_m: self.altitude_m,
            n_elements: self.n_elements,
            ..ModelInputs::default()
        };
        let mut m = AircraftModel::new(&self.name, self.area, self.mass_total, &inp)?;
        m.mass_wing = self.mass_wing;
        m.mass_fuel = self.mass_fuel;
        m.mass_payload = self.mass_payload;
        m.mass_engine = self.mass_engine;
        m.mass_fixed = self.mass_fixed;
        Ok(m)
    }
}

pub struct DoeOutcome {
    pub surrogate: Surrogate,
    /// (geometry, cd0, k1) of every successful run.
    pub points: Vec<(Vec<f64>, f64, f64)>,
    /// One line per point that failed and was skipped.
    pub skipped: Vec<String>,
}

/// Run the CFD at `n` Latin-hypercube points inside `[lo, hi]` and fit the surrogate.
#[allow(clippy::too_many_arguments)]
pub fn run_su2_doe(
    base: &AircraftModel,
    settings: &ToolSettings,
    lo: [f64; 3],
    hi: [f64; 3],
    n: usize,
    seed: u64,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(usize, usize, RunEvent),
) -> Result<DoeOutcome, ToolError> {
    let need = n_terms(3);
    if n < need {
        return Err(ToolError::Settings(format!(
            "a quadratic surrogate in 3 variables needs at least {need} CFD points (got {n})"
        )));
    }
    if (0..3).any(|i| hi[i] <= lo[i]) {
        return Err(ToolError::Settings("every range needs lo < hi".into()));
    }
    let design = latin_hypercube(n, 3, seed);
    let mut points = vec![];
    let mut skipped = vec![];
    for (i, u) in design.iter().enumerate() {
        let x: Vec<f64> = (0..3).map(|d| lo[d] + u[d] * (hi[d] - lo[d])).collect();
        let label = format!("AR {:.2}, sweep {:.1} deg, t/c {:.3}", x[0], x[1], x[2]);
        let m = base.with_wing(x[0], x[1], x[2])?;
        match run_blocking(ToolId::Su2, &m, settings, cancel, |e| on_event(i + 1, n, e)) {
            Ok(r) => match (r.extra.get("cd0"), r.extra.get("k1")) {
                (Some(&c), Some(&k)) => points.push((x, c, k)),
                _ => skipped.push(format!("point {} ({label}): no fitted polar", i + 1)),
            },
            Err(ToolError::Cancelled(t)) => return Err(ToolError::Cancelled(t)),
            Err(e @ (ToolError::NotFound(_) | ToolError::Disabled(_))) => return Err(e),
            Err(e) => skipped.push(format!("point {} ({label}): {e}", i + 1)),
        }
    }
    let surrogate = Surrogate::fit(&VARS, &lo, &hi, &points).map_err(ToolError::Settings)?;
    Ok(DoeOutcome {
        surrogate,
        points,
        skipped,
    })
}

/// The TOML text to paste into a project: the base polar (response surface at the base
/// geometry) and the surrogate.
pub fn to_toml(base: &AircraftModel, s: &Surrogate) -> Result<String, ToolError> {
    let (cd0, k1) = s.eval(&[base.aspect_ratio, base.sweep_le_deg, base.thickness_ratio]);
    let mut t = toml::Table::new();
    let mut a = toml::Table::new();
    a.insert("cd0".into(), cd0.into());
    a.insert("k1".into(), k1.into());
    a.insert(
        "source".into(),
        format!("SU2 design of experiments, {} points", s.points).into(),
    );
    a.insert(
        "surrogate".into(),
        toml::Value::try_from(s).map_err(|e| ToolError::Settings(e.to_string()))?,
    );
    t.insert("aero_cfd".into(), a.into());
    toml::to_string_pretty(&t).map_err(|e| ToolError::Settings(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypercube_stratifies_each_variable() {
        let d = latin_hypercube(12, 3, 7);
        for dim in 0..3 {
            let mut slots: Vec<usize> = d.iter().map(|p| (p[dim] * 12.0) as usize).collect();
            slots.sort();
            assert_eq!(slots, (0..12).collect::<Vec<_>>());
        }
        assert_eq!(d, latin_hypercube(12, 3, 7));
        assert_ne!(d, latin_hypercube(12, 3, 8));
    }

    #[test]
    fn with_wing_keeps_area_and_masses() {
        let m = crate::model::tests::sample();
        let w = m.with_wing(12.0, 20.0, 0.1).unwrap();
        assert!((w.area - m.area).abs() < 1e-12 && w.mass_wing == m.mass_wing);
        assert!((w.span - (12.0 * m.area).sqrt()).abs() < 1e-9);
        assert_eq!(w.sweep_le_deg, 20.0);
    }

    #[test]
    fn toml_roundtrips_through_the_project_loader_shape() {
        let m = crate::model::tests::sample();
        let n = 14;
        let pts: Vec<(Vec<f64>, f64, f64)> = latin_hypercube(n, 3, 1)
            .into_iter()
            .map(|u| {
                let x = vec![6.0 + 6.0 * u[0], 30.0 * u[1], 0.08 + 0.06 * u[2]];
                (x.clone(), 0.01 + 0.001 * x[0], 0.2 - 0.01 * x[0])
            })
            .collect();
        let s = Surrogate::fit(&VARS, &[6.0, 0.0, 0.08], &[12.0, 30.0, 0.14], &pts).unwrap();
        let text = to_toml(&m, &s).unwrap();
        let back: toml::Table = toml::from_str(&text).unwrap();
        use serde::Deserialize;
        let a = acd_core::aero_cfd::AeroCfd::deserialize(back["aero_cfd"].clone()).unwrap();
        a.validate().unwrap();
        assert!(a.surrogate.is_some());
    }
}
