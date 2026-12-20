//! Solar and HALE UAV energy balance: day and night closure at cruise power (report only).
//!
//! Like [`crate::stability`] and [`crate::balance`] it never changes the constraint diagram, the
//! sizing or the optimizer. From the sized takeoff mass and wing area (or explicit overrides) and
//! the `[solar]` inputs it computes the power to hold level flight, the solar array output over a
//! 24 h cycle at a latitude and day of year, the battery that carries the night, and whether the
//! design is energy-neutral over 24 h.
//!
//! Method
//! * Solar geometry, Duffie and Beckman, *Solar Engineering of Thermal Processes* (4th ed.) Ch. 1
//!   (equation numbers as in that edition; the book is not in the project library, so check them
//!   against your copy): extraterrestrial normal irradiance `G_on = G_sc (1 + 0.033 cos(360 n /
//!   365))` with `G_sc = 1367 W/m2` (Eq. 1.4.1b); Cooper's declination `delta = 23.45 sin(360
//!   (284 + n) / 365)` (Eq. 1.6.1a); zenith angle `cos(theta_z) = sin(phi) sin(delta) + cos(phi)
//!   cos(delta) cos(omega)` (Eq. 1.6.5) with hour angle `omega = 15 deg (t - 12 h)`; sunset hour
//!   angle `cos(omega_s) = -tan(phi) tan(delta)` (Eq. 1.6.10) and day length `N = (2/15)
//!   acos(-tan(phi) tan(delta))` (Eq. 1.6.11).
//! * Irradiance on the (horizontal) wing: direct beam only, `G = G_on tau^(m p/p0) cos(theta_z)`
//!   (Beer-Lambert form of the clear-sky beam transmittance of Duffie and Beckman Sec. 2.8; the
//!   Hottel coefficients there stop at 2.5 km, so a single `clear_sky_transmittance` is used
//!   instead). `m` is the Kasten and Young (1989) relative air mass and `p/p0` the ISA pressure
//!   ratio at the flight altitude. Raymer 6th ed. Sec. 20.8: about 1.1 kW/m2 ideal, roughly 30 %
//!   more solar power outside the atmosphere than at sea level, "don't forget the time of day",
//!   latitude and season matter, and the projected area in the sun direction is what counts.
//! * Power: level flight with the parabolic polar of `[aero]`, `P_aero = D V = W V / (L/D)`,
//!   `P_elec = P_aero / eta_drive + P_payload + P_avionics`. Raymer Eq. 20.1 (run time `E = m_b
//!   E_sb eta_b2s / (1000 P_used)`) is the battery energy bookkeeping used for the night.
//! * Energy balance over 24 h in one-minute steps: the array carries the load whenever it can;
//!   the surplus charges the battery at the round-trip efficiency, and every shortfall (night and
//!   the dawn and dusk hours) is drawn from the battery. The design closes when the surplus
//!   times `eta_rt` covers the battery discharge. The battery mass is the discharge energy over
//!   `E_sb times usable fraction` (conservative: all deficit hours are counted, as if the
//!   battery had to cover them in one stretch). The array area that just closes is found by
//!   bisection.
//!
//! Limitations: steady level flight at constant mass, altitude and speed (no climb, turns, wind
//! or station keeping margin); horizontal flat array, no diffuse, albedo or cloud, no cell
//! temperature derate, no array ageing (Raymer: over 1 % efficiency loss per year); the battery
//! is sized for energy, not for power or cycle life; the mass of the array and battery is
//! compared with the sized fuel mass as an energy-system budget but does not feed back into the
//! sized takeoff mass. Every default below is a PLACEHOLDER (Raymer Table 20.1 and Sec. 20.8
//! values are 2018 numbers the book says not to design with).

#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x > 0.0)` is deliberate: it also rejects NaN

use crate::atmosphere::isa;
use crate::stability::{Check, Status};
use crate::units::{Length, Mass, Qty, Speed};
use serde::{Deserialize, Serialize};

