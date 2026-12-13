//! Bridge to the bundled Python/OpenMDAO engine (`python/acd_mdo`).
//!
//! The Rust engine stays the default solver. When gradient-based optimization, post-optimal
//! constraint analysis, Pareto fronts or parametric studies are wanted, the project is sent as
//! JSON (all SI, exactly the `serde` form of [`Project`]) to `python -m acd_mdo --stdin` and the
//! result comes back as JSON on stdout.
//!
//! Python is found, in order, from: an explicit path, `ACD_PYTHON`, a runtime bundled next to
//! the executable (`runtime/python.exe` on Windows, `runtime/bin/python3` elsewhere), then
//! `python3` / `python` on `PATH`. The engine package is found from an explicit path,
//! `ACD_MDO_ENGINE`, `engine/` next to the executable, then (debug builds only) the source
//! tree's `python/` folder.
//!
//! Without Python the same options run on the pure-Rust optimizer (`acd-opt`). The engine is
//! chosen by `[mdo] engine = "auto" | "python" | "native"` (`auto`, the default, uses Python
//! when it and the engine package are found and the native optimizer otherwise); see [`Backend`].

pub mod cli;
pub mod live;

pub use live::{run_live, Progress};

use acd_core::solve::Solution;
use acd_core::Project;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, thiserror::Error)]
pub enum MdoError {
    #[error("no Python interpreter found; install Python 3.10+ and run `pip install -r python/requirements.txt`, or set ACD_PYTHON")]
    NoPython,
    #[error("OpenMDAO engine not found; set ACD_MDO_ENGINE to the folder that contains acd_mdo/")]
    NoEngine,
    #[error("could not start {0}: {1}")]
    Spawn(String, std::io::Error),
    #[error("the OpenMDAO engine failed: {0}")]
    Engine(String),
    #[error("the OpenMDAO engine returned invalid output: {0}")]
    Output(String),
    #[error("invalid [mdo] options: {0}")]
    Options(String),
    #[error("the optimizer run was cancelled")]
    Cancelled,
}

/// Where to find Python and the engine. `None` fields use the search order above.
#[derive(Clone, Debug, Default)]
pub struct EngineConfig {
    pub python: Option<PathBuf>,
    pub engine: Option<PathBuf>,
}

/// Which optimizer runs: the Python/OpenMDAO engine or the pure-Rust `acd-opt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Python,
    Native,
}

/// Read and remove the `engine` option and decide the backend. `auto` picks Python only when
/// both the interpreter and the engine package can be found.
pub fn select_backend(
    options: &mut serde_json::Value,
    cfg: &EngineConfig,
) -> Result<Backend, MdoError> {
    let want = match options.as_object_mut().and_then(|m| m.remove("engine")) {
        None => "auto".to_string(),
        Some(v) => v.as_str().map(str::to_ascii_lowercase).ok_or_else(|| {
            MdoError::Options("engine must be \"auto\", \"python\" or \"native\"".into())
        })?,
    };
    match want.as_str() {
        "native" | "rust" => Ok(Backend::Native),
        "python" | "openmdao" => Ok(Backend::Python),
        "auto" => Ok(if python_engine_usable(cfg) {
            Backend::Python
        } else {
            Backend::Native
        }),
        other => Err(MdoError::Options(format!(
            "engine must be \"auto\", \"python\" or \"native\", got \"{other}\""
        ))),
    }
}

