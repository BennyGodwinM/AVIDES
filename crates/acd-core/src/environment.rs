//! First-look community noise and emissions (report only).
//!
//! Everything here is a screening estimate for conceptual design. Nothing feeds back into sizing.
//! Every formula below carries the source it was checked against; anything that could not be
//! checked against a source is not implemented and is a user input instead (see the list at the end).
//!
//! Verified sources:
//! - CO2 per kg Jet A/Jet A-1: 3.16 kg/kg (ICAO Carbon Emissions Calculator methodology, the EU ETS
//!   value). Cross-check: US EIA gives 9.75 kg CO2 per US gallon of jet fuel
//!   (<https://www.eia.gov/environment/emissions/co2_vol_mass.php>), i.e. 3.16 kg/kg at 3.085 kg/gal.
//! - LTO cycle: ICAO Annex 16 Vol. II reference cycle as printed in 40 CFR 1031.140(e) (identical to
//!   14 CFR 34.60): turbojet/turbofan take-off 100 % rated output 0.7 min, climb 85 % 2.2 min,
//!   approach 30 % 4.0 min, taxi/ground idle 7 % 26.0 min; turboprop take-off 100 % 0.5 min, climb
//!   90 % 2.5 min, approach 30 % 4.5 min, taxi/idle 7 % 26.0 min. LTO NOx = sum over modes of
//!   fuel flow x time x NOx emission index x engines, with fuel flows and indices from the ICAO
//!   Aircraft Engine Emissions Databank (user input, see [`EnvironmentInputs::lto_fuel_flow_kg_s`]).
//! - Jet noise: Lighthill (1952) eighth-power law `W = K rho_j V^8 A / a0^5`, subsonic, with the
//!   constant `K = 3e-5` from von Glahn, NASA TM X-68059 (1972), "Correlation of Total Sound Power
//!   and Peak Sideline OASPL from Jet Exhausts" (4e-5 also appears in the data; both are user
//!   overridable). NASA CR-857 (Ollerhead, 1967) confirms the eighth-power law at low exit Mach number
//!   and that Ffowcs Williams' supersonic result replaces it with a cube law and a much lower
//!   efficiency. The supersonic transition curve could not be recovered from the legible parts of
//!   those reports, so it is NOT implemented: for exit Mach above 1 no jet noise is reported.
//!   The peak frequency uses a Strouhal number `St = f D / V = 0.2` (Yamamoto and Arndt, AIAA J.
//!   17(5), 1979, "Peak Strouhal frequency of subsonic jet noise as a function of Reynolds number").
//! - Spherical spreading: `Lp = Lw + DI - 10 log10(4 pi r^2)` (ISO 9613-2:1996 clause 7.1 geometrical
//!   divergence `A_div = 20 lg(r/1 m) + 11`).
//! - Atmospheric absorption: ISO 9613-1:1993 Eqs. 3 to 5 (pure-tone attenuation coefficient). Checked
//!   against the ISO 9613-2:1996 Table 2 coefficients (computed from ISO 9613-1).
//! - A-weighting: IEC 61672-1:2013 Eq. E.6 with `A1000 = -2.0 dB`, and Table 3 nominal values.
//!
//! Removed because no source could be found or the quantity was an unverified assumption:
//! - Propeller noise (tip-Mach scaling, 70 dBA anchor, exponents): not implemented. Detailed propeller
//!   acoustics belongs to the `acd-prop` work (branches `claude/prop-broadband`, `claude/prop-cert`).
//! - EPNL = LAmax + 13 rule of thumb: no source found; EPNL is not reported. Use FAR 36 / ICAO Annex 16
//!   Vol. I procedures with measured or modelled spectra.
//! - Class-typical NOx emission indices and the take-off SFC based fuel flows: replaced by
//!   user-supplied ICAO databank values. Also the 3.10 kg/kg avgas CO2 factor (user input now) and the
//!   default 3 dB directivity (default 0 dB now).

use crate::atmosphere::isa;
use crate::mission::Segment;
use crate::propulsion::Propulsion;
use serde::{Deserialize, Serialize};

