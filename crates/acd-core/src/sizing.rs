//! Closed-form takeoff-weight sizing used for the weight surface over (W/S, T/W).
//!
//! Empty weight is modelled by components that depend on the design point:
//!
//! ```text
//! W0 = (W_payload + W_crew) / (1 - f_fuel(W/S) - f_fixed - cw g/(W/S) - (T/W)/(T/W)_engine)
//! ```
//!
//! * `cw` is wing structural mass per unit area (kg/m2),
//! * `(T/W)_engine` is the installed engine thrust-to-weight (or power-to-weight for
//!   propellers, in W/N),
//! * `f_fixed` lumps everything else that scales with W0 (fuselage, systems, tails).
//!
//! These are placeholders that the user calibrates. This is the default `simple` weight model.
//! [`size_with`] adds the pluggable layer: statistical empty weight (Raymer, Roskam; see
//! `weights.rs`) and configuration layouts (see `layout.rs`). [`size`] is the unchanged
//! simple-model, conventional-layout entry point.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x > y)` is deliberate: NaN must fail.

use crate::atmosphere::G0;
use crate::constraints::Aero;
use crate::layout::ResolvedLayout;
use crate::mission::{fuel_fraction, MissionResult, Segment};
use crate::weights::WeightModel;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Masses {
    /// Payload plus crew (kg), carried the whole mission.
    pub payload: crate::units::Mass,
    #[serde(default = "d_fixed")]
    pub fixed_fraction: f64,
    #[serde(default = "d_cw")]
    pub wing_mass_per_area: f64,
    #[serde(default = "d_eng")]
    pub engine_specific: f64,
    #[serde(default = "d_res")]
    pub fuel_reserve_factor: f64,
}
fn d_fixed() -> f64 {
    0.25
}
fn d_cw() -> f64 {
    35.0
}
fn d_eng() -> f64 {
    7.0
}
fn d_res() -> f64 {
    1.06
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    #[default]
    TakeoffWeight,
    EmptyWeight,
    FuelWeight,
}

