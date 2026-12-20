//! Performance charts computed from the sized design: the payload-range diagram and the specific
//! excess power (Ps) map over altitude and Mach. Design level only (quasi-steady, point mass).
//!
//! The charts reuse the sizing physics instead of restating it: the cruise Breguet fractions come
//! from [`crate::mission::fuel_fraction`] (the same code that sizes the fuel), the drag from
//! [`crate::constraints::thrust_to_weight_inst`] (the constraint-diagram polar) and the thrust or
//! power lapse from [`crate::propulsion::Propulsion::alpha_atm`].
//!
//! * Payload-range: Raymer, *Aircraft Design: A Conceptual Approach* 6th ed., Eq. (17.23) (Breguet
//!   range, here integrated with the lift coefficient following the weight, as the mission code does).
//! * Specific excess power: Raymer Eqs. (17.87) to (17.89), `Ps = V (T - D) / W`, with the drag at
//!   load factor `n` from the same polar as the constraints.

use crate::atmosphere::{isa, G0};
use crate::constraints::{thrust_to_weight_inst, Aero};
use crate::mission::{fuel_fraction, Segment};
use crate::propulsion::Propulsion;
use crate::solve::DesignPoint;
use crate::units::Qty;
use serde::Serialize;
use std::fmt::Write;

/// PLACEHOLDER: usable tank volume as a multiple of the sized fuel load. The design has no tank
/// model yet, so the max-fuel and ferry points assume this much more fuel than the sized mission
/// carries. Replace by the real tank capacity when the fuel system is modelled.
pub const TANK_CAPACITY_FACTOR: f64 = 1.3;
/// Load factor of the Ps map (1 g level flight; the same function takes any `n`).
pub const PS_LOAD_FACTOR: f64 = 1.0;
const N_ALT: usize = 17;
const N_MACH: usize = 28;

