use acd_core::library::{self, AircraftClass, Basis, Params};
use acd_core::report::{curve_csv, surface_csv};
use acd_core::units::{Dim, UnitSystem};
use acd_core::{solve, Project};
mod airfoil_cmd;
mod airfoil_xfoil;
mod config_cmd;
mod fleet_cmd;
mod oml_cmd;
mod pareto_cmd;
mod prop_cmd;
mod surrogate_cmd;
mod sync_cmd;
mod tools_cmd;
mod trade_cmd;
mod trades_cmd;
mod uncertainty_cmd;
mod versions_cmd;
mod vlm_cmd;
mod vtol_bemt;
use clap::{Parser, Subcommand, ValueEnum};
use std::{fs, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "acd",
    version,
    about = "AVIDES: Air Vehicle Integrated DEsign Synthesis (command-line interface)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum Units {
    Si,
    Imperial,
}

#[derive(Clone, Copy, ValueEnum)]
enum ComplianceSort {
    Project,
    Margin,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ComplianceFormat {
    Text,
    Csv,
    Json,
}

#[derive(Subcommand)]
enum Cmd {
    /// Solve a project file and print a summary; optionally write reports.
    #[command(alias = "report")]
    Run {
        project: PathBuf,
        /// Display units (default: the project's own setting).
        #[arg(long, value_enum)]
        units: Option<Units>,
        /// Write report.html, solution.json, curve.csv and surface.csv into this directory.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Comma-separated output formats: pdf, xlsx, html, json, csv (or all). Written to --out (default ./report).
        #[arg(long)]
        format: Option<String>,
        /// Include a trade study in the PDF/XLSX reports: comma-separated objectives (w0, empty, fuel, area, thrust, cost).
        #[arg(long)]
        pareto: Option<String>,
        /// Write the full engineering design report (HTML with contents, LaTeX source, PDF and an Excel data workbook) to --out (default ./report).
        #[arg(long)]
        full: bool,
        /// Add the sensitivity tornado and growth factors (acd trades) to the PDF/XLSX reports.
        #[arg(long)]
        trades: bool,
        /// Add an uncertainty study (the project's `[uncertainty]` inputs, else the standard distributions) to the XLSX report.
        #[arg(long)]
        uncertainty: bool,
        /// Exit with status 1 when any design check fails (reports are still written first).
        #[arg(long)]
        strict: bool,
        /// Write a run manifest (input, version, method, headline results) that `acd replay` can repeat.
        #[arg(long)]
        manifest: Option<PathBuf>,
    },
    /// Repeat a run from its manifest and report any difference; exits non-zero when it does not reproduce.
    Replay {
        manifest: PathBuf,
        /// Print the outcome as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Size a rotorcraft, tiltrotor, lift+cruise or multicopter project (vertical lift).
    Vtol {
        project: PathBuf,
        /// Sweep disk loading from MIN to MAX (N/m2) and print the constraint diagram table, e.g. 100,1200.
        #[arg(long, value_name = "MIN,MAX")]
        sweep: Option<String>,
        /// Print the tilt-conversion corridor table (tiltrotor, tiltwing, tilt-prop projects).
        #[arg(long)]
        corridor: bool,
        /// Check the assumed figure of merit with a blade-element (BEMT) rotor design at the sized radius.
        #[arg(long)]
        bemt: bool,
        /// Print the solution as JSON.
        #[arg(long)]
        json: bool,
        /// Apply a rotorcraft requirement set before sizing: SET or SET:CLASS (far27, far29, ads33, sc-vtol; `list` prints them).
        #[arg(long, value_name = "SET[:CLASS]")]
        requirements: Option<String>,
        /// Treat PROJECT as an OML project file: size its `[oml.rotorcraft]` table (what `acd oml` draws) and report mismatches.
        #[arg(long)]
        oml: bool,
    },
    /// Build a PDR or CDR review package (Markdown, HTML, PDF, SVG, traceability CSV).
    Review {
        project: PathBuf,
        /// Preliminary Design Review package.
        #[arg(long, conflicts_with = "cdr")]
        pdr: bool,
        /// Critical Design Review package.
        #[arg(long)]
        cdr: bool,
        /// Output directory.
        #[arg(long)]
        out: PathBuf,
        /// Requirements-library class to trace (see `acd classes`), e.g. fighter.
        #[arg(long)]
        class: Option<String>,
        /// Review date text to print (default: a placeholder).
        #[arg(long)]
        date: Option<String>,
        /// Display units (default: the project's own setting).
        #[arg(long, value_enum)]
        units: Option<Units>,
    },
    /// Multi-objective trade study (Pareto front and weighted-sum sweep).
    Pareto(pareto_cmd::ParetoArgs),
    /// Surrogate models (RBF, Kriging) of a CFD/FEA run table: fit with cross-validation, predict.
    #[command(subcommand)]
    Surrogate(surrogate_cmd::SurrogateCmd),
    /// Requirements trades: cost in weight, fuel, area, thrust of changing one requirement.
    Trade(trade_cmd::TradeArgs),
    /// Configuration choices: cited pros and cons, and side-by-side sizing.
    #[command(subcommand)]
    Config(config_cmd::ConfigCmd),
    /// First-look community noise and emissions (CO2, LTO NOx, jet/propeller noise); report only.
    Environment { project: PathBuf },
    /// Report-only subsystems first look from the `[subsystems]` table: fuel, electrical and hydraulic budgets, thermal.
    Subsystems {
        project: PathBuf,
        /// Print the report as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Compliance matrix: every requirement checked against the solved design point.
    Compliance {
        project: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value = "text")]
        format: ComplianceFormat,
        /// Display units for the text format (CSV and JSON are always SI).
        #[arg(long, value_enum)]
        units: Option<Units>,
        /// Row order: `project` keeps the constraint order, `margin` lists the tightest requirement first.
        #[arg(long, value_enum, default_value = "project")]
        sort: ComplianceSort,
    },
    /// Flight loads: V-n (maneuver and gust) envelope at the sized design point, from the project's `[loads]` table.
    Loads {
        project: PathBuf,
        /// Also write the envelope as JSON to this file.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// First-pass structures: wing box bending material and fuselage shell weight at the sized design point, from the project's `[structures]` table.
    Structures {
        project: PathBuf,
        /// Also write the result as JSON to this file.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Aeroelastics first look: wing divergence and flutter-speed margin against VD, from the project's `[aeroelastics]` table.
    Aeroelastics {
        project: PathBuf,
        /// Also write the result as JSON to this file.
        #[arg(long)]
        json: Option<PathBuf>,
        /// Run ASWING (when found) and compare its flutter/divergence speeds with the margin.
        /// Needs `[tools.aswing] commands` and scan rules `flutter_speed_ms` (m/s EAS); see docs.
        #[arg(long)]
        aswing: bool,
    },
    /// List the project's `[[decision]]` log, newest first; report only.
    Decisions {
        project: PathBuf,
        /// Only show decisions with this status: open, decided or superseded.
        #[arg(long)]
        status: Option<String>,
        /// Also write the log as JSON to this file.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Check a project file without solving it.
    Check { project: PathBuf },
    /// Explain the design point in plain words: active requirements, the cost of each, what pins W/S, and ranked levers.
    Explain {
        project: PathBuf,
        /// Display units (default: the project's own setting).
        #[arg(long, value_enum)]
        units: Option<Units>,
        /// Print the explanation as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Explain an optimizer result (`acd mdo --json > result.json`): bounds hit, active constraints and their cost, and suggestions.
    ExplainMdo {
        /// Result JSON from `acd mdo --json`.
        result: PathBuf,
        /// Project file: compare against its constraint-diagram design point.
        #[arg(long)]
        project: Option<PathBuf>,
        /// Print the explanation as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print the bundled example project to stdout.
    Example,
    /// List the worked textbook examples; with an id, write its project file and print our result against the book's.
    Learn {
        /// Example id (see `acd learn`).
        id: Option<String>,
        /// Project file to write (default: ./<id>.toml).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Redesign real aircraft from their public requirements and compare with the published figures; exits non-zero outside tolerance.
    Benchmark {
        /// Benchmark id (c172, b737, b737_raymer, f16); default: all.
        id: Option<String>,
        /// Print Markdown tables (requirements, published figures with sources) instead of plain text.
        #[arg(long)]
        markdown: bool,
        /// List the benchmark ids and exit.
        #[arg(long)]
        list: bool,
    },
    /// Compare AVIDES with the published values of the validation dossier; exits non-zero on an undocumented miss.
    Validate {
        /// Print the dossier as JSON (cases, per-class statistics, test files).
        #[arg(long)]
        json: bool,
        /// Write the output to this file instead of the terminal.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Check GitHub Releases for a newer version; with --install, download, verify and install it.
    Update {
        /// Download, verify (SHA256SUMS) and install the new version after showing the release notes.
        #[arg(long)]
        install: bool,
        /// Turn the startup update check in the UI on or off (on|off) and exit.
        #[arg(long, value_name = "on|off")]
        startup_check: Option<String>,
    },
    /// List the aircraft-class requirement presets.
    Classes {
        /// Also print the source notes (read from a book / placeholder) for every class.
        #[arg(long)]
        sources: bool,
    },
    /// Create a project file from an aircraft-class preset (see `acd classes`).
    New {
        /// Class identifier, e.g. fighter, trainer, transport, bomber, patrol, uas-tactical, uas-male, uas-hale, light.
        #[arg(long)]
        class: String,
        /// Output file (default: print to stdout).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Payload plus crew, e.g. "1800 kg".
        #[arg(long)]
        payload: Option<String>,
        /// Total cruise range, e.g. "400 nmi" (scales the template's cruise legs).
        #[arg(long)]
        range: Option<String>,
        /// Takeoff distance, e.g. "1500 ft".
        #[arg(long)]
        takeoff: Option<String>,
        /// Apply a requirements set to the class project; `mil3013` (MIL-STD-3013 case definitions) `far25` (FAR 25 climb cases; see --engines) or `far23` (legacy FAR 23 climb cases; add --turbine for turbine airplanes).
        #[arg(long)]
        requirements: Option<String>,
        /// Engine count for `--requirements far25` (2 to 4; default 2).
        #[arg(long, default_value_t = 2)]
        engines: u32,
        /// Turbine airplane for `--requirements far23` (adds the 5,000 ft hot-day cases).
        #[arg(long)]
        turbine: bool,
        /// Twin-engine piston airplane for `--requirements far23` (adds the FAR 23.67 one-engine-out climb).
        #[arg(long)]
        twin: bool,
        /// Landing distance, e.g. "2500 ft".
        #[arg(long)]
        landing: Option<String>,
        /// Project name.
        #[arg(long)]
        name: Option<String>,
    },
    /// Sensitivity tornado, carpet plots, growth factors and DOE sweeps.
    Trades(trades_cmd::TradesArgs),
    /// Uncertainty analysis: seeded Monte Carlo / Latin hypercube over the project's `[uncertainty]` inputs, feasibility of a fixed design and the robust design point.
    Uncertainty(uncertainty_cmd::UncertaintyArgs),
    /// Design snapshots (`<project>.acd-snapshots/`): save, list, show, restore, delete.
    Snapshot(versions_cmd::SnapshotArgs),
    /// Cloud sync of projects, presets and settings with an `acd-sync-server` (needs a build with `--features sync`).
    Sync(sync_cmd::SyncArgs),
    /// Compare two project files or snapshots (`a.toml` or `project.toml@name`): inputs, results, causes.
    Diff(versions_cmd::DiffArgs),
    /// Historical aircraft database: list, stats, regress, and check a design against it.
    Fleet(fleet_cmd::FleetArgs),
    /// Import an AVL (.avl), OpenVSP (.vsp3), XFLR5 plane (.xml) or CPACS (.cpacs, or .xml with a <cpacs> root) model as a starter project.
    ///
    /// The starter project holds the model's reference geometry (area, span, aspect ratio, taper,
    /// sweep, dihedral, tail volumes, CG) in [tools.inputs] and [stability], and the planform as an
    /// [oml] table of overrides for `acd oml` (the sizing part is a placeholder preset: edit it).
    /// With --airframe the surfaces (wing, tails, canard, winglets with sections, twist and NACA
    /// airfoils) and bodies are also written as an acd airframe (JSON). AVL AFILE and BFILE files are
    /// read from the model's folder. Lengths in the file are taken as metres unless --scale is given.
    Import {
        /// Model file: .avl, .vsp3, XFLR5 plane .xml or CPACS (.cpacs, or .xml with a <cpacs> root).
        file: PathBuf,
        /// Write the starter project here (default: print to stdout).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Multiply lengths by this factor to get metres (e.g. 0.3048 for a model in feet).
        #[arg(long, default_value_t = 1.0)]
        scale: f64,
        /// Also write the imported surfaces and bodies as an acd airframe model (JSON) here.
        #[arg(long)]
        airframe: Option<PathBuf>,
    },
    /// Design an airframe (outer mold line) from the solved project and write model files and a report.
    Oml(oml_cmd::OmlArgs),
    /// Detect and run external analysis tools (ASWING, DUST, MBDyn, MYSTRAN, CalculiX).
    Tools(tools_cmd::ToolsArgs),
    /// Airfoil sections: NACA 4/5-digit and CST coordinates, screening aerodynamics, constrained design (generate, analyse, design).
    Airfoil(airfoil_cmd::AirfoilArgs),
    /// Native vortex-lattice screening of a wing and tail: lift slope, induced drag, neutral point, static margin.
    Vlm(vlm_cmd::VlmArgs),
    /// Propeller design (Adkins-Liebeck), BEMT analysis, efficiency map and noise from a prop.toml.
    Prop(prop_cmd::PropArgs),
    /// Run XFOIL at several Reynolds numbers and write the polar files a prop.toml `[airfoil] polar_files` reads.
    PropPolars(prop_cmd::PolarsArgs),
    /// Gradient-based optimization with the OpenMDAO engine (needs Python; see `acd engine`).
    Mdo(acd_mdo::cli::MdoArgs),
    /// Run an OpenMDAO analysis tool (OpenAeroStruct, ...) on a project; `acd analyze --list` shows them.
    Analyze(acd_mdo::cli::AnalyzeArgs),
    /// Propulsion integration first look: installed thrust losses, inlet and nozzle sizing, rubber-engine scaling (report only).
    Install {
        project: PathBuf,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the bundled engine catalog (select one with `[propulsion] engine = "<id>"`).
    Engines {
        /// Print the catalog as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show which Python and OpenMDAO the optimizer would use.
    Engine(acd_mdo::cli::EngineArgs),
}

fn import_cmd(
    file: &std::path::Path,
    out: Option<PathBuf>,
    scale: f64,
    airframe: Option<PathBuf>,
) -> Result<(), String> {
    if !(scale.is_finite() && scale > 0.0) {
        return Err("--scale must be a positive number".into());
    }
    let name = file.to_string_lossy().to_ascii_lowercase();
    let bytes = fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let is_cpacs = name.ends_with(".cpacs")
        || (name.ends_with(".xml") && acd_oml::import::cpacs_model::is_cpacs(&text));
    let mut m = if is_cpacs {
        let (mut af, m) = acd_oml::import::cpacs_model::read(&text)?;
        if let Some(p) = &airframe {
            for s in &mut af.surfaces {
                s.root_le = s.root_le.map(|v| v * scale);
                for q in &mut s.sections {
                    for v in [&mut q.y, &mut q.chord, &mut q.x_le, &mut q.z] {
                        *v *= scale;
                    }
                }
            }
            for b in &mut af.bodies {
                b.y *= scale;
                for q in &mut b.sections {
                    for v in [&mut q.x, &mut q.width, &mut q.height, &mut q.zc] {
                        *v *= scale;
                    }
                }
            }
            let json = serde_json::to_string_pretty(&af).map_err(|e| e.to_string())?;
            fs::write(p, json).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
            eprintln!("wrote {}", p.display());
        }
        m
    } else {
        // read from disk so that AVL AFILE / BFILE files next to the model are found
        acd_tools::import::import_file(file).map_err(|e| e.to_string())?
    };
    m.scale_lengths(scale);
    if let (Some(p), false) = (&airframe, is_cpacs) {
        let (af, notes) = acd_oml::import::model::airframe(&m);
        if af.surfaces.is_empty() {
            return Err("no surface could be turned into an airframe".into());
        }
        let json = serde_json::to_string_pretty(&af).map_err(|e| e.to_string())?;
        fs::write(p, json).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
        eprintln!(
            "wrote {} ({} surfaces, {} bodies)",
            p.display(),
            af.surfaces.len(),
            af.bodies.len()
        );
        m.notes.extend(notes);
    }
    let text = acd_tools::import::to_project_toml(&m);
    // the file must load as a project before it is offered
    Project::from_toml(&text)
        .map_err(|e| format!("internal error: starter project invalid: {e}"))?;
    eprintln!(
        "{} model '{}'{}: S = {:.3} m2, b = {:.3} m, MAC = {:.3} m, AR {:.2}, taper {:.2}, LE sweep {:.1} deg, dihedral {:.1} deg",
        m.format.label(),
        m.name,
        if m.experimental { " (EXPERIMENTAL importer)" } else { "" },
        m.ref_area,
        m.ref_span,
        m.ref_mac,
        m.aspect_ratio,
        m.taper,
        m.sweep_le_deg,
        m.dihedral_deg
    );
    for n in &m.notes {
        eprintln!("  note: {n}");
    }
    match out {
        Some(p) => {
            fs::write(&p, &text).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
            eprintln!("wrote {}", p.display());
        }
        None => print!("{text}"),
    }
    Ok(())
}

fn load(path: &PathBuf) -> Result<Project, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Project::from_toml(&text).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    // `acd pareto | head` closes stdout early: exit quietly instead of a panic message.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info.to_string();
        if msg.contains("Broken pipe") || msg.contains("os error 32") {
            std::process::exit(0);
        }
        default_hook(info);
    }));
    // The `Cmd` enum and the command handlers are large; Windows gives the main thread only
    // 1 MB, which overflowed. Run everything on a thread with a generous stack.
    let worker = std::thread::Builder::new()
        .name("acd-main".into())
        .stack_size(256 * 1024 * 1024)
        .spawn(|| match run(Cli::parse()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        })
        .expect("spawn main worker thread");
    worker.join().unwrap_or(ExitCode::FAILURE)
}

fn replay_cmd(path: &PathBuf, json: bool) -> Result<(), String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let m = acd_core::manifest::Manifest::from_json(&text)?;
    let r = m.replay()?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
        );
    } else {
        for n in &r.notes {
            println!("note: {n}");
        }
        for d in &r.differences {
            println!("differs: {d}");
        }
        if r.differences.is_empty() {
            let how = if r.exact {
                "bit for bit"
            } else {
                "within tolerance"
            };
            println!("run {} reproduced {how}", m.run_id);
        }
    }
    if r.differences.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "run {} was not reproduced ({} difference(s))",
            m.run_id,
            r.differences.len()
        ))
    }
}

