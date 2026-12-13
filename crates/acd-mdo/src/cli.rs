//! Command-line front end, shared by the `acd-mdo` binary and (as `acd mdo`) by `acd`.
//!
//! To expose it from another clap CLI, add a variant `Mdo(acd_mdo::cli::MdoArgs)` and call
//! [`run_mdo`]; likewise `Engine(acd_mdo::cli::EngineArgs)` with [`run_engine`].

use crate::{doctor, options_from_toml, run, EngineConfig};
use acd_core::{solve, Project};
use clap::{Args, ValueEnum};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum Units {
    Si,
    Imperial,
}

/// Optimize with the OpenMDAO engine: gradient-based solve, active constraints and Lagrange
/// multipliers, KKT and derivative checks, post-optimal sensitivities, and any Pareto or
/// parametric studies set in the project's [mdo] table.
#[derive(Args)]
pub struct MdoArgs {
    pub project: PathBuf,
    /// Display units (default: the project's own setting).
    #[arg(long, value_enum)]
    pub units: Option<Units>,
    /// Write mdo.json, mdo_report.html and CSV tables into this directory.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Override an [mdo] option, e.g. `--set multistart=8 --set optimizer=COBYLA`.
    #[arg(long = "set", value_name = "KEY=VALUE")]
    pub set: Vec<String>,
    /// Load a Python plugin file or folder (repeatable). Plugins add custom aero models, weight models,
    /// constraint kinds and mission segments, selected in the project's `[mdo.plugin]` table. They run only
    /// in the Python engine: the Rust reference solution and `acd run` ignore them.
    #[arg(long = "plugin", value_name = "PATH")]
    pub plugin: Vec<PathBuf>,
    /// Python interpreter (default: ACD_PYTHON, bundled runtime, then PATH).
    #[arg(long)]
    pub python: Option<PathBuf>,
    /// Folder containing the acd_mdo package (default: ACD_MDO_ENGINE, next to the exe, source tree).
    #[arg(long)]
    pub engine: Option<PathBuf>,
    /// Print the full result JSON instead of the summary.
    #[arg(long)]
    pub json: bool,
    /// Print the JSON request that would be sent to the engine, and exit.
    #[arg(long)]
    pub dump_request: bool,
}

/// Show which Python and OpenMDAO the optimizer would use.
#[derive(Args)]
pub struct EngineArgs {
    #[arg(long)]
    pub python: Option<PathBuf>,
    #[arg(long)]
    pub engine: Option<PathBuf>,
}

pub fn run_engine(a: EngineArgs) -> Result<(), String> {
    let v = doctor(&EngineConfig {
        python: a.python,
        engine: a.engine,
    })
    .map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn run_mdo(a: MdoArgs) -> Result<(), String> {
    let text = fs::read_to_string(&a.project)
        .map_err(|e| format!("cannot read {}: {e}", a.project.display()))?;
    let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
    let mut opts = options_from_toml(&text).map_err(|e| e.to_string())?;
    for kv in &a.set {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| format!("--set expects KEY=VALUE, got '{kv}'"))?;
        let val =
            serde_json::from_str(v).unwrap_or_else(|_| serde_json::Value::String(v.to_string()));
        opts[k.trim()] = val;
    }
    if !a.plugin.is_empty() {
        let files: Vec<String> = a
            .plugin
            .iter()
            .map(|p| {
                fs::canonicalize(p)
                    .map(|c| c.display().to_string())
                    .map_err(|e| format!("cannot read plugin {}: {e}", p.display()))
            })
            .collect::<Result<_, _>>()?;
        let plugin = &mut opts["plugin"];
        if !plugin.is_object() {
            *plugin = serde_json::json!({});
        }
        let list = &mut plugin["files"];
        if !list.is_array() {
            *list = serde_json::json!([]);
        }
        if let Some(v) = list.as_array_mut() {
            v.extend(files.into_iter().map(serde_json::Value::String));
        }
    }
    let units = a.units.map(|u| match u {
        Units::Si => "si",
        Units::Imperial => "imperial",
    });
    // The Rust solution is the reference the OpenMDAO result is checked against.
    let reference = solve(&p);
    if a.dump_request {
        let req = crate::request(&p, opts, Some(&reference), a.out.as_deref(), units);
        println!(
            "{}",
            serde_json::to_string_pretty(&req).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if let Some(dir) = &a.out {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let cfg = EngineConfig {
        python: a.python,
        engine: a.engine,
    };
    let r = run(&p, opts, Some(&reference), a.out.as_deref(), units, &cfg)
        .map_err(|e| e.to_string())?;
    if a.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
        );
    } else {
        println!("{}", r["summary_text"].as_str().unwrap_or(""));
        if let (Some(dir), Some(files)) = (&a.out, r["written"].as_array()) {
            let names: Vec<&str> = files.iter().filter_map(|f| f.as_str()).collect();
            println!("wrote {} to {}", names.join(", "), dir.display());
        }
    }
    if r["status"] == "infeasible" {
        return Err("the optimizer did not find a feasible design".into());
    }
    Ok(())
}