const G0: f64 = 9.80665;
/// Solar constant, W/m2 (Duffie and Beckman Sec. 1.4).
const G_SC: f64 = 1367.0;
/// Rated cell irradiance used for the array rating (standard test condition), W/m2.
const G_STC: f64 = 1000.0;
const MINUTES: usize = 1440;
/// Mid-month days of the year for the seasonal table (Duffie and Beckman Table 1.6.1 style).
const SEASON_DAYS: [u32; 12] = [17, 47, 75, 105, 135, 162, 198, 228, 258, 288, 318, 344];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct SolarInputs {
    /// Latitude, degrees north (negative south).
    pub latitude_deg: f64,
    /// Day of the year, 1 to 365.
    pub day_of_year: u32,
    /// Cruise altitude (geometric, ISA).
    pub altitude: Length,
    /// True airspeed at cruise.
    pub speed: Speed,
    /// Wing area carrying the array, m2; none takes the sized wing area.
    pub wing_area_m2: Option<f64>,
    /// Aircraft mass at cruise; none takes the sized takeoff mass.
    pub mass: Option<Mass>,
    /// True airspeed while the sun is below the horizon; none keeps `speed` all day. Slowing
    /// down at night (Solar Impulse 2 flew 90 km/h by day and 60 km/h at night) cuts the battery.
    pub night_speed: Option<Speed>,
    /// Height lost gliding down through the night and climbed back by day; none holds altitude.
    /// Gravity supplies `m g dh` of the night thrust energy and the climb costs the same thrust
    /// energy from the array by day (Solar Impulse 1 flew 28,500 ft down to 4,500 ft overnight).
    pub night_descent: Option<Length>,
    /// Fraction of the wing area covered with cells.
    pub cell_coverage: f64,
    /// Cell efficiency at standard test condition. PLACEHOLDER.
    pub cell_efficiency: f64,
    /// Array, wiring and maximum power point tracker efficiency. PLACEHOLDER.
    pub array_efficiency: f64,
    /// Clear-sky beam transmittance at sea level for one air mass. PLACEHOLDER.
    pub clear_sky_transmittance: f64,
    /// Array mass per covered area including installation, kg/m2. PLACEHOLDER (Raymer: 0.3 kg/m2
    /// cells, installation "almost doubling" it).
    pub array_mass_per_area: f64,
    /// Battery pack specific energy, Wh/kg, at pack level. Default 143: the certified Pipistrel
    /// Velis Electro pack (20 kWh in 140 kg). Raymer Table 20.1 values are cell-level and "on the
    /// high side"; Solar Impulse 2 reached 243 at pack level (154 kWh in 633 kg), so a HALE
    /// design with a purpose-built pack should enter its own figure.
    pub battery_specific_energy: f64,
    /// Battery charge-discharge round-trip efficiency. PLACEHOLDER.
    pub battery_round_trip: f64,
    /// Usable fraction of the battery energy (depth of discharge). PLACEHOLDER.
    pub battery_usable_fraction: f64,
    /// Fitted battery mass; none sizes the battery for the night.
    pub battery_mass: Option<Mass>,
    /// Battery to thrust power efficiency (controller, motor, gearbox, propeller). PLACEHOLDER.
    pub drive_efficiency: f64,
    /// Payload electrical power, W.
    pub payload_power_w: f64,
    /// Avionics, datalink and housekeeping power, W.
    pub avionics_power_w: f64,
    /// Required energy margin: surplus charge energy over discharge energy, as a ratio.
    pub required_margin: f64,
}

impl Default for SolarInputs {
    fn default() -> Self {
        SolarInputs {
            latitude_deg: 0.0,
            day_of_year: 172,
            altitude: Qty(20_000.0),
            speed: Qty(0.0),
            wing_area_m2: None,
            mass: None,
            night_speed: None,
            night_descent: None,
            cell_coverage: 0.75,
            cell_efficiency: 0.22,
            array_efficiency: 0.92,
            clear_sky_transmittance: 0.76,
            array_mass_per_area: 0.6,
            battery_specific_energy: 143.0,
            battery_round_trip: 0.92,
            battery_usable_fraction: 0.90,
            battery_mass: None,
            drive_efficiency: 0.72,
            payload_power_w: 0.0,
            avionics_power_w: 0.0,
            required_margin: 1.05,
        }
    }
}

