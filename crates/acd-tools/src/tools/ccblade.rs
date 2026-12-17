//! CCBlade: NREL's blade-element-momentum code, as an independent check of the AVIDES propeller.
//!
//! CCBlade (Ning, "A simple solution method for the blade element momentum equations with
//! guaranteed convergence", Wind Energy 2014) is shipped inside the `wisdem` package as
//! `wisdem.ccblade`. Licence: Apache-2.0 (the `wisdem` 4.3.0 wheel's METADATA says
//! `License: Apache-2.0`, its `LICENSE` file is the Apache License 2.0 text, and the header of
//! `ccblade.py` says "Licensed under the Apache License, Version 2.0", Copyright NREL). There is
//! no standalone `ccblade` package on PyPI (`pip download ccblade` finds nothing), so the user
//! runs `pip install wisdem` (a large install: OpenMDAO, pandas, statsmodels and more; the wheel
//! carries the compiled BEM extension). AVIDES never bundles or redistributes it.
//!
//! What this hook does: it takes the propeller of `[tools.propeller]` (designed and solved with
//! `acd_prop`, see [`crate::prop_case`]), writes the blade stations and the AVIDES section polar
//! as tables to `ccblade_case.json`, runs `ccblade_run.py` which analyses the same blade at the
//! same points with CCBlade, and writes a comparison of thrust, torque, power, Ct, Cp and
//! efficiency to `ccblade_comparison.csv`.
//!
//! AVIDES's own solver uses the same single-variable residual of Ning (2014) with Prandtl tip and
//! hub loss, so the two should agree closely; the differences that remain are listed in the
//! docs: Du-Selig rotational augmentation (AVIDES only), the polar going through CCBlade's
//! smoothing spline, the end-point treatment of the radial integral, and CCBlade returning no
//! loads at exactly zero airspeed (the static point is run at 0.5 m/s).

use super::aviary::{imports_module, interpreter_candidates};
use crate::error::ToolError;
use crate::prop_case::{PropCase, PropPerf, PropPoint};
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Ccblade;

const RUN_SCRIPT: &str = include_str!("ccblade_run.py");
const SCRIPT_NAME: &str = "ccblade_run.py";
const MODULE: &str = "wisdem.ccblade.ccblade";

