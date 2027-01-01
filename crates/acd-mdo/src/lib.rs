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

pub mod cli;
pub mod live;
pub mod native;
pub mod outputs;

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
    #[error("{}", plain_engine_error(.0))]
    Engine(String),
    #[error("the OpenMDAO engine returned invalid output: {0}")]
    Output(String),
    #[error("invalid [mdo] options: {0}")]
    Options(String),
    #[error("the optimizer run was cancelled")]
    Cancelled,
}

/// Turn what the Python engine printed when it died into a message a user can act on. A missing
/// package gets a plain explanation and the way out; any other Python traceback is reduced to its
/// last line, so the message is not a wall of stack frames.
pub fn plain_engine_error(raw: &str) -> String {
    let missing = raw
        .lines()
        .find_map(|l| l.split("No module named ").nth(1))
        .map(|m| m.trim().trim_matches(|c| c == '\'' || c == '"').to_string());
    if let Some(m) = missing {
        return format!(
            "the OpenMDAO engine could not start because the Python package `{m}` is not installed. \
             Choose the built-in Rust optimizer (Engine: Native Rust), which needs no Python, or install the \
             engine packages with `pip install -r python/requirements.txt`."
        );
    }
    if raw.contains("Traceback (most recent call last)") {
        let last = raw
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        return format!("the OpenMDAO engine failed: {last}");
    }
    format!("the OpenMDAO engine failed: {raw}")
}

#[cfg(test)]
mod plain_error_tests {
    use super::*;

    #[test]
    fn missing_package_is_explained() {
        let raw = "Traceback (most recent call last):\n  File \"x.py\", line 1\nModuleNotFoundError: No module named 'openmdao'";
        let m = plain_engine_error(raw);
        assert!(m.contains("`openmdao` is not installed"), "{m}");
        assert!(m.contains("Native Rust"));
        assert!(!m.contains("Traceback"));
    }

    #[test]
    fn other_tracebacks_keep_only_the_last_line() {
        let raw =
            "Traceback (most recent call last):\n  File \"x.py\", line 1\nValueError: bad input";
        assert_eq!(
            plain_engine_error(raw),
            "the OpenMDAO engine failed: ValueError: bad input"
        );
        assert_eq!(
            plain_engine_error("exit status 1"),
            "the OpenMDAO engine failed: exit status 1"
        );
    }
}

