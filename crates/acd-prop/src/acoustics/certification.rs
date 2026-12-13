//! Noise certification checks for propeller-driven aeroplanes, and an overhead flyover simulation.
//!
//! # Sources
//!
//! * 14 CFR Part 36, Appendix G, "Takeoff Noise Requirements for Propeller-Driven Small Airplane
//!   and Propeller-Driven, Commuter Category Airplane Certification Tests on or After December 22,
//!   1988" (eCFR text): measure LAmax (A-weighted, slow) at the point on the extended runway
//!   centreline 2500 m (8200 ft) from brake release, G36.111(a); limits in G36.301(b) and (c);
//!   corrections in G36.201(b)-(d); validity (>= 6 overflights, 90 % confidence within +-1.5 dB(A))
//!   in G36.203.
//! * ICAO Annex 16 Vol I, Chapter 10 (10.1, 10.3.2, 10.4 a) and b)) and Chapter 6 (6.1, 6.3).
//!   The limit numbers were taken from a published copy of the Annex (CAAM CAD 16 Vol I,
//!   which reproduces Chapters 6 and 10 of the ICAO text). The Annex 16 Appendix 6 adjustment
//!   equations and Attachment A closed-form limit equations could NOT be retrieved; the limit
//!   functions here interpolate linearly in log10(mass) between the stated end points, which is
//!   what 10.4 describes, and the adjustments reuse the Part 36 Appendix G forms (the two
//!   regulations are harmonised, but the ICAO wording was not checked).
//!
//! The 305 m (1000 ft) overflight height is the cruise-flyover height of the Annex 16 Chapter 6
//! procedure (6.5.2: 300 +10/-30 m). Appendix G and Chapter 10 are takeoff tests: the aircraft is
//! on the reference climb path above the 2500 m point, at whatever height the climb gives
//! (G36.111(c), 10.5.2). [`flyover`] simulates any height, so either case can be examined.
use super::tonal::{tonal, Observer};
use super::weighting::a_weight_db;
use crate::bemt::{Condition, Performance};
use crate::blade::Propeller;
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};

const KG_TO_LB: f64 = 2.204_622_621_848_776;
const M_TO_FT: f64 = 3.280_839_895;

/// Result of a limit check. `margin = limit - level` (positive passes).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Compliance {
    pub limit: f64,
    pub margin: f64,
    pub pass: bool,
    pub rule: &'static str,
    /// False when the mass is outside the range the rule covers (above 19 000 lb / 8618 kg).
    pub applicable: bool,
}

fn compliance(limit: f64, level: f64, rule: &'static str, applicable: bool) -> Compliance {
    let margin = limit - level;
    Compliance {
        limit,
        margin,
        pass: applicable && margin >= 0.0,
        rule,
        applicable,
    }
}

/// Maximum certificated takeoff mass above which Appendix G and Chapters 6/10 do not apply:
/// 19 000 lb (G36.301) = 8618 kg (10.1.1).
pub const MAX_MASS_KG: f64 = 8618.0;

/// Which Appendix G noise limit applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Far36Variant {
    /// G36.301(b): multi-engine airplanes, and single-engine airplanes with the original type
    /// certification application received before 3 February 2006.
    Legacy,
    /// G36.301(c): single-engine airplanes with the application received on or after
    /// 3 February 2006.
    SingleEngine2006,
}

/// FAR 36 Appendix G takeoff LAmax limit in dB(A) for a maximum certificated takeoff mass.
///
/// * [`Far36Variant::Legacy`] (G36.301(b)): 76 dB(A) up to 1320 lb (600 kg); above that
///   +9.83 dB(A) per doubling of weight until 88 dB(A); constant to 19 000 lb.
/// * [`Far36Variant::SingleEngine2006`] (G36.301(c)): 70 dB(A) up to 1257 lb (570 kg); above
///   that +10.75 dB(A) per doubling until 85 dB(A); constant to 19 000 lb.
pub fn far36_g_limit(mtow_kg: f64, variant: Far36Variant) -> f64 {
    let lb = mtow_kg * KG_TO_LB;
    match variant {
        Far36Variant::Legacy => {
            if lb <= 1320.0 {
                76.0
            } else {
                (76.0 + 9.83 * (lb / 1320.0).log2()).min(88.0)
            }
        }
        Far36Variant::SingleEngine2006 => {
            if lb <= 1257.0 {
                70.0
            } else {
                (70.0 + 10.75 * (lb / 1257.0).log2()).min(85.0)
            }
        }
    }
}

