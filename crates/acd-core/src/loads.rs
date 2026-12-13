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
    /// 14 CFR 25.341(a) discrete gust: `U_ds = U_ref F_g (H/350 ft)^(1/6)`, swept over the gust
    /// gradient `H` from 30 to 350 ft. `U_ref` is 56 ft/s EAS at sea level, 44 ft/s at 15,000 ft
    /// and 20.86 ft/s at 60,000 ft between VB and VC, and half of that at VD (the CS-25 values are
    /// the same numbers in SI: 17.07, 13.41 and 6.36 m/s).
    Far25,
    /// 14 CFR 25.341(b) continuous turbulence: `n = 1 +- A U_sigma` with `U_sigma = U_sigma_ref F_g`
    /// (90 ft/s TAS at sea level, 79 ft/s from 24,000 ft to 60,000 ft, half at VD) and `A` the rms
    /// load factor per unit rms gust velocity of a rigid airplane in heave, for the von Karman
    /// spectrum with L = 2500 ft.
    Far25Continuous,
    /// The larger of `far25` (discrete) and `far25_continuous` at each speed, as 25.341 requires
    /// both to be met.
    Far25Envelope,
}

/// 25.341(a)(5): reference gust velocity breakpoints, ft/s EAS at 0, 15,000 and 60,000 ft.
const FAR25_UREF_FT: [(f64, f64); 3] = [(0.0, 56.0), (15_000.0, 44.0), (60_000.0, 20.86)];
/// 25.341(a)(3) and (4): gust gradient range and reference length, ft.
const FAR25_H_MIN_FT: f64 = 30.0;
const FAR25_H_MAX_FT: f64 = 350.0;
/// 25.341(b)(3)(i): reference turbulence intensity U_sigma_ref, ft/s TAS at 0, 24,000 and 60,000 ft.
const FAR25_SIGMA_FT: [(f64, f64); 3] = [(0.0, 90.0), (24_000.0, 79.0), (60_000.0, 79.0)];
/// 25.341(b)(2): turbulence scale length L, ft.
pub(crate) const FAR25_TURB_L_FT: f64 = 2500.0;
/// von Karman spectrum constant `1.339` (MIL-F-8785C form). The rounded constant makes
/// `int_0^inf Phi dOmega = 1` to about 1e-5 (unit test).
pub(crate) const VK_K: f64 = 1.339;
/// Log-spaced intervals and the range of the reduced frequency `x = 1.339 L Omega` used to
/// integrate the response spectrum.
const TURB_N: usize = 1400;
const TURB_X_MIN: f64 = 1e-6;
const TURB_X_MAX: f64 = 1e8;
/// Number of gradient distances in the sweep (both ends included).
pub(crate) const FAR25_H_STEPS: usize = 32;

/// 25.341(a)(5)(i): reference gust velocity (m/s EAS) between VB and VC at altitude `alt_m`.
pub(crate) fn far25_uref_ms(alt_m: f64) -> f64 {
    let h = alt_m / FT;
    let [(h0, u0), (h1, u1), (h2, u2)] = FAR25_UREF_FT;
    let u = if h <= h0 {
        u0
    } else if h <= h1 {
        u0 + (u1 - u0) * (h - h0) / (h1 - h0)
    } else if h < h2 {
        u1 + (u2 - u1) * (h - h1) / (h2 - h1)
    } else {
        u2
    };
    u * FT
}

/// 25.341(a)(6): flight profile alleviation factor `F_g` at altitude `alt_m`. At sea level
/// `F_g = 0.5 (F_gz + F_gm)` with `F_gz = 1 - Zmo/250000` (Zmo in ft) and
/// `F_gm = sqrt(R2 tan(pi R1 / 4))`, then linear to 1.0 at the maximum operating altitude.
/// `R1` is MLW/MTOW and `R2` is MZFW/MTOW. Without all three of R1, R2 and Zmo there is no
/// alleviation (`F_g = 1`).
pub(crate) fn far25_fg(l: &LoadsSpec, alt_m: f64) -> f64 {
    let (Some(r1), Some(r2), Some(zmo_m)) = (l.mlw_ratio, l.mzfw_ratio, l.max_operating_altitude_m)
    else {
        return 1.0;
    };
    let fgz = 1.0 - (zmo_m / FT) / 250_000.0;
    let fgm = (r2 * (std::f64::consts::FRAC_PI_4 * r1).tan()).sqrt();
    let fg0 = 0.5 * (fgz + fgm);
    let t = (alt_m / zmo_m).clamp(0.0, 1.0);
    fg0 + (1.0 - fg0) * t
}

