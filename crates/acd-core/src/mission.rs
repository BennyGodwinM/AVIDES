//! Mission fuel-fraction analysis (Breguet) coupled to the wing loading through L/D.

use crate::atmosphere::isa;
use crate::constraints::Aero;
use crate::units::{Length, Sfc, Speed, Time};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Segment {
    /// Start, taxi, takeoff, climb, descent, landing: a fixed W_end/W_start.
    Fixed { name: String, fraction: f64 },
    /// Breguet cruise: `W_end/W_start = exp(-R c / (V L/D))`.
    Cruise {
        name: String,
        range: Length,
        altitude: Length,
        mach: Option<f64>,
        speed: Option<Speed>,
        /// Thrust-specific fuel consumption (1/h). For propellers, give the equivalent value.
        sfc: Sfc,
    },
    /// Loiter at best endurance: `exp(-E c / (L/D))` with `L/D = (L/D)max` for a jet and
    /// `0.866 (L/D)max` for a propeller aircraft (Raymer 6th ed. p. 41: the most efficient prop
    /// loiter is at the slower speed where L/D is 86.6 % of the maximum).
    Loiter {
        name: String,
        endurance: Time,
        sfc: Sfc,
        /// Propeller loiter. Left out, it is taken from the project's propulsion when the file is
        /// loaded (`true` for a propeller engine) and written out explicitly on save.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        propeller: Option<bool>,
    },
    /// Climb and acceleration to Mach `mach` from Mach 0.1 (Raymer Eqs. 6.9/6.10).
    Climb { name: String, mach: f64 },
    /// Combat or dash at constant thrust ratio `T/W` (of the current weight):
    /// `dW/dt = -c T`, so `W_end/W_start = exp(-c (T/W) t)`.
    Combat {
        name: String,
        duration: Time,
        thrust_ratio: f64,
        sfc: Sfc,
    },
    /// Hover (VTOL): thrust equals weight times `thrust_ratio` (default 1), same burn law as combat.
    Hover {
        name: String,
        duration: Time,
        #[serde(default = "one")]
        thrust_ratio: f64,
        sfc: Sfc,
    },
}

/// Propeller loiter flies at `0.866 (L/D)max`: Raymer 6th ed. p. 41 (table of cruise and loiter
/// L/D for jets and propeller aircraft). Derivation: minimum power is at `CL = sqrt(3 CD0/K1)`,
/// where `L/D = sqrt(3) / 2 = 0.866` times the maximum.
pub const PROP_LOITER_LD_FACTOR: f64 = 0.866;

fn one() -> f64 {
    1.0
}

