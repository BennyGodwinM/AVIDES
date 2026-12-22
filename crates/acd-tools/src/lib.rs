//! Hooks for driving external higher-fidelity analysis programs from the sizing result.
//!
//! Nothing here runs automatically: every run is an explicit call
//! ([`run_blocking`] or [`jobs::JobManager::submit`]). Each run uses its own temp directory.
//! See `docs/external-tools.md`.

pub mod doe;
pub mod error;
pub mod import;
pub mod jobs;
pub mod model;
pub mod parse;
pub mod prop_case;
pub mod provenance;
pub mod result;
pub mod runner;
pub mod settings;
pub mod tool;
pub mod tools;

pub use error::ToolError;
pub use jobs::{JobEvent, JobHandle, JobManager};
pub use model::AircraftModel;
pub use provenance::Provenance;
pub use result::ToolResult;
pub use runner::Stream;
pub use settings::{
    AirfoilOptions, CfdOptions, ModelInputs, ProjectRequest, ScanRule, ToolConfig, ToolSettings,
};
pub use tool::{detect, Deck, Detection, Tool, Verification};

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum ToolId {
    Aswing,
    Dust,
    Mbdyn,
    Mystran,
    Calculix,
    Su2,
    Openfoam,
    Avl,
    Xfoil,
    Openvsp,
    Aviary,
    Pynastran,
    #[serde(rename = "code_aster")]
    CodeAster,
    Ccblade,
    Qblade,
    Tigl,
    Cadquery,
    Flowunsteady,
    Rcaide,
}

impl ToolId {
    pub const ALL: [ToolId; 19] = [
        ToolId::Aswing,
        ToolId::Dust,
        ToolId::Mbdyn,
        ToolId::Mystran,
        ToolId::Calculix,
        ToolId::Su2,
        ToolId::Openfoam,
        ToolId::Avl,
        ToolId::Xfoil,
        ToolId::Openvsp,
        ToolId::Aviary,
        ToolId::Pynastran,
        ToolId::CodeAster,
        ToolId::Ccblade,
        ToolId::Qblade,
        ToolId::Tigl,
        ToolId::Cadquery,
        ToolId::Flowunsteady,
        ToolId::Rcaide,
    ];
    pub fn name(self) -> &'static str {
        match self {
            ToolId::Aswing => "aswing",
            ToolId::Dust => "dust",
            ToolId::Mbdyn => "mbdyn",
            ToolId::Mystran => "mystran",
            ToolId::Calculix => "calculix",
            ToolId::Su2 => "su2",
            ToolId::Openfoam => "openfoam",
            ToolId::Avl => "avl",
            ToolId::Xfoil => "xfoil",
            ToolId::Openvsp => "openvsp",
            ToolId::Aviary => "aviary",
            ToolId::Pynastran => "pynastran",
            ToolId::CodeAster => "code_aster",
            ToolId::Ccblade => "ccblade",
            ToolId::Qblade => "qblade",
            ToolId::Tigl => "tigl",
            ToolId::Cadquery => "cadquery",
            ToolId::Flowunsteady => "flowunsteady",
            ToolId::Rcaide => "rcaide",
        }
    }
}

impl fmt::Display for ToolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ToolId {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "aswing" => Ok(ToolId::Aswing),
            "dust" => Ok(ToolId::Dust),
            "mbdyn" => Ok(ToolId::Mbdyn),
            "mystran" => Ok(ToolId::Mystran),
            "calculix" | "ccx" => Ok(ToolId::Calculix),
            "su2" | "su2_cfd" => Ok(ToolId::Su2),
            "openfoam" | "simplefoam" => Ok(ToolId::Openfoam),
            "avl" => Ok(ToolId::Avl),
            "xfoil" => Ok(ToolId::Xfoil),
            "openvsp" | "vsp" | "vspscript" => Ok(ToolId::Openvsp),
            "aviary" => Ok(ToolId::Aviary),
            "pynastran" | "pynastran_bdf" => Ok(ToolId::Pynastran),
            "code_aster" | "code-aster" | "codeaster" | "aster" => Ok(ToolId::CodeAster),
            "ccblade" | "cc-blade" | "wisdem" => Ok(ToolId::Ccblade),
            "qblade" => Ok(ToolId::Qblade),
            "tigl" | "tigl3" | "tixi" | "tixi3" => Ok(ToolId::Tigl),
            "cadquery" | "cad-query" | "opencascade" | "occt" | "ocp" => Ok(ToolId::Cadquery),
            "flowunsteady" | "flowunsteady.jl" | "flowu" => Ok(ToolId::Flowunsteady),
            "rcaide" | "rcaide_leads" | "suave" => Ok(ToolId::Rcaide),
            _ => Err(format!(
                "unknown tool '{s}' (aswing, dust, mbdyn, mystran, calculix, su2, openfoam, avl, xfoil, openvsp, aviary, pynastran, code_aster, ccblade, qblade, tigl, cadquery, flowunsteady, rcaide)"
            )),
        }
    }
}

