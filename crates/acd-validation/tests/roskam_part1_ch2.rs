//! Roskam, *Airplane Design Part I: Preliminary Sizing of Airplanes* (DARcorporation 1985/2005),
//! Ch. 2 "Estimation of Take-off Weight", Sec. 2.6 three worked examples:
//! Example 1 twin-engine propeller (Table 2.17, pp. 49-53), Example 2 jet transport (Table 2.18,
//! pp. 54-59), Example 3 ground-attack fighter (Table 2.19, pp. 60-66). Page numbers are the
//! book's "Part I Chapter 2 Page" numbers.
//!
//! The mission fuel fractions come from the engine's Breguet segments (Eqs. 2.9, 2.10, 2.12) and
//! the takeoff weight from the engine's statistical empty-weight closure (Eq. 2.16, Table 2.15).

use acd_core::atmosphere::isa;
use acd_core::constraints::Aero;
use acd_core::layout::ResolvedLayout;
use acd_core::mission::{fuel_fraction, Segment};
use acd_core::sizing::{size_core, Masses};
use acd_core::weights::{RoskamClass, WeightModel};
use acd_validation::*;
use serde_json::json;

const LB: f64 = 0.45359237;

fn seg(v: serde_json::Value) -> Segment {
    serde_json::from_value(v).unwrap()
}

/// Polar with `L/D = ld` at CL = 0.5, and the wing loading (N/m2) that puts beta = 1 there at (h, V).
fn polar_for(ld: f64, h_ft: f64, v: f64) -> (Aero, f64) {
    let cl = 0.5;
    let cd0 = 0.02;
    let k1 = (cl / ld - cd0) / (cl * cl);
    let q = 0.5 * isa(h_ft * FT).density * v * v;
    (aero(cd0, k1, 2.0), cl * q)
}

/// Breguet cruise fraction for a jet: `sfc` in 1/h, speed given as Mach or true airspeed in knots.
fn cruise(range_nmi: f64, h_ft: f64, mach: Option<f64>, kt: Option<f64>, sfc: f64, ld: f64) -> f64 {
    let a = isa(h_ft * FT).sound_speed;
    let v = mach.map(|m| m * a).unwrap_or_else(|| kt.unwrap() * KT);
    let (ae, ws) = polar_for(ld, h_ft, v);
    let mut s = json!({"type":"cruise","name":"c","range":format!("{range_nmi} nmi"),"altitude":format!("{h_ft} ft"),"sfc":format!("{sfc} 1/h")});
    match (mach, kt) {
        (Some(m), _) => s["mach"] = json!(m),
        (_, Some(k)) => s["speed"] = json!(format!("{k} kt")),
        _ => unreachable!(),
    }
    fuel_fraction(&[seg(s)], &ae, ws, 1.0).end_fraction
}

/// Breguet endurance fraction at (L/D) = ld.
fn loiter(hours: f64, sfc: f64, ld: f64) -> f64 {
    let cd0: f64 = 0.02;
    let k1 = (0.5f64 / ld).powi(2) / cd0;
    let a = aero(cd0, k1, 2.0);
    let s = seg(
        json!({"type":"loiter","name":"l","endurance":format!("{hours} h"),"sfc":format!("{sfc} 1/h")}),
    );
    fuel_fraction(&[s], &a, 4000.0, 1.0).end_fraction
}

/// W_TO (lb) from total fuel fraction (mission + reserves + 0.005 trapped fuel and oil, Eq. 2.5),
/// payload plus crew (lb) and a Roskam empty-weight class.
fn w_to_lb(class: RoskamClass, fuel_frac: f64, payload_plus_crew_lb: f64) -> f64 {
    let m: Masses = serde_json::from_value(json!({"payload": payload_plus_crew_lb * LB})).unwrap();
    let model = WeightModel::Roskam {
        class,
        adjust: Default::default(),
    };
    let (a, _) = polar_for(10.0, 0.0, 100.0);
    size_core(
        &m,
        &model,
        &ResolvedLayout::default(),
        fuel_frac + 0.005,
        &a,
        3000.0,
        0.5,
    )
    .expect("closes")
    .w0 / LB
}

fn we_allowable_lb(class: RoskamClass, w_to_lb: f64) -> f64 {
    let model = WeightModel::Roskam {
        class,
        adjust: Default::default(),
    };
    model.empty_fraction(w_to_lb * LB).unwrap() * w_to_lb
}

// ---- Example 1: twin-engine propeller (pp. 49-53) ----------------------------------------

#[test]
fn example_1_cruise_fraction_eq_2_9() {
    // R = 375 (eta/c) (L/D) ln(W4/W5): R = 1000 sm, c_p = 0.5 lb/hp/h, eta = 0.82, L/D = 11, 250 kt.
    // The engine's Breguet uses an equivalent thrust sfc c = c_p V / (375 eta) with V in sm/h.
    let v_smh = 250.0 * 1852.0 / 1609.344;
    let c_eq = 0.5 * v_smh / (375.0 * 0.82);
    let f = cruise(
        1000.0 * 1609.344 / 1852.0,
        10_000.0,
        None,
        Some(250.0),
        c_eq,
        11.0,
    );
    assert_rel("W5/W4 (book 0.863)", f, 0.863, 2e-3);
}

