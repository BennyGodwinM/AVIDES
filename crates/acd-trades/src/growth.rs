//! Takeoff-weight growth and trade factors, "what drives my weight".
//!
//! At a fixed design point `(W/S, T/W)` the weight closure is
//! `W0 = W_payload / (1 - f_fuel - f_empty-ish terms)`. The partial derivatives of `W0` with
//! respect to payload, empty weight, fuel fraction, range, endurance, L/D and SFC are the growth
//! factors of Roskam, *Airplane Design* Part I, Sec. 2.7 (Eqs. 2.27, 2.29, 2.42 to 2.44, Table
//! 2.20) and the growth-sensitivity trade studies of Raymer, *Aircraft Design: A Conceptual
//! Approach*, Sec. 19.5 (pp. 724 to 725, Table 19.1: dead weight, CD0, K, CLmax, thrust, SFC),
//! which Raymer sets against the sizing of Ch. 3. Here the closure is the project's own weight model,
//! so the factors are exact for the model in use; for the default `simple` model they also have
//! closed forms, returned in `closed_form` and checked in the tests.
//!
//! Elasticities `(dW0/dy) (y/W0)` are dimensionless: a 1 percent change of `y` changes `W0` by
//! that many percent, so they rank the drivers on one scale.

use crate::eval::{evaluate, DesignMode};
use crate::TradeError;
use acd_core::mission::{fuel_fraction, Segment};
use acd_core::sizing::size_core;
use acd_core::units::Dim;
use acd_core::Project;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Driver {
    Payload,
    EmptyWeight,
    FuelFraction,
    Range,
    Endurance,
    LiftToDrag,
    Sfc,
    WingMass,
    EngineSpecific,
    ReserveFactor,
}

impl Driver {
    pub const ALL: [Driver; 10] = [
        Driver::Payload,
        Driver::EmptyWeight,
        Driver::FuelFraction,
        Driver::Range,
        Driver::Endurance,
        Driver::LiftToDrag,
        Driver::Sfc,
        Driver::WingMass,
        Driver::EngineSpecific,
        Driver::ReserveFactor,
    ];
}