/// Where to find Python and the engine. `None` fields use the search order above.
#[derive(Clone, Debug, Default)]
pub struct EngineConfig {
    pub python: Option<PathBuf>,
    pub engine: Option<PathBuf>,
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

/// Folders that can hold `runtime/` and `engine/`: next to the executable (Windows install,
/// portable zip, Linux) and `../Resources` (macOS app bundle: `Contents/MacOS/` + `Contents/Resources/`).
fn resource_dirs(exe_dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![exe_dir.to_path_buf()];
    if let Some(parent) = exe_dir.parent() {
        v.push(parent.join("Resources"));
    }
    v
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
        for base in resource_dirs(&d) {
            for rel in ["runtime/python.exe", "runtime/bin/python3"] {
                let c = base.join(rel);
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    for name in ["python3", "python"] {
        let ok = acd_core::process::hide_console(&mut Command::new(name))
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
        cands.extend(resource_dirs(&d).into_iter().map(|b| b.join("engine")));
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
    acd_core::process::hide_console(&mut cmd);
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

/// Which optimizer an `[mdo]` run uses, from its `engine` option.
///
/// `engine = "python"` (the default) always uses OpenMDAO. `"native"` (alias `"auto"`) uses the
/// pure-Rust optimizer when it supports the run and otherwise falls back to Python; the reason is
/// returned so the result can say so. The `engine` key is removed from `options` (the Python
/// engine does not know it).
pub fn choose_engine(
    project: &Project,
    options: &mut serde_json::Value,
) -> Result<(bool, Option<String>), MdoError> {
    let want = match options.as_object_mut().and_then(|o| o.remove("engine")) {
        None => "python".to_string(),
        Some(v) => v.as_str().unwrap_or("").to_string(),
    };
    match want.as_str() {
        "python" => Ok((false, None)),
        "native" | "auto" => match native::unsupported(project, options) {
            None => Ok((true, None)),
            Some(why) => Ok((false, Some(why))),
        },
        other => Err(MdoError::Options(format!(
            "engine must be \"python\", \"native\" or \"auto\", got \"{other}\""
        ))),
    }
}

pub(crate) fn with_note(mut v: serde_json::Value, note: Option<String>) -> serde_json::Value {
    if let (Some(n), Some(o)) = (note, v.as_object_mut()) {
        o.insert("engine".into(), "python".into());
        o.insert("native_fallback".into(), n.into());
    }
    v
}

/// `[supersonic] feed_constraints`: the project with the wave drag baked into the constraints'
/// `cdr` (frozen at the baseline design's wing area), so both engines see it without a model of
/// their own, and the note to attach to the result as `supersonic_feed`.
pub(crate) fn baked_feed(project: &Project) -> Option<(Project, String)> {
    acd_core::bake_supersonic_feed(project)
}

pub(crate) fn tag_feed(mut v: serde_json::Value, note: Option<String>) -> serde_json::Value {
    if let (Some(n), Some(o)) = (note, v.as_object_mut()) {
        if let Some(t) = o.get("summary_text").and_then(|t| t.as_str()) {
            let t = format!("{t}\n  {n} (frozen at the baseline wing area)");
            o.insert("summary_text".into(), t.into());
        }
        o.insert("supersonic_feed".into(), n.into());
    }
    v
}

/// Run the OpenMDAO engine (or the native one, see [`choose_engine`]). `reference` is the Rust solution, used for a parity check.
pub fn run(
    project: &Project,
    options: serde_json::Value,
    reference: Option<&Solution>,
    out: Option<&Path>,
    units: Option<&str>,
    cfg: &EngineConfig,
) -> Result<serde_json::Value, MdoError> {
    let baked = baked_feed(project);
    let feed_note = baked.as_ref().map(|b| b.1.clone());
    let project = baked.as_ref().map_or(project, |b| &b.0);
    let mut options = options;
    let (native, note) = choose_engine(project, &mut options)?;
    if native {
        let mut result = native::run_native(project, &options, None)?;
        let u = native_units(project, units);
        result["summary_text"] = outputs::summary(&result, &project.name, u).into();
        if let Some(dir) = out {
            let names = outputs::write(&result, &project.name, u, dir)
                .map_err(|e| MdoError::Output(format!("could not write {}: {e}", dir.display())))?;
            result["written"] = serde_json::json!(names);
        }
        return Ok(tag_feed(result, feed_note));
    }
    run_python(project, options, reference, out, units, cfg)
        .map(|v| tag_feed(with_note(v, note), feed_note))
}

/// Display units of a native run: the `units` argument, else the project's own setting.
pub(crate) fn native_units(project: &Project, units: Option<&str>) -> acd_core::units::UnitSystem {
    match units {
        Some("imperial") => acd_core::units::UnitSystem::Imperial,
        Some(_) => acd_core::units::UnitSystem::Si,
        None => project.units,
    }
}

fn run_python(
    project: &Project,
    options: serde_json::Value,
    reference: Option<&Solution>,
    out: Option<&Path>,
    units: Option<&str>,
    cfg: &EngineConfig,
) -> Result<serde_json::Value, MdoError> {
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

/// One entry of `python -m acd_mdo --tools`.
#[derive(Clone, Debug, serde::Deserialize, Serialize)]
pub struct ToolInfo {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub missing: Vec<String>,
}

/// The analysis tools the engine knows (OpenAeroStruct, ...) and whether their packages import.
pub fn list_tools(cfg: &EngineConfig) -> Result<Vec<ToolInfo>, MdoError> {
    let (mut cmd, py) = command(cfg)?;
    let out = cmd
        .args(["-m", "acd_mdo", "--tools"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| MdoError::Spawn(py, e))?;
    if !out.status.success() {
        return Err(MdoError::Engine(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    parse_tools(&String::from_utf8_lossy(&out.stdout))
}

/// Parse the `--tools` listing.
pub fn parse_tools(text: &str) -> Result<Vec<ToolInfo>, MdoError> {
    serde_json::from_str(text.trim()).map_err(|e| MdoError::Output(e.to_string()))
}

/// Run one analysis tool on a project (the project is sent in full, including its `[tools]`
/// table). Returns the tool's result JSON; a `{"error": ...}` reply becomes `MdoError::Engine`.
pub fn run_tool(
    name: &str,
    project: &Project,
    cfg: &EngineConfig,
) -> Result<serde_json::Value, MdoError> {
    let project = serde_json::to_value(project).map_err(|e| MdoError::Output(e.to_string()))?;
    run_tool_json(name, project, cfg)
}

/// As [`run_tool`], with the raw project JSON.
pub fn run_tool_json(
    name: &str,
    project: serde_json::Value,
    cfg: &EngineConfig,
) -> Result<serde_json::Value, MdoError> {
    let (mut cmd, py) = command(cfg)?;
    let body = serde_json::to_vec(&serde_json::json!({ "tool": name, "project": project }))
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
    parse_reply(
        &String::from_utf8_lossy(&out.stdout),
        &out.stderr,
        out.status,
    )
}

fn parse_reply(
    stdout: &str,
    stderr: &[u8],
    status: std::process::ExitStatus,
) -> Result<serde_json::Value, MdoError> {
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).map_err(|_| {
        let err = String::from_utf8_lossy(stderr);
        let tail: Vec<&str> = err.lines().rev().take(12).collect();
        let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
        MdoError::Engine(if tail.is_empty() {
            format!("exit status {status}")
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
    fn tools_listing_parses() {
        let t = parse_tools(r#"[{"name":"oas","description":"d","packages":["openaerostruct"],"available":false,"missing":["openaerostruct"]}]"#).unwrap();
        assert_eq!(t[0].name, "oas");
        assert!(!t[0].available);
        assert!(parse_tools("nope").is_err());
    }

    #[test]
    fn tools_section_survives_a_round_trip() {
        let text = include_str!("../../../examples/class_trainer.toml");
        let text = format!("{text}\n[tools.oas]\nnum_y = 11\n");
        let p = Project::from_toml(&text).unwrap();
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["tools"]["oas"]["num_y"], 11);
    }

    #[test]
    fn source_tree_engine_is_found() {
        assert!(find_engine(&EngineConfig::default()).is_some());
    }

    #[test]
    fn bundle_resources_are_searched_next_to_exe_and_in_macos_resources() {
        let dirs = resource_dirs(Path::new("/Apps/ACD.app/Contents/MacOS"));
        assert_eq!(dirs[0], Path::new("/Apps/ACD.app/Contents/MacOS"));
        assert_eq!(dirs[1], Path::new("/Apps/ACD.app/Contents/Resources"));
    }
}

#[cfg(test)]
mod engine_choice_tests {
    use super::*;

    fn project() -> Project {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let f = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "toml"))
            .unwrap();
        Project::from_toml(&std::fs::read_to_string(f).unwrap()).unwrap()
    }

    #[test]
    fn engine_option_selects_and_falls_back() {
        let p = project();
        let mut o = serde_json::json!({"engine": "native"});
        assert_eq!(choose_engine(&p, &mut o).unwrap(), (true, None));
        assert!(o.get("engine").is_none());
        let mut o = serde_json::json!({"engine": "native", "optimizer": "COBYLA"});
        let (native, why) = choose_engine(&p, &mut o).unwrap();
        assert!(!native && why.unwrap().contains("COBYLA"));
        let mut o = serde_json::json!({});
        assert_eq!(choose_engine(&p, &mut o).unwrap(), (false, None));
        let mut o = serde_json::json!({"engine": "bogus"});
        assert!(choose_engine(&p, &mut o).is_err());
    }

    #[test]
    fn native_run_needs_no_python() {
        let p = project();
        let r = run(
            &p,
            serde_json::json!({"engine": "native"}),
            None,
            None,
            None,
            &EngineConfig {
                python: Some("/nonexistent".into()),
                engine: None,
            },
        )
        .unwrap();
        assert_eq!(r["engine"], "native");
        assert!(r["status"] == "optimal" || r["status"] == "feasible");
    }
}