impl SolarInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[solar] {m}"));
        if !(self.latitude_deg.abs() <= 90.0) {
            return bad("latitude_deg must be between -90 and 90");
        }
        if !(1..=365).contains(&self.day_of_year) {
            return bad("day_of_year must be 1 to 365");
        }
        if !(self.altitude.0 >= 0.0 && self.altitude.0 <= 32_000.0) {
            return bad("altitude must be between 0 and 32 km");
        }
        if !(self.speed.0 > 0.0 && self.speed.0.is_finite()) {
            return bad("speed (true airspeed at cruise) is required and must be positive");
        }
        if self.wing_area_m2.is_some_and(|a| !(a > 0.0)) {
            return bad("wing_area_m2 must be positive");
        }
        if self
            .night_speed
            .is_some_and(|v| !(v.0 > 0.0 && v.0.is_finite()))
        {
            return bad("night_speed must be positive");
        }
        if self
            .night_descent
            .is_some_and(|h| !(h.0 >= 0.0 && h.0 <= self.altitude.0))
        {
            return bad("night_descent must be between 0 and the cruise altitude");
        }
        if self.mass.is_some_and(|m| !(m.0 > 0.0)) {
            return bad("mass must be positive");
        }
        if self.battery_mass.is_some_and(|m| !(m.0 >= 0.0)) {
            return bad("battery_mass must not be negative");
        }
        let frac = |name: &str, v: f64, lo_open: bool| {
            let ok = if lo_open {
                v > 0.0 && v <= 1.0
            } else {
                (0.0..=1.0).contains(&v)
            };
            if ok {
                Ok(())
            } else {
                Err(format!("[solar] {name} must be in (0, 1]"))
            }
        };
        frac("cell_coverage", self.cell_coverage, true)?;
        frac("cell_efficiency", self.cell_efficiency, true)?;
        frac("array_efficiency", self.array_efficiency, true)?;
        frac(
            "clear_sky_transmittance",
            self.clear_sky_transmittance,
            true,
        )?;
        frac("battery_round_trip", self.battery_round_trip, true)?;
        frac(
            "battery_usable_fraction",
            self.battery_usable_fraction,
            true,
        )?;
        frac("drive_efficiency", self.drive_efficiency, true)?;
        if !(self.battery_specific_energy > 0.0) || !(self.array_mass_per_area >= 0.0) {
            return bad(
                "battery_specific_energy must be positive and array_mass_per_area not negative",
            );
        }
        if !(self.payload_power_w >= 0.0) || !(self.avionics_power_w >= 0.0) {
            return bad("payload_power_w and avionics_power_w must not be negative");
        }
        if !(self.required_margin >= 1.0) {
            return bad("required_margin must be at least 1");
        }
        Ok(())
    }
}

/// What `analyse` needs from the sized design.
pub struct SolarContext {
    pub w0_kg: f64,
    /// Sized fuel mass, the energy-system mass budget (kg).
    pub fuel_kg: f64,
    pub wing_area: f64,
    pub cd0: f64,
    pub k1: f64,
    pub k2: f64,
    pub cl_max_clean: f64,
}

