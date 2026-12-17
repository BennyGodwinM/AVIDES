//! NASA Aviary: mission and weight cross-check (optional, user-installed).
//!
//! Aviary (<https://github.com/OpenMDAO/Aviary>) is an OpenMDAO/Dymos aircraft analysis and
//! optimization tool from NASA. Licence: Apache-2.0 (the PyPI wheel `aviary` 1.0.1 METADATA says
//! `License-Expression: Apache-2.0`). It requires dymos, openmdao >= 3.43, pandas, panel, hvplot
//! and matplotlib. AVIDES never bundles or redistributes it: the user runs `pip install aviary`.
//!
//! What this hook does: it takes the sized AVIDES design (gross mass, wing area, aspect ratio,
//! taper, sweep, thrust, cruise Mach and altitude, range, payload), overlays those numbers on the
//! aircraft CSV Aviary ships (`large_single_aisle_1_FLOPS.csv`, a 169-passenger twin-engine
//! single-aisle jet), runs Aviary's own energy-state mission for that range, altitude and Mach,
//! and writes a comparison table. Every variable name below was read from that shipped file (or
//! from `aviary/variable_info/variables.py` for `aircraft:design:cruise_altitude`, which the file
//! leaves at the default); the test `names_exist_in_shipped_example` checks them against a copy
//! of the file.
//!
//! Propeller projects use the only turboprop aircraft Aviary ships, `large_turboprop_freighter`
//! (GASP data, four 4465 hp turboshafts, a 13.5 ft four-blade propeller; 2DOF mission with
//! Aviary's `TurbopropModel`), and its own two-degree-of-freedom mission. The power, propeller
//! diameter, blade count and rpm come from the project's `[tools.propeller]` (the propeller AVIDES
//! designed, as for the CCBlade tool). Names were read from that shipped CSV and are checked by
//! `prop_names_exist_in_shipped_freighter` against a copy of it.
//!
//! Limits, stated plainly: the fuselage, tails, systems and furnishings stay those of the shipped
//! example (only the wing area, shape, thrust or power, payload count and tank size are changed),
//! so Aviary's empty mass is a cross-check for order of magnitude and trend, not a like-for-like
//! weight statement. For jets the power plant is assumed to be two engines; for propeller projects
//! the engine count is the AVIDES installed power divided by the propeller design power.

use crate::error::ToolError;
use crate::model::MissionSummary;
use crate::result::ToolResult;
use crate::runner::{run_process, Ending, RunSpec};
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub struct Aviary;

const RUN_SCRIPT: &str = include_str!("aviary_run.py");
const RUN_SCRIPT_PROP: &str = include_str!("aviary_run_prop.py");

/// Aviary's shipped example the overrides are applied to (path inside the package).
pub const BASE_EXAMPLE: &str =
    "models/aircraft/large_single_aisle_1/large_single_aisle_1_FLOPS.csv";

const LBM_PER_KG: f64 = 2.204_622_621_85;
const FT2_PER_M2: f64 = 10.763_910_416_7;
const FT_PER_M: f64 = 3.280_839_895;
const LBF_PER_N: f64 = 0.224_808_943_1;
const M_PER_NMI: f64 = 1852.0;
/// Design passenger mass in the shipped example (`aircraft:crew_and_payload:mass_per_passenger`).
const EXAMPLE_PAX_LBM: f64 = 180.0;
/// Aviary's shipped turboprop example (path inside the package).
pub const BASE_EXAMPLE_PROP: &str =
    "models/aircraft/large_turboprop_freighter/large_turboprop_freighter_GASP.csv";
const HP_PER_W: f64 = 1.0 / 745.699_871_582_27;
/// Free-turbine speed (rpm) of the shipped turboshaft deck (`aircraft:engine:rpm_design`); the
/// gear ratio is this divided by the propeller rpm.
const FREIGHTER_TURBINE_RPM: f64 = 13_820.0;
/// Engines assumed on the aircraft (the shipped example is a twin).
const N_ENGINES: f64 = 2.0;
/// Tank capacity given to Aviary relative to the AVIDES fuel mass: generous so that the
/// comparison is not decided by the example's tank (Aviary reports the excess capacity).
const TANK_MARGIN: f64 = 1.5;

/// One line of `aviary_overrides.csv`: an Aviary variable name, a value and its unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Override {
    pub name: &'static str,
    pub value: String,
    pub unit: &'static str,
}

