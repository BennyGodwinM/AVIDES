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
        Cmd::Loads { project, json } => {
            let p = load(&project)?;
            let spec = p
                .loads
                .clone()
                .ok_or("the project has no [loads] table (needs at least vc_eas_ms)")?;
            let sol = solve(&p);
            let d = sol.design.as_ref().ok_or("no feasible design point to compute loads for")?;
            let w = d.sized.w0 * acd_core::atmosphere::G0;
            let v = spec.vn(w, d.wing_area, p.aero.cl_max_clean, 0.8)?;
            println!("V-n diagram for '{}' (W0 = {:.0} kg, S = {:.2} m2, W/S = {:.0} N/m2)", p.name, d.sized.w0, d.wing_area, v.wing_loading);
            println!("  stall   Vs1 = {:.1} m/s   Vs- = {:.1} m/s", v.vs1, v.vs_neg);
            println!("  speeds  VA = {:.1}  VB = {:.1}  VC = {:.1}  VD = {:.1} m/s EAS", v.va, v.vb, v.vc, v.vd);
            println!("  gust    Kg = {:.3} (mu = {:.2});  dn at VB/VC/VD = {:.2} / {:.2} / {:.2}", v.kg, v.mass_ratio, v.dn_gust[0], v.dn_gust[1], v.dn_gust[2]);
            println!("  limit   +{:.2} g ({}),  {:.2} g ({})", v.n_limit_pos, v.positive_driver, v.n_limit_neg, v.negative_driver);
            println!("  ultimate +{:.2} g, {:.2} g (factor 1.5)", v.n_ultimate_pos, v.n_ultimate_neg);
            for n in &v.notes {
                println!("  note: {n}");
            }
            if let Some(f) = json {
                fs::write(&f, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Structures { project, json } => {
            let p = load(&project)?;
            let spec = p
                .structures
                .clone()
                .ok_or("the project has no [structures] table (an empty one uses the defaults)")?;
            let sol = solve(&p);
            let d = sol.design.as_ref().ok_or("no feasible design point to size structures for")?;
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
            println!("  wing    b = {:.2} m, root chord {:.2} m, root bending moment {:.0} N m (limit)", w.span_m, w.root_chord_m, w.root_moment_limit_nm);
            println!("          root cap area {:.1} cm2 each; bending material {:.1} kg; box x{:.2} = {:.1} kg", w.root_cap_area_m2 * 1.0e4, w.bending_material_kg, spec.wing_non_optimum_factor, w.box_kg);
            if let Some(f) = &r.fuselage {
                println!("  fuselage  t bending {:.2} mm, t pressure {:.2} mm -> {:.2} mm ({}); shell {:.1} kg", f.t_bending_mm, f.t_pressure_mm, f.t_used_mm, f.governs, f.shell_kg);
            }
            println!("  structural weight (wing box + fuselage shell): {:.1} kg ({:.1} % of W0)", r.total_kg, 100.0 * r.total_kg / d.sized.w0);
            for n in &r.notes {
                println!("  note: {n}");
            }
            if let Some(f) = json {
                fs::write(&f, serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("cannot write {}: {e}", f.display()))?;
            }
            Ok(())
        }
        Cmd::Tools(a) => tools_cmd::run(a),
        Cmd::Mdo(a) => acd_mdo::cli::run_mdo(a),
        Cmd::Engine(a) => acd_mdo::cli::run_engine(a),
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
