//! Carrier and austere-field operations: catapult launch, wind-over-deck, deck-run takeoff,
//! arrested landing (approach speed, sink rate, gear limits) and a soft or unprepared field
//! check (ground roll with a rolling-friction coefficient, CBR flotation).
//!
//! Report-only, like [`crate::landing_gear`]: it never changes the sizing. It takes the sized
//! takeoff mass, wing area and thrust (or power) and the polar and maximum lift coefficients of
//! `[aero]`, and, when present, the wheel load, tire pressure, stroke and overturn angle of the
//! `[landing_gear]` report.
//!
//! Method
//! * Catapult takeoff (Raymer 6th ed. Sec. 5.3 (Catapult Takeoff, p. 131), Eq. 5.10): the airspeed as
//!   the aircraft leaves the catapult is `V_end + V_wod + dV_thrust` (dV_thrust typically 3 to
//!   10 kt) and must exceed the takeoff stall speed by 10 %. The maximum wing loading is
//!   `W/S = 0.5 rho (V_end + V_wod + dV_thrust)^2 CLmax_to / 1.21` with rho = 1.13 kg/m3
//!   (tropical day). A lift-coefficient margin of 15 % instead of a speed margin of 10 % changes
//!   1.21 to 1.18: set `launch_speed_margin = 1.0863` (sqrt 1.18). The catapult end speed
//!   against the aircraft weight is read from Raymer Fig. 5.5 (a chart, not legible as text), so
//!   `catapult_end_speed` is an input and an example value is a PLACEHOLDER.
//! * Wind over deck (Raymer Sec. 5.3 (Catapult Takeoff)): ship speed plus the headwind along the deck, 20 to 40
//!   kt with the carrier turned into the wind; Navy specifications often also require zero or
//!   negative wind over deck. The report gives the minimum wind-over-deck that still meets the
//!   10 % margin at the given end speed (negative: not needed).
//! * Arrested landing (Raymer Sec. 5.3 (Arrested Landing, p. 134)): the approach speed is 1.2 times the stall speed and
//!   is also the touchdown speed (no flare). The three standard arresting gears limit the
//!   landing weight against engaging speed (Fig. 5.6, a chart), so the limit is an input pair
//!   `arresting_limit_mass` and `arresting_limit_speed` (PLACEHOLDER values). The engaging
//!   speed is the approach speed minus the wind over deck.
//! * Sink rate (Raymer Sec. 11.4 (Shock Absorbers) landing gear stroke): carrier aircraft require 20 ft/s (6
//!   m/s) or more at touchdown, most others 10 ft/s; the stroke in inches is roughly the
//!   vertical velocity in ft/s; the vertical energy is `0.5 (W_land/g) V_v^2` (Eq. 11.8). The
//!   approach sink rate is `V_app sin(gamma)` with the glideslope angle `gamma` (PLACEHOLDER
//!   3.5 deg). A 54 deg overturn limit applies to carrier-based aircraft (Raymer Sec. 11.3).
//! * Ground roll (Raymer Sec. 17.8, Eqs. 17.100 to 17.104): `a = g [K_T + K_A V^2]` with
//!   `K_T = T/W - mu` and `K_A = rho/(2 W/S) (mu CL_g - CD - ...)`; the distance is the integral
//!   of `V dV / a`. The thrust is the value at 70 % of the takeoff speed (Raymer). Here the
//!   integral is evaluated numerically, starting from the wind over deck for a deck run (the
//!   distance is measured over the deck). Liftoff at 1.1 times the stall speed; the rotation
//!   distance is `rotation_time` times the liftoff ground speed (Raymer: 3 s large aircraft,
//!   about 1 s small). A typical rolling friction `mu` on a hard runway is 0.03; Table 17.1 gives
//!   hard turf 0.05, firm dirt 0.04, soft turf 0.07 and wet grass 0.08 (read from a garbled
//!   scan: check them).
//! * Flotation (Roskam Part IV Table 2.3 pressures live in `[landing_gear]`): a tire contact
//!   pressure is compared with an allowable pressure `k_cbr CBR`. The factor `k_cbr` is a
//!   PLACEHOLDER: no book here gives the CBR flotation chart. Roskam Part V (landing gear
//!   weight) quotes design CBR values of 3 to 5 for fighters and 12 for transports.
//!
//! Limitations: no catapult force or bridle model, no arresting-gear energy absorption or cable
//! dynamics, no deck motion, burble or ramp strike, no engine-out bolter (go-around) check, no
//! thrust-reverse, and ground roll uses one averaged thrust. Every default marked PLACEHOLDER is
//! an assumption to edit.

use crate::stability::{Check, Status};
use crate::units::{Length, Mass, Speed};
use serde::{Deserialize, Serialize};

