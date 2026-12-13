//! Real-aircraft comparison of the statistical empty-weight models against published figures.
//!
//! Every aircraft figure is taken from Roskam, *Airplane Design Part I*, Chapter 2 weight-data tables
//! (Table 2.4 single-engine propeller airplanes, Table 2.9 transport jets, Table 2.10 military
//! trainers, Table 2.11 fighters), in pounds as printed there. Roskam's tables carry typical airline
//! operating weight empty for transports.
//!
//! Independence: the Roskam Table 2.15 regression is a fit to these same tables, so its residuals
//! show how well the regression follows the data it was built from. Raymer's Table 3.1 comes from a
//! different data set, so its residuals are an external check. Types with no matching Roskam class
//! in the app are compared with Raymer only. The test pins a band for each residual and the
//! residual table in docs/about/validation.md reproduces its output.

use acd_core::weights::{RaymerClass, RoskamClass, WeightModel};

const LB: f64 = 0.45359237;

struct Ref {
    name: &'static str,
    source: &'static str,
    mtow_lb: f64,
    empty_lb: f64,
    raymer: RaymerClass,
    roskam: Option<RoskamClass>,
    band_raymer: f64,
    band_roskam: f64,
}

const REFS: &[Ref] = &[
    Ref {
        name: "Cessna Skyhawk II",
        source: "Roskam Part I Table 2.4",
        mtow_lb: 2_400.0,
        empty_lb: 1_427.0,
        raymer: RaymerClass::GaSingleEngine,
        roskam: None,
        band_raymer: 0.05,
        band_roskam: 0.0,
    },
    Ref {
        name: "Cessna Skylane RG",
        source: "Roskam Part I Table 2.4",
        mtow_lb: 3_100.0,
        empty_lb: 1_757.0,
        raymer: RaymerClass::GaSingleEngine,
        roskam: None,
        band_raymer: 0.05,
        band_roskam: 0.0,
    },
    Ref {
        name: "Boeing 737-300",
        source: "Roskam Part I Table 2.9",
        mtow_lb: 124_500.0,
        empty_lb: 69_930.0,
        raymer: RaymerClass::JetTransport,
        roskam: Some(RoskamClass::TransportJet),
        band_raymer: 0.15,
        band_roskam: 0.08,
    },
    Ref {
        name: "BAe Hawk Mk 1",
        source: "Roskam Part I Table 2.10",
        mtow_lb: 11_100.0,
        empty_lb: 8_040.0,
        raymer: RaymerClass::JetTrainer,
        roskam: None,
        band_raymer: 0.2,
        band_roskam: 0.0,
    },
    Ref {
        name: "General Dynamics F-16A (clean)",
        source: "Roskam Part I Table 2.11",
        mtow_lb: 23_810.0,
        empty_lb: 15_586.0,
        raymer: RaymerClass::JetFighter,
        roskam: Some(RoskamClass::FighterJetClean),
        band_raymer: 0.08,
        band_roskam: 0.03,
    },
    Ref {
        name: "General Dynamics F-16A (external load)",
        source: "Roskam Part I Table 2.11",
        mtow_lb: 35_400.0,
        empty_lb: 15_586.0,
        raymer: RaymerClass::JetFighter,
        roskam: Some(RoskamClass::FighterJetExternalLoad),
        band_raymer: 0.4,
        band_roskam: 0.2,
    },
];

#[test]
fn empty_weight_models_against_published_aircraft() {
    let mut table = String::from(
        "| Aircraft | Source | MTOW (lb) | Empty (lb) | Raymer (lb) | Residual | Roskam (lb) | Residual |\n|---|---|---|---|---|---|---|---|\n",
    );
    for r in REFS {
        let w0 = r.mtow_lb * LB;
        let raymer = WeightModel::Raymer {
            class: r.raymer,
            composite: false,
            variable_sweep: false,
            adjust: Default::default(),
        };
        let we_r = raymer.empty_fraction(w0).unwrap() * w0 / LB;
        let res_r = (we_r - r.empty_lb) / r.empty_lb;
        assert!(
            res_r.abs() <= r.band_raymer,
            "{}: Raymer {res_r:+.3}",
            r.name
        );
        let roskam_cell = match r.roskam {
            Some(class) => {
                let m = WeightModel::Roskam {
                    class,
                    adjust: Default::default(),
                };
                let we_k = m.empty_fraction(w0).unwrap() * w0 / LB;
                let res_k = (we_k - r.empty_lb) / r.empty_lb;
                assert!(
                    res_k.abs() <= r.band_roskam,
                    "{}: Roskam {res_k:+.3}",
                    r.name
                );
                format!("{:.0} | {:+.1}%", we_k, res_k * 100.0)
            }
            None => "n/a | n/a".to_string(),
        };
        table += &format!(
            "| {} | {} | {:.0} | {:.0} | {:.0} | {:+.1}% | {} |\n",
            r.name,
            r.source,
            r.mtow_lb,
            r.empty_lb,
            we_r,
            res_r * 100.0,
            roskam_cell
        );
    }
    println!("{table}");
}
