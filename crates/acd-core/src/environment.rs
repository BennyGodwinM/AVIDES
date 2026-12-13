//! First-look community noise and emissions (report only).
//!
//! Everything here is a screening estimate for conceptual design. Nothing feeds back into sizing.
//!
//! Sources (public formulae, implemented here from the published equations, no code copied):
//! - CO2 factors: 3.16 kg CO2 per kg Jet A/Jet A-1 (ICAO Carbon Emissions Calculator methodology
//!   and the EU ETS/ICAO value 3.16), 3.10 kg CO2 per kg avgas (approximate, 100LL carbon content);
//!   electric energy uses a user grid intensity in kg CO2 per kWh (default 0.4, a world-average order).
//! - LTO cycle: ICAO Annex 16 Vol. II reference landing and take-off cycle, times in mode 0.7 min
//!   take-off (100 % thrust), 2.2 min climb-out (85 %), 4.0 min approach (30 %), 26 min taxi/idle (7 %).
//!   The NOx emission indices by engine class are typical order-of-magnitude values in the range
//!   seen in the ICAO Aircraft Engine Emissions Databank; they are assumptions you can override.
//! - Jet noise: Lighthill (1952), acoustic power `W = K rho V^8 A / c^5` (eighth-power law), which
//!   for a jet with `T = rho A V^2` becomes `W = K T V M^5`; above M = 1 the power law relaxes to
//!   `M^3` (Ffowcs Williams 1963), made continuous at M = 1. Peak frequency from a Strouhal number of 0.2.
//! - Spherical spreading `Lp = Lw - 10 log10(4 pi r^2) + DI`, inverse square (6 dB per doubling).
//! - Atmospheric absorption: ISO 9613-1 pure-tone attenuation coefficient (oxygen and nitrogen relaxation).
//! - A-weighting: IEC 61672-1 analytic response.
//! - Propeller noise: an empirical scaling anchored to a calibration level (see [`PropNoiseInputs`]).
//!   The exponents are from commonly cited Hamilton Standard style trends and were NOT checked against a
//!   primary source; treat the result as +/- 6 dB at best.
//! - EPNL: not computed. A rule-of-thumb offset over the maximum A-weighted level is given and labelled.

use crate::atmosphere::isa;
use crate::mission::Segment;
use crate::propulsion::Propulsion;
use serde::{Deserialize, Serialize};

