//! RCAIDE (formerly SUAVE): a multi-fidelity conceptual-design cross-check (optional,
//! user-installed).
//!
//! RCAIDE, the Research Community Aerospace Interdisciplinary Design Environment from the LEADS
//! group at the University of Illinois Urbana-Champaign (<https://github.com/leadsgroup/RCAIDE_LEADS>),
//! succeeds SUAVE. Licence: **GNU Affero General Public License v3** (the `LICENSE` of the
//! repository and of the PyPI wheel `RCAIDE_LEADS` 1.5.0 is the AGPL-3.0 text, and the wheel
//! METADATA says `License: GNU Affero General Public License v3.0`). SUAVE itself was MIT; RCAIDE is
//! not. AVIDES (MIT) never imports, links, copies or redistributes RCAIDE: it writes a Python
//! script of its own, in which the RCAIDE class names are plain text, and starts the user's own
//! interpreter as a separate program (like the other Python tools). The user runs
//! `pip install RCAIDE_LEADS` (the import name is `RCAIDE`; needs Python 3.10 or newer).
//!
//! What this hook does: it maps the sized AVIDES design (takeoff mass, payload, fuel, wing area,
//! aspect ratio, taper, sweep, thickness, tail areas from the volume coefficients, thrust, cruise
//! Mach, altitude and range) to a minimal RCAIDE vehicle (the structure of the shipped tutorial
//! `Tutorials/Simulation_Turbofan_Transonic_Aircraft_5000nmi_Mission/Boeing_737_800.py`: wing,
//! tails, fuselage, two turbofans, integral tanks), lets RCAIDE's own FLOPS weight buildup and
//! vortex-lattice aerodynamic surrogate work on it and flies a climb, cruise and descent mission
//! with RCAIDE's own segment solver. `rcaide_run.py` reads weights, fuel, range, time and the
//! cruise L/D back from RCAIDE's results; nothing is estimated in the script.
//!
//! Limits, stated plainly: RCAIDE does not size an aircraft, so the takeoff mass is an input, not a
//! result. The fuselage (the tutorial's 737-800 outline, width 3.76 m, length 38.02 m), the
//! turbofan cycle (bypass ratio 5.4, fan, compressor and turbine efficiencies and pressure ratios,
//! turbine inlet temperature), the landing gear weight model, systems, furnishings, the
//! flight-segment speeds and rates, and the weight method (`FLOPS`) stay RCAIDE's or the tutorial's.
//! The engine is the tutorial's engine with its design thrust set; its diameter scales with the
//! square root of the thrust.

use super::aviary::{imports_module, interpreter_candidates, quarter_chord_sweep_deg};
use crate::error::ToolError;
use crate::model::MissionSummary;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Rcaide;

const RUN_SCRIPT: &str = include_str!("rcaide_run.py");
const SCRIPT_NAME: &str = "rcaide_run.py";
const CASE_NAME: &str = "rcaide_case.json";
const M_PER_NMI: f64 = 1852.0;
/// Mass per passenger with baggage that sets the seat count from the payload (kg); the value
/// Aviary's mapping uses too (180 lbm).
const PAX_KG: f64 = 81.65;

/// The input of `rcaide_run.py`, from the sized AVIDES design.
pub fn case_json(m: &AircraftModel) -> Result<serde_json::Value, ToolError> {
    let bad = |s: &str| Err(ToolError::Model(s.to_string()));
    let Some(ms) = m.mission.as_ref() else {
        return bad("the RCAIDE cross-check needs the project's mission (build the model with AircraftModel::from_project)");
    };
    if ms.propeller {
        return bad("the RCAIDE hook maps a turbofan jet only; propeller and turboprop projects are not mapped");
    }
    let (Some(thrust), Some(range), Some(alt), Some(mach)) = (
        ms.thrust_n,
        ms.range_m,
        ms.cruise_altitude_m,
        ms.cruise_mach,
    ) else {
        return bad(
            "the project needs a [[mission]] cruise segment with range, altitude and Mach or speed",
        );
    };
    if !(thrust > 0.0 && range > 0.0 && mach > 0.0 && m.mass_total > 0.0 && m.area > 0.0) {
        return bad("thrust, range, Mach, mass and wing area must be positive");
    }
    let sweep_c4 = quarter_chord_sweep_deg(m.sweep_le_deg, m.aspect_ratio, m.taper);
    let pax = (ms.payload_mass_kg / PAX_KG).round().max(1.0);
    Ok(serde_json::json!({
        "name": m.name,
        "mtow_kg": m.mass_total,
        "payload_kg": ms.payload_mass_kg,
        "fuel_kg": ms.fuel_mass_kg,
        "empty_kg": ms.empty_mass_kg,
        "area_m2": m.area,
        "aspect_ratio": m.aspect_ratio,
        "taper": m.taper,
        "sweep_c4_deg": sweep_c4,
        "thickness_ratio": m.thickness_ratio,
        "airfoil_naca": m.airfoil_naca,
        "htail_area_m2": m.htail_area,
        "htail_aspect_ratio": m.htail_aspect_ratio,
        "vtail_area_m2": m.vtail_area,
        "vtail_aspect_ratio": m.vtail_aspect_ratio,
        "tail_taper": m.tail_taper,
        "thrust_n": thrust,
        "mach": mach,
        "altitude_m": alt,
        "range_m": range,
        "passengers": pax,
    }))
}