/// Closure of one day of the year.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SeasonRow {
    pub day_of_year: u32,
    pub day_length_h: f64,
    /// Array output over the day, Wh.
    pub solar_wh: f64,
    /// Surplus charge energy over battery discharge (ratio); a large number when no battery is needed.
    pub margin: f64,
    /// Cell coverage of the wing that just closes (can exceed 1), none when the sun never rises.
    pub required_coverage: Option<f64>,
    pub closes: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SolarReport {
    pub latitude_deg: f64,
    pub day_of_year: u32,
    pub declination_deg: f64,
    pub day_length_h: f64,
    pub night_length_h: f64,
    /// Extraterrestrial normal irradiance, W/m2.
    pub g_on: f64,
    /// Irradiance on the horizontal wing at solar noon, W/m2.
    pub noon_irradiance: f64,
    /// Daily insolation on the wing, kWh/m2.
    pub daily_insolation_kwh_m2: f64,
    pub mass_kg: f64,
    pub wing_area: f64,
    pub array_area: f64,
    /// Array rating at standard test irradiance, W.
    pub array_rated_w: f64,
    pub altitude_m: f64,
    pub speed_ms: f64,
    pub cl_cruise: f64,
    pub l_over_d: f64,
    /// Aerodynamic (thrust) power, W.
    pub aero_power_w: f64,
    /// Total electrical load, W.
    pub load_w: f64,
    /// Electrical load with the sun below the horizon, W (equals `load_w` without `night_speed`).
    pub night_load_w: f64,
    pub solar_wh: f64,
    pub load_24h_wh: f64,
    /// Solar energy delivered to the load directly, Wh.
    pub direct_wh: f64,
    /// Surplus available for charging the battery, Wh.
    pub surplus_wh: f64,
    /// Energy drawn from the battery per cycle (night plus dawn and dusk shortfalls), Wh.
    pub discharge_wh: f64,
    /// Surplus times round-trip efficiency over discharge; no discharge gives a large value.
    pub margin: f64,
    pub battery_mass_needed: f64,
    pub battery_mass_used: f64,
    pub array_mass: f64,
    pub energy_system_mass: f64,
    /// Sized fuel mass, the budget the energy system should fit in.
    pub mass_budget: f64,
    /// Hours the fitted battery carries the load.
    pub night_endurance_h: f64,
    /// Array area that just closes the balance at the required margin, m2; none when impossible.
    pub required_array_area: Option<f64>,
    pub required_coverage: Option<f64>,
    /// Array rating that just closes the balance, W.
    pub required_array_rated_w: Option<f64>,
    pub closes: bool,
    pub seasonal: Vec<SeasonRow>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl SolarReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let opt = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map_or("not possible".into(), f);
        vec![
            (
                "Sun".into(),
                format!(
                    "latitude {:.1} deg, day {}, declination {:.1} deg",
                    self.latitude_deg, self.day_of_year, self.declination_deg
                ),
            ),
            (
                "Day and night length".into(),
                format!("{:.2} h and {:.2} h", self.day_length_h, self.night_length_h),
            ),
            (
                "Irradiance on wing".into(),
                format!(
                    "{:.0} W/m2 at solar noon, {:.2} kWh/m2 per day (extraterrestrial normal {:.0} W/m2)",
                    self.noon_irradiance, self.daily_insolation_kwh_m2, self.g_on
                ),
            ),
            (
                "Cruise".into(),
                format!(
                    "{:.1} m/s at {:.0} m, CL {:.2}, L/D {:.1}, mass {:.1} kg",
                    self.speed_ms, self.altitude_m, self.cl_cruise, self.l_over_d, self.mass_kg
                ),
            ),
            (
                "Power".into(),
                if self.night_load_w == self.load_w {
                    format!(
                        "thrust {:.0} W, electrical load {:.0} W",
                        self.aero_power_w, self.load_w
                    )
                } else {
                    format!(
                        "thrust {:.0} W, electrical load {:.0} W by day and {:.0} W at night",
                        self.aero_power_w, self.load_w, self.night_load_w
                    )
                },
            ),
            (
                "Array".into(),
                format!(
                    "{:.1} m2 on {:.1} m2 of wing, {:.0} W rated, {:.1} kg",
                    self.array_area, self.wing_area, self.array_rated_w, self.array_mass
                ),
            ),
            (
                "Energy over 24 h".into(),
                format!(
                    "solar {:.0} Wh, load {:.0} Wh, battery discharge {:.0} Wh, surplus {:.0} Wh",
                    self.solar_wh, self.load_24h_wh, self.discharge_wh, self.surplus_wh
                ),
            ),
            (
                "Battery".into(),
                format!(
                    "{:.1} kg needed, {:.1} kg fitted, carries {:.1} h",
                    self.battery_mass_needed, self.battery_mass_used, self.night_endurance_h
                ),
            ),
            (
                "Energy-system mass".into(),
                format!(
                    "{:.1} kg against {:.1} kg sized fuel budget",
                    self.energy_system_mass, self.mass_budget
                ),
            ),
            (
                "Energy margin".into(),
                format!(
                    "{} ({})",
                    if self.margin > 1.0e5 {
                        "no battery use".to_string()
                    } else {
                        format!("{:.2}", self.margin)
                    },
                    if self.closes {
                        "closes over 24 h"
                    } else {
                        "does NOT close"
                    }
                ),
            ),
            (
                "Array to close".into(),
                format!(
                    "{}, coverage {}, rated {}",
                    opt(self.required_array_area, &|v| format!("{v:.1} m2")),
                    opt(self.required_coverage, &|v| format!(
                        "{:.0} % of wing",
                        100.0 * v
                    )),
                    opt(self.required_array_rated_w, &|v| format!("{v:.0} W"))
                ),
            ),
        ]
    }
}

/// Declination, degrees (Duffie and Beckman Eq. 1.6.1a).
fn declination_deg(n: f64) -> f64 {
    23.45 * (360.0 * (284.0 + n) / 365.0).to_radians().sin()
}

/// Extraterrestrial normal irradiance, W/m2 (Eq. 1.4.1b).
fn g_on(n: f64) -> f64 {
    G_SC * (1.0 + 0.033 * (360.0 * n / 365.0).to_radians().cos())
}

/// Day length, hours (Eqs. 1.6.10 and 1.6.11); 24 and 0 at the polar day and night.
fn day_length_h(lat_deg: f64, decl_deg: f64) -> f64 {
    let c = -lat_deg.to_radians().tan() * decl_deg.to_radians().tan();
    if c <= -1.0 {
        24.0
    } else if c >= 1.0 {
        0.0
    } else {
        2.0 / 15.0 * c.acos().to_degrees()
    }
}

/// Kasten and Young (1989) relative air mass for a zenith angle in degrees.
fn air_mass(zenith_deg: f64) -> f64 {
    1.0 / (zenith_deg.to_radians().cos() + 0.50572 * (96.07995 - zenith_deg).powf(-1.6364))
}