pub const CO2_PER_KG_JET: f64 = 3.16;
pub const CO2_PER_KG_AVGAS: f64 = 3.10;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FuelType {
    #[default]
    JetA,
    Avgas,
    Electric,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EngineClass {
    #[default]
    TurbofanLarge,
    TurbofanSmall,
    Turbojet,
    Turboprop,
}

impl EngineClass {
    /// NOx emission index (g per kg fuel) at take-off, climb-out, approach, idle. Typical values, assumptions.
    pub fn nox_ei(self) -> [f64; 4] {
        match self {
            EngineClass::TurbofanLarge => [35.0, 27.0, 11.0, 4.5],
            EngineClass::TurbofanSmall => [20.0, 16.0, 8.0, 4.0],
            EngineClass::Turbojet => [9.0, 7.5, 5.0, 3.0],
            EngineClass::Turboprop => [12.0, 10.0, 6.0, 3.5],
        }
    }
}

/// ICAO reference LTO cycle: (mode, minutes, fraction of take-off fuel flow).
pub const LTO_CYCLE: [(&str, f64, f64); 4] = [
    ("take-off", 0.7, 1.0),
    ("climb-out", 2.2, 0.85),
    ("approach", 4.0, 0.30),
    ("taxi/idle", 26.0, 0.07),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PropNoiseInputs {
    pub diameter_m: f64,
    pub rpm: f64,
    #[serde(default = "two")]
    pub blades: f64,
    /// Calibration level (dBA at 300 m, 150 kW, 1.9 m, tip Mach 0.7, 2 blades). An assumption.
    #[serde(default = "d_ref")]
    pub ref_dba_300m: f64,
}
fn two() -> f64 {
    2.0
}
fn d_ref() -> f64 {
    70.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentInputs {
    #[serde(default)]
    pub fuel: FuelType,
    /// kg CO2 per kWh for electric energy.
    #[serde(default = "d_grid")]
    pub grid_kg_co2_per_kwh: f64,
    /// Battery energy used by the mission (kWh); required for `fuel = "electric"`.
    #[serde(default)]
    pub energy_kwh: Option<f64>,
    #[serde(default = "one_u")]
    pub engines: u32,
    #[serde(default)]
    pub engine_class: EngineClass,
    /// Take-off specific fuel consumption in mg/(N s) for the LTO fuel flow (default 11, turbofan order).
    #[serde(default = "d_sfc")]
    pub takeoff_sfc_mg_per_ns: f64,
    /// Override of the NOx emission indices (g/kg) for take-off, climb-out, approach, idle.
    #[serde(default)]
    pub nox_ei: Option<[f64; 4]>,
    #[serde(default = "d_obs")]
    pub observer_distance_m: f64,
    #[serde(default = "d_temp")]
    pub temperature_c: f64,
    #[serde(default = "d_rh")]
    pub rel_humidity_pct: f64,
    /// Jet exit velocity (m/s) for the jet noise estimate.
    #[serde(default = "d_vj")]
    pub jet_velocity_ms: f64,
    /// Lighthill efficiency constant K.
    #[serde(default = "d_k")]
    pub jet_k: f64,
    /// Directivity index toward the observer (dB), 3 dB is a typical rear-quadrant peak.
    #[serde(default = "d_di")]
    pub directivity_db: f64,
    #[serde(default)]
    pub propeller: Option<PropNoiseInputs>,
}
fn d_grid() -> f64 {
    0.4
}
fn one_u() -> u32 {
    1
}
fn d_sfc() -> f64 {
    11.0
}
fn d_obs() -> f64 {
    300.0
}
fn d_temp() -> f64 {
    15.0
}
fn d_rh() -> f64 {
    70.0
}
fn d_vj() -> f64 {
    350.0
}
fn d_k() -> f64 {
    1.0e-4
}
fn d_di() -> f64 {
    3.0
}

impl Default for EnvironmentInputs {
    fn default() -> Self {
        toml::from_str("").expect("defaults")
    }
}

impl EnvironmentInputs {
    pub fn validate(&self) -> Result<(), String> {
        let pos = |v: f64, n: &str| {
            if v.is_finite() && v > 0.0 {
                Ok(())
            } else {
                Err(format!("[environment] {n} must be positive"))
            }
        };
        pos(self.observer_distance_m, "observer_distance_m")?;
        pos(self.jet_velocity_ms, "jet_velocity_ms")?;
        pos(self.takeoff_sfc_mg_per_ns, "takeoff_sfc_mg_per_ns")?;
        pos(self.jet_k, "jet_k")?;
        if self.engines == 0 {
            return Err("[environment] engines must be at least 1".into());
        }
        if !(0.0..=100.0).contains(&self.rel_humidity_pct) {
            return Err("[environment] rel_humidity_pct must be 0 to 100".into());
        }
        if self.grid_kg_co2_per_kwh < 0.0 {
            return Err("[environment] grid_kg_co2_per_kwh must not be negative".into());
        }
        if let Some(p) = &self.propeller {
            pos(p.diameter_m, "propeller.diameter_m")?;
            pos(p.rpm, "propeller.rpm")?;
            pos(p.blades, "propeller.blades")?;
        }
        Ok(())
    }
}

/// ISO 9613-1 pure-tone atmospheric attenuation coefficient in dB/m.
pub fn absorption_db_per_m(freq_hz: f64, temp_c: f64, rh_pct: f64, pressure_pa: f64) -> f64 {
    let t = temp_c + 273.15;
    let (t0, t01, pr) = (293.15, 273.16, 101_325.0);
    let c = -6.8346 * (t01 / t).powf(1.261) + 4.6151;
    let psat_over_pr = 10f64.powf(c);
    let h = rh_pct * psat_over_pr / (pressure_pa / pr);
    let pp = pressure_pa / pr;
    let tr = t / t0;
    let fro = pp * (24.0 + 4.04e4 * h * (0.02 + h) / (0.391 + h));
    let frn = pp * tr.powf(-0.5) * (9.0 + 280.0 * h * (-4.170 * (tr.powf(-1.0 / 3.0) - 1.0)).exp());
    let f2 = freq_hz * freq_hz;
    8.686
        * f2
        * (1.84e-11 / pp * tr.sqrt()
            + tr.powf(-2.5)
                * (0.01275 * (-2239.1 / t).exp() / (fro + f2 / fro)
                    + 0.1068 * (-3352.0 / t).exp() / (frn + f2 / frn)))
}

/// A-weighting in dB (IEC 61672-1 analytic form).
pub fn a_weighting_db(f: f64) -> f64 {
    let f2 = f * f;
    let ra = 12194.0f64.powi(2) * f2 * f2
        / ((f2 + 20.6f64.powi(2))
            * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
            * (f2 + 12194.0f64.powi(2)));
    20.0 * ra.log10() + 2.0
}

/// Sound pressure level at `r` from a source of power level `lw` (free field, spherical spreading).
pub fn spl_at(lw: f64, r: f64, directivity_db: f64) -> f64 {
    lw - 10.0 * (4.0 * std::f64::consts::PI * r * r).log10() + directivity_db
}

pub fn power_level(w: f64) -> f64 {
    10.0 * (w / 1e-12).log10()
}

#[derive(Clone, Debug, Serialize)]
pub struct Emissions {
    pub fuel_burned_kg: f64,
    pub co2_kg: f64,
    pub range_m: f64,
    pub payload_kg: f64,
    pub fuel_kg_per_km: f64,
    /// kg fuel per tonne payload per km (None when no payload or range).
    pub fuel_kg_per_tonne_km: Option<f64>,
    pub co2_kg_per_tonne_km: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LtoMode {
    pub mode: String,
    pub minutes: f64,
    pub fuel_flow_kg_s: f64,
    pub fuel_kg: f64,
    pub ei_nox_g_per_kg: f64,
    pub nox_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct JetNoise {
    pub exit_mach: f64,
    pub power_w: f64,
    pub power_level_db: f64,
    pub peak_freq_hz: f64,
    pub absorption_db: f64,
    pub spl_db: f64,
    pub dba: f64,
    /// Rule of thumb: EPNL about 13 dB above the maximum dBA. Indicative only.
    pub epnl_indicative: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PropNoise {
    pub tip_mach: f64,
    pub dba: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct EnvironmentReport {
    pub emissions: Emissions,
    pub lto: Vec<LtoMode>,
    pub lto_nox_kg: f64,
    pub jet_noise: Option<JetNoise>,
    pub prop_noise: Option<PropNoise>,
    pub notes: Vec<String>,
}

/// Inputs from the sizing result. `installed` is sea-level static thrust (N) or power (W), all engines.
pub struct DesignFacts<'a> {
    pub mission: &'a [Segment],
    pub w0_kg: f64,
    pub payload_kg: f64,
    /// Fraction of takeoff weight left after the mission (before reserves).
    pub end_fraction: f64,
    pub installed: f64,
    pub propulsion: &'a Propulsion,
}

pub fn evaluate(inp: &EnvironmentInputs, d: &DesignFacts) -> Result<EnvironmentReport, String> {
    inp.validate()?;
    let mut notes = vec![
        "Screening estimates for conceptual design, not certification-grade; noise levels are indicative (+/- 5 to 10 dB).".to_string(),
    ];
    let range: f64 = d
        .mission
        .iter()
        .map(|s| match s {
            Segment::Cruise { range, .. } => range.0,
            _ => 0.0,
        })
        .sum();
    let burned = d.w0_kg * (1.0 - d.end_fraction);
    let co2 = match inp.fuel {
        FuelType::JetA => burned * CO2_PER_KG_JET,
        FuelType::Avgas => burned * CO2_PER_KG_AVGAS,
        FuelType::Electric => {
            let e = inp
                .energy_kwh
                .ok_or("[environment] fuel = \"electric\" needs energy_kwh")?;
            e * inp.grid_kg_co2_per_kwh
        }
    };
    let burned = if inp.fuel == FuelType::Electric {
        0.0
    } else {
        burned
    };
    let tkm = d.payload_kg / 1000.0 * range / 1000.0;
    let per = |x: f64| if tkm > 0.0 { Some(x / tkm) } else { None };
    let emissions = Emissions {
        fuel_burned_kg: burned,
        co2_kg: co2,
        range_m: range,
        payload_kg: d.payload_kg,
        fuel_kg_per_km: if range > 0.0 {
            burned / (range / 1000.0)
        } else {
            0.0
        },
        fuel_kg_per_tonne_km: per(burned),
        co2_kg_per_tonne_km: per(co2),
    };

    let is_prop = d.propulsion.is_propeller();
    let per_engine = d.installed / inp.engines as f64;
    // LTO NOx: only meaningful for gas turbines; thrust-based sizing gives the rated thrust directly.
    let mut lto = Vec::new();
    let mut lto_nox = 0.0;
    if inp.fuel != FuelType::Electric && !is_prop {
        let ei = inp.nox_ei.unwrap_or_else(|| inp.engine_class.nox_ei());
        let ff_to = per_engine * inp.takeoff_sfc_mg_per_ns * 1e-6; // kg/s per engine
        for (i, (mode, min, frac)) in LTO_CYCLE.iter().enumerate() {
            let ff = ff_to * frac;
            let fuel = ff * min * 60.0 * inp.engines as f64;
            let nox = fuel * ei[i] / 1000.0;
            lto_nox += nox;
            lto.push(LtoMode {
                mode: mode.to_string(),
                minutes: *min,
                fuel_flow_kg_s: ff,
                fuel_kg: fuel,
                ei_nox_g_per_kg: ei[i],
                nox_kg: nox,
            });
        }
        notes.push("LTO NOx uses the ICAO reference cycle with typical class emission indices (assumptions); use the engine's databank values when known.".into());
    } else if is_prop {
        notes.push("LTO NOx skipped: propeller sizing (power-based); piston engines are not in the ICAO databank.".into());
    }

    let a = isa(0.0);
    let mut jet_noise = None;
    let mut prop_noise = None;
    if !is_prop && inp.fuel != FuelType::Electric {
        let vj = inp.jet_velocity_ms;
        let m = vj / a.sound_speed;
        let eta = if m <= 1.0 {
            inp.jet_k * m.powi(5)
        } else {
            inp.jet_k * m.powi(3)
        };
        let w = eta * d.installed * vj;
        let lw = power_level(w);
        // Nozzle area from T = rho A V^2 (cold-jet approximation) for the Strouhal frequency.
        let area = per_engine / (a.density * vj * vj);
        let dj = (4.0 * area / std::f64::consts::PI).sqrt();
        let f = 0.2 * vj / dj;
        let r = inp.observer_distance_m;
        let alpha = absorption_db_per_m(f, inp.temperature_c, inp.rel_humidity_pct, a.pressure);
        let spl = spl_at(lw, r, inp.directivity_db) - alpha * r;
        let dba = spl + a_weighting_db(f);
        jet_noise = Some(JetNoise {
            exit_mach: m,
            power_w: w,
            power_level_db: lw,
            peak_freq_hz: f,
            absorption_db: alpha * r,
            spl_db: spl,
            dba,
            epnl_indicative: dba + 13.0,
        });
        notes.push("Jet noise: Lighthill power law with all engines as one point source; ignores fan, core, installation and shielding.".into());
    }
    if is_prop {
        if let Some(p) = &inp.propeller {
            let kw = per_engine / 1000.0;
            let v_tip = std::f64::consts::PI * p.diameter_m * p.rpm / 60.0;
            let mt = v_tip / a.sound_speed;
            let r = inp.observer_distance_m;
            let mut l = p.ref_dba_300m + 15.3 * (kw / 150.0).log10()
                - 20.0 * (p.diameter_m / 1.9).log10()
                + 38.5 * (mt - 0.7)
                - 3.0 * (p.blades - 2.0)
                - 20.0 * (r / 300.0).log10()
                + 10.0 * (inp.engines as f64).log10();
            let f = 3.0 * p.blades * p.rpm / 60.0;
            l -= absorption_db_per_m(f, inp.temperature_c, inp.rel_humidity_pct, a.pressure)
                * (r - 300.0);
            prop_noise = Some(PropNoise {
                tip_mach: mt,
                dba: l,
            });
            notes.push("Propeller noise: empirical scaling anchored to an assumed calibration level; unverified exponents.".into());
        } else {
            notes.push(
                "Propeller noise skipped: add [environment.propeller] (diameter_m, rpm).".into(),
            );
        }
    }
    Ok(EnvironmentReport {
        emissions,
        lto,
        lto_nox_kg: lto_nox,
        jet_noise,
        prop_noise,
        notes,
    })
}

impl EnvironmentReport {
    pub fn format(&self) -> String {
        let mut s = String::new();
        let e = &self.emissions;
        s += &format!(
            "Emissions (mission)\n  fuel burned      {:.1} kg\n  CO2              {:.1} kg\n  range            {:.0} km\n  fuel per km      {:.3} kg/km\n",
            e.fuel_burned_kg, e.co2_kg, e.range_m / 1000.0, e.fuel_kg_per_km
        );
        if let (Some(f), Some(c)) = (e.fuel_kg_per_tonne_km, e.co2_kg_per_tonne_km) {
            s += &format!(
                "  fuel per t-km    {f:.4} kg/(t km)\n  CO2 per t-km     {c:.4} kg/(t km)\n"
            );
        }
        if !self.lto.is_empty() {
            s += "LTO NOx (ICAO reference cycle, indicative)\n";
            for m in &self.lto {
                s += &format!(
                    "  {:<10} {:>5.1} min  fuel {:>7.1} kg  EI {:>5.1} g/kg  NOx {:>6.2} kg\n",
                    m.mode, m.minutes, m.fuel_kg, m.ei_nox_g_per_kg, m.nox_kg
                );
            }
            s += &format!("  total NOx        {:.2} kg\n", self.lto_nox_kg);
        }
        if let Some(j) = &self.jet_noise {
            s += &format!(
                "Jet noise (indicative)\n  exit Mach {:.2}, acoustic power {:.0} W ({:.1} dB re 1 pW)\n  peak {:.0} Hz, absorption {:.1} dB\n  SPL {:.1} dB, {:.1} dBA, EPNL ~{:.0} EPNdB (rule of thumb: LAmax + 13)\n",
                j.exit_mach, j.power_w, j.power_level_db, j.peak_freq_hz, j.absorption_db, j.spl_db, j.dba, j.epnl_indicative
            );
        }
        if let Some(p) = &self.prop_noise {
            s += &format!(
                "Propeller noise (indicative)\n  tip Mach {:.2}, {:.1} dBA\n",
                p.tip_mach, p.dba
            );
        }
        for n in &self.notes {
            s += &format!("note: {n}\n");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_square_6db_per_doubling() {
        let a = spl_at(120.0, 100.0, 0.0);
        let b = spl_at(120.0, 200.0, 0.0);
        assert!((a - b - 6.0206).abs() < 1e-3);
    }

    #[test]
    fn iso9613_1khz_20c_70pct() {
        let a = absorption_db_per_m(1000.0, 20.0, 70.0, 101_325.0) * 1000.0;
        assert!((3.5..6.5).contains(&a), "{a}");
    }

    #[test]
    fn absorption_rises_with_frequency() {
        let lo = absorption_db_per_m(500.0, 15.0, 70.0, 101_325.0);
        let hi = absorption_db_per_m(4000.0, 15.0, 70.0, 101_325.0);
        assert!(hi > 10.0 * lo);
    }

    #[test]
    fn a_weighting_is_zero_at_1khz() {
        assert!(a_weighting_db(1000.0).abs() < 0.1);
        assert!((a_weighting_db(100.0) + 19.1).abs() < 0.3);
    }

    fn facts<'a>(m: &'a [Segment], p: &'a Propulsion) -> DesignFacts<'a> {
        DesignFacts {
            mission: m,
            w0_kg: 50_000.0,
            payload_kg: 10_000.0,
            end_fraction: 0.8,
            installed: 200_000.0,
            propulsion: p,
        }
    }

    #[test]
    fn co2_factor_and_per_tonne_km() {
        let m = vec![Segment::Cruise {
            name: "c".into(),
            range: crate::units::Qty(1_000_000.0),
            altitude: crate::units::Qty(10_000.0),
            mach: Some(0.8),
            speed: None,
            sfc: crate::units::Qty(1e-4),
        }];
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
        };
        let r = evaluate(&EnvironmentInputs::default(), &facts(&m, &p)).unwrap();
        assert!((r.emissions.fuel_burned_kg - 10_000.0).abs() < 1e-6);
        assert!((r.emissions.co2_kg - 31_600.0).abs() < 1e-6);
        // 10 t payload over 1000 km = 10 t-km thousand
        assert!((r.emissions.fuel_kg_per_tonne_km.unwrap() - 1.0).abs() < 1e-9);
        assert!(r.lto_nox_kg > 0.0 && r.jet_noise.is_some());
    }

    #[test]
    fn jet_noise_eighth_power() {
        // Subsonic: doubling exit velocity at fixed thrust raises power by 2^6 (T V M^5 ~ V^6): 18 dB.
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
        };
        let m: Vec<Segment> = vec![];
        let a = EnvironmentInputs {
            jet_velocity_ms: 150.0,
            ..Default::default()
        };
        let b = EnvironmentInputs {
            jet_velocity_ms: 300.0,
            ..a.clone()
        };
        let la = evaluate(&a, &facts(&m, &p))
            .unwrap()
            .jet_noise
            .unwrap()
            .power_level_db;
        let lb = evaluate(&b, &facts(&m, &p))
            .unwrap()
            .jet_noise
            .unwrap()
            .power_level_db;
        assert!((lb - la - 18.06).abs() < 0.01);
    }

    #[test]
    fn electric_needs_energy() {
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
        };
        let m: Vec<Segment> = vec![];
        let mut a = EnvironmentInputs {
            fuel: FuelType::Electric,
            ..Default::default()
        };
        assert!(evaluate(&a, &facts(&m, &p)).is_err());
        a.energy_kwh = Some(100.0);
        let r = evaluate(&a, &facts(&m, &p)).unwrap();
        assert!((r.emissions.co2_kg - 40.0).abs() < 1e-9);
    }
}
