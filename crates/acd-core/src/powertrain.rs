//! Electric and hybrid powertrain sizing: battery-electric and series or parallel hybrid energy
//! budget over the primary mission (report only).
//!
//! Like [`crate::solar`] and [`crate::balance`] it never changes the constraint diagram, the
//! sizing or the optimizer. From the sized design (takeoff mass, wing loading, installed power,
//! structure and payload mass, drag polar, mission segments) and the `[powertrain]` inputs it
//! re-sizes the aircraft three ways at the same wing loading and takeoff power loading and
//! reports the difference to the baseline fuel design:
//!
//! * all-electric: battery, motor, inverter and cooling replace fuel and engine;
//! * series hybrid: battery plus an engine-generator set feeding one electric drive;
//! * parallel hybrid: the engine drives the propeller and a motor adds shaft power from the
//!   battery.
//!
//! Method
//! * Power required per segment. Level flight with the polar of `[aero]` (the same
//!   `CD = CD0 + K1 CL^2 + K2 CL` plus wave drag that [`crate::mission::fuel_fraction`] uses):
//!   thrust power `P = D V = W V / (L/D)` (Raymer 6th ed. Eq. 20.2), shaft power `P / eta_p`.
//!   Cruise legs use the segment speed and altitude at the current mass; loiter flies the
//!   minimum-power point at sea level (`CL^1.5/CD` maximum, L/D = 0.866 of the maximum for a parabolic
//!   polar, Raymer 6th ed. p. 41), as the propeller loiter of [`crate::mission`] does. Fixed, climb, combat and hover legs have no power model in the
//!   mission table, so their shaft energy is the baseline fuel burned in that leg times the fuel
//!   lower heating value and the baseline engine thermal efficiency (both PLACEHOLDER),
//!   scaled by the ratio of the current mass to the baseline mass at the start of the leg.
//! * Battery. Energy bookkeeping of Raymer Eq. 20.1 (run time `E = m_b E_sb eta_b2s / (1000
//!   P_used)`): the battery mass is the energy drawn from the pack over `E_sb` times the usable
//!   fraction (Raymer Ch. 20.10, Eq. 20.6 to 20.8: battery mass fraction EMF = m_b / m), or the
//!   power-limited mass if that is larger. `eta_b2s` is the product of inverter, motor and
//!   gearbox efficiencies (Raymer: controller about 98 %, motor about 95 %, gearbox about 98 %).
//!   Reserve energy scales like the fuel reserve of [`crate::sizing`] (`fuel_reserve_factor`).
//! * Range and endurance of the all-electric case. Raymer Eq. 20.3 and 20.4 for level flight
//!   at constant mass: `R = 3.6 E_sb eta_b2s eta_p (L/D) (m_b / m) / g` in km with `E_sb` in Wh/kg
//!   and `eta_b2s` etc. as fractions (the 3.6 is the 3600 s/h over 1000 m/km; the book's OCR
//!   is ambiguous about where it sits, so it was checked dimensionally). The same Eq. 20.4 form
//!   is what Hepperle's electric-aircraft range equation reduces to; Hepperle is not in the
//!   project library, so it is not cited for any number. The usable fraction multiplies the
//!   pack energy (Raymer does not include it).
//! * Takeoff mass. The aircraft is re-sized at the baseline wing loading with `W0 = payload +
//!   f_s W0 + m_battery + m_motor + m_inverter + m_cooling + m_engine + m_generator + m_fuel`,
//!   where `f_s` is the baseline empty mass without the engine over `W0` (Raymer Eq. 20.11
//!   sizing logic: batteries take the place of fuel and the rest of the empty mass scales with
//!   `W0`). The mass is iterated to a fixed point. The all-electric aircraft does not get lighter
//!   in flight (Raymer Ch. 20.11: no Breguet integration), the hybrids burn fuel and do.
//! * Takeoff and peak power: the baseline sea-level installed power per unit weight is kept, so
//!   the peak shaft power scales with `W0`; the larger of that and the highest leg power sizes
//!   the electrical machines.
//!
//! Limitations: steady level legs at constant wing loading; no battery thermal model beyond a
//! cooling mass per kW of peak machine loss; no cell-level voltage, current or cycle-life
//! limits; no propulsion-airframe integration gain (distributed propulsion); the hybrid controls
//! are a fixed split of energy (`battery_energy_fraction`) and of peak power
//! (`battery_power_fraction`) with no state of charge model; the airframe drag is not changed by
//! the larger fuselage volume that Raymer warns about. Every default below is a PLACEHOLDER:
//! only the efficiency typical values quoted above come from the project library.

#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x > 0.0)` is deliberate: it also rejects NaN

use crate::atmosphere::{isa, G0};
use crate::constraints::Aero;
use crate::mission::{MissionResult, Segment};
use crate::propulsion::Propulsion;
use crate::stability::{Check, Status};
use crate::units::Mass;
use serde::{Deserialize, Serialize};

