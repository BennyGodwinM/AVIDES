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

/// CFD run options (used by the SU2 and OpenFOAM hooks).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CfdOptions {
    /// Freestream Mach number. Zero: derive from the model's speed and altitude.
    pub mach: f64,
    /// Angles of attack (deg) of the polar sweep; one solver run each (3 or more fit a polar).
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
    /// SU2 only: take CD0 and k1 from the Euler surface pressures (needs a nose-resolving mesh;
    /// gated against unphysical results). Default false: the hybrid polar takes CD0 from the
    /// friction and form-factor buildup and k1 from the span loading of the CFD solution.
    pub euler_drag: bool,
    /// OpenFOAM only: mesh with snappyHexMesh and grow prism layers on the wing whose first cell
    /// height gives `target_y_plus` (a hex-dominant mesh instead of the Gmsh tetrahedra).
    pub boundary_layer: bool,
    /// Target wall y+ of the first prism cell (30 suits wall functions, about 1 resolves the wall).
    pub target_y_plus: f64,
    /// Extra snappyHexMesh refinement levels (each halves the cell size) on highly curved wing
    /// surface, i.e. the leading edge, and along its feature edges; 0 refines nothing extra.
    pub curvature_levels: u32,
    /// Extra refinement levels in boxes along the leading edge (layered OpenFOAM mesh), 0 = off.
    pub le_levels: u32,
    /// Extra refinement levels in boxes along the trailing edge and near wake, 0 = off.
    pub te_levels: u32,
    /// OpenFOAM layered mesh: solve in parallel on this many MPI ranks (decomposePar, mpirun,
    /// reconstructPar); 1 = serial. Needs `mpirun` on the PATH.
    pub mpi_ranks: u32,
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
            euler_drag: false,
            boundary_layer: false,
            target_y_plus: 30.0,
            curvature_levels: 2,
            le_levels: 0,
            te_levels: 0,
            mpi_ranks: 1,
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
    /// Horizontal tail volume coefficient S_h l_h / (S c_mac) (AVL stability, OpenVSP).
    pub htail_volume: f64,
    /// Vertical tail volume coefficient S_v l_v / (S b).
    pub vtail_volume: f64,
    /// Tail arm (wing quarter-MAC to tail quarter-chord) as a fraction of the wing span.
    pub tail_arm_span_frac: f64,
    /// Horizontal tail aspect ratio.
    pub htail_aspect_ratio: f64,
    /// Vertical tail aspect ratio (of the single fin).
    pub vtail_aspect_ratio: f64,
    /// Tail taper ratio (both tails).
    pub tail_taper: f64,
    /// Centre of gravity as a fraction of the wing mean aerodynamic chord, measured from the
    /// MAC leading edge. Used for the static margin.
    pub cg_frac_mac: f64,
    /// Wing dihedral (deg), used by the vortex-lattice and OpenVSP models.
    pub dihedral_deg: f64,
    /// Wing section: four-digit NACA code ("2412"); empty derives "00tt" from thickness_ratio.
    pub airfoil_naca: String,
    /// FLOWUnsteady only: write a hover-to-cruise transition (tilting rotors, vehicle accelerating
    /// from rest) instead of steady forward flight.
    pub flowunsteady_transition: bool,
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
            htail_volume: 0.7,
            vtail_volume: 0.05,
            tail_arm_span_frac: 0.5,
            htail_aspect_ratio: 4.0,
            vtail_aspect_ratio: 1.5,
            tail_taper: 0.6,
            cg_frac_mac: 0.25,
            dihedral_deg: 0.0,
            airfoil_naca: String::new(),
            flowunsteady_transition: false,
        }
    }
}

/// XFOIL polar options.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AirfoilOptions {
    /// Reynolds number. Zero: derive from the model's speed, altitude and mean chord.
    pub reynolds: f64,
    /// Mach number. Zero: derive from the model's speed (capped at 0.7: XFOIL is subsonic).
    pub mach: f64,
    pub alpha_start_deg: f64,
    pub alpha_end_deg: f64,
    pub alpha_step_deg: f64,
    /// e^N transition criterion (9 = average wind tunnel, 12 = clean tunnel).
    pub n_crit: f64,
    /// Viscous iteration limit per point.
    pub iterations: u32,
}

