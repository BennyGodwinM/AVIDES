use acd_core::library::{self, AircraftClass, Basis, Params};
use acd_core::report::{curve_csv, html, surface_csv};
use acd_core::units::{Dim, UnitSystem};
use acd_core::{solve, Project};
mod pareto_cmd;
mod tools_cmd;
use clap::{Parser, Subcommand, ValueEnum};
use std::{fs, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "acd",
    version,
    about = "Aircraft constraint-diagram and sizing tool"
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
enum ComplianceFormat {
    Text,
    Csv,
    Json,
}

#[derive(Subcommand)]
enum Cmd {
    /// Solve a project file and print a summary; optionally write reports.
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
    },
    /// Multi-objective trade study (Pareto front and weighted-sum sweep).
    Pareto(pareto_cmd::ParetoArgs),
    /// Compliance matrix: every requirement checked against the solved design point.
    Compliance {
        project: PathBuf,
        /// Output format.
        #[arg(long, value_enum, default_value = "text")]
        format: ComplianceFormat,
        /// Display units for the text format (CSV and JSON are always SI).
        #[arg(long, value_enum)]
        units: Option<Units>,
    },
    /// Check a project file without solving it.
    Check { project: PathBuf },
    /// Print the bundled example project to stdout.
    Example,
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
    /// Detect and run external analysis tools (ASWING, DUST, MBDyn, MYSTRAN, CalculiX).
    Tools(tools_cmd::ToolsArgs),
    /// Gradient-based optimization with the OpenMDAO engine (needs Python; see `acd engine`).
    Mdo(acd_mdo::cli::MdoArgs),
    /// Show which Python and OpenMDAO the optimizer would use.
    Engine(acd_mdo::cli::EngineArgs),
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
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.cmd {
        Cmd::Example => {
            print!("{}", include_str!("../../../examples/fighter.toml"));
            Ok(())
        }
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
                    eprintln!("warning: {w}");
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
        Cmd::Pareto(a) => pareto_cmd::run(a),
        Cmd::Tools(a) => tools_cmd::run(a),
        Cmd::Mdo(a) => acd_mdo::cli::run_mdo(a),
        Cmd::Engine(a) => acd_mdo::cli::run_engine(a),
        Cmd::Compliance {
            project,
            format,
            units,
        } => {
            let p = load(&project)?;
            let sol = solve(&p);
            let rows = acd_core::compliance::matrix(&p, &sol);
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
        Cmd::Run {
            project,
            units,
            out,
            format,
            pareto,
        } => {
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
                    let why = if mf.fuel_fraction.is_nan() || mf.fuel_fraction >= 0.9 {
                        format!("mission fuel fraction is {:.2} (>= 0.90) at mid-sweep wing loading: the mission cannot close, shorten the range or lower sfc", mf.fuel_fraction)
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
            let out_dir = out.clone();
            if let Some(dir) = out.filter(|_| format.is_none()) {
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let w = |name: &str, text: String| {
                    fs::write(dir.join(name), text).map_err(|e| e.to_string())
                };
                w("report.html", html(&p, &s, u))?;
                w(
                    "solution.json",
                    serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?,
                )?;
                w("curve.csv", curve_csv(&s))?;
                w("surface.csv", surface_csv(&s))?;
                println!(
                    "wrote report.html, solution.json, curve.csv, surface.csv to {}",
                    dir.display()
                );
            }
            if let Some(list) = format {
                let formats = parsed_formats.clone().unwrap_or_default();
                let _ = &list;
                let dir = out_dir.unwrap_or_else(|| PathBuf::from("report"));
                let pr = pareto_objs
                    .as_ref()
                    .map(|m| acd_core::pareto::pareto_front(&p, &s, m, None));
                let mut input = acd_report::ReportInput::new(&p, &s, u);
                if let Some(r) = &pr {
                    input = input.with_pareto(r);
                }
                for f in acd_report::write_all(&input, &formats, &dir).map_err(|e| e.to_string())? {
                    println!("wrote {}", f.display());
                }
            }
            // Reports are still written (with no design point) so the failure can be inspected.
            if let Some(e) = infeasible {
                return Err(e);
            }
            Ok(())
        }
    }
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
    println!("SHA-256 verified against the release's SHA256SUMS.txt. Installing and restarting...");
    up::apply(kind, &pkg).map_err(|e| e.to_string())
}
