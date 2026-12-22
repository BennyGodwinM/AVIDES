//! `acd config`: cited pros and cons of configuration choices, and a side-by-side sizing.

use acd_core::configurations::{
    compare, effects, knowledge, percent_change, Case, Choice, ConfigOption, Metrics, Point,
};
use acd_core::units::{Dim, UnitSystem};
use clap::Subcommand;
use std::{fmt::Write as _, path::PathBuf};

#[derive(Subcommand)]
pub enum ConfigCmd {
    /// List the configuration choices and their one-line summaries.
    List {
        /// Only this group (arrangement, wing_position, tail, engine_mount, engine_count,
        /// lift_system, rotorcraft, variable_sweep).
        group: Option<String>,
    },
    /// Pros, cons and sources of one option, and what AVIDES models for it.
    Info {
        group: String,
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Size the project once per configuration on the same requirements and show the differences.
    Compare {
        project: PathBuf,
        /// One configuration to try, as `key=value[,key=value]` with the keys arrangement,
        /// lift_system, wing_position, tail, engine_mount and engines. Repeat for more.
        #[arg(long = "with", required = true)]
        with: Vec<String>,
        /// Also print the pros and cons of every choice compared.
        #[arg(long)]
        pros_cons: bool,
        /// Use SI units instead of the project's display units.
        #[arg(long)]
        si: bool,
        #[arg(long)]
        json: bool,
    },
}

fn point(out: &mut String, p: &Point) {
    let _ = writeln!(out, "  - {} [{}, {}]", p.text, p.book, p.loc);
}

fn describe(o: &ConfigOption) -> String {
    let mut out = format!("{} ({} {})\n{}\n", o.name, o.group, o.id, o.summary);
    if let Some(w) = &o.choose_when {
        let _ = writeln!(out, "\nChoose when:");
        point(&mut out, w);
    }
    for (title, list) in [("Pros", &o.pros), ("Cons", &o.cons)] {
        let _ = writeln!(out, "\n{title}:");
        if list.is_empty() {
            let _ = writeln!(out, "  none found in the books");
        }
        for p in list {
            point(&mut out, p);
        }
    }
    if let Some(e) = effects(&o.group, &o.id) {
        for (title, list) in [
            ("What AVIDES models", e.modelled),
            ("Not modelled", e.not_modelled),
        ] {
            let _ = writeln!(out, "\n{title}:");
            for l in list {
                let _ = writeln!(out, "  - {l}");
            }
        }
    }
    out
}

/// One table cell: the value, with the change against the project as written.
fn cell(units: UnitSystem, dim: Dim, v: f64, base: Option<f64>) -> String {
    let (x, unit) = units.show(dim, v);
    match base.and_then(|b| percent_change(v, b)) {
        Some(d) if d.abs() >= 0.05 => format!("{x:.1} {unit} ({d:+.1}%)"),
        _ => format!("{x:.1} {unit}"),
    }
}

fn case_lines(out: &mut String, c: &Case, base: Option<&Metrics>, units: UnitSystem, power: bool) {
    let _ = writeln!(out, "\n{}", c.label);
    if let Some(m) = &c.metrics {
        let mut rows = vec![
            (
                "Takeoff mass",
                Dim::Mass,
                m.takeoff_mass,
                base.map(|b| b.takeoff_mass),
            ),
            (
                "Empty mass",
                Dim::Mass,
                m.empty_mass,
                base.map(|b| b.empty_mass),
            ),
            (
                "Fuel mass",
                Dim::Mass,
                m.fuel_mass,
                base.map(|b| b.fuel_mass),
            ),
            (
                "Wing area",
                Dim::Area,
                m.wing_area,
                base.map(|b| b.wing_area),
            ),
            (
                "Wing loading",
                Dim::WingLoading,
                m.wing_loading,
                base.map(|b| b.wing_loading),
            ),
        ];
        if let Some(a) = m.htail_area {
            rows.push((
                "Horizontal tail",
                Dim::Area,
                a,
                base.and_then(|b| b.htail_area),
            ));
        }
        if let Some(a) = m.vtail_area {
            rows.push((
                "Vertical tail",
                Dim::Area,
                a,
                base.and_then(|b| b.vtail_area),
            ));
        }
        if !power {
            rows.push((
                "Static thrust",
                Dim::Force,
                m.installed,
                base.map(|b| b.installed),
            ));
        }
        for (name, dim, v, b) in rows {
            let _ = writeln!(out, "  {name:<16}{}", cell(units, dim, v, b));
        }
        if power {
            let (x, unit) = match units {
                UnitSystem::Si => (m.installed / 1000.0, "kW"),
                UnitSystem::Imperial => (m.installed / 745.699_871_582_270_2, "hp"),
            };
            let change = base
                .and_then(|b| percent_change(m.installed, b.installed))
                .filter(|d| d.abs() >= 0.05)
                .map(|d| format!(" ({d:+.1}%)"))
                .unwrap_or_default();
            let _ = writeln!(out, "  {:<16}{x:.1} {unit}{change}", "Shaft power");
        }
    }
    for n in &c.notes {
        let _ = writeln!(out, "  Note: {n}");
    }
}

pub fn run(cmd: ConfigCmd) -> Result<(), String> {
    let kb = knowledge();
    match cmd {
        ConfigCmd::List { group } => {
            let groups = kb.groups();
            if let Some(g) = &group {
                if !groups.contains(&g.as_str()) {
                    return Err(format!(
                        "unknown group `{g}`: use one of {}",
                        groups.join(", ")
                    ));
                }
            }
            for g in groups {
                if group.as_deref().is_some_and(|x| x != g) {
                    continue;
                }
                println!("{g}");
                for o in kb.group(g) {
                    println!("  {:<20}{}", o.id, o.summary);
                }
            }
        }
        ConfigCmd::Info { group, id, json } => {
            let o = kb
                .find(&group, &id)
                .ok_or_else(|| format!("no option `{group} {id}`; see `acd config list`"))?;
            if json {
                let v = serde_json::json!({
                    "option": o,
                    "effects": effects(&group, &id),
                    "books": kb.books,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}", describe(o));
            }
        }
        ConfigCmd::Compare {
            project,
            with,
            pros_cons,
            si,
            json,
        } => {
            let p = crate::load(&project)?;
            let choices = with
                .iter()
                .map(|s| Choice::parse(s))
                .collect::<Result<Vec<_>, _>>()?;
            let c = compare(&p, &choices)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&c).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            let units = if si { UnitSystem::Si } else { p.units };
            let power = p.propulsion.is_propeller();
            let base = c.baseline.metrics;
            let mut out = String::new();
            case_lines(&mut out, &c.baseline, None, units, power);
            for case in &c.cases {
                case_lines(&mut out, case, base.as_ref(), units, power);
            }
            if pros_cons {
                let mut seen: Vec<(&str, &str)> = Vec::new();
                for o in choices.iter().flat_map(Choice::options) {
                    if !seen.contains(&(o.group.as_str(), o.id.as_str())) {
                        seen.push((&o.group, &o.id));
                        let _ = write!(out, "\n{}", describe(o));
                    }
                }
            }
            print!("{out}");
        }
    }
    Ok(())
}
