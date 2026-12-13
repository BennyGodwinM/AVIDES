//! `acd uncertainty`: Monte Carlo / Latin hypercube uncertainty analysis and robust design.

use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use acd_uncertainty::spec::{Sampling, UncertaintySpec};
use acd_uncertainty::study::{RunOptions, StudyResult};
use clap::{Args, ValueEnum};
use std::fmt::Write as _;
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum SamplingArg {
    Lhs,
    Mc,
}

#[derive(Args)]
pub struct UncertaintyArgs {
    pub project: PathBuf,
    /// Number of samples (default: `[uncertainty] samples`, else 2000).
    #[arg(long)]
    pub samples: Option<usize>,
    /// Random seed (default: `[uncertainty] seed`, else 42). Same seed, same answer, on any thread count.
    #[arg(long)]
    pub seed: Option<u64>,
    /// Reliability target for the robust design and the report, for example 0.95.
    #[arg(long)]
    pub reliability: Option<f64>,
    /// Sampling scheme.
    #[arg(long, value_enum)]
    pub sampling: Option<SamplingArg>,
    /// Wing loading of the fixed design to test, for example "70 psf" (default: the nominal optimum).
    #[arg(long)]
    pub ws: Option<String>,
    /// Thrust (or power) loading of the fixed design to test.
    #[arg(long)]
    pub loading: Option<f64>,
    /// Also find the robust design: the lowest-mass point that meets the reliability target.
    #[arg(long)]
    pub robust: bool,
    /// Also compute Sobol indices (independent inputs only; costs n (d + 2) more solves).
    #[arg(long)]
    pub sobol: bool,
    /// Use the standard distributions for this project when it has no `[uncertainty]` inputs.
    #[arg(long)]
    pub presets: bool,
    /// List the project parameters that can be made uncertain and exit.
    #[arg(long)]
    pub list_parameters: bool,
    /// Machine-readable output.
    #[arg(long)]
    pub json: bool,
    /// With --json, include every sample (inputs and outputs).
    #[arg(long)]
    pub raw: bool,
    /// Show SI units instead of the project's.
    #[arg(long)]
    pub si: bool,
}

fn pct(x: f64) -> String {
    format!("{:.1} %", 100.0 * x)
}