#[derive(Clone, Debug, Serialize)]
pub struct GrowthFactor {
    pub driver: Driver,
    pub label: &'static str,
    /// Plain-text partial, e.g. `dW0/dW_PL`.
    pub symbol: &'static str,
    /// Reference value `y` of the driver (SI; for ratios and multipliers, the dimensionless value).
    pub y0: f64,
    /// Step the headline value refers to, in SI (`per_dim` says how to display it).
    pub per: f64,
    #[serde(skip)]
    pub per_dim: Option<Dim>,
    /// Text for the step: "1 kg of payload", "100 km of range", "0.01 of fuel fraction", ...
    pub per_label: &'static str,
    /// Change of takeoff mass (kg) for a step of `per` (for payload and empty weight: kg per kg).
    pub d_w0: f64,
    /// `(dW0/dy) (y / W0)`: percent change of W0 per percent change of y.
    pub elasticity: f64,
    /// Closed-form value of `d_w0` for the simple weight model (None for statistical models).
    pub closed_form: Option<f64>,
    /// Book reference.
    pub source: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Growth {
    /// Design point the partials are taken at.
    pub ws: f64,
    pub loading: f64,
    pub w0: f64,
    pub empty: f64,
    pub payload: f64,
    pub fuel_fraction: f64,
    pub factors: Vec<GrowthFactor>,
    /// Indices into `factors`, largest `|elasticity|` first: the ranking of what drives weight.
    pub ranking: Vec<usize>,
}

struct Point {
    w0: f64,
    empty: f64,
}

/// Size at a fixed `(ws, loading)` after applying `tweak` to the project, the resolved layout
/// deltas and the mission fuel fraction.
fn closure(
    p: &Project,
    ws: f64,
    loading: f64,
    tweak: impl Fn(&mut Project, &mut acd_core::layout::ResolvedLayout, &mut Option<f64>),
) -> Option<Point> {
    let mut q = p.clone();
    let mut lay = q.layout.resolve(&q.propulsion);
    let mut ff = None;
    tweak(&mut q, &mut lay, &mut ff);
    let aero = lay.apply_aero(&q.effective_aero());
    let ff = ff.unwrap_or_else(|| {
        fuel_fraction(&q.mission, &aero, ws, q.masses.fuel_reserve_factor).fuel_fraction
    });
    let c = size_core(&q.masses, &q.weight_model, &lay, ff, &aero, ws, loading)?;
    Some(Point {
        w0: c.w0,
        empty: c.empty,
    })
}

fn scale_segments(p: &mut Project, f: f64, range: bool, endurance: bool, sfc: bool) {
    for s in &mut p.mission {
        match s {
            Segment::Cruise {
                range: r, sfc: c, ..
            } => {
                if range {
                    r.0 *= f;
                }
                if sfc {
                    c.0 *= f;
                }
            }
            Segment::Loiter {
                endurance: e,
                sfc: c,
                ..
            } => {
                if endurance {
                    e.0 *= f;
                }
                if sfc {
                    c.0 *= f;
                }
            }
            Segment::Combat { sfc: c, .. } | Segment::Hover { sfc: c, .. } => {
                if sfc {
                    c.0 *= f;
                }
            }
            Segment::Fixed { .. } | Segment::Climb { .. } => {}
        }
    }
}

fn scale_ld(p: &mut Project, f: f64) {
    let mut a = p.effective_aero();
    a.cd0 /= f;
    a.k1 /= f;
    a.k2 /= f;
    a.delta_cd0_takeoff /= f;
    p.aero = a;
    p.aero_buildup = None;
    p.aero_cfd = None;
}

/// `X_i = -ln(W_end/W_start)` of every Breguet segment of the mission at the design point.
fn breguet_x(p: &Project, ws: f64) -> (f64, f64, f64, f64, f64, f64) {
    let aero = p.resolve().aero;
    let m = fuel_fraction(&p.mission, &aero, ws, p.masses.fuel_reserve_factor);
    let (mut xc, mut xl, mut xo) = (0.0, 0.0, 0.0);
    for (s, r) in p.mission.iter().zip(&m.segments) {
        match s {
            Segment::Cruise { .. } => xc += -r.fraction.ln(),
            Segment::Loiter { .. } => xl += -r.fraction.ln(),
            // Combat and hover burn fuel in proportion to SFC but do not depend on L/D.
            Segment::Combat { .. } | Segment::Hover { .. } => xo += -r.fraction.ln(),
            Segment::Fixed { .. } | Segment::Climb { .. } => {}
        }
    }
    (
        xc,
        xl,
        xo,
        m.end_fraction,
        m.fuel_fraction,
        p.masses.fuel_reserve_factor,
    )
}

/// Reference (largest-burn) segment's L/D and SFC (1/s).
fn reference_segment(p: &Project, ws: f64) -> (f64, f64) {
    let aero = p.resolve().aero;
    let m = fuel_fraction(&p.mission, &aero, ws, p.masses.fuel_reserve_factor);
    let mut best: Option<(f64, f64, f64)> = None;
    for (s, r) in p.mission.iter().zip(&m.segments) {
        let sfc = match s {
            Segment::Cruise { sfc, .. } | Segment::Loiter { sfc, .. } => sfc.0,
            _ => continue,
        };
        if let Some(ld) = r.l_over_d {
            if best.is_none_or(|(f, _, _)| r.fraction < f) {
                best = Some((r.fraction, ld, sfc));
            }
        }
    }
    best.map(|(_, ld, c)| (ld, c))
        .unwrap_or((f64::NAN, f64::NAN))
}

/// Compute the growth factors at `at = (W/S, loading)`, or at the optimum design when `None`.
pub fn growth(p: &Project, at: Option<(f64, f64)>) -> Result<Growth, TradeError> {
    let (ws, loading) = match at {
        Some(a) => a,
        None => {
            let o = evaluate(p, DesignMode::Optimum)
                .ok_or_else(|| TradeError("no feasible design to take the partials at".into()))?;
            (o.ws, o.loading)
        }
    };
    let base = closure(p, ws, loading, |_, _, _| {}).ok_or_else(|| {
        TradeError("the weight closure does not converge at this design point".into())
    })?;
    let simple = p.weight_model.is_simple();
    let h = 1.0e-4;
    // dW0/df and dEmpty/df at f = 1 for a tweak parameterised by the scale f.
    let deriv = |t: &dyn Fn(
        &mut Project,
        &mut acd_core::layout::ResolvedLayout,
        &mut Option<f64>,
        f64,
    )|
     -> Option<(f64, f64)> {
        let hi = closure(p, ws, loading, |q, l, ff| t(q, l, ff, 1.0 + h))?;
        let lo = closure(p, ws, loading, |q, l, ff| t(q, l, ff, 1.0 - h))?;
        Some((
            (hi.w0 - lo.w0) / (2.0 * h),
            (hi.empty - lo.empty) / (2.0 * h),
        ))
    };
    let (xc, xl, xo, beta, ff0, res) = breguet_x(p, ws);
    let (ld_ref, sfc_ref) = reference_segment(p, ws);
    let w0 = base.w0;
    let pl = p.masses.payload.0;
    let total_range: f64 = p
        .mission
        .iter()
        .map(|s| match s {
            Segment::Cruise { range, .. } => range.0,
            _ => 0.0,
        })
        .sum();
    let total_end: f64 = p
        .mission
        .iter()
        .map(|s| match s {
            Segment::Loiter { endurance, .. } => endurance.0,
            _ => 0.0,
        })
        .sum();
    let mut out: Vec<GrowthFactor> = Vec::new();

    // Payload: W0 is proportional to payload for the simple model (Roskam Eq. 2.27).
    if let Some((d, _)) = deriv(&|q, _, _, f| q.masses.payload.0 = pl * f) {
        out.push(GrowthFactor {
            driver: Driver::Payload,
            label: "Payload",
            symbol: "dW0/dW_PL",
            y0: pl,
            per: 1.0,
            per_dim: None,
            per_label: "1 kg of payload",
            d_w0: d / pl,
            elasticity: d / w0,
            closed_form: simple.then_some(w0 / pl),
            source: "Roskam Part I Sec. 2.7.2, Eq. 2.27; Raymer Sec. 19.5 growth sensitivities",
        });
    }
    // Empty weight: the empty-weight terms that scale with W0 are raised, W0 is re-closed, and the
    // ratio is taken against the resulting change of total empty weight (Roskam Eq. 2.29).
    if let Some((d, de)) = deriv(&|_, l, _, f| {
        l.deltas.fixed_fraction_factor *= f;
        l.deltas.empty_weight_factor *= f;
    }) {
        if de.abs() > 0.0 {
            out.push(GrowthFactor {
                driver: Driver::EmptyWeight,
                label: "Empty weight",
                symbol: "dW0/dWE",
                y0: base.empty,
                per: 1.0,
                per_dim: None,
                per_label: "1 kg of empty weight",
                d_w0: d / de,
                elasticity: d / de * base.empty / w0,
                closed_form: simple.then_some(1.0 / (1.0 - ff0)),
                source: "Roskam Part I Sec. 2.7.3, Eq. 2.29; Raymer Sec. 19.5 (dead weight)",
            });
        }
    }
    if let Some((d, _)) = deriv(&|_, _, ff, f| {
        let aero = p.resolve().aero;
        let b = fuel_fraction(&p.mission, &aero, ws, p.masses.fuel_reserve_factor).fuel_fraction;
        *ff = Some(b * f);
    }) {
        out.push(GrowthFactor {
            driver: Driver::FuelFraction,
            label: "Fuel fraction",
            symbol: "dW0/d(Wf/W0)",
            y0: ff0,
            per: 0.01,
            per_dim: None,
            per_label: "0.01 of fuel fraction",
            d_w0: d / ff0 * 0.01,
            elasticity: d / w0,
            closed_form: simple.then_some(w0 * w0 / pl * 0.01),
            source: "Roskam Part I Eq. 2.26 with Eq. 2.22; Raymer Sec. 3.4 fuel fractions",
        });
    }
    // Breguet partials (Roskam Eqs. 2.42 to 2.44 and Table 2.20): a scale factor on every segment.
    // The closed forms treat each segment's L/D as independent of the others. A cruise L/D
    // depends on the weight at its start, so they are exact only with a single cruise segment
    // that no loiter precedes (the usual range-plus-reserve mission).
    let exact = {
        let first_cruise = p
            .mission
            .iter()
            .position(|s| matches!(s, Segment::Cruise { .. }));
        let n_cruise = p
            .mission
            .iter()
            .filter(|s| matches!(s, Segment::Cruise { .. }))
            .count();
        let loiter_before = p
            .mission
            .iter()
            .take(first_cruise.unwrap_or(0))
            .any(|s| matches!(s, Segment::Loiter { .. }));
        simple && n_cruise <= 1 && !loiter_before
    };
    let k = w0 * w0 / pl * res * beta;
    if total_range > 0.0 {
        if let Some((d, _)) = deriv(&|q, _, _, f| scale_segments(q, f, true, false, false)) {
            out.push(GrowthFactor {
                driver: Driver::Range,
                label: "Range",
                symbol: "dW0/dR",
                y0: total_range,
                per: 100_000.0,
                per_dim: Some(Dim::Length),
                per_label: "100 km of range",
                d_w0: d / total_range * 100_000.0,
                elasticity: d / w0,
                closed_form: exact.then_some(k * xc / total_range * 100_000.0),
                source: "Roskam Part I Eq. 2.42, Table 2.20; Breguet range",
            });
        }
    }
    if total_end > 0.0 {
        if let Some((d, _)) = deriv(&|q, _, _, f| scale_segments(q, f, false, true, false)) {
            out.push(GrowthFactor {
                driver: Driver::Endurance,
                label: "Endurance",
                symbol: "dW0/dE",
                y0: total_end,
                per: 3600.0,
                per_dim: Some(Dim::Time),
                per_label: "1 h of endurance",
                d_w0: d / total_end * 3600.0,
                elasticity: d / w0,
                closed_form: exact.then_some(k * xl / total_end * 3600.0),
                source: "Roskam Part I Eq. 2.43, Table 2.20; Breguet endurance",
            });
        }
    }
    if ld_ref.is_finite() && xc + xl > 0.0 {
        if let Some((d, _)) = deriv(&|q, _, _, f| scale_ld(q, f)) {
            out.push(GrowthFactor {
                driver: Driver::LiftToDrag,
                label: "Lift-to-drag ratio",
                symbol: "dW0/d(L/D)",
                y0: ld_ref,
                per: 1.0,
                per_dim: None,
                per_label: "1 unit of L/D (every segment scaled together)",
                d_w0: d / ld_ref,
                elasticity: d / w0,
                closed_form: exact.then_some(-k * (xc + xl) / ld_ref),
                source: "Roskam Part I Sec. 2.7.4, Eq. 2.42 and Table 2.20 (L/D partial)",
            });
        }
        if let Some((d, _)) = deriv(&|q, _, _, f| scale_segments(q, f, false, false, true)) {
            out.push(GrowthFactor {
                driver: Driver::Sfc,
                label: "Specific fuel consumption",
                symbol: "dW0/dc",
                y0: sfc_ref,
                per: 0.1 / 3600.0,
                per_dim: Some(Dim::Sfc),
                per_label: "0.1 per hour of SFC (every segment scaled together)",
                d_w0: d / sfc_ref * 0.1 / 3600.0,
                elasticity: d / w0,
                closed_form: exact.then_some(k * (xc + xl + xo) / sfc_ref * 0.1 / 3600.0),
                source: "Roskam Part I Sec. 2.7.4, Eq. 2.42 and Table 2.20 (cj and cp partials)",
            });
        }
    }
    // Model parameters that are not in the books' list but drive weight just as much.
    let (wm, es, rf) = (
        p.masses.wing_mass_per_area,
        p.masses.engine_specific,
        p.masses.fuel_reserve_factor,
    );
    if simple {
        if let Some((d, _)) = deriv(&|q, _, _, f| q.masses.wing_mass_per_area = wm * f) {
            out.push(GrowthFactor {
                driver: Driver::WingMass,
                label: "Wing mass per area",
                symbol: "dW0/dc_w",
                y0: wm,
                per: 1.0,
                per_dim: None,
                per_label: "1 kg/m2 of wing mass per area",
                d_w0: d / wm,
                elasticity: d / w0,
                closed_form: None,
                source: "Project weight model",
            });
        }
        if let Some((d, _)) = deriv(&|q, _, _, f| q.masses.engine_specific = es * f) {
            out.push(GrowthFactor {
                driver: Driver::EngineSpecific,
                label: "Engine specific T/W (P/W)",
                symbol: "dW0/d(T/W)_eng",
                y0: es,
                per: 1.0,
                per_dim: None,
                per_label: "1 unit of engine specific T/W (P/W)",
                d_w0: d / es,
                elasticity: d / w0,
                closed_form: None,
                source: "Project weight model",
            });
        }
    }
    if let Some((d, _)) = deriv(&|q, _, _, f| q.masses.fuel_reserve_factor = rf * f) {
        out.push(GrowthFactor {
            driver: Driver::ReserveFactor,
            label: "Fuel reserve factor",
            symbol: "dW0/d(reserve)",
            y0: rf,
            per: 0.01,
            per_dim: None,
            per_label: "0.01 of reserve factor (1 percent of burned fuel)",
            d_w0: d / rf * 0.01,
            elasticity: d / w0,
            closed_form: None,
            source: "Roskam Part I Eq. 2.18 (reserve fuel)",
        });
    }
    let mut ranking: Vec<usize> = (0..out.len()).collect();
    ranking.sort_by(|&a, &b| out[b].elasticity.abs().total_cmp(&out[a].elasticity.abs()));
    Ok(Growth {
        ws,
        loading,
        w0,
        empty: base.empty,
        payload: pl,
        fuel_fraction: ff0,
        factors: out,
        ranking,
    })
}

impl Growth {
    pub fn factor(&self, d: Driver) -> Option<&GrowthFactor> {
        self.factors.iter().find(|f| f.driver == d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    /// Every closed-form partial of the simple closure matches the finite difference.
    #[test]
    fn closed_forms_match_numeric_partials() {
        for text in [
            include_str!("../../../examples/fighter.toml"),
            include_str!("../../../examples/tactical_airlifter.toml"),
            include_str!("../../../examples/male_uav.toml"),
        ] {
            let p = Project::from_toml(text).unwrap();
            let g = growth(&p, None).unwrap();
            let mut n = 0;
            for f in &g.factors {
                if let Some(c) = f.closed_form {
                    n += 1;
                    let tol = 1e-5 * c.abs().max(1e-9);
                    assert!(
                        (f.d_w0 - c).abs() < tol,
                        "{}: numeric {} vs closed {}",
                        f.label,
                        f.d_w0,
                        c
                    );
                }
            }
            assert!(n >= 3, "expected several closed forms, got {n}");
        }
    }

    /// Single-cruise Breguet mission, hand calculation of Roskam's partials (Eqs. 2.26 to 2.44).
    #[test]
    fn breguet_range_partial_by_hand() {
        let text = include_str!("../../../examples/fighter.toml");
        let mut p = Project::from_toml(text).unwrap();
        p.mission = vec![
            Segment::Fixed {
                name: "start".into(),
                fraction: 0.97,
            },
            Segment::Cruise {
                name: "cruise".into(),
                range: acd_core::units::Qty(1_000_000.0),
                altitude: acd_core::units::Qty(10_000.0),
                mach: Some(0.8),
                speed: None,
                sfc: acd_core::units::Qty(0.6 / 3600.0),
            },
        ];
        p.validate().unwrap();
        let g = growth(&p, None).unwrap();
        let aero = p.resolve().aero;
        let m = fuel_fraction(&p.mission, &aero, g.ws, p.masses.fuel_reserve_factor);
        let ld = m.segments[1].l_over_d.unwrap();
        let x = -m.segments[1].fraction.ln();
        // Breguet: X = R c / (V L/D)
        let a = acd_core::atmosphere::isa(10_000.0);
        let v = 0.8 * a.sound_speed;
        assert!((x - 1_000_000.0 * 0.6 / 3600.0 / (v * ld)).abs() < 1e-12);
        let (w0, pl, res) = (g.w0, p.masses.payload.0, p.masses.fuel_reserve_factor);
        let beta = m.end_fraction;
        // dW0/dR = (W0^2/Wpl) res beta X / R, per 100 km
        let by_hand = w0 * w0 / pl * res * beta * x / 1_000_000.0 * 100_000.0;
        let f = g.factor(Driver::Range).unwrap();
        assert!(
            (f.d_w0 - by_hand).abs() < 1e-5 * by_hand,
            "{} vs {}",
            f.d_w0,
            by_hand
        );
        // L/D trade: dW0/d(L/D) = -(W0^2/Wpl) res beta X / (L/D)
        let ldf = g.factor(Driver::LiftToDrag).unwrap();
        let by_hand = -(w0 * w0 / pl) * res * beta * x / ld;
        assert!((ldf.d_w0 - by_hand).abs() < 1e-5 * by_hand.abs());
        // Breguet elasticities: SFC and range are mirror images, L/D is their negative.
        let e_r = g.factor(Driver::Range).unwrap().elasticity;
        let e_c = g.factor(Driver::Sfc).unwrap().elasticity;
        let e_l = ldf.elasticity;
        assert!((e_r - e_c).abs() < 1e-6 && (e_r + e_l).abs() < 1e-6);
    }

    /// Combat and hover segments burn fuel in proportion to SFC; the SFC partial includes them.
    #[test]
    fn combat_segment_enters_the_sfc_partial() {
        let mut p = fighter();
        p.mission = vec![
            Segment::Cruise {
                name: "out".into(),
                range: acd_core::units::Qty(500_000.0),
                altitude: acd_core::units::Qty(10_000.0),
                mach: Some(0.8),
                speed: None,
                sfc: acd_core::units::Qty(0.8 / 3600.0),
            },
            Segment::Combat {
                name: "combat".into(),
                duration: acd_core::units::Qty(300.0),
                thrust_ratio: 0.6,
                sfc: acd_core::units::Qty(1.8 / 3600.0),
            },
        ];
        p.validate().unwrap();
        let g = growth(&p, None).unwrap();
        let f = g.factor(Driver::Sfc).unwrap();
        let c = f.closed_form.expect("single cruise: closed form applies");
        assert!((f.d_w0 - c).abs() < 1e-5 * c.abs(), "{} vs {c}", f.d_w0);
    }

    #[test]
    fn growth_factors_exceed_one_and_rank() {
        let g = growth(&fighter(), None).unwrap();
        let pl = g.factor(Driver::Payload).unwrap();
        assert!(pl.d_w0 > 1.5, "payload growth {}", pl.d_w0);
        let we = g.factor(Driver::EmptyWeight).unwrap();
        assert!(we.d_w0 > 1.0 && we.d_w0 < pl.d_w0);
        for w in g.ranking.windows(2) {
            assert!(g.factors[w[0]].elasticity.abs() >= g.factors[w[1]].elasticity.abs());
        }
    }
}