/// Irradiance on a horizontal surface at minute `i` of the day, W/m2.
fn irradiance(inp: &SolarInputs, n: f64, p_ratio: f64, i: usize) -> f64 {
    let lat = inp.latitude_deg.to_radians();
    let d = declination_deg(n).to_radians();
    let hours = (i as f64 + 0.5) / 60.0;
    let omega = (15.0 * (hours - 12.0)).to_radians();
    let cos_z = lat.sin() * d.sin() + lat.cos() * d.cos() * omega.cos();
    if cos_z <= 0.0 {
        return 0.0;
    }
    let z = cos_z.acos().to_degrees();
    let m = air_mass(z);
    g_on(n) * inp.clear_sky_transmittance.powf(m * p_ratio) * cos_z
}

/// Electrical load in the sun and with the sun below the horizon, W.
#[derive(Clone, Copy)]
struct Load {
    day: f64,
    night: f64,
}

struct Day {
    solar_wh: f64,
    direct_wh: f64,
    surplus_wh: f64,
    discharge_wh: f64,
    insolation_wh_m2: f64,
    noon: f64,
    load_wh: f64,
}

/// Integrate one day for an array of `area` m2 and a constant load.
fn integrate(inp: &SolarInputs, day: u32, p_ratio: f64, area: f64, load: Load) -> Day {
    let n = day as f64;
    let k = area * inp.cell_efficiency * inp.array_efficiency;
    let dt = 1.0 / 60.0;
    let mut d = Day {
        solar_wh: 0.0,
        direct_wh: 0.0,
        surplus_wh: 0.0,
        discharge_wh: 0.0,
        insolation_wh_m2: 0.0,
        noon: 0.0,
        load_wh: 0.0,
    };
    for i in 0..MINUTES {
        let g = irradiance(inp, n, p_ratio, i);
        let load_w = if g > 0.0 { load.day } else { load.night };
        let p = k * g;
        d.load_wh += load_w * dt;
        d.solar_wh += p * dt;
        d.insolation_wh_m2 += g * dt;
        d.noon = d.noon.max(g);
        if p >= load_w {
            d.direct_wh += load_w * dt;
            d.surplus_wh += (p - load_w) * dt;
        } else {
            d.direct_wh += p * dt;
            d.discharge_wh += (load_w - p) * dt;
        }
    }
    d
}

fn margin_of(inp: &SolarInputs, d: &Day) -> f64 {
    if d.discharge_wh <= 1.0e-9 {
        1.0e9
    } else {
        d.surplus_wh * inp.battery_round_trip / d.discharge_wh
    }
}