impl Tool for Rcaide {
    fn id(&self) -> ToolId {
        ToolId::Rcaide
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can `import RCAIDE`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "rcaide");
        match cands.into_iter().find(|p| imports_module(p, "RCAIDE")) {
            Some(p) => (src, Some(p)),
            None => (DetectSource::NotFound, None),
        }
    }
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-c",
            "import importlib.metadata as m; print('RCAIDE ' + m.version('RCAIDE_LEADS'))",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let case = case_json(m)?;
        Ok(Deck {
            files: vec![
                (
                    CASE_NAME.into(),
                    serde_json::to_string_pretty(&case).unwrap_or_default(),
                ),
                (SCRIPT_NAME.into(), RUN_SCRIPT.to_string()),
            ],
            steps: vec![Step {
                label: "rcaide mission".into(),
                program: Program::Main,
                args: vec!["-W".into(), "ignore".into(), SCRIPT_NAME.into()],
                stdin: None,
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let p = dir.join("rcaide_results.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let a: RcaideOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Rcaide,
            msg: format!("{}: {e}", p.display()),
        })?;
        let ms = m
            .mission
            .as_ref()
            .ok_or_else(|| ToolError::Model("model has no mission summary".into()))?;
        let rows = comparison_rows(ms, &a);
        let csv = comparison_csv(&rows, &a);
        let cmp = dir.join("rcaide_comparison.csv");
        std::fs::write(&cmp, &csv)
            .map_err(|e| ToolError::io(format!("writing {}", cmp.display()), e))?;
        let mut r = ToolResult::new(ToolId::Rcaide);
        for row in &rows {
            r.set_named(&format!("rcaide_{}", row.key), row.rcaide);
            r.set_named(&format!("avides_{}", row.key), row.avides);
        }
        r.artifacts.push(cmp);
        for f in [CASE_NAME, "rcaide_results.json"] {
            if dir.join(f).exists() {
                r.artifacts.push(dir.join(f));
            }
        }
        r.notes.push(format!(
            "RCAIDE {} (AGPL-3.0, separate program), weight method {}: AVIDES wing, tails, thrust, payload, Mach, altitude and range on a minimal vehicle; RCAIDE keeps the tutorial's 737-800 fuselage, turbofan cycle, systems and segment speeds",
            a.rcaide_version, a.weight_method
        ));
        r.notes.push(
            "RCAIDE does not size: the takeoff mass is the AVIDES value, and its own empty weight does not have to close with it (see the fuel-at-MTOW row)"
                .into(),
        );
        if !a.converged {
            r.notes.push(
                "a RCAIDE mission segment did NOT converge: its numbers are the last iterate, not a result"
                    .into(),
            );
        }
        if a.fuel_available_kg + 1.0 < a.fuel_burn_kg {
            r.notes.push(format!(
                "RCAIDE's own empty weight leaves only {:.0} kg of fuel at the AVIDES takeoff mass, less than the {:.0} kg its mission burned: this design does not close in RCAIDE's weights",
                a.fuel_available_kg, a.fuel_burn_kg
            ));
        }
        Ok(r)
    }
}

/// `rcaide_results.json`, written by `rcaide_run.py` from RCAIDE's mission results.
#[derive(Debug, serde::Deserialize)]
pub struct RcaideOutput {
    pub rcaide_version: String,
    pub weight_method: String,
    pub converged: bool,
    pub operating_empty_kg: f64,
    pub fuel_burn_kg: f64,
    /// Takeoff mass minus RCAIDE's operating empty weight minus payload.
    pub fuel_available_kg: f64,
    pub range_nmi: f64,
    pub block_time_min: f64,
    pub cruise_ld_mean: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub avides: f64,
    pub rcaide: f64,
    pub note: &'static str,
}

pub fn comparison_rows(ms: &MissionSummary, a: &RcaideOutput) -> Vec<Row> {
    vec![
        Row {
            key: "empty_mass_kg",
            label: "Empty weight",
            unit: "kg",
            avides: ms.empty_mass_kg,
            rcaide: a.operating_empty_kg,
            note: "RCAIDE FLOPS buildup on the tutorial fuselage and systems",
        },
        Row {
            key: "fuel_burn_kg",
            label: "Fuel burn",
            unit: "kg",
            avides: ms.fuel_mass_kg,
            rcaide: a.fuel_burn_kg,
            note: "AVIDES fuel includes its reserve factor",
        },
        Row {
            key: "fuel_room_kg",
            label: "Fuel at MTOW",
            unit: "kg",
            avides: ms.fuel_mass_kg,
            rcaide: a.fuel_available_kg,
            note: "takeoff mass minus RCAIDE empty weight minus payload",
        },
        Row {
            key: "range_nmi",
            label: "Range",
            unit: "nmi",
            avides: ms.range_m.unwrap_or(f64::NAN) / M_PER_NMI,
            rcaide: a.range_nmi,
            note: "design range vs range flown (cruise shortened to fit)",
        },
        Row {
            key: "cruise_ld",
            label: "Cruise L/D",
            unit: "-",
            avides: ms.cruise_ld.unwrap_or(f64::NAN),
            rcaide: a.cruise_ld_mean,
            note: "mean over the RCAIDE cruise segment, vortex-lattice surrogate",
        },
        Row {
            key: "block_time_min",
            label: "Block time",
            unit: "min",
            avides: ms.cruise_time_s.unwrap_or(f64::NAN) / 60.0,
            rcaide: a.block_time_min,
            note: "AVIDES counts cruise only; RCAIDE counts climb, cruise and descent",
        },
    ]
}

const TABLE: [(&str, &str, &str); 6] = [
    ("empty_mass_kg", "Empty weight", "kg"),
    ("fuel_burn_kg", "Fuel burn", "kg"),
    ("fuel_room_kg", "Fuel at MTOW", "kg"),
    ("range_nmi", "Range", "nmi"),
    ("cruise_ld", "Cruise L/D", "-"),
    ("block_time_min", "Block time", "min"),
];

/// The comparison as an aligned text table, from a result's `avides_*` / `rcaide_*` values.
pub fn table_text(r: &ToolResult) -> String {
    let mut s = format!(
        "{:<14}{:>6}{:>14}{:>14}{:>11}\n",
        "quantity", "unit", "AVIDES", "RCAIDE", "diff %"
    );
    for (key, label, unit) in TABLE {
        let (Some(a), Some(b)) = (
            r.extra.get(&format!("avides_{key}")),
            r.extra.get(&format!("rcaide_{key}")),
        ) else {
            continue;
        };
        let _ = writeln!(
            s,
            "{label:<14}{unit:>6}{a:>14.1}{b:>14.1}{:>+11.1}",
            100.0 * (b - a) / a
        );
    }
    s
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The comparison table as CSV text (header plus one row per quantity).
pub fn comparison_csv(rows: &[Row], a: &RcaideOutput) -> String {
    let mut s = String::from(
        "quantity,unit,avides,rcaide,difference,difference_percent,rcaide_converged,note\n",
    );
    for r in rows {
        let d = r.rcaide - r.avides;
        let _ = writeln!(
            s,
            "{},{},{:.3},{:.3},{:.3},{:.2},{},{}",
            csv_field(r.label),
            r.unit,
            r.avides,
            r.rcaide,
            d,
            100.0 * d / r.avides,
            a.converged,
            csv_field(r.note)
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    fn model() -> AircraftModel {
        let mut m = sample();
        m.mass_total = 70_000.0;
        m.area = 120.0;
        m.mission = Some(MissionSummary {
            empty_mass_kg: 38_000.0,
            thrust_n: Some(240_000.0),
            range_m: Some(3_000.0 * M_PER_NMI),
            cruise_altitude_m: Some(10_668.0),
            cruise_mach: Some(0.78),
            cruise_time_s: Some(6.0 * 3600.0),
            fuel_mass_kg: 16_000.0,
            payload_mass_kg: 15_000.0,
            propeller: false,
            cruise_ld: Some(16.0),
            power_w: None,
        });
        m
    }

    #[test]
    fn case_maps_the_design() {
        let c = case_json(&model()).unwrap();
        assert_eq!(c["mtow_kg"], 70_000.0);
        assert_eq!(c["area_m2"], 120.0);
        assert_eq!(c["thrust_n"], 240_000.0);
        assert_eq!(c["mach"], 0.78);
        assert_eq!(c["passengers"], 184.0);
        assert!((c["range_m"].as_f64().unwrap() - 3000.0 * M_PER_NMI).abs() < 1e-6);
    }

    #[test]
    fn propeller_projects_are_refused() {
        let mut m = model();
        m.mission.as_mut().unwrap().propeller = true;
        assert!(case_json(&m).is_err());
    }

    #[test]
    fn script_uses_only_names_of_the_shipped_tutorial() {
        // every RCAIDE class the script instantiates is one the shipped 737-800 tutorial uses
        // (checked by hand against RCAIDE_LEADS 1.5.0; this guards against edits that drop one)
        for n in [
            "RCAIDE.Vehicle()",
            "Wings.Main_Wing",
            "Fuselages.Fuselage()",
            "Networks.Fuel()",
            "Propulsors.Turbofan()",
            "Fuel_Tanks.Integral_Tank",
            "Weights.Conventional_Transport()",
            "Aerodynamics.Vortex_Lattice_Method()",
            "Segments.Cruise.Constant_Speed_Constant_Altitude",
        ] {
            assert!(RUN_SCRIPT.contains(n), "{n}");
        }
    }
}