/// The tool implementation for an id.
pub fn tool_for(id: ToolId) -> Box<dyn Tool> {
    match id {
        ToolId::Aswing => Box::new(tools::aswing::Aswing),
        ToolId::Dust => Box::new(tools::dust::Dust),
        ToolId::Mbdyn => Box::new(tools::mbdyn::Mbdyn),
        ToolId::Mystran => Box::new(tools::mystran::Mystran),
        ToolId::Calculix => Box::new(tools::calculix::Calculix),
        ToolId::Su2 => Box::new(tools::su2::Su2),
        ToolId::Openfoam => Box::new(tools::openfoam::Openfoam),
        ToolId::Avl => Box::new(tools::avl::Avl),
        ToolId::Xfoil => Box::new(tools::xfoil::Xfoil),
        ToolId::Openvsp => Box::new(tools::openvsp::OpenVsp),
        ToolId::Aviary => Box::new(tools::aviary::Aviary),
        ToolId::Pynastran => Box::new(tools::pynastran::Pynastran),
        ToolId::CodeAster => Box::new(tools::code_aster::CodeAster),
        ToolId::Ccblade => Box::new(tools::ccblade::Ccblade),
        ToolId::Qblade => Box::new(tools::qblade::Qblade),
        ToolId::Tigl => Box::new(tools::tigl::Tigl),
        ToolId::Cadquery => Box::new(tools::cadquery::Cadquery),
        ToolId::Flowunsteady => Box::new(tools::flowunsteady::Flowunsteady),
        ToolId::Rcaide => Box::new(tools::rcaide::Rcaide),
    }
}

/// Detect all tools (PATH search plus configured paths).
pub fn detect_all(settings: &ToolSettings, probe_version: bool) -> Vec<Detection> {
    let dirs = tool::path_dirs();
    ToolId::ALL
        .iter()
        .map(|&id| detect(&*tool_for(id), settings.config(id), &dirs, probe_version))
        .collect()
}

/// Events emitted while a run progresses.
#[derive(Clone, Debug)]
pub enum RunEvent {
    Workdir(PathBuf),
    StepStarted(String),
    Log(Stream, String),
}

