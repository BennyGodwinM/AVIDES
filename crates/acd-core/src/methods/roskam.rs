//! Roskam, *Airplane Design Part I: Preliminary Sizing of Airplanes*, chapter 3 "Sizing to
//! performance requirements" (equations checked on the rendered pages).
//!
//! * Takeoff, propellers (FAR 23, Sec. 3.2.1): `TOP23 = (W/S)(W/P)/(sigma CLmax_TO)` (Eq. 3.2, lb, ft, hp);
//!   ground run `s_TOG = 4.9 TOP23 + 0.009 TOP23^2` (Eq. 3.4), total distance over a 50 ft obstacle
//!   `s_TO = 8.134 TOP23 + 0.0149 TOP23^2` (Eq. 3.6, from `s_TO = 1.66 s_TOG`, Eq. 3.5). Solved for `P/W`.
//! * Takeoff, jets (FAR 25, Sec. 3.2.3): `s_TOFL = 37.5 TOP25`, `TOP25 = (W/S)/(sigma CLmax_TO (T/W))`
//!   (Eqs. 3.7, 3.8), solved for `T/W`.
//! * Landing, propellers (FAR 23, Sec. 3.3.1): `s_L = 0.5136 V_sL^2` (Eq. 3.14, ft and knots), from
//!   `s_LG = 0.265 V_sL^2` and `s_L = 1.938 s_LG`.
//! * Landing, jets (FAR 25, Sec. 3.3.3): `s_FL = 0.3 V_A^2`, `V_A = 1.3 V_sL` (Eqs. 3.15, 3.16), so
//!   `s_FL = 0.507 V_sL^2`; the constraint distance is the FAR 25 landing field length.
//!   The stall speed becomes a wing loading with `W/S = 0.5 rho V_sL^2 CLmax_L` (Eq. 3.1).
//!
//! Distance means FAR 23/25 style distance in both cases; Roskam gives no reverse-thrust credit (ignored). The
//! military ground-run relation (Eq. 3.9) and catapult limits are not implemented. Cruise, climb, turn,
//! Ps and stall use the master equation, so every method yields a complete diagram.

use crate::constraints::{Aero, Constraint, ConstraintKind, Limit};
use crate::propulsion::Propulsion;

const PSF_PER_PA: f64 = 1.0 / 47.880_258;
/// W/N per hp/lb.
const WPN_PER_HP_LB: f64 = 745.699_87 / 4.448_222;
const FT: f64 = 3.280_839_9;
const MS_PER_KT: f64 = 0.514_444_4;

/// FAR 23 ground-run coefficients, Eq. (3.4).
pub const TOG_A: f64 = 4.9;
pub const TOG_B: f64 = 0.009;
/// Ratio of total takeoff distance to ground run, Eq. (3.5).
pub const TO_OVER_TOG: f64 = 1.66;
/// FAR 25 takeoff field length per unit of TOP25, Eq. (3.8) (lb/ft2 to ft).
pub const TOFL_PER_TOP25: f64 = 37.5;
/// FAR 23 landing, Eq. (3.14): `s_L = K V_sL^2` (ft, kt).
pub const LANDING_K_FAR23: f64 = 0.5136;
/// FAR 25 landing field length, Eq. (3.16): `s_FL = 0.3 V_A^2`, with `V_A = 1.3 V_sL`.
pub const LANDING_K_FAR25: f64 = 0.3 * 1.3 * 1.3;

/// Solve `s = k (a TOP + b TOP^2)` for `TOP` (positive root). `s` in ft.
pub fn top23_for_distance(s_ft: f64, k: f64) -> Option<f64> {
    let (a, b) = (TOG_A * k, TOG_B * k);
    let top = (-a + (a * a + 4.0 * b * s_ft).sqrt()) / (2.0 * b);
    (top > 0.0).then_some(top)
}

/// Required takeoff loading: `P/W` in W/N for propellers (FAR 23), `T/W` for jets (FAR 25).
/// `ws` is N/m2 at takeoff weight, `dist_m` the distance, `obstacle` selects total distance over 50 ft.
pub fn takeoff_loading(
    prop: &Propulsion,
    ws: f64,
    sigma: f64,
    cl_max_to: f64,
    dist_m: f64,
    obstacle: bool,
) -> Option<f64> {
    let s = dist_m * FT;
    let ws_psf = ws * PSF_PER_PA;
    if prop.is_propeller() {
        let top = top23_for_distance(s, if obstacle { TO_OVER_TOG } else { 1.0 })?;
        Some(ws_psf / (top * sigma * cl_max_to) * WPN_PER_HP_LB)
    } else {
        let top25 = s / TOFL_PER_TOP25;
        (top25 > 0.0).then_some(ws_psf / (top25 * sigma * cl_max_to))
    }
}

