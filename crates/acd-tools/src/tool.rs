//! The `Tool` trait, deck description and installation detection.

use crate::error::ToolError;
use crate::model::AircraftModel;
use crate::result::ToolResult;
use crate::runner::{run_process, RunSpec};
use crate::settings::ToolConfig;
use crate::ToolId;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Marker that generated template decks contain where the user must supply content.
pub const FILL_MARKER: &str = "@@FILL@@";

/// How far the input format has been checked against the authoritative documentation.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    /// Input cards checked against the manual (see per-card source comments); runs unmodified.
    Documented,
    /// Some cards verified, others follow the solver's documented convention but were not
    /// confirmed against a primary source in this build.
    Partial,
    /// Only a skeleton: the user completes it (and the run is refused until they do).
    TemplateOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Program {
    /// The configured/detected executable.
    Main,
    /// Another executable in the same directory as the main one (e.g. `dust_pre`).
    Sibling(String),
    /// A helper program found through `helper_path` or PATH (SU2's mesher Gmsh).
    Named(String),
}

#[derive(Clone, Debug)]
pub struct Step {
    pub label: String,
    pub program: Program,
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Deck {
    /// (file name relative to the work directory, contents)
    pub files: Vec<(String, String)>,
    pub steps: Vec<Step>,
}

impl Deck {
    pub fn write_to(&self, dir: &Path) -> Result<(), ToolError> {
        for (name, text) in &self.files {
            let p = dir.join(name);
            std::fs::write(&p, text)
                .map_err(|e| ToolError::io(format!("writing {}", p.display()), e))?;
        }
        Ok(())
    }

    pub fn first_incomplete(&self) -> bool {
        self.files.iter().any(|(_, t)| t.contains(FILL_MARKER))
            || self
                .steps
                .iter()
                .any(|s| s.stdin.as_deref().is_some_and(|t| t.contains(FILL_MARKER)))
    }
}

pub trait Tool: Send + Sync {
    fn id(&self) -> ToolId;
    /// Executable names to look for (without directory).
    fn executable_names(&self) -> &'static [&'static str];
    /// Arguments that make the program print its version and exit, where such a flag exists.
    fn version_args(&self) -> Option<&'static [&'static str]> {
        None
    }
    fn verification(&self) -> Verification;
    /// Build the input deck(s) and the command sequence. Pure: touches no files.
    fn build_deck(&self, model: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError>;
    /// Like [`Tool::build_deck`] with the shared CFD options; only SU2 uses them.
    fn build_deck_with(
        &self,
        model: &AircraftModel,
        cfg: &ToolConfig,
        _cfd: &crate::CfdOptions,
    ) -> Result<Deck, ToolError> {
        self.build_deck(model, cfg)
    }
    /// Like [`Tool::parse_results`] with the shared CFD options.
    fn parse_results_with(
        &self,
        workdir: &Path,
        log: &[String],
        model: &AircraftModel,
        _cfd: &crate::CfdOptions,
    ) -> Result<ToolResult, ToolError> {
        self.parse_results(workdir, log, model)
    }
    /// Like [`Tool::build_deck`] with the airfoil options; only XFOIL uses them.
    fn build_deck_airfoil(
        &self,
        model: &AircraftModel,
        cfg: &ToolConfig,
        _o: &crate::AirfoilOptions,
    ) -> Result<Deck, ToolError> {
        self.build_deck(model, cfg)
    }
    /// Like [`Tool::parse_results`] with the airfoil options.
    fn parse_airfoil(
        &self,
        workdir: &Path,
        model: &AircraftModel,
        _o: &crate::AirfoilOptions,
    ) -> Result<ToolResult, ToolError> {
        self.parse_results(workdir, &[], model)
    }
    /// Parse results from the work directory and the captured log.
    fn parse_results(
        &self,
        workdir: &Path,
        log: &[String],
        model: &AircraftModel,
    ) -> Result<ToolResult, ToolError>;
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectSource {
    Configured,
    Path,
    NotFound,
}

#[derive(Clone, Debug, Serialize)]
pub struct Detection {
    pub tool: ToolId,
    pub enabled: bool,
    pub found: bool,
    pub source: DetectSource,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub verification: Verification,
}

fn is_exec(p: &Path) -> bool {
    let Ok(md) = std::fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        md.is_file() && md.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        md.is_file()
    }
}

