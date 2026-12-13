//! `acd trades tornado|carpet|growth|doe|params`: sensitivity, carpet plots, growth factors and
//! DOE sweeps (the `acd-trades` crate).

use acd_core::units::{parse_quantity, UnitSystem};
use acd_core::Project;
use acd_trades::{
    carpet, doe, evaluate, growth, list_params, tornado, AxisSpec, CarpetSpec, DesignMode, DoeAxis,
    DoeSpec, LimitSpec, Out, ParamInfo, Sampling, TornadoOpts, DESIGN_LOADING, DESIGN_WS,
};
use clap::{Args, Subcommand, ValueEnum};
use std::{fmt::Write as _, fs, path::PathBuf};

#[derive(Args)]
pub struct TradesArgs {
    #[command(subcommand)]
    cmd: TradesCmd,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Format {
    Table,
    Csv,
    Json,
}

#[derive(Args)]
struct Common {
    project: PathBuf,
    /// Output format.
    #[arg(long, value_enum, default_value = "table")]
    format: Format,
    /// Write the result to this file instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Show SI units instead of the project's display units.
    #[arg(long)]
    si: bool,
}

#[derive(Subcommand)]
enum TradesCmd {
    /// List the inputs a trade study can vary, with their ids and current values.
    Params { project: PathBuf },
    /// One-at-a-time sensitivity: each input -X % and +X %, change of takeoff mass, fuel, T/W,
    /// W/S, wing area and cost, plus elasticities d ln y / d ln x.
    Tornado {
        #[command(flatten)]
        c: Common,
        /// Relative perturbation in percent (10 = plus and minus 10 percent).
        #[arg(long, default_value_t = 10.0)]
        percent: f64,
        /// Metric to sort by: w0, empty, fuel, area, installed, ws, loading, cost, ld.
        #[arg(long, default_value = "w0")]
        sort: String,
        /// Only these input ids (comma separated; see `acd trades params`).
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Also vary the L/D and SFC multipliers.
        #[arg(long)]
        multipliers: bool,
        /// Keep W/S and T/W at the baseline optimum instead of re-optimising each case.
        #[arg(long)]
        pinned: bool,
    },
    /// Carpet plot: two inputs with N levels each over the full grid.
    Carpet {
        #[command(flatten)]
        c: Common,
        /// First parameter `ID:LO:HI:N`. LO and HI are quantities ("5000 ft", bare numbers are SI)
        /// or percentages of the baseline ("-20%", "+20%"). Design variables: design.ws, design.loading.
        #[arg(long)]
        a: String,
        /// Second parameter, same form.
        #[arg(long)]
        b: String,
        /// Horizontal output of the carpet plane.
        #[arg(long, default_value = "fuel")]
        x: String,
        /// Vertical output of the carpet plane.
        #[arg(long, default_value = "w0")]
        y: String,
        /// Output minimised for the optimum cell.
        #[arg(long, default_value = "w0")]
        objective: String,
        /// Limits such as `w0<=20000` or `ld>=12` (SI values), repeatable.
        #[arg(long)]
        limit: Vec<String>,
    },
    /// Takeoff-weight growth and trade factors and the ranking of what drives weight.
    Growth {
        #[command(flatten)]
        c: Common,
        /// Take the partials at this design point `WS,LOADING` (SI) instead of the optimum.
        #[arg(long)]
        at: Option<String>,
    },
    /// Design of experiments over any inputs: grid, Latin hypercube or random.
    Doe {
        #[command(flatten)]
        c: Common,
        /// Parameter `ID:LO:HI[:LEVELS]`, repeatable (levels used by the grid design).
        #[arg(long = "var", required = true)]
        vars: Vec<String>,
        /// grid, lhs or random.
        #[arg(long, default_value = "grid")]
        sampling: String,
        /// Number of points for lhs and random.
        #[arg(long, default_value_t = 50)]
        n: usize,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
}

fn load(path: &PathBuf) -> Result<Project, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Project::from_toml(&text).map_err(|e| e.to_string())
}

fn out_metric(s: &str) -> Result<Out, String> {
    Out::parse(s).ok_or_else(|| {
        format!(
            "unknown metric '{s}' (use {})",
            Out::ALL.map(|o| o.key()).join(", ")
        )
    })
}

fn find<'a>(params: &'a [ParamInfo], id: &str) -> Result<&'a ParamInfo, String> {
    params.iter().find(|x| x.id == id).ok_or_else(|| {
        format!("unknown parameter '{id}' (run `acd trades params <project>` for the list)")
    })
}

