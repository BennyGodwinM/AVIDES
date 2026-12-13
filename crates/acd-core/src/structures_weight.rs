//! The structures module as a weight model: `[structures] use_in_sizing = true`.
//!
//! The wing box and fuselage shell of [`crate::structures`] replace the statistical wing and
//! fuselage structural mass inside the sizing weight closure. The loads depend on weight, so the
//! closure iterates on takeoff mass `W0` (see `sizing::size_core`).
//!
//! Replacement rule. With `W0` the takeoff mass and `ws` the design wing loading, the wing area
//! is `S = W0 g / ws`. Let `Wb(W0)` and `Wf(W0)` be the box and shell masses of
//! `StructuresSpec::size` at `(W0, S, n_limit)`, each times `[technology] structure_factor`.
//! The closure's empty mass changes by
//!
//! ```text
//! delta(W0) = Wb + Wf - W0 (wing_frac + fuselage_statistical_fraction [if a fuselage is sized])
//! ```
//!
//! where `wing_frac` is the statistical wing fraction `wing_mass_per_area g / ws` (with the layout
//! and technology factors). For the simple weight model this swaps the wing term for the box and
//! takes `fuselage_statistical_fraction` out of `fixed_fraction`; for the Raymer and Roskam
//! regressions, which give only a total, the same delta is added to the regression, so the
//! "statistical wing" they carry is taken to be the simple wing estimate. The growth margin
//! multiplies the replacement as it does every empty-weight term.
//!
//! Limit load factor: `[structures] n_limit` if set, otherwise the positive limit of the
//! `[loads]` V-n diagram at the current weight (maneuver limit, or the gust line if it is
//! higher). The gust load depends on weight through the mean chord (mass ratio). The gust
//! speed at VB is the intersection of the stall line and the gust line, which is a quadratic in
//! speed; it is solved in closed form here so it is smooth in the inputs (the V-n report uses a
//! bisection that agrees to rounding). The positive stall limit uses `cl_max_clean`.
//!
//! First-pass limits (inherited from `structures.rs`; buckling, torsion and webs are optional there): bending material only by default for the wing
//! caps (webs, ribs and skin come through `wing_non_optimum_factor`), no buckling or compression
//! knockdown, no torsion or shear-web sizing, one load case, no concentrated masses.

use crate::loads::LoadsSpec;
use crate::loads::RHO0;
use crate::structures::StructuresSpec;

const G0: f64 = crate::atmosphere::G0;

/// Inputs of the structures weight model carried by the resolved layout.
#[derive(Clone, Debug, PartialEq)]
pub struct StructuresSizing {
    pub spec: StructuresSpec,
    pub loads: Option<LoadsSpec>,
}

/// Load-time check for `use_in_sizing`.
pub fn check_sizing(spec: &StructuresSpec, loads: Option<&LoadsSpec>) -> Result<(), String> {
    if spec.n_limit.is_none() {
        match loads {
            None => {
                return Err(
                    "[structures] use_in_sizing needs a limit load factor: set n_limit or add a [loads] table"
                        .into(),
                )
            }
            Some(l) if l.vc_eas_ms.is_none() => {
                return Err("[structures] use_in_sizing with [loads] needs vc_eas_ms".into())
            }
            _ => {}
        }
    }
    Ok(())
}

impl StructuresSizing {
    pub fn from_project(p: &crate::project::Project) -> Option<StructuresSizing> {
        let s = p.structures.as_ref()?;
        s.use_in_sizing.then(|| StructuresSizing {
            spec: s.clone(),
            loads: p.loads.clone(),
        })
    }

    /// Positive limit load factor at takeoff mass `w0` (kg), design wing loading `ws` (N/m2) and
    /// clean maximum lift coefficient.
    pub fn n_limit(&self, w0: f64, ws: f64, cl_max: f64) -> Option<f64> {
        if let Some(n) = self.spec.n_limit {
            return Some(n);
        }
        gust_limit(self.loads.as_ref()?, w0, ws, cl_max)
    }

    /// `(box_kg, shell_kg)` from the structures module at takeoff mass `w0` (kg). `None` when no
    /// load factor can be found or the structures check fails.
    pub fn masses(&self, w0: f64, ws: f64, cl_max: f64) -> Option<(f64, f64)> {
        let n = self.n_limit(w0, ws, cl_max)?;
        let s = w0 * G0 / ws;
        let r = self.spec.size(w0, s, Some(n)).ok()?;
        Some((r.wing.box_kg, r.fuselage.map_or(0.0, |f| f.shell_kg)))
    }