impl Default for AirfoilOptions {
    fn default() -> Self {
        AirfoilOptions {
            reynolds: 0.0,
            mach: 0.0,
            alpha_start_deg: -4.0,
            alpha_end_deg: 20.0,
            alpha_step_deg: 1.0,
            n_crit: 9.0,
            iterations: 200,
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
    pub openfoam: ToolConfig,
    pub avl: ToolConfig,
    pub xfoil: ToolConfig,
    pub openvsp: ToolConfig,
    pub aviary: ToolConfig,
    pub pynastran: ToolConfig,
    pub code_aster: ToolConfig,
    pub ccblade: ToolConfig,
    pub qblade: ToolConfig,
    pub tigl: ToolConfig,
    pub cadquery: ToolConfig,
    pub flowunsteady: ToolConfig,
    pub rcaide: ToolConfig,
    /// Propeller of the CCBlade cross-check: a `[tools.propeller]` table with the keys of an
    /// `acd prop` file (`[design]`, `[[points]]`, `[airfoil]`, `constant_speed`).
    pub propeller: Option<toml::Table>,
    pub airfoil: AirfoilOptions,
    pub cfd: CfdOptions,
    pub inputs: ModelInputs,
    /// Parent of the per-run work directories (default: the system temp directory).
    pub work_root: Option<PathBuf>,
    /// Keep work directories after a run (they are never deleted automatically anyway;
    /// this only controls whether the UI should offer cleanup).
    pub keep_workdirs: bool,
    /// What the project file asked for that changes what a tool runs (see [`ProjectRequest`]).
    #[serde(skip)]
    pub project_requests: Vec<ProjectRequest>,
    /// Fingerprints of requests the user has accepted on this computer.
    #[serde(skip)]
    pub trusted: Vec<String>,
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
            ToolId::Openfoam => &self.openfoam,
            ToolId::Avl => &self.avl,
            ToolId::Xfoil => &self.xfoil,
            ToolId::Openvsp => &self.openvsp,
            ToolId::Aviary => &self.aviary,
            ToolId::Pynastran => &self.pynastran,
            ToolId::CodeAster => &self.code_aster,
            ToolId::Ccblade => &self.ccblade,
            ToolId::Qblade => &self.qblade,
            ToolId::Tigl => &self.tigl,
            ToolId::Cadquery => &self.cadquery,
            ToolId::Flowunsteady => &self.flowunsteady,
            ToolId::Rcaide => &self.rcaide,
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
            ToolId::Openfoam => &mut self.openfoam,
            ToolId::Avl => &mut self.avl,
            ToolId::Xfoil => &mut self.xfoil,
            ToolId::Openvsp => &mut self.openvsp,
            ToolId::Aviary => &mut self.aviary,
            ToolId::Pynastran => &mut self.pynastran,
            ToolId::CodeAster => &mut self.code_aster,
            ToolId::Ccblade => &mut self.ccblade,
            ToolId::Qblade => &mut self.qblade,
            ToolId::Tigl => &mut self.tigl,
            ToolId::Cadquery => &mut self.cadquery,
            ToolId::Flowunsteady => &mut self.flowunsteady,
            ToolId::Rcaide => &mut self.rcaide,
        }
    }

    /// Read the optional `[tools]` table of a project file (all defaults when absent).
    ///
    /// A project file never chooses which program runs: `path` and `helper_path` found in it are
    /// dropped (see [`ToolSettings::executable_overrides`]) so that opening a downloaded or synced
    /// project and pressing Run cannot start a program the file names. Executable paths come from
    /// the per-user settings file and `PATH` only.
    pub fn from_project_toml(text: &str) -> Result<ToolSettings, ToolError> {
        let table: toml::Table =
            toml::from_str(text).map_err(|e| ToolError::Settings(e.to_string()))?;
        match table.get("tools") {
            None => Ok(ToolSettings::default()),
            Some(v) => ToolSettings::from_tools_value(v),
        }
    }