/// Parse a bound: a percentage of the baseline, or a quantity in the parameter's dimension.
fn bound(tok: &str, base: f64, dim: Option<acd_core::units::Dim>) -> Result<f64, String> {
    let t = tok.trim();
    if let Some(pc) = t.strip_suffix('%') {
        let v: f64 = pc
            .trim()
            .parse()
            .map_err(|_| format!("bad percentage '{t}'"))?;
        return Ok(base * (1.0 + v / 100.0));
    }
    match dim {
        Some(d) => parse_quantity(t, d).map_err(|e| format!("'{t}': {e}")),
        None => t.parse().map_err(|_| format!("bad number '{t}'")),
    }
}

/// Parse `ID:LO:HI[:N]` against the project.
fn axis(p: &Project, spec: &str, need_n: bool) -> Result<(String, f64, f64, usize), String> {
    let parts: Vec<&str> = spec.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 || (need_n && parts.len() != 4) {
        return Err(format!(
            "'{spec}' must be ID:LO:HI{}",
            if need_n { ":N" } else { "[:LEVELS]" }
        ));
    }
    let n = match parts.get(3) {
        Some(s) => s
            .trim()
            .parse()
            .map_err(|_| format!("bad level count in '{spec}'"))?,
        None => 5,
    };
    let id = parts[0].trim();
    let o = evaluate(p, DesignMode::Optimum);
    let (base, dim) = match id {
        DESIGN_WS => (
            o.as_ref().map_or(f64::NAN, |o| o.ws),
            Some(acd_core::units::Dim::WingLoading),
        ),
        DESIGN_LOADING => (o.as_ref().map_or(f64::NAN, |o| o.loading), None),
        _ => {
            let params = list_params(p);
            let q = find(&params, id)?;
            (q.value, q.dim)
        }
    };
    Ok((
        id.to_string(),
        bound(parts[1], base, dim)?,
        bound(parts[2], base, dim)?,
        n,
    ))
}

fn parse_limit(s: &str) -> Result<LimitSpec, String> {
    let (lhs, op, rhs) = if let Some((a, b)) = s.split_once("<=") {
        (a, "<=", b)
    } else if let Some((a, b)) = s.split_once(">=") {
        (a, ">=", b)
    } else {
        return Err(format!("limit '{s}' must look like w0<=20000 or ld>=12"));
    };
    let out = out_metric(lhs)?;
    let v: f64 = rhs
        .trim()
        .parse()
        .map_err(|_| format!("bad number in limit '{s}'"))?;
    Ok(LimitSpec {
        out,
        min: (op == ">=").then_some(v),
        max: (op == "<=").then_some(v),
    })
}

fn emit(c: &Common, text: String) -> Result<(), String> {
    match &c.out {
        Some(p) => {
            fs::write(p, text).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
            println!("wrote {}", p.display());
        }
        None => print!("{text}"),
    }
    Ok(())
}

fn unit_sys(c: &Common, p: &Project) -> UnitSystem {
    if c.si {
        UnitSystem::Si
    } else {
        p.units
    }
}

fn show(o: Out, u: UnitSystem, prop: bool, si: f64) -> String {
    let (v, unit) = o.display(u, prop, si);
    format!("{} {unit}", sig(v)).trim().to_string()
}