/// Check a (corrected) takeoff LAmax against the G36.301(b) limit (the general limit, applying to
/// multi-engine airplanes and older single-engine designs). Use [`check_far36_g_with`] for
/// G36.301(c).
pub fn check_far36_g(mtow_kg: f64, la_max: f64) -> Compliance {
    check_far36_g_with(mtow_kg, la_max, Far36Variant::Legacy)
}

pub fn check_far36_g_with(mtow_kg: f64, la_max: f64, variant: Far36Variant) -> Compliance {
    let rule = match variant {
        Far36Variant::Legacy => "14 CFR 36 App. G, G36.301(b)",
        Far36Variant::SingleEngine2006 => "14 CFR 36 App. G, G36.301(c)",
    };
    compliance(
        far36_g_limit(mtow_kg, variant),
        la_max,
        rule,
        mtow_kg <= MAX_MASS_KG,
    )
}

/// Which Annex 16 Chapter 10 limit applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ch10Variant {
    /// 10.4 a), for aeroplanes under 10.1.2 and 10.1.4 (application on or after 17 Nov 1988).
    A,
    /// 10.4 b), single-engined aeroplanes other than float planes and amphibians under 10.1.6
    /// (application on or after 4 Nov 1999). (The CAAM copy prints "10.1.4" in 10.4 b); the
    /// scope is defined by 10.1.6.)
    B,
}

/// Annex 16 Vol I Chapter 10 takeoff LAmax limit (10.4), dB(A), mass in kg.
///
/// * A: 76 up to 600 kg, linear in log(mass) to 88 at 1400 kg, constant to 8618 kg.
/// * B: 70 up to 570 kg, linear in log(mass) to 85 at 1500 kg, constant to 8618 kg.
pub fn icao_ch10_limit(mtow_kg: f64, variant: Ch10Variant) -> f64 {
    let (m0, m1, l0, l1) = match variant {
        Ch10Variant::A => (600.0, 1400.0, 76.0, 88.0),
        Ch10Variant::B => (570.0, 1500.0, 70.0, 85.0),
    };
    if mtow_kg <= m0 {
        l0
    } else if mtow_kg >= m1 {
        l1
    } else {
        l0 + (l1 - l0) * (mtow_kg / m0).log10() / (m1 / m0).log10()
    }
}

/// Check a (corrected) takeoff LAmax against Annex 16 Vol I Chapter 10, 10.4.
pub fn check_icao_annex16_ch10(mtow_kg: f64, la_max: f64, variant: Ch10Variant) -> Compliance {
    let rule = match variant {
        Ch10Variant::A => "ICAO Annex 16 Vol I, 10.4 a)",
        Ch10Variant::B => "ICAO Annex 16 Vol I, 10.4 b)",
    };
    compliance(
        icao_ch10_limit(mtow_kg, variant),
        la_max,
        rule,
        mtow_kg <= MAX_MASS_KG,
    )
}

/// Annex 16 Vol I Chapter 6 (application 1 Jan 1975 to 16 Nov 1988) overflight limit, 6.3:
/// 68 dB(A) up to 600 kg, varying linearly with mass to 80 dB(A) at 1500 kg, constant to 8618 kg.
pub fn icao_ch6_limit(mtow_kg: f64) -> f64 {
    if mtow_kg <= 600.0 {
        68.0
    } else if mtow_kg >= 1500.0 {
        80.0
    } else {
        68.0 + 12.0 * (mtow_kg - 600.0) / 900.0
    }
}

/// Check an overflight LAmax (Chapter 6 test: level flight at 300 m, 6.5.2) against 6.3.
pub fn check_icao_annex16_ch6(mtow_kg: f64, la_max: f64) -> Compliance {
    compliance(
        icao_ch6_limit(mtow_kg),
        la_max,
        "ICAO Annex 16 Vol I, 6.3",
        mtow_kg <= MAX_MASS_KG,
    )
}

