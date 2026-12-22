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
        /// aswing, dust, mbdyn, mystran, calculix, su2, openfoam, avl, xfoil, openvsp, aviary, pynastran, code_aster, ccblade, tigl, cadquery, flowunsteady or rcaide (qblade is detection only)
        tool: String,
        project: PathBuf,
        /// Write the deck(s) into this directory and exit without running anything.
        #[arg(long)]
        deck_only: Option<PathBuf>,
        /// Echo the tool's output while it runs.
        #[arg(long)]
        verbose: bool,
        /// Print the result as JSON, including what was run (program, version, hashes, command).
        #[arg(long)]
        json: bool,
    },
    /// Run SU2 over a Latin-hypercube of wing geometries and fit a CFD response surface of CD0
    /// and K1 for the optimizer (`[aero_cfd.surrogate]`). Slow: one meshed CFD polar per point.
    Su2Doe {
        project: PathBuf,
        /// Number of CFD points (at least 10 for the three-variable quadratic).
        #[arg(long, default_value_t = 20)]
        points: usize,
        /// Aspect-ratio range LO:HI.
        #[arg(long, default_value = "6:12")]
        ar: String,
        /// Leading-edge sweep range LO:HI (deg).
        #[arg(long, default_value = "0:30")]
        sweep: String,
        /// Thickness-ratio range LO:HI.
        #[arg(long, default_value = "0.08:0.14")]
        tc: String,
        /// Random seed of the design.
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Write the `[aero_cfd]` block to this file as well as printing it.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn range(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s
        .split_once(':')
        .ok_or(format!("range '{s}' must be LO:HI"))?;
    let f = |x: &str| {
        x.trim()
            .parse::<f64>()
            .map_err(|e| format!("bad number in '{s}': {e}"))
    };
    Ok((f(a)?, f(b)?))
}

fn settings_of(project: &Option<PathBuf>) -> Result<ToolSettings, String> {
    match project {
        None => Ok(ToolSettings::default()),
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            for o in ToolSettings::executable_overrides(&text) {
                eprintln!(
                    "note: ignored {o} in the project file; set ACD_TOOLS_<NAME>_PATH or use PATH"
                );
            }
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
        ToolsCmd::Su2Doe {
            project,
            points,
            ar,
            sweep,
            tc,
            seed,
            out,
        } => {
            let text = std::fs::read_to_string(&project)
                .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
            let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
            let settings = ToolSettings::from_project_toml(&text).map_err(|e| e.to_string())?;
            let sol = solve(&p);
            let model = AircraftModel::from_project(&p, &sol, &settings.inputs)
                .map_err(|e| e.to_string())?;
            let (a, s, t) = (range(&ar)?, range(&sweep)?, range(&tc)?);
            let res = acd_tools::doe::run_su2_doe(
                &model,
                &settings,
                [a.0, s.0, t.0],
                [a.1, s.1, t.1],
                points,
                seed,
                &AtomicBool::new(false),
                |i, n, e| match e {
                    RunEvent::StepStarted(step) => eprintln!("[{i}/{n}] {step} ..."),
                    RunEvent::Workdir(_) | RunEvent::Log(..) => {}
                },
            )
            .map_err(|e| e.to_string())?;
            for l in &res.skipped {
                eprintln!("skipped: {l}");
            }
            let sg = &res.surrogate;
            eprintln!(
                "fitted {} points; rms error cd0 {:.5}, k1 {:.5}",
                sg.points, sg.rms_cd0, sg.rms_k1
            );
            let toml = acd_tools::doe::to_toml(&model, sg).map_err(|e| e.to_string())?;
            println!("{toml}");
            if let Some(o) = out {
                std::fs::write(&o, &toml)
                    .map_err(|e| format!("cannot write {}: {e}", o.display()))?;
                eprintln!("wrote {}", o.display());
            }
            Ok(())
        }
        ToolsCmd::Run {
            tool,
            project,
            deck_only,
            verbose,
            json,
        } => {
            let id: ToolId = tool.parse()?;
            let text = std::fs::read_to_string(&project)
                .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
            let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
            let settings = ToolSettings::from_project_toml(&text).map_err(|e| e.to_string())?;
            let sol = solve(&p);
            let mut model = AircraftModel::from_project(&p, &sol, &settings.inputs)
                .map_err(|e| e.to_string())?;
            let prop_project = model.mission.as_ref().is_some_and(|x| x.propeller);
            if id == ToolId::Ccblade || (id == ToolId::Aviary && prop_project) {
                model
                    .attach_propeller(&settings)
                    .map_err(|e| e.to_string())?;
            }
            if id == ToolId::Tigl {
                model.geometry = Some(acd_oml::export::cpacs::project_geometry_case(&p, &sol)?);
            }
            if id == ToolId::Cadquery {
                model.cad = Some(acd_oml::export::cadquery::project_cad_case(&p, &sol)?);
            }
            if id == ToolId::Avl && p.configuration.is_some() {
                // The configuration builder's surfaces, airfoils and controls instead of the
                // single trapezoid wing and sized tails.
                model.lattice = Some(acd_oml::export::avl::project_lattice_case(&p, &sol)?);
            }
            if matches!(id, ToolId::Su2 | ToolId::Openfoam) && p.configuration.is_some() {
                // The builder's wing sections instead of the NACA 00xx trapezoid.
                acd_oml::export::cfd::project_builder_wing(&mut model, &p, &sol)?;
            }
            if id == ToolId::Flowunsteady {
                let mut case = acd_oml::export::flowunsteady::project_flowu_case(&p, &sol)?;
                case.transition = settings.inputs.flowunsteady_transition;
                model.flowunsteady = Some(case);
            }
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
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            println!(
                "{} finished in {:.1} s ({})",
                id,
                res.elapsed_s,
                res.workdir.display()
            );
            if id == ToolId::Rcaide {
                print!("\n{}\n", acd_tools::tools::rcaide::table_text(&res));
                for n in &res.notes {
                    println!("  note: {n}");
                }
            } else if id == ToolId::Aviary {
                print!("\n{}\n", acd_tools::tools::aviary::table_text(&res));
                for n in &res.notes {
                    println!("  note: {n}");
                }
            } else if id == ToolId::Tigl {
                print!("\n{}\n", acd_tools::tools::tigl::table_text(&res));
                for n in &res.notes {
                    println!("  note: {n}");
                }
            } else if id == ToolId::Cadquery {
                print!("\n{}\n", acd_tools::tools::cadquery::table_text(&res));
                for n in &res.notes {
                    println!("  note: {n}");
                }
            } else if let (ToolId::Ccblade, Some(case)) = (id, &model.propeller) {
                print!("\n{}\n", acd_tools::tools::ccblade::table_text(&res, case));
                for n in &res.notes {
                    println!("  note: {n}");
                }
            } else {
                for l in res.summary_lines() {
                    println!("  {l}");
                }
            }
            for a in &res.artifacts {
                println!("  file: {}", a.display());
            }
            if let (Some(cd0), Some(k1)) = (res.extra.get("cd0"), res.extra.get("k1")) {
                println!("\nPaste into the project file to size with this CFD polar:\n[aero_cfd]\ncd0 = {cd0:.5}\nk1 = {k1:.5}");
                if let Some(a) = res.extra.get("cl_alpha_per_deg") {
                    println!("cl_alpha_per_deg = {a:.5}");
                }
                if res.extra.contains_key("hybrid") {
                    println!("source = \"{id} hybrid polar (CFD lift slope and span loading, buildup CD0)\"");
                } else {
                    println!("source = \"{id} CFD polar\"");
                }
            } else if res.extra.contains_key("polar_rejected") {
                println!("\nNo [aero_cfd] block was produced: the fitted polar failed the physical checks (see the note above). The project keeps its current drag polar.");
            }
            Ok(())
        }
    }
}

/// `acd aeroelastics --aswing`: run the ASWING hook on the sized project and fold its
/// flutter/divergence speeds (m/s EAS, read through `[[tools.aswing.scan]]` rules named
/// `flutter_speed_ms` / `divergence_speed_ms`) into the aeroelastics margin. A missing
/// executable, an incomplete setup or a run without such a number leaves the closed-form result
/// untouched and adds a note; nothing is guessed.
pub fn aswing_margin(
    project: &std::path::Path,
    sol: &acd_core::Solution,
    mut r: acd_core::aeroelastics::AeroelasticsResult,
) -> Result<acd_core::aeroelastics::AeroelasticsResult, String> {
    let text = std::fs::read_to_string(project)
        .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
    let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
    let settings = ToolSettings::from_project_toml(&text).map_err(|e| e.to_string())?;
    let mut model =
        AircraftModel::from_project(&p, sol, &settings.inputs).map_err(|e| e.to_string())?;
    model.vd_eas_ms = Some(r.vd_eas_ms);
    let res = match run_blocking(
        ToolId::Aswing,
        &model,
        &settings,
        &AtomicBool::new(false),
        |e| {
            if let RunEvent::StepStarted(s) = e {
                eprintln!("running {s} ...");
            }
        },
    ) {
        Ok(res) => res,
        Err(e) => {
            let msg = format!("ASWING not used: {e}");
            eprintln!("{msg}");
            r.notes.push(msg);
            return Ok(r);
        }
    };
    if res.flutter_speed_ms.is_none() && res.divergence_speed_ms.is_none() {
        r.notes.push(
            "ASWING ran but no flutter_speed_ms / divergence_speed_ms scan rule matched its output"
                .into(),
        );
        return Ok(r);
    }
    r.notes.push(format!(
        "ASWING speeds are read as m/s EAS from your scan rules ({})",
        res.workdir.display()
    ));
    Ok(r.with_external("ASWING", res.flutter_speed_ms, res.divergence_speed_ms))
}