const J_PER_WH: f64 = 3600.0;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PowertrainInputs {
    /// Battery pack specific energy, Wh/kg, at pack level (cells plus casing, mounting and
    /// management). Default 143: the certified Pipistrel Velis Electro pack, 20 kWh in 140 kg
    /// (`acd-validation/tests/velis_electro.rs`). Raymer Table 20.1 lists cell-level values (Li-ion
    /// 100 to 265) and calls them "on the high side" (Sec. 20.10, 6th ed.); Solar Impulse 2 reached
    /// 243 at pack level (154 kWh in 633 kg). Enter your own figure for a specific pack.
    pub battery_specific_energy: f64,
    /// End-of-life capacity fraction applied on top of the usable fraction (1.0 = new pack). No
    /// library source gives a figure, so the default is 1.0; use 0.8 to size for an aged pack, the
    /// usual end-of-life definition (not from the book library).
    pub battery_eol_fraction: f64,
    /// Usable fraction of the pack energy (depth of discharge). PLACEHOLDER.
    pub battery_usable_fraction: f64,
    /// Battery pack specific power, W/kg. PLACEHOLDER.
    pub battery_specific_power: f64,
    /// Motor specific power at the shaft, kW/kg. PLACEHOLDER.
    pub motor_specific_power: f64,
    /// Inverter (motor controller) specific power, kW/kg. PLACEHOLDER.
    pub inverter_specific_power: f64,
    /// Generator specific power for the series hybrid, kW/kg. PLACEHOLDER.
    pub generator_specific_power: f64,
    /// Cooling and thermal management mass per kW of machine loss at peak power, kg/kW. PLACEHOLDER.
    pub cooling_mass_per_kw: f64,
    /// Inverter efficiency (Raymer Sec. 20.10: controller about 98 %). PLACEHOLDER.
    pub inverter_efficiency: f64,
    /// Motor efficiency (Raymer Sec. 20.10: about 95 %). PLACEHOLDER.
    pub motor_efficiency: f64,
    /// Gearbox efficiency (Raymer Sec. 20.10: about 98 %). PLACEHOLDER.
    pub gearbox_efficiency: f64,
    /// Generator and rectifier efficiency for the series hybrid. PLACEHOLDER.
    pub generator_efficiency: f64,
    /// Propeller efficiency; none takes `[propulsion] eta` (or its curve) at each leg speed.
    pub propeller_efficiency: Option<f64>,
    /// Engine thermal efficiency, shaft power over fuel energy. PLACEHOLDER.
    pub engine_thermal_efficiency: f64,
    /// Fuel lower heating value, Wh/kg. PLACEHOLDER (about 43 MJ/kg).
    pub fuel_specific_energy: f64,
    /// Share of the mission shaft energy that comes from the battery in the hybrids. PLACEHOLDER.
    pub battery_energy_fraction: f64,
    /// Share of the peak shaft power that the electric machine delivers in the hybrids. PLACEHOLDER.
    pub battery_power_fraction: f64,
    /// Fitted pack mass for the swap (drop-in) case; none uses what is left of the baseline
    /// takeoff mass after payload, structure and machines. Use it to check a known aircraft.
    pub battery_mass: Option<Mass>,
}

impl Default for PowertrainInputs {
    fn default() -> Self {
        PowertrainInputs {
            battery_specific_energy: 143.0,
            battery_eol_fraction: 1.0,
            battery_usable_fraction: 0.90,
            battery_specific_power: 1500.0,
            motor_specific_power: 5.0,
            inverter_specific_power: 10.0,
            generator_specific_power: 5.0,
            cooling_mass_per_kw: 0.10,
            inverter_efficiency: 0.98,
            motor_efficiency: 0.95,
            gearbox_efficiency: 0.98,
            generator_efficiency: 0.93,
            propeller_efficiency: None,
            engine_thermal_efficiency: 0.30,
            fuel_specific_energy: 11_900.0,
            battery_energy_fraction: 0.30,
            battery_power_fraction: 0.30,
            battery_mass: None,
        }
    }
}

impl PowertrainInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[powertrain] {m}"));
        let pos = [
            ("battery_specific_energy", self.battery_specific_energy),
            ("battery_specific_power", self.battery_specific_power),
            ("motor_specific_power", self.motor_specific_power),
            ("inverter_specific_power", self.inverter_specific_power),
            ("generator_specific_power", self.generator_specific_power),
            ("fuel_specific_energy", self.fuel_specific_energy),
        ];
        for (n, v) in pos {
            if !(v > 0.0 && v.is_finite()) {
                return bad(&format!("{n} must be positive"));
            }
        }
        if !(self.cooling_mass_per_kw >= 0.0 && self.cooling_mass_per_kw.is_finite()) {
            return bad("cooling_mass_per_kw must not be negative");
        }
        let eff = [
            (
                "battery_usable_fraction",
                Some(self.battery_usable_fraction),
            ),
            ("battery_eol_fraction", Some(self.battery_eol_fraction)),
            ("inverter_efficiency", Some(self.inverter_efficiency)),
            ("motor_efficiency", Some(self.motor_efficiency)),
            ("gearbox_efficiency", Some(self.gearbox_efficiency)),
            ("generator_efficiency", Some(self.generator_efficiency)),
            ("propeller_efficiency", self.propeller_efficiency),
            (
                "engine_thermal_efficiency",
                Some(self.engine_thermal_efficiency),
            ),
        ];
        for (n, v) in eff {
            if let Some(v) = v {
                if !(v > 0.0 && v <= 1.0) {
                    return bad(&format!("{n} must be in (0, 1]"));
                }
            }
        }
        for (n, v) in [
            ("battery_energy_fraction", self.battery_energy_fraction),
            ("battery_power_fraction", self.battery_power_fraction),
        ] {
            if !(0.0..=1.0).contains(&v) {
                return bad(&format!("{n} must be in [0, 1]"));
            }
        }
        if self
            .battery_mass
            .is_some_and(|m| !(m.0 > 0.0 && m.0.is_finite()))
        {
            return bad("battery_mass must be positive");
        }
        Ok(())
    }

    /// Battery to shaft efficiency of the electric drive (inverter, motor, gearbox).
    fn eta_b2s(&self) -> f64 {
        self.inverter_efficiency * self.motor_efficiency * self.gearbox_efficiency
    }
}

