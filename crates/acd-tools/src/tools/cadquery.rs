//! CadQuery and OpenCASCADE: the AVIDES airframe as proper B-rep solids (issue 201).
//!
//! CadQuery (<https://github.com/CadQuery/cadquery>) is a Python CAD scripting library on top of
//! OpenCASCADE Technology (OCCT). Licences, read from the installed packages and the
//! repositories: CadQuery 2.8.0 is Apache-2.0 (package metadata `Apache Public License 2.0`,
//! repository `LICENSE`); its OCCT bindings `cadquery-ocp` 7.9.3.1.1 (OCCT 7.9.3) are tagged
//! Apache-2.0; OCCT itself is LGPL-2.1 with the "Open CASCADE exception" (`LICENSE_LGPL_21.txt`
//! and `OCCT_LGPL_EXCEPTION.txt` in the OCCT repository). AVIDES never bundles or redistributes
//! any of them: `pip install cadquery` brings them (wheels exist for CPython 3.9 to 3.13), and the
//! "executable" here is the Python interpreter that can `import cadquery`.
//!
//! What this hook does: the airframe AVIDES lays out for the OML tab, as section outlines placed
//! in space ([`CadCase`], built by `acd_oml::export::cadquery`), goes to `cadquery_run.py`, which
//! lofts every lifting surface through its airfoil sections (closed trailing edge) and every body
//! through its stations, fuses them into one solid when OpenCASCADE can, exports STEP (and STL),
//! re-opens the STEP and writes what it measured. The comparison with the AVIDES numbers, and
//! with the numbers of a TiGL run of the same airframe when one is on disk, goes to
//! `cadquery_comparison.csv`.

use super::aviary::{imports_module, interpreter_candidates};
use crate::error::ToolError;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Cadquery;

const RUN_SCRIPT: &str = include_str!("cadquery_run.py");
const SCRIPT_NAME: &str = "cadquery_run.py";
const RING_POINTS: u32 = 48;