/// 25.341(a)(4): design gust velocity (m/s) for gradient `h_m`.
pub(crate) fn far25_uds_ms(uref: f64, fg: f64, h_m: f64) -> f64 {
    uref * fg * (h_m / (FAR25_H_MAX_FT * FT)).powf(1.0 / 6.0)
}

/// Critical design gust velocity (m/s) over the gradient sweep, with the gradient (m) that
/// gives it. The quasi-steady response is proportional to `U_ds`, so the sweep picks the largest
/// `U_ds`; a dynamic response would move the critical gradient inward.
pub(crate) fn far25_critical(uref: f64, fg: f64) -> (f64, f64) {
    let (h0, h1) = (FAR25_H_MIN_FT * FT, FAR25_H_MAX_FT * FT);
    let mut best = (f64::MIN, h0);
    for k in 0..FAR25_H_STEPS {
        let h = h0 + (h1 - h0) * k as f64 / (FAR25_H_STEPS - 1) as f64;
        let u = far25_uds_ms(uref, fg, h);
        if u > best.0 {
            best = (u, h);
        }
    }
    best
}

/// 25.341(b)(3)(i): reference turbulence intensity (m/s TAS) between VB and VC at altitude
/// `alt_m`: 90 ft/s at sea level, linear to 79 ft/s at 24,000 ft, constant to 60,000 ft.
pub(crate) fn far25_sigma_ref_ms(alt_m: f64) -> f64 {
    let h = alt_m / FT;
    let [(h0, u0), (h1, u1), (_, u2)] = FAR25_SIGMA_FT;
    let u = if h <= h0 {
        u0
    } else if h < h1 {
        u0 + (u1 - u0) * (h - h0) / (h1 - h0)
    } else {
        u2
    };
    u * FT
}

/// 25.341(b)(3): limit turbulence intensity `U_sigma` (m/s TAS) at speed `v`: `U_sigma_ref F_g`
/// from VB to VC, half of it at VD, linear between VC and VD.
pub(crate) fn far25_sigma_ms(l: &LoadsSpec, v: f64, vc: f64, vd: f64) -> f64 {
    let u = far25_sigma_ref_ms(l.gust_altitude_m) * far25_fg(l, l.gust_altitude_m);
    if v <= vc {
        u
    } else {
        u * (1.0 - 0.5 * ((v - vc) / (vd - vc)).min(1.0))
    }
}

/// Normalized von Karman power spectral density of 25.341(b)(2), per rad/length, for scale `l`
/// (same length unit) and spatial frequency `omega` (rad/length): `int_0^inf Phi dOmega = 1`.
/// Form from MIL-F-8785C (the regulation prints it as an image).
pub(crate) fn von_karman_phi(omega: f64, l: f64) -> f64 {
    let x = VK_K * l * omega;
    l / std::f64::consts::PI * (1.0 + 8.0 / 3.0 * x * x) / (1.0 + x * x).powf(11.0 / 6.0)
}

/// `A^2 = int_0^inf h2(Omega) Phi(Omega) dOmega` of 25.341(b)(2), with `h2 = |H|^2` the squared
/// frequency response (per rad/length). Trapezoid rule on a log-spaced grid of
/// `x = 1.339 L Omega` from 1e-6 to 1e8, plus the analytic high-frequency tail of the spectrum
/// (`int_x^inf Phi dOmega = 4 / (pi 1.339) x^(-2/3)`) times `h2` at the last point.
pub(crate) fn rms_response_sq(h2: &dyn Fn(f64) -> f64, l: f64) -> f64 {
    let (lx0, lx1) = (TURB_X_MIN.ln(), TURB_X_MAX.ln());
    let dl = (lx1 - lx0) / TURB_N as f64;
    let mut sum = 0.0;
    for k in 0..=TURB_N {
        let x = (lx0 + dl * k as f64).exp();
        let om = x / (VK_K * l);
        let f = h2(om) * von_karman_phi(om, l) * om;
        sum += if k == 0 || k == TURB_N { 0.5 * f } else { f };
    }
    let om_max = TURB_X_MAX / (VK_K * l);
    let tail = 4.0 / (std::f64::consts::PI * VK_K) * TURB_X_MAX.powf(-2.0 / 3.0);
    sum * dl + h2(om_max) * tail
}

