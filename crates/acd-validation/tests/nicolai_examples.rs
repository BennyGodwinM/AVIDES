//! Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design, Vol. 1: Aircraft Design*
//! (AIAA 2010): Example 5.1 "Advanced Composite Lightweight Fighter" (Ch. 5, pp. 134-138) and
//! Examples 6.5 and 6.6 (Ch. 6, pp. 161-162, best wing loading for Ps).
//!
//! The book's mission adds stores drops and a fixed-weight combat burn that `acd-core`'s fuel
//! fraction does not model, so the segment fractions and the empty-weight trend are taken from
//! the engine and the book's mass-balance iteration is carried out here around them.

use acd_core::atmosphere::isa;
use acd_core::constraints::Aero;
use acd_core::mission::{fuel_fraction, Segment};
use acd_core::weights::{WeightModel, KG_TO_LB};
use acd_validation::*;
use serde_json::json;

fn seg(v: serde_json::Value) -> Segment {
    serde_json::from_value(v).unwrap()
}

/// Cruise out/back, 250 nmi at Mach 0.9, 36 000 ft, TSFC 0.93, L/D = 9 (p. 136).
fn cruise_fraction() -> f64 {
    // CD0 = 0.016, K chosen so that L/D = 9 at CL = 0.4; W/S = CL q at beta = 1.
    let (cd0, cl) = (0.016, 0.4);
    let k1 = (cl / 9.0 - cd0) / (cl * cl);
    let a = aero(cd0, k1, 1.6);
    let atm = isa(36_000.0 * FT);
    let v = 0.9 * atm.sound_speed;
    let ws = cl * 0.5 * atm.density * v * v;
    let s = seg(
        json!({"type":"cruise","name":"cruise","range":"250 nmi","altitude":"36000 ft","mach":0.9,"sfc":"0.93 1/h"}),
    );
    fuel_fraction(&[s], &a, ws, 1.0).end_fraction
}

/// Loiter 20 min at sea level, TSFC 0.84, (L/D) = 8.7 (p. 137): the engine's loiter uses (L/D)max.
fn loiter_fraction() -> f64 {
    let cd0: f64 = 0.016;
    let k1 = (0.5f64 / 8.7).powi(2) / cd0;
    let a = Aero {
        cd0,
        k1,
        ..aero(cd0, k1, 1.6)
    };
    let s = seg(json!({"type":"loiter","name":"loiter","endurance":"20 min","sfc":"0.84 1/h"}));
    fuel_fraction(&[s], &a, 4000.0, 1.0).end_fraction
}

#[test]
fn example_5_1_breguet_fractions() {
    assert_rel("cruise W4/W3 = 1/1.05", cruise_fraction(), 1.0 / 1.05, 3e-3);
    assert_rel(
        "loiter W8/W7 = 1/1.033",
        loiter_fraction(),
        1.0 / 1.033,
        2e-3,
    );
}

/// Statistical empty weight of the composite LWF: 0.84 x 1.2 W^0.947 (lb), p. 138.
fn empty_required_lb(w_lb: f64) -> f64 {
    let a_kg = 0.84 * 1.2 * KG_TO_LB.powf(-0.053);
    let m = WeightModel::RaymerCustom {
        a: a_kg,
        c: -0.053,
        composite: false,
        variable_sweep: false,
        adjust: Default::default(),
    };
    let w_kg = w_lb / KG_TO_LB;
    m.empty_fraction(w_kg).unwrap() * w_lb
}

/// Available empty weight at a guessed W_TO (lb), following the book's chain of weights.
fn empty_available_lb(w: f64) -> f64 {
    let (c, l) = (cruise_fraction(), loiter_fraction());
    let p = 0.975 * 0.975 * c * 0.976; // takeoff, climb, cruise out, acceleration
    let w5 = p * w;
    let w6 = w5 - (348.0 + 320.0 + 1740.0); // missiles, ammunition, 4 min combat fuel
    let w8 = w6 * c * l; // cruise back, loiter (landing fraction 1.0 in the book)
    let fuel_mission = w - w8 - 348.0 - 320.0;
    w - 1.06 * fuel_mission - 1500.0
}

#[test]
fn example_5_1_at_13000_lb() {
    assert_rel(
        "available empty weight (7309 lb)",
        empty_available_lb(13_000.0),
        7309.0,
        6e-3,
    );
    assert_rel(
        "required empty weight (7932 lb)",
        empty_required_lb(13_000.0),
        7932.0,
        2e-3,
    );
}

/// Fig. 5.5: the two empty weights cross at about 15 400 lb (refined to 15 000 lb in the text).
#[test]
fn example_5_1_converges_to_about_15400_lb() {
    let (mut lo, mut hi) = (13_000.0, 25_000.0);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if empty_available_lb(mid) < empty_required_lb(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    assert_rel("WTO", 0.5 * (lo + hi), 15_400.0, 5e-2); // read from Fig. 5.5; the book refines it to 15 000 lb later
}

/// Eq. (6.8): the wing loading that maximises Ps at load factor n is W/S = (q/n) sqrt(CD0/K).
/// The engine's Ps constraint must have its minimum thrust loading at that wing loading.
fn argmin_ws_psf(n: f64) -> f64 {
    let a = aero(0.022, 0.169, 1.6);
    let p = acd_core::propulsion::Propulsion::HighBypass {
        throttle_ratio: 1.07,
        engine: None,
    };
    let c = constraint(&format!("name='ps'\ntype='specific_excess_power'\naltitude='25000 ft'\nmach=0.8\nn={n}\nps='0 ft/s'"));
    let (mut best, mut at) = (f64::INFINITY, 0.0);
    let mut ws = 5.0;
    while ws < 300.0 {
        if let acd_core::constraints::Limit::Loading(t) =
            acd_core::methods::evaluate(acd_core::Method::Mattingly, &c, &a, &p, ws * PSF)
        {
            if t < best {
                best = t;
                at = ws;
            }
        }
        ws += 0.05;
    }
    at
}

#[test]
fn examples_6_5_and_6_6_best_wing_loading_for_ps() {
    let w1 = argmin_ws_psf(1.0);
    assert_rel("Example 6.5, n = 1 (book 127 psf)", w1, 127.0, 5e-3);
    let w5 = argmin_ws_psf(5.0);
    // Eq. (6.8) gives 25.4 psf; the book prints 27 psf for n = 5 (rounded in the text).
    assert_rel("Example 6.6, n = 5, Eq. 6.8", w5, 127.0 / 5.0, 1e-2);
    assert!(
        (w5 - 27.0).abs() / 27.0 < 0.08,
        "book prints 27 psf, engine {w5}"
    );
}
