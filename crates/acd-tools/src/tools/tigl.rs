//! TiGL and TiXI: DLR's CPACS geometry kernel, as an exact STEP/IGES export of the AVIDES airframe.
//!
//! TiGL (<https://github.com/DLR-SC/tigl>) builds the lofted wings and fuselages of a CPACS file
//! with OpenCASCADE and exports them as STEP and IGES; TiXI (<https://github.com/DLR-SC/tixi>)
//! reads the XML. Licence: both Apache-2.0 (conda-forge-style package metadata of the `dlr-sc`
//! channel builds tigl3 3.5.0 and tixi3 3.3.2 says `Apache 2.0`; the repositories' `LICENSE.txt`
//! and `LICENSE` are the Apache License 2.0 text). The issue's belief that TiXI is BSD is not
//! correct. AVIDES never bundles or redistributes them. There are no `tigl3`/`tixi3` wheels on
//! PyPI; the Python bindings come from `conda install -c dlr-sc tigl3 tixi3` (conda, mamba or
//! micromamba), so the "executable" here is the Python interpreter of that environment.
//!
//! What this hook does: the CPACS file AVIDES's own exporter writes (`acd oml --formats cpacs`,
//! attached to the model by the caller as [`GeometryCase`]) is copied into the work directory,
//! `tigl_run.py` opens it with TiXI and TiGL, exports `tigl_oml.step` and `tigl_oml.igs` and
//! writes the areas, volumes and span TiGL computes. The comparison with the AVIDES numbers goes
//! to `tigl_comparison.csv`.
//!
//! The STEP and IGES files are written with TiGL's `ApplySymmetries` export option; without it a
//! symmetric wing is exported as its one-sided loft only.
//!
//! TiGL's wing functions return the one-sided loft of a symmetric wing; this module doubles
//! areas and volumes for a wing TiGL reports as symmetric. AVIDES has no wetted-area or
//! wing-volume number, so those rows list the TiGL value only.

use super::aviary::{imports_module, interpreter_candidates};
use crate::error::ToolError;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Tigl;

const RUN_SCRIPT: &str = include_str!("tigl_run.py");
const SCRIPT_NAME: &str = "tigl_run.py";
const CPACS_NAME: &str = "airframe.cpacs.xml";
const MODULE: &str = "tigl3.tigl3wrapper, tixi3.tixi3wrapper";