/// Smallest array area closing the balance at `required_margin`, m2; none if even 10 000 m2 fail.
fn required_area(inp: &SolarInputs, day: u32, p_ratio: f64, load: Load) -> Option<f64> {
    let ok = |a: f64| margin_of(inp, &integrate(inp, day, p_ratio, a, load)) >= inp.required_margin;
    let (mut lo, mut hi) = (0.0_f64, 10_000.0_f64);
    if !ok(hi) {
        return None;
    }
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if ok(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(hi)
}

/// Names of the solar checks that are pure wing-loading ceilings (see [`ws_limits`]).
pub const WS_CHECK_NAMES: [&str; 1] = ["Cruise CL over 0.9 CLmax"];

/// Solar checks that are wing-loading ceilings, as `(check name, largest W/S in N/m2)`.
///
/// "Cruise CL over 0.9 CLmax" is `CL = (m g / S) / q <= 0.9 CLmax_clean`. With the sized mass and
/// wing area (neither `mass` nor `wing_area_m2` given) `m g / S` is the design wing loading, so
/// the check is `W/S <= 0.9 CLmax q` at the cruise altitude and speed. With either overridden
/// the lift coefficient no longer follows the design wing loading and no limit is returned.
/// Used by `[mdo.check_constraints]` as `W/S / ws_max - 1 <= 0`; mirrored in `physics.py`.
pub fn ws_limits(inp: &SolarInputs, cl_max_clean: f64) -> Vec<(&'static str, f64)> {
    if inp.mass.is_some() || inp.wing_area_m2.is_some() || !(inp.speed.0 > 0.0) {
        return vec![];
    }
    let q = 0.5 * isa(inp.altitude.0).density * inp.speed.0 * inp.speed.0;
    vec![(WS_CHECK_NAMES[0], 0.9 * cl_max_clean * q)]
}

pub fn analyse(inp: &SolarInputs, ctx: &SolarContext) -> Result<SolarReport, String> {
    inp.check()?;
    let mass = inp.mass.map_or(ctx.w0_kg, |m| m.0);
    let area = inp.wing_area_m2.unwrap_or(ctx.wing_area);
    if !(mass > 0.0 && area > 0.0) {
        return Err("[solar] needs a positive mass and wing area".into());
    }
    let atm = isa(inp.altitude.0);
    let v = inp.speed.0;
    let w = mass * G0;
    let electrical = |v: f64| -> Result<(f64, f64, f64), String> {
        let q = 0.5 * atm.density * v * v;
        let cl = w / (q * area);
        let cd = ctx.cd0 + ctx.k1 * cl * cl + ctx.k2 * cl;
        if !(cd > 0.0) {
            return Err("[solar] the drag polar gives a non-positive drag coefficient".into());
        }
        let ld = cl / cd;
        let aero = w / ld * v;
        Ok((cl, ld, aero))
    };
    let (cl, l_over_d, aero_w) = electrical(v)?;
    let load_w = aero_w / inp.drive_efficiency + inp.payload_power_w + inp.avionics_power_w;
    let night_w = match inp.night_speed {
        Some(vn) => {
            electrical(vn.0)?.2 / inp.drive_efficiency + inp.payload_power_w + inp.avionics_power_w
        }
        None => load_w,
    };
    // Glide descent: the potential energy m g dh replaces thrust energy over the dark hours and
    // is bought back by climbing in the sun (same thrust energy, over the daylight hours).
    let day_len_h = day_length_h(inp.latitude_deg, declination_deg(inp.day_of_year as f64));
    let (mut day_w, mut night_w) = (load_w, night_w);
    if let Some(dh) = inp.night_descent {
        let e_j = w * dh.0;
        let fixed = inp.payload_power_w + inp.avionics_power_w;
        if day_len_h < 24.0 && day_len_h > 0.0 {
            night_w =
                (night_w - e_j / ((24.0 - day_len_h) * 3600.0) / inp.drive_efficiency).max(fixed);
            day_w += e_j / (day_len_h * 3600.0) / inp.drive_efficiency;
        }
    }
    let load = Load {
        day: day_w,
        night: night_w,
    };

    let p_ratio = atm.delta;
    let array_area = area * inp.cell_coverage;
    let day = integrate(inp, inp.day_of_year, p_ratio, array_area, load);
    let n = inp.day_of_year as f64;
    let decl = declination_deg(n);
    let day_len = day_length_h(inp.latitude_deg, decl);
    let margin = margin_of(inp, &day);
    let battery_needed =
        day.discharge_wh / (inp.battery_specific_energy * inp.battery_usable_fraction);
    let battery_used = inp.battery_mass.map_or(battery_needed, |m| m.0);
    let night_endurance =
        battery_used * inp.battery_specific_energy * inp.battery_usable_fraction / night_w;
    let array_mass = array_area * inp.array_mass_per_area;
    let energy_mass = array_mass + battery_used;
    // The energy balance closes when the surplus recharges what the battery gave up and a fitted
    // battery is large enough to carry the longest stretch without sun.
    let battery_ok = battery_used >= battery_needed * (1.0 - 1.0e-9);
    let closes = margin >= inp.required_margin && battery_ok;
    let req_area = required_area(inp, inp.day_of_year, p_ratio, load);

    let mut seasonal = Vec::new();
    for &d in &SEASON_DAYS {
        let dd = integrate(inp, d, p_ratio, array_area, load);
        let m = margin_of(inp, &dd);
        let ra = required_area(inp, d, p_ratio, load);
        seasonal.push(SeasonRow {
            day_of_year: d,
            day_length_h: day_length_h(inp.latitude_deg, declination_deg(d as f64)),
            solar_wh: dd.solar_wh,
            margin: m,
            required_coverage: ra.map(|a| a / area),
            closes: m >= inp.required_margin,
        });
    }
    let worst = seasonal
        .iter()
        .min_by(|a, b| a.margin.total_cmp(&b.margin))
        .cloned();

    let mut checks = Vec::new();
    let status = |ok: bool, warn: bool| {
        if ok {
            Status::Ok
        } else if warn {
            Status::Warn
        } else {
            Status::Fail
        }
    };
    checks.push(Check {
        name: "Energy margin over 24 h".into(),
        value: margin.min(1.0e3),
        lo: Some(inp.required_margin),
        hi: None,
        status: status(margin >= inp.required_margin, false),
        note: "Surplus charge energy times round-trip efficiency over battery discharge; below the required margin the battery is not recharged each day.".into(),
    });
    checks.push(Check {
        name: "Night endurance (h)".into(),
        value: night_endurance,
        lo: Some(24.0 - day_len),
        hi: None,
        status: status(night_endurance >= 24.0 - day_len - 1.0e-9, false),
        note: "Hours the fitted battery carries the cruise load against the night length.".into(),
    });
    checks.push(Check {
        name: "Required cell coverage".into(),
        value: req_area.map_or(f64::INFINITY, |a| a / area).min(1.0e3),
        lo: None,
        hi: Some(1.0),
        status: status(req_area.is_some_and(|a| a <= area + 1.0e-9), false),
        note: "Cell area that closes the balance over wing area; above 1 the wing is too small for the array.".into(),
    });
    checks.push(Check {
        name: "Energy-system mass over sized fuel".into(),
        value: energy_mass / ctx.fuel_kg.max(1.0e-9),
        lo: None,
        hi: Some(1.0),
        status: status(energy_mass <= ctx.fuel_kg, true),
        note: "Array plus battery mass against the sized fuel mass, which stands in for the energy-system budget; the takeoff mass is not re-sized.".into(),
    });
    checks.push(Check {
        name: "Cruise CL over 0.9 CLmax".into(),
        value: cl / ctx.cl_max_clean,
        lo: None,
        hi: Some(0.9),
        status: status(cl <= 0.9 * ctx.cl_max_clean, true),
        note: "Lift coefficient needed for level flight at this speed and altitude against the clean maximum.".into(),
    });
    if let Some(w) = &worst {
        checks.push(Check {
            name: "Worst-day margin of the year".into(),
            value: w.margin.min(1.0e3),
            lo: Some(inp.required_margin),
            hi: None,
            status: status(w.margin >= inp.required_margin, true),
            note: format!(
                "Weakest of the twelve mid-month days (day {}); a warning only: seasonal station keeping is a mission decision.",
                w.day_of_year
            ),
        });
    }

    let mut notes = vec![
        "Solar energy balance: steady level cruise, horizontal array, direct beam only (no diffuse, albedo, clouds or cell temperature), no array ageing. Defaults are PLACEHOLDERS.".to_string(),
        "Solar geometry: Duffie and Beckman Ch. 1 (Eqs. 1.4.1b, 1.6.1a, 1.6.5, 1.6.10, 1.6.11); Raymer Sec. 20.8 and Eq. 20.1 for the cell and battery data.".to_string(),
    ];
    if inp.mass.is_none() && inp.wing_area_m2.is_none() {
        notes.push("Mass and wing area are the sized values; the array and battery are checked against the sized fuel mass but do not change the sizing.".to_string());
    }

    Ok(SolarReport {
        latitude_deg: inp.latitude_deg,
        day_of_year: inp.day_of_year,
        declination_deg: decl,
        day_length_h: day_len,
        night_length_h: 24.0 - day_len,
        g_on: g_on(n),
        noon_irradiance: day.noon,
        daily_insolation_kwh_m2: day.insolation_wh_m2 / 1000.0,
        mass_kg: mass,
        wing_area: area,
        array_area,
        array_rated_w: array_area * inp.cell_efficiency * G_STC,
        altitude_m: inp.altitude.0,
        speed_ms: v,
        cl_cruise: cl,
        l_over_d,
        aero_power_w: aero_w,
        load_w: day_w,
        solar_wh: day.solar_wh,
        load_24h_wh: day.load_wh,
        night_load_w: night_w,
        direct_wh: day.direct_wh,
        surplus_wh: day.surplus_wh,
        discharge_wh: day.discharge_wh,
        margin,
        battery_mass_needed: battery_needed,
        battery_mass_used: battery_used,
        array_mass,
        energy_system_mass: energy_mass,
        mass_budget: ctx.fuel_kg,
        night_endurance_h: night_endurance,
        required_array_area: req_area,
        required_coverage: req_area.map(|a| a / area),
        required_array_rated_w: req_area.map(|a| a * inp.cell_efficiency * G_STC),
        closes,
        seasonal,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> (SolarInputs, SolarContext) {
        let inp = SolarInputs {
            latitude_deg: 35.0,
            day_of_year: 172,
            speed: Qty(20.0),
            payload_power_w: 50.0,
            avionics_power_w: 30.0,
            ..Default::default()
        };
        let ctx = SolarContext {
            w0_kg: 100.0,
            fuel_kg: 30.0,
            wing_area: 35.0,
            cd0: 0.012,
            k1: 0.02,
            k2: 0.0,
            cl_max_clean: 1.5,
        };
        (inp, ctx)
    }

    #[test]
    fn equinox_day_is_twelve_hours_at_any_latitude() {
        // Declination is near zero at day 80/81, so the day length is about 12 h.
        let d = declination_deg(80.5);
        assert!(d.abs() < 1.0);
        assert!((day_length_h(60.0, d) - 12.0).abs() < 0.3);
    }

    #[test]
    fn solstice_day_length_at_35_north() {
        // Duffie and Beckman Example 1.6.1 style check: 35 N at the June solstice, about 14.4 h.
        let n = day_length_h(35.0, declination_deg(172.0));
        assert!((n - 14.4).abs() < 0.2, "{n}");
    }

    #[test]
    fn polar_day_and_night() {
        assert_eq!(day_length_h(80.0, declination_deg(172.0)), 24.0);
        assert_eq!(day_length_h(80.0, declination_deg(355.0)), 0.0);
    }

    #[test]
    fn air_mass_overhead_is_one() {
        assert!((air_mass(0.0) - 1.0).abs() < 0.01);
        assert!((air_mass(60.0) - 2.0).abs() < 0.02);
    }

    #[test]
    fn daily_insolation_is_plausible_at_altitude() {
        let (inp, ctx) = base();
        let r = analyse(&inp, &ctx).unwrap();
        // Clear-sky summer day at 20 km: roughly 10 to 12 kWh/m2 (extraterrestrial is about 11.8).
        assert!(
            r.daily_insolation_kwh_m2 > 8.0 && r.daily_insolation_kwh_m2 < 12.5,
            "{}",
            r.daily_insolation_kwh_m2
        );
        assert!((r.day_length_h - 14.4).abs() < 0.2);
    }

    #[test]
    fn bigger_array_improves_margin_and_closure_agrees_with_required_area() {
        let (mut inp, ctx) = base();
        let r1 = analyse(&inp, &ctx).unwrap();
        inp.cell_coverage = 1.0;
        let r2 = analyse(&inp, &ctx).unwrap();
        assert!(r2.margin >= r1.margin);
        let need = r1.required_array_area.expect("closable at 35 N in June");
        // An array just above the requirement closes; just below does not.
        let mut i = inp.clone();
        i.cell_coverage = (need * 1.02 / ctx.wing_area).min(1.0);
        if need * 1.02 <= ctx.wing_area {
            assert!(analyse(&i, &ctx).unwrap().closes);
        }
        i.cell_coverage = need * 0.9 / ctx.wing_area;
        assert!(!analyse(&i, &ctx).unwrap().closes);
    }

    #[test]
    fn energy_is_conserved_between_solar_and_load() {
        let (inp, ctx) = base();
        let r = analyse(&inp, &ctx).unwrap();
        assert!((r.direct_wh + r.surplus_wh - r.solar_wh).abs() < 1.0e-6 * r.solar_wh);
        assert!((r.direct_wh + r.discharge_wh - r.load_24h_wh).abs() < 1.0e-6 * r.load_24h_wh);
    }

    #[test]
    fn winter_at_high_latitude_does_not_close() {
        let (mut inp, ctx) = base();
        inp.latitude_deg = 60.0;
        inp.day_of_year = 355;
        let r = analyse(&inp, &ctx).unwrap();
        assert!(!r.closes);
    }

    #[test]
    fn slower_night_flight_needs_a_smaller_battery() {
        let (mut inp, ctx) = base();
        // Fast by day, slow (near minimum power speed, about 22 m/s here) at night.
        inp.speed = Qty(35.0);
        let r0 = analyse(&inp, &ctx).unwrap();
        assert_eq!(r0.night_load_w, r0.load_w);
        inp.night_speed = Some(Qty(22.0));
        let r1 = analyse(&inp, &ctx).unwrap();
        assert!(r1.night_load_w < r1.load_w);
        assert_eq!(r1.load_w, r0.load_w);
        assert!(r1.battery_mass_needed < r0.battery_mass_needed);
        assert!(r1.load_24h_wh < r0.load_24h_wh);
        inp.night_speed = Some(Qty(0.0));
        assert!(analyse(&inp, &ctx).is_err());
    }

    #[test]
    fn glide_descent_moves_energy_from_night_to_day() {
        let (mut inp, ctx) = base();
        inp.speed = Qty(25.0);
        let r0 = analyse(&inp, &ctx).unwrap();
        inp.night_descent = Some(Qty(8_000.0));
        let r1 = analyse(&inp, &ctx).unwrap();
        assert!(r1.night_load_w < r0.night_load_w);
        assert!(r1.load_w > r0.load_w);
        assert!(r1.battery_mass_needed < r0.battery_mass_needed);
        // Energy bookkeeping: night drop times night hours equals m g dh over the drive efficiency
        // (unless the load hits the fixed floor).
        let floor = inp.payload_power_w + inp.avionics_power_w;
        let drop_wh = (r0.night_load_w - r1.night_load_w) * r1.night_length_h;
        let expect = 100.0 * G0 * 8_000.0 / 3600.0 / inp.drive_efficiency;
        assert!(r1.night_load_w <= floor + 1e-9 || (drop_wh - expect).abs() < 1e-6 * expect);
        inp.night_descent = Some(Qty(30_000.0));
        assert!(analyse(&inp, &ctx).is_err());
    }

    #[test]
    fn rejects_missing_speed() {
        let (mut inp, ctx) = base();
        inp.speed = Qty(0.0);
        assert!(analyse(&inp, &ctx).is_err());
    }
}