impl Tool for Ccblade {
    fn id(&self) -> ToolId {
        ToolId::Ccblade
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can import `wisdem.ccblade`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "wisdem");
        match cands.into_iter().find(|p| imports_module(p, MODULE)) {
            Some(p) => (src, Some(p)),
            None => (DetectSource::NotFound, None),
        }
    }
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-W",
            "ignore",
            "-c",
            "import importlib.metadata as m; print('wisdem ' + m.version('wisdem') + ' (CCBlade)')",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let case = m.propeller.as_ref().ok_or_else(|| {
            ToolError::Model(
                "the CCBlade cross-check needs the propeller of [tools.propeller] (use `acd tools run ccblade project.toml` or attach it with AircraftModel::attach_propeller)".into(),
            )
        })?;
        let json = serde_json::to_string(case).map_err(|e| ToolError::Parse {
            tool: ToolId::Ccblade,
            msg: e.to_string(),
        })?;
        Ok(Deck {
            files: vec![
                ("ccblade_case.json".into(), json),
                (SCRIPT_NAME.into(), RUN_SCRIPT.to_string()),
            ],
            steps: vec![Step {
                label: "ccblade".into(),
                program: Program::Main,
                args: vec!["-W".into(), "ignore".into(), SCRIPT_NAME.into()],
                stdin: None,
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let case = m
            .propeller
            .as_ref()
            .ok_or_else(|| ToolError::Model("model has no propeller case".into()))?;
        let p = dir.join("ccblade_results.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let out: CcbladeOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Ccblade,
            msg: format!("{}: {e}", p.display()),
        })?;
        let rows = comparison_rows(case, &out)?;
        let csv = comparison_csv(&rows);
        let cmp = dir.join("ccblade_comparison.csv");
        std::fs::write(&cmp, &csv)
            .map_err(|e| ToolError::io(format!("writing {}", cmp.display()), e))?;
        let mut r = ToolResult::new(ToolId::Ccblade);
        for p in &case.points {
            r.set_named(&format!("point_{}_speed_ms", p.name), p.speed_ms);
            r.set_named(&format!("point_{}_rpm", p.name), p.rpm);
        }
        for row in &rows {
            r.set_named(&format!("avides_{}_{}", row.point, row.key), row.avides);
            r.set_named(&format!("ccblade_{}_{}", row.point, row.key), row.ccblade);
        }
        r.artifacts.push(cmp);
        for f in ["ccblade_case.json", "ccblade_results.json"] {
            if dir.join(f).exists() {
                r.artifacts.push(dir.join(f));
            }
        }
        r.notes.push(format!(
            "CCBlade from wisdem {} (Apache-2.0); same blade stations, rpm, speed and air properties as AVIDES; section polar: the AVIDES {} polar sampled into tables at the Reynolds and Mach numbers of the AVIDES solution",
            out.ccblade_version, case.polar_kind
        ));
        r.notes.push(
            "differences to expect: AVIDES adds Du-Selig rotational augmentation, CCBlade smooths the polar with a spline and integrates the loads with its own end points"
                .into(),
        );
        for p in &case.points {
            let Some(o) = out.points.iter().find(|o| o.name == p.name) else {
                continue;
            };
            let (a, b, c) = (&p.avides, &p.avides_plain, coefficients(case, p, o));
            r.set_named(&format!("avides_plain_{}_thrust_n", p.name), b.thrust_n);
            r.set_named(&format!("avides_plain_{}_power_w", p.name), b.power_w / 1e3);
            if a.thrust_n.abs() > 1e-9 && b.thrust_n.abs() > 1e-9 && b.power_w.abs() > 1e-9 {
                r.notes.push(format!(
                    "point '{}': Du-Selig rotational augmentation changes the AVIDES thrust by {:+.1} percent and power by {:+.1} percent; against AVIDES without it, CCBlade differs by {:+.1} percent in thrust and {:+.1} percent in power",
                    p.name,
                    100.0 * (a.thrust_n / b.thrust_n - 1.0),
                    100.0 * (a.power_w / b.power_w - 1.0),
                    100.0 * (c.thrust_n / b.thrust_n - 1.0),
                    100.0 * (c.power_w / b.power_w - 1.0),
                ));
            }
        }
        for o in &out.points {
            if o.evaluated_speed_ms
                > case
                    .points
                    .iter()
                    .find(|p| p.name == o.name)
                    .map_or(0.0, |p| p.speed_ms)
                    + 1e-9
            {
                r.notes.push(format!(
                    "point '{}': CCBlade returns no loads at zero airspeed, so it was run at {} m/s",
                    o.name, o.evaluated_speed_ms
                ));
            }
        }
        for p in &case.points {
            if !p.avides.converged {
                r.notes.push(format!(
                    "point '{}': the AVIDES solver did not converge every element",
                    p.name
                ));
            }
        }
        Ok(r)
    }
}

/// `ccblade_results.json`, written by `ccblade_run.py` from CCBlade's own output.
#[derive(Debug, serde::Deserialize)]
pub struct CcbladeOutput {
    pub ccblade_version: String,
    pub points: Vec<CcbladePoint>,
}

#[derive(Debug, serde::Deserialize)]
pub struct CcbladePoint {
    pub name: String,
    pub evaluated_speed_ms: f64,
    pub thrust_n: f64,
    pub torque_nm: f64,
    pub power_w: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub point: String,
    pub speed_ms: f64,
    pub rpm: f64,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub avides: f64,
    pub ccblade: f64,
}

/// The coefficients CCBlade's thrust, torque and power give, with the AVIDES definitions
/// (`Ct = T / (rho n^2 D^4)`, `Cp = P / (rho n^3 D^5)`, `J = V / (n D)`, `eta = T V / P`).
pub fn coefficients(case: &PropCase, p: &PropPoint, o: &CcbladePoint) -> PropPerf {
    let n = p.rpm / 60.0;
    let d = 2.0 * case.radius_m;
    let eta = if o.power_w.abs() > 1e-9 && p.speed_ms > 0.0 {
        o.thrust_n * p.speed_ms / o.power_w
    } else {
        0.0
    };
    PropPerf {
        thrust_n: o.thrust_n,
        torque_nm: o.torque_nm,
        power_w: o.power_w,
        ct: o.thrust_n / (p.rho * n * n * d.powi(4)),
        cp: o.power_w / (p.rho * n.powi(3) * d.powi(5)),
        eta,
        j: p.speed_ms / (n * d),
        converged: true,
    }
}

pub fn comparison_rows(case: &PropCase, out: &CcbladeOutput) -> Result<Vec<Row>, ToolError> {
    let mut rows = Vec::new();
    for p in &case.points {
        let o = out
            .points
            .iter()
            .find(|o| o.name == p.name)
            .ok_or_else(|| ToolError::Parse {
                tool: ToolId::Ccblade,
                msg: format!("ccblade_results.json has no point '{}'", p.name),
            })?;
        let c = coefficients(case, p, o);
        let a = &p.avides;
        let mut add = |key, label, unit, avides, ccblade| {
            rows.push(Row {
                point: p.name.clone(),
                speed_ms: p.speed_ms,
                rpm: p.rpm,
                key,
                label,
                unit,
                avides,
                ccblade,
            })
        };
        add("thrust_n", "Thrust", "N", a.thrust_n, c.thrust_n);
        add("torque_nm", "Torque", "N m", a.torque_nm, c.torque_nm);
        add("power_w", "Power", "kW", a.power_w / 1e3, c.power_w / 1e3);
        add("ct", "Ct", "-", a.ct, c.ct);
        add("cp", "Cp", "-", a.cp, c.cp);
        // efficiency is zero by definition without airspeed; leave it out of the static point
        if p.speed_ms > 0.0 {
            add("eta", "Efficiency", "-", a.eta, c.eta);
        }
    }
    Ok(rows)
}

fn pct(r: &Row) -> f64 {
    if r.avides.abs() > 1e-12 {
        100.0 * (r.ccblade - r.avides) / r.avides
    } else {
        f64::NAN
    }
}

/// The comparison as an aligned text table, from a result's `avides_*` / `ccblade_*` values.
pub fn table_text(r: &ToolResult, case: &PropCase) -> String {
    let mut s = format!(
        "{:<9}{:>7}{:>7}  {:<11}{:>6}{:>12}{:>12}{:>9}\n",
        "point", "V m/s", "rpm", "quantity", "unit", "AVIDES", "CCBlade", "diff %"
    );
    for p in &case.points {
        let mut first = true;
        for (key, label, unit) in TABLE {
            let k = format!("{}_{key}", p.name);
            let (Some(a), Some(b)) = (
                r.extra.get(&format!("avides_{k}")),
                r.extra.get(&format!("ccblade_{k}")),
            ) else {
                continue;
            };
            let (name, v, rpm) = if first {
                (
                    p.name.clone(),
                    format!("{:.1}", p.speed_ms),
                    format!("{:.0}", p.rpm),
                )
            } else {
                (String::new(), String::new(), String::new())
            };
            first = false;
            let d = if a.abs() > 1e-12 {
                format!("{:+.1}", 100.0 * (b - a) / a)
            } else {
                "-".into()
            };
            let _ = writeln!(
                s,
                "{name:<9}{v:>7}{rpm:>7}  {label:<11}{unit:>6}{a:>12.4}{b:>12.4}{d:>9}"
            );
        }
    }
    s
}

/// One operating point of a finished comparison, read back from a result's named values.
#[derive(Clone, Debug, PartialEq)]
pub struct CmpPoint {
    pub name: String,
    pub speed_ms: f64,
    pub rpm: f64,
    /// (quantity, unit, AVIDES, CCBlade, AVIDES without rotational augmentation if solved)
    pub rows: Vec<(&'static str, &'static str, f64, f64, Option<f64>)>,
}

/// The comparison of a finished run grouped by point (ascending airspeed), for the UI: the same
/// numbers as [`table_text`] without needing the model.
pub fn comparison_points(r: &ToolResult) -> Vec<CmpPoint> {
    let mut pts: Vec<CmpPoint> = r
        .extra
        .keys()
        .filter_map(|k| k.strip_prefix("point_")?.strip_suffix("_speed_ms"))
        .map(|name| {
            let get = |k: String| r.extra.get(&k).copied();
            let rows = TABLE
                .iter()
                .filter_map(|(key, label, unit)| {
                    let a = get(format!("avides_{name}_{key}"))?;
                    let b = get(format!("ccblade_{name}_{key}"))?;
                    Some((
                        *label,
                        *unit,
                        a,
                        b,
                        get(format!("avides_plain_{name}_{key}")),
                    ))
                })
                .collect();
            CmpPoint {
                name: name.to_string(),
                speed_ms: r.extra[&format!("point_{name}_speed_ms")],
                rpm: get(format!("point_{name}_rpm")).unwrap_or(0.0),
                rows,
            }
        })
        .collect();
    pts.sort_by(|a, b| a.speed_ms.total_cmp(&b.speed_ms));
    pts
}

const TABLE: [(&str, &str, &str); 6] = [
    ("thrust_n", "Thrust", "N"),
    ("torque_nm", "Torque", "N m"),
    ("power_w", "Power", "kW"),
    ("ct", "Ct", "-"),
    ("cp", "Cp", "-"),
    ("eta", "Efficiency", "-"),
];

/// The comparison table as CSV text (header plus one row per point and quantity).
pub fn comparison_csv(rows: &[Row]) -> String {
    let mut s = String::from(
        "point,speed_m_s,rpm,quantity,unit,avides,ccblade,difference,difference_percent\n",
    );
    for r in rows {
        let _ = writeln!(
            s,
            "{},{},{},{},{},{:.6},{:.6},{:.6},{:.2}",
            r.point,
            r.speed_ms,
            r.rpm,
            r.label,
            r.unit,
            r.avides,
            r.ccblade,
            r.ccblade - r.avides,
            pct(r)
        );
    }
    s
}
