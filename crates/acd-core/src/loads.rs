//! Flight loads: the V-n (maneuver and gust) envelope.
//!
//! Maneuver envelope and limit load factors follow Raymer, *Aircraft Design: A Conceptual Approach*,
//! 6th ed., Ch. 14 (Table 14.2, Figs. 14.3 and 14.6); the discrete-gust load factor and the gust
//! alleviation factor are Eqs. 14.4 to 14.8 of Raymer and Eqs. 19.1 and 19.2 of Nicolai and
//! Carichner, *Fundamentals of Aircraft and Airship Design*, Vol. 1 (the 498 in Eq. 19.1 is the
//! imperial form of `rho0 / 2`). Gust velocities of 66, 50 and 25 ft/s at VB, VC and VD, reducing
//! linearly above 20,000 ft to 38, 25 and 12.5 ft/s at 50,000 ft, are the FAR 23.333(c) values
//! (Nicolai Fig. 19.2). The ultimate factor is 1.5 on limit (Raymer Ch. 14).
//!
//! This is a preliminary envelope, not a certification loads analysis: the airplane is a rigid
//! quasi-steady body with a single lift-curve slope.

#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::atmosphere::{isa, G0};
use serde::{Deserialize, Serialize};

pub(crate) const RHO0: f64 = 1.225;
const FT: f64 = 0.3048;

/// Airplane category for default limit load factors (Raymer Table 14.2, upper-middle values).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadCategory {
    /// General aviation, normal (FAR 23): +3.8 / -1.52.
    GaNormal,
    GaUtility,
    GaAerobatic,
    #[default]
    Transport,
    StrategicBomber,
    TacticalBomber,
    Fighter,
}

impl LoadCategory {
    /// Default (n_max, n_min).
    pub fn limits(self) -> (f64, f64) {
        match self {
            LoadCategory::GaNormal => (3.8, -1.52),
            LoadCategory::GaUtility => (4.4, -1.8),
            LoadCategory::GaAerobatic => (6.0, -3.0),
            LoadCategory::Transport => (3.5, -1.0),
            LoadCategory::StrategicBomber => (3.0, -1.0),
            LoadCategory::TacticalBomber => (4.0, -2.0),
            LoadCategory::Fighter => (7.5, -3.0),
        }
    }
}

/// Gust velocity schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GustProfile {
    /// FAR 23.333(c): 66 / 50 / 25 ft/s at VB / VC / VD, reduced above 20,000 ft.
    #[default]
    Far,
    /// Raymer: 30 ft/s up to cruise, dropping linearly to 15 ft/s at VD.
    Raymer,
}

/// `[loads]` project section. Every field has a default.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LoadsSpec {
    #[serde(default)]
    pub category: LoadCategory,
    /// Limit maneuver load factor (default from the category).
    #[serde(default)]
    pub n_max: Option<f64>,
    /// Limit negative load factor, a negative number (default from the category).
    #[serde(default)]
    pub n_min: Option<f64>,
    /// Design cruise speed VC, equivalent airspeed (m/s). Required by the V-n diagram.
    pub vc_eas_ms: Option<f64>,
    /// Design dive speed VD (m/s EAS). Default 1.4 VC (Raymer: 40 to 50 % above cruise).
    #[serde(default)]
    pub vd_eas_ms: Option<f64>,
    /// Whole-airplane lift-curve slope per radian (default 5.0).
    #[serde(default)]
    pub cl_alpha_per_rad: Option<f64>,
    /// Wing aspect ratio, used for the mean chord (default 8).
    #[serde(default)]
    pub aspect_ratio: Option<f64>,
    /// Altitude of the gust condition (m). Default sea level.
    #[serde(default)]
    pub gust_altitude_m: f64,
    #[serde(default)]
    pub gust: GustProfile,
    /// Negative maximum lift coefficient magnitude as a fraction of the positive one (default 0.8).
    #[serde(default)]
    pub negative_clmax_ratio: Option<f64>,
}