/// Heave-only rigid airplane: `Delta n / w_g = i w / (g (1 + i w tau))` with `w = V Omega` and
/// `tau = 2 (W/S) / (g rho V a)` (from `m z'' = (rho V S a / 2)(w_g - z')`), so `tau V` does not
/// depend on `V` and `A = a1 V`. Returns `a1` (per m/s TAS gust, per m/s TAS flight speed).
/// At high frequency `|H| -> rho V a / (2 W/S)`, the quasi-steady value without Kg.
pub(crate) fn turb_a1(ws: f64, a: f64, rho: f64, l_m: f64) -> f64 {
    let lam = 2.0 * ws / (G0 * rho * a);
    let h2 = |om: f64| om * om / (G0 * G0 * (1.0 + lam * lam * om * om));
    rms_response_sq(&h2, l_m).sqrt()
}

/// Per-condition inputs of the gust load factor increment.
pub(crate) struct GustCtx {
    pub kg: f64,
    pub a: f64,
    pub ws: f64,
    /// `a1` of [`turb_a1`] when a continuous-turbulence profile is selected.
    pub a1: Option<f64>,
}

/// Design gust velocity (m/s) at speed `v` for the 25.341 profile: `U_ref` is constant from VB
/// to VC and falls linearly to half its value at VD (25.341(a)(5)(ii); the straight line between
/// VC and VD is the usual envelope assumption).
fn far25_ude_ms(l: &LoadsSpec, v: f64, vc: f64, vd: f64) -> f64 {
    let alt = l.gust_altitude_m;
    let uref = far25_uref_ms(alt);
    let u = if v <= vc {
        uref
    } else {
        uref + (0.5 * uref - uref) * ((v - vc) / (vd - vc)).min(1.0)
    };
    far25_critical(u, far25_fg(l, alt)).0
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
    /// `far25` only: maximum landing weight over maximum takeoff weight, R1 of 25.341(a)(6).
    #[serde(default)]
    pub mlw_ratio: Option<f64>,
    /// `far25` only: maximum zero fuel weight over maximum takeoff weight, R2 of 25.341(a)(6).
    #[serde(default)]
    pub mzfw_ratio: Option<f64>,
    /// `far25` only: maximum operating altitude Zmo (m). R1, R2 and Zmo together give `F_g`;
    /// otherwise `F_g = 1`.
    #[serde(default)]
    pub max_operating_altitude_m: Option<f64>,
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
        // The 25.341 profile needs R1, R2 and Zmo: use `LoadsSpec::ude` (no alleviation here).
        GustProfile::Far25 | GustProfile::Far25Envelope => {
            let spec = LoadsSpec {
                gust: profile,
                gust_altitude_m: alt_m,
                ..Default::default()
            };
            far25_ude_ms(&spec, v, vc, vd)
        }
        GustProfile::Far25Continuous => {
            let spec = LoadsSpec {
                gust: profile,
                gust_altitude_m: alt_m,
                ..Default::default()
            };
            far25_sigma_ms(&spec, v, vc, vd)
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
    /// Gust velocity (m/s) at equivalent airspeed `v` for this spec's profile.
    pub(crate) fn ude(&self, v: f64, vb: f64, vc: f64, vd: f64) -> f64 {
        match self.gust {
            GustProfile::Far25 | GustProfile::Far25Envelope => far25_ude_ms(self, v, vc, vd),
            GustProfile::Far25Continuous => far25_sigma_ms(self, v, vc, vd),
            g => ude_ms(g, self.gust_altitude_m, v, vb, vc, vd),
        }
    }

    /// Context for [`LoadsSpec::gust_dn`] (integrates the turbulence response once).
    pub(crate) fn gust_ctx(&self, kg: f64, a: f64, ws: f64) -> GustCtx {
        let a1 = matches!(
            self.gust,
            GustProfile::Far25Continuous | GustProfile::Far25Envelope
        )
        .then(|| {
            let rho = isa(self.gust_altitude_m).density;
            turb_a1(ws, a, rho, FAR25_TURB_L_FT * FT)
        });
        GustCtx { kg, a, ws, a1 }
    }

    /// Positive gust load factor increment at equivalent airspeed `v`. Discrete profiles:
    /// `Kg rho0 Ude V a / (2 W/S)`; continuous turbulence: `A U_sigma` with `A = a1 V_TAS`
    /// (25.341(b)(1)).
    pub(crate) fn gust_dn(&self, v: f64, vb: f64, vc: f64, vd: f64, c: &GustCtx) -> f64 {
        let discrete = |u: f64| c.kg * RHO0 * u * v * c.a / (2.0 * c.ws);
        let turb = || {
            let rho = isa(self.gust_altitude_m).density;
            let v_tas = v * (RHO0 / rho).sqrt();
            c.a1.unwrap_or(0.0) * v_tas * far25_sigma_ms(self, v, vc, vd)
        };
        match self.gust {
            GustProfile::Far25Continuous => turb(),
            GustProfile::Far25Envelope => discrete(far25_ude_ms(self, v, vc, vd)).max(turb()),
            _ => discrete(self.ude(v, vb, vc, vd)),
        }
    }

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
        pos("max_operating_altitude_m", self.max_operating_altitude_m)?;
        for (name, v) in [
            ("mlw_ratio", self.mlw_ratio),
            ("mzfw_ratio", self.mzfw_ratio),
        ] {
            if matches!(v, Some(x) if x.is_nan() || x <= 0.0 || x > 1.0) {
                return Err(format!("[loads] {name} must be in (0, 1]"));
            }
        }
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
        let ctx = self.gust_ctx(kg, a, ws);
        let dn = |v: f64, vb: f64| self.gust_dn(v, vb, vc, vd, &ctx);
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
            self.ude(vb, vb, vc, vd),
            self.ude(vc, vb, vc, vd),
            self.ude(vd, vb, vc, vd),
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
            notes.push("Gust speeds are the FAR 23.333(c) values; they are also used for the transport and military categories as a first look. Use `gust = far25` for the 14 CFR 25.341 discrete gust.".into());
        }
        if self.gust == GustProfile::Far25 {
            let alt = self.gust_altitude_m;
            let fg = far25_fg(self, alt);
            let (_, h_crit) = far25_critical(far25_uref_ms(alt), fg);
            notes.push(format!(
                "14 CFR 25.341(a) discrete gust: U_ref {:.2} m/s EAS, F_g {:.3}, gradient swept 30 to 350 ft, critical H = {:.1} m ({:.0} ft). The response is rigid and quasi-steady with Kg alleviation (not the dynamic analysis 25.341(a)(1) asks for), so the largest gradient is critical.",
                far25_uref_ms(alt), fg, h_crit, h_crit / FT
            ));
            if self.mlw_ratio.is_none()
                || self.mzfw_ratio.is_none()
                || self.max_operating_altitude_m.is_none()
            {
                notes.push("mlw_ratio, mzfw_ratio and max_operating_altitude_m are not all given: F_g = 1 (no flight profile alleviation).".into());
            }
        }
        if matches!(
            self.gust,
            GustProfile::Far25Continuous | GustProfile::Far25Envelope
        ) {
            let alt = self.gust_altitude_m;
            let fg = far25_fg(self, alt);
            let a1 = ctx.a1.unwrap_or(0.0);
            notes.push(format!(
                "14 CFR 25.341(b) continuous turbulence: U_sigma_ref {:.2} m/s TAS, F_g {:.3}, von Karman spectrum L = 2500 ft, rigid heave-only response (A = {:.4} per m/s TAS at VC, no Kg); limit load n = 1 +- A U_sigma. The regulation asks for unsteady aerodynamics and all significant degrees of freedom, so this is a first look.",
                far25_sigma_ref_ms(alt), fg, a1 * vc * (RHO0 / isa(alt).density).sqrt()
            ));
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

    /// 14 CFR 25.341(a)(5): 56 / 44 / 20.86 ft/s EAS at 0 / 15,000 / 60,000 ft, which CS-25 gives
    /// as 17.07 / 13.41 / 6.36 m/s.
    #[test]
    fn far25_reference_gust_velocities() {
        assert!((far25_uref_ms(0.0) - 17.07).abs() < 0.005);
        assert!((far25_uref_ms(4572.0) - 13.41).abs() < 0.005);
        assert!((far25_uref_ms(18288.0) - 6.36).abs() < 0.005);
        // Linear in between and held beyond the end points.
        let mid = 0.5 * (far25_uref_ms(0.0) + far25_uref_ms(4572.0));
        assert!((far25_uref_ms(2286.0) - mid).abs() < 1e-9);
        assert_eq!(far25_uref_ms(30_000.0), far25_uref_ms(18288.0));
    }

    /// 25.341(a)(4): the design gust is the reference value at the 350 ft gradient and
    /// (30/350)^(1/6) = 0.6402 of it at 30 ft.
    #[test]
    fn far25_design_gust_and_gradient_sweep() {
        let uref = far25_uref_ms(0.0);
        let u350 = far25_uds_ms(uref, 1.0, 350.0 * FT);
        assert!((u350 / FT - 56.0).abs() < 1e-9);
        let u30 = far25_uds_ms(uref, 1.0, 30.0 * FT);
        assert!((u30 / u350 - (30.0f64 / 350.0).powf(1.0 / 6.0)).abs() < 1e-12);
        assert!((u30 / u350 - 0.6640).abs() < 1e-3);
        let (u, h) = far25_critical(uref, 1.0);
        assert!((u - u350).abs() < 1e-9 && (h / FT - 350.0).abs() < 1e-9);
    }

    /// 25.341(a)(6): F_g = 0.5 (F_gz + F_gm), F_gz = 1 - Zmo/250000, F_gm = sqrt(R2 tan(pi R1/4)),
    /// rising linearly to 1 at Zmo. Hand values for Zmo = 41,000 ft, R1 = 0.8, R2 = 0.85.
    #[test]
    fn far25_flight_profile_alleviation() {
        let l = LoadsSpec {
            gust: GustProfile::Far25,
            mlw_ratio: Some(0.8),
            mzfw_ratio: Some(0.85),
            max_operating_altitude_m: Some(41_000.0 * FT),
            ..Default::default()
        };
        let fgz: f64 = 1.0 - 41_000.0 / 250_000.0; // 0.836
        let fgm = (0.85f64 * (0.8f64 * std::f64::consts::PI / 4.0).tan()).sqrt(); // 0.7858
        assert!((fgz - 0.836).abs() < 1e-12 && (fgm - 0.7858).abs() < 1e-3);
        assert!((far25_fg(&l, 0.0) - 0.5 * (fgz + fgm)).abs() < 1e-12);
        assert!((far25_fg(&l, 0.0) - 0.8109).abs() < 1e-3);
        assert!((far25_fg(&l, 41_000.0 * FT) - 1.0).abs() < 1e-12);
        let half = far25_fg(&l, 20_500.0 * FT);
        assert!((half - 0.5 * (far25_fg(&l, 0.0) + 1.0)).abs() < 1e-12);
        // No inputs, no alleviation.
        let none = LoadsSpec {
            gust: GustProfile::Far25,
            ..Default::default()
        };
        assert_eq!(far25_fg(&none, 0.0), 1.0);
    }

    /// The VD gust is half the VC one, and the V-n gust factor follows Kg rho0 U_ds V a / (2 W/S).
    #[test]
    fn far25_vn_gust_increment() {
        let l = LoadsSpec {
            vc_eas_ms: Some(150.0),
            gust: GustProfile::Far25,
            n_max: Some(2.5),
            ..Default::default()
        };
        let d = l.vn(60_000.0 * G0, 120.0, 1.5, 0.8).unwrap();
        assert!((d.ude_ms[1] - 17.0688).abs() < 1e-3);
        assert!((d.ude_ms[2] - 0.5 * d.ude_ms[1]).abs() < 1e-9);
        let expect = d.kg * RHO0 * d.ude_ms[1] * d.vc * 5.0 / (2.0 * d.wing_loading);
        assert!((d.dn_gust[1] - expect).abs() < 1e-12);
        assert!(d.notes.iter().any(|n| n.contains("25.341")));
    }

    #[test]
    fn far25_inputs_are_checked() {
        let bad = LoadsSpec {
            mlw_ratio: Some(1.2),
            ..Default::default()
        };
        assert!(bad.check().is_err());
        let bad = LoadsSpec {
            max_operating_altitude_m: Some(-1.0),
            ..Default::default()
        };
        assert!(bad.check().is_err());
    }

    #[test]
    fn von_karman_phi_limits_and_normalization() {
        let l = FAR25_TURB_L_FT * FT;
        // Phi(0) = L / pi.
        assert!((von_karman_phi(0.0, l) - l / std::f64::consts::PI).abs() < 1e-12 * l);
        // High-frequency slope -5/3 on log axes.
        let (o1, o2) = (1.0, 10.0);
        let slope = (von_karman_phi(o2, l) / von_karman_phi(o1, l)).ln() / (o2 / o1).ln();
        assert!((slope + 5.0 / 3.0).abs() < 1e-3, "{slope}");
        // The integral of the normalized spectrum is one (h2 = 1), tail included.
        let i = rms_response_sq(&|_| 1.0, l);
        assert!((i - 1.0).abs() < 2e-5, "{i}");
        // Scaling: the integral of a unit response does not depend on the scale length.
        assert!((rms_response_sq(&|_| 1.0, 100.0) - 1.0).abs() < 2e-5);
        // Variance of the gust itself: A^2 sigma^2 with H = 1 and sigma = 1 is 1; with H = 2 it is 4.
        assert!((rms_response_sq(&|_| 4.0, l) - 4.0).abs() < 8e-5);
    }

    #[test]
    fn sigma_ref_profile_of_25_341_b_3() {
        assert!((far25_sigma_ref_ms(0.0) / FT - 90.0).abs() < 1e-9);
        assert!((far25_sigma_ref_ms(24_000.0 * FT) / FT - 79.0).abs() < 1e-9);
        assert!((far25_sigma_ref_ms(12_000.0 * FT) / FT - 84.5).abs() < 1e-9);
        assert!((far25_sigma_ref_ms(60_000.0 * FT) / FT - 79.0).abs() < 1e-9);
        let l = LoadsSpec::default();
        let (vc, vd) = (60.0, 84.0);
        let u = far25_sigma_ms(&l, 40.0, vc, vd);
        assert!((u / FT - 90.0).abs() < 1e-9);
        assert!((far25_sigma_ms(&l, vd, vc, vd) / FT - 45.0).abs() < 1e-9);
        assert!((far25_sigma_ms(&l, 72.0, vc, vd) / FT - 67.5).abs() < 1e-9);
    }

    /// Worked number: W/S = 1200 N/m2, a = 5, sea level. Heave lag length `2 (W/S)/(g rho a)` is
    /// 39.956 m and `A = a1 V` with `a1 = 9.2224e-4` (scipy quad of the same integral, tail
    /// added analytically), below the quasi-steady bound `1/(g lam) = 2.5521e-3`. At V = 60 m/s TAS
    /// and U_sigma = 90 ft/s: `Delta n = 0.05533 * 27.432 = 1.518`.
    #[test]
    fn heave_response_worked_number() {
        let a1 = turb_a1(1200.0, 5.0, 1.225, FAR25_TURB_L_FT * FT);
        assert!((a1 - 9.2224e-4).abs() < 2e-8, "{a1}");
        let bound = 1.0 / (G0 * 2.0 * 1200.0 / (G0 * 1.225 * 5.0));
        assert!(a1 < bound);
        let dn = a1 * 60.0 * 90.0 * FT;
        assert!((dn - 1.518).abs() < 2e-3, "{dn}");
        // Heavier wing loading approaches the quasi-steady value.
        assert!(turb_a1(1e6, 5.0, 1.225, 762.0) > 0.9 * 1.225 * 5.0 / (2.0 * 1e6));
    }

    #[test]
    fn continuous_profile_drives_the_vn_and_envelope_takes_the_larger() {
        let base = |g: GustProfile| LoadsSpec {
            gust: g,
            n_max: Some(1.2),
            vc_eas_ms: Some(60.0),
            aspect_ratio: Some(7.5),
            ..Default::default()
        };
        let w = 1200.0 * 14.0 * G0;
        let c = base(GustProfile::Far25Continuous)
            .vn(w, 14.0, 1.4, 0.8)
            .unwrap();
        let d = base(GustProfile::Far25).vn(w, 14.0, 1.4, 0.8).unwrap();
        let e = base(GustProfile::Far25Envelope)
            .vn(w, 14.0, 1.4, 0.8)
            .unwrap();
        assert!(c.n_limit_pos > 1.2 && c.positive_driver == "gust");
        assert!((e.n_limit_pos - c.n_limit_pos.max(d.n_limit_pos)).abs() < 1e-9);
        assert!(c.notes.iter().any(|n| n.contains("25.341(b)")));
        // Speed-proportional response: the VC increment is 60/VD-scaled by the halved sigma at VD.
        assert!((c.dn_gust[2] / c.dn_gust[1] - 0.5 * 84.0 / 60.0).abs() < 1e-9);
    }
}