fn unique_dir(root: &std::path::Path, id: ToolId) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    root.join(format!(
        "acd-{}-{}-{}-{}",
        id,
        std::process::id(),
        t,
        N.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Run one tool end to end on the calling thread: detect, write deck, run steps, parse.
/// Use [`JobManager`] to do this on worker threads.
pub fn run_blocking(
    id: ToolId,
    model: &AircraftModel,
    settings: &ToolSettings,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(RunEvent),
) -> Result<ToolResult, ToolError> {
    let cfg = settings.config(id);
    if !cfg.enabled {
        return Err(ToolError::Disabled(id));
    }
    if let Some(r) = settings.blocked(id) {
        return Err(ToolError::Untrusted {
            tool: id,
            what: r.lines.join("; "),
        });
    }
    let t = tool_for(id);
    let (_, exe) = t.locate(cfg, &tool::path_dirs());
    let exe = exe.ok_or(ToolError::NotFound(id))?;
    let deck = match id {
        ToolId::Xfoil => t.build_deck_airfoil(model, cfg, &settings.airfoil)?,
        _ => t.build_deck_with(model, cfg, &settings.cfd)?,
    };
    if deck.first_incomplete() {
        return Err(ToolError::TemplateIncomplete(id, tool::FILL_MARKER));
    }
    let root = settings
        .work_root
        .clone()
        .unwrap_or_else(std::env::temp_dir);
    let dir = unique_dir(&root, id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| ToolError::io(format!("creating {}", dir.display()), e))?;
    on_event(RunEvent::Workdir(dir.clone()));
    deck.write_to(&dir)?;

    let version = tool::probe_version(&*t, &exe);
    let mut record = Provenance {
        tool: id,
        avides_version: env!("CARGO_PKG_VERSION").to_string(),
        avides_run_id: model.run_id.clone(),
        executable: exe.clone(),
        executable_sha256: provenance::sha256_file(&exe),
        version,
        inputs: deck
            .files
            .iter()
            .map(|(name, text)| provenance::InputFile {
                name: name.clone(),
                sha256: provenance::sha256_text(text),
            })
            .collect(),
        steps: Vec::new(),
        started_utc: provenance::now_utc(),
        finished_utc: None,
    };
    record.save(&dir);

    let started = std::time::Instant::now();
    let total = std::time::Duration::from_secs(cfg.timeout_s.max(1));
    let mut log: Vec<String> = Vec::new();
    for step in &deck.steps {
        on_event(RunEvent::StepStarted(step.label.clone()));
        let program = match &step.program {
            tool::Program::Main => exe.clone(),
            tool::Program::Named(name) => tool::find_executable(
                &[name.as_str()],
                cfg.helper_path.as_deref(),
                &tool::path_dirs(),
            )
            .1
            .ok_or_else(|| {
                ToolError::Settings(format!(
                    "'{name}' was not found; install it or set helper_path in [tools.{id}]"
                ))
            })?,
            tool::Program::Sibling(name) => {
                let d = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                tool::find_executable(&[name.as_str()], None, &[d])
                    .1
                    .ok_or_else(|| {
                        ToolError::Settings(format!("'{name}' not found next to {}", exe.display()))
                    })?
            }
        };
        let remaining = total.saturating_sub(started.elapsed());
        let mut args: Vec<String> = step
            .args
            .iter()
            .map(|a| {
                if a == "{main}" {
                    exe.display().to_string()
                } else if let Some(v) = a.strip_prefix("LD_LIBRARY_PATH={env}") {
                    let _ = v;
                    format!(
                        "LD_LIBRARY_PATH={}",
                        t.environment(&exe)
                            .iter()
                            .find(|(k, _)| k == "LD_LIBRARY_PATH")
                            .map(|(_, v)| v.clone())
                            .unwrap_or_default()
                    )
                } else {
                    a.clone()
                }
            })
            .collect();
        if step.program == tool::Program::Main {
            args.extend(cfg.extra_args.iter().cloned());
        }
        let spec = runner::RunSpec {
            program,
            args,
            cwd: dir.clone(),
            stdin: step.stdin.clone(),
            timeout: remaining,
            env: t.environment(&exe),
        };
        let mut argv = vec![spec.program.display().to_string()];
        argv.extend(spec.args.iter().cloned());
        record.steps.push(provenance::StepRecord {
            label: step.label.clone(),
            argv,
            program_sha256: if spec.program == exe {
                record.executable_sha256.clone()
            } else {
                provenance::sha256_file(&spec.program)
            },
            stdin_sha256: spec.stdin.as_deref().map(provenance::sha256_text),
            env: spec.env.clone(),
            exit_code: None,
        });
        record.save(&dir);
        let out = runner::run_process(&spec, cancel, |s, l| {
            on_event(RunEvent::Log(s, l.to_string()))
        })?;
        log.extend(out.log.iter().cloned());
        if let (Some(r), runner::Ending::Exited(code)) = (record.steps.last_mut(), &out.ending) {
            r.exit_code = *code;
        }
        record.finished_utc = Some(provenance::now_utc());
        record.save(&dir);
        let _ = std::fs::write(dir.join("acd-run.log"), log.join("\n"));
        match out.ending {
            runner::Ending::TimedOut => return Err(ToolError::Timeout(id, cfg.timeout_s)),
            runner::Ending::Cancelled => return Err(ToolError::Cancelled(id)),
            runner::Ending::Exited(Some(0)) => {}
            runner::Ending::Exited(code) => {
                let tail = log
                    .iter()
                    .rev()
                    .take(15)
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(ToolError::ExitStatus {
                    tool: id,
                    code,
                    tail,
                });
            }
        }
    }
    let mut res = match id {
        ToolId::Xfoil => t.parse_airfoil(&dir, model, &settings.airfoil)?,
        _ => t.parse_results_with(&dir, &log, model, &settings.cfd)?,
    };
    for (name, v) in parse::scan_log(&log, &cfg.scan) {
        res.set_named(&name, v);
    }
    res.workdir = dir;
    res.provenance = Some(record);
    res.elapsed_s = started.elapsed().as_secs_f64();
    res.log_tail = log.iter().rev().take(20).rev().cloned().collect();
    Ok(res)
}
