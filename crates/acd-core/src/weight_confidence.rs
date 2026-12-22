//! How far a sized takeoff mass can be trusted. The closure is `W0 = payload / (1 - fuel fraction -
//! empty fraction)`, so when payload is a small share of takeoff mass a small error in the empty
//! weight becomes a large error in `W0`. [`notes`] says so for the design point, and for a fitted
//! weight row also gives the takeoff mass at one rms of the sample's scatter either way.

use crate::constraints::Aero;
use crate::layout::ResolvedLayout;
use crate::project::Project;
use crate::sizing::{size_with, Sized};
use crate::weights::{WeightModel, TRANSPORT_RMS};
use acd_units::Dim;

/// Every note starts with this.
pub const PREFIX: &str = "Weight confidence";

/// Payload share of takeoff mass below which the sensitivity is reported.
pub const SENSITIVE_PAYLOAD_FRACTION: f64 = 0.15;

/// Takeoff mass at the same `(ws, loading)` with the empty-weight fraction raised by `delta`.
fn with_more_empty(
    p: &Project,
    lay: &ResolvedLayout,
    aero: &Aero,
    ws: f64,
    loading: f64,
    s: &Sized,
    delta: f64,
) -> Option<f64> {
    let mut masses = p.masses.clone();
    let mut lay = lay.clone();
    if p.weight_model.is_simple() {
        masses.fixed_fraction += delta;
    } else {
        lay.deltas.empty_weight_factor *= 1.0 + delta / (s.empty / s.w0);
    }
    size_with(
        &masses,
        &p.weight_model,
        &lay,
        &p.mission,
        aero,
        ws,
        loading,
    )
    .map(|x| x.w0)
}

/// Notes for the sized design `s` at `(ws, loading)`. Empty when nothing is worth saying.
pub fn notes(
    p: &Project,
    lay: &ResolvedLayout,
    aero: &Aero,
    ws: f64,
    loading: f64,
    s: &Sized,
) -> Vec<String> {
    let mut out = Vec::new();
    let share = s.payload / s.w0;
    if share > 0.0 && share < SENSITIVE_PAYLOAD_FRACTION {
        let effect = match with_more_empty(p, lay, aero, ws, loading, s, 0.01) {
            Some(w) => format!(
                "raises takeoff mass by about {:.0} percent",
                100.0 * (w / s.w0 - 1.0)
            ),
            None => "stops the weight from closing".to_string(),
        };
        out.push(format!(
            "{PREFIX}: low. Payload is only {:.0} percent of takeoff mass, so one point more empty-weight fraction {effect}.",
            100.0 * share
        ));
    }
    if let WeightModel::Fitted { class, adjust } = p.weight_model {
        let r = class.row();
        let at = |k: f64| {
            let model = WeightModel::RaymerCustom {
                a: r.a * k,
                c: r.c,
                composite: false,
                variable_sweep: false,
                adjust,
            };
            size_with(&p.masses, &model, lay, &p.mission, aero, ws, loading).map(|x| x.w0)
        };
        let show = |w: Option<f64>| match w {
            Some(w) => {
                let (v, unit) = p.units.show(Dim::Mass, w);
                format!("{v:.0} {unit} ({:+.0} percent)", 100.0 * (w / s.w0 - 1.0))
            }
            None => "no closing weight".to_string(),
        };
        out.push(format!(
            "{PREFIX}: the {} aircraft behind this empty-weight fit scatter {:.1} percent (rms) about it. At that much lighter or heavier than the fit, takeoff mass is {} to {}.",
            r.n,
            100.0 * r.rms,
            show(at(1.0 - r.rms)),
            show(at(1.0 + r.rms))
        ));
    }
    if let WeightModel::TorenbeekTransport(_) = p.weight_model {
        let e = s.empty / s.w0;
        let show = |k: f64| match with_more_empty(p, lay, aero, ws, loading, s, k * e) {
            Some(w) => {
                let (v, unit) = p.units.show(Dim::Mass, w);
                format!("{v:.0} {unit} ({:+.0} percent)", 100.0 * (w / s.w0 - 1.0))
            }
            None => "no closing weight".to_string(),
        };
        out.push(format!(
            "{PREFIX}: this weight buildup is {:.1} percent (rms) off published empty weights of 54 airliners. With the empty weight that much lower or higher, takeoff mass is {} to {}.",
            100.0 * TRANSPORT_RMS,
            show(-TRANSPORT_RMS),
            show(TRANSPORT_RMS)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solve::solve;
    use crate::weights::{Adjust, FittedClass};

    fn project(payload_kg: f64) -> Project {
        let mut p =
            Project::from_toml(include_str!("../../../examples/class_transport.toml")).unwrap();
        p.masses.payload.0 = payload_kg;
        p.weight_model = WeightModel::Fitted {
            class: FittedClass::JetAirliner,
            adjust: Adjust::default(),
        };
        p
    }

    #[test]
    fn fitted_design_reports_a_band_around_the_answer() {
        let p = project(15_000.0);
        let sol = solve(&p);
        let n: Vec<_> = sol.notes.iter().filter(|n| n.starts_with(PREFIX)).collect();
        let band = n.iter().find(|n| n.contains("scatter")).expect("band note");
        assert!(
            band.contains("(-") && band.contains("(+") || band.contains("no closing"),
            "{band}"
        );
    }

    #[test]
    fn sensitivity_matches_a_resolve_of_the_closure() {
        let p = project(15_000.0);
        let d = solve(&p).design.unwrap();
        let res = p.resolve();
        let w =
            with_more_empty(&p, &res.layout, &res.aero, d.ws, d.loading, &d.sized, 0.01).unwrap();
        // More empty weight means more takeoff mass, by more than the point itself.
        assert!(w / d.sized.w0 > 1.01, "{}", w / d.sized.w0);
    }
}