/// True when Python, the engine package and OpenMDAO (its heaviest import) are all present.
pub fn python_engine_usable(cfg: &EngineConfig) -> bool {
    let Ok((mut cmd, _)) = command(cfg) else {
        return false;
    };
    cmd.args(["-c", "import acd_mdo.optimize"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Run the native optimizer and shape the result like the Python engine's (summary text and the
/// comparison with the Rust 1-D search).
pub fn run_native(
    project: &Project,
    options: &serde_json::Value,
    reference: Option<&Solution>,
) -> Result<serde_json::Value, MdoError> {
    let mut r = acd_opt::run(project, options).map_err(|e| match e {
        acd_opt::OptError::Options(m) => MdoError::Options(m),
        other => MdoError::Engine(other.to_string()),
    })?;
    if let Some(d) = reference.and_then(|s| s.design.as_ref()) {
        let ours = r["design"]["w0"].as_f64().unwrap_or(f64::NAN);
        let single_w0 = options
            .get("objective")
            .map(|o| o.as_str() == Some("takeoff_weight"))
            .unwrap_or(project.objective == acd_core::sizing::Objective::TakeoffWeight);
        r["reference"] = serde_json::json!({
            "available": true,
            "comparable": true,
            "rust": {"ws": d.ws, "loading": d.loading, "objective": d.objective},
            "ws_rel_diff": (r["design"]["ws"].as_f64().unwrap_or(f64::NAN) - d.ws).abs() / d.ws,
            "objective_rel_improvement": if single_w0 { serde_json::json!((d.sized.w0 - ours) / d.sized.w0.abs()) } else { serde_json::Value::Null },
        });
    }
    r["summary_text"] = serde_json::Value::String(acd_opt::summary_text(&r));
    Ok(r)
}

#[derive(Serialize)]
struct Reference {
    ws: f64,
    loading: f64,
    objective: f64,
}

#[derive(Serialize)]
struct Request<'a> {
    project: &'a Project,
    options: serde_json::Value,
    reference: Option<Reference>,
    out: Option<String>,
    units: Option<&'a str>,
    summary: bool,
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// The source tree's `python/` folder, for development builds only: release builds must not
/// carry the build machine's path, and find the engine next to the executable instead.
#[cfg(debug_assertions)]
fn source_engine() -> Option<PathBuf> {
    Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python"))
}

#[cfg(not(debug_assertions))]
fn source_engine() -> Option<PathBuf> {
    None
}

pub fn find_python(cfg: &EngineConfig) -> Option<PathBuf> {
    if let Some(p) = &cfg.python {
        return Some(p.clone());
    }
    if let Some(p) = std::env::var_os("ACD_PYTHON") {
        return Some(PathBuf::from(p));
    }
    if let Some(d) = exe_dir() {
        for rel in ["runtime/python.exe", "runtime/bin/python3"] {
            let c = d.join(rel);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    for name in ["python3", "python"] {
        let ok = Command::new(name)
            .args([
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Some(PathBuf::from(name));
        }
    }
    None
}

pub fn find_engine(cfg: &EngineConfig) -> Option<PathBuf> {
    let has = |d: &Path| d.join("acd_mdo").join("__init__.py").is_file();
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(e) = &cfg.engine {
        cands.push(e.clone());
    }
    if let Some(e) = std::env::var_os("ACD_MDO_ENGINE") {
        cands.push(PathBuf::from(e));
    }
    if let Some(d) = exe_dir() {
        cands.push(d.join("engine"));
    }
    cands.extend(source_engine());
    // A binary run from a checkout's target/{debug,release} folder: look for python/ in the parents.
    if let Some(d) = exe_dir() {
        cands.extend(d.ancestors().skip(1).take(4).map(|a| a.join("python")));
    }
    cands
        .into_iter()
        .find(|d| has(d))
        .map(|d| d.canonicalize().unwrap_or(d))
}

fn command(cfg: &EngineConfig) -> Result<(Command, String), MdoError> {
    let py = find_python(cfg).ok_or(MdoError::NoPython)?;
    let engine = find_engine(cfg).ok_or(MdoError::NoEngine)?;
    let mut path = std::ffi::OsString::from(engine.as_os_str());
    if let Some(old) = std::env::var_os("PYTHONPATH") {
        path.push(if cfg!(windows) { ";" } else { ":" });
        path.push(old);
    }
    let mut cmd = Command::new(&py);
    cmd.env("PYTHONPATH", path)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("OPENMDAO_REPORTS", "0");
    Ok((cmd, py.display().to_string()))
}

/// Extract the `[mdo]` table of a project file as JSON (empty object if absent).
pub fn options_from_toml(text: &str) -> Result<serde_json::Value, MdoError> {
    let v: toml::Value = toml::from_str(text).map_err(|e| MdoError::Options(e.to_string()))?;
    let mdo = v
        .get("mdo")
        .cloned()
        .unwrap_or(toml::Value::Table(Default::default()));
    serde_json::to_value(mdo).map_err(|e| MdoError::Options(e.to_string()))
}

/// The JSON request the engine receives (useful for debugging and for parity fixtures).
pub fn request(
    project: &Project,
    options: serde_json::Value,
    reference: Option<&Solution>,
    out: Option<&Path>,
    units: Option<&str>,
) -> serde_json::Value {
    let req = Request {
        project,
        options,
        reference: reference
            .and_then(|s| s.design.as_ref())
            .map(|d| Reference {
                ws: d.ws,
                loading: d.loading,
                objective: d.objective,
            }),
        out: out.map(|p| p.display().to_string()),
        units,
        summary: true,
    };
    serde_json::to_value(&req).unwrap_or(serde_json::Value::Null)
}

/// Run the OpenMDAO engine. `reference` is the Rust solution, used for a parity check.
pub fn run(
    project: &Project,
    options: serde_json::Value,
    reference: Option<&Solution>,
    out: Option<&Path>,
    units: Option<&str>,
    cfg: &EngineConfig,
) -> Result<serde_json::Value, MdoError> {
    let mut options = options;
    if select_backend(&mut options, cfg)? == Backend::Native {
        return run_native(project, &options, reference);
    }
    let (mut cmd, py) = command(cfg)?;
    let body = serde_json::to_vec(&request(project, options, reference, out, units))
        .map_err(|e| MdoError::Output(e.to_string()))?;
    let mut child = cmd
        .args(["-m", "acd_mdo", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| MdoError::Spawn(py.clone(), e))?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(&body)
        .map_err(|e| MdoError::Spawn(py.clone(), e))?;
    let out = child
        .wait_with_output()
        .map_err(|e| MdoError::Spawn(py, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err
            .lines()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        MdoError::Engine(if tail.is_empty() {
            format!("exit status {}", out.status)
        } else {
            tail
        })
    })?;
    if let Some(e) = value.get("error").and_then(|e| e.as_str()) {
        return Err(MdoError::Engine(e.to_string()));
    }
    Ok(value)
}

/// Versions of Python, OpenMDAO, NumPy and SciPy the engine would use, plus the paths found.
pub fn doctor(cfg: &EngineConfig) -> Result<serde_json::Value, MdoError> {
    let (mut cmd, py) = command(cfg)?;
    let out = cmd
        .args(["-m", "acd_mdo", "--version"])
        .output()
        .map_err(|e| MdoError::Spawn(py.clone(), e))?;
    if !out.status.success() {
        return Err(MdoError::Engine(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let mut v: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| MdoError::Output(e.to_string()))?;
    v["python_path"] = serde_json::Value::String(py);
    v["engine_path"] = serde_json::Value::String(
        find_engine(cfg)
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdo_table_is_extracted_and_absent_table_is_empty() {
        let v =
            options_from_toml("name = 'x'\n[mdo]\noptimizer = 'COBYLA'\nmultistart = 4\n").unwrap();
        assert_eq!(v["optimizer"], "COBYLA");
        assert_eq!(v["multistart"], 4);
        let e = options_from_toml("name = 'x'\n").unwrap();
        assert!(e.as_object().unwrap().is_empty());
    }

    #[test]
    fn engine_option_selects_backend_and_is_removed() {
        let cfg = EngineConfig::default();
        let mut o = serde_json::json!({"engine": "native", "multistart": 2});
        assert_eq!(select_backend(&mut o, &cfg).unwrap(), Backend::Native);
        assert!(o.get("engine").is_none() && o["multistart"] == 2);
        let mut o = serde_json::json!({"engine": "python"});
        assert_eq!(select_backend(&mut o, &cfg).unwrap(), Backend::Python);
        assert!(select_backend(&mut serde_json::json!({"engine": "fortran"}), &cfg).is_err());
    }

    #[test]
    fn source_tree_engine_is_found() {
        assert!(find_engine(&EngineConfig::default()).is_some());
    }
}
