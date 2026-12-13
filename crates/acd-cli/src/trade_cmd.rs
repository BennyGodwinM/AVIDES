//! `acd trade`: what a change in one requirement costs in weight, fuel, wing area, thrust and cost.

use acd_core::pareto::Metric;
use acd_core::trade::{sensitivity, sweep, Requirement, Sensitivity, Sweep, TradePoint};
use acd_core::units::UnitSystem;
use acd_core::Project;
use clap::Args;
use std::{fmt::Write as _, fs, path::PathBuf};

#[derive(Args)]
pub struct TradeArgs {
    pub project: PathBuf,
    /// Sweep a requirement: `<what>=<lo>:<hi>[:n]` (n points, default 7). `what` is range, mach,
    /// speed, payload, takeoff, landing or `constraint:<name>`. Bounds are in display units
    /// (nmi or km for range) or carry a unit (`range=300nmi:900nmi`). Repeat to sweep several.
    #[arg(long = "vary")]
    pub vary: Vec<String>,
    /// Size of the probe for the sensitivity ranking, in percent of each baseline value.
    #[arg(long, default_value_t = 10.0)]
    pub step: f64,
    /// Use SI instead of the project's display units.
    #[arg(long)]
    pub si: bool,
    /// Write trade_<what>.csv, trade_ranking.csv and trade.json into this directory.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

struct Spec {
    req: Requirement,
    lo: f64,
    hi: f64,
    n: usize,
}

fn parse_vary(s: &str, p: &Project, u: UnitSystem) -> Result<Spec, String> {
    let (what, range) = s
        .rsplit_once('=')
        .ok_or_else(|| format!("--vary '{s}': expected <what>=<lo>:<hi>[:n]"))?;
    let req = Requirement::parse(what)?;
    let (_, q) = req.baseline(p)?;
    let parts: Vec<&str> = range.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return Err(format!("--vary '{s}': expected <what>=<lo>:<hi>[:n]"));
    }
    let n = match parts.get(2) {
        Some(t) => t
            .trim()
            .parse::<usize>()
            .map_err(|_| format!("--vary '{s}': bad point count '{t}'"))?,
        None => 7,
    };
    if !(2..=200).contains(&n) {
        return Err(format!("--vary '{s}': n must be 2 to 200"));
    }
    Ok(Spec {
        req,
        lo: q.parse(u, parts[0])?,
        hi: q.parse(u, parts[1])?,
        n,
    })
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn num(v: f64, d: usize) -> String {
    if v.is_finite() {
        format!("{v:.d$}")
    } else {
        "-".into()
    }
}

/// Display values `[w0, fuel, area, thrust, cost]` of a point.
fn shown(pt: &TradePoint, u: UnitSystem, prop: bool) -> [f64; 5] {
    let f = |m: Metric, v: f64| m.display(u, prop, v).0;
    [
        f(Metric::TakeoffWeight, pt.w0),
        f(Metric::FuelWeight, pt.fuel),
        f(Metric::WingArea, pt.wing_area),
        f(Metric::InstalledPower, pt.installed),
        f(Metric::Cost, pt.cost),
    ]
}

/// Display change per step: the unit conversions are linear, so scale the SI difference.
fn shown_delta(d: [f64; 5], u: UnitSystem, prop: bool) -> [f64; 5] {
    let one = |m: Metric| m.display(u, prop, 1.0).0;
    [
        d[0] * one(Metric::TakeoffWeight),
        d[1] * one(Metric::FuelWeight),
        d[2] * one(Metric::WingArea),
        d[3] * one(Metric::InstalledPower),
        d[4] * one(Metric::Cost),
    ]
}

fn units(u: UnitSystem, prop: bool) -> [&'static str; 5] {
    [
        Metric::TakeoffWeight,
        Metric::FuelWeight,
        Metric::WingArea,
        Metric::InstalledPower,
        Metric::Cost,
    ]
    .map(|m| m.display(u, prop, 1.0).1)
}

const HEADS: [&str; 5] = ["W0", "fuel", "area", "thrust", "cost"];

fn print_sweep(s: &Sweep, u: UnitSystem, prop: bool) {
    let (_, ru) = s.quantity.display(u, 1.0);
    let (step, _) = s.quantity.display(u, s.step);
    let un = units(u, prop);
    println!(
        "\n{} ({}), baseline {} {ru}",
        s.requirement,
        s.key,
        num(s.quantity.display(u, s.baseline_value).0, 3)
    );
    println!(
        "{:>12} {:>11} {:>10} {:>9} {:>11} {:>10}   marginal W0 per {step}{ru}",
        format!("value [{ru}]"),
        format!("W0 [{}]", un[0]),
        format!("fuel [{}]", un[1]),
        format!("S [{}]", un[2]),
        format!("T/P [{}]", un[3]),
        format!("cost [{}]", un[4]),
    );
    for (pt, m) in s.points.iter().zip(&s.marginal) {
        let v = num(s.quantity.display(u, pt.value).0, 3);
        if pt.feasible {
            let d = shown(pt, u, prop);
            let marg = m
                .map(|m| format!("{:+.1}", shown_delta(m, u, prop)[0]))
                .unwrap_or_default();
            println!(
                "{v:>12} {:>11.1} {:>10.1} {:>9.2} {:>11.2} {:>10.2}   {marg}",
                d[0], d[1], d[2], d[3], d[4]
            );
        } else {
            println!(
                "{v:>12}  INFEASIBLE: {}",
                pt.note.as_deref().unwrap_or("no design")
            );
        }
    }
}

fn print_ranking(r: &[Sensitivity], frac: f64, u: UnitSystem, prop: bool) {
    let un = units(u, prop);
    println!(
        "\nSensitivity ranking (probe +/-{:.0}% of each baseline; largest effect on takeoff weight first)",
        frac * 100.0
    );
    println!(
        "{:>3} {:<34} {:>10} {:>9}  {:<22} {:>10} {:>10} {:>10} {:>10}",
        "#",
        "requirement",
        "baseline",
        "elasticity",
        "per step",
        format!("dFuel[{}]", un[1]),
        format!("dS[{}]", un[2]),
        format!("dT/P[{}]", un[3]),
        format!("dCost[{}]", un[4]),
    );
    for s in r {
        let (b, bu) = s.quantity.display(u, s.baseline_value);
        let (st, _) = s.quantity.display(u, s.step);
        let base = format!("{}{bu}", num(b, 2));
        match (s.elasticity, s.per_step) {
            (Some(e), Some(d)) => {
                let d = shown_delta(d, u, prop);
                println!(
                    "{:>3} {:<34} {:>10} {:>9.3}  {:<22} {:>10.1} {:>10.2} {:>10.2} {:>10.2}",
                    s.rank,
                    s.requirement,
                    base,
                    e,
                    format!("{:+.1} {} W0 / {st}{bu}", d[0], un[0]),
                    d[1],
                    d[2],
                    d[3],
                    d[4]
                );
            }
            _ => println!(
                "{:>3} {:<34} {:>10}  INFEASIBLE both probes: {}",
                s.rank,
                s.requirement,
                base,
                s.low.note.as_deref().unwrap_or("no design")
            ),
        }
    }
}

fn sweep_csv(s: &Sweep, u: UnitSystem, prop: bool) -> String {
    let (_, ru) = s.quantity.display(u, 1.0);
    let un = units(u, prop);
    let mut c = format!("value_{},feasible", slug(ru));
    for (h, x) in HEADS.iter().zip(un) {
        let _ = write!(c, ",{h}_{}", slug(x));
    }
    for h in HEADS {
        let _ = write!(c, ",d{h}_per_step");
    }
    c.push_str(",note\n");
    for (pt, m) in s.points.iter().zip(&s.marginal) {
        let d = shown(pt, u, prop);
        let md = m.map(|m| shown_delta(m, u, prop));
        let _ = write!(
            c,
            "{:.6},{}",
            s.quantity.display(u, pt.value).0,
            pt.feasible
        );
        for v in d {
            let _ = write!(
                c,
                ",{}",
                if v.is_finite() {
                    format!("{v:.4}")
                } else {
                    String::new()
                }
            );
        }
        for k in 0..5 {
            let _ = write!(
                c,
                ",{}",
                md.map(|m| format!("{:.4}", m[k])).unwrap_or_default()
            );
        }
        let _ = writeln!(c, ",{}", pt.note.as_deref().unwrap_or("").replace(',', ";"));
    }
    c
}

fn ranking_csv(r: &[Sensitivity], u: UnitSystem, prop: bool) -> String {
    let un = units(u, prop);
    let mut c = String::from("rank,requirement,baseline,baseline_unit,step,elasticity");
    for (h, x) in HEADS.iter().zip(un) {
        let _ = write!(c, ",d{h}_{}_per_step", slug(x));
    }
    c.push_str(",note\n");
    for s in r {
        let (b, bu) = s.quantity.display(u, s.baseline_value);
        let (st, _) = s.quantity.display(u, s.step);
        let d = s.per_step.map(|d| shown_delta(d, u, prop));
        let _ = write!(
            c,
            "{},\"{}\",{b:.6},{bu},{st:.6},{}",
            s.rank,
            s.requirement,
            s.elasticity.map(|e| format!("{e:.5}")).unwrap_or_default()
        );
        for k in 0..5 {
            let _ = write!(
                c,
                ",{}",
                d.map(|d| format!("{:.4}", d[k])).unwrap_or_default()
            );
        }
        let note = if d.is_none() { "infeasible" } else { "" };
        let _ = writeln!(c, ",{note}");
    }
    c
}

pub fn run(a: TradeArgs) -> Result<(), String> {
    let text = fs::read_to_string(&a.project)
        .map_err(|e| format!("cannot read {}: {e}", a.project.display()))?;
    let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
    let u = if a.si { UnitSystem::Si } else { p.units };
    let prop = p.propulsion.is_propeller();
    if !(a.step > 0.0 && a.step < 90.0) {
        return Err("--step must be between 0 and 90 percent".into());
    }
    let frac = a.step / 100.0;
    let specs: Vec<Spec> = a
        .vary
        .iter()
        .map(|s| parse_vary(s, &p, u))
        .collect::<Result<_, _>>()?;
    let mut sweeps = Vec::new();
    for sp in &specs {
        sweeps.push(sweep(&p, &sp.req, sp.lo, sp.hi, sp.n, u)?);
    }
    let reqs: Vec<Requirement> = if specs.is_empty() {
        Requirement::defaults(&p)
    } else {
        specs.iter().map(|s| s.req.clone()).collect()
    };
    let (ranking, skipped) = sensitivity(&p, &reqs, frac, u);
    let base = ranking.first().map(|r| &r.baseline);
    println!("{}: requirements trade", p.name);
    if let Some(b) = base.filter(|b| b.feasible) {
        let d = shown(b, u, prop);
        let un = units(u, prop);
        println!(
            "baseline: W0 {:.1} {}, fuel {:.1} {}, wing area {:.2} {}, thrust/power {:.2} {}, cost {:.2} {}",
            d[0], un[0], d[1], un[1], d[2], un[2], d[3], un[3], d[4], un[4]
        );
    } else if base.is_some() {
        println!("baseline: INFEASIBLE (the unmodified project does not close)");
    }
    for s in &sweeps {
        print_sweep(s, u, prop);
    }
    print_ranking(&ranking, frac, u, prop);
    for (r, why) in &skipped {
        println!("skipped {}: {why}", r.label());
    }
    if let Some(dir) = a.out {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        for s in &sweeps {
            let f = format!("trade_{}.csv", slug(&s.key));
            fs::write(dir.join(&f), sweep_csv(s, u, prop)).map_err(|e| e.to_string())?;
            files.push(f);
        }
        fs::write(
            dir.join("trade_ranking.csv"),
            ranking_csv(&ranking, u, prop),
        )
        .map_err(|e| e.to_string())?;
        files.push("trade_ranking.csv".into());
        let json = serde_json::json!({ "sweeps": sweeps, "ranking": ranking });
        fs::write(
            dir.join("trade.json"),
            serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        files.push("trade.json".into());
        println!("wrote {} to {}", files.join(", "), dir.display());
    }
    Ok(())
}