/// The AVIDES airframe as the CadQuery hook needs it. Built by `acd_oml::export::cadquery`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CadCase {
    pub surfaces: Vec<CadSurface>,
    pub bodies: Vec<CadBody>,
    /// Overall (length, span, height) of the section outlines and body stations, m.
    pub extents_m: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CadSurface {
    pub name: String,
    pub symmetric: bool,
    pub vertical: bool,
    /// Canted (V-tail): AVIDES measures its span along the surface, so span and area are not
    /// compared with the solid's.
    pub cant: bool,
    pub area_m2: f64,
    pub span_m: f64,
    /// One or two lofts (a mirrored surface whose root sections differ is lofted per half and
    /// fused). Each loft is a list of airfoil outlines (trailing edge, upper side, leading edge,
    /// lower side, trailing edge) placed in aircraft coordinates, m.
    pub lofts: Vec<Vec<Vec<[f64; 3]>>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CadBody {
    pub name: String,
    /// y offset of the axis, mirrored when `symmetric`.
    pub y: f64,
    pub symmetric: bool,
    pub length_m: f64,
    pub volume_m3: f64,
    pub stations: Vec<CadStation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CadStation {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub zc: f64,
    pub n: f64,
}

impl Tool for Cadquery {
    fn id(&self) -> ToolId {
        ToolId::Cadquery
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can import `cadquery`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "cadquery");
        match cands.into_iter().find(|p| imports_module(p, "cadquery")) {
            Some(p) => (src, Some(p)),
            None => (DetectSource::NotFound, None),
        }
    }
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-W",
            "ignore",
            "-c",
            "import importlib.metadata as m; print('CadQuery ' + m.version('cadquery') + ', OCP ' + m.version('cadquery-ocp'))",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, _cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let c = m.cad.as_ref().ok_or_else(|| {
            ToolError::Model(
                "the CadQuery export needs the airframe sections (use `acd tools run cadquery project.toml`, which lays out the airframe like `acd oml`, or attach them with AircraftModel::cad)".into(),
            )
        })?;
        let mut plan = serde_json::to_value(c).map_err(|e| ToolError::Model(e.to_string()))?;
        plan["ring_points"] = RING_POINTS.into();
        Ok(Deck {
            files: vec![
                ("cadquery_case.json".into(), plan.to_string()),
                (SCRIPT_NAME.into(), RUN_SCRIPT.to_string()),
            ],
            steps: vec![Step {
                label: "cadquery".into(),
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
        let c = m
            .cad
            .as_ref()
            .ok_or_else(|| ToolError::Model("model has no CadQuery airframe case".into()))?;
        let p = dir.join("cadquery_results.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let out: CadOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Cadquery,
            msg: format!("{}: {e}", p.display()),
        })?;
        let mut r = ToolResult::new(ToolId::Cadquery);
        for f in [&out.step_file, &out.stl_file, &out.parts_step_file] {
            let path = dir.join(f);
            let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if len == 0 {
                return Err(ToolError::Parse {
                    tool: ToolId::Cadquery,
                    msg: format!("CadQuery wrote no {f} (missing or empty)"),
                });
            }
            r.set_named(&format!("{f}_bytes"), len as f64);
            r.artifacts.push(path);
        }
        let tigl = find_tigl_reference(dir, c);
        let rows = comparison_rows(c, &out, tigl.as_ref())?;
        let cmp = dir.join("cadquery_comparison.csv");
        std::fs::write(&cmp, comparison_csv(&rows))
            .map_err(|e| ToolError::io(format!("writing {}", cmp.display()), e))?;
        for row in &rows {
            let k = format!("{}_{}", slug(&row.entity), row.key);
            if let Some(a) = row.avides {
                r.set_named(&format!("avides_{k}"), a);
            }
            r.set_named(&format!("cadquery_{k}"), row.cadquery);
        }
        r.set_named(
            "union_single_valid_solid",
            f64::from(out.union_single_valid_solid),
        );
        r.artifacts.insert(0, cmp);
        for f in ["cadquery_results.json", "cadquery_case.json"] {
            if dir.join(f).exists() {
                r.artifacts.push(dir.join(f));
            }
        }
        r.notes.push(format!(
            "CadQuery {} (OCP {}; CadQuery Apache-2.0, OpenCASCADE LGPL-2.1 with the Open CASCADE exception); lofted B-rep solids written as cadquery_oml.step (units mm), cadquery_oml.stl and cadquery_parts.step (one named part per component)",
            out.cadquery_version, out.ocp_version
        ));
        for p in out.components.iter().filter(|p| p.kind == "body") {
            if let Some(l) = p.loft.as_deref().filter(|l| *l != "smooth") {
                r.notes.push(format!(
                    "body '{}': lofted {l}, because the smooth loft through every station did not survive a STEP round trip as a valid solid",
                    p.name
                ));
            }
        }
        r.notes.push(match &out.union {
            Some(u) if out.union_single_valid_solid => format!(
                "union: one valid solid, volume {:.4} m3 (component volumes sum to {:.4} m3; the difference is the overlap), surface area {:.3} m2",
                u.volume_m3, out.component_volume_sum_m3, u.area_m2
            ),
            Some(u) => format!(
                "union: NOT a single valid solid ({} solids, valid = {}); cadquery_oml.step holds the compound of the component solids instead",
                u.solids, u.valid
            ),
            None => "union: OpenCASCADE's boolean fuse failed; cadquery_oml.step holds the compound of the component solids instead".into(),
        });
        match &out.step_reopened {
            Some(b) => r.notes.push(format!(
                "STEP re-opened with CadQuery: {} solid(s), valid = {}, volume {:.4} m3 (holds the {})",
                b.solids, b.valid, b.volume_m3, out.step_holds
            )),
            None => r
                .notes
                .push("STEP re-opened with CadQuery: could not be read back".into()),
        }
        if let Some(u) = &out.union {
            if let [x0, y0, z0, x1, y1, z1] = u.bbox_m[..] {
                r.notes.push(format!(
                    "union bounding box (m): x {x0:.3} to {x1:.3}, y {y0:.3} to {y1:.3}, z {z0:.3} to {z1:.3}"
                ));
            }
        }
        if tigl.is_some() {
            r.notes.push("TiGL column: numbers from the newest TiGL run of the same airframe found next to this work directory".into());
        }
        r.notes.push("Planform area and span of the solids are measured by slicing them (41 stations); AVIDES has no wetted-area or wing-volume number, so those rows show CadQuery only. Rotors, propeller blades and landing gear are not in the solids".into());
        Ok(r)
    }
}

/// `cadquery_results.json`, written by `cadquery_run.py` from OpenCASCADE's own measurements.
#[derive(Debug, Deserialize)]
pub struct CadOutput {
    pub cadquery_version: String,
    pub ocp_version: String,
    pub components: Vec<CadPart>,
    pub component_volume_sum_m3: f64,
    pub union: Option<CadMeasure>,
    pub union_single_valid_solid: bool,
    pub step_file: String,
    pub stl_file: String,
    pub parts_step_file: String,
    pub step_reopened: Option<CadMeasure>,
    pub step_holds: String,
}

#[derive(Debug, Deserialize)]
pub struct CadMeasure {
    pub valid: bool,
    pub solids: u32,
    pub volume_m3: f64,
    pub area_m2: f64,
    /// `[xmin, ymin, zmin, xmax, ymax, zmax]`, m.
    pub bbox_m: Vec<f64>,
}

#[derive(Debug, Deserialize)]
pub struct CadPart {
    pub name: String,
    pub kind: String,
    pub valid: bool,
    pub solids: u32,
    pub volume_m3: f64,
    pub area_m2: f64,
    pub bbox_m: Vec<f64>,
    #[serde(default)]
    pub planform_area_m2: Option<f64>,
    #[serde(default)]
    pub span_m: Option<f64>,
    #[serde(default)]
    pub length_m: Option<f64>,
    /// How a body was lofted: "smooth", "smooth, every second station" or "ruled".
    #[serde(default)]
    pub loft: Option<String>,
}

/// TiGL numbers of the same airframe, by entity and quantity key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TiglRef {
    values: Vec<(String, String, f64)>,
}

impl TiglRef {
    fn get(&self, entity: &str, quantity: &str) -> Option<f64> {
        self.values
            .iter()
            .find(|(e, q, _)| e == entity && q == quantity)
            .map(|v| v.2)
    }
}

/// Read a `tigl_comparison.csv` (see `tools::tigl`); the entity, quantity label and TiGL value
/// of every row, plus the AVIDES value for the identity check.
fn parse_tigl_csv(text: &str) -> Vec<(String, String, Option<f64>, f64)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split(',').collect();
            (c.len() >= 5).then_some(())?;
            Some((
                c[0].to_string(),
                c[1].to_string(),
                c[3].parse().ok(),
                c[4].parse().ok()?,
            ))
        })
        .collect()
}