/// Test-to-reference data for the simplified corrections of 14 CFR 36 App. G, G36.201(d).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Far36Correction {
    /// Height over the measuring point, test and reference (m).
    pub height_test_m: f64,
    pub height_ref_m: f64,
    /// True if test-day conditions lie inside the Figure G1 region (no absorption correction;
    /// 22 log height term). Figure G1 is a graphic and is not encoded here.
    pub within_fig_g1: bool,
    /// Absorption rate at 500 Hz for test-day conditions, dB per 1000 ft (SAE ARP 866A).
    pub alpha_db_per_1000ft: f64,
    /// Helical tip Mach number, test and reference.
    pub mach_test: f64,
    pub mach_ref: f64,
    /// Slope k in dB(A) per decade of Mach number; `None` uses the nominal 150.
    pub k_mach: Option<f64>,
    /// Engine power, test and reference (any consistent unit).
    pub power_test: f64,
    pub power_ref: f64,
    /// `None` uses the nominal K3 = 17.
    pub k_power: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Far36Adjusted {
    /// Delta(M): atmospheric absorption, G36.201(d)(1) (zero inside Figure G1).
    pub delta_absorption: f64,
    /// Delta(1): height, G36.201(d)(2).
    pub delta_height: f64,
    /// Delta(2): helical tip Mach number, G36.201(d)(3), with the G36.201(c) dead band.
    pub delta_mach: f64,
    /// Delta(3): engine power, G36.201(d)(4).
    pub delta_power: f64,
    pub la_max_ref: f64,
}

/// Helical tip Mach tolerance within which no correction is made, G36.201(c)(1)-(3), by the
/// reference Mach number (mechanical-tachometer exception for > 0.8 not applied).
pub fn far36_mach_tolerance(mach_ref: f64) -> f64 {
    if mach_ref <= 0.70 {
        0.014
    } else if mach_ref <= 0.80 {
        0.007
    } else {
        0.005
    }
}

/// Adjust a measured test-day LAmax to reference conditions by the simplified procedure of
/// G36.201(d).
pub fn adjust_far36_g(la_max_test: f64, c: &Far36Correction) -> Far36Adjusted {
    let (ht, hr) = (c.height_test_m * M_TO_FT, c.height_ref_m * M_TO_FT);
    let delta_absorption = if c.within_fig_g1 {
        0.0
    } else {
        (ht * c.alpha_db_per_1000ft - 0.7 * hr) / 1000.0
    };
    let k_h = if c.within_fig_g1 { 22.0 } else { 20.0 };
    let delta_height = k_h * (c.height_test_m / c.height_ref_m).log10();
    let in_band = (c.mach_test - c.mach_ref).abs() <= far36_mach_tolerance(c.mach_ref);
    // Nominal k is only usable when the test Mach number is below the reference.
    let delta_mach = if in_band || (c.k_mach.is_none() && c.mach_test > c.mach_ref) {
        0.0
    } else {
        c.k_mach.unwrap_or(150.0) * (c.mach_ref / c.mach_test).log10()
    };
    let delta_power = c.k_power.unwrap_or(17.0) * (c.power_ref / c.power_test).log10();
    Far36Adjusted {
        delta_absorption,
        delta_height,
        delta_mach,
        delta_power,
        la_max_ref: la_max_test + delta_absorption + delta_height + delta_mach + delta_power,
    }
}

/// Pure-tone atmospheric absorption coefficient, dB per metre (ISO 9613-1:1993, eq. 3-5).
/// `t_k` temperature (K), `rh_pct` relative humidity (%), `p_pa` static pressure (Pa).
pub fn iso9613_alpha(f: f64, t_k: f64, rh_pct: f64, p_pa: f64) -> f64 {
    let pr = 101_325.0;
    let t0 = 293.15;
    let t01 = 273.16;
    let c = -6.8346 * (t01 / t_k).powf(1.261) + 4.6151;
    let h = rh_pct * 10f64.powf(c) / (p_pa / pr);
    let tr = t_k / t0;
    let fro = (p_pa / pr) * (24.0 + 4.04e4 * h * (0.02 + h) / (0.391 + h));
    let frn = (p_pa / pr)
        * tr.powf(-0.5)
        * (9.0 + 280.0 * h * (-4.170 * (tr.powf(-1.0 / 3.0) - 1.0)).exp());
    8.686
        * f
        * f
        * (1.84e-11 * (pr / p_pa) * tr.sqrt()
            + tr.powf(-2.5)
                * (0.01275 * (-2239.1 / t_k).exp() / (fro + f * f / fro)
                    + 0.1068 * (-3352.0 / t_k).exp() / (frn + f * f / frn)))
}