fn validate_cmd(json: bool, out: Option<PathBuf>) -> Result<(), String> {
    let d = acd_validation::dossier::run()?;
    let text = if json {
        serde_json::to_string_pretty(&d).map_err(|e| e.to_string())? + "\n"
    } else {
        d.text()
    };
    match out {
        Some(path) => {
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => print!("{text}"),
    }
    let bad = d.unexpected();
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} case(s) differ from their documented result: {}",
            bad.len(),
            bad.iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

fn benchmark_cmd(id: Option<String>, markdown: bool, list: bool) -> Result<(), String> {
    use acd_validation::benchmark::{find, run, CASES};
    if list {
        for c in CASES {
            println!("{:<12} {}", c.id, c.name);
        }
        return Ok(());
    }
    let cases = match &id {
        Some(i) => vec![find(i)
            .ok_or_else(|| format!("unknown benchmark '{i}' (run `acd benchmark --list`)"))?],
        None => CASES.iter().collect(),
    };
    let mut failed = Vec::new();
    for c in cases {
        let r = run(c)?;
        if markdown {
            println!("{}", r.markdown());
        } else {
            println!("{}", r.text());
        }
        if !r.pass() {
            failed.push(c.id);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("outside tolerance: {}", failed.join(", ")))
    }
}

fn learn_cmd(id: Option<String>, out: Option<PathBuf>) -> Result<(), String> {
    let Some(id) = id else {
        for e in acd_core::learn::examples() {
            println!("{:<26} {}", e.id, e.title);
            println!("{:<26} {}, {}, {}", "", e.source, e.chapter, e.pages);
        }
        println!("\nRun `acd learn <id>` to write the project file and compare with the book.");
        return Ok(());
    };
    let e = acd_core::learn::find(&id)
        .ok_or_else(|| format!("unknown example '{id}' (run `acd learn`)"))?;
    let path = out.unwrap_or_else(|| PathBuf::from(format!("{}.toml", e.id)));
    fs::write(&path, e.project_text())
        .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    println!("{}\n{}, {}, {}", e.title, e.source, e.chapter, e.pages);
    println!("Given:");
    for g in &e.given {
        println!("  - {g}");
    }
    println!("Published: {}", e.published);
    println!("Look at: {}", e.look_at);
    println!(
        "\n{:<26} {:>10} {:>10} {:>8} {:>6}",
        "check", "ours", "book", "error", ""
    );
    let mut ok = true;
    for r in e.compare()? {
        ok &= r.pass;
        println!(
            "{:<26} {:>10.4} {:>10.4} {:>7.2}% {:>6}",
            r.label,
            r.ours,
            r.book,
            r.rel_err * 100.0,
            if r.pass { "ok" } else { "OFF" }
        );
    }
    println!(
        "\nwrote {}; open it with `acd run {}` or in the app",
        path.display(),
        path.display()
    );
    if ok {
        Ok(())
    } else {
        Err("a check is outside its tolerance".into())
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.cmd {
        Cmd::Example => {
            print!("{}", include_str!("../../../examples/fighter.toml"));
            Ok(())
        }
        Cmd::Learn { id, out } => learn_cmd(id, out),
        Cmd::Benchmark { id, markdown, list } => benchmark_cmd(id, markdown, list),
        Cmd::Validate { json, out } => validate_cmd(json, out),
        Cmd::Replay { manifest, json } => replay_cmd(&manifest, json),
        Cmd::Update {
            install,
            startup_check,
        } => update_cmd(install, startup_check),
        Cmd::Classes { sources } => {
            for &c in library::classes() {
                let t = library::template(c);
                println!("{:<13} {}", c.id(), c.label());
                println!("{:<13} {}", "", t.summary);
                if sources {
                    for n in &t.sources {
                        let tag = if n.basis == Basis::Read {
                            "read"
                        } else {
                            "placeholder"
                        };
                        println!("{:<13}   [{tag}] {}: {}", "", n.item, n.reference);
                    }
                }
            }
            Ok(())
        }
        Cmd::New {
            class,
            out,
            payload,
            range,
            takeoff,
            landing,
            name,
            requirements,
            engines,
            turbine,
            twin,
        } => {
            let c = AircraftClass::from_id(&class)
                .ok_or_else(|| format!("unknown class '{class}' (run `acd classes`)"))?;
            let mut params = Params::parse(
                payload.as_deref(),
                range.as_deref(),
                takeoff.as_deref(),
                landing.as_deref(),
            )
            .map_err(|e| e.to_string())?;
            params.name = name;
            let mut text = library::to_toml(c, &params).map_err(|e| e.to_string())?;
            if let Some(set) = requirements {
                let mut p =
                    acd_core::project::Project::from_toml(&text).map_err(|e| e.to_string())?;
                let a = match set.to_ascii_lowercase().as_str() {
                    "mil3013" => acd_core::requirements::apply_mil3013(&mut p, c.id()),
                    "far25" => acd_core::requirements::apply_far25(&mut p, engines),
                    "far23" => acd_core::requirements::apply_far23(&mut p, turbine, twin),
                    _ => {
                        return Err(format!(
                            "unknown requirements set '{set}' (available: mil3013, far25, far23)"
                        ))
                    }
                }
                .map_err(|e| e.to_string())?;
                if let Some(w) = &a.warning {
                    match acd_core::requirements::relax_takeoff_to_feasible(&mut p) {
                        Some((old, new)) => eprintln!(
                            "note: takeoff distance lengthened from {old:.0} ft to {new:.0} ft so the preset solves (the specification's 50 ft obstacle definition is stricter than the preset's ground roll)"
                        ),
                        None => eprintln!("warning: {w}"),
                    }
                }
                let body = toml::to_string(&p).map_err(|e| e.to_string())?;
                text = format!("# {} with the `{set}` requirement cases applied ({} added or replaced). Generated by `acd new --requirements`.\n{body}", c.label(), a.added.len());
            }
            match out {
                Some(path) => {
                    fs::write(&path, text)
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    println!(
                        "wrote {} ({}); run it with `acd run {}`",
                        path.display(),
                        c.label(),
                        path.display()
                    );
                }
                None => print!("{text}"),
            }
            Ok(())
        }
        Cmd::Review {
            project,
            pdr,
            cdr,
            out,
            class,
            date,
            units,
        } => {
            if !pdr && !cdr {
                return Err("choose a review type: --pdr or --cdr".into());
            }
            let p = load(&project)?;
            let u = match units {
                Some(Units::Si) => UnitSystem::Si,
                Some(Units::Imperial) => UnitSystem::Imperial,
                None => p.units,
            };
            let s = solve(&p);
            let mut opts = acd_report::ReviewOptions::new(if cdr {
                acd_report::ReviewKind::Cdr
            } else {
                acd_report::ReviewKind::Pdr
            });
            opts.class = class;
            opts.date = date;
            let input = acd_report::ReportInput::new(&p, &s, u);
            for f in acd_report::write_review(&input, &opts, &out).map_err(|e| e.to_string())? {
                println!("wrote {}", f.display());
            }
            Ok(())
        }
        Cmd::Pareto(a) => pareto_cmd::run(a),
        Cmd::Surrogate(c) => surrogate_cmd::run(c),
        Cmd::Trades(a) => trades_cmd::run(a),
        Cmd::Trade(a) => trade_cmd::run(a),
        Cmd::Config(c) => config_cmd::run(c),
        Cmd::Fleet(a) => fleet_cmd::run(a),
        Cmd::Loads { project, json } => {
            let p = load(&project)?;
            let spec = p
                .loads
                .clone()
                .ok_or("the project has no [loads] table (needs at least vc_eas_ms)")?;
            let sol = solve(&p);
            let d = sol
                .design
                .as_ref()
                .ok_or("no feasible design point to compute loads for")?;
            let w = d.sized.w0 * acd_core::atmosphere::G0;
            let v = spec.vn(w, d.wing_area, p.aero.cl_max_clean, 0.8)?;
            println!(
                "V-n diagram for '{}' (W0 = {:.0} kg, S = {:.2} m2, W/S = {:.0} N/m2)",
                p.name, d.sized.w0, d.wing_area, v.wing_loading
            );
            println!(
                "  stall   Vs1 = {:.1} m/s   Vs- = {:.1} m/s",
                v.vs1, v.vs_neg
            );
            println!(
                "  speeds  VA = {:.1}  VB = {:.1}  VC = {:.1}  VD = {:.1} m/s EAS",
                v.va, v.vb, v.vc, v.vd
            );
            println!(
                "  gust    Kg = {:.3} (mu = {:.2});  dn at VB/VC/VD = {:.2} / {:.2} / {:.2}",
                v.kg, v.mass_ratio, v.dn_gust[0], v.dn_gust[1], v.dn_gust[2]
            );
            println!(
                "  limit   +{:.2} g ({}),  {:.2} g ({})",
                v.n_limit_pos, v.positive_driver, v.n_limit_neg, v.negative_driver
            );
            println!(
                "  ultimate +{:.2} g, {:.2} g (factor 1.5)",
                v.n_ultimate_pos, v.n_ultimate_neg
            );
            for n in &v.notes {
                println!("  note: {n}");
            }
            if let Some(f) = json {
                fs::write(
                    &f,
                    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?,
                )
                .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Oml(a) => oml_cmd::run(a),
        Cmd::Structures { project, json } => {
            let p = load(&project)?;
            let spec = p
                .structures
                .clone()
                .ok_or("the project has no [structures] table (an empty one uses the defaults)")?;
            let sol = solve(&p);
            let d = sol
                .design
                .as_ref()
                .ok_or("no feasible design point to size structures for")?;
            // Limit load factor from the V-n diagram when [structures] gives none.
            let n_loads = match (&p.loads, spec.n_limit) {
                (Some(l), None) => {
                    let w = d.sized.w0 * acd_core::atmosphere::G0;
                    Some(l.vn(w, d.wing_area, p.aero.cl_max_clean, 0.8)?.n_limit_pos)
                }
                _ => None,
            };
            let r = spec.size(d.sized.w0, d.wing_area, n_loads)?;
            let w = &r.wing;
            println!("Structures for '{}' (W0 = {:.0} kg, S = {:.2} m2, n_limit = {:.2}, ultimate x{:.2})", p.name, d.sized.w0, d.wing_area, w.n_limit, spec.ultimate_factor);
            println!(
                "  wing    b = {:.2} m, root chord {:.2} m, root bending moment {:.0} N m (limit)",
                w.span_m, w.root_chord_m, w.root_moment_limit_nm
            );
            println!("          root cap area {:.1} cm2 each; bending material {:.1} kg; box x{:.2} = {:.1} kg", w.root_cap_area_m2 * 1.0e4, w.bending_material_kg, spec.wing_non_optimum_factor, w.box_kg);
            if spec.torsion {
                println!("          torsion: root torque {:.0} N m (limit, critical case); spar webs {:.1} kg, extra cover skin {:.1} kg (added to the box unfactored)", w.root_torque_limit_nm, w.web_kg, w.torsion_skin_kg);
            }
            if let Some(f) = &r.fuselage {
                if f.vtail_load_n > 0.0 {
                    println!("  fuselage  vertical tail load {:.0} N (Cn 0.45), side-load shell thickness {:.2} mm", f.vtail_load_n, f.t_vtail_mm);
                }
                println!("  fuselage  t bending {:.2} mm, t pressure {:.2} mm -> {:.2} mm ({}); shell {:.1} kg", f.t_bending_mm, f.t_pressure_mm, f.t_used_mm, f.governs, f.shell_kg);
            }
            println!(
                "  structural weight (wing box + fuselage shell): {:.1} kg ({:.1} % of W0)",
                r.total_kg,
                100.0 * r.total_kg / d.sized.w0
            );
            for n in &r.notes {
                println!("  note: {n}");
            }
            if let Some(f) = json {
                fs::write(
                    &f,
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?,
                )
                .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Aeroelastics {
            project,
            json,
            aswing,
        } => {
            let p = load(&project)?;
            let spec = p
                .aeroelastics
                .clone()
                .ok_or("the project has no [aeroelastics] table (needs torsion_frequency_hz)")?;
            let sol = solve(&p);
            let d = sol
                .design
                .as_ref()
                .ok_or("no feasible design point for the aeroelastics check")?;
            let vd_loads = match &p.loads {
                Some(l) => {
                    let w = d.sized.w0 * acd_core::atmosphere::G0;
                    Some(l.vn(w, d.wing_area, p.aero.cl_max_clean, 0.8)?.vd)
                }
                None => None,
            };
            let mut r = spec.evaluate(d.sized.w0, d.wing_area, vd_loads)?;
            if aswing {
                r = tools_cmd::aswing_margin(&project, &sol, r)?;
            }
            println!(
                "Aeroelastics for '{}' (W0 = {:.0} kg, S = {:.2} m2, b = {:.2} m); VD = {:.1} m/s EAS, required {:.1} m/s ({:.2} x VD)",
                p.name, d.sized.w0, d.wing_area, r.span_m, r.vd_eas_ms, r.required_eas_ms, spec.margin_factor
            );
            if let Some(x) = r.frequency_ratio_bending_to_torsion {
                println!("  frequency ratio bending/torsion = {x:.2}");
            }
            if let Some(v) = &r.divergence {
                println!(
                    "  divergence  q_D = {:.0} Pa, V_D = {:.1} m/s EAS = {:.2} x VD  [{}]",
                    v.q_divergence_pa,
                    v.v_divergence_eas_ms,
                    v.ratio_to_vd,
                    if v.meets_requirement {
                        "ok"
                    } else {
                        "BELOW requirement"
                    }
                );
            }
            if let Some(f) = &r.flutter {
                println!(
                    "  flutter     b_s = {:.3} m, mu (sea level) = {:.1}, FSI required = {:.3}",
                    f.root_semichord_m, f.mass_ratio_at_sea_level, f.fsi_required
                );
                if let (Some(v), Some(x), Some(ok)) =
                    (f.v_flutter_eas_ms, f.ratio_to_vd, f.meets_requirement)
                {
                    println!(
                        "              FSI given {:.3}: V_f = {:.1} m/s EAS = {:.2} x VD  [{}]",
                        f.fsi_given.unwrap_or(0.0),
                        v,
                        x,
                        if ok { "ok" } else { "BELOW requirement" }
                    );
                }
            }
            if let Some(x) = &r.external {
                let line = |what: &str, v: Option<f64>, ratio: Option<f64>, ok: Option<bool>| {
                    if let (Some(v), Some(q), Some(ok)) = (v, ratio, ok) {
                        println!(
                            "  {} {what} V = {v:.1} m/s EAS = {q:.2} x VD  [{}]",
                            x.source,
                            if ok { "ok" } else { "BELOW requirement" }
                        );
                    }
                };
                line(
                    "flutter  ",
                    x.v_flutter_eas_ms,
                    x.flutter_ratio_to_vd,
                    x.flutter_meets_requirement,
                );
                line(
                    "divergence",
                    x.v_divergence_eas_ms,
                    x.divergence_ratio_to_vd,
                    x.divergence_meets_requirement,
                );
            }
            for n in &r.notes {
                println!("  note: {n}");
            }
            if let Some(f) = json {
                fs::write(
                    &f,
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?,
                )
                .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Decisions {
            project,
            status,
            json,
        } => {
            let p = load(&project)?;
            let mut log = acd_core::decisions::report(&p.decision)
                .ok_or("the project has no [[decision]] entries")?;
            if let Some(st) = &status {
                if !["open", "decided", "superseded"].contains(&st.as_str()) {
                    return Err(format!(
                        "unknown status '{st}' (use open, decided or superseded)"
                    ));
                }
                log.entries.retain(|r| r.entry.status.label() == st);
            }
            println!("Decision log for '{}'", p.name);
            print!("{}", log.render(None));
            if let Some(f) = json {
                fs::write(
                    &f,
                    serde_json::to_string_pretty(&log).map_err(|e| e.to_string())?,
                )
                .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Tools(a) => tools_cmd::run(a),
        Cmd::Uncertainty(a) => uncertainty_cmd::run(a),
        Cmd::Snapshot(a) => versions_cmd::run_snapshot(a),
        Cmd::Diff(a) => versions_cmd::run_diff(a),
        Cmd::Sync(a) => sync_cmd::run(a),
        Cmd::Airfoil(a) => airfoil_cmd::run(a),
        Cmd::Vlm(a) => vlm_cmd::run(a),
        Cmd::Prop(a) => prop_cmd::run(a),
        Cmd::PropPolars(a) => prop_cmd::run_polars(a),
        Cmd::Import {
            file,
            out,
            scale,
            airframe,
        } => import_cmd(&file, out, scale, airframe),
        Cmd::Mdo(a) => acd_mdo::cli::run_mdo(a),
        Cmd::Analyze(a) => acd_mdo::cli::run_analyze(a),
        Cmd::Engine(a) => acd_mdo::cli::run_engine(a),
        Cmd::Environment { project } => {
            let p = load(&project)?;
            let s = solve(&p);
            let d = s
                .design
                .as_ref()
                .ok_or("no feasible design point; run `acd run` to see why")?;
            let inp = p.environment.clone().unwrap_or_default();
            let rep = acd_core::environment::evaluate(
                &inp,
                &acd_core::environment::DesignFacts {
                    mission: &p.mission,
                    w0_kg: d.sized.w0,
                    payload_kg: d.sized.payload,
                    end_fraction: d.sized.mission.end_fraction,
                    installed: d.installed,
                    propulsion: &p.propulsion,
                },
            )?;
            print!("{}", rep.format());
            Ok(())
        }
        Cmd::Engines { json } => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(acd_core::engine_catalog::catalog())
                        .map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", acd_core::engine_catalog::list_text());
            }
            Ok(())
        }
        Cmd::Subsystems { project, json } => {
            let p = load(&project)?;
            let ss = p
                .subsystems
                .as_ref()
                .ok_or("the project has no [subsystems] table")?;
            // The sized design point supplies the fuel mass and takeoff mass the table leaves out.
            let sol = solve(&p);
            let sizing = acd_core::subsystems::Sizing {
                w0_kg: sol.design.as_ref().map(|d| d.sized.w0),
                fuel_kg: sol.design.as_ref().map(|d| d.sized.fuel),
            };
            let r = ss.report(sizing)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", r.format_text());
            }
            Ok(())
        }
        Cmd::Install { project, json } => {
            let p = load(&project)?;
            let sol = acd_core::solve(&p);
            let r = acd_core::propulsion_install::analyze(&p, &sol)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", r.render());
            }
            Ok(())
        }
        Cmd::Compliance {
            project,
            format,
            units,
            sort,
        } => {
            let p = load(&project)?;
            let sol = solve(&p);
            let mut rows = acd_core::compliance::matrix(&p, &sol);
            if matches!(sort, ComplianceSort::Margin) {
                acd_core::compliance::sort_by_margin(&mut rows);
            }
            let (met, total) = acd_core::compliance::tally(&rows);
            match format {
                ComplianceFormat::Json => {
                    let v = serde_json::json!({
                        "project": p.name, "met": met, "total": total, "rows": rows,
                    });
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
                    );
                }
                ComplianceFormat::Csv => {
                    println!("constraint,requirement,source,basis,quantity,required,provided,margin,status");
                    let f = |v: Option<f64>| v.map(|v| format!("{v}")).unwrap_or_default();
                    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                    for r in &rows {
                        println!(
                            "{},{},{},{},{:?},{},{},{},{}",
                            q(&r.constraint),
                            q(&r.requirement),
                            q(&r.source),
                            q(&r.basis),
                            r.quantity,
                            f(r.required),
                            f(r.provided),
                            f(r.margin),
                            r.status.label()
                        );
                    }
                }
                ComplianceFormat::Text => {
                    let sys = match units {
                        Some(Units::Imperial) => UnitSystem::Imperial,
                        _ => UnitSystem::Si,
                    };
                    let prop = p.propulsion.is_propeller();
                    let val = |q: acd_core::compliance::Quantity, v: Option<f64>| match (q, v) {
                        (_, None) => "-".to_string(),
                        (acd_core::compliance::Quantity::WingLoading, Some(v)) => {
                            sys.fmt(Dim::WingLoading, v)
                        }
                        (_, Some(v)) if prop => match sys {
                            UnitSystem::Si => format!("{v:.4} W/N"),
                            UnitSystem::Imperial => format!("{:.4} hp/lbf", v * 0.005_965_2),
                        },
                        (_, Some(v)) => format!("{v:.4}"),
                    };
                    println!("Compliance: {met} of {total} met ({})", p.name);
                    for r in &rows {
                        let name = if r.requirement.is_empty() {
                            &r.constraint
                        } else {
                            &r.requirement
                        };
                        println!(
                            "  {:<9} {:<34} req {:>14}  prov {:>14}  margin {:>8}  [{}, {}]",
                            r.status.label(),
                            name,
                            val(r.quantity, r.required),
                            val(r.quantity, r.provided),
                            acd_core::compliance::margin_text(r.margin),
                            r.source,
                            r.basis
                        );
                    }
                }
            }
            Ok(())
        }
        Cmd::Vtol {
            project,
            sweep,
            corridor,
            bemt,
            json,
            requirements,
            oml,
        } => {
            let mut text = fs::read_to_string(&project)
                .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
            // A saved AVIDES project carries the Vertical lift tab's inputs in its [vtol] table.
            if let Ok(mut t) = toml::from_str::<toml::Table>(&text) {
                if !oml && !t.contains_key("rotors") {
                    if let Some(v) = t.remove("vtol") {
                        text = toml::to_string(&v).map_err(|e| e.to_string())?;
                    } else if t.contains_key("constraints") {
                        return Err(format!(
                            "{} is an aircraft project without a [vtol] table; edit the Vertical lift tab and save it, or give a vertical-lift file",
                            project.display()
                        ));
                    }
                }
            }
            let mut layout_dl = None;
            let mut ext = if oml {
                let (vp, dl) = acd_core::rotorcraft_oml::from_project_toml(&text)
                    .map_err(|e| e.to_string())?;
                layout_dl = dl;
                acd_core::rotorcraft_ext::VtolExtProject {
                    project: vp,
                    mission: Vec::new(),
                }
            } else {
                acd_core::rotorcraft_ext::VtolExtProject::from_toml(&text)
                    .map_err(|e| e.to_string())?
            };
            let mut p = ext.project.clone();
            if let Some(spec) = requirements {
                if spec == "list" {
                    for s in acd_core::rotor_requirements::sets().map_err(|e| e.to_string())? {
                        for c in &s.classes {
                            println!("{}:{}  [{}]  {}", s.id, c.id, c.basis, c.description);
                        }
                    }
                    return Ok(());
                }
                let a = acd_core::rotor_requirements::apply_set(&mut p, &spec)
                    .map_err(|e| e.to_string())?;
                eprintln!(
                    "requirements {}:{} ({}): {}\n  source: {}",
                    a.set,
                    a.class,
                    if a.placeholder {
                        "PLACEHOLDER values"
                    } else {
                        "verified"
                    },
                    a.changes.join(", "),
                    a.source
                );
                ext.project = p.clone();
            }
            if bemt {
                let s = acd_core::rotorcraft::size(&p).map_err(|e| e.to_string())?;
                return vtol_bemt::run(&p, &s);
            }
            if corridor {
                let s = acd_core::rotorcraft::size(&p).map_err(|e| e.to_string())?;
                let c = acd_core::rotorcraft_ext::tilt_corridor(&p, s.gross_weight_n, 26)
                    .map_err(|e| e.to_string())?;
                print!("{}", acd_core::rotorcraft_ext::corridor_table(&c));
                return Ok(());
            }
            if let Some(r) = sweep {
                let (a, b) = r.split_once(',').ok_or("--sweep wants MIN,MAX")?;
                let (a, b): (f64, f64) = (
                    a.trim().parse().map_err(|_| "bad MIN")?,
                    b.trim().parse().map_err(|_| "bad MAX")?,
                );
                println!(
                    "DL N/m2, hover W/N, climb W/N, OEI W/N, cruise W/N, installed W/N, gross kg"
                );
                for d in acd_core::rotorcraft::disk_loading_sweep(&p, a, b, 25) {
                    println!(
                        "{:.0}, {:.2}, {}, {}, {:.2}, {:.2}, {:.0}",
                        d.disk_loading,
                        d.hover_w_per_n,
                        d.climb_w_per_n.map_or("-".into(), |x| format!("{x:.2}")),
                        d.oei_w_per_n.map_or("-".into(), |x| format!("{x:.2}")),
                        d.cruise_w_per_n,
                        d.installed_w_per_n,
                        d.gross_mass_kg
                    );
                }
                return Ok(());
            }
            let s = acd_core::rotorcraft::size(&p).map_err(|e| e.to_string())?;
            if oml {
                for m in acd_core::rotorcraft_oml::check(&p, &s, layout_dl) {
                    eprintln!("oml mismatch: {m}");
                }
            }
            let basis = p
                .requirements
                .set
                .as_deref()
                .map(acd_core::rotor_requirements::basis_line);
            let warnings = acd_core::vtol_envelope::warnings(&p);
            let record = acd_core::vtol_envelope::RunRecord::of(&p);
            if json {
                let mut v = serde_json::to_value(&s).map_err(|e| e.to_string())?;
                v["requirements_basis"] = serde_json::json!(basis);
                v["warnings"] = serde_json::json!(warnings);
                v["record"] = serde_json::json!(record);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            if let Some(b) = &basis {
                println!("{b}");
            }
            for w in &warnings {
                println!("Warning: {w}");
            }
            println!("Run record: {}", record.line());
            println!("{}", s.name);
            if oml {
                for g in &s.groups {
                    match g.radius_m {
                        Some(r) => println!(
                            "  group {:<14} {} x {:<6} radius {:.2} m, {} blades",
                            g.name,
                            g.count,
                            format!("{:?}", g.role).to_lowercase(),
                            r,
                            g.blades
                        ),
                        None => println!(
                            "  group {:<14} {} x cruise  radius sized by acd oml",
                            g.name, g.count
                        ),
                    }
                }
            }
            println!(
                "  gross mass        {:.0} kg ({} iterations)",
                s.gross_mass_kg, s.iterations
            );
            println!(
                "  rotor radius      {:.2} m (disk area {:.1} m2 total)",
                s.rotor_radius_m, s.disk_area_m2
            );
            if s.wing_area_m2 > 0.0 {
                println!("  wing area         {:.1} m2", s.wing_area_m2);
            }
            println!(
                "  installed power   {:.0} kW ({:.1} W/N), driven by: {}",
                s.installed_power_w / 1e3,
                s.installed_power_to_weight,
                s.driving_case
            );
            println!(
                "  hover loading     {:.2} N/kW",
                s.hover_power_loading_n_per_kw
            );
            println!(
                "  cruise            {:.0} kW, L/D {:.1}",
                s.cruise_power_w / 1e3,
                s.cruise_lift_to_drag
            );
            println!("  masses            structure {:.0}, powerplant {:.0}, energy {:.0}, payload {:.0} kg", s.structure_mass_kg, s.powerplant_mass_kg, s.energy_mass_kg, s.payload_mass_kg);
            for c in &s.cases {
                println!(
                    "  case {:<22} {:.1} W/N  (installed {:.0} kW)",
                    c.name,
                    c.power_per_weight,
                    c.installed_power / 1e3
                );
            }
            let x = acd_core::rotorcraft_ext::solve_ext(&ext).map_err(|e| e.to_string())?;
            print!("{}", acd_core::rotorcraft_ext::extras_text(&x));
            Ok(())
        }
        Cmd::Check { project } => {
            let p = load(&project)?;
            println!(
                "ok: '{}' with {} constraints and {} mission segments",
                p.name,
                p.constraints.len(),
                p.mission.len()
            );
            Ok(())
        }
        Cmd::Explain {
            project,
            units,
            json,
        } => {
            let p = load(&project)?;
            let u = match units {
                Some(Units::Si) => UnitSystem::Si,
                Some(Units::Imperial) => UnitSystem::Imperial,
                None => p.units,
            };
            let s = solve(&p);
            let e = acd_core::explain::explain(&p, &s, u)
                .ok_or("no feasible design point to explain: run `acd run` for the reason")?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&e).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", acd_core::explain::to_text(&e, u));
            }
            Ok(())
        }
        Cmd::ExplainMdo {
            result,
            project,
            json,
        } => {
            let text = std::fs::read_to_string(&result)
                .map_err(|e| format!("cannot read {}: {e}", result.display()))?;
            let r: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| format!("{} is not valid JSON: {e}", result.display()))?;
            let pt = match project {
                Some(path) => {
                    let s = solve(&load(&path)?);
                    s.design
                        .as_ref()
                        .map(|d| acd_core::explain_mdo::DiagramPoint {
                            ws: d.ws,
                            loading: d.loading,
                        })
                }
                None => None,
            };
            let e = acd_core::explain_mdo::explain_mdo(&r, pt);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&e).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", acd_core::explain_mdo::to_text(&e));
            }
            Ok(())
        }
        Cmd::Run {
            project,
            units,
            out,
            format,
            pareto,
            full,
            trades,
            uncertainty,
            strict,
            manifest,
        } => {
            let format = if full {
                Some(match format {
                    Some(f) => format!("{f},full"),
                    None => "full".to_string(),
                })
            } else {
                format
            };
            // Validate the output arguments before solving or printing anything.
            let parsed_formats = match &format {
                Some(list) => {
                    Some(acd_report::Format::parse_list(list).map_err(|e| e.to_string())?)
                }
                None => None,
            };
            let pareto_objs = match &pareto {
                Some(o) => {
                    let objs: Vec<String> = o.split(',').map(String::from).collect();
                    Some(pareto_cmd::parse_objectives(&objs)?)
                }
                None => None,
            };
            let p = load(&project)?;
            let u = match units {
                Some(Units::Si) => UnitSystem::Si,
                Some(Units::Imperial) => UnitSystem::Imperial,
                None => p.units,
            };
            let t0 = std::time::Instant::now();
            let s = solve(&p);
            let dt = t0.elapsed();
            // Written first, so an infeasible run can be replayed too.
            if let Some(path) = &manifest {
                let m = acd_core::manifest::Manifest::new(&p, &s)?;
                let text = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
                if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
                println!("run {} recorded in {}", m.run_id, path.display());
            }
            println!(
                "{}  (solved in {:.1} ms on {} threads)",
                s.name,
                dt.as_secs_f64() * 1e3,
                rayon_threads()
            );
            let mut infeasible: Option<String> = None;
            match &s.design {
                None => {
                    let r = p.resolve();
                    let mid = 0.5 * (p.sweep.ws_min.0 + p.sweep.ws_max.0);
                    let mf = acd_core::mission::fuel_fraction(
                        &p.mission,
                        &r.aero,
                        mid,
                        p.masses.fuel_reserve_factor,
                    );
                    let blockers = infeasible_drivers(&s);
                    let why = if mf.fuel_fraction.is_nan() || mf.fuel_fraction >= 0.9 {
                        format!("mission fuel fraction is {:.2} (>= 0.90) at mid-sweep wing loading: the mission cannot close, shorten the range or lower sfc", mf.fuel_fraction)
                    } else if !blockers.is_empty() {
                        format!(
                            "no wing loading in the sweep can meet the constraint(s) {} (unreachable at every swept W/S: the requirement exceeds what the aerodynamic model allows, e.g. a speed above the drag-limited maximum, a load factor above the lift limit, or a rate the thrust lapse cannot give); relax them or change cd0, k1 or the propulsion model",
                            blockers.join(", ")
                        )
                    } else {
                        "no (W/S, loading) point satisfies all constraints within the sweep and the weight closure; relax a constraint, widen the sweep, or check fixed_fraction, engine_specific and wing_mass_per_area".to_string()
                    };
                    infeasible = Some(format!("no feasible design point found: {why}"));
                }
                Some(d) => {
                    println!(
                        "  objective      minimum {} = {}",
                        s.objective_label,
                        u.fmt(Dim::Mass, d.objective)
                    );
                    println!("  W/S            {}", u.fmt(Dim::WingLoading, d.ws));
                    println!("  {:<14} {:.3}", s.axis_label, d.loading);
                    println!("  wing area      {}", u.fmt(Dim::Area, d.wing_area));
                    println!("  active         {}", d.active.join(", "));
                    println!(
                        "  buildup        payload {} | fuel {} | wing {} | engine {} | other {}",
                        u.fmt(Dim::Mass, d.sized.payload),
                        u.fmt(Dim::Mass, d.sized.fuel),
                        u.fmt(Dim::Mass, d.sized.wing),
                        u.fmt(Dim::Mass, d.sized.engine),
                        u.fmt(Dim::Mass, d.sized.fixed)
                    );
                }
            }
            if let Some(b) = &s.component_weights {
                println!();
                print!(
                    "{}",
                    b.format_table(s.design.as_ref().map(|d| d.sized.empty))
                );
            }
            if let Some(e) = &s.engine {
                println!();
                print!("{}", e.render());
            }
            if let Some(sv) = &p.survivability {
                println!();
                let e = acd_core::survivability::estimate(sv, &p.stores);
                print!("{}", acd_core::survivability::format_table(&e, sv));
            }
            if !p.stores.is_empty() {
                println!();
                print!(
                    "{}",
                    acd_core::stores::format_table(
                        &p.stores,
                        &p.store_opts(),
                        s.design.as_ref().map(|d| d.wing_area)
                    )
                );
                if let Some(d) = &s.design {
                    let t = acd_core::stores::size(&p.stores, &p.store_opts()).total_mass;
                    if t > d.sized.payload {
                        println!(
                            "  note: stores ({t:.0} kg) exceed masses.payload ({:.0} kg); sizing uses masses.payload only",
                            d.sized.payload
                        );
                    }
                }
            }
            if let Some(perf) = &s.performance {
                if let Some(pr) = &perf.payload_range {
                    println!(
                        "\nPayload-range (Breguet cruise at {:.1} km, {:.0} m/s; {})",
                        pr.altitude_m / 1000.0,
                        pr.speed_ms,
                        if pr.tank_is_placeholder {
                            "tank capacity is a placeholder, set [performance] tank_capacity"
                                .to_string()
                        } else {
                            format!("tank capacity {:.0} kg", pr.tank_kg)
                        }
                    );
                    for l in pr.lines() {
                        println!("  {l}");
                    }
                }
                if let Some(m) = &perf.ps_map {
                    println!("\n{}", m.summary());
                }
            }
            if let Some(st) = &s.stability {
                println!("\nStatic stability (design level)");
                for (k, v) in st.rows() {
                    println!("  {k:<30} {v}");
                }
                for c in st
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(m) = &s.multimission {
                println!("\nMulti-mission envelope (heaviest mission sets the design)");
                for l in m.lines() {
                    println!("  {l}");
                }
            }
            if let Some(b) = &s.supersonic {
                println!("\nSupersonic first look");
                for (k, v) in b.rows() {
                    println!("  {k:<40} {v}");
                }
                for c in b
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(b) = &s.ir_signature {
                println!("\nIR signature");
                for (k, v) in b.rows() {
                    println!("  {k:<44} {v}");
                }
                for c in b
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
                for n in &b.notes {
                    println!("  ! {n}");
                }
            }
            if let Some(c) = &s.concepts {
                println!("\nConcept down-select");
                for (k, v) in c.rows() {
                    println!("  {k:<30} {v}");
                }
            }
            if let Some(q) = &s.qfd {
                println!("\nRequirements derivation (QFD)");
                for (k, v) in q.rows() {
                    println!("  {k:<30} {v}");
                }
                for n in &q.notes {
                    println!("  ! {n}");
                }
            }
            if let Some(f) = &s.family {
                println!("\nAircraft family (variants against the sized base)");
                for l in f.lines() {
                    println!("  {l}");
                }
            }
            if let Some(b) = &s.balance {
                println!("\nWeight and balance");
                for (k, v) in b.rows() {
                    println!("  {k:<30} {v}");
                }
                for c in b
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(m) = &s.materials {
                println!("\nMaterials trade (report only)");
                for (k, v) in m.rows() {
                    println!("  {k:<40} {v}");
                }
                for l in m.table_lines() {
                    println!("  {l}");
                }
                if let Some(n) = m.notes.first() {
                    println!("  ! {n}");
                }
            }
            if let Some(b) = &s.landing_gear {
                println!("\nLanding gear");
                for (k, v) in b.rows() {
                    println!("  {k:<30} {v}");
                }
                for c in b
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(b) = &s.carrier {
                println!("\nCarrier and austere-field operations");
                for (k, v) in b.rows() {
                    println!("  {k:<46} {v}");
                }
                for c in b
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
                if let Some(n) = b.notes.first() {
                    println!("  ! {n}");
                }
            }
            if let Some(sr) = &s.solar {
                println!("\nSolar energy balance");
                for (k, v) in sr.rows() {
                    println!("  {k:<30} {v}");
                }
                for c in sr
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(pt) = &s.powertrain {
                println!("\nElectric and hybrid powertrain");
                for (k, v) in pt.rows() {
                    println!("  {k:<30} {v}");
                }
                for c in pt
                    .checks
                    .iter()
                    .filter(|c| c.status != acd_core::stability::Status::Ok)
                {
                    println!(
                        "  ! {}: {:.3} ({}), expected {}",
                        c.name,
                        c.value,
                        c.status_text(),
                        c.range_text()
                    );
                }
            }
            if let Some(d) = &s.decisions {
                println!("\nDecision log");
                print!("{}", d.render(Some(5)));
            }
            let trade = pareto_objs.as_ref().map(|m| {
                let cands = acd_core::pareto::candidates(&p, &s);
                let ds = acd_core::design_space::summarize(&s, &cands, p.propulsion.is_propeller());
                (acd_core::pareto::front_of(cands, m, None), ds)
            });
            let design_space = trade.as_ref().and_then(|(_, d)| d.as_ref());
            if let Some(d) = design_space {
                println!("\nDesign space");
                print!("{}", d.render(u));
            }
            if !s.design_checks.is_empty() {
                let t = s.design_checks.tally();
                println!(
                    "\nDesign checks: {} pass, {} warn, {} fail",
                    t.pass, t.warn, t.fail
                );
                for c in s.design_checks.failing() {
                    println!("  ! {}", acd_core::checks::DesignChecks::line(c));
                }
            }
            let out_dir = out.clone();
            if let Some(dir) = out.filter(|_| format.is_none()) {
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let input = acd_report::ReportInput::new(&p, &s, u);
                let mark = acd_report::stamp::Stamp::of(&input);
                let w = |name: &str, text: String| {
                    let text = if name.ends_with(".csv") {
                        mark.csv(&text)
                    } else {
                        text
                    };
                    fs::write(dir.join(name), text).map_err(|e| e.to_string())
                };
                w(
                    "report.html",
                    mark.html(&acd_core::report::html_with(&p, &s, u, design_space)),
                )?;
                w(
                    "run_info.json",
                    acd_report::stamp::sidecar(&input).map_err(|e| e.to_string())?,
                )?;
                w(
                    "solution.json",
                    serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?,
                )?;
                if let Some(m) = &s.multimission {
                    w("multimission.csv", m.csv())?;
                }
                if let Some(f) = &s.family {
                    w("family.csv", f.csv())?;
                }
                w("curve.csv", curve_csv(&s))?;
                w("surface.csv", surface_csv(&s))?;
                if !s.design_checks.is_empty() {
                    w("design_checks.csv", s.design_checks.csv())?;
                }
                if let Some(perf) = &s.performance {
                    if let Some(pr) = &perf.payload_range {
                        w("payload_range.csv", pr.csv())?;
                    }
                    if let Some(m) = &perf.ps_map {
                        w("ps_map.csv", m.csv())?;
                    }
                }
                println!(
                    "wrote report.html, solution.json, curve.csv, surface.csv (and design_checks.csv, payload_range.csv, ps_map.csv when charts exist) to {}",
                    dir.display()
                );
            }
            if let Some(list) = format {
                let formats = parsed_formats.clone().unwrap_or_default();
                let _ = &list;
                let dir = out_dir.unwrap_or_else(|| PathBuf::from("report"));
                let pr = trade.as_ref().map(|(r, _)| r);
                let mut input = acd_report::ReportInput::new(&p, &s, u);
                if let Some(r) = pr {
                    input = input.with_pareto(r);
                }
                if let Some(d) = design_space {
                    input = input.with_design_space(d);
                }
                let tor = trades
                    .then(|| acd_trades::tornado(&p, &acd_trades::TornadoOpts::default(), None))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                let gro = trades.then(|| acd_trades::growth(&p, None).ok()).flatten();
                if let Some(t) = &tor {
                    input = input.with_trades(t, gro.as_ref());
                }
                let unc = if uncertainty {
                    let mut spec = acd_uncertainty::spec::UncertaintySpec::from_project(&p)
                        .map_err(|e| e.to_string())?
                        .unwrap_or_default();
                    if spec.inputs.is_empty() {
                        spec.inputs = acd_uncertainty::presets::default_inputs(&p);
                    }
                    Some(
                        acd_uncertainty::run(&p, &spec, &Default::default(), None)
                            .map_err(|e| e.to_string())?,
                    )
                } else {
                    None
                };
                if let Some(u) = &unc {
                    input = input.with_uncertainty(u);
                }
                for f in acd_report::write_all(&input, &formats, &dir).map_err(|e| e.to_string())? {
                    println!("wrote {}", f.display());
                }
            }
            // Reports are still written (with no design point) so the failure can be inspected.
            if let Some(e) = infeasible {
                return Err(e);
            }
            if strict && s.design_checks.has_failures() {
                return Err(format!(
                    "{} design check(s) failed (--strict)",
                    s.design_checks.tally().fail
                ));
            }
            Ok(())
        }
    }
}

/// Constraints that have no solution at any swept wing loading (the usual reason a project is infeasible).
fn infeasible_drivers(s: &acd_core::solve::Solution) -> Vec<String> {
    if s.curve.is_empty() {
        return Vec::new();
    }
    s.constraint_names
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            s.curve
                .iter()
                .all(|c| c.per_constraint.get(*i).is_some_and(|v| v.is_none()))
        })
        .map(|(_, n)| format!("\"{n}\""))
        .collect()
}

fn rayon_threads() -> usize {
    std::env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

fn update_cmd(install: bool, startup_check: Option<String>) -> Result<(), String> {
    use acd_update as up;
    if let Some(v) = startup_check {
        let mut s = up::Settings::load();
        s.check_on_startup = match v.as_str() {
            "on" => true,
            "off" => false,
            _ => return Err("--startup-check takes on or off".into()),
        };
        s.save();
        println!("startup update check: {v}");
        return Ok(());
    }
    let cur = env!("CARGO_PKG_VERSION");
    let Some(rel) = up::check(cur).map_err(|e| e.to_string())? else {
        println!("acd {cur} is up to date.");
        return Ok(());
    };
    up::log_event(&format!("found {}", rel.tag_name));
    println!(
        "New version {} available (you have {cur}).\n\n{}\n",
        rel.tag_name,
        rel.notes()
    );
    if !install {
        println!("Run `acd update --install` to download, verify and install it.");
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let kind = up::install_kind(&exe);
    let mut last = 0;
    let pkg = up::download_verified(&rel, kind, &up::download_dir(), &mut |d, t| {
        if t > 0 && d * 10 / t != last {
            last = d * 10 / t;
            eprintln!("downloaded {}%", last * 10);
        }
    })
    .map_err(|e| e.to_string())?;
    up::log_event("verified");
    println!("SHA-256 verified against the release's SHA256SUMS.txt. Installing and restarting...");
    up::apply(kind, &pkg).map_err(|e| e.to_string())
}
