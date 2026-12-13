//! Propulsion lapse models.
//!
//! The lapse `alpha` is installed thrust (or power) at flight conditions divided by the
//! sea-level static value. Models follow the forms used in Mattingly, Heiser & Pratt,
//! *Aircraft Engine Design* / Mattingly, *Elements of Propulsion*.
//!
//! Verified against Mattingly, Heiser and Pratt, *Aircraft Engine Design* 2nd ed., Sec. 2.3.2,
//! Eqs. (2.52) to (2.55) (high-bypass, low-bypass mixed-flow, turbojet). The turboprop thrust
//! model, Eq. (2.56), is not used: propellers use the power-lapse models below.

use crate::atmosphere::isa;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Propulsion {
    /// High-bypass turbofan (thrust-based).
    HighBypass {
        #[serde(default = "tr_hb")]
        throttle_ratio: f64,
        /// Catalog engine id (`acd engines`); report-only, see `engine_catalog`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine: Option<String>,
    },
    /// Low-bypass mixed-flow turbofan, dry / military power (thrust-based), Eq. (2.54b).
    LowBypassDry {
        #[serde(default = "tr_lb")]
        throttle_ratio: f64,
        /// Catalog engine id (`acd engines`); report-only, see `engine_catalog`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine: Option<String>,
    },
    /// Low-bypass mixed-flow turbofan with afterburner, maximum power (thrust-based), Eq. (2.54a).
    LowBypassMax {
        #[serde(default = "tr_lb")]
        throttle_ratio: f64,
        /// Catalog engine id (`acd engines`); report-only, see `engine_catalog`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine: Option<String>,
    },
    /// Turbojet, Eq. (2.55): `military = false` is maximum (afterburning) power.
    Turbojet {
        #[serde(default = "tr_lb")]
        throttle_ratio: f64,
        #[serde(default)]
        military: bool,
        /// Catalog engine id (`acd engines`); report-only, see `engine_catalog`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine: Option<String>,
    },
    /// Propeller: the sizing axis becomes power loading P/W.
    Propeller {
        #[serde(default = "eta_default")]
        eta: f64,
        #[serde(default)]
        lapse: PropLapse,
        /// Optional efficiency versus true airspeed, `[[v m/s, eta], ...]` with increasing speeds
        /// (for example from the propeller module). Linear between points, constant outside.
        /// When empty the constant `eta` applies at every speed.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        eta_curve: Vec<[f64; 2]>,
        /// Catalog engine id (`acd engines`); report-only, see `engine_catalog`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        engine: Option<String>,
    },
}

/// Piecewise-linear interpolation of `[x, y]` points (constant outside); `None` when empty.
pub fn interp_curve(c: &[[f64; 2]], x: f64) -> Option<f64> {
    let (first, last) = (c.first()?, c.last()?);
    if x <= first[0] {
        return Some(first[1]);
    }
    if x >= last[0] {
        return Some(last[1]);
    }
    let i = c.partition_point(|p| p[0] <= x);
    let (a, b) = (c[i - 1], c[i]);
    Some(a[1] + (x - a[0]) / (b[0] - a[0]) * (b[1] - a[1]))
}

