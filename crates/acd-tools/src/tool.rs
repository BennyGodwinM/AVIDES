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
pub const FILL_MARKER: &str = "__FILL__";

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
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| ToolError::io(format!("creating {}", parent.display()), e))?;
            }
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
    /// Extra environment variables the program needs when it is started (OpenFOAM needs
    /// `WM_PROJECT_DIR` to find its `etc` files). Empty by default.
    fn environment(&self, _exe: &Path) -> Vec<(String, String)> {
        Vec::new()
    }
    /// Find the program to run. The default looks for [`Tool::executable_names`] (configured
    /// file or directory first, then the search directories). A tool whose "executable" is an
    /// interpreter that must also have a package installed (Aviary) overrides this.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        find_executable(self.executable_names(), cfg.path.as_deref(), search_dirs)
    }
    /// Build the input deck(s) and the command sequence. Pure: touches no files.
    fn build_deck(&self, model: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError>;
    /// Like [`Tool::build_deck`] with the shared CFD options; only the CFD tools use them.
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

/// Folders searched for the external programs: PATH first, then the copies shipped with the app
/// (Windows: `tools\su2`, `tools\gmsh` next to the exe; macOS: `Contents/Resources/tools/*/bin`),
/// then on macOS the Homebrew prefixes (an app started from Finder gets a minimal PATH). A program
/// on PATH or configured by path therefore always wins over the bundled one.
pub fn path_dirs() -> Vec<PathBuf> {
    let exe = std::env::current_exe().ok();
    search_dirs(
        exe.as_deref(),
        std::env::var_os("PATH"),
        cfg!(target_os = "macos"),
    )
}

/// The folders under `<app folder>\tools` that hold bundled programs.
pub fn bundled_dirs(app_dir: &Path) -> Vec<PathBuf> {
    ["su2", "gmsh", "avl", "xfoil"]
        .iter()
        .map(|n| app_dir.join("tools").join(n))
        .collect()
}

/// Bundled tool directories for an executable inside `Contents/MacOS` of an app bundle.
pub fn macos_bundled_dirs(exe: &Path) -> Vec<PathBuf> {
    let Some(contents) = exe.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    let root = contents.join("Resources").join("tools");
    ["su2/bin", "gmsh/bin"]
        .iter()
        .map(|d| root.join(d))
        .collect()
}

/// Pure form of [`path_dirs`] so the order can be tested on any platform.
pub fn search_dirs(exe: Option<&Path>, path_env: Option<OsString>, macos: bool) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path_env
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if let Some(exe) = exe {
        if macos {
            dirs.extend(macos_bundled_dirs(exe));
        } else if let Some(app_dir) = exe.parent() {
            dirs.extend(bundled_dirs(app_dir));
        }
    }
    if macos {
        for d in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let d = PathBuf::from(d);
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    dirs
}

/// The first line `exe` prints for the tool's version flag (3 s timeout); `None` if the tool has
/// no such flag or did not answer.
pub fn probe_version(tool: &dyn Tool, exe: &Path) -> Option<String> {
    let args = tool.version_args()?;
    let spec = RunSpec {
        program: exe.to_path_buf(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: std::env::temp_dir(),
        stdin: None,
        timeout: Duration::from_secs(3),
        env: tool.environment(exe),
    };
    let o = run_process(&spec, &AtomicBool::new(false), |_, _| {}).ok()?;
    o.log
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(120).collect())
}

/// Detect an installation. `probe_version` runs the tool's version flag (3 s timeout).
pub fn detect(
    tool: &dyn Tool,
    cfg: &ToolConfig,
    search_dirs: &[PathBuf],
    probe_version: bool,
) -> Detection {
    let (source, path) = tool.locate(cfg, search_dirs);
    let version = path
        .as_ref()
        .filter(|_| probe_version)
        .and_then(|p| crate::tool::probe_version(tool, p));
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

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn macos_order_bundle_path_homebrew() {
        let exe = Path::new("/Applications/AVIDES.app/Contents/MacOS/acd-ui");
        let d = search_dirs(
            Some(exe),
            Some(std::env::join_paths(["/usr/bin", "/usr/local/bin"]).unwrap()),
            true,
        );
        let res = Path::new("/Applications/AVIDES.app/Contents/Resources/tools");
        assert_eq!(d[0], Path::new("/usr/bin"));
        assert_eq!(d[1], Path::new("/usr/local/bin"));
        assert_eq!(d[2], res.join("su2/bin"));
        assert_eq!(d[3], res.join("gmsh/bin"));
        assert_eq!(d[4], Path::new("/opt/homebrew/bin"));
        assert_eq!(d.len(), 5, "no duplicate /usr/local/bin");
    }

    #[test]
    fn other_platforms_path_then_tools_next_to_exe() {
        let exe = Path::new("/x/acd");
        let d = search_dirs(Some(exe), Some("/usr/bin".into()), false);
        assert_eq!(
            d,
            vec![
                PathBuf::from("/usr/bin"),
                PathBuf::from("/x/tools/su2"),
                PathBuf::from("/x/tools/gmsh"),
                PathBuf::from("/x/tools/avl"),
                PathBuf::from("/x/tools/xfoil")
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn finds_bundled_tool() {
        use std::os::unix::fs::PermissionsExt;
        let t = std::env::temp_dir().join(format!("acd-bundle-{}", std::process::id()));
        let bin = t.join("App.app/Contents/Resources/tools/su2/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let f = bin.join("SU2_CFD");
        std::fs::write(&f, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        let exe = t.join("App.app/Contents/MacOS/acd");
        let dirs = search_dirs(Some(&exe), None, true);
        let (src, p) = find_executable(&["SU2_CFD"], None, &dirs);
        assert_eq!(src, DetectSource::Path);
        assert_eq!(p, Some(f));
        let _ = std::fs::remove_dir_all(&t);
    }
}
