//! Torenbeek, *Advanced Aircraft Design: Conceptual Design, Analysis and Optimization of
//! Subsonic Civil Airplanes*, Wiley 2013, chapter 9 "Matching Engines and Airframe".
//!
//! Aerodynamics enter through `C0` (zero-lift drag in the takeoff configuration) and the
//! induced-drag factor `1/(pi A E) = k1` of the project polar (Eq. 4.36 form
//! `CD = C0 + CL^2/(pi A E)`, `k2` ignored). Hence the span-loading term
//! `W/(b^2 pi E)` equals `(W/S) k1`.

use crate::atmosphere::G0;
use crate::constraints::{finish, Aero, Constraint, ConstraintKind, Limit};
use crate::propulsion::Propulsion;

/// Parameters that the project file does not carry. Defaults follow the book where it gives a value.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// Number of installed engines `N_eng` (default 2: no engine count exists in the project).
    pub n_eng: f64,
    /// Takeoff-run force factor `k_T`, Eq. (9.9): "order of magnitude is 0.85".
    pub k_t: f64,
    /// Reference height `h_TO` = twice the 35 ft obstacle, Eq. (9.10): 21 m.
    pub h_to: f64,
    /// `C_L2 / C_Lmax` from Section 9.3.1 (`V2 = 1.2 VS`, `CL2 = 0.786 CLmax`).
    pub cl2_ratio: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            n_eng: 2.0,
            k_t: 0.85,
            h_to: 21.0,
            cl2_ratio: 0.786,
        }
    }
}

/// Eq. (9.7): `T_V2/W = N/(N-1) (gamma2 + C0 + CL2/(pi A E))`, second-segment OEI climb.
/// `induced` is `CL2/(pi A E)`. Not yet reachable from a constraint kind (the project has no
/// engine-out gradient constraint); exposed for tests and for the UI.
pub fn second_segment_thrust_loading(n_eng: f64, gamma2: f64, c0: f64, induced: f64) -> f64 {
    n_eng / (n_eng - 1.0) * (gamma2 + c0 + induced)
}

/// Eq. (9.13): `k_D = 1 - C0 W_TO / T_V2`.
pub fn k_d(c0: f64, t_over_w: f64) -> f64 {
    1.0 - c0 / t_over_w
}

/// Eq. (9.19): `T_V2/W_TO = 1.15 { (W/b^2) / [(kD - 1/N) L_TO kT rho g pi E] }^0.5
///                        + 42 m / [(kD - 1/N) L_TO]`.
/// `span_loading_over_pie` is `W_TO / (b^2 pi E)` (N/m2); the 42 m is `2 h_TO`.
pub fn takeoff_thrust_loading(
    p: &Params,
    k_d: f64,
    l_to: f64,
    rho: f64,
    span_loading_over_pie: f64,
) -> f64 {
    let a = k_d - 1.0 / p.n_eng;
    1.15 * (span_loading_over_pie / (a * l_to * p.k_t * rho * G0)).sqrt()
        + 2.0 * p.h_to / (a * l_to)
}

/// Eq. (9.20), the simplified form with `kD = 0.89` and `kT E` calibrated into 0.78.
pub fn takeoff_thrust_loading_simplified(
    p: &Params,
    l_to: f64,
    rho: f64,
    span_loading: f64,
) -> f64 {
    let f = p.n_eng / (0.89 * p.n_eng - 1.0);
    0.78 * (f * span_loading / (l_to * rho * G0)).sqrt() + 42.0 / l_to * f
}

/// Eq. (9.25): factored landing field length `L_LF = 250 m + V_APP^2/(2g) (1.56/(a_av/g) + 1.07)`
/// inverted for the approach speed.
pub fn approach_speed(l_lf: f64, decel_g: f64) -> Option<f64> {
    if l_lf <= 250.0 {
        return None;
    }
    Some((2.0 * G0 * (l_lf - 250.0) / (1.56 / decel_g + 1.07)).sqrt())
}

/// Eq. (9.26): `W_L/S <= 0.335 rho V_APP^2 CLmax`.
pub fn landing_wing_loading(rho: f64, v_app: f64, cl_max: f64) -> f64 {
    0.335 * rho * v_app * v_app * cl_max
}