fn tr_hb() -> f64 {
    1.07
}
fn tr_lb() -> f64 {
    1.0
}
fn eta_default() -> f64 {
    0.8
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PropLapse {
    /// Naturally aspirated piston: sigma - (1 - sigma)/7.55.
    #[default]
    Piston,
    /// Power proportional to total-pressure ratio (simple turboprop estimate).
    PressureRatio,
}

impl Propulsion {
    /// Propeller efficiency at true airspeed `v` (m/s): the `eta_curve` when given, else the
    /// constant `eta`. 1.0 for jets (thrust-based sizing).
    pub fn eta_at(&self, v: f64) -> f64 {
        match self {
            Propulsion::Propeller { eta, eta_curve, .. } => {
                interp_curve(eta_curve, v).unwrap_or(*eta)
            }
            _ => 1.0,
        }
    }

    pub fn is_propeller(&self) -> bool {
        matches!(self, Propulsion::Propeller { .. })
    }

    /// Name of the sizing axis.
    pub fn axis_label(&self) -> &'static str {
        if self.is_propeller() {
            "P/W (W/N)"
        } else {
            "T/W"
        }
    }

    /// Lapse at altitude `h` (m) and Mach `m`.
    pub fn alpha(&self, h: f64, m: f64) -> f64 {
        self.alpha_atm(&isa(h), m)
    }

    /// Lapse for an explicit atmosphere state (e.g. a non-standard day built with
    /// [`crate::atmosphere::isa_offset`]) at Mach `m`.
    pub fn alpha_atm(&self, a: &crate::atmosphere::Atmosphere, m: f64) -> f64 {
        let ram = 1.0 + 0.2 * m * m;
        let theta0 = a.theta * ram;
        let delta0 = a.delta * ram.powf(3.5);
        match self {
            Propulsion::HighBypass {
                throttle_ratio: tr, ..
            } => {
                let base = 1.0 - 0.49 * m.sqrt();
                if theta0 <= *tr {
                    delta0 * base
                } else {
                    delta0 * (base - 3.0 * (theta0 - tr) / (1.5 + m))
                }
            }
            Propulsion::LowBypassDry {
                throttle_ratio: tr, ..
            } => {
                if theta0 <= *tr {
                    0.6 * delta0
                } else {
                    0.6 * delta0 * (1.0 - 3.8 * (theta0 - tr) / theta0)
                }
            }
            Propulsion::LowBypassMax {
                throttle_ratio: tr, ..
            } => {
                if theta0 <= *tr {
                    delta0
                } else {
                    delta0 * (1.0 - 3.5 * (theta0 - tr) / theta0)
                }
            }
            Propulsion::Turbojet {
                throttle_ratio: tr,
                military,
                ..
            } => {
                let sm = m.sqrt();
                match (military, theta0 <= *tr) {
                    (false, true) => delta0 * (1.0 - 0.3 * (theta0 - 1.0) - 0.1 * sm),
                    (false, false) => {
                        delta0
                            * (1.0 - 0.3 * (theta0 - 1.0) - 0.1 * sm - 1.5 * (theta0 - tr) / theta0)
                    }
                    (true, true) => 0.8 * delta0 * (1.0 - 0.16 * sm),
                    (true, false) => {
                        0.8 * delta0
                            * (1.0 - 0.16 * sm - 24.0 * (theta0 - tr) / ((9.0 + m) * theta0))
                    }
                }
            }
            Propulsion::Propeller { lapse, .. } => match lapse {
                PropLapse::Piston => a.sigma - (1.0 - a.sigma) / 7.55,
                PropLapse::PressureRatio => delta0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn eta_curve_interpolates_and_falls_back() {
        let flat = Propulsion::Propeller {
            eta: 0.8,
            lapse: PropLapse::Piston,
            eta_curve: vec![],
            engine: None,
        };
        assert_eq!(flat.eta_at(10.0), 0.8);
        let p = Propulsion::Propeller {
            eta: 0.8,
            lapse: PropLapse::Piston,
            eta_curve: vec![[20.0, 0.5], [60.0, 0.9]],
            engine: None,
        };
        assert_eq!(p.eta_at(0.0), 0.5);
        assert!((p.eta_at(40.0) - 0.7).abs() < 1e-12);
        assert_eq!(p.eta_at(200.0), 0.9);
        assert_eq!(
            Propulsion::HighBypass {
                throttle_ratio: 1.0,
                engine: None
            }
            .eta_at(50.0),
            1.0
        );
    }

    use super::*;
    #[test]
    fn sea_level_static_is_unity_for_max_power() {
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        assert!((p.alpha(0.0, 0.0) - 1.0).abs() < 1e-12);
        let h = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        assert!((h.alpha(0.0, 0.0) - 1.0).abs() < 1e-12);
    }
    #[test]
    fn turbojet_models_match_book_equations() {
        let mj = Propulsion::Turbojet {
            throttle_ratio: 0.85,
            military: true,
            engine: None,
        };
        let xj = Propulsion::Turbojet {
            throttle_ratio: 0.85,
            military: false,
            engine: None,
        };
        // Hand evaluation of Eq. (2.55) at M = 0.9, 10 km (theta0 > TR).
        let a = isa(10_000.0);
        let ram = 1.0 + 0.2 * 0.81;
        let (th, de) = (a.theta * ram, a.delta * ram.powf(3.5));
        assert!(th > 0.85);
        let max_expect =
            de * (1.0 - 0.3 * (th - 1.0) - 0.1 * 0.9_f64.sqrt() - 1.5 * (th - 0.85) / th);
        let mil_expect =
            0.8 * de * (1.0 - 0.16 * 0.9_f64.sqrt() - 24.0 * (th - 0.85) / ((9.0 + 0.9) * th));
        assert!((xj.alpha(10_000.0, 0.9) - max_expect).abs() < 1e-12);
        assert!((mj.alpha(10_000.0, 0.9) - mil_expect).abs() < 1e-12);
    }

    #[test]
    fn thrust_falls_with_altitude() {
        let h = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        assert!(h.alpha(11_000.0, 0.8) < h.alpha(0.0, 0.8));
        assert!(h.alpha(11_000.0, 0.8) > 0.0);
    }
}