impl Objective {
    pub fn label(self) -> &'static str {
        match self {
            Objective::TakeoffWeight => "takeoff weight",
            Objective::EmptyWeight => "empty weight",
            Objective::FuelWeight => "fuel weight",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Sized {
    /// Takeoff mass (kg).
    pub w0: f64,
    pub payload: f64,
    pub fuel: f64,
    pub wing: f64,
    pub engine: f64,
    pub fixed: f64,
    /// Lift-system mass (VTOL / STOL hardware) from the layout, kg; part of `empty`.
    pub lift_system: f64,
    /// Weight-growth margin (`[technology] growth_margin`) in kg; part of `empty`.
    pub growth: f64,
    pub empty: f64,
    pub mission: MissionResult,
}

impl Sized {
    pub fn objective(&self, o: Objective) -> f64 {
        match o {
            Objective::TakeoffWeight => self.w0,
            Objective::EmptyWeight => self.empty,
            Objective::FuelWeight => self.fuel,
        }
    }
}

/// Size the aircraft at `(ws [N/m2], loading)`; `None` if the weight closure diverges.
/// Simple weight model, conventional layout.
pub fn size(
    masses: &Masses,
    segments: &[Segment],
    aero: &Aero,
    ws: f64,
    loading: f64,
) -> Option<Sized> {
    size_with(
        masses,
        &WeightModel::Simple,
        &ResolvedLayout::default(),
        segments,
        aero,
        ws,
        loading,
    )
}

/// Size with a weight model and a resolved layout. `aero` must already include the layout
/// (`ResolvedLayout::apply_aero`).
pub fn size_with(
    masses: &Masses,
    model: &WeightModel,
    layout: &ResolvedLayout,
    segments: &[Segment],
    aero: &Aero,
    ws: f64,
    loading: f64,
) -> Option<Sized> {
    let mission = fuel_fraction(segments, aero, ws, masses.fuel_reserve_factor);
    let c = size_core(
        masses,
        model,
        layout,
        mission.fuel_fraction,
        aero,
        ws,
        loading,
    )?;
    Some(Sized {
        w0: c.w0,
        payload: c.payload,
        fuel: c.fuel,
        wing: c.wing,
        engine: c.engine,
        fixed: c.fixed,
        lift_system: c.lift_system,
        growth: c.growth,
        empty: c.empty,
        mission,
    })
}

/// Weights without the mission table: allocation-free, used for the surface grid. The mission
/// fuel fraction depends only on W/S, so callers compute it once per wing-loading column.
#[derive(Clone, Copy, Debug)]
pub struct Core {
    pub w0: f64,
    pub payload: f64,
    pub fuel: f64,
    pub wing: f64,
    pub engine: f64,
    pub fixed: f64,
    pub lift_system: f64,
    pub growth: f64,
    pub empty: f64,
}

impl Core {
    pub fn objective(&self, o: Objective) -> f64 {
        match o {
            Objective::TakeoffWeight => self.w0,
            Objective::EmptyWeight => self.empty,
            Objective::FuelWeight => self.fuel,
        }
    }
}

/// Core of [`size_with`] given the already evaluated mission fuel fraction (including reserves).
pub fn size_core(
    masses: &Masses,
    model: &WeightModel,
    layout: &ResolvedLayout,
    fuel_fraction: f64,
    aero: &Aero,
    ws: f64,
    loading: f64,
) -> Option<Core> {
    struct M {
        fuel_fraction: f64,
    }
    let mission = M { fuel_fraction };
    let d = &layout.deltas;
    // Technology factors (Raymer Table 15.4 style) scale the wing, engine and fixed fractions;
    // the growth margin g multiplies every empty-weight term by (1 + g) (Raymer sec. 15.3).
    let tech = &layout.tech;
    let gm = 1.0 + tech.growth_margin;
    let wing_frac =
        masses.wing_mass_per_area * d.wing_mass_factor * tech.structure_factor * G0 / ws;
    let engine_frac = loading / masses.engine_specific * tech.propulsion_factor;
    let lift_frac = layout.lift_system_fraction;
    let payload = masses.payload.0;

    // Optional structures weight model (`[structures] use_in_sizing`): the wing box and fuselage
    // shell replace the statistical wing and fuselage mass; see `structures_weight`.
    let st = layout.structures.as_ref();
    // Empty-mass change `(box, shell, delta)` in kg at takeoff mass `w`, technology factor applied.
    let st_terms = |w: f64| -> Option<(f64, f64, f64)> {
        let s = st?;
        let (bx, sh) = s.masses(w, ws, aero.cl_max_clean)?;
        let (bx, sh) = (tech.structure_factor * bx, tech.structure_factor * sh);
        let fr = if s.has_fuselage() {
            s.spec.fuselage_statistical_fraction
        } else {
            0.0
        };
        let delta = bx + sh - w * (wing_frac + fr);
        delta.is_finite().then_some((bx, sh, delta))
    };

    // Component fractions of W0 as functions of W0: (wing, engine, fixed).
    let (wing_frac, engine_frac, fixed_frac, w0) = if model.is_simple() && st.is_none() {
        let fixed = masses.fixed_fraction * d.fixed_fraction_factor * tech.systems_factor;
        let denom =
            1.0 - mission.fuel_fraction - gm * (fixed + wing_frac + engine_frac + lift_frac);
        if !(denom > 0.02) {
            return None;
        }
        (wing_frac, engine_frac, fixed, payload / denom)
    } else {
        // Statistical regression plus optional wing/engine corrections: a fixed-point iteration
        // W0 = W_payload / (1 - f_fuel - f_lift - f_adj - We/W0(W0)) that converges to the
        // smallest root (the map is monotone for Roskam B < 1, contracting for Raymer C < 0).
        // With the structures weight model the box and shell enter as one more empty fraction
        // `gm delta(W0) / W0` (for the simple model the statistical part is the fixed terms).
        let simple = model.is_simple();
        let simple_fixed = masses.fixed_fraction * d.fixed_fraction_factor * tech.systems_factor;
        let adj = model.adjust();
        let wing_adj = adj.reference_wing_loading.map_or(0.0, |r| {
            masses.wing_mass_per_area
                * d.wing_mass_factor
                * tech.structure_factor
                * G0
                * (1.0 / ws - 1.0 / r)
        });
        let eng_adj = adj.reference_loading.map_or(0.0, |r| {
            (loading - r) / masses.engine_specific * tech.propulsion_factor
        });
        let base = if simple {
            1.0 - mission.fuel_fraction - gm * (simple_fixed + wing_frac + engine_frac + lift_frac)
        } else {
            1.0 - mission.fuel_fraction - gm * (lift_frac + wing_adj + eng_adj)
        };
        // A transport buildup at `w0`, with the component technology factors applied.
        let transport = |w0: f64| {
            let WeightModel::TorenbeekTransport(g) = model else {
                return None;
            };
            let p = g.parts(w0, ws, loading, payload);
            let wing = p.wing * d.wing_mass_factor * tech.structure_factor;
            let engine = p.power_plant * tech.propulsion_factor;
            let empty = wing
                + engine
                + p.other_structure * tech.structure_factor
                + p.systems_and_equipment * tech.systems_factor;
            Some((wing, engine, empty))
        };
        let frac = |w0: f64| {
            let stat = if simple {
                Some(0.0)
            } else if let Some((_, _, empty)) = transport(w0) {
                Some(empty / w0 * d.empty_weight_factor * gm)
            } else {
                model
                    .empty_fraction(w0)
                    .map(|f| f * d.empty_weight_factor * gm)
            };
            match st {
                None => stat,
                Some(_) => Some(stat? + gm * st_terms(w0)?.2 / w0),
            }
        };
        if !(base > 0.02) {
            return None;
        }
        // A buildup has parts that do not shrink with the aircraft, so the iteration below, which
        // starts small, would give up: bracket the smallest root of `base - frac(w) = payload / w`.
        let start = if matches!(model, WeightModel::TorenbeekTransport(_)) {
            let short = |w: f64| frac(w).map(|f| base - f - payload / w);
            let mut lo = payload / base;
            let mut f_lo = short(lo)?;
            let mut bracket = None;
            while lo < 1.0e7 && bracket.is_none() {
                let next = lo * 1.3;
                let f_next = short(next)?;
                if f_next >= 0.0 {
                    bracket = Some((next, f_next));
                } else {
                    (lo, f_lo) = (next, f_next);
                }
            }
            // Regula falsi with the Illinois correction.
            let (mut hi, mut f_hi) = bracket?;
            let mut x = hi;
            for _ in 0..60 {
                x = (lo * f_hi - hi * f_lo) / (f_hi - f_lo);
                let fx = short(x)?;
                if fx.abs() < 1e-12 || hi - lo < 1e-9 * hi {
                    break;
                }
                if fx < 0.0 {
                    (lo, f_lo) = (x, fx);
                    f_hi *= 0.5;
                } else {
                    (hi, f_hi) = (x, fx);
                    f_lo *= 0.5;
                }
            }
            x
        } else {
            payload / base
        };
        let mut w = start;
        let steps = if matches!(model, WeightModel::TorenbeekTransport(_)) {
            0 // the bisection above already has the root
        } else {
            200
        };
        for i in 0..steps {
            let denom = base - frac(w)?;
            if !(denom > 0.02) {
                return None;
            }
            let next = payload / denom;
            if !next.is_finite() || next > 1.0e9 {
                return None;
            }
            // Mean of the old and new iterate damps the oscillation of decreasing maps.
            let mixed = if i < 3 { next } else { 0.5 * (w + next) };
            let done = (next - w).abs() < 1e-9 * w;
            w = mixed;
            if done {
                break;
            }
        }
        let denom = base - frac(w)?;
        if !(denom > 0.02) {
            return None;
        }
        let w0 = payload / denom;
        if simple {
            // Structures weight model on the simple closure: box as the wing, shell added to the fixed mass.
            let (bx, sh, _) = st_terms(w0)?;
            let fr = st.map_or(0.0, |s| {
                if s.has_fuselage() {
                    s.spec.fuselage_statistical_fraction
                } else {
                    0.0
                }
            });
            (bx / w0, engine_frac, simple_fixed + sh / w0 - fr, w0)
        } else {
            // The regression gives only the total empty weight (net of the optional corrections).
            // Split it for reporting using the plain wing and engine estimates (never negative);
            // the remainder is "other empty". If the plain estimates exceed 90 percent of the total
            // they are scaled down so every item stays positive. The total is unchanged.
            let total = frac(w0)? / gm + wing_adj + eng_adj;
            let built = transport(w0);
            let engine_frac = built.map_or(engine_frac, |(_, e, _)| e / w0);
            let wing_frac = built.map_or(wing_frac, |(w, _, _)| w / w0);
            let wing_rep = match st_terms(w0) {
                Some((bx, _, _)) => bx / w0,
                None => wing_frac.max(0.0),
            };
            let (mut wf, mut ef) = (wing_rep, engine_frac.max(0.0));
            if wf + ef > 0.9 * total {
                let k = 0.9 * total / (wf + ef);
                wf *= k;
                ef *= k;
            }
            (wf, ef, total - wf - ef, w0)
        }
    };
    let fuel = w0 * mission.fuel_fraction;
    let growth = w0 * tech.growth_margin * (fixed_frac + wing_frac + engine_frac + lift_frac);
    let wing = w0 * wing_frac;
    let engine = w0 * engine_frac;
    let fixed = w0 * fixed_frac;
    let lift_system = w0 * lift_frac;
    Some(Core {
        w0,
        payload,
        fuel,
        wing,
        engine,
        fixed,
        lift_system,
        growth,
        empty: wing + engine + fixed + lift_system + growth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Qty;

    #[test]
    fn weights_sum_to_takeoff() {
        let m = Masses {
            payload: Qty(1500.0),
            fixed_fraction: 0.25,
            wing_mass_per_area: 35.0,
            engine_specific: 7.0,
            fuel_reserve_factor: 1.06,
        };
        let aero = Aero {
            cd0: 0.02,
            k1: 0.1,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Fixed {
            name: "f".into(),
            fraction: 0.95,
        }];
        let s = size(&m, &seg, &aero, 3500.0, 0.8).unwrap();
        assert!((s.payload + s.fuel + s.empty - s.w0).abs() < 1e-6);
    }

    fn tech_case(t: crate::technology::Technology) -> Sized {
        let m = Masses {
            payload: Qty(1500.0),
            fixed_fraction: 0.25,
            wing_mass_per_area: 35.0,
            engine_specific: 7.0,
            fuel_reserve_factor: 1.06,
        };
        let aero = Aero {
            cd0: 0.02,
            k1: 0.1,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Fixed {
            name: "f".into(),
            fraction: 0.95,
        }];
        let lay = ResolvedLayout {
            tech: t,
            ..Default::default()
        };
        size_with(&m, &WeightModel::Simple, &lay, &seg, &aero, 3500.0, 0.8).unwrap()
    }

    #[test]
    fn growth_margin_is_a_fraction_of_empty_and_closes() {
        let base = tech_case(Default::default());
        let g = tech_case(crate::technology::Technology {
            growth_margin: 0.05,
            ..Default::default()
        });
        assert!((g.growth - 0.05 * (g.wing + g.engine + g.fixed + g.lift_system)).abs() < 1e-9);
        assert!((g.payload + g.fuel + g.empty - g.w0).abs() < 1e-6);
        assert!(g.w0 > base.w0 && base.growth == 0.0);
    }

    #[test]
    fn component_factors_scale_their_masses() {
        let t = crate::technology::Technology {
            structure_factor: 0.9,
            propulsion_factor: 0.8,
            systems_factor: 0.95,
            growth_margin: 0.0,
        };
        let s = tech_case(t);
        // Fractions of W0 scale exactly; the closure then changes W0, so compare fractions.
        let b = tech_case(Default::default());
        assert!(((s.wing / s.w0) / (b.wing / b.w0) - 0.9).abs() < 1e-12);
        assert!(((s.engine / s.w0) / (b.engine / b.w0) - 0.8).abs() < 1e-12);
        assert!(((s.fixed / s.w0) / (b.fixed / b.w0) - 0.95).abs() < 1e-12);
        assert!(s.w0 < b.w0);
    }

    #[test]
    fn diverges_for_absurd_engine() {
        let m = Masses {
            payload: Qty(1500.0),
            fixed_fraction: 0.25,
            wing_mass_per_area: 35.0,
            engine_specific: 7.0,
            fuel_reserve_factor: 1.06,
        };
        let aero = Aero {
            cd0: 0.02,
            k1: 0.1,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        assert!(size(&m, &[], &aero, 3500.0, 10.0).is_none());
    }

    fn st_case(
        model: &WeightModel,
        spec: crate::structures::StructuresSpec,
        tech: crate::technology::Technology,
        loads: Option<crate::loads::LoadsSpec>,
    ) -> (Sized, f64) {
        let m = Masses {
            payload: Qty(400.0),
            fixed_fraction: 0.30,
            wing_mass_per_area: 12.0,
            engine_specific: 75.0,
            fuel_reserve_factor: 1.1,
        };
        let aero = Aero {
            cd0: 0.025,
            k1: 0.075,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.7,
            cl_max_landing: 2.0,
            delta_cd0_takeoff: 0.012,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Fixed {
            name: "f".into(),
            fraction: 0.85,
        }];
        let lay = ResolvedLayout {
            tech,
            structures: Some(crate::structures_weight::StructuresSizing { spec, loads }),
            ..Default::default()
        };
        let ws = 1200.0;
        (
            size_with(&m, model, &lay, &seg, &aero, ws, 0.1).unwrap(),
            ws,
        )
    }

    /// The closure closes on the structures result at the converged weight, for the simple model
    /// and for a regression, with a fuselage, a technology factor and a gust-driven load factor.
    #[test]
    fn structures_weight_model_closes_on_the_structures_result() {
        let spec = crate::structures::StructuresSpec {
            use_in_sizing: true,
            aspect_ratio: 7.5,
            wing_non_optimum_factor: 2.2,
            fuselage_length_m: Some(8.0),
            fuselage_diameter_m: Some(1.3),
            fuselage_statistical_fraction: 0.05,
            ..Default::default()
        };
        let loads: crate::loads::LoadsSpec =
            toml::from_str("category = \"ga_normal\"\nvc_eas_ms = 60.0\naspect_ratio = 7.5\n")
                .unwrap();
        let tech = crate::technology::Technology {
            structure_factor: 0.9,
            growth_margin: 0.05,
            ..Default::default()
        };
        let reg = WeightModel::Raymer {
            class: crate::weights::RaymerClass::GaSingleEngine,
            composite: false,
            variable_sweep: false,
            adjust: Default::default(),
        };
        for model in [WeightModel::Simple, reg] {
            let (s, ws) = st_case(&model, spec.clone(), tech, Some(loads.clone()));
            assert!((s.payload + s.fuel + s.empty - s.w0).abs() < 1e-6 * s.w0);
            let n = crate::structures_weight::gust_limit(&loads, s.w0, ws, 1.4).unwrap();
            let r = spec.size(s.w0, s.w0 * G0 / ws, Some(n)).unwrap();
            let wing = tech.structure_factor * r.wing.box_kg;
            assert!((s.wing - wing).abs() < 1e-6 * wing, "{} vs {wing}", s.wing);
            if model.is_simple() {
                let shell = tech.structure_factor * r.fuselage.unwrap().shell_kg;
                let fixed = (0.30 - 0.05) * s.w0 + shell;
                assert!(
                    (s.fixed - fixed).abs() < 1e-6 * fixed,
                    "{} vs {fixed}",
                    s.fixed
                );
            }
        }
    }
}