fn candidates(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    for n in names {
        let p = dir.join(n);
        if is_exec(&p) {
            return Some(p);
        }
        if cfg!(windows) {
            let p = dir.join(format!("{n}.exe"));
            if is_exec(&p) {
                return Some(p);
            }
        }
    }
    None
}

/// Locate an executable: configured file/directory first, then the given search directories.
pub fn find_executable(
    names: &[&str],
    configured: Option<&Path>,
    search_dirs: &[PathBuf],
) -> (DetectSource, Option<PathBuf>) {
    if let Some(c) = configured.filter(|c| !c.as_os_str().is_empty()) {
        if c.is_dir() {
            if let Some(p) = candidates(c, names) {
                return (DetectSource::Configured, Some(p));
            }
        } else if is_exec(c) {
            return (DetectSource::Configured, Some(c.to_path_buf()));
        }
        // a configured but invalid path does not fall back silently
        return (DetectSource::NotFound, None);
    }
    for d in search_dirs {
        if let Some(p) = candidates(d, names) {
            return (DetectSource::Path, Some(p));
        }
    }
    (DetectSource::NotFound, None)
}

/// Folders searched for the external programs: PATH first, then the copies shipped next to the
/// app (`tools\su2`, `tools\gmsh` in the installer and the zip). A program on PATH or one
/// configured by path therefore always wins over the bundled one.
pub fn path_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|v: OsString| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        dirs.extend(bundled_dirs(&exe_dir));
    }
    dirs
}

/// The folders under `<app folder>\tools` that hold bundled programs.
pub fn bundled_dirs(app_dir: &Path) -> Vec<PathBuf> {
    ["su2", "gmsh", "avl", "xfoil"]
        .iter()
        .map(|n| app_dir.join("tools").join(n))
        .collect()
}

/// Detect an installation. `probe_version` runs the tool's version flag (3 s timeout).
pub fn detect(
    tool: &dyn Tool,
    cfg: &ToolConfig,
    search_dirs: &[PathBuf],
    probe_version: bool,
) -> Detection {
    let (source, path) = find_executable(tool.executable_names(), cfg.path.as_deref(), search_dirs);
    let mut version = None;
    if let (true, Some(p), Some(args)) = (probe_version, path.as_ref(), tool.version_args()) {
        let spec = RunSpec {
            program: p.clone(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: std::env::temp_dir(),
            stdin: None,
            timeout: Duration::from_secs(3),
        };
        if let Ok(o) = run_process(&spec, &AtomicBool::new(false), |_, _| {}) {
            version = o
                .log
                .iter()
                .map(|l| l.trim())
                .find(|l| !l.is_empty())
                .map(|l| l.chars().take(120).collect());
        }
    }
    Detection {
        tool: tool.id(),
        enabled: cfg.enabled,
        found: path.is_some(),
        source,
        path,
        version,
        verification: tool.verification(),
    }
}

#[cfg(test)]
mod bundled_tests {
    use super::*;

    #[test]
    fn bundled_dirs_are_searched_after_path() {
        let d = bundled_dirs(Path::new("/app"));
        assert_eq!(d[0], Path::new("/app/tools/su2"));
        assert_eq!(d[1], Path::new("/app/tools/gmsh"));
        assert_eq!(d[2], Path::new("/app/tools/avl"));
        assert_eq!(d[3], Path::new("/app/tools/xfoil"));
        // a bundled program is found when its folder is in the search list
        let dir = std::env::temp_dir().join(format!("acd-bundled-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools/su2")).unwrap();
        let exe = dir.join("tools/su2/SU2_CFD");
        std::fs::write(&exe, "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let (src, found) = find_executable(&["SU2_CFD"], None, &bundled_dirs(&dir));
        assert_eq!(src, DetectSource::Path);
        assert_eq!(found.unwrap(), exe);
    }
}
