//! Torenbeek, *Advanced Aircraft Design* (Wiley 2013), Ch. 9 "Matching Engines and Airframe".
//! Chapter 9 prints equations but no numeric worked example, so the checks here are the
//! book's own internal relations (p. 275), evaluated through the public engine API.

use acd_core::constraints::Limit;
use acd_core::methods::{self, Method};
use acd_core::propulsion::Propulsion;
use acd_validation::*;

/// p. 275: V_APP = 1.22 (V_S)_1g, so Eq. (9.26)'s 0.335 equals 1/2 / 1.22^2 = 0.3359.
#[test]
fn eq_9_26_constant_follows_from_vapp_1_22_vs() {
    assert_rel("0.335", 0.335, 0.5 / (1.22 * 1.22), 3e-3);
}

/// Eq. (9.25)/(9.26): the engine's landing limit is 0.335 rho V_APP^2 CLmax with V_APP set by the
/// landing field length and deceleration; (LFL - 250 m) is proportional to V_APP^2 (Eq. 9.25), so doubling it must raise
/// the wing-loading limit by exactly 2.
#[test]
fn torenbeek_landing_limit_scales_with_field_length() {
    let a = aero(0.02, 0.04, 2.5);
    let p = Propulsion::HighBypass {
        throttle_ratio: 1.07,
        engine: None,
    };
    let at = |d: &str| {
        let c = constraint(&format!(
            "name='land'\ntype='landing_roll'\naltitude='0 m'\ndistance='{d}'\ndecel_g=0.4"
        ));
        match methods::evaluate(Method::Torenbeek, &c, &a, &p, 1.0) {
            Limit::MaxWingLoading(w) => w,
            o => panic!("{o:?}"),
        }
    };
    assert_rel("(LFL-250 m) 2x", at("2250 m") / at("1250 m"), 2.0, 1e-9);
}