fn sig(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a >= 1000.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a >= 0.1 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}

fn param_value(pi: &ParamInfo, u: UnitSystem, si: f64) -> String {
    match pi.dim {
        Some(acd_core::units::Dim::Time) if si.abs() < 3600.0 => format!("{} s", sig(si)),
        Some(d) => {
            let (v, unit) = u.show(d, si);
            format!("{} {unit}", sig(v))
        }
        None => sig(si),
    }
}

pub fn run(a: TradesArgs) -> Result<(), String> {
    match a.cmd {
        TradesCmd::Params { project } => {
            let p = load(&project)?;
            for q in list_params(&p) {
                println!(
                    "{:<34} {:<14} {:>14}  {}",
                    q.id,
                    q.group,
                    param_value(&q, p.units, q.value),
                    q.label
                );
            }
            println!(
                "{:<34} {:<14} {:>14}  fixes the design point (carpet, doe)",
                DESIGN_WS, "Design", ""
            );
            println!(
                "{:<34} {:<14} {:>14}  fixes the design point (carpet, doe)",
                DESIGN_LOADING, "Design", ""
            );
            Ok(())
        }
        TradesCmd::Tornado {
            c,
            percent,
            sort,
            only,
            multipliers,
            pinned,
        } => {
            let p = load(&c.project)?;
            let sort_by = out_metric(&sort)?;
            let mut mode = DesignMode::Optimum;
            if pinned {
                let o = evaluate(&p, DesignMode::Optimum).ok_or("no feasible baseline design")?;
                mode = DesignMode::Fixed {
                    ws: Some(o.ws),
                    loading: Some(o.loading),
                };
            }
            let opts = TornadoOpts {
                delta: percent / 100.0,
                only: (!only.is_empty()).then_some(only),
                include_virtual: multipliers,
                mode,
                sort_by,
            };
            let t = tornado(&p, &opts, None).map_err(|e| e.to_string())?;
            let u = unit_sys(&c, &p);
            let prop = p.propulsion.is_propeller();
            let text = match c.format {
                Format::Csv => t.to_csv(),
                Format::Json => serde_json::to_string_pretty(&t).map_err(|e| e.to_string())?,
                Format::Table => {
                    let mut s = String::new();
                    let _ = writeln!(
                        s,
                        "{}: baseline {} = {}, inputs varied -{pc}% / +{pc}%, sorted by {}",
                        p.name,
                        sort_by.label(),
                        show(sort_by, u, prop, t.base.get(sort_by)),
                        sort_by.label(),
                        pc = percent
                    );
                    let _ = writeln!(
                        s,
                        "{:>3}  {:<40} {:>14}  {:>10} {:>10}  {:>8} {:>8}",
                        "#", "input", "baseline", "low", "high", "elast.", "fuel el."
                    );
                    for (i, e) in t.entries.iter().enumerate() {
                        let ef = e.effect(sort_by);
                        let rel = |v: Option<f64>| match v {
                            Some(v) if ef.base != 0.0 => {
                                format!("{:+.1}%", 100.0 * (v / ef.base - 1.0))
                            }
                            _ => "n/a".to_string(),
                        };
                        let el =
                            |x: Option<f64>| x.map_or("n/a".to_string(), |v| format!("{v:+.3}"));
                        let _ = writeln!(
                            s,
                            "{:>3}  {:<40} {:>14}  {:>10} {:>10}  {:>8} {:>8}",
                            i + 1,
                            e.param.label.chars().take(40).collect::<String>(),
                            param_value(&e.param, u, e.param.value),
                            rel(ef.low),
                            rel(ef.high),
                            el(ef.elasticity),
                            el(e.effect(Out::Fuel).elasticity)
                        );
                    }
                    s
                }
            };
            emit(&c, text)
        }
        TradesCmd::Carpet {
            c,
            a,
            b,
            x,
            y,
            objective,
            limit,
        } => {
            let p = load(&c.project)?;
            let (ida, loa, hia, na) = axis(&p, &a, true)?;
            let (idb, lob, hib, nb) = axis(&p, &b, true)?;
            let mut spec = CarpetSpec::new(
                AxisSpec::new(&ida, loa, hia, na),
                AxisSpec::new(&idb, lob, hib, nb),
            );
            spec.x = out_metric(&x)?;
            spec.y = out_metric(&y)?;
            spec.objective = out_metric(&objective)?;
            for l in &limit {
                spec.limits.push(parse_limit(l)?);
            }
            let r = carpet(&p, &spec, None).map_err(|e| e.to_string())?;
            let u = unit_sys(&c, &p);
            let prop = p.propulsion.is_propeller();
            let text = match c.format {
                Format::Csv => r.to_csv(),
                Format::Json => serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?,
                Format::Table => {
                    let mut s = String::new();
                    let params = list_params(&p);
                    let pa = params.iter().find(|q| q.id == ida);
                    let pb = params.iter().find(|q| q.id == idb);
                    let fmt = |pi: Option<&ParamInfo>, v: f64| {
                        pi.map_or(sig(v), |pi| param_value(pi, u, v))
                    };
                    let _ = writeln!(
                        s,
                        "{}: carpet of {} x {} -> {} ({} of {} cells feasible)",
                        p.name,
                        ida,
                        idb,
                        spec.objective.label(),
                        r.feasible_count(),
                        r.cells.len()
                    );
                    for (ia, &va) in r.a_levels.iter().enumerate() {
                        let _ = writeln!(s, "{ida} = {}", fmt(pa, va));
                        for (ib, &vb) in r.b_levels.iter().enumerate() {
                            let c = r.cell(ia, ib);
                            let mark = if r.optimum == Some(ia * r.b_levels.len() + ib) {
                                "  <- optimum"
                            } else {
                                ""
                            };
                            match &c.outputs {
                                Some(o) => {
                                    let _ = writeln!(
                                        s,
                                        "  {idb} = {:<14} {} = {:>12}  {} = {:>12}  {}{mark}",
                                        fmt(pb, vb),
                                        spec.x.label(),
                                        show(spec.x, u, prop, o.get(spec.x)),
                                        spec.y.label(),
                                        show(spec.y, u, prop, o.get(spec.y)),
                                        if c.feasible {
                                            "ok".to_string()
                                        } else {
                                            format!("INFEASIBLE ({})", c.violated.join("; "))
                                        }
                                    );
                                }
                                None => {
                                    let _ = writeln!(
                                        s,
                                        "  {idb} = {:<14} no design ({})",
                                        fmt(pb, vb),
                                        c.violated.join("; ")
                                    );
                                }
                            }
                        }
                    }
                    s
                }
            };
            emit(&c, text)
        }
        TradesCmd::Growth { c, at } => {
            let p = load(&c.project)?;
            let at = match at {
                Some(s) => {
                    let (a, b) = s.split_once(',').ok_or("--at needs WS,LOADING")?;
                    Some((
                        a.trim().parse::<f64>().map_err(|_| "bad W/S".to_string())?,
                        b.trim()
                            .parse::<f64>()
                            .map_err(|_| "bad loading".to_string())?,
                    ))
                }
                None => None,
            };
            let g = growth(&p, at).map_err(|e| e.to_string())?;
            let u = unit_sys(&c, &p);
            let text = match c.format {
                Format::Json => serde_json::to_string_pretty(&g).map_err(|e| e.to_string())?,
                Format::Csv => {
                    let mut s =
                        String::from("rank,driver,label,per,d_w0_kg,elasticity,closed_form_kg\n");
                    for (r, &i) in g.ranking.iter().enumerate() {
                        let f = &g.factors[i];
                        let _ = writeln!(
                            s,
                            "{},{:?},{},{},{},{},{}",
                            r + 1,
                            f.driver,
                            f.label,
                            f.per_label,
                            f.d_w0,
                            f.elasticity,
                            f.closed_form.map(|v| v.to_string()).unwrap_or_default()
                        );
                    }
                    s
                }
                Format::Table => {
                    let mut s = String::new();
                    let (w0, wu) = u.show(acd_core::units::Dim::Mass, g.w0);
                    let _ = writeln!(
                        s,
                        "{}: takeoff mass {w0:.0} {wu} at W/S = {:.1} N/m2, loading {:.3}",
                        p.name, g.ws, g.loading
                    );
                    let _ = writeln!(
                        s,
                        "{:>2}  {:<28} {:>14}  {:>9}  per",
                        "#", "driver", "change of W0", "elast."
                    );
                    for (r, &i) in g.ranking.iter().enumerate() {
                        let f = &g.factors[i];
                        // kg per step; payload and empty weight are mass per mass.
                        let d = if f.per_label.contains("of payload")
                            || f.per_label.contains("empty weight")
                        {
                            format!("{:.3} per 1", f.d_w0)
                        } else {
                            let (v, unit) = u.show(acd_core::units::Dim::Mass, f.d_w0);
                            format!("{v:+.1} {unit}")
                        };
                        let _ = writeln!(
                            s,
                            "{:>2}  {:<28} {:>14}  {:>+9.3}  {}",
                            r + 1,
                            f.label,
                            d,
                            f.elasticity,
                            f.per_label
                        );
                    }
                    s
                }
            };
            emit(&c, text)
        }
        TradesCmd::Doe {
            c,
            vars,
            sampling,
            n,
            seed,
        } => {
            let p = load(&c.project)?;
            let mut axes = Vec::new();
            for v in &vars {
                let (id, lo, hi, levels) = axis(&p, v, false)?;
                axes.push(DoeAxis { id, lo, hi, levels });
            }
            let sampling = match sampling.as_str() {
                "grid" => Sampling::Grid,
                "lhs" => Sampling::Lhs { n, seed },
                "random" => Sampling::Random { n, seed },
                o => return Err(format!("unknown sampling '{o}' (grid, lhs, random)")),
            };
            let r = doe(&p, &DoeSpec { axes, sampling }, None).map_err(|e| e.to_string())?;
            let text = match c.format {
                Format::Json => r.to_json(),
                _ => r.to_csv(),
            };
            if c.out.is_none() && c.format == Format::Table {
                eprintln!(
                    "{} runs (csv on standard output; use --format json or --out for files)",
                    r.rows.len()
                );
            }
            emit(&c, text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fighter() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn bounds_accept_percent_and_units() {
        let p = fighter();
        let (id, lo, hi, n) = axis(&p, "mass.payload:-20%:+20%:5", true).unwrap();
        assert_eq!((id.as_str(), n), ("mass.payload", 5));
        assert!(
            (lo - 0.8 * p.masses.payload.0).abs() < 1e-9
                && (hi - 1.2 * p.masses.payload.0).abs() < 1e-9
        );
        let (_, lo, hi, _) = axis(&p, "mass.payload:2000 lb:4000 lb:3", true).unwrap();
        assert!((lo - 2000.0 * 0.45359237).abs() < 1e-9 && (hi - 4000.0 * 0.45359237).abs() < 1e-9);
        assert!(axis(&p, "mass.payload:1:2", true).is_err());
        assert!(axis(&p, "nope:1:2:3", true).is_err());
    }

    #[test]
    fn limits_parse() {
        let l = parse_limit("w0<=20000").unwrap();
        assert_eq!((l.out, l.max, l.min), (Out::W0, Some(20000.0), None));
        let l = parse_limit("ld>=12").unwrap();
        assert_eq!((l.out, l.min), (Out::CruiseLd, Some(12.0)));
        assert!(parse_limit("w0=3").is_err());
    }
}