/// What `analyse` needs from the sized design.
pub struct PowertrainContext<'a> {
    pub w0_kg: f64,
    pub empty_kg: f64,
    pub engine_kg: f64,
    pub payload_kg: f64,
    pub fuel_kg: f64,
    /// Takeoff wing loading, N/m2.
    pub ws: f64,
    /// Installed sea-level shaft power, W.
    pub installed_w: f64,
    pub fuel_reserve_factor: f64,
    pub aero: &'a Aero,
    pub propulsion: &'a Propulsion,
    pub segments: &'a [Segment],
    pub baseline: &'a MissionResult,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    Electric,
    SeriesHybrid,
    ParallelHybrid,
}

impl Arch {
    pub fn label(self) -> &'static str {
        match self {
            Arch::Electric => "All-electric",
            Arch::SeriesHybrid => "Series hybrid",
            Arch::ParallelHybrid => "Parallel hybrid",
        }
    }
}

/// Power and energy of one mission segment in the all-electric case.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SegmentPower {
    pub name: String,
    /// Segment time, s; none for fixed and climb legs (energy only).
    pub duration_s: Option<f64>,
    pub l_over_d: Option<f64>,
    /// Propeller shaft power, kW; none without a duration.
    pub shaft_kw: Option<f64>,
    /// Pack output power, kW; none without a duration.
    pub battery_kw: Option<f64>,
    /// Pack energy used, Wh (before reserve).
    pub battery_wh: f64,
}

/// One powertrain architecture, re-sized.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CaseReport {
    pub arch: Arch,
    pub name: String,
    /// The mass iteration reached a fixed point.
    pub converged: bool,
    pub w0_kg: f64,
    /// Change in takeoff mass against the baseline fuel design, kg.
    pub delta_w0_kg: f64,
    pub delta_w0_pct: f64,
    pub battery_kg: f64,
    pub battery_energy_kg: f64,
    pub battery_power_kg: f64,
    pub motor_kg: f64,
    pub inverter_kg: f64,
    pub cooling_kg: f64,
    pub engine_kg: f64,
    pub generator_kg: f64,
    /// Fuel carried including reserve, kg.
    pub fuel_kg: f64,
    /// Airframe, systems and payload mass that is not powertrain, kg.
    pub other_kg: f64,
    pub battery_fraction: f64,
    /// Pack energy carried including reserve, kWh.
    pub battery_kwh: f64,
    /// Pack energy used over the mission before reserve, kWh.
    pub mission_battery_kwh: f64,
    /// Peak propeller shaft power, kW.
    pub peak_shaft_kw: f64,
    /// Peak engine shaft power rating, kW (hybrids).
    pub engine_kw: f64,
    /// Peak electric machine rating, kW.
    pub motor_kw: f64,
    /// Largest average engine power of any leg over the engine rating (hybrids).
    pub engine_load: f64,
}

/// The baseline design carrying a battery in place of fuel and engine at the same takeoff mass.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct DropIn {
    /// Mass left for the battery after payload, structure, machines and cooling, kg.
    pub battery_kg: f64,
    pub battery_fraction: f64,
    pub cruise_speed_ms: f64,
    pub cruise_altitude_m: f64,
    pub l_over_d: f64,
    pub range_km: f64,
    pub cruise_endurance_h: f64,
    /// Longest endurance at the minimum-power speed at sea level, h.
    pub max_endurance_h: f64,
    pub max_endurance_speed_ms: f64,
    pub mission_range_km: f64,
    pub mission_endurance_h: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PowertrainReport {
    pub baseline_w0_kg: f64,
    pub baseline_fuel_kg: f64,
    pub baseline_engine_kg: f64,
    pub baseline_installed_kw: f64,
    /// Structure, systems and growth margin over takeoff mass (everything but payload and engine).
    pub structure_fraction: f64,
    pub cases: Vec<CaseReport>,
    pub segments: Vec<SegmentPower>,
    pub drop_in: Option<DropIn>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl PowertrainReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![(
            "Baseline fuel design".into(),
            format!(
                "takeoff {:.0} kg, fuel {:.0} kg, engine {:.0} kg, installed {:.0} kW",
                self.baseline_w0_kg,
                self.baseline_fuel_kg,
                self.baseline_engine_kg,
                self.baseline_installed_kw
            ),
        )];
        for c in &self.cases {
            let conv = if c.converged { "" } else { " (not converged)" };
            v.push((
                c.name.clone(),
                format!(
                    "takeoff {:.0} kg ({:+.1} %), battery {:.0} kg ({:.0} kWh), motor {:.0} kg, \
                     inverter {:.0} kg, cooling {:.0} kg, engine {:.0} kg, generator {:.0} kg, \
                     fuel {:.0} kg{}",
                    c.w0_kg,
                    c.delta_w0_pct,
                    c.battery_kg,
                    c.battery_kwh,
                    c.motor_kg,
                    c.inverter_kg,
                    c.cooling_kg,
                    c.engine_kg,
                    c.generator_kg,
                    c.fuel_kg,
                    conv
                ),
            ));
        }
        if let Some(d) = &self.drop_in {
            v.push((
                "All-electric swap at baseline mass".into(),
                format!(
                    "battery {:.0} kg ({:.0} % of takeoff), range {:.0} km at {:.0} m/s, \
                     {:.2} h cruise endurance, {:.2} h at minimum power (mission needs {:.0} km, {:.2} h loiter)",
                    d.battery_kg,
                    100.0 * d.battery_fraction,
                    d.range_km,
                    d.cruise_speed_ms,
                    d.cruise_endurance_h,
                    d.max_endurance_h,
                    d.mission_range_km,
                    d.mission_endurance_h
                ),
            ));
        }
        v
    }
}

