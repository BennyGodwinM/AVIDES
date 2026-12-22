//! `acd fleet ...`: browse the historical aircraft database, regress it and compare a design.

use acd_core::{solve, Project};
use acd_fleet::check::{check_design, empty_mass_residual, DesignMetrics};
use acd_fleet::stats::quantile;
use acd_fleet::{Class, Database, Filter, Metric, Propulsion};
use clap::{Args, Subcommand};
use std::path::PathBuf;

#[derive(Args)]
pub struct FleetArgs {
    #[command(subcommand)]
    cmd: FleetCmd,
}

#[derive(Args, Clone)]
struct Sel {
    /// Class(es): ga_single, ga_twin, turboprop, bizjet, airliner, transport, bomber, fighter,
    /// trainer, uav, glider, seaplane, helicopter, tiltrotor, vtol.
    #[arg(long, value_delimiter = ',')]
    class: Vec<String>,
    /// Propulsion: piston, turboprop, turbojet, turbofan, turboshaft, other.
    #[arg(long, value_delimiter = ',')]
    propulsion: Vec<String>,
    /// Earliest first-flight year.
    #[arg(long)]
    year_min: Option<u16>,
    /// Latest first-flight year.
    #[arg(long)]
    year_max: Option<u16>,
    /// Name contains this text.
    #[arg(long)]
    search: Option<String>,
}

impl Sel {
    fn filter(&self) -> Result<Filter, String> {
        let mut f = Filter {
            year_min: self.year_min,
            year_max: self.year_max,
            text: self.search.clone().unwrap_or_default(),
            ..Default::default()
        };
        for c in &self.class {
            f.classes
                .push(Class::from_id(c).ok_or(format!("unknown class '{c}'"))?);
        }
        for p in &self.propulsion {
            f.propulsion
                .push(Propulsion::from_id(p).ok_or(format!("unknown propulsion '{p}'"))?);
        }
        Ok(f)
    }
}

#[derive(Subcommand)]
enum FleetCmd {
    /// List aircraft with their derived loadings.
    List {
        #[command(flatten)]
        sel: Sel,
        /// Sort by a metric id (w0, ws, tw, pw, wefrac, ...); default is name.
        #[arg(long)]
        sort: Option<String>,
        /// Print the source of every entry too.
        #[arg(long)]
        sources: bool,
    },
    /// Per-class counts and 10th/50th/90th percentiles of the main loadings.
    Stats {
        #[command(flatten)]
        sel: Sel,
    },
    /// Regress one metric on another (log-log by default) with R2, sigma and a 95 percent band.
    Regress {
        #[command(flatten)]
        sel: Sel,
        /// x metric id: w0, we, s, b, ws, tw, pw, wefrac, dl, ar, vmax, vcruise, range, year.
        #[arg(long, default_value = "w0")]
        x: String,
        /// y metric id.
        #[arg(long, default_value = "wefrac")]
        y: String,
        /// Fit on linear instead of logarithmic axes.
        #[arg(long)]
        linear: bool,
        /// Also print the fit and its band at this x (SI units).
        #[arg(long)]
        at: Option<f64>,
    },
    /// Show where a project's sized design sits among historical aircraft.
    Check {
        project: PathBuf,
        #[command(flatten)]
        sel: Sel,
    },
}

fn fmt(v: Option<f64>, prec: usize) -> String {
    v.map(|x| format!("{x:.prec$}"))
        .unwrap_or_else(|| "-".into())
}