#[derive(Clone, Debug, Serialize)]
pub struct PayloadRangePoint {
    pub label: String,
    /// Cruise range (m) flown on the fuel carried.
    pub range_m: f64,
    pub payload_kg: f64,
    pub fuel_kg: f64,
    pub takeoff_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PayloadRange {
    /// Reference cruise (first cruise segment of the mission).
    pub altitude_m: f64,
    pub speed_ms: f64,
    pub sfc: f64,
    pub empty_kg: f64,
    /// Fuel burned by the fixed and climb segments, as a fraction of takeoff weight.
    pub overhead_fraction: f64,
    /// Usable fuel capacity behind the max-fuel and ferry points (kg).
    pub tank_kg: f64,
    /// True when the capacity is the placeholder factor, not `[performance] tank_capacity`.
    pub tank_is_placeholder: bool,
    pub points: Vec<PayloadRangePoint>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PsMap {
    pub weight_kg: f64,
    pub load_factor: f64,
    pub altitudes_m: Vec<f64>,
    pub machs: Vec<f64>,
    /// Ps (m/s), `ps[i * machs.len() + j]` for `altitudes_m[i]`, `machs[j]`; null above the lift limit.
    pub ps: Vec<Option<f64>>,
    /// Largest Ps on the map: (altitude m, Mach, Ps m/s).
    pub peak: Option<(f64, f64, f64)>,
    /// Highest mapped altitude with Ps >= 0 at some Mach (m).
    pub ps0_altitude_m: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Performance {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload_range: Option<PayloadRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ps_map: Option<PsMap>,
}

/// Ps (m/s) at wing loading `ws` (N/m2), altitude `h` (m), Mach `m` and load factor `n`, for an
/// installed sea-level static thrust (or power, for propellers) loading `loading` per unit weight
/// (the sizing axis). `None` where `n W / (q S)` exceeds `cl_max_clean`.
pub fn specific_excess_power(
    aero: &Aero,
    prop: &Propulsion,
    loading: f64,
    ws: f64,
    h: f64,
    m: f64,
    n: f64,
) -> Option<f64> {
    let a = isa(h);
    let v = m * a.sound_speed;
    let q = 0.5 * a.density * v * v;
    if v <= 0.0 || n * ws / q > aero.cl_max_clean {
        return None;
    }
    let alpha = prop.alpha_atm(&a, m);
    // Power available per unit weight: T V / W for jets, eta P / W for propellers.
    let p_avail = match prop {
        Propulsion::Propeller { eta, .. } => eta * loading * alpha,
        _ => loading * alpha * v,
    };
    // Ps = V (T - D) / W; thrust_to_weight_inst with Ps = 0 is D / W for the constraint polar.
    Some(p_avail - v * thrust_to_weight_inst(aero, q, v, ws, n, 0.0, 0.0))
}

/// Cruise range (m) that burns `burn_kg` from weight `w_start_kg`, using the mission's Breguet segment.
fn cruise_range(seg: &Segment, aero: &Aero, area: f64, w_start_kg: f64, burn_kg: f64) -> f64 {
    let Segment::Cruise {
        name,
        altitude,
        mach,
        speed,
        sfc,
        ..
    } = seg
    else {
        return 0.0;
    };
    if burn_kg <= 0.0 || w_start_kg <= 0.0 {
        return 0.0;
    }
    let ws = w_start_kg * G0 / area;
    let burned = |r: f64| {
        let s = Segment::Cruise {
            name: name.clone(),
            range: Qty(r),
            altitude: *altitude,
            mach: *mach,
            speed: *speed,
            sfc: *sfc,
        };
        w_start_kg * (1.0 - fuel_fraction(&[s], aero, ws, 1.0).end_fraction)
    };
    let (mut lo, mut hi) = (0.0, 2.0e8);
    if burned(hi) < burn_kg {
        return hi;
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if burned(mid) < burn_kg {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn payload_range(
    mission: &[Segment],
    reserve: f64,
    aero: &Aero,
    d: &DesignPoint,
    tank_capacity: Option<f64>,
    notes: &mut Vec<String>,
) -> Option<PayloadRange> {
    let Some((idx, seg)) = mission
        .iter()
        .enumerate()
        .find(|(_, s)| matches!(s, Segment::Cruise { .. }))
    else {
        notes.push(
            "Payload-range skipped: the mission has no cruise segment to fly the range on."
                .to_string(),
        );
        return None;
    };
    let Segment::Cruise {
        altitude,
        mach,
        speed,
        sfc,
        ..
    } = seg
    else {
        return None;
    };
    let _ = idx;
    let a = isa(altitude.0);
    let v = match (mach, speed) {
        (Some(m), _) => m * a.sound_speed,
        (None, Some(s)) => s.0,
        _ => return None,
    };
    let sz = &d.sized;
    // Start, taxi, takeoff, climb, descent and landing burn a fixed share of the takeoff weight.
    let overhead: f64 = mission
        .iter()
        .zip(&sz.mission.segments)
        .filter(|(s, _)| matches!(s, Segment::Fixed { .. } | Segment::Climb { .. }))
        .map(|(_, r)| r.fraction)
        .product();
    let empty = sz.empty;
    let tank = match tank_capacity {
        Some(t) if t >= sz.fuel => t,
        Some(t) => {
            notes.push(format!(
                "Payload-range: performance.tank_capacity ({t:.0} kg) is below the sized fuel ({:.0} kg), so the sized fuel is used.",
                sz.fuel
            ));
            sz.fuel
        }
        None => sz.fuel * TANK_CAPACITY_FACTOR,
    };
    let placeholder = tank_capacity.is_none();
    let point = |label: &str, payload: f64, fuel: f64| {
        let w_to = empty + payload + fuel;
        let burn_over = w_to * (1.0 - overhead);
        // The reserve factor scales the burned fuel, so only fuel / reserve is flown.
        let cruise_fuel = (fuel / reserve - burn_over).max(0.0);
        let range = cruise_range(seg, aero, d.wing_area, w_to - burn_over, cruise_fuel);
        PayloadRangePoint {
            label: label.to_string(),
            range_m: range,
            payload_kg: payload,
            fuel_kg: fuel,
            takeoff_kg: w_to,
        }
    };
    let b_payload = (sz.payload - (tank - sz.fuel)).max(0.0);
    let mut points = vec![PayloadRangePoint {
        label: "Zero range".to_string(),
        range_m: 0.0,
        payload_kg: sz.payload,
        fuel_kg: 0.0,
        takeoff_kg: empty + sz.payload,
    }];
    points.push(point("A: max payload", sz.payload, sz.fuel));
    points.push(point("B: max fuel", b_payload, tank));
    points.push(point("C: ferry", 0.0, tank));
    let tank_note = if placeholder {
        format!("Tank capacity is a placeholder of {TANK_CAPACITY_FACTOR} times the sized fuel; set [performance] tank_capacity.")
    } else {
        format!("Tank capacity {tank:.0} kg from [performance] tank_capacity.")
    };
    notes.push(format!(
        "Payload-range: Breguet cruise at the first cruise segment's altitude and speed with its sfc; all fuel beyond the fixed and climb segments flies that cruise. {tank_note}"
    ));
    Some(PayloadRange {
        altitude_m: altitude.0,
        speed_ms: v,
        sfc: sfc.0,
        empty_kg: empty,
        overhead_fraction: 1.0 - overhead,
        tank_kg: tank,
        tank_is_placeholder: placeholder,
        points,
    })
}

fn mach_limits(prop: &Propulsion) -> (f64, f64) {
    match prop {
        Propulsion::Propeller { .. } => (0.1, 0.6),
        Propulsion::HighBypass { .. } => (0.2, 0.95),
        Propulsion::LowBypassDry { .. } => (0.2, 1.2),
        Propulsion::LowBypassMax { .. } | Propulsion::Turbojet { .. } => (0.2, 2.2),
    }
}

fn ps_map(aero: &Aero, prop: &Propulsion, d: &DesignPoint) -> PsMap {
    let (m_lo, m_hi) = mach_limits(prop);
    let h_max = if prop.is_propeller() { 9000.0 } else { 15000.0 };
    let altitudes: Vec<f64> = (0..N_ALT)
        .map(|i| h_max * i as f64 / (N_ALT - 1) as f64)
        .collect();
    let machs: Vec<f64> = (0..N_MACH)
        .map(|j| m_lo + (m_hi - m_lo) * j as f64 / (N_MACH - 1) as f64)
        .collect();
    let mut ps = Vec::with_capacity(N_ALT * N_MACH);
    let mut peak: Option<(f64, f64, f64)> = None;
    let mut ps0: Option<f64> = None;
    for &h in &altitudes {
        for &m in &machs {
            let v = specific_excess_power(aero, prop, d.loading, d.ws, h, m, PS_LOAD_FACTOR);
            if let Some(x) = v {
                if peak.is_none_or(|p| x > p.2) {
                    peak = Some((h, m, x));
                }
                if x >= 0.0 {
                    ps0 = Some(h);
                }
            }
            ps.push(v);
        }
    }
    PsMap {
        weight_kg: d.sized.w0,
        load_factor: PS_LOAD_FACTOR,
        altitudes_m: altitudes,
        machs,
        ps,
        peak,
        ps0_altitude_m: ps0,
    }
}

/// `[performance]` project section (report only).
#[derive(Clone, Copy, Debug, Default, Serialize, serde::Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PerformanceSpec {
    /// Usable fuel capacity of the tanks. Sets the max-fuel and ferry points of the
    /// payload-range diagram; absent uses the placeholder factor times the sized fuel.
    #[serde(default)]
    pub tank_capacity: Option<crate::units::Mass>,
}

impl PerformanceSpec {
    pub fn check(&self) -> Result<(), String> {
        match self.tank_capacity {
            Some(t) if !(t.0.is_finite() && t.0 > 0.0) => {
                Err("performance.tank_capacity must be a positive mass".to_string())
            }
            _ => Ok(()),
        }
    }
}

/// Charts for the design point; messages for skipped charts go to `notes`.
pub fn analyse(
    mission: &[Segment],
    reserve: f64,
    aero: &Aero,
    prop: &Propulsion,
    d: &DesignPoint,
    spec: Option<&PerformanceSpec>,
    notes: &mut Vec<String>,
) -> Performance {
    Performance {
        payload_range: payload_range(
            mission,
            reserve,
            aero,
            d,
            spec.and_then(|s| s.tank_capacity).map(|t| t.0),
            notes,
        ),
        ps_map: Some(ps_map(aero, prop, d)),
    }
}

impl PayloadRange {
    pub fn csv(&self) -> String {
        let mut s = String::from("point,range_km,payload_kg,fuel_kg,takeoff_kg\n");
        for p in &self.points {
            let _ = writeln!(
                s,
                "\"{}\",{:.1},{:.1},{:.1},{:.1}",
                p.label,
                p.range_m / 1000.0,
                p.payload_kg,
                p.fuel_kg,
                p.takeoff_kg
            );
        }
        s
    }

    /// One summary line per corner point for the CLI.
    pub fn lines(&self) -> Vec<String> {
        self.points
            .iter()
            .skip(1)
            .map(|p| {
                format!(
                    "{:<16} range {:>8.0} km  payload {:>7.0} kg  fuel {:>7.0} kg  takeoff {:>8.0} kg",
                    p.label,
                    p.range_m / 1000.0,
                    p.payload_kg,
                    p.fuel_kg,
                    p.takeoff_kg
                )
            })
            .collect()
    }
}

impl PsMap {
    pub fn csv(&self) -> String {
        let mut s = String::from("altitude_m,mach,ps_m_s\n");
        for (i, h) in self.altitudes_m.iter().enumerate() {
            for (j, m) in self.machs.iter().enumerate() {
                if let Some(v) = self.ps[i * self.machs.len() + j] {
                    let _ = writeln!(s, "{h:.0},{m:.3},{v:.2}");
                }
            }
        }
        s
    }

    pub fn summary(&self) -> String {
        let mut s = format!(
            "Ps map at {:.0} kg, n = {:.1}:",
            self.weight_kg, self.load_factor
        );
        if let Some((h, m, v)) = self.peak {
            let _ = write!(s, " peak {v:.0} m/s at M {m:.2}, {:.1} km;", h / 1000.0);
        }
        match self.ps0_altitude_m {
            Some(h) => {
                let _ = write!(s, " Ps >= 0 up to {:.1} km (mapped)", h / 1000.0);
            }
            None => s.push_str(" Ps < 0 everywhere on the map"),
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aero() -> Aero {
        Aero {
            cd0: 0.02,
            k1: 0.1,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        }
    }

    #[test]
    fn ps_matches_hand_calculation_for_a_jet() {
        let prop = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        // Aircraft of 10 m2 and 15 kN: W/S = 1500 N/m2, sea-level static T/W = 1.2.
        let (area, w, h, m, n, tw) = (10.0, 15_000.0, 5000.0, 0.8, 1.5, 1.2);
        let a = isa(h);
        let v = m * a.sound_speed;
        let q = 0.5 * a.density * v * v;
        let cl = n * w / (q * area);
        let drag = q * area * (0.02 + 0.1 * cl * cl);
        let thrust = tw * w * prop.alpha_atm(&a, m);
        let expect = v * (thrust - drag) / w;
        let got = specific_excess_power(&aero(), &prop, tw, w / area, h, m, n).unwrap();
        assert!(
            (got - expect).abs() < 1e-6 * expect.abs().max(1.0),
            "{got} vs {expect}"
        );
    }

    #[test]
    fn ps_is_none_beyond_the_lift_limit_and_falls_with_load_factor() {
        let prop = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        assert!(specific_excess_power(&aero(), &prop, 1.2, 1500.0, 12_000.0, 0.2, 1.0).is_none());
        let p1 = specific_excess_power(&aero(), &prop, 1.2, 1500.0, 3000.0, 0.8, 1.0).unwrap();
        let p3 = specific_excess_power(&aero(), &prop, 1.2, 1500.0, 3000.0, 0.8, 2.0).unwrap();
        assert!(p3 < p1);
    }

    #[test]
    fn cruise_range_matches_closed_form_breguet() {
        let seg = Segment::Cruise {
            name: "c".into(),
            range: Qty(1.0),
            altitude: Qty(0.0),
            mach: None,
            speed: Some(Qty(200.0)),
            sfc: Qty(1.0 / 3600.0),
        };
        let (area, w0) = (30.0, 10_000.0);
        // Burning 10 percent of the weight: R = -(V/c) (L/D) ln(0.9) with L/D at the start weight
        // is only a first guess; the integral in the code holds each segment at its own start CL,
        // so compare with the single-segment closed form.
        let r = cruise_range(&seg, &aero(), area, w0, 0.1 * w0);
        let q = 0.5 * 1.225 * 200.0 * 200.0;
        let cl = w0 * G0 / area / q;
        let ld = cl / (0.02 + 0.1 * cl * cl);
        let expect = -(200.0 * 3600.0) * ld * 0.9f64.ln();
        assert!((r - expect).abs() < 1e-6 * expect, "{r} vs {expect}");
    }
}
