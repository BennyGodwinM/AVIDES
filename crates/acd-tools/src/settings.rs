//! Persistent settings: executable paths, timeouts, enabled flags, model inputs.
//!
//! Stored in the project file under `[tools]`, for example:
//!
//! ```toml
//! [tools]
//! keep_workdirs = true
//! [tools.calculix]
//! path = "C:/ccx/ccx_2.21.exe"
//! timeout_s = 300
//! [tools.inputs]
//! aspect_ratio = 9.0
//! taper = 0.35
//! ```

use crate::error::ToolError;
use crate::ToolId;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Extract a number from the tool log: the last line containing `after` (case-insensitive)
/// gives the first number following it. `name` fills a typed result field when it is one of
/// `tip_deflection_m`, `max_stress_pa`, `flutter_speed_ms`, `divergence_speed_ms`, `cl`, `cd`,
/// `trim_alpha_deg`; otherwise it goes into `ToolResult::extra`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScanRule {
    pub name: String,
    pub after: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ToolConfig {
    pub enabled: bool,
    /// Executable (or a directory containing it). Empty: search PATH.
    pub path: Option<PathBuf>,
    pub timeout_s: u64,
    /// Template deck with `{{placeholders}}` replacing the generated primary input
    /// (ASWING .asw, MBDyn .mbd, DUST geometry component file).
    pub template: Option<PathBuf>,
    /// ASWING only: lines sent to the interactive prompt (stdin).
    pub commands: Vec<String>,
    /// Extra command-line arguments appended to the main run step.
    pub extra_args: Vec<String>,
    /// Extra log-scanning rules.
    pub scan: Vec<ScanRule>,
    /// Second program a tool needs besides its solver (SU2: the Gmsh mesher). A file or a
    /// directory; empty means search PATH.
    pub helper_path: Option<PathBuf>,
}

impl Default for ToolConfig {
    fn default() -> Self {
        ToolConfig {
            enabled: true,
            path: None,
            timeout_s: 600,
            template: None,
            commands: vec![],
            extra_args: vec![],
            scan: vec![],
            helper_path: None,
        }
    }
}

/// CFD run options (used by the SU2 hook).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CfdOptions {
    /// Freestream Mach number. Zero: derive from the model's speed and altitude.
    pub mach: f64,
    /// Angles of attack (deg) of the polar sweep; one SU2 run each (3 or more fit a polar).
    pub alphas_deg: Vec<f64>,
    /// Maximum solver iterations per angle of attack.
    pub iterations: u32,
    /// Surface elements along the mean chord (mesh fineness).
    pub chord_elements: u32,
    /// Farfield distance in mean chords.
    pub farfield_chords: f64,
    /// Add an estimated skin-friction drag (flat plate with form factor) to the inviscid
    /// pressure drag, because the Euler solution has no boundary layer.
    pub add_friction: bool,
}

impl Default for CfdOptions {
    fn default() -> Self {
        CfdOptions {
            mach: 0.0,
            alphas_deg: vec![0.0, 2.0, 4.0],
            iterations: 400,
            chord_elements: 24,
            farfield_chords: 15.0,
            add_friction: true,
        }
    }
}

/// Geometry and material inputs not present in the sizing project.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModelInputs {
    pub aspect_ratio: f64,
    pub taper: f64,
    /// Leading-edge sweep (deg).
    pub sweep_le_deg: f64,
    /// Thickness-to-chord ratio of the structural box.
    pub thickness_ratio: f64,
    /// Structural box width as a fraction of local chord.
    pub box_width_frac: f64,
    /// Elastic axis position (fraction of chord).
    pub elastic_axis: f64,
    pub youngs_modulus_pa: f64,
    pub poisson: f64,
    pub material_density: f64,
    /// Multiplier on E for the equivalent solid rectangular beam (crude idealisation).
    pub stiffness_factor: f64,
    pub load_factor: f64,
    pub speed_ms: f64,
    pub altitude_m: f64,
    /// Beam stations per half wing.
    pub n_elements: usize,
}

impl Default for ModelInputs {
    fn default() -> Self {
        ModelInputs {
            aspect_ratio: 8.0,
            taper: 0.4,
            sweep_le_deg: 0.0,
            thickness_ratio: 0.12,
            box_width_frac: 0.5,
            elastic_axis: 0.4,
            youngs_modulus_pa: 70.0e9,
            poisson: 0.33,
            material_density: 2700.0,
            stiffness_factor: 1.0,
            load_factor: 1.0,
            speed_ms: 60.0,
            altitude_m: 0.0,
            n_elements: 10,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ToolSettings {
    pub aswing: ToolConfig,
    pub dust: ToolConfig,
    pub mbdyn: ToolConfig,
    pub mystran: ToolConfig,
    pub calculix: ToolConfig,
    pub su2: ToolConfig,
    pub cfd: CfdOptions,
    pub inputs: ModelInputs,
    /// Parent of the per-run work directories (default: the system temp directory).
    pub work_root: Option<PathBuf>,
    /// Keep work directories after a run (they are never deleted automatically anyway;
    /// this only controls whether the UI should offer cleanup).
    pub keep_workdirs: bool,
}

impl ToolSettings {
    pub fn config(&self, id: ToolId) -> &ToolConfig {
        match id {
            ToolId::Aswing => &self.aswing,
            ToolId::Dust => &self.dust,
            ToolId::Mbdyn => &self.mbdyn,
            ToolId::Mystran => &self.mystran,
            ToolId::Calculix => &self.calculix,
            ToolId::Su2 => &self.su2,
        }
    }
    pub fn config_mut(&mut self, id: ToolId) -> &mut ToolConfig {
        match id {
            ToolId::Aswing => &mut self.aswing,
            ToolId::Dust => &mut self.dust,
            ToolId::Mbdyn => &mut self.mbdyn,
            ToolId::Mystran => &mut self.mystran,
            ToolId::Calculix => &mut self.calculix,
            ToolId::Su2 => &mut self.su2,
        }
    }

    /// Read the optional `[tools]` table of a project file (all defaults when absent).
    pub fn from_project_toml(text: &str) -> Result<ToolSettings, ToolError> {
        let table: toml::Table =
            toml::from_str(text).map_err(|e| ToolError::Settings(e.to_string()))?;
        match table.get("tools") {
            None => Ok(ToolSettings::default()),
            Some(v) => v
                .clone()
                .try_into()
                .map_err(|e: toml::de::Error| ToolError::Settings(e.to_string())),
        }
    }

    /// Standalone settings file text (TOML) under a `[tools]` table.
    pub fn to_toml(&self) -> Result<String, ToolError> {
        let mut t = toml::Table::new();
        t.insert(
            "tools".into(),
            toml::Value::try_from(self).map_err(|e| ToolError::Settings(e.to_string()))?,
        );
        toml::to_string_pretty(&t).map_err(|e| ToolError::Settings(e.to_string()))
    }
}
