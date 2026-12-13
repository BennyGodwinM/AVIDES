//! Real-aircraft comparison of the statistical empty-weight models against published figures.
//!
//! Data are rounded manufacturer or operator figures (maximum takeoff weight and typical empty or
//! operating empty weight). They are approximate, so treat the residuals as scatter of the
//! statistical method, not as an error of the code: Raymer's Table 3.1 and Roskam's Table 2.15
//! are regressions over historical aircraft and are expected to miss individual types by 5 to 30
//! percent. The test pins the bands so a code change that moves a prediction is caught, and
//! writes the residual table that docs/about/validation.md reproduces.

use acd_core::weights::{RaymerClass, RoskamClass, WeightModel};

struct Ref {
    name: &'static str,
    mtow_kg: f64,
    empty_kg: f64,
    raymer: RaymerClass,
    roskam: RoskamClass,
    /// Allowed |residual| for each model, fraction.
    band_raymer: f64,
    band_roskam: f64,
}

const REFS: &[Ref] = &[
    Ref {
        name: "Cessna 172S (GA single piston)",
        mtow_kg: 1157.0,
        empty_kg: 757.0,
        raymer: RaymerClass::GaSingleEngine,
        roskam: RoskamClass::TrainerPistonProp,
        band_raymer: 0.20,
        band_roskam: 0.40,
    },
    Ref {
        name: "Boeing 737-800 (jet transport)",
        mtow_kg: 79_016.0,
        empty_kg: 41_413.0,
        raymer: RaymerClass::JetTransport,
        roskam: RoskamClass::TransportJet,
        band_raymer: 0.12,
        band_roskam: 0.25,
    },
    Ref {
        name: "Northrop T-38A (jet trainer)",
        mtow_kg: 5_485.0,
        empty_kg: 3_270.0,
        raymer: RaymerClass::JetTrainer,
        roskam: RoskamClass::FighterJetClean,
        band_raymer: 0.20,
        band_roskam: 0.30,
    },
    Ref {
        name: "General Dynamics F-16C (jet fighter)",
        mtow_kg: 19_187.0,
        empty_kg: 8_573.0,
        raymer: RaymerClass::JetFighter,
        roskam: RoskamClass::FighterJetExternalLoad,
        band_raymer: 0.40,
        band_roskam: 0.30,
    },
];

#[test]
fn empty_weight_models_against_published_aircraft() {
    let mut table = String::from(
        "| Aircraft | MTOW (kg) | Empty (kg) | Raymer (kg) | Residual | Roskam (kg) | Residual |\n|---|---|---|---|---|---|---|\n",
    );
    for r in REFS {
        let raymer = WeightModel::Raymer {
            class: r.raymer,
            composite: false,
            variable_sweep: false,
            adjust: Default::default(),
        };
        let roskam = WeightModel::Roskam {
            class: r.roskam,
            adjust: Default::default(),
        };
        let we_r = raymer.empty_fraction(r.mtow_kg).unwrap() * r.mtow_kg;
        let we_k = roskam.empty_fraction(r.mtow_kg).unwrap() * r.mtow_kg;
        let res_r = (we_r - r.empty_kg) / r.empty_kg;
        let res_k = (we_k - r.empty_kg) / r.empty_kg;
        table += &format!(
            "| {} | {:.0} | {:.0} | {:.0} | {:+.1}% | {:.0} | {:+.1}% |\n",
            r.name,
            r.mtow_kg,
            r.empty_kg,
            we_r,
            res_r * 100.0,
            we_k,
            res_k * 100.0
        );
        assert!(
            res_r.abs() <= r.band_raymer,
            "{}: Raymer {res_r:+.3}",
            r.name
        );
        assert!(
            res_k.abs() <= r.band_roskam,
            "{}: Roskam {res_k:+.3}",
            r.name
        );
    }
    println!("{table}");
}