pub fn run(args: FleetArgs) -> Result<(), String> {
    let db = Database::builtin();
    match args.cmd {
        FleetCmd::List { sel, sort, sources } => {
            let f = sel.filter()?;
            let mut v: Vec<_> = db.filter(&f).collect();
            match sort
                .as_deref()
                .map(|s| Metric::from_id(s).ok_or(format!("unknown metric '{s}'")))
            {
                Some(m) => {
                    let m = m?;
                    v.sort_by(|a, b| {
                        m.value(a)
                            .unwrap_or(f64::NEG_INFINITY)
                            .total_cmp(&m.value(b).unwrap_or(f64::NEG_INFINITY))
                    });
                }
                None => v.sort_by(|a, b| a.name.cmp(&b.name)),
            }
            println!(
                "{:<38} {:<10} {:<10} {:>4} {:>9} {:>8} {:>7} {:>7} {:>8} {:>6}",
                "name",
                "class",
                "propuls.",
                "year",
                "W0 kg",
                "W/S N/m2",
                "T/W",
                "P/W W/N",
                "We/W0",
                "W/A"
            );
            for a in &v {
                println!(
                    "{:<38} {:<10} {:<10} {:>4} {:>9.0} {:>8} {:>7} {:>7} {:>8} {:>6}",
                    a.name.chars().take(38).collect::<String>(),
                    a.class.id(),
                    a.propulsion.id(),
                    a.year.map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
                    a.mtow_kg,
                    fmt(a.wing_loading(), 0),
                    fmt(a.thrust_to_weight(), 2),
                    fmt(a.power_to_weight(), 3),
                    fmt(a.empty_fraction(), 2),
                    fmt(a.disc_loading(), 0),
                );
                if sources {
                    println!("    {}", a.source);
                }
            }
            println!(
                "{} aircraft. Approximate values; verify against manufacturer data.",
                v.len()
            );
            Ok(())
        }
        FleetCmd::Stats { sel } => {
            let f = sel.filter()?;
            println!(
                "{:<26} {:>4}  {:<22} {:<20} {:<22} {:<18}",
                "class", "n", "W/S N/m2 p10/50/90", "T/W", "P/W W/N", "We/W0"
            );
            for (c, n) in db.class_counts() {
                if !f.classes.is_empty() && !f.classes.contains(&c) {
                    continue;
                }
                let mut g = f.clone();
                g.classes = vec![c];
                let q = |m: Metric, prec: usize| {
                    let mut v: Vec<f64> = db.filter(&g).filter_map(|a| m.value(a)).collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    if v.len() < 2 {
                        "-".to_string()
                    } else {
                        format!(
                            "{:.prec$}/{:.prec$}/{:.prec$}",
                            quantile(&v, 0.1),
                            quantile(&v, 0.5),
                            quantile(&v, 0.9)
                        )
                    }
                };
                let nn = db.filter(&g).count();
                let _ = n;
                println!(
                    "{:<26} {:>4}  {:<22} {:<20} {:<22} {:<18}",
                    c.label(),
                    nn,
                    q(Metric::WingLoading, 0),
                    q(Metric::ThrustToWeight, 2),
                    q(Metric::PowerToWeight, 3),
                    q(Metric::EmptyFraction, 2)
                );
            }
            let dl = |c: Class| {
                let mut g = f.clone();
                g.classes = vec![c];
                let mut v: Vec<f64> = db.filter(&g).filter_map(|a| a.disc_loading()).collect();
                v.sort_by(|a, b| a.total_cmp(b));
                (v.len() > 1).then(|| (quantile(&v, 0.1), quantile(&v, 0.5), quantile(&v, 0.9)))
            };
            for c in [Class::Helicopter, Class::Tiltrotor] {
                if f.classes.is_empty() || f.classes.contains(&c) {
                    if let Some((a, b, d)) = dl(c) {
                        println!(
                            "{:<26} disc loading N/m2 p10/50/90: {a:.0}/{b:.0}/{d:.0}",
                            c.label()
                        );
                    }
                }
            }
            println!("{} aircraft in total.", db.len());
            Ok(())
        }
        FleetCmd::Regress {
            sel,
            x,
            y,
            linear,
            at,
        } => {
            let f = sel.filter()?;
            let mx = Metric::from_id(&x).ok_or(format!("unknown metric '{x}'"))?;
            let my = Metric::from_id(&y).ok_or(format!("unknown metric '{y}'"))?;
            let fit = db
                .regress(&f, mx, my, !linear, !linear)
                .ok_or("fewer than 3 aircraft with both quantities in this selection")?;
            println!(
                "{} ({}) versus {} ({}), {} aircraft, {} axes",
                my.label(),
                my.unit(),
                mx.label(),
                mx.unit(),
                fit.n,
                if linear { "linear" } else { "log-log" }
            );
            match fit.power_law() {
                Some((a, b)) => println!("  y = {a:.5} * x^{b:.4}"),
                None => println!("  y = {:.6} + {:.6} * x", fit.intercept, fit.slope),
            }
            println!(
                "  R2 = {:.4}   residual sigma = {:.4}{}   x range {:.5} to {:.5}",
                fit.r2,
                fit.sigma,
                if linear { "" } else { " (natural-log units)" },
                fit.x_min,
                fit.x_max
            );
            println!("  RMSPE {:.1} %   worst case {:.1} %", fit.rmspe, fit.worst);
            if let Some(xv) = at {
                if !fit.covers(xv) {
                    println!(
                        "  warning: x = {xv} is outside the fitted range; this is an extrapolation"
                    );
                }
                let (lo, hi) = fit.band(xv, 0.95);
                println!(
                    "  at x = {xv}: fit {:.5}, 95 percent prediction band {lo:.5} to {hi:.5}",
                    fit.predict(xv)
                );
            }
            Ok(())
        }
        FleetCmd::Check { project, sel } => {
            let text = std::fs::read_to_string(&project)
                .map_err(|e| format!("cannot read {}: {e}", project.display()))?;
            let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
            let s = solve(&p);
            let d = DesignMetrics::from_solution(&s)
                .ok_or("the project has no feasible design point")?;
            let mut f = sel.filter()?;
            let default = acd_fleet::check::default_peers(p.propulsion.is_propeller());
            if f.classes.is_empty() {
                f.classes = default.classes;
            }
            if f.propulsion.is_empty() {
                f.propulsion = default.propulsion;
            }
            let peers = db.filter(&f).count();
            println!(
                "Design '{}' (W0 {:.0} kg) against {} historical aircraft",
                p.name, d.w0_kg, peers
            );
            println!(
                "{:<22} {:>10} {:>6} {:>6} {:>9} {:>10} {:>10} {:>9}  nearest",
                "quantity", "design", "n", "pct", "z (ln)", "p10", "p90", "verdict"
            );
            for c in check_design(&db, &f, &d) {
                println!(
                    "{:<22} {:>10.4} {:>6} {:>5.0}% {:>9} {:>10.4} {:>10.4} {:>9}  {}",
                    c.metric.label(),
                    c.value,
                    c.n,
                    c.percentile,
                    c.z.map(|z| format!("{z:+.2}"))
                        .unwrap_or_else(|| "-".into()),
                    c.p10,
                    c.p90,
                    c.verdict.label(),
                    c.nearest
                );
            }
            if let Some((fit, pred, z)) = empty_mass_residual(&db, &f, &d) {
                println!(
                    "Empty fraction {:.3} against the fleet fit {:.3} (R2 {:.2}, n {}): z = {z:+.2}",
                    d.empty_kg.unwrap_or(0.0) / d.w0_kg,
                    pred,
                    fit.r2,
                    fit.n
                );
                if !fit.covers(d.w0_kg) {
                    println!(
                        "  warning: W0 is outside the range of that fit ({:.0} to {:.0} kg)",
                        fit.x_min, fit.x_max
                    );
                }
            }
            println!("Percentiles use the selected peers; values are approximate historical data.");
            Ok(())
        }
    }
}