/// Results of flying the mission once at takeoff mass `w0`.
struct Flight {
    battery_wh: f64,
    /// Fuel burned (no reserve), kg.
    fuel_kg: f64,
    /// Highest average engine shaft power of any leg, W.
    engine_avg_w: f64,
    /// Highest leg shaft power, W.
    peak_leg_w: f64,
    segs: Vec<SegmentPower>,
}

struct Masses {
    battery: f64,
    battery_energy: f64,
    battery_power: f64,
    motor: f64,
    inverter: f64,
    cooling: f64,
    engine: f64,
    generator: f64,
    fuel: f64,
    peak_shaft_w: f64,
    engine_w: f64,
    motor_w: f64,
}

impl Masses {
    fn total(&self) -> f64 {
        self.battery
            + self.motor
            + self.inverter
            + self.cooling
            + self.engine
            + self.generator
            + self.fuel
    }
}

fn eta_prop(inp: &PowertrainInputs, ctx: &PowertrainContext, v: f64) -> f64 {
    inp.propeller_efficiency
        .unwrap_or_else(|| ctx.propulsion.eta_at(v))
}

fn drag_coefficient(aero: &Aero, mach: f64, cl: f64) -> f64 {
    aero.cd0 + aero.k1 * cl * cl + aero.k2 * cl + aero.wave_drag(mach, cl)
}

/// Fly the mission at takeoff mass `w0` and wing area `w0 g / ws`, with the architecture's split.
fn fly(arch: Arch, w0: f64, ctx: &PowertrainContext, inp: &PowertrainInputs) -> Flight {
    let area = w0 * G0 / ctx.ws;
    let w0_base = ctx.w0_kg;
    let lhv_j = inp.fuel_specific_energy * J_PER_WH;
    let (h_e, hybrid) = match arch {
        Arch::Electric => (1.0, false),
        _ => (inp.battery_energy_fraction, true),
    };
    let eta_dc = inp.eta_b2s();
    let mut m = w0;
    let mut beta_base = 1.0;
    let mut out = Flight {
        battery_wh: 0.0,
        fuel_kg: 0.0,
        engine_avg_w: 0.0,
        peak_leg_w: 0.0,
        segs: Vec::new(),
    };
    for (i, s) in ctx.segments.iter().enumerate() {
        let frac_base = ctx.baseline.segments.get(i).map_or(1.0, |r| r.fraction);
        let burn_base = w0_base * beta_base * (1.0 - frac_base);
        let scale = m / (w0_base * beta_base);
        beta_base *= frac_base;
        // (name, duration s, L/D, shaft energy J)
        let (name, dur, ld, e_shaft) = match s {
            Segment::Cruise {
                name,
                range,
                altitude,
                mach,
                speed,
                ..
            } => {
                let a = isa(altitude.0);
                let v = match (mach, speed) {
                    (Some(mm), _) => mm * a.sound_speed,
                    (None, Some(v)) => v.0,
                    _ => 0.0,
                };
                let q = 0.5 * a.density * v * v;
                let cl = m * G0 / (q * area);
                let ld = cl / drag_coefficient(ctx.aero, v / a.sound_speed, cl);
                let e = m * G0 * range.0 / ld / eta_prop(inp, ctx, v);
                (name.clone(), Some(range.0 / v), Some(ld), e)
            }
            Segment::Loiter {
                name, endurance, ..
            } => {
                // Every architecture here turns a propeller, so the longest endurance per unit of
                // energy is at minimum power, `CL^1.5/CD` maximum (Raymer 6th ed. p. 41: L/D is then
                // 0.866 of the maximum), not at best L/D. Setting d(CD/CL^1.5)/dCL = 0 for
                // CD = CD0 + K1 CL^2 + K2 CL gives K1 CL^2 - K2 CL - 3 CD0 = 0.
                let a = isa(0.0);
                let (k1, k2) = (ctx.aero.k1, ctx.aero.k2);
                let cl = (k2 + (k2 * k2 + 12.0 * k1 * ctx.aero.cd0).sqrt()) / (2.0 * k1);
                let v = (2.0 * m * G0 / (a.density * area * cl)).sqrt();
                let ld = cl / drag_coefficient(ctx.aero, v / a.sound_speed, cl);
                let e = m * G0 * v * endurance.0 / ld / eta_prop(inp, ctx, v);
                (name.clone(), Some(endurance.0), Some(ld), e)
            }
            Segment::Fixed { name, .. } | Segment::Climb { name, .. } => (
                name.clone(),
                None,
                None,
                burn_base * lhv_j * inp.engine_thermal_efficiency * scale,
            ),
            Segment::Combat { name, duration, .. } | Segment::Hover { name, duration, .. } => (
                name.clone(),
                Some(duration.0),
                None,
                burn_base * lhv_j * inp.engine_thermal_efficiency * scale,
            ),
        };
        // Split of the shaft energy between the battery and the engine.
        let (e_batt_j, e_eng_shaft_j, e_fuel_j) = match arch {
            Arch::Electric => (e_shaft / eta_dc, 0.0, 0.0),
            Arch::SeriesHybrid => {
                let e_dc = e_shaft / eta_dc;
                let eng = (1.0 - h_e) * e_dc / inp.generator_efficiency;
                (h_e * e_dc, eng, eng / inp.engine_thermal_efficiency)
            }
            Arch::ParallelHybrid => {
                let eng = (1.0 - h_e) * e_shaft / inp.gearbox_efficiency;
                (
                    h_e * e_shaft / eta_dc,
                    eng,
                    eng / inp.engine_thermal_efficiency,
                )
            }
        };
        let fuel = e_fuel_j / lhv_j;
        out.battery_wh += e_batt_j / J_PER_WH;
        out.fuel_kg += fuel;
        if let Some(t) = dur.filter(|t| *t > 0.0) {
            out.peak_leg_w = out.peak_leg_w.max(e_shaft / t);
            out.engine_avg_w = out.engine_avg_w.max(e_eng_shaft_j / t);
        }
        if arch == Arch::Electric {
            out.segs.push(SegmentPower {
                name,
                duration_s: dur,
                l_over_d: ld,
                shaft_kw: dur.filter(|t| *t > 0.0).map(|t| e_shaft / t / 1000.0),
                battery_kw: dur.filter(|t| *t > 0.0).map(|t| e_batt_j / t / 1000.0),
                battery_wh: e_batt_j / J_PER_WH,
            });
        }
        if hybrid {
            m -= fuel;
        }
    }
    out
}

