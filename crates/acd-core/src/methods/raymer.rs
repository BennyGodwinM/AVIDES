//! Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., chapter 5 "Thrust-to-Weight Ratio
//! and Wing Loading".
//!
//! Implemented: takeoff by the takeoff parameter (Fig. 5.4 with Eqs. 5.8/5.9) and landing by
//! Eq. (5.11). Cruise (Eq. 5.2), climb (Eq. 5.3) and stall (Eq. 5.6) are the same physics as the
//! master equation, so those kinds fall back to it.
//!
//! **Fig. 5.4 is a chart, not an equation.** The lines below are straight-line fits that were
//! digitised from the printed figure (page 130) and are good to about 5 to 10 percent in distance.
//! They are labelled as such in the report notes. Replace them with the book's tabulated values
//! when a data source is available.

use crate::constraints::{Aero, Constraint, ConstraintKind, Limit};
use crate::propulsion::Propulsion;

/// lb/ft2 per N/m2.
const PSF_PER_PA: f64 = 1.0 / 47.880_258;
/// W/N per hp/lb: 745.7 W/hp divided by 4.4482 N/lb.
pub const WPN_PER_HP_LB: f64 = 745.699_87 / 4.448_222;
/// ft per m.
const FT: f64 = 3.280_839_9;

/// One straight-line fit of Fig. 5.4: distance (ft) = `slope * TOP + intercept`.
#[derive(Clone, Copy, Debug)]
pub struct TopLine {
    pub slope: f64,
    pub intercept: f64,
}

impl TopLine {
    /// Takeoff parameter for a distance in ft. `None` when the distance is below the fit's range.
    pub fn top(self, dist_ft: f64) -> Option<f64> {
        let t = (dist_ft - self.intercept) / self.slope;
        (t > 0.0).then_some(t)
    }
}

/// Digitised from Fig. 5.4 (page 130), jet curves.
pub const JET_GROUND_ROLL: TopLine = TopLine {
    slope: 23.4,
    intercept: -1567.0,
};
pub const JET_OVER_50FT: TopLine = TopLine {
    slope: 24.5,
    intercept: -1117.0,
};
/// Propeller curves.
pub const PROP_GROUND_ROLL: TopLine = TopLine {
    slope: 8.31,
    intercept: -280.0,
};
pub const PROP_OVER_50FT: TopLine = TopLine {
    slope: 10.6,
    intercept: -300.0,
};

/// Obstacle-clearance constant `Sa` of Eq. (5.11), metres. Raymer: 305 m airliner, 183 m general
/// aviation or military (the military definition "typically resembles FAR 23"), 137 m STOL.
pub const S_A: f64 = 183.0;

/// Eq. (5.11), metric form: `S_land = 5 (W/S) / (sigma CLmax) + Sa` with `W/S` in kg/m2.
/// Returns the maximum landing wing loading (N/m2, at landing weight) for a landing distance in m.
/// `reverse` applies the 0.66 factor to the ground-roll term.
pub fn landing_wing_loading(distance: f64, sigma: f64, cl_max: f64, reverse: bool) -> Option<f64> {
    let k = if reverse { 5.0 * 0.66 } else { 5.0 };
    let ground = distance - S_A;
    (ground > 0.0).then_some(ground * sigma * cl_max / k * crate::atmosphere::G0)
}

/// Eqs. (5.8)/(5.9): loading required for a takeoff distance. Jets return T/W; propellers return
/// P/W in W/N. `ws` is N/m2, `cl_max_to` the takeoff `CLmax`.
pub fn takeoff_loading(
    prop: &Propulsion,
    ws: f64,
    sigma: f64,
    cl_max_to: f64,
    dist_m: f64,
    obstacle: bool,
) -> Option<f64> {
    let line = match (prop.is_propeller(), obstacle) {
        (false, false) => JET_GROUND_ROLL,
        (false, true) => JET_OVER_50FT,
        (true, false) => PROP_GROUND_ROLL,
        (true, true) => PROP_OVER_50FT,
    };
    let top = line.top(dist_m * FT)?;
    // The jet and propeller lines use the actual takeoff lift coefficient, CLmax / 1.21.
    let cl_to = cl_max_to / 1.21;
    let per_w = ws * PSF_PER_PA / (top * sigma * cl_to);
    Some(if prop.is_propeller() {
        per_w * WPN_PER_HP_LB
    } else {
        per_w
    })
}

pub fn evaluate(c: &Constraint, aero: &Aero, prop: &Propulsion, ws: f64) -> Option<Limit> {
    match &c.kind {
        ConstraintKind::LandingRoll {
            altitude,
            distance,
            reverse_thrust,
            ..
        } => {
            let sigma = c.atmosphere(altitude.0).sigma;
            Some(
                match landing_wing_loading(
                    distance.0,
                    sigma,
                    aero.cl_max_landing,
                    *reverse_thrust > 0.0,
                ) {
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
    use crate::propulsion::Propulsion;

    #[test]
    fn landing_eq_5_11_hand_calculation() {
        // S = 800 m, Sa = 183, sigma 1, CLmax 2.4: W/S = (800-183)*2.4/5 = 296.2 kg/m2.
        let w = landing_wing_loading(800.0, 1.0, 2.4, false).unwrap();
        assert!((w / crate::atmosphere::G0 - 296.16).abs() < 1e-2);
        // Reverse thrust allows 1/0.66 more.
        let wr = landing_wing_loading(800.0, 1.0, 2.4, true).unwrap();
        assert!((wr / w - 1.0 / 0.66).abs() < 1e-9);
    }

    #[test]
    fn landing_below_obstacle_distance_is_impossible() {
        assert!(landing_wing_loading(150.0, 1.0, 2.0, false).is_none());
    }

    #[test]
    fn takeoff_top_roundtrip_jet() {
        let prop = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        // 2000 ft over 50 ft: TOP = (2000+1117)/24.5 = 127.2; W/S 80 psf, CL 1.8/1.21, sigma 1.
        let ws = 80.0 * 47.880_258;
        let tw = takeoff_loading(&prop, ws, 1.0, 1.8, 2000.0 / FT, true).unwrap();
        let expect = 80.0 / (127.2 * 1.8 / 1.21);
        assert!((tw - expect).abs() / expect < 5e-3, "{tw} vs {expect}");
    }
}