    pub fn has_fuselage(&self) -> bool {
        self.spec.fuselage_length_m.is_some()
    }
}

/// Positive limit load factor of the `[loads]` envelope, with VB in closed form.
pub fn gust_limit(l: &LoadsSpec, w0: f64, ws: f64, cl_max: f64) -> Option<f64> {
    let vc = l.vc_eas_ms?;
    let vd = l.vd_eas_ms.unwrap_or(1.4 * vc);
    let n_max = l.n_max.unwrap_or(l.category.limits().0);
    let a = l.cl_alpha_per_rad.unwrap_or(5.0);
    let ar = l.aspect_ratio.unwrap_or(8.0);
    let s = w0 * G0 / ws;
    let chord = s / (ar * s).sqrt();
    let rho = crate::atmosphere::isa(l.gust_altitude_m).density;
    let mu = 2.0 * ws / (rho * chord * a * G0);
    let kg = 0.88 * mu / (5.3 + mu);
    // Stall line n = A v^2 meets the gust line n = 1 + B v (Ude at or below VB is constant).
    let qa = 0.5 * RHO0 * cl_max / ws;
    let ctx = l.gust_ctx(kg, a, ws);
    // The gust line is linear in v up to VC for every profile, so its slope is the value at 1 m/s.
    let qb = l.gust_dn(1.0, 1.0, vc, vd, &ctx);
    let v_root = (qb + (qb * qb + 4.0 * qa).sqrt()) / (2.0 * qa);
    let vb = if v_root < vc { v_root } else { vc };
    let dn = |v: f64| l.gust_dn(v, vb, vc, vd, &ctx);
    let g_pos = [dn(vb), dn(vc), dn(vd)]
        .iter()
        .fold(f64::MIN, |m, x| m.max(1.0 + x));
    Some(if g_pos > n_max { g_pos } else { n_max })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loads() -> LoadsSpec {
        toml::from_str("category = \"ga_normal\"\nvc_eas_ms = 60.0\naspect_ratio = 7.5\n").unwrap()
    }

    /// The closed-form limit agrees with the bisection of the V-n report.
    #[test]
    fn limit_matches_vn_diagram() {
        for (w0, s, cl) in [(1500.0, 16.0, 1.4), (900.0, 12.0, 1.2), (6000.0, 30.0, 1.6)] {
            for gust in [
                "far",
                "raymer",
                "far25",
                "far25_continuous",
                "far25_envelope",
            ] {
                let mut l = loads();
                l.gust = match gust {
                    "far" => crate::loads::GustProfile::Far,
                    "raymer" => crate::loads::GustProfile::Raymer,
                    "far25" => crate::loads::GustProfile::Far25,
                    "far25_continuous" => crate::loads::GustProfile::Far25Continuous,
                    _ => crate::loads::GustProfile::Far25Envelope,
                };
                if gust.starts_with("far25") {
                    l.mlw_ratio = Some(0.85);
                    l.mzfw_ratio = Some(0.8);
                    l.max_operating_altitude_m = Some(12_500.0);
                }
                // A gust-dominated case as well as the maneuver-limited one.
                for n_max in [None, Some(1.2)] {
                    l.n_max = n_max;
                    let vn = l.vn(w0 * G0, s, cl, 0.8).unwrap();
                    let n = gust_limit(&l, w0, w0 * G0 / s, cl).unwrap();
                    assert!(
                        (n - vn.n_limit_pos).abs() < 1e-9 * vn.n_limit_pos,
                        "{n} vs {} ({gust}, {n_max:?})",
                        vn.n_limit_pos
                    );
                }
            }
        }
    }

    #[test]
    fn fixed_n_limit_wins_and_loads_are_needed_otherwise() {
        let spec = StructuresSpec {
            n_limit: Some(4.0),
            use_in_sizing: true,
            ..Default::default()
        };
        assert!(check_sizing(&spec, None).is_ok());
        let none = StructuresSpec {
            use_in_sizing: true,
            ..Default::default()
        };
        assert!(check_sizing(&none, None).is_err());
        assert!(check_sizing(&none, Some(&loads())).is_ok());
        let sz = StructuresSizing { spec, loads: None };
        assert_eq!(sz.n_limit(1000.0, 800.0, 1.4), Some(4.0));
    }
}