pub fn evaluate(c: &Constraint, aero: &Aero, prop: &Propulsion, ws: f64) -> Option<Limit> {
    let p = Params::default();
    match &c.kind {
        ConstraintKind::LandingRoll {
            altitude,
            distance,
            decel_g,
            ..
        } => {
            let Some(v_app) = approach_speed(distance.0, *decel_g) else {
                return Some(Limit::Impossible);
            };
            let rho = c.atmosphere(altitude.0).density;
            Some(Limit::MaxWingLoading(
                landing_wing_loading(rho, v_app, aero.cl_max_landing) / c.beta,
            ))
        }
        ConstraintKind::TakeoffRoll {
            altitude, distance, ..
        } => {
            // Propeller aircraft: chapter 9 is formulated for thrust; use the master equation.
            if matches!(prop, Propulsion::Propeller { .. }) {
                return None;
            }
            let a = c.atmosphere(altitude.0);
            let w = c.beta * ws;
            let c0 = aero.cd0 + aero.delta_cd0_takeoff + c.cdr;
            let span_term = w * aero.k1;
            let mut t = takeoff_thrust_loading(&p, 1.0, distance.0, a.density, span_term);
            for _ in 0..30 {
                let kd = k_d(c0, t);
                if kd - 1.0 / p.n_eng <= 0.0 {
                    return Some(Limit::Impossible);
                }
                t = takeoff_thrust_loading(&p, kd, distance.0, a.density, span_term);
            }
            if !t.is_finite() || k_d(c0, t) - 1.0 / p.n_eng <= 0.0 {
                return Some(Limit::Impossible);
            }
            // Thrust lapse evaluated at V2, Eq. (9.5) with CL2 = 0.786 CLmax (Sec. 9.3.1).
            let v2 = (2.0 * w / (a.density * p.cl2_ratio * aero.cl_max_takeoff)).sqrt();
            Some(finish(prop, c.beta, &a, v2 / a.sound_speed, v2, t))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_9_19_hand_calculation() {
        // N=2, kD=0.9, L=2000 m, rho=1.225, kT=0.85, W/(b^2 pi E)=300 N/m2.
        let p = Params::default();
        let a = 0.9 - 0.5;
        let expect = 1.15 * (300.0 / (a * 2000.0 * 0.85 * 1.225 * G0)).sqrt() + 42.0 / (a * 2000.0);
        let got = takeoff_thrust_loading(&p, 0.9, 2000.0, 1.225, 300.0);
        assert!((got - expect).abs() < 1e-12);
        assert!((got - 0.2729).abs() < 5e-4, "{got}");
    }

    /// Eq. (9.19) is the approximation Theta = 1.15 sqrt(Omega) + 2 of the exact envelope of
    /// Eq. (9.17); check against a numerical minimisation of Theta over Lambda.
    #[test]
    fn eq_9_19_matches_exact_envelope_of_eq_9_17() {
        for omega in [30.0_f64, 100.0, 300.0] {
            // For each Lambda solve Theta*Lambda*(1 - 1/(Theta-Lambda)) = Omega by bisection on Theta > Lambda+1.
            let mut best = f64::INFINITY;
            let mut lam = 1.0;
            while lam < 60.0 {
                let f = |th: f64| th * lam * (1.0 - 1.0 / (th - lam)) - omega;
                let (mut lo, mut hi) = (lam + 1.0, lam + 1.0 + 1e4);
                if f(lo) < 0.0 {
                    for _ in 0..200 {
                        let mid = 0.5 * (lo + hi);
                        if f(mid) < 0.0 {
                            lo = mid
                        } else {
                            hi = mid
                        }
                    }
                    best = best.min(lo);
                }
                lam += 0.01;
            }
            let approx = 1.15 * omega.sqrt() + 2.0;
            assert!(
                (approx - best).abs() / best < 0.06,
                "omega {omega}: exact {best}, approx {approx}"
            );
        }
    }

    #[test]
    fn eq_9_20_is_close_to_eq_9_19_for_typical_values() {
        // kD = 0.89 and kT = 0.85 with E calibrated: expect agreement within ~15 % for a transport.
        let p = Params::default();
        let (l, rho, ws) = (2000.0, 1.225, 6000.0);
        let span_loading = ws / 9.0; // W/b^2 with A = 9
        let e = 0.8;
        let a = takeoff_thrust_loading(&p, 0.89, l, rho, span_loading / (std::f64::consts::PI * e));
        let b = takeoff_thrust_loading_simplified(&p, l, rho, span_loading);
        assert!((a - b).abs() / a < 0.15, "{a} vs {b}");
    }

    #[test]
    fn eq_9_7_hand_calculation() {
        // 2.4 % gradient, twin: 2 * (0.024 + 0.03 + 0.03) = 0.168
        assert!((second_segment_thrust_loading(2.0, 0.024, 0.03, 0.03) - 0.168).abs() < 1e-12);
    }

    #[test]
    fn landing_eq_9_25_and_9_26() {
        // a/g = 0.4: V^2 = 2 g (L-250)/(3.9+1.07) ; L = 1500 -> V = 70.3 m/s
        let v = approach_speed(1500.0, 0.4).unwrap();
        let expect = (2.0 * G0 * 1250.0 / 4.97).sqrt();
        assert!((v - expect).abs() < 1e-9);
        // round trip through Eq. (9.25)
        let l = 250.0 + v * v / (2.0 * G0) * (1.56 / 0.4 + 1.07);
        assert!((l - 1500.0).abs() < 1e-9);
        let w = landing_wing_loading(1.225, v, 2.5);
        assert!((w - 0.335 * 1.225 * v * v * 2.5).abs() < 1e-9);
        assert!(approach_speed(200.0, 0.4).is_none());
    }

    #[test]
    fn takeoff_limit_shrinks_with_longer_field() {
        let aero = Aero {
            cd0: 0.02,
            k1: 0.045,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 2.0,
            cl_max_landing: 2.6,
            delta_cd0_takeoff: 0.02,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let prop = Propulsion::HighBypass {
            throttle_ratio: 1.0,
            engine: None,
        };
        let mk = |d: f64| Constraint {
            name: "to".into(),
            kind: ConstraintKind::TakeoffRoll {
                altitude: crate::units::Qty(0.0),
                distance: crate::units::Qty(d),
                mu: 0.02,
                liftoff_speed_factor: 1.2,
                rotation_time: 3.0,
                obstacle_height: None,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let Some(Limit::Loading(a)) = evaluate(&mk(1800.0), &aero, &prop, 6000.0) else {
            panic!()
        };
        let Some(Limit::Loading(b)) = evaluate(&mk(2600.0), &aero, &prop, 6000.0) else {
            panic!()
        };
        assert!(a > b && b > 0.0);
    }
}