/// The AVIDES airframe as the TiGL hook needs it: the CPACS file and the AVIDES numbers to
/// compare with. Built by `acd_oml::export::cpacs::geometry_case`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct GeometryCase {
    pub cpacs_xml: String,
    pub surfaces: Vec<SurfaceRef>,
    pub bodies: Vec<BodyRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SurfaceRef {
    pub name: String,
    pub symmetric: bool,
    /// The span coordinate runs along the surface (fin, canted V-tail), so its area is the true
    /// planform area; otherwise it is the area projected on the x-y plane.
    pub true_area: bool,
    pub area_m2: f64,
    pub span_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BodyRef {
    pub name: String,
    pub length_m: f64,
    pub volume_m3: f64,
}

impl Tool for Tigl {
    fn id(&self) -> ToolId {
        ToolId::Tigl
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can import `tigl3` and `tixi3`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "tigl3");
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
            "import importlib.metadata as m; print('TiGL ' + m.version('tigl3') + ', TiXI ' + m.version('tixi3'))",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let g = m.geometry.as_ref().ok_or_else(|| {
            ToolError::Model(
                "the TiGL export needs the CPACS file of the airframe (use `acd tools run tigl project.toml`, which lays out the airframe like `acd oml`, or attach it with AircraftModel::geometry)".into(),
            )
        })?;
        let plan = serde_json::json!({
            "cpacs": CPACS_NAME,
            "surfaces": g.surfaces.iter().map(|s| serde_json::json!({
                "name": s.name,
                // TiGL: 0 = true planform area, 1 = projected on the x-y plane
                "area_plane": if s.true_area { 0 } else { 1 },
            })).collect::<Vec<_>>(),
        });
        Ok(Deck {
            files: vec![
                (CPACS_NAME.into(), g.cpacs_xml.clone()),
                ("tigl_case.json".into(), plan.to_string()),
                (SCRIPT_NAME.into(), RUN_SCRIPT.to_string()),
            ],
            steps: vec![Step {
                label: "tigl".into(),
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
        let g = m
            .geometry
            .as_ref()
            .ok_or_else(|| ToolError::Model("model has no CPACS geometry".into()))?;
        let p = dir.join("tigl_results.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let out: TiglOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Tigl,
            msg: format!("{}: {e}", p.display()),
        })?;
        let mut r = ToolResult::new(ToolId::Tigl);
        for f in [&out.step_file, &out.iges_file] {
            let path = dir.join(f);
            let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if len == 0 {
                return Err(ToolError::Parse {
                    tool: ToolId::Tigl,
                    msg: format!("TiGL wrote no {f} (missing or empty)"),
                });
            }
            r.set_named(&format!("{f}_bytes"), len as f64);
            r.artifacts.push(path);
        }
        let rows = comparison_rows(g, &out)?;
        let csv = comparison_csv(&rows);
        let cmp = dir.join("tigl_comparison.csv");
        std::fs::write(&cmp, &csv)
            .map_err(|e| ToolError::io(format!("writing {}", cmp.display()), e))?;
        for row in &rows {
            let k = format!("{}_{}", slug(&row.entity), row.key);
            if let Some(a) = row.avides {
                r.set_named(&format!("avides_{k}"), a);
            }
            r.set_named(&format!("tigl_{k}"), row.tigl);
        }
        r.artifacts.insert(0, cmp);
        for f in ["tigl_results.json", CPACS_NAME] {
            if dir.join(f).exists() {
                r.artifacts.push(dir.join(f));
            }
        }
        r.notes.push(format!(
            "TiGL {} (library {}), TiXI {}, both Apache-2.0; exact STEP and IGES of the CPACS airframe written by AVIDES (tigl_oml.step, tigl_oml.igs)",
            out.tigl_version, out.tigl_library, out.tixi_version
        ));
        if let [x0, y0, z0, x1, y1, z1] = out.bounding_box_m[..] {
            r.notes.push(format!(
                "TiGL bounding box (m): x {x0:.3} to {x1:.3}, y {y0:.3} to {y1:.3}, z {z0:.3} to {z1:.3}"
            ));
        }
        r.notes.push(
            "TiGL returns the one-sided loft of a symmetric wing; areas and volumes are doubled here. AVIDES has no wetted-area or wing-volume number, so those rows show TiGL only"
                .into(),
        );
        for b in &out.fuselages {
            if b.volume_m3.abs() < 1e-9 {
                r.notes.push(format!(
                    "fuselage '{}': TiGL reports a volume of 0 (a degenerate or open loft); not compared",
                    b.uid
                ));
            }
        }
        Ok(r)
    }
}

/// `tigl_results.json`, written by `tigl_run.py` from TiGL's own output.
#[derive(Debug, Deserialize)]
pub struct TiglOutput {
    pub tigl_version: String,
    pub tigl_library: String,
    pub tixi_version: String,
    /// `[xmin, ymin, zmin, xmax, ymax, zmax]` of the configuration, m.
    pub bounding_box_m: Vec<f64>,
    pub wings: Vec<TiglWing>,
    pub fuselages: Vec<TiglBody>,
    pub step_file: String,
    pub iges_file: String,
}

#[derive(Debug, Deserialize)]
pub struct TiglWing {
    pub uid: String,
    /// TiGL's symmetry axis of the wing: 0 none, 1 to 3 mirrored.
    pub symmetry: i32,
    pub reference_area_m2: f64,
    pub wetted_area_m2: f64,
    pub volume_m3: f64,
    pub span_m: f64,
}

#[derive(Debug, Deserialize)]
pub struct TiglBody {
    pub uid: String,
    pub length_m: Option<f64>,
    pub surface_area_m2: f64,
    pub volume_m3: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entity: String,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// `None`: AVIDES has no such number.
    pub avides: Option<f64>,
    pub tigl: f64,
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub fn comparison_rows(g: &GeometryCase, out: &TiglOutput) -> Result<Vec<Row>, ToolError> {
    let bad = |msg: String| ToolError::Parse {
        tool: ToolId::Tigl,
        msg,
    };
    if out.wings.len() != g.surfaces.len() || out.fuselages.len() != g.bodies.len() {
        return Err(bad(format!(
            "TiGL found {} wings and {} fuselages, the AVIDES airframe has {} surfaces and {} bodies",
            out.wings.len(),
            out.fuselages.len(),
            g.surfaces.len(),
            g.bodies.len()
        )));
    }
    let mut rows = Vec::new();
    for (s, w) in g.surfaces.iter().zip(&out.wings) {
        let k = if w.symmetry != 0 { 2.0 } else { 1.0 };
        let mut add = |key, label, unit, avides, tigl| {
            rows.push(Row {
                entity: s.name.clone(),
                key,
                label,
                unit,
                avides,
                tigl,
            })
        };
        add(
            "area_m2",
            "Planform area",
            "m2",
            Some(s.area_m2),
            k * w.reference_area_m2,
        );
        add("span_m", "Span", "m", Some(s.span_m), w.span_m);
        add(
            "wetted_area_m2",
            "Wetted area",
            "m2",
            None,
            k * w.wetted_area_m2,
        );
        add("volume_m3", "Volume", "m3", None, k * w.volume_m3);
    }
    for (b, t) in g.bodies.iter().zip(&out.fuselages) {
        let mut add = |key, label, unit, avides, tigl| {
            rows.push(Row {
                entity: b.name.clone(),
                key,
                label,
                unit,
                avides,
                tigl,
            })
        };
        if let Some(l) = t.length_m {
            add("length_m", "Length", "m", Some(b.length_m), l);
        }
        add(
            "wetted_area_m2",
            "Wetted area",
            "m2",
            None,
            t.surface_area_m2,
        );
        if t.volume_m3.abs() > 1e-9 {
            add("volume_m3", "Volume", "m3", Some(b.volume_m3), t.volume_m3);
        }
    }
    Ok(rows)
}

fn pct(r: &Row) -> Option<f64> {
    r.avides
        .filter(|a| a.abs() > 1e-12)
        .map(|a| 100.0 * (r.tigl - a) / a)
}

/// The comparison as CSV text (header plus one row per entity and quantity; an empty AVIDES
/// column means AVIDES has no such number).
pub fn comparison_csv(rows: &[Row]) -> String {
    let mut s = String::from("entity,quantity,unit,avides,tigl,difference,difference_percent\n");
    for r in rows {
        let (a, d) = match r.avides {
            Some(a) => (format!("{a:.6}"), format!("{:.6}", r.tigl - a)),
            None => (String::new(), String::new()),
        };
        let p = pct(r).map(|p| format!("{p:.2}")).unwrap_or_default();
        let _ = writeln!(
            s,
            "{},{},{},{a},{:.6},{d},{p}",
            r.entity, r.label, r.unit, r.tigl
        );
    }
    s
}

/// The comparison as an aligned text table, read back from the `tigl_comparison.csv` of a result.
pub fn table_text(r: &ToolResult) -> String {
    let path = r.workdir.join("tigl_comparison.csv");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return String::new();
    };
    let mut s = format!(
        "{:<18}{:<14}{:>5}{:>12}{:>12}{:>9}\n",
        "surface or body", "quantity", "unit", "AVIDES", "TiGL", "diff %"
    );
    let mut last = String::new();
    for l in text.lines().skip(1) {
        let c: Vec<&str> = l.split(',').collect();
        if c.len() < 7 {
            continue;
        }
        let name = if c[0] == last { "" } else { c[0] };
        last = c[0].to_string();
        let num = |v: &str| {
            v.parse::<f64>()
                .map(|x| format!("{x:.3}"))
                .unwrap_or_else(|_| "-".into())
        };
        let d = c[6]
            .parse::<f64>()
            .map(|x| format!("{x:+.2}"))
            .unwrap_or_else(|_| "-".into());
        let _ = writeln!(
            s,
            "{name:<18}{:<14}{:>5}{:>12}{:>12}{d:>9}",
            c[1],
            c[2],
            num(c[3]),
            num(c[4])
        );
    }
    s
}