pub const CO2_PER_KG_JET: f64 = 3.16;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FuelType {
    #[default]
    JetA,
    /// Needs `co2_kg_per_kg_fuel` (EIA gives 8.31 kg CO2 per US gallon; the per-kg value depends on density).
    Avgas,
    Electric,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EngineClass {
    #[default]
    Turbofan,
    Turbojet,
    Turboprop,
}

/// ICAO reference LTO cycle (40 CFR 1031.140(e)): (mode, minutes, fraction of rated output).
pub const LTO_CYCLE_JET: [(&str, f64, f64); 4] = [
    ("take-off", 0.7, 1.0),
    ("climb-out", 2.2, 0.85),
    ("approach", 4.0, 0.30),
    ("taxi/idle", 26.0, 0.07),
];
pub const LTO_CYCLE_TURBOPROP: [(&str, f64, f64); 4] = [
    ("take-off", 0.5, 1.0),
    ("climb-out", 2.5, 0.90),
    ("approach", 4.5, 0.30),
    ("taxi/idle", 26.0, 0.07),
];

impl EngineClass {
    pub fn lto_cycle(self) -> &'static [(&'static str, f64, f64); 4] {
        match self {
            EngineClass::Turboprop => &LTO_CYCLE_TURBOPROP,
            _ => &LTO_CYCLE_JET,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentInputs {
    #[serde(default)]
    pub fuel: FuelType,
    /// kg CO2 per kg fuel, required for avgas, overrides 3.16 for jet fuel.
    #[serde(default)]
    pub co2_kg_per_kg_fuel: Option<f64>,
    /// kg CO2 per kWh for electric energy (a user input; no default source, 0.4 is only a placeholder order).
    #[serde(default = "d_grid")]
    pub grid_kg_co2_per_kwh: f64,
    /// Battery energy used by the mission (kWh); required for `fuel = "electric"`.
    #[serde(default)]
    pub energy_kwh: Option<f64>,
    #[serde(default = "one_u")]
    pub engines: u32,
    /// Selects the LTO cycle (turboprop has its own times and power settings).
    #[serde(default)]
    pub engine_class: EngineClass,
    /// ICAO databank fuel flow per engine (kg/s) at take-off, climb-out, approach, idle. Required for LTO NOx.
    #[serde(default)]
    pub lto_fuel_flow_kg_s: Option<[f64; 4]>,
    /// ICAO databank NOx emission index (g/kg) at take-off, climb-out, approach, idle. Required for LTO NOx.
    #[serde(default)]
    pub nox_ei: Option<[f64; 4]>,
    #[serde(default = "d_obs")]
    pub observer_distance_m: f64,
    #[serde(default = "d_temp")]
    pub temperature_c: f64,
    #[serde(default = "d_rh")]
    pub rel_humidity_pct: f64,
    /// Jet exit velocity (m/s), subsonic. Required for the jet noise estimate.
    #[serde(default)]
    pub jet_velocity_ms: Option<f64>,
    /// Lighthill constant K (3e-5, von Glahn NASA TM X-68059; 4e-5 also appears in the data).
    #[serde(default = "d_k")]
    pub jet_k: f64,
    /// Directivity index toward the observer (dB); 0 means omnidirectional.
    #[serde(default)]
    pub directivity_db: f64,
}
fn d_grid() -> f64 {
    0.4
}
fn one_u() -> u32 {
    1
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
fn d_k() -> f64 {
    3.0e-5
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
        if let Some(v) = self.jet_velocity_ms {
            pos(v, "jet_velocity_ms")?;
        }
        pos(self.jet_k, "jet_k")?;
        if let Some(c) = self.co2_kg_per_kg_fuel {
            pos(c, "co2_kg_per_kg_fuel")?;
        }
        if let Some(ff) = &self.lto_fuel_flow_kg_s {
            for v in ff {
                pos(*v, "lto_fuel_flow_kg_s")?;
            }
        }
        if let Some(ei) = &self.nox_ei {
            if ei.iter().any(|v| !v.is_finite() || *v < 0.0) {
                return Err("[environment] nox_ei must be finite and not negative".into());
            }
        }
        if self.engines == 0 {
            return Err("[environment] engines must be at least 1".into());
        }
        if !(0.0..=100.0).contains(&self.rel_humidity_pct) {
            return Err("[environment] rel_humidity_pct must be 0 to 100".into());
        }
        if self.grid_kg_co2_per_kwh < 0.0 {
            return Err("[environment] grid_kg_co2_per_kwh must not be negative".into());
        }
        Ok(())
    }
}

/// ISO 9613-1:1993 Eqs. 3 to 5, pure-tone atmospheric attenuation coefficient in dB/m.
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

/// A-weighting in dB, IEC 61672-1:2013 Eq. E.6 (`A(f) = 20 log10 R_A(f) - A1000`, `A1000 = -2.0 dB`).
pub fn a_weighting_db(f: f64) -> f64 {
    let f2 = f * f;
    let ra = 12194.0f64.powi(2) * f2 * f2
        / ((f2 + 20.6f64.powi(2))
            * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
            * (f2 + 12194.0f64.powi(2)));
    20.0 * ra.log10() + 2.0
}

/// Sound pressure level at `r` from a source of power level `lw` (free field, spherical spreading),
/// `Lp = Lw + DI - 10 log10(4 pi r^2)` (ISO 9613-2:1996 clause 7.1, `A_div = 20 lg r + 11`).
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
}

#[derive(Clone, Debug, Serialize)]
pub struct EnvironmentReport {
    pub emissions: Emissions,
    pub lto: Vec<LtoMode>,
    pub lto_nox_kg: f64,
    pub jet_noise: Option<JetNoise>,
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
        FuelType::JetA => burned * inp.co2_kg_per_kg_fuel.unwrap_or(CO2_PER_KG_JET),
        FuelType::Avgas => {
            burned
                * inp
                    .co2_kg_per_kg_fuel
                    .ok_or("[environment] fuel = \"avgas\" needs co2_kg_per_kg_fuel")?
        }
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
    // LTO NOx (ICAO Annex 16 Vol. II): needs databank fuel flows and emission indices.
    let mut lto = Vec::new();
    let mut lto_nox = 0.0;
    if inp.fuel != FuelType::Electric && !is_prop {
        match (inp.lto_fuel_flow_kg_s, inp.nox_ei) {
            (Some(ff), Some(ei)) => {
                for (i, (mode, min, _)) in inp.engine_class.lto_cycle().iter().enumerate() {
                    let fuel = ff[i] * min * 60.0 * inp.engines as f64;
                    let nox = fuel * ei[i] / 1000.0;
                    lto_nox += nox;
                    lto.push(LtoMode {
                        mode: mode.to_string(),
                        minutes: *min,
                        fuel_flow_kg_s: ff[i],
                        fuel_kg: fuel,
                        ei_nox_g_per_kg: ei[i],
                        nox_kg: nox,
                    });
                }
                notes.push("LTO NOx: ICAO reference cycle times (40 CFR 1031.140(e)) with the fuel flows and emission indices you supplied.".into());
            }
            _ => notes.push("LTO NOx skipped: add lto_fuel_flow_kg_s and nox_ei (kg/s per engine and g/kg at take-off, climb-out, approach, idle) from the ICAO Aircraft Engine Emissions Databank.".into()),
        }
    } else if is_prop {
        notes.push("LTO NOx skipped: propeller sizing (power-based); piston engines are not in the ICAO databank.".into());
    }

    let a = isa(0.0);
    let mut jet_noise = None;
    if !is_prop && inp.fuel != FuelType::Electric {
        match inp.jet_velocity_ms {
            None => notes.push(
                "Jet noise skipped: add jet_velocity_ms (subsonic jet exit velocity).".into(),
            ),
            Some(vj) => {
                let m = vj / a.sound_speed;
                if m > 1.0 {
                    notes.push(format!("Jet noise skipped: exit Mach {m:.2} is supersonic; the Lighthill eighth-power law is subsonic only and the supersonic transition is not implemented (no verified source)."));
                } else {
                    // Lighthill: W = K rho A V^8 / a0^5 with T = rho A V^2 (cold jet), so W = K T V M^5.
                    let w = inp.jet_k * m.powi(5) * d.installed * vj;
                    let lw = power_level(w);
                    // Nozzle area from T = rho A V^2 (cold-jet approximation) for the Strouhal frequency.
                    let area = per_engine / (a.density * vj * vj);
                    let dj = (4.0 * area / std::f64::consts::PI).sqrt();
                    let f = 0.2 * vj / dj;
                    let r = inp.observer_distance_m;
                    let alpha =
                        absorption_db_per_m(f, inp.temperature_c, inp.rel_humidity_pct, a.pressure);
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
                    });
                    notes.push("Jet noise: Lighthill eighth-power law (K from NASA TM X-68059), all engines as one point source at one peak frequency (St = 0.2); ignores fan, core, installation and shielding. EPNL is not computed.".into());
                }
            }
        }
    }
    if is_prop {
        notes.push("Propeller noise is not estimated here; use the acd-prop acoustics (tonal, broadband, FAR 36 App. G / Annex 16 checks).".into());
    }
    Ok(EnvironmentReport {
        emissions,
        lto,
        lto_nox_kg: lto_nox,
        jet_noise,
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
            s += "LTO NOx (ICAO reference cycle, user-supplied databank values)\n";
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
                "Jet noise (indicative)\n  exit Mach {:.2}, acoustic power {:.0} W ({:.1} dB re 1 pW)\n  peak {:.0} Hz, absorption {:.1} dB\n  SPL {:.1} dB, {:.1} dBA\n",
                j.exit_mach, j.power_w, j.power_level_db, j.peak_freq_hz, j.absorption_db, j.spl_db, j.dba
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
    fn spherical_spreading_matches_iso9613_2_adiv() {
        // ISO 9613-2 clause 7.1: A_div = 20 lg(d/d0) + 11 dB, so Lw = 100 dB at 100 m gives 49 dB.
        let lp = spl_at(100.0, 100.0, 0.0);
        assert!((lp - 49.0).abs() < 0.02, "{lp}");
        assert!((spl_at(120.0, 100.0, 0.0) - spl_at(120.0, 200.0, 0.0) - 6.0206).abs() < 1e-3);
    }

    #[test]
    fn iso9613_2_table2_attenuation_coefficients() {
        // ISO 9613-2:1996 Table 2 (computed from ISO 9613-1), dB/km at the octave midband frequencies.
        let rows = [
            (10.0, 70.0, 1000.0, 3.7),
            (10.0, 70.0, 4000.0, 32.8),
            (10.0, 70.0, 8000.0, 117.0),
            (20.0, 70.0, 1000.0, 5.0),
            (20.0, 70.0, 2000.0, 9.0),
            (20.0, 70.0, 4000.0, 22.9),
            (20.0, 70.0, 8000.0, 76.6),
        ];
        for (t, rh, f, want) in rows {
            let got = absorption_db_per_m(f, t, rh, 101_325.0) * 1000.0;
            assert!(
                (got - want).abs() <= 0.03 * want + 0.05,
                "{t} C {rh} % {f} Hz: {got} vs {want}"
            );
        }
    }

    #[test]
    fn absorption_rises_with_frequency() {
        let lo = absorption_db_per_m(500.0, 15.0, 70.0, 101_325.0);
        let hi = absorption_db_per_m(4000.0, 15.0, 70.0, 101_325.0);
        assert!(hi > 10.0 * lo);
    }

    #[test]
    fn a_weighting_matches_iec61672_table3() {
        // IEC 61672-1:2013 Table 3 nominal A values (dB).
        for (f, want) in [
            (10.0, -70.4),
            (100.0, -19.1),
            (1000.0, 0.0),
            (10_000.0, -2.5),
        ] {
            let got = a_weighting_db(f);
            assert!((got - want).abs() < 0.1, "{f} Hz: {got} vs {want}");
        }
    }

    #[test]
    fn lto_cycle_matches_40cfr1031_140() {
        let sum: f64 = LTO_CYCLE_JET.iter().map(|m| m.1).sum();
        assert!((sum - 32.9).abs() < 1e-9);
        let pct: Vec<f64> = LTO_CYCLE_JET.iter().map(|m| m.2).collect();
        assert_eq!(pct, vec![1.0, 0.85, 0.30, 0.07]);
        let tp: Vec<f64> = LTO_CYCLE_TURBOPROP.iter().map(|m| m.1).collect();
        assert_eq!(tp, vec![0.5, 2.5, 4.5, 26.0]);
        assert_eq!(
            LTO_CYCLE_TURBOPROP.iter().map(|m| m.2).collect::<Vec<_>>(),
            vec![1.0, 0.90, 0.30, 0.07]
        );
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

    fn hb() -> Propulsion {
        Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        }
    }

    #[test]
    fn lto_nox_sums_flow_time_index() {
        // 1 kg/s per engine in every mode, 2 engines, EI 10 g/kg: fuel = 2 x 60 x 32.9 min.
        let m: Vec<Segment> = vec![];
        let inp = EnvironmentInputs {
            engines: 2,
            lto_fuel_flow_kg_s: Some([1.0; 4]),
            nox_ei: Some([10.0; 4]),
            ..Default::default()
        };
        let r = evaluate(&inp, &facts(&m, &hb())).unwrap();
        let fuel: f64 = r.lto.iter().map(|x| x.fuel_kg).sum();
        assert!((fuel - 2.0 * 60.0 * 32.9).abs() < 1e-6);
        assert!((r.lto_nox_kg - fuel * 10.0 / 1000.0).abs() < 1e-9);
        // Without databank values there is no NOx number.
        let r = evaluate(&EnvironmentInputs::default(), &facts(&m, &hb())).unwrap();
        assert!(r.lto.is_empty() && r.lto_nox_kg == 0.0);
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
        let r = evaluate(&EnvironmentInputs::default(), &facts(&m, &hb())).unwrap();
        assert!((r.emissions.fuel_burned_kg - 10_000.0).abs() < 1e-6);
        assert!((r.emissions.co2_kg - 31_600.0).abs() < 1e-6);
        assert!((r.emissions.fuel_kg_per_tonne_km.unwrap() - 1.0).abs() < 1e-9);
        // EIA: 9.75 kg CO2 per gallon of jet fuel is 3.16 kg/kg at about 3.085 kg/gal.
        assert!((9.75f64 / 3.085 - CO2_PER_KG_JET).abs() < 0.005);
    }

    #[test]
    fn lighthill_matches_von_glahn_form() {
        // W = K rho V^8 A / a0^5 (NASA TM X-68059) equals K T V M^5 with T = rho A V^2.
        let a = isa(0.0);
        let (v, area): (f64, f64) = (250.0, 0.8);
        let direct = 3.0e-5 * a.density * v.powi(8) * area / a.sound_speed.powi(5);
        let thrust = a.density * area * v * v;
        let m: Vec<Segment> = vec![];
        let p = hb();
        let inp = EnvironmentInputs {
            jet_velocity_ms: Some(v),
            ..Default::default()
        };
        let mut f = facts(&m, &p);
        f.installed = thrust;
        let w = evaluate(&inp, &f).unwrap().jet_noise.unwrap().power_w;
        assert!((w / direct - 1.0).abs() < 1e-9, "{w} vs {direct}");
    }

    #[test]
    fn jet_noise_eighth_power() {
        // Subsonic, fixed thrust: W = K T V M^5 ~ V^6, so doubling V adds 18.06 dB.
        let m: Vec<Segment> = vec![];
        let p = hb();
        let lw = |v: f64| {
            let inp = EnvironmentInputs {
                jet_velocity_ms: Some(v),
                ..Default::default()
            };
            evaluate(&inp, &facts(&m, &p))
                .unwrap()
                .jet_noise
                .unwrap()
                .power_level_db
        };
        assert!((lw(300.0) - lw(150.0) - 18.06).abs() < 0.01);
    }

    #[test]
    fn supersonic_jet_and_missing_velocity_are_skipped() {
        let m: Vec<Segment> = vec![];
        let p = hb();
        let fast = EnvironmentInputs {
            jet_velocity_ms: Some(500.0),
            ..Default::default()
        };
        assert!(evaluate(&fast, &facts(&m, &p)).unwrap().jet_noise.is_none());
        let none = EnvironmentInputs::default();
        assert!(evaluate(&none, &facts(&m, &p)).unwrap().jet_noise.is_none());
    }

    #[test]
    fn avgas_needs_factor_and_electric_needs_energy() {
        let m: Vec<Segment> = vec![];
        let p = hb();
        let mut a = EnvironmentInputs {
            fuel: FuelType::Avgas,
            ..Default::default()
        };
        assert!(evaluate(&a, &facts(&m, &p)).is_err());
        a.co2_kg_per_kg_fuel = Some(3.05);
        assert!(
            (evaluate(&a, &facts(&m, &p)).unwrap().emissions.co2_kg - 10_000.0 * 3.05).abs() < 1e-6
        );
        let mut e = EnvironmentInputs {
            fuel: FuelType::Electric,
            ..Default::default()
        };
        assert!(evaluate(&e, &facts(&m, &p)).is_err());
        e.energy_kwh = Some(100.0);
        let r = evaluate(&e, &facts(&m, &p)).unwrap();
        assert!((r.emissions.co2_kg - 40.0).abs() < 1e-9);
    }
}