fn ov(name: &'static str, value: f64, unit: &'static str) -> Override {
    Override {
        name,
        value: format!("{value}"),
        unit,
    }
}

/// Quarter-chord sweep (deg) from the leading-edge sweep, aspect ratio and taper ratio.
/// Geometry: the quarter-chord line sits `0.25 (c_r - c_t)` behind the leading edge at the root
/// and at the tip, and `(c_r - c_t) / (b/2) = 4 (1 - lambda) / (AR (1 + lambda))`, so
/// `tan(sweep_c/4) = tan(sweep_LE) - 4 * 0.25 * (1 - lambda) / (AR (1 + lambda))`.
pub fn quarter_chord_sweep_deg(sweep_le_deg: f64, aspect_ratio: f64, taper: f64) -> f64 {
    let t = sweep_le_deg.to_radians().tan() - (1.0 - taper) / (aspect_ratio * (1.0 + taper));
    t.atan().to_degrees()
}

/// Map the sized AVIDES design to the Aviary variables it overrides.
pub fn map_overrides(m: &AircraftModel) -> Result<Vec<Override>, ToolError> {
    let bad = |s: &str| Err(ToolError::Model(s.to_string()));
    let Some(ms) = m.mission.as_ref() else {
        return bad("the Aviary cross-check needs the project's mission (build the model with AircraftModel::from_project)");
    };
    if ms.propeller {
        return map_overrides_prop(m, ms);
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
    if !(thrust > 0.0 && range > 0.0 && mach > 0.0 && m.mass_total > 0.0) {
        return bad("thrust, range, Mach and mass must be positive");
    }
    let pax = (ms.payload_mass_kg * LBM_PER_KG / EXAMPLE_PAX_LBM)
        .round()
        .max(1.0);
    let sweep_c4 = quarter_chord_sweep_deg(m.sweep_le_deg, m.aspect_ratio, m.taper);
    let mut v = vec![
        ov(
            "aircraft:design:gross_mass",
            m.mass_total * LBM_PER_KG,
            "lbm",
        ),
        ov("aircraft:design:range", range / M_PER_NMI, "NM"),
        ov("aircraft:design:cruise_mach", mach, "unitless"),
        ov("aircraft:design:cruise_altitude", alt * FT_PER_M, "ft"),
        ov("aircraft:wing:area", m.area * FT2_PER_M2, "ft**2"),
        ov("aircraft:wing:aspect_ratio", m.aspect_ratio, "unitless"),
        ov(
            "aircraft:wing:aspect_ratio_reference",
            m.aspect_ratio,
            "unitless",
        ),
        ov("aircraft:wing:taper_ratio", m.taper, "unitless"),
        ov("aircraft:wing:sweep", sweep_c4, "deg"),
        ov("aircraft:engine:num_engines", N_ENGINES, "unitless"),
        ov("aircraft:engine:num_wing_engines", N_ENGINES, "unitless"),
        ov("aircraft:engine:num_fuselage_engines", 0.0, "unitless"),
        ov(
            "aircraft:engine:scaled_sls_thrust",
            thrust / N_ENGINES * LBF_PER_N,
            "lbf",
        ),
        ov(
            "aircraft:fuel:total_capacity",
            ms.fuel_mass_kg * TANK_MARGIN * LBM_PER_KG,
            "lbm",
        ),
    ];
    for name in [
        "aircraft:crew_and_payload:design:num_passengers",
        "aircraft:crew_and_payload:num_passengers",
        "aircraft:crew_and_payload:design:num_economy_class",
        "aircraft:crew_and_payload:num_economy_class",
    ] {
        v.push(ov(name, pax, "unitless"));
    }
    for name in [
        "aircraft:crew_and_payload:design:num_first_class",
        "aircraft:crew_and_payload:num_first_class",
        "aircraft:crew_and_payload:design:num_business_class",
        "aircraft:crew_and_payload:num_business_class",
    ] {
        v.push(ov(name, 0.0, "unitless"));
    }
    Ok(v)
}

/// Propeller / turboprop mapping onto Aviary's shipped `large_turboprop_freighter`.
fn map_overrides_prop(m: &AircraftModel, ms: &MissionSummary) -> Result<Vec<Override>, ToolError> {
    let bad = |s: &str| Err(ToolError::Model(s.to_string()));
    let Some(pc) = m.propeller.as_ref() else {
        return bad("the Aviary cross-check of a propeller project needs the propeller of [tools.propeller] (the keys of an `acd prop` file; see examples/class_patrol_aviary.toml)");
    };
    let (Some(power), Some(range), Some(alt), Some(mach)) =
        (ms.power_w, ms.range_m, ms.cruise_altitude_m, ms.cruise_mach)
    else {
        return bad(
            "the project needs a [[mission]] cruise segment with range, altitude and Mach or speed",
        );
    };
    let Some(design) = pc.points.first() else {
        return bad("[tools.propeller] has no design point");
    };
    if !(power > 0.0 && range > 0.0 && mach > 0.0 && m.mass_total > 0.0) {
        return bad("power, range, Mach and mass must be positive");
    }
    if !(design.avides.power_w > 0.0 && design.rpm > 0.0 && pc.radius_m > 0.0) {
        return bad("[tools.propeller] needs a positive design power, rpm and diameter");
    }
    // one propeller per engine: engines = installed power / power one propeller absorbs
    let n = (power / design.avides.power_w).round().max(1.0);
    if n > 1.0 && n % 2.0 != 0.0 {
        return bad(&format!(
            "installed power / propeller design power gives {n} engines; the Aviary example places engines in symmetric wing pairs, so use 1 or an even number"
        ));
    }
    let diameter_m = 2.0 * pc.radius_m;
    let tip_speed = design.rpm * std::f64::consts::PI * diameter_m / 60.0 * FT_PER_M;
    let sweep_c4 = quarter_chord_sweep_deg(m.sweep_le_deg, m.aspect_ratio, m.taper);
    // wing loading in lbf/ft2: Aviary sizes the wing area from gross mass and this loading
    let w_s = m.mass_total * LBM_PER_KG / (m.area * FT2_PER_M2);
    let (wing, fus) = if n > 1.0 { (n, 0.0) } else { (0.0, 1.0) };
    // `wing_locations` holds one entry per left/right pair; ';' separates them (a ',' would
    // split the three-column file), the script writes ', ' back
    let locs = if n > 1.0 {
        format!("[{}]", vec!["0.385"; (n / 2.0) as usize].join(";"))
    } else {
        "[]".to_string()
    };
    let mut v = vec![
        ov(
            "aircraft:design:gross_mass",
            m.mass_total * LBM_PER_KG,
            "lbm",
        ),
        ov("aircraft:design:range", range / M_PER_NMI, "NM"),
        ov("aircraft:design:mach", mach, "unitless"),
        ov("aircraft:design:cruise_altitude", alt * FT_PER_M, "ft"),
        ov("aircraft:design:wing_loading", w_s, "lbf/ft**2"),
        ov("aircraft:wing:aspect_ratio", m.aspect_ratio, "unitless"),
        ov("aircraft:wing:taper_ratio", m.taper, "unitless"),
        ov("aircraft:wing:sweep", sweep_c4, "deg"),
        ov("aircraft:engine:num_engines", n, "unitless"),
        ov("aircraft:engine:num_wing_engines", wing, "unitless"),
        ov("aircraft:engine:num_fuselage_engines", fus, "unitless"),
        ov(
            "aircraft:engine:gearbox:shaft_power_design",
            power / n * HP_PER_W,
            "hp",
        ),
        ov(
            "aircraft:engine:gearbox:gear_ratio",
            FREIGHTER_TURBINE_RPM / design.rpm,
            "unitless",
        ),
        ov(
            "aircraft:engine:propeller:num_blades",
            pc.n_blades as f64,
            "unitless",
        ),
        ov(
            "aircraft:engine:propeller:diameter",
            diameter_m * FT_PER_M,
            "ft",
        ),
        ov("aircraft:engine:propeller:tip_speed_max", tip_speed, "ft/s"),
        // the shipped aircraft is a freighter: the payload is flown as cargo, no passengers
        ov("aircraft:crew_and_payload:num_passengers", 0.0, "unitless"),
        ov(
            "aircraft:crew_and_payload:cargo_mass",
            ms.payload_mass_kg * LBM_PER_KG,
            "lbm",
        ),
    ];
    v.push(Override {
        name: "aircraft:engine:wing_locations",
        value: locs,
        unit: "unitless",
    });
    Ok(v)
}

/// The text of `aviary_overrides.csv`.
pub fn overrides_csv(m: &AircraftModel, o: &[Override]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# AVIDES design '{}' mapped to Aviary variables", m.name);
    let base = if m.mission.as_ref().is_some_and(|x| x.propeller) {
        BASE_EXAMPLE_PROP
    } else {
        BASE_EXAMPLE
    };
    let _ = writeln!(s, "# applied on top of Aviary's shipped example {base}");
    let _ = writeln!(s, "# variable, value, unit");
    for r in o {
        let _ = writeln!(s, "{},{},{}", r.name, r.value, r.unit);
    }
    s
}

/// Interpreter next to an `aviary` console script (a pip/venv install puts them together).
pub(crate) fn sibling_python(aviary_cli: &Path) -> Option<PathBuf> {
    let dir = aviary_cli.parent()?;
    crate::tool::find_executable(&["python3", "python"], None, &[dir.to_path_buf()]).1
}

/// Can this interpreter `import <module>`? (Shared with the pyNastran tool.)
pub(crate) fn imports_module(python: &Path, module: &str) -> bool {
    let spec = RunSpec {
        program: python.to_path_buf(),
        args: vec!["-c".into(), format!("import {module}")],
        cwd: std::env::temp_dir(),
        stdin: None,
        timeout: Duration::from_secs(60),
        env: Vec::new(),
    };
    run_process(&spec, &AtomicBool::new(false), |_, _| {})
        .is_ok_and(|o| o.ending == Ending::Exited(Some(0)))
}

/// Interpreters to try, in order: the configured path (an interpreter, a folder holding one, or
/// the package's console command `cli`), `ACD_PYTHON`, then each search folder's `cli` command
/// (its sibling interpreter), `python3` and `python`.
pub(crate) fn interpreter_candidates(
    cfg: &ToolConfig,
    search_dirs: &[PathBuf],
    cli: &'static str,
) -> (DetectSource, Vec<PathBuf>) {
    use crate::tool::find_executable;
    if let Some(c) = cfg.path.as_deref().filter(|c| !c.as_os_str().is_empty()) {
        let found = if c.is_dir() {
            find_executable(&["python3", "python", cli], None, &[c.to_path_buf()]).1
        } else {
            Some(c.to_path_buf())
        };
        let py = found.and_then(|f| {
            let is_cli = f
                .file_stem()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(cli));
            if is_cli {
                sibling_python(&f)
            } else {
                Some(f)
            }
        });
        return (DetectSource::Configured, py.into_iter().collect());
    }
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("ACD_PYTHON").filter(|p| !p.is_empty()) {
        v.push(PathBuf::from(p));
    }
    for d in search_dirs {
        let d = std::slice::from_ref(d);
        if let Some(cli) = find_executable(&[cli], None, d).1 {
            v.extend(sibling_python(&cli));
        }
        if let Some(py) = find_executable(&["python3", "python"], None, d).1 {
            v.push(py);
        }
    }
    let mut seen = Vec::new();
    v.retain(|p| {
        let fresh = !seen.contains(p);
        seen.push(p.clone());
        fresh
    });
    (DetectSource::Path, v)
}