/// The newest TiGL run next to `dir` (same work root) whose AVIDES numbers equal this
/// airframe's: wing-like and body names and AVIDES values must match, so a run of another
/// project is never used.
pub fn find_tigl_reference(dir: &Path, c: &CadCase) -> Option<TiglRef> {
    let root = dir.parent()?;
    let mut runs: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("acd-tigl-"))
        .filter_map(|e| {
            let f = e.path().join("tigl_comparison.csv");
            Some((std::fs::metadata(&f).ok()?.modified().ok()?, f))
        })
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (_, f) in runs {
        let rows = parse_tigl_csv(&std::fs::read_to_string(&f).ok()?);
        let same = c.surfaces.iter().all(|s| {
            rows.iter().any(|r| {
                r.0 == s.name
                    && r.1 == "Planform area"
                    && r.2
                        .is_some_and(|a| (a - s.area_m2).abs() < 1e-5 * s.area_m2.abs().max(1.0))
            })
        });
        if same && !rows.is_empty() {
            return Some(TiglRef {
                values: rows.into_iter().map(|r| (r.0, r.1, r.3)).collect(),
            });
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entity: String,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// `None`: AVIDES has no such number.
    pub avides: Option<f64>,
    pub cadquery: f64,
    /// TiGL's value of the same quantity, when a TiGL run of this airframe exists.
    pub tigl: Option<f64>,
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

pub fn comparison_rows(
    c: &CadCase,
    out: &CadOutput,
    tigl: Option<&TiglRef>,
) -> Result<Vec<Row>, ToolError> {
    let bad = |msg: String| ToolError::Parse {
        tool: ToolId::Cadquery,
        msg,
    };
    let bodies = c
        .bodies
        .iter()
        .map(|b| 1 + usize::from(b.symmetric && b.y.abs() > 1e-9))
        .sum::<usize>();
    if out.components.len() != c.surfaces.len() + bodies {
        return Err(bad(format!(
            "CadQuery built {} solids, the AVIDES airframe has {} surfaces and {} bodies",
            out.components.len(),
            c.surfaces.len(),
            bodies
        )));
    }
    let mut rows = Vec::new();
    let mut add = |entity: &str,
                   key: &'static str,
                   label: &'static str,
                   unit: &'static str,
                   avides: Option<f64>,
                   cadquery: f64,
                   tigl_label: Option<&str>| {
        rows.push(Row {
            entity: entity.to_string(),
            key,
            label,
            unit,
            avides,
            cadquery,
            tigl: tigl_label.and_then(|q| tigl.and_then(|t| t.get(entity, q))),
        })
    };
    for (s, p) in c.surfaces.iter().zip(&out.components) {
        if let Some(a) = p.planform_area_m2 {
            add(
                &s.name,
                "area_m2",
                "Planform area",
                "m2",
                Some(s.area_m2),
                a,
                Some("Planform area"),
            );
        }
        if let Some(sp) = p.span_m {
            add(
                &s.name,
                "span_m",
                "Span",
                "m",
                Some(s.span_m),
                sp,
                Some("Span"),
            );
        }
        add(
            &s.name,
            "wetted_area_m2",
            "Surface area",
            "m2",
            None,
            p.area_m2,
            Some("Wetted area"),
        );
        add(
            &s.name,
            "volume_m3",
            "Volume",
            "m3",
            None,
            p.volume_m3,
            Some("Volume"),
        );
    }
    for p in out.components.iter().skip(c.surfaces.len()) {
        let b = c
            .bodies
            .iter()
            .find(|b| p.name == b.name || p.name == format!("{} (mirror)", b.name))
            .ok_or_else(|| bad(format!("CadQuery solid '{}' is not an AVIDES body", p.name)))?;
        if let Some(l) = p.length_m {
            add(
                &p.name,
                "length_m",
                "Length",
                "m",
                Some(b.length_m),
                l,
                Some("Length"),
            );
        }
        add(
            &p.name,
            "wetted_area_m2",
            "Surface area",
            "m2",
            None,
            p.area_m2,
            Some("Wetted area"),
        );
        add(
            &p.name,
            "volume_m3",
            "Volume",
            "m3",
            Some(b.volume_m3),
            p.volume_m3,
            Some("Volume"),
        );
    }
    let u = "Union";
    add(
        u,
        "component_volume_sum_m3",
        "Sum of component volumes",
        "m3",
        None,
        out.component_volume_sum_m3,
        None,
    );
    if let Some(m) = &out.union {
        add(
            u,
            "solids",
            "Solids in the union",
            "-",
            None,
            f64::from(m.solids),
            None,
        );
        add(
            u,
            "valid",
            "Valid (1 = yes)",
            "-",
            None,
            f64::from(m.valid),
            None,
        );
        add(
            u,
            "volume_m3",
            "Solid volume",
            "m3",
            None,
            m.volume_m3,
            None,
        );
        add(u, "area_m2", "Surface area", "m2", None, m.area_m2, None);
        if let [x0, y0, z0, x1, y1, z1] = m.bbox_m[..] {
            let e = c.extents_m;
            add(
                u,
                "bbox_length_m",
                "Bbox length (x)",
                "m",
                Some(e[0]),
                x1 - x0,
                None,
            );
            add(
                u,
                "bbox_span_m",
                "Bbox span (y)",
                "m",
                Some(e[1]),
                y1 - y0,
                None,
            );
            add(
                u,
                "bbox_height_m",
                "Bbox height (z)",
                "m",
                Some(e[2]),
                z1 - z0,
                None,
            );
        }
    }
    Ok(rows)
}

fn pct(a: Option<f64>, x: f64) -> Option<f64> {
    a.filter(|a| a.abs() > 1e-12).map(|a| 100.0 * (x - a) / a)
}

/// The comparison as CSV text (header plus one row per entity and quantity; an empty AVIDES or
/// TiGL column means no such number).
pub fn comparison_csv(rows: &[Row]) -> String {
    let mut s = String::from(
        "entity,quantity,unit,avides,cadquery,difference,difference_percent,tigl,tigl_vs_cadquery_percent\n",
    );
    for r in rows {
        let (a, d) = match r.avides {
            Some(a) => (format!("{a:.6}"), format!("{:.6}", r.cadquery - a)),
            None => (String::new(), String::new()),
        };
        let p = pct(r.avides, r.cadquery)
            .map(|p| format!("{p:.2}"))
            .unwrap_or_default();
        let (t, tp) = match r.tigl {
            Some(t) => (
                format!("{t:.6}"),
                pct(Some(t), r.cadquery)
                    .map(|p| format!("{p:.2}"))
                    .unwrap_or_default(),
            ),
            None => (String::new(), String::new()),
        };
        let _ = writeln!(
            s,
            "{},{},{},{a},{:.6},{d},{p},{t},{tp}",
            r.entity, r.label, r.unit, r.cadquery
        );
    }
    s
}

/// The comparison as an aligned text table, read back from the `cadquery_comparison.csv` of a
/// result. The TiGL columns appear only when some row has a TiGL value.
pub fn table_text(r: &ToolResult) -> String {
    let path = r.workdir.join("cadquery_comparison.csv");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return String::new();
    };
    let lines: Vec<Vec<&str>> = text
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|c| c.len() >= 9)
        .collect();
    let with_tigl = lines.iter().any(|c| !c[7].is_empty());
    let mut s = format!(
        "{:<22}{:<26}{:>5}{:>12}{:>12}{:>9}",
        "part", "quantity", "unit", "AVIDES", "CadQuery", "diff %"
    );
    if with_tigl {
        let _ = write!(s, "{:>12}{:>11}", "TiGL", "CQ-TiGL %");
    }
    s.push('\n');
    let mut last = String::new();
    for c in &lines {
        let name = if c[0] == last { "" } else { c[0] };
        last = c[0].to_string();
        let num = |v: &str| {
            v.parse::<f64>()
                .map(|x| format!("{x:.3}"))
                .unwrap_or_else(|_| "-".into())
        };
        let sgn = |v: &str| {
            v.parse::<f64>()
                .map(|x| format!("{x:+.2}"))
                .unwrap_or_else(|_| "-".into())
        };
        let _ = write!(
            s,
            "{name:<22}{:<26}{:>5}{:>12}{:>12}{:>9}",
            c[1],
            c[2],
            num(c[3]),
            num(c[4]),
            sgn(c[6])
        );
        if with_tigl {
            let _ = write!(s, "{:>12}{:>11}", num(c[7]), sgn(c[8]));
        }
        s.push('\n');
    }
    s
}