/// Maximum landing wing loading (N/m2, at landing weight) for a landing distance in m.
pub fn landing_wing_loading(
    prop: &Propulsion,
    dist_m: f64,
    density: f64,
    cl_max_landing: f64,
) -> Option<f64> {
    let k = if prop.is_propeller() {
        LANDING_K_FAR23
    } else {
        LANDING_K_FAR25
    };
    let vs_kt = (dist_m * FT / k).sqrt();
    let vs = vs_kt * MS_PER_KT;
    (dist_m > 0.0).then_some(0.5 * density * vs * vs * cl_max_landing)
}

pub fn evaluate(c: &Constraint, aero: &Aero, prop: &Propulsion, ws: f64) -> Option<Limit> {
    match &c.kind {
        ConstraintKind::LandingRoll {
            altitude, distance, ..
        } => {
            let rho = c.atmosphere(altitude.0).density;
            Some(
                match landing_wing_loading(prop, distance.0, rho, aero.cl_max_landing) {
                    Some(w) => Limit::MaxWingLoading(w / c.beta),
                    None => Limit::Impossible,
                },
            )
        }
        ConstraintKind::TakeoffRoll {
            altitude,
            distance,
            obstacle_height,
            ..
        } => {
            let sigma = c.atmosphere(altitude.0).sigma;
            Some(
                match takeoff_loading(
                    prop,
                    c.beta * ws,
                    sigma,
                    aero.cl_max_takeoff,
                    distance.0,
                    obstacle_height.is_some(),
                ) {
                    Some(t) => Limit::Loading(t),
                    None => Limit::Impossible,
                },
            )
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far23_worked_example_of_section_3_2_2() {
        // Book: s_TO = 1500 ft needs TOP23 = 145.6 lb2/ft2/hp.
        let top = top23_for_distance(1500.0, TO_OVER_TOG).unwrap();
        assert!((top - 145.6).abs() < 0.1, "{top}");
        // The ground-run form agrees through Eq. (3.5): s_TOG = 1500 / 1.66 gives the same TOP.
        let g = top23_for_distance(1500.0 / TO_OVER_TOG, 1.0).unwrap();
        assert!((g - top).abs() < 1e-9);
    }

    #[test]
    fn far23_power_loading_table() {
        // Book table: W/S CL = 30 x 1.2 psf gives (W/P) = 5.0 lb/hp (sigma 0.8616, TOP 145.6): W/P = 125.4 CL / (W/S).
        let prop = Propulsion::Propeller {
            eta: 0.8,
            eta_curve: vec![],
            lapse: Default::default(),
            engine: None,
        };
        let ws = 30.0 * 47.880_258;
        let p_over_w = takeoff_loading(&prop, ws, 0.8616, 1.2, 1500.0 / FT, true).unwrap();
        let w_over_p = WPN_PER_HP_LB / p_over_w;
        assert!((w_over_p - 5.0).abs() < 0.1, "{w_over_p}");
    }

    #[test]
    fn far25_takeoff_example_of_section_3_2_4() {
        // s_TOFL = 5000 ft at 8000 ft (sigma 0.786): (W/S)/(sigma CL T/W) = 133.3, so W/S = 40, CL = 1.2 gives T/W = 0.32.
        let prop = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let tw = takeoff_loading(&prop, 40.0 * 47.880_258, 0.786, 1.2, 5000.0 / FT, false).unwrap();
        assert!((tw - 0.32).abs() < 0.005, "{tw}");
    }

    #[test]
    fn far25_landing_example_of_section_3_3_4() {
        // 5000 ft landing field length: V_A = sqrt(5000/0.3) = 129.1 kt and V_sL = 99.3 kt.
        let vs = (5000.0 / LANDING_K_FAR25).sqrt();
        assert!((vs - 99.3).abs() < 0.1, "{vs}");
    }
}