impl Tool for Aviary {
    fn id(&self) -> ToolId {
        ToolId::Aviary
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can `import aviary`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "aviary");
        match cands.into_iter().find(|p| imports_module(p, "aviary")) {
            Some(p) => (src, Some(p)),
            None => (DetectSource::NotFound, None),
        }
    }
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-c",
            "import importlib.metadata as m; print('aviary ' + m.version('aviary'))",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let o = map_overrides(m)?;
        Ok(Deck {
            files: vec![
                ("aviary_overrides.csv".into(), overrides_csv(m, &o)),
                (
                    "run_aviary.py".into(),
                    if m.mission.as_ref().is_some_and(|x| x.propeller) {
                        RUN_SCRIPT_PROP
                    } else {
                        RUN_SCRIPT
                    }
                    .to_string(),
                ),
            ],
            steps: vec![Step {
                label: "aviary mission".into(),
                program: Program::Main,
                args: vec!["run_aviary.py".into()],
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
        let p = dir.join("aviary_results.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let a: AviaryOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Aviary,
            msg: format!("{}: {e}", p.display()),
        })?;
        let ms = m
            .mission
            .as_ref()
            .ok_or_else(|| ToolError::Model("model has no mission summary".into()))?;
        let rows = comparison_rows(m, ms, &a);
        let csv = comparison_csv(&rows, &a);
        let cmp = dir.join("aviary_comparison.csv");
        std::fs::write(&cmp, &csv)
            .map_err(|e| ToolError::io(format!("writing {}", cmp.display()), e))?;
        let mut r = ToolResult::new(ToolId::Aviary);
        for row in &rows {
            r.set_named(&format!("aviary_{}", row.key), row.aviary);
            r.set_named(&format!("avides_{}", row.key), row.avides);
        }
        r.artifacts.push(cmp);
        for f in [
            "aircraft.csv",
            "aviary_overrides.csv",
            "aviary_results.json",
        ] {
            if dir.join(f).exists() {
                r.artifacts.push(dir.join(f));
            }
        }
        if ms.propeller {
            r.notes.push(format!(
                "Aviary {} (Apache-2.0), shipped example large_turboprop_freighter (2DOF mission, optimizer {}) with AVIDES wing, shaft power, propeller diameter, blades and rpm, payload, range, Mach and altitude; Aviary keeps its propeller map, engine deck, gearbox and fuselage",
                a.aviary_version,
                a.optimizer.as_deref().unwrap_or("?")
            ));
        } else {
            r.notes.push(format!(
                "Aviary {} (Apache-2.0), shipped example large_single_aisle_1 with AVIDES wing, thrust, payload, range, Mach and altitude",
                a.aviary_version
            ));
        }
        if !a.converged {
            r.notes.push(
                "Aviary did NOT converge (optimizer failure or range target missed by more than 1 percent): its numbers are the last iterate, not a result"
                    .into(),
            );
        }
        r.notes.push(
            "fuselage, tails and systems are Aviary's example, so empty mass is a trend cross-check only"
                .into(),
        );
        Ok(r)
    }
}

/// `aviary_results.json`, written by `run_aviary.py` from the solved Aviary problem.
#[derive(Debug, serde::Deserialize)]
pub struct AviaryOutput {
    pub aviary_version: String,
    #[serde(default)]
    pub optimizer: Option<String>,
    pub converged: bool,
    pub gross_mass_kg: f64,
    pub operating_mass_kg: f64,
    pub fuel_burn_kg: f64,
    pub block_time_min: f64,
    pub range_nmi: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub avides: f64,
    pub aviary: f64,
    pub note: &'static str,
}

pub fn comparison_rows(m: &AircraftModel, ms: &MissionSummary, a: &AviaryOutput) -> Vec<Row> {
    vec![
        Row {
            key: "gross_mass_kg",
            label: "Gross weight",
            unit: "kg",
            avides: m.mass_total,
            aviary: a.gross_mass_kg,
            note: "Aviary sizes gross mass for the range",
        },
        Row {
            key: "empty_mass_kg",
            label: "Empty weight",
            unit: "kg",
            avides: ms.empty_mass_kg,
            aviary: a.operating_mass_kg,
            note: "Aviary operating mass; example fuselage and systems",
        },
        Row {
            key: "fuel_burn_kg",
            label: "Fuel burn",
            unit: "kg",
            avides: ms.fuel_mass_kg,
            aviary: a.fuel_burn_kg,
            note: "AVIDES fuel includes its reserve factor",
        },
        Row {
            key: "range_nmi",
            label: "Range",
            unit: "nmi",
            avides: ms.range_m.unwrap_or(f64::NAN) / M_PER_NMI,
            aviary: a.range_nmi,
            note: "design range vs range flown by the Aviary mission",
        },
        Row {
            key: "block_time_min",
            label: "Block time",
            unit: "min",
            avides: ms.cruise_time_s.unwrap_or(f64::NAN) / 60.0,
            aviary: a.block_time_min,
            note: "AVIDES counts cruise only; Aviary counts climb, cruise and descent",
        },
    ]
}

/// The comparison as an aligned text table, from a result's `avides_*` / `aviary_*` values.
pub fn table_text(r: &ToolResult) -> String {
    let mut s = format!(
        "{:<14}{:>6}{:>14}{:>14}{:>11}\n",
        "quantity", "unit", "AVIDES", "Aviary", "diff %"
    );
    for (key, label, unit) in TABLE {
        let (Some(a), Some(b)) = (
            r.extra.get(&format!("avides_{key}")),
            r.extra.get(&format!("aviary_{key}")),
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

const TABLE: [(&str, &str, &str); 5] = [
    ("gross_mass_kg", "Gross weight", "kg"),
    ("empty_mass_kg", "Empty weight", "kg"),
    ("fuel_burn_kg", "Fuel burn", "kg"),
    ("range_nmi", "Range", "nmi"),
    ("block_time_min", "Block time", "min"),
];

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The comparison table as CSV text (header plus one row per quantity).
pub fn comparison_csv(rows: &[Row], a: &AviaryOutput) -> String {
    let mut s = String::from(
        "quantity,unit,avides,aviary,difference,difference_percent,aviary_converged,note\n",
    );
    for r in rows {
        let d = r.aviary - r.avides;
        let _ = writeln!(
            s,
            "{},{},{:.3},{:.3},{:.3},{:.2},{},{}",
            csv_field(r.label),
            r.unit,
            r.avides,
            r.aviary,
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

    const EXAMPLE: &str = include_str!("../../tests/data/large_single_aisle_1_FLOPS.csv");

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
            cruise_ld: None,
            power_w: None,
        });
        m
    }

    #[test]
    fn names_exist_in_shipped_example() {
        let names: Vec<&str> = EXAMPLE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split(',').next())
            .collect();
        for o in map_overrides(&model()).unwrap() {
            if o.name == "aircraft:design:cruise_altitude" {
                // defined in aviary/variable_info/variables.py (Aircraft.Design.CRUISE_ALTITUDE);
                // the shipped file leaves it at the default, the script appends it
                assert!(!names.contains(&o.name));
                continue;
            }
            assert!(names.contains(&o.name), "{} is not in the example", o.name);
        }
    }

    #[test]
    fn units_match_the_example_units() {
        // each overridden variable keeps the unit the shipped example uses for it
        for o in map_overrides(&model()).unwrap() {
            if let Some(line) = EXAMPLE
                .lines()
                .find(|l| l.split(',').next() == Some(o.name))
            {
                let unit = line.rsplit(',').next().unwrap().trim();
                assert_eq!(unit, o.unit, "{}", o.name);
            }
        }
    }

    #[test]
    fn values_are_converted() {
        let o = map_overrides(&model()).unwrap();
        let get = |n: &str| {
            o.iter()
                .find(|r| r.name == n)
                .unwrap()
                .value
                .parse::<f64>()
                .unwrap()
        };
        assert!((get("aircraft:design:gross_mass") - 70_000.0 * LBM_PER_KG).abs() < 1e-6);
        assert!((get("aircraft:design:range") - 3000.0).abs() < 1e-9);
        assert!((get("aircraft:design:cruise_altitude") - 35_000.0).abs() < 1.0);
        assert!((get("aircraft:wing:area") - 120.0 * FT2_PER_M2).abs() < 1e-6);
        // 120 kN per engine
        assert!((get("aircraft:engine:scaled_sls_thrust") - 120_000.0 * LBF_PER_N).abs() < 1e-6);
        // 15000 kg of payload at the example's 180 lbm per passenger
        assert_eq!(
            get("aircraft:crew_and_payload:design:num_passengers"),
            184.0
        );
    }

    #[test]
    fn sweep_conversion_is_exact_for_straight_taper() {
        // zero leading-edge sweep and taper 1: quarter chord line is unswept
        assert!(quarter_chord_sweep_deg(0.0, 8.0, 1.0).abs() < 1e-12);
        // a tapered wing with an unswept quarter chord has positive leading-edge sweep
        let le = (4.0_f64 * 0.25 * (1.0 - 0.3) / (9.0 * 1.3))
            .atan()
            .to_degrees();
        assert!(quarter_chord_sweep_deg(le, 9.0, 0.3).abs() < 1e-9);
    }

    const FREIGHTER: &str = include_str!("../../tests/data/large_turboprop_freighter_GASP.csv");

    /// A propeller project: 4 x 4730 hp installed, 4-blade 4.1 m propeller of 3.5 MW at 1020 rpm.
    fn prop_model() -> AircraftModel {
        use crate::prop_case::{PropCase, PropPerf, PropPoint};
        let mut m = model();
        let ms = m.mission.as_mut().unwrap();
        ms.propeller = true;
        ms.thrust_n = None;
        ms.power_w = Some(4.0 * 3.5e6);
        ms.cruise_mach = Some(0.45);
        ms.cruise_altitude_m = Some(6_096.0);
        ms.payload_mass_kg = 19_400.0;
        let perf = PropPerf {
            thrust_n: 21_000.0,
            torque_nm: 32_700.0,
            power_w: 3.5e6,
            ct: 0.39,
            cp: 0.94,
            eta: 0.77,
            j: 1.8,
            converged: true,
        };
        m.propeller = Some(PropCase {
            n_blades: 4,
            radius_m: 2.05,
            hub_radius_m: 0.4,
            polar_kind: "parametric".into(),
            alpha_deg: vec![],
            re_factors: vec![],
            points: vec![PropPoint {
                name: "design".into(),
                speed_ms: 128.6,
                altitude_m: 6_096.0,
                rpm: 1020.0,
                pitch_offset_deg: 0.0,
                rho: 0.66,
                mu: 1.5e-5,
                sound_speed: 316.0,
                avides: perf.clone(),
                avides_plain: perf,
                stations: vec![],
            }],
        });
        m
    }

    fn shipped_names(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split(',').next())
            .collect()
    }

    #[test]
    fn prop_names_exist_in_shipped_freighter() {
        let names = shipped_names(FREIGHTER);
        for o in map_overrides(&prop_model()).unwrap() {
            if o.name == "aircraft:engine:num_fuselage_engines" {
                // defined in aviary/variable_info/variables.py (Aircraft.Engine.NUM_FUSELAGE_ENGINES);
                // the shipped file leaves it at the default, the script appends it
                assert!(!names.contains(&o.name));
                continue;
            }
            assert!(names.contains(&o.name), "{} is not in the example", o.name);
        }
    }

    #[test]
    fn prop_units_match_the_freighter_units() {
        for o in map_overrides(&prop_model()).unwrap() {
            if let Some(line) = FREIGHTER
                .lines()
                .find(|l| l.split(',').next() == Some(o.name))
            {
                let unit = line.rsplit(',').next().unwrap().trim();
                assert_eq!(unit, o.unit, "{}", o.name);
            }
        }
    }

    #[test]
    fn prop_turbine_rpm_is_the_shipped_one() {
        let line = FREIGHTER
            .lines()
            .find(|l| l.starts_with("aircraft:engine:rpm_design,"))
            .unwrap();
        let v: f64 = line.split(',').nth(1).unwrap().trim().parse().unwrap();
        assert_eq!(v, FREIGHTER_TURBINE_RPM);
    }

    #[test]
    fn prop_values_are_converted() {
        let m = prop_model();
        let o = map_overrides(&m).unwrap();
        let get = |n: &str| {
            o.iter()
                .find(|r| r.name == n)
                .unwrap()
                .value
                .parse::<f64>()
                .unwrap()
        };
        assert_eq!(get("aircraft:engine:num_engines"), 4.0);
        // 3.5 MW per engine in horsepower
        assert!(
            (get("aircraft:engine:gearbox:shaft_power_design") - 3.5e6 / 745.699_871_6).abs()
                < 1e-3
        );
        assert!((get("aircraft:engine:propeller:diameter") - 4.1 * FT_PER_M).abs() < 1e-9);
        assert_eq!(get("aircraft:engine:propeller:num_blades"), 4.0);
        // tip speed at 1020 rpm: pi D n / 60 in ft/s
        let tip = std::f64::consts::PI * 4.1 * 1020.0 / 60.0 * FT_PER_M;
        assert!((get("aircraft:engine:propeller:tip_speed_max") - tip).abs() < 1e-9);
        assert!((get("aircraft:engine:gearbox:gear_ratio") - 13_820.0 / 1020.0).abs() < 1e-12);
        // wing loading in lbf/ft2 from mass and area
        assert!(
            (get("aircraft:design:wing_loading")
                - m.mass_total * LBM_PER_KG / (m.area * FT2_PER_M2))
                .abs()
                < 1e-9
        );
        // payload is flown as cargo
        assert!((get("aircraft:crew_and_payload:cargo_mass") - 19_400.0 * LBM_PER_KG).abs() < 1e-6);
        assert_eq!(get("aircraft:crew_and_payload:num_passengers"), 0.0);
        let wl = o
            .iter()
            .find(|r| r.name == "aircraft:engine:wing_locations")
            .unwrap();
        assert_eq!(wl.value, "[0.385;0.385]");
    }

    #[test]
    fn prop_needs_the_propeller_and_symmetric_engines() {
        let mut m = prop_model();
        m.propeller = None;
        let e = map_overrides(&m).unwrap_err().to_string();
        assert!(e.contains("[tools.propeller]"), "{e}");
        // 5 engines cannot sit in symmetric wing pairs
        let mut m = prop_model();
        m.mission.as_mut().unwrap().power_w = Some(5.0 * 3.5e6);
        assert!(map_overrides(&m)
            .unwrap_err()
            .to_string()
            .contains("symmetric"));
        // one engine goes on the fuselage
        let mut m = prop_model();
        m.mission.as_mut().unwrap().power_w = Some(3.5e6);
        let o = map_overrides(&m).unwrap();
        let get = |n: &str| o.iter().find(|r| r.name == n).unwrap().value.clone();
        assert_eq!(get("aircraft:engine:num_fuselage_engines"), "1");
        assert_eq!(get("aircraft:engine:num_wing_engines"), "0");
    }

    #[test]
    fn prop_deck_uses_the_turboprop_script() {
        let d = Aviary
            .build_deck(&prop_model(), &ToolConfig::default())
            .unwrap();
        assert!(d.files[0].1.contains("large_turboprop_freighter_GASP.csv"));
        assert!(d.files[1].1.contains("TurbopropModel"));
        assert!(d.files[1].1.contains("IPOPT"));
        assert!(!d.files[1].1.contains("energy_state_default"));
        // the jet deck still uses the energy-state script
        let j = Aviary.build_deck(&model(), &ToolConfig::default()).unwrap();
        assert!(j.files[1].1.contains("energy_state_default"));
    }

    #[test]
    fn prop_script_names_exist_in_shipped_freighter() {
        // the variables the script reads or rewrites itself exist in the shipped file
        let names = shipped_names(FREIGHTER);
        for n in [
            "aircraft:engine:reference_sls_thrust",
            "aircraft:engine:scale_factor",
            "aircraft:engine:scaled_sls_thrust",
            "aircraft:engine:data_file",
        ] {
            assert!(names.contains(&n), "{n}");
        }
    }

    #[test]
    fn missing_mission_is_refused() {
        let mut m = model();
        m.mission.as_mut().unwrap().propeller = true;
        assert!(map_overrides(&m).is_err());
        let mut m = model();
        m.mission = None;
        assert!(map_overrides(&m).is_err());
        let mut m = model();
        m.mission.as_mut().unwrap().range_m = None;
        assert!(map_overrides(&m).is_err());
    }

    #[test]
    fn deck_has_overrides_and_script() {
        let d = Aviary.build_deck(&model(), &ToolConfig::default()).unwrap();
        assert_eq!(d.files.len(), 2);
        assert!(!d.first_incomplete());
        let csv = &d.files[0].1;
        assert!(csv.contains("aircraft:wing:area,"));
        assert!(csv
            .lines()
            .filter(|l| !l.starts_with('#'))
            .all(|l| l.split(',').count() == 3));
        assert_eq!(d.steps[0].args, vec!["run_aviary.py"]);
    }

    #[test]
    fn comparison_table_values_and_csv() {
        let m = model();
        let a = AviaryOutput {
            aviary_version: "1.0.1".into(),
            converged: true,
            gross_mass_kg: 77_000.0,
            operating_mass_kg: 44_000.0,
            fuel_burn_kg: 19_000.0,
            block_time_min: 410.0,
            range_nmi: 3000.0,
            optimizer: None,
        };
        let rows = comparison_rows(&m, m.mission.as_ref().unwrap(), &a);
        assert_eq!(rows.len(), 5);
        let csv = comparison_csv(&rows, &a);
        assert!(csv.starts_with("quantity,unit,avides,aviary,"));
        assert!(csv.contains("Gross weight,kg,70000.000,77000.000,7000.000,10.00,true,"));
        assert!(csv.contains("Block time,min,360.000,410.000,50.000,13.89,true,"));
        // the note with a comma is quoted
        assert!(
            csv.contains("\"AVIDES counts cruise only; Aviary counts climb, cruise and descent\"")
        );
    }
}