pub fn run(a: UncertaintyArgs) -> Result<(), String> {
    let text = fs::read_to_string(&a.project)
        .map_err(|e| format!("cannot read {}: {e}", a.project.display()))?;
    let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
    if a.list_parameters {
        for (n, v) in acd_uncertainty::model::available_parameters(&p) {
            println!("{n:<56} {v}");
        }
        return Ok(());
    }
    let mut spec = UncertaintySpec::from_project(&p)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    if spec.inputs.is_empty() {
        if a.presets {
            spec.inputs = acd_uncertainty::presets::default_inputs(&p);
        } else {
            return Err("the project has no [uncertainty] inputs; add some, or pass --presets for the standard distributions".into());
        }
    }
    if let Some(s) = a.sampling {
        spec.sampling = match s {
            SamplingArg::Lhs => Sampling::Lhs,
            SamplingArg::Mc => Sampling::MonteCarlo,
        };
    }
    let mut opts = RunOptions {
        samples: a.samples,
        seed: a.seed,
        reliability: a.reliability,
        sobol: a.sobol,
        keep_raw: a.raw,
        ..Default::default()
    };
    if a.ws.is_some() != a.loading.is_some() {
        return Err("--ws and --loading go together".into());
    }
    if let (Some(w), Some(l)) = (&a.ws, a.loading) {
        let ws = acd_core::units::parse_quantity(w, Dim::WingLoading).map_err(|e| e.to_string())?;
        opts.design_point = Some((ws, l));
    }
    spec.validate().map_err(|e| e.to_string())?;
    let t0 = std::time::Instant::now();
    let r = acd_uncertainty::run(&p, &spec, &opts, None).map_err(|e| e.to_string())?;
    let t_study = t0.elapsed();
    let robust = if a.robust {
        Some(acd_uncertainty::find_robust(&p, &spec, &opts, None).map_err(|e| e.to_string())?)
    } else {
        None
    };
    if a.json {
        let mut v = serde_json::json!({ "study": r });
        if let Some(rb) = &robust {
            v["robust"] = serde_json::to_value(rb).map_err(|e| e.to_string())?;
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let u = if a.si { UnitSystem::Si } else { p.units };
    print!("{}", format_study(&r, u, p.propulsion.is_propeller()));
    if let Some(rb) = &robust {
        print!("{}", format_robust(rb, u, p.propulsion.is_propeller()));
    }
    println!("({} samples in {:.1} s)", r.samples, t_study.as_secs_f64());
    Ok(())
}

fn load_str(l: f64, prop: bool) -> String {
    if prop {
        format!("{l:.4} W/N")
    } else {
        format!("{l:.3}")
    }
}

pub fn format_study(r: &StudyResult, u: UnitSystem, prop: bool) -> String {
    let m = |x: f64| u.fmt(Dim::Mass, x);
    let w = |x: f64| u.fmt(Dim::WingLoading, x);
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{}: {} samples ({}, seed {}), {} inputs",
        r.name,
        r.samples,
        r.sampling,
        r.seed,
        r.inputs.len()
    );
    let _ = writeln!(s, "\nInputs");
    for i in &r.inputs {
        let _ = writeln!(
            s,
            "  {:<44} {:<10} nominal {:<10.4} sd {:<9.4} 5-95 % {:.4} .. {:.4}",
            i.name, i.dist, i.nominal, i.sd, i.p05, i.p95
        );
    }
    let _ = writeln!(
        s,
        "\nMinimum-{} design (nominal): W/S {}, loading {}, mass {}, fuel {}{}",
        r.objective,
        w(r.nominal.ws),
        load_str(r.nominal.loading, prop),
        m(r.nominal.w0),
        m(r.nominal.fuel),
        r.nominal
            .driver
            .as_ref()
            .map(|d| format!(", driven by {d}"))
            .unwrap_or_default()
    );
    let _ = writeln!(s, "\nDistribution of the minimum-mass design");
    let _ = writeln!(
        s,
        "  {:<14} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "", "mean", "sd", "5 %", "50 %", "95 %"
    );
    for (n, x, f) in [
        ("takeoff mass", &r.mass, true),
        ("fuel mass", &r.fuel, true),
    ] {
        let _ = writeln!(
            s,
            "  {:<14} {:>12} {:>12} {:>12} {:>12} {:>12}",
            n,
            if f { m(x.mean) } else { String::new() },
            if f { m(x.sd) } else { String::new() },
            m(x.p05),
            m(x.p50),
            m(x.p95)
        );
    }
    let _ = writeln!(
        s,
        "  {:<14} {:>12.4} {:>12.4} {:>12.4} {:>12.4} {:>12.4}",
        "loading", r.loading.mean, r.loading.sd, r.loading.p05, r.loading.p50, r.loading.p95
    );
    let _ = writeln!(s, "\nProbability that each constraint drives the design");
    for (n, p) in r.drivers.iter().take(8) {
        let _ = writeln!(s, "  {:<44} {:>8}", n, pct(*p));
    }
    let _ = writeln!(
        s,
        "\nFixed design ({}): W/S {}, loading {}",
        r.fixed.source,
        w(r.fixed.ws),
        load_str(r.fixed.loading, prop)
    );
    let _ = writeln!(
        s,
        "  probability that every constraint is met: {} (95 % interval {} to {})",
        pct(r.fixed.p_feasible),
        pct(r.fixed.ci95.0),
        pct(r.fixed.ci95.1)
    );
    let _ = writeln!(
        s,
        "  mass of this design: mean {}, 5 % {}, 95 % {}",
        m(r.fixed.mass.mean),
        m(r.fixed.mass.p05),
        m(r.fixed.mass.p95)
    );
    let mut v: Vec<&(String, f64)> = r.fixed.violation.iter().filter(|x| x.1 > 0.0).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    if !v.is_empty() {
        let _ = writeln!(s, "  probability each constraint is violated:");
        for (n, p) in v.iter().take(6).map(|x| (&x.0, x.1)) {
            let _ = writeln!(s, "    {:<42} {:>8}", n, pct(p));
        }
    }
    let _ = writeln!(
        s,
        "\nSensitivity of takeoff mass (Spearman rank correlation, first-order variance share)"
    );
    let mut rows: Vec<_> = r.sensitivity.iter().collect();
    rows.sort_by(|a, b| b.s1_mass.total_cmp(&a.s1_mass));
    for x in rows.iter().take(10) {
        let _ = writeln!(
            s,
            "  {:<44} rho {:>6.2}   S1 {:>6.1} %",
            x.name,
            x.spearman_mass,
            100.0 * x.s1_mass
        );
    }
    if let Some(so) = &r.sobol {
        let _ = writeln!(s, "\nSobol indices (first order / total)");
        for x in so {
            let _ = writeln!(s, "  {:<44} {:>6.3} / {:>6.3}", x.name, x.first, x.total);
        }
    }
    if let Some(c) = r.convergence.last() {
        let _ = writeln!(
            s,
            "\nConvergence at n = {}: mean mass {} +/- {} (95 %), P(feasible) {} within {} to {}",
            c.n,
            m(c.mean_mass),
            m(0.5 * (c.ci_high - c.ci_low)),
            pct(c.p_feasible),
            pct(c.p_ci_low),
            pct(c.p_ci_high)
        );
    }
    for n in &r.notes {
        let _ = writeln!(s, "note: {n}");
    }
    s
}

pub fn format_robust(r: &acd_uncertainty::RobustResult, u: UnitSystem, prop: bool) -> String {
    let m = |x: f64| u.fmt(Dim::Mass, x);
    let w = |x: f64| u.fmt(Dim::WingLoading, x);
    let mut s = String::new();
    let _ = writeln!(
        s,
        "\nRobust design for {} reliability, minimising the {}",
        pct(r.reliability),
        r.objective
    );
    let _ = writeln!(
        s,
        "  W/S {}, loading {}   (nominal optimum: W/S {}, loading {})",
        w(r.ws),
        load_str(r.loading, prop),
        w(r.nominal.ws),
        load_str(r.nominal.loading, prop)
    );
    let _ = writeln!(
        s,
        "  objective {} ({:+.1} % against the nominal {}); mass mean {}, 95 % {}",
        m(r.objective_value),
        r.mass_penalty_pct,
        m(r.nominal.w0),
        m(r.mass.mean),
        m(r.mass.p95)
    );
    let _ = writeln!(
        s,
        "  feasible in {} of the optimisation samples and {} (95 % interval {} to {}) of an independent validation set; the nominal optimum is feasible in {}",
        pct(r.p_feasible),
        pct(r.p_validation),
        pct(r.p_validation_ci.0),
        pct(r.p_validation_ci.1),
        pct(r.nominal_p_feasible)
    );
    s
}