const G: f64 = crate::atmosphere::G0;
const KT_PER_MS: f64 = 1.0 / 0.514_444;
const FPS_PER_MS: f64 = 1.0 / 0.3048;
const PSI_PER_KPA: f64 = 0.145_037_74;
const KG_PER_LB: f64 = 0.453_592_37;
/// Raymer Sec. 11.3: the overturn angle of carrier-based aircraft is at most 54 deg.
const CARRIER_OVERTURN_DEG: f64 = 54.0;
/// Raymer Sec. 17.8: typical rolling friction on a hard runway.
const MU_HARD: f64 = 0.03;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CarrierInputs {
    /// Catapult end speed at this weight (Raymer Fig. 5.5). Omitted: no catapult check.
    pub catapult_end_speed: Option<Speed>,
    /// Speed added by the engine thrust during the launch; Raymer 3 to 10 kt. PLACEHOLDER 5 kt.
    pub thrust_speed_gain: Speed,
    /// Wind over deck; omitted: `ship_speed + headwind`. Raymer: 20 to 40 kt, 0 or less is often
    /// required of the design.
    pub wind_over_deck: Option<Speed>,
    pub ship_speed: Speed,
    pub headwind: Speed,
    /// Launch airspeed over the takeoff stall speed (Raymer: 1.10; 1.0863 for a CL margin of 15 %).
    pub launch_speed_margin: f64,
    /// Air density. Raymer: 1.13 kg/m3 for a tropical day.
    pub air_density_kg_m3: f64,
    /// Landing mass over takeoff mass. Raymer: 1.0 for propeller aircraft and jet trainers,
    /// about 0.85 for jets. PLACEHOLDER 0.85.
    pub landing_mass_fraction: f64,
    /// Approach speed over the landing stall speed (Raymer: 1.2).
    pub approach_margin: f64,
    /// Glideslope angle, deg. PLACEHOLDER 3.5.
    pub glideslope_deg: f64,
    /// Sink rate the gear is designed for; omitted: 6 m/s (20 ft/s, Raymer carrier requirement).
    pub sink_rate_capability: Option<Speed>,
    /// Arresting gear limit read from Raymer Fig. 5.6: maximum landing mass at engaging speed.
    pub arresting_limit_mass: Option<Mass>,
    pub arresting_limit_speed: Option<Speed>,
    /// Flight deck length available for a deck-run takeoff (no catapult).
    pub deck_run_available: Option<Length>,
    /// Rotation time, s (Raymer: about 3 for large aircraft, 1 for small).
    pub rotation_time_s: f64,
    /// Rolling-friction coefficient of the unprepared surface (Raymer Table 17.1). PLACEHOLDER 0.07.
    pub rolling_friction: f64,
    /// Lift coefficient on the ground roll (Raymer: typically below 0.1 without large flaps).
    pub ground_cl: f64,
    /// Ground roll available on the austere field.
    pub field_length_available: Option<Length>,
    /// California bearing ratio of the surface, percent. Omitted: no flotation check.
    pub cbr: Option<f64>,
    /// Allowable contact pressure per unit CBR, psi. PLACEHOLDER 6.
    pub psi_per_cbr: f64,
    /// Tire inflation pressure, kPa; omitted: from `[landing_gear] main_tire_pressure_kpa`.
    pub tire_pressure_kpa: f64,
    /// Load on one main wheel, kg; omitted: from the `[landing_gear]` design wheel load.
    pub main_wheel_load_kg: f64,
}

fn kt(x: f64) -> Speed {
    crate::units::Qty(x / KT_PER_MS)
}

impl Default for CarrierInputs {
    fn default() -> Self {
        CarrierInputs {
            catapult_end_speed: None,
            thrust_speed_gain: kt(5.0),
            wind_over_deck: None,
            ship_speed: kt(0.0),
            headwind: kt(0.0),
            launch_speed_margin: 1.10,
            air_density_kg_m3: 1.13,
            landing_mass_fraction: 0.85,
            approach_margin: 1.2,
            glideslope_deg: 3.5,
            sink_rate_capability: None,
            arresting_limit_mass: None,
            arresting_limit_speed: None,
            deck_run_available: None,
            rotation_time_s: 3.0,
            rolling_friction: 0.07,
            ground_cl: 0.1,
            field_length_available: None,
            cbr: None,
            psi_per_cbr: 6.0,
            tire_pressure_kpa: 0.0,
            main_wheel_load_kg: 0.0,
        }
    }
}

