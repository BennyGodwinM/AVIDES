//! Propeller project file (`prop.toml`) read by the CLI and the UI.
use crate::bemt::Condition;
use crate::design::{DesignSpec, Target};
use crate::polar::Polar;
use crate::{PropError, Result};
use serde::{Deserialize, Serialize};

/// A named operating point: altitude, speed and either rpm and power, or rpm only.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub altitude_m: f64,
    #[serde(default)]
    pub delta_isa: f64,
    /// True airspeed, m/s.
    pub speed: f64,
    pub rpm: f64,
}

impl Point {
    pub fn condition(&self) -> Condition {
        Condition::isa(self.altitude_m, self.delta_isa, self.speed, self.rpm)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignInput {
    pub n_blades: usize,
    pub diameter: f64,
    #[serde(default = "hub")]
    pub hub_ratio: f64,
    /// Design point (`speed`, `altitude_m`, `rpm`).
    pub point: Point,
    #[serde(default)]
    pub thrust: Option<f64>,
    #[serde(default)]
    pub power: Option<f64>,
    #[serde(default)]
    pub cl_design: Option<f64>,
    #[serde(default = "ns")]
    pub n_stations: usize,
    #[serde(default = "mc")]
    pub max_chord_ratio: f64,
}
fn hub() -> f64 {
    0.15
}
fn ns() -> usize {
    21
}
fn mc() -> f64 {
    0.30
}

/// `[airfoil]`: parametric (default), or `polar_file` (XFOIL save file or alpha,cl,cd CSV).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirfoilInput {
    #[serde(default)]
    pub polar_file: Option<String>,
    /// Several XFOIL save files at different Reynolds numbers (each needs its `Re =` header).
    #[serde(default)]
    pub polar_files: Vec<String>,
    #[serde(default)]
    pub re_ref: f64,
    #[serde(default)]
    pub parametric: Option<crate::polar::ParametricPolar>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropFile {
    pub design: DesignInput,
    #[serde(default)]
    pub airfoil: AirfoilInput,
    /// Extra points to analyse (static, take-off, climb, cruise ...). Fixed pitch unless
    /// `constant_speed` is true (pitch trimmed to absorb the design power).
    #[serde(default)]
    pub points: Vec<Point>,
    #[serde(default)]
    pub constant_speed: bool,
    #[serde(default)]
    pub noise: NoiseInput,
    /// Optional design-space sweep (`acd prop --sweep`, Sweep button in the UI).
    #[serde(default)]
    pub sweep: Option<SweepInput>,
}

/// `[sweep]`: designs one propeller per combination at the design point and compares efficiency,
/// tip Mach number and noise. Missing lists fall back to the design values.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SweepInput {
    pub diameters_m: Vec<f64>,
    pub rpms: Vec<f64>,
    pub blades: Vec<usize>,
    /// Combinations above this helical tip Mach number are marked infeasible (default 0.85).
    pub max_tip_mach: Option<f64>,
}

/// `[noise]`: observer arc for tonal and broadband noise, and the certification check.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NoiseInput {
    /// Arc radius from the hub, m.
    pub distance_m: f64,
    /// Name of the `[[points]]` entry the noise is computed at (default: the design point).
    pub point: Option<String>,
    pub harmonics: usize,
    /// Maximum take-off mass for the FAR 36 App. G and ICAO Annex 16 limits, kg.
    pub mtow_kg: Option<f64>,
    /// Overhead height for the flyover level, m (default 300 m, the ICAO Chapter 6 height).
    pub flyover_height_m: f64,
}

impl Default for NoiseInput {
    fn default() -> Self {
        NoiseInput {
            distance_m: 30.0,
            point: None,
            harmonics: 6,
            mtow_kg: None,
            flyover_height_m: 300.0,
        }
    }
}

impl PropFile {
    pub fn from_toml(text: &str) -> Result<PropFile> {
        toml::from_str(text).map_err(|e| PropError::Parse(e.to_string()))
    }

    /// Resolve the polar; `read` loads a file by path (so the UI and CLI can differ).
    pub fn polar(&self, read: impl Fn(&str) -> std::io::Result<String>) -> Result<Polar> {
        if !self.airfoil.polar_files.is_empty() {
            let mut v = vec![];
            for f in &self.airfoil.polar_files {
                let text = read(f).map_err(|e| PropError::Parse(format!("{f}: {e}")))?;
                match Polar::from_xfoil_text(&text)? {
                    Polar::Table(t) => v.push(t),
                    _ => unreachable!(),
                }
            }
            let p = Polar::TableSet(v);
            p.validate()?;
            return Ok(p);
        }
        if let Some(f) = &self.airfoil.polar_file {
            let text = read(f).map_err(|e| PropError::Parse(format!("{f}: {e}")))?;
            let p = if f.to_ascii_lowercase().ends_with(".csv") {
                Polar::from_csv(&text, self.airfoil.re_ref)?
            } else {
                Polar::from_xfoil_text(&text)?
            };
            return Ok(p);
        }
        Ok(self
            .airfoil
            .parametric
            .clone()
            .map(Polar::Parametric)
            .unwrap_or_default())
    }

    pub fn design_spec(&self, polar: Polar) -> Result<DesignSpec> {
        let d = &self.design;
        let target = match (d.thrust, d.power) {
            (Some(t), None) => Target::Thrust(t),
            (None, Some(p)) => Target::Power(p),
            _ => {
                return Err(PropError::Invalid(
                    "[design] needs exactly one of thrust (N) or power (W)".into(),
                ))
            }
        };
        Ok(DesignSpec {
            n_blades: d.n_blades,
            diameter: d.diameter,
            hub_ratio: d.hub_ratio,
            condition: d.point.condition(),
            target,
            cl_design: d.cl_design,
            polar,
            n_stations: d.n_stations,
            max_chord_ratio: d.max_chord_ratio,
            t_c_root: 0.18,
            t_c_tip: 0.07,
        })
    }
}