    /// Settings from an already parsed `[tools]` value of a project, with the executable paths
    /// of the file dropped (see [`ToolSettings::from_project_toml`]).
    pub fn from_tools_value(v: &toml::Value) -> Result<ToolSettings, ToolError> {
        let mut s: ToolSettings = v
            .clone()
            .try_into()
            .map_err(|e: toml::de::Error| ToolError::Settings(e.to_string()))?;
        for id in ToolId::ALL {
            let c = s.config_mut(id);
            c.path = None;
            c.helper_path = None;
            // The user's own choice: `ACD_TOOLS_<NAME>_PATH` and `ACD_TOOLS_<NAME>_HELPER_PATH`,
            // for example `ACD_TOOLS_CALCULIX_PATH=C:\ccx\ccx.exe`.
            let name = format!("{id:?}").to_uppercase();
            let env = |suffix: &str| {
                std::env::var_os(format!("ACD_TOOLS_{name}_{suffix}"))
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            };
            c.path = env("PATH");
            c.helper_path = env("HELPER_PATH");
        }
        s.project_requests = ToolId::ALL
            .iter()
            .filter_map(|&id| ProjectRequest::of(id, s.config(id)))
            .collect();
        Ok(s)
    }

    /// The `path` / `helper_path` entries a project file sets under `[tools.*]`. They are ignored
    /// by [`ToolSettings::from_project_toml`]; list them to tell the user why.
    pub fn executable_overrides(text: &str) -> Vec<String> {
        let Ok(table) = toml::from_str::<toml::Table>(text) else {
            return vec![];
        };
        let Some(toml::Value::Table(tools)) = table.get("tools") else {
            return vec![];
        };
        let mut out = vec![];
        for (name, v) in tools {
            if let toml::Value::Table(t) = v {
                for key in ["path", "helper_path"] {
                    if let Some(toml::Value::String(p)) = t.get(key) {
                        out.push(format!("[tools.{name}] {key} = \"{p}\""));
                    }
                }
            }
        }
        out
    }

    /// The project-file request for `id` that has not been accepted, if any. A run is refused
    /// while there is one. `ACD_TRUST_PROJECT_TOOLS=1` accepts everything (scripts and CI).
    pub fn blocked(&self, id: ToolId) -> Option<&ProjectRequest> {
        if std::env::var("ACD_TRUST_PROJECT_TOOLS").is_ok_and(|v| v == "1") {
            return None;
        }
        self.project_requests
            .iter()
            .find(|r| r.tool == id && !self.trusted.contains(&r.fingerprint()))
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

/// Settings in a project file that decide what an external program does: extra command-line
/// arguments, commands typed into it, and the template deck it reads (some decks are scripts).
/// A project file from someone else must not choose these without the user agreeing.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectRequest {
    pub tool: ToolId,
    /// One readable line per setting.
    pub lines: Vec<String>,
    template: Option<PathBuf>,
}

impl ProjectRequest {
    fn of(tool: ToolId, c: &ToolConfig) -> Option<ProjectRequest> {
        let name = tool.to_string();
        let mut lines = Vec::new();
        if let Some(t) = &c.template {
            lines.push(format!("[tools.{name}] template = {:?}", t.display()));
        }
        if !c.commands.is_empty() {
            lines.push(format!("[tools.{name}] commands = {:?}", c.commands));
        }
        if !c.extra_args.is_empty() {
            lines.push(format!("[tools.{name}] extra_args = {:?}", c.extra_args));
        }
        (!lines.is_empty()).then(|| ProjectRequest {
            tool,
            lines,
            template: c.template.clone(),
        })
    }

    /// Changes when a setting or the content of the template changes, so an accepted project
    /// asks again after either is edited.
    pub fn fingerprint(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for l in &self.lines {
            h.update(l.as_bytes());
            h.update([0]);
        }
        if let Some(t) = &self.template {
            let mut files = if t.is_dir() {
                std::fs::read_dir(t)
                    .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
                    .unwrap_or_default()
            } else {
                vec![t.clone()]
            };
            files.sort();
            for f in files {
                h.update(f.display().to_string().as_bytes());
                h.update(std::fs::read(&f).unwrap_or_default());
                h.update([0]);
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}