impl CarrierInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[carrier] {m}"));
        let speeds = [
            ("catapult_end_speed", self.catapult_end_speed),
            ("sink_rate_capability", self.sink_rate_capability),
            ("arresting_limit_speed", self.arresting_limit_speed),
        ];
        for (n, v) in speeds {
            if v.is_some_and(|s| !(s.0.is_finite() && s.0 > 0.0)) {
                return bad(&format!("{n} must be positive"));
            }
        }
        for (n, v) in [
            ("thrust_speed_gain", self.thrust_speed_gain.0),
            ("ship_speed", self.ship_speed.0),
        ] {
            if !(v.is_finite() && v >= 0.0) {
                return bad(&format!("{n} must not be negative"));
            }
        }
        if !self.headwind.0.is_finite() || self.wind_over_deck.is_some_and(|w| !w.0.is_finite()) {
            return bad("headwind and wind_over_deck must be finite");
        }
        if !(1.0..=1.5).contains(&self.launch_speed_margin) {
            return bad("launch_speed_margin must be in [1, 1.5]");
        }
        if !(1.0..=1.5).contains(&self.approach_margin) {
            return bad("approach_margin must be in [1, 1.5]");
        }
        if !(0.5..=1.5).contains(&self.air_density_kg_m3) {
            return bad("air_density_kg_m3 must be in [0.5, 1.5]");
        }
        if !(self.landing_mass_fraction > 0.0 && self.landing_mass_fraction <= 1.0) {
            return bad("landing_mass_fraction must be in (0, 1]");
        }
        if !(0.0..=10.0).contains(&self.glideslope_deg) {
            return bad("glideslope_deg must be in [0, 10]");
        }
        if self.arresting_limit_mass.is_some() != self.arresting_limit_speed.is_some() {
            return bad("give both arresting_limit_mass and arresting_limit_speed, or neither");
        }
        if self
            .arresting_limit_mass
            .is_some_and(|m| !(m.0.is_finite() && m.0 > 0.0))
        {
            return bad("arresting_limit_mass must be positive");
        }
        for (n, v) in [
            ("deck_run_available", self.deck_run_available),
            ("field_length_available", self.field_length_available),
        ] {
            if v.is_some_and(|l| !(l.0.is_finite() && l.0 > 0.0)) {
                return bad(&format!("{n} must be positive"));
            }
        }
        if !(0.0..=10.0).contains(&self.rotation_time_s) {
            return bad("rotation_time_s must be in [0, 10]");
        }
        if !(0.0..=0.5).contains(&self.rolling_friction) {
            return bad("rolling_friction must be in [0, 0.5]");
        }
        if !(0.0..=1.0).contains(&self.ground_cl) {
            return bad("ground_cl must be in [0, 1]");
        }
        if self.cbr.is_some_and(|c| !(c.is_finite() && c > 0.0)) {
            return bad("cbr must be positive");
        }
        if !(self.psi_per_cbr.is_finite() && self.psi_per_cbr > 0.0) {
            return bad("psi_per_cbr must be positive");
        }
        if self.tire_pressure_kpa < 0.0 || self.main_wheel_load_kg < 0.0 {
            return bad("tire pressure and wheel load must not be negative");
        }
        Ok(())
    }

    fn wod(&self) -> f64 {
        self.wind_over_deck
            .map_or(self.ship_speed.0 + self.headwind.0, |w| w.0)
    }
}

/// Names of the carrier checks that are pure wing-loading ceilings (see [`ws_limits`]), spelled
/// as in the report's check list.
pub const WS_CHECK_NAMES: [&str; 3] = [
    "Wing loading over Eq. 5.10 limit",
    "Approach sink rate",
    "Engaging speed over arresting gear limit",
];

/// The carrier checks that depend on the design only through the takeoff wing loading `W/S`
/// (and the lift coefficients of `[aero]`), as `(check name, largest W/S in N/m2)`.
///
/// Each ceiling is the exact inverse of the check in [`analyse`]:
/// * Eq. 5.10 (needs `catapult_end_speed`): `0.5 rho Va^2 CLmax_to / margin^2`.
/// * Approach sink rate `margin Vs_land sin(gamma) <= capability`, with
///   `Vs_land = sqrt(2 f W/S / (rho CLmax_land))` and `f` the landing mass fraction.
/// * Engaging speed (needs the arresting gear limit): `margin Vs_land - V_wod <= V_limit`.
///
/// Used by the optimizers as `W/S / ws_max - 1 <= 0` (`[mdo.check_constraints]`); the Python
/// engine mirrors it as `check_ws_limits` in `physics.py`.
pub fn ws_limits(
    inp: &CarrierInputs,
    cl_max_takeoff: f64,
    cl_max_landing: f64,
) -> Vec<(&'static str, f64)> {
    let rho = inp.air_density_kg_m3;
    let wod = inp.wod();
    let mut out = vec![];
    if let Some(ve) = inp.catapult_end_speed {
        let va = ve.0 + wod + inp.thrust_speed_gain.0;
        out.push((
            WS_CHECK_NAMES[0],
            0.5 * rho * va * va * cl_max_takeoff / inp.launch_speed_margin.powi(2),
        ));
    }
    // W/S at which the approach speed `margin Vs_land` equals `v`: Vs_land = v / margin.
    let ws_at_approach = |v: f64| {
        0.5 * rho * cl_max_landing / inp.landing_mass_fraction * (v / inp.approach_margin).powi(2)
    };
    let sin_g = inp.glideslope_deg.to_radians().sin();
    if sin_g > 0.0 {
        let capability = inp.sink_rate_capability.map_or(6.0, |s| s.0);
        out.push((WS_CHECK_NAMES[1], ws_at_approach(capability / sin_g)));
    }
    if let (Some(_), Some(ls)) = (inp.arresting_limit_mass, inp.arresting_limit_speed) {
        let v = ls.0 + wod;
        if v > 0.0 {
            out.push((WS_CHECK_NAMES[2], ws_at_approach(v)));
        }
    }
    out
}