/// One point of the envelope: equivalent airspeed (m/s) and load factor.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct VnPoint {
    pub v: f64,
    pub n: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct VnDiagram {
    pub weight_n: f64,
    pub wing_loading: f64,
    pub n_max: f64,
    pub n_min: f64,
    pub vs1: f64,
    pub vs_neg: f64,
    /// Maneuvering speed (positive stall line meets n_max).
    pub va: f64,
    pub vb: f64,
    pub vc: f64,
    pub vd: f64,
    pub kg: f64,
    pub mass_ratio: f64,
    /// Gust load factor increment at VB, VC and VD (positive gust; the negative gust is its mirror).
    pub dn_gust: [f64; 3],
    pub ude_ms: [f64; 3],
    /// Maneuver polygon, closed, clockwise from (0,0).
    pub maneuver: Vec<VnPoint>,
    /// Positive gust line (0,1) through VB, VC, VD.
    pub gust_up: Vec<VnPoint>,
    pub gust_down: Vec<VnPoint>,
    /// Combined envelope (outer of maneuver and gust) design limits.
    pub n_limit_pos: f64,
    pub n_limit_neg: f64,
    pub n_ultimate_pos: f64,
    pub n_ultimate_neg: f64,
    /// Which condition sets the positive limit: `maneuver` or `gust`.
    pub positive_driver: &'static str,
    pub negative_driver: &'static str,
    pub notes: Vec<String>,
}

pub(crate) fn ude_ms(profile: GustProfile, alt_m: f64, v: f64, vb: f64, vc: f64, vd: f64) -> f64 {
    match profile {
        GustProfile::Far => {
            // Altitude factor: 1 at or below 20,000 ft, falling to 38/66 at 50,000 ft.
            let h_ft = alt_m / FT;
            let f = if h_ft <= 20_000.0 {
                1.0
            } else if h_ft >= 50_000.0 {
                38.0 / 66.0
            } else {
                1.0 - (1.0 - 38.0 / 66.0) * (h_ft - 20_000.0) / 30_000.0
            };
            let (u_b, u_c, u_d) = (66.0 * f, 50.0 * f, 25.0 * f);
            let u = if v <= vb {
                u_b
            } else if v <= vc {
                u_b + (u_c - u_b) * (v - vb) / (vc - vb)
            } else {
                u_c + (u_d - u_c) * ((v - vc) / (vd - vc)).min(1.0)
            };
            u * FT
        }
        GustProfile::Raymer => {
            let u = if v <= vc {
                30.0
            } else {
                30.0 + (15.0 - 30.0) * ((v - vc) / (vd - vc)).min(1.0)
            };
            u * FT
        }
    }
}

impl LoadsSpec {
    pub fn check(&self) -> Result<(), String> {
        let pos = |name: &str, v: Option<f64>| match v {
            Some(x) if x.is_nan() || x <= 0.0 => Err(format!("[loads] {name} must be positive")),
            _ => Ok(()),
        };
        pos("vc_eas_ms", self.vc_eas_ms)?;
        pos("vd_eas_ms", self.vd_eas_ms)?;
        pos("cl_alpha_per_rad", self.cl_alpha_per_rad)?;
        pos("aspect_ratio", self.aspect_ratio)?;
        pos("negative_clmax_ratio", self.negative_clmax_ratio)?;
        if let Some(n) = self.n_max {
            if n.is_nan() || n <= 1.0 {
                return Err("[loads] n_max must exceed 1".into());
            }
        }
        if let Some(n) = self.n_min {
            if n.is_nan() || n >= 0.0 {
                return Err("[loads] n_min must be negative".into());
            }
        }
        if let (Some(c), Some(d)) = (self.vc_eas_ms, self.vd_eas_ms) {
            if d <= c {
                return Err("[loads] vd_eas_ms must exceed vc_eas_ms".into());
            }
        }
        Ok(())
    }