/// Flyover geometry and atmosphere. Level flight at constant speed, observer on the ground
/// under the track, propeller axis along the track (no angle of attack).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FlyoverInput {
    /// Height of the propeller above the observer (m).
    pub altitude_m: f64,
    /// True airspeed (m/s); must match `cond.v` (the loads were computed at that speed).
    pub speed: f64,
    /// Air temperature (deg C), relative humidity (%) and pressure (Pa) for absorption.
    /// Reference atmosphere of G36.111(b)/10.5.1.3: 15 C, 70 %, 101 325 Pa.
    pub temperature_c: f64,
    pub rel_humidity_pct: f64,
    pub pressure_pa: f64,
    /// Emission-time half window about the overhead point (s).
    pub half_window_s: f64,
    /// Reception-time step (s).
    pub dt: f64,
    /// Number of blade-passing harmonics and emission angles for `tonal`.
    pub n_harm: usize,
    pub n_psi: usize,
    /// Distance (m) at which the tonal model is evaluated before spherical spreading.
    pub r_ref: f64,
    /// Include ISO 9613-1 absorption.
    pub absorption: bool,
    /// Constant level added for a ground-plane microphone (0 = free field).
    pub ground_gain_db: f64,
    /// Time constant (s) of the exponential "slow" detector (IEC 61672: 1 s).
    pub slow_tau: f64,
}