/// What `analyse` needs from the sized design and, when present, the landing gear.
pub struct CarrierContext {
    /// Sized takeoff mass, kg.
    pub weight_kg: f64,
    /// Takeoff wing area, m2.
    pub wing_area: f64,
    /// Static thrust, N (jet), or `None` for a propeller.
    pub thrust_n: Option<f64>,
    /// Installed shaft power, W, and propeller efficiency (propeller).
    pub power_w: f64,
    pub prop_eta: f64,
    /// Zero-lift drag in the takeoff configuration and the polar constants.
    pub cd0_takeoff: f64,
    pub k1: f64,
    pub k2: f64,
    pub cl_max_takeoff: f64,
    pub cl_max_landing: f64,
    /// From the `[landing_gear]` report and inputs.
    pub gear_main_wheel_design_kg: Option<f64>,
    pub gear_tire_pressure_kpa: Option<f64>,
    pub gear_stroke_m: Option<f64>,
    pub gear_overturn_deg: Option<f64>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CarrierReport {
    pub weight_kg: f64,
    pub wing_loading_pa: f64,
    pub air_density_kg_m3: f64,
    pub wind_over_deck_ms: f64,
    pub takeoff_stall_ms: f64,
    pub required_launch_ms: f64,
    pub liftoff_ms: f64,
    /// Catapult.
    pub launch_airspeed_ms: Option<f64>,
    pub launch_margin: Option<f64>,
    pub required_end_speed_ms: f64,
    pub min_wind_over_deck_ms: Option<f64>,
    pub max_wing_loading_pa: Option<f64>,
    /// Arrested landing.
    pub landing_mass_kg: f64,
    pub landing_stall_ms: f64,
    pub approach_ms: f64,
    pub engaging_ms: f64,
    pub sink_rate_ms: f64,
    pub vertical_energy_kj: f64,
    pub required_stroke_m: f64,
    /// Takeoff ground rolls, m, over the deck (with the wind over deck) and on the surface.
    pub deck_run_m: Option<f64>,
    pub field_roll_m: Option<f64>,
    pub hard_roll_m: Option<f64>,
    /// Flotation.
    pub contact_pressure_psi: Option<f64>,
    pub allowable_pressure_psi: Option<f64>,
    pub required_cbr: Option<f64>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

fn kts(v: f64) -> String {
    format!("{:.1} kt", v * KT_PER_MS)
}

impl CarrierReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![
            (
                "Takeoff mass, wing loading".into(),
                format!("{:.0} kg, {:.0} Pa", self.weight_kg, self.wing_loading_pa),
            ),
            (
                "Wind over deck".into(),
                format!(
                    "{} (density {:.3} kg/m3)",
                    kts(self.wind_over_deck_ms),
                    self.air_density_kg_m3
                ),
            ),
            (
                "Takeoff stall, required launch, liftoff speed".into(),
                format!(
                    "{}, {}, {}",
                    kts(self.takeoff_stall_ms),
                    kts(self.required_launch_ms),
                    kts(self.liftoff_ms)
                ),
            ),
        ];
        if let Some(a) = self.launch_airspeed_ms {
            v.push((
                "Catapult launch airspeed (margin over stall)".into(),
                format!("{} ({:.3})", kts(a), self.launch_margin.unwrap_or(f64::NAN)),
            ));
            v.push((
                "End speed needed at this wind over deck".into(),
                kts(self.required_end_speed_ms),
            ));
        }
        if let Some(w) = self.min_wind_over_deck_ms {
            v.push(("Minimum wind over deck".into(), kts(w)));
        }
        if let Some(w) = self.max_wing_loading_pa {
            v.push((
                "Maximum wing loading (Eq. 5.10)".into(),
                format!("{w:.0} Pa"),
            ));
        }
        v.push((
            "Landing mass, stall, approach speed".into(),
            format!(
                "{:.0} kg, {}, {}",
                self.landing_mass_kg,
                kts(self.landing_stall_ms),
                kts(self.approach_ms)
            ),
        ));
        v.push(("Arresting engaging speed".into(), kts(self.engaging_ms)));
        v.push((
            "Approach sink rate".into(),
            format!(
                "{:.2} m/s ({:.1} ft/s)",
                self.sink_rate_ms,
                self.sink_rate_ms * FPS_PER_MS
            ),
        ));
        v.push((
            "Vertical energy at touchdown, stroke rule".into(),
            format!(
                "{:.1} kJ, about {:.2} m stroke",
                self.vertical_energy_kj, self.required_stroke_m
            ),
        ));
        let m = |x: Option<f64>| x.map_or("n/a".to_string(), |d| format!("{d:.0} m"));
        v.push(("Deck-run takeoff distance".into(), m(self.deck_run_m)));
        v.push((
            "Ground roll, unprepared surface".into(),
            m(self.field_roll_m),
        ));
        v.push((
            "Ground roll, hard runway (mu 0.03)".into(),
            m(self.hard_roll_m),
        ));
        if let (Some(p), Some(a)) = (self.contact_pressure_psi, self.allowable_pressure_psi) {
            v.push((
                "Tire pressure, allowable at CBR".into(),
                format!("{p:.0} psi, {a:.0} psi"),
            ));
        }
        v
    }
}

/// Distance over the deck (m) from air speed `v_head` (the wind over deck, the aircraft being at
/// rest) to the liftoff air speed `v_lof`, by `dS = (V - v_head) dV / a`, with
/// `a = g (T/W - mu - rho V^2/(2 W/S) (CD0 + k2 CL + k1 CL^2 - mu CL))` (Raymer Eqs. 17.100 and
/// 17.101); `None` when the aircraft cannot accelerate over the whole range.
#[allow(clippy::too_many_arguments)]
fn ground_roll(
    c: &CarrierContext,
    rho: f64,
    mu: f64,
    cl_g: f64,
    thrust: f64,
    v_head: f64,
    v_lof: f64,
) -> Option<f64> {
    if v_lof <= v_head {
        return Some(0.0);
    }
    let w = c.weight_kg * G;
    let ws = w / c.wing_area;
    let cd = c.cd0_takeoff + c.k2 * cl_g + c.k1 * cl_g * cl_g;
    let kt_ = thrust / w - mu;
    let ka = -rho / (2.0 * ws) * (cd - mu * cl_g);
    let n = 2000;
    let dv = (v_lof - v_head) / n as f64;
    let mut s = 0.0;
    for i in 0..n {
        let v = v_head + (i as f64 + 0.5) * dv;
        let a = G * (kt_ + ka * v * v);
        if a <= 1e-6 {
            return None;
        }
        s += (v - v_head) * dv / a;
    }
    Some(s)
}