/// Raymer's climb-and-accelerate weight fraction at Mach `m` (Eqs. 6.9 and 6.10).
pub fn raymer_climb_fraction(m: f64) -> f64 {
    if m < 1.0 {
        1.0065 - 0.0325 * m
    } else {
        0.991 - 0.007 * m - 0.01 * m * m
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SegmentResult {
    pub name: String,
    pub fraction: f64,
    pub l_over_d: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MissionResult {
    pub segments: Vec<SegmentResult>,
    /// Product of the segment fractions.
    pub end_fraction: f64,
    /// Fuel fraction including reserves.
    pub fuel_fraction: f64,
}

/// `ws` is the takeoff wing loading in N/m2; `reserve` scales the burned fuel (1.06 = 6%).
pub fn fuel_fraction(segments: &[Segment], aero: &Aero, ws: f64, reserve: f64) -> MissionResult {
    let mut beta = 1.0;
    let mut out = Vec::new();
    for s in segments {
        let (name, frac, ld) = match s {
            Segment::Fixed { name, fraction } => (name.clone(), *fraction, None),
            Segment::Cruise {
                name,
                range,
                altitude,
                mach,
                speed,
                sfc,
            } => {
                let a = isa(altitude.0);
                let v = match (mach, speed) {
                    (Some(m), _) => m * a.sound_speed,
                    (None, Some(v)) => v.0,
                    _ => 0.0,
                };
                let q = 0.5 * a.density * v * v;
                let cl = beta * ws / q;
                let cd = aero.cd0
                    + aero.k1 * cl * cl
                    + aero.k2 * cl
                    + aero.wave_drag(v / a.sound_speed, cl);
                let ld = cl / cd;
                (name.clone(), (-range.0 * sfc.0 / (v * ld)).exp(), Some(ld))
            }
            Segment::Loiter {
                name,
                endurance,
                sfc,
                propeller,
            } => {
                // Best L/D of CD = CD0 + K1 CL^2 + K2 CL: CD/CL = CD0/CL + K1 CL + K2 is smallest at
                // CL = sqrt(CD0/K1), so L/D = 1 / (2 sqrt(CD0 K1) + K2) (K2 = 0: the textbook value).
                let mut ld = 1.0 / (2.0 * (aero.cd0 * aero.k1).sqrt() + aero.k2).max(1e-3);
                if propeller.unwrap_or(false) {
                    ld *= PROP_LOITER_LD_FACTOR;
                }
                (name.clone(), (-endurance.0 * sfc.0 / ld).exp(), Some(ld))
            }
            Segment::Climb { name, mach } => (name.clone(), raymer_climb_fraction(*mach), None),
            Segment::Combat {
                name,
                duration,
                thrust_ratio,
                sfc,
            }
            | Segment::Hover {
                name,
                duration,
                thrust_ratio,
                sfc,
            } => (
                name.clone(),
                (-sfc.0 * thrust_ratio * duration.0).exp(),
                None,
            ),
        };
        beta *= frac;
        out.push(SegmentResult {
            name,
            fraction: frac,
            l_over_d: ld,
        });
    }
    MissionResult {
        segments: out,
        end_fraction: beta,
        fuel_fraction: reserve * (1.0 - beta),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Qty;

    #[test]
    fn propeller_loiter_uses_0866_of_max_ld() {
        // Hand calculation (Raymer 6th ed. p. 41 and Eq. 6.15 with the 0.866 table entry):
        // CD0 = 0.02, K1 = 0.08: (L/D)max = 0.5 / sqrt(0.0016) = 12.5, prop loiter L/D = 0.866 * 12.5 = 10.825.
        // Equivalent sfc 0.8 /h for 1 h: W_end/W_start = exp(-0.8 / 10.825) = 0.92876.
        let aero = Aero {
            cd0: 0.02,
            k1: 0.08,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = |prop| {
            vec![Segment::Loiter {
                name: "l".into(),
                endurance: Qty(3600.0),
                sfc: Qty(0.8 / 3600.0),
                propeller: prop,
            }]
        };
        let r = fuel_fraction(&seg(Some(true)), &aero, 3000.0, 1.0);
        assert!((r.segments[0].l_over_d.unwrap() - 10.825).abs() < 1e-9);
        assert!(
            (r.end_fraction - 0.92876).abs() < 5e-5,
            "{}",
            r.end_fraction
        );
        // Jet (and files that say nothing) keep (L/D)max = 12.5.
        let j = fuel_fraction(&seg(None), &aero, 3000.0, 1.0);
        assert!((j.segments[0].l_over_d.unwrap() - 12.5).abs() < 1e-9);
    }

    #[test]
    fn loiter_ld_includes_the_drag_bucket_term() {
        let mut aero = Aero {
            cd0: 0.02,
            k1: 0.08,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Loiter {
            name: "l".into(),
            endurance: Qty(3600.0),
            sfc: Qty(1e-4),
            propeller: None,
        }];
        let ld0 = fuel_fraction(&seg, &aero, 3000.0, 1.0).segments[0]
            .l_over_d
            .unwrap();
        assert!((ld0 - 0.5 / (0.02_f64 * 0.08).sqrt()).abs() < 1e-12);
        // Drag bucket: max L/D of CD0 + K1 CL^2 + K2 CL is 1 / (2 sqrt(CD0 K1) + K2).
        aero.k2 = -0.01;
        let ld = fuel_fraction(&seg, &aero, 3000.0, 1.0).segments[0]
            .l_over_d
            .unwrap();
        let best = (0..4000)
            .map(|i| {
                let cl = 0.001 * (i as f64 + 1.0);
                cl / (aero.cd0 + aero.k1 * cl * cl + aero.k2 * cl)
            })
            .fold(0.0, f64::max);
        assert!((ld - best).abs() / best < 1e-3, "{ld} vs scan {best}");
    }

    #[test]
    fn climb_and_burn_segments() {
        let aero = Aero {
            cd0: 0.02,
            k1: 0.08,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![
            Segment::Climb {
                name: "c".into(),
                mach: 0.8,
            },
            Segment::Combat {
                name: "b".into(),
                duration: Qty(120.0),
                thrust_ratio: 0.8,
                sfc: Qty(1.8 / 3600.0),
            },
            Segment::Hover {
                name: "h".into(),
                duration: Qty(60.0),
                thrust_ratio: 1.0,
                sfc: Qty(0.5 / 3600.0),
            },
        ];
        let r = fuel_fraction(&seg, &aero, 3000.0, 1.0);
        // Raymer: Mach 0.1-0.8 is about 0.9805.
        assert!((r.segments[0].fraction - 0.9805).abs() < 1e-3);
        assert!((r.segments[1].fraction - (-1.8 / 3600.0 * 0.8 * 120.0f64).exp()).abs() < 1e-12);
        assert!((r.segments[2].fraction - (-0.5 / 3600.0 * 60.0f64).exp()).abs() < 1e-12);
    }

    #[test]
    fn breguet_matches_hand_calc() {
        let aero = Aero {
            cd0: 0.02,
            k1: 0.1,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Cruise {
            name: "c".into(),
            range: Qty(1_000_000.0),
            altitude: Qty(0.0),
            mach: None,
            speed: Some(Qty(200.0)),
            sfc: Qty(1.0 / 3600.0),
        }];
        let r = fuel_fraction(&seg, &aero, 3000.0, 1.0);
        let q = 0.5 * 1.225 * 200.0 * 200.0;
        let cl = 3000.0 / q;
        let ld: f64 = cl / (0.02 + 0.1 * cl * cl);
        let expect = (-1_000_000.0 / 3600.0 / (200.0 * ld)).exp();
        assert!((r.end_fraction - expect).abs() < 1e-6);
    }

    #[test]
    fn loiter_uses_max_ld() {
        let aero = Aero {
            cd0: 0.02,
            k1: 0.08,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        };
        let seg = vec![Segment::Loiter {
            name: "l".into(),
            endurance: Qty(3600.0),
            sfc: Qty(0.8 / 3600.0),
            propeller: None,
        }];
        let r = fuel_fraction(&seg, &aero, 3000.0, 1.0);
        let ld = 0.5 / (0.02f64 * 0.08).sqrt();
        assert!((r.end_fraction - (-0.8 / ld).exp()).abs() < 1e-9);
    }
}
