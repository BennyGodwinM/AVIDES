//! Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design, Vol. 1: Aircraft Design*,
//! chapter 6 "Estimating the Takeoff Wing Loading", section 6.4.
//!
//! * Takeoff, Eq. (6.3), 50 ft obstacle, `mu = 0.03`:
//!   `S_TO = 20.9 (W/S)/(sigma CLmax (T/W)) + 69.6 sqrt((W/S)/(sigma CLmax))` (ft, psf).
//!   Solved for `T/W`; it is the static sea-level thrust loading and gets no lapse.
//! * Landing, Eq. (6.5), over a 50 ft obstacle from approach at `1.3 V_stall`:
//!   `S_L = 79.4 (W/S)/(sigma CLmax) + 50/tan(theta_app)` (ft, psf), `theta_app` about 3 deg.
//!
//! Cruise, climb, turn, Ps and stall use the master equation (Nicolai's chapter 3 forms are the
//! same physics). Propeller takeoff falls back to the master equation: Eq. (6.3) is a thrust
//! relation and the book gives no propeller form in this section.

use crate::constraints::{Aero, Constraint, ConstraintKind, Limit};
use crate::propulsion::Propulsion;

const PSF_PER_PA: f64 = 1.0 / 47.880_258;
const FT: f64 = 3.280_839_9;
/// Approach glide angle (rad), 3 deg: "approximately 3 deg (~950 ft)" in the book.
pub const THETA_APP: f64 = 3.0 * std::f64::consts::PI / 180.0;

/// Eq. (6.3) solved for `T/W`. `x` is `(W/S)/(sigma CLmax)` in psf, `s_to` in ft.
/// `None` when the distance cannot be met at any thrust (`S_TO <= 69.6 sqrt(x)`).
pub fn takeoff_thrust_loading(x: f64, s_to: f64) -> Option<f64> {
    let room = s_to - 69.6 * x.sqrt();
    (room > 0.0).then_some(20.9 * x / room)
}

/// Eq. (6.5) solved for the wing loading limit (N/m2, at landing weight).
pub fn landing_wing_loading(s_l_ft: f64, sigma: f64, cl_max: f64) -> Option<f64> {
    let x = (s_l_ft - 50.0 / THETA_APP.tan()) / 79.4;
    (x > 0.0).then_some(x * sigma * cl_max / PSF_PER_PA)
}

pub fn evaluate(c: &Constraint, aero: &Aero, prop: &Propulsion, ws: f64) -> Option<Limit> {
    match &c.kind {
        ConstraintKind::LandingRoll {
            altitude, distance, ..
        } => {
            let sigma = c.atmosphere(altitude.0).sigma;
            Some(
                match landing_wing_loading(distance.0 * FT, sigma, aero.cl_max_landing) {
                    Some(w) => Limit::MaxWingLoading(w / c.beta),
                    None => Limit::Impossible,
                },
            )
        }
        ConstraintKind::TakeoffRoll {
            altitude, distance, ..
        } => {
            if prop.is_propeller() {
                return None;
            }
            let sigma = c.atmosphere(altitude.0).sigma;
            let x = c.beta * ws * PSF_PER_PA / (sigma * aero.cl_max_takeoff);
            Some(match takeoff_thrust_loading(x, distance.0 * FT) {
                Some(t) => Limit::Loading(t),
                None => Limit::Impossible,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takeoff_eq_6_3_roundtrip() {
        // x = 60 psf, T/W = 0.5: S = 20.9*60/0.5 + 69.6*sqrt(60) = 2508 + 539.1 = 3047.1 ft.
        let s = 20.9 * 60.0 / 0.5 + 69.6 * 60f64.sqrt();
        let tw = takeoff_thrust_loading(60.0, s).unwrap();
        assert!((tw - 0.5).abs() < 1e-12);
    }

    #[test]
    fn takeoff_unreachable_when_distance_below_floor() {
        assert!(takeoff_thrust_loading(100.0, 600.0).is_none());
    }

    #[test]
    fn landing_eq_6_5_hand_calculation() {
        // 3000 ft, 3 deg: obstacle term 50/tan3deg = 954.1 ft; x = 2045.9/79.4 = 25.77 psf;
        // sigma 1, CLmax 2.4 -> 61.8 psf.
        let w = landing_wing_loading(3000.0, 1.0, 2.4).unwrap() * PSF_PER_PA;
        assert!((w - 61.84).abs() < 0.05, "{w}");
    }
}