impl FlyoverInput {
    pub fn new(altitude_m: f64, speed: f64) -> Self {
        FlyoverInput {
            altitude_m,
            speed,
            temperature_c: 15.0,
            rel_humidity_pct: 70.0,
            pressure_pa: 101_325.0,
            half_window_s: (10.0 * altitude_m / speed).max(5.0),
            dt: 0.05,
            n_harm: 8,
            n_psi: 64,
            r_ref: 30.0,
            absorption: true,
            ground_gain_db: 0.0,
            slow_tau: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flyover {
    /// Reception times (s), measured from the emission time at which the aircraft is overhead
    /// (so sound emitted overhead is received at `t_overhead_rx = h / c`).
    pub times: Vec<f64>,
    /// Instantaneous A-weighted level (dB).
    pub la: Vec<f64>,
    /// A-weighted level through the slow detector (dB), the quantity read for LAmax.
    pub la_slow: Vec<f64>,
    /// Emission angle from the flight direction (deg) and emission distance (m) per sample.
    pub theta_e_deg: Vec<f64>,
    pub r_e: Vec<f64>,
    /// Maximum of the slow-weighted level (the certification LAmax, App. G G36.105(e)).
    pub la_max: f64,
    /// Maximum instantaneous level and its reception time.
    pub la_max_inst: f64,
    pub t_max: f64,
    /// Reception time of the slow maximum.
    pub t_max_slow: f64,
    /// Reception time of sound emitted when overhead (h / c).
    pub t_overhead_rx: f64,
    /// Sound exposure level, 10 log10( int 10^(LA/10) dt / 1 s ).
    pub sel: f64,
}

/// A-weighted flyover time history at a ground observer.
///
/// For each reception time the emission time is found from `t_r = t_e + r_e / c`; the emission
/// angle and distance feed [`Observer::from_emission`], [`tonal`] gives harmonic levels at
/// `r_ref`, which are then scaled by spherical spreading `20 log10(r_ref / r_e)`, reduced by
/// ISO 9613-1 absorption over `r_e`, A-weighted per harmonic frequency and energy-summed.
/// Propeller loads are those of `perf` (fixed); the aircraft is assumed to fly straight and level.
pub fn flyover(
    prop: &Propeller,
    perf: &Performance,
    cond: &Condition,
    input: &FlyoverInput,
) -> Result<Flyover> {
    let (h, v, c0) = (input.altitude_m, input.speed, cond.sound_speed);
    if !(h > 0.0 && v > 0.0 && input.dt > 0.0 && input.half_window_s > 0.0) {
        return Err(PropError::Invalid(
            "flyover needs positive altitude, speed, dt and window".into(),
        ));
    }
    if (v - cond.v).abs() > 0.005 * cond.v.max(1.0) {
        return Err(PropError::Invalid(format!(
            "flyover speed {v} differs from condition speed {}",
            cond.v
        )));
    }
    if v >= c0 {
        return Err(PropError::Invalid("supersonic flight not supported".into()));
    }
    let mach = v / c0;
    let t_k = input.temperature_c + 273.15;
    let rx = |te: f64| te + ((v * te).powi(2) + h * h).sqrt() / c0;
    let (tr0, tr1) = (rx(-input.half_window_s), rx(input.half_window_s));
    let n = ((tr1 - tr0) / input.dt).floor() as usize + 1;
    let mut times = Vec::with_capacity(n);
    let (mut la, mut th_v, mut re_v) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..n {
        let tr = tr0 + i as f64 * input.dt;
        // Bisection for the emission time (rx is increasing because v < c0).
        let (mut lo, mut hi) = (-input.half_window_s - 1.0, input.half_window_s + 1.0);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if rx(mid) < tr {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let te = 0.5 * (lo + hi);
        let r_e = ((v * te).powi(2) + h * h).sqrt();
        // Angle from the flight direction to the emission-time source-to-observer vector:
        // cos(theta) = -v te / r_e (observer ahead before overhead, behind after).
        let theta_deg = (-v * te / r_e).clamp(-1.0, 1.0).acos().to_degrees();
        let t = tonal(
            prop,
            perf,
            cond,
            Observer::from_emission(input.r_ref, theta_deg, mach),
            input.n_harm,
            input.n_psi,
        );
        let spread = 20.0 * (input.r_ref / r_e).log10();
        let mut e = 0.0;
        for hm in &t.harmonics {
            let abs = if input.absorption {
                iso9613_alpha(hm.freq_hz, t_k, input.rel_humidity_pct, input.pressure_pa) * r_e
            } else {
                0.0
            };
            let l = hm.spl + spread - abs + input.ground_gain_db + a_weight_db(hm.freq_hz);
            e += 10f64.powf(l / 10.0);
        }
        la.push(10.0 * e.max(1e-30).log10());
        times.push(tr);
        th_v.push(theta_deg);
        re_v.push(r_e);
    }
    // Slow detector on mean-square pressure, started at the first sample's steady value.
    let a = (-input.dt / input.slow_tau).exp();
    let mut s = 10f64.powf(la[0] / 10.0);
    let la_slow: Vec<f64> = la
        .iter()
        .map(|l| {
            s = a * s + (1.0 - a) * 10f64.powf(l / 10.0);
            10.0 * s.max(1e-30).log10()
        })
        .collect();
    let argmax = |x: &[f64]| {
        x.iter()
            .enumerate()
            .fold((0, f64::MIN), |b, (i, &l)| if l > b.1 { (i, l) } else { b })
    };
    let (im, la_max_inst) = argmax(&la);
    let (is, la_max) = argmax(&la_slow);
    let mut int = 0.0;
    for i in 1..n {
        int += 0.5
            * (10f64.powf(la[i - 1] / 10.0) + 10f64.powf(la[i] / 10.0))
            * (times[i] - times[i - 1]);
    }
    Ok(Flyover {
        t_max: times[im],
        t_max_slow: times[is],
        t_overhead_rx: h / c0,
        sel: 10.0 * int.max(1e-30).log10(),
        times,
        la,
        la_slow,
        theta_e_deg: th_v,
        r_e: re_v,
        la_max,
        la_max_inst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{design, DesignSpec, Target};
    use crate::polar::Polar;

    #[test]
    fn far36_limits_at_table_points() {
        let l = |m| far36_g_limit(m, Far36Variant::Legacy);
        assert_eq!(l(400.0), 76.0);
        assert_eq!(l(1320.0 / KG_TO_LB), 76.0);
        // one doubling of 1320 lb
        assert!((l(2640.0 / KG_TO_LB) - 85.83).abs() < 1e-9);
        // 88 dB(A) reached at 1320 * 2^(12/9.83) lb, constant beyond
        assert!((l(1320.0 * 2f64.powf(12.0 / 9.83) / KG_TO_LB) - 88.0).abs() < 1e-9);
        assert_eq!(l(8000.0), 88.0);
        let n = |m| far36_g_limit(m, Far36Variant::SingleEngine2006);
        assert_eq!(n(500.0), 70.0);
        assert_eq!(n(1257.0 / KG_TO_LB), 70.0);
        assert!((n(2514.0 / KG_TO_LB) - 80.75).abs() < 1e-9);
        assert!((n(1500.0) - 85.0).abs() < 0.06); // 85 dB(A) reached at about 1500 kg
        assert_eq!(n(5000.0), 85.0);
        assert!(!check_far36_g(9000.0, 70.0).applicable);
    }

    #[test]
    fn icao_limits_at_table_points() {
        let a = |m| icao_ch10_limit(m, Ch10Variant::A);
        assert_eq!(a(300.0), 76.0);
        assert_eq!(a(600.0), 76.0);
        assert!((a(1400.0) - 88.0).abs() < 1e-12);
        assert_eq!(a(5000.0), 88.0);
        let mid = 76.0 + 12.0 * (1000f64 / 600.0).log10() / (1400f64 / 600.0).log10();
        assert!((a(1000.0) - mid).abs() < 1e-12 && (mid - 83.23).abs() < 0.01);
        let b = |m| icao_ch10_limit(m, Ch10Variant::B);
        assert_eq!(b(570.0), 70.0);
        assert!((b(1500.0) - 85.0).abs() < 1e-12);
        assert_eq!(b(8618.0), 85.0);
        assert_eq!(icao_ch6_limit(600.0), 68.0);
        assert!((icao_ch6_limit(1050.0) - 74.0).abs() < 1e-12);
        assert_eq!(icao_ch6_limit(1500.0), 80.0);
        assert_eq!(icao_ch6_limit(3000.0), 80.0);
        let c = check_icao_annex16_ch10(1000.0, 80.0, Ch10Variant::A);
        assert!(c.pass && (c.margin - (mid - 80.0)).abs() < 1e-12);
        assert!(!check_icao_annex16_ch10(1000.0, 90.0, Ch10Variant::A).pass);
        // The two rules agree to within a few hundredths of a dB at the 600-1400 kg points.
        assert!((a(1000.0) - far36_g_limit(1000.0, Far36Variant::Legacy)).abs() < 0.2);
    }

    #[test]
    fn a_weighting_known_values() {
        // IEC 61672-1 nominal A-weighting values.
        for (f, a) in [
            (63.0, -26.2),
            (100.0, -19.1),
            (500.0, -3.2),
            (1000.0, 0.0),
            (2000.0, 1.2),
            (4000.0, 1.0),
            (8000.0, -1.1),
            (10000.0, -2.5),
        ] {
            assert!(
                (a_weight_db(f) - a).abs() < 0.11,
                "f {f}: {}",
                a_weight_db(f)
            );
        }
    }

    #[test]
    fn iso9613_sanity() {
        // 15 C, 70 %, 1 atm: about 1.5-2 dB/km at 500 Hz, 4-6 at 1 kHz, 20-35 at 4 kHz.
        let a = |f| 1000.0 * iso9613_alpha(f, 288.15, 70.0, 101_325.0);
        assert!(a(500.0) > 1.2 && a(500.0) < 2.6, "{}", a(500.0));
        assert!(a(1000.0) > 3.5 && a(1000.0) < 6.5, "{}", a(1000.0));
        assert!(a(4000.0) > 20.0 && a(4000.0) < 35.0, "{}", a(4000.0));
    }

    #[test]
    fn far36_corrections() {
        let c = Far36Correction {
            height_test_m: 400.0,
            height_ref_m: 200.0,
            within_fig_g1: true,
            alpha_db_per_1000ft: 2.0,
            mach_test: 0.70,
            mach_ref: 0.70,
            k_mach: None,
            power_test: 100.0,
            power_ref: 100.0,
            k_power: None,
        };
        let r = adjust_far36_g(70.0, &c);
        assert!((r.delta_height - 22.0 * 2f64.log10()).abs() < 1e-12);
        assert_eq!(
            (r.delta_absorption, r.delta_mach, r.delta_power),
            (0.0, 0.0, 0.0)
        );
        let c2 = Far36Correction {
            within_fig_g1: false,
            mach_test: 0.65,
            power_ref: 90.0,
            ..c
        };
        let r2 = adjust_far36_g(70.0, &c2);
        assert!((r2.delta_height - 20.0 * 2f64.log10()).abs() < 1e-12);
        assert!((r2.delta_mach - 150.0 * (0.70f64 / 0.65).log10()).abs() < 1e-12);
        assert!((r2.delta_power - 17.0 * 0.9f64.log10()).abs() < 1e-12);
        let ht = 400.0 * M_TO_FT;
        let hr = 200.0 * M_TO_FT;
        assert!((r2.delta_absorption - (ht * 2.0 - 0.7 * hr) / 1000.0).abs() < 1e-12);
        // Test Mach above reference: nominal k is not applied.
        let c3 = Far36Correction {
            mach_test: 0.75,
            ..c2
        };
        assert_eq!(adjust_far36_g(70.0, &c3).delta_mach, 0.0);
    }

    fn setup(v: f64) -> (Propeller, Performance, Condition) {
        let spec = DesignSpec {
            n_blades: 2,
            diameter: 1.9,
            hub_ratio: 0.15,
            condition: Condition::isa(0.0, 0.0, v, 2400.0),
            target: Target::Power(120_000.0),
            cl_design: Some(0.6),
            polar: Polar::default(),
            n_stations: 21,
            max_chord_ratio: 0.3,
            t_c_root: 0.18,
            t_c_tip: 0.07,
        };
        let d = design(&spec).unwrap();
        (d.propeller, d.performance, spec.condition)
    }

    #[test]
    fn flyover_sanity() {
        let (prop, perf, cond) = setup(60.0);
        let mut inp = FlyoverInput::new(150.0, 60.0);
        inp.absorption = false;
        inp.n_psi = 32;
        let f1 = flyover(&prop, &perf, &cond, &inp).unwrap();
        let mut inp2 = inp.clone();
        inp2.altitude_m = 300.0;
        inp2.half_window_s = inp.half_window_s * 2.0;
        let f2 = flyover(&prop, &perf, &cond, &inp2).unwrap();
        println!(
            "h150 LAmax {:.1} inst {:.1} tmax {:.2} (overhead rx {:.2}) SEL {:.1}; h300 inst {:.1} SEL {:.1}",
            f1.la_max, f1.la_max_inst, f1.t_max, f1.t_overhead_rx, f1.sel, f2.la_max_inst, f2.sel
        );
        // Spherical spreading: 6 dB per doubling of height (same overhead emission angle).
        let at_overhead = |f: &Flyover| {
            let i = f
                .theta_e_deg
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - 90.0).abs().total_cmp(&(b.1 - 90.0).abs()))
                .unwrap()
                .0;
            f.la[i]
        };
        assert!((at_overhead(&f1) - at_overhead(&f2) - 6.0206).abs() < 0.15);
        // Peak near overhead (propeller noise peaks slightly aft of the plane of rotation).
        let dt = (f1.t_max - f1.t_overhead_rx).abs();
        assert!(dt < 3.0 * 150.0 / 60.0, "peak {dt} s from overhead");
        // Slow detector lags the peak and cannot exceed it.
        assert!(f1.la_max <= f1.la_max_inst + 1e-9);
        assert!(f1.t_max_slow >= f1.t_max);
        // Absorption only lowers levels.
        let mut inp3 = inp.clone();
        inp3.absorption = true;
        let f3 = flyover(&prop, &perf, &cond, &inp3).unwrap();
        assert!(f3.la_max_inst < f1.la_max_inst && f3.sel < f1.sel);
        // Height doubling lowers SEL by about 3 dB (6 dB level, twice the duration).
        assert!((f1.sel - f2.sel - 3.0).abs() < 0.8);
        // Mismatched speed is rejected.
        let mut bad = inp.clone();
        bad.speed = 80.0;
        assert!(flyover(&prop, &perf, &cond, &bad).is_err());
    }
}