/// Component masses of an architecture for a flight at takeoff mass `w0`.
fn masses(
    arch: Arch,
    w0: f64,
    f: &Flight,
    ctx: &PowertrainContext,
    inp: &PowertrainInputs,
) -> Masses {
    let r = ctx.fuel_reserve_factor;
    let eta_dc = inp.eta_b2s();
    // Peak shaft power: baseline installed power loading kept, or the highest leg power.
    let peak = (ctx.installed_w * w0 / ctx.w0_kg).max(f.peak_leg_w);
    let (h_p, esb) = (inp.battery_power_fraction, inp.battery_specific_energy);
    let (motor_w, engine_w, batt_peak_w, gen_w) = match arch {
        Arch::Electric => (peak, 0.0, peak / eta_dc, 0.0),
        Arch::SeriesHybrid => {
            let p_dc = peak / eta_dc;
            (
                peak,
                (1.0 - h_p) * p_dc / inp.generator_efficiency,
                h_p * p_dc,
                (1.0 - h_p) * p_dc,
            )
        }
        Arch::ParallelHybrid => (
            h_p * peak,
            (1.0 - h_p) * peak / inp.gearbox_efficiency,
            h_p * peak / eta_dc,
            0.0,
        ),
    };
    // Inverter carries the electrical power of the motor.
    let inv_w = motor_w / (inp.motor_efficiency * inp.gearbox_efficiency);
    let loss_kw = inv_w * (1.0 - inp.inverter_efficiency * inp.motor_efficiency) / 1000.0;
    let e_mass = r * f.battery_wh / (esb * inp.battery_usable_fraction * inp.battery_eol_fraction);
    let p_mass = batt_peak_w / inp.battery_specific_power;
    let battery = if f.battery_wh > 0.0 || batt_peak_w > 0.0 {
        e_mass.max(p_mass)
    } else {
        0.0
    };
    // Baseline engine mass per installed watt carries over to the hybrid engines.
    let engine = engine_w * ctx.engine_kg / ctx.installed_w;
    Masses {
        battery,
        battery_energy: e_mass,
        battery_power: p_mass,
        motor: motor_w / 1000.0 / inp.motor_specific_power,
        inverter: inv_w / 1000.0 / inp.inverter_specific_power,
        cooling: loss_kw * inp.cooling_mass_per_kw,
        engine,
        generator: gen_w / 1000.0 / inp.generator_specific_power,
        fuel: r * f.fuel_kg,
        peak_shaft_w: peak,
        engine_w,
        motor_w,
    }
}

fn size_case(arch: Arch, ctx: &PowertrainContext, inp: &PowertrainInputs) -> (CaseReport, Flight) {
    let f_s = (ctx.empty_kg - ctx.engine_kg) / ctx.w0_kg;
    let mut w = ctx.w0_kg;
    let mut converged = false;
    let mut last = None;
    for _ in 0..20_000 {
        let f = fly(arch, w, ctx, inp);
        let mt = masses(arch, w, &f, ctx, inp);
        let w_new = ctx.payload_kg + f_s * w + mt.total();
        let ok = w_new.is_finite() && w_new < 1.0e3 * ctx.w0_kg;
        if !ok {
            last = Some((f, mt, w));
            break;
        }
        let done = (w_new - w).abs() <= 1.0e-10 * w;
        last = Some((f, mt, w_new));
        w = w_new;
        if done {
            converged = true;
            break;
        }
    }
    let (f, mt, w) = last.expect("at least one iteration");
    let w_out = if w.is_finite() { w } else { f64::NAN };
    let eng_load = if mt.engine_w > 0.0 {
        f.engine_avg_w / mt.engine_w
    } else {
        0.0
    };
    let rep = CaseReport {
        arch,
        name: arch.label().into(),
        converged,
        w0_kg: w_out,
        delta_w0_kg: w_out - ctx.w0_kg,
        delta_w0_pct: 100.0 * (w_out / ctx.w0_kg - 1.0),
        battery_kg: mt.battery,
        battery_energy_kg: mt.battery_energy,
        battery_power_kg: mt.battery_power,
        motor_kg: mt.motor,
        inverter_kg: mt.inverter,
        cooling_kg: mt.cooling,
        engine_kg: mt.engine,
        generator_kg: mt.generator,
        fuel_kg: mt.fuel,
        other_kg: ctx.payload_kg + f_s * w_out,
        battery_fraction: mt.battery / w_out,
        battery_kwh: ctx.fuel_reserve_factor * f.battery_wh / 1000.0,
        mission_battery_kwh: f.battery_wh / 1000.0,
        peak_shaft_kw: mt.peak_shaft_w / 1000.0,
        engine_kw: mt.engine_w / 1000.0,
        motor_kw: mt.motor_w / 1000.0,
        engine_load: eng_load,
    };
    (rep, f)
}