fn chk(name: &str, v: f64, lo: Option<f64>, hi: Option<f64>, status: Status, note: &str) -> Check {
    Check {
        name: name.into(),
        value: v,
        lo,
        hi,
        status,
        note: note.into(),
    }
}

fn at_least(name: &str, v: f64, lo: f64, note: &str) -> Check {
    let s = if v < lo { Status::Fail } else { Status::Ok };
    chk(name, v, Some(lo), None, s, note)
}

fn at_most(name: &str, v: f64, hi: f64, note: &str) -> Check {
    let s = if v > hi { Status::Fail } else { Status::Ok };
    chk(name, v, None, Some(hi), s, note)
}

pub fn analyse(inp: &CarrierInputs, ctx: &CarrierContext) -> Result<CarrierReport, String> {
    inp.check()?;
    for (n, v) in [
        ("takeoff mass", ctx.weight_kg),
        ("wing area", ctx.wing_area),
        ("CLmax takeoff", ctx.cl_max_takeoff),
        ("CLmax landing", ctx.cl_max_landing),
    ] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("[carrier] needs a positive {n}"));
        }
    }
    let rho = inp.air_density_kg_m3;
    let w = ctx.weight_kg * G;
    let ws = w / ctx.wing_area;
    let wod = inp.wod();
    let mut checks = vec![];
    let mut notes = vec![];

    // Takeoff speeds (Raymer Sec. 5.3 (Catapult Takeoff)).
    let vs_to = (2.0 * ws / (rho * ctx.cl_max_takeoff)).sqrt();
    let v_req = inp.launch_speed_margin * vs_to;
    let v_lof = 1.1 * vs_to;
    let dv = inp.thrust_speed_gain.0;
    let required_end = v_req - wod - dv;

    // Catapult (Eq. 5.10).
    let (mut launch_airspeed, mut launch_margin, mut min_wod, mut max_ws) =
        (None, None, None, None);
    if let Some(ve) = inp.catapult_end_speed {
        let va = ve.0 + wod + dv;
        let m = va / vs_to;
        launch_airspeed = Some(va);
        launch_margin = Some(m);
        min_wod = Some(v_req - ve.0 - dv);
        let wsmax = 0.5 * rho * va * va * ctx.cl_max_takeoff / (inp.launch_speed_margin.powi(2));
        max_ws = Some(wsmax);
        checks.push(at_least(
            "Catapult launch airspeed over stall",
            m,
            inp.launch_speed_margin,
            "Raymer Sec. 5.3 (Catapult Takeoff): V_end + V_wod + dV_thrust at least 1.10 times the stall speed",
        ));
        checks.push(at_most(
            "Wing loading over Eq. 5.10 limit",
            ws / wsmax,
            1.0,
            "Raymer Eq. 5.10: maximum W/S for the catapult end speed",
        ));
        if wod <= 0.0 {
            notes.push("Zero or negative wind over deck: the Navy often requires launch capability at anchor (Raymer Sec. 5.3 (Catapult Takeoff)).".into());
        }
    } else {
        notes.push("No catapult_end_speed: read it from Raymer Fig. 5.5 for the takeoff mass and set it to check the catapult launch.".into());
    }

    // Arrested landing.
    let m_land = inp.landing_mass_fraction * ctx.weight_kg;
    let ws_land = m_land * G / ctx.wing_area;
    let vs_land = (2.0 * ws_land / (rho * ctx.cl_max_landing)).sqrt();
    let v_app = inp.approach_margin * vs_land;
    let v_engage = v_app - wod;
    let vv = v_app * inp.glideslope_deg.to_radians().sin();
    let capability = inp.sink_rate_capability.map_or(6.0, |s| s.0);
    let energy = 0.5 * m_land * vv * vv;
    // Raymer Sec. 11.4 (Shock Absorbers): the stroke in inches is roughly the vertical velocity in ft/s.
    let stroke = vv * FPS_PER_MS * 0.0254;
    checks.push(at_most(
        "Approach sink rate",
        vv,
        capability,
        "Raymer Sec. 11.4 (Shock Absorbers): carrier aircraft 20 ft/s (6 m/s) or more, most others 10 ft/s",
    ));
    if let (Some(lm), Some(ls)) = (inp.arresting_limit_mass, inp.arresting_limit_speed) {
        checks.push(at_most(
            "Landing mass over arresting gear limit",
            m_land / lm.0,
            1.0,
            "Raymer Fig. 5.6 limit entered in arresting_limit_mass (PLACEHOLDER unless read from the chart)",
        ));
        checks.push(at_most(
            "Engaging speed over arresting gear limit",
            v_engage / ls.0,
            1.0,
            "Raymer Fig. 5.6 limit entered in arresting_limit_speed",
        ));
    } else {
        notes.push("No arresting gear limit: read Raymer Fig. 5.6 and set arresting_limit_mass and arresting_limit_speed.".into());
    }
    if let Some(s) = ctx.gear_stroke_m {
        checks.push(at_least(
            "Gear stroke over sink-rate stroke rule",
            s / stroke,
            1.0,
            "Raymer Sec. 11.4 (Shock Absorbers): stroke in inches about the vertical velocity in ft/s",
        ));
    }
    if let Some(o) = ctx.gear_overturn_deg {
        checks.push(at_most(
            "Overturn angle, carrier limit",
            o,
            CARRIER_OVERTURN_DEG,
            "Raymer Sec. 11.3: 54 deg for carrier-based aircraft",
        ));
    }

    // Takeoff ground rolls.
    let thrust_for = |v_ref: f64| match ctx.thrust_n {
        Some(t) => t,
        None => ctx.power_w * ctx.prop_eta / v_ref.max(1.0),
    };
    // Thrust at 70 % of the liftoff speed (Raymer Sec. 17.8).
    let thrust = thrust_for(0.7 * v_lof);
    let rot = |v_ground: f64| inp.rotation_time_s * v_ground.max(0.0);
    let roll = |mu: f64, v_head: f64| {
        ground_roll(ctx, rho, mu, inp.ground_cl, thrust, v_head, v_lof)
            .map(|s| s + rot(v_lof - v_head))
    };
    let deck_run = roll(MU_HARD, wod.max(0.0));
    if let Some(avail) = inp.deck_run_available {
        match deck_run {
            Some(d) => checks.push(at_most(
                "Deck run over deck length available",
                d / avail.0,
                1.0,
                "Raymer Eqs. 17.100 to 17.104 with the wind over deck, plus rotation",
            )),
            None => checks.push(chk(
                "Deck run over deck length available",
                f64::NAN,
                None,
                Some(1.0),
                Status::Fail,
                "the aircraft cannot accelerate to liftoff speed on this thrust and drag",
            )),
        }
    }
    let field = roll(inp.rolling_friction, 0.0);
    let hard = roll(MU_HARD, 0.0);
    if field.is_none() {
        notes.push("Austere field: the aircraft cannot accelerate to liftoff speed at this rolling friction (thrust below mu W plus drag).".into());
    }
    if let Some(avail) = inp.field_length_available {
        match field {
            Some(d) => checks.push(at_most(
                "Austere ground roll over field length",
                d / avail.0,
                1.0,
                "Raymer Eqs. 17.100 to 17.104 at the given rolling friction, plus rotation",
            )),
            None => checks.push(chk(
                "Austere ground roll over field length",
                f64::NAN,
                None,
                Some(1.0),
                Status::Fail,
                "the aircraft cannot accelerate at this rolling friction",
            )),
        }
    }

    // Flotation.
    let load_kg = if inp.main_wheel_load_kg > 0.0 {
        Some(inp.main_wheel_load_kg)
    } else {
        ctx.gear_main_wheel_design_kg
    };
    let p_kpa = if inp.tire_pressure_kpa > 0.0 {
        Some(inp.tire_pressure_kpa)
    } else {
        ctx.gear_tire_pressure_kpa.filter(|p| *p > 0.0)
    };
    let (mut cp, mut ap, mut rc) = (None, None, None);
    if let Some(cbr) = inp.cbr {
        match (p_kpa, load_kg) {
            (Some(p), Some(l)) => {
                let psi = p * PSI_PER_KPA;
                let allow = inp.psi_per_cbr * cbr;
                cp = Some(psi);
                ap = Some(allow);
                rc = Some(psi / inp.psi_per_cbr);
                checks.push(at_most(
                    "Tire pressure over CBR allowable",
                    psi / allow,
                    1.0,
                    "PLACEHOLDER allowable pressure psi_per_cbr x CBR: no book here gives the chart",
                ));
                let lb = l / KG_PER_LB;
                if lb > 10_000.0 {
                    notes.push("Wheel load above 10,000 lb: simple pressure flotation does not apply, use the ESWL and ACN/PCN methods.".into());
                }
            }
            _ => notes.push("CBR given but no tire pressure and wheel load: add [landing_gear] with main_tire_pressure_kpa, or set tire_pressure_kpa and main_wheel_load_kg here.".into()),
        }
    }
    notes.push("PLACEHOLDER inputs: psi_per_cbr, glideslope_deg, landing_mass_fraction, thrust_speed_gain and any chart value (Raymer Figs. 5.5 and 5.6) must be replaced with your own data.".into());

    Ok(CarrierReport {
        weight_kg: ctx.weight_kg,
        wing_loading_pa: ws,
        air_density_kg_m3: rho,
        wind_over_deck_ms: wod,
        takeoff_stall_ms: vs_to,
        required_launch_ms: v_req,
        liftoff_ms: v_lof,
        launch_airspeed_ms: launch_airspeed,
        launch_margin,
        required_end_speed_ms: required_end,
        min_wind_over_deck_ms: min_wod,
        max_wing_loading_pa: max_ws,
        landing_mass_kg: m_land,
        landing_stall_ms: vs_land,
        approach_ms: v_app,
        engaging_ms: v_engage,
        sink_rate_ms: vv,
        vertical_energy_kj: energy / 1000.0,
        required_stroke_m: stroke,
        deck_run_m: deck_run,
        field_roll_m: field,
        hard_roll_m: hard,
        contact_pressure_psi: cp,
        allowable_pressure_psi: ap,
        required_cbr: rc,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Qty;

    fn ctx() -> CarrierContext {
        CarrierContext {
            weight_kg: 15_000.0,
            wing_area: 40.0,
            thrust_n: Some(2.0 * 70_000.0),
            power_w: 0.0,
            prop_eta: 0.8,
            cd0_takeoff: 0.04,
            k1: 0.1,
            k2: 0.0,
            cl_max_takeoff: 2.2,
            cl_max_landing: 2.6,
            gear_main_wheel_design_kg: Some(4000.0),
            gear_tire_pressure_kpa: Some(1000.0),
            gear_stroke_m: Some(0.6),
            gear_overturn_deg: Some(50.0),
        }
    }

    fn inputs() -> CarrierInputs {
        CarrierInputs {
            catapult_end_speed: Some(Qty(70.0)),
            ship_speed: kt(20.0),
            headwind: kt(10.0),
            ..Default::default()
        }
    }

    #[test]
    fn eq_5_10_matches_hand_calculation() {
        let c = ctx();
        let r = analyse(&inputs(), &c).unwrap();
        let va = 70.0 + 30.0 / KT_PER_MS + 5.0 / KT_PER_MS;
        let ws = 15_000.0 * G / 40.0;
        let wsmax = 0.5 * 1.13 * va * va * 2.2 / 1.21;
        assert!((r.max_wing_loading_pa.unwrap() - wsmax).abs() < 1e-6);
        assert!((r.launch_airspeed_ms.unwrap() - va).abs() < 1e-9);
        // The airspeed margin and the loading ratio agree: (Va/(1.1 Vs))^2 = wsmax/ws.
        let m = r.launch_margin.unwrap();
        assert!(((m / 1.1).powi(2) - wsmax / ws).abs() < 1e-9);
    }

    #[test]
    fn ws_limits_are_the_inverse_of_the_report_checks() {
        let mut i = inputs();
        i.arresting_limit_mass = Some(Qty(30_000.0));
        i.arresting_limit_speed = Some(Qty(60.0));
        let mut c = ctx();
        let lim = ws_limits(&i, c.cl_max_takeoff, c.cl_max_landing);
        assert_eq!(lim.len(), 3);
        for (name, ws_max) in lim {
            // Size the wing so the design sits exactly on this ceiling.
            c.wing_area = c.weight_kg * G / ws_max;
            let r = analyse(&i, &c).unwrap();
            let chk = r.checks.iter().find(|k| k.name == name).unwrap();
            let (v, hi) = match name {
                "Wing loading over Eq. 5.10 limit" => (chk.value, 1.0),
                "Approach sink rate" => (chk.value, chk.hi.unwrap()),
                _ => (chk.value, 1.0),
            };
            assert!((v - hi).abs() < 1e-9, "{name}: {v} vs {hi}");
        }
    }

    #[test]
    fn ws_limits_skip_checks_whose_inputs_are_absent() {
        let flat = CarrierInputs {
            glideslope_deg: 0.0,
            ..Default::default()
        };
        assert!(ws_limits(&flat, 2.0, 2.0).is_empty());
        let l = ws_limits(&CarrierInputs::default(), 2.0, 2.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0, "Approach sink rate");
    }

    #[test]
    fn minimum_wind_over_deck_makes_the_margin_exactly_the_requirement() {
        let mut i = inputs();
        let r = analyse(&i, &ctx()).unwrap();
        let w = r.min_wind_over_deck_ms.unwrap();
        i.wind_over_deck = Some(Qty(w));
        let r2 = analyse(&i, &ctx()).unwrap();
        assert!((r2.launch_margin.unwrap() - 1.10).abs() < 1e-9);
        assert!((r2.required_end_speed_ms - 70.0).abs() < 1e-9);
    }

    #[test]
    fn slow_catapult_fails_the_margin() {
        let mut i = inputs();
        i.catapult_end_speed = Some(Qty(30.0));
        i.wind_over_deck = Some(Qty(0.0));
        let r = analyse(&i, &ctx()).unwrap();
        let c = &r.checks[0];
        assert_eq!(c.status, Status::Fail);
        assert!(r.min_wind_over_deck_ms.unwrap() > 0.0);
    }

    #[test]
    fn approach_speed_and_sink_rate() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        let ws = 0.85 * 15_000.0 * G / 40.0;
        let vs = (2.0 * ws / (1.13 * 2.6)).sqrt();
        assert!((r.approach_ms - 1.2 * vs).abs() < 1e-9);
        assert!((r.engaging_ms - (1.2 * vs - 30.0 / KT_PER_MS)).abs() < 1e-9);
        let vv = 1.2 * vs * 3.5f64.to_radians().sin();
        assert!((r.sink_rate_ms - vv).abs() < 1e-9);
        assert!((r.vertical_energy_kj - 0.5 * 0.85 * 15_000.0 * vv * vv / 1000.0).abs() < 1e-9);
        let c = r
            .checks
            .iter()
            .find(|c| c.name == "Approach sink rate")
            .unwrap();
        assert_eq!(c.status, Status::Ok);
        let mut i = inputs();
        i.sink_rate_capability = Some(Qty(3.0));
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name == "Approach sink rate")
            .unwrap();
        assert_eq!(c.status, Status::Fail);
    }

    #[test]
    fn arresting_gear_limits_are_checked_in_pairs() {
        let mut i = inputs();
        i.arresting_limit_mass = Some(Qty(10_000.0));
        assert!(i.check().is_err());
        i.arresting_limit_speed = Some(Qty(80.0));
        let r = analyse(&i, &ctx()).unwrap();
        let m = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Landing mass"))
            .unwrap();
        assert_eq!(m.status, Status::Fail); // 12750 kg over 10000 kg
        let v = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Engaging"))
            .unwrap();
        assert_eq!(v.status, Status::Ok);
    }

    #[test]
    fn ground_roll_matches_closed_form_eq_17_102() {
        let c = ctx();
        let (rho, mu, clg) = (1.13, 0.03, 0.1);
        let vf = 60.0;
        let w = c.weight_kg * G;
        let thrust = 140_000.0;
        let s = ground_roll(&c, rho, mu, clg, thrust, 0.0, vf).unwrap();
        let ws = w / c.wing_area;
        let ktt = thrust / w - mu;
        let ka = -rho / (2.0 * ws) * (c.cd0_takeoff + c.k1 * clg * clg - mu * clg);
        let exact = (1.0 / (2.0 * G * ka)) * ((ktt + ka * vf * vf) / ktt).ln();
        assert!((s - exact).abs() / exact < 1e-3, "{s} {exact}");
    }

    #[test]
    fn wind_over_deck_shortens_the_deck_run_and_soft_ground_lengthens_it() {
        let mut i = inputs();
        i.wind_over_deck = Some(Qty(0.0));
        let a = analyse(&i, &ctx()).unwrap();
        i.wind_over_deck = Some(Qty(15.0));
        let b = analyse(&i, &ctx()).unwrap();
        assert!(b.deck_run_m.unwrap() < a.deck_run_m.unwrap());
        assert!(a.field_roll_m.unwrap() > a.hard_roll_m.unwrap());
        assert!((a.deck_run_m.unwrap() - a.hard_roll_m.unwrap()).abs() < 1e-9);
    }

    #[test]
    fn too_soft_a_field_cannot_accelerate() {
        let mut i = inputs();
        i.rolling_friction = 0.5;
        i.field_length_available = Some(Qty(1000.0));
        let mut c = ctx();
        c.thrust_n = Some(0.3 * c.weight_kg * G);
        let r = analyse(&i, &c).unwrap();
        assert!(r.field_roll_m.is_none());
        let k = r
            .checks
            .iter()
            .find(|k| k.name.starts_with("Austere"))
            .unwrap();
        assert_eq!(k.status, Status::Fail);
    }

    #[test]
    fn propeller_thrust_uses_power_at_seventy_percent_speed() {
        let mut c = ctx();
        c.thrust_n = None;
        c.power_w = 3.0e6;
        let r = analyse(&inputs(), &c).unwrap();
        assert!(r.field_roll_m.is_some());
        let mut c2 = ctx();
        c2.thrust_n = Some(c.power_w * 0.8 / (0.7 * r.liftoff_ms));
        let r2 = analyse(&inputs(), &c2).unwrap();
        assert!((r.field_roll_m.unwrap() - r2.field_roll_m.unwrap()).abs() < 1e-9);
    }

    #[test]
    fn flotation_uses_gear_data_and_cbr() {
        let mut i = inputs();
        i.cbr = Some(10.0);
        let r = analyse(&i, &ctx()).unwrap();
        // 1000 kPa = 145 psi against 6 x 10 = 60 psi.
        assert!((r.contact_pressure_psi.unwrap() - 145.037_74).abs() < 1e-6);
        assert!((r.required_cbr.unwrap() - 145.037_74 / 6.0).abs() < 1e-6);
        let c = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Tire pressure"))
            .unwrap();
        assert_eq!(c.status, Status::Fail);
        i.cbr = Some(30.0);
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name.starts_with("Tire pressure"))
            .unwrap();
        assert_eq!(c.status, Status::Ok);
        // Without gear data and without inputs the check is skipped with a note.
        let mut c = ctx();
        c.gear_tire_pressure_kpa = None;
        let r = analyse(&i, &c).unwrap();
        assert!(r.contact_pressure_psi.is_none());
        assert!(r.notes.iter().any(|n| n.contains("no tire pressure")));
    }

    #[test]
    fn carrier_overturn_and_stroke_checks_use_gear_report() {
        let mut c = ctx();
        c.gear_overturn_deg = Some(58.0);
        c.gear_stroke_m = Some(0.05);
        let r = analyse(&inputs(), &c).unwrap();
        for n in ["Overturn", "Gear stroke"] {
            let k = r.checks.iter().find(|k| k.name.starts_with(n)).unwrap();
            assert_eq!(k.status, Status::Fail, "{n}");
        }
    }

    #[test]
    fn rejects_bad_inputs() {
        for f in [
            |i: &mut CarrierInputs| i.launch_speed_margin = 0.9,
            |i: &mut CarrierInputs| i.rolling_friction = -0.1,
            |i: &mut CarrierInputs| i.landing_mass_fraction = 0.0,
            |i: &mut CarrierInputs| i.cbr = Some(-1.0),
            |i: &mut CarrierInputs| i.catapult_end_speed = Some(Qty(0.0)),
        ] {
            let mut i = inputs();
            f(&mut i);
            assert!(i.check().is_err());
        }
        assert!(toml::from_str::<CarrierInputs>("bogus = 1").is_err());
        assert!(toml::from_str::<CarrierInputs>("catapult_end_speed = \"120 kt\"").is_ok());
    }
}
