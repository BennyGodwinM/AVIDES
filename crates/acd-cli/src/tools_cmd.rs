//! `acd tools ...`: detect and run external analysis tools (explicit commands only).

use acd_core::{solve, Project};
use acd_tools::{
    detect_all, run_blocking, AircraftModel, RunEvent, ToolId, ToolSettings, Verification,
};
use clap::{Args, Subcommand};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Args)]
pub struct ToolsArgs {
    #[command(subcommand)]
    cmd: ToolsCmd,
}

#[derive(Subcommand)]
enum ToolsCmd {
    /// Look for installed tools (configured paths first, then PATH) and probe versions.
    Detect {
        /// Project file whose [tools] table supplies configured paths.
        project: Option<PathBuf>,
    },
    /// Size the project, build the tool's input deck and run it.
    Run {
        /// aswing, dust, mbdyn, mystran, calculix or su2
        tool: String,
        project: PathBuf,
        /// Write the deck(s) into this directory and exit without running anything.
        #[arg(long)]
        deck_only: Option<PathBuf>,
        /// Echo the tool's output while it runs.
        #[arg(long)]
        verbose: bool,
    },
}

fn settings_of(project: &Option<PathBuf>) -> Result<ToolSettings, String> {
    match project {
        None => Ok(ToolSettings::default()),
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            ToolSettings::from_project_toml(&text).map_err(|e| e.to_string())
        }
    }
}

pub fn run(args: ToolsArgs) -> Result<(), String> {
    match args.cmd {
        ToolsCmd::Detect { project } => {
            let s = settings_of(&project)?;
            for d in detect_all(&s, true) {
                let v = match d.verification {
                    Verification::Documented => "documented format",
                    Verification::Partial => "partly verified format",
                    Verification::TemplateOnly => "template only",
                };
                match &d.path {
                    Some(p) => println!(
                        "{:<9} found   {}{}{}  [{v}]",
                        d.tool,
                        p.display(),
                        d.version
                            .as_ref()
                            .map(|x| format!("  ({x})"))
                            .unwrap_or_default(),
                        if d.enabled { "" } else { "  (disabled)" }
                    ),
                    None => println!("{:<9} missing [{v}]", d.tool),
                }
            }
            Ok(())
        }
        ToolsCmd::Run {
            tool,
            project,
            deck_only,
            verbose,
        } => {
            let id: ToolId = tool.parse()?;
            let text = std::fs::read_to_string(&project)
                .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
            let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
            let settings = ToolSettings::from_project_toml(&text).map_err(|e| e.to_string())?;
            let sol = solve(&p);
            let model = AircraftModel::from_solution(&p.name, &sol, &settings.inputs)
                .map_err(|e| e.to_string())?;
            if let Some(dir) = deck_only {
                let deck = acd_tools::tool_for(id)
                    .build_deck_with(&model, settings.config(id), &settings.cfd)
                    .map_err(|e| e.to_string())?;
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                deck.write_to(&dir).map_err(|e| e.to_string())?;
                for (n, _) in &deck.files {
                    println!("wrote {}", dir.join(n).display());
                }
                return Ok(());
            }
            let res = run_blocking(
                id,
                &model,
                &settings,
                &AtomicBool::new(false),
                |e| match e {
                    RunEvent::Workdir(d) => eprintln!("work directory: {}", d.display()),
                    RunEvent::StepStarted(s) => eprintln!("running {s} ..."),
                    RunEvent::Log(_, l) if verbose => eprintln!("  | {l}"),
                    RunEvent::Log(..) => {}
                },
            )
            .map_err(|e| e.to_string())?;
            println!(
                "{} finished in {:.1} s ({})",
                id,
                res.elapsed_s,
                res.workdir.display()
            );
            for l in res.summary_lines() {
                println!("  {l}");
            }
            for a in &res.artifacts {
                println!("  file: {}", a.display());
            }
            if let (Some(cd0), Some(k1)) = (res.extra.get("cd0"), res.extra.get("k1")) {
                println!("\nPaste into the project file to size with this CFD polar:\n[aero_cfd]\ncd0 = {cd0:.5}\nk1 = {k1:.5}");
                if let Some(a) = res.extra.get("cl_alpha_per_deg") {
                    println!("cl_alpha_per_deg = {a:.5}");
                }
                println!("source = \"{id} CFD polar\"");
            }
            Ok(())
        }
    }
}