#[test]
fn example_1_takeoff_weight_7900_lb() {
    // The book prints Mff = 0.827 for (0.992)(0.992)(0.863)(0.990)(0.996)(0.996)(0.992).
    let printed = 0.992 * 0.992 * 0.863 * 0.990 * 0.996 * 0.996 * 0.992;
    assert_rel("Mff", printed, 0.827, 2e-3);
    let ff = 0.173 * 1.25; // + 25 % reserves = 0.216
    assert_rel("W_F/W_TO", ff, 0.216, 3e-3);
    let w = w_to_lb(RoskamClass::TwinEnginePropeller, 0.216, 1250.0);
    assert_rel("W_TO (book 7900 lb)", w, 7900.0, 1.5e-2);
    let we = we_allowable_lb(RoskamClass::TwinEnginePropeller, 7900.0);
    assert_rel("W_E allowable at 7900 lb (book 4900)", we, 4900.0, 5e-3);
    // First pass at the guess W_TO = 7000 lb: the book reads 4300 lb off Fig. 2.5.
    assert_rel(
        "W_E allowable at 7000 lb",
        we_allowable_lb(RoskamClass::TwinEnginePropeller, 7000.0),
        4300.0,
        2.5e-2,
    ); // the book reads Fig. 2.5; Eq. 2.16 gives 4365
}

// ---- Example 2: jet transport (pp. 54-59) -----------------------------------------------

#[test]
fn example_2_segment_fractions() {
    assert_rel(
        "cruise 1436 nm (0.909)",
        cruise(1436.0, 35_000.0, Some(0.82), None, 0.5, 16.0),
        0.909,
        2e-3,
    );
    assert_rel("loiter 1 h (0.967)", loiter(1.0, 0.6, 18.0), 0.967, 2e-3);
    assert_rel(
        "alternate 100 nm (0.965)",
        cruise(100.0, 10_000.0, None, Some(250.0), 0.9, 10.0),
        0.965,
        2e-3,
    );
}

#[test]
fn example_2_takeoff_weight_127000_lb() {
    let mff = 0.992 * 0.965 * 0.990 * 0.967 * 0.909 * 0.980 * 0.995 * 0.990 * 0.990;
    assert_rel("Mff", mff, 0.796, 2e-3);
    // Payload 30 750 lb plus crew 1025 lb; empty weight W_E = W_OE - 0.005 W_TO - W_crew.
    let w = w_to_lb(RoskamClass::TransportJet, 1.0 - 0.796, 30_750.0 + 1025.0);
    assert_rel("W_TO (book 127 000 lb)", w, 127_000.0, 1.5e-2);
    assert_rel(
        "W_E allowable at 127 000 (book 68 450 less crew/tfo)",
        we_allowable_lb(RoskamClass::TransportJet, 127_000.0),
        68_450.0,
        2e-2,
    );
    // First pass at W_TO = 130 000 lb: Eq. 2.16 gives about 70 000 lb (p. 59).
    assert_rel(
        "W_E allowable at 130 000",
        we_allowable_lb(RoskamClass::TransportJet, 130_000.0),
        70_000.0,
        1.5e-2,
    );
}

// ---- Example 3: ground-attack fighter (pp. 60-66) ---------------------------------------

#[test]
fn example_3_segment_fractions() {
    assert_rel(
        "cruise out 253 nm (0.954)",
        cruise(253.0, 40_000.0, Some(0.80), None, 0.6, 7.0),
        0.954,
        2e-3,
    );
    assert_rel("loiter 30 min (0.967)", loiter(0.5, 0.6, 9.0), 0.967, 2e-3);
    assert_rel(
        "dash out 100 nm (0.951)",
        cruise(100.0, 0.0, None, Some(400.0), 0.9, 4.5),
        0.951,
        3e-3,
    );
    assert_rel(
        "strafe 5 min (0.983)",
        loiter(5.0 / 60.0, 0.9, 4.5),
        0.983,
        2e-3,
    );
    assert_rel(
        "dash in 100 nm (0.964)",
        cruise(100.0, 0.0, None, Some(450.0), 0.9, 5.5),
        0.964,
        3e-3,
    );
    assert_rel(
        "cruise in 253 nm (0.959)",
        cruise(253.0, 40_000.0, Some(0.85), None, 0.6, 7.5),
        0.959,
        3e-3,
    );
}

#[test]
fn example_3_mission_fraction_and_allowable_empty_weight() {
    // p. 66: the product of the corrected ratios is 0.713.
    let mff = 0.995
        * 0.99
        * 0.959
        * 0.969
        * 0.966
        * 0.986
        * 1.0
        * 0.951
        * 0.99
        * 0.967
        * 0.954
        * 0.971
        * 0.99
        * 0.99
        * 0.99;
    assert_rel("Mff", mff, 0.713, 2e-3);
    assert_rel("W_F at 60 000 lb", (1.0 - mff) * 60_000.0, 17_220.0, 1e-2);
    // After iteration: W_TO = 64 500 lb with external stores, W_E = 33 500 lb (p. 67).
    let we = we_allowable_lb(RoskamClass::FighterJetExternalLoad, 64_500.0);
    assert_rel("W_E allowable at 64 500 lb", we, 33_500.0, 2e-2);
}

#[test]
fn table_2_15_single_engine_propeller_row() {
    // Table 2.15 row 2 (A = -0.1440, B = 1.1162): log10 We = (log10 W0 - A) / B.
    let w0: f64 = 10_450.0;
    let by_hand = 10f64.powf((w0.log10() + 0.1440) / 1.1162);
    assert_rel(
        "We allowable, single-engine propeller",
        we_allowable_lb(RoskamClass::SingleEnginePropeller, w0),
        by_hand,
        1e-9,
    );
    assert_rel("about 5370 lb", by_hand, 5370.0, 5e-3);
}