    /// Build the V-n diagram for an airplane of weight `weight_n` (N) and wing area `s` (m2).
    pub fn vn(
        &self,
        weight_n: f64,
        s: f64,
        cl_max_pos: f64,
        default_neg_ratio: f64,
    ) -> Result<VnDiagram, String> {
        self.check()?;
        let vc = self
            .vc_eas_ms
            .ok_or("[loads] vc_eas_ms (design cruise speed, EAS) is required")?;
        let vd = self.vd_eas_ms.unwrap_or(1.4 * vc);
        let (dn_max, dn_min) = self.category.limits();
        let n_max = self.n_max.unwrap_or(dn_max);
        let n_min = self.n_min.unwrap_or(dn_min);
        let a = self.cl_alpha_per_rad.unwrap_or(5.0);
        let ar = self.aspect_ratio.unwrap_or(8.0);
        let ws = weight_n / s;
        let chord = s / (ar * s).sqrt();
        let neg_ratio = self.negative_clmax_ratio.unwrap_or(default_neg_ratio);
        let rho = isa(self.gust_altitude_m).density;
        let mu = 2.0 * ws / (rho * chord * a * G0);
        let kg = 0.88 * mu / (5.3 + mu);

        let vs1 = (2.0 * ws / (RHO0 * cl_max_pos)).sqrt();
        let vs_neg = (2.0 * ws / (RHO0 * cl_max_pos * neg_ratio)).sqrt();
        let va = vs1 * n_max.sqrt();
        let va_neg = vs_neg * (-n_min).sqrt();

        // Gust increment at speed v (EAS). VB depends on it, so VB is solved by bisection:
        // the speed where the positive stall line meets the positive gust line.
        let dn = |v: f64, vb: f64| {
            kg * RHO0 * ude_ms(self.gust, self.gust_altitude_m, v, vb, vc, vd) * v * a / (2.0 * ws)
        };
        let stall_n = |v: f64| 0.5 * RHO0 * v * v * cl_max_pos / ws;
        // Gust-line speed VB: use the VB-level Ude (profile value at v <= vb).
        let (mut lo, mut hi) = (0.5 * vs1, vc);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if stall_n(mid) < 1.0 + dn(mid, mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let vb = (0.5 * (lo + hi)).min(vc);
        let gust_at = |v: f64| dn(v, vb);
        let dn_gust = [gust_at(vb), gust_at(vc), gust_at(vd)];
        let ude = [
            ude_ms(self.gust, self.gust_altitude_m, vb, vb, vc, vd),
            ude_ms(self.gust, self.gust_altitude_m, vc, vb, vc, vd),
            ude_ms(self.gust, self.gust_altitude_m, vd, vb, vc, vd),
        ];

        // Maneuver polygon: 0 -> positive stall parabola to VA -> n_max to VD -> down to 0 at VD
        // -> back along n_min at VD to the negative corner -> negative stall parabola to 0.
        let mut maneuver = vec![VnPoint { v: 0.0, n: 0.0 }];
        for k in 1..=12 {
            let v = va * k as f64 / 12.0;
            maneuver.push(VnPoint { v, n: stall_n(v) });
        }
        maneuver.push(VnPoint { v: vd, n: n_max });
        maneuver.push(VnPoint { v: vd, n: 0.0 });
        // Raymer: straight line from n_min at cruise to zero at dive speed.
        maneuver.push(VnPoint { v: vc, n: n_min });
        let neg_corner = va_neg.min(vc);
        maneuver.push(VnPoint {
            v: neg_corner,
            n: n_min,
        });
        for k in (0..12).rev() {
            let v = neg_corner * k as f64 / 12.0;
            maneuver.push(VnPoint {
                v,
                n: -0.5 * RHO0 * v * v * cl_max_pos * neg_ratio / ws,
            });
        }

        let line = |sign: f64| {
            vec![
                VnPoint { v: 0.0, n: 1.0 },
                VnPoint {
                    v: vb,
                    n: 1.0 + sign * dn_gust[0],
                },
                VnPoint {
                    v: vc,
                    n: 1.0 + sign * dn_gust[1],
                },
                VnPoint {
                    v: vd,
                    n: 1.0 + sign * dn_gust[2],
                },
            ]
        };
        let gust_up = line(1.0);
        let gust_down = line(-1.0);

        let g_pos = dn_gust.iter().fold(f64::MIN, |m, x| m.max(1.0 + x));
        let g_neg = dn_gust.iter().fold(f64::MAX, |m, x| m.min(1.0 - x));
        let (n_limit_pos, positive_driver) = if g_pos > n_max {
            (g_pos, "gust")
        } else {
            (n_max, "maneuver")
        };
        let (n_limit_neg, negative_driver) = if g_neg < n_min {
            (g_neg, "gust")
        } else {
            (n_min, "maneuver")
        };

        let mut notes = vec![
            "Rigid quasi-steady gust model with one lift-curve slope; gust alleviation by Kg (Raymer Eq. 14.6, Nicolai Eq. 19.2). Aft sweep lowers the real gust factor by about 15 % (Raymer Ch. 14).".to_string(),
        ];
        if self.gust == GustProfile::Far {
            notes.push("Gust speeds are the FAR 23.333(c) values; they are also used for the transport and military categories as a first look. FAR 25.341 and MIL-A-8861 use their own profiles.".into());
        }
        if vb >= vc - 1e-6 {
            notes
                .push("The stall line never meets the gust line below VC: VB is set to VC.".into());
        }
        if self.n_max.is_none() {
            notes.push(format!(
                "Limit load factors are the default for category {:?} (Raymer Table 14.2).",
                self.category
            ));
        }
        Ok(VnDiagram {
            weight_n,
            wing_loading: ws,
            n_max,
            n_min,
            vs1,
            vs_neg,
            va,
            vb,
            vc,
            vd,
            kg,
            mass_ratio: mu,
            dn_gust,
            ude_ms: ude,
            maneuver,
            gust_up,
            gust_down,
            n_limit_pos,
            n_limit_neg,
            n_ultimate_pos: 1.5 * n_limit_pos,
            n_ultimate_neg: 1.5 * n_limit_neg,
            positive_driver,
            negative_driver,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nicolai Ch. 19 worked example (HAARP vehicle): W/S = 5.44 lb/ft2, 20,000 ft, a = 5.73/rad,
    /// c = 10.72 ft gives mu = 4.34 and Kg = 0.40.
    #[test]
    fn nicolai_gust_alleviation_example() {
        let ws = 5.44 * 47.880_26; // N/m2
        let rho = 12.67e-4 * 515.378; // slug/ft3 -> kg/m3
        let mu = 2.0 * ws / (rho * (10.72 * FT) * 5.73 * G0);
        assert!((mu - 4.34).abs() < 0.1, "mu = {mu}");
        let kg = 0.88 * mu / (5.3 + mu);
        assert!((kg - 0.40).abs() < 0.01, "kg = {kg}");
    }

    fn spec() -> LoadsSpec {
        LoadsSpec {
            category: LoadCategory::GaNormal,
            vc_eas_ms: Some(60.0),
            aspect_ratio: Some(7.5),
            ..Default::default()
        }
    }

    #[test]
    fn light_aircraft_envelope_is_ordered_and_gust_critical() {
        // 1000 kg, 16 m2 (W/S about 613 N/m2), CLmax 1.6.
        let d = spec().vn(1000.0 * G0, 16.0, 1.6, 0.8).unwrap();
        assert!(d.vs1 < d.va && d.va < d.vd);
        assert!(d.vb <= d.vc);
        // 1 g stall speed is sqrt(2 W/S / (rho CLmax)).
        assert!((d.vs1 - (2.0 * 613.0 / (1.225 * 1.6_f64)).sqrt()).abs() < 1.0);
        assert!(d.dn_gust[0] > d.dn_gust[2]); // VD gust speed is half the VC value
        assert!(d.n_limit_pos >= d.n_max);
        assert_eq!(d.maneuver.first().unwrap().v, 0.0);
        assert!((d.n_ultimate_pos - 1.5 * d.n_limit_pos).abs() < 1e-12);
    }

    #[test]
    fn heavier_wing_loading_lowers_gust_factor() {
        let a = spec().vn(900.0 * G0, 16.0, 1.6, 0.8).unwrap();
        let b = spec().vn(1500.0 * G0, 16.0, 1.6, 0.8).unwrap();
        assert!(b.dn_gust[1] < a.dn_gust[1]);
    }

    #[test]
    fn missing_vc_is_an_error() {
        let mut s = spec();
        s.vc_eas_ms = None;
        assert!(s.vn(1.0e4, 10.0, 1.6, 0.8).is_err());
    }

    #[test]
    fn altitude_reduces_far_gusts() {
        let lo = ude_ms(GustProfile::Far, 0.0, 50.0, 40.0, 60.0, 84.0);
        let hi = ude_ms(GustProfile::Far, 12_000.0, 50.0, 40.0, 60.0, 84.0);
        assert!(hi < lo);
    }
}