/// Range and endurance of the baseline airframe with fuel and engine swapped for a battery.
fn drop_in(ctx: &PowertrainContext, inp: &PowertrainInputs) -> Option<DropIn> {
    let w0 = ctx.w0_kg;
    let eta_dc = inp.eta_b2s();
    let peak = ctx.installed_w;
    let motor = peak / 1000.0 / inp.motor_specific_power;
    let inv_w = peak / (inp.motor_efficiency * inp.gearbox_efficiency);
    let inverter = inv_w / 1000.0 / inp.inverter_specific_power;
    let cooling = inv_w * (1.0 - inp.inverter_efficiency * inp.motor_efficiency) / 1000.0
        * inp.cooling_mass_per_kw;
    let structure = ctx.empty_kg - ctx.engine_kg;
    let battery = inp.battery_mass.map_or(
        w0 - ctx.payload_kg - structure - motor - inverter - cooling,
        |m| m.0,
    );
    let area = w0 * G0 / ctx.ws;
    // Reference cruise: the first cruise leg, else the best L/D speed at sea level.
    let (v, alt) = ctx
        .segments
        .iter()
        .find_map(|s| match s {
            Segment::Cruise {
                altitude,
                mach,
                speed,
                ..
            } => {
                let a = isa(altitude.0);
                let v = match (mach, speed) {
                    (Some(mm), _) => mm * a.sound_speed,
                    (None, Some(v)) => v.0,
                    _ => 0.0,
                };
                Some((v, altitude.0))
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            let a = isa(0.0);
            let cl = (ctx.aero.cd0 / ctx.aero.k1).sqrt();
            ((2.0 * w0 * G0 / (a.density * area * cl)).sqrt(), 0.0)
        });
    let a = isa(alt);
    let cl = w0 * G0 / (0.5 * a.density * v * v * area);
    let ld = cl / drag_coefficient(ctx.aero, v / a.sound_speed, cl);
    let mission_range_km: f64 = ctx
        .segments
        .iter()
        .map(|s| match s {
            Segment::Cruise { range, .. } => range.0 / 1000.0,
            _ => 0.0,
        })
        .sum();
    let mission_endurance_h: f64 = ctx
        .segments
        .iter()
        .map(|s| match s {
            Segment::Loiter { endurance, .. } => endurance.0 / 3600.0,
            _ => 0.0,
        })
        .sum();
    let bf = battery / w0;
    let e_use = inp.battery_specific_energy
        * inp.battery_usable_fraction
        * inp.battery_eol_fraction
        * J_PER_WH;
    let ep = eta_prop(inp, ctx, v);
    // Raymer Eq. 20.4 in SI: R = E_sb eta_b2s eta_p (L/D) (m_b / m) / g.
    let range_m = if bf > 0.0 {
        e_use * eta_dc * ep * ld * bf / G0
    } else {
        0.0
    };
    // Minimum-power flight for the longest endurance (Raymer Eq. 20.3), sea level.
    let s0 = isa(0.0);
    let cl_e = (3.0 * ctx.aero.cd0 / ctx.aero.k1).sqrt();
    let v_e = (2.0 * w0 * G0 / (s0.density * area * cl_e)).sqrt();
    let ld_e = cl_e / drag_coefficient(ctx.aero, v_e / s0.sound_speed, cl_e);
    let ep_e = eta_prop(inp, ctx, v_e);
    let end_s = if bf > 0.0 {
        e_use * eta_dc * ep_e * bf * ld_e / (G0 * v_e)
    } else {
        0.0
    };
    Some(DropIn {
        battery_kg: battery,
        battery_fraction: bf,
        cruise_speed_ms: v,
        cruise_altitude_m: alt,
        l_over_d: ld,
        range_km: range_m / 1000.0,
        cruise_endurance_h: range_m / v / 3600.0,
        max_endurance_h: end_s / 3600.0,
        max_endurance_speed_ms: v_e,
        mission_range_km,
        mission_endurance_h,
    })
}

pub fn analyse(
    inp: &PowertrainInputs,
    ctx: &PowertrainContext,
) -> Result<PowertrainReport, String> {
    inp.check()?;
    if !ctx.propulsion.is_propeller() {
        return Err(
            "[powertrain] needs a propeller project: the electric drive is sized in shaft power"
                .into(),
        );
    }
    if ctx.segments.is_empty() {
        return Err("[powertrain] needs at least one [[mission]] segment".into());
    }
    if !(ctx.w0_kg > 0.0 && ctx.installed_w > 0.0 && ctx.ws > 0.0 && ctx.engine_kg > 0.0) {
        return Err("[powertrain] needs a sized design with a positive engine mass".into());
    }
    let mut notes = Vec::new();
    let mut cases = Vec::new();
    let mut segments = Vec::new();
    for arch in [Arch::Electric, Arch::SeriesHybrid, Arch::ParallelHybrid] {
        let (c, f) = size_case(arch, ctx, inp);
        if arch == Arch::Electric {
            segments = f.segs;
        }
        if !c.converged {
            notes.push(format!(
                "{}: the takeoff mass iteration did not close; the powertrain mass fraction \
                 leaves nothing for payload at this energy density.",
                c.name
            ));
        }
        cases.push(c);
    }
    let di = drop_in(ctx, inp);
    if let Some(d) = &di {
        if d.battery_kg <= 0.0 {
            notes.push(
                "Swap at baseline mass: the structure, machines and payload already exceed the \
                 baseline takeoff mass, so no battery fits."
                    .into(),
            );
        }
    }
    notes.push(
        "Every powertrain number is a PLACEHOLDER; only the Raymer Ch. 20 equations and typical \
         drive efficiencies come from the project library. Hepperle's range equation is not in \
         the library (see the method note)."
            .into(),
    );

    let status = |ok: bool| if ok { Status::Ok } else { Status::Warn };
    let mut checks = Vec::new();
    for c in &cases {
        checks.push(Check {
            name: format!("{} takeoff mass over baseline", c.name),
            value: (c.w0_kg / ctx.w0_kg).min(1.0e3),
            lo: None,
            hi: Some(1.0),
            status: status(c.converged && c.w0_kg <= ctx.w0_kg),
            note: "Re-sized takeoff mass at the baseline wing loading over the fuel design; above 1 the powertrain costs takeoff mass.".into(),
        });
        checks.push(Check {
            name: format!("{} battery mass fraction", c.name),
            value: c.battery_fraction,
            lo: None,
            hi: Some(0.5),
            status: status(c.battery_fraction <= 0.5),
            note: "Battery mass over takeoff mass (Raymer Sec. 20.11 EMF); the 0.5 limit is a PLACEHOLDER for how much of the aircraft can be battery.".into(),
        });
    }
    if let Some(c) = cases.iter().find(|c| c.arch == Arch::SeriesHybrid) {
        checks.push(Check {
            name: "Series hybrid engine load".into(),
            value: c.engine_load,
            lo: None,
            hi: Some(1.0),
            status: status(c.engine_load <= 1.0),
            note: "Highest average engine-generator power of any leg over its rating; above 1 the battery power share is too small for the energy share.".into(),
        });
    }
    if let Some(c) = cases.iter().find(|c| c.arch == Arch::ParallelHybrid) {
        checks.push(Check {
            name: "Parallel hybrid engine load".into(),
            value: c.engine_load,
            lo: None,
            hi: Some(1.0),
            status: status(c.engine_load <= 1.0),
            note: "Highest average engine power of any leg over its rating; above 1 the battery power share is too small for the energy share.".into(),
        });
    }
    if let Some(d) = &di {
        if d.mission_range_km > 0.0 {
            checks.push(Check {
                name: "Swap range over mission cruise range".into(),
                value: d.range_km / d.mission_range_km,
                lo: Some(1.0),
                hi: None,
                status: status(d.range_km >= d.mission_range_km),
                note: "All-electric range at baseline takeoff mass (Raymer Eq. 20.4) over the sum of the cruise legs; below 1 the swap does not fly the mission.".into(),
            });
        }
    }
    Ok(PowertrainReport {
        baseline_w0_kg: ctx.w0_kg,
        baseline_fuel_kg: ctx.fuel_kg,
        baseline_engine_kg: ctx.engine_kg,
        baseline_installed_kw: ctx.installed_w / 1000.0,
        structure_fraction: (ctx.empty_kg - ctx.engine_kg) / ctx.w0_kg,
        cases,
        segments,
        drop_in: di,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::fuel_fraction;
    use crate::units::Qty;

    fn aero() -> Aero {
        Aero {
            cd0: 0.025,
            k1: 0.05,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.7,
            cl_max_landing: 2.0,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        }
    }

    fn segs() -> Vec<Segment> {
        vec![
            Segment::Fixed {
                name: "takeoff".into(),
                fraction: 0.99,
            },
            Segment::Cruise {
                name: "cruise".into(),
                range: Qty(150_000.0),
                altitude: Qty(1000.0),
                mach: None,
                speed: Some(Qty(55.0)),
                sfc: Qty(0.2 / 3600.0),
            },
            Segment::Loiter {
                name: "loiter".into(),
                endurance: Qty(1800.0),
                sfc: Qty(0.2 / 3600.0),
                propeller: None,
            },
        ]
    }

    #[test]
    fn electric_cruise_energy_matches_raymer_eq_20_4() {
        // One cruise leg, no fixed fraction: the pack energy is m g R / ((L/D) eta_p eta_b2s).
        let a = aero();
        let seg = vec![Segment::Cruise {
            name: "c".into(),
            range: Qty(100_000.0),
            altitude: Qty(0.0),
            mach: None,
            speed: Some(Qty(50.0)),
            sfc: Qty(0.2 / 3600.0),
        }];
        let ws = 900.0;
        let base = fuel_fraction(&seg, &a, ws, 1.0);
        let prop = Propulsion::Propeller {
            eta: 0.8,
            lapse: Default::default(),
            eta_curve: Vec::new(),
            engine: None,
        };
        let ctx = PowertrainContext {
            w0_kg: 1000.0,
            empty_kg: 500.0,
            engine_kg: 50.0,
            payload_kg: 200.0,
            fuel_kg: 100.0,
            ws,
            installed_w: 100_000.0,
            fuel_reserve_factor: 1.0,
            aero: &a,
            propulsion: &prop,
            segments: &seg,
            baseline: &base,
        };
        let inp = PowertrainInputs::default();
        let f = fly(Arch::Electric, 1000.0, &ctx, &inp);
        let q = 0.5 * 1.225 * 50.0 * 50.0;
        let cl = 1000.0 * G0 / (q * (1000.0 * G0 / ws));
        let ld = cl / (a.cd0 + a.k1 * cl * cl);
        let expect = 1000.0 * G0 * 100_000.0 / ld / (0.8 * inp.eta_b2s()) / 3600.0;
        assert!((f.battery_wh - expect).abs() / expect < 1e-3);
    }

    #[test]
    fn electric_loiter_flies_minimum_power_not_best_ld() {
        // Hand calculation, CD0 = 0.025, K1 = 0.05, K2 = 0 (Raymer 6th ed. p. 41):
        // best L/D: CL = sqrt(CD0/K1) = 0.7071, (L/D)max = 0.5/sqrt(CD0 K1) = 14.142;
        // minimum power: CL = sqrt(3 CD0/K1) = 1.2247, CD = 0.025 + 0.05 * 1.5 = 0.1, L/D = 12.247 = 0.866 (L/D)max.
        // Power W V / (L/D) with V ~ 1/sqrt(CL) is 0.877 of the best-L/D value.
        let a = aero();
        let seg = vec![Segment::Loiter {
            name: "l".into(),
            endurance: Qty(3600.0),
            sfc: Qty(0.2 / 3600.0),
            propeller: Some(true),
        }];
        let ws = 900.0;
        let base = fuel_fraction(&seg, &a, ws, 1.0);
        let prop = Propulsion::Propeller {
            eta: 0.8,
            lapse: Default::default(),
            eta_curve: Vec::new(),
            engine: None,
        };
        let ctx = PowertrainContext {
            w0_kg: 1000.0,
            empty_kg: 500.0,
            engine_kg: 50.0,
            payload_kg: 200.0,
            fuel_kg: 100.0,
            ws,
            installed_w: 100_000.0,
            fuel_reserve_factor: 1.0,
            aero: &a,
            propulsion: &prop,
            segments: &seg,
            baseline: &base,
        };
        let inp = PowertrainInputs::default();
        let f = fly(Arch::Electric, 1000.0, &ctx, &inp);
        let area = 1000.0 * G0 / ws;
        let v = (2.0 * 1000.0 * G0 / (1.225 * area * 1.224_744_871)).sqrt();
        let expect = 1000.0 * G0 * v * 3600.0 / 12.247_448_71 / (0.8 * inp.eta_b2s()) / 3600.0;
        assert!(
            (f.battery_wh - expect).abs() / expect < 2e-3,
            "{} vs {expect}",
            f.battery_wh
        );
        let best_ld = {
            let cl: f64 = std::f64::consts::FRAC_1_SQRT_2;
            let v = (2.0 * 1000.0 * G0 / (1.225 * area * cl)).sqrt();
            1000.0 * G0 * v / 14.142_135_62 / (0.8 * inp.eta_b2s())
        };
        assert!((f.battery_wh / best_ld - 0.877).abs() < 0.005);
    }

    #[test]
    fn electric_case_closes_and_hybrid_burns_less_fuel_than_baseline_share() {
        let a = aero();
        let seg = segs();
        let ws = 900.0;
        let base = fuel_fraction(&seg, &a, ws, 1.0);
        let prop = Propulsion::Propeller {
            eta: 0.8,
            lapse: Default::default(),
            eta_curve: Vec::new(),
            engine: None,
        };
        let w0 = 1000.0;
        let ctx = PowertrainContext {
            w0_kg: w0,
            empty_kg: 550.0,
            engine_kg: 60.0,
            payload_kg: 200.0,
            fuel_kg: base.fuel_fraction * w0,
            ws,
            installed_w: 120_000.0,
            fuel_reserve_factor: 1.0,
            aero: &a,
            propulsion: &prop,
            segments: &seg,
            baseline: &base,
        };
        // This toy mission only closes with a cell-level 250 Wh/kg pack (the default is 143).
        let inputs = PowertrainInputs {
            battery_specific_energy: 250.0,
            ..PowertrainInputs::default()
        };
        let r = analyse(&inputs, &ctx).unwrap();
        let e = &r.cases[0];
        assert!(e.converged && e.w0_kg > 0.0);
        // Electric aircraft is heavier than the fuel design (batteries hold far less energy).
        assert!(e.w0_kg > w0);
        // Mass identity at the fixed point.
        let sum = ctx.payload_kg
            + r.structure_fraction * e.w0_kg
            + e.battery_kg
            + e.motor_kg
            + e.inverter_kg
            + e.cooling_kg
            + e.engine_kg
            + e.generator_kg
            + e.fuel_kg;
        assert!((sum - e.w0_kg).abs() < 1e-6 * e.w0_kg);
        // Hybrids sit between the baseline and the all-electric aircraft in takeoff mass.
        let s = &r.cases[1];
        let p = &r.cases[2];
        assert!(s.w0_kg < e.w0_kg && p.w0_kg < e.w0_kg);
        assert!(s.fuel_kg > 0.0 && p.fuel_kg > 0.0 && s.battery_kg > 0.0);
        // More battery share means less fuel.
        let more = PowertrainInputs {
            battery_energy_fraction: 0.6,
            ..inputs.clone()
        };
        let r2 = analyse(&more, &ctx).unwrap();
        assert!(r2.cases[2].fuel_kg < p.fuel_kg);
        assert!(r.drop_in.as_ref().unwrap().range_km >= 0.0);
    }

    #[test]
    fn rejects_bad_inputs() {
        let bad = PowertrainInputs {
            battery_usable_fraction: 1.5,
            ..PowertrainInputs::default()
        };
        assert!(bad.check().is_err());
        let bad = PowertrainInputs {
            battery_energy_fraction: -0.1,
            ..PowertrainInputs::default()
        };
        assert!(bad.check().is_err());
    }
}
